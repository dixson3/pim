//! `pim prime`: a compact context primer for an agent harness.
//!
//! Emits what an agent needs before it drives `pim`: the binary and schema
//! versions, the JSON envelope contract and exit codes, the command surface,
//! and a read-only summary of the resolved store when one exists. A missing store is not an error: prime
//! is meant to run first, before anything has been written. Nothing is
//! written.

use std::collections::BTreeMap;
use std::path::Path;

use clap::Args;
use pim_core::{Error, Journal, Result, SCHEMA_VERSION};

use crate::config::Ctx;
use crate::store::{self, GlobalArgs, OpenMode, with_store};
use serde::Serialize;
use serde_json::Value;

/// `pim prime` arguments (the store is chosen by the global options).
#[derive(Debug, Args)]
pub struct PrimeArgs {}

#[derive(Debug, Serialize)]
struct CommandInfo {
    name: &'static str,
    summary: &'static str,
}

#[derive(Debug, Serialize)]
struct StoreSummary {
    path: String,
    exists: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    namespaces: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ns: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    app: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    replica: Option<String>,
    nodes: usize,
    open: usize,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    by_kind: BTreeMap<String, usize>,
}

#[derive(Debug, Serialize)]
struct PrimeData {
    version: &'static str,
    schema_version: u32,
    envelope: Value,
    exit_codes: BTreeMap<&'static str, i32>,
    commands: Vec<CommandInfo>,
    store: StoreSummary,
}

const COMMANDS: &[CommandInfo] = &[
    CommandInfo {
        name: "status",
        summary: "version and schema_version; the harness smoke check",
    },
    CommandInfo {
        name: "prime",
        summary: "this primer: envelope contract, commands, store summary",
    },
    CommandInfo {
        name: "ready",
        summary: "actionable nodes in the resolved namespace, per its bound AppSpec",
    },
    CommandInfo {
        name: "formula pour",
        summary: "hydrate a TOML formula into a node DAG (prints id_mapping)",
    },
    CommandInfo {
        name: "gate resolve|show",
        summary: "resolve or inspect a gate node by kind and composition",
    },
    CommandInfo {
        name: "ref add|list|rm",
        summary: "external references on a node",
    },
];

fn summarize(global: &GlobalArgs, cwd: &Path) -> Result<StoreSummary> {
    let local = store::find_local_config(cwd)?;
    let (uri, _) = store::resolve_uri(global, cwd, local.as_ref())?;
    let mut summary = StoreSummary {
        path: uri.to_string(),
        exists: false,
        namespaces: Vec::new(),
        ns: None,
        app: None,
        replica: None,
        nodes: 0,
        open: 0,
        by_kind: BTreeMap::new(),
    };
    let ctx = match Ctx::open(global, cwd, OpenMode::Existing) {
        Ok(ctx) => ctx,
        Err(Error::NotFound(_)) => return Ok(summary),
        Err(e) => return Err(e),
    };
    summary.exists = true;
    summary.replica = Some(ctx.handle.replica.clone());
    summary.namespaces = with_store!(&ctx.handle.opened, s => s.journal().namespaces())?
        .iter()
        .map(|n| n.as_str().to_string())
        .collect();
    // An unresolvable namespace is not an error for a primer.
    let Ok(resolved) = ctx.resolve(global) else {
        return Ok(summary);
    };
    summary.ns = Some(resolved.ns.to_string());
    summary.app = resolved.app().map(str::to_string);
    with_store!(&ctx.handle.opened, s => {
        for node in s.nodes(&resolved.ns) {
            summary.nodes += 1;
            if node.status != "closed" {
                summary.open += 1;
            }
            *summary.by_kind.entry(node.kind.clone()).or_default() += 1;
        }
    });
    Ok(summary)
}

fn render(data: &PrimeData) -> String {
    let mut out = format!(
        "# pim {} (schema_version {})\n\n\
         Agent memory: nodes, typed edges, gates, formulas; journal is truth.\n\n\
         ## Contract\n\
         Always pass `--json`. stdout is one envelope:\n\
         - success: {{\"schema_version\":{},\"ok\":true,\"data\":{{...}}}}\n\
         - error:   {{\"schema_version\":{},\"ok\":false,\"error\":{{\"code\",\"message\",\"details\"}}}}\n\
         Exit codes:",
        data.version, data.schema_version, data.schema_version, data.schema_version
    );
    for (code, exit) in &data.exit_codes {
        out.push_str(&format!(" {code}={exit}"));
    }
    out.push_str("\n\n## Commands\n");
    for c in &data.commands {
        out.push_str(&format!("- `pim {}`: {}\n", c.name, c.summary));
    }
    let s = &data.store;
    out.push_str("\n## Store\n");
    if s.exists {
        out.push_str(&format!(
            "{} (ns {}{}): {} nodes, {} open",
            s.path,
            s.ns.as_deref().unwrap_or("-"),
            s.app
                .as_deref()
                .map(|a| format!(", app {a}"))
                .unwrap_or_default(),
            s.nodes,
            s.open
        ));
        for (kind, n) in &s.by_kind {
            out.push_str(&format!("; {kind}={n}"));
        }
        if !s.namespaces.is_empty() {
            out.push_str(&format!("\nnamespaces: {}", s.namespaces.join(", ")));
        }
    } else {
        out.push_str(&format!("{}: not present (nothing written yet)", s.path));
    }
    out
}

/// Run `pim prime`: returns the JSON `data` payload and its human rendering.
pub fn run(
    _args: &PrimeArgs,
    global: &GlobalArgs,
    cwd: &Path,
    version: &'static str,
) -> Result<(Value, String)> {
    let exit_codes = [
        ("ok", 0),
        ("invalid_args", 2),
        ("not_found", 3),
        ("conflict", 4),
        ("db_busy", 5),
        ("other", 1),
    ]
    .into_iter()
    .collect();
    let data = PrimeData {
        version,
        schema_version: SCHEMA_VERSION,
        envelope: serde_json::json!({
            "success": ["schema_version", "ok", "data"],
            "error": ["schema_version", "ok", "error.code", "error.message", "error.details"],
        }),
        exit_codes,
        commands: COMMANDS
            .iter()
            .map(|c| CommandInfo {
                name: c.name,
                summary: c.summary,
            })
            .collect(),
        store: summarize(global, cwd)?,
    };
    let human = render(&data);
    let value = serde_json::to_value(&data).map_err(|e| Error::Internal(e.to_string()))?;
    Ok((value, human))
}
