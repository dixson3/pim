//! One way to open the store (ADR 0006 discovery, architecture D1/D2).
//!
//! Every command resolves its store through [`open`] with the same three
//! global options (`--store`, `--namespace`, `--app`, plus `--replica` and
//! `--raw`). Resolution of the physical journal:
//!
//! 1. `--store <uri>` (`ladybug:DIR`, `ladybug-memory:` or `git:PATH`);
//! 2. the `store` key of the nearest `.pim/pim.toml` (local-only overrides);
//! 3. ADR 0006 discovery (as amended by plan `ladybugdb-option-b`): a Git
//!    repository enclosing `cwd` → the LadybugDB store shared by all of its
//!    worktrees, `ladybug:<git-common-dir>/pim/store`; otherwise
//!    `ladybug:<cwd>/.pim/store`.
//!
//! SQLite is retired: an explicit, configured or implicit (`.pim/pim.db`)
//! SQLite store is refused unchanged with guidance, never redirected to a
//! new empty store. Explicitly configured Git stays Git; an implicit Git
//! journal that already holds history (`refs/pim/*`) and no LadybugDB store
//! yet is refused with guidance instead of being silently abandoned.
//!
//! Discovery always starts from an explicit `cwd` and never changes the
//! process working directory (plan-002 R1), so tests can point it at
//! tempfile directories.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use clap::Args;
use pim_core::ids::SHORT_HEX_LEN;
use pim_core::{
    AppSpec, CommandStore, CommitReport, Error, GraphRead, Journal, MemoryJournal, Namespace,
    NodeId, ReplicaId, Result, SavepointId, Store, Transactional,
};
use pim_git::GitJournal;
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
    /// Store URI: `ladybug:DIR` (persistent LadybugDB store served by its
    /// per-store owner), `ladybug-memory:` (process-local) or `git:PATH`
    /// (default: `.pim/pim.toml`, else the LadybugDB store shared by the
    /// worktrees of the enclosing git repository, else `.pim/store`).
    /// `sqlite:PATH` is recognised only to refuse it (SQLite is retired).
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
    /// The deliberately located owner executable that `ladybug:PATH` may
    /// auto-start when no live owner serves the store. Not a flag: the
    /// front end injects it (the CLI: its own executable, `pim owner
    /// serve`); `None` never starts an owner (a missing owner is then
    /// `owner_unavailable`). Never a PATH lookup.
    #[arg(skip)]
    pub owner: Option<pim_owner::client::OwnerCommand>,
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
///
/// Reads are fallible: a storage error is returned as-is, never reported as
/// `not_found`.
pub fn find_node<R: GraphRead + ?Sized>(store: &R, ns: &Namespace, raw: &str) -> Result<NodeId> {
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
            .node(&id)?
            .filter(|n| &n.ns == ns)
            .map(|_| id)
            .ok_or_else(|| Error::NotFound(format!("node {raw} in namespace {ns}")));
    }
    let hits: Vec<NodeId> = store
        .nodes_in(ns)?
        .into_iter()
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
    pub fn new<R: GraphRead + ?Sized>(store: &R) -> Result<Self> {
        Self::with_planned(store, &Namespace::default(), std::iter::empty())
    }

    /// Include predicted IDs in a formula preview as well as existing nodes.
    pub fn with_planned<R: GraphRead + ?Sized>(
        store: &R,
        ns: &Namespace,
        planned: impl IntoIterator<Item = NodeId>,
    ) -> Result<Self> {
        let mut groups: BTreeMap<Namespace, Vec<NodeId>> = BTreeMap::new();
        for node in store.all_nodes()?.into_iter().filter(|n| !n.tombstoned) {
            groups.entry(node.ns.clone()).or_default().push(node.id);
        }
        groups.entry(ns.clone()).or_default().extend(planned);
        Ok(Self::from_groups(groups))
    }

    /// Prefixes from live ids already grouped by namespace (e.g. the
    /// `live_ids` of a readiness view read in the same snapshot). Ids in
    /// different namespaces never make each other's prefixes longer.
    pub fn from_groups(groups: BTreeMap<Namespace, Vec<NodeId>>) -> Self {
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
    /// A SQLite journal file (retired backend). Parsed only so that it can
    /// be refused unchanged with guidance; [`open_uri`] never opens it. The
    /// regression harness also uses it to label its historical reference
    /// journal ([`crate::Context::with_reference`]).
    Sqlite(PathBuf),
    /// Git repository: bare (central) or a path inside a working tree.
    Git(PathBuf),
    /// A persistent LadybugDB store directory, served by its private
    /// per-store owner process (`ladybug:PATH`).
    Ladybug(PathBuf),
    /// A process-local in-memory LadybugDB store (`ladybug-memory:`): owned
    /// by this process, never durable, never an owner.
    LadybugMemory,
    /// A private in-memory store (EDN document instances, plan P2). It has
    /// no location: [`StoreUri::parse`] never yields it and [`open_uri`]
    /// refuses it; it is only constructed around an existing
    /// `Store<MemoryJournal>` ([`crate::Context::in_memory`]).
    Memory,
}

