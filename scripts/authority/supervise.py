#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# ///
"""Independent, sleep-aware fault-experiment supervisor with a durable ledger.

Journal-authority plan, contract section 7. Every native fault scenario runs
under this supervisor, which is independent of the ACP turn/controller:

* **Durable ledger** (append-only JSONL, hash-chained, `flock`-serialized,
  fsync'd file + directory). Records: `genesis` (frozen limits), `start`
  (ownership, pgid, deadline receipt), `end` (status + final accounting),
  `reconcile` (an abandoned start closed later). An incomplete run is charged
  its full deadline; nothing resets the budget.
* **Limits** (refused *before* launch): <=12 scenarios per campaign, <=120 s per
  scenario, one integrated run <=1800 s, aggregate <=3600 s (charged time plus
  the requested deadline), process-tree RSS <=2 GiB (kill threshold; runs are
  serialized, so this is also the aggregate concurrent test RSS). Only one run
  may be open; an unclosed start must be reconciled (its processes verified
  stopped) before another launch.
* **Sleep-inclusive deadline**: elapsed time is measured on a clock that
  advances during host sleep (macOS `CLOCK_MONOTONIC`, Linux
  `CLOCK_BOOTTIME`) and compared with an awake-only clock (macOS
  `CLOCK_UPTIME_RAW`, Linux `CLOCK_MONOTONIC`) and with wall time. Sleep or a
  clock discontinuity (> 2 s) **invalidates** the run: owned processes are
  killed on wake and the run is recorded `invalidated`. A suspended machine
  cannot execute a kill; no termination at an asleep instant is promised.
* **Process ownership**: the target runs under a *leash* process that leads
  a new session/process group and holds the read end of a pipe from the
  supervisor. If the supervisor dies, the leash sees EOF and kills its whole
  group. The supervisor also tracks every descendant (pid + start time) and
  kills escaped descendants; `reconcile` re-kills recorded processes.
* **Detached by default** (`run` double-forks unless `--foreground`), so it
  survives the controller disconnecting; `wait` reads the ledger.

Self-test hooks (`--self-test`) inject clock skew and are refused on the
canonical ledger `.authority-evidence/fault-ledger.jsonl`.
"""

from __future__ import annotations

import argparse
import contextlib
import fcntl
import hashlib
import json
import os
import signal
import subprocess
import sys
import threading
import time
import uuid
from pathlib import Path

LIMITS = {
    "max_scenarios_per_campaign": 12,
    "max_scenario_seconds": 120,
    "max_integrated_runs": 1,
    "max_integrated_seconds": 1800,
    "max_aggregate_seconds": 3600,
    "max_tree_rss_bytes": 2 * 1024**3,
    "discontinuity_seconds": 2.0,
}
CANONICAL = Path(".authority-evidence/fault-ledger.jsonl")
POLL = 0.2
GRACE = 3.0

if sys.platform == "darwin":
    INCL_CLOCK, AWAKE_CLOCK = time.CLOCK_MONOTONIC, time.CLOCK_UPTIME_RAW
    INCL_NAME, AWAKE_NAME = "CLOCK_MONOTONIC", "CLOCK_UPTIME_RAW"
else:
    INCL_CLOCK, AWAKE_CLOCK = time.CLOCK_BOOTTIME, time.CLOCK_MONOTONIC
    INCL_NAME, AWAKE_NAME = "CLOCK_BOOTTIME", "CLOCK_MONOTONIC"


class Refused(Exception):
    pass


# --------------------------------------------------------------------------
# Clocks (with self-test skew injection)
# --------------------------------------------------------------------------


class Clocks:
    def __init__(self, skew: str | None):
        # skew: "sleep:AT:BY" (inclusive + wall jump by BY after AT s) or
        # "wall:AT:BY" (wall only).
        self.t0 = time.clock_gettime(AWAKE_CLOCK)
        self.kind: str | None = None
        self.at: float = 0.0
        self.by: float = 0.0
        if skew:
            k, at, by = skew.split(":")
            self.kind, self.at, self.by = k, float(at), float(by)

    def _off(self) -> float:
        if self.kind and time.clock_gettime(AWAKE_CLOCK) - self.t0 >= self.at:
            return self.by
        return 0.0

    def read(self):
        off = self._off()
        incl = time.clock_gettime(INCL_CLOCK) + (off if self.kind == "sleep" else 0.0)
        return {
            "incl": incl,
            "awake": time.clock_gettime(AWAKE_CLOCK),
            "wall": time.time() + off,
        }


