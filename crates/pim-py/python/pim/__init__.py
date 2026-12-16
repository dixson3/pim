"""pim agent memory: Python binding.

The envelope mirror (plan-005): every method returns the `data` dict the
CLI's `--json` envelope carries; errors raise `PimError(code, message)`:

    from pim import Pim
    pim = Pim("ladybug:/tmp/pim-store", "work", actor="me", create=True)
    pim.init("/tmp", "issue")
    node = pim.node_create({"kind": "task", "prop-str": ["title=hi"]})["node"]
    pim.run("claim", {"id": node["id"]}, by="alice")
    pim.builtin("readiness", {"explain": True})

PIM EDN documents (store-free; the mirror of `pim --json doc`). Document
arguments are paths; errors carry the CLI envelope's `details`:

    from pim import doc, doc_claim, doc_ready
    doc("instantiate", {"definition": "plan.edn", "out": "run.edn"}, actor="me")
    doc_ready("run.edn")                    # {"ready": [...], "frontier": ...}
    doc_claim("run.edn", "research", by="alice")
    doc_ready("run.db", frozen=True)        # a frozen LadybugDB store

The original low-level API:

    from pim import Store
    store = Store("/tmp/pim-store")         # or Store() for in-memory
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
from typing import Any, Literal, cast

from pydantic import BaseModel, TypeAdapter
from typing_extensions import (
    overload,  # not typing: `get_overloads` reads these on Python 3.10
)

from . import _native
from ._native import REDACTION_MARKER, SCHEMA_VERSION, model_json_schema
from .models import Edge, ExternalRef, Node
from .shapes import (
    ApplyResult,
    CommandReceipt,
    CommentRecord,
    EdgeAddResult,
    EdgeEnd,
    EdgeListResult,
    EdgeRecord,
    EdgeRmResult,
    EdgeView,
    ErrorDetails,
    ErrorDetailsCommandOutcome,
    ErrorDetailsContract,
    ErrorDetailsEmpty,
    ErrorDetailsGateCommandRefused,
    ErrorDetailsNotCurrent,
    ErrorDetailsLockWait,
    ErrorPython,
    GatePendingCommand,
    NodeListResult,
    NodeReadinessRecord,
    NodeRecord,
    NodeResult,
    PlainNodeResult,
    ReadinessBlocker,
    ReadinessResult,
    ReceiptHead,
    RefKind,
    RefKindCustom,
    RefRecord,
    RefResult,
    RequestIdentity,
    StampRecord,
    StatusNodeRecord,
    StatusResult,
    StoreIdentity,
    StoreIdentityEdn,
    StoreIdentityLadybug,
    StoreIdentityOfflineJournal,
)

__all__ = [
    "CONTRACT_VERSION",
    "DOC_OPS",
    "REDACTION_MARKER",
    "SCHEMA_VERSION",
    "VERBS",
    "ApplyReport",
    "Edge",
    "ExternalRef",
    "Node",
    "Pim",
    "PimError",
    "ReadSession",
    "Store",
    "capabilities",
    "doc",
    "require_contract",
    "result_digest",
    "doc_app_compile",
    "doc_app_export",
    "doc_claim",
    "doc_close",
    "doc_edit",
    "doc_export",
    "doc_format",
    "doc_freeze",
    "doc_instantiate",
    "doc_ready",
    "doc_reopen",
    "doc_restore",
    "doc_run_claim",
    "doc_run_complete",
    "doc_run_fail",
    "doc_run_ready",
    "doc_run_show",
    "doc_run_start",
    "doc_set",
    "doc_show",
    "doc_update",
    "doc_validate",
    "graph_export",
    "graph_fork",
    "graph_import",
    "model_json_schema",
    "native_identity",
    "prime",
    "status",
    # The result types (`pim.shapes`, generated from docs/contract/data.schema.json);
    # test_result_types checks that every one is listed.
    "ApplyResult",
    "CommandReceipt",
    "CommentRecord",
    "EdgeAddResult",
    "EdgeEnd",
    "EdgeListResult",
    "EdgeRecord",
    "EdgeRmResult",
    "EdgeView",
    "ErrorDetails",
    "ErrorDetailsCommandOutcome",
    "ErrorDetailsContract",
    "ErrorDetailsEmpty",
    "ErrorDetailsGateCommandRefused",
    "ErrorDetailsNotCurrent",
    "ErrorDetailsLockWait",
    "ErrorPython",
    "GatePendingCommand",
    "NodeListResult",
    "NodeReadinessRecord",
    "NodeRecord",
    "NodeResult",
    "PlainNodeResult",
    "ReadinessBlocker",
    "ReadinessResult",
    "ReceiptHead",
    "RefKind",
    "RefKindCustom",
    "RefRecord",
    "RefResult",
    "RequestIdentity",
    "StampRecord",
    "StatusNodeRecord",
    "StatusResult",
    "StoreIdentity",
    "StoreIdentityEdn",
    "StoreIdentityLadybug",
    "StoreIdentityOfflineJournal",
]

#: The generic verbs, by their snake_case `Pim` method name.
VERBS: tuple[str, ...] = tuple(_native.VERBS)

#: The document operations, by their `pim doc` subcommand name.
DOC_OPS: tuple[str, ...] = tuple(_native.DOC_OPS)


class PimError(Exception):
    """A pim error with a stable `code` (`not_found`, `invalid_args`, ...).

    `str(err)` is `[code] message`, the CLI's error line. `details` is the
    CLI envelope's `details`. Attempt settlement refusals include `contract_code`.
    Document errors can also include `document_code`, `rule` and `diagnostics`.
    `exit_code` is the CLI's process
    exit code for the error (2 invalid_args, 3 not_found, 4 conflict, ...).
    """

    code: str
    message: str
    details: dict[str, Any]
    exit_code: int

    def __init__(
        self,
        code: str,
        message: str,
        details: dict[str, Any] | None = None,
        exit_code: int = 1,
    ) -> None:
        super().__init__(f"[{code}] {message}")
        self.code = code
        self.message = message
        self.details = dict(details or {})
        self.exit_code = exit_code

    def __reduce__(self) -> tuple[Any, ...]:
        return (type(self), (self.code, self.message, self.details, self.exit_code))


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


#: The consumer contract version this package's API speaks (ADR 0020).
CONTRACT_VERSION = 3


def capabilities(*, require_contract: int | None = None, require: list[str] | None = None) -> dict[str, Any]:
    """The versioned capability manifest of this build (ADR 0020): `format`, `contract`
    (`name`, `version`, `compatible`), `build` (`pim_version`, `schema_version`,
    `source_revision`, `native`), `backends` (`ladybug`, `ladybug-memory`, `offline`,
    `edn`; each with `uri`, `writable`, `owner`, `runs`, `receipts`, `graph_export`),
    `apps` (current and historical hashes),
    `capabilities` (name -> {version, adr, ...}) and `sha256`. Identical to
    `pim --json capabilities` of the same build. With `require_contract` / `require`
    (`NAME` or `NAME@VERSION`), raises `PimError("unsupported")` prefixed
    `contract_unsupported` when this build does not offer them."""
    args: dict[str, Any] = {}
    if require_contract is not None:
        args["require-contract"] = require_contract
    if require:
        args["require"] = list(require)
    return json.loads(_native.capabilities(json.dumps(args) if args else None))


def require_contract(version: int = CONTRACT_VERSION, capabilities_: list[str] | None = None) -> dict[str, Any]:
    """Verify, before instantiating anything, that this build serves contract `version`
    and every capability in `capabilities_`; returns the manifest or raises
    `PimError("unsupported")`."""
    return capabilities(require_contract=version, require=capabilities_)


def result_digest(
    kind: str,
    outputs: Mapping[str, Any] | None = None,
    result: Any = None,
    reason: str | None = None,
) -> str:
    """The digest pim records for a submitted result (ADR 0020): `kind` "complete" (with
    `outputs` / `result`) or "fail" (with `reason`). Pass it as `result_sha256` to have
    pim refuse a submission that does not match."""
    return _native.result_digest(
        kind,
        None if outputs is None else json.dumps(dict(outputs)),
        None if result is None else json.dumps(result),
        reason,
    )


def _global_opts(
    store: str | None,
    namespace: str | None,
    app: str | None,
    replica: str | None,
    raw: bool,
    actor: str | None,
    cwd: str | os.PathLike[str] | None,
    sidecar_log: bool = False,
    compress_on_close: bool = False,
    lock_timeout_ms: int | None = None,
) -> str:
    """The CLI's global options by flag name, plus `cwd`, as JSON text."""
    opts: dict[str, Any] = {"raw": raw, "sidecar-log": sidecar_log,
                            "compress-on-close": compress_on_close}
    if lock_timeout_ms is not None:
        opts["lock-timeout-ms"] = lock_timeout_ms
    for key, value in (("store", store), ("namespace", namespace), ("app", app),
                       ("replica", replica), ("actor", actor)):
        if value is not None:
            opts[key] = value
    if cwd is not None:
        opts["cwd"] = os.fspath(cwd)
    return json.dumps(opts)


