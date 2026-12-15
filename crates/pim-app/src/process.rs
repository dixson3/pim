//! Process activation (ADR 0014) runs acyclic process definitions with
//! exclusive gateways through the application-layer `process` builtin.
//!
//! **Not dependency readiness.** AppSpec readiness (`readiness` builtin,
//! `pim ready`) answers "what is unblocked" over blocking edges. Activation
//! answers "which occurrences of this run are actionable" over
//! non-blocking `sequence-flow` edges and per-run state. The two never share
//! output: the process app enables no `readiness` builtin, and this module
//! reports `actionable` occurrences, never `ready` nodes.
//!
//! **Identity (C12).** A run is a `process-run` node (`instance-of` ->
//! process). Each element gets exactly one `occurrence` per run
//! (`occurrence-of` -> element, `in-run` -> run), all created when the run
//! starts. Each try is an `attempt` node (`attempt-of` -> occurrence),
//! numbered `n` = 1, 2, ...; a retry is a new attempt and never overwrites
//! an earlier one. Run nodes carry no aliases and are stamped like any
//! other node. They live in the definition's namespace.
//!
//! **States.** Occurrence `status`: `pending`, `running`, `succeeded`,
//! `failed`, `skipped`, `blocked`; a gateway occurrence records its
//! `selection`, a task occurrence its rework `cycles`. Attempt `status`:
//! `running`, `succeeded`, `failed`. Run `status`: `running`, `completed`;
//! the run **outcome** (ADR 0017: `created`, `running`, `retrying`;
//! terminal `succeeded`, `exception`, `cancelled`, `exhausted`) says how it
//! ended, with output references checked against the reached success
//! end's contract.
//!
//! **Activation** (Momotron `edge_status` / `classify` / `settle`, §M). A
//! flow is *inactive* if its source was skipped, *broken* if its source
//! failed or is blocked, *pending* until its source succeeded, and then
//! *active* — for a gateway source only when its outcome equals the
//! gateway's selection (else inactive). A pending occurrence with no
//! incoming flows is ready; with any broken flow it is blocked; with any
//! pending flow it waits; with every flow inactive it is skipped;
//! otherwise it is ready. After every transition, `settle` walks the
//! elements in topological order and records `skipped` for skipped
//! occurrences and `succeeded` for ready start/end events. Settlement
//! checks the reached end and its output contract. A run with no remaining
//! actionable or running work settles to a terminal outcome (ADR 0017).
//! Flow-derived blockers appear in `show`. Rework exhaustion records `blocked`.
//!
//! **Results** are reported by the external executor (Momotron), never
//! produced here: `claim` opens an attempt on an actionable occurrence;
//! `complete` accepts it (a task records `outputs` / `result`; a gateway
//! selects `outputs.route` of its predecessors' latest successful
//! attempts, else its `:default`, else the occurrence fails — an
//! undeclared route falls back to `:default` the same way); `fail` records
//! the failure, and a task is retried (back to `pending`) while its
//! `cycles` < `rework.max_cycles` (default 1, as Momotron), else blocked.
//! A failed gateway attempt fails the occurrence. Nothing here runs an
//! agent, a command or a check (C3.8).
//!
//! A gateway attempt records `outputs = {route, candidates}` (Momotron
//! `gateway_route`), so a gateway feeding a gateway routes on it.
//!
//! **Pinned definitions.** `start` records the digest of the canonical
//! C12 graph (`definition_sha256`); every later operation on the run
//! refuses a changed graph with `process_definition_changed` (envelope
//! `conflict`), and `update` refuses to change a process while one of its
//! runs is running. **Protected run state:** generic verbs may not create,
//! change or link run nodes ([`guard_generic`], rule `run_state_protected`;
//! `--raw` is the explicit bypass), and a malformed run shape is
//! `malformed_run` (`invalid_args`), never an internal error.
//!
//! **Journaled.** Every operation is one atomic `Store::apply` of ordinary
//! mutations under the bound spec, through the existing app dispatch, so
//! document mode, frozen LadybugDB mode, freeze / restore and resume see runs
//! exactly like any other history.

use std::collections::BTreeMap;

use pim_core::{
    ActorId, AppSpec, CommandStore, EdgeId, Error, GraphRead, Mutation, Namespace, Node, NodeId,
    Op, Result,
};
use pim_document::process::{
    self as profile, ElementKind, FLOW_EDGE, MEMBERSHIP_EDGE, PROCESS_KIND, ProcessGraph,
};
use pim_document::profile::{ALIAS_LABEL_PREFIX, EDGE_ALIAS_PROP};
use serde_json::{Value, json};

use crate::config::{self, UserInfo};
use crate::store::find_node;

/// Run node kind.
pub const RUN_KIND: &str = "process-run";
/// Occurrence node kind.
pub const OCCURRENCE_KIND: &str = "occurrence";
/// Attempt node kind.
pub const ATTEMPT_KIND: &str = "attempt";
/// Run -> process.
pub const INSTANCE_OF: &str = "instance-of";
/// Occurrence -> element.
pub const OCCURRENCE_OF: &str = "occurrence-of";
/// Occurrence -> run.
pub const IN_RUN: &str = "in-run";
/// Attempt -> occurrence.
pub const ATTEMPT_OF: &str = "attempt-of";

/// Occurrence states.
pub const PENDING: &str = "pending";
/// Occurrence/attempt state.
pub const RUNNING: &str = "running";
/// Occurrence/attempt state.
pub const SUCCEEDED: &str = "succeeded";
/// Occurrence/attempt state.
pub const FAILED: &str = "failed";
/// Occurrence state.
pub const SKIPPED: &str = "skipped";
/// Occurrence state.
pub const BLOCKED: &str = "blocked";
/// Run state.
pub const RUN_RUNNING: &str = "running";
/// Run state.
pub const RUN_COMPLETED: &str = "completed";

/// Run prop: the terminal outcome (ADR 0017).
pub const OUTCOME_PROP: &str = "outcome";
/// Run prop: why the run reached its outcome.
pub const OUTCOME_REASON_PROP: &str = "outcome_reason";
/// Run prop: the key of the end event the run reached (or null).
pub const END_PROP: &str = "end";
/// Run prop: checked output references of a succeeded run.
pub const RUN_OUTPUTS_PROP: &str = "outputs";
/// Run prop: who cancelled the run.
pub const CANCELLED_BY_PROP: &str = "cancelled_by";
/// Nonterminal outcome: no attempt has been claimed yet.
pub const OUTCOME_CREATED: &str = "created";
/// Nonterminal outcome: work is actionable or in progress.
pub const OUTCOME_RUNNING: &str = "running";
/// Nonterminal outcome: a task failed and waits for its retry.
pub const OUTCOME_RETRYING: &str = "retrying";
/// Terminal outcome: a success end was reached and its contract holds.
pub const OUTCOME_SUCCEEDED: &str = "succeeded";
/// Terminal outcome: an exception end, an unmet output contract or an
/// unrecoverable failure.
pub const OUTCOME_EXCEPTION: &str = "exception";
/// Terminal outcome: cancelled by `run cancel`.
pub const OUTCOME_CANCELLED: &str = "cancelled";
/// Terminal outcome: a task used its rework budget and the process
/// declares no error end.
pub const OUTCOME_EXHAUSTED: &str = "exhausted";
/// Terminal outcomes.
pub const TERMINAL_OUTCOMES: &[&str] = &[
    OUTCOME_SUCCEEDED,
    OUTCOME_EXCEPTION,
    OUTCOME_CANCELLED,
    OUTCOME_EXHAUSTED,
];
/// Message prefix of outputs refused against the declared contract
/// (envelope `invalid_args`).
pub const OUTPUT_CONTRACT_VIOLATION: &str = "output_contract_violation";

/// Attempt prop: digest of the submitted result (ADR 0020).
pub const RESULT_DIGEST_PROP: &str = "result_sha256";
/// A different result for an attempt that already has one (`conflict`).
pub const RESULT_CONFLICT: &str = "result_conflict";
/// A reply for an attempt that is no longer the occurrence's latest, or
/// that was settled without a submitted result (`conflict`).
pub const STALE_ATTEMPT: &str = "stale_attempt";
/// `--attempt` names no attempt of the occurrence (`conflict`).
pub const UNKNOWN_ATTEMPT: &str = "unknown_attempt";
/// `--result-sha256` differs from the digest of the submitted result
/// (`invalid_args`).
pub const RESULT_DIGEST_MISMATCH: &str = "result_digest_mismatch";
/// A submission for a run that has ended or an occurrence with no running
/// attempt (`conflict`). The message carries no prefix; the reason travels
/// only in `details.contract_code`.
pub const NOT_RUNNING: &str = "not_running";
/// Every reason a `complete` or `fail` is refused under the attempt
/// contract, as carried in `details.contract_code` of the refusal.
pub const ATTEMPT_CONTRACT_CODES: &[&str] = &[
    RESULT_CONFLICT,
    STALE_ATTEMPT,
    UNKNOWN_ATTEMPT,
    RESULT_DIGEST_MISMATCH,
    OUTPUT_CONTRACT_VIOLATION,
    NOT_RUNNING,
];

/// The digest of one submitted result: sha256 hex of the canonical JSON of
/// `{kind, outputs, result}` (complete) or `{kind, reason}` (fail).
pub fn result_digest(
    kind: &str,
    outputs: &Option<Value>,
    result: &Option<Value>,
    reason: Option<&str>,
) -> String {
    let v = if kind == "fail" {
        json!({"kind": kind, "reason": reason})
    } else {
        json!({"kind": kind, "outputs": outputs, "result": result})
    };
    let mut text = String::new();
    pim_core::model::canonical_json(&v, &mut text);
    pim_document::source_hash(text.as_bytes())
}