def discontinuity(a, b):
    d_incl, d_awake, d_wall = (b[k] - a[k] for k in ("incl", "awake", "wall"))
    slept = d_incl - d_awake
    jump = abs(d_wall - d_incl)
    lim = LIMITS["discontinuity_seconds"]
    if slept > lim:
        return f"host sleep detected ({slept:.1f}s not awake)"
    if jump > lim:
        return f"wall-clock discontinuity ({jump:.1f}s)"
    return None


# --------------------------------------------------------------------------
# Ledger
# --------------------------------------------------------------------------


def _digest(rec):
    body = {k: v for k, v in rec.items() if k != "hash"}
    return hashlib.sha256(json.dumps(body, sort_keys=True, separators=(",", ":")).encode()).hexdigest()


def _fsync_dir(p: Path):
    fd = os.open(p, os.O_RDONLY)
    try:
        if sys.platform == "darwin":
            fcntl.fcntl(fd, fcntl.F_FULLFSYNC)
        else:
            os.fsync(fd)
    finally:
        os.close(fd)


class Ledger:
    def __init__(self, path: Path):
        self.path = path.resolve()
        self.lockpath = self.path.with_suffix(self.path.suffix + ".lock")

    def __enter__(self):
        self.path.parent.mkdir(parents=True, exist_ok=True)
        self.lockfd = os.open(self.lockpath, os.O_RDWR | os.O_CREAT, 0o644)
        fcntl.flock(self.lockfd, fcntl.LOCK_EX)
        return self

    def __exit__(self, *a):
        fcntl.flock(self.lockfd, fcntl.LOCK_UN)
        os.close(self.lockfd)

    def records(self):
        if not self.path.exists():
            return []
        out, prev = [], None
        for i, line in enumerate(self.path.read_text().splitlines()):
            rec = json.loads(line)
            if rec.get("seq") != i or rec.get("prev") != prev or rec.get("hash") != _digest(rec):
                raise Refused(f"ledger {self.path} is damaged at record {i}; refusing")
            prev = rec["hash"]
            out.append(rec)
        return out

    def append(self, rec):
        recs = self.records()
        if not recs and rec["kind"] != "genesis":
            g = {"kind": "genesis", "limits": LIMITS, "clocks": [INCL_NAME, AWAKE_NAME],
                 "platform": sys.platform, "created_wall": time.time()}
            self._write(g, recs)
            recs = self.records()
        return self._write(rec, recs)

    def _write(self, rec, recs):
        rec = dict(rec, seq=len(recs), prev=recs[-1]["hash"] if recs else None)
        rec["hash"] = _digest(rec)
        fd = os.open(self.path, os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o644)
        try:
            os.write(fd, (json.dumps(rec, sort_keys=True) + "\n").encode())
            if sys.platform == "darwin":
                fcntl.fcntl(fd, fcntl.F_FULLFSYNC)
            else:
                os.fsync(fd)
        finally:
            os.close(fd)
        _fsync_dir(self.path.parent)
        return rec


def account(recs):
    ends = {r["run_id"]: r for r in recs if r["kind"] in ("end", "reconcile")}
    starts = [r for r in recs if r["kind"] == "start"]
    charged, campaigns, integrated, open_runs, peak = 0.0, {}, 0, [], 0
    for s in starts:
        e = ends.get(s["run_id"])
        if e is None:
            open_runs.append(s)
            charged += s["deadline_s"]
        else:
            charged += e["charged_s"]
            peak = max(peak, e.get("peak_tree_rss_bytes", 0))
        campaigns[s["campaign"]] = campaigns.get(s["campaign"], 0) + (0 if s["integrated"] else 1)
        integrated += 1 if s["integrated"] else 0
    return {"charged_s": charged, "campaign_scenarios": campaigns, "integrated_runs": integrated,
            "open_runs": [s["run_id"] for s in open_runs], "peak_tree_rss_bytes": peak,
            "remaining_s": LIMITS["max_aggregate_seconds"] - charged}


