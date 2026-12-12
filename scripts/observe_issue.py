# /// script
# dependencies = ["pydantic>=2"]
# ///
"""Read one guarded issue, its invoked runs and evidence from an EDN store.

Author: James Dixson (dixson3). License: MIT.
"""

import argparse
import fcntl
import hashlib
import importlib
import json
import math
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "target/pim-py/site"))
Pim = importlib.import_module("pim").Pim
PimError = importlib.import_module("pim").PimError


def project(uri, issue, work_ns, process_ns):
    work = Pim(uri, work_ns)
    reviews = Pim(uri, process_ns)
    node = work.node_show(id=issue)["node"]
    runs = []
    for binding in reviews.invocations(issue, owner_namespace=work_ns)["invocations"]:
        run = binding["run"]
        shown = reviews.run("run", {"op": "show", "target": run})
        runs.append(
            {
                "run": run,
                "hook": binding["binding"]["hook"],
                "state": shown["status"],
                "occurrences": shown["occurrences"],
            }
        )
    return {
        "issue": node,
        "guard": work.guard_show(issue),
        "runs": sorted(runs, key=lambda x: x["hook"]),
        "evidence": work.ref_list(node=issue)["refs"],
    }


def acpx_status(cwd, session):
    """Sample ACPX's local worker-process report for a named session."""
    try:
        p = subprocess.run(
            ["acpx", "--format", "json", "codex", "status", "-s", session],
            cwd=cwd,
            capture_output=True,
            text=True,
            timeout=3,
            check=False,
        )
        reply = json.loads(p.stdout)
        return (
            reply["status"]
            if p.returncode == 0 and reply.get("action") == "status_snapshot"
            else "unknown"
        )
    except (OSError, ValueError, KeyError, subprocess.TimeoutExpired):
        return "unknown"


class Viewer:
    def __init__(self, store, issue, work_ns="work", process_ns="reviews"):
        self.store = Path(store).resolve(strict=True)
        self.issue = issue
        self.work_ns = work_ns
        self.process_ns = process_ns
        self.cursor = None
        self.view = None
        self.observed = None

    def poll(self, clock=time.monotonic):
        # Match the EDN writer's advisory lock and pin it across all namespaces.
        with Path(str(self.store) + ".lock").open("rb") as lock:
            try:
                fcntl.flock(lock, fcntl.LOCK_SH | fcntl.LOCK_NB)
            except BlockingIOError:
                return "writer_busy"
            digest = hashlib.sha256()
            sidecar = self.store.with_name(self.store.stem + "-log.edn")
            for path in (self.store, sidecar):
                if path.exists():
                    payload = path.read_bytes()
                    digest.update(b"P" + len(payload).to_bytes(8, "big") + payload)
                else:
                    digest.update(b"A")
            cursor = digest.hexdigest()
            if cursor != self.cursor:
                view = project(
                    "offline:" + str(self.store),
                    self.issue,
                    self.work_ns,
                    self.process_ns,
                )
                self.view, self.cursor = view, cursor
            self.observed = clock()
            return "current"

    def frame(self, now, heartbeat=None, ttl=5):
        """Heartbeat is a (sample time, ACPX status) pair on this process clock."""
        age = None if self.observed is None else now - self.observed
        hb_age = None if heartbeat is None else now - heartbeat[0]
        return {
            "observer_age_s": age,
            "acpx_status": heartbeat[1] if heartbeat else "unknown",
            "acpx_sample_age_s": hb_age,
            "heartbeat": (
                "unknown" if hb_age is None else "expired" if hb_age >= ttl else "fresh"
            ),
            "cursor": self.cursor,
            "accepted": self.view,
        }


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("store", type=Path)
    ap.add_argument("issue")
    ap.add_argument("--work-ns", default="work")
    ap.add_argument("--process-ns", default="reviews")
    ap.add_argument("--interval", type=float, default=1)
    ap.add_argument("--once", action="store_true")
    ap.add_argument("--acpx-session")
    ap.add_argument("--acpx-cwd", type=Path, default=Path.cwd())
    ap.add_argument("--heartbeat-ttl", type=float, default=5)
    args = ap.parse_args()
    if not all(math.isfinite(v) and v > 0 for v in (args.interval, args.heartbeat_ttl)):
        ap.error("interval and heartbeat TTL must be finite and positive")
    viewer = Viewer(args.store, args.issue, args.work_ns, args.process_ns)
    heartbeat = None
    while True:
        status = viewer.poll()
        if args.acpx_session:
            report = acpx_status(args.acpx_cwd, args.acpx_session)
            if report != "unknown":
                heartbeat = (time.monotonic(), report)
        print(
            json.dumps(
                {
                    "read": status,
                    **viewer.frame(time.monotonic(), heartbeat, args.heartbeat_ttl),
                }
            ),
            flush=True,
        )
        if args.once:
            break
        time.sleep(args.interval)


if __name__ == "__main__":
    main()