/// Attempt identity (ADR 0020): `None` to proceed with a fresh submission
/// (the running attempt is checked as before), `Some(attempt)` when the
/// identified attempt already recorded exactly this result (a replay).
fn identify(
    view: &RunView,
    i: usize,
    attempt: Option<&str>,
    digest: &str,
    claimed: Option<&str>,
) -> Result<Option<AttemptView>> {
    if let Some(c) = claimed
        && !c.eq_ignore_ascii_case(digest)
    {
        return Err(Error::InvalidArgs(format!(
            "{RESULT_DIGEST_MISMATCH}: --result-sha256 {c} does not match the submitted result ({digest})"
        ))
        .with_contract_code(RESULT_DIGEST_MISMATCH));
    }
    let Some(want) = attempt else {
        return Ok(None);
    };
    let want = want.trim().to_ascii_lowercase();
    let key = &view.def.graph.elements[i].key;
    let o = &view.occ[i];
    let hits: Vec<&AttemptView> = o
        .attempts
        .iter()
        .filter(|a| !want.is_empty() && a.id.to_hex().starts_with(&want))
        .collect();
    let a = match hits.as_slice() {
        [a] => *a,
        _ => {
            return Err(Error::Conflict(format!(
                "{UNKNOWN_ATTEMPT}: `{key}` has no attempt {want}"
            ))
            .with_contract_code(UNKNOWN_ATTEMPT));
        }
    };
    if o.attempts.last().map(|l| l.id) != Some(a.id) {
        return Err(Error::Conflict(format!(
            "{STALE_ATTEMPT}: attempt {} (n={}) of `{key}` was superseded by attempt n={}",
            a.id.to_hex(),
            a.n,
            o.attempts.len()
        ))
        .with_contract_code(STALE_ATTEMPT));
    }
    if a.status == RUNNING {
        return Ok(None);
    }
    match a.node.props.get(RESULT_DIGEST_PROP).and_then(Value::as_str) {
        Some(d) if d == digest => Ok(Some(a.clone())),
        Some(d) => Err(Error::Conflict(format!(
            "{RESULT_CONFLICT}: attempt {} of `{key}` already recorded result {d}; this result is {digest}",
            a.id.to_hex()
        ))
        .with_contract_code(RESULT_CONFLICT)),
        None => Err(Error::Conflict(format!(
            "{STALE_ATTEMPT}: attempt {} of `{key}` was settled ({}) without a submitted result",
            a.id.to_hex(),
            a.status
        ))
        .with_contract_code(STALE_ATTEMPT)),
    }
}

/// The acknowledgement of a recorded result (the same object on the
/// original submission and on every replay).
fn ack(view: &RunView, i: usize, a: &AttemptView, kind: &str, digest: &str) -> Value {
    json!({
        "run": view.run.to_hex(),
        "occurrence": view.occ[i].id.to_hex(),
        "element": view.def.graph.elements[i].key,
        "attempt": a.id.to_hex(),
        "n": a.n,
        "kind": kind,
        "result_sha256": digest,
    })
}

/// The response to a replayed submission: the acknowledgement plus the
/// run's current state; nothing is written.
fn replayed(view: &RunView, i: usize, a: &AttemptView, kind: &str, digest: &str) -> Outcome {
    let o = &view.occ[i];
    let v = json!({
        "run": view.run.to_hex(),
        "occurrence": o.id.to_hex(),
        "element": view.def.graph.elements[i].key,
        "attempt": a.id.to_hex(),
        "n": a.n,
        "status": o.status,
        "cycles": o.cycles,
        "run_status": view.status,
        "completed": view.status == RUN_COMPLETED,
        "outcome": view.outcome_json(),
        "actionable": view.actionable_json(),
        "ack": ack(view, i, a, kind, digest),
        "replayed": true,
    });
    let human = format!(
        "`{}` attempt {}: {kind} already recorded ({}); nothing written",
        view.def.graph.elements[i].key,
        a.n,
        &digest[..12]
    );
    (v, human)
}

/// Message prefix of a claim refused because the claimer revised the
/// round's subject (ADR 0018; envelope `conflict`).
pub const REVIEWER_NOT_INDEPENDENT: &str = "reviewer_not_independent";

/// Default `rework.max_cycles` (Momotron's default).
pub const DEFAULT_MAX_CYCLES: u64 = 1;

/// The operations of the `process` builtin.
pub const OPS: &[&str] = &[
    "start",
    "ready",
    "claim",
    "complete",
    "fail",
    "cancel",
    "show",
    "invoke",
    "invocations",
    "caller",
    "repeat",
    "rounds",
];

const STATUS: &str = "status";

/// Derived activation of a pending occurrence (Momotron `classify`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activation {
    /// Actionable.
    Ready,
    /// Waiting for a predecessor.
    Waiting,
    /// A predecessor failed or is blocked.
    Blocked,
    /// Every incoming flow is inactive.
    Skip,
}

impl Activation {
    /// Wire name.
    pub fn as_str(self) -> &'static str {
        match self {
            Activation::Ready => "ready",
            Activation::Waiting => "waiting",
            Activation::Blocked => "blocked",
            Activation::Skip => "skip",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FlowStatus {
    Active,
    Inactive,
    Pending,
    Broken,
}

/// A process definition read from a store.
#[derive(Clone, Debug)]
pub struct Definition {
    /// The process node.
    pub process: NodeId,
    /// Its display key (alias, else id).
    pub key: String,
    /// The C12 graph (elements sorted by key, flows by key).
    pub graph: ProcessGraph,
    /// Element node ids, parallel to `graph.elements`.
    pub element_ids: Vec<NodeId>,
}

/// One attempt of an occurrence.
#[derive(Clone, Debug)]
pub struct AttemptView {
    /// Node id.
    pub id: NodeId,
    /// 1-based attempt number.
    pub n: u64,
    /// `running`, `succeeded` or `failed`.
    pub status: String,
    /// The attempt node.
    pub node: Node,
}

/// One occurrence of a run.
#[derive(Clone, Debug)]
pub struct OccurrenceView {
    /// Node id.
    pub id: NodeId,
    /// Occurrence state.
    pub status: String,
    /// Gateway selection.
    pub selection: Option<String>,
    /// Rework cycles used.
    pub cycles: u64,
    /// Attempts, by `n`.
    pub attempts: Vec<AttemptView>,
}

/// A run with its definition and every occurrence.
#[derive(Clone, Debug)]
pub struct RunView {
    /// The run node.
    pub run: NodeId,
    /// Run state.
    pub status: String,
    /// The definition.
    pub def: Definition,
    /// Occurrences, parallel to `def.graph.elements`.
    pub occ: Vec<OccurrenceView>,
    /// The definition digest recorded at `start`.
    pub definition_sha256: Option<String>,
    /// True when the live definition still has that digest. Only a
    /// completed run can be read with `false` (its history is rebuilt from
    /// its own occurrences); every write needs `true`.
    pub definition_current: bool,
    /// The run node's props (the recorded outcome lives here, ADR 0017).
    pub run_props: pim_core::Props,
}

fn str_prop<'a>(n: &'a Node, k: &str) -> Option<&'a str> {
    n.props.get(k).and_then(Value::as_str)
}

fn status(n: &Node) -> String {
    AppSpec::effective_status(n).to_string()
}

/// The display key of a node: its first `pim-alias:` label, else its id.
pub fn node_key(n: &Node) -> String {
    n.labels
        .iter()
        .find_map(|l| l.strip_prefix(ALIAS_LABEL_PREFIX))
        .map_or_else(|| n.id.to_hex(), str::to_string)
}

fn edge_key(e: &pim_core::Edge) -> String {
    e.props
        .get(EDGE_ALIAS_PROP)
        .and_then(Value::as_str)
        .map_or_else(|| e.id.to_hex(), str::to_string)
}

/// A live (created, not tombstoned) node. A read error propagates; it is
/// never reported as an absent node.
fn live<R: GraphRead + ?Sized>(store: &R, id: &NodeId) -> Result<Option<Node>> {
    Ok(store.node(id)?.filter(|n| !n.tombstoned))
}

/// A storage/runtime failure (as opposed to a refusal about the data). Such
/// errors always propagate; they are never folded into a semantic outcome.
fn is_storage_error(e: &Error) -> bool {
    matches!(
        e,
        Error::Internal(_)
            | Error::DbBusy(_)
            | Error::LockWait { .. }
            | Error::Io(_)
            | Error::Git { .. }
            | Error::Wal(_)
    )
}

/// Live nodes at the far end of `edges` (`from` ends), in edge order.
fn live_froms<R: GraphRead + ?Sized>(store: &R, edges: &[pim_core::Edge]) -> Result<Vec<Node>> {
    let mut out = Vec::new();
    for e in edges {
        if let Some(n) = live(store, &e.from)? {
            out.push(n);
        }
    }
    Ok(out)
}

/// The spec must declare the run kinds and links (it is the process app,
/// or one with the same run vocabulary).
pub fn check_spec(spec: Option<&AppSpec>) -> Result<()> {
    let spec = spec.ok_or_else(|| {
        Error::InvalidArgs("process runs need a namespace bound to the `process` app".into())
    })?;
    let kinds = [PROCESS_KIND, RUN_KIND, OCCURRENCE_KIND, ATTEMPT_KIND];
    let edges = [FLOW_EDGE, INSTANCE_OF, OCCURRENCE_OF, IN_RUN, ATTEMPT_OF];
    let missing: Vec<&str> = kinds
        .iter()
        .filter(|k| spec.kind(k).is_none())
        .chain(
            edges
                .iter()
                .filter(|t| !spec.edge_types.iter().any(|e| e.name == **t)),
        )
        .copied()
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(Error::InvalidArgs(format!(
            "app `{}` lacks the process run vocabulary ({})",
            spec.app.name,
            missing.join(", ")
        )))
    }
}

/// Document code of a run refused because its definition changed (envelope
/// `conflict`); carried as the message prefix of a core `Conflict`.
pub const PROCESS_DEFINITION_CHANGED: &str = "process_definition_changed";
/// Message prefix of a refused malformed run shape (envelope `invalid_args`).
pub const MALFORMED_RUN: &str = "malformed_run";
/// Message prefix of two elements sharing one key (envelope `invalid_args`).
pub const AMBIGUOUS_ALIAS: &str = "ambiguous_alias";
/// Run prop: the definition snapshot digest recorded at `start`.
pub const DEFINITION_DIGEST_PROP: &str = "definition_sha256";
/// AppSpec rule of a refused generic write to run state.
pub const RULE_RUN_STATE_PROTECTED: &str = "run_state_protected";

fn changed(msg: impl Into<String>) -> Error {
    Error::Conflict(format!("{PROCESS_DEFINITION_CHANGED}: {}", msg.into()))
}

fn malformed(msg: impl Into<String>) -> Error {
    Error::InvalidArgs(format!("{MALFORMED_RUN}: {}", msg.into()))
}

/// Read the definition of process node `pid`, then check it against the
/// C12 profile (definitions written by generic verbs bypass the compiler).
pub fn definition<R: GraphRead + ?Sized>(store: &R, pid: NodeId) -> Result<Definition> {
    let def = read_definition(store, pid)?;
    let violations = profile::check(&def.graph);
    if !violations.is_empty() {
        let list: Vec<String> = violations
            .iter()
            .map(|v| format!("{} [{}]: {}", v.code, v.rule, v.message))
            .collect();
        return Err(Error::InvalidArgs(format!(
            "process `{}` is not a valid C12 process: {}",
            def.key,
            list.join("; ")
        )));
    }
    Ok(def)
}

