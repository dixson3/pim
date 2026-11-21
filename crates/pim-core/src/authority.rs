//! The authoritative command journal (journal-authority architecture).
//!
//! A [`CommandJournal`] is the single, command-wide commit authority of a
//! store. Every accepted command — including a zero-event retryable no-op —
//! is published as exactly one versioned [`CommandEnvelope`] on one linear
//! chain before any native materialization. Publication is irrevocable: once
//! the authority may have advanced, a failure is reported as
//! [`PublishOutcome::Unknown`], never as an ordinary rejection, and it is
//! resolved only against the validated authoritative chain
//! ([`CommandJournal::resolve`]).
//!
//! This is distinct from [`crate::Journal`], which remains the per-namespace
//! original-event **transport** interface (Git WAL, export, replay). A
//! `Journal::append_batch` is not a command-wide authority.
//!
//! What this module defines:
//!
//! * the envelope ([`CommandEnvelope`]): store/journal identity, command
//!   identity, sequence, parent, kind, replay/materializer schema, the exact
//!   ordered original [`Iota`]s with namespace and ordinal, resulting clock
//!   state (including advances not reconstructible from event maxima),
//!   request identity with a versioned canonical digest, semantic metadata
//!   and the frozen versioned result. The envelope never contains the
//!   identifier of the root that publishes it;
//! * the outcome vocabulary ([`PublishOutcome`], [`Resolution`],
//!   [`CommandOutcome`]) that keeps rejected, unknown, committed-pending and
//!   committed-applied commands distinct;
//! * admission ([`admit`]) under the command-wide writer lease: exact retry
//!   replay, key/digest conflict, and the "native applied head must equal
//!   the journal head" gate;
//! * structural validation of genesis and successor envelopes shared by
//!   every implementation;
//! * [`MemoryCommandJournal`], the **volatile** in-memory equivalent. It
//!   makes no durable-disk promise; it exists for tests and in-memory stores
//!   and carries a fault injector so outcome classification can be tested
//!   without a filesystem.
//!
//! The durable implementation lives in `pim-git` (`GitCommandJournal`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::ids::{Namespace, ReplicaId};
use crate::model::Iota;
use crate::{Error, Result};

/// Envelope format name.
pub const ENVELOPE_FORMAT: &str = "pim-command-envelope";
/// Current envelope format version. Readers refuse other versions.
pub const ENVELOPE_VERSION: u32 = 1;
/// Command-journal format name (bound into every envelope's identity).
pub const JOURNAL_FORMAT: &str = "pim-command-journal";
/// Current command-journal format version.
pub const JOURNAL_FORMAT_VERSION: u32 = 1;
/// Replay schema required to fold this envelope's events.
pub const REPLAY_SCHEMA: u32 = 1;
/// Materializer schema required to apply this envelope natively.
pub const MATERIALIZER_SCHEMA: u32 = 1;
/// The only request-digest version this build produces and accepts.
pub const REQUEST_DIGEST_V1: &str = "sha256-canonical-request-v1";
/// The only frozen-result schema version this build produces and accepts.
pub const RESULT_VERSION: u32 = 1;

/// Identity of one command journal. Bound into every envelope; a journal
/// whose envelopes carry another identity is foreign and refused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JournalIdentity {
    /// [`JOURNAL_FORMAT`].
    pub format: String,
    /// [`JOURNAL_FORMAT_VERSION`].
    pub format_version: u32,
    /// Random journal UUID fixed at initialization.
    pub journal_id: String,
    /// Identity of the store the journal is authoritative for.
    pub store_id: String,
}

impl JournalIdentity {
    /// A current-format identity.
    pub fn new(journal_id: impl Into<String>, store_id: impl Into<String>) -> Self {
        JournalIdentity {
            format: JOURNAL_FORMAT.to_string(),
            format_version: JOURNAL_FORMAT_VERSION,
            journal_id: journal_id.into(),
            store_id: store_id.into(),
        }
    }

    /// Refuse an identity of another format or version.
    pub fn check_supported(&self) -> Result<()> {
        if self.format != JOURNAL_FORMAT || self.format_version != JOURNAL_FORMAT_VERSION {
            return Err(Error::Unsupported(format!(
                "command journal format {}/{} is not supported (this build: {JOURNAL_FORMAT}/{JOURNAL_FORMAT_VERSION})",
                self.format, self.format_version
            )));
        }
        if self.journal_id.is_empty() || self.store_id.is_empty() {
            return Err(Error::Wal("command journal identity is empty".into()));
        }
        Ok(())
    }
}

/// One published root of the authority chain: its sequence number and the
/// implementation's root identifier (a Git commit id for `pim-git`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeadId {
    /// 0 for genesis, then +1 per command.
    pub sequence: u64,
    /// Root identifier (hex).
    pub id: String,
}

