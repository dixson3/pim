"""Completion guards through the Python binding (ADR 0019).

Author: James Dixson (dixson3). License: MIT.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from pim import Pim, PimError

ROOT = Path(__file__).resolve().parents[3]
ROUNDS = (ROOT / "docs/tutorial/review-rounds.edn").read_text()


def test_guarded_close_reopen_and_verbs(tmp_path: Path) -> None:
    (tmp_path / "rounds.edn").write_text(ROUNDS)
    store = f"ladybug:{tmp_path / 'store'}"
    work = Pim(store, "work", actor="lead", create=True, cwd=tmp_path)
    work.init(str(tmp_path), "issue")
    work.graph_mount({"file": "rounds.edn", "as": "rv"})
    reviews = Pim(store, "reviews", actor="lead", cwd=tmp_path)

    epic = work.run("create", {"title": "Epic", "kind": "epic"})["node"]["id"]
    assert work.guard_enable(epic)["guarded"] is True
    assert work.run("claim", {"id": epic})["node"]["effective_status"] == "in_progress"

    def refused(needle: str) -> None:
        for close in (
            lambda: work.run("close", {"id": epic}),
            lambda: work.node_close({"id": epic}),
            lambda: work.node_update({"id": epic, "status": "closed"}),
        ):
            with pytest.raises(PimError) as ei:
                close()
            assert ei.value.code == "conflict"
            assert "close_guarded" in ei.value.message and needle in ei.value.message

    refused("no sealed hook set")
    work.guard_seal(epic, ["review"], plan="p")
    with pytest.raises(PimError) as ei:
        work.guard_seal(epic, ["other"], plan="p")
    assert "already_sealed" in ei.value.message

    run = reviews.invoke("rv#round", owner=epic, owner_namespace="work", hook="review", plan="p")["run"]
    refused("pending")
    occ = f"{run}:rv#round/review"
    reviews.run("run", {"op": "claim", "target": occ})
    reviews.run("run", {"op": "complete", "target": occ, "outputs": json.dumps({"verdict": "accept"})})
    shown = work.guard_show(epic)
    assert shown["closable"] is True and shown["hooks"][0]["status"] == "satisfied"
    assert work.node_close({"id": epic})["node"]["status"] == "closed"

    reopened = work.node_reopen({"id": epic})
    assert reopened["node"]["props"]["hook_generation"] == 2
    refused("generation 2")
    assert work.guard_show(epic)["seals"][0]["generation"] == 1