impl StoreUri {
    /// Parse `ladybug:PATH` / `ladybug-memory:` / `git:PATH` (and the
    /// retired `sqlite:PATH`, refused on open); relative paths resolve
    /// against `base`.
    pub fn parse(raw: &str, base: &Path) -> Result<StoreUri> {
        if raw == "ladybug-memory:" {
            return Ok(StoreUri::LadybugMemory);
        }
        let (scheme, path) = raw.split_once(':').ok_or_else(|| {
            Error::InvalidArgs(format!(
                "store URI {raw:?} must be ladybug:PATH, ladybug-memory: or git:PATH"
            ))
        })?;
        if path.is_empty() {
            return Err(Error::InvalidArgs(format!("store URI {raw:?} has no path")));
        }
        let path = absolutize(Path::new(path), base);
        match scheme {
            "sqlite" => Ok(StoreUri::Sqlite(path)),
            "git" => Ok(StoreUri::Git(path)),
            "ladybug" => Ok(StoreUri::Ladybug(path)),
            "ladybug-memory" => Err(Error::InvalidArgs(format!(
                "store URI {raw:?}: a memory store takes no path (use `ladybug-memory:`)"
            ))),
            other => Err(Error::InvalidArgs(format!(
                "unknown store scheme {other:?} (expected ladybug, ladybug-memory or git)"
            ))),
        }
    }

    /// Backend name: `ladybug`, `ladybug-memory`, `sqlite`, `git` or
    /// `memory`.
    pub fn backend(&self) -> &'static str {
        match self {
            StoreUri::Sqlite(_) => "sqlite",
            StoreUri::Git(_) => "git",
            StoreUri::Ladybug(_) => "ladybug",
            StoreUri::LadybugMemory => "ladybug-memory",
            StoreUri::Memory => "memory",
        }
    }

    /// The path part (empty for [`StoreUri::Memory`], which has none).
    pub fn path(&self) -> &Path {
        match self {
            StoreUri::Sqlite(p) | StoreUri::Git(p) | StoreUri::Ladybug(p) => p,
            StoreUri::Memory | StoreUri::LadybugMemory => Path::new(""),
        }
    }
}

impl std::fmt::Display for StoreUri {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreUri::Memory => f.write_str("memory:"),
            StoreUri::LadybugMemory => f.write_str("ladybug-memory:"),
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
    /// The LadybugDB store shared by every worktree of the Git repository
    /// enclosing the cwd (`<git-common-dir>/pim/store`).
    DiscoveredLadybug,
    /// `<cwd>/.pim/store` outside Git.
    DefaultLadybug,
    /// A private in-memory store handed in by the caller (no discovery).
    Memory,
    /// A reference journal handed in by the caller (regression oracles; no
    /// discovery, see [`crate::Context::with_reference`]).
    Reference,
}

/// Resolve the store URI (without opening it): `--store`, else the local
/// config's `store`, else implicit LadybugDB discovery (see the module
/// docs). Every SQLite locator is refused unchanged with guidance.
pub fn resolve_uri(
    global: &GlobalArgs,
    cwd: &Path,
    local: Option<&FoundConfig>,
) -> Result<(StoreUri, StoreSource)> {
    if let Some(raw) = &global.store {
        let uri = StoreUri::parse(raw, cwd)?;
        if matches!(uri, StoreUri::Sqlite(_)) {
            return Err(retired_sqlite(&uri, "--store"));
        }
        return Ok((uri, StoreSource::Flag));
    }
    if let Some(found) = local
        && let Some(raw) = &found.config.store
    {
        let uri = StoreUri::parse(raw, &found.root)?;
        if matches!(uri, StoreUri::Sqlite(_)) {
            return Err(retired_sqlite(
                &uri,
                &format!("{}/{PIM_DIR}/{LOCAL_CONFIG}", found.root.display()),
            ));
        }
        return Ok((uri, StoreSource::LocalConfig));
    }
    discover_ladybug(cwd)
}

