//! The §D surface mapping (ADR 0014): document diagnostics onto
//! the **existing** envelope codes, shared by the CLI and the bindings. No
//! new envelope code is introduced; the document code travels in
//! `details.document_code` and the full list in `details.diagnostics`.
//!
//! | Document codes | Envelope code |
//! | :-- | :-- |
//! | syntax, profile, envelope, vocabulary, app, restore-integrity, `lineage_mismatch` | `invalid_args` |
//! | `app_unresolved` | `not_found` |
//! | `unsupported_*`, `*_unsupported`, `nonrepresentable_value` | `unsupported` |
//! | `appspec_violation` | `appspec_violation` |
//! | `conflict`, `revision_conflict`, `restore_conflict`, `destination_not_empty`, `stale_document`, `process_definition_changed` | `conflict` |
//! | `lock_unavailable` | `db_busy` |

use serde_json::{Map, Value, json};

use super::DocumentError;
use crate::envelope::Envelope;
use pim_document::Code;

/// The envelope code of one document diagnostic code.
pub fn envelope_code(code: Code) -> &'static str {
    match code {
        Code::AppUnresolved => "not_found",
        Code::AppspecViolation => "appspec_violation",
        Code::Conflict
        | Code::RevisionConflict
        | Code::RestoreConflict
        | Code::DestinationNotEmpty
        | Code::StaleDocument
        | Code::ProcessDefinitionChanged => "conflict",
        Code::LockUnavailable => "db_busy",
        Code::NonrepresentableValue => "unsupported",
        c if c.as_str().starts_with("unsupported_") || c.as_str().ends_with("_unsupported") => {
            "unsupported"
        }
        _ => "invalid_args",
    }
}

/// The envelope code of a document error.
pub fn error_code(e: &DocumentError) -> &'static str {
    match e {
        DocumentError::Diagnostics(ds) => {
            ds.first().map_or("invalid_args", |d| envelope_code(d.code))
        }
        DocumentError::Unsupported(_) => "unsupported",
        DocumentError::Core(err) => err.code(),
    }
}

/// `details` for a document error: `{document_code, rule?, diagnostics}`
/// for diagnostics, empty otherwise.
pub fn error_details(e: &DocumentError) -> Map<String, Value> {
    let mut m = Map::new();
    if let DocumentError::Diagnostics(ds) = e {
        if let Some(first) = ds.first() {
            m.insert("document_code".into(), json!(first.code.as_str()));
            if let Some(r) = &first.rule {
                m.insert("rule".into(), json!(r));
            }
        }
        m.insert(
            "diagnostics".into(),
            Value::Array(ds.iter().map(|d| d.to_json()).collect()),
        );
    }
    m
}

/// The error envelope of a document error (exit code from the envelope
/// code, or the core error's own).
///
/// A core `appspec_violation` or `conflict` passed through from app
/// dispatch (for example a `claim` refused by `refuse_if`) gets the same
/// `details` shape: `document_code`, `rule` (appspec violations) and a
/// one-entry `diagnostics` list. Other core errors keep the plain core
/// envelope. A refusal under the attempt contract (ADR 0020) also carries
/// `contract_code`, as it does on a live store. Only `pim doc` uses this;
/// other verbs are unchanged.
pub fn error_envelope(e: &DocumentError) -> Envelope {
    match e {
        DocumentError::Core(err) => {
            let (code, rule) = match err.untagged() {
                pim_core::Error::AppSpecViolation { rule, .. } => {
                    (Code::AppspecViolation, Some(rule.clone()))
                }
                pim_core::Error::Conflict(_) => (Code::Conflict, None),
                _ => return Envelope::from_error(err),
            };
            let mut d = pim_document::Diagnostic::error(code, None, err.to_string());
            d.rule = rule;
            let mut details = error_details(&DocumentError::Diagnostics(vec![d]));
            if let Some(c) = err.contract_code() {
                details.insert(crate::envelope::CONTRACT_CODE.into(), json!(c));
            }
            let mut env = Envelope::error(err.code(), err.to_string(), details);
            if let Envelope::Error { exit_code, .. } = &mut env {
                *exit_code = err.exit_code();
            }
            env
        }
        _ => Envelope::error(error_code(e), e.to_string(), error_details(e)),
    }
}
