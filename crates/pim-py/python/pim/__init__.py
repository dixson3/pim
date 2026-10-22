"""pim agent memory: Python binding.

    from pim import Store
    store = Store("/tmp/pim.db")            # or Store() for in-memory
    nid = store.create("issue", {"title": "hello"})
    store.apply([{"target": nid, "op": {"op": "label_add", "label": "mem"}}])
    node = store.get(nid)                   # pim.models.Node (pydantic v2) | None
    store.query(kind="issue", label="mem")  # list[Node]

The native module (`pim._native`, pyo3) speaks JSON text; this layer converts
to and from the pydantic models in `pim.models`, which are generated from
pim-core's `schemars` JSON schema (see `scripts/gen_models.py`).
"""

from __future__ import annotations

import json
from typing import Any

from pydantic import BaseModel, TypeAdapter

from . import _native
from ._native import SCHEMA_VERSION, PimError, model_json_schema
from .models import Edge, ExternalRef, Node

__all__ = [
    "SCHEMA_VERSION",
    "ApplyReport",
    "Edge",
    "ExternalRef",
    "Node",
    "PimError",
    "Store",
    "model_json_schema",
]

_NODES = TypeAdapter(list[Node])


class ApplyReport(BaseModel):
    """What one `Store.apply` did."""

    created: list[str]
    iotas: int


class Store:
    """A SQLite-backed pim store (pim-sqlite)."""

    def __init__(self, path: str = ":memory:", replica: str | None = None, namespace: str | None = None) -> None:
        self._inner = _native.Store(path, replica, namespace)

    @property
    def namespace(self) -> str:
        return self._inner.namespace

    def apply(self, mutations: list[dict[str, Any]], namespace: str | None = None) -> ApplyReport:
        """Apply mutations `{"target"?, "by"?, "op": {...}}` atomically."""
        return ApplyReport.model_validate_json(self._inner.apply(json.dumps(mutations), namespace))

    def create(self, kind: str, props: dict[str, Any] | None = None, namespace: str | None = None) -> str:
        """Create one node; returns its 64-hex id."""
        return self._inner.create(kind, None if props is None else json.dumps(props), namespace)

    def get(self, id: str) -> Node | None:
        raw = self._inner.get(id)
        return None if raw is None else Node.model_validate_json(raw)

    def query(
        self,
        *,
        kind: str | None = None,
        status: str | None = None,
        label: str | None = None,
        ids: list[str] | None = None,
        limit: int | None = None,
        namespace: str | None = None,
    ) -> list[Node]:
        """Nodes where every given filter matches, in id order."""
        q = {"kind": kind, "status": status, "label": label, "ids": ids, "limit": limit}
        q = {k: v for k, v in q.items() if v is not None}
        return _NODES.validate_json(self._inner.query(json.dumps(q), namespace))
