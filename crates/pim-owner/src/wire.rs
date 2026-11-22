//! Owner protocol: length-prefixed JSON frames and message types.
//!
//! Frame = 4-byte big-endian length + UTF-8 JSON. A frame longer than the
//! negotiated bound is refused (`message_too_large`) and the connection is
//! closed (it cannot be resynchronized). The first request on a connection
//! must be [`Request::Hello`]; the owner answers with [`Welcome`] or an
//! error and closes.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{ErrorKind, Read, Write};
use std::time::{Duration, Instant};

use pim_core::merge::NodeMergeState;
use pim_core::{
    ActorId, AppSpec, EdgeId, Mutation, Namespace, Node, NodeId, NodeRecord, Op, RefId, Stamp,
};
use serde::{Deserialize, Serialize};

use crate::error::{OwnerError, Result};

/// Owner protocol version. Client and owner must match exactly.
/// Protocol 3 (journal-authority contract): typed command outcomes on error
/// replies, durable receipts on commit replies, begin/commit command-token
/// binding, snapshot-bound heads and maintenance acceptance/completion.
pub const PROTOCOL_VERSION: u32 = 3;
/// Default request frame bound.
pub const DEFAULT_MAX_MESSAGE: u64 = 16 * 1024 * 1024;
/// Client-side bound on response frames (exports can be large).
pub const DEFAULT_MAX_RESPONSE: u64 = 256 * 1024 * 1024;

/// Write one frame.
pub fn write_frame<W: Write, T: Serialize>(w: &mut W, value: &T) -> Result<()> {
    let body = serde_json::to_vec(value).map_err(|e| OwnerError::Protocol(e.to_string()))?;
    let len = u32::try_from(body.len()).map_err(|_| OwnerError::MessageTooLarge {
        size: body.len() as u64,
        limit: u64::from(u32::MAX),
    })?;
    let mut buf = Vec::with_capacity(body.len() + 4);
    buf.extend_from_slice(&len.to_be_bytes());
    buf.extend_from_slice(&body);
    w.write_all(&buf)
        .and_then(|_| w.flush())
        .map_err(|e| OwnerError::Disconnected(e.to_string()))
}

/// Outcome of a polled frame read.
#[derive(Debug)]
pub enum Polled {
    /// A complete frame.
    Frame(Vec<u8>),
    /// No byte arrived within the stream's read timeout.
    Idle,
    /// The peer closed the connection cleanly between frames.
    Closed,
}

fn is_timeout(e: &std::io::Error) -> bool {
    matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
}

