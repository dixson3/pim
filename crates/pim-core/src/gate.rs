//! Gates: nodes that hold back the work they `block` until a set of
//! conditions is met.
//!
//! # Data model (all stored as ordinary node props; no new ops)
//!
//! A gate is any node carrying a [`GATE_PROP`] (`"gate"`) property whose
//! value is a serialized [`GateSpec`]:
//!
//! ```json
//! {"composition": {"mode": "n_of_m", "n": 2},
//!  "conditions": [
//!    {"id": "alice", "kind": "human", "approver": "alice"},
//!    {"id": "build", "kind": "command", "command": "cargo build"},
//!    {"id": "cool-off", "kind": "timer", "after_ms": 3600000},
//!    {"id": "ci", "kind": "external", "await_id": "gh-run-123"}]}
//! ```
//!
//! * [`GateKind`] — `human`, `command`, `timer`, `external`.
//! * [`Composition`] — `all`, `any`, `n_of_m { n }` over the conditions.
//!
//! The outcome of a condition is recorded as a `Set` of the prop
//! `"gate_result:<condition id>"` ([`result_field`]) to a serialized
//! [`GateResult`]. One field per condition means concurrent resolutions of
//! different conditions on different replicas never overwrite each other;
//! repeated outcomes for the same condition are last-writer-wins (a command
//! that failed and is re-run successfully passes). A human pass additionally
//! appends an [`Op::GateResolve`] so [`Node::gate_resolved_by`] records the
//! approver.
//!
//! # Satisfaction
//!
//! * `human` / `external`: the latest recorded result is `pass`.
//! * `command`: the latest recorded run exited with status 0. Runs are
//!   executed by a [`CommandRunner`] ([`ShellRunner`] by default) via
//!   [`run_commands`]; the exit code alone decides pass/fail.
//! * `timer`: `now_ms >= deadline`, where the deadline is `until_ms`, or
//!   `created_at + after_ms`. Nothing is recorded; time decides.
//!
//! # Closing
//!
//! [`resolve`] and [`run_commands`] always record the outcome first (in its
//! own transaction). Only if the composition then holds is the gate closed
//! (`Close`; if an attached [`AppSpec`](crate::AppSpec) forbids `closed` for
//! the gate kind, `Set status = "resolved"` is tried instead). **A failing
//! outcome never closes a gate**: no close is attempted unless
//! [`GateState::satisfied`] is true.
//!
//! # Readiness contract
//!
//! Readiness code should treat a blocking node `b` as no longer blocking when
//! `b` is closed or `gate_satisfied(b, now_ms)` is true. [`gate_satisfied`]
//! is pure (no I/O, no clock read: the caller passes `now_ms`, e.g.
//! [`now_ms`]) and never errors; a malformed spec is simply unsatisfied.
//!
//! Nothing in this module writes to stdout/stderr; [`ShellRunner`] captures
//! the child's output.

use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::command::CommandStore;
use crate::ids::{ActorId, Namespace, NodeId};
use crate::model::{Node, Op, Props};
use crate::store::Mutation;
use crate::{Error, Result};

/// Node prop holding the serialized [`GateSpec`].
pub const GATE_PROP: &str = "gate";
/// Prefix of the per-condition result props (`gate_result:<id>`).
pub const GATE_RESULT_PREFIX: &str = "gate_result:";
/// Conventional node kind for gates (any kind may carry a [`GATE_PROP`]).
pub const GATE_KIND: &str = "gate";
/// Status prop value used when a spec forbids `closed` for gates.
pub const STATUS_RESOLVED: &str = "resolved";

/// The prop name recording the outcome of condition `id`.
pub fn result_field(id: &str) -> String {
    format!("{GATE_RESULT_PREFIX}{id}")
}

/// Current wall-clock time in unix milliseconds.
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// What a gate condition waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateKind {
    /// A person approves (optionally a specific `approver`).
    Human,
    /// A shell command; passes iff it exits 0.
    Command,
    /// A point in time.
    Timer,
    /// An outside system reports back (identified by `await_id`).
    External,
}

