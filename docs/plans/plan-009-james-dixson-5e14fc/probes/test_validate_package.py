"""Mutation tests for validate_package.py: each defect class must be REJECTED.

    uv run --no-project python -m unittest discover -s probes -p 'test_*.py'

Each test copies the bundle's package inputs to a temporary directory, applies one mutation and
asserts that the named section fails with the expected message. The clean copy must pass.
"""
from __future__ import annotations

import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
BUNDLE = HERE.parent
VALIDATOR = HERE / "validate_package.py"
PARTS = ["capture", "references", "findings", "evidence", "design", "probes", "assets"]


def run(bundle: Path, section: str):
    r = subprocess.run([sys.executable, str(VALIDATOR), "--section", section, "--bundle", str(bundle)],
                       capture_output=True, text=True, timeout=120)
    return r.returncode, r.stdout + r.stderr


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="plan009-vp-"))
        for p in PARTS:
            shutil.copytree(BUNDLE / p, self.tmp / p, ignore=shutil.ignore_patterns("__pycache__", "logs"))

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def jload(self, rel):
        return json.loads((self.tmp / rel).read_text())

    def jsave(self, rel, d):
        (self.tmp / rel).write_text(json.dumps(d, indent=1) + "\n")

    def rejects(self, section, needle):
        rc, out = run(self.tmp, section)
        self.assertNotEqual(rc, 0, f"{section} accepted a mutated package:\n{out}")
        self.assertIn(needle, out)


class TestClean(Base):
    def test_clean_copy_passes_all_sections(self):
        rc, out = run(self.tmp, "all")
        self.assertEqual(rc, 0, out)


class TestCoverageMutations(Base):
    def test_changed_scenario_setup(self):
        d = self.jload("capture/scenarios.json")
        d["scenarios"][0]["setup"].append({"create": "Z9", "kind": "task", "ns": "a"})
        self.jsave("capture/scenarios.json", d)
        self.rejects("coverage", "scenario setup/oracle changed: S-F01-01")
        self.rejects("evidence", "not bound to frozen scenarios")

    def test_tampered_source_hash(self):
        p = self.tmp / "references/upstream-24.md"
        p.write_text(p.read_text() + "\ntampered\n")
        self.rejects("coverage", "pinned source hash mismatch: references/upstream-24.md")

    def test_duplicate_assertion_id(self):
        d = self.jload("capture/scenarios.json")
        d["scenarios"][1]["assertions"][0]["id"] = d["scenarios"][0]["assertions"][0]["id"]
        self.jsave("capture/scenarios.json", d)
        self.rejects("coverage", "duplicate assertion id")

    def test_untraced_requirement(self):
        d = self.jload("capture/coverage.json")
        d["trace"] = [t for t in d["trace"] if t["id"] != "R-15"]
        self.jsave("capture/coverage.json", d)
        self.rejects("coverage", "untraced inputs")

    def test_amendment_counted_as_frozen(self):
        d = self.jload("capture/coverage.json")
        d["amendments"] = [{"id": "AM-1", "counts_toward_frozen_oracle": True}]
        self.jsave("capture/coverage.json", d)
        self.rejects("coverage", "amendment AM-1 counted toward frozen oracle")


class TestEvidenceMutations(Base):
    def test_missing_result_id(self):
        d = self.jload("evidence/cascade.json")
        gone = d["results"].pop(3)
        self.jsave("evidence/cascade.json", d)
        self.rejects("evidence", "missing results")
        self.assertTrue(gone["assertion"])

    def test_duplicate_result_id(self):
        d = self.jload("evidence/liveness.json")
        d["results"].append(dict(d["results"][0]))
        self.jsave("evidence/liveness.json", d)
        self.rejects("evidence", "duplicate result")

    def test_supplemental_counted_as_frozen(self):
        d = self.jload("evidence/cascade.json")
        x = dict(d["results"][0], supplemental=True)
        d["results"][0] = x
        self.jsave("evidence/cascade.json", d)
        self.rejects("evidence", "tampered/supplemental/amendment result in frozen results")

    def test_model_claimed_as_shipped(self):
        d = self.jload("evidence/cascade.json")
        d["results"][0]["layer"] = "shipped"
        self.jsave("evidence/cascade.json", d)
        self.rejects("evidence", "wrong candidate/layer")

    def test_hidden_ad8_failure(self):
        d = self.jload("evidence/liveness.json")
        for x in d["results"]:
            if x["obligation"] == "OB-02" and x["outcome"] == "fail":
                x["outcome"] = "pass"
                break
        self.jsave("evidence/liveness.json", d)
        self.rejects("evidence", "L AD-8 failed-scenario list inconsistent")

    def test_unsupported_only_family(self):
        d = self.jload("evidence/liveness.json")
        for x in d["results"]:
            if x["family"] == "F09":
                x["outcome"] = "unsupported"
        self.jsave("evidence/liveness.json", d)
        self.rejects("evidence", "family F09 has no executed case")

    def test_undetected_control(self):
        d = self.jload("evidence/cascade.json")
        d["controls"][0]["detected"] = False
        self.jsave("evidence/cascade.json", d)
        self.rejects("evidence", "control NC-01 missing or not detected")

    def test_missing_evidence_file(self):
        (self.tmp / "evidence/merge-history.json").unlink()
        self.rejects("evidence", "missing file merge-history.json")

    def test_pr1_regression_failure_hidden(self):
        d = self.jload("evidence/pr1-regressions.json")
        d["cases"][0]["observed"]["e1_live"] = False
        self.jsave("evidence/pr1-regressions.json", d)
        self.rejects("evidence", "pr1 case PR1-1a expectation does not hold")

    def test_pr1_regression_counted_as_frozen(self):
        d = self.jload("evidence/pr1-regressions.json")
        d["cases"][2]["counts_toward_frozen"] = True
        self.jsave("evidence/pr1-regressions.json", d)
        self.rejects("evidence", "counted toward frozen coverage")

    def test_omitted_survivor_alternative_in_evidence(self):
        d = self.jload("evidence/survivors.json")
        d["comparison"] = [x for x in d["comparison"] if x["policy"] != "replace-sync"]
        self.jsave("evidence/survivors.json", d)
        self.rejects("evidence", "survivor comparison omits an alternative")


