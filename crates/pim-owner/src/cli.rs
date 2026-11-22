//! Owner command-line entrypoints, shared by the `pim-owner` binary and
//! `pim owner`. Output is one JSON envelope per command
//! (`{"ok":true,"data":..}` / `{"ok":false,"error":{"code","message"}}`).

use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use clap::{Args, Subcommand};
use pim_core::model::Props;
use pim_core::{GraphRead, Mutation, Namespace, NodeId, Transactional};
use pim_ladybug::{EngineConfig, LadybugStore};
use serde_json::{Value, json};

use crate::client::{self, Client, ClientOptions, EXIT_ALREADY_OWNED, OwnerCommand};
use crate::error::{OwnerError, Result};
use crate::locate::{self, Locator};
use crate::owner::{self, OwnerConfig};
use crate::paths::{Runtime, StorePaths};
use crate::wire::MaintenanceAction;

/// Store locator flags.
#[derive(Clone, Debug, Args)]
pub struct LocatorArgs {
    /// Explicit store directory (wins over discovery).
    #[arg(long = "store-dir", value_name = "PATH")]
    pub store_dir: Option<PathBuf>,
    /// Use this worktree's own isolated store instead of the repository's
    /// shared store (Git common directory).
    #[arg(long, conflicts_with = "store_dir")]
    pub isolated: bool,
    /// Directory to discover from (default: current directory).
    #[arg(long, value_name = "DIR")]
    pub cwd: Option<PathBuf>,
}

impl LocatorArgs {
    fn locator(&self) -> Result<Locator> {
        let base = match &self.cwd {
            Some(c) => c.clone(),
            None => std::env::current_dir().map_err(|e| OwnerError::io(".", e))?,
        };
        Ok(match &self.store_dir {
            Some(p) => Locator::Path {
                path: p.clone(),
                base,
            },
            None => Locator::Project {
                cwd: base,
                isolated: self.isolated,
            },
        })
    }

    fn resolve(&self) -> Result<locate::Resolved> {
        locate::resolve(&self.locator()?)
    }
}

/// `serve` flags (the owner process itself).
#[derive(Clone, Debug, Args)]
pub struct ServeArgs {
    /// Store directory to own.
    #[arg(long = "store-dir", value_name = "PATH")]
    pub store_dir: PathBuf,
    /// Exit after this many ms without connections (0 = never). An
    /// auto-started owner inherits `PIM_OWNER_IDLE_TIMEOUT_MS` from the
    /// client that started it (e.g. short-lived owners in test sandboxes).
    #[arg(long, env = "PIM_OWNER_IDLE_TIMEOUT_MS", default_value_t = 300_000)]
    pub idle_timeout_ms: u64,
    /// Maximum concurrent client connections.
    #[arg(long, default_value_t = 64)]
    pub max_connections: usize,
    /// Request frame bound in bytes.
    #[arg(long, default_value_t = crate::wire::DEFAULT_MAX_MESSAGE)]
    pub max_message_bytes: u64,
    /// Bound on waiting for the store writer lock (write queue).
    #[arg(long, default_value_t = 10_000)]
    pub writer_timeout_ms: u64,
    /// Roll back a transaction idle this long.
    #[arg(long, default_value_t = 30_000)]
    pub txn_idle_timeout_ms: u64,
    /// Close a non-transaction connection idle this long.
    #[arg(long, default_value_t = 600_000)]
    pub client_idle_timeout_ms: u64,
    /// Bound on draining active transactions at shutdown.
    #[arg(long, default_value_t = 10_000)]
    pub shutdown_drain_ms: u64,
    /// Bound on maintenance admission/exclusion waits.
    #[arg(long, default_value_t = 10_000)]
    pub maintenance_wait_ms: u64,
    /// Native buffer pool bytes.
    #[arg(long, default_value_t = 64 * 1024 * 1024)]
    pub buffer_pool_bytes: u64,
}