/// The refusal for a retired SQLite store: `unsupported`, naming the
/// locator and where it came from. Nothing is opened, created or changed.
pub fn retired_sqlite(uri: &StoreUri, from: &str) -> Error {
    Error::Unsupported(format!(
        "{uri} ({from}) is a SQLite store; SQLite stores are no longer opened. The store is \
         unchanged. Export its history with a pim release that still reads SQLite and import \
         it into a LadybugDB store, or point `--store` / `.pim/pim.toml` at a LadybugDB \
         (`ladybug:PATH`) or Git (`git:PATH`) store; pim never converts, truncates or \
         replaces it."
    ))
}

/// Implicit LadybugDB resolution (see the module docs).
fn discover_ladybug(cwd: &Path) -> Result<(StoreUri, StoreSource)> {
    let sqlite = cwd.join(PIM_DIR).join("pim.db");
    if std::fs::symlink_metadata(&sqlite).is_ok() {
        return Err(retired_sqlite(
            &StoreUri::Sqlite(sqlite),
            "the implicit project store",
        ));
    }
    let located = pim_owner::locate::resolve(&pim_owner::Locator::Project {
        cwd: cwd.to_path_buf(),
        isolated: false,
    });
    match located {
        Ok(r) => {
            // An implicit Git journal that already holds history is not
            // silently abandoned for a new empty LadybugDB store.
            if std::fs::symlink_metadata(&r.store).is_err()
                && let Ok(j) = GitJournal::project_local(cwd)
                && !j.namespaces()?.is_empty()
            {
                let root = j
                    .repo()
                    .workdir()
                    .map_or_else(|| cwd.to_path_buf(), Path::to_path_buf);
                return Err(Error::Unsupported(format!(
                    "the Git repository at {} holds a project-local pim journal (refs/pim/*) and \
                     no LadybugDB store exists yet; pass `--store git:{}` to keep using it, or \
                     `--store ladybug:PATH` to start a separate LadybugDB store (nothing was \
                     changed)",
                    root.display(),
                    root.display()
                )));
            }
            Ok((StoreUri::Ladybug(r.store), StoreSource::DiscoveredLadybug))
        }
        Err(pim_owner::OwnerError::Locator(_)) => Ok((
            StoreUri::Ladybug(cwd.join(PIM_DIR).join("store")),
            StoreSource::DefaultLadybug,
        )),
        Err(e) => Err(e.into()),
    }
}

/// The working tree of the non-bare git repository enclosing `cwd`, if any.
pub fn discover_git_workdir(cwd: &Path) -> Option<PathBuf> {
    let journal = GitJournal::project_local(cwd).ok()?;
    journal.repo().workdir().map(Path::to_path_buf)
}

/// A journal of a type the front end does not name, handed in by a caller
/// (e.g. the regression harness's historical SQLite reader).
pub type ReferenceJournal = Box<dyn Journal + Send>;

/// An open store on either backend (CLI-only; the core stays generic).
///
/// One handle exists per invocation, so the variant size gap is irrelevant.
#[allow(clippy::large_enum_variant)]
pub enum Opened {
    /// A caller-supplied reference journal (regression/oracle use only,
    /// [`crate::Context::with_reference`]); never produced by [`open`].
    Reference(Store<ReferenceJournal>),
    /// Git-backed.
    Git(Store<GitJournal>),
    /// In-memory (a private `Store<MemoryJournal>`, e.g. an instantiated EDN
    /// document, plan P2). Runs the same app dispatch as the durable backends.
    Memory(Store<MemoryJournal>),
    /// A session on a LadybugDB store owned by this process (memory-only,
    /// or persistent under the exclusive lifetime lock).
    Ladybug(crate::ladybug::LadybugLocal),
    /// A session served by a persistent LadybugDB store's owner.
    Owner(crate::ladybug::OwnerSession),
}

