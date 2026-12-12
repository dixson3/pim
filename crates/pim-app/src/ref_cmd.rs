//! `pim ref add|list|rm`: external references on a node, on either storage
//! backend.
//!
//! The store and namespace come from the global options (`--store`,
//! `--namespace`; see `store.rs`). Every invocation is a cold rebuild of the
//! projection from the journal, so what `list` prints is what survives a
//! rebuild.

use std::path::Path;

use clap::{Args, Subcommand};
use pim_core::{
    ActorId, CommandStore, Error, ExternalRef, Mutation, Namespace, NodeId, Op, RefId, RefKind,
    Result,
};

use crate::context::Context;
use crate::store::{GlobalArgs, NodeIds, OpenMode, actor_for, find_node, with_store};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `pim ref` arguments.
#[derive(Debug, Args)]
pub struct RefArgs {
    #[command(subcommand)]
    pub command: RefCommand,
}

/// `pim ref` subcommands.
#[derive(Debug, Subcommand)]
pub enum RefCommand {
    /// Attach an external reference to a node.
    Add(AddArgs),
    /// List a node's external references.
    List(NodeArgs),
    /// Detach an external reference from a node.
    Rm(RmArgs),
}

/// `pim ref list` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeArgs {
    /// Node id (full hex or a unique prefix).
    pub node: String,
}

/// `pim ref add` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddArgs {
    /// Node id (full hex or a unique prefix).
    pub node: String,
    /// What the reference points at: url, path, node, commit, blob, or any
    /// other name (stored as a custom kind; `custom:<name>` also works).
    #[arg(long)]
    pub kind: String,
    /// The pointer itself (URL, path, hash, ...).
    #[arg(long)]
    pub target: String,
    /// Role of the reference relative to the node (e.g. `source`).
    #[arg(long)]
    #[serde(default)]
    pub role: Option<String>,
    /// Acting actor.
    #[arg(long)]
    #[serde(default)]
    pub by: Option<String>,
}

/// `pim ref rm` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RmArgs {
    /// Node id (full hex or a unique prefix).
    pub node: String,
    /// Reference id (full hex or a unique prefix among the node's refs).
    pub reference: String,
    /// Acting actor.
    #[arg(long)]
    #[serde(default)]
    pub by: Option<String>,
}

#[derive(Debug, Serialize)]
struct RefData {
    backend: &'static str,
    ns: String,
    node: NodeId,
    #[serde(skip_serializing_if = "Option::is_none")]
    added: Option<ExternalRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    removed: Option<RefId>,
    refs: Vec<ExternalRef>,
}

/// Run a `pim ref` subcommand: returns the JSON `data` payload and its
/// human rendering.
pub fn run(args: &RefArgs, global: &GlobalArgs, cwd: &Path) -> Result<(Value, String)> {
    let mode = if matches!(args.command, RefCommand::List(_)) {
        OpenMode::ReadOnly
    } else {
        OpenMode::Existing
    };
    let mut cx = Context::open(global, cwd, mode)?;
    run_in(&args.command, &mut cx)
}

/// Run one `pim ref` subcommand against an open [`Context`].
pub fn run_in(command: &RefCommand, cx: &mut Context) -> Result<(Value, String)> {
    cx.transact(|cx| run_in_command(command, cx))
}

fn run_in_command(command: &RefCommand, cx: &mut Context) -> Result<(Value, String)> {
    let ctx = cx.user()?;
    let backend = ctx.opened.backend();
    let (ns, raw, actor) = (
        &ctx.info.resolved.ns,
        ctx.info.raw,
        ctx.info.actor.as_deref(),
    );
    let data = with_store!(&mut *ctx.opened, s => {
        execute(s, backend, ns, (raw, actor), command)
    })?;
    let human = with_store!(&*ctx.opened, s => render(&data, &NodeIds::new(s)?));
    let value = serde_json::to_value(&data).map_err(|e| Error::Internal(e.to_string()))?;
    Ok((value, human))
}