/// Flags for commands that may auto-start an owner.
#[derive(Clone, Debug, Args)]
pub struct StartArgs {
    /// Idle timeout passed to an auto-started owner (ms; 0 = never).
    #[arg(long)]
    pub owner_idle_timeout_ms: Option<u64>,
    /// Do not start an owner; fail if none is running.
    #[arg(long)]
    pub no_start: bool,
    /// Overall discovery/startup bound (ms).
    #[arg(long, default_value_t = 20_000)]
    pub startup_timeout_ms: u64,
}

/// Diagnostic client operations (used by tests and operators).
#[derive(Clone, Debug, Subcommand)]
pub enum ClientOp {
    /// Owner status through a session.
    Status,
    /// Create one node (`--count` nodes) as one command.
    Create {
        #[arg(long, default_value = "local")]
        ns: String,
        #[arg(long, default_value = "task")]
        kind: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long, default_value_t = 1)]
        count: usize,
        /// Idempotent request id (single-shot `run`).
        #[arg(long)]
        request_id: Option<String>,
    },
    /// Visible nodes of a namespace.
    List {
        #[arg(long, default_value = "local")]
        ns: String,
    },
    /// Status of a request id.
    RequestStatus { id: String },
    /// Every original event (consistent export).
    Export,
    /// Begin, create a node, hold the transaction open `ms`, then commit.
    HoldTxn {
        #[arg(long, default_value = "local")]
        ns: String,
        #[arg(long)]
        ms: u64,
    },
}

/// Owner subcommands.
#[derive(Clone, Debug, Subcommand)]
pub enum OwnerCmd {
    /// Run the owner for one store (normally auto-started by clients).
    Serve(ServeArgs),
    /// Create a new, empty store at the resolved location (never adopts or
    /// overwrites an existing path).
    Init {
        #[command(flatten)]
        loc: LocatorArgs,
        /// Create a journal-authority store (Git command journal + derived
        /// Ladybug graph). This is the only format; the flag is accepted
        /// for explicitness.
        #[arg(long)]
        journal: bool,
    },
    /// Ensure the store's owner is running.
    Start {
        #[command(flatten)]
        loc: LocatorArgs,
        #[command(flatten)]
        start: StartArgs,
    },
    /// Owner status (never starts one).
    Status {
        #[command(flatten)]
        loc: LocatorArgs,
    },
    /// Orderly shutdown of the store's owner.
    Stop {
        #[command(flatten)]
        loc: LocatorArgs,
        /// Bound on waiting for the owner to exit (ms).
        #[arg(long, default_value_t = 20_000)]
        wait_ms: u64,
    },
    /// Rebind a moved store's identity claim after proving no live owner.
    Reconcile {
        #[command(flatten)]
        loc: LocatorArgs,
    },
    /// Show how the store locator resolves.
    Locate {
        #[command(flatten)]
        loc: LocatorArgs,
    },
    /// Store maintenance. `verify` and `hold` run through the owner
    /// (exclusive within it). `rebuild` runs offline, without an owner: it
    /// rebuilds the native graph (`native/`) from the command journal in an
    /// isolated candidate, checks it against an independent fold of the
    /// journal's events, then replaces `native/`; the replaced directory is
    /// kept under `native-evidence/` and the journal is never written. It
    /// repairs a store reported as `rebuild_required`, is refused with
    /// `already_owned` while an owner runs (stop it first), and refuses when
    /// the existing native data shows history the journal lacks.
    /// `--offline-hold-ms` holds the owner locks so no owner runs.
    Maintenance {
        #[command(flatten)]
        loc: LocatorArgs,
        #[command(flatten)]
        start: StartArgs,
        /// verify | rebuild | hold (`rebuild` is offline: no owner may run)
        #[arg(long, default_value = "verify")]
        action: String,
        /// Hold duration for `hold` (ms).
        #[arg(long, default_value_t = 0)]
        ms: u64,
        /// Offline exclusive hold (ms) without any owner.
        #[arg(long)]
        offline_hold_ms: Option<u64>,
    },
    /// Print this executable's owner identity (pim version, protocol,
    /// native engine, target); bindings verify a bundled owner with it.
    Identity,
    /// Print the bundled-owner manifest for this executable (packaging:
    /// SHA-256 plus the identity it reports when probed).
    Manifest,
    /// Full authority backup of a journal-authority store: the complete
    /// validated command chain (exact original events, command boundaries,
    /// request identities, frozen results) up to one captured head, taken
    /// under the exclusive maintenance lock (no owner may run). Written to
    /// an absent `--out` file (never overwritten). Distinct from an EDN
    /// event export, which carries events only.
    Backup {
        #[command(flatten)]
        loc: LocatorArgs,
        /// Absent output file.
        #[arg(long)]
        out: PathBuf,
        /// Bound on waiting for the maintenance lock (ms).
        #[arg(long, default_value_t = 10_000)]
        lock_wait_ms: u64,
    },
    /// Restore a full authority backup into a new journal-authority store at
    /// an absent `--store-dir` (no-clobber): every command is republished
    /// and must reproduce its backed-up root identity; the native graph is
    /// rebuilt from the restored journal before publication.
    RestoreBackup {
        /// Backup file written by `backup`.
        #[arg(long)]
        from: PathBuf,
        /// Absent destination store directory.
        #[arg(long)]
        store_dir: PathBuf,
    },
    /// Diagnostic client session.
    Client {
        #[command(flatten)]
        loc: LocatorArgs,
        #[command(flatten)]
        start: StartArgs,
        /// Writer replica of this session.
        #[arg(long, default_value = "local")]
        replica: String,
        /// Actor stamped on this session's writes.
        #[arg(long)]
        actor: Option<String>,
        #[command(subcommand)]
        op: ClientOp,
    },
}

