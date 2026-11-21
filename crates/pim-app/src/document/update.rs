//! `update(instance, definition')` (contracts.md C5.2, C5.4, C8.2, C8.3,
//! C4.6): a **three-way**, alias-keyed diff of a new revision of the same
//! definition against the previously applied one, applied to the live
//! instance.
//!
//! The previous authored definition is the semantic form recorded in the
//! journal (`_config` binding prop `document_definition`, written at
//! instantiate and by every successful update). For each declared value:
//!
//! * author unchanged (old = new): nothing is written, whatever the
//!   runtime value is (runtime facts win);
//! * author changed, live = old: the change is written;
//! * author changed, live = new already: nothing to write;
//! * author changed, live differs from both: `revision_conflict` naming the
//!   alias and prop; nothing is written.
//!
//! The same rule covers labels (an author-added label is added unless
//! present; an author-removed label is removed if present) and `status`
//! (compared by effective status; an absent authored status means the
//! kind's initial status; written through the app's transitions).
//!
//! **Lineage** (C5.4): the definition's header `:id` must equal the one
//! recorded in the journal, and its namespace the instance's
//! (`lineage_mismatch`). The app comes from the instance's own `_config`
//! (C6.2 source 1).
//!
//! **Refused** (collected, sorted): a node, edge or ref the previous
//! definition (or the live alias map) has and the new one lacks
//! (`structural_removal_unsupported`, C8.2); a changed node kind or edge
//! type/endpoint (`structural_removal_unsupported`, C8.3); changed edge
//! props (`edge_payload_update_unsupported`, #28); a declared node whose
//! live counterpart is missing or was not born from the recorded definition
//! (`revision_conflict`).
//!
//! **Commit**: the graph changes (one `Store::apply` in the user namespace
//! through the pinned dispatch) and the lineage `Set`s on the binding node
//! (one `_config` apply) are made on the private in-memory instance; on any
//! error the journal is restored to its state before the call. A file
//! operation then commits both by one atomic file replace.

use std::collections::{BTreeMap, BTreeSet};

use pim_core::{Error, MemoryJournal, Mutation, NodeId, Op, Props, Store};
use pim_document::instance::{PROP_DEFINITION, PROP_SEMANTIC_SHA256, PROP_SOURCE_SHA256};
use pim_document::profile::EDGE_ALIAS_PROP;
use pim_document::{AppCatalog, Code, Diagnostic, StepKind, sort_diagnostics};
use serde_json::{Map, Value};

use super::persist::lineage_of;
use super::{DocumentError, DocumentInput, Instance, compile};
use crate::config;
use crate::node::{status_of, status_ops};
use crate::store::with_store;

/// What [`update`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateReport {
    /// Newly created nodes: (alias, id), in alias order.
    pub created: Vec<(String, NodeId)>,
    /// Iotas appended, graph and lineage together (0 when nothing changed).
    pub iotas: usize,
}

const STATUS: &str = pim_core::appspec::STATUS_PROP;

