"""Result types of the stable operation families of the Python binding (issue #11).

Generated from docs/contract/data.schema.json by scripts/gen_result_types.py
(`uv run scripts/gen_result_types.py python`). Do not edit by hand.

The binding returns plain dicts; these types describe them for a type checker. To validate
a result, use `pydantic.TypeAdapter(NodeResult).validate_python(value)`: each `TypedDict`
sets `__pydantic_config__` so keys the schema does not list are refused, except in the
open maps and the `contract_code` error details.

Author: James Dixson (dixson3). License: MIT.
"""

from typing import Any, Literal

from typing_extensions import NotRequired, TypedDict

__all__ = [
    "StampRecord",
    "CommentRecord",
    "RefKindCustom",
    "RefKind",
    "RefRecord",
    "EdgeRecord",
    "NodeRecord",
    "StatusNodeRecord",
    "NodeResult",
    "NodeListResult",
    "PlainNodeResult",
    "EdgeEnd",
    "EdgeView",
    "EdgeAddResult",
    "EdgeRmResult",
    "EdgeListResult",
    "RefResult",
    "ApplyResult",
    "ReceiptHead",
    "RequestIdentity",
    "CommandReceipt",
    "ErrorDetailsContract",
    "GatePendingCommand",
    "ErrorDetailsGateCommandRefused",
    "ErrorDetailsCommandOutcome",
    "ErrorDetailsNotCurrent",
    "ErrorDetailsLockWait",
    "ErrorDetailsEmpty",
    "ErrorDetails",
    "ErrorPython",
    "StoreIdentityEdn",
    "StoreIdentityLadybug",
    "StoreIdentityOfflineJournal",
    "StoreIdentity",
    "StatusResult",
    "ReadinessBlocker",
    "NodeReadinessRecord",
    "ReadinessResult",
]


class StampRecord(TypedDict):
    """Logical timestamp. Built by serializing pim-core `Stamp` (crates/pim-core/src/model.rs)."""
    lamport: int
    replica: str


class CommentRecord(TypedDict):
    """A comment on a node. Built by serializing pim-core `Comment` (crates/pim-core/src/model.rs).
    `by` is omitted when the comment has no actor.
    """
    stamp: StampRecord
    at: int
    by: NotRequired[str]
    body: str


class RefKindCustom(TypedDict):
    """A custom reference kind."""
    custom: str


# What an external reference points at. Built by serializing pim-core `RefKind`
# (crates/pim-core/src/model.rs): a string for the named kinds, `{"custom": name}` for any other
# kind.
RefKind = Literal["url", "path", "node", "commit", "blob"] | RefKindCustom


class RefRecord(TypedDict):
    """An external reference. Built by serializing pim-core `ExternalRef`
    (crates/pim-core/src/model.rs). `role` is omitted when the reference has none.
    """
    id: str
    kind: RefKind
    target: str
    role: NotRequired[str]


# An edge inside a node's `edges_out`. Built by serializing pim-core `Edge`
# (crates/pim-core/src/model.rs). `props` is omitted when empty.
EdgeRecord = TypedDict("EdgeRecord", {
    "id": str,
    "from": str,
    "to": str,
    "type": str,
    "props": NotRequired[dict[str, Any]],
})


class NodeRecord(TypedDict):
    """A node as the low-level store and the label and comment results return it: pim-core `Node`
    serialized as is (crates/pim-embed/src/lib.rs `Facade::get` / `query`;
    crates/pim-app/src/dag.rs `node_out`). `labels`, `props`, `edges_out`, `refs`, `comments`
    and `gate_resolved_by` are omitted when empty, `closed_at` and `close_reason` when the node
    is open or was closed without a reason (`skip_serializing_if` in
    crates/pim-core/src/model.rs).
    """
    id: str
    ns: str
    kind: str
    status: str
    labels: NotRequired[list[str]]
    props: NotRequired[dict[str, Any]]
    edges_out: NotRequired[list[EdgeRecord]]
    refs: NotRequired[list[RefRecord]]
    comments: NotRequired[list[CommentRecord]]
    created_at: int
    updated_at: int
    closed_at: NotRequired[int]
    close_reason: NotRequired[str]
    tombstoned: bool
    gate_resolved_by: NotRequired[list[str]]


