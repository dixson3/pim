"""Process runs through the Python binding (plan edn-native-pim P6).

This is the shape Momotron drives: PIM decides what is actionable and
records the results Momotron reports; nothing here runs an agent or check.
"""

from __future__ import annotations

from pathlib import Path

import pytest

import pim
from pim import PimError

ROOT = Path(__file__).resolve().parents[3]
F04 = ROOT / "crates/pim-document/tests/fixtures/valid/research-process.edn"
OPTS = {"actor": "momotron", "replica": "r-p"}


def actionable(data: dict) -> list[str]:
    return [a["element"] for a in data["actionable"]]


@pytest.fixture()
def inst(tmp_path: Path) -> Path:
    out = tmp_path / "research.edn"
    pim.doc_instantiate(F04, out, instance_id="run-inst", **OPTS)
    return out


def drive(path: Path, run: str, element: str, frozen: bool = False, **complete: object) -> dict:
    occ = f"{run}:research/{element}"
    claimed = pim.doc_run_claim(path, occ, frozen=frozen, **OPTS)["result"]
    return pim.doc_run_complete(
        path, occ, attempt=claimed["attempt"], frozen=frozen, **complete, **OPTS
    )["result"]


def test_t1_trace_with_frozen_resume(inst: Path, tmp_path: Path) -> None:
    # Dependency readiness is not process activation.
    with pytest.raises(PimError) as ei:
        pim.doc_ready(inst)
    assert ei.value.code == "invalid_args"

    started = pim.doc_run_start(inst, "research", **OPTS)["result"]
    run = started["run"]
    assert actionable(started) == ["research/retrieve"]
    seen = [actionable(started)]
    for el in ["retrieve", "assess", "synthesize"]:
        seen.append(actionable(drive(inst, run, el, outputs={"artifact": el})))
    seen.append(actionable(drive(inst, run, "critique", outputs={"route": "accept"})))
    assert pim.doc_run_ready(inst, run)["actionable"][0]["kind"] == "exclusive-gateway"

    db = tmp_path / "research.db"
    assert pim.doc_freeze(inst, db)["status"] == "restored"
    assert actionable(pim.doc_run_ready(db, run, frozen=True)) == ["research/sufficient"]
    g = drive(db, run, "sufficient", frozen=True)
    assert g["selection"] == "accept"
    seen.append(actionable(g))
    done = drive(db, run, "package", frozen=True, outputs={"report": "r.md"}, result={"status": "succeeded"})
    seen.append(actionable(done))
    assert seen == [
        ["research/retrieve"],
        ["research/assess"],
        ["research/synthesize"],
        ["research/critique"],
        ["research/sufficient"],
        ["research/package"],
        [],
    ]
    assert done["run_status"] == "completed"
    show = pim.doc_run_show(db, run, frozen=True)
    states = {o["element"]: o["status"] for o in show["occurrences"]}
    assert states["research/refine"] == "skipped"
    assert all(s == "succeeded" for e, s in states.items() if e != "research/refine")
    package = next(o for o in show["occurrences"] if o["element"] == "research/package")
    assert package["attempts"][0]["outputs"] == {"report": "r.md"}
    assert package["attempts"][0]["result"] == {"status": "succeeded"}


def test_retry_and_conflicts(inst: Path) -> None:
    run = pim.doc_run_start(inst, "research", **OPTS)["result"]["run"]
    occ = f"{run}:research/retrieve"
    pim.doc_run_claim(inst, occ, **OPTS)
    failed = pim.doc_run_fail(inst, occ, reason="checks failed", **OPTS)["result"]
    assert (failed["status"], failed["cycles"], failed["max_cycles"]) == ("pending", 1, 2)
    second = pim.doc_run_claim(inst, occ, **OPTS)["result"]
    assert second["n"] == 2
    with pytest.raises(PimError) as ei:
        pim.doc_run_claim(inst, occ, **OPTS)
    assert (ei.value.code, ei.value.exit_code) == ("conflict", 4)
    assert ei.value.details["document_code"] == "conflict"
    # Generic form: outputs as a JSON value.
    r = pim.doc("run-complete", {"file": str(inst), "occurrence": occ, "outputs": {"n": 4}}, **OPTS)
    assert r["result"]["status"] == "succeeded"
    show = pim.doc_run_show(inst, run)
    retrieve = next(o for o in show["occurrences"] if o["element"] == "research/retrieve")
    assert [a["status"] for a in retrieve["attempts"]] == ["failed", "succeeded"]
    assert retrieve["attempts"][0]["reason"] == "checks failed"
    with pytest.raises(PimError) as ei:
        pim.doc_run_start(inst, "research", bogus=1, **OPTS)
    assert ei.value.code == "invalid_args"
