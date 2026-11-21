//! Synthesized (non-oracle-file) checks, computed by ONE function for both
//! the producer (runner) and the consumer (certify). A report can therefore
//! never assert a derived verdict that its own evidence does not support
//! (review H1).
//!
//! | Cell kind | Derived checks |
//! | :-- | :-- |
//! | library `live` | `<F>.steps-as-declared`, recomputed from the step scopes |
//! | library `reopen`/`rebuild`/`full-wal` (set ≠ target) | `<F>.<set>.stage-equivalence.<stage>` against the LIVE cell's observation |
//! | `replay-exact` | `<F>.exact.*` from the recorded exact-identity block |
//! | `sync:<s>` | `<F>.sync.<s>.*` from the recorded schedule block |
//! | defect, CLI, rust-facade | none (oracle files only) |

use serde_json::Value;

use crate::fixture::{Authority, CellSpec, Expectation};
use crate::oracle::Verdict;
use crate::result::AssertionResult;

pub const P2_SOURCE: &str =
    "accepted P2 reload/identity boundary (docs/regression/current-format-contract.md)";

/// The live cell a non-live logical cell is compared with.
pub fn live_cell_id(spec: &CellSpec) -> Option<String> {
    (spec.surface == "library"
        && matches!(spec.stage.as_str(), "reopen" | "rebuild" | "full-wal")
        && spec.set != "target")
        .then(|| format!("{}.{}/{}/library/live", spec.family, spec.set, spec.backend))
}

/// Ids of step scopes whose declared expectation was not met. Callers run
/// [`crate::evidence::check`] first, which recomputes every
/// `expectation_met` from the declared expectation and the observed
/// outcome, and requires every fixture step.
pub fn unmet(obs: &Value) -> Result<Vec<String>, String> {
    let scopes = obs
        .get("scopes")
        .and_then(Value::as_object)
        .ok_or("live observation has no step scopes")?;
    Ok(scopes
        .iter()
        .filter(|(_, v)| {
            v.get("expectation_met")
                .is_some_and(|m| m != &Value::Bool(true))
        })
        .map(|(k, _)| k.clone())
        .collect())
}

/// `(id, description, ok)` for every derived check of `spec`.
pub fn checks(
    spec: &CellSpec,
    obs: &Value,
    live: Option<&Value>,
) -> Result<Vec<(String, String, bool)>, String> {
    let f = &spec.family;
    if spec.surface == "library"
        && spec.stage == "live"
        && matches!(spec.set.as_str(), "main" | "calibration" | "target")
    {
        // Only logical fixtures have a live stage.
        let bad = unmet(obs)?;
        return Ok(vec![(
            format!("{f}.steps-as-declared"),
            format!(
                "every load step succeeded or was rejected exactly as declared, with zero journal change on rejection (unmet: {bad:?})"
            ),
            bad.is_empty(),
        )]);
    }
    if live_cell_id(spec).is_some() {
        let live = live.ok_or_else(|| {
            format!(
                "{}: stage equivalence needs the live cell's observation",
                spec.id
            )
        })?;
        let diff = crate::runner::stage_equivalent(live, obs);
        return Ok(vec![(
            format!("{f}.{}.stage-equivalence.{}", spec.set, spec.stage),
            format!("stable observation equals the live load (differs in: {diff:?})"),
            diff.is_empty(),
        )]);
    }
    if spec.stage == "replay-exact" {
        if obs.get("exact").is_none() {
            return Err(format!("{}: no exact-identity block", spec.id));
        }
        return Ok(crate::replay::exact_checks(obs)
            .into_iter()
            .map(|(i, d, ok)| (format!("{f}.exact.{i}"), d, ok))
            .collect());
    }
    if let Some(s) = spec.stage.strip_prefix("sync:") {
        if obs.get("sync").is_none() {
            return Err(format!("{}: no schedule block", spec.id));
        }
        return Ok(crate::sync::checks(s, obs)
            .into_iter()
            .map(|(i, d, ok)| (format!("{f}.sync.{s}.{i}"), d, ok))
            .collect());
    }
    Ok(Vec::new())
}

/// Derived checks as assertion results.
pub fn assertions(
    spec: &CellSpec,
    obs: &Value,
    live: Option<&Value>,
) -> Result<Vec<AssertionResult>, String> {
    Ok(checks(spec, obs, live)?
        .into_iter()
        .map(|(id, description, ok)| AssertionResult {
            id,
            authority: Authority::Accepted,
            source: vec![P2_SOURCE.into()],
            description,
            expect: Expectation::Pass,
            verdict: if ok {
                Verdict::ShippedPass
            } else {
                Verdict::UnexpectedFailure
            },
            owner: None,
        })
        .collect())
}
