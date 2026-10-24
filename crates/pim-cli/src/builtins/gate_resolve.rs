//! Builtin `gate.resolve`: resolve (or run) a gate's conditions, using the
//! gate semantics in `pim_core::gate`.
//!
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

use std::path::PathBuf;

use clap::{Arg, ArgAction, ArgMatches};
use pim_core::gate::{self, Outcome, ResolveReport, ShellRunner};
use pim_core::{ActorId, Journal, Namespace, NodeId, Result, Store};
use serde_json::{Value, json};

use super::gate_show::{gate_arg, render_state, spec_of};
use super::{Builtin, Invocation};
use crate::config::Ctx;
use crate::store::{OpenMode, actor_for, find_node, with_store};

/// The `gate.resolve` builtin.
pub struct GateResolve;

/// Options of one `gate.resolve` invocation.
#[derive(Debug, Default, Clone)]
pub struct ResolveOpts {
    /// Gate node id (full hex or a unique prefix).
    pub gate: String,
    /// Condition id to resolve / run.
    pub condition: Option<String>,
    /// Record a failure (rejection) instead of a pass.
    pub reject: bool,
    /// Run the gate's command conditions.
    pub run: bool,
    /// Note stored with the result.
    pub reason: Option<String>,
    /// Acting actor.
    pub by: Option<String>,
    /// Working directory for command conditions.
    pub cwd: Option<PathBuf>,
}

impl Builtin for GateResolve {
    fn id(&self) -> &'static str {
        "gate.resolve"
    }

    fn about(&self) -> &'static str {
        "resolve (or run) a gate's conditions; closes it when satisfied"
    }

    fn clap_args(&self) -> Vec<Arg> {
        vec![
            gate_arg(),
            Arg::new("condition")
                .long("condition")
                .value_name("ID")
                .help("Condition id to resolve / run"),
            Arg::new("reject")
                .long("reject")
                .action(ArgAction::SetTrue)
                .conflicts_with("run")
                .help("Record a failure (rejection) instead of a pass"),
            Arg::new("run")
                .long("run")
                .action(ArgAction::SetTrue)
                .help("Run the gate's command conditions"),
            Arg::new("reason")
                .long("reason")
                .value_name("TEXT")
                .help("Note stored with the result"),
            Arg::new("by")
                .long("by")
                .value_name("ACTOR")
                .help("Acting actor (default: $PIM_ACTOR, then $USER, then `cli`)"),
            Arg::new("cwd")
                .long("cwd")
                .value_name("DIR")
                .value_parser(clap::value_parser!(PathBuf))
                .help("Working directory for command conditions"),
        ]
    }

    fn run(&self, inv: &Invocation<'_>, m: &ArgMatches) -> Result<(Value, String)> {
        let s = |k: &str| m.get_one::<String>(k).cloned();
        let opts = ResolveOpts {
            gate: s("gate").unwrap_or_default(),
            condition: s("condition"),
            reject: m.get_flag("reject"),
            run: m.get_flag("run"),
            reason: s("reason"),
            by: s("by"),
            cwd: m.get_one::<PathBuf>("cwd").cloned(),
        };
        run(inv, &opts)
    }
}

/// Resolve a gate in the resolved namespace.
pub fn run(inv: &Invocation<'_>, a: &ResolveOpts) -> Result<(Value, String)> {
    let ctx = Ctx::open(inv.global, inv.cwd, OpenMode::Existing)?;
    let resolved = ctx.resolve(inv.global)?;
    let mut ctx = ctx.for_user_writes(&resolved, inv.global.raw);
    let ns = &resolved.ns;
    let raw = inv.global.raw;
    with_store!(&mut ctx.handle.opened, s => resolve(a, s, ns, raw))
}

fn resolve<J: Journal>(
    a: &ResolveOpts,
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

fn render_report(r: &ResolveReport) -> String {
    let mut out = render_state(&r.state);
    if r.closed_now {
        out.push_str("\ngate closed");
    } else if !r.state.satisfied {
        out.push_str("\ngate stays open");
    }
    out
}
