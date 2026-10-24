//! `pim formula ...` subcommands. `pour` materializes a formula into a
//! SQLite-backed store via `pim_formula::pour` (one transactional apply).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use pim_core::{ActorId, Error, Namespace, NodeId, ReplicaId, Result, Store};
use pim_formula::{Formula, PourOptions, PourResult, pour};
use pim_sqlite::SqliteJournal;
use serde_json::Value;

/// `pim formula` arguments.
#[derive(Debug, Args)]
pub struct FormulaArgs {
    #[command(subcommand)]
    command: FormulaCommand,
}

#[derive(Debug, Subcommand)]
enum FormulaCommand {
    /// Pour a formula into the store (like `bd mol pour`).
    Pour(PourArgs),
}

#[derive(Debug, Args)]
struct PourArgs {
    /// Formula name (searched in .pim/formulas, ~/.pim/formulas) or a path.
    formula: String,
    /// Variable substitution `key=value` (repeatable).
    #[arg(long = "var", value_name = "KEY=VALUE")]
    vars: Vec<String>,
    /// SQLite journal path.
    #[arg(long, default_value = ".pim/pim.db")]
    db: PathBuf,
    /// Namespace to pour into.
    #[arg(long, default_value = "local")]
    ns: String,
    /// Actor recorded on every iota.
    #[arg(long)]
    actor: Option<String>,
    /// Attach the new root under this existing node (parent-child edge).
    #[arg(long)]
    attach_to: Option<String>,
    /// Kind of the root node.
    #[arg(long, default_value = "epic")]
    root_kind: String,
    /// Preview what would be created; write nothing.
    #[arg(long)]
    dry_run: bool,
}

/// Run a `pim formula` subcommand: returns the JSON `data` payload and its
/// human rendering.
pub fn run(args: &FormulaArgs, global: &crate::store::GlobalArgs) -> Result<(Value, String)> {
    match &args.command {
        FormulaCommand::Pour(p) => run_pour(
            p,
            global
                .replica
                .as_deref()
                .unwrap_or(crate::store::DEFAULT_REPLICA),
        ),
    }
}

fn parse_vars(raw: &[String]) -> Result<BTreeMap<String, String>> {
    raw.iter()
        .map(|kv| {
            kv.split_once('=')
                .map(|(k, v)| (k.trim().to_string(), v.to_string()))
                .filter(|(k, _)| !k.is_empty())
                .ok_or_else(|| Error::InvalidArgs(format!("--var {kv:?}: expected KEY=VALUE")))
        })
        .collect()
}

fn open_store(db: &Path, replica: &str) -> Result<Store<SqliteJournal>> {
    if let Some(dir) = db.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    Store::open(SqliteJournal::open(db)?, ReplicaId::new(replica))
}

fn run_pour(p: &PourArgs, replica: &str) -> Result<(Value, String)> {
    let path = Formula::find(&p.formula, &Formula::default_search_paths())?;
    let parsed = Formula::load(&path)?;
    let opts = PourOptions {
        vars: parse_vars(&p.vars)?,
        by: p.actor.as_deref().map(ActorId::new),
        root_kind: p.root_kind.clone(),
        attach_to: p.attach_to.as_deref().map(NodeId::parse).transpose()?,
        ..PourOptions::default()
    };
    let ns = Namespace::new(p.ns.as_str());
    let mut store = open_store(&p.db, replica)?;
    let (result, verb) = if p.dry_run {
        let plan = parsed.formula.plan_pour(&store, &ns, &opts)?;
        (PourResult::from_plan(&plan), "would create")
    } else {
        (pour(&mut store, &ns, &parsed.formula, &opts)?, "created")
    };
    let mut human = format!(
        "{verb} {} nodes from formula {:?}; root {}",
        result.created, parsed.formula.formula, result.new_epic_id
    );
    for (k, id) in &result.id_mapping {
        human.push_str(&format!("\n  {k} -> {}", id.short()));
    }
    for w in &parsed.warnings {
        human.push_str(&format!("\nwarning: {w}"));
    }
    let data =
        serde_json::to_value(&result).map_err(|e| Error::Internal(format!("serialize: {e}")))?;
    Ok((data, human))
}
