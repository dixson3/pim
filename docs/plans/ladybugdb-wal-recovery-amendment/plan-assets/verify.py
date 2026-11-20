# Copyright (c) 2026 James Dixson. MIT License.
"""Frozen fail-closed verification nodes for the Ladybug repair plan."""

import argparse
import hashlib
import json
import math
import re
import subprocess
import sys
import time
from pathlib import Path

LIMITS = (
    "default_pool_mib",
    "three_owner_rss_mib",
    "history_build_ms",
    "native_point_p95_ms",
    "owner_point_p95_ms",
    "core_readiness_p95_ms",
    "app_owner_readiness_p95_ms",
    "write_command_p95_ms",
    "startup_p95_ms",
    "wal_growth_mib",
    "disk_growth_mib",
    "checkpoint_completion_ms",
    "connection_limit",
    "queue_limit",
    "cache_limit_mib",
    "command_working_set_mib",
    "recovery_completion_ms",
    "recovery_peak_rss_mib",
    "recovery_temp_disk_mib",
    "retained_backup_disk_mib",
)


def json_object(raw):
    try:
        value = json.loads(raw)
    except json.JSONDecodeError as error:
        raise ValueError(f"invalid verification JSON: {error}") from error
    if not isinstance(value, dict):
        raise TypeError("verification input must be a JSON object")
    return value


def approved_budget(packet):
    repo = Path(packet["bindings"]["repo"])
    budget_file = repo / ".repair-evidence/repair-budget.json"
    design_file = repo / ".repair-evidence/repair-decision.md"
    budget_bytes, design_bytes = budget_file.read_bytes(), design_file.read_bytes()
    budget_hash = hashlib.sha256(budget_bytes).hexdigest()
    design_hash = hashlib.sha256(design_bytes).hexdigest()
    data = json_object(budget_bytes)
    if data.get("schema_version") != 1:
        raise ValueError("budget schema_version must be 1")
    for key in LIMITS:
        value = data.get(key)
        if (
            isinstance(value, bool)
            or not isinstance(value, (int, float))
            or not math.isfinite(value)
            or value <= 0
        ):
            raise ValueError(f"missing or invalid finite positive budget: {key}")
    for key in (
        "fixture_sha256",
        "baseline_source_sha256",
        "measurement_contract_sha256",
    ):
        if not re.fullmatch("[a-f0-9]{64}", data.get(key, "")):
            raise ValueError(f"invalid identity: {key}")
    if (
        data.get("fixture_nodes") != 10000
        or data.get("fixture_edges") != 20000
        or data.get("supported_command_mutations", 0) < 500
    ):
        raise ValueError("budget does not cover the required original fixture/command")
    state = json_object((Path(packet["bundle"]) / "execution/state.json").read_text())
    gate = state["runs"][packet["run"]]["nodes"]["resource-decision"].get("gate", {})
    evidence = json_object(gate.get("evidence", "{}"))
    if gate.get("outcome") != "approve" or not gate.get("actor"):
        raise ValueError("resource/design gate was not approved")
    if (
        evidence.get("budget_sha256") != budget_hash
        or evidence.get("design_sha256") != design_hash
    ):
        raise ValueError("budget or design differs from operator-approved hashes")
    return {"budget_sha256": budget_hash, "design_sha256": design_hash}


