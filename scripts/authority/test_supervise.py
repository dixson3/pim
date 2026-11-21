#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# ///
"""Self-tests for scripts/authority/supervise.py.

Every test uses a temporary ledger under the given work directory; the
canonical fault ledger is never touched (one test asserts that self-test
hooks are refused there). These are supervisor qualification runs, not
fault experiments, and are recorded separately.

Usage: uv run --no-project scripts/authority/test_supervise.py OUT_JSON WORKDIR
"""

from __future__ import annotations

import json
import os
import signal
import subprocess
import sys
import time
import traceback
from pathlib import Path

HERE = Path(__file__).resolve().parent
SUP = HERE / "supervise.py"
PY = sys.executable


def sup(*args, check=False, cwd=None):
    p = subprocess.run([PY, str(SUP), *args], capture_output=True, text=True, cwd=cwd)
    if check and p.returncode != 0:
        raise AssertionError(f"supervise {args} failed: {p.returncode} {p.stderr}")
    return p


def last_json(text):
    return json.loads(text.strip().splitlines()[-1])


def pid_alive(pid):
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    # zombies count as gone
    st = subprocess.run(["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True).stdout.strip()
    return bool(st) and not st.startswith("Z")


def records(ledger):
    return [json.loads(line) for line in Path(ledger).read_text().splitlines()]


# A target that spawns a grandchild which escapes the process group
# (setsid) and writes its pid, then sleeps.
ESCAPER = r"""
import os, subprocess, sys, time
out = sys.argv[1]
g = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(600)"], start_new_session=True)
same = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(600)"])
open(out, "w").write(f"{g.pid} {same.pid}")
time.sleep(600)
"""


def t_normal_exit(w):
    led = w / "a.jsonl"
    rec = last_json(sup("run", "--ledger", str(led), "--campaign", "c", "--scenario", "ok",
                        "--deadline", "20", "--foreground", "--self-test", "--",
                        PY, "-c", "print('hi')", check=True).stdout)
    assert rec["status"] == "exited" and rec["exit_code"] == 0, rec
    assert rec["charged_s"] < 20 and rec["leftover_pids"] == [], rec
    r = records(led)
    assert [x["kind"] for x in r] == ["genesis", "start", "end"], r
    assert r[0]["limits"]["max_aggregate_seconds"] == 3600
    fail = last_json(sup("run", "--ledger", str(led), "--campaign", "c", "--scenario", "bad",
                         "--deadline", "20", "--foreground", "--self-test", "--",
                         PY, "-c", "raise SystemExit(3)").stdout)
    assert fail["status"] == "failed" and fail["exit_code"] == 3, fail


def t_deadline_kills_tree_including_escaped(w):
    led = w / "b.jsonl"
    pids = w / "b.pids"
    rec = last_json(sup("run", "--ledger", str(led), "--campaign", "c", "--scenario", "slow",
                        "--deadline", "3", "--foreground", "--self-test", "--",
                        PY, "-c", ESCAPER, str(pids), check=True).stdout)
    assert rec["status"] == "timeout", rec
    assert rec["charged_s"] == 3, "timeout charged the full deadline"
    esc, same = map(int, pids.read_text().split())
    time.sleep(0.5)
    assert not pid_alive(esc), "escaped (setsid) grandchild killed"
    assert not pid_alive(same), "group grandchild killed"
    assert esc in rec["killed_escaped"], rec
    assert rec["leftover_pids"] == [], rec


def t_sleep_and_clock_jump_invalidate(w):
    for kind in ("sleep", "wall"):
        led = w / f"c-{kind}.jsonl"
        rec = last_json(sup("run", "--ledger", str(led), "--campaign", "c", "--scenario", kind,
                            "--deadline", "60", "--foreground", "--self-test",
                            "--skew", f"{kind}:1:30", "--", PY, "-c", "import time; time.sleep(60)",
                            check=True).stdout)
        assert rec["status"] == "invalidated", rec
        assert ("sleep" in rec["detail"]) == (kind == "sleep"), rec
        assert rec["charged_s"] == 60, "invalidated run charged the full deadline"
        assert rec["elapsed_incl_s"] < 30 + 15, rec


def t_skew_refused_outside_self_test_and_on_canonical(w):
    p = sup("run", "--ledger", str(w / "d.jsonl"), "--campaign", "c", "--scenario", "x",
            "--deadline", "5", "--foreground", "--skew", "sleep:1:30", "--", PY, "-c", "pass")
    assert p.returncode == 2 and "self-test" in p.stderr, p.stderr
    # canonical path relative to a scratch cwd: never the real ledger
    canon_root = w / "canon"
    canon_root.mkdir()
    p = sup("run", "--campaign", "c", "--scenario", "x", "--deadline", "5", "--foreground",
            "--self-test", "--", PY, "-c", "pass", cwd=canon_root)
    assert p.returncode == 2 and "canonical" in p.stderr, p.stderr


def t_limits_refused_before_launch(w):
    led = w / "e.jsonl"
    marker = w / "e.launched"
    cmd = [PY, "-c", f"open({str(marker)!r}, 'a').write('x')"]
    p = sup("run", "--ledger", str(led), "--campaign", "c", "--scenario", "long",
            "--deadline", "121", "--foreground", "--self-test", "--", *cmd)
    assert p.returncode == 2 and "scenario deadline" in p.stderr
    p = sup("run", "--ledger", str(led), "--campaign", "c", "--scenario", "int",
            "--deadline", "1801", "--integrated", "--foreground", "--self-test", "--", *cmd)
    assert p.returncode == 2 and "integrated deadline" in p.stderr
    for i in range(12):
        sup("run", "--ledger", str(led), "--campaign", "c12", "--scenario", f"s{i}",
            "--deadline", "10", "--foreground", "--self-test", "--", *cmd, check=True)
    p = sup("run", "--ledger", str(led), "--campaign", "c12", "--scenario", "s12",
            "--deadline", "10", "--foreground", "--self-test", "--", *cmd)
    assert p.returncode == 2 and "all 12 scenarios" in p.stderr
    assert len(marker.read_text()) == 12, "13th scenario never launched"
    sup("run", "--ledger", str(led), "--campaign", "i", "--scenario", "int", "--integrated",
        "--deadline", "10", "--foreground", "--self-test", "--", *cmd, check=True)
    p = sup("run", "--ledger", str(led), "--campaign", "i2", "--scenario", "int", "--integrated",
            "--deadline", "10", "--foreground", "--self-test", "--", *cmd)
    assert p.returncode == 2 and "integrated run has already" in p.stderr
    # Aggregate: charge the budget to near exhaustion with invalidated runs
    # (each charged its full deadline) across several campaigns.
    agg = w / "e-agg.jsonl"
    for i in range(30):
        last_json(sup("run", "--ledger", str(agg), "--campaign", f"k{i // 12}", "--scenario", f"s{i}",
                      "--deadline", "120", "--foreground", "--self-test", "--skew", "wall:0.3:30",
                      "--", PY, "-c", "import time; time.sleep(5)", check=True).stdout)
    st = last_json(sup("status", "--ledger", str(agg), check=True).stdout)
    assert st["charged_s"] == 3600 and st["remaining_s"] == 0, st
    p = sup("run", "--ledger", str(agg), "--campaign", "k9", "--scenario", "z",
            "--deadline", "1", "--foreground", "--self-test", "--", *cmd)
    assert p.returncode == 2 and "aggregate budget exhausted" in p.stderr


def t_rss_limit_kills(w):
    led = w / "f.jsonl"
    hog = "b = bytearray(300 * 1024 * 1024)\nfor i in range(0, len(b), 4096): b[i] = 1\nimport time; time.sleep(60)"
    rec = last_json(sup("run", "--ledger", str(led), "--campaign", "c", "--scenario", "hog",
                        "--deadline", "60", "--rss-limit", str(100 * 1024 * 1024), "--foreground",
                        "--self-test", "--", PY, "-c", hog, check=True).stdout)
    assert rec["status"] == "rss_exceeded", rec
    assert rec["peak_tree_rss_bytes"] > 100 * 1024 * 1024, rec
    p = sup("run", "--ledger", str(led), "--campaign", "c", "--scenario", "x", "--deadline", "5",
            "--rss-limit", str(8 * 1024**3), "--foreground", "--self-test", "--", PY, "-c", "pass", check=True)
    assert last_json(p.stdout)["status"] == "exited"
    start = [r for r in records(led) if r["kind"] == "start"][-1]
    assert start["rss_limit_bytes"] == 2 * 1024**3, "limit is capped at 2 GiB"


def t_supervisor_loss_kills_group_and_reconcile(w):
    led = w / "g.jsonl"
    pids = w / "g.pids"
    sp = subprocess.Popen([PY, str(SUP), "run", "--ledger", str(led), "--campaign", "c",
                           "--scenario", "orphan", "--deadline", "100", "--foreground", "--self-test",
                           "--", PY, "-c", ESCAPER, str(pids)],
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    for _ in range(100):
        if pids.exists() and pids.read_text().strip():
            break
        time.sleep(0.1)
    time.sleep(0.6)  # at least one poll records the escaped grandchild
    esc, same = map(int, pids.read_text().split())
    start = [r for r in records(led) if r["kind"] == "start"][-1]
    os.kill(sp.pid, signal.SIGKILL)  # controller/supervisor loss
    sp.wait()
    time.sleep(1.5)
    assert not pid_alive(start["leash_pid"]), "leash killed its group on EOF"
    assert not pid_alive(same), "in-group grandchild killed by the leash"
    # The open start blocks further launches until reconciled.
    p = sup("run", "--ledger", str(led), "--campaign", "c", "--scenario", "next",
            "--deadline", "5", "--foreground", "--self-test", "--", PY, "-c", "pass")
    assert p.returncode == 2 and "unclosed run" in p.stderr, p.stderr
    rec = last_json(sup("reconcile", "--ledger", str(led), check=True).stdout)[0]
    assert rec["status"] == "abandoned" and rec["verified_stopped"], rec
    assert rec["charged_s"] == 100, "abandoned run charged its full deadline"
    time.sleep(0.3)
    assert not pid_alive(esc), "escaped grandchild killed by reconcile"
    st = last_json(sup("status", "--ledger", str(led), check=True).stdout)
    assert st["open_runs"] == [] and st["charged_s"] >= 100, st


def t_detached_survives_controller_and_wait(w):
    led = w / "h.jsonl"
    p = sup("run", "--ledger", str(led), "--campaign", "c", "--scenario", "bg", "--deadline", "30",
            "--self-test", "--", PY, "-c", "import time; time.sleep(2)", check=True)
    run_id = last_json(p.stdout)["run_id"]
    # The launching process has already exited; the run continues.
    rec = last_json(sup("wait", "--ledger", str(led), "--run-id", run_id, "--timeout", "40", check=True).stdout)
    assert rec["status"] == "exited" and rec["elapsed_incl_s"] >= 1.5, rec


def t_tampered_ledger_refused(w):
    led = w / "i.jsonl"
    sup("run", "--ledger", str(led), "--campaign", "c", "--scenario", "ok", "--deadline", "10",
        "--foreground", "--self-test", "--", PY, "-c", "pass", check=True)
    lines = led.read_text().splitlines()
    end = json.loads(lines[-1])
    end["charged_s"] = 0
    led.write_text("\n".join([*lines[:-1], json.dumps(end, sort_keys=True)]) + "\n")
    p = sup("status", "--ledger", str(led))
    assert p.returncode == 2 and "damaged" in p.stderr
    led.write_text("\n".join(lines[:1] + lines[2:]) + "\n")  # deleted record
    p = sup("run", "--ledger", str(led), "--campaign", "c", "--scenario", "x", "--deadline", "5",
            "--foreground", "--self-test", "--", PY, "-c", "pass")
    assert p.returncode == 2 and "damaged" in p.stderr


TESTS = [t_normal_exit, t_deadline_kills_tree_including_escaped, t_sleep_and_clock_jump_invalidate,
         t_skew_refused_outside_self_test_and_on_canonical, t_limits_refused_before_launch,
         t_rss_limit_kills, t_supervisor_loss_kills_group_and_reconcile,
         t_detached_survives_controller_and_wait, t_tampered_ledger_refused]


def main():
    out, work = Path(sys.argv[1]), Path(sys.argv[2])
    work.mkdir(parents=True, exist_ok=True)
    results = []
    for t in TESTS:
        d = work / t.__name__
        d.mkdir(exist_ok=True)
        t0 = time.monotonic()
        try:
            t(d)
            results.append({"test": t.__name__, "status": "passed", "seconds": round(time.monotonic() - t0, 2)})
        except Exception:
            results.append({"test": t.__name__, "status": "failed", "error": traceback.format_exc()})
        print(json.dumps(results[-1])[:300], flush=True)
    summary = {"platform": sys.platform, "python": sys.version.split()[0],
               "passed": sum(r["status"] == "passed" for r in results), "total": len(results),
               "results": results}
    out.write_text(json.dumps(summary, indent=2) + "\n")
    return 0 if summary["passed"] == summary["total"] else 1


if __name__ == "__main__":
    sys.exit(main())
