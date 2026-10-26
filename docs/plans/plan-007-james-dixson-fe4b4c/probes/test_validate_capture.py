"""Negative controls for probes/validate_capture.py (plan-007 Issue 3.1).

Each test copies the packaged capture (capture/, evidence/) into a temp bundle, breaks one thing,
and requires the validator to report an error in the right section. A positive control requires
the untouched copy to validate clean.
"""
from __future__ import annotations

import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
BUNDLE = HERE.parent
sys.path.insert(0, str(HERE))
import validate_capture as vc  # noqa: E402


class Mutations(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="plan007-vc-"))
        for d in ("capture", "evidence"):
            shutil.copytree(BUNDLE / d, self.tmp / d)
        # The docs section is exercised only for targeted mutations: link checks to the pim repo's
        # apps/ (outside the bundle) cannot resolve in a temp copy, so it has no positive control here;
        # the real bundle's docs section is validated by `validate_capture.py --section docs`.

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def edit_json(self, rel, fn):
        p = self.tmp / rel
        d = json.loads(p.read_text())
        fn(d)
        p.write_text(json.dumps(d))

    def errors(self, section):
        return vc.run(self.tmp, section).errors

    def assertRejects(self, section, needle):
        errs = self.errors(section)
        self.assertTrue(any(needle in e for e in errs), f"expected an error containing {needle!r}; got {errs[:5]}")

    # ---------------------------------------------------------------- positive control
    def test_untouched_copy_validates(self):
        for s in ("sources", "contracts", "baseline", "requirements"):
            with self.subTest(section=s):
                self.assertEqual(self.errors(s), [])

    # ---------------------------------------------------------------- sources
    def test_rejects_invalid_disposition(self):
        self.edit_json("capture/call-sites.json", lambda d: d["candidates"][0].update(disposition="probably"))
        self.assertRejects("sources", "bad disposition")

    def test_rejects_duplicate_call_site_id(self):
        self.edit_json("capture/call-sites.json", lambda d: d["candidates"][1].update(id=d["candidates"][0]["id"]))
        self.assertRejects("sources", "duplicate call-site ids")

    def test_rejects_unclassified_source_paths(self):
        self.edit_json("capture/source-manifest.json", lambda d: d["scope"].update(unclassified=["x/y.py"]))
        self.assertRejects("sources", "unclassified")

    def test_rejects_candidate_outside_scope(self):
        self.edit_json("capture/call-sites.json", lambda d: d["candidates"][0].update(path="docs/plans/x.md"))
        self.assertRejects("sources", "outside the included scope")

    # ---------------------------------------------------------------- contracts
    def test_rejects_unknown_call_site_link(self):
        self.edit_json("capture/consumer-contracts.json", lambda d: d["contracts"][0]["call_site_ids"].append("CS-0000000000"))
        self.assertRejects("contracts", "unknown call-site id")

    def test_rejects_invalid_classification(self):
        self.edit_json("capture/consumer-contracts.json", lambda d: d["contracts"][0].update(classification="mandatory"))
        self.assertRejects("contracts", "bad classification")

    def test_rejects_unverified_contract(self):
        self.edit_json("capture/consumer-contracts.json",
                       lambda d: d["contracts"][0].update(verification={"status": "flagged", "issues": ["x"]}))
        self.assertRejects("contracts", "source verification not ok")

    def test_rejects_family_without_any_scenario(self):
        self.edit_json("capture/scenarios.json", lambda d: d.update(scenarios=[s for s in d["scenarios"] if s["family"] != "F8"]))
        self.assertRejects("contracts", "family F8 has no scenario")

    def test_rejects_not_run_without_reason(self):
        def f(d):
            s = next(x for x in d["scenarios"] if x["disposition"] == "not-run")
            s.pop("not_run_reason")
        self.edit_json("capture/scenarios.json", f)
        self.assertRejects("contracts", "not-run scenario without reason")

    # ---------------------------------------------------------------- baseline
    def test_rejects_missing_raw_evidence(self):
        res = json.loads((self.tmp / "evidence/baseline/results.json").read_text())
        (self.tmp / res["scenarios"][0]["raw_files"][0]["path"]).unlink()
        self.assertRejects("baseline", "missing raw file")

    def test_rejects_tampered_raw_evidence(self):
        res = json.loads((self.tmp / "evidence/baseline/results.json").read_text())
        p = self.tmp / res["scenarios"][0]["raw_files"][0]["path"]
        p.write_text(p.read_text().replace('"exit": 0', '"exit": 7', 1))
        self.assertRejects("baseline", "hash mismatch")

    def test_rejects_not_run_reported_as_pass(self):
        def f(d):
            r = next(x for x in d["scenarios"] if x["status"] == "not-run")
            r.update(all_checks_matched=True)
        self.edit_json("evidence/baseline/results.json", f)
        self.assertRejects("baseline", "not-run scenario reports a pass")

    def test_rejects_family_measured_without_run(self):
        def f(d):
            d["families"]["F7"].update(run=0)
        self.edit_json("evidence/baseline/results.json", f)
        self.assertRejects("baseline", "F7: disposition measured inconsistent")

    def test_rejects_single_repeat(self):
        def f(d):
            r = next(x for x in d["scenarios"] if x["status"] == "run")
            r.update(repeats=1, raw_files=r["raw_files"][:1])
        self.edit_json("evidence/baseline/results.json", f)
        self.assertRejects("baseline", "needs >= 2 retained raw runs")

    # ---------------------------------------------------------------- requirements
    def test_rejects_unknown_contract_in_requirement(self):
        self.edit_json("capture/requirements.json", lambda d: d["requirements"][0]["contracts"].append("CC-Z-99"))
        self.assertRejects("requirements", "unknown contract CC-Z-99")

    def test_rejects_unknown_scenario_in_requirement(self):
        self.edit_json("capture/requirements.json", lambda d: d["requirements"][0]["scenarios"].append("S-F0-00"))
        self.assertRejects("requirements", "unknown scenario")

    def test_rejects_fabricated_measurement(self):
        def f(d):
            r = next(x for x in d["requirements"] if x["evidence_status"] == "source-only")
            r.update(evidence_status="measured-consistent")
        self.edit_json("capture/requirements.json", f)
        self.assertRejects("requirements", "cites no scenario that ran")

    def test_rejects_unknown_that_cites_a_measurement(self):
        self.edit_json("capture/requirements.json",
                       lambda d: d["requirements"][0].update(evidence_status="unknown"))
        self.assertRejects("requirements", "but cites a measured scenario")

    def test_rejects_divergence_claim_without_divergent_scenario(self):
        def f(d):
            r = next(x for x in d["requirements"] if x["id"] == "R-03")
            r.update(evidence_status="measured-divergent")
        self.edit_json("capture/requirements.json", f)
        self.assertRejects("requirements", "no cited scenario diverged")

    def test_rejects_unmapped_contract(self):
        def f(d):
            for r in d["requirements"]:
                r["contracts"] = [c for c in r["contracts"] if c != "CC-A-31"]
        self.edit_json("capture/requirements.json", f)
        self.assertRejects("requirements", "contracts not mapped")

    def test_rejects_invalid_boundary(self):
        self.edit_json("capture/requirements.json", lambda d: d["requirements"][0].update(boundary="core"))
        self.assertRejects("requirements", "bad boundary")

    def test_rejects_consistent_row_citing_diverging_scenario(self):
        def f(d):
            r = next(x for x in d["requirements"] if x["id"] == "R-18")
            r.update(evidence_status="measured-consistent")
        self.edit_json("capture/requirements.json", f)
        self.assertRejects("requirements", "measured-consistent while citing a diverging scenario")

    def test_rejects_verdict_that_hides_failed_checks(self):
        def f(d):
            r = next(x for x in d["scenarios"] if x["id"] == "S-F6-01")
            r["interpretation"]["verdict"] = "matches-consumer"
        self.edit_json("evidence/baseline/results.json", f)
        self.assertRejects("baseline", "non-diverging verdict without a recorded revision")

    def test_rejects_tmp_host_path_in_raw(self):
        res = json.loads((self.tmp / "evidence/baseline/results.json").read_text())
        p = self.tmp / res["scenarios"][0]["raw_files"][0]["path"]
        d = json.loads(p.read_text())
        d["calls"][0]["stdout"] += "/private/tmp/plan007-fx-abcdef12/work"
        p.write_text(json.dumps(d))
        import hashlib  # re-hash so the host-path rule, not the hash rule, is what fires
        res["scenarios"][0]["raw_files"][0]["sha256"] = hashlib.sha256(p.read_bytes()).hexdigest()
        (self.tmp / "evidence/baseline/results.json").write_text(json.dumps(res))
        self.assertRejects("baseline", "host path")

    # ---------------------------------------------------------------- docs
    def test_rejects_missing_handoff_section(self):
        p = self.tmp / "capture/handoff.md"
        p.write_text(p.read_text().replace("## For #23", "## Notes"))
        self.assertRejects("docs", "missing section '## For #23'")

    def test_rejects_missing_document(self):
        (self.tmp / "capture/non-beads-scenarios.md").unlink()
        self.assertRejects("docs", "missing or trivially short: capture/non-beads-scenarios.md")


if __name__ == "__main__":
    unittest.main()