def commands(repo, suite):
    budget = str(repo / ".repair-evidence/repair-budget.json")
    if suite == "budget":
        return [
            [
                "uv",
                "run",
                "--no-project",
                "scripts/check-query-memory-repair.py",
                "budget",
                "--budget",
                budget,
            ],
            [
                "uv",
                "run",
                "--no-project",
                "scripts/check-query-memory-repair.py",
                "wal-proof",
            ],
        ]
    targets = {
        "pim-ladybug": [
            "query_read_contract",
            "query_write_memory_contract",
            "atomic_store",
            "format_admission",
            "recovery_contract",
            "wal_tail_recovery_contract",
            "commit_witness_contract",
        ],
        "pim-owner": ["query_snapshot_contract", "owner_contract"],
        "pim-app": ["query_app_contract", "ladybug_documents"],
        "pim-cli": ["ladybug_cli"],
        "pim-regression": ["ladybug_parity", "defaults_retirement"],
    }
    out = [
        ["cargo", "test", "--locked", "-p", crate, "--test", target]
        for crate, tests in targets.items()
        for target in tests
    ]
    out += [
        [
            "uv",
            "run",
            "--no-project",
            "scripts/check-query-memory-repair.py",
            "wal-proof",
        ],
        ["cargo", "test", "--locked", "-p", "pim-core"],
        ["bash", "scripts/check-workspace-repair.sh"],
        ["bash", "scripts/check-ladybug-packages.sh"],
        [
            "uv",
            "run",
            "--no-project",
            "scripts/check-query-memory-repair.py",
            "negative-controls",
            "--budget",
            budget,
        ],
        [
            "uv",
            "run",
            "--no-project",
            "scripts/check-query-memory-repair.py",
            "acceptance",
            "--budget",
            budget,
        ],
    ]
    return out


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--packet", type=Path, required=True)
    parser.add_argument("--suite", choices=["budget", "all"], required=True)
    args = parser.parse_args()
    packet = json_object(args.packet.read_text())
    repo = Path(packet["bindings"]["repo"])
    artifacts = Path(packet["artifact_dir"])
    artifacts.mkdir(parents=True, exist_ok=True)
    receipts = []
    result = {
        "status": "failed",
        "summary": "verification did not complete",
        "outputs": {},
        "artifacts": [],
    }
    deadline = time.monotonic() + 14100
    try:
        identity = approved_budget(packet)
        for index, argv in enumerate(commands(repo, args.suite)):
            log = artifacts / f"command-{index:02d}.log"
            remaining = int(deadline - time.monotonic())
            if remaining <= 0:
                raise TimeoutError("verification exceeded four-hour execution budget")
            receipt = {"argv": argv, "exit": None, "log": str(log), "status": "started"}
            receipts.append(receipt)
            try:
                with log.open("w") as stream:
                    run = subprocess.run(
                        argv,
                        check=False,
                        cwd=repo,
                        stdout=stream,
                        stderr=subprocess.STDOUT,
                        timeout=min(3600, remaining),
                    )
                receipt.update(exit=run.returncode, status="exited")
            except subprocess.TimeoutExpired:
                receipt["status"] = "timeout"
                raise
            except OSError:
                receipt["status"] = "launch-error"
                raise
            finally:
                if log.exists():
                    receipt["log_sha256"] = hashlib.sha256(log.read_bytes()).hexdigest()
            if run.returncode:
                raise RuntimeError(
                    f"command {index} failed with exit {run.returncode}; see {log.name}"
                )
        if identity != approved_budget(packet):
            raise ValueError("approved inputs changed during verification")
        result = {
            "status": "succeeded",
            "summary": f"{len(receipts)} required commands passed; approved budget/design unchanged",
            "outputs": {"approved_inputs": identity},
            "artifacts": [],
        }
    except (
        OSError,
        ValueError,
        TypeError,
        KeyError,
        RuntimeError,
        TimeoutError,
        subprocess.TimeoutExpired,
    ) as error:
        result["summary"] = str(error)
    receipt_file = artifacts / "verification.json"
    receipt_file.write_text(
        json.dumps(
            {"suite": args.suite, "commands": receipts, "status": result["status"]},
            indent=2,
        )
        + "\n"
    )
    result["artifacts"] = [str(receipt_file)] + [r["log"] for r in receipts]
    Path(packet["result_path"]).write_text(json.dumps(result, indent=2) + "\n")
    return 0 if result["status"] == "succeeded" else 1


if __name__ == "__main__":
    sys.exit(main())