/// Read the graph of process node `pid` (its elements, `element-of` ->
/// process, and the flows between them) without the C12 check. Two
/// elements with one key are refused (`ambiguous_alias`), so a key always
/// names exactly one element.
pub fn read_definition<R: GraphRead + ?Sized>(store: &R, pid: NodeId) -> Result<Definition> {
    let p = live(store, &pid)?
        .filter(|n| n.kind == PROCESS_KIND)
        .ok_or_else(|| Error::InvalidArgs(format!("node {pid} is not a live `process` node")))?;
    let members: Vec<pim_core::Edge> = store
        .incoming(&pid)?
        .into_iter()
        .filter(|e| e.ty == MEMBERSHIP_EDGE)
        .collect();
    let member_nodes = live_froms(store, &members)?;
    let mut elements: Vec<(String, NodeId, ElementKind, &Node)> = member_nodes
        .iter()
        .filter_map(|n| ElementKind::of(&n.kind).map(|k| (node_key(n), n.id, k, n)))
        .collect();
    elements.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
    elements.dedup_by_key(|e| e.1);
    if let Some(w) = elements.windows(2).find(|w| w[0].0 == w[1].0) {
        return Err(Error::InvalidArgs(format!(
            "{AMBIGUOUS_ALIAS}: elements {} and {} of process `{}` share the key `{}`",
            w[0].1.to_hex(),
            w[1].1.to_hex(),
            node_key(&p),
            w[0].0
        )));
    }
    let index: BTreeMap<NodeId, usize> =
        elements.iter().enumerate().map(|(i, e)| (e.1, i)).collect();
    let mut flows: Vec<(String, EdgeId, profile::Flow)> = Vec::new();
    for (i, (_, id, _, _)) in elements.iter().enumerate() {
        for e in store.outgoing(id)? {
            if e.ty != FLOW_EDGE {
                continue;
            }
            if let Some(&to) = index.get(&e.to) {
                flows.push((
                    edge_key(&e),
                    e.id,
                    profile::Flow {
                        key: edge_key(&e),
                        from: i,
                        to,
                        outcome: e.props.get("outcome").cloned(),
                    },
                ));
            }
        }
    }
    flows.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
    let graph = ProcessGraph {
        process: node_key(&p),
        elements: elements
            .iter()
            .map(|(key, _, kind, n)| profile::Element {
                key: key.clone(),
                kind: *kind,
                props: n.props.clone(),
            })
            .collect(),
        flows: flows.into_iter().map(|f| f.2).collect(),
    };
    Ok(Definition {
        process: pid,
        key: graph.process.clone(),
        element_ids: elements.iter().map(|e| e.1).collect(),
        graph,
    })
}

/// Resolve a process target: a `pim-alias` (exact, live, kind `process`),
/// else a node id or unique prefix.
pub fn find_process<R: GraphRead + ?Sized>(
    store: &R,
    ns: &Namespace,
    target: &str,
) -> Result<NodeId> {
    let label = format!("{ALIAS_LABEL_PREFIX}{target}");
    let hits: Vec<NodeId> = store
        .nodes_in(ns)?
        .into_iter()
        .filter(|n| !n.tombstoned && n.kind == PROCESS_KIND && n.labels.contains(&label))
        .map(|n| n.id)
        .collect();
    match hits.as_slice() {
        [one] => Ok(*one),
        [] => {
            let id = find_node(store, ns, target).map_err(|e| match e {
                // Only an absent/invalid target is "no process"; a storage
                // error stays a storage error.
                Error::NotFound(_) | Error::InvalidArgs(_) => {
                    Error::NotFound(format!("no process `{target}` in namespace {ns}"))
                }
                e => e,
            })?;
            match live(store, &id)? {
                Some(n) if n.kind == PROCESS_KIND => Ok(id),
                _ => Err(Error::InvalidArgs(format!(
                    "`{target}` is not a `process` node"
                ))),
            }
        }
        _ => Err(Error::InvalidArgs(format!(
            "process alias `{target}` is ambiguous"
        ))),
    }
}

fn find_kind<R: GraphRead + ?Sized>(
    store: &R,
    ns: &Namespace,
    target: &str,
    kind: &str,
) -> Result<NodeId> {
    let id = find_node(store, ns, target)?;
    match live(store, &id)? {
        Some(n) if n.kind == kind => Ok(id),
        Some(n) => Err(Error::InvalidArgs(format!(
            "`{target}` is a `{}` node, not a `{kind}`",
            n.kind
        ))),
        None => Err(Error::NotFound(format!("node {target}"))),
    }
}

/// Resolve a run target (node id or unique prefix of a `process-run`).
pub fn find_run<R: GraphRead + ?Sized>(store: &R, ns: &Namespace, target: &str) -> Result<NodeId> {
    find_kind(store, ns, target, RUN_KIND)
}

/// The run an occurrence belongs to (its `in-run` edge).
pub fn run_of<R: GraphRead + ?Sized>(store: &R, occ: &NodeId) -> Result<NodeId> {
    store
        .outgoing(occ)?
        .into_iter()
        .find(|e| e.ty == IN_RUN)
        .map(|e| e.to)
        .ok_or_else(|| malformed(format!("occurrence {occ} has no `in-run` edge")))
}

/// Resolve an occurrence target: `RUN:ELEMENT` (run id or prefix, element
/// key — its alias, else its id) or an occurrence id / unique prefix.
/// Returns (run, element index).
pub fn find_occurrence<R: GraphRead + ?Sized>(
    store: &R,
    ns: &Namespace,
    target: &str,
) -> Result<(RunView, usize)> {
    if let Some((run, element)) = target.split_once(':') {
        let run = find_run(store, ns, run)?;
        let view = load_run(store, run)?;
        let i = view
            .def
            .graph
            .elements
            .iter()
            .position(|e| e.key == element)
            .ok_or_else(|| {
                Error::NotFound(format!(
                    "run {} has no occurrence of element `{element}`",
                    run.to_hex()
                ))
            })?;
        return Ok((view, i));
    }
    let occ = find_kind(store, ns, target, OCCURRENCE_KIND)?;
    let view = load_run(store, run_of(store, &occ)?)?;
    let i = view
        .occ
        .iter()
        .position(|o| o.id == occ)
        .ok_or_else(|| malformed(format!("occurrence {occ} is not in its run")))?;
    Ok((view, i))
}

/// Load run `run`: its pinned definition and every occurrence with its
/// attempts.
///
/// The run records the digest of its definition at `start`
/// ([`DEFINITION_DIGEST_PROP`]); the live graph must still have that
/// digest, else `process_definition_changed` (a run never adopts another
/// definition, as Momotron's `workflow-changed`). A run shape that the
/// `process` builtin cannot have written (a missing or duplicated
/// occurrence, a link to a foreign element, gapped attempt numbers) is
/// `malformed_run`. Neither is ever an internal error.
///
/// This is the strict load every write uses. Reads use [`load_run_read`].
pub fn load_run<R: GraphRead + ?Sized>(store: &R, run: NodeId) -> Result<RunView> {
    load(store, run, false)
}

/// [`load_run`] for reads (`run show`, `run ready`): a **completed** run
/// stays readable after its definition changed. Its view is rebuilt from
/// its journaled occurrences and the element nodes they link to (no flows:
/// a completed run has nothing pending to classify), with
/// `definition_current: false`. A running run whose definition changed is
/// still `process_definition_changed`.
pub fn load_run_read<R: GraphRead + ?Sized>(store: &R, run: NodeId) -> Result<RunView> {
    load(store, run, true)
}

/// Occurrence prop: the element's definition-derived fields at `start`
/// (`{"kind", "props"}`, props as hashed by the run digest), so a
/// completed run reads back exactly what it ran even after its definition
/// changed.
pub const SNAPSHOT_PROP: &str = "definition";

fn snapshot(e: &profile::Element) -> Value {
    let props: serde_json::Map<String, Value> = e
        .props
        .iter()
        .filter(|(k, v)| !profile::DIGEST_EXCLUDED_PROPS.contains(&k.as_str()) && !v.is_null())
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    json!({"kind": e.kind.as_str(), "props": props})
}

/// The graph of a completed run whose definition changed, from its own
/// journal: one element per occurrence, keyed by the occurrence's
/// `element` and described by its start-time snapshot ([`SNAPSHOT_PROP`]),
/// never by today's element props; no flows (nothing is pending).
fn historical_definition<R: GraphRead + ?Sized>(
    store: &R,
    run: &Node,
    pid: NodeId,
) -> Result<Definition> {
    let mut elements: Vec<(String, NodeId, profile::Element)> = Vec::new();
    for e in store
        .incoming(&run.id)?
        .into_iter()
        .filter(|e| e.ty == IN_RUN)
    {
        let Some(o) = live(store, &e.from)?.filter(|n| n.kind == OCCURRENCE_KIND) else {
            continue;
        };
        let bad = |what: &str| malformed(format!("occurrence {} {what}", o.id));
        let key = str_prop(&o, "element").ok_or_else(|| bad("has no `element` key"))?;
        let snap = o
            .props
            .get(SNAPSHOT_PROP)
            .ok_or_else(|| bad("has no start-time definition snapshot"))?;
        let kind = snap
            .get("kind")
            .and_then(Value::as_str)
            .and_then(ElementKind::of)
            .ok_or_else(|| bad("has a snapshot without an element kind"))?;
        let props: BTreeMap<String, Value> = snap
            .get("props")
            .and_then(Value::as_object)
            .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default();
        for l in store
            .outgoing(&o.id)?
            .into_iter()
            .filter(|l| l.ty == OCCURRENCE_OF)
        {
            elements.push((
                key.to_string(),
                l.to,
                profile::Element {
                    key: key.to_string(),
                    kind,
                    props: props.clone(),
                },
            ));
        }
    }
    elements.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
    elements.dedup_by_key(|e| e.1);
    let key = str_prop(run, "process").map_or_else(|| pid.to_hex(), str::to_string);
    Ok(Definition {
        process: pid,
        key: key.clone(),
        element_ids: elements.iter().map(|e| e.1).collect(),
        graph: ProcessGraph {
            process: key,
            elements: elements.into_iter().map(|e| e.2).collect(),
            flows: Vec::new(),
        },
    })
}

