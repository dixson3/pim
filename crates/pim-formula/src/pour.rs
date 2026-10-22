//! Pour: materialize a hydrated formula into a pim [`Store`] as one
//! transactional [`Store::apply`] batch (beads `bd mol pour`).
//!
//! # Algorithm (two passes, one transaction)
//!
//! Mirrors beads `cloneSubgraphInto` (exp-002 §C, `template.go:881-985`):
//!
//! 1. **Create pass.** [`Formula::hydrate`] the template (vars, conditions,
//!    loops), then emit one `Create` per node, in pre-order: the root
//!    (kind [`PourOptions::root_kind`], title = formula name), each step
//!    (kind = step `type`, default `task`), and for every step carrying a
//!    `[steps.gate]` a *sibling* gate node (kind [`PourOptions::gate_kind`])
//!    immediately after the step; the gate carries its `pim_core::gate`
//!    definition (`GateSpec::from_formula_parts`) in the `gate` prop, so it
//!    is resolvable with `pim gate resolve`. [`Store::predict_create_ids`] yields the
//!    node id every create will receive, which fills `id_mapping`.
//! 2. **Rewire pass.** Every template edge is re-expressed through
//!    `id_mapping`: `parent-child` from each node to its parent (the root
//!    for top-level steps; a gate shares its step's parent), `blocks` from a
//!    step to each of its `needs`, and `blocks` from a gated step to its
//!    gate. Labels become `LabelAdd` ops.
//!
//! Both passes go to a single [`Store::apply`] call, so a pour is atomic:
//! any rejected mutation (missing attach target, app-spec violation, cycle)
//! leaves the journal and projection untouched.
//!
//! # Edge direction
//!
//! Edges point from the dependent to its dependency, as beads stores
//! `(issue_id, depends_on_id, type)`: `A -blocks-> B` means *A is blocked by
//! B*; `child -parent-child-> parent`.
//!
//! # `id_mapping` keys
//!
//! Same as `bd mol pour --json` (verified against bd 1.1.0): the formula
//! name maps to the root, `<formula>.<step-id>` to each step, and
//! `<formula>.gate-<step-id>` to each gate.
//!
//! # Re-pour
//!
//! A pour always creates fresh nodes (ids include the lamport stamp), so
//! pouring the same formula twice yields two disjoint subgraphs. There is no
//! upsert; idempotency is the caller's responsibility (as in beads). This is
//! what a trigger needs to re-pour a formula partial once per loop iteration
//! ([`pour`] is the library entry point; [`PourOptions::attach_to`] hangs the
//! new root under an existing node).

use std::collections::BTreeMap;

use pim_core::{ActorId, Journal, Mutation, Namespace, NodeId, Op, Props, Store};
use serde::Serialize;
use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::model::{Formula, Step};
use crate::subst::substitute;

/// Knobs for [`pour`] / [`Formula::plan_pour`]. `Default` gives beads-like
/// vocabulary that fits the `issue` app (`task`/`epic`/`gate`,
/// `blocks`/`parent-child`).
#[derive(Debug, Clone, PartialEq)]
pub struct PourOptions {
    /// Values for the formula's `[vars]`.
    pub vars: BTreeMap<String, String>,
    /// Actor recorded on every iota.
    pub by: Option<ActorId>,
    /// Kind of the root node (beads uses `molecule`; default `epic`).
    pub root_kind: String,
    /// Kind of emitted gate nodes (default `gate`).
    pub gate_kind: String,
    /// Edge type for child → parent (default `parent-child`).
    pub parent_edge: String,
    /// Edge type for dependent → dependency (default `blocks`).
    pub blocks_edge: String,
    /// If set, the root gets a `parent_edge` to this existing node.
    pub attach_to: Option<NodeId>,
}

impl Default for PourOptions {
    fn default() -> Self {
        PourOptions {
            vars: BTreeMap::new(),
            by: None,
            root_kind: "epic".into(),
            gate_kind: "gate".into(),
            parent_edge: "parent-child".into(),
            blocks_edge: "blocks".into(),
            attach_to: None,
        }
    }
}

/// A pour computed but not yet applied: the exact batch plus the ids it will
/// produce. Valid only if applied as-is as the next write to the store it
/// was planned against.
#[derive(Debug, Clone, PartialEq)]
pub struct PourPlan {
    /// Creates first (in `id_mapping` order), then edges and labels.
    pub mutations: Vec<Mutation>,
    /// Predicted root id.
    pub new_epic_id: NodeId,
    /// Template key → predicted node id (see module docs for key shape).
    pub id_mapping: BTreeMap<String, NodeId>,
    /// Template keys in creation order (parallel to the predicted ids).
    pub order: Vec<String>,
    /// Number of nodes the plan creates.
    pub created: usize,
}