/// What a command is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CommandKind {
    /// The initialization root (sequence 0, no events).
    Genesis,
    /// An ordinary application command (any number of events, including
    /// none: a receipt-only command).
    Mutation,
    /// One atomic import of historical events. Imports never re-stamp.
    Import {
        /// Provenance of the imported document/backup.
        source: String,
    },
    /// Acceptance of a deterministic maintenance operation. Acceptance is
    /// not completion; completion is a separate later envelope.
    Maintenance {
        /// Operation name.
        operation: String,
        /// Deterministic target.
        target: String,
        /// Operation version.
        version: u32,
        /// `accepted` or `completed`.
        phase: String,
    },
}

/// One original event of a command, in command issue order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvelopeEvent {
    /// Position in the command (0-based, contiguous).
    pub ordinal: u32,
    /// Namespace the event belongs to (must equal `iota.ns`).
    pub ns: Namespace,
    /// The exact original event (stamp, timestamp, ids, provenance).
    pub iota: Iota,
}

/// Clock/high-water state after a command. Carries advances that are not
/// reconstructible from event maxima (e.g. a clock-only `observe`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClockState {
    /// Store-wide lamport high-water.
    pub lamport: u64,
    /// Per-namespace lamport high-water (namespaces ever written).
    pub namespaces: BTreeMap<Namespace, u64>,
}

/// The idempotency identity of a request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequestIdentity {
    /// Caller- or client-generated command token.
    pub key: String,
    /// Digest algorithm/canonicalization version ([`REQUEST_DIGEST_V1`]).
    pub digest_version: String,
    /// Hex digest of the canonical request.
    pub digest: String,
}

impl RequestIdentity {
    /// A v1 identity over the caller's canonical request bytes.
    pub fn v1(key: impl Into<String>, canonical_request: &[u8]) -> Self {
        RequestIdentity {
            key: key.into(),
            digest_version: REQUEST_DIGEST_V1.to_string(),
            digest: hex::encode(Sha256::digest(canonical_request)),
        }
    }
}

/// The frozen, versioned result returned for the command and every exact
/// retry of it. `body` is stored byte-exact.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrozenResult {
    /// Result schema name (caller-defined, e.g. `pim-apply-report`).
    pub schema: String,
    /// [`RESULT_VERSION`].
    pub version: u32,
    /// Canonical serialized result.
    pub body: String,
}

impl FrozenResult {
    /// A current-version frozen result.
    pub fn new(schema: impl Into<String>, body: impl Into<String>) -> Self {
        FrozenResult {
            schema: schema.into(),
            version: RESULT_VERSION,
            body: body.into(),
        }
    }
}

/// One complete command as published to the authority.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandEnvelope {
    /// [`ENVELOPE_FORMAT`].
    pub format: String,
    /// [`ENVELOPE_VERSION`].
    pub version: u32,
    /// The journal identity this envelope belongs to.
    pub identity: JournalIdentity,
    /// Unique command identity (also the default request key).
    pub command_id: String,
    /// Chain position (`parent.sequence + 1`; 0 for genesis).
    pub sequence: u64,
    /// The root this command was admitted against (`None` only for genesis).
    pub parent: Option<HeadId>,
    /// Command kind.
    pub kind: CommandKind,
    /// Replay schema required.
    pub replay_schema: u32,
    /// Native materializer schema required.
    pub materializer_schema: u32,
    /// Writer replica of the command.
    pub replica: ReplicaId,
    /// Wall-clock acceptance time, unix ms (metadata, not ordering).
    pub recorded_at_ms: i64,
    /// Exact original events in issue order.
    pub events: Vec<EnvelopeEvent>,
    /// Resulting clocks.
    pub clocks: ClockState,
    /// Semantic metadata (sorted; deterministic).
    pub metadata: BTreeMap<String, String>,
    /// Request identity, if the command is retryable by key.
    pub request: Option<RequestIdentity>,
    /// Frozen result.
    pub result: FrozenResult,
}

/// Parameters of a command envelope; see [`CommandEnvelope::command`].
#[derive(Clone, Debug)]
pub struct CommandDraft {
    /// Unique command identity.
    pub command_id: String,
    /// Kind (not `Genesis`).
    pub kind: CommandKind,
    /// Writer replica.
    pub replica: ReplicaId,
    /// Wall-clock acceptance time.
    pub recorded_at_ms: i64,
    /// Exact original events in issue order.
    pub events: Vec<Iota>,
    /// A lamport value the command observed without emitting an event at
    /// it (clock-only advance). Raises `clocks.lamport` to at least this.
    pub observed_lamport: Option<u64>,
    /// Semantic metadata.
    pub metadata: BTreeMap<String, String>,
    /// Request identity.
    pub request: Option<RequestIdentity>,
    /// Frozen result.
    pub result: FrozenResult,
}

impl CommandEnvelope {
    /// The genesis envelope of a new journal.
    pub fn genesis(identity: JournalIdentity, replica: ReplicaId, at_ms: i64) -> Self {
        CommandEnvelope {
            format: ENVELOPE_FORMAT.into(),
            version: ENVELOPE_VERSION,
            command_id: format!("genesis-{}", identity.journal_id),
            identity,
            sequence: 0,
            parent: None,
            kind: CommandKind::Genesis,
            replay_schema: REPLAY_SCHEMA,
            materializer_schema: MATERIALIZER_SCHEMA,
            replica,
            recorded_at_ms: at_ms,
            events: Vec::new(),
            clocks: ClockState::default(),
            metadata: BTreeMap::new(),
            request: None,
            result: FrozenResult::new("pim-genesis", "{}"),
        }
    }

