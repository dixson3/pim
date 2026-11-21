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
    self, Batch, BeginResult, Hello, MaintenanceAction, OwnerStatus, Reply, Request, RequestKey,
    RunResult, StatusResult, Welcome, WireCommit, WireMutation, WireRecord,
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
    // SAFETY: setsid is async-signal-safe; detaches the owner from the
    // client's session / process group so client signals don't reach it.
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    c.spawn().map_err(|e| OwnerError::io(&cmd.exe, e))
}

fn log_tail(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let lines: Vec<&str> = text.lines().rev().take(3).collect();
    lines.into_iter().rev().collect::<Vec<_>>().join(" | ")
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

    /// Into a [`RemoteSession`].
    pub fn into_session(self) -> RemoteSession {
        RemoteSession {
            replica: ReplicaId::new(self.opts.replica.clone()),
            client: Mutex::new(self),
            in_txn: false,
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
}

fn ce(e: OwnerError) -> pim_core::Error {
    e.into()
}

impl RemoteSession {
    fn call<T: DeserializeOwned>(&self, req: &Request) -> Result<T> {
        let mut c = self.client.lock().unwrap_or_else(|p| p.into_inner());
        c.typed(req)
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
        }
        let r: R = self.call(&Request::Apply {
            ns: ns.clone(),
            mutations: muts.into_iter().map(WireMutation::from).collect(),
        })?;
        Ok(ApplyReport {
            created: r.created,
            iotas: r.iotas,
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
}

impl Transactional for RemoteSession {
    fn begin(&mut self) -> pim_core::Result<()> {
        let r: BeginResult = self.call(&Request::Begin { request: None }).map_err(ce)?;
        self.in_txn = matches!(r, BeginResult::Begun);
        Ok(())
    }

    fn commit(&mut self) -> pim_core::Result<CommitReport> {
        let r = self.commit_request(None, None).map_err(ce)?;
        Ok(r.into())
    }

    fn rollback(&mut self) -> pim_core::Result<()> {
        let r = self.call::<Value>(&Request::Rollback).map_err(ce);
        self.in_txn = false;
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

/// Helper for `run` callers: the digest the owner will compute is internal;
/// clients keying explicit transactions supply their own payload digest.
pub fn request_key(id: &str, payload: &Value) -> RequestKey {
    RequestKey {
        id: id.to_string(),
        digest: wire::digest(payload),
    }
}
