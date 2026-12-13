"""The consumer-contract parity fixture through the Python binding (ADR 0020).

Author: James Dixson (dixson3). License: MIT.

`docs/contract/parity.scenario.json` is driven with the `pim.Pim` API that
Momotron uses on Ladybug and EDN. At each disconnect the handles are released
and a Ladybug owner is killed. The recorded answers must equal
`docs/contract/parity.expected.json`, the transcript the CLI driver
(`crates/pim-cli/tests/parity_cli.rs`) produces from separate processes.
"""

from __future__ import annotations

import json
import os
import shutil
import signal
import subprocess
import time
from pathlib import Path
from typing import Any

import pim
import pytest
from pim import Pim, PimError

ROOT = Path(__file__).resolve().parents[3]
SCENARIO = json.loads((ROOT / "docs/contract/parity.scenario.json").read_text())
EXPECTED = json.loads((ROOT / "docs/contract/parity.expected.json").read_text())
CLI = ROOT / "target" / "debug" / "pim"


def get(v: Any, path: str) -> Any:
    """`a.b.0.c`; `*` maps over an array, `#` is an array's length."""

    def walk(v: Any, parts: list[str]) -> Any:
        if not parts:
            return v
        p, rest = parts[0], parts[1:]
        if p == "*":
            return [walk(x, rest) for x in (v if isinstance(v, list) else [])]
        if p == "#":
            return len(v) if isinstance(v, list) else 0
        if p.isdigit():
            return walk(v[int(p)] if isinstance(v, list) and int(p) < len(v) else None, rest)
        return walk(v.get(p) if isinstance(v, dict) else None, rest)

    return walk(v, path.split("."))


def subst(s: str, vars: dict[str, str]) -> str:
    for k, v in vars.items():
        s = s.replace("${" + k + "}", v)
    return s


class Driver:
    def __init__(self, tmp: Path, backend: str, store_path: Path) -> None:
        self.tmp = tmp
        self.backend = backend
        self.store_dir = store_path
        self.store = f"{backend}:{store_path}"
        self.handles: dict[str, Pim] = {}

    def handle(self, ns: str) -> Pim:
        if ns not in self.handles:
            if self.backend == "edn":
                # Namespace handles share one file lock. Release it before switching.
                self.close()
            self.handles[ns] = Pim(self.store, ns, actor="lead", create=self.backend != "offline", cwd=self.tmp)
        return self.handles[ns]

    def close(self) -> None:
        # The driver owns all references to its native handles.
        self.handles.clear()

    def disconnect(self) -> None:
        self.close()
        if self.backend == "edn":
            return
        owner = Path(pim.__file__).parent / "pim-owner"
        out = subprocess.run([str(owner), "status", "--store-dir", str(self.store_dir)], capture_output=True, text=True)
        pid = json.loads(out.stdout)["data"]["endpoint"]["pid"]
        os.kill(pid, signal.SIGKILL)
        for _ in range(200):
            try:
                os.kill(pid, 0)
            except ProcessLookupError:
                return
            time.sleep(0.025)
        raise AssertionError(f"owner {pid} did not exit")

    def call(self, step: dict, vars: dict[str, str]) -> tuple[bool, Any]:
        s = lambda k: subst(step.get(k, ""), vars)  # noqa: E731
        op = step["op"]
        try:
            if op == "init":
                return True, self.handle(s("ns")).init(str(self.tmp), s("app"))
            if op == "capabilities":
                return True, pim.capabilities(require_contract=step.get("require_contract"), require=step.get("require"))
            if op == "mount":
                return True, self.handle(s("ns")).graph_mount({"file": s("file"), "as": s("as")})
            if op == "guard":
                h = self.handle(s("ns"))
                if step["sub"] == "enable":
                    return True, h.guard_enable(s("id"))
                if step["sub"] == "seal":
                    return True, h.guard_seal(s("id"), step.get("hooks", []), plan=step.get("plan"))
                return True, h.guard_show(s("id"))
            if op == "node_show":
                return True, self.handle(s("ns")).node_show({"id": s("id")})
            if op == "cmd":
                args = {a[0]: subst(a[1], vars) if isinstance(a[1], str) else a[1] for a in step.get("args", [])}
                return True, self.handle(s("ns")).run(step["command"], args, by=step.get("by"))
        except PimError as e:
            return False, {"code": e.code, "message": e.message, "details": e.details}
        raise AssertionError(f"unknown op {op}")

    def run_snapshot(self, step: dict, vars: dict[str, str]) -> Any:
        if "unchanged_run" in step:
            args = {"op": "show", "target": subst(step["unchanged_run"], vars)}
            return self.handle(step["ns"]).run("run", args)
        return None

    def drive(self, steps: list[dict], vars: dict[str, str]) -> list[dict]:
        transcript = []
        for step in steps:
            name = step["name"]
            if step["op"] == "disconnect":
                self.disconnect()
                transcript.append({"name": name, "ok": True})
                continue
            before = self.run_snapshot(step, vars)
            ok, v = self.call(step, vars)
            assert before == self.run_snapshot(step, vars), f"{name}: run state changed"
            if "error" in step:
                assert not ok, f"{name}: expected {step['error']}, got {v}"
                if isinstance(step["error"], dict):
                    error = {"code": v["code"], "details": v["details"]}
                    assert error == step["error"], f"{name}: {v}"
                    transcript.append({"name": name, "ok": False, "error": error})
                    continue
                assert step["error"] in v["message"], f"{name}: {v}"
                transcript.append({"name": name, "ok": False, "code": v["code"], "error": step["error"]})
                continue
            assert ok, f"{name}: {v}"
            for k, path in step.get("save", {}).items():
                vars[k] = get(v, path)
                assert isinstance(vars[k], str), f"{name}: {path} is {vars[k]!r}"
            for path, want in step.get("expect", {}).items():
                assert get(v, path) == subst(want, vars), f"{name}: {path}"
            values = {p: get(v, p) for p in step.get("record", [])}
            transcript.append({"name": name, "ok": True, "values": values})
        return transcript


