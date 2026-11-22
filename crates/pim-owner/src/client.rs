//! Clients: endpoint discovery, identity-checked handshake, deliberate
//! owner auto-start, and [`RemoteSession`] — a [`GraphRead`] +
//! [`Transactional`] session served by the owner.

use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use pim_core::model::{Edge, Node};
use pim_core::{
    AppSpec, ApplyReport, Clock, CommitReport, EdgeId, GraphRead, Mutation, Namespace, NodeId,
    NodeRecord, ReplicaId, SavepointId, Transactional,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::endpoint::Endpoint;
use crate::error::{OwnerError, Result};
use crate::owner::{ProbeState, check_identity, probe};
use crate::paths::{Runtime, StorePaths};
use crate::wire::{
    self, Batch, BeginResult, Hello, MaintenanceAction, MaintenanceStatusResult, OwnerStatus,
    ReadinessAt, Reply, Request, RequestKey, RunResult, StatusResult, Welcome, WireCommit,
    WireHeads, WireMutation, WireRecord,
};

/// Exit code of `serve` when another live owner already holds the store.
pub const EXIT_ALREADY_OWNED: i32 = 3;

/// A deliberately located owner executable (never searched on PATH).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnerCommand {
    /// Absolute path of the executable.
    pub exe: PathBuf,
    /// Arguments selecting its serve entrypoint (`["serve"]` for
    /// `pim-owner`, `["owner", "serve"]` for `pim`).
    pub serve_prefix: Vec<String>,
}

impl OwnerCommand {
    /// Validate an explicit owner executable: absolute, existing regular
    /// file. A bare name is refused (no PATH lookup).
    pub fn new(exe: impl Into<PathBuf>, serve_prefix: &[&str]) -> Result<Self> {
        let exe = exe.into();
        if !exe.is_absolute() {
            return Err(OwnerError::OwnerUnavailable {
                store: PathBuf::new(),
                reason: format!(
                    "owner executable {} must be an absolute path (no PATH lookup)",
                    exe.display()
                ),
            });
        }
        match std::fs::metadata(&exe) {
            Ok(m) if m.is_file() => {}
            _ => {
                return Err(OwnerError::OwnerUnavailable {
                    store: PathBuf::new(),
                    reason: format!("owner executable {} is missing", exe.display()),
                });
            }
        }
        Ok(OwnerCommand {
            exe,
            serve_prefix: serve_prefix.iter().map(|s| s.to_string()).collect(),
        })
    }
}

/// Client options (all waits bounded).
#[derive(Clone, Debug)]
pub struct ClientOptions {
    /// Runtime/state directories (`None` = from the environment).
    pub runtime: Option<Runtime>,
    /// Owner to auto-start when no live owner exists (`None` = never
    /// start one; a missing owner is then `owner_unavailable`).
    pub owner: Option<OwnerCommand>,
    /// Extra arguments for an auto-started `serve` (e.g. idle timeout).
    pub serve_args: Vec<String>,
    /// This session's writer replica.
    pub replica: String,
    /// Default actor for this session's mutations.
    pub actor: Option<String>,
    /// Client label.
    pub client: String,
    /// Overall bound on discovery + startup.
    pub startup_timeout: Duration,
    /// Bound on one handshake.
    pub handshake_timeout: Duration,
    /// Bound on one request/response.
    pub rpc_timeout: Duration,
    /// Bound on waiting for the startup lock in a liveness probe.
    pub lock_wait: Duration,
    /// Bound on response frames.
    pub max_response_bytes: u64,
}

impl ClientOptions {
    /// Defaults with writer replica `replica`.
    pub fn new(replica: impl Into<String>) -> Self {
        ClientOptions {
            runtime: None,
            owner: None,
            serve_args: Vec::new(),
            replica: replica.into(),
            actor: None,
            client: "pim-owner-client".into(),
            startup_timeout: Duration::from_secs(20),
            handshake_timeout: Duration::from_secs(3),
            rpc_timeout: Duration::from_secs(60),
            lock_wait: Duration::from_secs(5),
            max_response_bytes: wire::DEFAULT_MAX_RESPONSE,
        }
    }
}

/// One connection (= one owner-side session) to a store's owner.
#[derive(Debug)]
pub struct Client {
    stream: UnixStream,
    welcome: Welcome,
    paths: StorePaths,
    opts: ClientOptions,
    broken: bool,
}

enum Attempt {
    Connected(Box<Client>),
    /// No endpoint / socket gone / stopping: retry after a probe.
    Retry(OwnerError),
    /// Something answered but not as our owner, or did not answer.
    Suspect(OwnerError),
    /// Definitive refusal.
    Fatal(OwnerError),
}

