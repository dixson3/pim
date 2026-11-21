#!/usr/bin/env -S uv run --script
# Copyright (c) 2026 James Dixson. MIT.
"""Frozen execution checks; missing evidence and interrupted commands fail closed."""

import argparse
import hashlib
import json
import math
import os
import re
import signal
import subprocess
import tarfile
import time
from contextlib import suppress
from pathlib import Path

BUNDLE = Path(__file__).resolve().parent.parent
BUDGET = BUNDLE / "plan-assets/performance-budget.json"
TARGETS = {
    "journal": {
        "pim-core": ["command_outcome_contract"],
        "pim-git": ["command_authority_contract"],
    },
    "materialization": {
        "pim-ladybug": [
            "native_artifact",
            "journal_materialization_contract",
            "atomic_store",
            "format_admission",
        ]
    },
    "clients": {
        "pim-owner": [
            "command_outcome_contract",
            "owner_contract",
            "query_snapshot_contract",
        ],
        "pim-app": ["query_app_contract"],
    },
    "documents": {
        "pim-app": ["journal_documents"],
        "pim-cli": ["journal_authority_cli"],
    },
    "performance": {
        "pim-ladybug": ["query_read_contract", "query_write_memory_contract"],
        "pim-regression": ["journal_authority_parity", "defaults_retirement"],
    },
}


def load(path):
    def pairs(items):
        out = {}
        for key, value in items:
            if key in out:
                raise ValueError(f"duplicate JSON key: {key}")
            out[key] = value
        return out

    return json.loads(Path(path).read_text(), object_pairs_hook=pairs)


def save(path, value):
    path = Path(path)
    tmp = path.with_suffix(path.suffix + ".tmp")
    tmp.write_text(json.dumps(value, indent=2) + "\n")
    with tmp.open("rb") as stream:
        os.fsync(stream.fileno())
    tmp.replace(path)
    directory = os.open(path.parent, os.O_RDONLY)
    try:
        os.fsync(directory)
    finally:
        os.close(directory)


def source_digest(repo):
    names = (
        subprocess.check_output(
            ["git", "ls-files", "--cached", "--others", "--exclude-standard", "-z"],
            cwd=repo,
        )
        .decode()
        .split("\0")
    )
    files = {}
    for name in sorted(set(names)):
        if name and name.startswith(
            ("crates/", "scripts/", "docs/", "Cargo.", ".cargo/", "README", "LICENSE")
        ):
            p = repo / name
            if p.is_file() and not p.is_symlink():
                files[name] = hashlib.sha256(p.read_bytes()).hexdigest()
    return hashlib.sha256(json.dumps(files, sort_keys=True).encode()).hexdigest()


def check_baseline(repo):
    expected = load(BUNDLE / "references/authority-rescope/current-source-hashes.json")[
        "files"
    ]
    for name, digest in expected.items():
        if hashlib.sha256((repo / name).read_bytes()).hexdigest() != digest:
            raise ValueError(f"baseline changed before capture: {name}")
    evidence = load(repo / ".authority-evidence/baseline.json")
    if (
        evidence.get("source_files") != expected
        or evidence.get("predecessors_preserved") is not True
    ):
        raise ValueError("missing/mismatched source preservation evidence")
    archive = repo / evidence["archive"]
    if (
        not archive.is_file()
        or hashlib.sha256(archive.read_bytes()).hexdigest()
        != evidence["archive_sha256"]
    ):
        raise ValueError("missing/mismatched dirty-source archive")
    with tarfile.open(archive) as stored:
        members = {}
        for member in stored.getmembers():
            name = member.name.removeprefix("./")
            if name in members:
                raise ValueError(f"duplicate archive member: {name}")
            members[name] = member
        for name, digest in expected.items():
            member = members.get(name)
            if member is None or not member.isfile():
                raise ValueError(f"source missing from archive: {name}")
            stream = stored.extractfile(member)
            if stream is None:
                raise ValueError(f"unreadable archive member: {name}")
            with stream:
                actual = hashlib.sha256()
                while chunk := stream.read(65536):
                    actual.update(chunk)
                if actual.hexdigest() != digest:
                    raise ValueError(f"source archive differs: {name}")


def validate_metrics(data, budget, identity):
    if data.get("source_sha256") != identity:
        raise ValueError("measurements do not bind current source")
    if data.get("fixture_sha256") != budget["fixture_sha256"]:
        raise ValueError("fixture changed")
    if data.get("budget_sha256") != hashlib.sha256(BUDGET.read_bytes()).hexdigest():
        raise ValueError("budget changed")
    for name, spec in budget["metrics"].items():
        value = data.get("metrics", {}).get(name)
        if (
            isinstance(value, bool)
            or not isinstance(value, (int, float))
            or not math.isfinite(value)
            or value < 0
            or value > spec["value"]
        ):
            raise ValueError(f"missing/invalid/over-budget metric: {name}={value}")
    for key, expected in budget["sample_counts"].items():
        if key == "write_command":
            expected = (
                budget["fixture_commands"] * budget["sample_counts"]["history_build"]
            )
        actual = data.get("sample_counts", {}).get(key)
        if isinstance(actual, bool) or actual != expected:
            raise ValueError(f"missing/wrong sample count: {key}={actual}")
    for key in (
        "original_events",
        "hidden_state",
        "durable_command_outcomes",
        "fresh_snapshots",
        "complete_cost_accounting",
        "sample_counts",
        "concurrent_three_owners",
        "native_pin",
        "macos_installed_clients",
        "linux_installed_clients",
    ):
        if data.get("checks", {}).get(key) is not True:
            raise ValueError(f"missing/failed acceptance evidence: {key}")


