//! One way to open the store (ADR 0006 discovery, architecture D1/D2).
//!
//! Every command resolves its store through [`open`] with the same three
//! global options (`--store`, `--namespace`, `--app`, plus `--replica` and
//! `--raw`). Resolution of the physical journal:
//!
//! 1. `--store <uri>` (`sqlite:PATH` or `git:PATH`);
//! 2. the `store` key of the nearest `.pim/pim.toml` (local-only overrides);
//! 3. ADR 0006 discovery: a non-bare git repository enclosing `cwd` →
//!    `git:<worktree>` (project-local WAL under `refs/pim/*`); otherwise
//!    `sqlite:<cwd>/.pim/pim.db`.
//!
//! Discovery always starts from an explicit `cwd` and never changes the
//! process working directory (plan-002 R1), so tests can point it at
//! tempfile directories.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use clap::Args;
use pim_core::ids::SHORT_HEX_LEN;
use pim_core::{
    AppSpec, Error, Journal, MemoryJournal, Namespace, NodeId, ReplicaId, Result, Store,
};
use pim_git::GitJournal;
use pim_sqlite::SqliteJournal;
use serde::Deserialize;

/// Directory holding local pim state, relative to a project root.
pub const PIM_DIR: &str = ".pim";
/// Local-only overrides file inside [`PIM_DIR`].
pub const LOCAL_CONFIG: &str = "pim.toml";
/// Default replica id.
pub const DEFAULT_REPLICA: &str = "local";

/// Global options shared by every command.
#[derive(Debug, Clone, Default, Args)]
pub struct GlobalArgs {
    /// Store URI: `sqlite:PATH` or `git:PATH` (default: `.pim/pim.toml`,
    /// else the git repository enclosing the cwd, else `.pim/pim.db`).
    #[arg(long, global = true, value_name = "URI")]
    pub store: Option<String>,
    /// Namespace (sub-store / app instance) to operate on.
    #[arg(long, global = true, value_name = "NS")]
    pub namespace: Option<String>,
    /// App the namespace must be bound to (checked against the binding).
    #[arg(long, global = true, value_name = "NAME")]
    pub app: Option<String>,
    /// Replica id stamped on new iotas (default: `.pim/pim.toml`, else `local`).
    #[arg(long, global = true, value_name = "ID")]
    pub replica: Option<String>,
    /// Bypass AppSpec validation; the actor is recorded as `raw:<actor>`.
    #[arg(long, global = true)]
    pub raw: bool,
    /// Default actor when a verb gets no `--by`. Not a flag: the front end
    /// injects it (the CLI from `$PIM_ACTOR`/`$USER`/`$USERNAME`, a binding
    /// from its `actor` option); `pim-app` never reads the environment.
    #[arg(skip)]
    pub actor: Option<String>,
}

/// Where a store is and how to resolve the namespace/app in it: the global
/// options as plain data (what a binding passes to [`crate::open`]).
pub type StoreLocator = GlobalArgs;

/// The acting actor: `by`, else the injected `default`, else `cli`.
pub fn actor(by: Option<&str>, default: Option<&str>) -> String {
    by.filter(|s| !s.is_empty())
        .or(default.filter(|s| !s.is_empty()))
        .unwrap_or("cli")
        .to_string()
}

/// The actor to record: [`actor`], prefixed `raw:` when validation is
/// bypassed with `--raw` (so raw writes are identifiable in the journal).
pub fn actor_for(by: Option<&str>, default: Option<&str>, raw: bool) -> String {
    let a = actor(by, default);
    if raw && !a.starts_with("raw:") {
        format!("raw:{a}")
    } else {
        a
    }
}

/// Resolve a full node ID or a unique 12+ hex prefix among live nodes of `ns`.
/// Full IDs also resolve tombstones for inspection and write-conflict diagnostics.
pub fn find_node<J: Journal>(store: &Store<J>, ns: &Namespace, raw: &str) -> Result<NodeId> {
    let want = raw.trim().to_ascii_lowercase();
    if !(SHORT_HEX_LEN..=NodeId::ZERO.as_bytes().len() * 2).contains(&want.len())
        || !want.chars().all(|c| c.is_ascii_hexdigit())
    {
        return Err(Error::InvalidArgs(format!(
            "invalid node id {raw:?}: expected {SHORT_HEX_LEN} to 64 hex characters"
        )));
    }
    // Full IDs remain usable for deleted-node inspection and diagnostics.
    // Tombstones must not make a live node's displayed prefix ambiguous.
    if want.len() == NodeId::ZERO.as_bytes().len() * 2 {
        let id = NodeId::parse(&want)?;
        return store
            .get(&id)
            .filter(|n| &n.ns == ns)
            .map(|_| id)
            .ok_or_else(|| Error::NotFound(format!("node {raw} in namespace {ns}")));
    }
    let hits: Vec<NodeId> = store
        .nodes(ns)
        .filter(|n| !n.tombstoned && n.id.to_hex().starts_with(&want))
        .map(|n| n.id)
        .collect();
    match hits.as_slice() {
        [one] => Ok(*one),
        [] => Err(Error::NotFound(format!("node {raw} in namespace {ns}"))),
        _ => Err(Error::InvalidArgs(format!(
            "node id prefix {raw:?} is ambiguous ({} matches)",
            hits.len()
        ))),
    }
}

