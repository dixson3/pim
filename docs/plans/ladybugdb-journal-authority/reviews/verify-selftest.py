# Copyright (c) 2026 James Dixson. MIT.
"""Synthetic wrapper checks; never opens native stores or builds Rust."""

import copy
import hashlib
import importlib.util
import json
import sys
import tarfile
import tempfile
from pathlib import Path

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[1]
VERIFIER = ROOT / "plan-assets/verify.py"
spec = importlib.util.spec_from_file_location("authority_verifier_selftest", VERIFIER)
assert spec is not None and spec.loader is not None
v = importlib.util.module_from_spec(spec)
spec.loader.exec_module(v)
passed = []


def accepts(name, fn):
    fn()
    passed.append(name)


def rejects(name, fn):
    try:
        fn()
    except (ValueError, TimeoutError):
        passed.append(name)
    else:
        raise AssertionError(f"accepted invalid case: {name}")


budget = v.load(ROOT / "plan-assets/performance-budget.json")
valid = {
    "source_sha256": "current",
    "fixture_sha256": budget["fixture_sha256"],
    "budget_sha256": hashlib.sha256(v.BUDGET.read_bytes()).hexdigest(),
    "metrics": {key: spec["value"] for key, spec in budget["metrics"].items()},
    "sample_counts": dict(budget["sample_counts"]),
    "checks": dict.fromkeys(
        (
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
        ),
        True,
    ),
}
valid["sample_counts"]["write_command"] = 1110
accepts("exact budget boundary", lambda: v.validate_metrics(valid, budget, "current"))
for name, value in (
    ("boolean metric", True),
    ("nonfinite metric", float("nan")),
    ("infinite metric", float("inf")),
    ("negative metric", -1),
    ("missing metric", None),
    ("over budget", 300001),
):
    bad = copy.deepcopy(valid)
    bad["metrics"]["history_build_ms"] = value
    rejects(name, lambda bad=bad: v.validate_metrics(bad, budget, "current"))
for key in ("source_sha256", "fixture_sha256", "budget_sha256"):
    bad = copy.deepcopy(valid)
    bad[key] = "wrong"
    rejects(key, lambda bad=bad: v.validate_metrics(bad, budget, "current"))
bad = copy.deepcopy(valid)
bad["checks"].pop("linux_installed_clients")
rejects("missing platform", lambda: v.validate_metrics(bad, budget, "current"))
bad = copy.deepcopy(valid)
bad["sample_counts"]["history_build"] = 1
rejects("too few samples", lambda: v.validate_metrics(bad, budget, "current"))
accepts(
    "nonempty tests",
    lambda: v.validate_test_output("test result: ok. 2 passed; 0 failed; 0 ignored"),
)
for name, text in (
    ("empty tests", "test result: ok. 0 passed; 0 failed; 0 ignored"),
    ("ignored tests", "test result: ok. 1 passed; 0 failed; 1 ignored"),
    ("absent target", "Finished build"),
):
    rejects(name, lambda text=text: v.validate_test_output(text))
assert v.clock_ok(5, 5)
assert not v.clock_ok(3600, 10)
assert not v.clock_ok(-20, 10)
passed.extend(["normal clock", "sleep invalidates", "clock reversal invalidates"])

with tempfile.TemporaryDirectory() as raw:
    tmp = Path(raw)
    duplicate = tmp / "duplicate.json"
    duplicate.write_text('{"a":1,"a":2}')
    rejects("duplicate JSON", lambda: v.load(duplicate))
    for name, body, limit in (
        ("nonzero exit", "raise SystemExit(7)", 5),
        ("owned process timeout", "import time; time.sleep(15)", 0.05),
    ):
        receipt = {"exit": None, "status": "started"}
        rejects(
            name,
            lambda body=body, limit=limit, receipt=receipt: v.run_command(
                [sys.executable, "-c", body],
                tmp,
                tmp / "child.log",
                limit,
                receipt,
                tmp / "ledger.json",
                [receipt],
            ),
        )
    repo = tmp / "repo"
    repo.mkdir()
    evidence = repo / ".authority-evidence"
    evidence.mkdir()
    files = {}
    for name in ("a.txt", "b.txt"):
        (repo / name).write_text(name)
        files[name] = hashlib.sha256((repo / name).read_bytes()).hexdigest()
    refs = tmp / "references/authority-rescope"
    refs.mkdir(parents=True)
    (refs / "current-source-hashes.json").write_text(json.dumps({"files": files}))
    v.__dict__["BUNDLE"] = tmp
    archive = evidence / "source.tar.gz"

    def archive_case(names):
        with tarfile.open(archive, "w:gz") as output:
            for name in names:
                output.add(repo / name, arcname=name)
        (evidence / "baseline.json").write_text(
            json.dumps(
                {
                    "source_files": files,
                    "predecessors_preserved": True,
                    "archive": ".authority-evidence/source.tar.gz",
                    "archive_sha256": hashlib.sha256(archive.read_bytes()).hexdigest(),
                }
            )
        )
        v.check_baseline(repo)

    rejects("incomplete backup", lambda: archive_case(["a.txt"]))
    rejects(
        "duplicate backup member", lambda: archive_case(["a.txt", "b.txt", "a.txt"])
    )
    accepts("complete source backup", lambda: archive_case(["a.txt", "b.txt"]))
print(json.dumps({"status": "passed", "count": len(passed), "cases": passed}, indent=2))