def commands(suite):
    suites = list(TARGETS) if suite == "all" else [suite]
    out = []
    for name in suites:
        for crate, targets in TARGETS[name].items():
            out.extend(
                [
                    ["cargo", "test", "--locked", "-p", crate, "--test", target]
                    for target in targets
                ]
            )
    if suite in ("performance", "all"):
        for verb in (
            "workspace",
            "packages",
            "negative-controls",
            "measure",
            "fault-ledger",
        ):
            out.append(
                [
                    "uv",
                    "run",
                    "--no-project",
                    "scripts/check-journal-authority.py",
                    verb,
                    "--budget",
                    str(BUDGET),
                    "--evidence-dir",
                    ".authority-evidence",
                ]
            )
    return out


def clock_ok(wall_delta, mono_delta):
    return abs(wall_delta - mono_delta) <= 2


def validate_test_output(text):
    matches = re.findall(
        r"test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored", text
    )
    if (
        not matches
        or sum(int(m[0]) for m in matches) < 1
        or any(int(m[1]) or int(m[2]) for m in matches)
    ):
        raise ValueError("required test target was missing, empty, failed or ignored")


def run_command(argv, repo, log, limit, receipt, ledger, receipts):
    wall, mono = time.time(), time.monotonic()
    with log.open("w") as stream:
        child = subprocess.Popen(
            argv,
            cwd=repo,
            stdout=stream,
            stderr=subprocess.STDOUT,
            start_new_session=True,
        )
        receipt.update(
            pid=child.pid, pgid=child.pid, started_wall=wall, deadline_wall=wall + limit
        )
        save(ledger, receipts)
        try:
            while True:
                elapsed = time.time() - wall
                if not clock_ok(elapsed, time.monotonic() - mono):
                    raise TimeoutError(
                        "sleep/clock discontinuity invalidates verification"
                    )
                if elapsed >= limit:
                    raise TimeoutError("command elapsed-time budget exhausted")
                code = child.poll()
                if code is not None:
                    receipt["exit"] = code
                    try:
                        os.killpg(child.pid, 0)
                    except ProcessLookupError:
                        break
                    raise RuntimeError(
                        "command exited with live children in its process group"
                    )
                time.sleep(0.1)
        except BaseException:
            # This group was created by this invocation, never selected by process name.
            with suppress(ProcessLookupError):
                os.killpg(child.pid, signal.SIGKILL)
            child.wait(timeout=10)
            raise
        finally:
            receipt["elapsed_seconds"] = time.time() - wall
            receipt["ended_wall"] = time.time()
            save(ledger, receipts)
    if receipt["exit"] != 0:
        raise ValueError(f"command exited {receipt['exit']}: {argv}")
    if argv[0] == "cargo":
        validate_test_output(log.read_text())
    receipt["status"] = "passed"
    save(ledger, receipts)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--packet", type=Path, required=True)
    ap.add_argument("--suite", choices=["baseline", *TARGETS, "all"], required=True)
    args = ap.parse_args()
    packet = load(args.packet)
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
    wall, mono = time.time(), time.monotonic()
    try:
        identity = source_digest(repo)
        pin = "crates/pim-ladybug/native/ladybug-native.lock.json"
        expected_pin = load(
            BUNDLE / "references/authority-rescope/current-source-hashes.json"
        )["files"][pin]
        if hashlib.sha256((repo / pin).read_bytes()).hexdigest() != expected_pin:
            raise ValueError("native pin differs from the approved baseline")
        if args.suite == "baseline":
            check_baseline(repo)
        else:
            for index, argv in enumerate(commands(args.suite)):
                elapsed = time.time() - wall
                if not clock_ok(elapsed, time.monotonic() - mono):
                    raise TimeoutError("sleep/clock discontinuity invalidates suite")
                remaining = 14100 - elapsed
                if remaining <= 0:
                    raise TimeoutError("aggregate verification budget exhausted")
                log = artifacts / f"command-{index:02d}.log"
                receipt = {
                    "argv": argv,
                    "status": "started",
                    "exit": None,
                    "log": str(log),
                }
                receipts.append(receipt)
                run_command(
                    argv,
                    repo,
                    log,
                    min(1800, remaining),
                    receipt,
                    artifacts / "receipts.json",
                    receipts,
                )
            if source_digest(repo) != identity:
                raise ValueError("source changed while verification ran")
            if args.suite in ("performance", "all"):
                validate_metrics(
                    load(repo / ".authority-evidence/metrics.json"),
                    load(BUDGET),
                    identity,
                )
        result.update(status="succeeded", summary=f"Frozen {args.suite} checks passed")
        result["outputs"] = {
            "source_sha256": identity,
            "budget_sha256": hashlib.sha256(BUDGET.read_bytes()).hexdigest(),
            "suite": args.suite,
        }
    except Exception as exc:  # noqa: BLE001 — persist a failed runner result for every check error.
        result["summary"] = f"Frozen {args.suite} checks failed: {exc}"
    finally:
        result["outputs"]["elapsed_seconds"] = time.time() - wall
        save(artifacts / "receipts.json", receipts)
        result["artifacts"] = [str(artifacts / "receipts.json")]
        save(packet["result_path"], result)
    print(json.dumps(result))
    return 0 if result["status"] == "succeeded" else 1


if __name__ == "__main__":
    raise SystemExit(main())
