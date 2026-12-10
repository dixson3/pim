//! App specs: declarative "memory app" configuration (kinds, label sets,
//! edge types, status transitions) loaded from TOML and enforced at apply
//! time by [`Store::apply`](crate::store::Store::apply) when a spec is
//! attached with [`Store::with_appspec`](crate::store::Store::with_appspec).
//!
//! # TOML format
//!
//! ```toml
//! [app]
//! name = "issue"
//! version = 1
//!
//! [[kinds]]
//! name = "task"
//! required_props = ["title"]          # must be present at Create; may not be unset
//! statuses = ["open", "in_progress", "blocked", "closed"]   # default ["open","closed"]
//! initial_status = "open"             # default: first status
//!
//! [[kinds]]
//! name = "epic"
//!
//! [[kinds]]
//! name = "gate"
//!
//! [[label_sets]]
//! name = "priority"
//! values = ["p0", "p1", "p2", "p3"]
//! exclusive = true                     # at most one label from the set per node
//! applies_to = ["task", "epic"]        # default: all kinds
//!
//! [[edge_types]]
//! name = "blocks"
//! blocking = true                      # participates in readiness + cycle rejection
//! from = ["task", "gate"]              # allowed source kinds; default any
//! to = ["task", "epic"]                # allowed target kinds; default any
//! required_props = ["confidence"]      # edge props required on EdgeAdd
//!
//! [[edge_types]]
//! name = "parent"
//! blocking = true
//! readiness = "parent"                 # dependency (default) | blocker | parent | children
//!
//! [readiness]                          # optional; see `appspec::readiness`
//! actionable_statuses = ["open"]       # default ["open"]
//! done_statuses = ["closed"]           # default ["closed"]
//! gate_kinds = ["gate"]                # gates also unblock when their gate state is satisfied
//! gate_labels = []
//! exclude_kinds = ["gate"]             # never listed as ready
//!
//! [[transitions]]
//! kind = "task"                        # default: all kinds
//! from = "open"
//! to = ["in_progress", "blocked", "closed"]
//! ```
//!
//! # Status model
//!
//! The materializer keeps two status sources: [`Node::status`] (driven only
//! by `Close` / `Reopen`) and the free-form `status` property (driven by
//! `Set{field:"status"}`). The validator reads a node's *effective status*
//! as: `"closed"` if `Node::status` is closed; otherwise the string value of
//! `props["status"]` if present; otherwise `Node::status`. On `Create` with
//! a spec attached, the store injects `props["status"] = initial_status`
//! when the caller did not supply one, so the effective status of a new
//! node is always the kind's initial status.
//!
//! If a kind has no `[[transitions]]` rows (neither kind-specific nor
//! kind-agnostic), any declared status may follow any other. A transition
//! from a status to itself is always allowed.
//!
//! # Label convention
//!
//! Labels governed by a label set are written `"<set>:<value>"`, e.g.
//! `priority:p1`. A label whose prefix (text before the first `:`) names a
//! declared label set is validated against that set; every other label,
//! including a bare `p1`, is free-form and not validated.
//!
//! # Rule ids
//!
//! Violations surface as [`Error::AppSpecViolation`] with
//! `code() == "appspec_violation"`, exit code 2, and one of these `rule`
//! ids:
//!
//! | rule | raised when |
//! |------|-------------|
//! | `unknown_kind` | `Create` with a kind the spec does not declare |
//! | `missing_required_prop` | a required prop is absent / null at `Create`, or `Set` to null |
//! | `unknown_status` | a status (at `Create`, `Set status`, `Close`, `Reopen`) not in the kind's `statuses` |
//! | `illegal_transition` | the (current -> new) status pair is not permitted by `transitions` |
//! | `unknown_label_value` | `<set>:<value>` where `value` is not in the set |
//! | `label_set_not_applicable` | the set's `applies_to` excludes the node's kind |
//! | `exclusive_label_set` | an exclusive set already has a different value on the node |
//! | `unknown_edge_type` | `EdgeAdd` with an undeclared edge type |
//! | `edge_kind_not_allowed` | the source / target node kind is outside `from` / `to` |
//! | `missing_edge_prop` | a `required_props` entry of the edge type is absent |