/// Read one frame from a stream whose read timeout is a short poll tick.
/// Returns [`Polled::Idle`] if nothing at all arrived; once a frame has
/// started it must complete within `frame_deadline`.
pub fn read_frame_polled<R: Read>(
    r: &mut R,
    limit: u64,
    frame_deadline: Duration,
) -> Result<Polled> {
    let mut header = [0u8; 4];
    let mut got = 0usize;
    let mut started: Option<Instant> = None;
    while got < 4 {
        match r.read(&mut header[got..]) {
            Ok(0) if got == 0 => return Ok(Polled::Closed),
            Ok(0) => return Err(OwnerError::Disconnected("eof inside frame header".into())),
            Ok(n) => {
                got += n;
                started.get_or_insert_with(Instant::now);
            }
            Err(e) if is_timeout(&e) => match started {
                None => return Ok(Polled::Idle),
                Some(t) if t.elapsed() > frame_deadline => {
                    return Err(OwnerError::Timeout("incomplete frame".into()));
                }
                Some(_) => {}
            },
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(OwnerError::Disconnected(e.to_string())),
        }
    }
    let started = started.unwrap_or_else(Instant::now);
    let len = u64::from(u32::from_be_bytes(header));
    if len > limit {
        return Err(OwnerError::MessageTooLarge { size: len, limit });
    }
    let mut body = vec![0u8; len as usize];
    let mut got = 0usize;
    while got < body.len() {
        match r.read(&mut body[got..]) {
            Ok(0) => return Err(OwnerError::Disconnected("eof inside frame".into())),
            Ok(n) => got += n,
            Err(e) if is_timeout(&e) => {
                if started.elapsed() > frame_deadline {
                    return Err(OwnerError::Timeout("incomplete frame".into()));
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(OwnerError::Disconnected(e.to_string())),
        }
    }
    Ok(Polled::Frame(body))
}

/// Blocking frame read (client side; the stream's read timeout bounds the
/// wait and expires as [`OwnerError::Timeout`]).
pub fn read_frame<R: Read>(r: &mut R, limit: u64) -> Result<Vec<u8>> {
    let mut header = [0u8; 4];
    read_exact(r, &mut header)?;
    let len = u64::from(u32::from_be_bytes(header));
    if len > limit {
        return Err(OwnerError::MessageTooLarge { size: len, limit });
    }
    let mut body = vec![0u8; len as usize];
    read_exact(r, &mut body)?;
    Ok(body)
}

fn read_exact<R: Read>(r: &mut R, buf: &mut [u8]) -> Result<()> {
    r.read_exact(buf).map_err(|e| {
        if is_timeout(&e) {
            OwnerError::Timeout("no reply from owner within the rpc timeout".into())
        } else {
            OwnerError::Disconnected(e.to_string())
        }
    })
}

// ---- messages ----------------------------------------------------------------

/// Handshake request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hello {
    /// Client protocol version.
    pub protocol: u32,
    /// Expected physical store identity.
    pub store_uuid: String,
    /// Expected canonical store directory.
    pub canonical: String,
    /// Expected owner generation (from the endpoint record), if known.
    pub generation: Option<String>,
    /// Client's native engine library source.
    pub native_library_source: String,
    /// Client's native storage version.
    pub native_storage_version: u64,
    /// This session's writer replica.
    pub replica: String,
    /// Default actor stamped on this session's mutations without `by`.
    pub actor: Option<String>,
    /// Free-form client label (diagnostics).
    pub client: String,
}

/// Handshake answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Welcome {
    /// Owner protocol version.
    pub protocol: u32,
    /// Physical store identity.
    pub store_uuid: String,
    /// Canonical store directory.
    pub canonical: String,
    /// Owner generation.
    pub generation: String,
    /// Owner pid (diagnostic).
    pub pid: u32,
    /// Owner native engine library source.
    pub native_library_source: String,
    /// Owner native storage version.
    pub native_storage_version: u64,
    /// Request frame bound.
    pub max_message_bytes: u64,
    /// Connection bound.
    pub max_connections: usize,
    /// The store is journal-authority (Git command journal + derived
    /// Ladybug graph): clients bind a command token at `begin`.
    #[serde(default)]
    pub journal_authority: bool,
}

/// A request-id key for an idempotent command.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequestKey {
    /// Client request id.
    pub id: String,
    /// Digest of the request payload.
    pub digest: String,
}

/// One namespace's mutations within a command.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Batch {
    /// Namespace.
    pub ns: Namespace,
    /// Mutations, applied as one batch.
    pub mutations: Vec<WireMutation>,
}

/// A [`Mutation`] on the wire.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireMutation {
    /// Target node (`None` only for create).
    pub target: Option<NodeId>,
    /// Actor.
    pub by: Option<ActorId>,
    /// Operation.
    pub op: Op,
}

impl From<Mutation> for WireMutation {
    fn from(m: Mutation) -> Self {
        WireMutation {
            target: m.target,
            by: m.by,
            op: m.op,
        }
    }
}

impl From<WireMutation> for Mutation {
    fn from(m: WireMutation) -> Self {
        Mutation {
            target: m.target,
            by: m.by,
            op: m.op,
        }
    }
}

/// Maintenance actions run with clients excluded.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum MaintenanceAction {
    /// Verify graph against a clean journal fold.
    Verify,
    /// Verified rebuild of the disposable graph from the journal.
    Rebuild,
    /// Hold exclusive maintenance for `ms` (diagnostics / exclusion tests).
    Hold { ms: u64 },
    /// Journal-authority stores: native WAL checkpoint as a journaled
    /// maintenance operation (acceptance envelope, operation, completion
    /// envelope) keyed by a client-generated `token`.
    Checkpoint { token: String },
}