/// Run `$body` with `$s` bound to the `&mut Store<_>` inside an [`Opened`].
#[macro_export]
macro_rules! with_store {
    ($opened:expr, $s:ident => -> $ret:ty $body:block) => {
        match $opened {
            $crate::store::Opened::Reference($s) => (|| -> $ret { $body })(),
            $crate::store::Opened::Git($s) => (|| -> $ret { $body })(),
            $crate::store::Opened::Memory($s) => (|| -> $ret { $body })(),
            $crate::store::Opened::Ladybug($s) => (|| -> $ret { $body })(),
            $crate::store::Opened::Owner($s) => (|| -> $ret { $body })(),
        }
    };
    ($opened:expr, $s:ident => $body:expr) => {
        match $opened {
            $crate::store::Opened::Reference($s) => $body,
            $crate::store::Opened::Git($s) => $body,
            $crate::store::Opened::Memory($s) => $body,
            $crate::store::Opened::Ladybug($s) => $body,
            $crate::store::Opened::Owner($s) => $body,
        }
    };
}
pub use with_store;

/// [`with_store!`] restricted to the journal-backed reference stores
/// (caller-supplied reference journal, Git, private memory projection): `$s` is a `Store<_>` with its
/// reference projection and journal. For reference-oracle and test code
/// only; a LadybugDB handle has neither and panics here.
#[macro_export]
macro_rules! with_journal_store {
    ($opened:expr, $s:ident => -> $ret:ty $body:block) => {
        match $opened {
            $crate::store::Opened::Reference($s) => (|| -> $ret { $body })(),
            $crate::store::Opened::Git($s) => (|| -> $ret { $body })(),
            $crate::store::Opened::Memory($s) => (|| -> $ret { $body })(),
            _ => panic!("reference access needs a journal-backed store (reference, git or memory)"),
        }
    };
    ($opened:expr, $s:ident => $body:expr) => {
        match $opened {
            $crate::store::Opened::Reference($s) => $body,
            $crate::store::Opened::Git($s) => $body,
            $crate::store::Opened::Memory($s) => $body,
            _ => panic!("reference access needs a journal-backed store (reference, git or memory)"),
        }
    };
}
pub use with_journal_store;

impl Opened {
    /// Attach (or replace) the AppSpec enforced by future applies.
    pub fn with_spec(mut self, spec: AppSpec) -> Opened {
        self.set_spec(Some(spec));
        self
    }

    /// Attach, replace or (with `None`) detach the AppSpec in place, so a
    /// long-lived handle re-attaches the right spec at every verb entry.
    pub fn set_spec(&mut self, spec: Option<AppSpec>) {
        with_store!(self, s => CommandStore::set_appspec(s, spec))
    }

    /// True while a complete-command transaction is open on the handle.
    pub fn in_transaction(&self) -> bool {
        with_store!(self, s => s.in_transaction())
    }

    /// Begin a complete-command transaction ([`Transactional::begin`]).
    pub fn begin(&mut self) -> Result<()> {
        with_store!(self, s => s.begin())
    }

    /// Commit the open transaction ([`Transactional::commit`]).
    pub fn commit(&mut self) -> Result<CommitReport> {
        with_store!(self, s => s.commit())
    }

    /// Roll back the open transaction ([`Transactional::rollback`]).
    pub fn rollback(&mut self) -> Result<()> {
        with_store!(self, s => s.rollback())
    }

    /// Savepoint inside the open transaction ([`Transactional::savepoint`]).
    pub fn savepoint(&mut self) -> Result<SavepointId> {
        with_store!(self, s => s.savepoint())
    }

    /// Roll back to `sp` ([`Transactional::rollback_to`]).
    pub fn rollback_to(&mut self, sp: SavepointId) -> Result<()> {
        with_store!(self, s => s.rollback_to(sp))
    }

    /// Release `sp` ([`Transactional::release`]).
    pub fn release(&mut self, sp: SavepointId) -> Result<()> {
        with_store!(self, s => s.release(sp))
    }