impl GateKind {
    /// All kinds.
    pub const ALL: [GateKind; 4] = [
        GateKind::Human,
        GateKind::Command,
        GateKind::Timer,
        GateKind::External,
    ];

    /// The lowercase name.
    pub fn as_str(self) -> &'static str {
        match self {
            GateKind::Human => "human",
            GateKind::Command => "command",
            GateKind::Timer => "timer",
            GateKind::External => "external",
        }
    }

    /// True for kinds resolved by an explicit report ([`resolve`]).
    pub fn is_reportable(self) -> bool {
        matches!(self, GateKind::Human | GateKind::External)
    }
}

impl fmt::Display for GateKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for GateKind {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        GateKind::ALL
            .into_iter()
            .find(|k| k.as_str() == s)
            .ok_or_else(|| {
                Error::InvalidArgs(format!(
                    "unknown gate kind {s:?} (expected human, command, timer or external)"
                ))
            })
    }
}

/// How condition outcomes combine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum Composition {
    /// Every condition must pass.
    All,
    /// At least one condition must pass.
    Any,
    /// At least `n` conditions must pass.
    NOfM {
        /// Required passes, `1..=conditions.len()`.
        n: usize,
    },
}

impl Composition {
    /// Number of passing conditions required out of `total`.
    pub fn required(self, total: usize) -> usize {
        match self {
            Composition::All => total,
            Composition::Any => total.min(1),
            Composition::NOfM { n } => n,
        }
    }

    /// True if `passed` of `total` conditions satisfy the composition.
    pub fn holds(self, passed: usize, total: usize) -> bool {
        total > 0 && passed >= self.required(total)
    }
}

impl FromStr for Composition {
    type Err = Error;

    /// `all`, `any`, or `<n>-of-<m>` / `n_of_m:<n>` / a bare `<n>`.
    fn from_str(s: &str) -> Result<Self> {
        let bad = || Error::InvalidArgs(format!("invalid gate composition {s:?}"));
        match s {
            "all" => Ok(Composition::All),
            "any" => Ok(Composition::Any),
            _ => {
                let n = s
                    .strip_prefix("n_of_m:")
                    .or_else(|| s.split_once("-of-").map(|(n, _)| n))
                    .unwrap_or(s);
                n.parse()
                    .map(|n| Composition::NOfM { n })
                    .map_err(|_| bad())
            }
        }
    }
}

/// One condition of a gate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Condition {
    /// Identifier, unique within the gate.
    pub id: String,
    /// What the condition waits for.
    pub kind: GateKind,
    /// `command`: the shell command to run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// `timer`: absolute deadline, unix ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until_ms: Option<i64>,
    /// `timer`: deadline relative to the gate's `created_at`, ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_ms: Option<i64>,
    /// `external`: identifier of the awaited outside event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub await_id: Option<String>,
    /// `human`: the only actor allowed to resolve this condition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approver: Option<String>,
}

impl Condition {
    fn bare(id: impl Into<String>, kind: GateKind) -> Self {
        Condition {
            id: id.into(),
            kind,
            command: None,
            until_ms: None,
            after_ms: None,
            await_id: None,
            approver: None,
        }
    }

    /// A human condition anyone may resolve.
    pub fn human(id: impl Into<String>) -> Self {
        Self::bare(id, GateKind::Human)
    }

    /// A human condition only `approver` may resolve (id = approver).
    pub fn approver(approver: impl Into<String>) -> Self {
        let a = approver.into();
        let mut c = Self::bare(a.clone(), GateKind::Human);
        c.approver = Some(a);
        c
    }

    /// A command condition.
    pub fn command(id: impl Into<String>, command: impl Into<String>) -> Self {
        let mut c = Self::bare(id, GateKind::Command);
        c.command = Some(command.into());
        c
    }

