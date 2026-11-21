#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# ///
"""Fail-closed verifier for plan `ladybugdb-query-memory-repair`.

Modes (run from the repo root; evidence lives in `.repair-evidence/`):

    capture            baseline.json integrity, rollback files, fixture
                       checksums and the bounded experiment ledger.
    diagnosis          `capture` checks, plus diagnostics.json measurements
                       (finite, unit-checked, point-read samples <= 100 per
                       variant), and diagnostic-report.md / repair-decision.md
                       must be present.
    budget             repair-budget.json: every required metric present,
                       finite, positive, with an allowed unit and comparator;
                       metadata complete. Prints its sha256.
    acceptance         NOT IMPLEMENTED in this skeleton: exits 2.
    wal-proof          Plan `ladybugdb-wal-recovery-amendment`: validates
                       wal-amendment/wal-amendment-proof.json against the
                       scenario ledger, receipts, prototype hashes and the
                       amendment's proof limits (12 scenarios x 120 s, one
                       1800 s campaign, 3600 s aggregate wall clock, 2 GiB
                       RSS). Fails on any blocked/unproved status, missing
                       required case, unledgered or incomplete campaign,
                       exceeded bound or missing proposal artifact. An
                       honest infeasible record still exits 1.
    negative-controls  Self-tests: each required bad input must be rejected
                       (missing/nonfinite/zero/unbounded metric, bad unit,
                       modified budget hash, fixture mismatch, exceeded
                       RSS/latency threshold, missing measurement).

Exit 0 only when every check in the mode passed; 1 on any failed check;
2 on unusable input or an unimplemented mode. JSON NaN/Infinity tokens are
rejected at parse time.

Author: James Dixson. MIT.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import sys
from pathlib import Path

EVIDENCE = Path(".repair-evidence")

# repair-contract.md, "Bounded diagnosis and budget decision".
LIMITS = {
    "small_s": 120,
    "full_s": 1800,
    "aggregate_s": 90 * 60,
    "rss_kb": 2 * 1024 * 1024,
    "write_memory_experiments": 16,
    "full_runs": 1,
    "point_read_samples_per_variant": 100,
}

UNITS = {"ms", "us", "s", "MiB", "KiB", "bytes", "count"}
COMPARATORS = {"<="}

# Required finite positive budget values (repair-contract.md).
# Names and set match plan-assets/verify.py LIMITS (the frozen verifier).
BUDGET_METRICS = {
    "default_pool_mib": "MiB",
    "three_owner_rss_mib": "MiB",
    "history_build_ms": "ms",
    "native_point_p95_ms": "ms",
    "owner_point_p95_ms": "ms",
    "core_readiness_p95_ms": "ms",
    "app_owner_readiness_p95_ms": "ms",
    "write_command_p95_ms": "ms",
    "startup_p95_ms": "ms",
    "wal_growth_mib": "MiB",
    "disk_growth_mib": "MiB",
    "checkpoint_completion_ms": "ms",
    "connection_limit": "count",
    "queue_limit": "count",
    "cache_limit_mib": "MiB",
    "command_working_set_mib": "MiB",
}
IDENTITIES = ("fixture_sha256", "baseline_source_sha256", "measurement_contract_sha256")
# Original failing fixture (repair-contract.md): may not shrink.
FIXTURE = {"fixture_nodes": 10000, "fixture_edges": 20000}
PLAN_SHA256_N10000_L500 = "901dc6b5500b467978a167fb8c08b2efe179285ec3e7e5bc22ca4a6c6fc450ca"
BUDGET_META = [
    "fixtures",
    "platform",
    "sample_counts",
    "warmup",
    "concurrency",
    "comparator_semantics",
    "command_working_set_limits",
    "connection_cache_queue_limits",
]


class Fail(Exception):
    pass


def _reject_constant(tok: str):
    raise ValueError(f"nonfinite JSON token {tok}")


def load_json(p: Path):
    try:
        return json.loads(p.read_text(), parse_constant=_reject_constant)
    except FileNotFoundError as e:
        raise Fail(f"missing: {p}") from e
    except (OSError, ValueError) as e:
        raise Fail(f"unreadable/invalid JSON {p}: {e}") from e


def sha_file(p: Path) -> str:
    try:
        return hashlib.sha256(p.read_bytes()).hexdigest()
    except OSError as e:
        raise Fail(f"unreadable: {p}: {e}") from e


def finite_positive(v, what: str) -> float:
    if isinstance(v, bool) or not isinstance(v, (int, float)):
        raise Fail(f"{what}: not a number ({v!r})")
    if not math.isfinite(v):
        raise Fail(f"{what}: nonfinite ({v!r})")
    if v <= 0:
        raise Fail(f"{what}: not positive ({v!r})")
    return float(v)


# ---- capture ---------------------------------------------------------------


def check_baseline(ev: Path) -> list[str]:
    doc = load_json(ev / "baseline.json")
    pre = doc.get("pre_change_capture")
    if pre is None:
        raise Fail("baseline.json: no pre_change_capture")
    got = hashlib.sha256(json.dumps(pre, sort_keys=True).encode()).hexdigest()
    if got != doc.get("pre_change_capture_sha256"):
        raise Fail("baseline.json: pre_change_capture digest mismatch")
    rb = pre.get("rollback", {})
    for f, k in (("tracked.patch", "tracked_patch_sha256"), ("untracked.tar", "untracked_tar_sha256")):
        if sha_file(ev / "rollback" / f) != rb.get(k):
            raise Fail(f"rollback/{f}: sha256 mismatch")
    if rb.get("committed") is not False:
        raise Fail("rollback: committed flag is not false")
    if not pre.get("bindings", {}).get("distinct"):
        raise Fail("bindings: repo and source are not distinct")
    for name, s in doc.get("sections", {}).items():
        if sha_file((ev / s["file"]).resolve()) != s["sha256"]:
            raise Fail(f"section {name}: sha256 mismatch")
    return ["baseline digest", "rollback files", "bindings distinct", f"{len(doc.get('sections', {}))} sections"]


def check_fixtures(ev: Path) -> list[str]:
    man = load_json(ev / "fixtures" / "MANIFEST.json")
    files = man.get("files")
    if not files:
        raise Fail("fixtures/MANIFEST.json: no files")
    for rel, want in files.items():
        if sha_file(ev / "fixtures" / rel) != want:
            raise Fail(f"fixture mismatch: {rel}")
    return [f"{len(files)} fixture files"]


def check_ledger(ev: Path, limits: dict = LIMITS) -> list[str]:
    p = ev / "experiments" / "ledger.jsonl"
    try:
        lines = [x for x in p.read_text().splitlines() if x.strip()]
    except OSError as e:
        raise Fail(f"ledger unreadable: {e}") from e
    recs = []
    for i, x in enumerate(lines):
        try:
            recs.append(json.loads(x, parse_constant=_reject_constant))
        except ValueError as e:
            raise Fail(f"ledger line {i + 1}: {e}") from e
    if not recs:
        raise Fail("ledger: empty")
    total = 0.0
    for r in recs:
        n = r.get("name", "?")
        wall = finite_positive(r.get("wall_s"), f"{n}.wall_s")
        total += wall
        cap = limits["full_s"] if r.get("kind") == "full" else limits["small_s"]
        # A watchdog stop is a recorded limit, not a violation; overrun beyond
        # the cap plus one poll interval is.
        if wall > cap + 5:
            raise Fail(f"{n}: wall {wall}s exceeds cap {cap}s")
        rss = r.get("peak_tree_rss_kb_sampled")
        if not isinstance(rss, int) or rss < 0:
            raise Fail(f"{n}: missing RSS sample")
        if rss > limits["rss_kb"] and r.get("outcome") != "rss_cap":
            raise Fail(f"{n}: RSS {rss} KiB above cap without watchdog stop")
        for k in ("stdout", "stderr"):
            if sha_file(p.parent / r[k]) != r[f"{k}_sha256"]:
                raise Fail(f"{n}: {k} sha256 mismatch")
    if total > limits["aggregate_s"]:
        raise Fail(f"aggregate experiment time {total:.0f}s > {limits['aggregate_s']}s")
    wm = sum(1 for r in recs if r.get("write_memory"))
    if wm > limits["write_memory_experiments"]:
        raise Fail(f"{wm} write/memory experiments > {limits['write_memory_experiments']}")
    full = sum(1 for r in recs if r.get("kind") == "full")
    if full > limits["full_runs"]:
        raise Fail(f"{full} full reproductions > {limits['full_runs']}")
    return [f"{len(recs)} experiments, {wm} write/memory, {full} full, {total:.0f}s aggregate"]


def mode_capture(ev: Path) -> list[str]:
    return check_baseline(ev) + check_fixtures(ev) + check_ledger(ev)


# ---- diagnosis -------------------------------------------------------------


def check_measurement(m: dict) -> None:
    mid = m.get("id")
    if not mid:
        raise Fail("measurement without id")
    if m.get("unit") not in UNITS:
        raise Fail(f"{mid}: bad unit {m.get('unit')!r}")
    n = m.get("n")
    if isinstance(n, bool) or not isinstance(n, int) or n < 1:
        raise Fail(f"{mid}: missing/invalid sample count")
    if m.get("kind") == "point_read" and n > LIMITS["point_read_samples_per_variant"]:
        raise Fail(f"{mid}: {n} point-read samples > {LIMITS['point_read_samples_per_variant']}")
    stats = [k for k in ("value", "p50", "p95", "p99", "max") if k in m]
    if not stats:
        raise Fail(f"{mid}: no value")
    for k in stats:
        v = m[k]
        if isinstance(v, bool) or not isinstance(v, (int, float)) or not math.isfinite(v) or v < 0:
            raise Fail(f"{mid}.{k}: missing/nonfinite/negative ({v!r})")


def mode_diagnosis(ev: Path) -> list[str]:
    done = mode_capture(ev)
    d = load_json(ev / "diagnostics.json")
    ms = d.get("measurements")
    if not isinstance(ms, list) or not ms:
        raise Fail("diagnostics.json: no measurements")
    for m in ms:
        check_measurement(m)
    for f in ("diagnostic-report.md", "repair-decision.md"):
        p = ev / f
        if not p.is_file() or p.stat().st_size == 0:
            raise Fail(f"missing: {p}")
    return done + [f"{len(ms)} measurements finite", "report + decision present"]


# ---- budget ----------------------------------------------------------------


def validate_budget(b: dict, ev: Path | None = None) -> None:
    import re

    if b.get("schema_version") != 1:
        raise Fail("budget: schema_version must be 1")
    metrics = b.get("metrics")
    if not isinstance(metrics, dict):
        raise Fail("budget: no metrics object")
    for k, unit in BUDGET_METRICS.items():
        e = metrics.get(k)
        if not isinstance(e, dict):
            raise Fail(f"budget: missing metric {k}")
        if e.get("unit") != unit:
            raise Fail(f"budget: {k} unit {e.get('unit')!r} != {unit}")
        if e.get("comparator") not in COMPARATORS:
            raise Fail(f"budget: {k} comparator {e.get('comparator')!r}")
        v = finite_positive(e.get("value"), f"budget.{k}")
        # verify.py reads the top-level value: both must exist and agree.
        top = finite_positive(b.get(k), f"budget top-level {k}")
        if top != v:
            raise Fail(f"budget: top-level {k}={top} != metrics value {v}")
    for k in IDENTITIES:
        if not isinstance(b.get(k), str) or not re.fullmatch("[a-f0-9]{64}", b[k]):
            raise Fail(f"budget: invalid identity {k}")
    for k, want in FIXTURE.items():
        if b.get(k) != want:
            raise Fail(f"budget: {k}={b.get(k)!r} != required {want}")
    m = b.get("supported_command_mutations")
    if isinstance(m, bool) or not isinstance(m, int) or m < 500:
        raise Fail("budget: supported_command_mutations must cover the 500-mutation command")
    if ev is not None:
        if b["fixture_sha256"] != PLAN_SHA256_N10000_L500:
            raise Fail("budget: fixture_sha256 is not the original 10k/20k plan")
        base = load_json(ev / "baseline.json").get("pre_change_capture_sha256")
        if b["baseline_source_sha256"] != base:
            raise Fail("budget: baseline_source_sha256 != baseline.json capture digest")
        if sha_file(ev / "measurement-contract.json") != b["measurement_contract_sha256"]:
            raise Fail("budget: measurement_contract_sha256 != measurement-contract.json")
    for k in BUDGET_META:
        if not b.get(k):
            raise Fail(f"budget: missing metadata {k}")
    for k, v in (b.get("command_working_set_limits") or {}).items():
        finite_positive(v, f"command_working_set_limits.{k}")
    for k, v in (b.get("connection_cache_queue_limits") or {}).items():
        finite_positive(v, f"connection_cache_queue_limits.{k}")


def mode_budget(ev: Path, expect_sha: str | None, budget: Path | None = None, bind: bool = True) -> list[str]:
    p = budget or ev / "repair-budget.json"
    validate_budget(load_json(p), ev if bind else None)
    got = sha_file(p)
    if expect_sha and got != expect_sha:
        raise Fail(f"budget sha256 {got} != approved {expect_sha}")
    return [f"budget valid sha256={got}"]


# ---- acceptance threshold primitive (used by negative controls) ------------


def compare(budget: dict, measured: dict) -> None:
    for k, e in budget["metrics"].items():
        if k not in measured:
            raise Fail(f"missing measurement {k}")
        v = measured[k]
        if isinstance(v, bool) or not isinstance(v, (int, float)) or not math.isfinite(v):
            raise Fail(f"{k}: nonfinite measurement")
        if not v <= e["value"]:
            raise Fail(f"{k}: {v} exceeds budget {e['value']} {e['unit']}")


# ---- negative controls -----------------------------------------------------


def good_budget() -> dict:
    return {
        "schema_version": 1,
        "metrics": {k: {"value": 1.0, "unit": u, "comparator": "<="} for k, u in BUDGET_METRICS.items()},
        **dict.fromkeys(BUDGET_METRICS, 1.0),
        **dict.fromkeys(IDENTITIES, "a" * 64),
        **FIXTURE,
        "supported_command_mutations": 500,
        **{k: {"x": 1} for k in BUDGET_META},
    }


def mode_negative_controls(_ev: Path) -> list[str]:
    import copy
    import tempfile

    cases = []

    def expect_reject(name, fn):
        try:
            fn()
        except Fail:
            cases.append(name)
            return
        raise Fail(f"negative control accepted bad input: {name}")

    base = good_budget()
    validate_budget(base)  # the positive control must pass

    def mutate(f):
        b = copy.deepcopy(base)
        f(b)
        return lambda: validate_budget(b)

    expect_reject("missing metric", mutate(lambda b: b["metrics"].pop("default_pool_mib")))
    expect_reject("nonfinite metric", mutate(lambda b: b["metrics"]["startup_p95_ms"].update(value=math.inf)))
    expect_reject("NaN metric", mutate(lambda b: b["metrics"]["startup_p95_ms"].update(value=math.nan)))
    expect_reject("zero metric", mutate(lambda b: b["metrics"]["startup_p95_ms"].update(value=0)))
    expect_reject("null (unbounded) metric", mutate(lambda b: b["metrics"]["startup_p95_ms"].update(value=None)))
    expect_reject("bad unit", mutate(lambda b: b["metrics"]["startup_p95_ms"].update(unit="sec")))
    expect_reject("missing metadata", mutate(lambda b: b.pop("platform")))
    expect_reject("top-level/metrics disagree", mutate(lambda b: b.update(startup_p95_ms=2.0)))
    expect_reject("missing top-level limit", mutate(lambda b: b.pop("queue_limit")))
    expect_reject("shrunk fixture", mutate(lambda b: b.update(fixture_nodes=2000)))
    expect_reject("500-mutation command not covered", mutate(lambda b: b.update(supported_command_mutations=100)))
    expect_reject("bad identity", mutate(lambda b: b.update(fixture_sha256="xyz")))

    with tempfile.TemporaryDirectory() as td:
        t = Path(td)
        (t / "repair-budget.json").write_text(json.dumps(base))
        approved = sha_file(t / "repair-budget.json")
        mode_budget(t, approved, bind=False)  # positive control
        mod = copy.deepcopy(base)
        mod["metrics"]["startup_p95_ms"]["value"] = 2.0
        (t / "repair-budget.json").write_text(json.dumps(mod))
        expect_reject("modified budget", lambda: mode_budget(t, approved, bind=False))
        (t / "repair-budget.json").write_text('{"metrics": {"x": NaN}}')
        expect_reject("NaN token in JSON", lambda: load_json(t / "repair-budget.json"))

        (t / "fixtures").mkdir()
        (t / "fixtures" / "h.jsonl").write_text("a\n")
        (t / "fixtures" / "MANIFEST.json").write_text(json.dumps({"files": {"h.jsonl": "0" * 64}}))
        expect_reject("fixture mismatch", lambda: check_fixtures(t))

    ok = dict.fromkeys(BUDGET_METRICS, 0.5)
    compare(base, ok)  # positive control
    expect_reject("exceeded latency", lambda: compare(base, {**ok, "write_command_p95_ms": 2.0}))
    expect_reject("exceeded RSS", lambda: compare(base, {**ok, "three_owner_rss_mib": 2.0}))
    missing = dict(ok)
    missing.pop("checkpoint_completion_ms")
    expect_reject("missing measurement", lambda: compare(base, missing))
    expect_reject("missing sample count", lambda: check_measurement({"id": "x", "unit": "ms", "value": 1}))
    expect_reject(
        "point-read samples > 100",
        lambda: check_measurement({"id": "x", "unit": "ms", "n": 101, "kind": "point_read", "p95": 1}),
    )
    return [f"{len(cases)} negative controls rejected: " + "; ".join(cases)]


# ---- wal-proof (wal-recovery-amendment.md, "Bounded proof") --------------

WAL_SCENARIOS = (
    "S01-indistinguishable-history",
    "S02-clean-boundary-loss",
    "S03-4k-boundary-truncation",
    "S04-damage-and-unknown-format",
    "S05-checkpoint-shadow-variants",
    "S06-ack-ordering-fault-points",
    "S07-witness-admission-states",
    "S08-retry-collision-unkeyed",
    "S09-concurrent-writers",
    "S10-legacy-refusal-unchanged",
    "S11-publication-interruption",
    "S12-overhead-measurement",
)
WAL_CAMPAIGN = "C01-integrated-sigkill-campaign"
WAL_LIMITS = {"scenario_s": 120, "campaign_s": 1800, "aggregate_s": 3600, "rss_kb": 2 * 1024 * 1024, "poll_s": 5}
# Every required proof case from the amendment; each must be "established".
WAL_REQUIRED_CASES = (
    "indistinguishable_history_and_clean_boundary_loss_via_independent_acks",
    "acknowledged_loss_distinguished",
    "4k_boundary_whole_truncated_damaged_transactions",
    "earlier_corruption_with_later_commits",
    "unknown_record_header_length",
    "checkpoint_shadow_variants",
    "all_mutation_paths_traced_direct_owner_bindings_retry",
    "fault_points_native_witness_response_publication",
    "native_durability_established",
    "witness_admission_states",
    "lost_response_keyed_retry_collision_unkeyed_noevent",
    "concurrent_writers",
    "old_format_refusal_unchanged",
    "witnessed_commits_preserved",
    "complete_unwitnessed_native_commits_retained",
    "integrated_crash_campaign",
    "overhead_and_disk_measured",
)
WAL_RECOVERY_FIELDS = ("recovery_completion_ms", "recovery_peak_rss_mib", "recovery_temp_disk_mib", "retained_backup_disk_mib")


def _last_json(p: Path) -> dict | None:
    try:
        lines = p.read_text().strip().splitlines()
    except OSError:
        return None
    for line in reversed(lines):
        try:
            v = json.loads(line, parse_constant=_reject_constant)
        except ValueError:
            continue
        if isinstance(v, dict):
            return v
    return None


def mode_wal_proof(ev: Path) -> list[str]:
    """Collect every failure; any failure fails the mode (fail closed)."""
    w = ev / "wal-amendment"
    ex = w / "experiments"
    fails: list[str] = []
    passed: list[str] = []

    def guard(what, fn):
        try:
            r = fn()
            if r:
                passed.append(r)
        except Fail as e:
            fails.append(f"{what}: {e}")
        except (KeyError, TypeError, ValueError, AttributeError) as e:
            fails.append(f"{what}: malformed: {type(e).__name__}: {e}")

    proof = load_json(w / "wal-amendment-proof.json")

    def status():
        if proof.get("status") != "proved" or proof.get("proved") is not True:
            ids = [b.get("id", "?") for b in proof.get("blockers") or []]
            raise Fail(f"status={proof.get('status')!r} proved={proof.get('proved')!r} blockers={ids}")
        if proof.get("blockers"):
            raise Fail("proved status with unresolved blockers")
        return "status proved"

    def cases():
        rc = proof.get("required_cases")
        if not isinstance(rc, dict):
            raise Fail("required_cases missing")
        bad = [c for c in WAL_REQUIRED_CASES if not isinstance(rc.get(c), dict) or rc[c].get("status") != "established" or not rc[c].get("evidence")]
        if bad:
            raise Fail(f"not established: {bad}")
        return f"{len(WAL_REQUIRED_CASES)} required cases established"

    recs: list[dict] = []

    def ledger():
        p = ex / "ledger.jsonl"
        try:
            lines = [x for x in p.read_text().splitlines() if x.strip()]
        except OSError as e:
            raise Fail(f"ledger unreadable: {e}") from e
        for i, x in enumerate(lines):
            try:
                recs.append(json.loads(x, parse_constant=_reject_constant))
            except ValueError as e:
                raise Fail(f"ledger line {i + 1}: {e}") from e
        if not recs:
            raise Fail("ledger empty")
        return f"ledger {len(recs)} entries"

    def scenarios():
        errs = []
        names = {r["scenario"] for r in recs if r.get("kind") == "scenario"}
        unknown = names - set(WAL_SCENARIOS)
        if unknown:
            errs.append(f"unnamed scenarios {sorted(unknown)}")
        missing = set(WAL_SCENARIOS) - names
        if missing:
            errs.append(f"scenarios never run {sorted(missing)}")
        bin_sha = (proof.get("prototype_hashes") or {}).get("walproof_binary")
        for r in recs:
            n = f"{r.get('scenario')}.a{r.get('attempt')}"
            cap = WAL_LIMITS["campaign_s" if r.get("kind") == "campaign" else "scenario_s"]
            wall = finite_positive(r.get("wall_s"), f"{n}.wall_s")
            if wall > cap + WAL_LIMITS["poll_s"]:
                errs.append(f"{n} wall {wall}s > cap {cap}s")
            rss = r.get("peak_tree_rss_kb_sampled")
            if not isinstance(rss, int) or rss <= 0 or rss > WAL_LIMITS["rss_kb"]:
                errs.append(f"{n} RSS {rss!r} missing or above cap")
            for k in ("stdout", "stderr", "rss_timeline"):
                if sha_file(ex / r[k]) != r[f"{k}_sha256"]:
                    errs.append(f"{n} {k} sha256 mismatch")
            if r.get("outcome") != "exited" or r.get("exit_code") != 0:
                errs.append(f"{n} outcome {r.get('outcome')} exit {r.get('exit_code')}")
            out = _last_json(ex / r["stdout"])
            if not out or out.get("pass") is not True or not out.get("checks"):
                errs.append(f"{n} no passing result")
            elif bin_sha and out.get("binary_sha256") != bin_sha:
                errs.append(f"{n} ran a different binary")
        if errs:
            raise Fail("; ".join(errs))
        return f"{len(names)} named scenarios, receipts intact"

    def campaign():
        camp = [r for r in recs if r.get("kind") == "campaign"]
        artifacts = sorted(p.name for p in ex.glob(f"{WAL_CAMPAIGN}.a*.stdout"))
        if len(artifacts) > len(camp):
            raise Fail(f"campaign artifacts without ledger entry (interrupted run): {artifacts}")
        if len(camp) != 1:
            raise Fail(f"{len(camp)} campaign entries (exactly one required)")
        return "one ledgered campaign"

    def aggregate():
        total = sum(float(r["wall_s"]) for r in recs)
        rec = w / "c01-reconciliation.json"
        if rec.exists():
            c = load_json(rec)
            unledgered = c.get("timeline", {}).get("wall_clock_elapsed_s")
            if c.get("ledger_entry", "").startswith("absent"):
                total += finite_positive(unledgered, "c01 wall_clock_elapsed_s")
        if total > WAL_LIMITS["aggregate_s"]:
            raise Fail(f"aggregate wall clock {total:.0f}s > {WAL_LIMITS['aggregate_s']}s")
        acc = proof.get("accounting") or {}
        if acc.get("rss_status", "verified") != "verified":
            raise Fail(f"RSS {acc.get('rss_status')}")
        return f"aggregate {total:.0f}s"

    def hashes():
        ph = proof.get("prototype_hashes")
        if not isinstance(ph, dict) or not ph:
            raise Fail("prototype_hashes missing")
        bad = [k for k, v in ph.items() if "/" in k and sha_file(Path(k)) != v]
        binp = Path("scripts/repair/wal-proof/proto/target/release/walproof")
        if sha_file(binp) != ph.get("walproof_binary"):
            bad.append("walproof_binary")
        if bad:
            raise Fail(f"stale prototype hashes: {bad}")
        return "prototype hashes current"

    def artifacts_present():
        errs = []
        for f in ("protocol-state-table.md",):
            if not (w / f).is_file():
                errs.append(f"missing {f}")
        for f in ("repair-budget.json", "repair-decision.md", "measurement-contract.json"):
            if not (w / "prior-approved" / f).is_file():
                errs.append(f"prior approved {f} not preserved")
        for k in ("proposed_repair_decision", "proposed_repair_budget"):
            v = proof.get(k)
            if not isinstance(v, str) or not (w / v).is_file():
                errs.append(f"{k} missing")
        b = proof.get("proposed_repair_budget")
        if isinstance(b, str) and (w / b).is_file():
            bud = load_json(w / b)
            for fld in WAL_RECOVERY_FIELDS:
                finite_positive((bud.get("metrics") or {}).get(fld, {}).get("value"), f"budget {fld}")
        if errs:
            raise Fail("; ".join(errs))
        return "proposal artifacts present"

    guard("status", status)
    guard("required cases", cases)
    guard("ledger", ledger)
    if recs:
        guard("scenarios", scenarios)
        guard("campaign", campaign)
        guard("aggregate", aggregate)
    guard("prototype hashes", hashes)
    guard("artifacts", artifacts_present)
    if fails:
        raise Fail(" | ".join(fails) + (f" (passed: {'; '.join(passed)})" if passed else ""))
    return passed


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("mode", choices=["capture", "diagnosis", "budget", "acceptance", "negative-controls", "wal-proof"])
    ap.add_argument("--evidence", default=str(EVIDENCE))
    ap.add_argument("--approved-budget-sha256", default=None)
    ap.add_argument("--budget", default=None, help="budget file (default EVIDENCE/repair-budget.json)")
    a = ap.parse_args()
    ev = Path(a.evidence)
    if a.mode == "acceptance":
        print(json.dumps({"mode": a.mode, "ok": False, "error": "not implemented in capture-reproduce skeleton"}))
        return 2
    fn = {
        "capture": mode_capture,
        "diagnosis": mode_diagnosis,
        "budget": lambda e: mode_budget(e, a.approved_budget_sha256, Path(a.budget) if a.budget else None),
        "negative-controls": mode_negative_controls,
        "wal-proof": mode_wal_proof,
    }[a.mode]
    try:
        passed = fn(ev)
    except Fail as e:
        print(json.dumps({"mode": a.mode, "ok": False, "error": str(e)}))
        return 1
    except (KeyError, TypeError) as e:
        print(json.dumps({"mode": a.mode, "ok": False, "error": f"malformed evidence: {type(e).__name__}: {e}"}))
        return 2
    print(json.dumps({"mode": a.mode, "ok": True, "passed": passed}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