    /// Build the envelope of a command admitted against `parent`, whose
    /// envelope is `parent_env`. Assigns the sequence, ordinals and
    /// resulting clocks; the result is frozen as given.
    pub fn command(parent: &HeadId, parent_env: &CommandEnvelope, draft: CommandDraft) -> Self {
        let mut clocks = parent_env.clocks.clone();
        if let Some(seen) = draft.observed_lamport {
            clocks.lamport = clocks.lamport.max(seen);
        }
        let mut events = Vec::with_capacity(draft.events.len());
        for (i, iota) in draft.events.into_iter().enumerate() {
            clocks.lamport = clocks.lamport.max(iota.lamport);
            let hw = clocks.namespaces.entry(iota.ns.clone()).or_insert(0);
            *hw = (*hw).max(iota.lamport);
            events.push(EnvelopeEvent {
                ordinal: i as u32,
                ns: iota.ns.clone(),
                iota,
            });
        }
        CommandEnvelope {
            format: ENVELOPE_FORMAT.into(),
            version: ENVELOPE_VERSION,
            identity: parent_env.identity.clone(),
            command_id: draft.command_id,
            sequence: parent.sequence + 1,
            parent: Some(parent.clone()),
            kind: draft.kind,
            replay_schema: REPLAY_SCHEMA,
            materializer_schema: MATERIALIZER_SCHEMA,
            replica: draft.replica,
            recorded_at_ms: draft.recorded_at_ms,
            events,
            clocks,
            metadata: draft.metadata,
            request: draft.request,
            result: draft.result,
        }
    }

    /// Namespaces written by this command, in first-write order.
    pub fn namespaces(&self) -> Vec<Namespace> {
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for e in &self.events {
            if seen.insert(e.ns.clone()) {
                out.push(e.ns.clone());
            }
        }
        out
    }

    /// Events grouped by namespace (first-write order; issue order inside).
    pub fn sections(&self) -> Vec<(Namespace, Vec<Iota>)> {
        let mut out: Vec<(Namespace, Vec<Iota>)> = Vec::new();
        for e in &self.events {
            match out.iter_mut().find(|(ns, _)| *ns == e.ns) {
                Some((_, v)) => v.push(e.iota.clone()),
                None => out.push((e.ns.clone(), vec![e.iota.clone()])),
            }
        }
        out
    }

    /// The receipt of this envelope published at `head`.
    pub fn receipt(&self, head: HeadId) -> CommandReceipt {
        CommandReceipt {
            journal_id: self.identity.journal_id.clone(),
            command_id: self.command_id.clone(),
            head,
            request: self.request.clone(),
            result: self.result.clone(),
            clocks: self.clocks.clone(),
            event_count: self.events.len(),
        }
    }
}

fn invalid(msg: impl Into<String>) -> Error {
    Error::Wal(format!("invalid command envelope: {}", msg.into()))
}

fn check_common(env: &CommandEnvelope, identity: &JournalIdentity) -> Result<()> {
    if env.format != ENVELOPE_FORMAT || env.version != ENVELOPE_VERSION {
        return Err(Error::Unsupported(format!(
            "command envelope {}/{} is not supported",
            env.format, env.version
        )));
    }
    if env.replay_schema != REPLAY_SCHEMA || env.materializer_schema != MATERIALIZER_SCHEMA {
        return Err(Error::Unsupported(format!(
            "command {} requires replay schema {} / materializer schema {} (this build: {REPLAY_SCHEMA}/{MATERIALIZER_SCHEMA})",
            env.sequence, env.replay_schema, env.materializer_schema
        )));
    }
    if &env.identity != identity {
        return Err(invalid(format!(
            "command {} belongs to journal {} (expected {})",
            env.sequence, env.identity.journal_id, identity.journal_id
        )));
    }
    if env.command_id.is_empty() {
        return Err(invalid("empty command id"));
    }
    if env.result.version != RESULT_VERSION {
        return Err(Error::Unsupported(format!(
            "frozen result version {} is not supported",
            env.result.version
        )));
    }
    if let Some(req) = &env.request {
        if req.key.is_empty() {
            return Err(invalid("empty request key"));
        }
        if req.digest_version != REQUEST_DIGEST_V1 {
            return Err(Error::Unsupported(format!(
                "request digest version {} is not supported",
                req.digest_version
            )));
        }
    }
    Ok(())
}