    /// A timer that elapses at the absolute time `until_ms`.
    pub fn timer_until(id: impl Into<String>, until_ms: i64) -> Self {
        let mut c = Self::bare(id, GateKind::Timer);
        c.until_ms = Some(until_ms);
        c
    }

    /// A timer that elapses `after_ms` after the gate is created.
    pub fn timer_after(id: impl Into<String>, after_ms: i64) -> Self {
        let mut c = Self::bare(id, GateKind::Timer);
        c.after_ms = Some(after_ms);
        c
    }

    /// An external condition awaiting `await_id`.
    pub fn external(id: impl Into<String>, await_id: impl Into<String>) -> Self {
        let mut c = Self::bare(id, GateKind::External);
        c.await_id = Some(await_id.into());
        c
    }

    /// Timer deadline for a gate created at `created_at`.
    pub fn deadline(&self, created_at: i64) -> Option<i64> {
        self.until_ms
            .or_else(|| self.after_ms.map(|a| created_at.saturating_add(a)))
    }

    fn validate(&self) -> Result<()> {
        let bad = |m: &str| {
            Err(Error::InvalidArgs(format!(
                "gate condition {:?}: {m}",
                self.id
            )))
        };
        if self.id.is_empty() {
            return Err(Error::InvalidArgs(
                "gate condition id must not be empty".into(),
            ));
        }
        match self.kind {
            GateKind::Command if self.command.as_deref().is_none_or(str::is_empty) => {
                bad("command condition requires a command")
            }
            GateKind::Timer if self.until_ms.is_none() && self.after_ms.is_none() => {
                bad("timer condition requires until_ms or after_ms")
            }
            _ => Ok(()),
        }
    }
}

/// A gate's full definition: conditions plus how they compose.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateSpec {
    /// How condition outcomes combine.
    pub composition: Composition,
    /// The conditions.
    pub conditions: Vec<Condition>,
}

impl GateSpec {
    /// A gate over `conditions` combined by `composition`.
    pub fn new(composition: Composition, conditions: Vec<Condition>) -> Self {
        GateSpec {
            composition,
            conditions,
        }
    }

    /// A single-condition gate.
    pub fn single(condition: Condition) -> Self {
        Self::new(Composition::All, vec![condition])
    }

    /// Check structure: at least one condition, unique non-empty ids,
    /// kind-specific fields present, `n` in `1..=m`.
    pub fn validate(&self) -> Result<()> {
        if self.conditions.is_empty() {
            return Err(Error::InvalidArgs(
                "gate requires at least one condition".into(),
            ));
        }
        let mut seen = BTreeSet::new();
        for c in &self.conditions {
            c.validate()?;
            if !seen.insert(c.id.as_str()) {
                return Err(Error::InvalidArgs(format!(
                    "duplicate gate condition id {:?}",
                    c.id
                )));
            }
        }
        if let Composition::NOfM { n } = self.composition
            && (n == 0 || n > self.conditions.len())
        {
            return Err(Error::InvalidArgs(format!(
                "n_of_m: n = {n} must be in 1..={}",
                self.conditions.len()
            )));
        }
        Ok(())
    }

    /// The spec as a prop value.
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).expect("gate spec is serializable")
    }

    /// Read the spec from a node's [`GATE_PROP`]. `Ok(None)` if the node is
    /// not a gate; `Err` if the prop is malformed or invalid.
    pub fn from_node(node: &Node) -> Result<Option<GateSpec>> {
        let Some(v) = node.props.get(GATE_PROP) else {
            return Ok(None);
        };
        let spec: GateSpec = serde_json::from_value(v.clone()).map_err(|e| {
            Error::InvalidArgs(format!(
                "node {}: malformed gate spec: {e}",
                node.id.short()
            ))
        })?;
        spec.validate()?;
        Ok(Some(spec))
    }

    /// The condition with id `id`.
    pub fn condition(&self, id: &str) -> Option<&Condition> {
        self.conditions.iter().find(|c| c.id == id)
    }
}