/// Prefix of the line `serve` writes to stderr (the owner log) when it
/// fails: `pim-owner serve: [<code>] <message>`. The client reads it back
/// to report why a started owner exited.
pub const SERVE_ERROR_PREFIX: &str = "pim-owner serve: ";

/// The result of running an owner command.
pub struct CmdOutcome {
    /// JSON envelope.
    pub envelope: Value,
    /// Process exit code.
    pub exit: i32,
}

fn envelope(r: Result<Value>) -> CmdOutcome {
    match r {
        Ok(data) => CmdOutcome {
            envelope: json!({"ok": true, "data": data}),
            exit: 0,
        },
        Err(e) => CmdOutcome {
            exit: if matches!(e, OwnerError::AlreadyOwned { .. }) {
                EXIT_ALREADY_OWNED
            } else {
                1
            },
            envelope: json!({"ok": false, "error": {"code": e.code(), "message": e.to_string()}}),
        },
    }
}

fn ms(v: u64) -> Duration {
    Duration::from_millis(v)
}

fn client_opts(
    owner_cmd: &OwnerCommand,
    start: &StartArgs,
    replica: &str,
    actor: Option<String>,
) -> ClientOptions {
    let mut o = ClientOptions::new(replica);
    o.owner = (!start.no_start).then(|| owner_cmd.clone());
    if let Some(i) = start.owner_idle_timeout_ms {
        o.serve_args = vec!["--idle-timeout-ms".into(), i.to_string()];
    }
    o.startup_timeout = ms(start.startup_timeout_ms);
    o.actor = actor;
    o
}

/// Write `bytes` to the absent file `path` (create-new, never overwrite),
/// synchronize it and its directory.
fn write_new_durable(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| OwnerError::io(path, e))?;
    f.write_all(bytes).map_err(|e| OwnerError::io(path, e))?;
    pim_ladybug::envelope::sync_file(path).map_err(|e| OwnerError::io(path, e))?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    pim_ladybug::envelope::sync_dir(parent).map_err(|e| OwnerError::io(parent, e))
}

fn existing_store(loc: &LocatorArgs) -> Result<PathBuf> {
    Ok(loc.resolve()?.store)
}

