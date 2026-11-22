//! Lowering (contracts.md §L.3, §L.5, C4.2, C4.4): a deterministic,
//! canonically ordered mutation **plan**, plus the semantic form and hashes.
//!
//! The plan is pure data. Endpoints stay symbolic (indices into
//! [`Plan::creates`]) because runtime ids exist only at apply time (P2):
//! P2 calls `Store::predict_create_ids` on [`Plan::create_mutations`] and then
//! [`Plan::mutations`] with the predicted ids, back to back (C9.4). Nothing
//! here touches a `Store`.
//!
//! Canonical order: (a) one `Create` per node, by qualified alias, with the
//! `app` / `app_hash` stamps; (b) one `LabelAdd` per (node, label), by
//! (qualified alias, label), including the `pim-alias:<alias>` carrier;
//! (c) one `EdgeAdd` per edge, by qualified edge alias, with prop
//! `"pim-alias"`; (d) one `RefAdd` per ref, by (target, kind, locator, role).
//! Every mutation has `by = actor`.

use std::collections::BTreeMap;

use pim_core::model::canonical_json;
use pim_core::{Mutation, Namespace, NodeId, Op, Props, RefKind};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::diag::Span;
use crate::profile::{ALIAS_LABEL_PREFIX, EDGE_ALIAS_PROP, MOUNT_LABEL_PREFIX, MOUNT_SEPARATOR};
use crate::resolve::Definition;

/// Step (a): one node create.
#[derive(Clone, Debug, PartialEq)]
pub struct PlannedCreate {
    /// Qualified alias.
    pub alias: String,
    /// Node kind.
    pub kind: String,
    /// Authored props plus the `app` / `app_hash` stamps.
    pub props: Props,
    /// The declaring form.
    pub span: Span,
}

/// Step (b): one label add.
#[derive(Clone, Debug, PartialEq)]
pub struct PlannedLabel {
    /// Index into [`Plan::creates`].
    pub node: usize,
    /// Label text.
    pub label: String,
    /// True for the `pim-alias:` carrier.
    pub carrier: bool,
    /// The declaring form (the node's form for the carrier).
    pub span: Span,
}

/// Step (c): one edge add.
#[derive(Clone, Debug, PartialEq)]
pub struct PlannedEdge {
    /// Qualified edge alias.
    pub alias: String,
    /// Edge type.
    pub ty: String,
    /// Index of the `from` node in [`Plan::creates`].
    pub from: usize,
    /// Index of the `to` node.
    pub to: usize,
    /// Authored props plus `"pim-alias"`.
    pub props: Props,
    /// True for a generated membership edge.
    pub generated: bool,
    /// The declaring form.
    pub span: Span,
}

/// Step (d): one ref add.
#[derive(Clone, Debug, PartialEq)]
pub struct PlannedRef {
    /// Index of the target node.
    pub node: usize,
    /// Ref kind.
    pub kind: RefKind,
    /// Locator, verbatim.
    pub locator: String,
    /// Optional role.
    pub role: Option<String>,
    /// The declaring form.
    pub span: Span,
}

/// Kind of one plan step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepKind {
    /// `Create`
    Create,
    /// `LabelAdd`
    LabelAdd,
    /// `EdgeAdd`
    EdgeAdd,
    /// `RefAdd`
    RefAdd,
}

/// One step of the batch in canonical order, for error location (C9.5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanStep {
    /// Position in the batch.
    pub index: usize,
    /// What it is.
    pub kind: StepKind,
    /// Node alias (creates, labels, refs) or edge alias (edges).
    pub alias: String,
    /// Label text, edge type or node kind, for display.
    pub detail: String,
    /// The declaring form; its start is the opening paren.
    pub span: Span,
}

/// The mutation plan (C2.3 layer 4, before ids exist).
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// Target namespace.
    pub namespace: String,
    /// Bound app name (`app` stamp).
    pub app: String,
    /// Bound app hash (`app_hash` stamp).
    pub app_hash: String,
    /// Actor written as `by` on every mutation.
    pub actor: String,
    /// Step (a).
    pub creates: Vec<PlannedCreate>,
    /// Step (b).
    pub labels: Vec<PlannedLabel>,
    /// Step (c).
    pub edges: Vec<PlannedEdge>,
    /// Step (d).
    pub refs: Vec<PlannedRef>,
    /// Qualified node alias → index into `creates`.
    pub alias_index: BTreeMap<String, usize>,
}

/// [`Plan::mutations`] got the wrong number of ids.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdCountMismatch {
    /// Creates in the plan.
    pub expected: usize,
    /// Ids supplied.
    pub got: usize,
}

impl std::fmt::Display for IdCountMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "plan has {} creates but {} ids were supplied",
            self.expected, self.got
        )
    }
}

impl std::error::Error for IdCountMismatch {}

