//! Builtin `readiness`: list actionable nodes in the resolved namespace,
//! with readiness derived from the namespace's bound AppSpec
//! (`pim_core::appspec::readiness`). Gate nodes (the spec's `gate_kinds` /
//! `gate_labels`) unblock when resolved or when `pim_core::gate`'s
//! composition is satisfied now. Nothing is written.
//!
//! Flags: `--explain` (also list blocked nodes and what blocks them).

use clap::{Arg, ArgAction, ArgMatches};
use pim_core::appspec::readiness::{NodeReadiness, gate_resolved, readiness_with};
use pim_core::appspec::{AppMeta, EdgeTypeSpec, ReadinessRole};
use pim_core::gate::{gate_satisfied, now_ms};
use pim_core::{AppSpec, Error, Journal, Namespace, Result, Store};
use serde::Serialize;
use serde_json::Value;

use super::{Builtin, Invocation};
use crate::config::Ctx;
use crate::store::{OpenMode, with_store};

/// The `readiness` builtin.
pub struct Readiness;

impl Builtin for Readiness {
    fn id(&self) -> &'static str {
        "readiness"
    }

    fn about(&self) -> &'static str {
        "list ready work per the bound app's readiness rules"
    }

    fn clap_args(&self) -> Vec<Arg> {
        vec![
            Arg::new("explain")
                .long("explain")
                .action(ArgAction::SetTrue)
                .help("Also list blocked nodes and what blocks them"),
        ]
    }

    fn run(&self, inv: &Invocation<'_>, matches: &ArgMatches) -> Result<(Value, String)> {
        run(inv, matches.get_flag("explain"))
    }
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

/// Run readiness over the resolved namespace.
pub fn run(inv: &Invocation<'_>, explain: bool) -> Result<(Value, String)> {
    let ctx = Ctx::open(inv.global, inv.cwd, OpenMode::Existing)?;
    let resolved = ctx.resolve(inv.global)?;
    let spec = resolved.spec.clone().unwrap_or_else(generic_spec);
    with_store!(&ctx.handle.opened, store => report(explain, store, &resolved.ns, &spec))
}

fn report<J: Journal>(
    explain: bool,
    store: &Store<J>,
    ns: &Namespace,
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
    if explain {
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
        blocked: explain.then_some(blocked),
        cycles: report.cycles.iter().map(|id| id.to_hex()).collect(),
    };
    let value = serde_json::to_value(data).map_err(|e| Error::InvalidArgs(e.to_string()))?;
    Ok((value, human))
}
