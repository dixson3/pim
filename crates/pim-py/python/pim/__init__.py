"""pim agent memory: Python binding.

The envelope mirror (plan-005): every method returns the `data` dict the
CLI's `--json` envelope carries; errors raise `PimError(code, message)`:

    from pim import Pim
    pim = Pim("sqlite:/tmp/pim.db", "work", actor="me", create=True)
    pim.init("/tmp", "issue")
    node = pim.node_create({"kind": "task", "prop-str": ["title=hi"]})["node"]
    pim.run("claim", {"id": node["id"]}, by="alice")
    pim.builtin("readiness", {"explain": True})

The original low-level API:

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
import os
from collections.abc import Mapping
from typing import Any

from pydantic import BaseModel, TypeAdapter

from . import _native
from ._native import SCHEMA_VERSION, model_json_schema
from .models import Edge, ExternalRef, Node

__all__ = [
    "SCHEMA_VERSION",
    "VERBS",
    "ApplyReport",
    "Edge",
    "ExternalRef",
    "Node",
    "Pim",
    "PimError",
    "Store",
    "model_json_schema",
]

#: The generic verbs, by their snake_case `Pim` method name.
VERBS: tuple[str, ...] = tuple(_native.VERBS)


class PimError(Exception):
    """A pim error with a stable `code` (`not_found`, `invalid_args`, ...).

    `str(err)` is `[code] message`, the CLI's error line.
    """

    code: str
    message: str

    def __init__(self, code: str, message: str) -> None:
        super().__init__(f"[{code}] {message}")
        self.code = code
        self.message = message

    def __reduce__(self) -> tuple[Any, ...]:
        return (type(self), (self.code, self.message))


_native._set_error_type(PimError)

#: A generic verb's argument object: keys are the CLI long names
#: (`prop-str`, `to-namespace`, ...) or the positional's id; switches are bools.
VerbArgs = Mapping[str, Any]
#: App-command / builtin arguments: strings, with switches as bools.
CommandArgs = Mapping[str, "str | bool"]


def _merge(args: VerbArgs | None, kwargs: dict[str, Any]) -> dict[str, Any]:
    """`args` plus keyword arguments (`prop_str=` -> `"prop-str"`)."""
    out = dict(args or {})
    out.update({k.replace("_", "-"): v for k, v in kwargs.items()})
    return out


class Pim:
    """An open pim store (`sqlite:PATH` / `git:PATH`) over pim-app.

    Mirrors the CLI: each method returns the `data` dict of the `--json`
    envelope; failures raise `PimError(code, message)`.
    """

    def __init__(
        self,
        store: str,
        namespace: str | None = None,
        *,
        actor: str | None = None,
        raw: bool = False,
        cwd: str | os.PathLike[str] | None = None,
        replica: str | None = None,
        create: bool = False,
    ) -> None:
        opts: dict[str, Any] = {"raw": raw, "create": create}
        if actor is not None:
            opts["actor"] = actor
        if cwd is not None:
            opts["cwd"] = os.fspath(cwd)
        if replica is not None:
            opts["replica"] = replica
        self._inner = _native.Pim(os.fspath(store), namespace, json.dumps(opts))

    @property
    def store_uri(self) -> str:
        """The store URI (the envelope `store` field)."""
        return self._inner.store_uri

    @property
    def namespace(self) -> str | None:
        """The namespace this handle was opened on, if one was given."""
        return self._inner.namespace

    def verb(self, name: str, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        """Run generic verb `name` (one of `VERBS`)."""
        return json.loads(self._inner.verb(name, json.dumps(_merge(args, kwargs))))

    def init(
        self,
        dir: str | os.PathLike[str],
        app: str,
        *,
        force: bool = False,
        by: str | None = None,
    ) -> dict[str, Any]:
        """`pim init --app <app>` in `dir`: import `app`, bind this namespace."""
        args: dict[str, Any] = {"force": force}
        if by is not None:
            args["by"] = by
        return json.loads(self._inner.init(os.fspath(dir), app, json.dumps(args)))

    def run(self, command: str, args: CommandArgs | None = None, by: str | None = None) -> dict[str, Any]:
        """Run the bound app's command `command` (template or builtin row)."""
        return json.loads(self._inner.run(command, json.dumps(dict(args or {})), by))

    def builtin(self, id: str, args: CommandArgs | None = None) -> dict[str, Any]:
        """Run builtin `id` (`readiness`, `gate.resolve`, `gate.show`) as the bound app enables it."""
        return json.loads(self._inner.builtin(id, json.dumps(dict(args or {}))))

    # Generic verbs: `args` is a dict (keys = CLI long names); keyword
    # arguments are merged in with `_` -> `-`.

    def node_create(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        return self.verb("node_create", args, **kwargs)

    def node_show(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        return self.verb("node_show", args, **kwargs)

    def node_update(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        return self.verb("node_update", args, **kwargs)

    def node_close(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        return self.verb("node_close", args, **kwargs)

    def node_reopen(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        return self.verb("node_reopen", args, **kwargs)

    def node_rm(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        return self.verb("node_rm", args, **kwargs)

    def node_list(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        return self.verb("node_list", args, **kwargs)

    def edge_add(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        return self.verb("edge_add", args, **kwargs)

    def edge_rm(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        return self.verb("edge_rm", args, **kwargs)

    def edge_list(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        return self.verb("edge_list", args, **kwargs)

    def label_add(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        return self.verb("label_add", args, **kwargs)

    def label_rm(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        return self.verb("label_rm", args, **kwargs)

    def comment(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        return self.verb("comment", args, **kwargs)

    def ref_add(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        return self.verb("ref_add", args, **kwargs)

    def ref_list(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        return self.verb("ref_list", args, **kwargs)

    def app_bind(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        return self.verb("app_bind", args, **kwargs)

    def app_show(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        return self.verb("app_show", args, **kwargs)

    def namespace_list(self) -> dict[str, Any]:
        return self.verb("namespace_list")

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
