//! `pim formula ...` subcommands. `pour` materializes a formula into the
//! resolved namespace (one transactional apply). On a bound namespace the
//! binding's spec validates the poured nodes; `--raw` bypasses it.

use std::collections::BTreeMap;
use std::path::Path;

use clap::{Args, Subcommand};
use pim_core::{ActorId, CommandStore, Error, Namespace, NodeId, Result, Transactional};
use pim_formula::{Formula, PourOptions, PourResult};
use serde::Deserialize;
use serde_json::Value;

use crate::config::{self, Ctx, Resolved};
use crate::store::{GlobalArgs, NodeIds, OpenMode, actor_for, find_node, with_store};

/// `pim formula` arguments.
#[derive(Debug, Args)]
pub struct FormulaArgs {
    #[command(subcommand)]
    pub command: FormulaCommand,
}

/// `pim formula` subcommands.
#[derive(Debug, Subcommand)]
pub enum FormulaCommand {
    /// Pour a formula into the store (like `bd mol pour`).
    Pour(PourArgs),
}

/// `pim formula pour` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PourArgs {
    /// Formula name (searched in .pim/formulas, ~/.pim/formulas) or a path.
    pub formula: String,
    /// Variable substitution `key=value` (repeatable).
    #[arg(long = "var", value_name = "KEY=VALUE")]
    #[serde(default, rename = "var")]
    pub vars: Vec<String>,
    /// Actor recorded on every iota.
    #[arg(long)]
    #[serde(default)]
    pub actor: Option<String>,
    /// Attach the new root under this existing node (parent-child edge).
    #[arg(long)]
    #[serde(default, rename = "attach-to")]
    pub attach_to: Option<String>,
    /// Kind of the root node.
    #[arg(long, default_value = "epic")]
    #[serde(default = "default_root_kind", rename = "root-kind")]
    pub root_kind: String,
    /// Preview what would be created; write nothing.
    #[arg(long)]
    #[serde(default, rename = "dry-run")]
    pub dry_run: bool,
}

fn default_root_kind() -> String {
    "epic".into()
}

/// Pour `formula` into `ns` as one transactional apply. On a bound
/// namespace every created node is stamped with `app` / `app_hash` by
/// `Set` ops appended to the same batch (so the planned content-hash ids,
/// and the edges that reference them, are unchanged).
fn pour_stamped<S: CommandStore>(
    store: &mut S,
    ns: &Namespace,
    formula: &Formula,
    opts: &PourOptions,
    stamp: Option<&Resolved>,
    dry_run: bool,
) -> Result<(PourResult, &'static str)> {
    let plan = formula.plan_pour(store, ns, opts)?;
    let result = PourResult::from_plan(&plan);
    if dry_run {
        return Ok((result, "would create"));
    }
    let expected: Vec<NodeId> = plan.order.iter().map(|k| plan.id_mapping[k]).collect();
    let mut muts = plan.mutations;
    if let Some(r) = stamp {
        muts.extend(config::stamp_sets(&expected, r, opts.by.clone()));
    }
    let report = crate::process::guarded_apply(store, ns, muts)?;
    if report.created != expected {
        return Err(Error::Internal(
            "store assigned ids differ from the planned id_mapping".into(),
        ));
    }
    Ok((result, "created"))
}

/// Run a `pim formula` subcommand: returns the JSON `data` payload and its
/// human rendering.
pub fn run(args: &FormulaArgs, global: &GlobalArgs, cwd: &Path) -> Result<(Value, String)> {
    let mut ctx = Ctx::open(global, cwd, OpenMode::Existing)?;
    run_with(args, global, &mut ctx)
}

/// [`run`] on an already opened store (`global` supplies the namespace,
/// actor and `--raw`; its `store` is not consulted).
pub fn run_with(args: &FormulaArgs, global: &GlobalArgs, ctx: &mut Ctx) -> Result<(Value, String)> {
    match &args.command {
        FormulaCommand::Pour(p) => run_pour(p, global, ctx),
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

fn run_pour(p: &PourArgs, global: &GlobalArgs, ctx: &mut Ctx) -> Result<(Value, String)> {
    let path = Formula::find(&p.formula, &Formula::default_search_paths())?;
    let parsed = Formula::load(&path)?;
    let mut opts = PourOptions {
        vars: parse_vars(&p.vars)?,
        by: if global.raw {
            Some(ActorId::new(actor_for(
                p.actor.as_deref(),
                global.actor.as_deref(),
                true,
            )))
        } else {
            p.actor.as_deref().map(ActorId::new)
        },
        root_kind: p.root_kind.clone(),
        attach_to: None,
        ..PourOptions::default()
    };
    let resolved = ctx.resolve(global)?;
    if !global.raw
        && let Some(spec) = &resolved.spec
    {
        ctx.handle.opened.set_spec(Some(spec.clone()));
    }
    let stamp = (!global.raw).then_some(&resolved);
    // One complete command: attachment lookup, the pour and its id preview
    // commit together or not at all.
    let (result, verb, ids) = with_store!(&mut ctx.handle.opened, s => s.transaction(|s| -> Result<_> {
        opts.attach_to = p.attach_to.as_deref().map(|raw| {
            let raw = raw.trim();
            // Preserve full-ID cross-namespace attachments. Short prefixes
            // resolve only within the selected namespace; core validates the
            // final edge destination when the pour is applied.
            if raw.len() == NodeId::ZERO.as_bytes().len() * 2 {
                NodeId::parse(raw)
            } else {
                find_node(s, &resolved.ns, raw)
            }
        }).transpose()?;
        let (result, verb) = pour_stamped(s, &resolved.ns, &parsed.formula, &opts, stamp, p.dry_run)?;
        let ids = NodeIds::with_planned(s, &resolved.ns, result.id_mapping.values().copied())?;
        Ok((result, verb, ids))
    }))?;
    let mut human = format!(
        "{verb} {} nodes from formula {:?}; root {}",
        result.created,
        parsed.formula.formula,
        ids.display(&result.new_epic_id)
    );
    for (k, id) in &result.id_mapping {
        human.push_str(&format!("\n  {k} -> {}", ids.display(id)));
    }
    for w in &parsed.warnings {
        human.push_str(&format!("\nwarning: {w}"));
    }
    let data =
        serde_json::to_value(&result).map_err(|e| Error::Internal(format!("serialize: {e}")))?;
    Ok((data, human))
}
