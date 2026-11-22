//! Typed schemas for the logical fixtures and their expected observations.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const FIXTURE_SCHEMA: &str = "pim-regression-fixture/v1";
pub const ORACLE_SCHEMA: &str = "pim-regression-oracle/v1";
// ---- fixtures --------------------------------------------------------------

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Fixture {
    pub schema: String,
    pub family: String,
    pub description: String,
    /// Replica id stamped on every iota (fixed so loads are repeatable).
    pub replica: String,
    /// Default actor.
    pub actor: String,
    pub namespaces: Vec<NamespaceSpec>,
    pub steps: Vec<Step>,
    #[serde(default)]
    pub queries: Vec<Query>,
    /// Run after reopen only; each must expect an error and change nothing.
    #[serde(default)]
    pub reopen_probes: Vec<Step>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NamespaceSpec {
    pub name: String,
    /// Shipped AppSpec name (`issue`, `guidance`, `provenance`) or `null`
    /// for a deliberately unbound namespace.
    pub app: Option<String>,
}

/// Expected outcome of a step.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    /// Expected error code; `None` = must succeed.
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StepCommon {
    pub id: String,
    pub ns: String,
    #[serde(default)]
    pub by: Option<String>,
    /// Label for the first node this step creates.
    #[serde(default)]
    pub label: Option<String>,
    /// Label for the first edge this step adds.
    #[serde(default)]
    pub edge_label: Option<String>,
    /// Label for the first ref this step adds.
    #[serde(default)]
    pub ref_label: Option<String>,
    #[serde(default)]
    pub expect: Expect,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    /// A `pim-app` generic verb (`node_create`, `edge_add`, ...).
    Verb {
        #[serde(flatten)]
        common: StepCommon,
        verb: String,
        args: Value,
    },
    /// A bound app's `[[commands]]` row.
    Command {
        #[serde(flatten)]
        common: StepCommon,
        name: String,
        #[serde(default)]
        args: BTreeMap<String, String>,
    },
    /// `pim_core::gate::create_gate` with a single approver condition.
    CreateGate {
        #[serde(flatten)]
        common: StepCommon,
        title: String,
        approver: String,
    },
    /// A read-only query; it must append nothing.
    Read {
        #[serde(flatten)]
        common: StepCommon,
        query: Query,
    },
    /// Record an intermediate observation.
    Checkpoint { id: String },
    /// A named checkpoint in the fixture.
    SnapshotPoint { id: String },
}

impl Step {
    pub fn id(&self) -> &str {
        match self {
            Step::Verb { common, .. }
            | Step::Command { common, .. }
            | Step::CreateGate { common, .. }
            | Step::Read { common, .. } => &common.id,
            Step::Checkpoint { id } | Step::SnapshotPoint { id } => id,
        }
    }

    pub fn common(&self) -> Option<&StepCommon> {
        match self {
            Step::Verb { common, .. }
            | Step::Command { common, .. }
            | Step::CreateGate { common, .. }
            | Step::Read { common, .. } => Some(common),
            _ => None,
        }
    }
}

/// A read-only query, normalized to labels.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "q", rename_all = "snake_case", deny_unknown_fields)]
pub enum Query {
    /// App command / builtin returning node lists (`ready`, `recall`, ...).
    Command {
        name: String,
        ns: String,
        command: String,
        #[serde(default)]
        args: BTreeMap<String, String>,
        /// Top-level keys of the data whose node lists are captured.
        extract: Vec<String>,
    },
    /// `node_show` of one node (a point lookup).
    Show {
        name: String,
        ns: String,
        node: String,
    },
    /// Core readiness of `ns` on a fresh same-backend scratch journal that
    /// holds an exact copy of only `copy` namespaces (a missing endpoint
    /// arises from valid iotas without hand-injection).
    SubsetReadiness {
        name: String,
        ns: String,
        copy: Vec<String>,
    },
}

impl Query {
    pub fn name(&self) -> &str {
        match self {
            Query::Command { name, .. }
            | Query::Show { name, .. }
            | Query::SubsetReadiness { name, .. } => name,
        }
    }
}

// ---- oracles ---------------------------------------------------------------

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Oracle {
    pub schema: String,
    pub family: String,
    /// Declared normalization (what is NOT compared).
    pub normalization: Vec<String>,
    pub assertions: Vec<Assertion>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Authority {
    Accepted,
    ShippedCalibration,
    HistoricalMeasurement,
    Proposed,
}

/// What the check is expected to do against current code.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Expectation {
    /// The check must hold (shipped behavior).
    Pass,
    /// The check states correct behavior and is expected to FAIL with the
    /// recorded `signature` (an owned defect).
    Defect,
    /// The check states an accepted target that is not implemented; it is
    /// expected NOT to hold.
    Gap,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Assertion {
    pub id: String,
    pub set: String,
    pub authority: Authority,
    pub source: Vec<String>,
    pub description: String,
    /// Observation scope: `final` (default), a checkpoint id, a step id or
    /// a probe id.
    #[serde(default = "final_scope")]
    pub at: String,
    /// Stages the assertion applies to. Default: every stage for a `final`
    /// assertion; only `live` for a non-final (step/checkpoint) assertion,
    /// because load-step and checkpoint scopes exist only in the live
    /// observation. A non-final assertion reaches `reopen` (probe scopes)
    /// only by listing it here.
    #[serde(default)]
    pub stages: Option<Vec<String>>,
    #[serde(default)]
    pub backends: Option<Vec<String>>,
    /// Surfaces the assertion applies to (default: `library` only).
    #[serde(default)]
    pub surfaces: Option<Vec<String>>,
    pub check: Check,
    pub expect: Expectation,
    #[serde(default)]
    pub owner: Option<String>,
    /// For `defect`: what the defect looks like (must hold).
    #[serde(default)]
    pub signature: Option<Check>,
}

fn final_scope() -> String {
    "final".into()
}

/// A tiny check language over the observation JSON. Paths are dotted;
/// segments are object keys or array indices.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Check {
    Eq {
        path: String,
        value: Value,
    },
    Ne {
        path: String,
        value: Value,
    },
    /// Array/object length equals `value`.
    Len {
        path: String,
        value: usize,
    },
    /// Array contains `value`.
    Contains {
        path: String,
        value: Value,
    },
    /// Array does not contain `value`.
    Excludes {
        path: String,
        value: Value,
    },
    /// Path exists (not null).
    Exists {
        path: String,
    },
    /// Path is absent or null.
    Absent {
        path: String,
    },
    /// Two paths hold different values.
    Distinct {
        path: String,
        other: String,
    },
    /// Two paths hold equal values.
    Same {
        path: String,
        other: String,
    },
    /// Every element of an array is unique.
    Unique {
        path: String,
    },
    All {
        checks: Vec<Check>,
    },
    Any {
        checks: Vec<Check>,
    },
    Not {
        check: Box<Check>,
    },
}