/// Build the plan for a resolved definition.
pub fn plan(def: &Definition, actor: &str) -> Plan {
    let alias_index: BTreeMap<String, usize> = def
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.alias.clone(), i))
        .collect();
    let creates = def
        .nodes
        .iter()
        .map(|n| {
            let mut props = n.props.clone();
            props.insert("app".into(), json!(def.app.name));
            props.insert("app_hash".into(), json!(def.app.hash));
            PlannedCreate {
                alias: n.alias.clone(),
                kind: n.kind.clone(),
                props,
                span: n.span,
            }
        })
        .collect();
    let mut labels = Vec::new();
    for (i, n) in def.nodes.iter().enumerate() {
        labels.push(PlannedLabel {
            node: i,
            label: format!("{ALIAS_LABEL_PREFIX}{}", n.alias),
            carrier: true,
            span: n.span,
        });
        for l in &n.labels {
            labels.push(PlannedLabel {
                node: i,
                label: l.label.clone(),
                carrier: false,
                span: l.span,
            });
        }
    }
    // Nodes are already alias-sorted, so (node index, label) is (alias, label).
    labels.sort_by(|a, b| (a.node, &a.label).cmp(&(b.node, &b.label)));
    let edges = def
        .edges
        .iter()
        .map(|e| {
            let mut props = e.props.clone();
            props.insert(EDGE_ALIAS_PROP.into(), json!(e.alias));
            PlannedEdge {
                alias: e.alias.clone(),
                ty: e.ty.clone(),
                from: alias_index[&e.from],
                to: alias_index[&e.to],
                props,
                generated: e.generated,
                span: e.span,
            }
        })
        .collect();
    let refs = def
        .refs
        .iter()
        .map(|r| PlannedRef {
            node: alias_index[&r.target],
            kind: r.kind.clone(),
            locator: r.locator.clone(),
            role: r.role.clone(),
            span: r.span,
        })
        .collect();
    Plan {
        namespace: def.namespace.clone(),
        app: def.app.name.clone(),
        app_hash: def.app.hash.clone(),
        actor: actor.to_string(),
        creates,
        labels,
        edges,
        refs,
        alias_index,
    }
}

impl Plan {
    /// Total number of mutations.
    pub fn len(&self) -> usize {
        self.creates.len() + self.labels.len() + self.edges.len() + self.refs.len()
    }

    /// True if the plan holds no mutation.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The target namespace.
    pub fn ns(&self) -> Namespace {
        Namespace::new(self.namespace.clone())
    }

    /// Step (a) as mutations, for `Store::predict_create_ids`.
    pub fn create_mutations(&self) -> Vec<Mutation> {
        self.creates
            .iter()
            .map(|c| Mutation::create(c.kind.clone(), c.props.clone()).by(self.actor.as_str()))
            .collect()
    }

    /// The full batch in canonical order, with endpoints substituted by
    /// `created` (one id per create, in order, as predicted by P2).
    pub fn mutations(&self, created: &[NodeId]) -> Result<Vec<Mutation>, IdCountMismatch> {
        if created.len() != self.creates.len() {
            return Err(IdCountMismatch {
                expected: self.creates.len(),
                got: created.len(),
            });
        }
        let by = self.actor.as_str();
        let mut out = self.create_mutations();
        for l in &self.labels {
            out.push(
                Mutation::on(
                    created[l.node],
                    Op::LabelAdd {
                        label: l.label.clone(),
                    },
                )
                .by(by),
            );
        }
        for e in &self.edges {
            out.push(
                Mutation::edge_add(
                    created[e.from],
                    created[e.to],
                    e.ty.clone(),
                    e.props.clone(),
                )
                .by(by),
            );
        }
        for r in &self.refs {
            out.push(
                Mutation::ref_add(
                    created[r.node],
                    r.kind.clone(),
                    r.locator.clone(),
                    r.role.clone(),
                )
                .by(by),
            );
        }
        Ok(out)
    }

    /// Every step in batch order, with alias and span (C9.5 error location).
    pub fn steps(&self) -> Vec<PlanStep> {
        let mut out = Vec::with_capacity(self.len());
        for c in &self.creates {
            out.push((StepKind::Create, c.alias.clone(), c.kind.clone(), c.span));
        }
        for l in &self.labels {
            out.push((
                StepKind::LabelAdd,
                self.creates[l.node].alias.clone(),
                l.label.clone(),
                l.span,
            ));
        }
        for e in &self.edges {
            out.push((StepKind::EdgeAdd, e.alias.clone(), e.ty.clone(), e.span));
        }
        for r in &self.refs {
            out.push((
                StepKind::RefAdd,
                self.creates[r.node].alias.clone(),
                r.locator.clone(),
                r.span,
            ));
        }
        out.into_iter()
            .enumerate()
            .map(|(index, (kind, alias, detail, span))| PlanStep {
                index,
                kind,
                alias,
                detail,
                span,
            })
            .collect()
    }
}