def status() -> StatusResult:
    """`pim status`: `version` (this package's version, the crate version the wheel
    is built from) and `schema_version`. Reads no store."""
    return json.loads(_native.status())


def prime(
    *,
    store: str | None = None,
    namespace: str | None = None,
    app: str | None = None,
    replica: str | None = None,
    raw: bool = False,
    sidecar_log: bool = False,
    compress_on_close: bool = False,
    lock_timeout_ms: int | None = None,
    actor: str | None = None,
    cwd: str | os.PathLike[str] | None = None,
) -> dict[str, Any]:
    """`pim prime`: the agent primer for the store the options select (as the CLI's
    `--store`, `--namespace`, `--app`, `--replica`, `--raw`,
    `--compress-on-close`, `--sidecar-log`, `--lock-timeout-ms`; omitted `store` = discover from
    `cwd`). As in the CLI, `compress_on_close` compresses an `edn:` store after
    a successful call, and `sidecar_log` affects only `graph_import` and
    `graph_fork` into an `edn:` store. `version` is this package's version, as for `status`.
    Works before any store exists. Raises `PimError`."""
    return json.loads(_native.prime(_global_opts(store, namespace, app, replica, raw, actor, cwd,
                         sidecar_log, compress_on_close, lock_timeout_ms)))


def _graph(op: str, file_dsn: str, opts: str) -> dict[str, Any]:
    return json.loads(_native.graph(op, file_dsn, opts))


def graph_export(
    file_dsn: str,
    *,
    store: str | None = None,
    namespace: str | None = None,
    app: str | None = None,
    replica: str | None = None,
    raw: bool = False,
    sidecar_log: bool = False,
    compress_on_close: bool = False,
    lock_timeout_ms: int | None = None,
    actor: str | None = None,
    cwd: str | os.PathLike[str] | None = None,
) -> dict[str, Any]:
    """`pim graph export FILE_DSN`: write the selected store to the new EDN file
    `file_dsn` (`file:PATH`, relative to `cwd`). An existing file raises
    `PimError("conflict")`."""
    return _graph("export", file_dsn, _global_opts(store, namespace, app, replica, raw, actor, cwd,
                         sidecar_log, compress_on_close, lock_timeout_ms))


def graph_import(
    file_dsn: str,
    *,
    store: str | None = None,
    namespace: str | None = None,
    app: str | None = None,
    replica: str | None = None,
    raw: bool = False,
    sidecar_log: bool = False,
    compress_on_close: bool = False,
    lock_timeout_ms: int | None = None,
    actor: str | None = None,
    cwd: str | os.PathLike[str] | None = None,
) -> dict[str, Any]:
    """`pim graph import FILE_DSN`: restore the EDN archive to the selected store,
    preserving its identity and command chain."""
    return _graph("import", file_dsn, _global_opts(store, namespace, app, replica, raw, actor, cwd,
                         sidecar_log, compress_on_close, lock_timeout_ms))


def graph_fork(
    file_dsn: str,
    *,
    store: str | None = None,
    namespace: str | None = None,
    app: str | None = None,
    replica: str | None = None,
    raw: bool = False,
    sidecar_log: bool = False,
    compress_on_close: bool = False,
    lock_timeout_ms: int | None = None,
    actor: str | None = None,
    cwd: str | os.PathLike[str] | None = None,
) -> dict[str, Any]:
    """`pim graph import --fork FILE_DSN`: the same graph state in the selected
    store under a fresh store identity."""
    return _graph("fork", file_dsn, _global_opts(store, namespace, app, replica, raw, actor, cwd,
                         sidecar_log, compress_on_close, lock_timeout_ms))