/// Parse a duration such as `90s`, `30m`, `2h`, `1d`, `500ms` or a bare
/// number of seconds into milliseconds.
pub fn parse_duration_ms(s: &str) -> Result<i64> {
    let s = s.trim();
    let bad = || Error::InvalidArgs(format!("invalid duration {s:?}"));
    let split = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    let (num, unit) = s.split_at(split);
    let n: i64 = num.parse().map_err(|_| bad())?;
    let mult = match unit {
        "ms" => 1,
        "" | "s" => 1_000,
        "m" => 60_000,
        "h" => 3_600_000,
        "d" => 86_400_000,
        _ => return Err(bad()),
    };
    n.checked_mul(mult).ok_or_else(bad)
}

/// Recorded outcome of one condition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The condition is met.
    Pass,
    /// The condition was checked and is not met (rejection / non-zero exit).
    Fail,
}

/// A recorded condition result (value of a `gate_result:<id>` prop).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateResult {
    /// Pass or fail.
    pub outcome: Outcome,
    /// Who reported / ran it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<ActorId>,
    /// `command`: the exit code (`None` if killed by a signal or not spawned).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    /// Free-form note (reason, truncated stderr, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl GateResult {
    /// Read the recorded result for condition `id` from `node`, if any.
    pub fn from_node(node: &Node, id: &str) -> Option<GateResult> {
        node.props
            .get(&result_field(id))
            .and_then(|v| serde_json::from_value(v.clone()).ok())
    }
}

/// Evaluated state of one condition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ConditionState {
    /// Condition id.
    pub id: String,
    /// Condition kind.
    pub kind: GateKind,
    /// True if the condition currently counts as passed.
    pub satisfied: bool,
    /// Latest recorded result, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<GateResult>,
    /// `timer`: the deadline (unix ms).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deadline_ms: Option<i64>,
}

/// Evaluated state of a gate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GateState {
    /// The gate node.
    pub gate: NodeId,
    /// True if the node is closed (or its status prop is `resolved`).
    pub closed: bool,
    /// True if closed or the composition holds.
    pub satisfied: bool,
    /// The composition.
    pub composition: Composition,
    /// Passing conditions required.
    pub required: usize,
    /// Conditions currently passing.
    pub passed: usize,
    /// Per-condition detail, in spec order.
    pub conditions: Vec<ConditionState>,
}

fn node_is_resolved(node: &Node) -> bool {
    !node.is_open() || node.props.get("status").and_then(Value::as_str) == Some(STATUS_RESOLVED)
}

/// True if `node` carries a [`GATE_PROP`].
pub fn is_gate(node: &Node) -> bool {
    node.props.contains_key(GATE_PROP)
}

/// Evaluate a gate node at time `now_ms`. Errors if `node` is not a gate
/// or its spec is malformed.
pub fn gate_state(node: &Node, now_ms: i64) -> Result<GateState> {
    let spec = GateSpec::from_node(node)?
        .ok_or_else(|| Error::InvalidArgs(format!("node {} is not a gate", node.id.short())))?;
    let conditions: Vec<ConditionState> = spec
        .conditions
        .iter()
        .map(|c| {
            let result = GateResult::from_node(node, &c.id);
            let deadline_ms = match c.kind {
                GateKind::Timer => c.deadline(node.created_at),
                _ => None,
            };
            let satisfied = match c.kind {
                GateKind::Timer => deadline_ms.is_some_and(|d| now_ms >= d),
                GateKind::Command => result
                    .as_ref()
                    .is_some_and(|r| r.outcome == Outcome::Pass && r.exit_code == Some(0)),
                GateKind::Human | GateKind::External => {
                    result.as_ref().is_some_and(|r| r.outcome == Outcome::Pass)
                }
            };
            ConditionState {
                id: c.id.clone(),
                kind: c.kind,
                satisfied,
                result,
                deadline_ms,
            }
        })
        .collect();
    let passed = conditions.iter().filter(|c| c.satisfied).count();
    let total = conditions.len();
    let closed = node_is_resolved(node);
    Ok(GateState {
        gate: node.id,
        closed,
        satisfied: closed || spec.composition.holds(passed, total),
        composition: spec.composition,
        required: spec.composition.required(total),
        passed,
        conditions,
    })
}

