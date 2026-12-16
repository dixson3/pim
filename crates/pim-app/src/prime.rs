//! `pim prime`: a compact context primer for an agent harness.
//!
//! Emits what an agent needs before it drives `pim`: the binary and schema
//! versions, the JSON envelope contract and exit codes, the global options
//! and their resolution order, the generic verbs, the app verbs of the
//! resolved namespace (when it is bound), and a read-only summary of the
//! resolved store. A missing store is not an error: prime is meant to run
//! first, before anything has been written. Nothing is written.

use std::collections::BTreeMap;
use std::path::Path;

use clap::Args;
use pim_core::{Error, Result, SCHEMA_VERSION};
use serde::Serialize;
use serde_json::{Value, json};

use crate::config::Ctx;
use crate::store::{self, GlobalArgs, OpenMode, with_store};

/// `pim prime` arguments (the store is chosen by the global options).
#[derive(Debug, Args, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrimeArgs {}

#[derive(Debug, Serialize)]
struct CommandInfo {
    name: String,
    summary: String,
    /// For an app verb enabled from the builtin registry: its id.
    #[serde(skip_serializing_if = "Option::is_none")]
    builtin: Option<String>,
}

#[derive(Debug, Serialize)]
struct BindingSummary {
    namespace: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    app: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hash: Option<String>,
    default: bool,
    ambiguous: bool,
}

#[derive(Debug, Serialize)]
struct StoreSummary {
    path: String,
    exists: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    namespaces: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    bindings: Vec<BindingSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ns: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    app: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    replica: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    unresolved: Option<String>,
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
    global_options: Vec<CommandInfo>,
    resolution: Value,
    commands: Vec<CommandInfo>,
    app_commands: Vec<CommandInfo>,
    store: StoreSummary,
}

const GLOBAL_OPTIONS: &[(&str, &str)] = &[
    (
        "--json",
        "emit one JSON envelope on stdout (always pass it)",
    ),
    (
        "--store <ladybug:DIR|ladybug-memory:|edn:PATH|offline:PATH>",
        "the physical store (new projects default to EDN); edn:PATH keeps the store in one \
         EDN file, with no owner",
    ),
    (
        "--namespace <NS>",
        "the sub-store / app instance to operate on",
    ),
    (
        "--app <NAME[@HASH]>",
        "assert the namespace's bound app (conflict if it differs)",
    ),
    ("--replica <ID>", "replica id stamped on new iotas"),
    (
        "--raw",
        "bypass AppSpec validation; actor recorded as raw:<actor>",
    ),
    (
        "--sidecar-log",
        "edn: stores only: journal this and every later command to NAME-log.edn beside the \
         store file; on init of a new store, record :log :sidecar",
    ),
    (
        "--compress-on-close",
        "edn: stores only: after the command succeeds, compress the store to its current state",
    ),
    (
        "--lock-timeout-ms <MS>",
        "the longest the command waits for locks in total, in milliseconds: the edn: store lock \
         (default $PIM_EDN_LOCK_TIMEOUT_MS, else 10000) and, on a pim doc subcommand that takes \
         the flag, the instance-file lock; accepted with no effect anywhere else",
    ),
];

const RESOLUTION_STORE: &[&str] = &[
    "--store",
    ".pim/pim.json `store` (nearest, searching upward)",
    "inside Git: <git-common-dir>/pim (shared by worktrees); outside Git: <cwd>/.pim",
    "in that directory: an existing LadybugDB store named store, otherwise edn:store.edn",
];
const RESOLUTION_NS: &[&str] = &[
    "--namespace",
    ".pim/pim.json `default_namespace`",
    "_config settings.default_namespace (pim namespace default / pim init)",
    "otherwise invalid_args",
];
const RESOLUTION_APP: &[&str] = &[
    "the namespace's active binding in _config (pim app bind / pim init)",
    "--app must match it (conflict); --app on an unbound namespace is invalid_args",
    "unbound and no --app: generic mode (no validation, no app verbs)",
];

