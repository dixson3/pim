//! Process runs on an instance (P6; contracts.md C12, decisions-P6.md):
//! thin wrappers that run the bound app's `process` builtin through the
//! pinned [`Instance::dispatch_as`], exactly as `pim run ...` does on an
//! opened store. Every write is one atomic apply, so document files,
//! frozen stores, freeze / restore and resume carry runs unchanged.
//!
//! These are **process activation** operations. They are never AppSpec
//! dependency readiness ([`Instance::ready`]); the `process` app enables no
//! readiness builtin.

use std::collections::BTreeMap;

use pim_core::Error;
use pim_document::{Code, Diagnostic};
use serde_json::Value;

use super::{DocumentError, Instance};
use crate::process;

/// Give runtime process errors their §D document code: a core `conflict`
/// carrying `process_definition_changed` becomes that diagnostic (envelope
/// `conflict`), and `ambiguous_alias` (two elements sharing a key) that
/// one (envelope `invalid_args`). Anything else is unchanged.
pub(crate) fn classify(e: DocumentError) -> DocumentError {
    let (code, msg) = match &e {
        DocumentError::Core(Error::Conflict(m)) => {
            match m.strip_prefix(process::PROCESS_DEFINITION_CHANGED) {
                Some(rest) => (Code::ProcessDefinitionChanged, rest),
                None => return e,
            }
        }
        DocumentError::Core(Error::InvalidArgs(m)) => {
            match m.strip_prefix(process::AMBIGUOUS_ALIAS) {
                Some(rest) => (Code::AmbiguousAlias, rest),
                None => return e,
            }
        }
        _ => return e,
    };
    let msg = msg.trim_start_matches(':').trim().to_string();
    DocumentError::Diagnostics(vec![Diagnostic::error(code, None, msg)])
}

/// What `run complete` reports for the running attempt.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CompleteRequest {
    /// The attempt's outputs (a JSON object; `route` drives a downstream
    /// gateway).
    pub outputs: Option<Value>,
    /// The attempt's result (any JSON value, stored verbatim).
    pub result: Option<Value>,
    /// Refuse unless this (id or prefix) is the running attempt; with a
    /// recorded result, an identical submission is acknowledged (ADR 0020).
    pub attempt: Option<String>,
    /// Refuse unless the submitted result has this digest (ADR 0020).
    pub result_sha256: Option<String>,
}

impl Instance {
    fn run_op(
        &mut self,
        op: &str,
        target: &str,
        extra: BTreeMap<String, String>,
        by: Option<&str>,
    ) -> Result<Value, DocumentError> {
        let mut args = extra;
        args.insert("op".into(), op.into());
        args.insert("target".into(), target.into());
        let actor = by.map_or_else(|| self.loaded.actor.clone(), str::to_string);
        let (v, _) = self
            .dispatch_as(&actor, |cx| {
                crate::builtins::run_builtin(cx, "process", &args)
            })
            .map_err(classify)?;
        Ok(v)
    }

    /// Start a run of process `process` (alias or node id): the run id,
    /// every occurrence and the initial actionable set.
    pub fn run_start(&mut self, process: &str, by: Option<&str>) -> Result<Value, DocumentError> {
        self.run_op("start", process, BTreeMap::new(), by)
    }

    /// The actionable occurrences of `run`.
    pub fn run_ready(&mut self, run: &str) -> Result<Value, DocumentError> {
        self.run_op("ready", run, BTreeMap::new(), None)
    }

    /// The state of `run`: occurrences, attempts, selections.
    pub fn run_show(&mut self, run: &str) -> Result<Value, DocumentError> {
        self.run_op("show", run, BTreeMap::new(), None)
    }

    /// Claim occurrence `occurrence` (id or `RUN:ELEMENT`): a new attempt.
    pub fn run_claim(
        &mut self,
        occurrence: &str,
        by: Option<&str>,
    ) -> Result<Value, DocumentError> {
        self.run_op("claim", occurrence, BTreeMap::new(), by)
    }

    /// Complete the running attempt of `occurrence`.
    pub fn run_complete(
        &mut self,
        occurrence: &str,
        req: &CompleteRequest,
        by: Option<&str>,
    ) -> Result<Value, DocumentError> {
        let mut extra = BTreeMap::new();
        if let Some(o) = &req.outputs {
            extra.insert("outputs".into(), o.to_string());
        }
        if let Some(r) = &req.result {
            extra.insert("result".into(), r.to_string());
        }
        if let Some(a) = &req.attempt {
            extra.insert("attempt".into(), a.clone());
        }
        if let Some(d) = &req.result_sha256 {
            extra.insert("result-sha256".into(), d.clone());
        }
        self.run_op("complete", occurrence, extra, by)
    }

    /// Fail the running attempt of `occurrence` (retry or block).
    pub fn run_fail(
        &mut self,
        occurrence: &str,
        reason: Option<&str>,
        attempt: Option<&str>,
        by: Option<&str>,
    ) -> Result<Value, DocumentError> {
        self.run_fail_identified(occurrence, reason, attempt, None, by)
    }

    /// [`Instance::run_fail`] with a claimed result digest (ADR 0020).
    pub fn run_fail_identified(
        &mut self,
        occurrence: &str,
        reason: Option<&str>,
        attempt: Option<&str>,
        result_sha256: Option<&str>,
        by: Option<&str>,
    ) -> Result<Value, DocumentError> {
        let mut extra = BTreeMap::new();
        if let Some(r) = reason {
            extra.insert("reason".into(), r.into());
        }
        if let Some(a) = attempt {
            extra.insert("attempt".into(), a.into());
        }
        if let Some(d) = result_sha256 {
            extra.insert("result-sha256".into(), d.into());
        }
        self.run_op("fail", occurrence, extra, by)
    }
}
