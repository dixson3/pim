# /// script
# requires-python = ">=3.14"
# dependencies = ["ladybug==0.22.3", "edn-format==0.7.5"]
# ///
"""Investigate independent readers and simultaneous owner startup on scratch stores.
Author: James Dixson (dixson3). SPDX-License-Identifier: MIT.
"""

import concurrent.futures
import json
import subprocess
import sys
import tempfile
from pathlib import Path

import ladybug as lb
from probe import BUFFER, Owner, canonical, owner_scope, request, rows


def watch(path):
    db = lb.Database(path, read_only=True, buffer_pool_size=BUFFER, max_num_threads=2)
    conn = lb.Connection(db)
    sql = "MATCH (n:Entity {id:'counter'}) RETURN n.value"
    print(canonical({"before": rows(conn, sql)}), flush=True)
    sys.stdin.readline()
    print(canonical({"after": rows(conn, sql)}), flush=True)
    conn.close()
    db.close()


def main():
    if len(sys.argv) > 1:
        watch(sys.argv[1])
        return
    result = {"version": lb.__version__, "checks": {}}
    with (
        tempfile.TemporaryDirectory(prefix="pim-owner-boundary-") as scratch,
        owner_scope(),
    ):
        root = Path(scratch)
        for option in ("a", "b"):
            store = root / option
            owner = Owner(store, option)
            request(owner.port, {"id": "init", "op": {"creates": ["counter"]}})
            with subprocess.Popen(
                [sys.executable, __file__, str(store / "graph.lbug")],
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
            ) as observer:
                assert observer.stdout is not None and observer.stdin is not None
                first = json.loads(observer.stdout.readline())
                assert (
                    request(
                        owner.port, {"id": "advance", "op": {"increments": ["counter"]}}
                    )[0]["status"]
                    == "committed"
                )
                observed_owner = request(owner.port, {"read": True})[0]["nodes"]
                observer.stdin.write("continue\n")
                observer.stdin.flush()
                second = json.loads(observer.stdout.readline())
                observer.wait(timeout=30)
                assert observer.returncode == 0
                result["checks"][f"{option}_independent_reader"] = {
                    **first,
                    **second,
                    "owner": observed_owner,
                }
            owner.stop()
        # Eight simultaneous contenders for the SAME canonical path; only one may own it.
        store = root / "startup-race"

        def start():
            try:
                return Owner(store, "b")
            except RuntimeError as error:
                assert "BlockingIOError" in str(error), str(error)
                return None

        with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
            attempts = list(pool.map(lambda _: start(), range(8)))
        winners = [item for item in attempts if item is not None]
        assert len(winners) == 1, len(winners)
        result["checks"]["eight_startup_contenders_one_owner"] = True
        winner = winners[0]
        request(winner.port, {"id": "init", "op": {"creates": ["counter"]}})
        winner.proc.kill()
        winner.stop()
        replacement = Owner(store, "b")
        assert request(replacement.port, {"read": True})[0]["nodes"] == [
            ["counter", "", 0]
        ]
        replacement.stop()
        result["checks"]["killed_owner_lock_released_and_reopened"] = True
    output = Path(__file__).parent / "receipts/owner-boundary.json"
    output.write_text(json.dumps(result, indent=2) + "\n")
    print(canonical(result))


if __name__ == "__main__":
    main()