use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::{Edge, Node, Op, Props, STATUS_CLOSED, STATUS_OPEN};
use crate::{Error, Result};

pub mod commands;
pub mod readiness;

/// Rule id: `Create` with an undeclared kind.
pub const RULE_UNKNOWN_KIND: &str = "unknown_kind";
/// Rule id: a required prop is missing or null.
pub const RULE_MISSING_REQUIRED_PROP: &str = "missing_required_prop";
/// Rule id: a status outside the kind's `statuses`.
pub const RULE_UNKNOWN_STATUS: &str = "unknown_status";
/// Rule id: a status transition not permitted by `transitions`.
pub const RULE_ILLEGAL_TRANSITION: &str = "illegal_transition";
/// Rule id: a label-set value not declared in the set.
pub const RULE_UNKNOWN_LABEL_VALUE: &str = "unknown_label_value";
/// Rule id: a second value of an exclusive label set.
pub const RULE_EXCLUSIVE_LABEL_SET: &str = "exclusive_label_set";
/// Rule id: `EdgeAdd` with an undeclared edge type.
pub const RULE_UNKNOWN_EDGE_TYPE: &str = "unknown_edge_type";
/// Rule id: an edge endpoint kind outside the edge type's `from` / `to`.
pub const RULE_EDGE_KIND_NOT_ALLOWED: &str = "edge_kind_not_allowed";
/// Rule id: a required edge prop is missing.
pub const RULE_MISSING_EDGE_PROP: &str = "missing_edge_prop";
/// Rule id: a label set that does not apply to the node's kind.
pub const RULE_LABEL_SET_NOT_APPLICABLE: &str = "label_set_not_applicable";

/// Every rule id the validator can emit.
pub const RULE_IDS: &[&str] = &[
    RULE_UNKNOWN_KIND,
    RULE_MISSING_REQUIRED_PROP,
    RULE_UNKNOWN_STATUS,
    RULE_ILLEGAL_TRANSITION,
    RULE_UNKNOWN_LABEL_VALUE,
    RULE_EXCLUSIVE_LABEL_SET,
    RULE_UNKNOWN_EDGE_TYPE,
    RULE_EDGE_KIND_NOT_ALLOWED,
    RULE_MISSING_EDGE_PROP,
    RULE_LABEL_SET_NOT_APPLICABLE,
];

/// Property name carrying the effective status.
pub const STATUS_PROP: &str = "status";

fn default_statuses() -> Vec<String> {
    vec![STATUS_OPEN.to_string(), STATUS_CLOSED.to_string()]
}

/// `[app]` table.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppMeta {
    /// App name.
    pub name: String,
    /// Spec version (app-defined).
    #[serde(default)]
    pub version: u32,
}

/// One `[[kinds]]` row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KindSpec {
    /// Kind name.
    pub name: String,
    /// Props that must be present at `Create` and may not be set to null.
    #[serde(default)]
    pub required_props: Vec<String>,
    /// Allowed statuses. Default `["open", "closed"]`.
    #[serde(default = "default_statuses")]
    pub statuses: Vec<String>,
    /// Status given to new nodes. Default: the first entry of `statuses`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_status: Option<String>,
}

impl Default for KindSpec {
    fn default() -> Self {
        KindSpec {
            name: String::new(),
            required_props: Vec::new(),
            statuses: default_statuses(),
            initial_status: None,
        }
    }
}

impl KindSpec {
    /// The status new nodes of this kind start in.
    pub fn initial_status(&self) -> &str {
        self.initial_status
            .as_deref()
            .or(self.statuses.first().map(String::as_str))
            .unwrap_or(STATUS_OPEN)
    }

    /// True if `status` is declared for this kind.
    pub fn has_status(&self, status: &str) -> bool {
        self.statuses.iter().any(|s| s == status)
    }
}

/// One `[[label_sets]]` row.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabelSet {
    /// Set name; labels are written `"<name>:<value>"`.
    pub name: String,
    /// Allowed values.
    #[serde(default)]
    pub values: Vec<String>,
    /// At most one value of the set per node.
    #[serde(default)]
    pub exclusive: bool,
    /// Kinds the set applies to. Empty / absent means all kinds.
    #[serde(default)]
    pub applies_to: Vec<String>,
}

