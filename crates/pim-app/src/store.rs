//! One way to open the store (ADR 0006 discovery, architecture D1/D2).
//!
//! Every command resolves its store through [`open`] with the same three
//! global options (`--store`, `--namespace`, `--app`, plus `--replica` and
//! `--raw`). Resolution of the physical journal:
//!
//! 1. `--store <uri>` (`ladybug:DIR`, `ladybug-memory:`, `edn:PATH` or
//!    `offline:PATH`);
//! 2. the `store` key of the nearest `.pim/pim.json` (local-only overrides);
//! 3. In `<git-common-dir>/pim` (shared by worktrees) or `<cwd>/.pim`
//!    outside Git, select the existing LadybugDB `store` entry first,
//!    otherwise the EDN file `store.edn`.
//!
//! Discovery refuses to start a new store alongside an existing `.pim/pim.db`.
//! The `git:` journal backend is retired: a `git:` URI (flag or local
//! config) is refused before any I/O, with no fallback to another store.
//! An enclosing Git repository that still holds data of that backend
//! (`refs/pim/*`) and neither current store yet is detected read-only and
//! refused with guidance instead of being silently abandoned; its refs are
//! never read as PIM data, rewritten or removed.
//!
//! Discovery always starts from an explicit `cwd` and never changes the
//! process working directory (plan-002 R1), so tests can point it at
//! tempfile directories.
//!
//! A build without the `ladybug` feature has no LadybugDB engine, no owner
//! client and no Git library. It parses every URI above but refuses to open
//! `ladybug:` and `ladybug-memory:` stores with `unsupported`. Its discovery
//! cannot find the Git common directory, so inside a Git repository it
//! refuses instead of choosing a different default store than the full
//! build ([`enclosing_git`]); outside Git it selects `<cwd>/.pim/store.edn`
//! and refuses when a LadybugDB `store` entry exists there. It does not
//! look for data of the retired `git:` backend.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use clap::Args;
use pim_core::ids::SHORT_HEX_LEN;
use pim_core::{
    AppSpec, CommandStore, CommitReport, Error, GraphRead, Journal, MemoryJournal, Namespace,
    NodeId, ReplicaId, Result, SavepointId, Store, Transactional,
};
use serde::Deserialize;

/// Directory holding local pim state, relative to a project root.
pub const PIM_DIR: &str = ".pim";
/// Local-only overrides file inside [`PIM_DIR`].
pub const LOCAL_CONFIG: &str = "pim.json";
/// Default replica id.
pub const DEFAULT_REPLICA: &str = "local";

/// Global options shared by every command.
#[derive(Debug, Clone, Default, Args)]
pub struct GlobalArgs {
    /// Store URI: `ladybug:DIR` (persistent LadybugDB store served by its
    /// per-store owner), `ladybug-memory:` (process-local), `edn:PATH` (a
    /// store kept in the EDN file PATH, no owner) or `offline:PATH`
    /// (read-only inspection). Defaults to the configured store or `store.edn` in
    /// the Git common directory’s `pim` folder or the local `.pim` folder. An
    /// existing LadybugDB `store` entry in that folder takes precedence.
    #[arg(long, global = true, value_name = "URI")]
    pub store: Option<String>,
    /// Namespace (sub-store / app instance) to operate on.
    #[arg(long, global = true, value_name = "NS")]
    pub namespace: Option<String>,
    /// App the namespace must be bound to (checked against the binding).
    #[arg(long, global = true, value_name = "NAME")]
    pub app: Option<String>,
    /// Replica id stamped on new iotas (default: `.pim/pim.json`, else `local`).
    #[arg(long, global = true, value_name = "ID")]
    pub replica: Option<String>,
    /// Bypass AppSpec validation; the actor is recorded as `raw:<actor>`.
    #[arg(long, global = true)]
    pub raw: bool,
    /// `edn:` stores only: journal this command, and every later one, to
    /// the sidecar log `NAME-log.edn` beside the store file (created if
    /// absent); on `pim init` of a new store, record `:log :sidecar` in it.
    #[arg(long = "sidecar-log", global = true)]
    pub sidecar_log: bool,
    /// `edn:` stores only: after the command succeeds, compress the store
    /// to its current state (as `pim compress`). A failed compression is a
    /// warning; the command's result stands.
    #[arg(long = "compress-on-close", global = true)]
    pub compress_on_close: bool,
    /// The longest this command waits for locks, in milliseconds, in
    /// total: the `edn:` store lock (default `$PIM_EDN_LOCK_TIMEOUT_MS`,
    /// else 10000; 0 = one attempt), and on a `pim doc` subcommand that
    /// takes this flag, the instance-file lock. Accepted with no effect
    /// elsewhere.
    // The same id and type as the flag of the `pim doc` write subcommands,
    // so clap shares one value between them: the global is not propagated
    // into a subcommand that defines the id, and a value given at either
    // level fills both. See `crate::edn::lock_wait` for the precedence and
    // `crate::edn::LockBudget` for the budget.
    #[arg(long = "lock-timeout-ms", global = true, value_name = "MS")]
    pub lock_timeout_ms: Option<u64>,
    /// Default actor when a verb gets no `--by`. Not a flag: the front end
    /// injects it (the CLI from `$PIM_ACTOR`/`$USER`/`$USERNAME`, a binding
    /// from its `actor` option). `pim-app` reads the environment in one
    /// place only: the lock wait of an `edn:` store
    /// ([`crate::edn::LOCK_TIMEOUT_ENV`]), read where that store is opened,
    /// so the CLI and the bindings honour the variable alike.
    #[arg(skip)]
    pub actor: Option<String>,
    /// The deliberately located owner executable that `ladybug:PATH` may
    /// auto-start when no live owner serves the store. Not a flag: the
    /// front end injects it (the CLI: its own executable, `pim owner
    /// serve`); `None` never starts an owner (a missing owner is then
    /// `owner_unavailable`). Never a PATH lookup.
    #[cfg(feature = "ladybug")]
    #[arg(skip)]
    pub owner: Option<pim_owner::client::OwnerCommand>,
    /// Whether `gate.resolve` may execute a gate's command conditions on
    /// this handle. Not a flag: the opener chooses it. The default refuses
    /// (nothing is spawned); the CLI sets [`GateCommandPolicy::Shell`].
    #[arg(skip)]
    pub gate_commands: GateCommandPolicy,
}

