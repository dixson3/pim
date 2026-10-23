"""SC9 (Python half): pyo3 binding round-trips a node into pydantic v2 models."""

from __future__ import annotations

import json
from pathlib import Path

import pim
import pytest
from pim import ApplyReport, Edge, ExternalRef, Node, PimError, Store

CRATE = Path(__file__).resolve().parent.parent


def test_roundtrip(tmp_path: Path) -> None:
    db = str(tmp_path / "pim.db")
    store = Store(db)
    nid = store.create("issue", {"title": "hello", "priority": 2})
    assert len(nid) == 64

    report = store.apply(
        [
            {"target": nid, "by": "alice", "op": {"op": "label_add", "label": "mem"}},
            {"target": nid, "op": {"op": "ref_add", "kind": "url", "target": "https://example.com", "role": "source"}},
        ]
    )
    assert isinstance(report, ApplyReport)
    assert report.iotas == 2 and report.created == []

    # Reopen: the node must come back from the SQLite journal.
    node = Store(db).get(nid)
    assert isinstance(node, Node)
    assert node.id.root == nid
    assert node.kind == "issue" and node.status == "open"
    assert node.props == {"title": "hello", "priority": 2}
    assert node.labels == ["mem"]
    (ref,) = node.refs or []
    assert isinstance(ref, ExternalRef)
    assert ref.kind.root == "url" and ref.target == "https://example.com" and ref.role == "source"

    # Model -> JSON -> model is lossless against the binding's own JSON.
    raw = json.loads(Store(db)._inner.get(nid))
    assert node.model_dump(mode="json", by_alias=True, exclude_none=True) == raw


def test_edge_and_query() -> None:
    store = Store()
    a = store.create("issue", {"title": "a"})
    b = store.create("rule", {"title": "b"})
    store.apply([{"target": a, "op": {"op": "edge_add", "to": b, "type": "blocks"}}])

    node = store.get(a)
    assert node is not None and node.edges_out is not None
    (edge,) = node.edges_out
    assert isinstance(edge, Edge)
    assert edge.from_.root == a and edge.to.root == b and edge.type == "blocks"

    assert [n.id.root for n in store.query(kind="rule")] == [b]
    assert store.query(kind="issue", label="nope") == []
    assert len(store.query()) == 2
    assert store.get("0" * 64) is None


def test_errors_are_atomic() -> None:
    store = Store()
    with pytest.raises(ValueError, match=r"^\[invalid_args\]"):
        store.apply([{"op": {"op": "create", "kind": "issue"}}, {"op": {"op": "close"}}])
    assert store.query() == []  # nothing from the failed batch was written
    with pytest.raises(ValueError, match=r"^\[invalid_args\]"):
        store.get("not-hex")
    assert issubclass(PimError, Exception)


def test_schema_is_current() -> None:
    """The committed schema (input of the generated models) matches the Rust types."""
    committed = json.loads((CRATE / "schema" / "pim-model.schema.json").read_text())
    assert json.loads(pim.model_json_schema()) == committed, (
        "pim-core model changed: run `uv run crates/pim-py/scripts/gen_models.py`"
    )
    assert {"Node", "Edge", "ExternalRef"} <= committed["$defs"].keys()
