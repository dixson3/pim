//! `pim prime`: a compact context primer for an agent harness.
//!
//! Emits what an agent needs before it drives `pim`: the binary and schema
//! versions, the JSON envelope contract and exit codes, the command surface,
//! and a read-only summary of the local store (`--db`, default
//! `.pim/pim.db`) when one exists. A missing store is not an error: prime
//! is meant to run first, before anything has been written. Nothing is
//! written.

use std::collections::BTreeMap;
use std::path::PathBuf;

use clap::Args;
use pim_core::{Error, Journal, Namespace, ReplicaId, Result, SCHEMA_VERSION, Store};
use pim_sqlite::SqliteJournal;
use serde::Serialize;
use serde_json::Value;

/// `pim prime` arguments.
#[derive(Debug, Args)]
pub struct PrimeArgs {
    /// SQLite journal to summarize (skipped if it does not exist).
    #[arg(long, default_value = ".pim/pim.db")]
    db: PathBuf,
    /// Namespace to summarize.
    #[arg(long, default_value = "local")]
    ns: String,
}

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
    ns: String,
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
        summary: "actionable nodes derived from an AppSpec (--app, --iotas)",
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
        summary: "external references on a node (sqlite --db or --git)",
    },
];

fn summarize(args: &PrimeArgs) -> Result<StoreSummary> {
    let mut summary = StoreSummary {
        path: args.db.display().to_string(),
        exists: args.db.exists(),
        namespaces: Vec::new(),
        ns: args.ns.clone(),
        nodes: 0,
        open: 0,
        by_kind: BTreeMap::new(),
    };
    if !summary.exists {
        return Ok(summary);
    }
    let journal = SqliteJournal::open(&args.db)?;
    summary.namespaces = journal
        .namespaces()?
        .iter()
        .map(|n| n.as_str().to_string())
        .collect();
    let store = Store::open(journal, ReplicaId::new("pim-prime"))?;
    let ns = Namespace::new(args.ns.clone());
    for node in store.nodes(&ns) {
        summary.nodes += 1;
        if node.status != "closed" {
            summary.open += 1;
        }
        *summary.by_kind.entry(node.kind.clone()).or_default() += 1;
    }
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
            "{} (ns {}): {} nodes, {} open",
            s.path, s.ns, s.nodes, s.open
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
pub fn run(args: &PrimeArgs, version: &'static str) -> Result<(Value, String)> {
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
        store: summarize(args)?,
    };
    let human = render(&data);
    let value = serde_json::to_value(&data).map_err(|e| Error::Internal(e.to_string()))?;
    Ok((value, human))
}
