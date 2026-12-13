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
//!
//! Who executes command conditions is the handle's
//! [`GateCommandPolicy`] (`cx.locator.gate_commands`). Under
//! [`GateCommandPolicy::Refuse`] nothing is spawned: `--run` fails with
//! [`Error::GateCommandRefused`] when a command condition would run (after
//! every earlier refusal: unknown gate or condition, not a gate, resolved
//! gate, non-command condition), and the implicit run re-checks the gate
//! instead and lists the skipped commands in `data.commands_not_run`.
//! When no command condition would run, both proceed as under any policy.
//! A refusing handle never records a command result: if a command
//! condition became pending after that first check (a concurrent writer),
//! the call fails with [`Error::GateCommandRefused`] instead.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pim_core::gate::{
    self, CommandOutcome, CommandRefusal, CommandRunner, Condition, Outcome, PendingCommand,
    ResolveReport, ShellRunner,
};
use pim_core::{ActorId, CommandStore, Error, Namespace, NodeId, Result};
use pim_document::profile::ALIAS_LABEL_PREFIX;
use serde_json::{Value, json};

use super::gate_show::{GATE_ARG, render_state, spec_of};
use super::{ArgDef, Builtin};
use crate::context::Context;
use crate::store::{GateCommandPolicy, NodeIds, actor_for, find_node, with_store};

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
    let policy = cx.locator.gate_commands.clone();
    let mut not_run = None;
    let action = match action {
        Action::Run if !policy.allows() => {
            // Same checks and selection as `run_commands`, so its earlier
            // refusals come first and nothing is spawned.
            let pending = with_store!(&cx.handle.opened, s =>
                gate::pending_commands(s, &id, a.condition.as_deref()))?;
            if pending.is_empty() {
                // Nothing would be spawned: proceed as under any policy.
                Action::Run
            } else if a.run {
                return Err(with_store!(&cx.handle.opened, s => refusal(s, id, &pending, a))?);
            } else {
                not_run = Some(pending_entries(&pending, a));
                Action::Check
            }
        }
        other => other,
    };
    let out = if matches!(action, Action::Run)
        && let crate::store::Opened::Edn(store) = &mut cx.handle.opened
    {
        crate::edn::with_child_access(store, |s| resolve(a, &policy, s, &ns, id, by, action))
    } else {
        with_store!(&mut cx.handle.opened, s => resolve(a, &policy, s, &ns, id, by, action))
    };
    let (mut data, mut human) = out?;
    if let Some(skipped) = not_run {
        let names: Vec<&str> = skipped.iter().map(|c| c.condition.as_str()).collect();
        human.push_str(&format!(
            "\ncommand condition(s) not run (gate commands are not allowed on this handle): {}",
            names.join(", ")
        ));
        data["commands_not_run"] = serde_json::to_value(&skipped).unwrap_or(Value::Null);
    }
    Ok((data, human))
}

/// The [`Error::GateCommandRefused`] for `pending` on gate `id`, with the
/// gate's alias when its node carries one.
fn refusal<S: CommandStore>(
    store: &S,
    id: NodeId,
    pending: &[Condition],
    a: &ResolveOpts,
) -> Result<Error> {
    let (node, _) = spec_of(store, &id)?;
    let alias = node
        .labels
        .iter()
        .find_map(|l| l.strip_prefix(ALIAS_LABEL_PREFIX))
        .map(str::to_owned);
    Ok(Error::GateCommandRefused(Box::new(CommandRefusal {
        gate: id,
        alias,
        commands: pending_entries(pending, a),
    })))
}

/// The refusal entries for `pending`: condition, command text and the
/// absolute working directory the command would have used: the `cwd`
/// argument (joined to the process's working directory when relative, as
/// the shell resolves it), else the process's working directory, as
/// [`ShellRunner`] inherits it.
fn pending_entries(pending: &[Condition], a: &ResolveOpts) -> Vec<PendingCommand> {
    let cwd = match &a.cwd {
        Some(dir) if dir.is_absolute() => Ok(dir.clone()),
        Some(dir) => std::env::current_dir().map(|p| p.join(dir)),
        None => std::env::current_dir(),
    }
    .map(|p| p.display().to_string())
    .unwrap_or_default();
    pending
        .iter()
        .map(|c| PendingCommand {
            condition: c.id.clone(),
            command: c.command.clone().unwrap_or_default(),
            cwd: cwd.clone(),
        })
        .collect()
}

/// A supplied runner with the per-call `cwd` argument: `run` forwards to
/// [`CommandRunner::run_in`].
struct WithCwd<'a> {
    inner: &'a (dyn CommandRunner + Send + Sync),
    cwd: Option<&'a Path>,
}

impl CommandRunner for WithCwd<'_> {
    fn run(&self, command: &str) -> CommandOutcome {
        self.inner.run_in(command, self.cwd)
    }
}

fn resolve<S: CommandStore>(
    a: &ResolveOpts,
    policy: &GateCommandPolicy,
    store: &mut S,
    ns: &Namespace,
    id: NodeId,
    by: ActorId,
    action: Action,
) -> Result<(Value, String)> {
    let report = match action {
        Action::Run => match policy {
            GateCommandPolicy::Refuse => {
                // `run` found no command condition to run. Select again on
                // this store: one that became pending since then is
                // refused, not recorded. With none selected,
                // `run_commands` records nothing and checks the gate,
                // which is what `check` does.
                let pending = gate::pending_commands(store, &id, a.condition.as_deref())?;
                if !pending.is_empty() {
                    return Err(refusal(store, id, &pending, a)?);
                }
                gate::check(store, ns, id, by, gate::now_ms())?
            }
            GateCommandPolicy::Shell => {
                let shell = ShellRunner { cwd: a.cwd.clone() };
                gate::run_commands(store, ns, id, a.condition.as_deref(), &shell, by)?
            }
            GateCommandPolicy::Runner(r) => {
                let supplied = WithCwd {
                    inner: r.as_ref(),
                    cwd: a.cwd.as_deref(),
                };
                gate::run_commands(store, ns, id, a.condition.as_deref(), &supplied, by)?
            }
        },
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
