//! `pim ready`: list actionable nodes in the resolved namespace, with
//! readiness derived from the namespace's bound AppSpec
//! (`pim_core::appspec::readiness`). An unbound namespace uses a generic
//! spec in which `blocks` edges are dependencies and `parent-child` edges
//! are parents. Gate nodes (the spec's `gate_kinds` / `gate_labels`) unblock
//! when resolved or when `pim_core::gate`'s composition is satisfied now.
//! Nothing is written.

use std::path::Path;

use clap::Args;
use pim_core::appspec::readiness::{NodeReadiness, gate_resolved, readiness_with};
use pim_core::appspec::{AppMeta, EdgeTypeSpec, ReadinessRole};
use pim_core::gate::{gate_satisfied, now_ms};
use pim_core::{AppSpec, Error, Journal, Result, Store};
use serde::Serialize;
use serde_json::Value;

use crate::config::Ctx;
use crate::store::{GlobalArgs, OpenMode, with_store};

/// `pim ready` arguments.
#[derive(Debug, Args)]
pub struct ReadyArgs {
    /// Also list blocked nodes and what blocks them.
    #[arg(long)]
    explain: bool,
}

#[derive(Debug, Serialize)]
struct ReadyData {
    app: String,
    ns: String,
    ready: Vec<NodeReadiness>,
    #[serde(skip_serializing_if = "Option::is_none")]
    blocked: Option<Vec<NodeReadiness>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    cycles: Vec<String>,
}

fn title<J: Journal>(n: &NodeReadiness, store: &Store<J>) -> String {
    store
        .get(&n.id)
        .and_then(|node| node.props.get("title").or(node.props.get("text")))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

/// The spec used for an unbound (generic) namespace.
pub fn generic_spec() -> AppSpec {
    AppSpec {
        app: AppMeta {
            name: "generic".into(),
            version: 0,
        },
        edge_types: vec![
            EdgeTypeSpec {
                name: "blocks".into(),
                blocking: true,
                ..EdgeTypeSpec::default()
            },
            EdgeTypeSpec {
                name: "parent-child".into(),
                blocking: true,
                readiness: Some(ReadinessRole::Parent),
                ..EdgeTypeSpec::default()
            },
        ],
        ..AppSpec::default()
    }
}

/// Run `pim ready`: returns the JSON `data` payload and its human rendering.
pub fn run(args: &ReadyArgs, global: &GlobalArgs, cwd: &Path) -> Result<(Value, String)> {
    let ctx = Ctx::open(global, cwd, OpenMode::Existing)?;
    let resolved = ctx.resolve(global)?;
    let spec = resolved.spec.clone().unwrap_or_else(generic_spec);
    with_store!(&ctx.handle.opened, store => report(args, store, &resolved.ns, &spec))
}

fn report<J: Journal>(
    args: &ReadyArgs,
    store: &Store<J>,
    ns: &pim_core::Namespace,
    spec: &AppSpec,
) -> Result<(Value, String)> {
    // Gate state: a folded GateResolve, or the gate module's composition
    // over recorded condition results and timers at the current time.
    let now = now_ms();
    let gate = |n: &pim_core::Node| gate_resolved(n) || gate_satisfied(n, now);
    let report = readiness_with(spec, store.projection(), ns, &gate);

    let ready: Vec<NodeReadiness> = report.nodes.values().filter(|n| n.ready).cloned().collect();
    let blocked: Vec<NodeReadiness> = report
        .nodes
        .values()
        .filter(|n| n.blocked)
        .cloned()
        .collect();

    let mut human = format!("{} ready ({}):", ready.len(), spec.app.name);
    for n in &ready {
        human.push_str(&format!(
            "\n  {} [{}] {}",
            n.id.short(),
            n.kind,
            title(n, store)
        ));
    }
    if args.explain {
        human.push_str(&format!("\n{} blocked:", blocked.len()));
        for n in &blocked {
            let by: Vec<String> = n
                .blockers
                .iter()
                .map(|b| format!("{} via {}", b.node.short(), b.edge_type))
                .collect();
            human.push_str(&format!(
                "\n  {} [{}] {} <- {}",
                n.id.short(),
                n.kind,
                title(n, store),
                by.join(", ")
            ));
        }
    }

    let data = ReadyData {
        app: spec.app.name.clone(),
        ns: ns.to_string(),
        ready,
        blocked: args.explain.then_some(blocked),
        cycles: report.cycles.iter().map(|id| id.to_hex()).collect(),
    };
    let value = serde_json::to_value(data).map_err(|e| Error::InvalidArgs(e.to_string()))?;
    Ok((value, human))
}
