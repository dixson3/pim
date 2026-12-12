# /// script
# requires-python = ">=3.10"
# dependencies = ["pydantic>=2"]
# ///
"""Compare live and captured Python reads of a guarded issue and its review run.

Build the release Python binding, then run with its site directory on PYTHONPATH.
Author: James Dixson (dixson3). License: MIT.
"""

import argparse
import hashlib
import importlib
import json
import os
import platform
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

Pim = importlib.import_module("pim").Pim

ROOT = Path(__file__).resolve().parents[1]
TRACE = "PIM_EDN_LOAD_TRACE"
LARGE_COMMANDS = 1024


def make_fixture(directory):
    uri = f"edn:{directory / 'work.edn'}"
    work = Pim(uri, "work", actor="lead", cwd=directory, create=True)
    work.init(directory, "issue")
    work.graph_mount({"file": str(ROOT / "docs/tutorial/review-rounds.edn"), "as": "rv"})
    issue = work.run("create", {"title": "Review the revision"})["node"]["id"]
    work.ref_add(node=issue, kind="url", target="https://example.org/revision/1")
    work.guard_enable(issue)
    work.guard_seal(issue, ["design"], plan="plan")
    reviews = Pim(uri, "reviews", actor="editor", cwd=directory)
    article = reviews.invoke(
        "rv#article", owner=issue, owner_namespace="work", hook="design", plan="plan"
    )["run"]
    owner = f"{article}:rv#article/review-loop"
    reviews.run("run", {"op": "claim", "target": owner})
    reviews.repeat("rv#round", owner=owner, hook="review", subject="rev-1")
    filler = work.run("create", {"title": "History 0"})["node"]["id"]
    return work, issue, filler


def read_workflow(work, reviews, issue, captured):
    """One entry per successful binding query, including both run projections."""
    proc = {"namespace": "reviews"} if captured else {}
    replies = {}
    replies["node_list"] = work.node_list()
    replies["node_show"] = work.node_show(id=issue)
    replies["ref_list"] = work.ref_list(node=issue)
    replies["graph_mounts"] = (
        reviews.graph_mounts(**proc) if captured else reviews.graph_mounts({"in": "reviews"})
    )
    replies["guard_show"] = work.guard_show(issue)
    replies["invocations"] = reviews.invocations(issue, owner_namespace="work", **proc)
    article = replies["invocations"]["invocations"][0]["run"]
    owner = f"{article}:rv#article/review-loop"
    replies["rounds"] = reviews.rounds(owner, hook="review", **proc)
    current = replies["rounds"]["current"]
    if captured:
        replies["run_show"] = reviews.run_show(current, **proc)
        replies["run_ready"] = reviews.run_ready(current, **proc)
        replies["readiness"] = work.readiness(explain=True)
    else:
        replies["run_show"] = reviews.run("run", {"op": "show", "target": current})
        replies["run_ready"] = reviews.run("run", {"op": "ready", "target": current})
        replies["readiness"] = work.builtin("readiness", {"explain": True})
    return replies


def reader(mode, uri, issue):
    """Child entry point. Native trace lines and phase boundaries share fd 2."""
    captured = mode == "session"
    cwd = Path(uri.removeprefix("edn:")).parent
    os.environ[TRACE] = "1"
    try:
        start = time.perf_counter_ns()
        work = Pim(uri, "work", cwd=cwd)
        reviews = work if captured else Pim(uri, "reviews", cwd=cwd)
        handles_open = time.perf_counter_ns()
        os.write(2, b"bench handles open\n")
        capture_start = time.perf_counter_ns()
        if captured:
            work = reviews = work.read_session()
        ready = time.perf_counter_ns()
        os.write(2, b"bench queries begin\n")
        replies = read_workflow(work, reviews, issue, captured)
        finished = time.perf_counter_ns()
    finally:
        del os.environ[TRACE]
    digest = hashlib.sha256(json.dumps(replies, sort_keys=True).encode()).hexdigest()
    print(json.dumps({
        "handle_open_ms": (handles_open - start) / 1e6,
        "session_open_ms": (ready - capture_start) / 1e6 if captured else None,
        "total_ms": (finished - start) / 1e6,
        "binding_queries": len(replies),
        "query_order": list(replies),
        "result_sha256": digest,
    }))


