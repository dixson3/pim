//! `pim ref add|list|rm`: external references on a node, on either storage
//! backend.
//!
//! The store is a SQLite journal (`--db`, default `.pim/pim.db`) or a git
//! repository (`--git <path>`: a bare central repository or any path inside
//! a project's working tree). Every invocation is a cold rebuild of the
//! projection from the journal, so what `list` prints is what survives a
//! rebuild.

use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use pim_core::{
    ActorId, Error, ExternalRef, Journal, Mutation, Namespace, NodeId, Op, RefId, RefKind,
    ReplicaId, Result, Store,
};
use pim_git::GitJournal;
use pim_sqlite::SqliteJournal;
use serde::Serialize;
use serde_json::Value;

/// `pim ref` arguments.
#[derive(Debug, Args)]
pub struct RefArgs {
    #[command(subcommand)]
    command: RefCommand,
}

#[derive(Debug, Subcommand)]
enum RefCommand {
    /// Attach an external reference to a node.
    Add(AddArgs),
    /// List a node's external references.
    List(NodeArgs),
    /// Detach an external reference from a node.
    Rm(RmArgs),
}

#[derive(Debug, Args)]
struct StoreArgs {
    /// SQLite journal path (used unless --git is given).
    #[arg(long, default_value = ".pim/pim.db")]
    db: PathBuf,
    /// Git-backed journal: a bare repository, or a path inside a project's
    /// working tree.
    #[arg(long, conflicts_with = "db")]
    git: Option<PathBuf>,
    /// Namespace.
    #[arg(long, default_value = "local")]
    ns: String,
}

#[derive(Debug, Args)]
struct NodeArgs {
    /// Node id (full hex or a unique prefix).
    node: String,
    #[command(flatten)]
    store: StoreArgs,
}

#[derive(Debug, Args)]
struct AddArgs {
    /// Node id (full hex or a unique prefix).
    node: String,
    /// What the reference points at: url, path, node, commit, blob, or any
    /// other name (stored as a custom kind; `custom:<name>` also works).
    #[arg(long)]
    kind: String,
    /// The pointer itself (URL, path, hash, ...).
    #[arg(long)]
    target: String,
    /// Role of the reference relative to the node (e.g. `source`).
    #[arg(long)]
    role: Option<String>,
    /// Acting actor.
    #[arg(long)]
    by: Option<String>,
    #[command(flatten)]
    store: StoreArgs,
}

#[derive(Debug, Args)]
struct RmArgs {
    /// Node id (full hex or a unique prefix).
    node: String,
    /// Reference id (full hex or a unique prefix among the node's refs).
    reference: String,
    /// Acting actor.
    #[arg(long)]
    by: Option<String>,
    #[command(flatten)]
    store: StoreArgs,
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
pub fn run(args: &RefArgs, global: &crate::store::GlobalArgs) -> Result<(Value, String)> {
    let store_args = match &args.command {
        RefCommand::Add(a) => &a.store,
        RefCommand::List(a) => &a.store,
        RefCommand::Rm(a) => &a.store,
    };
    let data = match &store_args.git {
        Some(path) => {
            let mut store = Store::open(
                open_git(path)?,
                ReplicaId::new(
                    global
                        .replica
                        .as_deref()
                        .unwrap_or(crate::store::DEFAULT_REPLICA),
                ),
            )?;
            execute(&mut store, "git", &args.command)?
        }
        None => {
            let mut store = Store::open(
                open_sqlite(&store_args.db)?,
                ReplicaId::new(
                    global
                        .replica
                        .as_deref()
                        .unwrap_or(crate::store::DEFAULT_REPLICA),
                ),
            )?;
            execute(&mut store, "sqlite", &args.command)?
        }
    };
    let human = render(&data);
    let value = serde_json::to_value(&data).map_err(|e| Error::Internal(e.to_string()))?;
    Ok((value, human))
}

fn open_sqlite(db: &Path) -> Result<SqliteJournal> {
    if !db.exists() {
        return Err(Error::NotFound(format!("store {}", db.display())));
    }
    SqliteJournal::open(db)
}

fn open_git(path: &Path) -> Result<GitJournal> {
    if !path.exists() {
        return Err(Error::NotFound(format!("store {}", path.display())));
    }
    GitJournal::open(path).or_else(|_| GitJournal::project_local(path))
}

fn execute<J: Journal>(
    store: &mut Store<J>,
    backend: &'static str,
    command: &RefCommand,
) -> Result<RefData> {
    let (node_raw, store_args) = match command {
        RefCommand::Add(a) => (&a.node, &a.store),
        RefCommand::List(a) => (&a.node, &a.store),
        RefCommand::Rm(a) => (&a.node, &a.store),
    };
    let ns = Namespace::new(store_args.ns.as_str());
    let node = find_node(store, &ns, node_raw)?;
    let (mut added, mut removed) = (None, None);

    match command {
        RefCommand::List(_) => {}
        RefCommand::Add(a) => {
            let before = refs_of(store, &node)?;
            let mut m = Mutation::ref_add(node, parse_kind(&a.kind)?, &a.target, a.role.clone());
            m.by = a.by.clone().map(ActorId::new);
            store.apply(&ns, vec![m])?;
            added = refs_of(store, &node)?
                .into_iter()
                .find(|r| !before.iter().any(|b| b.id == r.id));
        }
        RefCommand::Rm(a) => {
            let id = find_ref(&refs_of(store, &node)?, &a.reference)?;
            let mut m = Mutation::on(node, Op::RefRemove { id });
            m.by = a.by.clone().map(ActorId::new);
            store.apply(&ns, vec![m])?;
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

fn refs_of<J: Journal>(store: &Store<J>, node: &NodeId) -> Result<Vec<ExternalRef>> {
    store
        .get(node)
        .map(|n| n.refs.clone())
        .ok_or_else(|| Error::NotFound(format!("node {}", node.short())))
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

/// Resolve a full id or a unique hex prefix among the nodes of `ns`.
fn find_node<J: Journal>(store: &Store<J>, ns: &Namespace, raw: &str) -> Result<NodeId> {
    let want = hex_prefix(raw, "node")?;
    let hits: Vec<NodeId> = store
        .nodes(ns)
        .filter(|n| n.id.to_hex().starts_with(&want))
        .map(|n| n.id)
        .collect();
    unique(&hits, raw, "node")
}

fn find_ref(refs: &[ExternalRef], raw: &str) -> Result<RefId> {
    let want = hex_prefix(raw, "ref")?;
    let hits: Vec<RefId> = refs
        .iter()
        .filter(|r| r.id.to_hex().starts_with(&want))
        .map(|r| r.id)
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

fn render(data: &RefData) -> String {
    let mut out = String::new();
    if let Some(r) = &data.added {
        out.push_str(&format!(
            "added ref {} to {}\n",
            r.id.short(),
            data.node.short()
        ));
    }
    if let Some(id) = &data.removed {
        out.push_str(&format!(
            "removed ref {} from {}\n",
            id.short(),
            data.node.short()
        ));
    }
    out.push_str(&format!(
        "{} ref(s) on {} [{}]",
        data.refs.len(),
        data.node.short(),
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