/// Validate a genesis envelope against the journal identity.
pub fn validate_genesis(env: &CommandEnvelope, identity: &JournalIdentity) -> Result<()> {
    identity.check_supported()?;
    check_common(env, identity)?;
    if env.sequence != 0 || env.parent.is_some() || env.kind != CommandKind::Genesis {
        return Err(invalid(
            "genesis must be sequence 0, parentless, kind genesis",
        ));
    }
    if !env.events.is_empty() || env.clocks != ClockState::default() || env.request.is_some() {
        return Err(invalid("genesis carries events, clocks or a request"));
    }
    Ok(())
}

/// Validate `env` as the successor of `parent_env`, published at `parent`.
pub fn validate_successor(
    parent: &HeadId,
    parent_env: &CommandEnvelope,
    env: &CommandEnvelope,
) -> Result<()> {
    check_common(env, &parent_env.identity)?;
    if env.kind == CommandKind::Genesis {
        return Err(invalid(format!(
            "genesis kind at sequence {}",
            env.sequence
        )));
    }
    if parent_env.sequence != parent.sequence || env.sequence != parent.sequence + 1 {
        return Err(invalid(format!(
            "sequence {} does not follow {}",
            env.sequence, parent.sequence
        )));
    }
    if env.parent.as_ref() != Some(parent) {
        return Err(invalid(format!(
            "command {} names parent {:?}, chain parent is {}",
            env.sequence, env.parent, parent.id
        )));
    }
    if let CommandKind::Maintenance {
        operation, phase, ..
    } = &env.kind
    {
        // Acceptance and completion are distinct, event-free envelopes of a
        // deterministic operation.
        if !env.events.is_empty() {
            return Err(invalid(format!(
                "maintenance command {} carries events",
                env.sequence
            )));
        }
        if operation.is_empty() || !matches!(phase.as_str(), "accepted" | "completed") {
            return Err(invalid(format!(
                "maintenance command {} has operation {operation:?} phase {phase:?}",
                env.sequence
            )));
        }
    }
    let mut lamport = parent_env.clocks.lamport;
    let mut ns_hw = parent_env.clocks.namespaces.clone();
    let mut ids = BTreeSet::new();
    for (i, e) in env.events.iter().enumerate() {
        if e.ordinal as usize != i {
            return Err(invalid(format!(
                "event ordinal {} at position {i}",
                e.ordinal
            )));
        }
        if e.ns != e.iota.ns {
            return Err(invalid(format!(
                "event {i} namespace disagrees with its iota"
            )));
        }
        if !ids.insert(e.iota.content_id()) {
            return Err(invalid(format!(
                "event {i} duplicates an event of the command"
            )));
        }
        lamport = lamport.max(e.iota.lamport);
        let hw = ns_hw.entry(e.ns.clone()).or_insert(0);
        *hw = (*hw).max(e.iota.lamport);
    }
    if env.clocks.lamport < lamport {
        return Err(invalid(format!(
            "command {} lamport {} is below its events/parent ({lamport})",
            env.sequence, env.clocks.lamport
        )));
    }
    for (ns, hw) in &ns_hw {
        if env.clocks.namespaces.get(ns).copied().unwrap_or(0) < *hw {
            return Err(invalid(format!(
                "command {} namespace {ns} high-water regresses",
                env.sequence
            )));
        }
    }
    for (ns, hw) in &env.clocks.namespaces {
        if *hw > env.clocks.lamport || (!ns_hw.contains_key(ns) && *hw != 0) {
            return Err(invalid(format!(
                "command {} namespace {ns} high-water {hw} is not justified",
                env.sequence
            )));
        }
    }
    Ok(())
}

/// The receipt of a published command: what an exact retry returns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandReceipt {
    /// Journal the command was published in.
    pub journal_id: String,
    /// Command identity.
    pub command_id: String,
    /// The root that published it.
    pub head: HeadId,
    /// Request identity, if any.
    pub request: Option<RequestIdentity>,
    /// Frozen result.
    pub result: FrozenResult,
    /// Resulting clocks.
    pub clocks: ClockState,
    /// Number of original events.
    pub event_count: usize,
}

/// Why a command was rejected. A rejection is only ever reported when the
/// authority certainly did not advance for this command.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RejectReason {
    /// The authority head is not the expected parent (no silent rebase).
    StaleParent,
    /// The envelope failed validation.
    InvalidEnvelope,
    /// The writer lease is not the journal's active lease.
    LeaseMismatch,
    /// Preparation failed before any possible authority replacement.
    Preparation,
    /// Same request key with a different canonical digest.
    RequestConflict,
    /// Admission is blocked (unresolved unknown/pending outcome or native
    /// applied head behind the journal head).
    AdmissionBlocked,
    /// The commit named a different command identity than the one bound
    /// at `begin` (begin/commit key substitution).
    KeySubstitution,
    /// The command exceeds the frozen command bound (at most
    /// [`MAX_COMMAND_MUTATIONS`] mutations and [`MAX_COMMAND_WORKING_SET_BYTES`]
    /// of staged events). Rejected before staging/publication: journal,
    /// graph, clocks and receipts are unchanged. Error code
    /// `command_too_large`.
    CommandTooLarge,
}

/// Largest supported command, in mutations (performance budget
/// `command_working_set_limits.max_command_mutations`).
pub const MAX_COMMAND_MUTATIONS: usize = 500;