/// Result of a pour. Serializes with the same keys and value types as
/// `bd mol pour --json` (`new_epic_id` string, `id_mapping` object of
/// strings, `created` integer, `attached` integer, `phase` string).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PourResult {
    pub new_epic_id: NodeId,
    pub id_mapping: BTreeMap<String, NodeId>,
    pub created: usize,
    /// beads: number of `--attach`ed protos. Always 0 here.
    pub attached: usize,
    /// beads: `liquid` for pour (`vapor` is wisp). Always `liquid` here.
    pub phase: &'static str,
}

impl PourResult {
    /// The result a plan will produce once applied (dry-run output).
    pub fn from_plan(plan: &PourPlan) -> Self {
        PourResult {
            new_epic_id: plan.new_epic_id,
            id_mapping: plan.id_mapping.clone(),
            created: plan.created,
            attached: 0,
            phase: "liquid",
        }
    }
}

/// One node to create, before ids are known.
struct Pending {
    key: String,
    kind: String,
    props: Props,
    labels: Vec<String>,
    /// Template key of the parent (`None` for the root).
    parent: Option<String>,
}

impl Formula {
    /// Hydrate with `opts.vars` and compute the pour batch against `store`'s
    /// current state without writing anything (a dry run).
    pub fn plan_pour<J: Journal>(
        &self,
        store: &Store<J>,
        ns: &Namespace,
        opts: &PourOptions,
    ) -> Result<PourPlan> {
        let hydrated = self.hydrate(&opts.vars)?;
        let resolved = self.resolve_vars(&opts.vars)?;
        let name = &self.formula;
        let key = |id: &str| format!("{name}.{id}");

        // Pass 1: nodes to create.
        let mut root_props = Props::new();
        root_props.insert("title".into(), json!(name));
        if let Some(d) = &self.description {
            root_props.insert("description".into(), json!(substitute(d, &resolved)));
        }
        root_props.insert("formula".into(), json!(name));
        if !resolved.is_empty() {
            root_props.insert("formula_vars".into(), json!(resolved));
        }
        let mut pending = vec![Pending {
            key: name.clone(),
            kind: opts.root_kind.clone(),
            props: root_props,
            labels: Vec::new(),
            parent: None,
        }];
        // (step key, needs keys, gate key)
        let mut deps: Vec<(String, Vec<String>, Option<String>)> = Vec::new();
        for flat in hydrated.flatten() {
            let step_key = key(&flat.id);
            let parent_key = flat.parent.as_deref().map(key).unwrap_or(name.clone());
            pending.push(Pending {
                key: step_key.clone(),
                kind: flat.step.effective_type().to_string(),
                props: step_props(name, &flat.step)?,
                labels: flat.step.labels.clone(),
                parent: Some(parent_key.clone()),
            });
            let gate_key = if let Some(g) = &flat.step.gate {
                let gk = key(&format!("gate-{}", flat.id));
                let await_id = g.await_id.as_deref().map(|a| substitute(a, &resolved));
                let mut props = Props::new();
                let title = match &g.await_id {
                    Some(a) => format!("Gate: {} {a}", g.r#type),
                    None => format!("Gate: {}", g.r#type),
                };
                props.insert("title".into(), json!(title));
                props.insert(
                    "description".into(),
                    json!(format!("Async gate for step {}", flat.id)),
                );
                props.insert("await_type".into(), json!(g.r#type));
                if let Some(a) = &await_id {
                    props.insert("await_id".into(), json!(a));
                }
                if let Some(t) = &g.timeout {
                    props.insert("timeout".into(), json!(t));
                }
                if !g.approvers.is_empty() {
                    props.insert("approvers".into(), json!(g.approvers));
                }
                props.insert("formula".into(), json!(name));
                props.insert("step_id".into(), json!(format!("gate-{}", flat.id)));
                if let Some(spec) = gate_definition(&flat.id, g, await_id.as_deref())? {
                    props.insert(pim_core::gate::GATE_PROP.into(), spec.to_value());
                }
                pending.push(Pending {
                    key: gk.clone(),
                    kind: opts.gate_kind.clone(),
                    props,
                    labels: Vec::new(),
                    parent: Some(parent_key.clone()),
                });
                Some(gk)
            } else {
                None
            };
            deps.push((
                step_key,
                flat.step.needs.iter().map(|n| key(n)).collect(),
                gate_key,
            ));
        }

        let with_by = |m: Mutation| match &opts.by {
            Some(a) => m.by(a.clone()),
            None => m,
        };
        let mut mutations: Vec<Mutation> = pending
            .iter()
            .map(|p| with_by(Mutation::create(p.kind.clone(), p.props.clone())))
            .collect();
        let ids = store.predict_create_ids(ns, &mutations)?;
        if ids.len() != pending.len() {
            return Err(Error::Pour(format!(
                "predicted {} ids for {} creates",
                ids.len(),
                pending.len()
            )));
        }
        let id_mapping: BTreeMap<String, NodeId> = pending
            .iter()
            .zip(&ids)
            .map(|(p, id)| (p.key.clone(), *id))
            .collect();
        let lookup = |k: &str| -> Result<NodeId> {
            id_mapping
                .get(k)
                .copied()
                .ok_or_else(|| Error::Pour(format!("no node for template key {k:?}")))
        };

        // Pass 2: rewire edges and labels through id_mapping.
        let root = ids[0];
        if let Some(target) = opts.attach_to {
            mutations.push(with_by(Mutation::edge_add(
                root,
                target,
                opts.parent_edge.clone(),
                Props::new(),
            )));
        }
        for p in &pending {
            let id = lookup(&p.key)?;
            if let Some(parent) = &p.parent {
                mutations.push(with_by(Mutation::edge_add(
                    id,
                    lookup(parent)?,
                    opts.parent_edge.clone(),
                    Props::new(),
                )));
            }
            for label in &p.labels {
                mutations.push(with_by(Mutation::on(
                    id,
                    Op::LabelAdd {
                        label: label.clone(),
                    },
                )));
            }
        }
        for (step_key, needs, gate_key) in &deps {
            let from = lookup(step_key)?;
            for to in needs.iter().map(String::as_str).chain(gate_key.as_deref()) {
                mutations.push(with_by(Mutation::edge_add(
                    from,
                    lookup(to)?,
                    opts.blocks_edge.clone(),
                    Props::new(),
                )));
            }
        }

        Ok(PourPlan {
            mutations,
            new_epic_id: root,
            created: pending.len(),
            order: pending.into_iter().map(|p| p.key).collect(),
            id_mapping,
        })
    }
}

/// The `pim_core::gate` definition for a formula `[steps.gate]`, stored in
/// the gate node's `gate` prop so `pim gate resolve` / `gate_state` work on
/// poured gates. `auto` (beads: resolves when its blockers close) has no
/// condition to record and yields `None`; a definition that cannot be built
/// (e.g. a `command` gate without `await_id`) fails the pour.
fn gate_definition(
    step: &str,
    g: &crate::model::GateSpec,
    await_id: Option<&str>,
) -> Result<Option<pim_core::gate::GateSpec>> {
    if g.r#type == "auto" {
        return Ok(None);
    }
    pim_core::gate::GateSpec::from_formula_parts(
        &g.r#type,
        await_id,
        g.timeout.as_deref(),
        &g.approvers,
    )
    .map(Some)
    .map_err(|e| Error::Pour(format!("step {step:?}: gate: {e}")))
}

fn step_props(formula: &str, step: &Step) -> Result<Props> {
    let mut props = Props::new();
    props.insert("title".into(), json!(step.title));
    if let Some(d) = &step.description {
        props.insert("description".into(), json!(d));
    }
    if let Some(p) = step.priority {
        props.insert("priority".into(), json!(p));
    }
    if !step.metadata.is_empty() {
        let v: Value = serde_json::to_value(&step.metadata)
            .map_err(|e| Error::Pour(format!("step {:?} metadata: {e}", step.id)))?;
        props.insert("metadata".into(), v);
    }
    props.insert("formula".into(), json!(formula));
    props.insert("step_id".into(), json!(step.id));
    Ok(props)
}

/// Pour `formula` into `store` in namespace `ns`: hydrate, plan, and apply
/// the whole subgraph in one transaction. On error nothing is written.
///
/// This is the library entry point used by the CLI and by triggers that
/// re-pour a formula partial.
pub fn pour<J: Journal>(
    store: &mut Store<J>,
    ns: &Namespace,
    formula: &Formula,
    opts: &PourOptions,
) -> Result<PourResult> {
    let plan = formula.plan_pour(store, ns, opts)?;
    let result = PourResult::from_plan(&plan);
    let report = store.apply(ns, plan.mutations)?;
    let expected: Vec<NodeId> = plan.order.iter().map(|k| plan.id_mapping[k]).collect();
    if report.created != expected {
        return Err(Error::Pour(
            "store assigned ids differ from the planned id_mapping".into(),
        ));
    }
    Ok(result)
}