@pytest.mark.parametrize("backend", ["ladybug", "edn"])
def test_parity_scenario_matches_the_cli_transcript(tmp_path: Path, backend: str) -> None:
    shutil.copy(ROOT / SCENARIO["definition"], tmp_path / "rounds.edn")
    source = tmp_path / ("store.edn" if backend == "edn" else "store")
    d = Driver(tmp_path, backend, source)
    vars: dict[str, str] = {}
    steps = d.drive(SCENARIO["steps"], vars)
    queries = d.drive(SCENARIO["queries"], vars)
    assert steps + queries == EXPECTED
    d.close()
    if backend == "edn":
        offline = Driver(tmp_path, "offline", source)
        assert offline.drive(SCENARIO["queries"], vars.copy()) == queries
        offline.close()


def test_capability_manifest_is_identical_to_the_cli() -> None:
    py = pim.capabilities()
    assert py["contract"] == {"name": "pim-plan-contract", "version": 3, "compatible": [3]}
    assert py["contract"]["version"] == pim.CONTRACT_VERSION
    for refused in (1, 2, 4):
        with pytest.raises(PimError) as ei:
            pim.require_contract(refused, ["guarded_close"])
        assert ei.value.code == "unsupported" and "contract_unsupported" in ei.value.message
    assert pim.require_contract(capabilities_=["guarded_close", "attempt_identity@1"])["sha256"] == py["sha256"]
    # Build the CLI here: the test fails rather than skips without it.
    subprocess.run(["cargo", "build", "-q", "-p", "pim-cli"], cwd=ROOT, check=True)
    assert CLI.is_file(), f"pim CLI not found at {CLI}"
    out = subprocess.run([str(CLI), "--json", "capabilities"], capture_output=True, text=True, check=True)
    assert json.loads(out.stdout)["data"] == py


@pytest.mark.parametrize("backend", ["ladybug", "edn"])
def test_result_digest_matches_the_recorded_ack(tmp_path: Path, backend: str) -> None:
    shutil.copy(ROOT / SCENARIO["definition"], tmp_path / "rounds.edn")
    store_path = tmp_path / ("store.edn" if backend == "edn" else "store")
    p = Pim(f"{backend}:{store_path}", "reviews", actor="w", create=True, cwd=tmp_path)
    p.graph_mount({"file": "rounds.edn", "as": "rv"})
    run = p.run("run", {"op": "start", "target": "rv#round"})["run"]
    occ = f"{run}:rv#round/review"
    attempt = p.run("run", {"op": "claim", "target": occ})["attempt"]
    digest = pim.result_digest("complete", {"verdict": "accept"})
    with pytest.raises(PimError) as ei:
        p.run_complete(occ, attempt=attempt, outputs={"verdict": "accept"}, result_sha256="0" * 64)
    assert "result_digest_mismatch" in ei.value.message
    assert ei.value.code == "invalid_args"
    assert ei.value.details == {"contract_code": "result_digest_mismatch"}
    with pytest.raises(PimError) as ei:
        p.run("run", {"op": "claim", "target": occ})
    assert ei.value.code == "conflict" and ei.value.details == {}, "a claim is outside the attempt contract"
    first = p.run_complete(occ, attempt=attempt, outputs={"verdict": "accept"}, result_sha256=digest)
    assert first["ack"]["result_sha256"] == digest and first["replayed"] is False
    again = p.run_complete(occ, attempt=attempt, outputs={"verdict": "accept"})
    assert again["replayed"] is True and again["ack"] == first["ack"]
    assert p.last_command() is None, "a replay commits nothing"
    with pytest.raises(PimError) as ei:
        p.run_fail(occ, attempt=attempt, reason="late")
    assert ei.value.code == "conflict" and "result_conflict" in ei.value.message
    assert ei.value.details == {"contract_code": "result_conflict"}
    with pytest.raises(PimError) as ei:
        p.run("run", {"op": "fail", "target": occ, "reason": "late"})
    assert ei.value.code == "conflict" and "not_running" not in ei.value.message
    assert ei.value.details == {"contract_code": "not_running"}
