"""Tests for probes/validate_package.py (plan-008 Issue 3.2; stdlib unittest).

Run: uv run --no-project python -m unittest discover -s <bundle>/probes -p 'test_*.py'

Positive: the real bundle validates. Negative: every mutation is made on a TEMPORARY COPY of the
bundle (the real bundle is only read) and must be rejected: omitted/empty coverage, a tested cell
without results, fake passes, stale evidence, unexplained cells, and unsupported claims presented
as measurements. MIT, James Dixson.
"""

from __future__ import annotations

import json
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from collections import Counter
from pathlib import Path

PROBES = Path(__file__).resolve().parent
sys.dont_write_bytecode = True  # keep the bundle free of __pycache__ for the imported validator
sys.path.insert(0, str(PROBES))
import validate_package as vp  # noqa: E402
import collect  # noqa: E402

BUNDLE = vp.DEFAULT_BUNDLE


def load(p: Path):
    return json.loads(p.read_text(encoding="utf-8"))


def save(p: Path, data) -> None:
    p.write_text(json.dumps(data, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")


def rehash(r: dict) -> None:
    r["evidence_hash"] = vp.evidence_hash(r)


def recount(ev: dict) -> None:
    rs = ev["results"]
    ev["counts"] = {
        "by_verdict": dict(sorted(Counter(r["verdict"] for r in rs).items())),
        "by_layer": dict(sorted(Counter(r["layer"] for r in rs).items())),
        "by_candidate": dict(sorted(Counter(r["candidate"] for r in rs).items())),
    }


def joined(errs: dict) -> str:
    return "\n".join(e for es in errs.values() for e in es)


class BundleCopy(unittest.TestCase):
    """Each test gets a fresh copy; the real bundle is never written."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="p8-validate-")
        self.b = Path(self._tmp.name) / "bundle"
        shutil.copytree(BUNDLE, self.b, ignore=shutil.ignore_patterns("target", "__pycache__"))
        self.real_before = vp.sha256_file(BUNDLE / "evidence/comparison.json")

    def tearDown(self):
        self._tmp.cleanup()
        self.assertEqual(vp.sha256_file(BUNDLE / "evidence/comparison.json"), self.real_before,
                         "a test mutated the real bundle")

    def run_v(self, section="all"):
        return vp.run(self.b, section, use_git=False)

    def assertRejected(self, errs: dict, pattern: str, section: str | None = None):
        text = joined({section: errs[section]} if section else errs)
        self.assertRegex(text, pattern, f"expected rejection matching {pattern!r}; got:\n{text[:3000]}")

    def edit_text(self, rel: str, fn):
        p = self.b / rel
        p.write_text(fn(p.read_text(encoding="utf-8")), encoding="utf-8")

    def edit_result(self, rel: str, rid: str, fn, rehash_it=True):
        p = self.b / rel
        ev = load(p)
        r = next(x for x in ev["results"] if x["result_id"] == rid)
        fn(r)
        if rehash_it:
            rehash(r)
        recount(ev)
        save(p, ev)


class TestRealBundle(unittest.TestCase):
    def test_real_bundle_validates_all_sections(self):
        errs = vp.run(BUNDLE, "all")
        self.assertEqual(joined(errs), "", "the committed bundle must validate")

    def test_cli_coverage_section_exits_zero(self):
        out = subprocess.run([sys.executable, str(PROBES / "validate_package.py"), "--section", "coverage"],
                             capture_output=True, text=True)
        self.assertEqual(out.returncode, 0, out.stdout + out.stderr)


class TestCopyBaseline(BundleCopy):
    def test_unmodified_copy_validates_without_git(self):
        self.assertEqual(joined(self.run_v()), "")

    def test_cli_exits_nonzero_on_tampered_copy(self):
        self.edit_text(vp.ADR, lambda t: t + "\nBogus [measured: R-V-R-S42-a].\n")
        out = subprocess.run([sys.executable, str(PROBES / "validate_package.py"), "--bundle", str(self.b),
                              "--section", "all", "--no-git"], capture_output=True, text=True)
        self.assertEqual(out.returncode, 1, out.stdout)


class TestCoverageRejections(BundleCopy):
    def test_empty_coverage(self):
        p = self.b / "capture/coverage.json"
        cov = load(p)
        cov["family_candidate"] = []
        cov["question_groups"] = []
        save(p, cov)
        self.assertRejected(self.run_v("coverage"), r"empty coverage", "coverage")

    def test_omitted_coverage_cell(self):
        p = self.b / "capture/coverage.json"
        cov = load(p)
        fc = next(x for x in cov["family_candidate"] if x["family"] == "F-02")
        del fc["candidates"]["P"]
        save(p, cov)
        self.assertRejected(self.run_v("coverage"), r"cell F-02 x P: omitted", "coverage")

    def test_tested_cell_without_results(self):
        p = self.b / "evidence/views-only.json"
        ev = load(p)
        ev["results"] = [r for r in ev["results"] if not (r["family"] == "F-01" and r["candidate"] == "V-rich")]
        recount(ev)
        save(p, ev)
        errs = self.run_v()
        self.assertRejected(errs, r"cell F-01 x V-rich: tested but has no result", "coverage")
        self.assertRejected(errs, r"views-only\.json: sha256 differs", "comparison")

    def test_tested_cell_missing_one_assertion(self):
        p = self.b / "evidence/classes.json"
        ev = load(p)
        ev["results"] = [r for r in ev["results"]
                         if not (r["candidate"] == "C-derived" and r["expected"]["assertion"] == "S-49.c")]
        recount(ev)
        save(p, ev)
        self.assertRejected(self.run_v("coverage"), r"F-16 x C-derived: tested but frozen assertions without a "
                                                     r"result: \['S-49\.c'\]", "coverage")

    def test_unsupported_cell_without_explanation(self):
        p = self.b / vp.COMPARISON
        comp = load(p)
        comp["unsupported_cells"] = [u for u in comp["unsupported_cells"]
                                     if not (u["family"] == "F-11" and u["candidate"] == "V-shipped")]
        save(p, comp)
        self.assertRejected(self.run_v("coverage"), r"F-11 x V-shipped: unsupported but not explained", "coverage")

    def test_proposed_contract_item_without_resolution(self):
        p = self.b / vp.COMPARISON
        comp = load(p)
        comp["coverage_resolution"] = [x for x in comp["coverage_resolution"] if x["id"] != "HQ-04"]
        save(p, comp)
        self.assertRejected(self.run_v("coverage"), r"HQ-04: disposition proposed-contract has no "
                                                     r"coverage_resolution", "coverage")

    def test_requirement_without_disposition(self):
        p = self.b / vp.COMPARISON
        comp = load(p)
        comp["requirement_supplements"] = []
        save(p, comp)
        self.assertRejected(self.run_v("coverage"), r"S-11: requirement R-02 has no disposition", "coverage")


class TestEvidenceRejections(BundleCopy):
    def test_fake_pass_proposed_contract_layer(self):
        def mut(r):
            r["layer"], r["verdict"] = "proposed-contract", "pass"
        self.edit_result("evidence/views-only.json", "R-V-R-S01-a", mut)
        errs = self.run_v("evidence")
        self.assertRejected(errs, r"R-V-R-S01-a: fake pass - layer proposed-contract carries verdict pass")
        self.assertRejected(errs, r"schema: .*R-V-R-S01-a|schema: evidence/views-only\.json")

    def test_model_result_relabelled_current_library(self):
        def mut(r):
            r["layer"] = "current-library"
        self.edit_result("evidence/participation.json", "R-PD-P-S13-a", mut)
        self.assertRejected(self.run_v("evidence"), r"R-PD-P-S13-a: candidate P labelled current-library")

    def test_pass_whose_hash_does_not_match_content(self):
        def mut(r):
            r["observed"] = {"value": {"forged": True}}
        self.edit_result("evidence/baseline.json", "R-B-S02-a", mut, rehash_it=False)
        self.assertRejected(self.run_v("evidence"), r"R-B-S02-a: evidence_hash does not match its content")

    def test_unsupported_rewritten_as_pass_with_rehash_is_stale(self):
        def mut(r):
            r["verdict"] = "pass"
        self.edit_result("evidence/baseline.json", "R-B-S39-a", mut)
        errs = self.run_v()
        self.assertRejected(errs, r"evidence/baseline\.json: sha256 differs", "comparison")
        self.assertRejected(errs, r"explanations does not equal the evidence accounting", "comparison")

    def test_frozen_oracle_tampered(self):
        p = self.b / "capture/scenarios.json"
        sc = load(p)
        s = next(x for x in sc["scenarios"] if x["id"] == "S-04")
        s["oracle"][0]["expect"] = "t4 is ready"
        save(p, sc)
        errs = self.run_v("evidence")
        self.assertRejected(errs, r"expected\.oracle differs from the frozen oracle text of S-04")
        self.assertRejected(errs, r"differs from the frozen oracle and capture/oracle-amendments\.md records no")

    def test_negative_control_that_did_not_fail(self):
        p = self.b / "evidence/classes.json"
        ev = load(p)
        ev["negative_controls"][0]["observed_exit"] = 0
        save(p, ev)
        self.assertRejected(self.run_v("evidence"), r"did not reject its flipped expectation")

    def test_control_result_attached_to_candidate(self):
        def mut(r):
            r["note"] = "reproduced"
        self.edit_result("evidence/baseline.json", "R-B-S91-a", mut)
        self.assertRejected(self.run_v("evidence"), r"R-B-S91-a: F-00 control pass lacks")


class TestComparisonRejections(BundleCopy):
    def test_stale_evidence_file_hash(self):
        self.edit_text("evidence/merge-history.json", lambda t: t + "\n")
        self.assertRejected(self.run_v("comparison"), r"merge-history\.json: sha256 differs from the one "
                                                       r"recorded")

    def test_omitted_explanation(self):
        p = self.b / vp.COMPARISON
        comp = load(p)
        x = next(e for e in comp["explanations"] if e["candidate"] == "V-rich" and e["verdict"] == "unsupported")
        dropped = x["result_ids"].pop()
        save(p, comp)
        self.assertRejected(self.run_v("comparison"), re.escape(dropped) + r": unsupported result explained 0 "
                                                                            r"times")

    def test_cell_accounting_mismatch(self):
        p = self.b / vp.COMPARISON
        comp = load(p)
        cell = next(c for c in comp["matrix"] if c["family"] == "F-05" and c["candidate"] == "V-rich")
        cell["by_verdict"] = {"pass": 12}
        save(p, comp)
        self.assertRejected(self.run_v("comparison"), r"matrix does not equal the evidence accounting")

    def test_invalid_explanation_kind(self):
        p = self.b / vp.COMPARISON
        comp = load(p)
        comp["explanations"][0]["kind"] = "fine-actually"
        save(p, comp)
        self.assertRejected(self.run_v("comparison"), r"kind 'fine-actually' not in")


class TestReportRejections(BundleCopy):
    def add_claim(self, claim: str, rel: str = vp.ADR):
        self.edit_text(rel, lambda t: t + f"\nInjected claim {claim}.\n")
        return self.run_v("report")

    def test_model_result_presented_as_measurement(self):
        self.assertRejected(self.add_claim("[measured: R-V-R-S42-a]"),
                            r"\[measured: R-V-R-S42-a\] is candidate-model/pass")

    def test_unsupported_library_result_presented_as_measurement(self):
        self.assertRejected(self.add_claim("[measured: R-B-S39-a]"),
                            r"\[measured: R-B-S39-a\] is current-library/unsupported .*unsupported claim")

    def test_not_run_result_presented_as_measurement(self):
        self.assertRejected(self.add_claim("[measured: R-B-S41-c]"), r"current-library/not-run")

    def test_unsupported_model_result_presented_as_model_pass(self):
        self.assertRejected(self.add_claim("[model: R-C-R-S22-b-drift]", vp.PACKAGE),
                            r"\[model: R-C-R-S22-b-drift\] is candidate-model/unsupported")

    def test_nonexistent_result_cited(self):
        self.assertRejected(self.add_claim("[measured: R-B-S99-z]"), r"cites a nonexistent result")

    def test_untagged_result_id(self):
        self.assertRejected(self.add_claim("as shown by R-B-S02-a"), r"R-B-S02-a outside a citation tag")

    def test_untagged_result_id_in_code_span(self):
        self.assertRejected(self.add_claim("as shown by `R-PD-P-S13-a`"), r"R-PD-P-S13-a outside a citation tag")

    def test_proposed_clause_cited_as_implemented_or_measured(self):
        errs = self.add_claim("[implemented: EV-2] and [measured: EV-2]")
        self.assertRejected(errs, r"\[implemented: EV-2\] but the clause is tagged \[proposed\]")
        self.assertRejected(errs, r"\[measured: EV-2\] cites a non-result id")

    def test_undefined_clause(self):
        self.assertRejected(self.add_claim("[proposed: AD-99]"), r"\[proposed: AD-99\] cites an undefined clause")

    def test_control_used_as_candidate_evidence(self):
        self.assertRejected(self.add_claim("[measured: R-B-S91-a]"), r"uses a known-defect control")

    def test_adr_status_accepted(self):
        self.edit_text(vp.ADR, lambda t: t.replace("\nstatus: proposed\n", "\nstatus: accepted\n", 1))
        self.assertRejected(self.run_v("report"), r"frontmatter status must be 'proposed'")

    def test_matrix_table_inconsistent_with_comparison(self):
        self.edit_text(vp.PACKAGE, lambda t: t.replace("| F-05 | override set/clear/re-include/local narrowing "
                                                       "| 0/12/0 U | 2/10/0 U | 5/7/0 |",
                                                       "| F-05 | override set/clear/re-include/local narrowing "
                                                       "| 0/12/0 U | 2/10/0 U | 12/0/0 |", 1))
        self.assertRejected(self.run_v("report"), r"matrix F-05 x V-rich shows '12/0/0'")

    def test_missing_handoff(self):
        self.edit_text(vp.PACKAGE, lambda t: t.replace("#26", "#2x"))
        self.assertRejected(self.run_v("report"), r"no handoff obligation for #26")

    def test_broken_contract_citation(self):
        self.edit_text("capture/contracts.md", lambda t: t.replace("`R-H-B-S56-a`", "`R-H-B-S56-q`", 1))
        self.assertRejected(self.run_v("report"), r"contracts\.md: cited result R-H-B-S56-q")


class TestSupplementalGuard(BundleCopy):
    """Parent review PR-1: supplemental setup can never silently discharge a frozen assertion."""

    SUPP = "R-V-R-S12-b-supp-deferred"

    def test_real_cell_keeps_supplemental_out_of_frozen_accounting(self):
        comp = load(self.b / vp.COMPARISON)
        cell = next(c for c in comp["matrix"] if c["family"] == "F-04" and c["candidate"] == "V-rich")
        self.assertIn(self.SUPP, cell["supplemental_result_ids"])
        self.assertNotIn(self.SUPP, cell["result_ids"])
        self.assertEqual(cell["results"], len(cell["result_ids"]))
        frozen = {r["result_id"]: r for r in load(self.b / "evidence/views-only.json")["results"]}
        self.assertEqual(frozen["R-V-R-S12-a"]["verdict"], "unsupported")
        self.assertEqual(frozen["R-V-R-S12-b"]["verdict"], "unsupported")
        self.assertEqual(frozen["R-V-R-S12-c"]["verdict"], "not-run")

    def test_supplemental_only_assertion_fails_coverage(self):
        p = self.b / "evidence/views-only.json"
        ev = load(p)
        ev["results"] = [r for r in ev["results"] if r["result_id"] != "R-V-R-S12-a"]
        recount(ev)
        save(p, ev)
        errs = self.run_v("coverage")
        self.assertRejected(errs, r"F-04 x V-rich: tested but frozen assertions without a result: \['S-12\.a'\]",
                            "coverage")
        self.assertRejected(errs, r"R-V-R-S12-a-supp-deferred: supplemental result for V-rich:S-12\.a has no "
                                  r"non-supplemental result", "coverage")

    def test_supplemental_cited_as_model_or_measured_or_gap_fails(self):
        self.edit_text(vp.ADR, lambda t: t + f"\nInjected [model: {self.SUPP}], [measured: {self.SUPP}] and "
                                             f"[gap: {self.SUPP}].\n")
        errs = self.run_v("report")
        for tag in ("model", "measured", "gap"):
            self.assertRejected(errs, re.escape(f"[{tag}: {self.SUPP}] is a supplemental result"), "report")

    def test_supplemental_tag_only_for_supplemental_results(self):
        self.edit_text(vp.PACKAGE, lambda t: t + "\nInjected [supplemental: R-V-R-S42-a].\n")
        self.assertRejected(self.run_v("report"), r"\[supplemental: R-V-R-S42-a\] is not a supplemental result",
                            "report")

    def test_supplemental_tag_accepted_for_supplemental_result(self):
        self.edit_text(vp.PACKAGE, lambda t: t + f"\nInjected [supplemental: {self.SUPP}].\n")
        self.assertEqual(self.run_v("report")["report"], [])

    def test_supplemental_relabelled_without_note_marker_is_detected(self):
        def mut(r):
            r["note"] = r["note"].removeprefix("supplemental: ")
        self.edit_result("evidence/views-only.json", self.SUPP, mut)
        self.assertRejected(self.run_v("evidence"), re.escape(self.SUPP) + r": supplemental markers inconsistent",
                            "evidence")

    def test_supplemental_note_on_non_supplemental_id_is_detected(self):
        def mut(r):
            r["note"] = "supplemental: ungranted setup relabelled as a frozen result"
        self.edit_result("evidence/views-only.json", "R-V-R-S42-a", mut)
        self.assertRejected(self.run_v("evidence"), r"R-V-R-S42-a: supplemental markers inconsistent", "evidence")

    def test_supplemental_never_satisfies_mandatory_measurement(self):
        p = self.b / "probes/suites.json"
        m = load(p)
        s = next(x for x in m["suites"] if x["suite"] == "views_only")
        s["measurements"][0]["results"].append(self.SUPP)
        save(p, m)
        self.assertRejected(self.run_v("evidence"), re.escape(self.SUPP) + r" is supplemental \(never satisfies a "
                                                                       r"mandatory measurement\)", "evidence")

    def test_declared_cost_citing_supplemental_needs_flag(self):
        p = self.b / vp.COMPARISON
        comp = load(p)
        row = next(x for x in comp["declared_costs"]["V-rich"]["writes_per_intent"]
                   if self.SUPP in x.get("result_ids", []))
        del row["supplemental"]
        save(p, comp)
        self.assertRejected(self.run_v("comparison"), re.escape(self.SUPP) + r" is supplemental but the row's "
                                                                            r"'supplemental' flag is False",
                            "comparison")


class TestCollectSupplementalGuard(unittest.TestCase):
    """The run-time collector applies the same supplemental rules as the package validator."""

    @staticmethod
    def res(rid, assertion, note="", cand="V-rich"):
        return {"result_id": rid, "candidate": cand, "note": note, "expected": {"assertion": assertion}}

    def test_supplemental_only_assertion_rejected(self):
        errs = collect.supplemental_errors([self.res("R-V-R-S12-a-supp-x", "S-12.a", "supplemental: x")])
        self.assertTrue(any("has no non-supplemental result" in e for e in errs), errs)

    def test_marker_mismatch_rejected(self):
        errs = collect.supplemental_errors([self.res("R-V-R-S12-a", "S-12.a", ""),
                                            self.res("R-V-R-S12-a-supp-x", "S-12.a", "relabelled")])
        self.assertTrue(any("supplemental markers inconsistent" in e for e in errs), errs)

    def test_paired_supplemental_accepted(self):
        self.assertEqual(collect.supplemental_errors([self.res("R-V-R-S12-a", "S-12.a", "by-design"),
                                                      self.res("R-V-R-S12-a-supp-x", "S-12.a",
                                                               "supplemental: x")]), [])

    def test_supplemental_detection_matches_validator(self):
        for rid, note in (("R-V-R-S12-a-supp-deferred", "supplemental: y"), ("R-V-R-S12-a", "by-design"),
                          ("R-V-R-S12-a-supp", ""), ("R-V-R-S12-a-supplement", "")):
            r = {"result_id": rid, "note": note}
            self.assertEqual(collect.is_supplemental(r), vp.is_supplemental(r), rid)

    # Confirmation finding PF-3: `scenario_accept` ignores supplemental results.
    @staticmethod
    def mres(rid, scenario, verdict, note=""):
        return {"result_id": rid, "scenario": scenario, "verdict": verdict, "note": note,
                "candidate": "V-rich", "expected": {"assertion": scenario + ".a"}}

    MEAS = {"id": "M-TEST", "scenarios": ["S-12"], "results": ["R-V-R-S04-b"]}

    def _missing(self, results):
        return collect.measurement_missing(self.MEAS, {r["result_id"]: r for r in results}, results)

    def test_scenario_accept_ignores_supplemental_pass(self):
        rs = [self.mres("R-V-R-S04-b", "S-04", "pass"),
              self.mres("R-V-R-S12-a", "S-12", "unsupported", "by-design"),
              self.mres("R-V-R-S12-a-supp-deferred", "S-12", "pass", "supplemental: x")]
        missing = self._missing(rs)
        self.assertTrue(any(m.startswith("S-12: no result with verdict in") for m in missing), missing)

    def test_scenario_accept_ignores_note_only_supplemental(self):
        rs = [self.mres("R-V-R-S04-b", "S-04", "pass"),
              self.mres("R-V-R-S12-a", "S-12", "pass", "supplemental: relabelled id")]
        self.assertTrue(any(m.startswith("S-12:") for m in self._missing(rs)))

    def test_scenario_accept_satisfied_by_frozen_pass(self):
        rs = [self.mres("R-V-R-S04-b", "S-04", "pass"),
              self.mres("R-V-R-S12-a", "S-12", "pass"),
              self.mres("R-V-R-S12-a-supp-deferred", "S-12", "pass", "supplemental: x")]
        self.assertEqual(self._missing(rs), [])

    def test_listed_supplemental_result_rejected(self):
        meas = dict(self.MEAS, results=["R-V-R-S12-a-supp-deferred"])
        rs = [self.mres("R-V-R-S12-a", "S-12", "pass"),
              self.mres("R-V-R-S12-a-supp-deferred", "S-12", "pass", "supplemental: x")]
        missing = collect.measurement_missing(meas, {r["result_id"]: r for r in rs}, rs)
        self.assertTrue(any("=supplemental" in m for m in missing), missing)


if __name__ == "__main__":
    unittest.main()
