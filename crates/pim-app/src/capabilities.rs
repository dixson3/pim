//! The versioned consumer contract: `pim capabilities`, `pim.capabilities()`
//! and Node `capabilities()` (ADR 0020).
//!
//! Author: James Dixson (`dixson3`). License: MIT.
//!
//! The manifest is built from this build alone (no store, no paths, no
//! environment), so every front end of one build returns the identical
//! document. A consumer checks it before instantiating anything:
//! [`check`] refuses a contract version it does not offer or a missing
//! capability with `contract_unsupported` (envelope `unsupported`).

use pim_core::{Error, Result};
use serde_json::{Value, json};

/// Manifest format tag.
pub const FORMAT: &str = "pim-capabilities";
/// Name of the consumer contract.
pub const CONTRACT: &str = "pim-plan-contract";
/// The contract version this build implements.
pub const CONTRACT_VERSION: u64 = 3;
/// Contract versions this build serves (a consumer pinned to any of them
/// is compatible).
pub const COMPATIBLE: &[u64] = &[3];
/// Message prefix of a refused requirement.
pub const CONTRACT_UNSUPPORTED: &str = "contract_unsupported";

fn app(name: &str) -> Value {
    let current = pim_document::shipped_app(name);
    let historical: Vec<&str> = pim_document::bundled::historical_apps()
        .iter()
        .filter(|a| a.name == name)
        .map(|a| a.hash.as_str())
        .collect();
    json!({
        "version": current.map(|a| a.spec.app.version),
        "hash": current.map(|a| a.hash.as_str()),
        "historical": historical,
    })
}

/// Every capability with its version and defining decision.
fn capabilities() -> Value {
    json!({
        "graph_mount": {"version": 1, "adr": "0015",
            "operations": ["graph mount", "graph mounts"]},
        "invoke": {"version": 2, "adr": "0016",
            "operations": ["run invoke", "run invocations", "run caller"],
            "key": ["plan", "owner", "hook", "generation", "attempt"],
            "retry": "--retry [--expect-attempt N] after an attempt ended without success",
            "errors": [
                crate::invoke::INVOCATION_DRIFT,
                crate::invoke::PLAN_MISMATCH,
                crate::invoke::RETRY_NOT_ALLOWED,
                crate::invoke::STALE_GENERATION,
                crate::invoke::RECURSIVE_INVOCATION,
                crate::invoke::DEFINITION_MISMATCH,
            ]},
        "run_outcomes": {"version": 1, "adr": "0017",
            "outcomes": {"nonterminal": ["created", "running", "retrying"],
                         "terminal": process_outcomes()},
            "output_contract": true},
        "run_cancel": {"version": 1, "adr": "0017", "operations": ["run cancel"]},
        "repeat_rounds": {"version": 1, "adr": "0018",
            "operations": ["run repeat", "run rounds"],
            "decisions": ["continue", "accept", "exhaust"]},
        "guarded_close": {"version": 2, "adr": "0019",
            "operations": ["node guard enable", "node guard seal", "node guard show"],
            "requires": ["sealed_hooks", "sealed_plan", "latest_attempt", "recorded_success", "current_generation", "closed_children"]},
        // Version 2: every refusal of a submission carries its reason in
        // `details.contract_code` (one of `contract_codes`).
        "attempt_identity": {"version": 2, "adr": "0020",
            "operations": ["run complete", "run fail", "doc run-complete", "doc run-fail"],
            "attempt": "required by the contract; unidentified submissions are a legacy path",
            "result_digest": "sha256 of canonical JSON {kind, outputs, result} or {kind, reason}",
            "replay": "acknowledged without writing",
            "errors": [
                crate::process::RESULT_CONFLICT,
                crate::process::STALE_ATTEMPT,
                crate::process::UNKNOWN_ATTEMPT,
                crate::process::RESULT_DIGEST_MISMATCH,
            ],
            "contract_code": "details.contract_code",
            "contract_codes": crate::process::ATTEMPT_CONTRACT_CODES},
        "export_restore": export_restore(),
        "offline_inspection": offline_inspection(),
    })
}

#[cfg(feature = "ladybug")]
fn export_restore() -> Value {
    json!({"version": 1, "adr": "0020",
        "backends": ["ladybug", "edn"], "owner_reconcile_backends": ["ladybug"],
        "operations": ["graph export", "graph import", "graph import --fork", "owner reconcile"]})
}

/// Without the Ladybug engine: EDN archives only, no owner.
#[cfg(not(feature = "ladybug"))]
fn export_restore() -> Value {
    json!({"version": 1, "adr": "0020",
        "backends": ["edn"], "owner_reconcile_backends": [],
        "operations": ["graph export", "graph import", "graph import --fork"]})
}

#[cfg(feature = "ladybug")]
fn offline_inspection() -> Value {
    json!({"version": 1, "adr": "0020", "store": "offline:PATH",
        "backends": ["ladybug", "edn"],
        "sources": ["graph export file", "stopped store directory", "edn store file"], "read_only": true})
}

/// Without the Ladybug engine: EDN archives and EDN store files only.
#[cfg(not(feature = "ladybug"))]
fn offline_inspection() -> Value {
    json!({"version": 1, "adr": "0020", "store": "offline:PATH",
        "backends": ["edn"],
        "sources": ["graph export file", "edn store file"], "read_only": true})
}