class StatusNodeRecord(TypedDict):
    """A node as the node verbs return it: pim-core `Node` plus `effective_status`, the app-level
    status (crates/pim-app/src/node.rs `node_json`). `labels`, `props`, `edges_out`, `refs`,
    `comments` and `gate_resolved_by` are omitted when empty, `closed_at` and `close_reason`
    when the node is open or was closed without a reason (`skip_serializing_if` in
    crates/pim-core/src/model.rs).
    """
    id: str
    ns: str
    kind: str
    status: str
    labels: NotRequired[list[str]]
    props: NotRequired[dict[str, Any]]
    edges_out: NotRequired[list[EdgeRecord]]
    refs: NotRequired[list[RefRecord]]
    comments: NotRequired[list[CommentRecord]]
    created_at: int
    updated_at: int
    closed_at: NotRequired[int]
    close_reason: NotRequired[str]
    tombstoned: bool
    gate_resolved_by: NotRequired[list[str]]
    effective_status: str


class NodeResult(TypedDict):
    """Result of node create, show, update, close, reopen and rm. Built by
    crates/pim-app/src/node.rs `done` (`show_read` for a read session). `store`, `ns` and `app`
    come from `UserInfo::head` (crates/pim-app/src/config.rs); `app` is null on a namespace with
    no bound app.
    """
    store: str
    ns: str
    app: str | None
    node: StatusNodeRecord


class NodeListResult(TypedDict):
    """Result of node list. Built by crates/pim-app/src/node.rs `list_output`. `store`, `ns` and
    `app` come from `UserInfo::head` (crates/pim-app/src/config.rs); `app` is null on a
    namespace with no bound app.
    """
    store: str
    ns: str
    app: str | None
    nodes: list[StatusNodeRecord]
    count: int


class PlainNodeResult(TypedDict):
    """Result of label add, label rm and comment: the plain node, without `effective_status`. Built
    by crates/pim-app/src/dag.rs `node_out`. `store`, `ns` and `app` come from `UserInfo::head`
    (crates/pim-app/src/config.rs); `app` is null on a namespace with no bound app.
    """
    store: str
    ns: str
    app: str | None
    node: NodeRecord


class EdgeEnd(TypedDict):
    """Summary of one end of a verb edge. Built in crates/pim-app/src/dag.rs `edge_json`; `title`
    is `title_of` (the `title`, `text` or `name` prop, else "").
    """
    kind: str
    ns: str
    title: str


# An edge as the edge verbs return it. Built by crates/pim-app/src/dag.rs `edge_json`: `props`
# is always present (possibly empty), and `from_node` / `to_node` are null when that node is not
# readable.
EdgeView = TypedDict("EdgeView", {
    "id": str,
    "type": str,
    "from": str,
    "to": str,
    "props": dict[str, Any],
    "from_node": EdgeEnd | None,
    "to_node": EdgeEnd | None,
})


class EdgeAddResult(TypedDict):
    """Result of edge add. Built in crates/pim-app/src/dag.rs `run_edge_in_command`
    (`EdgeCommand::Add`). `store`, `ns` and `app` come from `UserInfo::head`
    (crates/pim-app/src/config.rs); `app` is null on a namespace with no bound app.
    """
    store: str
    ns: str
    app: str | None
    edge: EdgeView


# Result of edge rm. Built in crates/pim-app/src/dag.rs `run_edge_in_command`
# (`EdgeCommand::Rm`): `removed` is the edge id, `from` its source node. `store`, `ns` and `app`
# come from `UserInfo::head` (crates/pim-app/src/config.rs); `app` is null on a namespace with
# no bound app.
EdgeRmResult = TypedDict("EdgeRmResult", {
    "store": str,
    "ns": str,
    "app": str | None,
    "removed": str,
    "from": str,
})


class EdgeListResult(TypedDict):
    """Result of edge list. Built in crates/pim-app/src/dag.rs `run_edge_in_command`
    (`EdgeCommand::List`). `store`, `ns` and `app` come from `UserInfo::head`
    (crates/pim-app/src/config.rs); `app` is null on a namespace with no bound app.
    """
    store: str
    ns: str
    app: str | None
    node: str
    direction: Literal["incoming", "outgoing"]
    edges: list[EdgeView]


class RefResult(TypedDict):
    """Result of ref add, ref list and ref rm. Built by serializing crates/pim-app/src/ref_cmd.rs
    `RefData`. It has no `store` or `app` key. `backend` is `Opened::backend()`
    (crates/pim-app/src/store.rs), not the URI scheme: `edn` for `edn:` and read sessions,
    `ladybug` for `ladybug:` and `ladybug-memory:`, `memory` for `offline:` (opened as
    `Opened::Memory`, store.rs `open`), `reference` for the regression-only reference journal
    (`Context::with_reference`), which no binding opens. `added` is present on ref add when the
    call attached a reference; `removed` is present on ref rm.
    """
    backend: Literal["edn", "ladybug", "reference", "memory"]
    ns: str
    node: str
    added: NotRequired[RefRecord]
    removed: NotRequired[str]
    refs: list[RefRecord]


