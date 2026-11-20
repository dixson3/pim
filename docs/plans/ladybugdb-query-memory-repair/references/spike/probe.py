# /// script
# requires-python = ">=3.14"
# dependencies = ["ladybug==0.22.3", "edn-format==0.7.5"]
# ///
"""Isolated architecture probes. Synthetic operations, not a PIM implementation.
Author: James Dixson (dixson3). SPDX-License-Identifier: MIT.
"""

from __future__ import annotations

import argparse
import atexit
import concurrent.futures
import fcntl
import hashlib
import http.server
import json
import os
import shutil
import statistics
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request
import uuid
from collections.abc import Mapping
from contextlib import ExitStack, contextmanager
from pathlib import Path
from typing import Any, cast

import edn_format
import ladybug as lb

BUFFER = 64 * 1024**2
ZERO = "0" * 64
OWNERS = []


@contextmanager
def owner_scope():
    try:
        yield
    finally:
        for owner in list(OWNERS):  # noqa: PERF101 -- stop removes itself from OWNERS.
            owner.stop()


def canonical(obj):
    return json.dumps(obj, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def digest(obj):
    return hashlib.sha256(canonical(obj).encode()).hexdigest()


def rows(conn, query, args=None) -> list[list[Any]]:
    return cast(list[list[Any]], conn.execute(query, args or {}).get_all())


def database(path):
    return lb.Database(str(path), buffer_pool_size=BUFFER, max_num_threads=2)


def record(request, previous):
    body = {
        "version": 1,
        "id": request["id"],
        "previous": previous,
        "payload": canonical(request["op"]),
    }
    return {**body, "digest": digest(body)}


def read_log(path):
    """One compact EDN map per newline. A missing newline is uncommitted tail.

    Newlines in strings are escaped by the EDN serializer. This bounded spike
    uses readline; production needs explicit byte/depth limits and streaming hashes.
    """
    result = []
    previous = ZERO
    with path.open("rb") as stream:
        for number, raw in enumerate(stream, 1):
            if not raw.endswith(b"\n"):
                raise ValueError(f"incomplete_tail:{number}")
            decoded = edn_format.loads(raw.decode())
            if not isinstance(decoded, Mapping):
                raise TypeError(f"invalid_record:{number}")
            value: dict[str, Any] = dict(decoded)
            actual = value.pop("digest")
            if actual != digest(value) or value["previous"] != previous:
                raise ValueError(f"corrupt_record:{number}")
            if value["version"] != 1:
                raise ValueError("unsupported_version")
            value["digest"] = actual
            result.append(value)
            previous = actual
    return result


class Engine:
    def __init__(self, root, option, memory=False):
        self.root = Path(root).resolve()
        self.root.mkdir(parents=True, exist_ok=True)
        self.option = option
        self.guard = threading.Lock()
        self.owner = (self.root / "owner.lock").open("a+b")
        # Lifetime ownership: aliases resolve before locking, and the file is never deleted.
        fcntl.flock(self.owner, fcntl.LOCK_EX | fcntl.LOCK_NB)
        identity = self.root / "store-id"
        if not identity.exists():
            with identity.open("x") as stream:
                stream.write(str(uuid.uuid4()))
                stream.flush()
                os.fsync(stream.fileno())
            directory = os.open(self.root, os.O_RDONLY)
            try:
                os.fsync(directory)
            finally:
                os.close(directory)
        self.store_id = identity.read_text()
        self.instance_nonce = str(uuid.uuid4())
        self.log = self.root / "journal.edn"
        if option == "a" and not self.log.exists():
            with self.log.open("xb") as stream:
                stream.flush()
                os.fsync(stream.fileno())
            fd = os.open(self.root, os.O_RDONLY)
            try:
                os.fsync(fd)
            finally:
                os.close(fd)
        events = read_log(self.log) if option == "a" else []
        self.db = database(":memory:" if memory else self.root / "graph.lbug")
        conn = lb.Connection(self.db)
        for sql in [
            "CREATE NODE TABLE IF NOT EXISTS Entity(id STRING PRIMARY KEY, owner STRING, value INT64)",
            "CREATE REL TABLE IF NOT EXISTS Link(FROM Entity TO Entity, eid STRING)",
            "CREATE NODE TABLE IF NOT EXISTS Commit(id STRING PRIMARY KEY, seq INT64, digest STRING, payload STRING)",
        ]:
            rows(conn, sql)
        committed = rows(
            conn, "MATCH (c:Commit) RETURN c.id,c.seq,c.digest,c.payload ORDER BY c.seq"
        )
        self.sequence = len(committed)
        self.head = committed[-1][2] if committed else ZERO
        if option == "a":
            expected = [
                [v["id"], i + 1, v["digest"], v["payload"]]
                for i, v in enumerate(events)
            ]
            if committed != expected[: len(committed)]:
                raise ValueError("projection_prefix_mismatch")
            for value in events[len(committed) :]:
                self.apply_record(conn, value)
        conn.close()

    def apply_graph(self, conn, op):
        for name in op.get("creates", []):
            rows(conn, "CREATE (:Entity {id:$id,owner:'',value:0})", {"id": name})
        for edge_id, source, target in op.get("edges", []):
            rows(
                conn,
                "MATCH (a:Entity {id:$a}),(b:Entity {id:$b}) CREATE (a)-[:Link {eid:$id}]->(b)",
                {"a": source, "b": target, "id": edge_id},
            )
        for name in op.get("increments", []):
            rows(conn, "MATCH (n:Entity {id:$id}) SET n.value=n.value+1", {"id": name})
        if "claim" in op:
            rows(
                conn,
                "MATCH (n:Entity {id:$id}) SET n.owner=$owner",
                {"id": op["claim"], "owner": op["owner"]},
            )

    def validate(self, conn, op):
        existing = {r[0] for r in rows(conn, "MATCH (n:Entity) RETURN n.id")}
        creates = op.get("creates", [])
        if len(set(creates)) != len(creates) or existing.intersection(creates):
            raise ValueError("duplicate_entity")
        known = existing.union(creates)
        if any(x not in known for x in op.get("increments", [])):
            raise ValueError("missing_entity")
        if any(a not in known or b not in known for _, a, b in op.get("edges", [])):
            raise ValueError("missing_endpoint")
        if "claim" in op:
            state = rows(
                conn, "MATCH (n:Entity {id:$id}) RETURN n.owner", {"id": op["claim"]}
            )
            if not state or state[0][0]:
                raise ValueError("already_claimed")

    def apply_record(self, conn, value):
        rows(conn, "BEGIN TRANSACTION")
        try:
            self.apply_graph(conn, json.loads(value["payload"]))
            rows(
                conn,
                "CREATE (:Commit {id:$id,seq:$seq,digest:$digest,payload:$payload})",
                {
                    "id": value["id"],
                    "seq": self.sequence + 1,
                    "digest": value["digest"],
                    "payload": value["payload"],
                },
            )
            rows(conn, "COMMIT")
        except Exception:
            rows(conn, "ROLLBACK")
            raise
        self.sequence += 1
        self.head = value["digest"]

    def write(self, request):
        with self.guard:
            conn = lb.Connection(self.db)
            try:
                old = rows(
                    conn,
                    "MATCH (c:Commit {id:$id}) RETURN c.payload",
                    {"id": request["id"]},
                )
                if old:
                    if old[0][0] != canonical(request["op"]):
                        raise ValueError("request_id_conflict")
                    return {"status": "duplicate"}
                self.validate(conn, request["op"])
                value = record(request, self.head)
                fault = request.get("fault")
                if self.option == "a":
                    encoded = (edn_format.dumps(value) + "\n").encode()
                    with self.log.open("ab", buffering=0) as stream:
                        if fault == "partial":
                            stream.write(encoded[: len(encoded) // 2])
                            os.fsync(stream.fileno())
                            os._exit(71)
                        stream.write(encoded)
                        os.fsync(stream.fileno())
                    if fault == "after_authority":
                        os._exit(72)
                    try:
                        self.apply_record(conn, value)
                    except (RuntimeError, ValueError):
                        # Fail closed: no subsequent writes on a stale cache.
                        os._exit(74)
                else:
                    if fault == "before_commit":
                        rows(conn, "BEGIN TRANSACTION")
                        self.apply_graph(conn, request["op"])
                        rows(
                            conn,
                            "CREATE (:Commit {id:$id,seq:$seq,digest:$digest,payload:$payload})",
                            {
                                "id": value["id"],
                                "seq": self.sequence + 1,
                                "digest": value["digest"],
                                "payload": value["payload"],
                            },
                        )
                        os._exit(73)
                    self.apply_record(conn, value)
                    if fault == "after_authority":
                        os._exit(72)
                return {"status": "committed", "head": self.head}
            finally:
                conn.close()

    def snapshot(self):
        conn = lb.Connection(self.db)
        try:
            rows(conn, "BEGIN TRANSACTION READ ONLY")
            result = {
                "nodes": rows(
                    conn, "MATCH (n:Entity) RETURN n.id,n.owner,n.value ORDER BY n.id"
                ),
                "edges": rows(
                    conn,
                    "MATCH (a:Entity)-[r:Link]->(b:Entity) RETURN r.eid,a.id,b.id ORDER BY r.eid",
                ),
                "commits": rows(
                    conn, "MATCH (c:Commit) RETURN c.id,c.payload ORDER BY c.seq"
                ),
            }
            rows(conn, "COMMIT")
            return result
        finally:
            conn.close()

    def close(self):
        self.db.close()
        self.owner.close()


def serve(args):
    engine = Engine(args.root, args.option, args.memory)

    class Handler(http.server.BaseHTTPRequestHandler):
        def log_message(self, format, *args):
            pass

        def do_POST(self):
            try:
                request = json.loads(
                    self.rfile.read(int(self.headers["Content-Length"]))
                )
                if request.get("health"):
                    result = {
                        "root": str(engine.root),
                        "store_id": engine.store_id,
                        "nonce": engine.instance_nonce,
                        "pid": os.getpid(),
                    }
                else:
                    result = (
                        engine.snapshot()
                        if request.get("read")
                        else engine.write(request)
                    )
                status = 200
            except ValueError as error:
                result, status = {"error": str(error)}, 409
            except RuntimeError as error:
                result, status = {"error": repr(error)}, 500
            encoded = canonical(result).encode()
            self.send_response(status)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(encoded)))
            self.end_headers()
            self.wfile.write(encoded)

    class Server(http.server.ThreadingHTTPServer):
        request_queue_size = 128

    server = Server(("127.0.0.1", 0), Handler)
    # Loopback HTTP is a test transport, not a production authentication design.
    print(
        canonical(
            {
                "port": server.server_port,
                "pid": os.getpid(),
                "root": str(engine.root),
                "store_id": engine.store_id,
                "nonce": engine.instance_nonce,
            }
        ),
        flush=True,
    )
    server.serve_forever()


def request(port, body):
    start = time.perf_counter()
    req = urllib.request.Request(
        f"http://127.0.0.1:{port}/",
        canonical(body).encode(),
        {"Content-Type": "application/json"},
    )
    try:
        with urllib.request.urlopen(req, timeout=30) as response:
            result = json.load(response)
    except urllib.error.HTTPError as error:
        result = json.load(error)
    return result, (time.perf_counter() - start) * 1000


class Owner:
    def __init__(self, root, option, memory=False):
        cmd = [sys.executable, __file__, "serve", str(root), "--option", option]
        if memory:
            cmd.append("--memory")
        self.resources = ExitStack()
        self.stderr = self.resources.enter_context(
            tempfile.TemporaryFile(mode="w+")  # noqa: SIM115 -- ExitStack owns lifetime.
        )
        self.proc = subprocess.Popen(
            cmd, stdout=subprocess.PIPE, stderr=self.stderr, text=True
        )
        OWNERS.append(self)
        # Startup produces one line; process failure produces EOF.
        assert self.proc.stdout is not None
        line = self.proc.stdout.readline()
        atexit.register(self.stop)
        if not line:
            self.proc.wait(timeout=30)
            self.stderr.seek(0)
            error = self.stderr.read()
            self.stop()
            raise RuntimeError(error)
        self.ready = json.loads(line)
        self.port = self.ready["port"]

    def stop(self):
        if self.proc.poll() is None:
            self.proc.terminate()
        self.proc.wait(timeout=30)
        assert self.proc.stdout is not None
        self.proc.stdout.close()
        if not self.stderr.closed:
            self.stderr.seek(0)
            errors = self.stderr.read()
            if errors and self.proc.returncode not in (1,):
                print(f"owner {self.proc.pid} stderr: {errors}", file=sys.stderr)
        self.resources.close()
        if self in OWNERS:
            OWNERS.remove(self)
        atexit.unregister(self.stop)

    def detach(self):
        assert self.proc.stdout is not None
        self.proc.stdout.close()
        self.resources.close()
        OWNERS.remove(self)
        atexit.unregister(self.stop)


def clients(port, prefix, count=8, writes=10):
    processes = [
        subprocess.Popen(
            [
                sys.executable,
                __file__,
                "client",
                str(port),
                "--prefix",
                f"{prefix}-{i}",
                "--writes",
                str(writes),
            ],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        for i in range(count)
    ]
    reports = []
    for proc in processes:
        stdout, stderr = proc.communicate(timeout=120)
        assert proc.returncode == 0, stderr
        reports.append(json.loads(stdout))
    return reports


def client(args):
    latency = []
    reads = 0
    for i in range(args.writes):
        result, ms = request(
            args.port, {"id": f"{args.prefix}-{i}", "op": {"increments": ["counter"]}}
        )
        assert result["status"] == "committed", result
        latency.append(ms)
        state, _ = request(args.port, {"read": True})
        assert "nodes" in state, state
        # Every increment must have its corresponding journal commit in the SAME snapshot.
        counter = next(row[2] for row in state["nodes"] if row[0] == "counter")
        increments = sum(
            json.loads(row[1]).get("increments", []).count("counter")
            for row in state["commits"]
        )
        assert counter == increments, (counter, increments)
        reads += 1
    print(canonical({"latency_ms": latency, "consistent_reads": reads}))


def kill_request(owner, body):
    try:
        request(owner.port, body)
    except (OSError, ConnectionError):
        pass
    owner.proc.wait(timeout=30)
    code = owner.proc.returncode
    owner.stop()
    return code


def recover_tail(path):
    """Explicit operator-equivalent repair on scratch data, never automatic."""
    raw = path.read_bytes()
    cutoff = raw.rfind(b"\n") + 1
    evidence = path.with_suffix(".incomplete-evidence")
    with evidence.open("xb") as stream:
        stream.write(raw[cutoff:])
        stream.flush()
        os.fsync(stream.fileno())
    directory = os.open(path.parent, os.O_RDONLY)
    try:
        os.fsync(directory)
    finally:
        os.close(directory)
    assert evidence.read_bytes() == raw[cutoff:]
    with path.open("r+b") as stream:
        stream.truncate(cutoff)
        stream.flush()
        os.fsync(stream.fileno())
    return len(raw) - cutoff


def direct_open(args):
    try:
        db = lb.Database(
            args.root,
            read_only=args.read_only,
            buffer_pool_size=BUFFER,
            max_num_threads=2,
        )
        conn = lb.Connection(db)
        observed = rows(conn, "MATCH (n:Entity) RETURN count(n)")
        conn.close()
        db.close()
        print(canonical({"opened": True, "observed_nodes": observed}))
    except RuntimeError as error:
        print(canonical({"opened": False, "error": str(error)}))


def run(args):
    results = {
        "version": lb.__version__,
        "python": sys.version.split()[0],
        "buffer_pool_bytes_per_db": BUFFER,
        "engine_threads": 2,
        "checks": {},
        "timings": {},
    }
    check = results["checks"]
    with (
        tempfile.TemporaryDirectory(prefix="pim-ladybug-spike-") as scratch,
        owner_scope(),
    ):
        root = Path(scratch)
        snapshots = {}
        for option in ("a", "b"):
            print(f"running option {option}", file=sys.stderr, flush=True)
            store = root / option
            owner = Owner(store, option)
            request(
                owner.port,
                {
                    "id": "init",
                    "op": {
                        "creates": ["counter", "task", "a", "b", "c"],
                        "edges": [["ab", "a", "b"], ["bc", "b", "c"]],
                    },
                },
            )
            # 8 independent client processes, each with interleaved writes and snapshot reads.
            reports = clients(owner.port, "worker")
            latencies = sorted(t for r in reports for t in r["latency_ms"])
            results["timings"][option] = {
                "writes": len(latencies),
                "p50_ms": statistics.median(latencies),
                "p95_ms": latencies[int(len(latencies) * 0.95) - 1],
            }
            state, _ = request(owner.port, {"read": True})
            assert next(n[2] for n in state["nodes"] if n[0] == "counter") == 80
            check[f"{option}_8_processes_no_lost_updates"] = True
            check[f"{option}_atomic_reader_snapshots"] = sum(
                r["consistent_reads"] for r in reports
            )
            with concurrent.futures.ThreadPoolExecutor(max_workers=12) as pool:
                claims = list(
                    pool.map(
                        lambda i, port=owner.port: request(
                            port,
                            {
                                "id": f"claim-{i}",
                                "op": {"claim": "task", "owner": str(i)},
                            },
                        )[0],
                        range(12),
                    )
                )
            assert sum(c.get("status") == "committed" for c in claims) == 1, claims
            check[f"{option}_12_claimers_one_winner"] = True
            replay = request(
                owner.port, {"id": "worker-0-0", "op": {"increments": ["counter"]}}
            )[0]
            assert replay["status"] == "duplicate"
            conflict = request(
                owner.port, {"id": "worker-0-0", "op": {"creates": ["wrong"]}}
            )[0]
            assert conflict["error"] == "request_id_conflict"
            check[f"{option}_idempotency_and_conflict"] = True
            # Invalid batch must append nothing, including an earlier valid create.
            before = request(owner.port, {"read": True})[0]
            invalid = request(
                owner.port,
                {
                    "id": "bad-batch",
                    "op": {"creates": ["new"], "edges": [["bad", "new", "absent"]]},
                },
            )[0]
            after = request(owner.port, {"read": True})[0]
            assert invalid["error"] == "missing_endpoint" and before == after
            check[f"{option}_invalid_batch_unchanged"] = True
            alias = root / f"{option}-worktree-alias"
            alias.symlink_to(store, target_is_directory=True)
            try:
                other = Owner(alias, option)
            except RuntimeError as error:
                assert "BlockingIOError" in str(error), str(error)
                check[f"{option}_alias_duplicate_owner_refused"] = True
            else:
                other.stop()
                raise AssertionError("second owner unexpectedly admitted")
            for readonly in (False, True):
                command = [
                    sys.executable,
                    __file__,
                    "direct",
                    str(store / "graph.lbug"),
                ]
                if readonly:
                    command.append("--read-only")
                probe = json.loads(
                    subprocess.check_output(command, text=True, timeout=30)
                )
                # Record actual behavior, including docs/runtime differences; never write.
                check[
                    f"{option}_direct_{'reader' if readonly else 'writer'}_while_owned"
                ] = probe
            owner.stop()
            start = time.perf_counter()
            owner = Owner(store, option)
            assert request(owner.port, {"read": True})[0] == after
            results["timings"][option]["restart_ms"] = (
                time.perf_counter() - start
            ) * 1000
            check[f"{option}_restart_equal"] = True
            # Durable commit without acknowledgement: restart + retry must not duplicate.
            crash = {
                "id": "crash-committed",
                "op": {"increments": ["counter"]},
                "fault": "after_authority",
            }
            assert kill_request(owner, crash) == 72
            owner = Owner(store, option)
            assert (
                request(owner.port, {"id": crash["id"], "op": crash["op"]})[0]["status"]
                == "duplicate"
            )
            state = request(owner.port, {"read": True})[0]
            assert next(n[2] for n in state["nodes"] if n[0] == "counter") == 81
            check[f"{option}_committed_crash_replay_and_retry"] = True
            if option == "b":
                assert (
                    kill_request(
                        owner,
                        {
                            "id": "crash-uncommitted",
                            "op": {"increments": ["counter"]},
                            "fault": "before_commit",
                        },
                    )
                    == 73
                )
                owner = Owner(store, option)
                assert request(owner.port, {"read": True})[0] == state
                check["b_uncommitted_process_death_rolls_back"] = True
            else:
                assert (
                    kill_request(
                        owner,
                        {"id": "torn", "op": {"creates": ["torn"]}, "fault": "partial"},
                    )
                    == 71
                )
                try:
                    Owner(store, option)
                except RuntimeError as error:
                    assert "incomplete_tail" in str(error)
                else:
                    raise AssertionError("torn tail was silently accepted")
                check["a_torn_tail_refused"] = True
                check["a_explicit_tail_recovery_preserved_bytes"] = recover_tail(
                    store / "journal.edn"
                )
                owner = Owner(store, option)
                assert request(owner.port, {"read": True})[0] == state
                check["a_explicit_tail_recovery_equal"] = True
            snapshots[option] = request(owner.port, {"read": True})[0]
            owner.stop()
            if option == "a":
                # Rebuild a persistent projection from the sole EDN authority.
                rebuilt = root / "rebuilt"
                rebuilt.mkdir()
                shutil.copy2(store / "journal.edn", rebuilt / "journal.edn")
                start = time.perf_counter()
                rebuilt_owner = Owner(rebuilt, "a")
                assert (
                    request(rebuilt_owner.port, {"read": True})[0] == snapshots[option]
                )
                results["timings"]["a"]["full_rebuild_ms"] = (
                    time.perf_counter() - start
                ) * 1000
                rebuilt_owner.stop()
                memory_owner = Owner(rebuilt, "a", True)
                assert (
                    request(memory_owner.port, {"read": True})[0] == snapshots[option]
                )
                memory_owner.stop()
                check["a_persistent_and_memory_rebuild_equal"] = True
                damaged = root / "damaged"
                damaged.mkdir()
                raw = (
                    (store / "journal.edn")
                    .read_bytes()
                    .replace(b"counter", b"COUNTER", 1)
                )
                (damaged / "journal.edn").write_bytes(raw)
                try:
                    Owner(damaged, "a")
                except RuntimeError as error:
                    assert "corrupt_record" in str(error)
                else:
                    raise AssertionError("corrupt log accepted")
                assert (damaged / "journal.edn").read_bytes() == raw
                check["a_interior_corruption_refused_unchanged"] = True
        # Independent repos/owners, concurrent activity, and one owner's death.
        first = Owner(root / "repo-one", "a")
        second = Owner(root / "repo-two", "b")
        for owner in (first, second):
            request(owner.port, {"id": "init", "op": {"creates": ["counter"]}})
        with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
            futures = [
                pool.submit(clients, owner.port, "repo", 4, 5)
                for owner in (first, second)
            ]
            for future in futures:
                future.result()
        for owner in (first, second):
            assert request(owner.port, {"read": True})[0]["nodes"] == [
                ["counter", "", 20]
            ]
        first.proc.kill()
        first.stop()
        assert (
            request(second.port, {"id": "survives", "op": {"increments": ["counter"]}})[
                0
            ]["status"]
            == "committed"
        )
        second.stop()
        check["two_independent_repos_concurrent_and_failure_isolated"] = True
        # Query parity on a synthetic 1000-node chain; journal population is one batch.
        graph = root / "query"
        engine = Engine(graph, "b")
        start = time.perf_counter()
        engine.write(
            {
                "id": "chain",
                "op": {
                    "creates": [str(i) for i in range(1000)],
                    "edges": [[str(i), str(i), str(i + 1)] for i in range(999)],
                },
            }
        )
        results["timings"]["chain_1000_write_ms"] = (time.perf_counter() - start) * 1000
        conn = lb.Connection(engine.db)
        start = time.perf_counter()
        reachable = rows(
            conn,
            "MATCH (:Entity {id:'0'})-[:Link*1..5]->(n:Entity) RETURN DISTINCT n.id ORDER BY n.id",
        )
        results["timings"]["chain_5_hop_ms"] = (time.perf_counter() - start) * 1000
        assert reachable == [[str(i)] for i in range(1, 6)], reachable
        # Force a database statement failure after a graph mutation in the same transaction.
        before = engine.snapshot()
        try:
            rows(conn, "BEGIN TRANSACTION")
            rows(conn, "CREATE (:Entity {id:'rollback',owner:'',value:0})")
            rows(conn, "CREATE (:Entity {id:'0',owner:'',value:0})")
        except RuntimeError as error:
            check["native_constraint_failure"] = str(error)
            try:
                rows(conn, "ROLLBACK")
            except RuntimeError as rollback_error:
                assert "No active transaction" in str(rollback_error)
                check["native_statement_error_auto_rollback"] = True
        else:
            raise AssertionError("duplicate primary key did not fail")
        assert engine.snapshot() == before
        check["native_transaction_rollback"] = True
        check["cypher_five_hop_reference_parity"] = True
        conn.close()
        engine.close()
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(results, indent=2) + "\n")
    print(
        canonical(
            {
                "checks": len(check),
                "receipt": str(args.out),
                "timings": results["timings"],
            }
        )
    )


def main():
    parser = argparse.ArgumentParser()
    sub = parser.add_subparsers(dest="mode", required=True)
    server = sub.add_parser("serve")
    server.add_argument("root")
    server.add_argument("--option", choices=["a", "b"], required=True)
    server.add_argument("--memory", action="store_true")
    worker = sub.add_parser("client")
    worker.add_argument("port", type=int)
    worker.add_argument("--prefix", required=True)
    worker.add_argument("--writes", type=int, default=10)
    direct = sub.add_parser("direct")
    direct.add_argument("root")
    direct.add_argument("--read-only", action="store_true")
    test = sub.add_parser("run")
    test.add_argument(
        "--out", type=Path, default=Path(__file__).parent / "receipts/python.json"
    )
    args = parser.parse_args()
    {"serve": serve, "client": client, "direct": direct_open, "run": run}[args.mode](
        args
    )


if __name__ == "__main__":
    main()
