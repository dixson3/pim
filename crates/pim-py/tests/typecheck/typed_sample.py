"""Type-checked, never executed: each annotated call and a required key of its result.

Checked in pyright strict mode by crates/pim-py/scripts/check_types.py (issue #11). Not a
pytest module: nothing here runs.

Author: James Dixson (dixson3). License: MIT.
"""

from __future__ import annotations

from typing import Any, cast

import pim
from pim import Pim, ReadSession, Store


def nodes(p: Pim) -> list[object]:
    made = p.node_create({"kind": "task"})
    node_id: str = made["node"]["id"]
    status: str = made["node"]["effective_status"]
    app: str | None = p.node_show({"id": node_id})["app"]
    listed = p.node_list()
    count: int = listed["count"]
    return [
        status, app, count, listed["nodes"][0]["effective_status"],
        p.node_update({"id": node_id})["node"]["kind"],
        p.node_close({"id": node_id})["node"]["status"],
        p.node_reopen({"id": node_id})["ns"],
        p.node_rm({"id": node_id, "yes": True})["store"],
    ]


def plain_nodes(p: Pim) -> list[object]:
    return [
        p.label_add({"id": "a", "label": "l"})["node"]["status"],
        p.label_rm({"id": "a", "label": "l"})["node"]["id"],
        p.comment({"id": "a", "text": "t"})["node"].get("comments", []),
    ]


def edges(p: Pim) -> list[object]:
    added = p.edge_add({"from": "a", "to": "b", "type": "t"})
    to_node = added["edge"]["to_node"]
    removed = p.edge_rm({"from": "a", "edge": added["edge"]["id"]})
    listed = p.edge_list({"id": "a"})
    return [None if to_node is None else to_node["title"], removed["removed"], removed["from"],
            listed["direction"], listed["edges"][0]["type"]]


def refs(p: Pim) -> list[object]:
    added = p.ref_add({"node": "a", "kind": "url", "target": "https://example.org"})
    return [added["backend"], added.get("added"), p.ref_list({"node": "a"})["refs"][0]["target"],
            p.ref_rm({"node": "a", "reference": "r"}).get("removed")]


def handle(p: Pim) -> list[object]:
    receipt = p.last_command()
    error = p.last_error()
    identity = p.store_identity()
    head = identity["head"]
    return [
        None if receipt is None else receipt["head"]["sequence"],
        None if error is None else error["exit_code"],
        None if error is None else error["details"],
        identity["backend"], head if isinstance(head, str) else None,
    ]


def argument_valued(p: Pim) -> list[object]:
    ready = p.builtin("readiness", {"explain": True})
    other: dict[str, Any] = p.builtin("gate.show", {"gate": "g"})
    made = p.verb("node_create", {"kind": "task"})
    labelled = p.verb("label_add", {"id": "a", "label": "l"})
    untyped: dict[str, Any] = p.verb("app_show", {"app": "issue"})
    ran: dict[str, Any] = p.run("create", {"title": "t"})
    return [ready["ready"][0]["id"], other, made["node"]["effective_status"], labelled["node"]["kind"], untyped, ran]


def lock_wait(p: Pim) -> list[object]:
    bounded = Pim("edn:s.edn", "work", lock_timeout_ms=200)
    made = p.verb("node_create", {"kind": "task"}, lock_timeout_ms=200)
    ready = p.builtin("readiness", {}, lock_timeout_ms=0)
    ran: dict[str, Any] = p.run("create", {"title": "t"}, lock_timeout_ms=200)
    session = p.read_session(lock_timeout_ms=200)
    exported = pim.graph_export("file:out.edn", store="edn:s.edn", lock_timeout_ms=200)
    primer = pim.prime(lock_timeout_ms=200)
    error = p.last_error()
    details: pim.ErrorDetails = {} if error is None else error["details"]
    wait = cast(pim.ErrorDetailsLockWait, details) if "waited_ms" in details else None
    return [
        bounded.store_uri, made["node"]["kind"], ready["ready"], ran, session.cursor, exported, primer,
        None if wait is None else wait["waited_ms"] + wait["lock_timeout_ms"],
    ]


def session(s: ReadSession) -> list[object]:
    return [
        s.node_show({"id": "a"})["node"]["effective_status"],
        s.node_list()["count"],
        s.ref_list({"node": "a"})["backend"],
        s.ref_show({"node": "a", "reference": "r"})["target"],
        s.readiness()["app"],
    ]


def store(st: Store) -> list[object]:
    """The low-level store keeps returning its pydantic models."""
    report: pim.ApplyReport = st.apply([])
    node: pim.Node | None = st.get("a")
    found: list[pim.Node] = st.query(kind="k")
    return [report.iotas, None if node is None else node.kind, len(found)]


def storeless() -> list[object]:
    s = pim.status()
    return [s["version"], s["schema_version"]]