/// Bound on one command's staged event working set, in bytes of the
/// staged events' canonical JSON (performance budget
/// `command_working_set_limits.max_command_working_set_mib` = 32 MiB).
pub const MAX_COMMAND_WORKING_SET_BYTES: usize = 32 * 1024 * 1024;

/// The typed pre-staging rejection of an over-limit command.
pub fn command_too_large(detail: impl Into<String>) -> crate::Error {
    crate::Error::CommandOutcome(Box::new(CommandOutcome::Rejected {
        rejection: Rejection {
            reason: RejectReason::CommandTooLarge,
            detail: detail.into(),
        },
    }))
}

/// A certain rejection: nothing was published.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rejection {
    /// Reason class.
    pub reason: RejectReason,
    /// Human detail.
    pub detail: String,
}

/// A publication whose outcome is unknown: the authority may have been
/// replaced. It must be resolved under the writer lease; it is neither a
/// rejection nor a confirmed commit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnknownPublication {
    /// Journal.
    pub journal_id: String,
    /// Command identity being published.
    pub command_id: String,
    /// Sequence the command would occupy.
    pub sequence: u64,
    /// The expected parent at publication.
    pub expected_parent: HeadId,
    /// Prepared root identifier (dangling until reachable).
    pub candidate: String,
    /// Publication stage at which the failure was observed.
    pub stage: String,
    /// Failure detail.
    pub detail: String,
}

/// Result of a publication attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PublishOutcome {
    /// Durably committed; every required barrier succeeded.
    Committed(CommandReceipt),
    /// Certainly not published.
    Rejected(Rejection),
    /// Possibly published; resolve with [`CommandJournal::resolve`].
    Unknown(UnknownPublication),
}

/// Result of resolving an [`UnknownPublication`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolution {
    /// The command is on the validated authoritative chain and its
    /// durability barriers have now completed.
    Committed(CommandReceipt),
    /// The command is certainly not on the authoritative chain and cannot
    /// become so (its prepared objects are dangling preparation).
    NotPublished,
    /// Still unresolved (e.g. a barrier failed again). Keep blocking.
    StillUnknown(UnknownPublication),
}

/// The four outcomes a caller of a mutating command can observe.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum CommandOutcome {
    /// Certainly not committed.
    Rejected {
        /// Why.
        rejection: Rejection,
    },
    /// The authority may have advanced; not a rejection, not a success.
    AuthorityOutcomeUnknown {
        /// The unresolved publication.
        publication: UnknownPublication,
    },
    /// Committed and materialized natively at `receipt.head`.
    CommittedApplied {
        /// Durable receipt.
        receipt: CommandReceipt,
    },
    /// Committed; native materialization has not (yet) completed.
    CommittedPending {
        /// Durable receipt.
        receipt: CommandReceipt,
        /// Native applied head when the outcome was produced.
        applied: Option<HeadId>,
        /// Why application is pending.
        reason: String,
    },
}

impl CommandOutcome {
    /// Combine a publication outcome with the native application result
    /// (`Ok(applied head)` or `Err(reason)`). Application is only consulted
    /// for a confirmed commit; an unknown publication is never applied.
    pub fn from_publication(
        publication: PublishOutcome,
        apply: impl FnOnce(&CommandReceipt) -> std::result::Result<HeadId, String>,
    ) -> Self {
        match publication {
            PublishOutcome::Rejected(rejection) => CommandOutcome::Rejected { rejection },
            PublishOutcome::Unknown(publication) => {
                CommandOutcome::AuthorityOutcomeUnknown { publication }
            }
            PublishOutcome::Committed(receipt) => match apply(&receipt) {
                Ok(applied) if applied == receipt.head => {
                    CommandOutcome::CommittedApplied { receipt }
                }
                Ok(applied) => CommandOutcome::CommittedPending {
                    reason: format!(
                        "native applied head {} does not match committed head {}",
                        applied.sequence, receipt.head.sequence
                    ),
                    applied: Some(applied),
                    receipt,
                },
                Err(reason) => CommandOutcome::CommittedPending {
                    receipt,
                    applied: None,
                    reason,
                },
            },
        }
    }

    /// The durable receipt, for committed outcomes.
    pub fn receipt(&self) -> Option<&CommandReceipt> {
        match self {
            CommandOutcome::CommittedApplied { receipt }
            | CommandOutcome::CommittedPending { receipt, .. } => Some(receipt),
            _ => None,
        }
    }

    /// True for both committed outcomes (applied or pending).
    pub fn is_committed(&self) -> bool {
        self.receipt().is_some()
    }