fn execute<S: CommandStore>(
    store: &mut S,
    backend: &'static str,
    ns: &Namespace,
    (raw, actor): (bool, Option<&str>),
    command: &RefCommand,
) -> Result<RefData> {
    let node_raw = match command {
        RefCommand::Add(a) => &a.node,
        RefCommand::List(a) => &a.node,
        RefCommand::Rm(a) => &a.node,
    };
    let ns = ns.clone();
    let node = find_node(store, &ns, node_raw)?;
    let (mut added, mut removed) = (None, None);

    match command {
        RefCommand::List(_) => {}
        RefCommand::Add(a) => {
            let before = refs_of(store, &node)?;
            let mut m = Mutation::ref_add(node, parse_kind(&a.kind)?, &a.target, a.role.clone());
            m.by = Some(ActorId::new(actor_for(a.by.as_deref(), actor, raw)));
            crate::process::guarded_apply(store, &ns, vec![m])?;
            added = refs_of(store, &node)?
                .into_iter()
                .find(|r| !before.iter().any(|b| b.id == r.id));
        }
        RefCommand::Rm(a) => {
            let id = find_ref(&refs_of(store, &node)?, &a.reference)?.id;
            let mut m = Mutation::on(node, Op::RefRemove { id });
            m.by = Some(ActorId::new(actor_for(a.by.as_deref(), actor, raw)));
            crate::process::guarded_apply(store, &ns, vec![m])?;
            removed = Some(id);
        }
    }

    Ok(RefData {
        backend,
        ns: ns.to_string(),
        node,
        added,
        removed,
        refs: refs_of(store, &node)?,
    })
}

/// Resolve a reference on its owning node using the same prefix rules as ref removal.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefShowArgs {
    node: String,
    reference: String,
}

pub fn show_in(args: &RefShowArgs, cx: &mut Context) -> Result<(Value, String)> {
    let ctx = cx.user()?;
    with_store!(&*ctx.opened, s => {
        let node = find_node(s, &ctx.info.resolved.ns, &args.node)?;
        let refs = refs_of(s, &node)?;
        let reference = find_ref(&refs, &args.reference)?;
        let value = serde_json::to_value(reference).map_err(|e| Error::Internal(e.to_string()))?;
        Ok((value, reference.target.clone()))
    })
}

fn refs_of<S: CommandStore>(store: &S, node: &NodeId) -> Result<Vec<ExternalRef>> {
    store
        .node(node)?
        .map(|n| n.refs)
        .ok_or_else(|| Error::NotFound(format!("node {node}")))
}

fn parse_kind(raw: &str) -> Result<RefKind> {
    let kind = match raw.trim() {
        "" => return Err(Error::InvalidArgs("ref kind must not be empty".into())),
        "url" => RefKind::Url,
        "path" => RefKind::Path,
        "node" => RefKind::Node,
        "commit" => RefKind::Commit,
        "blob" => RefKind::Blob,
        other => {
            let name = other.strip_prefix("custom:").unwrap_or(other);
            if name.is_empty() {
                return Err(Error::InvalidArgs("custom ref kind needs a name".into()));
            }
            RefKind::Custom(name.to_string())
        }
    };
    Ok(kind)
}

fn hex_prefix(raw: &str, what: &str) -> Result<String> {
    let want = raw.trim().to_ascii_lowercase();
    if want.is_empty() || !want.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(Error::InvalidArgs(format!("invalid {what} id {raw:?}")));
    }
    Ok(want)
}

fn unique<T: Copy>(hits: &[T], raw: &str, what: &str) -> Result<T> {
    match hits {
        [one] => Ok(*one),
        [] => Err(Error::NotFound(format!("{what} {raw}"))),
        _ => Err(Error::InvalidArgs(format!(
            "{what} id prefix {raw:?} is ambiguous ({} matches)",
            hits.len()
        ))),
    }
}

fn find_ref<'a>(refs: &'a [ExternalRef], raw: &str) -> Result<&'a ExternalRef> {
    let want = hex_prefix(raw, "ref")?;
    let hits: Vec<_> = refs
        .iter()
        .filter(|r| r.id.to_hex().starts_with(&want))
        .collect();
    unique(&hits, raw, "ref")
}

fn kind_name(kind: &RefKind) -> String {
    match kind {
        RefKind::Url => "url".into(),
        RefKind::Path => "path".into(),
        RefKind::Node => "node".into(),
        RefKind::Commit => "commit".into(),
        RefKind::Blob => "blob".into(),
        RefKind::Custom(name) => format!("custom:{name}"),
    }
}

fn render(data: &RefData, ids: &NodeIds) -> String {
    let node = ids.display(&data.node);
    let mut out = String::new();
    if let Some(r) = &data.added {
        out.push_str(&format!("added ref {} to {}\n", r.id.short(), node));
    }
    if let Some(id) = &data.removed {
        out.push_str(&format!("removed ref {} from {}\n", id.short(), node));
    }
    out.push_str(&format!(
        "{} ref(s) on {} [{}]",
        data.refs.len(),
        node,
        data.backend
    ));
    for r in &data.refs {
        out.push_str(&format!(
            "\n  {} {} {}{}",
            r.id.short(),
            kind_name(&r.kind),
            r.target,
            r.role
                .as_deref()
                .map(|role| format!(" ({role})"))
                .unwrap_or_default()
        ));
    }
    out
}
