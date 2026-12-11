//! Generic node verbs: `pim node create|show|update|close|reopen|rm|list`.
//!
//! They work on any namespace. On a bound namespace every write is
//! validated by the binding's AppSpec (`prepare_op` / `check_create` /
//! transitions, via `Store::apply`) and every created node is stamped with
//! `app` / `app_hash`; `--raw` skips both and records the actor as
//! `raw:<actor>`.

use std::path::Path;

use clap::{Args, Subcommand};
use pim_core::appspec::STATUS_PROP;
use pim_core::model::STATUS_CLOSED;
use pim_core::{
    ActorId, AppSpec, CommandStore, Error, GraphRead, Mutation, Namespace, Node, NodeId, Op, Props,
    Result,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::config::{self, STAMP_APP, STAMP_APP_HASH, UserInfo};
use crate::context::Context;
use crate::store::{GlobalArgs, NodeIds, OpenMode, find_node, with_store};

/// `pim node` arguments.
#[derive(Debug, Args)]
pub struct NodeArgs {
    #[command(subcommand)]
    pub command: NodeCommand,
}

/// `pim node` subcommands.
#[derive(Debug, Subcommand)]
pub enum NodeCommand {
    /// Create a node.
    Create(CreateArgs),
    /// Show a node.
    Show(ShowArgs),
    /// Set props, status and labels on a node.
    Update(UpdateArgs),
    /// Close a node.
    Close(CloseArgs),
    /// Reopen a closed node.
    Reopen(ReopenArgs),
    /// Tombstone (delete) a node. Requires --yes.
    Rm(RmArgs),
    /// List nodes in the namespace.
    List(ListArgs),
    /// Completion guards: enable, seal, show (ADR 0019).
    Guard(crate::closeguard::GuardArgs),
}

/// `pim node create` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateArgs {
    /// Node kind (must be declared by the bound app, if any).
    #[arg(long)]
    pub kind: String,
    /// Property `key=value`; the value is parsed as JSON, else taken as a string.
    #[arg(long = "prop", value_name = "KEY=VALUE")]
    #[serde(default, rename = "prop")]
    pub props: Vec<String>,
    /// Property `key=value`; the value is always a string.
    #[arg(long = "prop-str", value_name = "KEY=VALUE")]
    #[serde(default, rename = "prop-str")]
    pub prop_strs: Vec<String>,
    /// Label (repeatable).
    #[arg(long = "label")]
    #[serde(default, rename = "label")]
    pub labels: Vec<String>,
    /// Acting actor.
    #[arg(long)]
    #[serde(default)]
    pub by: Option<String>,
}

/// `pim node show` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShowArgs {
    /// Node id (full hex or a unique prefix).
    pub id: String,
}

/// `pim node update` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateArgs {
    /// Node id (full hex or a unique prefix).
    pub id: String,
    /// Set a property `key=value` (JSON, else string). `key=null` unsets it.
    #[arg(long = "set", value_name = "KEY=VALUE")]
    #[serde(default, rename = "set")]
    pub sets: Vec<String>,
    /// Set a property `key=value`; the value is always a string.
    #[arg(long = "set-str", value_name = "KEY=VALUE")]
    #[serde(default, rename = "set-str")]
    pub set_strs: Vec<String>,
    /// Move to this status (`closed` closes the node).
    #[arg(long)]
    #[serde(default)]
    pub status: Option<String>,
    /// Add a label (repeatable).
    #[arg(long = "add-label")]
    #[serde(default, rename = "add-label")]
    pub add_labels: Vec<String>,
    /// Remove a label (repeatable).
    #[arg(long = "rm-label")]
    #[serde(default, rename = "rm-label")]
    pub rm_labels: Vec<String>,
    /// Acting actor.
    #[arg(long)]
    #[serde(default)]
    pub by: Option<String>,
}

/// `pim node close` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CloseArgs {
    /// Node id (full hex or a unique prefix).
    pub id: String,
    /// Why it was closed.
    #[arg(long)]
    #[serde(default)]
    pub reason: Option<String>,
    /// Acting actor.
    #[arg(long)]
    #[serde(default)]
    pub by: Option<String>,
}

/// `pim node reopen` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReopenArgs {
    /// Node id (full hex or a unique prefix).
    pub id: String,
    /// Acting actor.
    #[arg(long)]
    #[serde(default)]
    pub by: Option<String>,
}

/// `pim node rm` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RmArgs {
    /// Node id (full hex or a unique prefix).
    pub id: String,
    /// Confirm the deletion.
    #[arg(long)]
    #[serde(default)]
    pub yes: bool,
    /// Acting actor.
    #[arg(long)]
    #[serde(default)]
    pub by: Option<String>,
}