/// Run an owner command. `owner_cmd` is the deliberately located owner
/// executable used for auto-start (the running binary itself).
pub fn run(cmd: &OwnerCmd, owner_cmd: &OwnerCommand) -> CmdOutcome {
    if let OwnerCmd::Serve(a) = cmd {
        return serve(a);
    }
    envelope(run_inner(cmd, owner_cmd))
}

fn serve(a: &ServeArgs) -> CmdOutcome {
    owner::install_signal_handlers();
    let mut cfg = OwnerConfig::new(&a.store_dir);
    cfg.idle_timeout = (a.idle_timeout_ms > 0).then(|| ms(a.idle_timeout_ms));
    cfg.max_connections = a.max_connections.max(1);
    cfg.max_message_bytes = a.max_message_bytes;
    cfg.writer_timeout = ms(a.writer_timeout_ms);
    cfg.txn_idle_timeout = ms(a.txn_idle_timeout_ms);
    cfg.client_idle_timeout = ms(a.client_idle_timeout_ms);
    cfg.shutdown_drain = ms(a.shutdown_drain_ms);
    cfg.maintenance_wait = ms(a.maintenance_wait_ms);
    cfg.engine = EngineConfig {
        buffer_pool_bytes: a.buffer_pool_bytes,
        ..EngineConfig::default()
    };
    let r = owner::serve(cfg, |ep| {
        // Readiness line for a foreground parent (stdout may be /dev/null).
        let line = json!({"ready": true, "generation": ep.generation, "pid": ep.pid,
            "socket": ep.socket, "store": ep.canonical});
        let mut out = std::io::stdout();
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    });
    if let Err(e) = &r {
        eprintln!("{SERVE_ERROR_PREFIX}[{}] {e}", e.code());
    }
    envelope(r.map(|o| json!({"outcome": o})))
}