class ApplyResult(TypedDict):
    """What one low-level `apply` did (Node `PimStore.apply`, Python `Store.apply`, which wraps it
    in the pydantic `ApplyReport`). Built by serializing pim-core `ApplyReport`
    (crates/pim-embed/src/lib.rs `Facade::apply`).
    """
    created: list[str]
    iotas: int


class ReceiptHead(TypedDict):
    """A journal head: sequence number and root id. Built in crates/pim-app/src/envelope.rs
    `receipt_json` and crates/pim-app/src/graph.rs `store_identity` from pim-core `HeadId`.
    """
    sequence: int
    id: str


class RequestIdentity(TypedDict):
    """The idempotency identity of a request. Built by serializing pim-core `RequestIdentity`
    (crates/pim-core/src/authority.rs).
    """
    key: str
    digest_version: str
    digest: str


class CommandReceipt(TypedDict):
    """The receipt of the command the handle's last call committed (`lastCommand()` /
    `last_command()`). Built by crates/pim-app/src/envelope.rs `receipt_json`. Only `ladybug:`
    and `ladybug-memory:` stores issue one; the accessor returns null on `edn:` and `offline:`
    and after a read or a failed call. `request` is null when the command carried no request
    identity.
    """
    status: Literal["committed_applied"]
    journal_id: str
    command_id: str
    head: ReceiptHead
    request: RequestIdentity | None
    event_count: int


class ErrorDetailsContract(TypedDict):
    """Details of a refusal under a consumer contract (`Error::Contract`, ADR 0020):
    `contract_code` added to the details of the refusal it tags (crates/pim-app/src/envelope.rs
    `error_details`). Additional properties stay open because the tagged error's own details are
    merged in.
    """
    contract_code: str


class GatePendingCommand(TypedDict):
    """A gate command condition that would have run. Built by serializing pim-core
    `gate::PendingCommand` (crates/pim-core/src/gate.rs); `cwd` is absolute.
    """
    condition: str
    command: str
    cwd: str


class ErrorDetailsGateCommandRefused(TypedDict):
    """Details of a gate command refused by the handle's policy (`Error::GateCommandRefused`, code
    `unsupported`). Built by crates/pim-app/src/envelope.rs `error_details`; `alias` is null
    when the gate has none.
    """
    reason: Literal["gate_command_refused"]
    gate: str
    alias: str | None
    commands: list[GatePendingCommand]


class ErrorDetailsCommandOutcome(TypedDict):
    """Details of a typed command outcome (`Error::CommandOutcome`: codes `command_rejected`,
    `authority_outcome_unknown`, `committed_pending`). Built by crates/pim-app/src/envelope.rs
    `error_details`; `command_status` is `CommandOutcome::code`
    (crates/pim-core/src/authority.rs). Derived from the code only: no test produces this error.
    """
    command_status: Literal["rejected", "authority_outcome_unknown", "committed_applied", "committed_pending"]
    command: dict[str, Any]


class ErrorDetailsNotCurrent(TypedDict):
    """Details of `not_current` (`Error::NotCurrent`). Built by crates/pim-app/src/envelope.rs
    `error_details`. Derived from the code only: no test produces this error.
    """
    journal_head: int
    applied_head: int


class ErrorDetailsLockWait(TypedDict):
    """Details of a `db_busy` from the lock wait of an `edn:` store (`Error::LockWait`):
    `waited_ms` is the time the call waited for the store's locks, summed over its acquisitions,
    and `lock_timeout_ms` the wait in force. Built by crates/pim-app/src/envelope.rs
    `error_details`. Every other `db_busy` has no details.
    """
    waited_ms: int
    lock_timeout_ms: int


class ErrorDetailsEmpty(TypedDict):
    """Details of an error that carries none (the `_` arm of crates/pim-app/src/envelope.rs
    `error_details`).
    """


# The error's `details`. Built by crates/pim-app/src/envelope.rs `error_details`; empty for most
# errors. Open map by design: `contract_code` is merged into the details of the error it tags,
# and document errors add their own keys. Its named variants are listed in `x-variants`. Named
# variants: `ErrorDetailsContract`, `ErrorDetailsGateCommandRefused`,
# `ErrorDetailsCommandOutcome`, `ErrorDetailsNotCurrent`, `ErrorDetailsLockWait`,
# `ErrorDetailsEmpty`. A key check does not narrow this type to a variant: check the variant's
# discriminator key, then cast, for example `cast(ErrorDetailsContract, value)`.
ErrorDetails = dict[str, Any]


