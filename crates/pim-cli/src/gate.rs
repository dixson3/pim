//! `pim gate ...` subcommands over the resolved store, using the gate
//! semantics in `pim_core::gate`.
//!
//! `pim gate resolve <GATE>`:
//! * `--run`: run the gate's command conditions (pass iff exit code 0);
//! * otherwise report a `human` / `external` condition as passed
//!   (`--reject` records a failure instead; `--condition` picks one);
//! * with no flags on a gate that has no reportable condition open for the
//!   actor, pending command conditions are run, or (none) timers are
//!   re-checked.
//!
//! The gate closes only when its composition holds; a failing outcome is
//! recorded and the gate stays open. A recorded failure is a successful
//! command (exit 0, `ok: true`) — inspect `data.state.satisfied`.

use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use pim_core::gate::{self, GateSpec, GateState, Outcome, ResolveReport, ShellRunner};
use pim_core::{ActorId, Error, Journal, Namespace, NodeId, Result, Store};
use serde_json::{Value, json};

use crate::config::Ctx;
use crate::store::{GlobalArgs, OpenMode, actor_for, find_node, with_store};

/// `pim gate` arguments.
#[derive(Debug, Args)]
pub struct GateArgs {
    #[command(subcommand)]
    command: GateCommand,
}

#[derive(Debug, Subcommand)]
enum GateCommand {
    /// Resolve (or run) a gate's conditions; closes it when satisfied.
    Resolve(ResolveArgs),
    /// Show a gate's evaluated state.
    Show(ShowArgs),
}

#[derive(Debug, Args)]
struct ResolveArgs {
    /// Gate node id (full hex or a unique prefix).
    gate: String,
    /// Condition id to resolve / run.
    #[arg(long)]
    condition: Option<String>,
    /// Record a failure (rejection) instead of a pass.
    #[arg(long, conflicts_with = "run")]
    reject: bool,
    /// Run the gate's command conditions.
    #[arg(long)]
    run: bool,
    /// Note stored with the result.
    #[arg(long)]
    reason: Option<String>,
    /// Acting actor (default: $PIM_ACTOR, then $USER, then `cli`).
    #[arg(long)]
    by: Option<String>,
    /// Working directory for command conditions.
    #[arg(long)]
    cwd: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct ShowArgs {
    /// Gate node id (full hex or a unique prefix).
    gate: String,
}

/// Run a `pim gate` subcommand: returns the JSON `data` payload and its
/// human rendering.
pub fn run(args: &GateArgs, global: &GlobalArgs, cwd: &Path) -> Result<(Value, String)> {
    let ctx = Ctx::open(global, cwd, OpenMode::Existing)?;
    let resolved = ctx.resolve(global)?;
    let mut ctx = ctx.for_user_writes(&resolved, global.raw);
    let ns = &resolved.ns;
    with_store!(&mut ctx.handle.opened, s => match &args.command {
        GateCommand::Resolve(r) => run_resolve(r, s, ns, global.raw),
        GateCommand::Show(a) => run_show(a, s, ns),
    })
}

fn run_resolve<J: Journal>(
    a: &ResolveArgs,
    store: &mut Store<J>,
    ns: &Namespace,
    raw: bool,
) -> Result<(Value, String)> {
    let id = find_node(store, ns, &a.gate)?;
    let by = ActorId::new(actor_for(a.by.as_deref(), raw));
    let runner = ShellRunner { cwd: a.cwd.clone() };

    let report = if a.run {
        gate::run_commands(store, ns, id, a.condition.as_deref(), &runner, by)?
    } else if a.condition.is_some() || a.reject || has_reportable(store, &id, &by)? {
        let outcome = if a.reject {
            Outcome::Fail
        } else {
            Outcome::Pass
        };
        gate::resolve(
            store,
            ns,
            id,
            a.condition.as_deref(),
            outcome,
            by,
            a.reason.clone(),
        )?
    } else if has_open_commands(store, &id)? {
        gate::run_commands(store, ns, id, None, &runner, by)?
    } else {
        gate::check(store, ns, id, by, gate::now_ms())?
    };
    let human = render_report(&report);
    Ok((report_json(&report), human))
}

fn spec_of<J: Journal>(store: &Store<J>, id: &NodeId) -> Result<(pim_core::Node, GateSpec)> {
    let node = store
        .get(id)
        .ok_or_else(|| Error::NotFound(format!("node {}", id.short())))?
        .clone();
    let spec = GateSpec::from_node(&node)?
        .ok_or_else(|| Error::InvalidArgs(format!("node {} is not a gate", id.short())))?;
    Ok((node, spec))
}

/// True if a human/external condition is open and resolvable by `by`.
fn has_reportable<J: Journal>(store: &Store<J>, id: &NodeId, by: &ActorId) -> Result<bool> {
    let (node, spec) = spec_of(store, id)?;
    let state = gate::gate_state(&node, gate::now_ms())?;
    Ok(spec.conditions.iter().zip(&state.conditions).any(|(c, s)| {
        c.kind.is_reportable()
            && !s.satisfied
            && c.approver.as_deref().is_none_or(|ap| ap == by.as_str())
    }))
}

fn has_open_commands<J: Journal>(store: &Store<J>, id: &NodeId) -> Result<bool> {
    let (node, _) = spec_of(store, id)?;
    let state = gate::gate_state(&node, gate::now_ms())?;
    Ok(state
        .conditions
        .iter()
        .any(|c| c.kind == gate::GateKind::Command && !c.satisfied))
}

fn report_json(r: &ResolveReport) -> Value {
    let recorded: Vec<Value> = r
        .recorded
        .iter()
        .map(|(id, res)| {
            let mut v = serde_json::to_value(res).unwrap_or(Value::Null);
            v["condition"] = json!(id);
            v
        })
        .collect();
    json!({
        "gate": r.state.gate,
        "recorded": recorded,
        "closed_now": r.closed_now,
        "state": r.state,
    })
}

fn render_state(s: &GateState) -> String {
    let status = if s.closed {
        "closed"
    } else if s.satisfied {
        "satisfied"
    } else {
        "open"
    };
    let mut out = format!(
        "gate {}: {status} ({} of {} required passed)",
        s.gate.short(),
        s.passed,
        s.required
    );
    for c in &s.conditions {
        let mark = if c.satisfied { "pass" } else { "wait" };
        let mut line = format!("\n  [{mark}] {} ({})", c.id, c.kind);
        if let Some(r) = &c.result {
            if let Some(code) = r.exit_code {
                line.push_str(&format!(" exit {code}"));
            }
            if let Some(d) = &r.detail {
                line.push_str(&format!(": {d}"));
            }
        }
        out.push_str(&line);
    }
    out
}

fn render_report(r: &ResolveReport) -> String {
    let mut out = render_state(&r.state);
    if r.closed_now {
        out.push_str("\ngate closed");
    } else if !r.state.satisfied {
        out.push_str("\ngate stays open");
    }
    out
}

fn run_show<J: Journal>(a: &ShowArgs, store: &Store<J>, ns: &Namespace) -> Result<(Value, String)> {
    let id = find_node(store, ns, &a.gate)?;
    let (node, _) = spec_of(store, &id)?;
    let state = gate::gate_state(&node, gate::now_ms())?;
    let human = render_state(&state);
    Ok((serde_json::to_value(&state).unwrap_or(Value::Null), human))
}