const COMMANDS: &[(&str, &str)] = &[
    (
        "status",
        "version and schema_version; the harness smoke check",
    ),
    ("prime", "this primer"),
    (
        "init [--app issue|guidance|provenance|process|FILE] [--namespace NS] [--force]",
        "create the store, import+bind the app, set the default namespace; writes .pim/pim.json \
         only for --store or outside a Git repository",
    ),
    (
        "app import|export|list|show|bind|unbind",
        "AppSpec documents in the journal and namespace bindings",
    ),
    (
        "namespace list|create|default",
        "namespaces and the default",
    ),
    (
        "compress [PATH] [--log inline|sidecar] [--redact-value TEXT]... [--redact-values-file FILE]",
        "edn: stores only: rewrite the store file as its current state and remove the sidecar \
         log; history (events, actors, command boundaries) is dropped. --redact-value / \
         --redact-values-file (one literal per line) also replace every value that contains \
         the exact text by a fixed marker; a literal in a name, id, label, _config node, \
         process definition or value PIM reads back refuses the command",
    ),
    (
        "node create --kind K [--prop k=v] [--label L]",
        "create a node (validated + stamped on a bound namespace)",
    ),
    (
        "node show|update|close|reopen|rm|list",
        "read and change nodes",
    ),
    (
        "edge add FROM TO --type T [--to-namespace NS]",
        "typed edge from -> to (from depends on to); cycles of blocking types are rejected",
    ),
    ("edge rm|list", "remove / list a node's edges"),
    (
        "label add|rm ID LABEL",
        "labels (exclusive label sets enforced by the app)",
    ),
    ("comment ID TEXT", "append a comment"),
    ("ref add|list|rm", "external references on a node"),
];

fn infos(rows: &[(&str, &str)]) -> Vec<CommandInfo> {
    rows.iter()
        .map(|(n, s)| CommandInfo {
            name: (*n).to_string(),
            summary: (*s).to_string(),
            builtin: None,
        })
        .collect()
}

fn summarize(global: &GlobalArgs, cwd: &Path) -> Result<(StoreSummary, Vec<CommandInfo>)> {
    let local = store::find_local_config(cwd)?;
    let (uri, _) = store::resolve_uri(global, cwd, local.as_ref())?;
    let mut summary = StoreSummary {
        path: uri.to_string(),
        exists: false,
        namespaces: Vec::new(),
        bindings: Vec::new(),
        ns: None,
        app: None,
        replica: None,
        unresolved: None,
        nodes: 0,
        open: 0,
        by_kind: BTreeMap::new(),
    };
    let ctx = match Ctx::open(global, cwd, OpenMode::ReadOnly) {
        Ok(ctx) => ctx,
        Err(Error::NotFound(_)) => return Ok((summary, Vec::new())),
        Err(e) => return Err(e),
    };
    summary.exists = true;
    summary.replica = Some(ctx.handle.replica.clone());
    summary.namespaces =
        with_store!(&ctx.handle.opened, s => pim_core::CommandStore::journal_namespaces(s))?
            .iter()
            .map(|n| n.as_str().to_string())
            .collect();
    let default = ctx
        .view
        .settings
        .as_ref()
        .and_then(|s| s.default_namespace.clone());
    summary.bindings = ctx
        .view
        .known_namespaces()
        .into_iter()
        .map(|ns| {
            let spec = ctx
                .view
                .binding(&ns)
                .and_then(|b| ctx.view.spec_by_node(&b.appspec));
            BindingSummary {
                app: spec.map(|s| s.name.clone()),
                hash: spec.map(|s| s.hash.clone()),
                default: default.as_deref() == Some(ns.as_str()),
                ambiguous: ctx.view.is_ambiguous(&ns),
                namespace: ns,
            }
        })
        .collect();
    // An unresolvable namespace is not an error for a primer.
    let resolved = match ctx.resolve(global) {
        Ok(r) => r,
        Err(e) => {
            summary.unresolved = Some(e.to_string());
            return Ok((summary, Vec::new()));
        }
    };
    summary.ns = Some(resolved.ns.to_string());
    summary.app = resolved.app().map(str::to_string);
    let nodes =
        with_store!(&ctx.handle.opened, s => pim_core::GraphRead::nodes_in(s, &resolved.ns))?;
    for node in nodes {
        if node.tombstoned {
            continue;
        }
        summary.nodes += 1;
        if node.status != "closed" {
            summary.open += 1;
        }
        *summary.by_kind.entry(node.kind.clone()).or_default() += 1;
    }
    let app_commands = resolved
        .spec
        .iter()
        .flat_map(|spec| &spec.commands)
        .map(|c| {
            if let Some(b) = c.builtin.as_deref().and_then(crate::builtins::lookup) {
                return CommandInfo {
                    name: crate::builtins::usage(b, &c.name),
                    summary: c.description.clone().unwrap_or_else(|| b.about().into()),
                    builtin: Some(b.id().into()),
                };
            }
            let mut usage = c.name.clone();
            for a in &c.args {
                let v = if a.node {
                    "NODE".to_string()
                } else {
                    a.name.to_ascii_uppercase()
                };
                let part = if a.positional {
                    v
                } else {
                    format!("--{} {v}", a.name)
                };
                if a.required && a.default.is_none() {
                    usage.push_str(&format!(" {part}"));
                } else {
                    usage.push_str(&format!(" [{part}]"));
                }
            }
            CommandInfo {
                name: usage,
                summary: c.description.clone().unwrap_or_default(),
                builtin: None,
            }
        })
        .collect();
    Ok((summary, app_commands))
}