/// Who executes a gate's command conditions for `gate.resolve`, chosen by
/// the opener of a handle ([`GlobalArgs::gate_commands`]).
///
/// * [`GateCommandPolicy::Refuse`] (the default): no command is spawned.
///   `gate.resolve` with `run` fails with
///   [`Error::GateCommandRefused`] when a command condition would run;
///   without `run`, where today's call would run pending commands, it
///   re-checks the gate instead and lists the commands it did not run in
///   `data.commands_not_run`.
/// * [`GateCommandPolicy::Shell`]: commands run with `sh -c` (`cmd /C` on
///   Windows), as the CLI always has.
/// * [`GateCommandPolicy::Runner`]: commands go to a runner the embedder
///   supplies, through [`pim_core::gate::CommandRunner::run_in`] with the
///   builtin's `cwd` argument; its outcome resolves the condition exactly
///   as the shell runner's would.
#[derive(Clone, Default)]
pub enum GateCommandPolicy {
    /// Never spawn a gate command.
    #[default]
    Refuse,
    /// Run gate commands with the shell.
    Shell,
    /// Run gate commands through this runner.
    Runner(std::sync::Arc<dyn pim_core::gate::CommandRunner + Send + Sync>),
}

impl GateCommandPolicy {
    /// True unless the policy is [`GateCommandPolicy::Refuse`].
    pub fn allows(&self) -> bool {
        !matches!(self, GateCommandPolicy::Refuse)
    }
}

impl std::fmt::Debug for GateCommandPolicy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            GateCommandPolicy::Refuse => "Refuse",
            GateCommandPolicy::Shell => "Shell",
            GateCommandPolicy::Runner(_) => "Runner(..)",
        })
    }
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

    /// Include predicted (not yet written) IDs as well as existing nodes.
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
    /// Read-only offline inspection of a graph export, live EDN store and
    /// its sidecar, or stopped Ladybug store directory. Replay happens in a
    /// private memory store and writes are refused (`read_only`).
    Offline(PathBuf),
    /// A store kept in an EDN file (`edn:PATH`, ADR 0021): the file holds
    /// the journal and is folded into the in-memory reference store. No
    /// owner; the handle holds the file's lock while it is open.
    Edn(PathBuf),
}

impl StoreUri {
    /// Parse `ladybug:PATH`, `ladybug-memory:`, `edn:PATH` or `offline:PATH`
    /// relative to `base`. An `edn:` path must name a store file
    /// (`NAME.edn`, not `*-log.edn`). The retired `git:` scheme is refused ([`retired_git_scheme`]).
    pub fn parse(raw: &str, base: &Path) -> Result<StoreUri> {
        if raw == "ladybug-memory:" {
            return Ok(StoreUri::LadybugMemory);
        }
        let (scheme, path) = raw.split_once(':').ok_or_else(|| {
            Error::InvalidArgs(format!(
                "store URI {raw:?} must be ladybug:PATH, ladybug-memory:, edn:PATH or offline:PATH"
            ))
        })?;
        if scheme == "git" {
            return Err(retired_git_scheme(raw));
        }
        if path.is_empty() {
            return Err(Error::InvalidArgs(format!("store URI {raw:?} has no path")));
        }
        let path = absolutize(Path::new(path), base);
        match scheme {
            "ladybug" => Ok(StoreUri::Ladybug(path)),
            "offline" => Ok(StoreUri::Offline(path)),
            "edn" => {
                crate::edn::check_path(&path)?;
                Ok(StoreUri::Edn(path))
            }
            "ladybug-memory" => Err(Error::InvalidArgs(format!(
                "store URI {raw:?}: a memory store takes no path (use `ladybug-memory:`)"
            ))),
            other => Err(Error::InvalidArgs(format!(
                "unknown store scheme {other:?} (expected ladybug, ladybug-memory, edn or offline)"
            ))),
        }
    }

