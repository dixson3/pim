# /// script
# dependencies = ["psutil", "pydantic>=2"]
# ///
"""Run from the repository root after building the release CLI and Python binding."""

import argparse
import importlib
import json
import math
import multiprocessing as mp
import os
import platform
import resource
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import psutil

ROOT = Path(__file__).resolve().parents[1]
CLI = ROOT / "target/release/pim"
sys.path.insert(0, str(ROOT / "target/pim-py/site"))
POLL = 0.075
WRITES = 20
GAP = 0.035


def cli(*args):
    p = subprocess.run([CLI, "--json", *args], capture_output=True, check=False)
    if p.returncode:
        raise RuntimeError((args, p.stdout.decode(), p.stderr.decode()))
    return json.loads(p.stdout)["data"], len(p.stdout)


def usage(who):
    u = resource.getrusage(who)
    return u.ru_utime + u.ru_stime, u.ru_maxrss * (
        1 if sys.platform == "darwin" else 1024
    )


def viewer(mode, uri, key, ready, start, stop, output):
    client = None
    if mode.startswith("python"):
        client = importlib.import_module("pim").Pim(store=uri, namespace="obs")

    def read():
        if client:
            data = client.node_show(id=key)
            return data, 0
        if mode == "document":
            return cli("doc", "show", "instance.edn", key)
        return cli("--store", uri, "--namespace", "obs", "node", "show", key)

    read()  # warm-up and establish the persistent client
    ready.set()
    start.wait()
    own = usage(resource.RUSAGE_SELF)[0]
    children = usage(resource.RUSAGE_CHILDREN)[0]
    seen = []
    result_bytes = wire = logical_input = 0
    file = Path("instance.edn") if mode == "document" else Path("store.edn")
    deadline = time.monotonic()
    while not stop.is_set():
        if mode in ("document", "cli-edn", "python-edn"):
            logical_input += file.stat().st_size
        data, length = read()
        now = time.monotonic()
        seen.append((now, int(data["node"]["props"]["title"])))
        result_bytes += len(
            json.dumps(data, separators=(",", ":"), ensure_ascii=False).encode()
        )
        wire += length
        deadline += POLL
        deadline = max(deadline, now)
        stop.wait(max(0, deadline - time.monotonic()))
    cpu, rss = usage(resource.RUSAGE_SELF)
    ccpu, crss = usage(resource.RUSAGE_CHILDREN)
    output.put(
        {
            "seen": seen,
            "result_bytes": result_bytes,
            "stdout_bytes": wire,
            "file_bytes": logical_input,
            "cpu_ms": (cpu - own + ccpu - children) * 1000,
            "viewer_peak_rss": rss,
            "cli_peak_rss": crss,
        }
    )


def setup(mode, size):
    if mode == "document":
        tasks = " ".join(f'(task n{i} {{:title "0"}})' for i in range(size))
        Path("def.edn").write_text(
            '(pim {:format :pim/document :version 1 :role :definition :id "probe"} (namespace obs {:app issue} '
            + tasks
            + "))"
        )
        cli("doc", "instantiate", "def.edn", "instance.edn")
        return "", "n0"
    uri = (
        "edn:" + str(Path("store.edn").resolve())
        if mode.endswith("edn")
        else "ladybug:" + str(Path("db").resolve())
    )
    args = ("--store", uri, "--namespace", "obs")
    cli(*args, "--app", "issue", "init")
    data, _ = cli(*args, "node", "create", "--kind", "task", "--prop-str", "title=0")
    ops = [
        {"verb": "node create", "args": {"kind": "task", "prop-str": ["title=0"]}}
        for _ in range(size - 1)
    ]
    Path("ops.json").write_text(json.dumps(ops))
    cli(*args, "batch", "--file", "ops.json")
    return uri, data["node"]["id"]


def percentile_pair(values):
    if not values:
        return None
    values = sorted(values)
    return [round(values[math.ceil(len(values) * q) - 1], 2) for q in (0.5, 0.95)]