/// Client → owner.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    /// Handshake (first request only).
    Hello(Hello),
    /// Owner status.
    Status,
    /// Replace this session's app spec / blocking edge types.
    SetContext {
        app: Option<AppSpec>,
        blocking: Option<BTreeSet<String>>,
    },
    /// Begin a complete-command transaction. With a request key, an already
    /// committed identical request is reported instead (no transaction).
    Begin { request: Option<RequestKey> },
    /// Apply one batch inside (or, outside a transaction, as) a command.
    Apply {
        ns: Namespace,
        mutations: Vec<WireMutation>,
    },
    /// Predict the ids creates in `mutations` would get next.
    PredictCreateIds {
        ns: Namespace,
        mutations: Vec<WireMutation>,
    },
    /// Savepoint inside the transaction.
    Savepoint,
    /// Roll back to a savepoint.
    RollbackTo { sp: usize },
    /// Release a savepoint.
    Release { sp: usize },
    /// Commit, optionally recording a request receipt.
    Commit {
        request: Option<RequestKey>,
        outcome: Option<serde_json::Value>,
    },
    /// Roll back.
    Rollback,
    /// Single-shot idempotent command: all batches in one transaction,
    /// recorded under `id`. The owner computes the digest.
    Run { id: String, batches: Vec<Batch> },
    /// Status of a request id.
    RequestStatus { id: String },
    /// Point read.
    Node { id: NodeId },
    /// Complete reducer record.
    MergeRecord { id: NodeId },
    /// Bounded scan.
    Scan {
        ns: Option<Namespace>,
        after: Option<NodeId>,
        limit: usize,
    },
    /// Outgoing edges.
    Outgoing { id: NodeId },
    /// Incoming edges.
    Incoming { id: NodeId },
    /// Coarse readiness (protocol 2): the whole readiness pass plus its
    /// display data, evaluated owner-side in one native snapshot.
    Readiness {
        query: Box<pim_core::appspec::readiness::ReadinessQuery>,
    },
    /// Working clock lamport.
    Clock,
    /// Committed clock lamport.
    CommittedClock,
    /// Namespaces with events.
    Namespaces,
    /// Consistent export of all original events.
    Export,
    /// Exclusive maintenance.
    Maintenance(MaintenanceAction),
    /// Status of a journaled maintenance token (read-only).
    MaintenanceStatus { token: String, operation: String },
    /// The journal head captured at acceptance and the native applied
    /// head read inside one native snapshot.
    Heads,
    /// [`Request::Readiness`] plus the heads it was served at, from ONE
    /// native snapshot.
    ReadinessAt {
        query: Box<pim_core::appspec::readiness::ReadinessQuery>,
    },
    /// Orderly shutdown.
    Shutdown,
}

impl Request {
    /// Requests whose lost reply leaves a commit outcome unknown.
    pub fn commits(&self) -> bool {
        matches!(self, Request::Commit { .. } | Request::Run { .. })
    }
}

/// An error on the wire.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireError {
    /// Stable code.
    pub code: String,
    /// Message (for PIM errors: the inner message of the variant).
    pub message: String,
    /// App-spec rule id (appspec violations).
    pub rule: Option<String>,
    /// Extra detail (e.g. the request id of an unknown commit).
    pub detail: Option<String>,
    /// The structured command outcome (`command_rejected`,
    /// `authority_outcome_unknown`, `committed_pending`), never collapsed
    /// into the message.
    #[serde(default)]
    pub outcome: Option<Box<pim_core::authority::CommandOutcome>>,
}

impl WireError {
    /// From a core error, preserving variant + inner message.
    pub fn from_core(e: &pim_core::Error) -> Self {
        use pim_core::Error as E;
        let (message, rule) = match e {
            E::InvalidArgs(m)
            | E::NotFound(m)
            | E::Conflict(m)
            | E::DbBusy(m)
            | E::Wal(m)
            | E::Internal(m)
            | E::Unsupported(m) => (m.clone(), None),
            E::AppSpecViolation { rule, message } => (message.clone(), Some(rule.clone())),
            other => (other.to_string(), None),
        };
        let detail = match e {
            E::NotCurrent { journal, applied } => Some(format!("{journal}/{applied}")),
            _ => None,
        };
        WireError {
            code: e.code().to_string(),
            message,
            rule,
            detail,
            outcome: e.command_outcome().cloned().map(Box::new),
        }
    }

