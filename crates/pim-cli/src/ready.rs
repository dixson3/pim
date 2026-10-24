//! `pim ready`: list actionable nodes, with readiness derived from an
//! AppSpec (`pim_core::appspec::readiness`).
//!
//! The journal is read from a JSONL file of iotas (one `Iota` JSON object
//! per line; `-` reads stdin), folded into a fresh projection, and
//! evaluated against `--app`. Gate nodes (the spec's `gate_kinds` /
//! `gate_labels`) unblock when resolved or when `pim_core::gate`'s
//! composition is satisfied now. Nothing is written.

use std::io::Read;

use clap::Args;
use pim_core::appspec::readiness::{NodeReadiness, gate_resolved, readiness_with};
use pim_core::gate::{gate_satisfied, now_ms};
use pim_core::{AppSpec, Error, Iota, Journal, MemoryJournal, Namespace, ReplicaId, Result, Store};
use serde::Serialize;
use serde_json::Value;

/// `pim ready` arguments.
#[derive(Debug, Args)]
pub struct ReadyArgs {
    /// Journal as JSONL iotas; `-` for stdin.
    #[arg(long)]
    iotas: String,
    /// Namespace to evaluate.
    #[arg(long, default_value = "local")]
    ns: String,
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

fn read_iotas(src: &str) -> Result<Vec<Iota>> {
    let mut text = String::new();
    if src == "-" {
        std::io::stdin().read_to_string(&mut text)?;
    } else {
        text = std::fs::read_to_string(src)?;
    }
    text.lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(i, l)| {
            serde_json::from_str(l)
                .map_err(|e| Error::InvalidArgs(format!("{src}:{}: bad iota: {e}", i + 1)))
        })
        .collect()
}

fn title(n: &NodeReadiness, store: &Store<MemoryJournal>) -> String {
    store
        .get(&n.id)
        .and_then(|node| node.props.get("title").or(node.props.get("text")))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

/// Run `pim ready`: returns the JSON `data` payload and its human rendering.
pub fn run(args: &ReadyArgs, global: &crate::store::GlobalArgs) -> Result<(Value, String)> {
    let app = global
        .app
        .as_deref()
        .ok_or_else(|| Error::InvalidArgs("ready needs --app <spec.toml>".into()))?;
    let spec = AppSpec::load(app)?;
    let mut journal = MemoryJournal::new();
    let mut by_ns: std::collections::BTreeMap<Namespace, Vec<Iota>> = Default::default();
    for iota in read_iotas(&args.iotas)? {
        by_ns.entry(iota.ns.clone()).or_default().push(iota);
    }
    for (ns, iotas) in &by_ns {
        journal.append(ns, iotas)?;
    }
    let store = Store::open(journal, ReplicaId::new("pim-ready"))?;
    let ns = Namespace::new(args.ns.clone());
    // Gate state: a folded GateResolve, or the gate module's composition
    // over recorded condition results and timers at the current time.
    let now = now_ms();
    let gate = |n: &pim_core::Node| gate_resolved(n) || gate_satisfied(n, now);
    let report = readiness_with(&spec, store.projection(), &ns, &gate);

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
            title(n, &store)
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
                title(n, &store),
                by.join(", ")
            ));
        }
    }

    let data = ReadyData {
        app: spec.app.name.clone(),
        ns: args.ns.clone(),
        ready,
        blocked: args.explain.then_some(blocked),
        cycles: report.cycles.iter().map(|id| id.to_hex()).collect(),
    };
    let value = serde_json::to_value(data).map_err(|e| Error::InvalidArgs(e.to_string()))?;
    Ok((value, human))
}
