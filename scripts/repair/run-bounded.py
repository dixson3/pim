#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# ///
"""Run one diagnostic experiment under the repair contract's limits.

Plan `ladybugdb-query-memory-repair`. Limits (repair-contract.md, "Bounded
diagnosis and budget decision"): each small experiment <= 120 s; one full
failing-history reproduction <= 1800 s; aggregate diagnosis <= 90 min;
aggregate test-process RSS <= 2 GiB; at most 16 controlled write/memory
experiments. Only the process tree this runner starts is ever signalled.

    run-bounded.py --ledger L.jsonl --name NAME --kind small|full|other
                   [--write-memory] --out DIR -- argv...

Writes DIR/NAME.stdout, NAME.stderr, NAME.receipt.json and appends the
receipt to the ledger. Refuses to start when the ledger already exhausts
the aggregate time or experiment-count budget. Exit code: the child's exit
code, or 124 on timeout, 125 on RSS cap, 126 on refusal.

Author: James Dixson. MIT.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import os
import signal
import subprocess
import sys
import time
from pathlib import Path

LIMIT_S = {"small": 120, "full": 1800, "other": 120}
AGGREGATE_S = 90 * 60
RSS_CAP_KB = 2 * 1024 * 1024  # 2 GiB, aggregate over the started tree
MAX_WRITE_MEMORY = 16
POLL_S = 0.25


def tree_rss_kb(root: int) -> int:
    """Sum RSS (KiB) of `root` and its descendants, from one `ps` snapshot."""
    out = subprocess.run(["ps", "-axo", "pid=,ppid=,rss="], capture_output=True, text=True).stdout
    kids: dict[int, list[int]] = {}
    rss: dict[int, int] = {}
    for line in out.splitlines():
        parts = line.split()
        if len(parts) != 3:
            continue
        pid, ppid, r = (int(x) for x in parts)
        kids.setdefault(ppid, []).append(pid)
        rss[pid] = r
    total, stack = 0, [root]
    while stack:
        p = stack.pop()
        total += rss.get(p, 0)
        stack.extend(kids.get(p, []))
    return total


def sha(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--ledger", required=True)
    ap.add_argument("--name", required=True)
    ap.add_argument("--kind", choices=sorted(LIMIT_S), required=True)
    ap.add_argument("--write-memory", action="store_true", help="counts toward the 16-experiment cap")
    ap.add_argument("--out", required=True)
    ap.add_argument("--env", action="append", default=[], help="KEY=VALUE for the child")
    ap.add_argument("argv", nargs=argparse.REMAINDER)
    a = ap.parse_args()
    argv = a.argv[1:] if a.argv[:1] == ["--"] else a.argv
    if not argv:
        print("refusing: no command", file=sys.stderr)
        return 126
    ledger = Path(a.ledger)
    try:
        prior = [json.loads(x) for x in ledger.read_text().splitlines() if x.strip()] if ledger.exists() else []
    except (OSError, json.JSONDecodeError) as e:
        # An unreadable ledger cannot prove budget remains: refuse.
        print(f"refusing: unreadable ledger {ledger}: {e}", file=sys.stderr)
        return 126
    used_s = sum(r["wall_s"] for r in prior)
    used_wm = sum(1 for r in prior if r.get("write_memory"))
    used_full = sum(1 for r in prior if r["kind"] == "full")
    limit = LIMIT_S[a.kind]
    refusal = None
    if used_s + limit > AGGREGATE_S:
        refusal = f"aggregate budget: {used_s:.0f}s used + {limit}s cap > {AGGREGATE_S}s"
    elif a.write_memory and used_wm >= MAX_WRITE_MEMORY:
        refusal = f"write/memory experiment cap {MAX_WRITE_MEMORY} reached"
    elif a.kind == "full" and used_full >= 1:
        refusal = "the one full failing-history reproduction was already used"
    if refusal:
        print(f"refusing: {refusal}", file=sys.stderr)
        return 126

    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    so, se = out / f"{a.name}.stdout", out / f"{a.name}.stderr"
    env = dict(os.environ)
    for kv in a.env:
        k, _, v = kv.partition("=")
        env[k] = v
    started = dt.datetime.now(dt.UTC).isoformat()
    t0 = time.monotonic()
    peak, outcome = 0, "exited"
    timeline = out / f"{a.name}.rss.tsv"
    last_tl = -1e9
    try:
        with open(so, "wb") as fo, open(se, "wb") as fe, open(timeline, "w") as ft:
            ft.write("elapsed_s\ttree_rss_kb\n")
            p = subprocess.Popen(argv, stdout=fo, stderr=fe, env=env, start_new_session=True)
            while p.poll() is None:
                cur = tree_rss_kb(p.pid)
                peak = max(peak, cur)
                el = time.monotonic() - t0
                if el - last_tl >= 5:
                    ft.write(f"{el:.1f}\t{cur}\n")
                    ft.flush()
                    last_tl = el
                if el > limit:
                    outcome = "timeout"
                elif peak > RSS_CAP_KB:
                    outcome = "rss_cap"
                if outcome != "exited":
                    os.killpg(p.pid, signal.SIGKILL)  # only our own process group
                    p.wait()
                    break
                time.sleep(POLL_S)
    except OSError as e:
        print(f"refusing: cannot open output files or start command: {e}", file=sys.stderr)
        return 126
    wall = time.monotonic() - t0
    code = p.returncode
    rec = {
        "name": a.name,
        "kind": a.kind,
        "write_memory": a.write_memory,
        "argv": argv,
        "env_overrides": a.env,
        "started_at": started,
        "wall_s": round(wall, 3),
        "limit_s": limit,
        "rss_cap_kb": RSS_CAP_KB,
        "peak_tree_rss_kb_sampled": peak,
        "sample_interval_s": POLL_S,
        "outcome": outcome,
        "exit_code": code,
        "stdout": so.name,
        "stdout_sha256": sha(so),
        "stderr": se.name,
        "stderr_sha256": sha(se),
        "rss_timeline": timeline.name,
        "rss_timeline_sha256": sha(timeline),
    }
    (out / f"{a.name}.receipt.json").write_text(json.dumps(rec, indent=2) + "\n")
    try:
        with open(ledger, "a") as f:
            f.write(json.dumps(rec, sort_keys=True) + "\n")
    except OSError as e:
        # The run happened but is unrecorded: fail rather than under-count budget.
        print(f"error: ledger append failed: {e}", file=sys.stderr)
        return 2
    print(json.dumps({k: rec[k] for k in ("name", "outcome", "exit_code", "wall_s", "peak_tree_rss_kb_sampled")}))
    return {"timeout": 124, "rss_cap": 125}.get(outcome, code)


if __name__ == "__main__":
    sys.exit(main())