def admit(recs, campaign, deadline, integrated):
    a = account(recs)
    if a["open_runs"]:
        raise Refused(f"unclosed run(s) {a['open_runs']}: reconcile (verify stopped) first")
    if integrated:
        if a["integrated_runs"] >= LIMITS["max_integrated_runs"]:
            raise Refused("the single integrated run has already been used")
        if deadline > LIMITS["max_integrated_seconds"]:
            raise Refused(f"integrated deadline {deadline}s > {LIMITS['max_integrated_seconds']}s")
    else:
        if deadline > LIMITS["max_scenario_seconds"]:
            raise Refused(f"scenario deadline {deadline}s > {LIMITS['max_scenario_seconds']}s")
        if a["campaign_scenarios"].get(campaign, 0) >= LIMITS["max_scenarios_per_campaign"]:
            raise Refused(f"campaign {campaign!r} has used all {LIMITS['max_scenarios_per_campaign']} scenarios")
    if a["charged_s"] + deadline > LIMITS["max_aggregate_seconds"]:
        raise Refused(f"aggregate budget exhausted: {a['charged_s']:.1f}s charged + {deadline}s > "
                      f"{LIMITS['max_aggregate_seconds']}s")
    return a


# --------------------------------------------------------------------------
# Process tree
# --------------------------------------------------------------------------


def ps_table():
    """Live processes: pid -> (ppid, pgid, rss_bytes, lstart). Zombies are
    excluded: they hold no resources and cannot be signalled further."""
    out = subprocess.run(["ps", "-axo", "pid=,ppid=,pgid=,rss=,stat=,lstart="], capture_output=True,
                         text=True, check=True).stdout
    rows = {}
    for line in out.splitlines():
        f = line.split(None, 5)
        if len(f) == 6 and not f[4].startswith("Z"):
            rows[int(f[0])] = (int(f[1]), int(f[2]), int(f[3]) * 1024, f[5].strip())
    return rows


def descendants(root, rows):
    kids, seen, stack = {}, set(), [root]
    for pid, (ppid, *_r) in rows.items():
        kids.setdefault(ppid, []).append(pid)
    while stack:
        p = stack.pop()
        if p in seen or p not in rows:
            continue
        seen.add(p)
        stack.extend(kids.get(p, []))
    return seen


def kill_owned(pgid, tracked):
    """SIGTERM then SIGKILL the group and every tracked (pid, lstart) alive."""
    killed = set()
    for sig in (signal.SIGTERM, signal.SIGKILL):
        # macOS returns EPERM for killpg when only zombies remain in the
        # group; survival is verified afterwards by alive()/leftover_pids,
        # never assumed from the signal call.
        with contextlib.suppress(ProcessLookupError, PermissionError):
            os.killpg(pgid, sig)
        rows = ps_table()
        for pid, lstart in tracked.items():
            if pid in rows and rows[pid][3] == lstart:
                with contextlib.suppress(ProcessLookupError, PermissionError):
                    os.kill(pid, sig)
                    killed.add(pid)
        if sig == signal.SIGTERM:
            time.sleep(GRACE if killed or alive(pgid, tracked) else 0)
    return sorted(killed)


def alive(pgid, tracked):
    rows = ps_table()
    return [p for p, (_pp, g, _r, ls) in rows.items() if g == pgid or tracked.get(p) == ls]


# --------------------------------------------------------------------------
# Leash
# --------------------------------------------------------------------------


def leash(fd, argv):
    os.setsid() if os.getpgid(0) != os.getpid() else None
    child = subprocess.Popen(argv)

    def watch():
        try:
            while os.read(fd, 1):
                pass
        except OSError:
            pass
        # Supervisor gone: kill the whole owned group (including us).
        os.killpg(os.getpgid(0), signal.SIGKILL)

    threading.Thread(target=watch, daemon=True).start()
    sys.exit(child.wait() & 0xFF)