    /// Stable machine-readable outcome code.
    pub fn code(&self) -> &'static str {
        match self {
            CommandOutcome::Rejected { .. } => "rejected",
            CommandOutcome::AuthorityOutcomeUnknown { .. } => "authority_outcome_unknown",
            CommandOutcome::CommittedApplied { .. } => "committed_applied",
            CommandOutcome::CommittedPending { .. } => "committed_pending",
        }
    }

    /// Stable error-envelope code of this outcome when reported as an
    /// error: `command_too_large` for an over-limit rejection,
    /// `command_rejected` for any other rejection, otherwise [`Self::code`].
    pub fn error_code(&self) -> &'static str {
        match self {
            CommandOutcome::Rejected { rejection }
                if rejection.reason == RejectReason::CommandTooLarge =>
            {
                "command_too_large"
            }
            CommandOutcome::Rejected { .. } => "command_rejected",
            other => other.code(),
        }
    }
}

/// A held command-wide writer/maintenance lease. Dropping it releases the
/// lock. Publication and resolution require the journal's active lease.
pub struct WriterLease {
    journal_id: String,
    token: u64,
    _guard: Box<dyn std::any::Any + Send>,
}

impl std::fmt::Debug for WriterLease {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WriterLease")
            .field("journal_id", &self.journal_id)
            .field("token", &self.token)
            .finish()
    }
}

impl WriterLease {
    /// For implementations: wrap a lock guard.
    pub fn new(
        journal_id: impl Into<String>,
        token: u64,
        guard: Box<dyn std::any::Any + Send>,
    ) -> Self {
        WriterLease {
            journal_id: journal_id.into(),
            token,
            _guard: guard,
        }
    }

    /// Journal the lease belongs to.
    pub fn journal_id(&self) -> &str {
        &self.journal_id
    }

    /// Lease token (unique per acquisition within a journal handle).
    pub fn token(&self) -> u64 {
        self.token
    }
}

/// The command-wide authority. See the module docs.
pub trait CommandJournal {
    /// The journal identity.
    fn identity(&self) -> Result<JournalIdentity>;

    /// The current validated authoritative head. Never falls back to an
    /// older valid prefix: a damaged chain is an error.
    fn head(&self) -> Result<HeadId>;

    /// Acquire the command-wide writer/maintenance lease, waiting at most
    /// `wait` (bounded; busy is an error, not a queue).
    fn acquire_writer(&self, wait: Duration) -> Result<WriterLease>;

    /// The validated envelope published at `head` (which must be on the
    /// authoritative chain).
    fn envelope(&self, head: &HeadId) -> Result<CommandEnvelope>;

    /// The validated chain genesis..=head, in order.
    fn history(&self) -> Result<Vec<(HeadId, CommandEnvelope)>>;

    /// The receipt of the command published with request `key`, if any.
    fn receipt_for_request(&self, key: &str) -> Result<Option<CommandReceipt>>;

    /// The receipt of command `command_id`, if published.
    fn receipt_for_command(&self, command_id: &str) -> Result<Option<CommandReceipt>>;

    /// Publish `envelope` iff the authority head is `expected`.
    fn publish(
        &self,
        lease: &WriterLease,
        expected: &HeadId,
        envelope: &CommandEnvelope,
    ) -> PublishOutcome;

    /// Resolve an unknown publication under the lease.
    fn resolve(&self, lease: &WriterLease, unknown: &UnknownPublication) -> Resolution;
}

/// What admission decided for a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Admission {
    /// A new command: build its envelope against `parent`.
    Fresh {
        /// Current authoritative head.
        parent: HeadId,
        /// Its envelope (clock state for the new command).
        parent_envelope: Box<CommandEnvelope>,
    },
    /// Exact retry: return the frozen original receipt; do not execute.
    Replay(CommandReceipt),
    /// Same key, different canonical digest.
    Conflict {
        /// The original receipt.
        existing: CommandReceipt,
    },
    /// The native applied head is not the journal head: catch up first.
    Blocked {
        /// Journal head.
        journal: HeadId,
        /// Native applied head.
        applied: Option<HeadId>,
    },
}

/// Admit a request under `lease`. `applied` is the native applied head
/// (for a journal without a native graph, pass the journal head).
pub fn admit<J: CommandJournal + ?Sized>(
    journal: &J,
    lease: &WriterLease,
    applied: Option<&HeadId>,
    request: Option<&RequestIdentity>,
) -> Result<Admission> {
    let identity = journal.identity()?;
    if lease.journal_id() != identity.journal_id {
        return Err(Error::Conflict(
            "writer lease belongs to another journal".into(),
        ));
    }
    if let Some(req) = request
        && let Some(existing) = journal.receipt_for_request(&req.key)?
    {
        let same = existing
            .request
            .as_ref()
            .is_some_and(|r| r.digest_version == req.digest_version && r.digest == req.digest);
        return Ok(if same {
            Admission::Replay(existing)
        } else {
            Admission::Conflict { existing }
        });
    }
    let head = journal.head()?;
    if applied != Some(&head) {
        return Ok(Admission::Blocked {
            journal: head,
            applied: applied.cloned(),
        });
    }
    let parent_envelope = Box::new(journal.envelope(&head)?);
    Ok(Admission::Fresh {
        parent: head,
        parent_envelope,
    })
}