class ErrorPython(TypedDict):
    """The Python handle's last error (`Pim.last_error()`), built in
    crates/pim-py/python/pim/__init__.py `Pim._call` from the raised `PimError`. Null after a
    success.
    """
    code: str
    message: str
    details: ErrorDetails
    exit_code: int


class StoreIdentityEdn(TypedDict):
    """Store identity of an `edn:` store and of `offline:` over an EDN store file or archive. Built
    by crates/pim-app/src/graph.rs `store_identity` (the `edn` closure): `head` is the command
    chain's hash, `seq` the last command's number, `journal_id` the chain's genesis head.
    """
    backend: Literal["edn", "offline"]
    store_id: str
    journal_id: str
    head: str
    seq: int


class StoreIdentityLadybug(TypedDict):
    """Store identity of a `ladybug:` or `ladybug-memory:` store and of `offline:` over a Ladybug
    authority backup. Built by crates/pim-app/src/graph.rs `store_identity` (the `ladybug`
    closure): `seq` equals `head.sequence`.
    """
    backend: Literal["ladybug", "ladybug-memory", "offline"]
    store_id: str
    journal_id: str
    head: ReceiptHead
    seq: int


class StoreIdentityOfflineJournal(TypedDict):
    """Store identity of `offline:` over a Ladybug store directory. Built by
    crates/pim-app/src/graph.rs `store_identity` (`OfflineCapture::Journal`): every field but
    `backend` is null.
    """
    backend: Literal["offline"]
    store_id: None
    journal_id: None
    head: None
    seq: None


# The open store's identity and head; one variant per backend family.
StoreIdentity = StoreIdentityEdn | StoreIdentityLadybug | StoreIdentityOfflineJournal


class StatusResult(TypedDict):
    """Result of `status`. Built by crates/pim-embed/src/ops.rs `status`."""
    version: str
    schema_version: int


class ReadinessBlocker(TypedDict):
    """What blocks a node. Built by serializing pim-core `Blocker`
    (crates/pim-core/src/appspec/readiness.rs); `via` is present only for a `children` blocker.
    """
    node: str
    edge_type: str
    role: Literal["dependency", "blocker", "parent", "children"]
    via: NotRequired[str]


class NodeReadinessRecord(TypedDict):
    """Readiness of one node. Built by serializing pim-core `NodeReadiness`
    (crates/pim-core/src/appspec/readiness.rs); `blockers` is omitted when empty.
    """
    id: str
    kind: str
    status: str
    ready: bool
    blocked: bool
    blockers: NotRequired[list[ReadinessBlocker]]


class ReadinessResult(TypedDict):
    """Result of the `readiness` builtin and the read-session `readiness`. Built by serializing
    crates/pim-app/src/builtins/readiness.rs `ReadyData`. It has no `store` key, and `app` is
    never null (the builtin needs a bound app). `blocked` is present only with the `explain`
    option; `cycles` only when the graph has a readiness cycle.
    """
    app: str
    ns: str
    ready: list[NodeReadinessRecord]
    blocked: NotRequired[list[NodeReadinessRecord]]
    cycles: NotRequired[list[str]]


# pydantic reads `__pydantic_config__` from each TypedDict, nested ones included.
for _shape in (
    StampRecord,
    CommentRecord,
    RefKindCustom,
    RefRecord,
    EdgeRecord,
    NodeRecord,
    StatusNodeRecord,
    NodeResult,
    NodeListResult,
    PlainNodeResult,
    EdgeEnd,
    EdgeView,
    EdgeAddResult,
    EdgeRmResult,
    EdgeListResult,
    RefResult,
    ApplyResult,
    ReceiptHead,
    RequestIdentity,
    CommandReceipt,
    GatePendingCommand,
    ErrorDetailsGateCommandRefused,
    ErrorDetailsCommandOutcome,
    ErrorDetailsNotCurrent,
    ErrorDetailsLockWait,
    ErrorDetailsEmpty,
    ErrorPython,
    StoreIdentityEdn,
    StoreIdentityLadybug,
    StoreIdentityOfflineJournal,
    StatusResult,
    ReadinessBlocker,
    NodeReadinessRecord,
    ReadinessResult,
):
    setattr(_shape, "__pydantic_config__", {"extra": "forbid"})
for _shape in (
    ErrorDetailsContract,
):
    setattr(_shape, "__pydantic_config__", {"extra": "allow"})
del _shape