    /// Backend name used in store reports.
    pub fn backend(&self) -> &'static str {
        match self {
            StoreUri::Ladybug(_) => "ladybug",
            StoreUri::LadybugMemory => "ladybug-memory",
            StoreUri::Memory => "memory",
            StoreUri::Offline(_) => "offline",
            StoreUri::Edn(_) => "edn",
        }
    }

    /// The path part (empty for [`StoreUri::Memory`], which has none).
    pub fn path(&self) -> &Path {
        match self {
            StoreUri::Ladybug(p) | StoreUri::Offline(p) | StoreUri::Edn(p) => p,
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

/// The refusal of a `git:` store URI: the Git journal backend is retired.
/// Raised before any filesystem access; nothing is opened, created or
/// converted, and no other store is substituted.
#[cfg(feature = "ladybug")]
pub fn retired_git_scheme(raw: &str) -> Error {
    Error::Unsupported(format!(
        "store URI {raw:?}: the `git:` journal backend has been retired and is no longer \
         supported (nothing was opened or changed); use `ladybug:PATH`, or omit --store to \
         use project store discovery"
    ))
}

/// The refusal of a `git:` store URI (see the full build's version). This
/// build opens neither `ladybug:` stores nor discovers stores inside Git, so
/// it recommends only `edn:PATH`.
#[cfg(not(feature = "ladybug"))]
pub fn retired_git_scheme(raw: &str) -> Error {
    Error::Unsupported(format!(
        "store URI {raw:?}: the `git:` journal backend has been retired and is no longer \
         supported (nothing was opened or changed); use `edn:PATH`"
    ))
}

/// The phrase every refusal of a build without the `ladybug` feature ends
/// with.
pub const NO_ENGINE: &str =
    "this build of pim has no Ladybug engine (it was compiled without the `ladybug` feature)";

/// The `unsupported` refusal of `what` by a build without the Ladybug
/// engine. `what` names the operation or store that was asked for.
pub fn no_engine(what: impl std::fmt::Display) -> Error {
    Error::Unsupported(format!("{what}: {NO_ENGINE}"))
}

fn absolutize(path: &Path, base: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

/// `.pim/pim.json`: local-only overrides, never the source of truth.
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
    /// Parse the project-local JSON configuration.
    pub fn from_json(text: &str) -> Result<LocalConfig> {
        serde_json::from_str(text)
            .map_err(|e| Error::InvalidArgs(format!("{PIM_DIR}/{LOCAL_CONFIG}: {e}")))
    }
}

/// A `.pim/pim.json` found on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundConfig {
    /// Directory containing `.pim/`.
    pub root: PathBuf,
    /// Parsed contents.
    pub config: LocalConfig,
}

/// Find the nearest `.pim/pim.json` in `cwd` or an ancestor.
pub fn find_local_config(cwd: &Path) -> Result<Option<FoundConfig>> {
    for dir in cwd.ancestors() {
        let file = dir.join(PIM_DIR).join(LOCAL_CONFIG);
        if file.is_file() {
            let text = std::fs::read_to_string(&file)?;
            return Ok(Some(FoundConfig {
                root: dir.to_path_buf(),
                config: LocalConfig::from_json(&text)?,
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
    /// `.pim/pim.json`.
    LocalConfig,
    /// The LadybugDB store shared by every worktree of the Git repository
    /// enclosing the cwd (`<git-common-dir>/pim/store`).
    DiscoveredLadybug,
    /// `<cwd>/.pim/store` outside Git.
    DefaultLadybug,
    /// `<git-common-dir>/pim/store.edn`, shared by worktrees.
    DiscoveredEdn,
    /// `<cwd>/.pim/store.edn` outside Git.
    DefaultEdn,
    /// A private in-memory store handed in by the caller (no discovery).
    Memory,
    /// A reference journal handed in by the caller (regression oracles; no
    /// discovery, see [`crate::Context::with_reference`]).
    Reference,
}

/// Resolve the store URI (without opening it): `--store`, else the local
/// config's `store`, else implicit project discovery (see the module
/// docs).
pub fn resolve_uri(
    global: &GlobalArgs,
    cwd: &Path,
    local: Option<&FoundConfig>,
) -> Result<(StoreUri, StoreSource)> {
    let resolved = if let Some(raw) = &global.store {
        (StoreUri::parse(raw, cwd)?, StoreSource::Flag)
    } else if let Some(found) = local
        && let Some(raw) = &found.config.store
    {
        (StoreUri::parse(raw, &found.root)?, StoreSource::LocalConfig)
    } else {
        discover_store(cwd)?
    };
    if global.sidecar_log {
        check_sidecar_log(&resolved.0)?;
    }
    if global.compress_on_close {
        check_edn_only("--compress-on-close", &resolved.0)?;
    }
    Ok(resolved)
}

/// `--sidecar-log` applies to `edn:` stores only (ADR 0021): on any other
/// backend it is refused with `unsupported`, for reads as well as writes.
pub fn check_sidecar_log(uri: &StoreUri) -> Result<()> {
    check_edn_only("--sidecar-log", uri)
}

/// Refuse `option` with `unsupported` unless `uri` is an `edn:` store.
pub fn check_edn_only(option: &str, uri: &StoreUri) -> Result<()> {
    match uri {
        StoreUri::Edn(_) => Ok(()),
        other => Err(Error::Unsupported(format!(
            "{option} applies to edn: stores only, got {other}"
        ))),
    }
}

/// Refuse discovery next to an existing `.pim/pim.db`.
fn refuse_pim_db(cwd: &Path) -> Result<()> {
    let db = cwd.join(PIM_DIR).join("pim.db");
    if entry_exists(&db)? {
        return Err(Error::Unsupported(format!(
            "{} already exists. Select a store explicitly with --store or .pim/pim.json",
            db.display()
        )));
    }
    Ok(())
}

/// Implicit project store resolution without the Ladybug engine (see the
/// module docs): refused inside Git, `<cwd>/.pim/store.edn` outside it.
#[cfg(not(feature = "ladybug"))]
fn discover_store(cwd: &Path) -> Result<(StoreUri, StoreSource)> {
    refuse_pim_db(cwd)?;
    if let Some(entry) = enclosing_git(cwd) {
        let seen = match entry_exists(&entry) {
            Err(e) => format!("cannot be inspected ({e})"),
            Ok(_) => "exists".to_string(),
        };
        return Err(no_engine(format!(
            "store discovery from {}: {} {seen}, which suggests that the directory may be \
             inside a Git repository. Finding the store shared by a repository's worktrees \
             needs the Ladybug engine's Git support. Name the store with `--store edn:PATH` \
             or with `store` in .pim/pim.json; refused",
            cwd.display(),
            entry.display()
        )));
    }
    let ladybug = cwd.join(PIM_DIR).join("store");
    if entry_exists(&ladybug)? {
        return Err(no_engine(format!(
            "store discovery from {}: it selects the LadybugDB store {}",
            cwd.display(),
            ladybug.display()
        )));
    }
    Ok((
        StoreUri::Edn(ladybug.with_file_name("store.edn")),
        StoreSource::DefaultEdn,
    ))
}

/// The first sign of Git from `cwd` up, without a Git library: the path of
/// an entry named `.git` (a directory, or the file of a linked worktree or
/// submodule, even a dangling symlink) or `HEAD` (`cwd` or an ancestor is
/// itself a Git directory: a bare repository, or the inside of a `.git`
/// directory). `.git` is checked before `HEAD` in each directory. On a
/// case-insensitive file system `HEAD` also matches `head`, and the returned
/// path spells the name `HEAD`. It checks `cwd` as given and every ancestor of both its
/// lexical absolute path and its canonical path, so a symlink outside any
/// repository that points into one counts as inside Git. An entry that
/// cannot be inspected counts as a sign of Git.
///
/// This is a superset of what `gix::discover` accepts in the full build: it
/// requires `HEAD` (plus `objects` and `refs`, possibly through `commondir`)
/// in a Git directory, while this test refuses on `HEAD` alone. Refusing too
/// often is safe; refusing too rarely would let two builds pick different
/// default stores in one repository.
pub fn enclosing_git(cwd: &Path) -> Option<PathBuf> {
    let lexical = std::path::absolute(cwd).unwrap_or_else(|_| cwd.to_path_buf());
    let canonical = std::fs::canonicalize(cwd).ok();
    let mut dirs: Vec<&Path> = vec![cwd];
    dirs.extend(lexical.ancestors());
    if let Some(c) = &canonical {
        dirs.extend(c.ancestors());
    }
    dirs.into_iter().find_map(|dir| {
        [".git", "HEAD"]
            .iter()
            .map(|name| dir.join(name))
            .find(|entry| !matches!(entry_exists(entry), Ok(false)))
    })
}

/// Implicit project store resolution (see the module docs).
#[cfg(feature = "ladybug")]
fn discover_store(cwd: &Path) -> Result<(StoreUri, StoreSource)> {
    refuse_pim_db(cwd)?;
    let located = pim_owner::locate::resolve(&pim_owner::Locator::Project {
        cwd: cwd.to_path_buf(),
        isolated: false,
    });
    let (legacy, ladybug_source, edn_source) = match located {
        Ok(r) => (
            r.store,
            StoreSource::DiscoveredLadybug,
            StoreSource::DiscoveredEdn,
        ),
        Err(pim_owner::OwnerError::Locator(_)) => (
            cwd.join(PIM_DIR).join("store"),
            StoreSource::DefaultLadybug,
            StoreSource::DefaultEdn,
        ),
        Err(e) => return Err(e.into()),
    };
    if entry_exists(&legacy)? {
        return Ok((StoreUri::Ladybug(legacy), ladybug_source));
    }
    let edn = legacy.with_file_name("store.edn");
    if edn_source == StoreSource::DiscoveredEdn
        && !entry_exists(&edn)?
        && let Some(root) = legacy_git_journal(cwd)
    {
        return Err(Error::Unsupported(format!(
            "the Git repository at {} holds data of the retired `git:` journal backend (refs/pim/*). \
             Pass --store ladybug:PATH or --store edn:PATH to start a separate store. The refs/pim/* data is left untouched",
            root.display()
        )));
    }
    Ok((StoreUri::Edn(edn), edn_source))
}

/// Count any directory entry, including a dangling symlink. An unreadable
/// or damaged store must surface its error rather than redirecting writes.
fn entry_exists(path: &Path) -> Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// Read-only detection of data written by the retired `git:` journal
/// backend: the Git repository enclosing `cwd` (its common refs) holds a
/// reference under `refs/pim/`. Returns the repository's working tree (or
/// Git directory when bare). Never writes, and never interprets the refs.
/// A build without the `ladybug` feature has no Git library and does not
/// look for this data.
#[cfg(feature = "ladybug")]
pub fn legacy_git_journal(cwd: &Path) -> Option<PathBuf> {
    let repo = gix::discover(cwd).ok()?;
    let platform = repo.references().ok()?;
    let mut refs = platform.prefixed(LEGACY_GIT_REF_PREFIX).ok()?;
    refs.next()?.ok()?;
    Some(
        repo.workdir()
            .map_or_else(|| repo.git_dir().to_path_buf(), Path::to_path_buf),
    )
}

/// Ref prefix owned by the retired `git:` journal backend.
pub const LEGACY_GIT_REF_PREFIX: &str = "refs/pim/";

/// A journal supplied by a caller, for example a regression oracle.
pub type ReferenceJournal = Box<dyn Journal + Send>;

/// An open store on either backend (CLI-only; the core stays generic).
///
/// One handle exists per invocation, so the variant size gap is irrelevant.
#[allow(clippy::large_enum_variant)]
pub enum Opened {
    /// A caller-supplied reference journal (regression/oracle use only,
    /// [`crate::Context::with_reference`]); never produced by [`open`].
    Reference(Store<ReferenceJournal>),
    /// In-memory (a private `Store<MemoryJournal>`, e.g. an instantiated EDN
    /// document, plan P2). Runs the same app dispatch as the durable backends.
    Memory(Store<MemoryJournal>),
    /// A detached projection of one committed EDN chain position.
    EdnSnapshot {
        store: Store<MemoryJournal>,
        captured_at_ms: i64,
    },
    /// A session on a LadybugDB store owned by this process (memory-only,
    /// or persistent under the exclusive lifetime lock).
    #[cfg(feature = "ladybug")]
    Ladybug(crate::ladybug::LadybugLocal),
    /// A session served by a persistent LadybugDB store's owner.
    #[cfg(feature = "ladybug")]
    Owner(crate::ladybug::OwnerSession),
    /// An `edn:PATH` store (ADR 0021): the reference store folded from the
    /// file, journaling to it under the file's lock.
    Edn(Store<crate::edn::EdnJournal>),
}

/// Run `$body` with `$s` bound to the `&mut Store<_>` inside an [`Opened`].
///
/// The macro is expanded in the crate that uses it, where a `cfg(feature)`
/// would test that crate's features, so pim-app selects one of two
/// definitions here: this one names the LadybugDB variants.
#[cfg(feature = "ladybug")]
#[macro_export]
macro_rules! with_store {
    ($opened:expr, $s:ident => -> $ret:ty $body:block) => {
        match $opened {
            $crate::store::Opened::Reference($s) => (|| -> $ret { $body })(),
            $crate::store::Opened::Memory($s)
            | $crate::store::Opened::EdnSnapshot { store: $s, .. } => (|| -> $ret { $body })(),
            $crate::store::Opened::Ladybug($s) => (|| -> $ret { $body })(),
            $crate::store::Opened::Owner($s) => (|| -> $ret { $body })(),
            $crate::store::Opened::Edn($s) => (|| -> $ret { $body })(),
        }
    };
    ($opened:expr, $s:ident => $body:expr) => {
        match $opened {
            $crate::store::Opened::Reference($s) => $body,
            $crate::store::Opened::Memory($s)
            | $crate::store::Opened::EdnSnapshot { store: $s, .. } => $body,
            $crate::store::Opened::Ladybug($s) => $body,
            $crate::store::Opened::Owner($s) => $body,
            $crate::store::Opened::Edn($s) => $body,
        }
    };
}

/// Run `$body` with `$s` bound to the `&mut Store<_>` inside an [`Opened`]
/// (the definition of a build without the LadybugDB variants).
#[cfg(not(feature = "ladybug"))]
#[macro_export]
macro_rules! with_store {
    ($opened:expr, $s:ident => -> $ret:ty $body:block) => {
        match $opened {
            $crate::store::Opened::Reference($s) => (|| -> $ret { $body })(),
            $crate::store::Opened::Memory($s)
            | $crate::store::Opened::EdnSnapshot { store: $s, .. } => (|| -> $ret { $body })(),
            $crate::store::Opened::Edn($s) => (|| -> $ret { $body })(),
        }
    };
    ($opened:expr, $s:ident => $body:expr) => {
        match $opened {
            $crate::store::Opened::Reference($s) => $body,
            $crate::store::Opened::Memory($s)
            | $crate::store::Opened::EdnSnapshot { store: $s, .. } => $body,
            $crate::store::Opened::Edn($s) => $body,
        }
    };
}
pub use with_store;

/// [`with_store!`] restricted to the journal-backed reference stores
/// (caller-supplied reference journal, private memory projection): `$s` is a `Store<_>` with its
/// reference projection and journal. For reference-oracle and test code
/// only; a LadybugDB handle has neither and panics here.
#[macro_export]
macro_rules! with_journal_store {
    ($opened:expr, $s:ident => -> $ret:ty $body:block) => {
        match $opened {
            $crate::store::Opened::Reference($s) => (|| -> $ret { $body })(),
            $crate::store::Opened::Memory($s) => (|| -> $ret { $body })(),
            _ => panic!("reference access needs a journal-backed store (reference or memory)"),
        }
    };
    ($opened:expr, $s:ident => $body:expr) => {
        match $opened {
            $crate::store::Opened::Reference($s) => $body,
            $crate::store::Opened::Memory($s) => $body,
            _ => panic!("reference access needs a journal-backed store (reference or memory)"),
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
            Opened::Memory(_) => "memory",
            #[cfg(feature = "ladybug")]
            Opened::Ladybug(_) => "ladybug",
            #[cfg(feature = "ladybug")]
            Opened::Owner(_) => "ladybug",
            Opened::Edn(_) | Opened::EdnSnapshot { .. } => "edn",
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
    /// Local overrides, if a `pim.json` was found.
    pub local: Option<FoundConfig>,
    /// The open store (no AppSpec attached yet).
    pub opened: Opened,
}

/// Whether [`open`] may create a missing store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenMode {
    /// Open an existing store for inspection. EDN holds a shared lock.
    ReadOnly,
    /// A missing store is `not_found`.
    Existing,
    /// Create the store if it does not exist (`pim init`, `pim app import`,
    /// `pim namespace create`, a binding handle opened with create).
    Create,
}

/// Resolve and open the store for this invocation.
pub fn open(global: &GlobalArgs, cwd: &Path, mode: OpenMode) -> Result<StoreHandle> {
    let local = find_local_config(cwd)?;
    let resolved = resolve_uri(global, cwd, local.as_ref())?;
    open_resolved(global, mode, local, resolved)
}

/// Open a location previously selected by [`resolve_uri`]. A binding can
/// retain the resolved path and origin while releasing its EDN lock between calls.
pub fn open_resolved(
    global: &GlobalArgs,
    mode: OpenMode,
    local: Option<FoundConfig>,
    (uri, source): (StoreUri, StoreSource),
) -> Result<StoreHandle> {
    let replica = resolved_replica(global, local.as_ref());
    let opened = open_uri_with(
        &uri,
        &replica,
        mode,
        &OpenOptions {
            #[cfg(feature = "ladybug")]
            owner: global.owner.clone(),
            actor: global.actor.clone(),
            sidecar_log: global.sidecar_log,
            lock_timeout_ms: global.lock_timeout_ms,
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

/// Replica selected by the handle options and project config.
pub fn resolved_replica(global: &StoreLocator, local: Option<&FoundConfig>) -> String {
    global
        .replica
        .clone()
        .or_else(|| local.and_then(|f| f.config.replica.clone()))
        .unwrap_or_else(|| DEFAULT_REPLICA.to_string())
}

/// Front-end inputs for opening an owner-served store.
#[derive(Debug, Clone, Default)]
pub struct OpenOptions {
    /// Owner executable to auto-start (`None`: never start one).
    #[cfg(feature = "ladybug")]
    pub owner: Option<pim_owner::client::OwnerCommand>,
    /// Default actor of the owner session.
    pub actor: Option<String>,
    /// `--sidecar-log`: journal to the sidecar log of an `edn:` store.
    /// Refused with `unsupported` on any other backend.
    pub sidecar_log: bool,
    /// The lock wait of an `edn:` store in whole milliseconds
    /// ([`GlobalArgs::lock_timeout_ms`]); ignored by any other backend.
    pub lock_timeout_ms: Option<u64>,
}

/// Open the store at `uri` ([`open_uri_with`] without an
/// owner executable: `ladybug:PATH` then needs a live owner).
pub fn open_uri(uri: &StoreUri, replica: &str, mode: OpenMode) -> Result<Opened> {
    open_uri_with(uri, replica, mode, &OpenOptions::default())
}

/// Create a new persistent store at the absent `path` (crash-safe
/// no-clobber publication) in the default format: a journal-authority
/// store (private Git command journal = authority, derived Ladybug graph).
/// A retired native-authoritative store is refused with `unsupported`
/// when opened; it is never converted. Losing a concurrent creation race is not an
/// error: the winner's store is there.
#[cfg(feature = "ladybug")]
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

#[cfg(feature = "ladybug")]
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
///
/// A build without the `ladybug` feature refuses `ladybug:PATH` and
/// `ladybug-memory:` with `unsupported` ([`no_engine`]) before any I/O.
pub fn open_uri_with(
    uri: &StoreUri,
    replica: &str,
    mode: OpenMode,
    opts: &OpenOptions,
) -> Result<Opened> {
    let replica_id = ReplicaId::new(replica);
    if opts.sidecar_log {
        check_sidecar_log(uri)?;
    }
    match uri {
        #[cfg(not(feature = "ladybug"))]
        StoreUri::Ladybug(_) | StoreUri::LadybugMemory => {
            Err(no_engine(format!("opening the store {uri}")))
        }
        #[cfg(feature = "ladybug")]
        StoreUri::Ladybug(path) => {
            if std::fs::symlink_metadata(path).is_err() {
                if mode != OpenMode::Create {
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
        #[cfg(feature = "ladybug")]
        StoreUri::LadybugMemory => Ok(Opened::Ladybug(crate::ladybug::LadybugLocal::memory(
            replica_id,
        )?)),
        StoreUri::Offline(path) => Ok(Opened::Memory(crate::graph::offline_store(path)?)),
        // The lock wait is the one value `pim-app` reads from the
        // environment (ADR 0021, Locking), and only when no option
        // decides it. Resolved on this arm only, so an invalid variable
        // never fails another backend.
        StoreUri::Edn(path) => Ok(Opened::Edn(crate::edn::open(
            path,
            replica_id,
            mode,
            crate::edn::lock_wait(opts.lock_timeout_ms)?,
            opts.sidecar_log,
        )?)),
        StoreUri::Memory => Err(Error::Unsupported(
            "a memory store has no location to open; instantiate a document instead".into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args() -> GlobalArgs {
        GlobalArgs::default()
    }

    fn git_out(args: &[&str], cwd: &Path) -> String {
        let out = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .current_dir(cwd)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    fn git(args: &[&str], cwd: &Path) {
        git_out(args, cwd);
    }

    #[test]
    fn discovery_uri_parses_schemes_relative_and_absolute() {
        let base = Path::new("/base");
        assert_eq!(
            StoreUri::parse("ladybug:x/store", base).unwrap(),
            StoreUri::Ladybug(PathBuf::from("/base/x/store"))
        );
        assert_eq!(
            StoreUri::parse("offline:/srv/export.json", base).unwrap(),
            StoreUri::Offline(PathBuf::from("/srv/export.json"))
        );
        assert_eq!(
            StoreUri::parse("edn:notes/work.edn", base).unwrap(),
            StoreUri::Edn(PathBuf::from("/base/notes/work.edn"))
        );
        assert_eq!(
            StoreUri::parse("edn:/srv/work.edn", base)
                .unwrap()
                .to_string(),
            "edn:/srv/work.edn"
        );
        // A sidecar name, or a name that is not `NAME.edn`, is not a store.
        for bad in ["edn:work-log.edn", "edn:work", "edn:", "edn:.edn"] {
            let err = StoreUri::parse(bad, base).unwrap_err();
            assert_eq!(err.code(), "invalid_args", "{bad}");
        }
        for bad in ["nocolon", "ladybug:", "s3:bucket"] {
            let err = StoreUri::parse(bad, base).unwrap_err();
            assert_eq!(err.code(), "invalid_args", "{bad}");
        }
    }

    #[test]
    fn retired_git_scheme_is_refused_without_fallback() {
        let dir = tempfile::tempdir().unwrap();
        for raw in ["git:/srv/pim.git", "git:rel.git", "git:"] {
            let err = StoreUri::parse(raw, dir.path()).unwrap_err();
            assert_eq!(err.code(), "unsupported", "{raw}");
            assert!(err.to_string().contains("retired"), "{err}");
        }
        // Flag and local config alike: refused, nothing created, no
        // fallback to discovery.
        let mut g = args();
        g.store = Some("git:central.git".into());
        for mode in [OpenMode::Existing, OpenMode::Create] {
            let e = match open(&g, dir.path(), mode) {
                Err(e) => e,
                Ok(_) => panic!("git: must be refused"),
            };
            assert_eq!(e.code(), "unsupported");
        }
        std::fs::create_dir_all(dir.path().join(PIM_DIR)).unwrap();
        std::fs::write(
            dir.path().join(PIM_DIR).join(LOCAL_CONFIG),
            r#"{"store":"git:.pim/other.git"}"#,
        )
        .unwrap();
        let e = match open(&args(), dir.path(), OpenMode::Create) {
            Err(e) => e,
            Ok(_) => panic!("git: in pim.json must be refused"),
        };
        assert_eq!(e.code(), "unsupported");
        assert!(!dir.path().join("central.git").exists());
        assert!(!dir.path().join(".pim/other.git").exists());
        assert!(!dir.path().join(".pim/store").exists());
        assert!(!dir.path().join(".pim/store.edn").exists());
    }

    #[test]
    fn discovery_flag_wins_over_local_config_and_git() {
        let dir = tempfile::tempdir().unwrap();
        git(&["init", "-q"], dir.path());
        std::fs::create_dir_all(dir.path().join(PIM_DIR)).unwrap();
        std::fs::write(
            dir.path().join(PIM_DIR).join(LOCAL_CONFIG),
            r#"{"store":"ladybug:from-config"}"#,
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
            r#"{"store":"offline:.pim/export.json","replica":"r9"}"#,
        )
        .unwrap();
        let sub = dir.path().join("a/b");
        std::fs::create_dir_all(&sub).unwrap();
        let local = find_local_config(&sub).unwrap();
        let (uri, src) = resolve_uri(&args(), &sub, local.as_ref()).unwrap();
        assert_eq!(src, StoreSource::LocalConfig);
        assert_eq!(uri, StoreUri::Offline(dir.path().join(".pim/export.json")));
        let found = local.unwrap();
        assert_eq!(found.root, dir.path());
        assert_eq!(found.config.replica.as_deref(), Some("r9"));
    }

    #[test]
    fn discovery_outside_git_selects_project_local_edn() {
        let dir = tempfile::tempdir().unwrap();
        let (uri, src) = resolve_uri(&args(), dir.path(), None).unwrap();
        assert_eq!(src, StoreSource::DefaultEdn);
        assert_eq!(uri, StoreUri::Edn(dir.path().join(".pim/store.edn")));
    }

    #[cfg(feature = "ladybug")]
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
        g.store = Some("ladybug-memory:".into());
        let h = open(&g, dir.path(), OpenMode::Create).unwrap();
        assert_eq!(h.opened.backend(), "ladybug");
    }

    fn resolve_from(cwd: &Path, g: &GlobalArgs) -> Result<(StoreUri, StoreSource)> {
        let local = find_local_config(cwd)?;
        resolve_uri(g, cwd, local.as_ref())
    }

    #[test]
    fn discovery_respects_explicit_settings_and_existing_data() {
        let dir = tempfile::tempdir().unwrap();
        let (uri, src) = resolve_from(dir.path(), &args()).unwrap();
        assert_eq!(src, StoreSource::DefaultEdn);
        assert_eq!(uri, StoreUri::Edn(dir.path().join(".pim/store.edn")));
        let mut g = args();
        // Explicit retired Git is refused (no fallback); explicit LadybugDB
        // wins.
        g.store = Some("git:central.git".into());
        assert_eq!(
            resolve_from(dir.path(), &g).unwrap_err().code(),
            "unsupported"
        );
        g.store = Some("ladybug:s".into());
        assert_eq!(
            resolve_from(dir.path(), &g).unwrap().0,
            StoreUri::Ladybug(dir.path().join("s"))
        );
        // An unknown configured scheme fails before falling back to discovery.
        std::fs::create_dir_all(dir.path().join(PIM_DIR)).unwrap();
        let cfg = dir.path().join(PIM_DIR).join(LOCAL_CONFIG);
        let config = r#"{"store":"unknown:store"}"#;
        std::fs::write(&cfg, config).unwrap();
        let e = resolve_from(dir.path(), &args()).unwrap_err();
        assert_eq!(e.code(), "invalid_args");
        assert_eq!(std::fs::read_to_string(&cfg).unwrap(), config);
        // An existing implicit store is left untouched.
        std::fs::remove_file(&cfg).unwrap();
        let db = dir.path().join(PIM_DIR).join("pim.db");
        let bytes = b"existing user data".to_vec();
        std::fs::write(&db, &bytes).unwrap();
        for mode in [OpenMode::Existing, OpenMode::Create] {
            let e = match open(&args(), dir.path(), mode) {
                Err(e) => e,
                Ok(_) => panic!("existing implicit store must be refused"),
            };
            assert_eq!(e.code(), "unsupported");
        }
        assert_eq!(std::fs::read(&db).unwrap(), bytes);
        assert!(!dir.path().join(PIM_DIR).join("store").exists());
        assert!(!dir.path().join(PIM_DIR).join("store.edn").exists());
    }

    #[cfg(feature = "ladybug")]
    #[test]
    fn discovery_uses_the_git_common_dir_for_linked_worktrees() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let main = root.join("main");
        std::fs::create_dir_all(&main).unwrap();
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
        let (a, sa) = resolve_from(&sub, &args()).unwrap();
        let (b, sb) = resolve_from(&wt, &args()).unwrap();
        assert_eq!(sa, StoreSource::DiscoveredEdn);
        assert_eq!(sb, StoreSource::DiscoveredEdn);
        assert_eq!(a, b, "linked worktrees share one store");
        assert_eq!(a, StoreUri::Edn(main.join(".git/pim/store.edn")));
        assert!(legacy_git_journal(&wt).is_none());
        // Data of the retired Git journal backend is detected read-only and
        // refused, from every worktree, without creating a store.
        let head = git_out(&["rev-parse", "HEAD"], &main);
        git(&["update-ref", "refs/pim/n/wal", &head], &main);
        let packed = std::fs::read(main.join(".git/packed-refs")).ok();
        assert_eq!(legacy_git_journal(&sub), Some(main.clone()));
        for cwd in [&sub, &wt] {
            let e = resolve_from(cwd, &args()).unwrap_err();
            assert_eq!(e.code(), "unsupported");
            assert!(e.to_string().contains("--store ladybug:"), "{e}");
            assert!(e.to_string().contains("retired"), "{e}");
        }
        assert!(!main.join(".git/pim/store").exists());
        assert!(!main.join(".git/pim/store.edn").exists());
        assert_eq!(git_out(&["rev-parse", "refs/pim/n/wal"], &main), head);
        assert_eq!(std::fs::read(main.join(".git/packed-refs")).ok(), packed);
        // An explicit LadybugDB store is still usable alongside it.
        let mut g = args();
        g.store = Some("ladybug:elsewhere".into());
        assert_eq!(
            resolve_from(&wt, &g).unwrap().0,
            StoreUri::Ladybug(wt.join("elsewhere"))
        );
    }

    #[cfg(all(unix, feature = "ladybug"))]
    #[test]
    fn dangling_ladybug_path_keeps_precedence_over_edn() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join(PIM_DIR);
        std::fs::create_dir(&project).unwrap();
        let legacy = project.join("store");
        std::os::unix::fs::symlink("unavailable", &legacy).unwrap();
        std::fs::write(project.join("store.edn"), "existing data").unwrap();
        assert_eq!(
            resolve_from(dir.path(), &args()).unwrap(),
            (StoreUri::Ladybug(legacy), StoreSource::DefaultLadybug)
        );
    }

    #[test]
    fn discovery_local_config_rejects_unknown_keys() {
        let err = LocalConfig::from_json(r#"{"bogus":1}"#).unwrap_err();
        assert_eq!(err.code(), "invalid_args");
    }

    #[test]
    fn enclosing_git_sees_dot_git_entries_and_git_directories() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        assert_eq!(enclosing_git(&root), None);
        let work = root.join("work/a/b");
        std::fs::create_dir_all(&work).unwrap();
        // A `.git` file (linked worktree, submodule) counts like a directory.
        std::fs::write(root.join("work/.git"), "gitdir: elsewhere\n").unwrap();
        assert_eq!(enclosing_git(&work), Some(root.join("work/.git")));
        let bare = root.join("bare.git/refs");
        std::fs::create_dir_all(&bare).unwrap();
        std::fs::write(root.join("bare.git/HEAD"), "ref: refs/heads/main\n").unwrap();
        assert_eq!(enclosing_git(&bare), Some(root.join("bare.git/HEAD")));
        // A stray `HEAD` entry outside any repository counts too.
        let stray = root.join("stray/x");
        std::fs::create_dir_all(&stray).unwrap();
        std::fs::write(root.join("stray/HEAD"), "").unwrap();
        assert_eq!(enclosing_git(&stray), Some(root.join("stray/HEAD")));
    }

    /// A build without the Ladybug engine (`--no-default-features`).
    #[cfg(not(feature = "ladybug"))]
    mod without_engine {
        use super::*;

        fn refused(r: Result<(StoreUri, StoreSource)>) -> Error {
            match r {
                Err(e) => e,
                Ok(found) => panic!("discovery must be refused, selected {found:?}"),
            }
        }

        /// The refusal names `entry`, the sign of Git it found.
        fn assert_git_refusal(e: &Error, entry: &Path) {
            assert_eq!(e.code(), "unsupported", "{e}");
            let m = e.to_string();
            assert!(
                m.contains(&format!(
                    "{} exists, which suggests that the directory may be inside a Git repository",
                    entry.display()
                )),
                "{m}"
            );
            assert!(m.contains("--store edn:PATH"), "{m}");
            assert!(m.contains(".pim/pim.json"), "{m}");
            assert!(m.contains(NO_ENGINE), "{m}");
        }

        #[test]
        fn ladybug_uris_parse_but_opening_them_is_unsupported() {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("store");
            assert_eq!(
                StoreUri::parse("ladybug:store", dir.path()).unwrap(),
                StoreUri::Ladybug(path.clone())
            );
            for raw in ["ladybug:store", "ladybug-memory:"] {
                let mut g = args();
                g.store = Some(raw.into());
                for mode in [OpenMode::ReadOnly, OpenMode::Existing, OpenMode::Create] {
                    let e = match open(&g, dir.path(), mode) {
                        Err(e) => e,
                        Ok(_) => panic!("{raw} must be refused"),
                    };
                    assert_eq!(e.code(), "unsupported", "{raw}: {e}");
                    let m = e.to_string();
                    assert!(m.contains("opening the store ladybug"), "{m}");
                    assert!(m.contains(NO_ENGINE), "{m}");
                }
            }
            assert!(!path.exists(), "nothing is created");
        }

        #[test]
        fn retired_git_scheme_recommends_only_edn() {
            let dir = tempfile::tempdir().unwrap();
            let e = StoreUri::parse("git:/srv/pim.git", dir.path()).unwrap_err();
            assert_eq!(e.code(), "unsupported");
            let m = e.to_string();
            assert!(m.contains("retired"), "{m}");
            assert!(m.contains("use `edn:PATH`"), "{m}");
            assert!(!m.contains("ladybug"), "{m}");
            assert!(!m.contains("omit --store"), "{m}");
        }

        #[test]
        fn discovery_outside_git_refuses_a_ladybug_store_entry() {
            let dir = tempfile::tempdir().unwrap();
            let (uri, src) = resolve_from(dir.path(), &args()).unwrap();
            assert_eq!(src, StoreSource::DefaultEdn);
            assert_eq!(uri, StoreUri::Edn(dir.path().join(".pim/store.edn")));
            std::fs::create_dir_all(dir.path().join(".pim/store")).unwrap();
            let e = refused(resolve_from(dir.path(), &args()));
            assert_eq!(e.code(), "unsupported");
            assert!(e.to_string().contains("LadybugDB store"), "{e}");
            assert!(e.to_string().contains(NO_ENGINE), "{e}");
            assert!(!dir.path().join(".pim/store.edn").exists());
        }

        #[test]
        fn discovery_inside_git_is_refused_in_repos_worktrees_and_bare_repos() {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().canonicalize().unwrap();
            let main = root.join("main");
            std::fs::create_dir_all(&main).unwrap();
            git(&["init", "-q"], &main);
            git(&["commit", "-q", "--allow-empty", "-m", "root"], &main);
            git(&["worktree", "add", "-q", "../wt", "-b", "side"], &main);
            let sub = main.join("deep/er");
            std::fs::create_dir_all(&sub).unwrap();
            let wt_sub = root.join("wt/inner");
            std::fs::create_dir_all(&wt_sub).unwrap();
            let bare = root.join("bare.git");
            std::fs::create_dir_all(&bare).unwrap();
            git(&["init", "-q", "--bare"], &bare);
            for (cwd, entry) in [
                (main.clone(), main.join(".git")),
                (sub, main.join(".git")),
                (root.join("wt"), root.join("wt/.git")),
                (wt_sub, root.join("wt/.git")),
                (main.join(".git"), main.join(".git/HEAD")),
                (main.join(".git/refs"), main.join(".git/HEAD")),
                (bare.clone(), bare.join("HEAD")),
                (bare.join("refs/heads"), bare.join("HEAD")),
            ] {
                assert_git_refusal(&refused(resolve_from(&cwd, &args())), &entry);
                let e = match open(&args(), &cwd, OpenMode::Create) {
                    Err(e) => e,
                    Ok(_) => panic!("open from {} must be refused", cwd.display()),
                };
                assert_git_refusal(&e, &entry);
                assert!(!cwd.join(PIM_DIR).exists(), "{}", cwd.display());
            }
            assert!(!main.join(".git/pim").exists());
            // An explicit store still works inside Git.
            let mut g = args();
            g.store = Some("edn:here.edn".into());
            assert_eq!(
                resolve_from(&main, &g).unwrap().0,
                StoreUri::Edn(main.join("here.edn"))
            );
        }

        #[cfg(unix)]
        #[test]
        fn discovery_through_a_symlink_into_a_repository_is_refused() {
            let repo = tempfile::tempdir().unwrap();
            let repo = repo.path().canonicalize().unwrap();
            git(&["init", "-q"], &repo);
            let target = repo.join("a/b");
            std::fs::create_dir_all(&target).unwrap();
            let outside = tempfile::tempdir().unwrap();
            let link = outside.path().join("link");
            std::os::unix::fs::symlink(&target, &link).unwrap();
            assert_eq!(enclosing_git(outside.path()), None);
            assert_git_refusal(&refused(resolve_from(&link, &args())), &repo.join(".git"));
            assert!(!link.join(PIM_DIR).exists());
            assert!(!outside.path().join(PIM_DIR).exists());
        }

        #[test]
        fn discovery_below_a_stray_head_entry_names_the_entry() {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().canonicalize().unwrap();
            let cwd = root.join("notes/today");
            std::fs::create_dir_all(&cwd).unwrap();
            // A plain file named `HEAD` in an ancestor, not a Git directory.
            std::fs::write(root.join("notes/HEAD"), "not git\n").unwrap();
            let e = refused(resolve_from(&cwd, &args()));
            assert_git_refusal(&e, &root.join("notes/HEAD"));
            assert!(!cwd.join(PIM_DIR).exists());
            // On a case-insensitive file system a file named `head` matches
            // too; the message spells it `HEAD`.
            std::fs::remove_file(root.join("notes/HEAD")).unwrap();
            std::fs::write(root.join("notes/head"), "not git\n").unwrap();
            if root.join("notes/HEAD").exists() {
                let e = refused(resolve_from(&cwd, &args()));
                assert_git_refusal(&e, &root.join("notes/HEAD"));
            } else {
                assert_eq!(
                    resolve_from(&cwd, &args()).unwrap().0,
                    StoreUri::Edn(cwd.join(".pim/store.edn"))
                );
            }
        }
    }
}
