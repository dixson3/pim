//! Generic DAG verbs besides nodes: `pim edge add|rm|list`,
//! `pim label add|rm`, `pim comment`.
//!
//! Edges are written on their `from` node (the iota target), so `from` must
//! be in the resolved namespace. `to` may live in another namespace
//! (`--to-namespace`): the core permits cross-namespace edges and no AppSpec
//! can express rules about them, so they are allowed but validated only
//! against the source namespace's spec (ADR 0012).

use std::path::Path;

use clap::{Args, Subcommand};
use pim_core::{
    ActorId, EdgeId, Error, Journal, Mutation, Namespace, Node, Op, Props, Result, Store,
};
use serde_json::{Value, json};

use crate::config::{UserCtx, UserInfo};
use crate::node::{parse_kv, render_node, title_of};
use crate::store::{GlobalArgs, actor_for, find_node, with_store};

const EDGE_HELP: &str = "Edge direction follows `bd dep add <from> <to>`: an edge from -> to \
means `from` depends on / is held by `to` (the iota is written on the dependent). In the \
issue app, `blocks` and `waits-for` go dependent -> dependency and `parent-child` goes \
child -> parent.";

/// `pim edge` arguments.
#[derive(Debug, Args)]
#[command(after_help = EDGE_HELP)]
pub struct EdgeArgs {
    #[command(subcommand)]
    command: EdgeCommand,
}

#[derive(Debug, Subcommand)]
enum EdgeCommand {
    /// Add an edge from -> to.
    #[command(after_help = EDGE_HELP)]
    Add {
        /// Source node (the dependent).
        from: String,
        /// Target node (the dependency / parent).
        to: String,
        /// Edge type (must be declared by the bound app, if any).
        #[arg(long = "type")]
        ty: String,
        /// Edge property `key=value` (JSON, else string).
        #[arg(long = "prop", value_name = "KEY=VALUE")]
        props: Vec<String>,
        /// Namespace of `to`, when it differs from the resolved namespace.
        #[arg(long)]
        to_namespace: Option<String>,
        /// Acting actor.
        #[arg(long)]
        by: Option<String>,
    },
    /// Remove an edge (by id) from its source node.
    Rm {
        /// Source node.
        from: String,
        /// Edge id (full hex or a unique prefix among the node's edges).
        edge: String,
        /// Acting actor.
        #[arg(long)]
        by: Option<String>,
    },
    /// List a node's outgoing (or incoming) edges.
    List {
        /// Node.
        id: String,
        /// List incoming edges instead.
        #[arg(long)]
        incoming: bool,
    },
}

/// `pim label` arguments.
#[derive(Debug, Args)]
pub struct LabelArgs {
    #[command(subcommand)]
    command: LabelCommand,
}

#[derive(Debug, Subcommand)]
enum LabelCommand {
    /// Add a label (exclusive label sets are enforced by the bound app).
    Add {
        /// Node.
        id: String,
        /// Label, e.g. `priority:p1`.
        label: String,
        /// Acting actor.
        #[arg(long)]
        by: Option<String>,
    },
    /// Remove a label.
    Rm {
        /// Node.
        id: String,
        /// Label.
        label: String,
        /// Acting actor.
        #[arg(long)]
        by: Option<String>,
    },
}

/// `pim comment` arguments.
#[derive(Debug, Args)]
pub struct CommentArgs {
    /// Node.
    id: String,
    /// Comment text.
    text: String,
    /// Acting actor.
    #[arg(long)]
    by: Option<String>,
}

fn edge_json(store: &Store<impl Journal>, e: &pim_core::Edge) -> Value {
    let end = |n: Option<&Node>| {
        n.map(|n| json!({"kind": n.kind, "ns": n.ns.as_str(), "title": title_of(n)}))
            .unwrap_or(Value::Null)
    };
    json!({
        "id": e.id.to_hex(),
        "type": e.ty,
        "from": e.from.to_hex(),
        "to": e.to.to_hex(),
        "props": e.props,
        "from_node": end(store.get(&e.from)),
        "to_node": end(store.get(&e.to)),
    })
}

fn find_edge(node: &Node, raw: &str) -> Result<EdgeId> {
    let want = raw.trim().to_ascii_lowercase();
    let hits: Vec<EdgeId> = node
        .edges_out
        .iter()
        .filter(|e| e.id.to_hex().starts_with(&want))
        .map(|e| e.id)
        .collect();
    match hits.as_slice() {
        [one] if !want.is_empty() => Ok(*one),
        [] => Err(Error::NotFound(format!(
            "edge {raw} on {}",
            node.id.short()
        ))),
        _ => Err(Error::InvalidArgs(format!(
            "edge id prefix {raw:?} is ambiguous"
        ))),
    }
}

fn get(store: &Store<impl Journal>, id: &pim_core::NodeId) -> Result<Node> {
    store
        .get(id)
        .cloned()
        .ok_or_else(|| Error::NotFound(format!("node {}", id.short())))
}

fn by_of(by: Option<&str>, raw: bool) -> Option<ActorId> {
    Some(ActorId::new(actor_for(by, raw)))
}