/// True if the gate `node` no longer holds anything back at `now_ms`: it is
/// closed / resolved, or its composition holds. Non-gate open nodes and
/// malformed specs are `false`. Pure and infallible; see the module docs
/// for the readiness contract.
pub fn gate_satisfied(node: &Node, now_ms: i64) -> bool {
    if node_is_resolved(node) {
        return true;
    }
    gate_state(node, now_ms).is_ok_and(|s| s.satisfied)
}

/// A `Create` mutation for a gate node of kind [`GATE_KIND`] with `spec`
/// stored in [`GATE_PROP`] alongside `props`.
pub fn create_gate(spec: &GateSpec, mut props: Props) -> Result<Mutation> {
    spec.validate()?;
    props.insert(GATE_PROP.to_string(), spec.to_value());
    Ok(Mutation::create(GATE_KIND, props))
}

/// Result of running one command condition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandOutcome {
    /// Exit status code; `None` if the process could not be spawned or was
    /// killed by a signal.
    pub exit_code: Option<i32>,
    /// Captured stdout.
    pub stdout: String,
    /// Captured stderr (or the spawn error).
    pub stderr: String,
}

impl CommandOutcome {
    /// Pass iff the exit code is exactly 0.
    pub fn passed(&self) -> bool {
        self.exit_code == Some(0)
    }
}

/// Executes command-gate commands. Implementations must not write to the
/// caller's stdout/stderr.
pub trait CommandRunner {
    /// Run `command` to completion.
    fn run(&self, command: &str) -> CommandOutcome;

    /// Run `command` to completion in `cwd` (`None`: the runner's own
    /// choice). A caller that has a per-call working directory, such as
    /// the `gate.resolve` builtin's `cwd` argument, calls this method. The
    /// default ignores `cwd` and calls [`CommandRunner::run`], so an
    /// implementor that defines only `run` keeps compiling and behaving as
    /// before.
    fn run_in(&self, command: &str, cwd: Option<&Path>) -> CommandOutcome {
        let _ = cwd;
        self.run(command)
    }
}

/// One command condition that a gate-command policy did not let run: the
/// condition id, the command text and the working directory the command
/// would have used.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PendingCommand {
    /// Condition id.
    pub condition: String,
    /// The command text, as the gate defines it.
    pub command: String,
    /// Working directory the command would have run in, as an absolute
    /// path.
    pub cwd: String,
}

/// A refused request to run gate commands ([`crate::Error::GateCommandRefused`]):
/// the gate and every command condition that would have run. Nothing was
/// spawned and nothing was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandRefusal {
    /// The gate node.
    pub gate: NodeId,
    /// The gate's alias, when the node carries one (its `pim-alias:` label
    /// without the prefix).
    pub alias: Option<String>,
    /// The command conditions that would have run, in definition order.
    pub commands: Vec<PendingCommand>,
}

/// Runs commands with `sh -c` (`cmd /C` on Windows), capturing output.
#[derive(Clone, Debug, Default)]
pub struct ShellRunner {
    /// Working directory; inherited when `None`.
    pub cwd: Option<PathBuf>,
}

impl CommandRunner for ShellRunner {
    fn run(&self, command: &str) -> CommandOutcome {
        self.run_in(command, None)
    }

    /// Runs in `cwd` when given, else in [`ShellRunner::cwd`].
    fn run_in(&self, command: &str, cwd: Option<&Path>) -> CommandOutcome {
        let mut cmd = if cfg!(windows) {
            let mut c = Command::new("cmd");
            c.arg("/C").arg(command);
            c
        } else {
            let mut c = Command::new("sh");
            c.arg("-c").arg(command);
            c
        };
        cmd.stdin(Stdio::null());
        if let Some(dir) = cwd.or(self.cwd.as_deref()) {
            cmd.current_dir(dir);
        }
        match cmd.output() {
            Ok(out) => CommandOutcome {
                exit_code: out.status.code(),
                stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            },
            Err(e) => CommandOutcome {
                exit_code: None,
                stdout: String::new(),
                stderr: format!("failed to spawn {command:?}: {e}"),
            },
        }
    }
}