fn run_inner(cmd: &OwnerCmd, owner_cmd: &OwnerCommand) -> Result<Value> {
    match cmd {
        OwnerCmd::Serve(_) => unreachable!("handled by run"),
        OwnerCmd::Identity => {
            Ok(serde_json::to_value(crate::identity::this_build()?).unwrap_or(Value::Null))
        }
        OwnerCmd::Backup {
            loc,
            out,
            lock_wait_ms,
        } => {
            let store = existing_store(loc)?;
            if std::fs::symlink_metadata(out).is_ok() {
                return Err(OwnerError::Store(pim_ladybug::Error::PathExists {
                    path: out.clone(),
                }));
            }
            let rt = Runtime::from_env()?;
            let backup = owner::exclusive_maintenance(
                &store,
                &rt,
                Duration::from_millis(*lock_wait_ms),
                |paths| Ok(LadybugStore::backup_authority_at(&paths.store)?),
            )?;
            let bytes = serde_json::to_vec_pretty(&backup)
                .map_err(|e| OwnerError::Protocol(format!("backup encoding: {e}")))?;
            write_new_durable(out, &bytes)?;
            Ok(json!({
                "store": store,
                "out": out,
                "store_id": backup.store_id,
                "journal_id": backup.journal_id,
                "head": backup.head,
                "commands": backup.commands.len() - 1,
            }))
        }
        OwnerCmd::RestoreBackup { from, store_dir } => {
            let text = std::fs::read(from).map_err(|e| OwnerError::io(from, e))?;
            let backup: pim_ladybug::AuthorityBackup =
                serde_json::from_slice(&text).map_err(|e| {
                    OwnerError::Store(pim_ladybug::Error::BackupInvalid {
                        reason: format!("{}: not an authority backup: {e}", from.display()),
                    })
                })?;
            let r = LadybugStore::restore_authority(&backup, store_dir, &EngineConfig::default())?;
            Ok(json!({
                "store": store_dir,
                "head": r.head,
                "commands": r.commands,
                "journal_id": r.journal_id,
            }))
        }
        OwnerCmd::Manifest => {
            let m = crate::identity::manifest_for(&owner_cmd.exe)?;
            Ok(serde_json::to_value(m).unwrap_or(Value::Null))
        }
        OwnerCmd::Locate { loc } => {
            let r = loc.resolve()?;
            let rt = Runtime::from_env()?;
            let exists = r.store.exists();
            let (socket, uuid) = match StorePaths::admit(&r.store, &rt) {
                Ok((p, _)) => (Some(p.socket), Some(p.store_uuid)),
                Err(_) => (None, None),
            };
            Ok(json!({"resolved": r, "exists": exists, "socket": socket, "store_uuid": uuid}))
        }
        OwnerCmd::Init { loc, journal: _ } => {
            let r = loc.resolve()?;
            if let Some(parent) = r.store.parent() {
                std::fs::create_dir_all(parent).map_err(|e| OwnerError::io(parent, e))?;
            }
            let store = LadybugStore::create_journal(&r.store, &EngineConfig::default())?;
            let uuid = store.store_uuid().to_string();
            drop(store);
            Ok(json!({"store": r.store, "store_uuid": uuid, "how": r.how, "journal": true}))
        }
        OwnerCmd::Start { loc, start } => {
            let store = existing_store(loc)?;
            let mut c = Client::connect(&store, client_opts(owner_cmd, start, "local", None))?;
            Ok(serde_json::to_value(c.status()?).unwrap_or(Value::Null))
        }
        OwnerCmd::Status { loc } => {
            let store = existing_store(loc)?;
            let r = client::status(&store, ClientOptions::new("status"))?;
            Ok(serde_json::to_value(r).unwrap_or(Value::Null))
        }
        OwnerCmd::Stop { loc, wait_ms } => {
            let store = existing_store(loc)?;
            let stopped = client::stop(&store, ClientOptions::new("stop"), ms(*wait_ms))?;
            Ok(json!({"was_running": stopped}))
        }
        OwnerCmd::Reconcile { loc } => {
            let store = existing_store(loc)?;
            let r = owner::reconcile(&store, &Runtime::from_env()?, Duration::from_secs(10))?;
            Ok(serde_json::to_value(r).unwrap_or(Value::Null))
        }
        OwnerCmd::Maintenance {
            loc,
            start,
            action,
            ms: hold,
            offline_hold_ms,
        } => {
            let store = existing_store(loc)?;
            if let Some(h) = offline_hold_ms {
                let rt = Runtime::from_env()?;
                return owner::exclusive_maintenance(&store, &rt, Duration::from_secs(10), |p| {
                    let mut out = std::io::stdout();
                    let _ = writeln!(out, "{}", json!({"maintenance": "held"}));
                    let _ = out.flush();
                    std::thread::sleep(ms(*h));
                    Ok(json!({"offline_hold_ms": h, "store": p.store}))
                });
            }
            if action == "rebuild" {
                let rt = Runtime::from_env()?;
                let r = owner::rebuild_offline(
                    &store,
                    &rt,
                    Duration::from_secs(10),
                    &EngineConfig::default(),
                )?;
                return Ok(serde_json::to_value(r).unwrap_or(Value::Null));
            }
            let action = match action.as_str() {
                "verify" => MaintenanceAction::Verify,
                "hold" => MaintenanceAction::Hold { ms: *hold },
                other => {
                    return Err(OwnerError::Locator(format!(
                        "unknown maintenance action {other}"
                    )));
                }
            };
            let mut c =
                Client::connect(&store, client_opts(owner_cmd, start, "maintenance", None))?;
            c.maintenance(action)
        }
        OwnerCmd::Client {
            loc,
            start,
            replica,
            actor,
            op,
        } => {
            let store = existing_store(loc)?;
            let opts = client_opts(owner_cmd, start, replica, actor.clone());
            let c = Client::connect(&store, opts)?;
            client_op(c, op)
        }
    }
}

fn props_title(title: &Option<String>, i: usize) -> Props {
    let mut p = Props::new();
    if let Some(t) = title {
        let t = if i == 0 {
            t.clone()
        } else {
            format!("{t} #{i}")
        };
        p.insert("title".into(), Value::String(t));
    }
    p
}