fn props_without_carrier(p: &Props) -> Props {
    p.iter()
        .filter(|(k, _)| k.as_str() != EDGE_ALIAS_PROP)
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// One node of a recorded semantic form.
struct OldNode {
    props: Map<String, Value>,
    labels: BTreeSet<String>,
}

/// The recorded semantic form, keyed by alias.
struct Old {
    nodes: BTreeMap<String, OldNode>,
    edges: BTreeMap<String, Value>,
    refs: BTreeSet<String>,
}

fn ref_key(v: &Value) -> String {
    let mut s = String::new();
    pim_core::model::canonical_json(v, &mut s);
    s
}

fn old_form(v: &Value) -> Old {
    let arr = |k: &str| v[k].as_array().cloned().unwrap_or_default();
    let nodes = arr("nodes")
        .into_iter()
        .filter_map(|n| {
            Some((
                n["alias"].as_str()?.to_string(),
                OldNode {
                    props: n["props"].as_object().cloned().unwrap_or_default(),
                    labels: n["labels"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|l| l.as_str().map(str::to_string))
                        .collect(),
                },
            ))
        })
        .collect();
    let edges = arr("edges")
        .into_iter()
        .filter_map(|e| Some((e["alias"].as_str()?.to_string(), e.clone())))
        .collect();
    let refs = arr("refs").iter().map(ref_key).collect();
    Old { nodes, edges, refs }
}

fn with_alias(d: Diagnostic, alias: &str) -> Diagnostic {
    d.with_alias(alias)
}

/// Apply a new revision of the instance's definition (see the module docs).
pub fn update<'a>(
    inst: &mut Instance,
    input: impl Into<DocumentInput<'a>>,
) -> Result<UpdateReport, DocumentError> {
    let catalog = AppCatalog::new()
        .with(inst.loaded.app.text.as_bytes())
        .map_err(|e| Error::Internal(format!("bound app: {e:?}")))?;
    let compiled = compile(input.into(), &catalog)?;
    let def = &compiled.definition;
    if def.app.hash != inst.loaded.app.hash {
        return Err(DocumentError::Diagnostics(vec![Diagnostic::at(
            Code::AppHashMismatch,
            def.app.span,
            "the definition resolves to another app than the instance's bound app",
        )]));
    }
    let record = lineage_of(&inst.store)?;
    let recorded = record.definition.id.as_deref();
    if recorded.is_none() || def.id.as_deref() != recorded || def.namespace != inst.loaded.namespace
    {
        return Err(DocumentError::Diagnostics(vec![Diagnostic::error(
            Code::LineageMismatch,
            Some(def.namespace_span),
            format!(
                "update needs a revision of the same definition: the instance records id {:?} in \
                 `{}`, the document has id {:?} in `{}`",
                recorded, inst.loaded.namespace, def.id, def.namespace
            ),
        )]));
    }
    let old = old_form(record.semantic.as_ref().ok_or_else(|| {
        DocumentError::Diagnostics(vec![Diagnostic::error(
            Code::IncompleteClosure,
            None,
            "the journal records no previous definition to diff against",
        )])
    })?);

    let map = inst.try_aliases()?;
    let ambiguous = map.diagnostics();
    if !ambiguous.is_empty() {
        return Err(DocumentError::Diagnostics(ambiguous));
    }
    let store = &inst.store;
    let spec = store.appspec().cloned();
    let initial = |kind: &str| -> Value {
        spec.as_ref()
            .and_then(|s| s.kind(kind))
            .map_or("open", |k| k.initial_status())
            .into()
    };
    let mut diags = Vec::new();

    // Removals (never implied).
    let gone_nodes: BTreeSet<&String> = old.nodes.keys().chain(map.nodes.keys()).collect();
    for alias in gone_nodes {
        if def.node(alias).is_none() {
            diags.push(with_alias(
                Diagnostic::error(
                    Code::StructuralRemovalUnsupported,
                    None,
                    format!("node `{alias}` is not declared any more; removal is never implied by update"),
                ),
                alias,
            ));
        }
    }
    let gone_edges: BTreeSet<&String> = old.edges.keys().chain(map.edges.keys()).collect();
    for alias in gone_edges {
        if def.edge(alias).is_none() {
            diags.push(with_alias(
                Diagnostic::error(
                    Code::StructuralRemovalUnsupported,
                    None,
                    format!("edge `{alias}` is not declared any more; removal is never implied by update"),
                ),
                alias,
            ));
        }
    }
    let new_refs: BTreeSet<String> = compiled.semantic["refs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(ref_key)
        .collect();
    for r in old.refs.difference(&new_refs) {
        diags.push(Diagnostic::error(
            Code::StructuralRemovalUnsupported,
            None,
            format!("ref {r} is not declared any more; removal is never implied by update"),
        ));
    }

    // Nodes: identity, kind, three-way props and labels.
    let mut prop_changes: Vec<(NodeId, String, Option<Value>)> = Vec::new();
    let mut label_ops: Vec<(NodeId, Op)> = Vec::new();
    for n in &def.nodes {
        let live = map.nodes.get(&n.alias).and_then(|ids| store.get(&ids[0]));
        let o = old.nodes.get(&n.alias);
        let (live, o) = match (live, o) {
            (None, None) => continue, // a new node
            (Some(l), Some(o)) => (l, o),
            (None, Some(_)) => {
                diags.push(with_alias(
                    Diagnostic::at(
                        Code::RevisionConflict,
                        n.span,
                        format!(
                            "node `{}` was declared before but has no live node now",
                            n.alias
                        ),
                    ),
                    &n.alias,
                ));
                continue;
            }
            (Some(_), None) => {
                diags.push(with_alias(
                    Diagnostic::at(
                        Code::RevisionConflict,
                        n.span,
                        format!(
                            "a live node carries alias `{}` but the recorded definition does not declare it",
                            n.alias
                        ),
                    ),
                    &n.alias,
                ));
                continue;
            }
        };
        if live.kind != n.kind {
            diags.push(with_alias(
                Diagnostic::at(
                    Code::StructuralRemovalUnsupported,
                    n.span,
                    format!(
                        "node `{}` changes kind `{}` -> `{}`; that needs a new definition revision",
                        n.alias, live.kind, n.kind
                    ),
                ),
                &n.alias,
            ));
            continue;
        }
        let keys: BTreeSet<&String> = o.props.keys().chain(n.props.keys()).collect();
        for k in keys {
            let (mut ov, mut nv) = (o.props.get(k).cloned(), n.props.get(k).cloned());
            let lv = if k == STATUS {
                ov = ov.or_else(|| Some(initial(&n.kind)));
                nv = nv.or_else(|| Some(initial(&n.kind)));
                Some(Value::from(status_of(live)))
            } else {
                live.props.get(k).filter(|v| !v.is_null()).cloned()
            };
            if ov == nv || lv == nv {
                continue;
            }
            if lv == ov {
                prop_changes.push((live.id, k.clone(), nv));
            } else {
                diags.push(with_alias(
                    Diagnostic::at(
                        Code::RevisionConflict,
                        n.span,
                        format!(
                            "prop `{k}` of `{}`: the definition changes it from {} to {}, but the \
                             instance holds {}",
                            n.alias,
                            ov.map_or("(absent)".into(), |v| v.to_string()),
                            nv.map_or("(absent)".into(), |v| v.to_string()),
                            lv.map_or("(absent)".into(), |v| v.to_string()),
                        ),
                    ),
                    &n.alias,
                ));
            }
        }
        let new_labels: BTreeSet<String> = n.labels.iter().map(|l| l.label.clone()).collect();
        for l in new_labels.difference(&o.labels) {
            if !live.labels.contains(l) {
                label_ops.push((live.id, Op::LabelAdd { label: l.clone() }));
            }
        }
        for l in o.labels.difference(&new_labels) {
            if live.labels.contains(l) {
                label_ops.push((live.id, Op::LabelRemove { label: l.clone() }));
            }
        }
    }

    // Edges: immutable type, endpoints and props.
    for e in &def.edges {
        let Some(found) = map.edges.get(&e.alias) else {
            continue;
        };
        let live = store
            .projection()
            .edges_out(&found[0].from)
            .find(|x| x.id == found[0].id)
            .cloned();
        let Some(live) = live else { continue };
        let from = map.nodes.get(&e.from).map(|v| v[0]);
        let to = map.nodes.get(&e.to).map(|v| v[0]);
        let old_props = old.edges.get(&e.alias).map(|v| v["props"].clone());
        let new_props = Value::Object(
            e.props
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        );
        if live.ty != e.ty || from != Some(live.from) || to != Some(live.to) {
            diags.push(with_alias(
                Diagnostic::at(
                    Code::StructuralRemovalUnsupported,
                    e.span,
                    format!(
                        "edge `{}` changes type or endpoints; that needs a new definition revision",
                        e.alias
                    ),
                ),
                &e.alias,
            ));
        } else if props_without_carrier(&live.props) != e.props
            || old_props.is_some_and(|p| p != new_props)
        {
            diags.push(with_alias(
                Diagnostic::at(
                    Code::EdgePayloadUpdateUnsupported,
                    e.span,
                    format!(
                        "edge `{}` changes its props; edge payload updates need #28",
                        e.alias
                    ),
                ),
                &e.alias,
            ));
        }
    }
    if !diags.is_empty() {
        sort_diagnostics(&mut diags);
        return Err(DocumentError::Diagnostics(diags));
    }

    // The graph batch: new nodes (create, carrier, labels), new edges, new
    // refs, then the three-way label and prop changes.
    let actor = inst.loaded.actor.clone();
    let plan = compiled.plan(&actor);
    let existing: Vec<Option<NodeId>> = plan
        .creates
        .iter()
        .map(|c| map.nodes.get(&c.alias).map(|v| v[0]))
        .collect();
    let new_creates: Vec<Mutation> = plan
        .create_mutations()
        .into_iter()
        .zip(&existing)
        .filter(|(_, e)| e.is_none())
        .map(|(m, _)| m)
        .collect();
    let mut tail: Vec<Mutation> = label_ops
        .into_iter()
        .map(|(id, op)| Mutation::on(id, op).by(actor.as_str()))
        .collect();
    for (id, k, v) in &prop_changes {
        let ops = if k == STATUS {
            let node = store.get(id).expect("live node");
            let st = v.as_ref().and_then(Value::as_str).ok_or_else(|| {
                Error::InvalidArgs(format!("status of node {id} must be a string"))
            })?;
            status_ops(node, st, None)
        } else {
            vec![Op::Set {
                field: k.clone(),
                value: v.clone().unwrap_or(Value::Null),
            }]
        };
        tail.extend(
            ops.into_iter()
                .map(|op| Mutation::on(*id, op).by(actor.as_str())),
        );
    }
    let mut lineage: Vec<Mutation> = Vec::new();
    let mut set_lineage = |field: &str, value: Value| {
        lineage.push(
            Mutation::on(
                record.binding,
                Op::Set {
                    field: field.into(),
                    value,
                },
            )
            .by(actor.as_str()),
        );
    };
    if record.definition.semantic_sha256 != compiled.semantic_hash {
        set_lineage(PROP_SEMANTIC_SHA256, compiled.semantic_hash.clone().into());
        set_lineage(PROP_DEFINITION, compiled.semantic.clone());
    }
    if record.definition.source_sha256 != compiled.source_hash {
        set_lineage(PROP_SOURCE_SHA256, compiled.source_hash.clone().into());
    }

    let old_refs = &old.refs;
    let ns_name = inst.loaded.namespace.clone();
    let replica = inst.store.clock().replica().clone();
    let backup = inst.store.journal().clone();
    let restore =
        |inst: &mut Instance, spec: Option<pim_core::AppSpec>| -> Result<(), DocumentError> {
            let mut s = Store::open(backup.clone(), replica.clone())?;
            s.set_appspec(spec);
            inst.store = s;
            Ok(())
        };
    let graph = inst.dispatch(|cx| {
        let ctx = cx.user()?;
        let ns = ctx.info.resolved.ns.clone();
        if ns.as_str() != ns_name {
            return Err(Error::Internal("dispatch namespace drift".into()));
        }
        with_store!(&mut *ctx.opened, s => -> pim_core::Result<UpdateReport> {
            let predicted = pim_core::CommandStore::predict_create_ids(&*s, &ns, &new_creates)?;
            let mut it = predicted.iter();
            let ids: Vec<NodeId> = existing
                .iter()
                .map(|e| e.or_else(|| it.next().copied()).expect("one id per create"))
                .collect();
            let muts = plan
                .mutations(&ids)
                .map_err(|e| Error::Internal(e.to_string()))?;
            let mut batch = Vec::new();
            for (step, m) in plan.steps().into_iter().zip(muts) {
                let is_new = |alias: &str| existing[plan.alias_index[alias]].is_none();
                let keep = match step.kind {
                    StepKind::Create | StepKind::LabelAdd => is_new(&step.alias),
                    StepKind::EdgeAdd => !map.edges.contains_key(&step.alias),
                    StepKind::RefAdd => {
                        let target = m.target.unwrap_or(NodeId::ZERO);
                        match (&m.op, pim_core::GraphRead::node(&*s, &target)?) {
                            (Op::RefAdd(r), Some(n)) if !is_new(&step.alias) => {
                                let mut v = Map::new();
                                v.insert("target".into(), Value::from(step.alias.clone()));
                                v.insert(
                                    "kind".into(),
                                    serde_json::to_value(&r.kind).unwrap_or(Value::Null),
                                );
                                v.insert("locator".into(), Value::from(r.target.clone()));
                                if let Some(role) = &r.role {
                                    v.insert("role".into(), Value::from(role.clone()));
                                }
                                !old_refs.contains(&ref_key(&Value::Object(v)))
                                    && !n.refs.iter().any(|x| {
                                        x.kind == r.kind && x.target == r.target && x.role == r.role
                                    })
                            }
                            _ => true,
                        }
                    }
                };
                if keep {
                    batch.push(m);
                }
            }
            batch.extend(tail.iter().cloned());
            if batch.is_empty() {
                return Ok(UpdateReport::default());
            }
            let applied = pim_core::CommandStore::apply(s, &ns, batch)?;
            if applied.created != predicted {
                return Err(Error::Internal("applied ids differ from predicted ids".into()));
            }
            let created = plan
                .creates
                .iter()
                .zip(&existing)
                .filter(|(_, e)| e.is_none())
                .map(|(c, _)| c.alias.clone())
                .zip(applied.created)
                .collect();
            Ok(UpdateReport { created, iotas: applied.iotas })
        })
    });
    let mut report = match graph {
        Ok(r) => r,
        Err(e) => {
            restore(inst, spec)?;
            return Err(e);
        }
    };
    // P6: a process with a running run keeps its definition (elements,
    // flows, routing / rework / executor props) until the run completes.
    if let Err(e) = crate::process::check_running_runs(&inst.store, &inst.ns()) {
        restore(inst, spec)?;
        return Err(super::process::classify(e.into()));
    }
    if !lineage.is_empty() {
        inst.store.set_appspec(Some(config::config_spec()));
        let written = config::write(&mut inst.store, std::mem::take(&mut lineage));
        inst.store.set_appspec(spec.clone());
        match written {
            Ok(_) => report.iotas += lineage_len(&inst.store, &backup),
            Err(e) => {
                restore(inst, spec)?;
                return Err(e.into());
            }
        }
    }
    inst.loaded.semantic_hash = compiled.semantic_hash.clone();
    inst.loaded.source_hash = compiled.source_hash.clone();
    Ok(report)
}

/// `_config` iotas appended since `backup`.
fn lineage_len(store: &Store<MemoryJournal>, backup: &MemoryJournal) -> usize {
    use pim_core::Journal;
    let ns = config::config_ns();
    let now = store.journal().replay(&ns).map_or(0, |v| v.len());
    let before = backup.replay(&ns).map_or(0, |v| v.len());
    now - before
}