/// What [`resolve`] / [`run_commands`] did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ResolveReport {
    /// Results recorded by this call, `(condition id, result)`.
    pub recorded: Vec<(String, GateResult)>,
    /// True if this call closed (or marked resolved) the gate.
    pub closed_now: bool,
    /// Gate state after the call.
    pub state: GateState,
}

const DETAIL_MAX: usize = 500;

fn truncate(s: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let mut end = s.len().min(DETAIL_MAX);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    Some(s[..end].to_string())
}

fn open_gate<S: CommandStore>(store: &S, gate: &NodeId) -> Result<(Node, GateSpec)> {
    let node = store
        .node(gate)?
        .ok_or_else(|| Error::NotFound(format!("node {}", gate.short())))?;
    let spec = GateSpec::from_node(&node)?
        .ok_or_else(|| Error::InvalidArgs(format!("node {} is not a gate", gate.short())))?;
    if node_is_resolved(&node) {
        return Err(Error::Conflict(format!(
            "gate {} is already resolved",
            gate.short()
        )));
    }
    Ok((node, spec))
}

fn record_mutation(gate: NodeId, id: &str, result: &GateResult) -> Mutation {
    let m = Mutation::on(
        gate,
        Op::Set {
            field: result_field(id),
            value: serde_json::to_value(result).expect("gate result is serializable"),
        },
    );
    match &result.by {
        Some(by) => m.by(by.clone()),
        None => m,
    }
}

/// Record results, then close the gate iff its composition holds.
fn record_and_maybe_close<S: CommandStore>(
    store: &mut S,
    ns: &Namespace,
    gate: NodeId,
    by: &ActorId,
    mut muts: Vec<Mutation>,
    recorded: Vec<(String, GateResult)>,
    now: i64,
) -> Result<ResolveReport> {
    if !muts.is_empty() {
        store.apply(ns, std::mem::take(&mut muts))?;
    }
    let node = store
        .node(&gate)?
        .ok_or_else(|| Error::NotFound(format!("node {}", gate.short())))?;
    let state = gate_state(&node, now)?;
    let mut closed_now = false;
    // Never close on failure: only a satisfied composition closes the gate.
    if state.satisfied && !state.closed {
        let reason = format!(
            "gate satisfied: {} of {} conditions passed",
            state.passed,
            state.conditions.len()
        );
        let close: Vec<Mutation> = crate::AppSpec::close_ops(&node, Some(reason))
            .into_iter()
            .map(|op| Mutation::on(gate, op).by(by.clone()))
            .collect();
        closed_now = match store.apply(ns, close) {
            Ok(_) => true,
            Err(Error::AppSpecViolation { .. }) => {
                let set = Mutation::on(
                    gate,
                    Op::Set {
                        field: "status".into(),
                        value: Value::String(STATUS_RESOLVED.into()),
                    },
                )
                .by(by.clone());
                match store.apply(ns, vec![set]) {
                    Ok(_) => true,
                    Err(Error::AppSpecViolation { .. }) => false,
                    Err(e) => return Err(e),
                }
            }
            Err(e) => return Err(e),
        };
    }
    let node = store
        .node(&gate)?
        .ok_or_else(|| Error::NotFound(format!("node {}", gate.short())))?;
    Ok(ResolveReport {
        recorded,
        closed_now,
        state: gate_state(&node, now)?,
    })
}

