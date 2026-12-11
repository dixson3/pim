//! Generic DAG verbs besides nodes: `pim edge add|rm|list`,
//! `pim label add|rm`, `pim comment`.
//!
//! Edges are written on their `from` node (the iota target), so `from` must
//! be in the resolved namespace. `to` may live in another namespace
//! (`--to-namespace`): the core permits cross-namespace edges and no AppSpec
//! can express rules about them, so they are allowed but validated only
//! against the source namespace's spec (ADR 0003).

use std::path::Path;

use clap::{Args, Subcommand};
use pim_core::{ActorId, EdgeId, Error, GraphRead, Mutation, Namespace, Node, Op, Props, Result};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::config::UserInfo;
use crate::context::Context;
use crate::node::{parse_kv, render_node, title_of};
use crate::store::{GlobalArgs, NodeIds, OpenMode, find_node, with_store};

const EDGE_HELP: &str = "Edge direction follows `bd dep add <from> <to>`: an edge from -> to \
means `from` depends on / is held by `to` (the iota is written on the dependent). In the \
issue app, `blocks` and `waits-for` go dependent -> dependency and `parent-child` goes \
child -> parent.";

/// `pim edge` arguments.
#[derive(Debug, Args)]
#[command(after_help = EDGE_HELP)]
pub struct EdgeArgs {
    #[command(subcommand)]
    pub command: EdgeCommand,
}

/// `pim edge` subcommands.
#[derive(Debug, Subcommand)]
pub enum EdgeCommand {
    /// Add an edge from -> to.
    #[command(after_help = EDGE_HELP)]
    Add(EdgeAddArgs),
    /// Remove an edge (by id) from its source node.
    Rm(EdgeRmArgs),
    /// List a node's outgoing (or incoming) edges.
    List(EdgeListArgs),
}

/// `pim edge add` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeAddArgs {
    /// Source node (the dependent).
    pub from: String,
    /// Target node (the dependency / parent).
    pub to: String,
    /// Edge type (must be declared by the bound app, if any).
    #[arg(long = "type")]
    #[serde(rename = "type")]
    pub ty: String,
    /// Edge property `key=value` (JSON, else string).
    #[arg(long = "prop", value_name = "KEY=VALUE")]
    #[serde(default, rename = "prop")]
    pub props: Vec<String>,
    /// Namespace of `to`, when it differs from the resolved namespace.
    #[arg(long)]
    #[serde(default, rename = "to-namespace")]
    pub to_namespace: Option<String>,
    /// Acting actor.
    #[arg(long)]
    #[serde(default)]
    pub by: Option<String>,
}

/// `pim edge rm` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeRmArgs {
    /// Source node.
    pub from: String,
    /// Edge id (full hex or a unique prefix among the node's edges).
    pub edge: String,
    /// Acting actor.
    #[arg(long)]
    #[serde(default)]
    pub by: Option<String>,
}

/// `pim edge list` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeListArgs {
    /// Node.
    pub id: String,
    /// List incoming edges instead.
    #[arg(long)]
    #[serde(default)]
    pub incoming: bool,
}

/// `pim label` arguments.
#[derive(Debug, Args)]
pub struct LabelArgs {
    #[command(subcommand)]
    pub command: LabelCommand,
}

/// `pim label` subcommands.
#[derive(Debug, Subcommand)]
pub enum LabelCommand {
    /// Add a label (exclusive label sets are enforced by the bound app).
    Add(LabelAddArgs),
    /// Remove a label.
    Rm(LabelRmArgs),
}

/// `pim label add` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabelAddArgs {
    /// Node.
    pub id: String,
    /// Label, e.g. `priority:p1`.
    pub label: String,
    /// Acting actor.
    #[arg(long)]
    #[serde(default)]
    pub by: Option<String>,
}

/// `pim label rm` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabelRmArgs {
    /// Node.
    pub id: String,
    /// Label.
    pub label: String,
    /// Acting actor.
    #[arg(long)]
    #[serde(default)]
    pub by: Option<String>,
}

/// `pim comment` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommentArgs {
    /// Node.
    pub id: String,
    /// Comment text.
    pub text: String,
    /// Acting actor.
    #[arg(long)]
    #[serde(default)]
    pub by: Option<String>,
}