fn connect_endpoint(paths: &StorePaths, opts: &ClientOptions) -> Attempt {
    let ep = match Endpoint::read(&paths.endpoint) {
        Ok(Some(ep)) => ep,
        Ok(None) => {
            return Attempt::Retry(OwnerError::OwnerUnavailable {
                store: paths.store.clone(),
                reason: "no endpoint".into(),
            });
        }
        Err(e) => return Attempt::Suspect(e),
    };
    if ep.protocol != wire::PROTOCOL_VERSION {
        return Attempt::Suspect(OwnerError::ProtocolMismatch {
            reason: format!(
                "endpoint advertises protocol {}, client speaks {}",
                ep.protocol,
                wire::PROTOCOL_VERSION
            ),
        });
    }
    if ep.store_uuid != paths.store_uuid || ep.canonical != paths.store {
        return Attempt::Suspect(OwnerError::OwnerMismatch {
            store: paths.store.clone(),
            reason: format!(
                "endpoint names store {} at {}",
                ep.store_uuid,
                ep.canonical.display()
            ),
        });
    }
    let mut stream = match UnixStream::connect(&ep.socket) {
        Ok(s) => s,
        Err(e) => {
            return Attempt::Retry(OwnerError::Disconnected(format!(
                "connect {}: {e}",
                ep.socket.display()
            )));
        }
    };
    let _ = stream.set_read_timeout(Some(opts.handshake_timeout));
    let _ = stream.set_write_timeout(Some(opts.handshake_timeout));
    let native = match pim_ladybug::verify_linked() {
        Ok(n) => n,
        Err(e) => return Attempt::Fatal(e.into()),
    };
    let hello = Request::Hello(Hello {
        protocol: wire::PROTOCOL_VERSION,
        store_uuid: paths.store_uuid.clone(),
        canonical: paths.store.display().to_string(),
        generation: Some(ep.generation.clone()),
        native_library_source: native.library_source.clone(),
        native_storage_version: native.storage_version,
        replica: opts.replica.clone(),
        actor: opts.actor.clone(),
        client: opts.client.clone(),
    });
    if let Err(e) = wire::write_frame(&mut stream, &hello) {
        return Attempt::Retry(e);
    }
    let frame = match wire::read_frame(&mut stream, opts.max_response_bytes) {
        Ok(f) => f,
        Err(e @ OwnerError::Timeout(_)) => return Attempt::Suspect(e),
        Err(e) => return Attempt::Retry(e),
    };
    let reply: Reply = match serde_json::from_slice(&frame) {
        Ok(r) => r,
        Err(e) => {
            return Attempt::Suspect(OwnerError::Protocol(format!("malformed welcome: {e}")));
        }
    };
    if !reply.ok {
        let e = OwnerError::from_wire(reply.error.unwrap_or(wire::WireError {
            code: "protocol_error".into(),
            message: "empty error".into(),
            rule: None,
            detail: None,
            outcome: None,
        }));
        return match e {
            OwnerError::Stopping => Attempt::Retry(e),
            OwnerError::Remote { ref code, .. }
                if code == "owner_mismatch" || code == "protocol_mismatch" =>
            {
                Attempt::Suspect(e)
            }
            e => Attempt::Fatal(e),
        };
    }
    let welcome: Welcome = match reply.result.map(serde_json::from_value) {
        Some(Ok(w)) => w,
        _ => return Attempt::Suspect(OwnerError::Protocol("malformed welcome".into())),
    };
    // Verify the owner's claimed identity; a reachable socket is not
    // ownership.
    let bad = if welcome.protocol != wire::PROTOCOL_VERSION {
        Some("protocol")
    } else if welcome.store_uuid != paths.store_uuid {
        Some("store uuid")
    } else if Path::new(&welcome.canonical) != paths.store {
        Some("canonical location")
    } else if welcome.generation != ep.generation {
        Some("generation")
    } else if welcome.native_library_source != native.library_source
        || welcome.native_storage_version != native.storage_version
    {
        Some("native engine")
    } else {
        None
    };
    if let Some(what) = bad {
        return Attempt::Suspect(OwnerError::OwnerMismatch {
            store: paths.store.clone(),
            reason: format!("owner handshake {what} differs from the expected store"),
        });
    }
    let _ = stream.set_read_timeout(Some(opts.rpc_timeout));
    let _ = stream.set_write_timeout(Some(opts.rpc_timeout));
    Attempt::Connected(Box::new(Client {
        stream,
        welcome,
        paths: paths.clone(),
        opts: opts.clone(),
        broken: false,
    }))
}