/// Report the outcome of a `human` or `external` condition on `gate`.
///
/// `condition` may be omitted when exactly one unpassed reportable condition
/// is eligible for `by` (a `human` condition with an `approver` is eligible
/// only for that actor). `command` and `timer` conditions cannot be reported
/// (they are judged by exit code / time) and yield [`Error::InvalidArgs`].
/// The result is recorded; the gate closes only if the composition then
/// holds — a [`Outcome::Fail`] never closes it.
pub fn resolve<S: CommandStore>(
    store: &mut S,
    ns: &Namespace,
    gate: NodeId,
    condition: Option<&str>,
    outcome: Outcome,
    by: ActorId,
    detail: Option<String>,
) -> Result<ResolveReport> {
    let (node, spec) = open_gate(store, &gate)?;
    let eligible = |c: &Condition| {
        c.kind.is_reportable() && c.approver.as_deref().is_none_or(|a| a == by.as_str())
    };
    let cond: Condition = match condition {
        Some(id) => spec.condition(id).cloned().ok_or_else(|| {
            Error::NotFound(format!("gate {} has no condition {id:?}", gate.short()))
        })?,
        None => {
            let candidates: Vec<&Condition> = spec
                .conditions
                .iter()
                .filter(|c| eligible(c))
                .filter(|c| {
                    GateResult::from_node(&node, &c.id).is_none_or(|r| r.outcome != Outcome::Pass)
                })
                .collect();
            match candidates.as_slice() {
                [one] => (*one).clone(),
                [] => {
                    return Err(Error::InvalidArgs(format!(
                        "gate {} has no open human/external condition {by} may resolve",
                        gate.short()
                    )));
                }
                many => {
                    let ids: Vec<&str> = many.iter().map(|c| c.id.as_str()).collect();
                    return Err(Error::InvalidArgs(format!(
                        "gate {} has several open conditions ({}); specify one",
                        gate.short(),
                        ids.join(", ")
                    )));
                }
            }
        }
    };
    match cond.kind {
        GateKind::Command => {
            return Err(Error::InvalidArgs(format!(
                "condition {:?} is a command gate; it is judged by exit code (run it)",
                cond.id
            )));
        }
        GateKind::Timer => {
            return Err(Error::InvalidArgs(format!(
                "condition {:?} is a timer gate; it resolves when its deadline passes",
                cond.id
            )));
        }
        GateKind::Human | GateKind::External => {}
    }
    if !eligible(&cond) {
        return Err(Error::InvalidArgs(format!(
            "condition {:?} may only be resolved by {}",
            cond.id,
            cond.approver.as_deref().unwrap_or("its approver")
        )));
    }
    let result = GateResult {
        outcome,
        by: Some(by.clone()),
        exit_code: None,
        detail,
    };
    let mut muts = vec![record_mutation(gate, &cond.id, &result)];
    if outcome == Outcome::Pass && cond.kind == GateKind::Human {
        muts.push(Mutation::on(gate, Op::GateResolve { by: by.clone() }).by(by.clone()));
    }
    let recorded = vec![(cond.id.clone(), result)];
    record_and_maybe_close(store, ns, gate, &by, muts, recorded, now_ms())
}

/// The command conditions [`run_commands`] would run for `gate` and `only`,
/// without running them: every `command` condition that is not already
/// passing with exit code 0, or only `only` when given (run even when it
/// already passed). Returns the errors `run_commands` returns before it
/// runs anything, in the same order: `not_found` for an unknown gate,
/// `invalid_args` for a node that is not a gate, `conflict` for a resolved
/// gate, `not_found` for an unknown `only` and `invalid_args` for an
/// `only` that is not a command condition.
pub fn pending_commands<S: CommandStore>(
    store: &S,
    gate: &NodeId,
    only: Option<&str>,
) -> Result<Vec<Condition>> {
    let (node, spec) = open_gate(store, gate)?;
    Ok(command_targets(&node, &spec, *gate, only)?
        .into_iter()
        .cloned()
        .collect())
}

