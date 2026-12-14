"""Opt-in validation of real results with pydantic over the generated `TypedDict`s (issue #11).

`pydantic.TypeAdapter(pim.NodeResult).validate_python(result)` validates a plain result without
changing what the binding returns. Each generated `TypedDict` sets `__pydantic_config__`, so a
key the schema does not list is refused, nested objects included; the open maps and the
`contract_code` error details stay open. One operation of each family runs on an `edn:` store
and on a `ladybug-memory:` store. docs/contract/data.schema.json is checked against output more
strictly by test_data_schema.py; this test checks the generated types.

Author: James Dixson (dixson3). License: MIT.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pim
import pytest
from pim import Pim, PimError, Store
from pydantic import TypeAdapter, ValidationError


def _valid(shape: Any, value: Any) -> Any:
    return TypeAdapter(shape).validate_python(value)


def _run(store: str, cwd: Path) -> list[tuple[str, Any, Any]]:
    """`(what, type, result)` for one operation of each family on `store`."""
    p = Pim(store, "work", actor="tester", create=True, cwd=cwd)
    out: list[tuple[str, Any, Any]] = []
    a = p.node_create({"kind": "task", "prop-str": ["title=a"], "label": ["x"]})
    out.append(("node_create", pim.NodeResult, a))
    out.append(("last_command", pim.CommandReceipt | None, p.last_command()))
    a_id = a["node"]["id"]
    b_id = p.node_create({"kind": "task"})["node"]["id"]
    out.append(("node_list", pim.NodeListResult, p.node_list()))
    edge = p.edge_add({"from": a_id, "to": b_id, "type": "relates"})
    out.append(("edge_add", pim.EdgeAddResult, edge))
    out.append(("edge_list", pim.EdgeListResult, p.edge_list({"id": a_id})))
    out.append(("edge_rm", pim.EdgeRmResult, p.edge_rm({"from": a_id, "edge": edge["edge"]["id"]})))
    out.append(("label_add", pim.PlainNodeResult, p.label_add({"id": a_id, "label": "l"})))
    out.append(("comment", pim.PlainNodeResult, p.comment({"id": a_id, "text": "hi"})))
    ref = p.ref_add({"node": a_id, "kind": "url", "target": "https://example.org"})
    out.append(("ref_add", pim.RefResult, ref))
    out.append(("ref_list", pim.RefResult, p.ref_list({"node": a_id})))
    added = ref.get("added")
    assert added is not None, "ref add attached a reference"
    out.append(("ref_rm", pim.RefResult, p.ref_rm({"node": a_id, "reference": added["id"]})))
    out.append(("node_close", pim.NodeResult, p.node_close({"id": a_id, "reason": "done"})))
    out.append(("store_identity", pim.StoreIdentity, p.store_identity()))
    with pytest.raises(PimError):
        p.node_show({"id": "f" * 64})
    out.append(("last_error", pim.ErrorPython, p.last_error()))
    p.init(cwd, "issue")
    out.append(("readiness", pim.ReadinessResult, p.builtin("readiness", {"explain": True})))
    if store.startswith("edn:"):
        s = p.read_session()
        out.append(("ReadSession.node_show", pim.NodeResult, s.node_show({"id": a_id})))
        out.append(("ReadSession.readiness", pim.ReadinessResult, s.readiness()))
    out.append(("status", pim.StatusResult, pim.status()))
    return out


@pytest.mark.parametrize("backend", ["edn", "ladybug-memory"])
def test_real_results_validate_against_the_generated_types(tmp_path: Path, backend: str) -> None:
    store = "edn:work.edn" if backend == "edn" else "ladybug-memory:"
    for what, shape, value in _run(store, tmp_path):
        _valid(shape, value)
        assert value == _valid(shape, value), f"{what}: validation changed the value"
    receipt = next(v for w, _s, v in _run(store, tmp_path / "again") if w == "last_command")
    assert (receipt is None) == (backend == "edn"), "edn: issues no receipt; ladybug-memory: does"


@pytest.mark.parametrize("store", ["ladybug-memory", "edn"])
def test_the_low_level_store_raw_json_validates(tmp_path: Path, store: str) -> None:
    st = Store(":memory:" if store == "ladybug-memory" else f"edn:{tmp_path / 's.edn'}")
    report = json.loads(st._inner.apply(json.dumps([{"op": {"op": "create", "kind": "k"}}]), None))
    _valid(pim.ApplyResult, report)
    text = st._inner.get(report["created"][0])
    assert text is not None
    _valid(pim.NodeRecord, json.loads(text))
    st.close()


def _node_result(tmp_path: Path) -> pim.NodeResult:
    return Pim("edn:x.edn", "work", create=True, cwd=tmp_path).node_create({"kind": "task", "prop": ["n=1"]})


def test_an_extra_key_is_refused_at_every_level(tmp_path: Path) -> None:
    good = _node_result(tmp_path)
    for bad in ({**good, "extra": 1}, {**good, "node": {**good["node"], "extra": 1}}):
        with pytest.raises(ValidationError, match="extra"):
            _valid(pim.NodeResult, bad)
    edge = {"id": "e", "type": "t", "from": "a", "to": "b", "props": {}, "from_node": None, "to_node": None}
    with pytest.raises(ValidationError):
        _valid(pim.EdgeView, {**edge, "extra": 1})
    with pytest.raises(ValidationError):
        _valid(pim.EdgeView, {**edge, "from_node": {"kind": "k", "ns": "n", "title": "", "extra": 1}})
    with pytest.raises(ValidationError):
        _valid(pim.NodeResult, {k: v for k, v in good.items() if k != "ns"})


def test_open_maps_stay_open(tmp_path: Path) -> None:
    good = _node_result(tmp_path)
    _valid(pim.NodeResult, {**good, "node": {**good["node"], "props": {"anything": [1, {"x": None}]}}})
    _valid(pim.ErrorDetailsContract, {"contract_code": "result_conflict", "merged": True})
    with pytest.raises(ValidationError):
        _valid(pim.ErrorDetailsGateCommandRefused, {"reason": "gate_command_refused", "gate": "g", "alias": None,
                                                     "commands": [], "extra": 1})
    with pytest.raises(ValidationError):
        _valid(pim.ErrorDetailsEmpty, {"x": 1})