fn spawn_owner(cmd: &OwnerCommand, paths: &StorePaths, opts: &ClientOptions) -> Result<Child> {
    paths.ensure_owner_dir()?;
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&paths.log)
        .map_err(|e| OwnerError::io(&paths.log, e))?;
    let mut c = Command::new(&cmd.exe);
    c.args(&cmd.serve_prefix)
        .arg("--store-dir")
        .arg(&paths.store)
        .args(&opts.serve_args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(log));
    if let Some(rt) = &opts.runtime {
        c.env("PIM_OWNER_RUNTIME_DIR", &rt.sockets)
            .env("PIM_OWNER_STATE_DIR", &rt.state);
    }
    // The owner outlives this client, so it must not inherit any descriptor
    // beyond stdio. A client spawned concurrently with other children (an
    // OS without atomic pipe2, e.g. macOS) can inherit another child's
    // stdout/stderr pipe before its parent marks it close-on-exec; if the
    // owner kept that pipe open, the unrelated caller would wait for EOF
    // until the owner exits. The bound is computed before fork.
    let fd_limit = inherited_fd_limit();
    // SAFETY: setsid and fcntl are async-signal-safe and the closure does not
    // allocate. setsid detaches the owner from the client's session / process
    // group so client signals don't reach it. Marking (not closing) fds >= 3
    // close-on-exec keeps std's own exec-error pipe working until exec.
    unsafe {
        c.pre_exec(move || {
            libc::setsid();
            for fd in 3..fd_limit {
                let flags = libc::fcntl(fd, libc::F_GETFD);
                if flags >= 0 && flags & libc::FD_CLOEXEC == 0 {
                    libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC);
                }
            }
            Ok(())
        });
    }
    c.spawn().map_err(|e| OwnerError::io(&cmd.exe, e))
}

/// Exclusive upper bound of descriptor numbers a child can inherit: the soft
/// `RLIMIT_NOFILE`, clamped so an unlimited setting stays a bounded loop.
fn inherited_fd_limit() -> libc::c_int {
    const CAP: libc::rlim_t = 1 << 20;
    let mut rl = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: getrlimit writes only into the provided struct.
    let cur = if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut rl) } == 0 {
        rl.rlim_cur
    } else {
        CAP
    };
    cur.clamp(3, CAP) as libc::c_int
}

fn log_tail(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let lines: Vec<&str> = text.lines().rev().take(3).collect();
    lines.into_iter().rev().collect::<Vec<_>>().join(" | ")
}

/// The store refusal a started owner reported before exiting, read from the
/// last line of its log (`pim-owner serve: [<code>] <message>`, written by
/// `pim owner serve`). Only refusals the operator must resolve with a
/// specific command are surfaced by code; anything else stays
/// `owner_unavailable`.
fn serve_refusal(path: &Path) -> Option<OwnerError> {
    let text = std::fs::read_to_string(path).ok()?;
    let rest = text
        .lines()
        .last()?
        .strip_prefix(crate::cli::SERVE_ERROR_PREFIX)?;
    let (code, message) = rest.strip_prefix('[')?.split_once("] ")?;
    (code == "rebuild_required").then(|| OwnerError::Remote {
        code: code.to_string(),
        message: message.to_string(),
        rule: None,
        detail: None,
    })
}