    /// From a store error.
    pub fn from_store(e: &pim_ladybug::Error) -> Self {
        match e {
            pim_ladybug::Error::Pim(p) => Self::from_core(p),
            pim_ladybug::Error::CommandOutcome(o) => {
                Self::from_core(&pim_core::Error::CommandOutcome(o.clone()))
            }
            pim_ladybug::Error::NotCurrent { journal, applied } => {
                Self::from_core(&pim_core::Error::NotCurrent {
                    journal: *journal,
                    applied: *applied,
                })
            }
            pim_ladybug::Error::Conflict(m) => WireError {
                code: "conflict".into(),
                message: m.clone(),
                rule: None,
                detail: None,
                outcome: None,
            },
            pim_ladybug::Error::CommitOutcomeUnknown { request_id, cause } => WireError {
                code: "commit_unknown".into(),
                // The explicit reconciliation method travels with the
                // outcome (keyed: status / exact retry; unkeyed: never
                // replayed, reconcile by export/verify).
                message: format!(
                    "{cause}; {}",
                    pim_ladybug::error::reconciliation_for(request_id.as_deref())
                ),
                rule: None,
                detail: request_id.clone(),
                outcome: None,
            },
            other => WireError {
                code: other.code().to_string(),
                message: other.to_string(),
                rule: None,
                detail: None,
                outcome: None,
            },
        }
    }

    /// From an owner error.
    pub fn from_owner(e: &OwnerError) -> Self {
        match e {
            OwnerError::Store(s) => Self::from_store(s),
            OwnerError::Command(o) => Self::from_core(&pim_core::Error::CommandOutcome(o.clone())),
            other => WireError {
                code: other.code().to_string(),
                message: other.to_string(),
                rule: None,
                detail: None,
                outcome: None,
            },
        }
    }
}

/// Owner → client.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    /// Success flag.
    pub ok: bool,
    /// Result on success.
    #[serde(default)]
    pub result: Option<serde_json::Value>,
    /// Error on failure.
    #[serde(default)]
    pub error: Option<WireError>,
}

impl Reply {
    /// Success.
    pub fn ok(v: serde_json::Value) -> Self {
        Reply {
            ok: true,
            result: Some(v),
            error: None,
        }
    }

    /// Failure.
    pub fn err(e: WireError) -> Self {
        Reply {
            ok: false,
            result: None,
            error: Some(e),
        }
    }
}

/// A complete reducer record on the wire (maps keyed by non-string types
/// become lists).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireRecord {
    pub node: Node,
    pub created: Option<Stamp>,
    pub field_stamps: BTreeMap<String, Stamp>,
    pub status_stamp: Option<Stamp>,
    pub labels: BTreeMap<String, (Stamp, bool)>,
    pub edges: Vec<(EdgeId, Stamp, bool)>,
    pub refs: Vec<(RefId, Stamp, bool)>,
    pub comments: Vec<Stamp>,
    pub gates: Vec<(Stamp, ActorId)>,
}

impl From<NodeRecord> for WireRecord {
    fn from(r: NodeRecord) -> Self {
        let s = r.state;
        WireRecord {
            node: r.node,
            created: s.created,
            field_stamps: s.field_stamps,
            status_stamp: s.status_stamp,
            labels: s.labels,
            edges: s.edges.into_iter().map(|(k, (st, l))| (k, st, l)).collect(),
            refs: s.refs.into_iter().map(|(k, (st, l))| (k, st, l)).collect(),
            comments: s.comments.into_iter().collect(),
            gates: s.gates.into_iter().collect(),
        }
    }
}

impl From<WireRecord> for NodeRecord {
    fn from(w: WireRecord) -> Self {
        NodeRecord {
            node: w.node,
            state: NodeMergeState {
                created: w.created,
                field_stamps: w.field_stamps,
                status_stamp: w.status_stamp,
                labels: w.labels,
                edges: w.edges.into_iter().map(|(k, st, l)| (k, (st, l))).collect(),
                refs: w.refs.into_iter().map(|(k, st, l)| (k, (st, l))).collect(),
                comments: w.comments.into_iter().collect(),
                gates: w.gates.into_iter().collect(),
            },
        }
    }
}