impl LabelSet {
    /// True if the set applies to `kind`.
    pub fn applies_to_kind(&self, kind: &str) -> bool {
        self.applies_to.is_empty() || self.applies_to.iter().any(|k| k == kind)
    }
}

/// One `[[edge_types]]` row.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeTypeSpec {
    /// Edge type name.
    pub name: String,
    /// Participates in readiness and cycle rejection.
    #[serde(default)]
    pub blocking: bool,
    /// Allowed source kinds. Empty / absent means any.
    #[serde(default)]
    pub from: Vec<String>,
    /// Allowed target kinds. Empty / absent means any.
    #[serde(default)]
    pub to: Vec<String>,
    /// Edge props that must be present on `EdgeAdd`.
    #[serde(default)]
    pub required_props: Vec<String>,
    /// How a blocking edge holds back work (see [`readiness`]). Only
    /// meaningful with `blocking = true`; absent means
    /// [`ReadinessRole::Dependency`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub readiness: Option<ReadinessRole>,
}

impl EdgeTypeSpec {
    /// The readiness role of this edge type, or `None` if it is not
    /// blocking.
    pub fn readiness_role(&self) -> Option<ReadinessRole> {
        self.blocking
            .then(|| self.readiness.unwrap_or(ReadinessRole::Dependency))
    }
}

/// The part a blocking edge type plays in readiness. Edge `from -> to`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReadinessRole {
    /// `from` waits on `to`: `from` is blocked until `to` is done (or a
    /// satisfied gate). beads `blocks`: `bd dep add A B` is `A -> B`.
    Dependency,
    /// `from` holds back `to`: `to` is blocked until `from` is done.
    Blocker,
    /// `from` is a child of `to`: `from` is blocked whenever `to` is
    /// (transitively). An open parent does not block its children and open
    /// children do not block their parent. beads `parent-child`.
    Parent,
    /// `from` waits for every child of `to` (nodes with a
    /// [`ReadinessRole::Parent`] edge into `to`) to be done. beads
    /// `waits-for` (all-children).
    Children,
}

fn default_actionable() -> Vec<String> {
    vec![STATUS_OPEN.to_string()]
}

fn default_done() -> Vec<String> {
    vec![STATUS_CLOSED.to_string()]
}

/// `[readiness]` table: which nodes can be "ready" and when a blocker
/// stops blocking. See [`readiness`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadinessSpec {
    /// Effective statuses a node must have to be listed as ready.
    /// Default `["open"]` (beads: `in_progress`, `blocked`, `deferred` are
    /// not ready).
    #[serde(default = "default_actionable")]
    pub actionable_statuses: Vec<String>,
    /// Effective statuses in which a node no longer blocks. Default
    /// `["closed"]`.
    #[serde(default = "default_done")]
    pub done_statuses: Vec<String>,
    /// Kinds whose nodes are gates: a gate also stops blocking once its gate
    /// state is satisfied.
    #[serde(default)]
    pub gate_kinds: Vec<String>,
    /// Labels that mark any node as a gate (facets are labels, ADR 0003).
    #[serde(default)]
    pub gate_labels: Vec<String>,
    /// Kinds never listed as ready (beads does not list gates).
    #[serde(default)]
    pub exclude_kinds: Vec<String>,
}

impl Default for ReadinessSpec {
    fn default() -> Self {
        ReadinessSpec {
            actionable_statuses: default_actionable(),
            done_statuses: default_done(),
            gate_kinds: Vec::new(),
            gate_labels: Vec::new(),
            exclude_kinds: Vec::new(),
        }
    }
}

/// One `[[transitions]]` row.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transition {
    /// Kind the row applies to. Absent means all kinds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Source status.
    pub from: String,
    /// Permitted destination statuses.
    #[serde(default)]
    pub to: Vec<String>,
}