fn client_op(c: Client, op: &ClientOp) -> Result<Value> {
    let welcome = c.welcome().clone();
    let owner = json!({"generation": welcome.generation, "pid": welcome.pid});
    match op {
        ClientOp::Status => {
            let mut c = c;
            Ok(json!({"owner": owner, "status": c.status()?}))
        }
        ClientOp::Create {
            ns,
            kind,
            title,
            count,
            request_id,
        } => {
            let ns = Namespace::new(ns.clone());
            let muts: Vec<Mutation> = (0..*count)
                .map(|i| Mutation::create(kind.clone(), props_title(title, i)))
                .collect();
            if let Some(id) = request_id {
                let mut c = c;
                let r = c.run(id, vec![(ns, muts)])?;
                return Ok(json!({"owner": owner, "run": r}));
            }
            let mut s = c.into_session();
            let r = s.try_apply(&ns, muts)?;
            Ok(json!({"owner": owner, "created": r.created}))
        }
        ClientOp::List { ns } => {
            let s = c.into_session();
            let nodes = s
                .nodes_in(&Namespace::new(ns.clone()))
                .map_err(core_to_owner)?;
            let ids: Vec<NodeId> = nodes.iter().map(|n| n.id).collect();
            Ok(json!({"owner": owner, "count": ids.len(), "ids": ids, "nodes": nodes}))
        }
        ClientOp::RequestStatus { id } => {
            let mut c = c;
            Ok(json!({"owner": owner, "status": c.request_status(id)?}))
        }
        ClientOp::Export => {
            let mut c = c;
            Ok(json!({"owner": owner, "export": c.export()?}))
        }
        ClientOp::HoldTxn { ns, ms: hold } => {
            let mut s = c.into_session();
            s.begin().map_err(core_to_owner)?;
            let r = s
                .apply(
                    &Namespace::new(ns.clone()),
                    vec![Mutation::create("task", Props::new())],
                )
                .map_err(core_to_owner)?;
            {
                let mut out = std::io::stdout();
                let _ = writeln!(out, "{}", json!({"txn": "open"}));
                let _ = out.flush();
            }
            std::thread::sleep(ms(*hold));
            let commit = s.commit().map_err(core_to_owner)?;
            Ok(json!({"owner": owner, "created": r.created, "lamport": commit.lamport}))
        }
    }
}

fn core_to_owner(e: pim_core::Error) -> OwnerError {
    let wire = crate::wire::WireError::from_core(&e);
    OwnerError::Remote {
        code: wire.code,
        message: e.to_string(),
        rule: wire.rule,
        detail: None,
    }
}

/// The `pim-owner` executable's entry point (also linked into test-support
/// owner executables of other crates, so they are the same owner build).
pub fn main_entry() -> std::process::ExitCode {
    use clap::Parser;

    #[derive(Debug, Parser)]
    #[command(name = "pim-owner", version, about = "pim per-store owner process")]
    struct Cli {
        #[command(subcommand)]
        cmd: OwnerCmd,
    }

    let cli = Cli::parse();
    // Auto-start uses this very executable, never a PATH lookup.
    let owner = std::env::current_exe()
        .map_err(|e| e.to_string())
        .and_then(|exe| OwnerCommand::new(exe, &["serve"]).map_err(|e| e.to_string()));
    let owner = match owner {
        Ok(o) => o,
        Err(e) => {
            println!(
                "{}",
                json!({"ok": false, "error": {"code": "owner_unavailable", "message": e}})
            );
            return std::process::ExitCode::from(1);
        }
    };
    let out = run(&cli.cmd, &owner);
    // A closed stdout (e.g. a parent that stopped reading) must never turn
    // an orderly owner exit into a panic.
    let _ = writeln!(std::io::stdout(), "{}", out.envelope);
    std::process::ExitCode::from(u8::try_from(out.exit).unwrap_or(1))
}