class TestReportMutations(Base):
    def test_false_success_totals(self):
        d = self.jload("evidence/comparison.json")
        d["candidates"]["L"]["tally"]["binding"]["pass"] += 1
        d["candidates"]["L"]["tally"]["binding"]["fail"] -= 1
        self.jsave("evidence/comparison.json", d)
        self.rejects("report", "comparison L binding totals do not match evidence")

    def test_comparison_model_as_shipped(self):
        d = self.jload("evidence/comparison.json")
        d["candidates"]["C"]["layer"] = "shipped"
        self.jsave("evidence/comparison.json", d)
        self.rejects("report", "model candidate C labelled shipped")

    def test_omitted_alternative_in_package(self):
        p = self.tmp / "design/decision-package.md"
        p.write_text(p.read_text().replace("ynchroni", "ynchr0ni").replace("YNCHRONI", "YNCHR0NI"))
        self.rejects("report", "decision package omits survivor alternative 'synchroni'")

    def test_adr_claims_accepted(self):
        p = self.tmp / "design/deletion-adr.md"
        p.write_text(p.read_text().replace("status: proposed", "status: accepted", 1))
        self.rejects("report", "ADR frontmatter status is not proposed")

    def test_recommendation_with_contradicted_evidence(self):
        d = self.jload("evidence/comparison.json")
        d["recommendations"][0]["basis"].append("evidence:cascade.json#A-S-F99-01-1")
        self.jsave("evidence/comparison.json", d)
        self.rejects("report", "unresolved or contradicted evidence ref")

    def test_changed_evidence_after_comparison(self):
        d = self.jload("evidence/preview.json")
        d["run"]["elapsed_s"] = 999
        self.jsave("evidence/preview.json", d)
        self.rejects("report", "comparison input changed: preview.json")

    def test_wrong_number_in_package_family_table(self):
        p = self.tmp / "design/decision-package.md"
        t = p.read_text()
        import re
        t2 = re.sub(r"^(\| F05 [^|]*\| \d+ \| )(\d+)/", lambda m: m.group(1) + str(int(m.group(2)) - 1) + "/", t, count=1, flags=re.M)
        self.assertNotEqual(t, t2)
        p.write_text(t2)
        self.rejects("report", "decision package family table F05 mismatch")

    def test_wrong_headline_in_adr(self):
        d = self.jload("evidence/comparison.json")
        n = d["candidates"]["L"]["tally"]["binding"]["pass"]
        p = self.tmp / "design/deletion-adr.md"
        p.write_text(p.read_text().replace(f"{n}/", f"{n + 7}/"))
        self.rejects("report", "deletion-adr.md does not state derived figure")

    def test_supplemental_masquerading_as_frozen_candidate(self):
        d = self.jload("evidence/cascade.json")
        d["supplemental"][0]["candidate"] = "C"
        self.jsave("evidence/cascade.json", d)
        self.rejects("evidence", "supplemental result masquerades as frozen candidate C")

    def test_wrong_figure_in_upstream_draft(self):
        d = self.jload("evidence/comparison.json")
        n = d["candidates"]["C"]["tally"]["binding"]["pass"]
        p = self.tmp / "assets/upstream-drafts/24.md"
        p.write_text(p.read_text().replace(f"{n}/", f"{n - 1}/"))
        self.rejects("report", "upstream draft 24.md does not state derived figure")

    def test_wrong_c0_figure(self):
        p = self.tmp / "design/decision-package.md"
        p.write_text(p.read_text().replace("245 binding pass", "246 binding pass"))
        self.rejects("report", "decision-package.md does not state supplemental C0 figure")

    def test_amendment_presented_as_accepted(self):
        d = self.jload("evidence/comparison.json")
        d["amendments"][0]["status"] = "accepted"
        self.jsave("evidence/comparison.json", d)
        self.rejects("report", "amendment AD-8a not separated/unaccepted")


if __name__ == "__main__":
    unittest.main()