fn command_targets<'a>(
    node: &Node,
    spec: &'a GateSpec,
    gate: NodeId,
    only: Option<&str>,
) -> Result<Vec<&'a Condition>> {
    Ok(match only {
        Some(id) => {
            let c = spec.condition(id).ok_or_else(|| {
                Error::NotFound(format!("gate {} has no condition {id:?}", gate.short()))
            })?;
            if c.kind != GateKind::Command {
                return Err(Error::InvalidArgs(format!(
                    "condition {id:?} is a {} gate, not a command gate",
                    c.kind
                )));
            }
            vec![c]
        }
        None => spec
            .conditions
            .iter()
            .filter(|c| c.kind == GateKind::Command)
            .filter(|c| {
                GateResult::from_node(node, &c.id)
                    .is_none_or(|r| !(r.outcome == Outcome::Pass && r.exit_code == Some(0)))
            })
            .collect(),
    })
}

/// Run every `command` condition of `gate` that is not already passing
/// (or only `only` when given) through `runner`, record each result
/// (pass iff exit code 0), then close the gate iff the composition holds.
/// A failing command is recorded as [`Outcome::Fail`] and the gate stays
/// open. [`pending_commands`] lists the same conditions without running
/// them.
pub fn run_commands<S: CommandStore>(
    store: &mut S,
    ns: &Namespace,
    gate: NodeId,
    only: Option<&str>,
    runner: &dyn CommandRunner,
    by: ActorId,
) -> Result<ResolveReport> {
    let (node, spec) = open_gate(store, &gate)?;
    let targets = command_targets(&node, &spec, gate, only)?;
    let mut muts = Vec::new();
    let mut recorded = Vec::new();
    for c in targets {
        let command = c.command.as_deref().unwrap_or_default();
        let out = runner.run(command);
        let result = GateResult {
            outcome: if out.passed() {
                Outcome::Pass
            } else {
                Outcome::Fail
            },
            by: Some(by.clone()),
            exit_code: out.exit_code,
            detail: if out.passed() {
                None
            } else {
                truncate(&out.stderr).or_else(|| truncate(&out.stdout))
            },
        };
        muts.push(record_mutation(gate, &c.id, &result));
        recorded.push((c.id.clone(), result));
    }
    record_and_maybe_close(store, ns, gate, &by, muts, recorded, now_ms())
}

/// Re-evaluate `gate` (e.g. after a timer deadline passed) and close it if
/// its composition holds. Records nothing.
pub fn check<S: CommandStore>(
    store: &mut S,
    ns: &Namespace,
    gate: NodeId,
    by: ActorId,
    now: i64,
) -> Result<ResolveReport> {
    open_gate(store, &gate)?;
    record_and_maybe_close(store, ns, gate, &by, Vec::new(), Vec::new(), now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composition_parse_and_holds() {
        assert_eq!("all".parse::<Composition>().unwrap(), Composition::All);
        assert_eq!("any".parse::<Composition>().unwrap(), Composition::Any);
        assert_eq!(
            "2-of-3".parse::<Composition>().unwrap(),
            Composition::NOfM { n: 2 }
        );
        assert!("x".parse::<Composition>().is_err());
        assert!(Composition::All.holds(3, 3));
        assert!(!Composition::All.holds(2, 3));
        assert!(Composition::Any.holds(1, 3));
        assert!(!Composition::Any.holds(0, 3));
        assert!(Composition::NOfM { n: 2 }.holds(2, 3));
        assert!(!Composition::All.holds(0, 0));
    }

    #[test]
    fn gate_kind_roundtrip() {
        for k in GateKind::ALL {
            assert_eq!(k.as_str().parse::<GateKind>().unwrap(), k);
        }
        assert!("auto".parse::<GateKind>().is_err());
    }

    #[test]
    fn spec_json_shape() {
        let spec = GateSpec::new(
            Composition::NOfM { n: 1 },
            vec![Condition::command("build", "true")],
        );
        let v = spec.to_value();
        assert_eq!(v["composition"]["mode"], "n_of_m");
        assert_eq!(v["composition"]["n"], 1);
        assert_eq!(v["conditions"][0]["kind"], "command");
        let back: GateSpec = serde_json::from_value(v).unwrap();
        assert_eq!(back, spec);
    }
}