def measure(mode, uri, issue):
    child = subprocess.run(
        [sys.executable, __file__, "--reader", mode, uri, issue],
        capture_output=True, text=True,
    )
    if child.returncode:
        raise RuntimeError(child.stderr)
    try:
        sample = json.loads(child.stdout)
    except json.JSONDecodeError as error:
        raise RuntimeError(f"invalid report from {mode} reader: {child.stdout!r}") from error
    phase = "handles"
    counts = {phase: {"live": 0, "capture": 0} for phase in ("handles", "session", "queries")}
    for line in child.stderr.splitlines():
        if line == "bench handles open":
            phase = "session"
        elif line == "bench queries begin":
            phase = "queries"
        elif line in ("pim-edn-load live", "pim-edn-load capture"):
            counts[phase][line.split()[1]] += 1
        else:
            print(line, file=sys.stderr)
    if not counts["handles"]["live"]:
        raise RuntimeError(f"missing physical handle-open trace: {counts}")
    if mode == "session":
        if counts["session"] != {"live": 0, "capture": 1} or any(counts["queries"].values()):
            raise RuntimeError(f"expected one session capture and zero query loads: {counts}")
    elif not counts["queries"]["live"]:
        raise RuntimeError(f"missing physical live-query trace: {counts}")
    return {"mode": mode, "loads": counts, **sample}


def trials(work, issue, repetitions):
    cursor = work.read_session().cursor
    samples = []
    for pair in range(repetitions):
        order = ("live", "session") if pair % 2 == 0 else ("session", "live")
        for mode in order:
            sample = measure(mode, work.store_uri, issue)
            if samples and (sample["result_sha256"], sample["query_order"]) != (
                samples[0]["result_sha256"], samples[0]["query_order"]
            ):
                raise RuntimeError(f"query sequence or results changed on {mode} at {cursor}")
            samples.append(sample)
    if work.read_session().cursor != cursor:
        raise RuntimeError("fixture changed during the measurements")
    medians = {}
    for mode in ("live", "session"):
        rows = [s for s in samples if s["mode"] == mode]
        medians[mode] = {
            field: statistics.median(s[field] for s in rows) if rows[0][field] is not None else None
            for field in ("handle_open_ms", "session_open_ms", "total_ms")
        }
    return {"cursor": cursor, "samples": samples, "medians_ms": medians}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pairs", type=int, default=5, help="paired reads per fixture (default 5)")
    parser.add_argument("--reader", nargs=3, help=argparse.SUPPRESS)
    args = parser.parse_args()
    os.environ.pop(TRACE, None)
    if args.reader:
        reader(*args.reader)
        return
    if args.pairs < 1:
        parser.error("--pairs must be positive")
    with tempfile.TemporaryDirectory(prefix="read-session-", dir=ROOT / "target") as tmp:
        directory = Path(tmp)
        work, issue, filler = make_fixture(directory)
        small = trials(work, issue, args.pairs)
        small["store_bytes"] = (directory / "work.edn").stat().st_size
        for seq in range(small["cursor"]["seq"] + 1, LARGE_COMMANDS + 1):
            work.node_update(id=filler, set_str=[f"title=History {seq}"])
        if work.read_session().cursor["seq"] != LARGE_COMMANDS:
            raise RuntimeError("fixture did not commit the requested number of commands")
        large = trials(work, issue, args.pairs)
        large["store_bytes"] = (directory / "work.edn").stat().st_size
    print(json.dumps({
        "platform": platform.platform(), "python": platform.python_version(),
        "fixtures": {"small": small, "large": large},
    }, indent=2))


if __name__ == "__main__":
    main()