impl Client {
    /// Connect to the live owner of `store`, starting the configured owner
    /// executable if (and only if) no live owner holds the store.
    pub fn connect(store: &Path, opts: ClientOptions) -> Result<Client> {
        let runtime = match &opts.runtime {
            Some(r) => r.clone(),
            None => Runtime::from_env()?,
        };
        let (paths, _) = StorePaths::admit(store, &runtime)?;
        // Copy/move refusals happen before anything is written.
        check_identity(&paths)?;
        let started = Instant::now();
        let deadline = started + opts.startup_timeout;
        let mut child: Option<Child> = None;
        let mut spawns = 0u32;
        let mut last: OwnerError = OwnerError::OwnerUnavailable {
            store: paths.store.clone(),
            reason: "not attempted".into(),
        };
        loop {
            let suspect = match connect_endpoint(&paths, &opts) {
                Attempt::Connected(c) => {
                    if let Some(mut ch) = child.take() {
                        std::thread::spawn(move || {
                            let _ = ch.wait();
                        });
                    }
                    return Ok(*c);
                }
                Attempt::Fatal(e) => return Err(e),
                Attempt::Retry(e) => {
                    last = e;
                    None
                }
                Attempt::Suspect(e) => Some(e),
            };
            if let Some(ch) = child.as_mut()
                && let Ok(Some(status)) = ch.try_wait()
            {
                child = None;
                if status.code() != Some(EXIT_ALREADY_OWNED) {
                    if !status.success()
                        && let Some(refusal) = serve_refusal(&paths.log)
                    {
                        return Err(refusal);
                    }
                    return Err(OwnerError::OwnerUnavailable {
                        store: paths.store.clone(),
                        reason: format!(
                            "started owner exited ({status}): {}",
                            log_tail(&paths.log)
                        ),
                    });
                }
            }
            match probe(&paths, opts.lock_wait)? {
                ProbeState::Held => {
                    if let Some(e) = suspect {
                        // A live holder that answers wrongly or not at all
                        // is an error — never killed or replaced.
                        return Err(match e {
                            OwnerError::Timeout(_) => OwnerError::OwnerUnresponsive {
                                store: paths.store.clone(),
                                pid: Endpoint::read(&paths.endpoint)
                                    .ok()
                                    .flatten()
                                    .map(|e| e.pid),
                                waited_ms: opts.handshake_timeout.as_millis() as u64,
                            },
                            e => e,
                        });
                    }
                }
                ProbeState::Stopped | ProbeState::StaleEndpoint => {
                    if let Some(e) = suspect {
                        last = e;
                    }
                    if child.is_none() {
                        let Some(cmd) = &opts.owner else {
                            return Err(OwnerError::OwnerUnavailable {
                                store: paths.store.clone(),
                                reason: "no live owner and no owner executable configured \
                                         to start one"
                                    .into(),
                            });
                        };
                        if spawns >= 5 {
                            return Err(OwnerError::OwnerUnavailable {
                                store: paths.store.clone(),
                                reason: format!(
                                    "owner did not start after {spawns} attempts: {last}"
                                ),
                            });
                        }
                        spawns += 1;
                        child = Some(spawn_owner(cmd, &paths, &opts)?);
                    }
                }
            }
            if Instant::now() >= deadline {
                if let Some(mut ch) = child.take() {
                    // Our own just-started owner that never became ready:
                    // leave it alone (it may yet serve), but reap later.
                    std::thread::spawn(move || {
                        let _ = ch.wait();
                    });
                }
                return Err(match probe(&paths, opts.lock_wait)? {
                    ProbeState::Held => OwnerError::OwnerUnresponsive {
                        store: paths.store.clone(),
                        pid: Endpoint::read(&paths.endpoint)
                            .ok()
                            .flatten()
                            .map(|e| e.pid),
                        waited_ms: started.elapsed().as_millis() as u64,
                    },
                    _ => OwnerError::OwnerUnavailable {
                        store: paths.store.clone(),
                        reason: format!(
                            "no owner became ready within {} ms: {last}",
                            opts.startup_timeout.as_millis()
                        ),
                    },
                });
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The owner's handshake answer.
    pub fn welcome(&self) -> &Welcome {
        &self.welcome
    }

    /// The store's owner paths.
    pub fn paths(&self) -> &StorePaths {
        &self.paths
    }

    /// Options used for this connection.
    pub fn options(&self) -> &ClientOptions {
        &self.opts
    }

    /// Send one request and wait (bounded) for its reply. A lost reply to
    /// a `commit`/`run` is [`OwnerError::OutcomeUnknown`].
    pub fn call(&mut self, req: &Request) -> Result<Value> {
        if self.broken {
            return Err(OwnerError::Disconnected(
                "connection failed earlier; reconnect".into(),
            ));
        }
        let request_id = match req {
            Request::Run { id, .. } => Some(id.clone()),
            Request::Commit {
                request: Some(k), ..
            } => Some(k.id.clone()),
            _ => None,
        };
        let io = wire::write_frame(&mut self.stream, req)
            .and_then(|_| wire::read_frame(&mut self.stream, self.opts.max_response_bytes));
        let frame = match io {
            Ok(f) => f,
            Err(e) => {
                self.broken = true;
                if req.commits() {
                    return Err(OwnerError::OutcomeUnknown {
                        request_id,
                        cause: e.to_string(),
                    });
                }
                return Err(e);
            }
        };
        let reply: Reply = serde_json::from_slice(&frame)
            .map_err(|e| OwnerError::Protocol(format!("malformed reply: {e}")))?;
        if reply.ok {
            Ok(reply.result.unwrap_or(Value::Null))
        } else {
            Err(OwnerError::from_wire(reply.error.unwrap_or(
                wire::WireError {
                    code: "protocol_error".into(),
                    message: "error reply without error".into(),
                    rule: None,
                    detail: None,
                    outcome: None,
                },
            )))
        }
    }

    fn typed<T: DeserializeOwned>(&mut self, req: &Request) -> Result<T> {
        let v = self.call(req)?;
        serde_json::from_value(v)
            .map_err(|e| OwnerError::Protocol(format!("unexpected reply: {e}")))
    }

    /// Owner status.
    pub fn status(&mut self) -> Result<OwnerStatus> {
        self.typed(&Request::Status)
    }

    /// Request orderly shutdown.
    pub fn shutdown(&mut self) -> Result<()> {
        self.call(&Request::Shutdown).map(|_| ())
    }

    /// Run exclusive maintenance.
    pub fn maintenance(&mut self, action: MaintenanceAction) -> Result<Value> {
        self.call(&Request::Maintenance(action))
    }

    /// Single-shot idempotent command under request id `id`.
    pub fn run(&mut self, id: &str, batches: Vec<(Namespace, Vec<Mutation>)>) -> Result<RunResult> {
        let batches = batches
            .into_iter()
            .map(|(ns, m)| Batch {
                ns,
                mutations: m.into_iter().map(WireMutation::from).collect(),
            })
            .collect();
        self.typed(&Request::Run {
            id: id.to_string(),
            batches,
        })
    }

    /// Status of a request id.
    pub fn request_status(&mut self, id: &str) -> Result<StatusResult> {
        self.typed(&Request::RequestStatus { id: id.to_string() })
    }

    /// Consistent export (`{store_uuid, lamport, events}`).
    pub fn export(&mut self) -> Result<Value> {
        self.call(&Request::Export)
    }

    /// A fresh connection to the same store with the same options
    /// (auto-starting the owner if configured). Used to resolve a lost
    /// reply under the retained command token.
    pub fn reconnect(&self) -> Result<Client> {
        Client::connect(&self.paths.store, self.opts.clone())
    }

    /// The journal head captured at acceptance and the native applied head
    /// read inside one snapshot (`None` when the owner reports none).
    pub fn heads(&mut self) -> Result<Option<WireHeads>> {
        self.typed(&Request::Heads)
    }

    /// Readiness plus the heads it was served at, from one snapshot.
    pub fn readiness_at(
        &mut self,
        q: &pim_core::appspec::readiness::ReadinessQuery,
    ) -> Result<ReadinessAt> {
        self.typed(&Request::ReadinessAt {
            query: Box::new(q.clone()),
        })
    }

    /// Journaled native checkpoint keyed by the client-generated `token`
    /// (acceptance envelope, operation, completion envelope).
    pub fn checkpoint(&mut self, token: &str) -> Result<Value> {
        self.maintenance(MaintenanceAction::Checkpoint {
            token: token.to_string(),
        })
    }

    /// Status of a journaled maintenance token (read-only).
    pub fn maintenance_status(
        &mut self,
        token: &str,
        operation: &str,
    ) -> Result<MaintenanceStatusResult> {
        self.typed(&Request::MaintenanceStatus {
            token: token.to_string(),
            operation: operation.to_string(),
        })
    }

    /// Into a [`RemoteSession`].
    pub fn into_session(self) -> RemoteSession {
        RemoteSession {
            replica: ReplicaId::new(self.opts.replica.clone()),
            journal: self.welcome.journal_authority,
            client: Mutex::new(self),
            in_txn: false,
            bound: None,
            last_token: None,
            unmutated_auto: false,
            calls: std::sync::atomic::AtomicU64::new(0),
        }
    }
}

/// Stop the live owner of `store` (orderly) and wait until its lifetime
/// lock is released. `Ok(false)` if no owner was running.
pub fn stop(store: &Path, mut opts: ClientOptions, wait: Duration) -> Result<bool> {
    opts.owner = None;
    let runtime = match &opts.runtime {
        Some(r) => r.clone(),
        None => Runtime::from_env()?,
    };
    let (paths, _) = StorePaths::admit(store, &runtime)?;
    let mut c = match Client::connect(store, opts.clone()) {
        Ok(c) => c,
        Err(OwnerError::OwnerUnavailable { .. }) => return Ok(false),
        Err(e) => return Err(e),
    };
    c.shutdown()?;
    drop(c);
    let deadline = Instant::now() + wait;
    loop {
        if probe(&paths, opts.lock_wait)? != ProbeState::Held {
            return Ok(true);
        }
        if Instant::now() >= deadline {
            return Err(OwnerError::Timeout(format!(
                "owner of {} still running {} ms after shutdown",
                paths.store.display(),
                wait.as_millis()
            )));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Owner status report (no auto-start).
#[derive(Clone, Debug, Serialize)]
pub struct StatusReport {
    pub store: PathBuf,
    pub store_uuid: String,
    pub state: String,
    pub endpoint: Option<Endpoint>,
    pub owner: Option<OwnerStatus>,
    pub error: Option<String>,
}

/// Inspect a store's owner without starting one.
pub fn status(store: &Path, mut opts: ClientOptions) -> Result<StatusReport> {
    opts.owner = None;
    let runtime = match &opts.runtime {
        Some(r) => r.clone(),
        None => Runtime::from_env()?,
    };
    let (paths, _) = StorePaths::admit(store, &runtime)?;
    let endpoint = Endpoint::read(&paths.endpoint).ok().flatten();
    let state = probe(&paths, opts.lock_wait)?;
    let (state, owner, error) = match state {
        ProbeState::Stopped => ("stopped".to_string(), None, None),
        ProbeState::StaleEndpoint => ("stale_endpoint".to_string(), None, None),
        ProbeState::Held => {
            opts.startup_timeout = opts.handshake_timeout;
            match Client::connect(store, opts).and_then(|mut c| c.status()) {
                Ok(s) => ("running".to_string(), Some(s), None),
                Err(e) => (format!("held_{}", e.code()), None, Some(e.to_string())),
            }
        }
    };
    Ok(StatusReport {
        store: paths.store,
        store_uuid: paths.store_uuid,
        state,
        endpoint,
        owner,
        error,
    })
}

// ---- remote session ----------------------------------------------------------------

/// A session served by the owner: one owner-side [`pim_ladybug::Session`]
/// (own replica/actor/app context) reached over the private socket. Reads
/// are current committed state (or the open transaction's working state);
/// writes go through the owner's admission path.
#[derive(Debug)]
pub struct RemoteSession {
    client: Mutex<Client>,
    replica: ReplicaId,
    in_txn: bool,
    /// The served store is journal-authority.
    journal: bool,
    /// Journal-authority stores: the client-generated command token bound
    /// at `begin` and retained through commit, reconnect and status.
    bound: Option<RequestKey>,
    /// The token of the last command this session committed or tried to
    /// commit (retained for status lookup after an unresolved outcome).
    last_token: Option<RequestKey>,
    /// The open transaction's token was generated by `Transactional::begin`
    /// (not supplied by the caller) and no mutating request has been sent
    /// under it yet: committing it is a read, not a retryable command, so
    /// it is rolled back and publishes nothing (read-only work stays
    /// ephemeral). Keyed requests (`begin_request`) always publish.
    unmutated_auto: bool,
    /// Requests sent by this session (instrumentation).
    calls: std::sync::atomic::AtomicU64,
}

fn ce(e: OwnerError) -> pim_core::Error {
    e.into()
}

impl RemoteSession {
    fn call<T: DeserializeOwned>(&self, req: &Request) -> Result<T> {
        self.calls
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut c = self.client.lock().unwrap_or_else(|p| p.into_inner());
        c.typed(req)
    }

    /// Requests this session has sent to the owner (instrumentation for
    /// the query contracts).
    pub fn request_count(&self) -> u64 {
        self.calls.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// This session's writer replica.
    pub fn replica(&self) -> &ReplicaId {
        &self.replica
    }

    /// Access the underlying client.
    pub fn with_client<T>(&self, f: impl FnOnce(&mut Client) -> T) -> T {
        let mut c = self.client.lock().unwrap_or_else(|p| p.into_inner());
        f(&mut c)
    }

    /// Set the app spec / blocking edge types of this session.
    pub fn set_context(
        &self,
        app: Option<AppSpec>,
        blocking: Option<std::collections::BTreeSet<String>>,
    ) -> Result<()> {
        self.call::<Value>(&Request::SetContext { app, blocking })
            .map(|_| ())
    }

    /// True when the served store is journal-authority.
    pub fn is_journal(&self) -> bool {
        self.journal
    }

    /// The command token bound to the open transaction, if any.
    pub fn bound_token(&self) -> Option<&RequestKey> {
        self.bound.as_ref()
    }

    /// The token of the last command this session committed or tried to
    /// commit. After an unresolved outcome it is the only handle for status
    /// lookup or an exact retry.
    pub fn last_token(&self) -> Option<&RequestKey> {
        self.last_token.as_ref()
    }

    /// A fresh immutable command token (client-generated before the first
    /// mutating request; the digest is a fixed function of the token, so
    /// it never depends on the transaction body).
    pub fn new_token() -> Result<RequestKey> {
        let id = format!("cmd-{}", pim_ladybug::envelope::random_id()?);
        Ok(token_key(&id))
    }

    /// Begin a journal-authority transaction under `key` (an explicit or
    /// retained token). `Replayed` means the command already committed.
    fn begin_bound(&mut self, key: RequestKey) -> Result<BeginResult> {
        let r: BeginResult = self.call(&Request::Begin {
            request: Some(key.clone()),
        })?;
        self.last_token = Some(key.clone());
        if matches!(r, BeginResult::Begun) {
            self.in_txn = true;
            self.bound = Some(key);
        }
        Ok(r)
    }

    /// Commit the bound journal-authority transaction. A lost reply is
    /// resolved under the retained token on a new connection: the replayed
    /// frozen receipt (committed), a typed rejection (certainly not
    /// published: a fresh begin under the same token was admitted after the
    /// writer lock serialized it behind the lost commit), or, if that
    /// resolution itself fails, a typed `authority_outcome_unknown`.
    fn commit_bound(&mut self, outcome: Option<Value>) -> Result<WireCommit> {
        let key = self.bound.take();
        let r = self.call(&Request::Commit {
            request: key.clone(),
            outcome,
        });
        self.in_txn = false;
        match (r, key) {
            (Err(OwnerError::OutcomeUnknown { cause, .. }), Some(key)) => {
                self.resolve_lost_commit(&key, &cause)
            }
            (r, _) => r,
        }
    }

    fn resolve_lost_commit(&mut self, key: &RequestKey, cause: &str) -> Result<WireCommit> {
        use pim_core::authority as a;
        let unknown = |detail: String| {
            OwnerError::Command(Box::new(a::CommandOutcome::AuthorityOutcomeUnknown {
                publication: a::UnknownPublication {
                    journal_id: String::new(),
                    command_id: key.id.clone(),
                    sequence: 0,
                    expected_parent: a::HeadId {
                        sequence: 0,
                        id: String::new(),
                    },
                    candidate: String::new(),
                    stage: "owner-transport".into(),
                    detail,
                },
            }))
        };
        let fresh = {
            let c = self.client.lock().unwrap_or_else(|p| p.into_inner());
            c.reconnect()
        };
        let mut fresh = match fresh {
            Ok(c) => c,
            Err(e) => {
                return Err(unknown(format!(
                    "reply lost ({cause}); reconnect failed: {e}; resolve by request status                      for token {}",
                    key.id
                )));
            }
        };
        let r: Result<BeginResult> = fresh.typed(&Request::Begin {
            request: Some(key.clone()),
        });
        let out = match r {
            Ok(BeginResult::Replayed { receipt }) => Ok(commit_from_receipt(receipt)),
            Ok(BeginResult::Begun) => {
                let _ = fresh.call(&Request::Rollback);
                Err(OwnerError::Command(Box::new(a::CommandOutcome::Rejected {
                    rejection: a::Rejection {
                        reason: a::RejectReason::Preparation,
                        detail: format!(
                            "reply lost ({cause}); token {} is not on the authoritative                              chain after the lost commit was serialized: not published",
                            key.id
                        ),
                    },
                })))
            }
            Err(e) => Err(unknown(format!(
                "reply lost ({cause}); resolution under token {} failed: {e}",
                key.id
            ))),
        };
        *self.client.lock().unwrap_or_else(|p| p.into_inner()) = fresh;
        out
    }

    /// Apply a batch (inside the open transaction, or as its own command).
    pub fn apply(&mut self, ns: &Namespace, muts: Vec<Mutation>) -> pim_core::Result<ApplyReport> {
        self.try_apply(ns, muts).map_err(ce)
    }

    /// [`RemoteSession::apply`] keeping owner-level error codes
    /// (`maintenance`, `owner_stopping`, `commit_unknown`, ...).
    pub fn try_apply(&mut self, ns: &Namespace, muts: Vec<Mutation>) -> Result<ApplyReport> {
        #[derive(serde::Deserialize)]
        struct R {
            created: Vec<NodeId>,
            iotas: usize,
            #[serde(default)]
            commit: Option<WireCommit>,
        }
        if self.in_txn {
            self.unmutated_auto = false;
        }
        if self.journal && !self.in_txn {
            // An implicit command gets its own client-generated token, so a
            // lost reply is resolved exactly-once instead of re-executed.
            match self.begin_bound(Self::new_token()?)? {
                BeginResult::Begun => {}
                BeginResult::Replayed { .. } => {
                    return Err(OwnerError::Protocol(
                        "a freshly generated command token was already committed".into(),
                    ));
                }
            }
            let mut report = match self.try_apply(ns, muts) {
                Ok(r) => r,
                Err(e) => {
                    let _ = self.call::<Value>(&Request::Rollback);
                    self.in_txn = false;
                    self.bound = None;
                    return Err(e);
                }
            };
            report.commit = Some(self.commit_bound(None)?.into());
            return Ok(report);
        }
        let r: R = self.call(&Request::Apply {
            ns: ns.clone(),
            mutations: muts.into_iter().map(WireMutation::from).collect(),
        })?;
        Ok(ApplyReport {
            created: r.created,
            iotas: r.iotas,
            commit: r.commit.map(Into::into),
        })
    }

    /// Predict create ids for the next write.
    pub fn predict_create_ids(
        &self,
        ns: &Namespace,
        muts: &[Mutation],
    ) -> pim_core::Result<Vec<NodeId>> {
        self.call(&Request::PredictCreateIds {
            ns: ns.clone(),
            mutations: muts.iter().cloned().map(WireMutation::from).collect(),
        })
        .map_err(ce)
    }

    /// Begin a transaction keyed by a request id: an already committed
    /// identical request is reported (`Replayed`) and no transaction opens.
    pub fn begin_request(&mut self, key: RequestKey) -> Result<BeginResult> {
        if self.journal {
            return self.begin_bound(key);
        }
        let r: BeginResult = self.call(&Request::Begin { request: Some(key) })?;
        self.in_txn = matches!(r, BeginResult::Begun);
        Ok(r)
    }

    /// Commit, recording a request receipt. A lost acknowledgement is
    /// [`OwnerError::OutcomeUnknown`].
    pub fn commit_request(
        &mut self,
        key: Option<RequestKey>,
        outcome: Option<Value>,
    ) -> Result<WireCommit> {
        if self.journal {
            // The token was bound at begin; a different key is refused by
            // the owner as key substitution (typed rejection).
            if let (Some(k), Some(b)) = (&key, &self.bound)
                && k != b
            {
                let r = self.call(&Request::Commit {
                    request: key,
                    outcome,
                });
                self.in_txn = false;
                self.bound = None;
                return r;
            }
            return self.commit_bound(outcome);
        }
        let r = self.call(&Request::Commit {
            request: key,
            outcome,
        });
        self.in_txn = false;
        r
    }

    /// Status of a request id.
    pub fn request_status(&self, id: &str) -> Result<StatusResult> {
        self.call(&Request::RequestStatus { id: id.to_string() })
    }

    /// Working clock (transaction clock inside one).
    pub fn clock(&self) -> pim_core::Result<Clock> {
        let l: u64 = self.call(&Request::Clock).map_err(ce)?;
        let mut c = Clock::new(self.replica.clone());
        c.observe(l);
        Ok(c)
    }

    /// Committed clock.
    pub fn committed_clock(&self) -> pim_core::Result<Clock> {
        let l: u64 = self.call(&Request::CommittedClock).map_err(ce)?;
        let mut c = Clock::new(self.replica.clone());
        c.observe(l);
        Ok(c)
    }

    /// Namespaces with events.
    pub fn namespaces(&self) -> pim_core::Result<Vec<Namespace>> {
        self.call(&Request::Namespaces).map_err(ce)
    }
}

impl GraphRead for RemoteSession {
    fn node(&self, id: &NodeId) -> pim_core::Result<Option<Node>> {
        self.call(&Request::Node { id: *id }).map_err(ce)
    }

    fn merge_record(&self, id: &NodeId) -> pim_core::Result<Option<NodeRecord>> {
        let r: Option<WireRecord> = self.call(&Request::MergeRecord { id: *id }).map_err(ce)?;
        Ok(r.map(NodeRecord::from))
    }

    fn scan_nodes(
        &self,
        ns: Option<&Namespace>,
        after: Option<&NodeId>,
        limit: usize,
    ) -> pim_core::Result<Vec<Node>> {
        self.call(&Request::Scan {
            ns: ns.cloned(),
            after: after.copied(),
            limit,
        })
        .map_err(ce)
    }

    fn outgoing(&self, id: &NodeId) -> pim_core::Result<Vec<Edge>> {
        self.call(&Request::Outgoing { id: *id }).map_err(ce)
    }

    fn incoming(&self, id: &NodeId) -> pim_core::Result<Vec<Edge>> {
        self.call(&Request::Incoming { id: *id }).map_err(ce)
    }

    fn edge(&self, from: &NodeId, id: &EdgeId) -> pim_core::Result<Option<Edge>> {
        Ok(self.outgoing(from)?.into_iter().find(|e| &e.id == id))
    }

    /// One round trip: the owner evaluates the query in one snapshot.
    fn readiness_view(
        &self,
        q: &pim_core::appspec::readiness::ReadinessQuery,
    ) -> pim_core::Result<pim_core::appspec::readiness::ReadinessView> {
        self.call(&Request::Readiness {
            query: Box::new(q.clone()),
        })
        .map_err(ce)
    }
}

impl Transactional for RemoteSession {
    fn begin(&mut self) -> pim_core::Result<()> {
        if self.journal {
            // Generate and retain the command token before the first
            // mutating request; bound once for the transaction.
            let key = Self::new_token().map_err(ce)?;
            return match self.begin_bound(key).map_err(ce)? {
                BeginResult::Begun => {
                    self.unmutated_auto = true;
                    Ok(())
                }
                BeginResult::Replayed { .. } => Err(pim_core::Error::Internal(
                    "a freshly generated command token was already committed".into(),
                )),
            };
        }
        let r: BeginResult = self.call(&Request::Begin { request: None }).map_err(ce)?;
        self.in_txn = matches!(r, BeginResult::Begun);
        Ok(())
    }

    fn commit(&mut self) -> pim_core::Result<CommitReport> {
        if self.journal && self.unmutated_auto {
            // No mutating request was issued: nothing to publish.
            self.unmutated_auto = false;
            Transactional::rollback(self)?;
            return Ok(CommitReport::default());
        }
        self.unmutated_auto = false;
        let r = self.commit_request(None, None).map_err(ce)?;
        Ok(r.into())
    }

    fn rollback(&mut self) -> pim_core::Result<()> {
        self.unmutated_auto = false;
        let r = self.call::<Value>(&Request::Rollback).map_err(ce);
        self.in_txn = false;
        self.bound = None;
        r.map(|_| ())
    }

    fn in_transaction(&self) -> bool {
        self.in_txn
    }

    fn savepoint(&mut self) -> pim_core::Result<SavepointId> {
        let i: usize = self.call(&Request::Savepoint).map_err(ce)?;
        Ok(SavepointId::new(i))
    }

    fn rollback_to(&mut self, sp: SavepointId) -> pim_core::Result<()> {
        self.call::<Value>(&Request::RollbackTo { sp: sp.index() })
            .map(|_| ())
            .map_err(ce)
    }

    fn release(&mut self, sp: SavepointId) -> pim_core::Result<()> {
        self.call::<Value>(&Request::Release { sp: sp.index() })
            .map(|_| ())
            .map_err(ce)
    }
}

/// The request key of a command token: the digest is a fixed function of
/// the token (independent of the transaction body).
pub fn token_key(id: &str) -> RequestKey {
    RequestKey {
        id: id.to_string(),
        digest: wire::digest(&serde_json::json!({ "command_token": id })),
    }
}

/// The commit report of a replayed frozen receipt.
fn commit_from_receipt(r: wire::WireReceipt) -> WireCommit {
    #[derive(serde::Deserialize, Default)]
    struct Body {
        #[serde(default)]
        iotas: usize,
        #[serde(default)]
        namespaces: Vec<Namespace>,
    }
    let body: Body = serde_json::from_value(r.outcome.clone()).unwrap_or_default();
    WireCommit {
        iotas: r.receipt.as_ref().map_or(body.iotas, |c| c.event_count),
        namespaces: body.namespaces,
        lamport: r.receipt.as_ref().map_or(0, |c| c.clocks.lamport),
        receipt: r.receipt.map(|b| *b),
    }
}

/// Helper for `run` callers: the digest the owner will compute is internal;
/// clients keying explicit transactions supply their own payload digest.
pub fn request_key(id: &str, payload: &Value) -> RequestKey {
    RequestKey {
        id: id.to_string(),
        digest: wire::digest(payload),
    }
}
