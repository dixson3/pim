#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# ///
"""Run one wal-amendment proof experiment under the amendment's proof limits.

Plan `ladybugdb-wal-recovery-amendment`, node `prove-recovery-design`
(wal-recovery-amendment.md, "Bounded proof and the second decision"):

  * at most 12 named experiment scenarios, each run <= 120 s;
  * one integrated crash campaign, <= 1800 s, run at most once;
  * aggregate experiment runtime <= 3600 s, counting every rerun and failure;
  * test-process RSS (sampled over the started process tree) <= 2 GiB.

    run-bounded.py --ledger L.jsonl --scenario NAME --kind scenario|campaign
                   [--limit-s N] --out DIR -- argv...

The scenario NAME must be one of SCENARIOS (or CAMPAIGN for --kind campaign).
Every run, including reruns, failures, timeouts and refusals of the child,
is appended to the ledger with an attempt number. The runner refuses before
starting when the remaining aggregate budget cannot cover the run's cap or
the campaign was already used. Only the process group this runner starts is
ever signalled. Exit: child's code, 124 timeout, 125 RSS cap, 126 refusal.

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

SCENARIOS = (
    "S01-indistinguishable-history",
    "S02-clean-boundary-loss",
    "S03-4k-boundary-truncation",
    "S04-damage-and-unknown-format",
    "S05-checkpoint-shadow-variants",
    "S06-ack-ordering-fault-points",
    "S07-witness-admission-states",
    "S08-retry-collision-unkeyed",
    "S09-concurrent-writers",
    "S10-legacy-refusal-unchanged",
    "S11-publication-interruption",
    "S12-overhead-measurement",
)
CAMPAIGN = "C01-integrated-sigkill-campaign"
LIMIT_S = {"scenario": 120, "campaign": 1800}
AGGREGATE_S = 3600
RSS_CAP_KB = 2 * 1024 * 1024
POLL_S = 0.1


def tree_rss_kb(root: int) -> int:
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
    ap.add_argument("--scenario", required=True)
    ap.add_argument("--kind", choices=sorted(LIMIT_S), required=True)
    ap.add_argument("--limit-s", type=float, default=None)
    ap.add_argument("--out", required=True)
    ap.add_argument("argv", nargs=argparse.REMAINDER)
    a = ap.parse_args()
    argv = a.argv[1:] if a.argv[:1] == ["--"] else a.argv
    if not argv:
        print("refusing: no command", file=sys.stderr)
        return 126
    if a.kind == "scenario" and a.scenario not in SCENARIOS:
        print(f"refusing: {a.scenario} is not one of the 12 named scenarios", file=sys.stderr)
        return 126
    if a.kind == "campaign" and a.scenario != CAMPAIGN:
        print(f"refusing: the campaign is named {CAMPAIGN}", file=sys.stderr)
        return 126
    limit = LIMIT_S[a.kind]
    if a.limit_s is not None:
        if not 0 < a.limit_s <= limit:
            print(f"refusing: --limit-s must be in (0, {limit}]", file=sys.stderr)
            return 126
        limit = a.limit_s
    ledger = Path(a.ledger)
    try:
        prior = [json.loads(x) for x in ledger.read_text().splitlines() if x.strip()] if ledger.exists() else []
    except (OSError, json.JSONDecodeError) as e:
        print(f"refusing: unreadable ledger {ledger}: {e}", file=sys.stderr)
        return 126
    used_s = sum(r["wall_s"] for r in prior)
    if used_s + limit > AGGREGATE_S:
        print(f"refusing: aggregate {used_s:.1f}s + cap {limit}s > {AGGREGATE_S}s", file=sys.stderr)
        return 126
    if a.kind == "campaign" and any(r["kind"] == "campaign" for r in prior):
        print("refusing: the one integrated campaign was already used", file=sys.stderr)
        return 126
    attempt = 1 + sum(1 for r in prior if r["scenario"] == a.scenario)
    tag = f"{a.scenario}.a{attempt}"
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    so, se, tl = out / f"{tag}.stdout", out / f"{tag}.stderr", out / f"{tag}.rss.tsv"
    started = dt.datetime.now(dt.UTC).isoformat()
    t0 = time.monotonic()
    peak, outcome, last = 0, "exited", -1e9
    try:
        with open(so, "wb") as fo, open(se, "wb") as fe, open(tl, "w") as ft:
            ft.write("elapsed_s\ttree_rss_kb\n")
            p = subprocess.Popen(argv, stdout=fo, stderr=fe, start_new_session=True)
            while p.poll() is None:
                cur = tree_rss_kb(p.pid)
                peak = max(peak, cur)
                el = time.monotonic() - t0
                if el - last >= 2:
                    ft.write(f"{el:.1f}\t{cur}\n")
                    ft.flush()
                    last = el
                if el > limit:
                    outcome = "timeout"
                elif peak > RSS_CAP_KB:
                    outcome = "rss_cap"
                if outcome != "exited":
                    os.killpg(p.pid, signal.SIGKILL)
                    p.wait()
                    break
                time.sleep(POLL_S)
    except OSError as e:
        print(f"refusing: cannot start: {e}", file=sys.stderr)
        return 126
    wall = time.monotonic() - t0
    rec = {
        "scenario": a.scenario,
        "attempt": attempt,
        "kind": a.kind,
        "argv": argv,
        "started_at": started,
        "wall_s": round(wall, 3),
        "limit_s": limit,
        "rss_cap_kb": RSS_CAP_KB,
        "peak_tree_rss_kb_sampled": peak,
        "sample_interval_s": POLL_S,
        "outcome": outcome,
        "exit_code": p.returncode,
        "stdout": so.name,
        "stdout_sha256": sha(so),
        "stderr": se.name,
        "stderr_sha256": sha(se),
        "rss_timeline": tl.name,
        "rss_timeline_sha256": sha(tl),
    }
    (out / f"{tag}.receipt.json").write_text(json.dumps(rec, indent=2) + "\n")
    try:
        with open(ledger, "a") as f:
            f.write(json.dumps(rec, sort_keys=True) + "\n")
    except OSError as e:
        print(f"error: ledger append failed: {e}", file=sys.stderr)
        return 2
    print(json.dumps({k: rec[k] for k in ("scenario", "attempt", "outcome", "exit_code", "wall_s", "peak_tree_rss_kb_sampled")}))
    return {"timeout": 124, "rss_cap": 125}.get(outcome, p.returncode)


if __name__ == "__main__":
    sys.exit(main())
