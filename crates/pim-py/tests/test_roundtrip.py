"""SC9 (Python half): pyo3 binding round-trips a node into pydantic v2 models."""

from __future__ import annotations

import json
from pathlib import Path

import pim
import pytest
from pim import ApplyReport, Edge, ExternalRef, Node, PimError, Store

CRATE = Path(__file__).resolve().parent.parent


def test_roundtrip(tmp_path: Path) -> None:
    # A directory path is a persistent LadybugDB store reached through its
    # owner (the package's bundled, verified pim-owner).
    db = str(tmp_path / "store")
    store = Store(db)
    assert store.backend == "ladybug"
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

    # Reopen: the node must come back from the store's journal.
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
    raw_node = Store(db)._inner.get(nid)
    assert raw_node is not None
    raw = json.loads(raw_node)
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


def test_persistent_handles_share_current_state(tmp_path: Path) -> None:
    """Two handles (own writer replicas) on one persistent store read each
    other's committed writes without reopening."""
    path = tmp_path / "shared"
    a, b = Store(path, replica="rep-a"), Store(path, replica="rep-b")
    nid = a.create("issue", {"title": "t"})
    assert b.get(nid) is not None
    b.apply([{"target": nid, "by": "bob", "op": {"op": "comment", "body": "hi"}}])
    node = a.get(nid)
    assert node is not None
    (c,) = node.comments or []
    assert c.stamp.replica.root == "rep-b" and c.by is not None and c.by.root == "bob"


def test_native_identity_reports_the_bundled_owner() -> None:
    ident = pim.native_identity()
    assert ident["native"]["library_source"] == "release:LadybugDB/ladybug/v0.22.3"
    assert ident["native_verified"] is True
    assert ident["owner"]["ok"] is True, ident["owner"]
    assert ident["owner"]["identity"] == ident["expected_owner"]


def test_regular_file_is_refused_unchanged(tmp_path: Path) -> None:
    db = tmp_path / "foreign.db"
    before = b"unrelated application data"
    db.write_bytes(before)
    with pytest.raises(PimError) as ei:
        Store(db)
    assert ei.value.code == "unsupported"
    assert db.read_bytes() == before


@pytest.mark.parametrize(
    ("bad", "key"),
    [
        ({"op": {"op": "label_add", "label": "x"}, "extra": 1}, 'unknown key "extra"'),
        ({"by": 42, "op": {"op": "label_add", "label": "x"}}, '"by"'),
        ({"target": 42, "op": {"op": "label_add", "label": "x"}}, '"target"'),
        ({"target": "zz", "op": {"op": "label_add", "label": "x"}}, '"target"'),
    ],
)
def test_envelope_is_refused(bad: dict, key: str) -> None:
    # #47: the envelope accepts exactly op, target and by.
    store = Store()
    a = store.create("issue")
    before = store.query()
    with pytest.raises(ValueError, match=r"^\[invalid_args\]") as ei:
        store.apply([{"target": a, "op": {"op": "label_add", "label": "x"}}, bad])
    assert "mutation 1" in str(ei.value) and key in str(ei.value)
    assert store.query() == before


def test_envelope_valid_forms() -> None:
    store = Store()
    a = store.create("issue")
    b = store.create("issue")
    report = store.apply(
        [
            {"op": {"op": "create", "kind": "rule"}},
            {"target": a, "op": {"op": "label_add", "label": "t"}},
            {"target": a, "by": "alice", "op": {"op": "label_add", "label": "b"}},
            {"target": None, "by": None, "op": {"op": "create", "kind": "rule"}},
            {"target": a, "op": {"op": "edge_add", "to": b, "type": "blocks"}},
            {"target": a, "op": {"op": "ref_add", "kind": "url", "target": "https://example.com"}},
        ]
    )
    assert len(report.created) == 2
    node = store.get(a)
    assert node is not None and node.labels == ["b", "t"]
    assert node.edges_out is not None and node.edges_out[0].to.root == b
    assert node.refs is not None and node.refs[0].target == "https://example.com"


def test_malformed_last_mutation_writes_nothing(tmp_path: Path) -> None:
    store = Store()
    a = store.create("issue")
    before = store.query()
    with pytest.raises(ValueError, match=r"^\[invalid_args\].*mutation 1"):
        store.apply([{"op": {"op": "create", "kind": "issue"}}, {"target": a, "by": 7, "op": {"op": "close"}}])
    assert store.query() == before

    file = tmp_path / "s.edn"
    store = Store(f"edn:{file}")
    a = store.create("issue")
    data = file.read_bytes()
    with pytest.raises(ValueError, match=r"^\[invalid_args\].*mutation 1"):
        store.apply([{"op": {"op": "create", "kind": "issue"}}, {"target": a, "op": {"op": "close"}, "x": 1}])
    store.close()
    assert file.read_bytes() == data
