//! Serde model for the Formula TOML v1 grammar (beads subset).
//!
//! Unknown keys are not rejected by serde (`deny_unknown_fields` is off);
//! `Formula::parse` walks the raw TOML table and reports them as warnings.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A parsed formula: the DAG template before hydration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Formula {
    /// Formula name (beads: `formula = "mol-..."`).
    pub formula: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<u32>,
    /// beads: `workflow` | `expansion` | `aspect` | `convoy`. Opaque here.
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub r#type: Option<String>,
    /// Template variables. Accepts `[vars] k = "literal"` (shorthand for a
    /// default) and the `[vars.k]` table form.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub vars: BTreeMap<String, VarDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,
}

/// Declaration of one template variable.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(from = "VarDefRepr")]
pub struct VarDef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Allowed values. TOML key `enum` (alias `values`).
    #[serde(default, rename = "enum", skip_serializing_if = "Option::is_none")]
    pub r#enum: Option<Vec<String>>,
    /// beads: `string` (default) | `int` | `bool`. Opaque here.
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub r#type: Option<String>,
}

/// Deserialization helper: a var may be a bare string (its default) or a table.
#[derive(Deserialize)]
#[serde(untagged)]
enum VarDefRepr {
    Literal(String),
    Table(VarDefTable),
}

#[derive(Deserialize, Default)]
struct VarDefTable {
    #[serde(default)]
    default: Option<String>,
    #[serde(default)]
    required: bool,
    #[serde(default)]
    description: Option<String>,
    #[serde(default, rename = "enum", alias = "values")]
    r#enum: Option<Vec<String>>,
    #[serde(default, rename = "type")]
    r#type: Option<String>,
}

impl From<VarDefRepr> for VarDef {
    fn from(r: VarDefRepr) -> Self {
        match r {
            VarDefRepr::Literal(s) => VarDef {
                default: Some(s),
                ..VarDef::default()
            },
            VarDefRepr::Table(t) => VarDef {
                default: t.default,
                required: t.required,
                description: t.description,
                r#enum: t.r#enum,
                r#type: t.r#type,
            },
        }
    }
}

/// One work item in the template. `children` nest recursively.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Step {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Issue type (`task` by default; `epic`, `gate`, ...).
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub r#type: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, toml::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<i64>,
    /// Sibling step ids this step blocks on. The beads alias `depends_on`
    /// is merged into this list by `Formula::parse`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<String>,
    /// beads alias for `needs`. Always empty after `Formula::parse`
    /// (merged into `needs`); kept so the alias round-trips through serde.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
    /// `var`, `!var`, `var == "x"`, `var != "x"` (`{{var}}` also accepted).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Step>,
    #[serde(default, rename = "loop", skip_serializing_if = "Option::is_none")]
    pub r#loop: Option<LoopSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate: Option<GateSpec>,
}

impl Step {
    /// Effective issue type (`task` when unset).
    pub fn effective_type(&self) -> &str {
        self.r#type.as_deref().unwrap_or("task")
    }
}

/// Iteration spec. Exactly one of `count` / `range` must be set.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LoopSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    /// Inclusive `(start, end)`. TOML: `range = [1, 5]` or `range = "1..5"`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "de_range"
    )]
    pub range: Option<(i64, i64)>,
    /// Variable name bound to the iteration value (`{{<var>}}`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub var: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RangeRepr {
    Pair((i64, i64)),
    Text(String),
}

fn de_range<'de, D>(d: D) -> std::result::Result<Option<(i64, i64)>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de::Error as _;
    let Some(repr) = Option::<RangeRepr>::deserialize(d)? else {
        return Ok(None);
    };
    match repr {
        RangeRepr::Pair(p) => Ok(Some(p)),
        RangeRepr::Text(s) => {
            let (a, b) = s
                .split_once("..")
                .ok_or_else(|| D::Error::custom(format!("range {s:?}: expected `start..end`")))?;
            let parse = |t: &str| {
                t.trim()
                    .parse::<i64>()
                    .map_err(|e| D::Error::custom(format!("range {s:?}: {e}")))
            };
            Ok(Some((parse(a)?, parse(b)?)))
        }
    }
}

/// Async wait condition attached to a step.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct GateSpec {
    /// One of `human`, `auto`, `command`, `timer`, `external`.
    #[serde(rename = "type")]
    pub r#type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub await_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub approvers: Vec<String>,
}

/// Gate types accepted by `Formula::validate`.
pub const GATE_TYPES: &[&str] = &["human", "auto", "command", "timer", "external"];

/// Result of `Formula::parse`: the model plus non-fatal warnings
/// (unknown / unsupported keys).
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub formula: Formula,
    pub warnings: Vec<String>,
}

/// A step lifted out of the tree, with its parent id. Produced by
/// `Formula::flatten` in pre-order so a pour can create parents first.
#[derive(Debug, Clone, PartialEq)]
pub struct FlatStep {
    pub id: String,
    pub parent: Option<String>,
    pub step: Step,
}