fn load<R: GraphRead + ?Sized>(store: &R, run: NodeId, read: bool) -> Result<RunView> {
    let r = live(store, &run)?
        .filter(|n| n.kind == RUN_KIND)
        .ok_or_else(|| Error::InvalidArgs(format!("node {run} is not a live `process-run`")))?;
    let r = &r;
    let mut targets = store
        .outgoing(&run)?
        .into_iter()
        .filter(|e| e.ty == INSTANCE_OF)
        .map(|e| e.to);
    let pid = match (targets.next(), targets.next()) {
        (Some(p), None) => p,
        _ => {
            return Err(malformed(format!(
                "run {run} needs exactly one `instance-of` edge"
            )));
        }
    };
    let pinned = str_prop(r, DEFINITION_DIGEST_PROP);
    let live_def = match read_definition(store, pid) {
        Err(e) if is_storage_error(&e) => return Err(e),
        other => other,
    };
    let live_digest = live_def.as_ref().map(|d| d.graph.digest()).ok();
    let current = pinned.is_some() && pinned == live_digest.as_deref();
    let def = if current {
        live_def?
    } else if read && status(r) == RUN_COMPLETED {
        historical_definition(store, r, pid)?
    } else {
        let def = live_def?;
        let live_digest = live_digest.unwrap_or_default();
        return Err(changed(format!(
            "run {} was started on another definition of process `{}` (recorded {}, now {live_digest}); a run never adopts a changed definition",
            run.to_hex(),
            def.key,
            pinned.unwrap_or("nothing")
        )));
    };
    let mut occ: Vec<Option<OccurrenceView>> = vec![None; def.element_ids.len()];
    for e in store.incoming(&run)?.into_iter().filter(|e| e.ty == IN_RUN) {
        let Some(o) = live(store, &e.from)?.filter(|n| n.kind == OCCURRENCE_KIND) else {
            continue;
        };
        let o = &o;
        let mut elements = store
            .outgoing(&o.id)?
            .into_iter()
            .filter(|e| e.ty == OCCURRENCE_OF)
            .map(|e| e.to);
        let element = match (elements.next(), elements.next()) {
            (Some(x), None) => x,
            _ => {
                return Err(malformed(format!(
                    "occurrence {} needs exactly one `occurrence-of` edge",
                    o.id
                )));
            }
        };
        let i = def
            .element_ids
            .iter()
            .position(|x| *x == element)
            .ok_or_else(|| {
                malformed(format!(
                    "occurrence {} names an element outside process `{}`",
                    o.id, def.key
                ))
            })?;
        if occ[i].is_some() {
            return Err(malformed(format!(
                "run {run} has two occurrences of element `{}`",
                def.graph.elements[i].key
            )));
        }
        let attempt_edges: Vec<pim_core::Edge> = store
            .incoming(&o.id)?
            .into_iter()
            .filter(|e| e.ty == ATTEMPT_OF)
            .collect();
        let mut attempts: Vec<AttemptView> = live_froms(store, &attempt_edges)?
            .iter()
            .filter(|a| a.kind == ATTEMPT_KIND)
            .map(|a| AttemptView {
                id: a.id,
                n: a.props.get("n").and_then(Value::as_u64).unwrap_or(0),
                status: status(a),
                node: a.clone(),
            })
            .collect();
        attempts.sort_by_key(|a| (a.n, a.id));
        if attempts
            .iter()
            .enumerate()
            .any(|(k, a)| a.n != k as u64 + 1)
        {
            return Err(malformed(format!(
                "occurrence of `{}` in run {run} has attempts not numbered 1..{}",
                def.graph.elements[i].key,
                attempts.len()
            )));
        }
        occ[i] = Some(OccurrenceView {
            id: o.id,
            status: status(o),
            selection: str_prop(o, "selection").map(str::to_string),
            cycles: o.props.get("cycles").and_then(Value::as_u64).unwrap_or(0),
            attempts,
        });
    }
    let occ = occ
        .into_iter()
        .enumerate()
        .map(|(i, o)| {
            o.ok_or_else(|| {
                malformed(format!(
                    "run {run} has no occurrence of element `{}`",
                    def.graph.elements[i].key
                ))
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(RunView {
        run,
        status: status(r),
        def,
        occ,
        definition_sha256: pinned.map(str::to_string),
        definition_current: current,
        run_props: r.props.clone(),
    })
}

/// Refuse when any **running** run in `ns` no longer matches its pinned
/// definition (`process_definition_changed`). `update` calls this after
/// applying a definition revision, and rolls back on refusal.
pub fn check_running_runs<R: GraphRead + ?Sized>(store: &R, ns: &Namespace) -> Result<()> {
    for r in store
        .nodes_in(ns)?
        .iter()
        .filter(|n| !n.tombstoned && n.kind == RUN_KIND && status(n) == RUN_RUNNING)
    {
        let pid = store
            .outgoing(&r.id)?
            .into_iter()
            .find(|e| e.ty == INSTANCE_OF)
            .map(|e| e.to);
        let Some(pid) = pid else { continue };
        let live_digest = read_definition(store, pid).map(|d| (d.key.clone(), d.graph.digest()));
        let (key, digest) = match live_digest {
            Ok(x) => x,
            Err(e) if is_storage_error(&e) => return Err(e),
            Err(_) => (pid.to_hex(), String::new()),
        };
        if str_prop(r, DEFINITION_DIGEST_PROP) != Some(digest.as_str()) {
            return Err(changed(format!(
                "process `{key}` has a running run {}; its elements, flows and routing, rework or executor props cannot change until the run completes",
                r.id.to_hex()
            )));
        }
    }
    Ok(())
}

/// Refuse a generic write that touches run state (C12: runs, occurrences,
/// attempts and their links are written only by the `process` builtin):
/// creating a run-kind node, adding a run-link edge, or any mutation of a
/// run node (update, status, label, comment, ref, edge add/remove,
/// tombstone). Applies only under a spec with the process run vocabulary;
/// `--raw` attaches no spec and is the explicit bypass.
pub fn guard_generic<S: CommandStore>(store: &S, muts: &[Mutation]) -> Result<()> {
    if check_spec(store.appspec()).is_err() {
        return Ok(());
    }
    let refuse = |what: String| {
        Err(Error::appspec(
            RULE_RUN_STATE_PROTECTED,
            format!(
                "{what}: process run state is written only by the `run` verb (`process` builtin); use --raw to bypass deliberately"
            ),
        ))
    };
    for m in muts {
        match &m.op {
            Op::Create { kind, .. } if profile::RUN_KINDS.contains(&kind.as_str()) => {
                return refuse(format!("creating a `{kind}` node"));
            }
            Op::EdgeAdd(e) if profile::RUN_EDGES.contains(&e.ty.as_str()) => {
                return refuse(format!("adding a `{}` edge", e.ty));
            }
            _ => {}
        }
        let target = match m.target {
            Some(t) => store.node(&t)?,
            None => None,
        };
        if let Some(n) = target
            && profile::RUN_KINDS.contains(&n.kind.as_str())
        {
            return refuse(format!("writing to `{}` node {}", n.kind, n.id.to_hex()));
        }
    }
    guard_running_definitions(store, muts)
}

/// The processes a definition node belongs to: itself for a `process`
/// node, its `element-of` targets for an element.
fn processes_of<R: GraphRead + ?Sized>(store: &R, n: &Node) -> Result<Vec<NodeId>> {
    if n.kind == PROCESS_KIND {
        return Ok(vec![n.id]);
    }
    if ElementKind::of(&n.kind).is_none() {
        return Ok(Vec::new());
    }
    Ok(store
        .outgoing(&n.id)?
        .into_iter()
        .filter(|e| e.ty == MEMBERSHIP_EDGE)
        .map(|e| e.to)
        .collect())
}

/// A running run of process `pid`, if any.
fn running_run<R: GraphRead + ?Sized>(store: &R, pid: &NodeId) -> Result<Option<NodeId>> {
    let runs: Vec<pim_core::Edge> = store
        .incoming(pid)?
        .into_iter()
        .filter(|e| e.ty == INSTANCE_OF)
        .collect();
    Ok(live_froms(store, &runs)?
        .into_iter()
        .find(|r| r.kind == RUN_KIND && status(r) == RUN_RUNNING)
        .map(|r| r.id))
}

/// The generic-verb side of the running-run guard (`update` and `doc set`
/// check after applying and roll back; a generic store cannot roll back, so
/// this refuses before the apply): any write that can change the digest of
/// a process with a running run — a prop (other than the stamps and
/// lifecycle `status`), label, edge or tombstone on its process node or one
/// of its elements, or a new `element-of` edge into it — is
/// `process_definition_changed`. Comments, refs and close/reopen pass.
fn guard_running_definitions<S: CommandStore>(store: &S, muts: &[Mutation]) -> Result<()> {
    for m in muts {
        let harmless = match &m.op {
            Op::Comment { .. } | Op::RefAdd(_) | Op::RefRemove { .. } => true,
            Op::Close { .. } | Op::Reopen => true,
            Op::Set { field, .. } => profile::DIGEST_EXCLUDED_PROPS.contains(&field.as_str()),
            _ => false,
        };
        let mut touched: Vec<NodeId> = Vec::new();
        if !harmless
            && let Some(t) = m.target
            && let Some(n) = store.node(&t)?
        {
            touched.extend(processes_of(store, &n)?);
        }
        if let Op::EdgeAdd(e) = &m.op
            && e.ty == MEMBERSHIP_EDGE
        {
            touched.push(e.to);
        }
        for pid in touched {
            if let Some(run) = running_run(store, &pid)? {
                let key = store
                    .node(&pid)?
                    .map_or_else(|| pid.to_hex(), |n| node_key(&n));
                return Err(changed(format!(
                    "process `{key}` has a running run {}; its elements, flows and props cannot change until the run completes",
                    run.to_hex()
                )));
            }
        }
    }
    Ok(())
}

/// Message prefix of a refused write to a mount record label (envelope
/// `invalid_args`, ADR 0015).
pub const RESERVED_LABEL: &str = "reserved_label";

/// The mount record labels (ADR 0015) are written only by `graph mount`:
/// a validated write that adds or removes a `pim-mount:` label, or a
/// `pim-alias:` label whose alias contains `#` (the mounted `NAME#A`
/// form), is `reserved_label`. Raw writes attach no spec and are outside
/// the guarantee.
fn guard_mount_labels<S: CommandStore>(store: &S, muts: &[Mutation]) -> Result<()> {
    if store.appspec().is_none() {
        return Ok(());
    }
    for m in muts {
        let (verb, label) = match &m.op {
            Op::LabelAdd { label } => ("add", label),
            Op::LabelRemove { label } => ("remove", label),
            _ => continue,
        };
        let mounted_alias = label
            .strip_prefix(ALIAS_LABEL_PREFIX)
            .is_some_and(|a| a.contains('#'));
        if label.starts_with(pim_document::profile::MOUNT_LABEL_PREFIX) || mounted_alias {
            return Err(Error::InvalidArgs(format!(
                "{RESERVED_LABEL}: cannot {verb} label `{label}`: mount records (`pim-mount:` labels and `pim-alias:NAME#A` aliases) are written only by `graph mount`; use --raw to bypass deliberately"
            )));
        }
    }
    Ok(())
}

/// [`guard_generic`], the mount-label reservation, then `Store::apply`:
/// the apply of every generic verb and app command.
pub fn guarded_apply<S: CommandStore>(
    store: &mut S,
    ns: &Namespace,
    muts: Vec<Mutation>,
) -> Result<pim_core::ApplyReport> {
    guard_mount_labels(&*store, &muts)?;
    guarded_apply_mount(store, ns, muts)
}

/// [`guarded_apply`] without the mount-label reservation: the apply of
/// `graph mount`, the only writer of mount records.
pub(crate) fn guarded_apply_mount<S: CommandStore>(
    store: &mut S,
    ns: &Namespace,
    muts: Vec<Mutation>,
) -> Result<pim_core::ApplyReport> {
    guard_generic(store, &muts)?;
    // ADR 0019: completion guards (close check, reopen generation bump).
    let muts = crate::closeguard::check_batch(&*store, muts)?;
    store.apply(ns, muts)
}

impl RunView {
    fn flow_status(&self, k: usize) -> FlowStatus {
        let f = &self.def.graph.flows[k];
        let src = &self.occ[f.from];
        match src.status.as_str() {
            SKIPPED => FlowStatus::Inactive,
            FAILED | BLOCKED => FlowStatus::Broken,
            SUCCEEDED => {
                if self.def.graph.elements[f.from].kind == ElementKind::Gateway {
                    let outcome = f.outcome.as_ref().and_then(Value::as_str);
                    if outcome.is_some() && outcome == src.selection.as_deref() {
                        FlowStatus::Active
                    } else {
                        FlowStatus::Inactive
                    }
                } else {
                    FlowStatus::Active
                }
            }
            _ => FlowStatus::Pending,
        }
    }

    /// Momotron `classify` for element `i` (meaningful while it is pending).
    pub fn classify(&self, i: usize) -> Activation {
        // The error end is reached only when the run cannot progress.
        if self.def.graph.is_error_end(i) {
            return Activation::Waiting;
        }
        let st: Vec<FlowStatus> = self
            .def
            .graph
            .preds(i)
            .map(|k| self.flow_status(k))
            .collect();
        if st.is_empty() {
            Activation::Ready
        } else if st.contains(&FlowStatus::Broken) {
            Activation::Blocked
        } else if st.contains(&FlowStatus::Pending) {
            Activation::Waiting
        } else if st.iter().all(|s| *s == FlowStatus::Inactive) {
            Activation::Skip
        } else {
            Activation::Ready
        }
    }

    /// Actionable occurrences (pending and ready), in element order.
    pub fn actionable(&self) -> Vec<usize> {
        if self.status != RUN_RUNNING {
            return Vec::new();
        }
        (0..self.occ.len())
            .filter(|i| self.occ[*i].status == PENDING && self.classify(*i) == Activation::Ready)
            .collect()
    }

    /// Whether every occurrence succeeded or was skipped.
    pub fn all_done(&self) -> bool {
        self.occ
            .iter()
            .all(|o| o.status == SUCCEEDED || o.status == SKIPPED)
    }

    /// Momotron `settle`: in topological order, record `skipped` for
    /// skipped occurrences and `succeeded` for ready start/end events. Then
    /// decide the run (ADR 0017): when every occurrence other than the
    /// error end is done, the reached end and its output contract give the
    /// outcome; when nothing is running or actionable, the run ends at the
    /// error end (`exception`), else `exhausted` (a task used its rework
    /// budget) or `exception`. Updates `self` and returns the mutations.
    fn settle(&mut self, by: &Option<ActorId>) -> Vec<Mutation> {
        let mut out = Vec::new();
        if self.status != RUN_RUNNING {
            return out;
        }
        let order = self.def.graph.topo().unwrap_or_default();
        for i in order {
            if self.occ[i].status != PENDING {
                continue;
            }
            let to = match (self.classify(i), self.def.graph.elements[i].kind) {
                (Activation::Skip, _) => SKIPPED,
                (Activation::Ready, ElementKind::Start | ElementKind::End) => SUCCEEDED,
                _ => continue,
            };
            self.occ[i].status = to.to_string();
            out.push(set(self.occ[i].id, STATUS, json!(to), by));
        }
        let n = self.occ.len();
        let done = |o: &OccurrenceView| o.status == SUCCEEDED || o.status == SKIPPED;
        if (0..n).all(|i| self.def.graph.is_error_end(i) || done(&self.occ[i])) {
            // Every flow-reachable occurrence is done: an end was reached.
            for o in self.occ.iter_mut().filter(|o| o.status == PENDING) {
                o.status = SKIPPED.into();
                out.push(set(o.id, STATUS, json!(SKIPPED), by));
            }
            let end = (0..n).find(|i| {
                self.def.graph.elements[*i].kind == ElementKind::End
                    && self.occ[*i].status == SUCCEEDED
            });
            let (outcome, reason, outputs) = match end {
                None => (
                    OUTCOME_EXCEPTION,
                    "no end event was reached".to_string(),
                    None,
                ),
                Some(e)
                    if self.def.graph.elements[e].end_result() == Some(profile::END_EXCEPTION) =>
                {
                    (
                        OUTCOME_EXCEPTION,
                        format!("reached exception end `{}`", self.def.graph.elements[e].key),
                        None,
                    )
                }
                Some(e) => match self.contract_outputs(e) {
                    Ok(o) => (
                        OUTCOME_SUCCEEDED,
                        format!("reached success end `{}`", self.def.graph.elements[e].key),
                        Some(o),
                    ),
                    Err(errs) => (
                        OUTCOME_EXCEPTION,
                        format!(
                            "{OUTPUT_CONTRACT_VIOLATION}: end `{}`: {}",
                            self.def.graph.elements[e].key,
                            errs.join("; ")
                        ),
                        None,
                    ),
                },
            };
            out.extend(self.terminate(outcome, &reason, end, outputs, by));
            return out;
        }
        let stuck = (0..n).all(|i| {
            let o = &self.occ[i];
            o.status != RUNNING && (o.status != PENDING || self.classify(i) != Activation::Ready)
        });
        if !stuck {
            return out;
        }
        let exhausted: Vec<String> = (0..n)
            .filter(|i| {
                self.occ[*i].status == BLOCKED
                    && self.occ[*i].attempts.last().is_some_and(|a| {
                        a.node.props.get("exhausted").and_then(Value::as_bool) == Some(true)
                    })
            })
            .map(|i| format!("`{}`", self.def.graph.elements[i].key))
            .collect();
        let failed: Vec<String> = (0..n)
            .filter(|i| matches!(self.occ[*i].status.as_str(), FAILED | BLOCKED))
            .map(|i| format!("`{}`", self.def.graph.elements[i].key))
            .collect();
        let cause = if exhausted.is_empty() {
            format!("cannot progress: failed {}", list(&failed))
        } else {
            format!("rework budget exhausted at {}", list(&exhausted))
        };
        let error_end = self.def.graph.error_end();
        if let Some(e) = error_end {
            self.occ[e].status = SUCCEEDED.into();
            out.push(set(self.occ[e].id, STATUS, json!(SUCCEEDED), by));
        }
        for o in self.occ.iter_mut().filter(|o| o.status == PENDING) {
            o.status = SKIPPED.into();
            out.push(set(o.id, STATUS, json!(SKIPPED), by));
        }
        let outcome = match (error_end, exhausted.is_empty()) {
            (Some(_), _) | (None, true) => OUTCOME_EXCEPTION,
            (None, false) => OUTCOME_EXHAUSTED,
        };
        let reason = match error_end {
            Some(e) => format!(
                "{cause}; reached error end `{}`",
                self.def.graph.elements[e].key
            ),
            None => cause,
        };
        out.extend(self.terminate(outcome, &reason, error_end, None, by));
        out
    }

    /// Complete the run with `outcome`: status `completed` plus the
    /// outcome record on the run node.
    fn terminate(
        &mut self,
        outcome: &str,
        reason: &str,
        end: Option<usize>,
        outputs: Option<Value>,
        by: &Option<ActorId>,
    ) -> Vec<Mutation> {
        let end = end.map(|e| self.def.graph.elements[e].key.clone());
        self.status = RUN_COMPLETED.into();
        self.run_props.insert(OUTCOME_PROP.into(), json!(outcome));
        self.run_props
            .insert(OUTCOME_REASON_PROP.into(), json!(reason));
        self.run_props.insert(END_PROP.into(), json!(end));
        let mut muts = vec![
            set(self.run, OUTCOME_PROP, json!(outcome), by),
            set(self.run, OUTCOME_REASON_PROP, json!(reason), by),
            set(self.run, END_PROP, json!(end), by),
        ];
        if let Some(o) = outputs {
            self.run_props.insert(RUN_OUTPUTS_PROP.into(), o.clone());
            muts.push(set(self.run, RUN_OUTPUTS_PROP, o, by));
        }
        muts.push(set(self.run, STATUS, json!(RUN_COMPLETED), by));
        muts
    }

    /// Succeeded task occurrences in flow order with their latest
    /// successful attempt.
    fn producers(&self) -> Vec<(usize, &AttemptView)> {
        self.def
            .graph
            .topo()
            .unwrap_or_else(|| (0..self.occ.len()).collect())
            .into_iter()
            .filter(|i| {
                self.def.graph.elements[*i].kind == ElementKind::Task
                    && self.occ[*i].status == SUCCEEDED
            })
            .filter_map(|i| {
                self.occ[i]
                    .attempts
                    .iter()
                    .rev()
                    .find(|a| a.status == SUCCEEDED)
                    .map(|a| (i, a))
            })
            .collect()
    }

    /// The output references of success end `e` (`{name: {value, element,
    /// occurrence, attempt, n}}`), or every contract violation.
    fn contract_outputs(&self, e: usize) -> std::result::Result<Value, Vec<String>> {
        let contract =
            profile::output_contract(&self.def.graph.elements[e]).map_err(|m| vec![m])?;
        let producers = self.producers();
        let mut refs = serde_json::Map::new();
        let mut errs = Vec::new();
        for spec in contract {
            let found = producers
                .iter()
                .rev()
                .filter(|(i, _)| {
                    spec.from
                        .as_deref()
                        .is_none_or(|f| self.def.graph.elements[*i].local_name() == f)
                })
                .find_map(|(i, a)| {
                    a.node
                        .props
                        .get("outputs")
                        .and_then(|o| o.get(&spec.name))
                        .filter(|v| !v.is_null())
                        .map(|v| (*i, *a, v.clone()))
                });
            match found {
                None if spec.required => {
                    errs.push(format!("missing required output `{}`", spec.name))
                }
                None => {}
                Some((_, _, v)) if !spec.ty.accepts(&v) => errs.push(format!(
                    "output `{}` must be {}, got {v}",
                    spec.name,
                    spec.ty.as_str()
                )),
                Some((i, a, v)) => {
                    refs.insert(
                        spec.name.clone(),
                        json!({
                            "value": v,
                            "element": self.def.graph.elements[i].key,
                            "occurrence": self.occ[i].id.to_hex(),
                            "attempt": a.id.to_hex(),
                            "n": a.n,
                        }),
                    );
                }
            }
        }
        if errs.is_empty() {
            Ok(Value::Object(refs))
        } else {
            Err(errs)
        }
    }

    /// The run outcome (ADR 0017): the recorded terminal outcome; for a
    /// completed run without one (written before outcomes were recorded,
    /// when a process had exactly one end) `succeeded`; for a running run
    /// `created`, `retrying` or `running`.
    pub fn outcome(&self) -> &str {
        if let Some(o) = self.run_props.get(OUTCOME_PROP).and_then(Value::as_str) {
            return o;
        }
        if self.status == RUN_COMPLETED {
            return OUTCOME_SUCCEEDED;
        }
        if self.occ.iter().all(|o| o.attempts.is_empty()) {
            return OUTCOME_CREATED;
        }
        let retrying = self
            .occ
            .iter()
            .any(|o| o.status == PENDING && o.attempts.last().is_some_and(|a| a.status == FAILED));
        if retrying {
            OUTCOME_RETRYING
        } else {
            OUTCOME_RUNNING
        }
    }

    /// The outcome record (`run show` `outcome`).
    pub fn outcome_json(&self) -> Value {
        let outcome = self.outcome();
        // A null prop is an unset one.
        let recorded = self
            .run_props
            .get(OUTCOME_PROP)
            .and_then(Value::as_str)
            .is_some();
        let mut v = json!({
            "outcome": outcome,
            "terminal": TERMINAL_OUTCOMES.contains(&outcome),
            "success": outcome == OUTCOME_SUCCEEDED,
            "recorded": recorded,
        });
        for k in [
            OUTCOME_REASON_PROP,
            END_PROP,
            RUN_OUTPUTS_PROP,
            CANCELLED_BY_PROP,
        ] {
            if let Some(x) = self.run_props.get(k).filter(|x| recorded && !x.is_null()) {
                v[k.strip_prefix("outcome_").unwrap_or(k)] = x.clone();
            }
        }
        v
    }

    fn element_json(&self, i: usize) -> Value {
        let e = &self.def.graph.elements[i];
        let mut v = json!({
            "occurrence": self.occ[i].id.to_hex(),
            "element": e.key,
            "element_id": self.def.element_ids[i].to_hex(),
            "kind": e.kind.as_str(),
        });
        for k in [
            "title", "executor", "outputs", "checks", "params", "process",
        ] {
            if let Some(x) = e.props.get(k) {
                v[k] = x.clone();
            }
        }
        v["attempts"] = json!(self.occ[i].attempts.len());
        v
    }

    /// The actionable set as JSON.
    pub fn actionable_json(&self) -> Vec<Value> {
        self.actionable()
            .into_iter()
            .map(|i| self.element_json(i))
            .collect()
    }

    /// The whole run as JSON (`run show`).
    pub fn to_json(&self) -> Value {
        let occurrences: Vec<Value> = (0..self.occ.len())
            .map(|i| {
                let o = &self.occ[i];
                let e = &self.def.graph.elements[i];
                let attempts: Vec<Value> = o
                    .attempts
                    .iter()
                    .map(|a| {
                        let mut v = json!({"attempt": a.id.to_hex(), "n": a.n, "status": a.status});
                        for k in ["actor", "outputs", "result", "reason", "route", "exhausted"] {
                            if let Some(x) = a.node.props.get(k) {
                                v[k] = x.clone();
                            }
                        }
                        v
                    })
                    .collect();
                let mut v = json!({
                    "occurrence": o.id.to_hex(),
                    "element": e.key,
                    "kind": e.kind.as_str(),
                    "status": o.status,
                    "attempts": attempts,
                });
                if o.status == PENDING {
                    v["activation"] = json!(self.classify(i).as_str());
                }
                if let Some(s) = &o.selection {
                    v["selection"] = json!(s);
                }
                if e.kind == ElementKind::Task {
                    v["cycles"] = json!(o.cycles);
                    v["max_cycles"] = json!(max_cycles(&self.def.graph.elements[i]).ok());
                }
                v
            })
            .collect();
        json!({
            "run": self.run.to_hex(),
            "process": self.def.process.to_hex(),
            "process_key": self.def.key,
            "definition_sha256": self.definition_sha256,
            "definition_current": self.definition_current,
            "status": self.status,
            "completed": self.status == RUN_COMPLETED,
            "outcome": self.outcome_json(),
            "occurrences": occurrences,
            "actionable": self.actionable_json(),
        })
    }

    fn actionable_keys(&self) -> Vec<String> {
        self.actionable()
            .into_iter()
            .map(|i| self.def.graph.elements[i].key.clone())
            .collect()
    }
}

fn max_cycles(e: &profile::Element) -> Result<u64> {
    match e.props.get("rework").and_then(|r| r.get("max_cycles")) {
        None | Some(Value::Null) => Ok(DEFAULT_MAX_CYCLES),
        Some(v) => v.as_u64().ok_or_else(|| {
            Error::InvalidArgs(format!(
                "`{}`: rework.max_cycles must be a non-negative integer, got {v}",
                e.key
            ))
        }),
    }
}

fn set(id: NodeId, field: &str, value: Value, by: &Option<ActorId>) -> Mutation {
    let mut m = Mutation::on(
        id,
        Op::Set {
            field: field.into(),
            value,
        },
    );
    m.by = by.clone();
    m
}

fn with_by(mut m: Mutation, by: &Option<ActorId>) -> Mutation {
    m.by = by.clone();
    m
}

fn conflict(msg: impl Into<String>) -> Error {
    Error::Conflict(msg.into())
}

/// What one operation returned: the JSON payload and a human line.
pub type Outcome = (Value, String);

fn apply<S: CommandStore>(store: &mut S, ns: &Namespace, muts: Vec<Mutation>) -> Result<()> {
    store.apply(ns, muts)?;
    Ok(())
}

/// `start`: create a run of process `target` with one pending occurrence
/// per element, then settle (the start event succeeds).
pub fn start<S: CommandStore>(
    store: &mut S,
    u: &UserInfo,
    target: &str,
    by: Option<&str>,
) -> Result<Outcome> {
    start_with(store, u, target, by, pim_core::Props::new())
}

/// [`start`] with `extra` props on the new run node, written in the same
/// apply as the run, its occurrences and links (the invocation binding of
/// [`crate::invoke`]). `extra` must not name `process` or
/// [`DEFINITION_DIGEST_PROP`].
pub fn start_with<S: CommandStore>(
    store: &mut S,
    u: &UserInfo,
    target: &str,
    by: Option<&str>,
    extra: pim_core::Props,
) -> Result<Outcome> {
    if let Some(k) = extra
        .keys()
        .find(|k| matches!(k.as_str(), "process" | DEFINITION_DIGEST_PROP))
    {
        return Err(Error::Internal(format!(
            "run prop {k:?} is set by start itself"
        )));
    }
    let ns = u.resolved.ns.clone();
    let by = Some(ActorId::new(u.actor_for(by)));
    let pid = find_process(store, &ns, target)?;
    let def = definition(store, pid)?;
    let stamp = |mut props: pim_core::Props| {
        if !u.raw {
            config::stamp_props(&mut props, &u.resolved);
        }
        props
    };
    let mut creates = vec![with_by(
        Mutation::create(
            RUN_KIND,
            stamp(
                [
                    ("process".to_string(), json!(def.key)),
                    (
                        DEFINITION_DIGEST_PROP.to_string(),
                        json!(def.graph.digest()),
                    ),
                ]
                .into_iter()
                .chain(extra)
                .collect(),
            ),
        ),
        &by,
    )];
    for e in &def.graph.elements {
        creates.push(with_by(
            Mutation::create(
                OCCURRENCE_KIND,
                stamp(
                    [
                        ("element".to_string(), json!(e.key)),
                        (SNAPSHOT_PROP.to_string(), snapshot(e)),
                    ]
                    .into(),
                ),
            ),
            &by,
        ));
    }
    let ids = store.predict_create_ids(&ns, &creates)?;
    let run = ids[0];
    let mut muts = creates;
    muts.push(with_by(
        Mutation::edge_add(run, pid, INSTANCE_OF, Default::default()),
        &by,
    ));
    for (i, el) in def.element_ids.iter().enumerate() {
        let occ = ids[i + 1];
        muts.push(with_by(
            Mutation::edge_add(occ, *el, OCCURRENCE_OF, Default::default()),
            &by,
        ));
        muts.push(with_by(
            Mutation::edge_add(occ, run, IN_RUN, Default::default()),
            &by,
        ));
    }
    let mut view = RunView {
        run,
        status: RUN_RUNNING.into(),
        occ: ids[1..]
            .iter()
            .map(|id| OccurrenceView {
                id: *id,
                status: PENDING.into(),
                selection: None,
                cycles: 0,
                attempts: Vec::new(),
            })
            .collect(),
        definition_sha256: Some(def.graph.digest()),
        definition_current: true,
        run_props: Default::default(),
        def,
    };
    muts.extend(view.settle(&by));
    let report = store.apply(&ns, muts)?;
    if report.created != ids {
        return Err(Error::Internal("created ids differ from prediction".into()));
    }
    let view = load_run(store, run)?;
    let keys = view.actionable_keys();
    let human = format!(
        "started run {} of {} ({} occurrences); actionable: {}",
        run.to_hex(),
        view.def.key,
        view.occ.len(),
        list(&keys)
    );
    let mut v = view.to_json();
    v["occurrence_count"] = json!(view.occ.len());
    Ok((v, human))
}

fn list(keys: &[String]) -> String {
    if keys.is_empty() {
        "none".into()
    } else {
        keys.join(", ")
    }
}

/// `ready`: the run's actionable occurrences (process activation — never
/// AppSpec dependency readiness).
pub fn ready<R: GraphRead + ?Sized>(store: &R, u: &UserInfo, target: &str) -> Result<Outcome> {
    let run = find_run(store, &u.resolved.ns, target)?;
    let view = load_run_read(store, run)?;
    let keys = view.actionable_keys();
    Ok((
        json!({
            "run": run.to_hex(),
            "status": view.status,
            "completed": view.status == RUN_COMPLETED,
            "definition_sha256": view.definition_sha256,
            "definition_current": view.definition_current,
            "actionable": view.actionable_json(),
        }),
        format!(
            "run {} ({}): actionable: {}",
            run.to_hex(),
            view.status,
            list(&keys)
        ),
    ))
}

/// `show`: the run's state, occurrences, attempts and selections.
pub fn show<R: GraphRead + ?Sized>(store: &R, u: &UserInfo, target: &str) -> Result<Outcome> {
    let run = find_run(store, &u.resolved.ns, target)?;
    let view = load_run_read(store, run)?;
    let mut human = format!(
        "run {} of {} ({}{})",
        run.to_hex(),
        view.def.key,
        view.status,
        if view.definition_current {
            ""
        } else {
            "; definition changed since"
        }
    );
    for (i, o) in view.occ.iter().enumerate() {
        let e = &view.def.graph.elements[i];
        human.push_str(&format!(
            "\n  {} [{}] {}{}{}",
            e.key,
            e.kind.as_str(),
            o.status,
            o.selection
                .as_ref()
                .map_or(String::new(), |s| format!(" -> {s}")),
            if o.attempts.is_empty() {
                String::new()
            } else {
                format!(" ({} attempt(s))", o.attempts.len())
            }
        ));
    }
    Ok((view.to_json(), human))
}

/// A settlement refusal when the run has ended or the occurrence is idle.
fn not_running(message: String) -> Error {
    conflict(message).with_contract_code(NOT_RUNNING)
}

fn running_attempt<'a>(
    view: &'a RunView,
    i: usize,
    expected: Option<&str>,
    idle_error: impl Fn(String) -> Error,
) -> Result<&'a AttemptView> {
    let key = &view.def.graph.elements[i].key;
    if view.status != RUN_RUNNING {
        return Err(idle_error(format!(
            "run {} is {}",
            view.run.to_hex(),
            view.status
        )));
    }
    let o = &view.occ[i];
    if o.status != RUNNING {
        return Err(idle_error(format!(
            "occurrence of `{key}` is {}, not running (claim it first)",
            o.status
        )));
    }
    let a = o
        .attempts
        .last()
        .filter(|a| a.status == RUNNING)
        .ok_or_else(|| {
            Error::Internal(format!(
                "running occurrence of `{key}` has no running attempt"
            ))
        })?;
    if let Some(want) = expected {
        let want = want.trim().to_ascii_lowercase();
        if want.is_empty() || !a.id.to_hex().starts_with(&want) {
            return Err(conflict(format!(
                "the running attempt of `{key}` is {} (n={}), not {want}",
                a.id.to_hex(),
                a.n
            )));
        }
    }
    Ok(a)
}

/// `claim`: open a new attempt on an actionable occurrence.
pub fn claim<S: CommandStore>(
    store: &mut S,
    u: &UserInfo,
    target: &str,
    by: Option<&str>,
) -> Result<Outcome> {
    let ns = u.resolved.ns.clone();
    let actor = u.actor_for(by);
    let by = Some(ActorId::new(actor.clone()));
    let (view, i) = find_occurrence(store, &ns, target)?;
    let key = view.def.graph.elements[i].key.clone();
    if view.status != RUN_RUNNING {
        return Err(conflict(format!(
            "run {} is {}",
            view.run.to_hex(),
            view.status
        )));
    }
    let o = &view.occ[i];
    if o.status != PENDING {
        return Err(conflict(format!(
            "occurrence of `{key}` is {}, not claimable",
            o.status
        )));
    }
    match view.classify(i) {
        Activation::Ready => {}
        a => {
            return Err(conflict(format!(
                "occurrence of `{key}` is not actionable ({})",
                a.as_str()
            )));
        }
    }
    // ADR 0018: an independent review round refuses its reviser.
    let round = view
        .run_props
        .get("invocation")
        .and_then(|b| b.get("round"));
    if let Some(r) = round
        && r.get("independent").and_then(Value::as_bool) == Some(true)
        && r.get("revised_by").and_then(Value::as_str) == Some(actor.as_str())
    {
        return Err(Error::Conflict(format!(
            "{REVIEWER_NOT_INDEPENDENT}: `{actor}` revised the subject of round {} and cannot review it",
            r.get("iteration").and_then(Value::as_u64).unwrap_or(0)
        )));
    }
    let n = o.attempts.len() as u64 + 1;
    let mut props: pim_core::Props = [
        ("n".to_string(), json!(n)),
        ("actor".to_string(), json!(actor)),
    ]
    .into();
    if !u.raw {
        config::stamp_props(&mut props, &u.resolved);
    }
    let create = with_by(Mutation::create(ATTEMPT_KIND, props), &by);
    let aid = store.predict_create_ids(&ns, std::slice::from_ref(&create))?[0];
    let muts = vec![
        create,
        with_by(
            Mutation::edge_add(aid, o.id, ATTEMPT_OF, Default::default()),
            &by,
        ),
        set(o.id, STATUS, json!(RUNNING), &by),
    ];
    let report = store.apply(&ns, muts)?;
    if report.created.first() != Some(&aid) {
        return Err(Error::Internal("created id differs from prediction".into()));
    }
    Ok((
        json!({
            "run": view.run.to_hex(),
            "occurrence": o.id.to_hex(),
            "element": key,
            "kind": view.def.graph.elements[i].kind.as_str(),
            "attempt": aid.to_hex(),
            "n": n,
            "status": RUNNING,
        }),
        format!("claimed `{key}` attempt {n} ({})", aid.to_hex()),
    ))
}

/// The gateway route: `outputs.route` of the predecessors' latest
/// successful attempts (the last flow's wins, as Momotron).
fn proposed_route(view: &RunView, i: usize) -> (Option<String>, Vec<String>) {
    let mut candidates = Vec::new();
    for k in view.def.graph.preds(i) {
        let src = &view.occ[view.def.graph.flows[k].from];
        if let Some(r) = src
            .attempts
            .iter()
            .rev()
            .find(|a| a.status == SUCCEEDED)
            .and_then(|a| a.node.props.get("outputs"))
            .and_then(|o| o.get("route"))
            .and_then(Value::as_str)
        {
            candidates.push(r.to_string());
        }
    }
    (candidates.last().cloned(), candidates)
}

fn finish<S: CommandStore>(
    store: &mut S,
    ns: &Namespace,
    mut view: RunView,
    mut muts: Vec<Mutation>,
    by: &Option<ActorId>,
) -> Result<RunView> {
    muts.extend(view.settle(by));
    apply(store, ns, muts)?;
    load_run(store, view.run)
}

/// `complete`: accept the running attempt. A task records `outputs` and
/// `result`; a gateway selects its route (predecessor `outputs.route`, else
/// `:default`, else the occurrence fails).
#[allow(clippy::too_many_arguments)]
pub fn complete<S: CommandStore>(
    store: &mut S,
    u: &UserInfo,
    target: &str,
    attempt: Option<&str>,
    outputs: Option<Value>,
    result: Option<Value>,
    by: Option<&str>,
) -> Result<Outcome> {
    complete_identified(store, u, target, attempt, outputs, result, None, by)
}

/// [`complete`] with an optional claimed result digest (`--result-sha256`,
/// ADR 0020).
#[allow(clippy::too_many_arguments)]
pub fn complete_identified<S: CommandStore>(
    store: &mut S,
    u: &UserInfo,
    target: &str,
    attempt: Option<&str>,
    outputs: Option<Value>,
    result: Option<Value>,
    claimed: Option<&str>,
    by: Option<&str>,
) -> Result<Outcome> {
    let ns = u.resolved.ns.clone();
    let by = Some(ActorId::new(u.actor_for(by)));
    if let Some(o) = &outputs
        && !o.is_object()
    {
        return Err(Error::InvalidArgs(format!(
            "--outputs must be a JSON object, got {o}"
        )));
    }
    let (mut view, i) = find_occurrence(store, &ns, target)?;
    let digest = result_digest("complete", &outputs, &result, None);
    if let Some(a) = identify(&view, i, attempt, &digest, claimed)? {
        return Ok(replayed(&view, i, &a, "complete", &digest));
    }
    let a = running_attempt(&view, i, attempt, not_running)?.clone();
    let el = view.def.graph.elements[i].clone();
    let occ = view.occ[i].id;
    let mut muts = vec![set(a.id, RESULT_DIGEST_PROP, json!(digest), &by)];
    let mut effect = String::from("succeeded");
    if el.kind == ElementKind::Gateway {
        if outputs.is_some() || result.is_some() {
            return Err(Error::InvalidArgs(format!(
                "`{}` is an exclusive-gateway: its route comes from its predecessors' `outputs.route` (else `:default`); it takes no outputs or result",
                el.key
            )));
        }
        let outcomes = el.outcomes().unwrap_or_default();
        let (route, candidates) = proposed_route(&view, i);
        let default = el.default_outcome().map(str::to_string);
        let selection = match &route {
            Some(r) if outcomes.contains(&r.as_str()) => Some(r.clone()),
            _ => default.clone(),
        };
        // As Momotron's `gateway_route`: the gateway's own result carries
        // the proposed route (and every candidate), so a downstream
        // gateway reads it like any predecessor's `outputs.route`.
        muts.push(set(
            a.id,
            "outputs",
            json!({"route": route, "candidates": candidates}),
            &by,
        ));
        match selection {
            Some(s) => {
                muts.push(set(a.id, STATUS, json!(SUCCEEDED), &by));
                muts.push(set(occ, "selection", json!(s), &by));
                muts.push(set(occ, STATUS, json!(SUCCEEDED), &by));
                view.occ[i].selection = Some(s.clone());
                view.occ[i].status = SUCCEEDED.into();
                effect = match &route {
                    Some(r) if *r == s => format!("selected {s}"),
                    Some(r) => format!("selected {s} (default; undeclared route {r})"),
                    None => format!("selected {s} (default; no route proposed)"),
                };
            }
            None => {
                let reason = match &route {
                    Some(r) => format!("undeclared route {r:?} and no default outcome"),
                    None => "no route proposed and no default outcome".to_string(),
                };
                muts.push(set(a.id, STATUS, json!(FAILED), &by));
                muts.push(set(a.id, "reason", json!(reason), &by));
                muts.push(set(occ, STATUS, json!(FAILED), &by));
                view.occ[i].status = FAILED.into();
                effect = format!("failed: {reason}");
            }
        }
    } else {
        if let Some(o) = &outputs {
            check_outputs(&view, &el, o)?;
        }
        muts.push(set(a.id, STATUS, json!(SUCCEEDED), &by));
        // `settle` reads the view (the output contract at an end): mirror
        // the attempt's new state.
        if let Some(last) = view.occ[i].attempts.last_mut() {
            last.status = SUCCEEDED.into();
            if let Some(o) = &outputs {
                last.node.props.insert("outputs".into(), o.clone());
            }
        }
        if let Some(o) = outputs {
            muts.push(set(a.id, "outputs", o, &by));
        }
        if let Some(r) = result {
            muts.push(set(a.id, "result", r, &by));
        }
        muts.push(set(occ, STATUS, json!(SUCCEEDED), &by));
        view.occ[i].status = SUCCEEDED.into();
    }
    let view = finish(store, &ns, view, muts, &by)?;
    let keys = view.actionable_keys();
    let o = &view.occ[i];
    let recorded = view.occ[i]
        .attempts
        .iter()
        .find(|x| x.id == a.id)
        .cloned()
        .unwrap_or(a.clone());
    let acknowledgement = ack(&view, i, &recorded, "complete", &digest);
    let mut v = json!({
        "run": view.run.to_hex(),
        "occurrence": o.id.to_hex(),
        "element": el.key,
        "attempt": a.id.to_hex(),
        "n": a.n,
        "status": o.status,
        "run_status": view.status,
        "completed": view.status == RUN_COMPLETED,
        "outcome": view.outcome_json(),
        "actionable": view.actionable_json(),
        "ack": acknowledgement,
        "replayed": false,
    });
    if let Some(s) = &o.selection {
        v["selection"] = json!(s);
    }
    Ok((
        v,
        format!(
            "`{}` attempt {}: {effect}; run {}; actionable: {}",
            el.key,
            a.n,
            view.status,
            list(&keys)
        ),
    ))
}

/// `fail`: record a failed attempt. A task is retried (a new attempt may
/// be claimed) while `cycles` < `rework.max_cycles`, else blocked; a
/// gateway occurrence fails.
pub fn fail<S: CommandStore>(
    store: &mut S,
    u: &UserInfo,
    target: &str,
    attempt: Option<&str>,
    reason: Option<&str>,
    by: Option<&str>,
) -> Result<Outcome> {
    fail_identified(store, u, target, attempt, reason, None, by)
}

/// [`fail`] with an optional claimed result digest (`--result-sha256`,
/// ADR 0020).
pub fn fail_identified<S: CommandStore>(
    store: &mut S,
    u: &UserInfo,
    target: &str,
    attempt: Option<&str>,
    reason: Option<&str>,
    claimed: Option<&str>,
    by: Option<&str>,
) -> Result<Outcome> {
    let ns = u.resolved.ns.clone();
    let by = Some(ActorId::new(u.actor_for(by)));
    let (mut view, i) = find_occurrence(store, &ns, target)?;
    let digest = result_digest("fail", &None, &None, reason);
    if let Some(a) = identify(&view, i, attempt, &digest, claimed)? {
        return Ok(replayed(&view, i, &a, "fail", &digest));
    }
    let a = running_attempt(&view, i, attempt, not_running)?.clone();
    let el = view.def.graph.elements[i].clone();
    let o = view.occ[i].clone();
    let mut muts = vec![
        set(a.id, STATUS, json!(FAILED), &by),
        set(a.id, RESULT_DIGEST_PROP, json!(digest), &by),
    ];
    if let Some(last) = view.occ[i].attempts.last_mut() {
        last.status = FAILED.into();
    }
    if let Some(r) = reason {
        muts.push(set(a.id, "reason", json!(r), &by));
    }
    let (to, effect, max) = if el.kind == ElementKind::Task {
        let max = max_cycles(&el)?;
        if o.cycles < max {
            let cycles = o.cycles + 1;
            muts.push(set(o.id, "cycles", json!(cycles), &by));
            view.occ[i].cycles = cycles;
            (PENDING, format!("retry {cycles}/{max}"), Some(max))
        } else {
            muts.push(set(a.id, "exhausted", json!(true), &by));
            // `settle` reads the view: mirror the attempt's new state.
            if let Some(last) = view.occ[i].attempts.last_mut() {
                last.status = FAILED.into();
                last.node.props.insert("exhausted".into(), json!(true));
            }
            (
                BLOCKED,
                format!("rework budget exhausted ({max}): blocked"),
                Some(max),
            )
        }
    } else {
        (FAILED, "failed".to_string(), None)
    };
    muts.push(set(o.id, STATUS, json!(to), &by));
    view.occ[i].status = to.to_string();
    let view = finish(store, &ns, view, muts, &by)?;
    let keys = view.actionable_keys();
    let oc = &view.occ[i];
    Ok((
        json!({
            "run": view.run.to_hex(),
            "occurrence": oc.id.to_hex(),
            "element": el.key,
            "attempt": a.id.to_hex(),
            "n": a.n,
            "status": oc.status,
            "cycles": oc.cycles,
            "max_cycles": max,
            "run_status": view.status,
            "completed": view.status == RUN_COMPLETED,
            "outcome": view.outcome_json(),
            "actionable": view.actionable_json(),
            "ack": {
                "run": view.run.to_hex(),
                "occurrence": oc.id.to_hex(),
                "element": el.key,
                "attempt": a.id.to_hex(),
                "n": a.n,
                "kind": "fail",
                "result_sha256": digest,
            },
            "replayed": false,
        }),
        format!(
            "`{}` attempt {} failed: {effect}; actionable: {}",
            el.key,
            a.n,
            list(&keys)
        ),
    ))
}

/// Refuse task outputs that a success end's contract types differently
/// (`output_contract_violation`, nothing written): an output named by a
/// contract whose `:from` is absent or this task must have its type.
fn check_outputs(view: &RunView, el: &profile::Element, outputs: &Value) -> Result<()> {
    let mut errs = Vec::new();
    for e in view
        .def
        .graph
        .elements
        .iter()
        .filter(|e| e.end_result() == Some(profile::END_SUCCESS))
    {
        let Ok(contract) = profile::output_contract(e) else {
            continue;
        };
        for spec in contract {
            if spec.from.as_deref().is_some_and(|f| f != el.local_name()) {
                continue;
            }
            if let Some(v) = outputs.get(&spec.name).filter(|v| !v.is_null())
                && !spec.ty.accepts(v)
            {
                errs.push(format!(
                    "output `{}` must be {} (end `{}`), got {v}",
                    spec.name,
                    spec.ty.as_str(),
                    e.key
                ));
            }
        }
    }
    if errs.is_empty() {
        Ok(())
    } else {
        Err(Error::InvalidArgs(format!(
            "{OUTPUT_CONTRACT_VIOLATION}: `{}`: {}",
            el.key,
            errs.join("; ")
        ))
        .with_contract_code(OUTPUT_CONTRACT_VIOLATION))
    }
}

/// `cancel`: end a running run with outcome `cancelled`. Running attempts
/// fail with the reason, running occurrences fail, pending ones are
/// skipped, and the run records `cancelled_by` and `outcome_reason`.
pub fn cancel<S: CommandStore>(
    store: &mut S,
    u: &UserInfo,
    target: &str,
    reason: Option<&str>,
    by: Option<&str>,
) -> Result<Outcome> {
    let ns = u.resolved.ns.clone();
    let actor = u.actor_for(by);
    let by = Some(ActorId::new(actor.clone()));
    let run = find_run(store, &ns, target)?;
    let mut view = load_run(store, run)?;
    if view.status != RUN_RUNNING {
        return Err(conflict(format!(
            "run {} is {} ({}); only a running run can be cancelled",
            run.to_hex(),
            view.status,
            view.outcome()
        )));
    }
    let reason = reason.unwrap_or("cancelled").to_string();
    let mut muts = Vec::new();
    for i in 0..view.occ.len() {
        let o = view.occ[i].clone();
        match o.status.as_str() {
            RUNNING => {
                if let Some(a) = o.attempts.last().filter(|a| a.status == RUNNING) {
                    muts.push(set(a.id, STATUS, json!(FAILED), &by));
                    muts.push(set(
                        a.id,
                        "reason",
                        json!(format!("cancelled: {reason}")),
                        &by,
                    ));
                }
                muts.push(set(o.id, STATUS, json!(FAILED), &by));
                view.occ[i].status = FAILED.into();
            }
            PENDING => {
                muts.push(set(o.id, STATUS, json!(SKIPPED), &by));
                view.occ[i].status = SKIPPED.into();
            }
            _ => {}
        }
    }
    muts.extend(view.terminate(OUTCOME_CANCELLED, &reason, None, None, &by));
    muts.push(set(run, CANCELLED_BY_PROP, json!(actor), &by));
    apply(store, &ns, muts)?;
    let view = load_run(store, run)?;
    let v = view.to_json();
    Ok((v, format!("cancelled run {} ({reason})", run.to_hex())))
}

/// End occurrence `target`'s running attempt as exhausted, whatever its
/// rework budget: the attempt fails with `reason` and `exhausted`, the
/// occurrence is `blocked` and the run settles (ADR 0017: its error end,
/// else `exhausted`). Used when a repeat series exhausts its rounds
/// (ADR 0018).
pub fn exhaust<S: CommandStore>(
    store: &mut S,
    u: &UserInfo,
    target: &str,
    reason: &str,
    by: Option<&str>,
) -> Result<RunView> {
    let ns = u.resolved.ns.clone();
    let by = Some(ActorId::new(u.actor_for(by)));
    let (mut view, i) = find_occurrence(store, &ns, target)?;
    let a = running_attempt(&view, i, None, conflict)?.clone();
    let o = view.occ[i].id;
    let muts = vec![
        set(a.id, STATUS, json!(FAILED), &by),
        set(a.id, "reason", json!(reason), &by),
        set(a.id, "exhausted", json!(true), &by),
        set(o, STATUS, json!(BLOCKED), &by),
    ];
    if let Some(last) = view.occ[i].attempts.last_mut() {
        last.status = FAILED.into();
        last.node.props.insert("exhausted".into(), json!(true));
    }
    view.occ[i].status = BLOCKED.into();
    finish(store, &ns, view, muts, &by)
}

/// Parse an optional JSON argument.
pub fn json_arg(name: &str, raw: Option<&String>) -> Result<Option<Value>> {
    raw.map(|s| {
        serde_json::from_str(s)
            .map_err(|e| Error::InvalidArgs(format!("--{name} must be JSON: {e}")))
    })
    .transpose()
}