/// A parsed app spec.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppSpec {
    /// `[app]`.
    pub app: AppMeta,
    /// `[[kinds]]`.
    #[serde(default)]
    pub kinds: Vec<KindSpec>,
    /// `[[label_sets]]`.
    #[serde(default)]
    pub label_sets: Vec<LabelSet>,
    /// `[[edge_types]]`.
    #[serde(default)]
    pub edge_types: Vec<EdgeTypeSpec>,
    /// `[[transitions]]`.
    #[serde(default)]
    pub transitions: Vec<Transition>,
    /// `[readiness]`.
    #[serde(default)]
    pub readiness: ReadinessSpec,
    /// `[[commands]]`: app verbs as data (parsed and validated only; see
    /// [`commands`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<commands::CommandSpec>,
}

impl AppSpec {
    /// Parse and structurally validate a spec from TOML text.
    pub fn from_toml(text: &str) -> Result<AppSpec> {
        let spec: AppSpec = toml::from_str(text)
            .map_err(|e| Error::InvalidArgs(format!("appspec parse error: {e}")))?;
        spec.validate_spec()?;
        Ok(spec)
    }

    /// Front-end check of `[[commands]]` builtin rows (plan-004): every
    /// `builtin` id is in `known` (the caller's registry ids) and no
    /// command name collides with `generic` (the caller's generic verb
    /// names). `from_toml` cannot run this check because the registry
    /// lives in the front end.
    pub fn validate_builtins(&self, known: &[&str], generic: &[&str]) -> Result<()> {
        commands::validate_builtins(self, known, generic)
    }

    /// Read and parse a spec from a TOML file.
    pub fn load(path: impl AsRef<Path>) -> Result<AppSpec> {
        let text = std::fs::read_to_string(path)?;
        Self::from_toml(&text)
    }

    /// Structural self-check: unique kind / edge type / label set names,
    /// non-empty status lists, `initial_status` in `statuses`, and every
    /// kind / status referenced by label sets, edge types and transitions
    /// declared. Returns [`Error::InvalidArgs`] on failure.
    pub fn validate_spec(&self) -> Result<()> {
        let bad = |m: String| Error::InvalidArgs(format!("appspec: {m}"));
        if self.app.name.is_empty() {
            return Err(bad("app.name must not be empty".into()));
        }
        let mut kinds = BTreeSet::new();
        for k in &self.kinds {
            if k.name.is_empty() {
                return Err(bad("kind name must not be empty".into()));
            }
            if !kinds.insert(k.name.as_str()) {
                return Err(bad(format!("duplicate kind {:?}", k.name)));
            }
            if k.statuses.is_empty() {
                return Err(bad(format!("kind {:?} has no statuses", k.name)));
            }
            let mut seen = BTreeSet::new();
            for s in &k.statuses {
                if !seen.insert(s.as_str()) {
                    return Err(bad(format!(
                        "kind {:?} declares status {s:?} twice",
                        k.name
                    )));
                }
            }
            if let Some(init) = &k.initial_status
                && !k.has_status(init)
            {
                return Err(bad(format!(
                    "kind {:?} initial_status {init:?} is not in its statuses",
                    k.name
                )));
            }
        }
        let check_kind = |ctx: &str, kind: &str| -> Result<()> {
            if kinds.contains(kind) {
                Ok(())
            } else {
                Err(bad(format!("{ctx} references unknown kind {kind:?}")))
            }
        };
        let mut sets = BTreeSet::new();
        for ls in &self.label_sets {
            if ls.name.is_empty() {
                return Err(bad("label set name must not be empty".into()));
            }
            if ls.name.contains(':') {
                return Err(bad(format!(
                    "label set name {:?} must not contain ':'",
                    ls.name
                )));
            }
            if !sets.insert(ls.name.as_str()) {
                return Err(bad(format!("duplicate label set {:?}", ls.name)));
            }
            if ls.values.is_empty() {
                return Err(bad(format!("label set {:?} has no values", ls.name)));
            }
            for k in &ls.applies_to {
                check_kind(&format!("label set {:?}", ls.name), k)?;
            }
        }
        let mut edges = BTreeSet::new();
        for et in &self.edge_types {
            if et.name.is_empty() {
                return Err(bad("edge type name must not be empty".into()));
            }
            if !edges.insert(et.name.as_str()) {
                return Err(bad(format!("duplicate edge type {:?}", et.name)));
            }
            for k in et.from.iter().chain(&et.to) {
                check_kind(&format!("edge type {:?}", et.name), k)?;
            }
            if et.readiness.is_some() && !et.blocking {
                return Err(bad(format!(
                    "edge type {:?} sets readiness but is not blocking",
                    et.name
                )));
            }
        }
        let has_role = |r: ReadinessRole| {
            self.edge_types
                .iter()
                .any(|e| e.readiness_role() == Some(r))
        };
        if has_role(ReadinessRole::Children) && !has_role(ReadinessRole::Parent) {
            return Err(bad(
                "readiness role \"children\" needs an edge type with role \"parent\"".into(),
            ));
        }
        for k in self
            .readiness
            .gate_kinds
            .iter()
            .chain(&self.readiness.exclude_kinds)
        {
            check_kind("readiness", k)?;
        }
        for t in &self.transitions {
            let targets: Vec<&KindSpec> = match &t.kind {
                Some(k) => {
                    check_kind("transition", k)?;
                    self.kinds.iter().filter(|ks| &ks.name == k).collect()
                }
                None => self.kinds.iter().collect(),
            };
            for ks in targets {
                for s in std::iter::once(&t.from).chain(&t.to) {
                    if !ks.has_status(s) {
                        return Err(bad(format!(
                            "transition references status {s:?} unknown to kind {:?}",
                            ks.name
                        )));
                    }
                }
            }
        }
        commands::validate(self)
    }