/// Validate a complete chain (genesis first). Shared by implementations and
/// independent oracles. Also checks command-id and request-key uniqueness.
pub fn validate_chain(
    identity: &JournalIdentity,
    chain: &[(HeadId, CommandEnvelope)],
) -> Result<()> {
    let Some((g_head, genesis)) = chain.first() else {
        return Err(Error::Wal("command journal chain is empty".into()));
    };
    if g_head.sequence != 0 {
        return Err(invalid("chain does not start at genesis"));
    }
    validate_genesis(genesis, identity)?;
    let mut commands = BTreeSet::new();
    let mut keys = BTreeSet::new();
    commands.insert(genesis.command_id.clone());
    for w in chain.windows(2) {
        let (ph, pe) = &w[0];
        let (h, e) = &w[1];
        validate_successor(ph, pe, e)?;
        if h.sequence != e.sequence {
            return Err(invalid(format!(
                "root sequence {} != envelope {}",
                h.sequence, e.sequence
            )));
        }
        if !commands.insert(e.command_id.clone()) {
            return Err(invalid(format!(
                "command id {} published twice",
                e.command_id
            )));
        }
        if let Some(r) = &e.request
            && !keys.insert(r.key.clone())
        {
            return Err(invalid(format!("request key {} published twice", r.key)));
        }
    }
    Ok(())
}

/// Faults the volatile journal can inject (for outcome-classification
/// tests; the durable journal has its own barrier-level injector).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryFault {
    /// Fail during preparation: nothing published (→ Rejected).
    FailPreparation,
    /// Publish, then fail before confirming (→ Unknown; resolves to
    /// Committed).
    PublishThenFail,
    /// Fail at the replacement step without publishing (→ Unknown;
    /// resolves to NotPublished).
    FailAtReplacement,
    /// Make the next resolution fail as well (→ StillUnknown).
    FailResolution,
}

#[derive(Default)]
struct MemoryState {
    chain: Vec<(HeadId, CommandEnvelope)>,
    faults: Vec<MemoryFault>,
    lease_seq: u64,
}

/// Volatile in-memory command journal. Same protocol and validation as the
/// durable journal; **no durability**: contents vanish with the process.
#[derive(Clone)]
pub struct MemoryCommandJournal {
    identity: JournalIdentity,
    state: Arc<Mutex<MemoryState>>,
    lease: Arc<Mutex<Option<u64>>>,
}

impl std::fmt::Debug for MemoryCommandJournal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemoryCommandJournal")
            .field("journal_id", &self.identity.journal_id)
            .finish()
    }
}

struct MemoryLeaseGuard(Arc<Mutex<Option<u64>>>);

impl Drop for MemoryLeaseGuard {
    fn drop(&mut self) {
        if let Ok(mut l) = self.0.lock() {
            *l = None;
        }
    }
}

fn root_id(env: &CommandEnvelope) -> String {
    // Content-addressed like a Git root: digest of the envelope and parent.
    let bytes = serde_json::to_vec(env).expect("envelope serializes");
    hex::encode(Sha256::digest(bytes))
}

impl MemoryCommandJournal {
    /// A new volatile journal with its genesis root.
    pub fn new(identity: JournalIdentity, replica: ReplicaId, at_ms: i64) -> Result<Self> {
        identity.check_supported()?;
        let genesis = CommandEnvelope::genesis(identity.clone(), replica, at_ms);
        let head = HeadId {
            sequence: 0,
            id: root_id(&genesis),
        };
        Ok(MemoryCommandJournal {
            identity,
            state: Arc::new(Mutex::new(MemoryState {
                chain: vec![(head, genesis)],
                ..Default::default()
            })),
            lease: Arc::new(Mutex::new(None)),
        })
    }

    /// Queue a fault for the next publication/resolution.
    pub fn inject(&self, fault: MemoryFault) {
        self.state.lock().expect("journal state").faults.push(fault);
    }

    fn take_fault(&self, pred: impl Fn(MemoryFault) -> bool) -> Option<MemoryFault> {
        let mut st = self.state.lock().expect("journal state");
        let pos = st.faults.iter().position(|f| pred(*f))?;
        Some(st.faults.remove(pos))
    }

    fn check_lease(&self, lease: &WriterLease) -> std::result::Result<(), Rejection> {
        let active = *self.lease.lock().expect("lease");
        if lease.journal_id() != self.identity.journal_id || active != Some(lease.token()) {
            return Err(Rejection {
                reason: RejectReason::LeaseMismatch,
                detail: "lease is not the active writer lease of this journal".into(),
            });
        }
        Ok(())
    }

    fn find(&self, pred: impl Fn(&CommandEnvelope) -> bool) -> Option<CommandReceipt> {
        let st = self.state.lock().expect("journal state");
        st.chain
            .iter()
            .find(|(_, e)| pred(e))
            .map(|(h, e)| e.receipt(h.clone()))
    }
}

impl CommandJournal for MemoryCommandJournal {
    fn identity(&self) -> Result<JournalIdentity> {
        Ok(self.identity.clone())
    }