/// Namespace-aware human node IDs for one output. Build after mutations and
/// reuse across all rows, including filtered lists and cross-namespace edges.
/// JSON and the core's fixed-length `short()` representation are unaffected.
#[derive(Default)]
pub struct NodeIds {
    prefixes: BTreeMap<NodeId, String>,
}

impl NodeIds {
    /// Index all live nodes, comparing only nodes in the same namespace.
    pub fn new(store: &Store<impl Journal>) -> Self {
        Self::with_planned(store, &Namespace::default(), std::iter::empty())
    }

    /// Include predicted IDs in a formula preview as well as existing nodes.
    pub fn with_planned(
        store: &Store<impl Journal>,
        ns: &Namespace,
        planned: impl IntoIterator<Item = NodeId>,
    ) -> Self {
        let mut groups: BTreeMap<Namespace, Vec<NodeId>> = BTreeMap::new();
        for node in store.projection().nodes().filter(|n| !n.tombstoned) {
            groups.entry(node.ns.clone()).or_default().push(node.id);
        }
        groups.entry(ns.clone()).or_default().extend(planned);
        let mut prefixes = BTreeMap::new();
        for mut ids in groups.into_values() {
            ids.sort_unstable();
            ids.dedup();
            let hex: Vec<String> = ids.iter().map(NodeId::to_hex).collect();
            for (i, id) in ids.iter().enumerate() {
                // The maximum shared prefix is with a sorted neighbor; no
                // pairwise scan is necessary (O(N log N) for the whole index).
                let common = |other: &str| {
                    hex[i]
                        .bytes()
                        .zip(other.bytes())
                        .take_while(|(a, b)| a == b)
                        .count()
                };
                let mut len = SHORT_HEX_LEN;
                if i > 0 {
                    len = len.max(common(&hex[i - 1]) + 1);
                }
                if i + 1 < hex.len() {
                    len = len.max(common(&hex[i + 1]) + 1);
                }
                prefixes.insert(*id, hex[i][..len].to_owned());
            }
        }
        Self { prefixes }
    }

    /// A shortest unique prefix, or full hex for missing/deleted nodes.
    pub fn display(&self, id: &NodeId) -> String {
        self.prefixes
            .get(id)
            .cloned()
            .unwrap_or_else(|| id.to_hex())
    }
}

/// A parsed store location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreUri {
    /// SQLite journal file.
    Sqlite(PathBuf),
    /// Git repository: bare (central) or a path inside a working tree.
    Git(PathBuf),
    /// A private in-memory store (EDN document instances, plan P2). It has
    /// no location: [`StoreUri::parse`] never yields it and [`open_uri`]
    /// refuses it; it is only constructed around an existing
    /// `Store<MemoryJournal>` ([`crate::Context::in_memory`]).
    Memory,
}

impl StoreUri {
    /// Parse `sqlite:PATH` / `git:PATH`; relative paths resolve against `base`.
    pub fn parse(raw: &str, base: &Path) -> Result<StoreUri> {
        let (scheme, path) = raw.split_once(':').ok_or_else(|| {
            Error::InvalidArgs(format!("store URI {raw:?} must be sqlite:PATH or git:PATH"))
        })?;
        if path.is_empty() {
            return Err(Error::InvalidArgs(format!("store URI {raw:?} has no path")));
        }
        let path = absolutize(Path::new(path), base);
        match scheme {
            "sqlite" => Ok(StoreUri::Sqlite(path)),
            "git" => Ok(StoreUri::Git(path)),
            other => Err(Error::InvalidArgs(format!(
                "unknown store scheme {other:?} (expected sqlite or git)"
            ))),
        }
    }