/// `pim node list` filters (shared by app `list` templates).
#[derive(Debug, Args, Default, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ListArgs {
    /// Only this kind.
    #[arg(long)]
    pub kind: Option<String>,
    /// Only this effective status.
    #[arg(long)]
    pub status: Option<String>,
    /// Only nodes carrying this label (repeatable; all must match).
    #[arg(long = "label")]
    #[serde(rename = "label")]
    pub labels: Vec<String>,
    /// Only nodes whose top-level prop equals the value (JSON, else string;
    /// repeatable, all must match). `KEY=null` matches an unset prop.
    #[arg(long = "prop", value_name = "KEY=VALUE")]
    #[serde(rename = "prop")]
    pub props: Vec<String>,
    /// As `--prop`, with the value always a string.
    #[arg(long = "prop-str", value_name = "KEY=VALUE")]
    #[serde(rename = "prop-str")]
    pub prop_strs: Vec<String>,
    /// Prop equalities already parsed (list templates); not a CLI flag.
    #[arg(skip)]
    #[serde(skip)]
    pub prop_eq: Vec<(String, Value)>,
    /// Only nodes stamped with this app.
    #[arg(long = "stamp", value_name = "APP")]
    pub stamp: Option<String>,
    /// Only open (not closed) nodes.
    #[arg(long, conflicts_with = "closed")]
    pub open: bool,
    /// Only closed nodes.
    #[arg(long)]
    pub closed: bool,
    /// At most this many nodes.
    #[arg(long)]
    pub limit: Option<usize>,
}

/// Parse `key=value`. With `json`, the value is JSON if it parses, else a
/// string.
pub fn parse_kv(raw: &str, json: bool, flag: &str) -> Result<(String, Value)> {
    let (k, v) = raw
        .split_once('=')
        .ok_or_else(|| Error::InvalidArgs(format!("{flag} {raw:?}: expected KEY=VALUE")))?;
    let k = k.trim();
    if k.is_empty() {
        return Err(Error::InvalidArgs(format!("{flag} {raw:?}: empty key")));
    }
    let value = if json {
        serde_json::from_str(v).unwrap_or_else(|_| Value::String(v.to_string()))
    } else {
        Value::String(v.to_string())
    };
    Ok((k.to_string(), value))
}

fn reject_stamp_fields(keys: &[&str], raw: bool) -> Result<()> {
    if raw {
        return Ok(());
    }
    if let Some(k) = keys
        .iter()
        .find(|k| **k == STAMP_APP || **k == STAMP_APP_HASH)
    {
        return Err(Error::InvalidArgs(format!(
            "prop {k:?} is set by pim (the app stamp); use --raw to override"
        )));
    }
    Ok(())
}

/// The effective status of a node (see `pim_core::appspec`).
pub fn status_of(n: &Node) -> &str {
    AppSpec::effective_status(n)
}

/// Title-ish text for display: `title`, else `text`, else `name`.
pub fn title_of(n: &Node) -> String {
    ["title", "text", "name"]
        .iter()
        .find_map(|k| n.props.get(*k).and_then(Value::as_str))
        .unwrap_or("")
        .to_string()
}

fn by_of(u: &UserInfo, by: Option<&str>) -> Option<ActorId> {
    Some(ActorId::new(u.actor_for(by)))
}

fn with_by(mut m: Mutation, by: &Option<ActorId>) -> Mutation {
    m.by = by.clone();
    m
}

/// Create a node of `kind` with `props` and `labels` in one apply, stamped
/// unless raw. `extra` builds further mutations from the new node's
/// (predicted) id; they join the same transactional apply. Returns the id.
pub fn create_node<S: CommandStore>(
    store: &mut S,
    u: &UserInfo,
    kind: &str,
    mut props: Props,
    labels: &[String],
    extra: impl FnOnce(NodeId) -> Result<Vec<Mutation>>,
    by: Option<ActorId>,
) -> Result<NodeId> {
    if !u.raw {
        config::stamp_props(&mut props, &u.resolved);
    }
    let ns = &u.resolved.ns;
    let create = with_by(Mutation::create(kind, props), &by);
    let id = store.predict_create_ids(ns, std::slice::from_ref(&create))?[0];
    let mut muts = vec![create];
    muts.extend(
        labels
            .iter()
            .map(|l| with_by(Mutation::on(id, Op::LabelAdd { label: l.clone() }), &by)),
    );
    muts.extend(extra(id)?);
    let report = crate::process::guarded_apply(store, ns, muts)?;
    if report.created.first() != Some(&id) {
        return Err(Error::Internal("created id differs from prediction".into()));
    }
    Ok(id)
}