    /// Names of edge types with `blocking = true`.
    pub fn blocking_edge_types(&self) -> BTreeSet<String> {
        self.edge_types
            .iter()
            .filter(|e| e.blocking)
            .map(|e| e.name.clone())
            .collect()
    }

    /// Look up a kind.
    pub fn kind(&self, name: &str) -> Option<&KindSpec> {
        self.kinds.iter().find(|k| k.name == name)
    }

    /// Look up a label set.
    pub fn label_set(&self, name: &str) -> Option<&LabelSet> {
        self.label_sets.iter().find(|l| l.name == name)
    }

    /// Look up an edge type.
    pub fn edge_type(&self, name: &str) -> Option<&EdgeTypeSpec> {
        self.edge_types.iter().find(|e| e.name == name)
    }

    /// True if `kind` may move from status `from` to `to`.
    ///
    /// Same-status moves are always allowed. If no transition row (kind-
    /// specific or kind-agnostic) exists for `kind`, every pair is allowed.
    pub fn transition_allowed(&self, kind: &str, from: &str, to: &str) -> bool {
        if from == to {
            return true;
        }
        let rows: Vec<&Transition> = self
            .transitions
            .iter()
            .filter(|t| t.kind.as_deref().is_none_or(|k| k == kind))
            .collect();
        if rows.is_empty() {
            return true;
        }
        rows.iter()
            .any(|t| t.from == from && t.to.iter().any(|s| s == to))
    }

    /// The effective status of `node` (see the module docs).
    pub fn effective_status(node: &Node) -> &str {
        if node.status == STATUS_CLOSED {
            return STATUS_CLOSED;
        }
        match node.props.get(STATUS_PROP) {
            Some(Value::String(s)) => s,
            _ => &node.status,
        }
    }

    /// Ops that close `node`: a `status` prop write to `"closed"` when the
    /// node carries a status prop that says otherwise, then the lifecycle
    /// `Close`. Keeps `props.status` equal to the effective status of a
    /// closed node (#67).
    pub fn close_ops(node: &Node, reason: Option<String>) -> Vec<Op> {
        let mut ops = Vec::new();
        if node
            .props
            .get(STATUS_PROP)
            .is_some_and(|v| v.as_str() != Some(STATUS_CLOSED))
        {
            ops.push(Op::Set {
                field: STATUS_PROP.to_string(),
                value: Value::String(STATUS_CLOSED.to_string()),
            });
        }
        ops.push(Op::Close { reason });
        ops
    }