fn props_value(p: &Props) -> Value {
    Value::Object(p.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
}

/// The semantic form (§L.5): header `:id`/`:doc`, comments, layout,
/// declaration order and generic-versus-alias form choice do not affect it.
/// `labels` excludes the alias carrier; props exclude stamps, the injected
/// status and the edge `pim-alias` carrier.
pub fn semantic_form(def: &Definition) -> Value {
    let mut app = Map::new();
    app.insert("name".into(), json!(def.app.name));
    if def.app.pinned {
        app.insert("hash".into(), json!(def.app.hash));
    }
    let nodes: Vec<Value> = def
        .nodes
        .iter()
        .map(|n| {
            json!({
                "alias": n.alias,
                "kind": n.kind,
                "props": props_value(&n.props),
                "labels": n.labels.iter().map(|l| l.label.clone()).collect::<Vec<_>>(),
            })
        })
        .collect();
    let edges: Vec<Value> = def
        .edges
        .iter()
        .map(|e| {
            json!({
                "alias": e.alias,
                "type": e.ty,
                "from": e.from,
                "to": e.to,
                "props": props_value(&e.props),
            })
        })
        .collect();
    let refs: Vec<Value> = def
        .refs
        .iter()
        .map(|r| {
            let mut m = Map::new();
            m.insert("target".into(), json!(r.target));
            m.insert(
                "kind".into(),
                serde_json::to_value(&r.kind).unwrap_or(Value::Null),
            );
            m.insert("locator".into(), json!(r.locator));
            if let Some(role) = &r.role {
                m.insert("role".into(), json!(role));
            }
            Value::Object(m)
        })
        .collect();
    json!({
        "format": "pim/document",
        "version": 1,
        "role": "definition",
        "namespace": def.namespace,
        "app": Value::Object(app),
        "nodes": nodes,
        "edges": edges,
        "refs": refs,
    })
}

/// `canonical_json` text of a value.
pub fn canonical_text(v: &Value) -> String {
    let mut s = String::new();
    canonical_json(v, &mut s);
    s
}

/// Semantic hash: sha256 hex of `canonical_json(semantic_form(def))`.
pub fn semantic_hash(def: &Definition) -> String {
    hex::encode(Sha256::digest(
        canonical_text(&semantic_form(def)).as_bytes(),
    ))
}

/// Source hash: sha256 hex of the exact bytes (C4.4).
pub fn source_hash(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Content identity of a definition for mounting (ADR 0015): the
/// [`semantic_hash`] of the definition with its app pinned to the resolved
/// app hash. Equal to the semantic hash of a document that pins
/// `:app_hash`; independent of the mount name, header `:id`/`:doc`,
/// comments, layout and declaration order.
pub fn mount_digest(def: &Definition) -> String {
    let mut pinned = def.clone();
    pinned.app.pinned = true;
    semantic_hash(&pinned)
}

/// The mounted alias of document alias `alias` under mount `name`.
pub fn mounted_alias(name: &str, alias: &str) -> String {
    format!("{name}{MOUNT_SEPARATOR}{alias}")
}

/// The mount label of mount `name` with content identity `digest`.
pub fn mount_label(name: &str, digest: &str) -> String {
    format!("{MOUNT_LABEL_PREFIX}{name}@{digest}")
}

/// Parse a mount label into (name, digest).
pub fn parse_mount_label(label: &str) -> Option<(&str, &str)> {
    label.strip_prefix(MOUNT_LABEL_PREFIX)?.split_once('@')
}

/// The plan of mounting `def` as `name` (ADR 0015): [`plan`] with every
/// node and edge alias rewritten to [`mounted_alias`] and one extra
/// [`mount_label`] per node. The caller checks that `name` is a valid
/// alias; aliases, endpoints and refs keep their canonical order because
/// one common prefix preserves the sort.
pub fn mount_plan(def: &Definition, name: &str, digest: &str, actor: &str) -> Plan {
    let mut p = plan(def, actor);
    for c in &mut p.creates {
        c.alias = mounted_alias(name, &c.alias);
    }
    for l in &mut p.labels {
        if l.carrier {
            l.label = format!("{ALIAS_LABEL_PREFIX}{}", p.creates[l.node].alias);
        }
    }
    let label = mount_label(name, digest);
    for (i, c) in p.creates.iter().enumerate() {
        p.labels.push(PlannedLabel {
            node: i,
            label: label.clone(),
            carrier: false,
            span: c.span,
        });
    }
    p.labels
        .sort_by(|a, b| (a.node, &a.label).cmp(&(b.node, &b.label)));
    for e in &mut p.edges {
        e.alias = mounted_alias(name, &e.alias);
        e.props.insert(EDGE_ALIAS_PROP.into(), json!(e.alias));
    }
    p.alias_index = p
        .alias_index
        .into_iter()
        .map(|(a, i)| (mounted_alias(name, &a), i))
        .collect();
    p
}
