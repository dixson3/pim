//! Builtin `gate.show`: a gate's evaluated state (`pim_core::gate`).
//!
//! Arguments: `GATE` (node id, full hex or a unique prefix).

use clap::{Arg, ArgAction, ArgMatches};
use pim_core::gate::{self, GateSpec, GateState};
use pim_core::{Error, Journal, Namespace, Node, NodeId, Result, Store};
use serde_json::Value;

use super::{Builtin, Invocation};
use crate::config::Ctx;
use crate::store::{OpenMode, find_node, with_store};

/// The `gate.show` builtin.
pub struct GateShow;

impl Builtin for GateShow {
    fn id(&self) -> &'static str {
        "gate.show"
    }

    fn about(&self) -> &'static str {
        "show a gate's evaluated state"
    }

    fn clap_args(&self) -> Vec<Arg> {
        vec![gate_arg()]
    }

    fn run(&self, inv: &Invocation<'_>, matches: &ArgMatches) -> Result<(Value, String)> {
        let gate = matches
            .get_one::<String>("gate")
            .ok_or_else(|| Error::InvalidArgs("GATE is required".into()))?;
        run(inv, gate)
    }
}

/// The positional `GATE` argument shared by the gate builtins.
pub(super) fn gate_arg() -> Arg {
    Arg::new("gate")
        .value_name("GATE")
        .required(true)
        .action(ArgAction::Set)
        .help("Gate node id (full hex or a unique prefix)")
}

/// Show gate `gate` in the resolved namespace.
pub fn run(inv: &Invocation<'_>, gate: &str) -> Result<(Value, String)> {
    let ctx = Ctx::open(inv.global, inv.cwd, OpenMode::Existing)?;
    let resolved = ctx.resolve(inv.global)?;
    let ns = &resolved.ns;
    with_store!(&ctx.handle.opened, s => show(gate, s, ns))
}

fn show<J: Journal>(gate: &str, store: &Store<J>, ns: &Namespace) -> Result<(Value, String)> {
    let id = find_node(store, ns, gate)?;
    let (node, _) = spec_of(store, &id)?;
    let state = gate::gate_state(&node, gate::now_ms())?;
    let human = render_state(&state);
    Ok((serde_json::to_value(&state).unwrap_or(Value::Null), human))
}

/// The gate node and its parsed spec; `invalid_args` if not a gate.
pub(super) fn spec_of<J: Journal>(store: &Store<J>, id: &NodeId) -> Result<(Node, GateSpec)> {
    let node = store
        .get(id)
        .ok_or_else(|| Error::NotFound(format!("node {}", id.short())))?
        .clone();
    let spec = GateSpec::from_node(&node)?
        .ok_or_else(|| Error::InvalidArgs(format!("node {} is not a gate", id.short())))?;
    Ok((node, spec))
}

/// Human rendering of a gate's state.
pub(super) fn render_state(s: &GateState) -> String {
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