# --------------------------------------------------------------------------
# Supervise one run
# --------------------------------------------------------------------------


def supervise(args):
    ledger = Ledger(Path(args.ledger))
    if args.self_test and ledger.path == CANONICAL.resolve():
        raise Refused("self-test hooks are refused on the canonical fault ledger")
    if args.skew and not args.self_test:
        raise Refused("--skew requires --self-test")
    clocks = Clocks(args.skew)
    run_id = args.run_id or uuid.uuid4().hex
    rss_limit = min(args.rss_limit or LIMITS["max_tree_rss_bytes"], LIMITS["max_tree_rss_bytes"])
    r, w = os.pipe()
    with ledger:
        before = admit(ledger.records(), args.campaign, args.deadline, args.integrated)
        t0 = clocks.read()
        proc = subprocess.Popen([sys.executable, __file__, "_leash", "--fd", str(r), "--", *args.argv],
                                pass_fds=(r,), start_new_session=True, cwd=args.cwd)
        os.close(r)
        ledger.append({"kind": "start", "run_id": run_id, "campaign": args.campaign,
                       "scenario": args.scenario, "integrated": args.integrated,
                       "deadline_s": args.deadline, "rss_limit_bytes": rss_limit,
                       "argv": args.argv, "supervisor_pid": os.getpid(), "leash_pid": proc.pid,
                       "pgid": proc.pid, "start": t0, "deadline_incl": t0["incl"] + args.deadline,
                       "budget_before": before, "self_test": args.self_test})
    state = Path(str(ledger.path) + f".{run_id}.state.json")
    tracked, peak, status, detail, prev = {}, 0, None, "", t0
    while True:
        now = clocks.read()
        d = discontinuity(prev, now)
        prev = now
        rows = ps_table()
        owned = descendants(proc.pid, rows) | {p for p, v in rows.items() if v[1] == proc.pid}
        for p in owned:
            tracked.setdefault(p, rows[p][3])
        rss = sum(rows[p][2] for p in owned if p in rows)
        peak = max(peak, rss)
        state.write_text(json.dumps({"pgid": proc.pid, "tracked": tracked, "peak": peak}))
        if d:
            status, detail = "invalidated", d
        elif now["incl"] >= t0["incl"] + args.deadline:
            status, detail = "timeout", f"sleep-inclusive deadline {args.deadline}s reached"
        elif rss > rss_limit:
            status, detail = "rss_exceeded", f"tree RSS {rss} > {rss_limit}"
        elif proc.poll() is not None:
            status = "exited"
            detail = f"exit code {proc.returncode}"
        if status:
            break
        time.sleep(POLL)
    killed = kill_owned(proc.pid, tracked)
    with contextlib.suppress(subprocess.TimeoutExpired):
        proc.wait(timeout=GRACE)
    os.close(w)
    leftovers = alive(proc.pid, tracked)
    end = clocks.read()
    elapsed = end["incl"] - t0["incl"]
    charged = args.deadline if status in ("invalidated", "timeout") else elapsed
    if status == "exited" and proc.returncode != 0:
        status = "failed"
    with ledger:
        rec = ledger.append({"kind": "end", "run_id": run_id, "status": status, "detail": detail,
                             "exit_code": proc.returncode, "end": end,
                             "elapsed_incl_s": elapsed, "elapsed_awake_s": end["awake"] - t0["awake"],
                             "charged_s": charged, "peak_tree_rss_bytes": peak,
                             "tracked_pids": len(tracked), "killed_escaped": killed,
                             "leftover_pids": leftovers})
    state.unlink(missing_ok=True)
    return rec


