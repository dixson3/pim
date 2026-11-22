"""Invocation bindings through the Python binding (ADR 0016).

Author: James Dixson (dixson3). License: MIT.

Two epics get distinct runs of one definition; a retry returns the same run
and commits nothing; drift and recursion raise `PimError("conflict")`;
reverse lookups find the binding.
"""

from __future__ import annotations

from pathlib import Path

import pytest

from pim import Pim, PimError

ROOT = Path(__file__).resolve().parents[3]
PUBLICATION = (ROOT / "docs/tutorial/publication.edn").read_text()
PLAN = """(pim {:format :pim/document :version 1 :role :definition :id "plan"}
  (namespace work {:app issue}
    (epic e1 {:title "First epic"})
    (epic e2 {:title "Second epic"})))
"""


def test_invoke_ensure_drift_recursion_and_lookup(tmp_path: Path) -> None:
    (tmp_path / "plan.edn").write_text(PLAN)
    (tmp_path / "a.edn").write_text(PUBLICATION)
    (tmp_path / "b.edn").write_text(
        PUBLICATION.replace('{:title "Review the draft"', '{:title "Review the draft twice"')
    )
    store = f"ladybug:{tmp_path / 'plan.store'}"
    work = Pim(store, "work", actor="momotron", create=True, cwd=tmp_path)
    work.init(str(tmp_path), "issue")
    work.graph_mount({"file": "plan.edn", "as": "plan1"})
    work.graph_mount({"file": "a.edn", "as": "pub"})
    work.graph_mount({"file": "b.edn", "as": "pub-b"})
    reviews = Pim(store, "reviews", actor="momotron", cwd=tmp_path)

    def ensure(owner: str, **kw: object) -> dict:
        return reviews.invoke(
            kw.pop("process", "pub#publish"),  # type: ignore[arg-type]
            owner=owner,
            hook="review",
            owner_namespace=kw.pop("owner_namespace", "work"),  # type: ignore[arg-type]
            params=kw.pop("params", {"draft": "a.md"}),  # type: ignore[arg-type]
            **kw,  # type: ignore[arg-type]
        )

    r1 = ensure("plan1#e1")
    r2 = ensure("plan1#e2")
    assert r1["status"] == r2["status"] == "created"
    assert r1["run"] != r2["run"]
    assert r1["binding"]["plan"] == "plan1" and r1["binding"]["generation"] == 1

    again = ensure("plan1#e1", generation=1)
    assert again["status"] == "existing" and again["run"] == r1["run"]
    assert reviews.last_command() is None, "a retry commits nothing"

    for kw in ({"params": {"draft": "b.md"}}, {"process": "pub-b#publish"}):
        with pytest.raises(PimError) as ei:
            ensure("plan1#e1", **kw)
        assert ei.value.code == "conflict" and "invocation_drift" in ei.value.message
    with pytest.raises(PimError) as ei:
        ensure("plan1#e1", generation=2)
    assert "stale_generation" in ei.value.message
    with pytest.raises(PimError) as ei:
        ensure(f"{r1['run']}:pub#publish/inspect", owner_namespace="reviews")
    assert "recursive_invocation" in ei.value.message

    listed = reviews.invocations("plan1#e1", owner_namespace="work")["invocations"]
    assert [i["run"] for i in listed] == [r1["run"]]
    caller = reviews.invocation_caller(r1["run"])
    assert caller["binding"]["owner"] == r1["binding"]["owner"]
    assert caller["binding"]["params"] == {"draft": "a.md"}