fn edge_json(store: &(impl GraphRead + ?Sized), e: &pim_core::Edge) -> Result<Value> {
    let end = |n: Option<Node>| {
        n.map(|n| json!({"kind": n.kind, "ns": n.ns.as_str(), "title": title_of(&n)}))
            .unwrap_or(Value::Null)
    };
    Ok(json!({
        "id": e.id.to_hex(),
        "type": e.ty,
        "from": e.from.to_hex(),
        "to": e.to.to_hex(),
        "props": e.props,
        "from_node": end(store.node(&e.from)?),
        "to_node": end(store.node(&e.to)?),
    }))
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
        [] => Err(Error::NotFound(format!("edge {raw} on {}", node.id))),
        _ => Err(Error::InvalidArgs(format!(
            "edge id prefix {raw:?} is ambiguous"
        ))),
    }
}

fn get(store: &(impl GraphRead + ?Sized), id: &pim_core::NodeId) -> Result<Node> {
    store
        .node(id)?
        .ok_or_else(|| Error::NotFound(format!("node {id}")))
}

fn by_of(u: &UserInfo, by: Option<&str>) -> Option<ActorId> {
    Some(ActorId::new(u.actor_for(by)))
}

fn node_out(
    store: &(impl GraphRead + ?Sized),
    u: &UserInfo,
    node: &Node,
    verb: &str,
) -> Result<(Value, String)> {
    let mut m = u.head();
    m.insert(
        "node".into(),
        serde_json::to_value(node).unwrap_or(Value::Null),
    );
    Ok((
        Value::Object(m),
        format!("{verb} {}", render_node(node, &NodeIds::new(store)?)),
    ))
}

/// Run `pim edge`.
pub fn run_edge(args: &EdgeArgs, global: &GlobalArgs, cwd: &Path) -> Result<(Value, String)> {
    let mode = if matches!(args.command, EdgeCommand::List(_)) {
        OpenMode::ReadOnly
    } else {
        OpenMode::Existing
    };
    let mut cx = Context::open(global, cwd, mode)?;
    run_edge_in(&args.command, &mut cx)
}

/// Run one `pim edge` subcommand against an open [`Context`].
pub fn run_edge_in(command: &EdgeCommand, cx: &mut Context) -> Result<(Value, String)> {
    cx.transact(|cx| run_edge_in_command(command, cx))
}

fn run_edge_in_command(command: &EdgeCommand, cx: &mut Context) -> Result<(Value, String)> {
    let ctx = cx.user()?;
    let u = &ctx.info;
    let ns = u.resolved.ns.clone();
    with_store!(&mut *ctx.opened, s => -> Result<(Value, String)> {
        match command {
            EdgeCommand::Add(EdgeAddArgs { from, to, ty, props, to_namespace, by }) => {
                let from = find_node(s, &ns, from)?;
                let to_ns = to_namespace.as_deref().map(Namespace::new).unwrap_or_else(|| ns.clone());
                let to = find_node(s, &to_ns, to)?;
                let mut p = Props::new();
                for kv in props {
                    let (k, v) = parse_kv(kv, true, "--prop")?;
                    p.insert(k, v);
                }
                let mut m = Mutation::edge_add(from, to, ty.clone(), p);
                m.by = by_of(u, by.as_deref());
                crate::process::guarded_apply(s, &ns, vec![m])?;
                let node = get(s, &from)?;
                let edge = node
                    .edges_out
                    .iter()
                    .rev()
                    .find(|e| e.to == to && &e.ty == ty)
                    .ok_or_else(|| Error::Internal("edge not found after apply".into()))?;
                let mut out = u.head();
                out.insert("edge".into(), edge_json(s, edge)?);
                let ids = NodeIds::new(s)?;
                let human = format!(
                    "added edge {} {} -> {} ({ty})",
                    edge.id.short(),
                    ids.display(&from),
                    ids.display(&to)
                );
                Ok((Value::Object(out), human))
            }
            EdgeCommand::Rm(EdgeRmArgs { from, edge, by }) => {
                let from = find_node(s, &ns, from)?;
                let id = find_edge(&get(s, &from)?, edge)?;
                let mut m = Mutation::on(from, Op::EdgeRemove { id });
                m.by = by_of(u, by.as_deref());
                crate::process::guarded_apply(s, &ns, vec![m])?;
                let mut out = u.head();
                out.insert("removed".into(), json!(id.to_hex()));
                out.insert("from".into(), json!(from.to_hex()));
                Ok((Value::Object(out), format!("removed edge {} from {}", id.short(), NodeIds::new(s)?.display(&from))))
            }
            EdgeCommand::List(EdgeListArgs { id, incoming }) => {
                let id = find_node(s, &ns, id)?;
                let edges: Vec<pim_core::Edge> = if *incoming {
                    s.incoming(&id)?
                } else {
                    s.outgoing(&id)?
                };
                let ids = NodeIds::new(s)?;
                let mut human = format!(
                    "{} {} edge(s) of {}",
                    edges.len(),
                    if *incoming { "incoming" } else { "outgoing" },
                    ids.display(&id)
                );
                for e in &edges {
                    human.push_str(&format!(
                        "\n  {} {} -> {} ({})",
                        e.id.short(),
                        ids.display(&e.from),
                        ids.display(&e.to),
                        e.ty
                    ));
                }
                let mut out = u.head();
                out.insert("node".into(), json!(id.to_hex()));
                out.insert("direction".into(), json!(if *incoming { "incoming" } else { "outgoing" }));
                out.insert("edges".into(), Value::Array(edges.iter().map(|e| edge_json(s, e)).collect::<Result<_>>()?));
                Ok((Value::Object(out), human))
            }
        }
    })
}