    fn head(&self) -> Result<HeadId> {
        let st = self.state.lock().expect("journal state");
        Ok(st.chain.last().expect("genesis").0.clone())
    }

    fn acquire_writer(&self, wait: Duration) -> Result<WriterLease> {
        let deadline = Instant::now() + wait;
        loop {
            {
                let mut l = self.lease.lock().expect("lease");
                if l.is_none() {
                    let token = {
                        let mut st = self.state.lock().expect("journal state");
                        st.lease_seq += 1;
                        st.lease_seq
                    };
                    *l = Some(token);
                    return Ok(WriterLease::new(
                        self.identity.journal_id.clone(),
                        token,
                        Box::new(MemoryLeaseGuard(self.lease.clone())),
                    ));
                }
            }
            if Instant::now() >= deadline {
                return Err(Error::DbBusy("command journal writer lease is held".into()));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn envelope(&self, head: &HeadId) -> Result<CommandEnvelope> {
        let st = self.state.lock().expect("journal state");
        st.chain
            .get(head.sequence as usize)
            .filter(|(h, _)| h == head)
            .map(|(_, e)| e.clone())
            .ok_or_else(|| {
                Error::NotFound(format!("root {} is not on the authority chain", head.id))
            })
    }

    fn history(&self) -> Result<Vec<(HeadId, CommandEnvelope)>> {
        let chain = self.state.lock().expect("journal state").chain.clone();
        validate_chain(&self.identity, &chain)?;
        Ok(chain)
    }

    fn receipt_for_request(&self, key: &str) -> Result<Option<CommandReceipt>> {
        Ok(self.find(|e| e.request.as_ref().is_some_and(|r| r.key == key)))
    }

    fn receipt_for_command(&self, command_id: &str) -> Result<Option<CommandReceipt>> {
        Ok(self.find(|e| e.command_id == command_id))
    }

    fn publish(
        &self,
        lease: &WriterLease,
        expected: &HeadId,
        envelope: &CommandEnvelope,
    ) -> PublishOutcome {
        if let Err(r) = self.check_lease(lease) {
            return PublishOutcome::Rejected(r);
        }
        let candidate = root_id(envelope);
        let unknown = |stage: &str, detail: &str| UnknownPublication {
            journal_id: self.identity.journal_id.clone(),
            command_id: envelope.command_id.clone(),
            sequence: envelope.sequence,
            expected_parent: expected.clone(),
            candidate: candidate.clone(),
            stage: stage.into(),
            detail: detail.into(),
        };
        let reject =
            |reason, detail: String| PublishOutcome::Rejected(Rejection { reason, detail });
        let (head, parent_env) = {
            let st = self.state.lock().expect("journal state");
            st.chain.last().cloned().expect("genesis")
        };
        if &head != expected {
            return reject(
                RejectReason::StaleParent,
                format!(
                    "authority head is {}, expected {}",
                    head.sequence, expected.sequence
                ),
            );
        }
        if let Err(e) = validate_successor(&head, &parent_env, envelope) {
            return reject(RejectReason::InvalidEnvelope, e.to_string());
        }
        if self.find(|e| e.command_id == envelope.command_id).is_some()
            || envelope.request.as_ref().is_some_and(|r| {
                self.find(|e| e.request.as_ref().is_some_and(|x| x.key == r.key))
                    .is_some()
            })
        {
            return reject(
                RejectReason::InvalidEnvelope,
                "command id or request key already published".into(),
            );
        }
        if self
            .take_fault(|f| f == MemoryFault::FailPreparation)
            .is_some()
        {
            return reject(
                RejectReason::Preparation,
                "injected preparation failure".into(),
            );
        }
        if self
            .take_fault(|f| f == MemoryFault::FailAtReplacement)
            .is_some()
        {
            return PublishOutcome::Unknown(unknown("replace", "injected replacement failure"));
        }
        let new_head = HeadId {
            sequence: envelope.sequence,
            id: candidate.clone(),
        };
        self.state
            .lock()
            .expect("journal state")
            .chain
            .push((new_head.clone(), envelope.clone()));
        if self
            .take_fault(|f| f == MemoryFault::PublishThenFail)
            .is_some()
        {
            return PublishOutcome::Unknown(unknown(
                "confirm",
                "injected post-publication failure",
            ));
        }
        PublishOutcome::Committed(envelope.receipt(new_head))
    }

    fn resolve(&self, lease: &WriterLease, unknown: &UnknownPublication) -> Resolution {
        if self.check_lease(lease).is_err() {
            return Resolution::StillUnknown(unknown.clone());
        }
        if self
            .take_fault(|f| f == MemoryFault::FailResolution)
            .is_some()
        {
            let mut u = unknown.clone();
            u.detail = "injected resolution failure".into();
            return Resolution::StillUnknown(u);
        }
        match self.find(|e| e.command_id == unknown.command_id) {
            Some(r) => Resolution::Committed(r),
            // The lease is held: nobody else can publish the candidate, and
            // the volatile journal has no prepared state to promote.
            None => Resolution::NotPublished,
        }
    }
}