def native_identity() -> dict[str, Any]:
    """This binding build's identity: the linked native engine, the owner
    identity it requires, the extension's path and SHA-256, the bundled
    owner's verification outcome and the supported owner platforms."""
    return json.loads(_native.native_identity())


class ReadSession:
    """A read-only view of one EDN commit. Pass namespace= to query a different namespace."""

    def __init__(self, inner: _native.ReadSession) -> None:
        self._inner = inner

    @property
    def cursor(self) -> dict[str, Any]:
        """Return the captured journal position (store_id, head, seq)."""
        return json.loads(self._inner.cursor())

    def _query(self, name: str, args: dict[str, Any], namespace: str | None = None) -> dict[str, Any]:
        if namespace is not None:
            args["namespace"] = namespace
        return json.loads(self._inner.read(name, json.dumps(args)))

    def node_show(self, args: VerbArgs | None = None, /, **kwargs: Any) -> NodeResult:
        return cast(NodeResult, self._query("node_show", _merge(args, kwargs)))

    def node_list(self, args: VerbArgs | None = None, /, **kwargs: Any) -> NodeListResult:
        return cast(NodeListResult, self._query("node_list", _merge(args, kwargs)))

    def ref_list(self, args: VerbArgs | None = None, /, **kwargs: Any) -> RefResult:
        return cast(RefResult, self._query("ref_list", _merge(args, kwargs)))

    def ref_show(self, args: VerbArgs | None = None, /, **kwargs: Any) -> RefRecord:
        return cast(RefRecord, self._query("ref_show", _merge(args, kwargs)))

    def graph_mounts(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        return self._query("graph_mounts", _merge(args, kwargs))

    def readiness(self, args: VerbArgs | None = None, /, **kwargs: Any) -> ReadinessResult:
        return cast(ReadinessResult, self._query("readiness", _merge(args, kwargs)))

    def guard_show(self, id: str, *, namespace: str | None = None) -> dict[str, Any]:
        return self._query("guard_show", {"id": id}, namespace)

    def rounds(
        self, owner: str, *, hook: str, owner_namespace: str | None = None,
        plan: str | None = None, namespace: str | None = None,
    ) -> dict[str, Any]:
        args = {"target": owner, "hook": hook}
        if plan is not None:
            args["plan"] = plan
        if owner_namespace is not None:
            args["owner-namespace"] = owner_namespace
        return self._query("rounds", args, namespace)

    def invocations(
        self, owner: str, *, owner_namespace: str | None = None, namespace: str | None = None,
    ) -> dict[str, Any]:
        args = {"target": owner}
        if owner_namespace is not None:
            args["owner-namespace"] = owner_namespace
        return self._query("invocations", args, namespace)

    def run_show(self, run: str, *, namespace: str | None = None) -> dict[str, Any]:
        return self._query("run_show", {"target": run}, namespace)

    def run_ready(self, run: str, *, namespace: str | None = None) -> dict[str, Any]:
        return self._query("run_ready", {"target": run}, namespace)


class Pim:
    """An open pim store over pim-app: `ladybug:DIR` (persistent, served by
    its per-store owner — the wheel's bundled, verified `pim-owner`),
    `ladybug-memory:` (owned by this handle), `edn:PATH` (a store kept in the
    EDN file PATH, opened per call), or `offline:PATH` (read-only).
    Omit `store` or pass `""` to discover the store from `cwd` as the CLI does.
    The retired `git:` scheme is refused with `PimError("unsupported", ...)`.

    Mirrors the CLI: each method returns the `data` dict of the `--json`
    envelope; failures raise `PimError(code, message)`.

    `gate_commands=True` lets `gate.resolve` execute a gate's command
    conditions with the shell, as the CLI does. By default no gate command
    is spawned: `run=True` raises `PimError("unsupported", ...)` with
    `details["reason"] == "gate_command_refused"`, and the implicit run
    re-checks the gate and lists the skipped commands in
    `commands_not_run`.
    """

    def __init__(
        self,
        store: str = "",
        namespace: str | None = None,
        *,
        actor: str | None = None,
        raw: bool = False,
        cwd: str | os.PathLike[str] | None = None,
        replica: str | None = None,
        create: bool = False,
        sidecar_log: bool = False,
        compress_on_close: bool = False,
        gate_commands: bool = False,
        lock_timeout_ms: int | None = None,
    ) -> None:
        opts: dict[str, Any] = {
            "raw": raw, "create": create, "sidecar_log": sidecar_log, "compress_on_close": compress_on_close,
            "gate_commands": gate_commands,
        }
        if actor is not None:
            opts["actor"] = actor
        if cwd is not None:
            opts["cwd"] = os.fspath(cwd)
        if replica is not None:
            opts["replica"] = replica
        if lock_timeout_ms is not None:
            opts["lock_timeout_ms"] = lock_timeout_ms
        self._inner = _native.Pim(os.fspath(store), namespace, json.dumps(opts))
        self._last_error: ErrorPython | None = None

    def _call(self, fn: Any, *args: Any) -> Any:
        """Call native handle method `fn`, recording its outcome for `last_error`."""
        try:
            out = fn(*args)
        except PimError as e:
            self._last_error = {
                "code": e.code,
                "message": e.message,
                "details": dict(e.details),
                "exit_code": e.exit_code,
            }
            raise
        self._last_error = None
        return out

    @property
    def store_uri(self) -> str:
        """The store URI (the envelope `store` field)."""
        return self._inner.store_uri

    @property
    def namespace(self) -> str | None:
        """The namespace this handle was opened on, if one was given."""
        return self._inner.namespace

    def read_session(self, *, lock_timeout_ms: int | None = None) -> ReadSession:
        """Capture the current EDN view. Open a new session to observe later commits.
        `lock_timeout_ms` bounds this call's lock waits only."""
        return ReadSession(self._call(lambda: self._inner.read_session(lock_timeout_ms=lock_timeout_ms)))

    def last_command(self) -> CommandReceipt | None:
        """Durable receipt of the last mutating command this handle committed on a
        journal-authority store (`status` "committed_applied", `journal_id`,
        `command_id`, `head` {sequence, id}, `request`, `event_count`), or None when
        the last call committed nothing. A committed but not yet materialized
        command raises `PimError` with code `committed_pending` (exit 7) and the
        receipt in `details["command"]`; `authority_outcome_unknown` (exit 6) is
        neither a rejection nor a success."""
        text = self._inner.last_command()
        return None if text is None else json.loads(text)

    def store_identity(self) -> StoreIdentity:
        """The open store's identity and head: `backend`, `store_id`, `journal_id`, `head`
        and `seq` (no CLI command). The head's shape follows the backend:

        - `edn:` (and `offline:` over an EDN file): `head` is the chain's hash string and
          `seq` the last committed command's number, as in `read_session().cursor`;
          `journal_id` is the chain's genesis head, distinct from `store_id`.
        - `ladybug:` and `ladybug-memory:`: `head` is `{"sequence", "id"}`, as in
          `last_command()`, and `seq` equals `head["sequence"]`.
        - `offline:` over a journal export directory: every field but `backend` is None.

        A read: it writes nothing and issues no receipt. Like every call it clears
        `last_command()`, so read a write's receipt first."""
        return cast(StoreIdentity, json.loads(self._call(self._inner.store_identity)))

    def last_error(self) -> ErrorPython | None:
        """The structured error of this handle's most recent failed call, or None after
        a success: `code`, `message`, `details` and `exit_code` (the fields of the
        `PimError` the call raised; Node `lastError()` names the last one `exitCode`).
        Every call on the handle that raises `PimError` sets it, including an argument
        refused before the store is reached; the call still raises."""
        return None if self._last_error is None else self._last_error.copy()

    # The overloads list the typed verb names before the `str` fallback on purpose: a typed
    # name selects its result type, every other name the fallback.
    @overload
    def verb(  # pyright: ignore[reportOverlappingOverload]
        self, name: Literal["node_create", "node_show", "node_update", "node_close", "node_reopen", "node_rm"], args: VerbArgs | None = None, /, *, lock_timeout_ms: int | None = None, **kwargs: Any
    ) -> NodeResult: ...

    @overload
    def verb(
        self, name: Literal["node_list"], args: VerbArgs | None = None, /, *, lock_timeout_ms: int | None = None, **kwargs: Any
    ) -> NodeListResult: ...

    @overload
    def verb(
        self, name: Literal["edge_add"], args: VerbArgs | None = None, /, *, lock_timeout_ms: int | None = None, **kwargs: Any
    ) -> EdgeAddResult: ...

    @overload
    def verb(
        self, name: Literal["edge_rm"], args: VerbArgs | None = None, /, *, lock_timeout_ms: int | None = None, **kwargs: Any
    ) -> EdgeRmResult: ...

    @overload
    def verb(
        self, name: Literal["edge_list"], args: VerbArgs | None = None, /, *, lock_timeout_ms: int | None = None, **kwargs: Any
    ) -> EdgeListResult: ...

    @overload
    def verb(
        self, name: Literal["label_add", "label_rm", "comment"], args: VerbArgs | None = None, /, *, lock_timeout_ms: int | None = None, **kwargs: Any
    ) -> PlainNodeResult: ...

    @overload
    def verb(
        self, name: Literal["ref_add", "ref_list"], args: VerbArgs | None = None, /, *, lock_timeout_ms: int | None = None, **kwargs: Any
    ) -> RefResult: ...

    @overload
    def verb(self, name: str, args: VerbArgs | None = None, /, *, lock_timeout_ms: int | None = None, **kwargs: Any) -> dict[str, Any]: ...

    def verb(self, name: str, args: VerbArgs | None = None, /, *, lock_timeout_ms: int | None = None, **kwargs: Any) -> Any:
        """Run generic verb `name` (one of `VERBS`). The verbs of the stable families return
        their result types (`NodeResult`, `PlainNodeResult`, ...); every other verb returns
        `dict[str, Any]`. `lock_timeout_ms` bounds this call's lock waits only (it is taken out
        before the other keywords become verb arguments)."""
        return json.loads(self._call(
            lambda: self._inner.verb(name, json.dumps(_merge(args, kwargs)), lock_timeout_ms=lock_timeout_ms)))

    def _verb(self, name: str, args: VerbArgs | None, kwargs: dict[str, Any]) -> Any:
        """`verb` for the convenience methods: every keyword is a verb argument, so they
        take no per-call lock wait (`lock_timeout_ms=` is refused as an unknown argument)."""
        return json.loads(self._call(self._inner.verb, name, json.dumps(_merge(args, kwargs))))

    def batch(self, ops: list[dict[str, Any]]) -> dict[str, Any]:
        """Apply a CLI batch atomically and return its ordered results."""
        return json.loads(self._call(self._inner.batch, json.dumps(ops)))

    def compress(
        self,
        path: str | os.PathLike[str] | None = None,
        *,
        log: str | None = None,
        redact_value: list[str] | None = None,
        redact_values_file: str | os.PathLike[str] | None = None,
    ) -> dict[str, Any]:
        """Compress an EDN store, optionally selecting inline or sidecar logging.

        `redact_value` (a list of literals) and `redact_values_file` (a file with
        one literal per line) also replace each named literal with
        `REDACTION_MARKER`. The file keeps the literal out of this process's
        arguments. A literal in a position PIM does not replace raises
        `PimError("invalid_args")` and leaves the store unchanged."""
        args: dict[str, Any] = {"path": None if path is None else os.fspath(path), "log": log}
        if redact_value is not None:
            # A tuple is a list here; any other shape goes to the engine, which
            # refuses it without quoting it.
            args["redact-value"] = list(redact_value) if isinstance(redact_value, tuple) else redact_value
        if redact_values_file is not None:
            args["redact-values-file"] = os.fspath(redact_values_file)
        return json.loads(self._call(self._inner.compress, json.dumps(args)))

    def init(
        self,
        dir: str | os.PathLike[str],
        app: str,
        *,
        force: bool = False,
        by: str | None = None,
    ) -> dict[str, Any]:
        """Bind this namespace to a shipped app name or an EDN app at a `file:` DSN under `dir`."""
        args: dict[str, Any] = {"force": force}
        if by is not None:
            args["by"] = by
        return json.loads(self._call(self._inner.init, os.fspath(dir), app, json.dumps(args)))

    def run(
        self, command: str, args: CommandArgs | None = None, by: str | None = None, *,
        lock_timeout_ms: int | None = None,
    ) -> dict[str, Any]:
        """Run the bound app's command `command` (template or builtin row). `lock_timeout_ms`
        bounds this call's lock waits only."""
        return json.loads(self._call(lambda: self._inner.run(
            command, json.dumps(dict(args or {})), by, lock_timeout_ms=lock_timeout_ms)))

    @overload
    def builtin(  # pyright: ignore[reportOverlappingOverload]
        self, id: Literal["readiness"], args: CommandArgs | None = None, *, lock_timeout_ms: int | None = None
    ) -> ReadinessResult: ...

    @overload
    def builtin(
        self, id: str, args: CommandArgs | None = None, *, lock_timeout_ms: int | None = None
    ) -> dict[str, Any]: ...

    def builtin(self, id: str, args: CommandArgs | None = None, *, lock_timeout_ms: int | None = None) -> Any:
        """Run builtin `id` (`readiness`, `gate.resolve`, `gate.show`) as the bound app enables it.
        `readiness` returns `ReadinessResult`; the others return `dict[str, Any]`. `lock_timeout_ms`
        bounds this call's lock waits only."""
        return json.loads(self._call(lambda: self._inner.builtin(
            id, json.dumps(dict(args or {})), lock_timeout_ms=lock_timeout_ms)))

    # Generic verbs: `args` is a dict (keys = CLI long names); keyword
    # arguments are merged in with `_` -> `-`. They take no per-call lock
    # wait: `lock_timeout_ms=` here is a verb argument, refused as unknown.

    def node_create(self, args: VerbArgs | None = None, /, **kwargs: Any) -> NodeResult:
        return self._verb("node_create", args, kwargs)

    def node_show(self, args: VerbArgs | None = None, /, **kwargs: Any) -> NodeResult:
        return self._verb("node_show", args, kwargs)

    def node_update(self, args: VerbArgs | None = None, /, **kwargs: Any) -> NodeResult:
        return self._verb("node_update", args, kwargs)

    def node_close(self, args: VerbArgs | None = None, /, **kwargs: Any) -> NodeResult:
        return self._verb("node_close", args, kwargs)

    def node_reopen(self, args: VerbArgs | None = None, /, **kwargs: Any) -> NodeResult:
        return self._verb("node_reopen", args, kwargs)

    def node_rm(self, args: VerbArgs | None = None, /, **kwargs: Any) -> NodeResult:
        return self._verb("node_rm", args, kwargs)

    def node_list(self, args: VerbArgs | None = None, /, **kwargs: Any) -> NodeListResult:
        return self._verb("node_list", args, kwargs)

    def edge_add(self, args: VerbArgs | None = None, /, **kwargs: Any) -> EdgeAddResult:
        return self._verb("edge_add", args, kwargs)

    def edge_rm(self, args: VerbArgs | None = None, /, **kwargs: Any) -> EdgeRmResult:
        return self._verb("edge_rm", args, kwargs)

    def edge_list(self, args: VerbArgs | None = None, /, **kwargs: Any) -> EdgeListResult:
        return self._verb("edge_list", args, kwargs)

    def label_add(self, args: VerbArgs | None = None, /, **kwargs: Any) -> PlainNodeResult:
        return self._verb("label_add", args, kwargs)

    def label_rm(self, args: VerbArgs | None = None, /, **kwargs: Any) -> PlainNodeResult:
        return self._verb("label_rm", args, kwargs)

    def comment(self, args: VerbArgs | None = None, /, **kwargs: Any) -> PlainNodeResult:
        return self._verb("comment", args, kwargs)

    def ref_add(self, args: VerbArgs | None = None, /, **kwargs: Any) -> RefResult:
        return self._verb("ref_add", args, kwargs)

    def ref_list(self, args: VerbArgs | None = None, /, **kwargs: Any) -> RefResult:
        return self._verb("ref_list", args, kwargs)

    def app_bind(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        return self._verb("app_bind", args, kwargs)

    def app_show(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        return self._verb("app_show", args, kwargs)

    def namespace_list(self) -> dict[str, Any]:
        return self.verb("namespace_list")

    # Operations with their own entry (not generic verbs): same argument objects.

    def _op(self, fn: Any, args: VerbArgs | None, kwargs: dict[str, Any]) -> dict[str, Any]:
        return json.loads(self._call(fn, json.dumps(_merge(args, kwargs))))

    def app_import(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        """`pim app import FILE [--name N]`: keys `file` (relative to `cwd`), `name`, `by`.
        Unlike the CLI, the handle does not create a missing store here: open it with
        `create=True` for a new one."""
        return self._op(self._inner.app_import, args, kwargs)

    def app_export(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        """`pim app export APP [-o OUTPUT]`: keys `app`, `output`."""
        return self._op(self._inner.app_export, args, kwargs)

    def app_list(self) -> dict[str, Any]:
        """`pim app list`."""
        return json.loads(self._call(self._inner.app_list))

    def app_unbind(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        """`pim app unbind NS`: keys `ns`, `by`."""
        return self._op(self._inner.app_unbind, args, kwargs)

    def namespace_create(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        """`pim namespace create NS`: keys `ns`, `by`."""
        return self._op(self._inner.namespace_create, args, kwargs)

    def namespace_default(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        """`pim namespace default [NS]`: keys `ns` (omit to report the default), `by`."""
        return self._op(self._inner.namespace_default, args, kwargs)

    def ref_rm(self, args: VerbArgs | None = None, /, **kwargs: Any) -> RefResult:
        """`pim ref rm NODE REFERENCE`: keys `node`, `reference`, `by`."""
        return cast(RefResult, self._op(self._inner.ref_rm, args, kwargs))

    def run_complete(
        self,
        occurrence: str,
        *,
        attempt: str,
        outputs: Mapping[str, Any] | None = None,
        result: Any = None,
        result_sha256: str | None = None,
        by: str | None = None,
    ) -> dict[str, Any]:
        """`run complete OCCURRENCE --attempt ID`: submit an attempt-identified success
        (ADR 0020). The response carries `ack` (run, occurrence, element, attempt, n,
        kind, result_sha256) and `replayed`. Repeating the identical submission returns
        the same `ack` with `replayed: True` while this is the latest attempt.
        Read `PimError.details.get("contract_code")` on refusal. A different
        result for a settled attempt gives `result_conflict`, and a superseded
        attempt gives `stale_attempt`."""
        args: dict[str, str] = {"op": "complete", "target": occurrence, "attempt": attempt}
        if outputs is not None:
            args["outputs"] = json.dumps(dict(outputs))
        if result is not None:
            args["result"] = json.dumps(result)
        if result_sha256 is not None:
            args["result-sha256"] = result_sha256
        return self.run("run", args, by=by)

    def run_fail(
        self,
        occurrence: str,
        *,
        attempt: str,
        reason: str | None = None,
        result_sha256: str | None = None,
        by: str | None = None,
    ) -> dict[str, Any]:
        """`run fail OCCURRENCE --attempt ID [--reason R]`: submit an attempt-identified
        failure (ADR 0020), with the replay and conflict rules of `run_complete`."""
        args: dict[str, str] = {"op": "fail", "target": occurrence, "attempt": attempt}
        if reason is not None:
            args["reason"] = reason
        if result_sha256 is not None:
            args["result-sha256"] = result_sha256
        return self.run("run", args, by=by)

    def guard_enable(self, id: str, *, by: str | None = None) -> dict[str, Any]:
        """`pim node guard enable ID`: guard the completion of an issue-app task or epic
        (ADR 0019). Returns the guard state (see `guard_show`)."""
        args: dict[str, Any] = {"id": id}
        if by is not None:
            args["by"] = by
        return self.verb("guard_enable", args)

    def guard_seal(
        self,
        id: str,
        hooks: list[str] | None = None,
        *,
        none: bool = False,
        plan: str | None = None,
        by: str | None = None,
    ) -> dict[str, Any]:
        """`pim node guard seal ID --hook H... | --none`: seal the hook set of the node's
        current generation (once; repeating the same set is a no-op, another set raises
        `PimError("conflict")` prefixed `already_sealed`). `plan` pins the plan whose
        invocations satisfy the hooks (default: the owner's mount name; required for an
        unmounted owner); invocations of a guarded owner under another plan are refused
        (`plan_mismatch`)."""
        args: dict[str, Any] = {"id": id, "hook": list(hooks or []), "none": none}
        if plan is not None:
            args["plan"] = plan
        if by is not None:
            args["by"] = by
        return self.verb("guard_seal", args)

    def guard_show(self, id: str) -> dict[str, Any]:
        """`pim node guard show ID`: `guarded`, `generation`, `sealed`, `hooks_sealed`,
        `seals` (history), `hooks` (status satisfied, pending, failed, stale or missing,
        with their runs), `children`, `closable` and `problems`."""
        return self.verb("guard_show", {"id": id})

    def graph_mount(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        """`pim graph mount FILE [--as NAME]`: load a `:definition` document into its
        namespace under a mount name (aliases become `NAME#ALIAS`). Keys: `file`
        (path or `file:` DSN, relative to `cwd`), `as`, `by`. Returns `status`
        ("mounted" or "existing"), `name`, `sha256` (content digest), `namespace`
        and `nodes`. A conflicting binding raises `PimError("conflict")` and writes
        nothing."""
        return self._verb("graph_mount", args, kwargs)

    def invoke(
        self,
        process: str,
        *,
        owner: str,
        hook: str,
        owner_namespace: str | None = None,
        plan: str | None = None,
        generation: int | None = None,
        params: Mapping[str, Any] | None = None,
        digest: str | None = None,
        retry: bool = False,
        expect_attempt: int | None = None,
        by: str | None = None,
    ) -> dict[str, Any]:
        """`run invoke PROCESS --owner OWNER --hook HOOK`: ensure the one run of
        (plan, owner, hook, generation) in this handle's process namespace.
        Returns `status` ("created" or "existing"), `run`, `binding` (the pinned
        definition digest and params) and `run_view` (the run's current state, so a
        repeat after a lost acknowledgement resumes it). Drift, a stale generation,
        a digest mismatch and recursion raise `PimError("conflict")` with the
        message prefixed `invocation_drift`, `stale_generation`,
        `definition_mismatch` or `recursive_invocation`; nothing is written. A guarded owner
        only takes its sealed plan (`plan_mismatch`). `retry=True` starts the next
        invocation attempt after one ended without success (else `retry_not_allowed`);
        `expect_attempt=N` makes a replayed retry return attempt N instead of failing."""
        args: dict[str, str] = {"op": "invoke", "target": process, "owner": owner, "hook": hook}
        if owner_namespace is not None:
            args["owner-namespace"] = owner_namespace
        if plan is not None:
            args["plan"] = plan
        if generation is not None:
            args["generation"] = str(generation)
        if params is not None:
            args["params"] = json.dumps(dict(params))
        if digest is not None:
            args["digest"] = digest
        if retry:
            args["retry"] = "true"
        if expect_attempt is not None:
            args["expect-attempt"] = str(expect_attempt)
        return self.run("run", args, by=by)

    def run_outcome(self, run: str) -> dict[str, Any]:
        """The run's outcome record (`run show` `outcome`): `outcome` (created, running,
        retrying; terminal: succeeded, exception, cancelled, exhausted), `terminal`,
        `success`, `recorded`, and when terminal `reason`, `end` and, for a success,
        `outputs` (each with its `value`, producing `element`, `occurrence`, `attempt`
        and `n`)."""
        return self.run("run", {"op": "show", "target": run})["outcome"]

    def cancel_run(self, run: str, *, reason: str | None = None, by: str | None = None) -> dict[str, Any]:
        """`run cancel RUN [--reason R]`: end a running run with outcome `cancelled`
        (raises `PimError("conflict")` for a run that already ended)."""
        args: dict[str, str] = {"op": "cancel", "target": run}
        if reason is not None:
            args["reason"] = reason
        return self.run("run", args, by=by)

    def repeat(
        self,
        process: str,
        *,
        owner: str,
        hook: str,
        subject: str,
        owner_namespace: str | None = None,
        plan: str | None = None,
        max_rounds: int | None = None,
        independent: bool = False,
        params: Mapping[str, Any] | None = None,
        by: str | None = None,
    ) -> dict[str, Any]:
        """`run repeat PROCESS --owner OWNER --hook HOOK --subject REV`: report the latest
        subject revision and advance the bounded review series (ADR 0018). Returns the
        series: `status` ("open", "accepted", "exhausted"), `action` ("started",
        "resumed", "continue", "accept", "exhaust", "decided"), `current` (the latest
        round's run), `max_rounds` and `rounds` (iteration, run, subject, revised_by,
        reviewers, outcome, verdict, decision). A `revise` verdict on the same subject
        raises `PimError("conflict")` prefixed `revision_required`."""
        args: dict[str, str] = {
            "op": "repeat",
            "target": process,
            "owner": owner,
            "hook": hook,
            "subject": subject,
        }
        if owner_namespace is not None:
            args["owner-namespace"] = owner_namespace
        if plan is not None:
            args["plan"] = plan
        if max_rounds is not None:
            args["max-rounds"] = str(max_rounds)
        if independent:
            args["independent"] = "true"
        if params is not None:
            args["params"] = json.dumps(dict(params))
        return self.run("run", args, by=by)

    def rounds(
        self,
        owner: str,
        *,
        hook: str,
        owner_namespace: str | None = None,
        plan: str | None = None,
    ) -> dict[str, Any]:
        """`run rounds OWNER --hook HOOK [--plan PLAN]`: the review series of the owner's
        current generation in one plan, with every round and its decision. The plan
        defaults as for `invoke` (a guarded owner's sealed plan, else the owner's mount
        name, else its calling plan); with none of these, `PimError("invalid_args")`."""
        args: dict[str, str] = {"op": "rounds", "target": owner, "hook": hook}
        if owner_namespace is not None:
            args["owner-namespace"] = owner_namespace
        if plan is not None:
            args["plan"] = plan
        return self.run("run", args)

    def invocations(self, owner: str, *, owner_namespace: str | None = None) -> dict[str, Any]:
        """`run invocations OWNER`: the owner's invocations (run, binding, run state)."""
        args: dict[str, str] = {"op": "invocations", "target": owner}
        if owner_namespace is not None:
            args["owner-namespace"] = owner_namespace
        return self.run("run", args)

    def invocation_caller(self, run: str) -> dict[str, Any]:
        """`run caller RUN`: the run's invocation binding (`binding` is None for a
        run started without one)."""
        return self.run("run", {"op": "caller", "target": run})

    def graph_mounts(self, args: VerbArgs | None = None, /, **kwargs: Any) -> dict[str, Any]:
        """`pim graph mounts [--in NS]`: every mount with its namespace, name and digest."""
        return self._verb("graph_mounts", args, kwargs)

# ---- PIM EDN documents ------------------------------------------------------

#: A document operation's argument object: positionals by name (`file`,
#: `definition`, `out`, `alias`, `db`), options by CLI long name
#: (`instance-id`, `expected-frontier`, ...), switches as bools (`frozen`),
#: repeatable options as lists (`set`, `set-str`, `unset`, `add-label`,
#: `rm-label`, `app-file`). Unknown keys raise `PimError("invalid_args", ...)`.
DocArgs = Mapping[str, Any]


def doc(
    op: str,
    args: DocArgs | None = None,
    /,
    *,
    actor: str | None = None,
    replica: str | None = None,
    cwd: str | os.PathLike[str] | None = None,
    **kwargs: Any,
) -> dict[str, Any]:
    """Run document operation `op` (one of `DOC_OPS`); returns the CLI's `--json` `data`.

    `actor` / `replica` are the CLI's `$PIM_ACTOR` / `--replica`; `cwd` is the
    base for relative paths. Keyword arguments are merged into `args` with
    `_` -> `-` (`instance_id=` -> `"instance-id"`); a key given both ways
    raises `PimError("invalid_args", ...)`; `os.PathLike` values
    (and lists of them) are converted to strings. Document arguments are
    paths, never content. Failures raise `PimError(code, message, details, exit_code)`.
    """
    base = dict(args or {})
    extra = {k.replace("_", "-"): v for k, v in kwargs.items()}
    clash = sorted(set(base) & set(extra))
    if clash:
        raise PimError(
            "invalid_args",
            f"invalid arguments: {', '.join(map(repr, clash))} given both in args and as a keyword",
            None,
            2,
        )
    merged = {k: _fspath(v) for k, v in {**base, **extra}.items()}
    opts: dict[str, Any] = {}
    if actor is not None:
        opts["actor"] = actor
    if replica is not None:
        opts["replica"] = replica
    if cwd is not None:
        opts["cwd"] = os.fspath(cwd)
    return json.loads(_native.doc(op, json.dumps(merged), json.dumps(opts)))


def _fspath(v: Any) -> Any:
    if isinstance(v, os.PathLike):
        return os.fspath(v)
    if isinstance(v, (list, tuple)):
        return [_fspath(x) for x in v]
    return v


def doc_validate(file: str | os.PathLike[str], **kwargs: Any) -> dict[str, Any]:
    """`pim doc validate FILE`."""
    return doc("validate", file=file, **kwargs)


def doc_instantiate(
    definition: str | os.PathLike[str], out: str | os.PathLike[str], **kwargs: Any
) -> dict[str, Any]:
    """`pim doc instantiate DEFINITION OUT [--instance-id] [--by]`."""
    return doc("instantiate", definition=definition, out=out, **kwargs)


def doc_show(file: str | os.PathLike[str], alias: str | None = None, **kwargs: Any) -> dict[str, Any]:
    """`pim doc show INSTANCE [ALIAS]` (`frozen=True`: INSTANCE is a frozen store)."""
    return doc("show", file=file, alias=alias, **kwargs)


def doc_ready(file: str | os.PathLike[str], **kwargs: Any) -> dict[str, Any]:
    """`pim doc ready INSTANCE`."""
    return doc("ready", file=file, **kwargs)


def doc_claim(file: str | os.PathLike[str], alias: str, **kwargs: Any) -> dict[str, Any]:
    """`pim doc claim INSTANCE ALIAS [--by] [--expected-frontier] [--lock-timeout-ms]`."""
    return doc("claim", file=file, alias=alias, **kwargs)


def doc_close(file: str | os.PathLike[str], alias: str, **kwargs: Any) -> dict[str, Any]:
    """`pim doc close INSTANCE ALIAS [--reason] ...`."""
    return doc("close", file=file, alias=alias, **kwargs)


def doc_reopen(file: str | os.PathLike[str], alias: str, **kwargs: Any) -> dict[str, Any]:
    """`pim doc reopen INSTANCE ALIAS ...`."""
    return doc("reopen", file=file, alias=alias, **kwargs)


def doc_set(file: str | os.PathLike[str], alias: str, **kwargs: Any) -> dict[str, Any]:
    """`pim doc set INSTANCE ALIAS [--set K=EDN] [--set-str K=TEXT] [--unset K] [--add-label] [--rm-label] ...`."""
    return doc("set", file=file, alias=alias, **kwargs)


def doc_update(
    file: str | os.PathLike[str], definition: str | os.PathLike[str], **kwargs: Any
) -> dict[str, Any]:
    """`pim doc update INSTANCE DEFINITION ...`."""
    return doc("update", file=file, definition=definition, **kwargs)


def doc_edit(file: str | os.PathLike[str], alias: str, **kwargs: Any) -> dict[str, Any]:
    """`pim doc edit DEFINITION ALIAS [--set] [--set-str] [--unset] [--expected-sha256] [--lock-timeout-ms]`."""
    return doc("edit", file=file, alias=alias, **kwargs)


def doc_export(file: str | os.PathLike[str], **kwargs: Any) -> dict[str, Any]:
    """`pim doc export INSTANCE [--definition] [--out FILE]`."""
    return doc("export", file=file, **kwargs)


def doc_freeze(file: str | os.PathLike[str], db: str | os.PathLike[str], **kwargs: Any) -> dict[str, Any]:
    """`pim doc freeze INSTANCE DB [--lock-timeout-ms]`."""
    return doc("freeze", file=file, db=db, **kwargs)


def doc_format(file: str | os.PathLike[str], **kwargs: Any) -> dict[str, Any]:
    """`pim doc format DEFINITION [--out FILE]`: the canonical definition (C8.6).

    Returns `{"role": "definition", "text": ...}`, or `{"role", "file"}` with
    `out=` (a new file only; an existing path raises `destination_not_empty`).
    """
    return doc("format", file=file, **kwargs)


def doc_restore(file: str | os.PathLike[str], db: str | os.PathLike[str], **kwargs: Any) -> dict[str, Any]:
    """`pim doc restore INSTANCE DB`."""
    return doc("restore", file=file, db=db, **kwargs)


def doc_app_compile(file: str | os.PathLike[str], **kwargs: Any) -> dict[str, Any]:
    """`pim doc app-compile APP.edn`."""
    return doc("app-compile", file=file, **kwargs)


def doc_app_export(file: str | os.PathLike[str], **kwargs: Any) -> dict[str, Any]:
    """`pim doc app-export APP.toml [--out FILE]`."""
    return doc("app-export", file=file, **kwargs)


# Process runs (P6): process activation on an instance of a `process`
# definition. `run-ready` is activation, never dependency readiness
# (`doc_ready`, which the process app does not enable). Mutating wrappers
# take `by`, `expected_frontier`, `lock_timeout_ms` and `frozen`.


def doc_run_start(file: str | os.PathLike[str], process: str, **kwargs: Any) -> dict[str, Any]:
    """`pim doc run-start INSTANCE PROCESS`: a new run; `result` has its id and actionable set."""
    return doc("run-start", file=file, process=process, **kwargs)


def doc_run_ready(file: str | os.PathLike[str], run: str, **kwargs: Any) -> dict[str, Any]:
    """`pim doc run-ready INSTANCE RUN`: the run's actionable occurrences."""
    return doc("run-ready", file=file, run=run, **kwargs)


def doc_run_show(file: str | os.PathLike[str], run: str, **kwargs: Any) -> dict[str, Any]:
    """`pim doc run-show INSTANCE RUN`: occurrence states, attempts and selections."""
    return doc("run-show", file=file, run=run, **kwargs)


def doc_run_claim(file: str | os.PathLike[str], occurrence: str, **kwargs: Any) -> dict[str, Any]:
    """`pim doc run-claim INSTANCE OCCURRENCE` (an id, or `RUN:ELEMENT-ALIAS`): a new attempt."""
    return doc("run-claim", file=file, occurrence=occurrence, **kwargs)


def doc_run_complete(
    file: str | os.PathLike[str],
    occurrence: str,
    outputs: Mapping[str, Any] | None = None,
    result: Any = None,
    **kwargs: Any,
) -> dict[str, Any]:
    """`pim doc run-complete INSTANCE OCCURRENCE [--outputs JSON] [--result JSON] [--attempt ID]`.

    `outputs` (a mapping; `route` drives a downstream gateway) and `result`
    (any JSON value) are serialized to JSON; `None` means absent.
    """
    if outputs is not None:
        kwargs["outputs"] = json.dumps(dict(outputs))
    if result is not None:
        kwargs["result"] = json.dumps(result)
    return doc("run-complete", file=file, occurrence=occurrence, **kwargs)


def doc_run_fail(file: str | os.PathLike[str], occurrence: str, **kwargs: Any) -> dict[str, Any]:
    """`pim doc run-fail INSTANCE OCCURRENCE [--reason TEXT] [--attempt ID]`: retry or block."""
    return doc("run-fail", file=file, occurrence=occurrence, **kwargs)


_NODES = TypeAdapter(list[Node])


class ApplyReport(BaseModel):
    """What one `Store.apply` did."""

    created: list[str]
    iotas: int


class Store:
    """The low-level pim store handle (LadybugDB).

    `":memory:"` (the default) is a store owned by this handle; a directory
    path (or `ladybug:DIR`) is a persistent store reached through its
    per-store owner, which is the wheel's bundled, verified `pim-owner`
    (auto-started when none is live; never looked up on PATH). `replica` is
    this handle's writer replica.
    """

    def __init__(
        self, path: str | os.PathLike[str] = ":memory:", replica: str | None = None, namespace: str | None = None
    ) -> None:
        self._inner = _native.Store(os.fspath(path), replica, namespace)

    def close(self) -> None:
        self._inner.close()

    @property
    def namespace(self) -> str:
        return self._inner.namespace

    @property
    def backend(self) -> str:
        """Backend name (`ladybug`)."""
        return self._inner.backend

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
        props: Mapping[str, Any] | None = None,
        limit: int | None = None,
        namespace: str | None = None,
    ) -> list[Node]:
        """Nodes where every given filter matches, in id order.

        `props` maps property names to JSON values and is sent to the store
        through `json.dumps`. Every listed property must equal the stored
        value by JSON equality with no coercion (`1` does not match `"1"`);
        `None` matches a property that is unset or null. Property names must
        be strings: `json.dumps` turns an int, float, bool or `None` key into
        a string, so `{1: 2}` filters on the property `"1"`. A value that
        `json.dumps` cannot serialise raises `TypeError` before the query
        runs. A malformed filter, such as a JSON-serialisable `props` that is
        not a mapping, raises `ValueError` with the `[invalid_args]` prefix.
        """
        if isinstance(props, Mapping):
            props = dict(props)
        q = {"kind": kind, "status": status, "label": label, "ids": ids, "props": props, "limit": limit}
        q = {k: v for k, v in q.items() if v is not None}
        return _NODES.validate_json(self._inner.query(json.dumps(q), namespace))