fn node_out(u: &UserInfo, node: &Node, verb: &str) -> (Value, String) {
    let mut m = u.head();
    m.insert(
        "node".into(),
        serde_json::to_value(node).unwrap_or(Value::Null),
    );
    (Value::Object(m), format!("{verb} {}", render_node(node)))
}

/// Run `pim edge`.
pub fn run_edge(args: &EdgeArgs, global: &GlobalArgs, cwd: &Path) -> Result<(Value, String)> {
    let mut ctx = UserCtx::open(global, cwd)?;
    let u = &ctx.info;
    let ns = u.resolved.ns.clone();
    with_store!(&mut ctx.opened, s => -> Result<(Value, String)> {
        match &args.command {
            EdgeCommand::Add { from, to, ty, props, to_namespace, by } => {
                let from = find_node(s, &ns, from)?;
                let to_ns = to_namespace.as_deref().map(Namespace::new).unwrap_or_else(|| ns.clone());
                let to = find_node(s, &to_ns, to)?;
                let mut p = Props::new();
                for kv in props {
                    let (k, v) = parse_kv(kv, true, "--prop")?;
                    p.insert(k, v);
                }
                let mut m = Mutation::edge_add(from, to, ty.clone(), p);
                m.by = by_of(by.as_deref(), u.raw);
                s.apply(&ns, vec![m])?;
                let node = get(s, &from)?;
                let edge = node
                    .edges_out
                    .iter()
                    .rev()
                    .find(|e| e.to == to && &e.ty == ty)
                    .ok_or_else(|| Error::Internal("edge not found after apply".into()))?;
                let mut out = u.head();
                out.insert("edge".into(), edge_json(s, edge));
                let human = format!(
                    "added edge {} {} -> {} ({ty})",
                    edge.id.short(),
                    from.short(),
                    to.short()
                );
                Ok((Value::Object(out), human))
            }
            EdgeCommand::Rm { from, edge, by } => {
                let from = find_node(s, &ns, from)?;
                let id = find_edge(&get(s, &from)?, edge)?;
                let mut m = Mutation::on(from, Op::EdgeRemove { id });
                m.by = by_of(by.as_deref(), u.raw);
                s.apply(&ns, vec![m])?;
                let mut out = u.head();
                out.insert("removed".into(), json!(id.to_hex()));
                out.insert("from".into(), json!(from.to_hex()));
                Ok((Value::Object(out), format!("removed edge {} from {}", id.short(), from.short())))
            }
            EdgeCommand::List { id, incoming } => {
                let id = find_node(s, &ns, id)?;
                let edges: Vec<pim_core::Edge> = if *incoming {
                    s.projection().edges_in(&id).cloned().collect()
                } else {
                    s.projection().edges_out(&id).cloned().collect()
                };
                let mut human = format!(
                    "{} {} edge(s) of {}",
                    edges.len(),
                    if *incoming { "incoming" } else { "outgoing" },
                    id.short()
                );
                for e in &edges {
                    human.push_str(&format!(
                        "\n  {} {} -> {} ({})",
                        e.id.short(),
                        e.from.short(),
                        e.to.short(),
                        e.ty
                    ));
                }
                let mut out = u.head();
                out.insert("node".into(), json!(id.to_hex()));
                out.insert("direction".into(), json!(if *incoming { "incoming" } else { "outgoing" }));
                out.insert("edges".into(), Value::Array(edges.iter().map(|e| edge_json(s, e)).collect()));
                Ok((Value::Object(out), human))
            }
        }
    })
}

/// Run `pim label`.
pub fn run_label(args: &LabelArgs, global: &GlobalArgs, cwd: &Path) -> Result<(Value, String)> {
    let mut ctx = UserCtx::open(global, cwd)?;
    let u = &ctx.info;
    let ns = u.resolved.ns.clone();
    with_store!(&mut ctx.opened, s => -> Result<(Value, String)> {
        let (id, op, by, verb) = match &args.command {
            LabelCommand::Add { id, label, by } => (id, Op::LabelAdd { label: label.clone() }, by, "labelled"),
            LabelCommand::Rm { id, label, by } => (id, Op::LabelRemove { label: label.clone() }, by, "unlabelled"),
        };
        let id = find_node(s, &ns, id)?;
        let mut m = Mutation::on(id, op);
        m.by = by_of(by.as_deref(), u.raw);
        s.apply(&ns, vec![m])?;
        Ok(node_out(u, &get(s, &id)?, verb))
    })
}

/// Run `pim comment`.
pub fn run_comment(args: &CommentArgs, global: &GlobalArgs, cwd: &Path) -> Result<(Value, String)> {
    let mut ctx = UserCtx::open(global, cwd)?;
    let u = &ctx.info;
    let ns = u.resolved.ns.clone();
    if args.text.trim().is_empty() {
        return Err(Error::InvalidArgs("comment text must not be empty".into()));
    }
    with_store!(&mut ctx.opened, s => -> Result<(Value, String)> {
        let id = find_node(s, &ns, &args.id)?;
        let mut m = Mutation::on(id, Op::Comment { body: args.text.clone() });
        m.by = by_of(args.by.as_deref(), u.raw);
        s.apply(&ns, vec![m])?;
        Ok(node_out(u, &get(s, &id)?, "commented on"))
    })
}