    /// Backend name: `sqlite`, `git` or `memory`.
    pub fn backend(&self) -> &'static str {
        match self {
            StoreUri::Sqlite(_) => "sqlite",
            StoreUri::Git(_) => "git",
            StoreUri::Memory => "memory",
        }
    }

    /// The path part (empty for [`StoreUri::Memory`], which has none).
    pub fn path(&self) -> &Path {
        match self {
            StoreUri::Sqlite(p) | StoreUri::Git(p) => p,
            StoreUri::Memory => Path::new(""),
        }
    }
}

impl std::fmt::Display for StoreUri {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreUri::Memory => f.write_str("memory:"),
            _ => write!(f, "{}:{}", self.backend(), self.path().display()),
        }
    }
}

fn absolutize(path: &Path, base: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

/// `.pim/pim.toml`: local-only overrides, never the source of truth.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct LocalConfig {
    /// Store URI; relative paths resolve against the project root (the
    /// directory containing `.pim/`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<String>,
    /// Replica id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replica: Option<String>,
    /// Overrides the store's `_config/settings.default_namespace`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_namespace: Option<String>,
}

impl LocalConfig {
    /// Parse the TOML text of a `pim.toml`.
    pub fn from_toml(text: &str) -> Result<LocalConfig> {
        toml::from_str(text)
            .map_err(|e| Error::InvalidArgs(format!("{PIM_DIR}/{LOCAL_CONFIG}: {e}")))
    }
}

/// A `.pim/pim.toml` found on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundConfig {
    /// Directory containing `.pim/`.
    pub root: PathBuf,
    /// Parsed contents.
    pub config: LocalConfig,
}

/// Find the nearest `.pim/pim.toml` in `cwd` or an ancestor.
pub fn find_local_config(cwd: &Path) -> Result<Option<FoundConfig>> {
    for dir in cwd.ancestors() {
        let file = dir.join(PIM_DIR).join(LOCAL_CONFIG);
        if file.is_file() {
            let text = std::fs::read_to_string(&file)?;
            return Ok(Some(FoundConfig {
                root: dir.to_path_buf(),
                config: LocalConfig::from_toml(&text)?,
            }));
        }
    }
    Ok(None)
}

/// Where the store was resolved from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StoreSource {
    /// `--store`.
    Flag,
    /// `.pim/pim.toml`.
    LocalConfig,
    /// The git repository enclosing the cwd.
    DiscoveredGit,
    /// `<cwd>/.pim/pim.db`.
    DefaultSqlite,
    /// A private in-memory store handed in by the caller (no discovery).
    Memory,
}

/// Resolve the store URI (without opening it).
pub fn resolve_uri(
    global: &GlobalArgs,
    cwd: &Path,
    local: Option<&FoundConfig>,
) -> Result<(StoreUri, StoreSource)> {
    if let Some(raw) = &global.store {
        return Ok((StoreUri::parse(raw, cwd)?, StoreSource::Flag));
    }
    if let Some(found) = local
        && let Some(raw) = &found.config.store
    {
        return Ok((StoreUri::parse(raw, &found.root)?, StoreSource::LocalConfig));
    }
    if let Some(workdir) = discover_git_workdir(cwd) {
        return Ok((StoreUri::Git(workdir), StoreSource::DiscoveredGit));
    }
    Ok((
        StoreUri::Sqlite(cwd.join(PIM_DIR).join("pim.db")),
        StoreSource::DefaultSqlite,
    ))
}

/// The working tree of the non-bare git repository enclosing `cwd`, if any.
pub fn discover_git_workdir(cwd: &Path) -> Option<PathBuf> {
    let journal = GitJournal::project_local(cwd).ok()?;
    journal.repo().workdir().map(Path::to_path_buf)
}

/// An open store on either backend (CLI-only; the core stays generic).
///
/// One handle exists per invocation, so the variant size gap is irrelevant.
#[allow(clippy::large_enum_variant)]
pub enum Opened {
    /// SQLite-backed.
    Sqlite(Store<SqliteJournal>),
    /// Git-backed.
    Git(Store<GitJournal>),
    /// In-memory (a private `Store<MemoryJournal>`, e.g. an instantiated EDN
    /// document, plan P2). Runs the same app dispatch as the durable backends.
    Memory(Store<MemoryJournal>),
}

/// Run `$body` with `$s` bound to the `&mut Store<_>` inside an [`Opened`].
#[macro_export]
macro_rules! with_store {
    ($opened:expr, $s:ident => -> $ret:ty $body:block) => {
        match $opened {
            $crate::store::Opened::Sqlite($s) => (|| -> $ret { $body })(),
            $crate::store::Opened::Git($s) => (|| -> $ret { $body })(),
            $crate::store::Opened::Memory($s) => (|| -> $ret { $body })(),
        }
    };
    ($opened:expr, $s:ident => $body:expr) => {
        match $opened {
            $crate::store::Opened::Sqlite($s) => $body,
            $crate::store::Opened::Git($s) => $body,
            $crate::store::Opened::Memory($s) => $body,
        }
    };
}
pub use with_store;