/// Ops that move `node` to `status`: `closed` → [`AppSpec::close_ops`]; from closed, a
/// status prop update followed by Reopen; otherwise a status prop update.
pub fn status_ops(node: &Node, status: &str, reason: Option<String>) -> Vec<Op> {
    let set = |s: &str| Op::Set {
        field: STATUS_PROP.into(),
        value: json!(s),
    };
    if status == STATUS_CLOSED {
        return AppSpec::close_ops(node, reason);
    }
    if node.status == STATUS_CLOSED {
        return vec![set(status), Op::Reopen];
    }
    vec![set(status)]
}

/// JSON for one node: the serialized `Node` plus `effective_status` (the app-level status;
/// top-level `status` is only the open/closed lifecycle). Every envelope that carries a node
/// — generic verbs and app verbs alike — goes through here.
pub fn node_json(n: &Node) -> Value {
    let mut v = serde_json::to_value(n).unwrap_or(Value::Null);
    if let Value::Object(m) = &mut v {
        m.insert("effective_status".into(), json!(status_of(n)));
    }
    v
}

/// Human rendering of one node.
pub fn render_node(n: &Node, ids: &NodeIds) -> String {
    let mut out = format!(
        "{} [{}] {} {}",
        ids.display(&n.id),
        n.kind,
        status_of(n),
        title_of(n)
    );
    if n.tombstoned {
        out.push_str(" (deleted)");
    }
    if !n.labels.is_empty() {
        out.push_str(&format!(
            "\n  labels: {}",
            n.labels.iter().cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    for (k, v) in &n.props {
        if matches!(k.as_str(), "title" | "text") {
            continue;
        }
        out.push_str(&format!("\n  {k} = {v}"));
    }
    for e in &n.edges_out {
        out.push_str(&format!(
            "\n  -> {} ({}) {}",
            ids.display(&e.to),
            e.ty,
            e.id.short()
        ));
    }
    for c in &n.comments {
        out.push_str(&format!(
            "\n  # {}: {}",
            c.by.as_ref().map(|a| a.as_str()).unwrap_or("?"),
            c.body
        ));
    }
    out
}

fn get(store: &(impl GraphRead + ?Sized), id: &NodeId) -> Result<Node> {
    store
        .node(id)?
        .ok_or_else(|| Error::NotFound(format!("node {id}")))
}

fn done(
    store: &(impl GraphRead + ?Sized),
    u: &UserInfo,
    node: &Node,
    verb: &str,
) -> Result<(Value, String)> {
    let ids = NodeIds::new(store)?;
    let mut m = u.head();
    m.insert("node".into(), node_json(node));
    let human = if verb.is_empty() {
        render_node(node, &ids)
    } else {
        format!("{verb} {}", render_node(node, &ids))
    };
    Ok((Value::Object(m), human))
}

/// `node show` over any fallible graph read: the same resolution
/// (`find_node` in the resolved namespace), lookup and output as the verb.
/// Storage errors propagate (never `not_found`).
pub fn show_read<R: GraphRead + ?Sized>(
    store: &R,
    u: &UserInfo,
    raw_id: &str,
) -> Result<(Value, String)> {
    let id = find_node(store, &u.resolved.ns, raw_id)?;
    done(store, u, &get(store, &id)?, "")
}

/// Whether `n` passes the `args` filter (tombstoned excluded).
fn selected(n: &Node, args: &ListArgs, props: &[(String, Value)]) -> bool {
    !n.tombstoned
        && props
            .iter()
            .all(|(k, v)| n.props.get(k).unwrap_or(&Value::Null) == v)
        && args.kind.as_ref().is_none_or(|k| &n.kind == k)
        && args.status.as_ref().is_none_or(|s| status_of(n) == s)
        && args.labels.iter().all(|l| n.labels.contains(l))
        && args
            .stamp
            .as_ref()
            .is_none_or(|a| n.props.get(STAMP_APP).and_then(Value::as_str) == Some(a))
        && (!args.open || n.status != STATUS_CLOSED)
        && (!args.closed || n.status == STATUS_CLOSED)
}

/// Sort selected nodes (creation time, then id) and apply the limit.
fn order_selected<N: std::borrow::Borrow<Node>>(nodes: &mut Vec<N>, args: &ListArgs) {
    nodes.sort_by(|a, b| {
        let (a, b) = (a.borrow(), b.borrow());
        a.created_at
            .cmp(&b.created_at)
            .then_with(|| a.id.to_hex().cmp(&b.id.to_hex()))
    });
    if let Some(limit) = args.limit {
        nodes.truncate(limit);
    }
}

/// [`select`] over any fallible graph read (owned nodes; storage errors
/// propagate, never an empty selection).
pub fn select_read<R: GraphRead + ?Sized>(
    store: &R,
    ns: &Namespace,
    args: &ListArgs,
) -> Result<Vec<Node>> {
    let props = args.prop_filters()?;
    let mut nodes: Vec<Node> = store
        .nodes_in(ns)?
        .into_iter()
        .filter(|n| selected(n, args, &props))
        .collect();
    order_selected(&mut nodes, args);
    Ok(nodes)
}

/// A table of nodes (id prefix, kind, status, title-or-text, labels).
pub fn render_table(nodes: &[&Node], show: &[String], ids: &NodeIds) -> String {
    if nodes.is_empty() {
        return "no nodes".into();
    }
    let mut builder = tabled::builder::Builder::default();
    let mut header = vec![
        "id".to_string(),
        "kind".into(),
        "status".into(),
        "title".into(),
    ];
    let extra: Vec<&String> = show
        .iter()
        .filter(|c| !matches!(c.as_str(), "title" | "text" | "labels"))
        .collect();
    header.extend(extra.iter().map(|c| (*c).clone()));
    header.push("labels".into());
    builder.push_record(header);
    for n in nodes {
        let mut row = vec![
            ids.display(&n.id),
            n.kind.clone(),
            status_of(n).to_string(),
            title_of(n),
        ];
        for c in &extra {
            row.push(match n.props.get(c.as_str()) {
                Some(Value::String(s)) => s.clone(),
                Some(v) => v.to_string(),
                None => String::new(),
            });
        }
        row.push(n.labels.iter().cloned().collect::<Vec<_>>().join(","));
        builder.push_record(row);
    }
    let mut table = builder.build();
    table.with(tabled::settings::Style::sharp());
    table.to_string()
}

/// JSON + human output for a node list.
pub fn list_output(
    u: &UserInfo,
    nodes: &[&Node],
    show: &[String],
    ids: &NodeIds,
) -> (Value, String) {
    let mut m = u.head();
    m.insert(
        "nodes".into(),
        Value::Array(nodes.iter().map(|n| node_json(n)).collect()),
    );
    m.insert("count".into(), json!(nodes.len()));
    (Value::Object(m), render_table(nodes, show, ids))
}

/// Run `pim node`.
pub fn run(args: &NodeArgs, global: &GlobalArgs, cwd: &Path) -> Result<(Value, String)> {
    let mode = match &args.command {
        NodeCommand::List(_) | NodeCommand::Show(_) => OpenMode::ReadOnly,
        NodeCommand::Guard(g) if matches!(g.command, crate::closeguard::GuardCommand::Show(_)) => {
            OpenMode::ReadOnly
        }
        _ => OpenMode::Existing,
    };
    let mut cx = Context::open(global, cwd, mode)?;
    run_in(&args.command, &mut cx)
}

impl ListArgs {
    /// Every prop equality of the filter: `--prop`, `--prop-str` and the
    /// pre-parsed template entries.
    pub fn prop_filters(&self) -> Result<Vec<(String, Value)>> {
        let mut out = self.prop_eq.clone();
        for kv in &self.props {
            out.push(parse_kv(kv, true, "--prop")?);
        }
        for kv in &self.prop_strs {
            out.push(parse_kv(kv, false, "--prop-str")?);
        }
        Ok(out)
    }

    /// Re-check the clap constraints the derive path cannot see
    /// (`--open` conflicts with `--closed`).
    pub fn check(&self) -> Result<()> {
        if self.open && self.closed {
            return Err(Error::InvalidArgs(
                "the argument '--open' cannot be used with '--closed'".into(),
            ));
        }
        Ok(())
    }
}

/// Run one `pim node` subcommand against an open [`Context`].
pub fn run_in(command: &NodeCommand, cx: &mut Context) -> Result<(Value, String)> {
    cx.transact(|cx| run_in_command(command, cx))
}

fn run_in_command(command: &NodeCommand, cx: &mut Context) -> Result<(Value, String)> {
    if let NodeCommand::List(a) = command {
        a.check()?;
    }
    if let NodeCommand::Guard(g) = command {
        return crate::closeguard::run_in(&g.command, cx);
    }
    let ctx = cx.user()?;
    let u = &ctx.info;
    let raw = u.raw;
    let ns = u.resolved.ns.clone();
    with_store!(&mut *ctx.opened, s => -> Result<(Value, String)> {
        match command {
            NodeCommand::Create(a) => {
                let mut props = Props::new();
                for kv in &a.props {
                    let (k, v) = parse_kv(kv, true, "--prop")?;
                    props.insert(k, v);
                }
                for kv in &a.prop_strs {
                    let (k, v) = parse_kv(kv, false, "--prop-str")?;
                    props.insert(k, v);
                }
                let keys: Vec<&str> = props.keys().map(String::as_str).collect();
                reject_stamp_fields(&keys, raw)?;
                let by = by_of(u, a.by.as_deref());
                let id = create_node(s, u, &a.kind, props, &a.labels, |_| Ok(vec![]), by)?;
                done(s, u, &get(s, &id)?, "created")
            }
            NodeCommand::Show(ShowArgs { id }) => {
                let id = find_node(s, &ns, id)?;
                done(s, u, &get(s, &id)?, "")
            }
            NodeCommand::Update(a) => {
                let id = find_node(s, &ns, &a.id)?;
                let node = get(s, &id)?;
                let by = by_of(u, a.by.as_deref());
                let mut ops = Vec::new();
                let mut keys = Vec::new();
                for (kv, json) in a
                    .sets
                    .iter()
                    .map(|k| (k, true))
                    .chain(a.set_strs.iter().map(|k| (k, false)))
                {
                    let (field, value) = parse_kv(kv, json, "--set")?;
                    keys.push(field.clone());
                    ops.push(Op::Set { field, value });
                }
                let refs: Vec<&str> = keys.iter().map(String::as_str).collect();
                reject_stamp_fields(&refs, raw)?;
                if let Some(st) = &a.status {
                    ops.extend(status_ops(&node, st, None));
                }
                ops.extend(a.add_labels.iter().map(|l| Op::LabelAdd { label: l.clone() }));
                ops.extend(a.rm_labels.iter().map(|l| Op::LabelRemove { label: l.clone() }));
                if ops.is_empty() {
                    return Err(Error::InvalidArgs(
                        "nothing to update: pass --set, --status, --add-label or --rm-label".into(),
                    ));
                }
                let muts = ops.into_iter().map(|op| with_by(Mutation::on(id, op), &by)).collect();
                crate::process::guarded_apply(s, &ns,muts)?;
                done(s, u, &get(s, &id)?, "updated")
            }
            NodeCommand::Close(CloseArgs { id, reason, by }) => {
                let id = find_node(s, &ns, id)?;
                let node = get(s, &id)?;
                let by = by_of(u, by.as_deref());
                let muts = AppSpec::close_ops(&node, reason.clone())
                    .into_iter()
                    .map(|op| with_by(Mutation::on(id, op), &by))
                    .collect();
                crate::process::guarded_apply(s, &ns, muts)?;
                done(s, u, &get(s, &id)?, "closed")
            }
            NodeCommand::Reopen(ReopenArgs { id, by }) => {
                let id = find_node(s, &ns, id)?;
                let node = get(s, &id)?;
                let by = by_of(u, by.as_deref());
                let open = u
                    .resolved
                    .spec
                    .as_ref()
                    .filter(|_| !raw)
                    .and_then(|sp| sp.kind(&node.kind))
                    .map(|k| k.initial_status().to_string())
                    .unwrap_or_else(|| "open".into());
                let mut muts = Vec::new();
                if node.props.contains_key(STATUS_PROP) {
                    muts.push(with_by(
                        Mutation::on(id, Op::Set { field: STATUS_PROP.into(), value: json!(open) }),
                        &by,
                    ));
                }
                muts.push(with_by(Mutation::on(id, Op::Reopen), &by));
                crate::process::guarded_apply(s, &ns,muts)?;
                done(s, u, &get(s, &id)?, "reopened")
            }
            NodeCommand::Rm(RmArgs { id, yes, by }) => {
                let id = find_node(s, &ns, id)?;
                if !yes {
                    return Err(Error::InvalidArgs(format!(
                        "refusing to delete {} without --yes",
                        NodeIds::new(s)?.display(&id)
                    )));
                }
                let by = by_of(u, by.as_deref());
                crate::process::guarded_apply(s, &ns,vec![with_by(Mutation::on(id, Op::Tombstone), &by)])?;
                done(s, u, &get(s, &id)?, "deleted")
            }
            NodeCommand::Guard(_) => unreachable!("dispatched before the store is entered"),
            NodeCommand::List(a) => {
                let owned = select_read(s, &ns, a)?;
                let nodes: Vec<&Node> = owned.iter().collect();
                Ok(list_output(u, &nodes, &[], &NodeIds::new(s)?))
            }
        }
    })
}