/// Run `pim label`.
pub fn run_label(args: &LabelArgs, global: &GlobalArgs, cwd: &Path) -> Result<(Value, String)> {
    let mut cx = Context::open(global, cwd, OpenMode::Existing)?;
    run_label_in(&args.command, &mut cx)
}

/// Run one `pim label` subcommand against an open [`Context`].
pub fn run_label_in(command: &LabelCommand, cx: &mut Context) -> Result<(Value, String)> {
    cx.transact(|cx| run_label_in_command(command, cx))
}

fn run_label_in_command(command: &LabelCommand, cx: &mut Context) -> Result<(Value, String)> {
    let ctx = cx.user()?;
    let u = &ctx.info;
    let ns = u.resolved.ns.clone();
    with_store!(&mut *ctx.opened, s => -> Result<(Value, String)> {
        let (id, op, by, verb) = match command {
            LabelCommand::Add(LabelAddArgs { id, label, by }) => (id, Op::LabelAdd { label: label.clone() }, by, "labelled"),
            LabelCommand::Rm(LabelRmArgs { id, label, by }) => (id, Op::LabelRemove { label: label.clone() }, by, "unlabelled"),
        };
        let id = find_node(s, &ns, id)?;
        let mut m = Mutation::on(id, op);
        m.by = by_of(u, by.as_deref());
        crate::process::guarded_apply(s, &ns, vec![m])?;
        node_out(s, u, &get(s, &id)?, verb)
    })
}

/// Run `pim comment`.
pub fn run_comment(args: &CommentArgs, global: &GlobalArgs, cwd: &Path) -> Result<(Value, String)> {
    let mut cx = Context::open(global, cwd, OpenMode::Existing)?;
    run_comment_in(args, &mut cx)
}

/// Run `pim comment` against an open [`Context`].
pub fn run_comment_in(args: &CommentArgs, cx: &mut Context) -> Result<(Value, String)> {
    cx.transact(|cx| run_comment_in_command(args, cx))
}

fn run_comment_in_command(args: &CommentArgs, cx: &mut Context) -> Result<(Value, String)> {
    let ctx = cx.user()?;
    let u = &ctx.info;
    let ns = u.resolved.ns.clone();
    if args.text.trim().is_empty() {
        return Err(Error::InvalidArgs("comment text must not be empty".into()));
    }
    with_store!(&mut *ctx.opened, s => -> Result<(Value, String)> {
        let id = find_node(s, &ns, &args.id)?;
        let mut m = Mutation::on(id, Op::Comment { body: args.text.clone() });
        m.by = by_of(u, args.by.as_deref());
        crate::process::guarded_apply(s, &ns, vec![m])?;
        node_out(s, u, &get(s, &id)?, "commented on")
    })
}
