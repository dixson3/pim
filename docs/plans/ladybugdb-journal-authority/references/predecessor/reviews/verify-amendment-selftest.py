# Copyright (c) 2026 James Dixson. MIT License.
"""Synthetic approval/verification checks; never resolve a real Momotron gate."""

import hashlib
import importlib.util
import json
import subprocess
import sys
import tempfile
from pathlib import Path
from unittest.mock import patch

sys.dont_write_bytecode = True
bundle = Path(__file__).resolve().parents[1]
script = bundle / "plan-assets/verify.py"
spec = importlib.util.spec_from_file_location("amendment_verify", script)
assert spec is not None and spec.loader is not None
verify = importlib.util.module_from_spec(spec)
spec.loader.exec_module(verify)
results = []
new_limits = (
    "recovery_completion_ms",
    "recovery_peak_rss_mib",
    "recovery_temp_disk_mib",
    "retained_backup_disk_mib",
)
cases = [
    "approved",
    "reject",
    "changed-design",
    "changed-budget",
    "command-failure",
    "timeout",
    "nonfinite",
    "proof-failure",
] + ["missing-" + k for k in new_limits]
with tempfile.TemporaryDirectory(prefix="wal-amendment-test-") as temp:
    root = Path(temp)
    repo = root / "repo"
    evidence = repo / ".repair-evidence"
    evidence.mkdir(parents=True)
    native = root / "synthetic-bundle"
    (native / "execution").mkdir(parents=True)
    for case in cases:
        budget: dict[str, object] = dict.fromkeys(verify.LIMITS, 1)
        budget.update(
            schema_version=1,
            fixture_nodes=10000,
            fixture_edges=20000,
            supported_command_mutations=500,
            fixture_sha256="a" * 64,
            baseline_source_sha256="b" * 64,
            measurement_contract_sha256="c" * 64,
        )
        if case.startswith("missing-"):
            del budget[case.removeprefix("missing-")]
        if case == "nonfinite":
            budget["recovery_completion_ms"] = float("inf")
        budget_path = evidence / "repair-budget.json"
        design_path = evidence / "repair-decision.md"
        budget_path.write_text(json.dumps(budget))
        design_path.write_text("Synthetic protocol only.\n")
        hashes = {
            "budget_sha256": hashlib.sha256(budget_path.read_bytes()).hexdigest(),
            "design_sha256": hashlib.sha256(design_path.read_bytes()).hexdigest(),
        }
        gate = {
            "actor": "synthetic-operator",
            "outcome": "reject" if case == "reject" else "approve",
            "evidence": json.dumps(hashes),
        }
        (native / "execution/state.json").write_text(
            json.dumps(
                {"runs": {"test": {"nodes": {"resource-decision": {"gate": gate}}}}}
            )
        )
        if case == "changed-design":
            design_path.write_text("Unapproved changed protocol.\n")
        if case == "changed-budget":
            budget_path.write_text(budget_path.read_text() + " ")
        attempt = root / case
        attempt.mkdir()
        packet = attempt / "packet.json"
        packet.write_text(
            json.dumps(
                {
                    "bindings": {"repo": str(repo)},
                    "bundle": str(native),
                    "run": "test",
                    "artifact_dir": str(attempt / "artifacts"),
                    "result_path": str(attempt / "result.json"),
                }
            )
        )
        calls = []

        def fake_run(argv, case=case, calls=calls, **kwargs):
            calls.append(argv)
            if case == "timeout":
                kwargs["stdout"].write("Partial diagnostic output.\n")
                raise subprocess.TimeoutExpired(argv, 1)
            code = (
                9
                if case == "command-failure"
                or (case == "proof-failure" and "wal-proof" in argv)
                else 0
            )
            return subprocess.CompletedProcess(argv, code)

        with (
            patch.object(
                sys, "argv", [str(script), "--packet", str(packet), "--suite", "budget"]
            ),
            patch.object(verify.subprocess, "run", fake_run),
        ):
            code = verify.main()
        result = verify.json_object((attempt / "result.json").read_text())
        expected = "succeeded" if case == "approved" else "failed"
        assert result["status"] == expected and (code == 0) == (case == "approved"), (
            case
        )
        if case not in ("approved", "timeout", "command-failure", "proof-failure"):
            assert not calls, case
        if case == "approved":
            assert len(calls) == 2 and "wal-proof" in calls[-1]
        if case == "timeout":
            log = attempt / "artifacts/command-00.log"
            assert str(log) in result["artifacts"] and "Partial" in log.read_text()
        results.append(
            {"case": case, "status": result["status"], "commands": len(calls)}
        )
report = {
    "kind": "synthetic verifier tests; no real operator decisions or product commands",
    "verifier_sha256": hashlib.sha256(script.read_bytes()).hexdigest(),
    "cases": results,
}
(bundle / "reviews/verifier-selftest.json").write_text(
    json.dumps(report, indent=2) + "\n"
)
print(f"{len(results)} synthetic verifier cases passed.")
