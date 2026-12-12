//! Builtin `readiness`: list actionable nodes in the resolved namespace,
//! with readiness derived from the namespace's bound AppSpec
//! (`pim_core::appspec::readiness`). Gate nodes (the spec's `gate_kinds` /
//! `gate_labels`) unblock when resolved or when `pim_core::gate`'s
//! composition is satisfied now. Nothing is written.
//!
//! Flags: `--explain` (also list blocked nodes and what blocks them).

use std::collections::BTreeMap;

use pim_core::appspec::readiness::{GateRule, NodeReadiness, ReadinessQuery};
use pim_core::gate::now_ms;
use pim_core::{AppSpec, Error, GraphRead, Namespace, Result};
use serde::Serialize;
use serde_json::Value;

use super::{ArgDef, Builtin};
use crate::context::Context;
use crate::store::{NodeIds, with_store};

/// The `readiness` builtin.
pub struct Readiness;

impl Builtin for Readiness {
    fn id(&self) -> &'static str {
        "readiness"
    }

    fn about(&self) -> &'static str {
        "list ready work per the bound app's readiness rules"
    }

    fn args(&self) -> Vec<ArgDef> {
        vec![ArgDef {
            name: "explain",
            long: true,
            switch: true,
            value_name: "",
            help: "Also list blocked nodes and what blocks them",
            conflicts_with: None,
        }]
    }

    fn run(&self, cx: &mut Context, args: &BTreeMap<String, String>) -> Result<(Value, String)> {
        run(cx, crate::args::switch(args, "explain"))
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

/// Run readiness over the resolved namespace.
pub fn run(cx: &mut Context, explain: bool) -> Result<(Value, String)> {
    let resolved = cx.enter_user()?.clone();
    // Only a bound spec can enable this builtin, so a missing one means the
    // binding changed between building the verb list and running it.
    let spec = resolved.spec.clone().ok_or_else(|| {
        Error::InvalidArgs(format!(
            "namespace {} is not bound to an app that exposes `readiness`",
            resolved.ns
        ))
    })?;
    let at = match &cx.handle.opened {
        crate::store::Opened::EdnSnapshot { captured_at_ms, .. } => *captured_at_ms,
        _ => now_ms(),
    };
    with_store!(&cx.handle.opened, store => report_at(explain, store, &resolved.ns, &spec, at))
}

/// The readiness report over any fallible graph read (the reference
/// store or a native backend session): the same data and rendering the
/// `readiness` verb produces. Storage errors propagate unchanged.
pub fn report<R: GraphRead + ?Sized>(
    explain: bool,
    store: &R,
    ns: &Namespace,
    spec: &AppSpec,
) -> Result<(Value, String)> {
    report_at(explain, store, ns, spec, now_ms())
}

fn report_at<R: GraphRead + ?Sized>(
    explain: bool,
    store: &R,
    ns: &Namespace,
    spec: &AppSpec,
    at: i64,
) -> Result<(Value, String)> {
    // Gate state: a folded GateResolve, or the gate module's composition
    // over recorded condition results and timers at the current time.
    // One coarse read (design D7): readiness, titles and the live ids for
    // display prefixes come from one snapshot (one owner round trip).
    let view = store.readiness_view(&ReadinessQuery {
        spec: spec.clone(),
        ns: ns.clone(),
        gate: GateRule::ResolvedOrSatisfiedAt { now_ms: at },
        display: true,
        title_props: vec!["title".into(), "text".into()],
    })?;
    let report = view.report;
    let title = |n: &NodeReadiness| view.titles.get(&n.id).cloned().unwrap_or_default();

    let ready: Vec<NodeReadiness> = report.nodes.values().filter(|n| n.ready).cloned().collect();
    let blocked: Vec<NodeReadiness> = report
        .nodes
        .values()
        .filter(|n| n.blocked)
        .cloned()
        .collect();

    let ids = NodeIds::from_groups(view.live_ids);
    let mut human = format!("{} ready ({}):", ready.len(), spec.app.name);
    for n in &ready {
        human.push_str(&format!(
            "\n  {} [{}] {}",
            ids.display(&n.id),
            n.kind,
            title(n)
        ));
    }
    if explain {
        human.push_str(&format!("\n{} blocked:", blocked.len()));
        for n in &blocked {
            let by: Vec<String> = n
                .blockers
                .iter()
                .map(|b| format!("{} via {}", ids.display(&b.node), b.edge_type))
                .collect();
            human.push_str(&format!(
                "\n  {} [{}] {} <- {}",
                ids.display(&n.id),
                n.kind,
                title(n),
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
