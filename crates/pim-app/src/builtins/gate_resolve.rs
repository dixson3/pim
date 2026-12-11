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

use std::collections::BTreeMap;
use std::path::PathBuf;

use pim_core::gate::{self, Outcome, ResolveReport, ShellRunner};
use pim_core::{ActorId, CommandStore, Error, Namespace, NodeId, Result};
use serde_json::{Value, json};

use super::gate_show::{GATE_ARG, render_state, spec_of};
use super::{ArgDef, Builtin};
use crate::context::Context;
use crate::store::{NodeIds, actor_for, find_node, with_store};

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

    fn args(&self) -> Vec<ArgDef> {
        let flag = |name, value_name, help| ArgDef {
            name,
            long: true,
            switch: false,
            value_name,
            help,
            conflicts_with: None,
        };
        let switch = |name, help, conflicts_with| ArgDef {
            name,
            long: true,
            switch: true,
            value_name: "",
            help,
            conflicts_with,
        };
        vec![
            GATE_ARG,
            flag("condition", "ID", "Condition id to resolve / run"),
            switch(
                "reject",
                "Record a failure (rejection) instead of a pass",
                Some("run"),
            ),
            switch("run", "Run the gate's command conditions", None),
            flag("reason", "TEXT", "Note stored with the result"),
            flag(
                "by",
                "ACTOR",
                "Acting actor (default: $PIM_ACTOR, then $USER, then `cli`)",
            ),
            flag("cwd", "DIR", "Working directory for command conditions"),
        ]
    }

    fn run(&self, cx: &mut Context, args: &BTreeMap<String, String>) -> Result<(Value, String)> {
        let s = |k: &str| args.get(k).cloned();
        let cwd = match args.get("cwd") {
            Some(d) if d.is_empty() => {
                return Err(Error::InvalidArgs(
                    "a value is required for '--cwd <DIR>' but none was supplied".into(),
                ));
            }
            d => d.map(PathBuf::from),
        };
        let opts = ResolveOpts {
            gate: s("gate").unwrap_or_default(),
            condition: s("condition"),
            reject: crate::args::switch(args, "reject"),
            run: crate::args::switch(args, "run"),
            reason: s("reason"),
            by: s("by"),
            cwd,
        };
        run(cx, &opts)
    }
}

#[derive(Clone, Copy)]
enum Action {
    Run,
    Report,
    Check,
}

/// Resolve a gate in the resolved namespace.
pub fn run(cx: &mut Context, a: &ResolveOpts) -> Result<(Value, String)> {
    let ns = cx.enter_user()?.ns.clone();
    let (raw, actor) = (cx.raw, cx.actor.clone());
    let id = with_store!(&cx.handle.opened, s => find_node(s, &ns, &a.gate))?;
    let by = ActorId::new(actor_for(a.by.as_deref(), actor.as_deref(), raw));
    let action = if a.run {
        Action::Run
    } else if a.condition.is_some()
        || a.reject
        || with_store!(&cx.handle.opened, s => has_reportable(s, &id, &by))?
    {
        Action::Report
    } else if with_store!(&cx.handle.opened, s => has_open_commands(s, &id))? {
        Action::Run
    } else {
        Action::Check
    };
    if matches!(action, Action::Run)
        && let crate::store::Opened::Edn(store) = &mut cx.handle.opened
    {
        return crate::edn::with_child_access(store, |s| resolve(a, s, &ns, id, by, action));
    }
    with_store!(&mut cx.handle.opened, s => resolve(a, s, &ns, id, by, action))
}

fn resolve<S: CommandStore>(
    a: &ResolveOpts,
    store: &mut S,
    ns: &Namespace,
    id: NodeId,
    by: ActorId,
    action: Action,
) -> Result<(Value, String)> {
    let report = match action {
        Action::Run => gate::run_commands(
            store,
            ns,
            id,
            a.condition.as_deref(),
            &ShellRunner { cwd: a.cwd.clone() },
            by,
        )?,
        Action::Report => {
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
        }
        Action::Check => gate::check(store, ns, id, by, gate::now_ms())?,
    };
    let human = render_report(&report, &NodeIds::new(store)?);
    Ok((report_json(&report), human))
}

/// True if a human/external condition is open and resolvable by `by`.
fn has_reportable<S: CommandStore>(store: &S, id: &NodeId, by: &ActorId) -> Result<bool> {
    let (node, spec) = spec_of(store, id)?;
    let state = gate::gate_state(&node, gate::now_ms())?;
    Ok(spec.conditions.iter().zip(&state.conditions).any(|(c, s)| {
        c.kind.is_reportable()
            && !s.satisfied
            && c.approver.as_deref().is_none_or(|ap| ap == by.as_str())
    }))
}

fn has_open_commands<S: CommandStore>(store: &S, id: &NodeId) -> Result<bool> {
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

fn render_report(r: &ResolveReport, ids: &NodeIds) -> String {
    let mut out = render_state(&r.state, ids);
    if r.closed_now {
        out.push_str("\ngate closed");
    } else if !r.state.satisfied {
        out.push_str("\ngate stays open");
    }
    out
}