    /// Split a label into `(set, value)` if its prefix names a declared
    /// label set.
    fn split_label<'a>(&self, label: &'a str) -> Option<(&LabelSet, &'a str)> {
        let (set, value) = label.split_once(':')?;
        self.label_set(set).map(|ls| (ls, value))
    }

    /// Rewrite a `Create` op so new nodes carry the kind's initial status
    /// when the caller did not supply one. No-op for other ops or unknown
    /// kinds (those are rejected by [`AppSpec::check_create`]).
    pub fn prepare_op(&self, op: &mut Op) {
        if let Op::Create { kind, props } = op
            && let Some(ks) = self.kind(kind)
        {
            props
                .entry(STATUS_PROP.to_string())
                .or_insert_with(|| Value::String(ks.initial_status().to_string()));
        }
    }

    /// Validate a `Create` op.
    pub fn check_create(&self, kind: &str, props: &Props) -> Result<()> {
        let ks = self
            .kind(kind)
            .ok_or_else(|| Error::appspec(RULE_UNKNOWN_KIND, format!("kind {kind:?}")))?;
        for p in &ks.required_props {
            if props.get(p).is_none_or(Value::is_null) {
                return Err(Error::appspec(
                    RULE_MISSING_REQUIRED_PROP,
                    format!("kind {kind:?} requires prop {p:?}"),
                ));
            }
        }
        if let Some(v) = props.get(STATUS_PROP) {
            let status = v.as_str().unwrap_or("");
            if !ks.has_status(status) {
                return Err(Error::appspec(
                    RULE_UNKNOWN_STATUS,
                    format!("status {v} is not declared for kind {kind:?}"),
                ));
            }
        }
        Ok(())
    }

    /// Validate a non-create op against the current state of its target
    /// node. `edge_to` is the kind of the edge target for `EdgeAdd`.
    pub fn check_op(&self, node: &Node, op: &Op, edge_to: Option<&Node>) -> Result<()> {
        // Nodes created before a spec was attached (or under another spec)
        // may have undeclared kinds; only the checks that need a kind row
        // require one.
        match op {
            Op::Set { field, value } => self.check_set(node, field, value),
            Op::Close { .. } => self.check_status_change(node, STATUS_CLOSED),
            Op::Reopen => self.check_status_change(node, STATUS_OPEN),
            Op::LabelAdd { label } => self.check_label_add(node, label),
            Op::EdgeAdd(edge) => self.check_edge_add(node, edge, edge_to),
            _ => Ok(()),
        }
    }

    fn check_set(&self, node: &Node, field: &str, value: &Value) -> Result<()> {
        if field == STATUS_PROP {
            let Some(status) = value.as_str() else {
                return Err(Error::appspec(
                    RULE_UNKNOWN_STATUS,
                    format!("status must be a string, got {value}"),
                ));
            };
            return self.check_status_change(node, status);
        }
        if value.is_null()
            && let Some(ks) = self.kind(&node.kind)
            && ks.required_props.iter().any(|p| p == field)
        {
            return Err(Error::appspec(
                RULE_MISSING_REQUIRED_PROP,
                format!("prop {field:?} is required by kind {:?}", node.kind),
            ));
        }
        Ok(())
    }

    fn check_status_change(&self, node: &Node, to: &str) -> Result<()> {
        let kind = node.kind.as_str();
        let Some(ks) = self.kind(kind) else {
            return Ok(());
        };
        if !ks.has_status(to) {
            return Err(Error::appspec(
                RULE_UNKNOWN_STATUS,
                format!("status {to:?} is not declared for kind {kind:?}"),
            ));
        }
        let from = Self::effective_status(node);
        if !self.transition_allowed(kind, from, to) {
            return Err(Error::appspec(
                RULE_ILLEGAL_TRANSITION,
                format!("kind {kind:?} may not move from {from:?} to {to:?}"),
            ));
        }
        Ok(())
    }

    fn check_label_add(&self, node: &Node, label: &str) -> Result<()> {
        let Some((set, value)) = self.split_label(label) else {
            return Ok(());
        };
        if !set.values.iter().any(|v| v == value) {
            return Err(Error::appspec(
                RULE_UNKNOWN_LABEL_VALUE,
                format!("label set {:?} has no value {value:?}", set.name),
            ));
        }
        if !set.applies_to_kind(&node.kind) {
            return Err(Error::appspec(
                RULE_LABEL_SET_NOT_APPLICABLE,
                format!(
                    "label set {:?} does not apply to kind {:?}",
                    set.name, node.kind
                ),
            ));
        }
        if set.exclusive {
            let prefix = format!("{}:", set.name);
            if let Some(existing) = node
                .labels
                .iter()
                .find(|l| l.starts_with(&prefix) && l.as_str() != label)
            {
                return Err(Error::appspec(
                    RULE_EXCLUSIVE_LABEL_SET,
                    format!(
                        "label set {:?} is exclusive and node already has {existing:?}",
                        set.name
                    ),
                ));
            }
        }
        Ok(())
    }

    fn check_edge_add(&self, from: &Node, edge: &Edge, to: Option<&Node>) -> Result<()> {
        let et = self.edge_type(&edge.ty).ok_or_else(|| {
            Error::appspec(RULE_UNKNOWN_EDGE_TYPE, format!("edge type {:?}", edge.ty))
        })?;
        if !et.from.is_empty() && !et.from.iter().any(|k| k == &from.kind) {
            return Err(Error::appspec(
                RULE_EDGE_KIND_NOT_ALLOWED,
                format!(
                    "edge type {:?} may not start from kind {:?}",
                    et.name, from.kind
                ),
            ));
        }
        if let Some(to) = to
            && !et.to.is_empty()
            && !et.to.iter().any(|k| k == &to.kind)
        {
            return Err(Error::appspec(
                RULE_EDGE_KIND_NOT_ALLOWED,
                format!(
                    "edge type {:?} may not point at kind {:?}",
                    et.name, to.kind
                ),
            ));
        }
        for p in &et.required_props {
            if edge.props.get(p).is_none_or(Value::is_null) {
                return Err(Error::appspec(
                    RULE_MISSING_EDGE_PROP,
                    format!("edge type {:?} requires prop {p:?}", et.name),
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example from the module docs.
    pub(crate) const EXAMPLE: &str = r#"
[app]
name = "issue"
version = 1

[[kinds]]
name = "task"
required_props = ["title"]
statuses = ["open", "in_progress", "blocked", "closed"]
initial_status = "open"

[[kinds]]
name = "epic"

[[kinds]]
name = "gate"

[[label_sets]]
name = "priority"
values = ["p0", "p1", "p2", "p3"]
exclusive = true
applies_to = ["task", "epic"]

[[edge_types]]
name = "blocks"
blocking = true
from = ["task", "gate"]
to = ["task", "epic"]
required_props = ["confidence"]

[[edge_types]]
name = "parent"

[[transitions]]
kind = "task"
from = "open"
to = ["in_progress", "blocked", "closed"]

[[transitions]]
kind = "task"
from = "in_progress"
to = ["blocked", "closed", "open"]

[[transitions]]
kind = "task"
from = "blocked"
to = ["open"]
"#;

    #[test]
    fn appspec_parses_example() {
        let spec = AppSpec::from_toml(EXAMPLE).unwrap();
        assert_eq!(spec.app.name, "issue");
        assert_eq!(spec.app.version, 1);
        assert_eq!(spec.kinds.len(), 3);
        let task = spec.kind("task").unwrap();
        assert_eq!(task.required_props, vec!["title"]);
        assert_eq!(task.statuses.len(), 4);
        assert_eq!(task.initial_status(), "open");
        let epic = spec.kind("epic").unwrap();
        assert_eq!(epic.statuses, vec!["open", "closed"]);
        assert_eq!(epic.initial_status(), "open");
        let pri = spec.label_set("priority").unwrap();
        assert!(pri.exclusive);
        assert!(pri.applies_to_kind("task"));
        assert!(!pri.applies_to_kind("gate"));
        assert_eq!(
            spec.blocking_edge_types(),
            BTreeSet::from(["blocks".to_string()])
        );
        assert_eq!(spec.edge_type("parent").unwrap().required_props.len(), 0);
        assert_eq!(spec.transitions.len(), 3);
        // Round trip through TOML serialization.
        let text = toml::to_string(&spec).unwrap();
        assert_eq!(AppSpec::from_toml(&text).unwrap(), spec);
    }

    #[test]
    fn appspec_transition_rules() {
        let spec = AppSpec::from_toml(EXAMPLE).unwrap();
        assert!(spec.transition_allowed("task", "open", "in_progress"));
        assert!(!spec.transition_allowed("task", "open", "open_x"));
        assert!(!spec.transition_allowed("task", "blocked", "closed"));
        assert!(spec.transition_allowed("task", "blocked", "blocked"));
        // No rows for epic: anything goes.
        assert!(spec.transition_allowed("epic", "closed", "open"));
    }

    #[test]
    fn appspec_structural_self_check() {
        let cases: &[(&str, &str)] = &[
            (
                "duplicate kind",
                "[app]\nname='a'\n[[kinds]]\nname='t'\n[[kinds]]\nname='t'\n",
            ),
            (
                "duplicate edge type",
                "[app]\nname='a'\n[[edge_types]]\nname='e'\n[[edge_types]]\nname='e'\n",
            ),
            (
                "duplicate label set",
                "[app]\nname='a'\n[[label_sets]]\nname='l'\nvalues=['x']\n[[label_sets]]\nname='l'\nvalues=['x']\n",
            ),
            (
                "label set unknown kind",
                "[app]\nname='a'\n[[label_sets]]\nname='l'\nvalues=['x']\napplies_to=['nope']\n",
            ),
            (
                "edge type unknown kind",
                "[app]\nname='a'\n[[edge_types]]\nname='e'\nfrom=['nope']\n",
            ),
            (
                "transition unknown kind",
                "[app]\nname='a'\n[[kinds]]\nname='t'\n[[transitions]]\nkind='nope'\nfrom='open'\nto=['closed']\n",
            ),
            (
                "transition unknown status",
                "[app]\nname='a'\n[[kinds]]\nname='t'\n[[transitions]]\nkind='t'\nfrom='open'\nto=['weird']\n",
            ),
            (
                "kind-agnostic transition unknown status",
                "[app]\nname='a'\n[[kinds]]\nname='t'\n[[transitions]]\nfrom='weird'\nto=['open']\n",
            ),
            (
                "initial status not declared",
                "[app]\nname='a'\n[[kinds]]\nname='t'\ninitial_status='weird'\n",
            ),
            (
                "empty statuses",
                "[app]\nname='a'\n[[kinds]]\nname='t'\nstatuses=[]\n",
            ),
            (
                "label set name with colon",
                "[app]\nname='a'\n[[label_sets]]\nname='a:b'\nvalues=['x']\n",
            ),
            ("empty app name", "[app]\nname=''\n"),
            ("unknown field", "[app]\nname='a'\nbogus=1\n"),
            ("not toml", "this is = = not toml"),
        ];
        for (what, text) in cases {
            let err = AppSpec::from_toml(text).expect_err(what);
            assert_eq!(err.code(), "invalid_args", "{what}: {err}");
        }
        // Minimal valid spec.
        let spec = AppSpec::from_toml("[app]\nname='a'\n").unwrap();
        assert!(spec.kinds.is_empty());
        assert_eq!(spec, AppSpec::default().with_name("a"));
    }

    impl AppSpec {
        fn with_name(mut self, name: &str) -> Self {
            self.app.name = name.into();
            self
        }
    }

    #[test]
    fn appspec_rule_ids_are_stable() {
        assert_eq!(RULE_IDS.len(), 10);
        let unique: BTreeSet<_> = RULE_IDS.iter().collect();
        assert_eq!(unique.len(), RULE_IDS.len());
        let err = Error::appspec(RULE_UNKNOWN_KIND, "x");
        assert_eq!(err.code(), "appspec_violation");
        assert_eq!(err.exit_code(), 2);
        assert_eq!(err.appspec_rule(), Some("unknown_kind"));
        assert!(Error::NotFound("x".into()).appspec_rule().is_none());
    }
}