impl Opened {
    /// Attach (or replace) the AppSpec enforced by future applies.
    pub fn with_spec(mut self, spec: AppSpec) -> Opened {
        self.set_spec(Some(spec));
        self
    }

    /// Attach, replace or (with `None`) detach the AppSpec in place, so a
    /// long-lived handle re-attaches the right spec at every verb entry.
    pub fn set_spec(&mut self, spec: Option<AppSpec>) {
        match self {
            Opened::Sqlite(s) => s.set_appspec(spec),
            Opened::Git(s) => s.set_appspec(spec),
            Opened::Memory(s) => s.set_appspec(spec),
        }
    }

    /// Backend name.
    pub fn backend(&self) -> &'static str {
        match self {
            Opened::Sqlite(_) => "sqlite",
            Opened::Git(_) => "git",
            Opened::Memory(_) => "memory",
        }
    }
}

/// Resolved store location plus its handle.
pub struct StoreHandle {
    /// Where the journal lives.
    pub uri: StoreUri,
    /// How it was resolved.
    pub source: StoreSource,
    /// Replica id in use.
    pub replica: String,
    /// Local overrides, if a `pim.toml` was found.
    pub local: Option<FoundConfig>,
    /// The open store (no AppSpec attached yet).
    pub opened: Opened,
}

/// Whether [`open`] may create a missing store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenMode {
    /// A missing store is `not_found`.
    Existing,
    /// Create the store if it does not exist (`pim init`).
    Create,
}

/// Resolve and open the store for this invocation.
pub fn open(global: &GlobalArgs, cwd: &Path, mode: OpenMode) -> Result<StoreHandle> {
    let local = find_local_config(cwd)?;
    let (uri, source) = resolve_uri(global, cwd, local.as_ref())?;
    let replica = global
        .replica
        .clone()
        .or_else(|| local.as_ref().and_then(|f| f.config.replica.clone()))
        .unwrap_or_else(|| DEFAULT_REPLICA.to_string());
    let opened = open_uri(&uri, &replica, mode)?;
    Ok(StoreHandle {
        uri,
        source,
        replica,
        local,
        opened,
    })
}

/// Open the journal at `uri` and fold it.
pub fn open_uri(uri: &StoreUri, replica: &str, mode: OpenMode) -> Result<Opened> {
    let replica = ReplicaId::new(replica);
    match uri {
        StoreUri::Sqlite(path) => {
            // No exists()-then-create race: Existing never creates anything
            // (not even a parent directory), and Create acquires a new file
            // exclusively or admits an existing one without initialising,
            // stamping or repairing it (plan-013, #17/#18).
            let journal = match mode {
                OpenMode::Existing => SqliteJournal::open_existing(path).map_err(|e| match e {
                    Error::NotFound(_) => Error::NotFound(format!("store {uri}")),
                    e => e,
                })?,
                OpenMode::Create => {
                    if let Some(parent) = path.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    SqliteJournal::open(path)?
                }
            };
            Ok(Opened::Sqlite(fold(journal, replica)?))
        }
        StoreUri::Git(path) => {
            if !path.exists() {
                if mode == OpenMode::Existing {
                    return Err(Error::NotFound(format!("store {uri}")));
                }
                return Ok(Opened::Git(fold(GitJournal::init_bare(path)?, replica)?));
            }
            let journal = GitJournal::open(path).or_else(|_| GitJournal::project_local(path))?;
            Ok(Opened::Git(fold(journal, replica)?))
        }
        StoreUri::Memory => Err(Error::Unsupported(
            "a memory store has no location to open; instantiate a document instead".into(),
        )),
    }
}