    /// Backend name.
    pub fn backend(&self) -> &'static str {
        match self {
            Opened::Reference(_) => "reference",
            Opened::Git(_) => "git",
            Opened::Memory(_) => "memory",
            Opened::Ladybug(_) => "ladybug",
            Opened::Owner(_) => "ladybug",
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
    let opened = open_uri_with(
        &uri,
        &replica,
        mode,
        &OpenOptions {
            owner: global.owner.clone(),
            actor: global.actor.clone(),
        },
    )?;
    Ok(StoreHandle {
        uri,
        source,
        replica,
        local,
        opened,
    })
}

/// Front-end inputs for opening an owner-served store.
#[derive(Debug, Clone, Default)]
pub struct OpenOptions {
    /// Owner executable to auto-start (`None`: never start one).
    pub owner: Option<pim_owner::client::OwnerCommand>,
    /// Default actor of the owner session.
    pub actor: Option<String>,
}

/// Open the journal at `uri` and fold it ([`open_uri_with`] without an
/// owner executable: `ladybug:PATH` then needs a live owner).
pub fn open_uri(uri: &StoreUri, replica: &str, mode: OpenMode) -> Result<Opened> {
    open_uri_with(uri, replica, mode, &OpenOptions::default())
}

/// Create a new persistent store at the absent `path` (crash-safe
/// no-clobber publication) in the default format: a journal-authority
/// store (private Git command journal = authority, derived Ladybug graph).
/// Existing legacy native-authoritative stores are still opened unchanged;
/// they are never converted. Losing a concurrent creation race is not an
/// error: the winner's store is there.
pub fn create_ladybug(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match pim_ladybug::LadybugStore::create_journal(path, &pim_ladybug::EngineConfig::default()) {
        Ok(store) => {
            drop(store);
            Ok(())
        }
        Err(e) if std::fs::symlink_metadata(path).is_ok() && is_exists(&e) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

fn is_exists(e: &pim_ladybug::Error) -> bool {
    match e {
        pim_ladybug::Error::PathExists { .. } => true,
        pim_ladybug::Error::Io { source, .. } => source.kind() == std::io::ErrorKind::AlreadyExists,
        _ => false,
    }
}

/// Open the store at `uri` with front-end options (see [`open_uri`]).
///
/// `ladybug:PATH` connects one owner session (this invocation's writer
/// replica and actor) to the store's private owner, auto-starting
/// `opts.owner` when no live owner exists. `Existing` never creates
/// anything; `Create` publishes a new store at an absent path first.
pub fn open_uri_with(
    uri: &StoreUri,
    replica: &str,
    mode: OpenMode,
    opts: &OpenOptions,
) -> Result<Opened> {
    let replica_id = ReplicaId::new(replica);
    match uri {
        StoreUri::Ladybug(path) => {
            if std::fs::symlink_metadata(path).is_err() {
                if mode == OpenMode::Existing {
                    return Err(Error::NotFound(format!("store {uri}")));
                }
                create_ladybug(path)?;
            }
            let mut o = pim_owner::ClientOptions::new(replica);
            o.owner = opts.owner.clone();
            o.actor = opts.actor.clone();
            o.client = "pim-app".into();
            let client = pim_owner::Client::connect(path, o)?;
            Ok(Opened::Owner(crate::ladybug::OwnerSession::new(
                client.into_session(),
            )))
        }
        StoreUri::LadybugMemory => Ok(Opened::Ladybug(crate::ladybug::LadybugLocal::memory(
            replica_id,
        )?)),
        other => open_journal(other, replica_id, mode),
    }
}

fn open_journal(uri: &StoreUri, replica: ReplicaId, mode: OpenMode) -> Result<Opened> {
    match uri {
        StoreUri::Sqlite(_) => Err(retired_sqlite(uri, "store locator")),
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
        StoreUri::Ladybug(_) | StoreUri::LadybugMemory => {
            unreachable!("handled by open_uri_with")
        }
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
    fn discovery_uri_parses_schemes_relative_and_absolute() {
        let base = Path::new("/base");
        assert_eq!(
            StoreUri::parse("ladybug:x/store", base).unwrap(),
            StoreUri::Ladybug(PathBuf::from("/base/x/store"))
        );
        assert_eq!(
            StoreUri::parse("git:/srv/pim.git", base).unwrap(),
            StoreUri::Git(PathBuf::from("/srv/pim.git"))
        );
        // Recognised only so that it can be refused with guidance.
        assert_eq!(
            StoreUri::parse("sqlite:x/pim.db", base).unwrap(),
            StoreUri::Sqlite(PathBuf::from("/base/x/pim.db"))
        );
        for bad in ["nocolon", "sqlite:", "ladybug:", "s3:bucket"] {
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
            "store = \"git:from-config.git\"\n",
        )
        .unwrap();
        let mut g = args();
        g.store = Some("ladybug:flag".into());
        let local = find_local_config(dir.path()).unwrap();
        let (uri, src) = resolve_uri(&g, dir.path(), local.as_ref()).unwrap();
        assert_eq!(src, StoreSource::Flag);
        assert_eq!(uri, StoreUri::Ladybug(dir.path().join("flag")));
    }

    #[test]
    fn discovery_local_config_resolves_relative_to_project_root() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(PIM_DIR)).unwrap();
        std::fs::write(
            dir.path().join(PIM_DIR).join(LOCAL_CONFIG),
            "store = \"git:.pim/other.git\"\nreplica = \"r9\"\n",
        )
        .unwrap();
        let sub = dir.path().join("a/b");
        std::fs::create_dir_all(&sub).unwrap();
        let local = find_local_config(&sub).unwrap();
        let (uri, src) = resolve_uri(&args(), &sub, local.as_ref()).unwrap();
        assert_eq!(src, StoreSource::LocalConfig);
        assert_eq!(uri, StoreUri::Git(dir.path().join(".pim/other.git")));
        let h = open(&args(), &sub, OpenMode::Create).unwrap();
        assert_eq!(h.replica, "r9");
        assert_eq!(h.opened.backend(), "git");
    }

    #[test]
    fn discovery_outside_git_selects_project_local_ladybug() {
        let dir = tempfile::tempdir().unwrap();
        let (uri, src) = resolve_uri(&args(), dir.path(), None).unwrap();
        assert_eq!(src, StoreSource::DefaultLadybug);
        assert_eq!(uri, StoreUri::Ladybug(dir.path().join(".pim/store")));
    }

    #[test]
    fn discovery_missing_store_is_not_found_unless_create() {
        let dir = tempfile::tempdir().unwrap();
        let err = match open(&args(), dir.path(), OpenMode::Existing) {
            Err(e) => e,
            Ok(_) => panic!("expected not_found"),
        };
        assert_eq!(err.code(), "not_found");
        assert!(
            !dir.path().join(PIM_DIR).exists(),
            "Existing creates nothing"
        );
        let mut g = args();
        g.store = Some("git:central.git".into());
        let h = open(&g, dir.path(), OpenMode::Create).unwrap();
        assert_eq!(h.opened.backend(), "git");
        assert!(dir.path().join("central.git").exists());
    }

    #[test]
    fn discovery_with_explicit_git_writes_and_reopens() {
        let dir = tempfile::tempdir().unwrap();
        let mut g = args();
        g.store = Some("git:g.git".into());
        let ns = Namespace::new("t");
        let mut h = open(&g, dir.path(), OpenMode::Create).unwrap();
        with_store!(&mut h.opened, s => {
            s.apply(&ns, vec![Mutation::create("thing", Props::new())]).unwrap();
        });
        let h = open(&g, dir.path(), OpenMode::Existing).unwrap();
        let n = with_store!(&h.opened, s => s.nodes_in(&ns).unwrap().len());
        assert_eq!(n, 1);
    }

    fn lady(cwd: &Path, g: &GlobalArgs) -> Result<(StoreUri, StoreSource)> {
        let local = find_local_config(cwd)?;
        resolve_uri(g, cwd, local.as_ref())
    }

    #[test]
    fn ladybug_discovery_outside_git_and_sqlite_refusals() {
        let dir = tempfile::tempdir().unwrap();
        let (uri, src) = lady(dir.path(), &args()).unwrap();
        assert_eq!(src, StoreSource::DefaultLadybug);
        assert_eq!(uri, StoreUri::Ladybug(dir.path().join(".pim/store")));
        // An explicit SQLite locator is refused (never redirected), on
        // resolution and on a direct open.
        let mut g = args();
        g.store = Some("sqlite:x.db".into());
        let e = lady(dir.path(), &g).unwrap_err();
        assert_eq!(e.code(), "unsupported");
        assert!(e.to_string().contains("unchanged"), "{e}");
        let e = match open_uri(
            &StoreUri::Sqlite(dir.path().join("x.db")),
            "r",
            OpenMode::Create,
        ) {
            Err(e) => e,
            Ok(_) => panic!("a SQLite locator must not open"),
        };
        assert_eq!(e.code(), "unsupported");
        assert!(!dir.path().join("x.db").exists(), "nothing created");
        // Explicit Git stays Git; explicit LadybugDB wins.
        g.store = Some("git:central.git".into());
        assert_eq!(lady(dir.path(), &g).unwrap().0.backend(), "git");
        g.store = Some("ladybug:s".into());
        assert_eq!(
            lady(dir.path(), &g).unwrap().0,
            StoreUri::Ladybug(dir.path().join("s"))
        );
        // A configured SQLite store is refused unchanged.
        std::fs::create_dir_all(dir.path().join(PIM_DIR)).unwrap();
        let cfg = dir.path().join(PIM_DIR).join(LOCAL_CONFIG);
        std::fs::write(&cfg, "store = \"sqlite:.pim/pim.db\"\n").unwrap();
        let e = lady(dir.path(), &args()).unwrap_err();
        assert_eq!(e.code(), "unsupported");
        assert_eq!(
            std::fs::read_to_string(&cfg).unwrap(),
            "store = \"sqlite:.pim/pim.db\"\n"
        );
        // An implicit SQLite store is refused, its bytes unchanged.
        std::fs::remove_file(&cfg).unwrap();
        let db = dir.path().join(PIM_DIR).join("pim.db");
        let bytes = b"SQLite format 3\0legacy pim journal bytes".to_vec();
        std::fs::write(&db, &bytes).unwrap();
        for mode in [OpenMode::Existing, OpenMode::Create] {
            let e = match open(&args(), dir.path(), mode) {
                Err(e) => e,
                Ok(_) => panic!("implicit SQLite must be refused"),
            };
            assert_eq!(e.code(), "unsupported");
        }
        assert_eq!(std::fs::read(&db).unwrap(), bytes);
        assert!(!dir.path().join(PIM_DIR).join("store").exists());
    }

    #[test]
    fn ladybug_discovery_uses_the_git_common_dir_for_linked_worktrees() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let main = root.join("main");
        std::fs::create_dir_all(&main).unwrap();
        let git = |args: &[&str], cwd: &Path| {
            let ok = std::process::Command::new("git")
                .args(args)
                .current_dir(cwd)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
            assert!(ok, "git {args:?}");
        };
        git(&["init", "-q"], &main);
        git(
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.invalid",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "root",
            ],
            &main,
        );
        git(&["worktree", "add", "-q", "../wt", "-b", "side"], &main);
        let wt = root.join("wt");
        let sub = main.join("deep");
        std::fs::create_dir_all(&sub).unwrap();
        let (a, sa) = lady(&sub, &args()).unwrap();
        let (b, sb) = lady(&wt, &args()).unwrap();
        assert_eq!(sa, StoreSource::DiscoveredLadybug);
        assert_eq!(sb, StoreSource::DiscoveredLadybug);
        assert_eq!(a, b, "linked worktrees share one store");
        assert_eq!(a, StoreUri::Ladybug(main.join(".git/pim/store")));
        // An implicit Git journal holding history is not abandoned.
        let mut j = GitJournal::project_local(&main).unwrap();
        let mut st = Store::open(MemoryJournal::new(), ReplicaId::new("r")).unwrap();
        st.apply(
            &Namespace::new("n"),
            vec![Mutation::create("thing", Props::new())],
        )
        .unwrap();
        j.append(
            &Namespace::new("n"),
            &st.journal().replay(&Namespace::new("n")).unwrap(),
        )
        .unwrap();
        let e = lady(&wt, &args()).unwrap_err();
        assert_eq!(e.code(), "unsupported");
        assert!(e.to_string().contains("--store git:"), "{e}");
    }

    #[test]
    fn discovery_local_config_rejects_unknown_keys() {
        let err = LocalConfig::from_toml("bogus = 1\n").unwrap_err();
        assert_eq!(err.code(), "invalid_args");
    }
}