/// A commit report on the wire.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireCommit {
    pub iotas: usize,
    pub namespaces: Vec<Namespace>,
    pub lamport: u64,
    /// Durable command receipt (journal-authority stores).
    #[serde(default)]
    pub receipt: Option<pim_core::authority::CommandReceipt>,
}

impl From<pim_core::CommitReport> for WireCommit {
    fn from(r: pim_core::CommitReport) -> Self {
        WireCommit {
            iotas: r.iotas,
            namespaces: r.namespaces,
            lamport: r.lamport,
            receipt: r.receipt,
        }
    }
}

impl From<WireCommit> for pim_core::CommitReport {
    fn from(r: WireCommit) -> Self {
        pim_core::CommitReport {
            iotas: r.iotas,
            namespaces: r.namespaces,
            lamport: r.lamport,
            receipt: r.receipt,
        }
    }
}

/// A committed request receipt on the wire.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireReceipt {
    pub id: String,
    pub digest: String,
    pub commit_seq: u64,
    pub outcome: serde_json::Value,
    /// Durable command receipt (journal-authority stores).
    #[serde(default)]
    pub receipt: Option<Box<pim_core::authority::CommandReceipt>>,
}

impl From<pim_ladybug::RequestReceipt> for WireReceipt {
    fn from(r: pim_ladybug::RequestReceipt) -> Self {
        WireReceipt {
            id: r.id,
            digest: r.digest,
            commit_seq: r.commit_seq,
            outcome: r.outcome,
            receipt: r.receipt,
        }
    }
}

/// Result of `run` (and of a `begin` that found the request committed).
// One reply per request; the committed variant carries the durable receipt.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum RunResult {
    /// Executed and committed now.
    Committed {
        commit: WireCommit,
        outcome: serde_json::Value,
    },
    /// Already committed earlier; nothing executed.
    Replayed { receipt: WireReceipt },
}

/// Result of `begin`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum BeginResult {
    /// A transaction is open.
    Begun,
    /// The keyed request already committed; no transaction was opened.
    Replayed { receipt: WireReceipt },
}

/// Result of `maintenance_status` (acceptance is never reported as
/// completion).
// A rare, short-lived status reply; boxing would only complicate callers.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum MaintenanceStatusResult {
    /// No acceptance envelope for the token.
    Unknown,
    /// Durably accepted; not completed.
    Accepted {
        accepted: pim_core::authority::CommandReceipt,
    },
    /// Durably completed (see `completed.result` for `ok`).
    Completed {
        accepted: pim_core::authority::CommandReceipt,
        completed: pim_core::authority::CommandReceipt,
    },
}

/// Heads a read was served at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireHeads {
    /// Authority head captured at acceptance.
    pub journal: pim_core::authority::HeadId,
    /// Native applied head inside the read snapshot (`>= journal`).
    pub applied: pim_core::authority::HeadId,
}

/// Result of `readiness_at`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadinessAt {
    pub view: pim_core::appspec::readiness::ReadinessView,
    /// `None` when the owner reports no heads.
    pub heads: Option<WireHeads>,
}

/// Result of `request_status`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum StatusResult {
    /// No commit recorded the id.
    Unknown,
    /// Committed.
    Committed { receipt: WireReceipt },
}

/// Owner status.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnerStatus {
    pub store_uuid: String,
    pub canonical: String,
    pub generation: String,
    pub pid: u32,
    pub protocol: u32,
    pub native_library_source: String,
    pub native_storage_version: u64,
    pub connections: usize,
    pub max_connections: usize,
    pub active_transactions: usize,
    pub inflight_requests: usize,
    pub maintenance: bool,
    pub stopping: bool,
    pub uptime_ms: u64,
    pub idle_timeout_ms: Option<u64>,
    pub committed_lamport: u64,
    pub max_rss_bytes: Option<u64>,
}

/// SHA-256 hex digest of a JSON value (request digests).
pub fn digest(v: &serde_json::Value) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(serde_json::to_vec(v).unwrap_or_default()))
}