def trial(mode, size, count, busy):
    uri, key = setup(mode, size)
    owner = None
    before = owner_rss = 0
    if mode.endswith("owner"):
        status, _ = cli("owner", "status", "--store-dir", "db")
        owner = psutil.Process(status["owner"]["pid"])
    start, stop, output = mp.Event(), mp.Event(), mp.Queue()
    workers = []
    try:
        for _ in range(count):
            ready = mp.Event()
            p = mp.Process(
                target=viewer, args=(mode, uri, key, ready, start, stop, output)
            )
            p.start()
            workers.append(p)
            if not ready.wait(20):
                raise RuntimeError("observer failed during warm-up")
        if owner:
            before = sum(owner.cpu_times()[:2])
            owner_rss = owner.memory_info().rss
        begin = time.monotonic()
        start.set()
        commits = []
        if busy:
            for seq in range(1, WRITES + 1):
                time.sleep(GAP)
                t = time.monotonic()
                if mode == "document":
                    cli("doc", "set", "instance.edn", key, "--set-str", f"title={seq}")
                else:
                    cli(
                        "--store",
                        uri,
                        "--namespace",
                        "obs",
                        "node",
                        "update",
                        key,
                        "--set-str",
                        f"title={seq}",
                    )
                commits.append((t, time.monotonic()))
                if owner:
                    owner_rss = max(owner_rss, owner.memory_info().rss)
            time.sleep(4 * POLL)
        else:
            time.sleep(1.2)
        stop.set()
        results = [output.get(timeout=20) for _ in workers]
        for p in workers:
            p.join(5)
            if p.exitcode != 0:
                raise RuntimeError(f"observer exit {p.exitcode}")
        end = time.monotonic()
        lower, upper = [], []
        exact = 0
        for r in results:
            observations = r.pop("seen")
            first = []
            for i, (t, ack) in enumerate(commits, 1):
                hit = next(((when, n) for when, n in observations if n >= i), None)
                if hit:
                    when, n = hit
                    lower.append(max(0, when - ack) * 1000)
                    upper.append((when - t) * 1000)
                    exact += n == i
                    first.append(n)
                else:
                    first.append(None)
            r.update(
                polls=len(observations),
                first_seen_sequence=first,
                poll_trace_ms=[
                    [round((when - begin) * 1000, 3), n] for when, n in observations
                ],
            )
        return {
            "mode": mode,
            "nodes": size,
            "observers": count,
            "busy": busy,
            "seconds": round(end - begin, 4),
            "eligible": len(commits) * count,
            "reached": len(lower),
            "exact": exact,
            "ack_to_visible_ms": percentile_pair(lower),
            "start_to_visible_ms": percentile_pair(upper),
            "writer_ms": percentile_pair([(b - a) * 1000 for a, b in commits]),
            "writes_ms": [
                [round((a - begin) * 1000, 3), round((b - begin) * 1000, 3)]
                for a, b in commits
            ],
            "viewers": results,
            "owner_cpu_ms": round((sum(owner.cpu_times()[:2]) - before) * 1000, 2)
            if owner
            else None,
            "owner_sampled_rss": max(owner_rss, owner.memory_info().rss)
            if owner
            else None,
        }
    finally:
        stop.set()
        for p in workers:
            if p.is_alive():
                p.terminate()
                p.join()
        if owner:
            cli("owner", "stop", "--store-dir", "db")


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("output", type=Path)
    args = ap.parse_args()
    output = args.output.resolve()
    data = {
        "build": cli("capabilities")[0]["build"],
        "host": platform.platform(),
        "python": sys.version.split()[0],
        "poll_ms": POLL * 1000,
        "writes": WRITES,
        "gap_ms": GAP * 1000,
        "rows": [],
    }
    with tempfile.TemporaryDirectory(prefix=".r", dir=ROOT) as runtime:
        os.environ["PIM_OWNER_RUNTIME_DIR"] = runtime
        for size in (8, 96):
            for mode in (
                "document",
                "cli-edn",
                "python-edn",
                "cli-owner",
                "python-owner",
            ):
                cases = [(1, False), (3, False), (1, True), (3, True)]
                if not mode.startswith("python"):
                    cases.insert(0, (0, True))
                for count, busy in cases:
                    with tempfile.TemporaryDirectory(dir=ROOT / "target") as tmp:
                        os.chdir(tmp)
                        try:
                            os.environ["PIM_OWNER_STATE_DIR"] = str(Path(tmp) / "state")
                            data["rows"].append(trial(mode, size, count, busy))
                        finally:
                            os.chdir(ROOT)
                    output.write_text(json.dumps(data, separators=(",", ":")) + "\n")
                    print(size, mode, count, busy, flush=True)


if __name__ == "__main__":
    main()