fn fold<J: Journal>(journal: J, replica: ReplicaId) -> Result<Store<J>> {
    Store::open(journal, replica)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pim_core::{Mutation, Props};

    fn args() -> GlobalArgs {
        GlobalArgs::default()
    }

    #[test]
    fn discovery_uri_parses_both_schemes_relative_and_absolute() {
        let base = Path::new("/base");
        assert_eq!(
            StoreUri::parse("sqlite:x/pim.db", base).unwrap(),
            StoreUri::Sqlite(PathBuf::from("/base/x/pim.db"))
        );
        assert_eq!(
            StoreUri::parse("git:/srv/pim.git", base).unwrap(),
            StoreUri::Git(PathBuf::from("/srv/pim.git"))
        );
        for bad in ["nocolon", "sqlite:", "s3:bucket"] {
            let err = StoreUri::parse(bad, base).unwrap_err();
            assert_eq!(err.code(), "invalid_args", "{bad}");
        }
    }

    #[test]
    fn discovery_flag_wins_over_local_config_and_git() {
        let dir = tempfile::tempdir().unwrap();
        GitJournal::init(dir.path()).unwrap();
        std::fs::create_dir_all(dir.path().join(PIM_DIR)).unwrap();
        std::fs::write(
            dir.path().join(PIM_DIR).join(LOCAL_CONFIG),
            "store = \"sqlite:from-config.db\"\n",
        )
        .unwrap();
        let mut g = args();
        g.store = Some("sqlite:flag.db".into());
        let local = find_local_config(dir.path()).unwrap();
        let (uri, src) = resolve_uri(&g, dir.path(), local.as_ref()).unwrap();
        assert_eq!(src, StoreSource::Flag);
        assert_eq!(uri, StoreUri::Sqlite(dir.path().join("flag.db")));
    }

    #[test]
    fn discovery_local_config_resolves_relative_to_project_root() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(PIM_DIR)).unwrap();
        std::fs::write(
            dir.path().join(PIM_DIR).join(LOCAL_CONFIG),
            "store = \"sqlite:.pim/other.db\"\nreplica = \"r9\"\n",
        )
        .unwrap();
        let sub = dir.path().join("a/b");
        std::fs::create_dir_all(&sub).unwrap();
        let local = find_local_config(&sub).unwrap();
        let (uri, src) = resolve_uri(&args(), &sub, local.as_ref()).unwrap();
        assert_eq!(src, StoreSource::LocalConfig);
        assert_eq!(uri, StoreUri::Sqlite(dir.path().join(".pim/other.db")));
        let h = open(&args(), &sub, OpenMode::Create).unwrap();
        assert_eq!(h.replica, "r9");
    }

    #[test]
    fn discovery_git_repo_enclosing_cwd() {
        let dir = tempfile::tempdir().unwrap();
        GitJournal::init(dir.path()).unwrap();
        let sub = dir.path().join("src");
        std::fs::create_dir_all(&sub).unwrap();
        let (uri, src) = resolve_uri(&args(), &sub, None).unwrap();
        assert_eq!(src, StoreSource::DiscoveredGit);
        let StoreUri::Git(p) = uri else {
            panic!("expected git uri")
        };
        assert_eq!(
            p.canonicalize().unwrap(),
            dir.path().canonicalize().unwrap()
        );
    }

    #[test]
    fn discovery_falls_back_to_sqlite_outside_git() {
        let dir = tempfile::tempdir().unwrap();
        let (uri, src) = resolve_uri(&args(), dir.path(), None).unwrap();
        assert_eq!(src, StoreSource::DefaultSqlite);
        assert_eq!(uri, StoreUri::Sqlite(dir.path().join(".pim/pim.db")));
    }

    #[test]
    fn discovery_missing_store_is_not_found_unless_create() {
        let dir = tempfile::tempdir().unwrap();
        let err = match open(&args(), dir.path(), OpenMode::Existing) {
            Err(e) => e,
            Ok(_) => panic!("expected not_found"),
        };
        assert_eq!(err.code(), "not_found");
        let h = open(&args(), dir.path(), OpenMode::Create).unwrap();
        assert_eq!(h.opened.backend(), "sqlite");
        assert!(dir.path().join(".pim/pim.db").exists());
        let mut g = args();
        g.store = Some("git:central.git".into());
        let h = open(&g, dir.path(), OpenMode::Create).unwrap();
        assert_eq!(h.opened.backend(), "git");
        assert!(dir.path().join("central.git").exists());
    }

    #[test]
    fn discovery_with_store_writes_and_reopens_on_both_backends() {
        let dir = tempfile::tempdir().unwrap();
        for raw in ["sqlite:s.db", "git:g.git"] {
            let mut g = args();
            g.store = Some(raw.into());
            let ns = Namespace::new("t");
            let mut h = open(&g, dir.path(), OpenMode::Create).unwrap();
            with_store!(&mut h.opened, s => {
                s.apply(&ns, vec![Mutation::create("thing", Props::new())]).unwrap();
            });
            let h = open(&g, dir.path(), OpenMode::Existing).unwrap();
            let n = with_store!(&h.opened, s => s.nodes(&ns).count());
            assert_eq!(n, 1, "{raw}");
        }
    }

    #[test]
    fn discovery_local_config_rejects_unknown_keys() {
        let err = LocalConfig::from_toml("bogus = 1\n").unwrap_err();
        assert_eq!(err.code(), "invalid_args");
    }
}