/// The compiled Cargo features that change what the manifest lists.
fn features() -> Value {
    json!({"ladybug": cfg!(feature = "ladybug")})
}

/// The native engine and owner identity of this build (`null` without the
/// Ladybug engine).
#[cfg(feature = "ladybug")]
fn native() -> Value {
    pim_owner::identity::this_build()
        .ok()
        .and_then(|i| serde_json::to_value(i).ok())
        .unwrap_or(Value::Null)
}

#[cfg(not(feature = "ladybug"))]
fn native() -> Value {
    Value::Null
}

/// Every store backend this build serves. A build without the Ladybug
/// engine omits `ladybug` and `ladybug-memory` (ADR 0020).
fn backends() -> Value {
    // `receipts`: a committed write returns a command receipt.
    // `graph_export`: `graph export` is served. Each value is what the
    // backend is observed to do (crates/pim-cli/tests/capabilities_cli.rs).
    let mut backends = json!({
        "ladybug": {"uri": "ladybug:PATH", "writable": true, "owner": true, "runs": true,
            "receipts": true, "graph_export": true},
        "ladybug-memory": {"uri": "ladybug-memory:", "writable": true, "owner": false, "runs": true,
            "receipts": true, "graph_export": false},
        "offline": {"uri": "offline:PATH", "writable": false, "owner": false, "runs": false,
            "receipts": false, "graph_export": false},
        "edn": {"uri": "edn:PATH", "writable": true, "owner": false, "runs": true,
            "receipts": false, "graph_export": true},
    });
    if !cfg!(feature = "ladybug")
        && let Some(map) = backends.as_object_mut()
    {
        map.remove("ladybug");
        map.remove("ladybug-memory");
    }
    backends
}

fn process_outcomes() -> Value {
    json!(crate::process::TERMINAL_OUTCOMES)
}

/// The manifest without its digest.
fn body() -> Value {
    json!({
        "format": FORMAT,
        "contract": {"name": CONTRACT, "version": CONTRACT_VERSION, "compatible": COMPATIBLE},
        "build": {
            "pim_version": env!("CARGO_PKG_VERSION"),
            "schema_version": pim_core::SCHEMA_VERSION,
            "source_revision": env!("PIM_SOURCE_REVISION"),
            "source_dirty": env!("PIM_SOURCE_DIRTY") == "true",
            "native": native(),
            "features": features(),
        },
        "backends": backends(),
        "apps": {
            "issue": app("issue"),
            "guidance": app("guidance"),
            "provenance": app("provenance"),
            "process": app("process"),
        },
        "capabilities": capabilities(),
    })
}

/// The capability manifest: [`body`] plus `sha256`, the digest of its
/// canonical JSON.
pub fn manifest() -> Value {
    let mut v = body();
    let mut text = String::new();
    pim_core::model::canonical_json(&v, &mut text);
    v["sha256"] = json!(pim_document::source_hash(text.as_bytes()));
    v
}

/// Refuse unless the manifest serves contract `version` (when given) and
/// every capability in `required` (`name` or `name@min_version`).
pub fn check(version: Option<u64>, required: &[String]) -> Result<Value> {
    let m = manifest();
    let mut missing = Vec::new();
    if let Some(v) = version
        && !COMPATIBLE.contains(&v)
    {
        missing.push(format!("contract version {v} (serves {COMPATIBLE:?})"));
    }
    for r in required {
        let (name, min) = match r.split_once('@') {
            Some((n, v)) => (
                n,
                v.parse::<u64>().map_err(|_| {
                    Error::InvalidArgs(format!("capability requirement {r:?}: bad version"))
                })?,
            ),
            None => (r.as_str(), 1),
        };
        match m["capabilities"][name]["version"].as_u64() {
            Some(have) if have >= min => {}
            Some(have) => missing.push(format!("{name}@{min} (have {have})")),
            None => missing.push(format!("{name} (absent)")),
        }
    }
    if missing.is_empty() {
        Ok(m)
    } else {
        Err(Error::Unsupported(format!(
            "{CONTRACT_UNSUPPORTED}: this pim does not offer {}",
            missing.join(", ")
        )))
    }
}

/// `pim capabilities` arguments.
#[derive(Debug, Clone, Default, clap::Args, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilitiesArgs {
    /// Fail unless this contract version is served.
    #[arg(long = "require-contract", value_name = "N")]
    #[serde(default, rename = "require-contract")]
    pub require_contract: Option<u64>,
    /// Fail unless this capability (NAME or NAME@VERSION) is offered (repeatable).
    #[arg(long = "require", value_name = "CAPABILITY")]
    #[serde(default, rename = "require")]
    pub require: Vec<String>,
}

/// Run `pim capabilities`.
pub fn run(args: &CapabilitiesArgs) -> Result<(Value, String)> {
    let m = check(args.require_contract, &args.require)?;
    let human = format!(
        "{} {} (pim {}, revision {}); capabilities: {}",
        CONTRACT,
        CONTRACT_VERSION,
        env!("CARGO_PKG_VERSION"),
        env!("PIM_SOURCE_REVISION"),
        m["capabilities"]
            .as_object()
            .map(|o| o.keys().cloned().collect::<Vec<_>>().join(", "))
            .unwrap_or_default()
    );
    Ok((m, human))
}
