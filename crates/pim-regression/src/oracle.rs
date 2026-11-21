//! Oracle evaluation. Checks read the observation JSON only; nothing here
//! re-implements readiness, lifecycle or deletion semantics — the
//! observation came from the real backends and app layer.

use serde_json::Value;

use crate::fixture::{Assertion, Check, Expectation};

/// Look up a dotted path (`nodes.t1.edges_out.0.id`).
pub fn lookup<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
    let mut cur = root;
    for seg in path.split('.') {
        cur = match cur {
            Value::Object(m) => m.get(seg)?,
            Value::Array(a) => a.get(seg.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(cur)
}

/// Evaluate a check. A missing path makes every comparison false except
/// `Absent` (and `Excludes`, whose subject must still exist).
pub fn holds(obs: &Value, check: &Check) -> bool {
    let get = |p: &str| lookup(obs, p).filter(|v| !v.is_null());
    match check {
        Check::Eq { path, value } => {
            get(path) == Some(value) || (value.is_null() && get(path).is_none())
        }
        Check::Ne { path, value } => get(path).is_some_and(|v| v != value),
        Check::Len { path, value } => get(path).is_some_and(|v| match v {
            Value::Array(a) => a.len() == *value,
            Value::Object(m) => m.len() == *value,
            _ => false,
        }),
        Check::Contains { path, value } => get(path)
            .and_then(Value::as_array)
            .is_some_and(|a| a.contains(value)),
        Check::Excludes { path, value } => get(path)
            .and_then(Value::as_array)
            .is_some_and(|a| !a.contains(value)),
        Check::Exists { path } => get(path).is_some(),
        Check::Absent { path } => get(path).is_none(),
        Check::Distinct { path, other } => match (get(path), get(other)) {
            (Some(a), Some(b)) => a != b,
            _ => false,
        },
        Check::Same { path, other } => match (get(path), get(other)) {
            (Some(a), Some(b)) => a == b,
            _ => false,
        },
        Check::Unique { path } => get(path).and_then(Value::as_array).is_some_and(|a| {
            let mut seen = Vec::new();
            a.iter().all(|x| {
                if seen.contains(&x) {
                    false
                } else {
                    seen.push(x);
                    true
                }
            })
        }),
        Check::All { checks } => checks.iter().all(|c| holds(obs, c)),
        Check::Any { checks } => checks.iter().any(|c| holds(obs, c)),
        Check::Not { check } => !holds(obs, check),
    }
}

/// Per-assertion verdict against current code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    /// Expected pass, holds.
    ShippedPass,
    /// Expected defect reproduced with its signature.
    MeasuredDefect,
    /// Accepted target not implemented, as recorded.
    AcceptedUnimplemented,
    /// Expected pass but failed (unowned regression or wrong oracle).
    UnexpectedFailure,
    /// Expected defect, but correct behavior was observed.
    UnexpectedDefectPass,
    /// Expected defect, correct behavior absent, signature changed.
    DefectSignatureChanged,
    /// Accepted target observed to hold although recorded unimplemented.
    UnexpectedGapPass,
}

impl Verdict {
    pub fn is_match(self) -> bool {
        matches!(
            self,
            Verdict::ShippedPass | Verdict::MeasuredDefect | Verdict::AcceptedUnimplemented
        )
    }
}

/// Judge one assertion against the observation it is scoped to.
pub fn judge(a: &Assertion, obs: &Value) -> Verdict {
    let ok = holds(obs, &a.check);
    match a.expect {
        Expectation::Pass if ok => Verdict::ShippedPass,
        Expectation::Pass => Verdict::UnexpectedFailure,
        Expectation::Defect if ok => Verdict::UnexpectedDefectPass,
        Expectation::Defect => match &a.signature {
            Some(sig) if holds(obs, sig) => Verdict::MeasuredDefect,
            _ => Verdict::DefectSignatureChanged,
        },
        Expectation::Gap if ok => Verdict::UnexpectedGapPass,
        Expectation::Gap => Verdict::AcceptedUnimplemented,
    }
}
