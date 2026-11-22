"""Bounded review rounds through the Python binding (ADR 0018).

Author: James Dixson (dixson3). License: MIT.

One handle per actor on a persistent store; restarts between rounds are
covered by `crates/pim-cli/tests/repeat_cli.rs`.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from pim import Pim, PimError

ROOT = Path(__file__).resolve().parents[3]
ROUNDS = (ROOT / "docs/tutorial/review-rounds.edn").read_text()


def test_review_revise_independent_review_and_stale_accept(tmp_path: Path) -> None:
    (tmp_path / "rounds.edn").write_text(ROUNDS)
    store = f"ladybug:{tmp_path / 'store'}"

    handles: dict[str, Pim] = {}

    def handle(actor: str) -> Pim:
        if actor not in handles:
            handles[actor] = Pim(store, "reviews", actor=actor, create=True, cwd=tmp_path)
        return handles[actor]

    handle("editor").graph_mount({"file": "rounds.edn", "as": "rv"})
    article = handle("editor").run("run", {"op": "start", "target": "rv#article"})["run"]
    owner = f"{article}:rv#article/review-loop"
    handle("editor").run("run", {"op": "claim", "target": owner})

    def advance(subject: str) -> dict:
        return handle("editor").repeat("rv#round", owner=owner, hook="review", subject=subject)

    def review(round_run: str, actor: str, verdict: str) -> None:
        occ = f"{round_run}:rv#round/review"
        h = handle(actor)
        h.run("run", {"op": "claim", "target": occ})
        h.run("run", {"op": "complete", "target": occ, "outputs": json.dumps({"verdict": verdict})})

    r1 = advance("rev-1")["current"]
    with pytest.raises(PimError) as ei:
        handle("editor").run("run", {"op": "claim", "target": f"{r1}:rv#round/review"})
    assert "reviewer_not_independent" in ei.value.message
    review(r1, "alice", "revise")
    with pytest.raises(PimError) as ei:
        advance("rev-1")
    assert "revision_required" in ei.value.message

    r2 = advance("rev-2")["current"]
    review(r2, "bob", "accept")
    # Revised after the accept but before the decision: stale, another round.
    s = advance("rev-3")
    assert s["status"] == "open" and s["rounds"][1]["decision"]["decision"] == "continue"
    r3 = s["current"]
    review(r3, "carol", "accept")
    s = advance("rev-3")
    assert s["status"] == "accepted"
    assert [r["decision"]["decision"] for r in s["rounds"]] == ["continue", "continue", "accept"]
    assert [r["reviewers"] for r in s["rounds"]] == [["alice"], ["bob"], ["carol"]]
    assert handle("editor").rounds(owner, hook="review")["rounds"] == s["rounds"]
    assert handle("editor").run_outcome(article)["outputs"]["subject"]["value"] == "rev-3"
    assert handle("editor").run_outcome(article)["outcome"] == "succeeded"