fn render(data: &PrimeData) -> String {
    let mut out = format!(
        "# pim {} (schema_version {})\n\n\
         Agent memory: nodes, typed edges, gates; journal is truth.\n\n\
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
    out.push_str("\n\n## Global options (any position)\n");
    for c in &data.global_options {
        out.push_str(&format!("- `{}`: {}\n", c.name, c.summary));
    }
    out.push_str("\n## Resolution order\n");
    for (what, key) in [
        ("store", "store"),
        ("namespace", "namespace"),
        ("app", "app"),
    ] {
        let steps: Vec<&str> = data.resolution[key]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        out.push_str(&format!("- {what}: {}\n", steps.join(" -> ")));
    }
    out.push_str(
        "\n## Generic verbs (act on the DAG's shape; spec-dependent verbs are app verbs)\n",
    );
    for c in &data.commands {
        out.push_str(&format!("- `pim {}`: {}\n", c.name, c.summary));
    }
    let s = &data.store;
    if !data.app_commands.is_empty() {
        out.push_str(&format!(
            "\n## App verbs ({} on namespace {})\n",
            s.app.as_deref().unwrap_or("?"),
            s.ns.as_deref().unwrap_or("?")
        ));
        for c in &data.app_commands {
            let via = c
                .builtin
                .as_deref()
                .map(|b| format!(" (builtin `{b}`)"))
                .unwrap_or_default();
            out.push_str(&format!("- `pim {}`: {}{via}\n", c.name, c.summary));
        }
    }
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
        for b in &s.bindings {
            out.push_str(&format!(
                "\n- {}{}: {}{}",
                b.namespace,
                if b.default { " (default)" } else { "" },
                b.app.as_deref().unwrap_or("generic"),
                if b.ambiguous { " [ambiguous]" } else { "" }
            ));
        }
        if let Some(u) = &s.unresolved {
            out.push_str(&format!("\nnamespace unresolved: {u}"));
        }
    } else {
        out.push_str(&format!(
            "{}: not present (nothing written yet; run `pim init`)",
            s.path
        ));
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
    // One lock-wait budget for every open the primer makes.
    let _budget = crate::edn::LockBudget::enter(None);
    let exit_codes = [
        ("ok", 0),
        ("invalid_args", 2),
        ("appspec_violation", 2),
        ("not_found", 3),
        ("conflict", 4),
        ("db_busy", 5),
        ("other", 1),
    ]
    .into_iter()
    .collect();
    let (store, app_commands) = summarize(global, cwd)?;
    let data = PrimeData {
        version,
        schema_version: SCHEMA_VERSION,
        envelope: json!({
            "success": ["schema_version", "ok", "data"],
            "error": ["schema_version", "ok", "error.code", "error.message", "error.details"],
        }),
        exit_codes,
        global_options: infos(GLOBAL_OPTIONS),
        resolution: json!({
            "store": RESOLUTION_STORE,
            "namespace": RESOLUTION_NS,
            "app": RESOLUTION_APP,
        }),
        commands: infos(COMMANDS),
        app_commands,
        store,
    };
    let human = render(&data);
    let value = serde_json::to_value(&data).map_err(|e| Error::Internal(e.to_string()))?;
    Ok((value, human))
}