def reconcile(args):
    ledger = Ledger(Path(args.ledger))
    out = []
    with ledger:
        recs = ledger.records()
        for run_id in account(recs)["open_runs"]:
            s = next(r for r in recs if r.get("run_id") == run_id and r["kind"] == "start")
            try:
                os.kill(s["supervisor_pid"], 0)
                sup_alive = True
            except ProcessLookupError:
                sup_alive = False
            if sup_alive and not args.force:
                out.append({"run_id": run_id, "status": "supervisor-alive"})
                continue
            state = Path(str(ledger.path) + f".{run_id}.state.json")
            tracked = json.loads(state.read_text())["tracked"] if state.exists() else {}
            tracked = {int(k): v for k, v in tracked.items()}
            killed = kill_owned(s["pgid"], tracked)
            left = alive(s["pgid"], tracked)
            rec = ledger.append({"kind": "reconcile", "run_id": run_id, "status": "abandoned",
                                 "charged_s": s["deadline_s"], "killed": killed,
                                 "leftover_pids": left, "verified_stopped": not left})
            out.append(rec)
    return out


def daemonize():
    if os.fork():
        return False
    os.setsid()
    if os.fork():
        os._exit(0)
    devnull = os.open(os.devnull, os.O_RDWR)
    for fd in (0, 1, 2):
        os.dup2(devnull, fd)
    return True


def main(argv=None):
    ap = argparse.ArgumentParser(description=(__doc__ or "supervisor").split("\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    run = sub.add_parser("run")
    run.add_argument("--ledger", default=str(CANONICAL))
    run.add_argument("--campaign", required=True)
    run.add_argument("--scenario", required=True)
    run.add_argument("--deadline", type=float, required=True)
    run.add_argument("--integrated", action="store_true")
    run.add_argument("--rss-limit", type=int)
    run.add_argument("--run-id")
    run.add_argument("--cwd")
    run.add_argument("--foreground", action="store_true")
    run.add_argument("--self-test", action="store_true")
    run.add_argument("--skew")
    run.add_argument("argv", nargs=argparse.REMAINDER)
    for name in ("status", "reconcile"):
        p = sub.add_parser(name)
        p.add_argument("--ledger", default=str(CANONICAL))
        p.add_argument("--force", action="store_true")
    w = sub.add_parser("wait")
    w.add_argument("--ledger", default=str(CANONICAL))
    w.add_argument("--run-id", required=True)
    w.add_argument("--timeout", type=float, default=3700)
    lp = sub.add_parser("_leash")
    lp.add_argument("--fd", type=int, required=True)
    lp.add_argument("argv", nargs=argparse.REMAINDER)
    a = ap.parse_args(argv)
    if getattr(a, "argv", None) and a.argv[0] == "--":
        a.argv = a.argv[1:]
    try:
        if a.cmd == "_leash":
            leash(a.fd, a.argv)
        elif a.cmd == "run":
            if not a.argv:
                raise Refused("no command")
            a.run_id = a.run_id or uuid.uuid4().hex
            with Ledger(Path(a.ledger)) as lg:
                admit(lg.records(), a.campaign, a.deadline, a.integrated)
            if not a.foreground:
                print(json.dumps({"run_id": a.run_id, "detached": True}), flush=True)
                if not daemonize():
                    return 0
                try:
                    supervise(a)
                finally:
                    os._exit(0)
            print(json.dumps(supervise(a), sort_keys=True))
        elif a.cmd == "status":
            with Ledger(Path(a.ledger)) as lg:
                print(json.dumps(account(lg.records()), sort_keys=True))
        elif a.cmd == "reconcile":
            print(json.dumps(reconcile(a), sort_keys=True))
        elif a.cmd == "wait":
            stop = time.clock_gettime(INCL_CLOCK) + a.timeout
            while time.clock_gettime(INCL_CLOCK) < stop:
                with Ledger(Path(a.ledger)) as lg:
                    end = [r for r in lg.records()
                           if r.get("run_id") == a.run_id and r["kind"] in ("end", "reconcile")]
                if end:
                    print(json.dumps(end[0], sort_keys=True))
                    return 0
                time.sleep(0.5)
            print(json.dumps({"run_id": a.run_id, "status": "unknown-wait-timeout"}))
            return 3
    except Refused as e:
        print(json.dumps({"refused": str(e)}), file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
