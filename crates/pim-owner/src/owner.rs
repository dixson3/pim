//! The owner process: lifetime ownership of one canonical store, the
//! private socket, per-client sessions, maintenance exclusion, idle exit
//! and orderly shutdown. Also the administrative probes (`status`,
//! `reconcile`, offline exclusive maintenance).

use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use pim_core::{ActorId, GraphRead, Mutation, Namespace, ReplicaId, Transactional};
use pim_ladybug::{EngineConfig, LadybugStore, RequestOutcome, RequestStatus, Session};
use serde::Serialize;
use serde_json::{Value, json};

use crate::endpoint::{self, Claim, Endpoint, now_ms};
use crate::error::{OwnerError, Result};
use crate::lock::FileLock;
use crate::paths::{Runtime, StorePaths};
use crate::wire::{
    self, BeginResult, Hello, MaintenanceAction, MaintenanceStatusResult, OwnerStatus, Polled,
    ReadinessAt, Reply, Request, RequestKey, RunResult, StatusResult, Welcome, WireCommit,
    WireError, WireHeads, WireMutation, WireReceipt, WireRecord,
};

/// Set by the binary's SIGTERM/SIGINT handler: begin orderly shutdown.
pub static SIGNALLED: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_: libc::c_int) {
    SIGNALLED.store(true, Ordering::SeqCst);
}

/// Install SIGTERM/SIGINT handlers that request orderly shutdown.
pub fn install_signal_handlers() {
    // SAFETY: the handler only stores to an atomic (async-signal-safe).
    unsafe {
        libc::signal(libc::SIGTERM, on_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGINT, on_signal as *const () as libc::sighandler_t);
    }
}

/// Owner configuration (all waits bounded).
#[derive(Clone, Debug)]
pub struct OwnerConfig {
    /// Store directory (any alias; canonicalized by admission).
    pub store: PathBuf,
    /// Runtime/state directories (`None` = from the environment).
    pub runtime: Option<Runtime>,
    /// Native resource bounds of the one Database object.
    pub engine: EngineConfig,
    /// Maximum concurrent client connections (= native connections).
    pub max_connections: usize,
    /// Request frame bound.
    pub max_message_bytes: u64,
    /// Bound on waiting for the store's writer lock (the write queue).
    pub writer_timeout: Duration,
    /// Bound on waiting for the startup lock.
    pub startup_lock_timeout: Duration,
    /// Exit after this long without connections (`None` = never).
    pub idle_timeout: Option<Duration>,
    /// Close a connection idle (outside a transaction) this long.
    pub client_idle_timeout: Duration,
    /// Roll back and close a transaction idle this long.
    pub txn_idle_timeout: Duration,
    /// Bound on draining active transactions at shutdown.
    pub shutdown_drain: Duration,
    /// Bound on waiting for maintenance to admit / finish.
    pub maintenance_wait: Duration,
    /// Bound on the handshake and on completing a started frame.
    pub handshake_timeout: Duration,
}

impl OwnerConfig {
    /// Defaults for `store`.
    pub fn new(store: impl Into<PathBuf>) -> Self {
        OwnerConfig {
            store: store.into(),
            runtime: None,
            engine: EngineConfig::default(),
            max_connections: 64,
            max_message_bytes: wire::DEFAULT_MAX_MESSAGE,
            writer_timeout: Duration::from_secs(10),
            startup_lock_timeout: Duration::from_secs(10),
            idle_timeout: Some(Duration::from_secs(300)),
            client_idle_timeout: Duration::from_secs(600),
            txn_idle_timeout: Duration::from_secs(30),
            shutdown_drain: Duration::from_secs(10),
            maintenance_wait: Duration::from_secs(10),
            handshake_timeout: Duration::from_secs(5),
        }
    }
}

/// Why `serve` returned.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ServeOutcome {
    /// Orderly shutdown (request or signal).
    Stopped,
    /// No connections for the idle timeout.
    IdleExit,
}

// ---- identity / relocation ------------------------------------------------------

/// Refuse a store whose physical identity is bound to another location
/// (copy or move). Read-only: never modifies the store or the claim.
pub fn check_identity(paths: &StorePaths) -> Result<()> {
    let mut recorded: Option<PathBuf> = None;
    // Only a record of THIS physical identity at another location means a
    // copy or move. An endpoint naming a different store is a wrong
    // endpoint: the handshake refuses it while a live owner holds this
    // store, and the next owner replaces it once the lock proves it stale.
    if let Ok(Some(ep)) = Endpoint::read(&paths.endpoint)
        && ep.store_uuid == paths.store_uuid
        && ep.canonical != paths.store
    {
        recorded = Some(ep.canonical);
    }
    if recorded.is_none()
        && let Some(c) = Claim::read(&paths.claim)?
        && c.canonical != paths.store
    {
        recorded = Some(c.canonical);
    }
    match recorded {
        None => Ok(()),
        Some(other) => Err(classify_relocation(paths, other)),
    }
}

fn holds_same_identity(other: &Path, uuid: &str) -> bool {
    crate::paths::admit_store(other)
        .map(|a| a.store_uuid() == uuid)
        .unwrap_or(false)
}

fn classify_relocation(paths: &StorePaths, other: PathBuf) -> OwnerError {
    if holds_same_identity(&other, &paths.store_uuid) {
        OwnerError::DuplicateIdentity {
            store: paths.store.clone(),
            original: other,
            store_uuid: paths.store_uuid.clone(),
        }
    } else {
        OwnerError::StoreRelocated {
            store: paths.store.clone(),
            store_uuid: paths.store_uuid.clone(),
            recorded: other,
        }
    }
}

/// Result of [`reconcile`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReconcileReport {
    pub store: PathBuf,
    pub store_uuid: String,
    pub previous: Option<PathBuf>,
    pub removed_stale_endpoint: bool,
    pub changed: bool,
}

/// Explicit, safe reconciliation of a **moved** store: after proving no
/// live owner holds it, drop the stale endpoint and rebind the identity
/// claim to the new canonical location. The store's identity and database
/// are not modified. A copy (the recorded location still holds the same
/// identity) is refused.
pub fn reconcile(store: &Path, runtime: &Runtime, lock_wait: Duration) -> Result<ReconcileReport> {
    let (paths, _) = StorePaths::admit(store, runtime)?;
    let claim = Claim::read(&paths.claim)?;
    let ep = Endpoint::read(&paths.endpoint).ok().flatten();
    let previous = claim
        .as_ref()
        .map(|c| c.canonical.clone())
        .filter(|c| c != &paths.store)
        .or_else(|| {
            ep.as_ref()
                .map(|e| e.canonical.clone())
                .filter(|c| c != &paths.store)
        });
    if let Some(prev) = &previous {
        if holds_same_identity(prev, &paths.store_uuid) {
            return Err(OwnerError::DuplicateIdentity {
                store: paths.store.clone(),
                original: prev.clone(),
                store_uuid: paths.store_uuid.clone(),
            });
        }
        // Probe (never hold) the old location's lifetime lock if it still
        // exists, before taking this store's locks (lock ordering).
        let old_lock = prev.join(crate::paths::OWNER_DIR).join("lifetime.lock");
        if crate::lock::is_held(&old_lock)? {
            return Err(OwnerError::AlreadyOwned {
                store: prev.clone(),
                pid: None,
            });
        }
    }
    paths.ensure_owner_dir()?;
    let _startup = FileLock::acquire(&paths.startup_lock, lock_wait, "owner startup lock")?;
    let Some(_life) = FileLock::try_exclusive(&paths.lifetime_lock)? else {
        return Err(OwnerError::AlreadyOwned {
            store: paths.store.clone(),
            pid: ep.map(|e| e.pid),
        });
    };
    let stale = paths.endpoint.exists();
    endpoint::remove_if_present(&paths.endpoint)?;
    let changed = previous.is_some() || claim.is_none();
    Claim {
        format: endpoint::CLAIM_FORMAT.into(),
        store_uuid: paths.store_uuid.clone(),
        canonical: paths.store.clone(),
        claimed_at_ms: now_ms(),
    }
    .write(&paths.claim)?;
    Ok(ReconcileReport {
        store: paths.store,
        store_uuid: paths.store_uuid,
        previous,
        removed_stale_endpoint: stale,
        changed,
    })
}

/// Answer to a rebuild requested through a running owner: the rebuild
/// replaces the native directory, so it only runs offline.
pub const REBUILD_IS_OFFLINE: &str = "the native graph of a store is rebuilt offline, not through \
     a running owner: stop the owner (`pim owner stop`) and run `pim owner maintenance --action \
     rebuild` for this store";

/// Result of [`rebuild_offline`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OfflineRebuildReport {
    /// Canonical store directory.
    pub store: PathBuf,
    /// Always `"rebuild"`.
    pub action: &'static str,
    /// Journal head the rebuilt native graph is applied at.
    pub head: pim_core::authority::HeadId,
    /// Commands replayed from the journal (genesis excluded).
    pub commands: usize,
    /// Events replayed.
    pub events: usize,
    /// Records written.
    pub records: usize,
    /// Where the replaced native directory was preserved (`None` when the
    /// store had none).
    pub preserved: Option<PathBuf>,
    /// Older preserved native directories removed by retention.
    pub pruned: Vec<PathBuf>,
    /// Bytes held under `native-evidence/` afterwards.
    pub evidence_bytes: u64,
    /// The command journal is never written by a rebuild.
    pub journal_modified: bool,
}

/// Offline rebuild of a journal-authority store's native graph from its
/// command journal (ADR 0001): replay into an isolated candidate, compare
/// with an independent fold, then replace `native/`. Runs under the owner
/// locks ([`exclusive_maintenance`]), so it is refused with `already_owned`
/// while an owner runs. Works when `native/` is missing or damaged; refuses
/// (changing nothing) when the previous native state shows history the
/// journal lacks. The journal is not modified.
pub fn rebuild_offline(
    store: &Path,
    runtime: &Runtime,
    lock_wait: Duration,
    engine: &pim_ladybug::EngineConfig,
) -> Result<OfflineRebuildReport> {
    exclusive_maintenance(store, runtime, lock_wait, |paths| {
        let r = LadybugStore::rebuild_native(&paths.store, engine)?;
        Ok(OfflineRebuildReport {
            store: paths.store.clone(),
            action: "rebuild",
            head: r.head,
            commands: r.commands,
            events: r.events,
            records: r.records,
            preserved: r.preserved,
            pruned: r.pruned,
            evidence_bytes: r.evidence_bytes,
            journal_modified: false,
        })
    })
}

/// Offline exclusive maintenance: hold the startup and lifetime locks (so
/// no owner can start or run) while `f` runs on the store directory —
/// the mode used for restore/replacement. Refused while a live owner runs.
pub fn exclusive_maintenance<T>(
    store: &Path,
    runtime: &Runtime,
    lock_wait: Duration,
    f: impl FnOnce(&StorePaths) -> Result<T>,
) -> Result<T> {
    let (paths, _) = StorePaths::admit(store, runtime)?;
    check_identity(&paths)?;
    paths.ensure_owner_dir()?;
    let _startup = FileLock::acquire(&paths.startup_lock, lock_wait, "owner startup lock")?;
    let Some(_life) = FileLock::try_exclusive(&paths.lifetime_lock)? else {
        return Err(OwnerError::AlreadyOwned {
            store: paths.store.clone(),
            pid: Endpoint::read(&paths.endpoint)
                .ok()
                .flatten()
                .map(|e| e.pid),
        });
    };
    f(&paths)
}

// ---- probe / status -------------------------------------------------------------

/// What a probe found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProbeState {
    /// No lifetime-lock holder.
    Stopped,
    /// No holder, but an endpoint record was left behind.
    StaleEndpoint,
    /// A live holder exists.
    Held,
}

/// Probe liveness under the startup lock (bounded): `Held` iff the
/// lifetime lock is held by a live process.
pub fn probe(paths: &StorePaths, lock_wait: Duration) -> Result<ProbeState> {
    if !paths.owner_dir.exists() {
        return Ok(ProbeState::Stopped);
    }
    let Some(_startup) = FileLock::exclusive_within(&paths.startup_lock, lock_wait)? else {
        // A startup is in progress (or wedged): someone holds the startup
        // lock. Report as held; callers retry within their own deadline.
        return Ok(ProbeState::Held);
    };
    if crate::lock::is_held(&paths.lifetime_lock)? {
        return Ok(ProbeState::Held);
    }
    Ok(if paths.endpoint.exists() {
        ProbeState::StaleEndpoint
    } else {
        ProbeState::Stopped
    })
}

// ---- gate ---------------------------------------------------------------------------

#[derive(Default)]
struct GateState {
    txns: usize,
    inflight: usize,
    maintenance: bool,
    stopping: bool,
}

#[derive(Default)]
struct Gate {
    st: Mutex<GateState>,
    cv: Condvar,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Work {
    Txn,
    Request,
}

impl Gate {
    fn lock(&self) -> std::sync::MutexGuard<'_, GateState> {
        self.st.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Admit a transaction or a request (bounded wait while maintenance
    /// holds the store).
    fn enter(&self, w: Work, wait: Duration, allow_stopping: bool) -> Result<()> {
        let deadline = Instant::now() + wait;
        let mut st = self.lock();
        while st.maintenance {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(OwnerError::Maintenance(format!(
                    "the store is in exclusive maintenance (waited {} ms)",
                    wait.as_millis()
                )));
            }
            st = self
                .cv
                .wait_timeout(st, left)
                .unwrap_or_else(|p| p.into_inner())
                .0;
        }
        if st.stopping && !allow_stopping {
            return Err(OwnerError::Stopping);
        }
        match w {
            Work::Txn => st.txns += 1,
            Work::Request => st.inflight += 1,
        }
        Ok(())
    }

    fn leave(&self, w: Work) {
        let mut st = self.lock();
        match w {
            Work::Txn => st.txns = st.txns.saturating_sub(1),
            Work::Request => st.inflight = st.inflight.saturating_sub(1),
        }
        self.cv.notify_all();
    }

    /// Exclusive maintenance: block new work, wait (bounded) for active
    /// transactions and requests to finish.
    fn maintenance(&self, wait: Duration) -> Result<MaintGuard<'_>> {
        let deadline = Instant::now() + wait;
        let mut st = self.lock();
        while st.maintenance {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(OwnerError::Maintenance(
                    "another maintenance is running".into(),
                ));
            }
            st = self
                .cv
                .wait_timeout(st, left)
                .unwrap_or_else(|p| p.into_inner())
                .0;
        }
        if st.stopping {
            return Err(OwnerError::Stopping);
        }
        st.maintenance = true;
        while st.txns > 0 || st.inflight > 0 {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                st.maintenance = false;
                self.cv.notify_all();
                return Err(OwnerError::Maintenance(format!(
                    "{} active transaction(s) / {} request(s) did not finish within {} ms",
                    st.txns,
                    st.inflight,
                    wait.as_millis()
                )));
            }
            st = self
                .cv
                .wait_timeout(st, left)
                .unwrap_or_else(|p| p.into_inner())
                .0;
        }
        Ok(MaintGuard(self))
    }

    fn stop(&self) {
        self.lock().stopping = true;
        self.cv.notify_all();
    }

    fn quiet(&self) -> bool {
        let st = self.lock();
        st.txns == 0 && st.inflight == 0 && !st.maintenance
    }
}

struct MaintGuard<'g>(&'g Gate);

impl Drop for MaintGuard<'_> {
    fn drop(&mut self) {
        let mut st = self.0.lock();
        st.maintenance = false;
        self.0.cv.notify_all();
    }
}

// ---- shared owner state ------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OwnerFault {
    ExitBeforeCommit,
    ExitAfterCommit,
}

struct Shared {
    cfg: OwnerConfig,
    store: LadybugStore,
    endpoint: Endpoint,
    gate: Gate,
    connections: AtomicUsize,
    stop_requested: AtomicBool,
    closing: AtomicBool,
    last_activity: Mutex<Instant>,
    started: Instant,
    fault: Option<OwnerFault>,
}

impl Shared {
    fn touch(&self) {
        *self.last_activity.lock().unwrap_or_else(|p| p.into_inner()) = Instant::now();
    }

    fn idle_for(&self) -> Duration {
        self.last_activity
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .elapsed()
    }

    fn status(&self) -> OwnerStatus {
        let st = self.gate.lock();
        OwnerStatus {
            store_uuid: self.endpoint.store_uuid.clone(),
            canonical: self.endpoint.canonical.display().to_string(),
            generation: self.endpoint.generation.clone(),
            pid: self.endpoint.pid,
            protocol: wire::PROTOCOL_VERSION,
            native_library_source: self.endpoint.native_library_source.clone(),
            native_storage_version: self.endpoint.native_storage_version,
            connections: self.connections.load(Ordering::SeqCst),
            max_connections: self.cfg.max_connections,
            active_transactions: st.txns,
            inflight_requests: st.inflight,
            maintenance: st.maintenance,
            stopping: st.stopping,
            uptime_ms: self.started.elapsed().as_millis() as u64,
            idle_timeout_ms: self.cfg.idle_timeout.map(|d| d.as_millis() as u64),
            committed_lamport: self.store.committed_lamport().unwrap_or(0),
            max_rss_bytes: max_rss_bytes(),
        }
    }

    #[allow(unused_variables)]
    fn fault_point(&self, f: OwnerFault) {
        if self.fault == Some(f) {
            let code = match f {
                OwnerFault::ExitBeforeCommit => 86,
                OwnerFault::ExitAfterCommit => 87,
            };
            eprintln!("pim-owner: injected fault {f:?}: exiting {code}");
            // Abrupt death: no cleanup, locks released by the kernel.
            unsafe { libc::_exit(code) };
        }
    }
}

/// Peak resident set size of this process.
pub fn max_rss_bytes() -> Option<u64> {
    // SAFETY: getrusage writes into a zeroed struct.
    let mut ru: libc::rusage = unsafe { std::mem::zeroed() };
    if unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut ru) } != 0 {
        return None;
    }
    let v = ru.ru_maxrss as u64;
    Some(if cfg!(target_os = "macos") {
        v
    } else {
        v * 1024
    })
}

fn peer_uid(stream: &UnixStream) -> std::io::Result<u32> {
    let fd = stream.as_raw_fd();
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
    {
        let mut uid: libc::uid_t = 0;
        let mut gid: libc::gid_t = 0;
        // SAFETY: valid fd and out-pointers.
        if unsafe { libc::getpeereid(fd, &mut uid, &mut gid) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(uid)
    }
    #[cfg(target_os = "linux")]
    {
        let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
        let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
        // SAFETY: valid fd and out-pointers of the right size.
        let rc = unsafe {
            libc::getsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_PEERCRED,
                &mut cred as *mut _ as *mut libc::c_void,
                &mut len,
            )
        };
        if rc != 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(cred.uid)
    }
    #[cfg(not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "linux"
    )))]
    {
        let _ = fd;
        Err(std::io::Error::other(
            "peer credentials unsupported on this platform",
        ))
    }
}

// ---- serve ----------------------------------------------------------------------------

fn random_generation() -> Result<String> {
    Ok(pim_ladybug::envelope::random_id()?)
}

#[cfg(feature = "fault-injection")]
fn read_fault_env() -> (Option<OwnerFault>, Option<pim_ladybug::Fault>) {
    match std::env::var("PIM_OWNER_FAULT").as_deref() {
        Ok("exit-before-commit") => (Some(OwnerFault::ExitBeforeCommit), None),
        Ok("exit-after-commit") => (Some(OwnerFault::ExitAfterCommit), None),
        Ok("hang-before-commit") => (None, Some(pim_ladybug::Fault::HangBeforeCommit)),
        Ok("hang-after-commit") => (None, Some(pim_ladybug::Fault::HangAfterCommit)),
        Ok("lost-ack") => (None, Some(pim_ladybug::Fault::LostCommitAck)),
        Ok("native-after-writes") => (None, Some(pim_ladybug::Fault::NativeStatementAfterWrites)),
        _ => (None, None),
    }
}

#[cfg(not(feature = "fault-injection"))]
fn read_fault_env() -> (Option<OwnerFault>, Option<()>) {
    (None, None)
}

/// Become the owner of `cfg.store` and serve until orderly shutdown or idle
/// exit. `on_ready` runs once the endpoint is published (after the startup
/// lock is released). Fails with [`OwnerError::AlreadyOwned`] if a live
/// owner holds the store.
pub fn serve(cfg: OwnerConfig, on_ready: impl FnOnce(&Endpoint)) -> Result<ServeOutcome> {
    let runtime = match &cfg.runtime {
        Some(r) => r.clone(),
        None => Runtime::from_env()?,
    };
    let (paths, _) = StorePaths::admit(&cfg.store, &runtime)?;
    // Identity checks happen before the first write into the store.
    check_identity(&paths)?;
    paths.ensure_owner_dir()?;
    let startup = FileLock::acquire(
        &paths.startup_lock,
        cfg.startup_lock_timeout,
        "owner startup lock",
    )?;
    let Some(lifetime) = FileLock::try_exclusive(&paths.lifetime_lock)? else {
        return Err(OwnerError::AlreadyOwned {
            store: paths.store.clone(),
            pid: Endpoint::read(&paths.endpoint)
                .ok()
                .flatten()
                .map(|e| e.pid),
        });
    };
    // We hold the lifetime lock: no live holder exists, so any endpoint or
    // socket left behind is stale and may be removed.
    check_identity(&paths)?;
    endpoint::remove_if_present(&paths.endpoint)?;
    endpoint::remove_if_present(&paths.socket)?;

    let store = LadybugStore::open_journal(&paths.store, &cfg.engine)?;
    store.set_writer_timeout(cfg.writer_timeout);
    let (fault, store_fault) = read_fault_env();
    #[cfg(feature = "fault-injection")]
    if store_fault.is_some() {
        store.inject_fault(store_fault);
    }
    #[cfg(not(feature = "fault-injection"))]
    let _ = store_fault;

    let listener =
        UnixListener::bind(&paths.socket).map_err(|e| OwnerError::io(&paths.socket, e))?;
    std::fs::set_permissions(&paths.socket, std::fs::Permissions::from_mode(0o600))
        .map_err(|e| OwnerError::io(&paths.socket, e))?;
    let ident = store.identity().clone();
    let ep = Endpoint {
        format: endpoint::ENDPOINT_FORMAT.into(),
        protocol: wire::PROTOCOL_VERSION,
        store_uuid: paths.store_uuid.clone(),
        canonical: paths.store.clone(),
        generation: random_generation()?,
        pid: std::process::id(),
        socket: paths.socket.clone(),
        native_library_source: ident.library_source.clone(),
        native_storage_version: ident.storage_version,
        started_at_ms: now_ms(),
    };
    ep.write(&paths.endpoint)?;
    Claim {
        format: endpoint::CLAIM_FORMAT.into(),
        store_uuid: paths.store_uuid.clone(),
        canonical: paths.store.clone(),
        claimed_at_ms: now_ms(),
    }
    .write(&paths.claim)?;
    drop(startup);
    on_ready(&ep);

    let shared = Shared {
        cfg,
        store,
        endpoint: ep,
        gate: Gate::default(),
        connections: AtomicUsize::new(0),
        stop_requested: AtomicBool::new(false),
        closing: AtomicBool::new(false),
        last_activity: Mutex::new(Instant::now()),
        started: Instant::now(),
        fault,
    };
    let outcome = accept_loop(&shared, &listener)?;

    // Orderly close: no handler threads remain (scope joined them).
    drop(listener);
    let _ = shared.store.checkpoint();
    // Remove the endpoint only if it is still ours.
    if let Ok(Some(cur)) = Endpoint::read(&paths.endpoint)
        && cur.generation == shared.endpoint.generation
    {
        let _ = endpoint::remove_if_present(&paths.endpoint);
    }
    let _ = endpoint::remove_if_present(&paths.socket);
    drop(shared);
    drop(lifetime);
    Ok(outcome)
}

fn accept_loop(shared: &Shared, listener: &UnixListener) -> Result<ServeOutcome> {
    listener
        .set_nonblocking(true)
        .map_err(|e| OwnerError::io(&shared.endpoint.socket, e))?;
    let mut outcome = ServeOutcome::Stopped;
    std::thread::scope(|s| {
        let mut stop_at: Option<Instant> = None;
        loop {
            let stop =
                SIGNALLED.load(Ordering::SeqCst) || shared.stop_requested.load(Ordering::SeqCst);
            if stop && stop_at.is_none() {
                shared.gate.stop();
                stop_at = Some(Instant::now());
            }
            if let Some(t) = stop_at
                && (shared.gate.quiet() || t.elapsed() > shared.cfg.shutdown_drain)
            {
                outcome = ServeOutcome::Stopped;
                break;
            }
            match listener.accept() {
                Ok((stream, _)) => {
                    shared.touch();
                    if peer_uid(&stream).ok() != Some(unsafe { libc::geteuid() }) {
                        // OS-user access control: refuse other users.
                        continue;
                    }
                    let _ = stream.set_nonblocking(false);
                    let n = shared.connections.fetch_add(1, Ordering::SeqCst);
                    if n >= shared.cfg.max_connections {
                        shared.connections.fetch_sub(1, Ordering::SeqCst);
                        let mut stream = stream;
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
                        let _ = wire::write_frame(
                            &mut stream,
                            &Reply::err(WireError::from_owner(&OwnerError::Busy(format!(
                                "connection limit {} reached",
                                shared.cfg.max_connections
                            )))),
                        );
                        continue;
                    }
                    s.spawn(move || {
                        handle_connection(shared, stream);
                        shared.connections.fetch_sub(1, Ordering::SeqCst);
                        shared.touch();
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(_) => std::thread::sleep(Duration::from_millis(10)),
            }
            if stop_at.is_none()
                && let Some(idle) = shared.cfg.idle_timeout
                && shared.connections.load(Ordering::SeqCst) == 0
                && shared.gate.quiet()
                && shared.idle_for() >= idle
            {
                shared.gate.stop();
                outcome = ServeOutcome::IdleExit;
                break;
            }
        }
        shared.closing.store(true, Ordering::SeqCst);
    });
    Ok(outcome)
}

// ---- connection handling ---------------------------------------------------------------

struct Conn<'a> {
    shared: &'a Shared,
    session: Session<'a>,
    actor: Option<ActorId>,
    in_txn: bool,
    /// Journal-authority stores: the command token bound at `begin`
    /// (immutable for the transaction; a different key at `commit` is a
    /// typed key-substitution rejection).
    bound: Option<RequestKey>,
}

/// Deterministic identity of the journaled native checkpoint.
fn checkpoint_spec(token: &str) -> pim_ladybug::MaintenanceSpec {
    pim_ladybug::MaintenanceSpec {
        token: token.to_string(),
        operation: "checkpoint".into(),
        target: "native".into(),
        version: 1,
    }
}

fn rejected(reason: pim_core::authority::RejectReason, detail: String) -> WireError {
    WireError::from_core(&pim_core::Error::CommandOutcome(Box::new(
        pim_core::authority::CommandOutcome::Rejected {
            rejection: pim_core::authority::Rejection { reason, detail },
        },
    )))
}

impl Drop for Conn<'_> {
    fn drop(&mut self) {
        if self.in_txn {
            let _ = self.session.rollback();
            self.shared.gate.leave(Work::Txn);
        }
    }
}

fn send(stream: &mut UnixStream, reply: &Reply) -> bool {
    wire::write_frame(stream, reply).is_ok()
}

fn handshake(shared: &Shared, stream: &mut UnixStream) -> Option<Hello> {
    let deadline = Instant::now() + shared.cfg.handshake_timeout;
    let frame = loop {
        match wire::read_frame_polled(
            stream,
            shared.cfg.max_message_bytes,
            shared.cfg.handshake_timeout,
        ) {
            Ok(Polled::Frame(f)) => break f,
            Ok(Polled::Idle) if Instant::now() < deadline => continue,
            Ok(_) => return None,
            Err(e) => {
                send(stream, &Reply::err(WireError::from_owner(&e)));
                return None;
            }
        }
    };
    let hello = match serde_json::from_slice::<Request>(&frame) {
        Ok(Request::Hello(h)) => h,
        Ok(_) => {
            send(
                stream,
                &Reply::err(WireError::from_owner(&OwnerError::Protocol(
                    "the first request must be hello".into(),
                ))),
            );
            return None;
        }
        Err(e) => {
            send(
                stream,
                &Reply::err(WireError::from_owner(&OwnerError::Protocol(format!(
                    "malformed hello: {e}"
                )))),
            );
            return None;
        }
    };
    let ep = &shared.endpoint;
    let mismatch = |reason: String| OwnerError::OwnerMismatch {
        store: ep.canonical.clone(),
        reason,
    };
    let refusal = if hello.protocol != wire::PROTOCOL_VERSION {
        Some(OwnerError::ProtocolMismatch {
            reason: format!(
                "client speaks protocol {}, owner speaks {}",
                hello.protocol,
                wire::PROTOCOL_VERSION
            ),
        })
    } else if hello.store_uuid != ep.store_uuid {
        Some(mismatch(format!(
            "client expects store {}, this owner serves {}",
            hello.store_uuid, ep.store_uuid
        )))
    } else if Path::new(&hello.canonical) != ep.canonical {
        Some(mismatch(format!(
            "client expects location {}, this owner serves {}",
            hello.canonical,
            ep.canonical.display()
        )))
    } else if hello
        .generation
        .as_ref()
        .is_some_and(|g| g != &ep.generation)
    {
        Some(mismatch(format!(
            "client expects owner generation {:?}, this owner is {}",
            hello.generation, ep.generation
        )))
    } else if hello.native_library_source != ep.native_library_source
        || hello.native_storage_version != ep.native_storage_version
    {
        Some(mismatch(format!(
            "client engine {} (storage {}) != owner engine {} (storage {})",
            hello.native_library_source,
            hello.native_storage_version,
            ep.native_library_source,
            ep.native_storage_version
        )))
    } else if shared.gate.lock().stopping {
        Some(OwnerError::Stopping)
    } else {
        None
    };
    if let Some(e) = refusal {
        send(stream, &Reply::err(WireError::from_owner(&e)));
        return None;
    }
    let welcome = Welcome {
        protocol: wire::PROTOCOL_VERSION,
        store_uuid: ep.store_uuid.clone(),
        canonical: ep.canonical.display().to_string(),
        generation: ep.generation.clone(),
        pid: ep.pid,
        native_library_source: ep.native_library_source.clone(),
        native_storage_version: ep.native_storage_version,
        max_message_bytes: shared.cfg.max_message_bytes,
        max_connections: shared.cfg.max_connections,
        journal_authority: true,
    };
    if !send(
        stream,
        &Reply::ok(serde_json::to_value(welcome).unwrap_or(Value::Null)),
    ) {
        return None;
    }
    Some(hello)
}

fn handle_connection(shared: &Shared, mut stream: UnixStream) {
    let tick = Duration::from_millis(100);
    let _ = stream.set_read_timeout(Some(tick));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let Some(hello) = handshake(shared, &mut stream) else {
        return;
    };
    let session = match shared.store.session(ReplicaId::new(hello.replica.clone())) {
        Ok(s) => s,
        Err(e) => {
            send(&mut stream, &Reply::err(WireError::from_store(&e)));
            return;
        }
    };
    let mut conn = Conn {
        shared,
        session,
        actor: hello.actor.clone().map(ActorId::from),
        in_txn: false,
        bound: None,
    };
    let mut last = Instant::now();
    loop {
        let polled = wire::read_frame_polled(
            &mut stream,
            shared.cfg.max_message_bytes,
            shared.cfg.handshake_timeout,
        );
        let frame = match polled {
            Ok(Polled::Frame(f)) => f,
            Ok(Polled::Closed) => return,
            Ok(Polled::Idle) => {
                if shared.closing.load(Ordering::SeqCst) {
                    return;
                }
                let idle = last.elapsed();
                if conn.in_txn {
                    if idle > shared.cfg.txn_idle_timeout {
                        // Bounded: an abandoned transaction is rolled back
                        // (Conn::drop) and its writer lock released.
                        return;
                    }
                } else if idle > shared.cfg.client_idle_timeout || shared.gate.lock().stopping {
                    return;
                }
                continue;
            }
            Err(e) => {
                send(&mut stream, &Reply::err(WireError::from_owner(&e)));
                return;
            }
        };
        shared.touch();
        let req: Request = match serde_json::from_slice(&frame) {
            Ok(r) => r,
            Err(e) => {
                send(
                    &mut stream,
                    &Reply::err(WireError::from_owner(&OwnerError::Protocol(format!(
                        "malformed request: {e}"
                    )))),
                );
                return;
            }
        };
        let (reply, close) = conn.dispatch(req);
        if !send(&mut stream, &reply) || close {
            return;
        }
        last = Instant::now();
    }
}

fn store_err(e: pim_ladybug::Error) -> WireError {
    WireError::from_store(&e)
}

fn core_err(e: pim_core::Error) -> WireError {
    WireError::from_core(&e)
}

fn to_value<T: Serialize>(v: T) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

impl Conn<'_> {
    fn mutations(&self, muts: Vec<WireMutation>) -> Vec<Mutation> {
        muts.into_iter()
            .map(|m| {
                let mut m: Mutation = m.into();
                if m.by.is_none() {
                    m.by = self.actor.clone();
                }
                m
            })
            .collect()
    }

    /// Dispatch one request; returns the reply and whether to close.
    fn dispatch(&mut self, req: Request) -> (Reply, bool) {
        let shared = self.shared;
        let wait = shared.cfg.maintenance_wait;
        match req {
            Request::Hello(_) => (
                Reply::err(WireError::from_owner(&OwnerError::Protocol(
                    "hello was already sent".into(),
                ))),
                true,
            ),
            Request::Status => (Reply::ok(to_value(shared.status())), false),
            Request::Shutdown => {
                shared.stop_requested.store(true, Ordering::SeqCst);
                shared.gate.stop();
                (Reply::ok(json!({"stopping": true})), false)
            }
            Request::Maintenance(action) => {
                if self.in_txn {
                    return (
                        Reply::err(WireError::from_owner(&OwnerError::Maintenance(
                            "cannot start maintenance inside a transaction".into(),
                        ))),
                        false,
                    );
                }
                let r = shared.gate.maintenance(wait).and_then(|_g| match action {
                    MaintenanceAction::Verify => {
                        let v = shared.store.verify()?;
                        Ok(json!({"events": v.events, "records": v.records,
                            "mismatched": v.mismatched.len()}))
                    }
                    MaintenanceAction::Rebuild => Err(OwnerError::Remote {
                        code: "unsupported".into(),
                        message: REBUILD_IS_OFFLINE.into(),
                        rule: None,
                        detail: None,
                    }),
                    MaintenanceAction::Hold { ms } => {
                        std::thread::sleep(Duration::from_millis(ms.min(600_000)));
                        Ok(json!({"held_ms": ms}))
                    }
                    MaintenanceAction::Checkpoint { token } => {
                        let m = shared
                            .store
                            .run_maintenance(&checkpoint_spec(&token), |r| {
                                r.control("CHECKPOINT").map(|_| json!({}))
                            })?;
                        Ok(json!({
                            "journaled": true,
                            "replayed": m.replayed,
                            "accepted": m.accepted,
                            "completed": m.completed,
                            "result": m.result,
                        }))
                    }
                });
                (
                    match r {
                        Ok(v) => Reply::ok(v),
                        Err(e) => Reply::err(WireError::from_owner(&e)),
                    },
                    false,
                )
            }
            Request::Begin { request } => (self.begin(request), false),
            Request::Commit { request, outcome } => (self.commit(request, outcome), false),
            Request::Rollback => {
                if !self.in_txn {
                    return (Reply::err(core_err(no_txn())), false);
                }
                let r = self.session.rollback();
                self.in_txn = false;
                shared.gate.leave(Work::Txn);
                (reply_core(r.map(|_| json!({}))), false)
            }
            other => {
                // Inside a transaction the request belongs to it (already
                // admitted); otherwise it is an admitted standalone request.
                let standalone = !self.in_txn;
                if standalone && let Err(e) = shared.gate.enter(Work::Request, wait, false) {
                    return (Reply::err(WireError::from_owner(&e)), false);
                }
                let retry = standalone.then(|| other.clone());
                let mut reply = self.data(other);
                // Pending materialization: one bounded catch-up under the
                // writer lock and lease, then one retry; still behind is a
                // typed `not_current` result (never stale data, never an
                // unbounded queue).
                if let Some(req) = retry
                    && reply
                        .error
                        .as_ref()
                        .is_some_and(|e| e.code == "not_current")
                    && shared.store.try_catch_up(wait).is_ok()
                {
                    reply = self.data(req);
                }
                if standalone {
                    shared.gate.leave(Work::Request);
                }
                (reply, false)
            }
        }
    }

    fn begin(&mut self, request: Option<RequestKey>) -> Reply {
        let shared = self.shared;
        if self.in_txn {
            return Reply::err(core_err(pim_core::Error::Internal(
                "a transaction is already active (use a savepoint to nest)".into(),
            )));
        }
        if let Err(e) = shared
            .gate
            .enter(Work::Txn, shared.cfg.maintenance_wait, false)
        {
            return Reply::err(WireError::from_owner(&e));
        }
        let check = |s: &Session<'_>,
                     key: &RequestKey|
         -> std::result::Result<Option<WireReceipt>, WireError> {
            match s.request_status(&key.id).map_err(store_err)? {
                RequestStatus::Unknown => Ok(None),
                RequestStatus::Committed(r)
                    if s.store().request_digest_matches(&r, &key.digest) =>
                {
                    Ok(Some(r.into()))
                }
                RequestStatus::Committed(_) => Err(core_err(pim_core::Error::Conflict(format!(
                    "request id {} was already committed with different content",
                    key.id
                )))),
            }
        };
        if let Some(key) = &request {
            match check(&self.session, key) {
                Ok(Some(receipt)) => {
                    shared.gate.leave(Work::Txn);
                    return Reply::ok(to_value(BeginResult::Replayed { receipt }));
                }
                Ok(None) => {}
                Err(e) => {
                    shared.gate.leave(Work::Txn);
                    return Reply::err(e);
                }
            }
        }
        if let Err(e) = self.session.begin() {
            shared.gate.leave(Work::Txn);
            return Reply::err(core_err(e));
        }
        self.in_txn = true;
        // Re-check under the writer lock.
        if let Some(key) = &request {
            match check(&self.session, key) {
                Ok(Some(receipt)) => {
                    let _ = self.session.rollback();
                    self.in_txn = false;
                    shared.gate.leave(Work::Txn);
                    return Reply::ok(to_value(BeginResult::Replayed { receipt }));
                }
                Ok(None) => {}
                Err(e) => {
                    let _ = self.session.rollback();
                    self.in_txn = false;
                    shared.gate.leave(Work::Txn);
                    return Reply::err(e);
                }
            }
        }
        self.bound = request;
        Reply::ok(to_value(BeginResult::Begun))
    }

    fn commit(&mut self, request: Option<RequestKey>, outcome: Option<Value>) -> Reply {
        let shared = self.shared;
        if !self.in_txn {
            return Reply::err(core_err(no_txn()));
        }
        let bound = self.bound.take();
        let request = {
            // The transaction identity is bound once, at begin.
            match (&bound, request) {
                (_, None) => bound.clone(),
                (Some(b), Some(k)) if *b == k => Some(k),
                (b, Some(k)) => {
                    let _ = self.session.rollback();
                    self.in_txn = false;
                    shared.gate.leave(Work::Txn);
                    return Reply::err(rejected(
                        pim_core::authority::RejectReason::KeySubstitution,
                        format!(
                            "commit names command token {:?}, begin bound {:?}",
                            k.id,
                            b.as_ref().map(|b| b.id.as_str())
                        ),
                    ));
                }
            }
        };
        shared.fault_point(OwnerFault::ExitBeforeCommit);
        let outcome = outcome.unwrap_or(Value::Null);
        let req = request
            .as_ref()
            .map(|k| (k.id.as_str(), k.digest.as_str(), &outcome));
        let r = self.session.commit_with(req);
        self.in_txn = false;
        shared.gate.leave(Work::Txn);
        match r {
            Ok(report) => {
                shared.fault_point(OwnerFault::ExitAfterCommit);
                Reply::ok(to_value(WireCommit::from(report)))
            }
            Err(e) => Reply::err(store_err(e)),
        }
    }

    fn data(&mut self, req: Request) -> Reply {
        let shared = self.shared;
        match req {
            Request::SetContext { app, blocking } => {
                self.session.set_appspec(app);
                if let Some(b) = blocking {
                    self.session.set_blocking_edge_types(b);
                }
                Reply::ok(json!({}))
            }
            Request::Apply { ns, mutations } => {
                let muts = self.mutations(mutations);
                reply_core(self.session.apply(&ns, muts).map(|r| {
                    json!({"created": r.created, "iotas": r.iotas,
                        "commit": r.commit.map(WireCommit::from)})
                }))
            }
            Request::PredictCreateIds { ns, mutations } => {
                let muts = self.mutations(mutations);
                reply_core(self.session.predict_create_ids(&ns, &muts).map(to_value))
            }
            Request::Savepoint => reply_core(self.session.savepoint().map(|s| json!(s.index()))),
            Request::RollbackTo { sp } => reply_core(
                self.session
                    .rollback_to(pim_core::SavepointId::new(sp))
                    .map(|_| json!({})),
            ),
            Request::Release { sp } => reply_core(
                self.session
                    .release(pim_core::SavepointId::new(sp))
                    .map(|_| json!({})),
            ),
            Request::Run { id, batches } => {
                let actor = self.actor.clone();
                let digest = wire::digest(&json!({"actor": actor, "batches": batches}));
                let prepared: Vec<(Namespace, Vec<Mutation>)> = batches
                    .into_iter()
                    .map(|b| (b.ns, self.mutations(b.mutations)))
                    .collect();
                let r = self.session.run_request(&id, &digest, |s| {
                    let mut created = Vec::new();
                    let mut iotas = 0usize;
                    for (ns, muts) in prepared {
                        let rep = s.apply(&ns, muts)?;
                        created.extend(rep.created);
                        iotas += rep.iotas;
                    }
                    shared.fault_point(OwnerFault::ExitBeforeCommit);
                    Ok(json!({"created": created, "iotas": iotas}))
                });
                match r {
                    Ok(RequestOutcome::Committed { report, outcome }) => {
                        shared.fault_point(OwnerFault::ExitAfterCommit);
                        Reply::ok(to_value(RunResult::Committed {
                            commit: report.into(),
                            outcome,
                        }))
                    }
                    Ok(RequestOutcome::Replayed(receipt)) => {
                        Reply::ok(to_value(RunResult::Replayed {
                            receipt: receipt.into(),
                        }))
                    }
                    Err(e) => Reply::err(store_err(e)),
                }
            }
            Request::RequestStatus { id } => match self.session.request_status(&id) {
                Ok(RequestStatus::Unknown) => Reply::ok(to_value(StatusResult::Unknown)),
                Ok(RequestStatus::Committed(r)) => {
                    Reply::ok(to_value(StatusResult::Committed { receipt: r.into() }))
                }
                Err(e) => Reply::err(store_err(e)),
            },
            Request::Node { id } => reply_core(self.session.node(&id).map(to_value)),
            Request::MergeRecord { id } => reply_core(
                self.session
                    .merge_record(&id)
                    .map(|r| to_value(r.map(WireRecord::from))),
            ),
            Request::Scan { ns, after, limit } => reply_core(
                self.session
                    .scan_nodes(ns.as_ref(), after.as_ref(), limit.min(10_000))
                    .map(to_value),
            ),
            Request::Outgoing { id } => reply_core(self.session.outgoing(&id).map(to_value)),
            Request::Incoming { id } => reply_core(self.session.incoming(&id).map(to_value)),
            Request::Readiness { query } => {
                reply_core(self.session.readiness_view(&query).map(to_value))
            }
            Request::Clock => reply_store(self.session.clock().map(|c| json!(c.lamport()))),
            Request::CommittedClock => {
                reply_store(self.session.committed_clock().map(|c| json!(c.lamport())))
            }
            Request::Namespaces => reply_store(shared.store.namespaces().map(to_value)),
            Request::Export => reply_store(shared.store.export().map(
                |e| json!({"store_uuid": e.store_uuid, "lamport": e.lamport, "events": e.events()}),
            )),
            Request::Heads => reply_core(
                self.session
                    .with_snapshot_heads(|_| Ok(()))
                    .map(|(_, h)| to_value(h.map(heads))),
            ),
            Request::ReadinessAt { query } => reply_core(
                self.session
                    .with_snapshot_heads(|s| s.readiness_view(&query))
                    .map(|(view, h)| {
                        to_value(ReadinessAt {
                            view,
                            heads: h.map(heads),
                        })
                    }),
            ),
            Request::MaintenanceStatus { token, operation } => {
                if operation != "checkpoint" {
                    return Reply::err(core_err(pim_core::Error::InvalidArgs(format!(
                        "unknown maintenance operation {operation:?}"
                    ))));
                }
                reply_store(
                    shared
                        .store
                        .maintenance_status(&checkpoint_spec(&token))
                        .map(|st| {
                            to_value(match st {
                                pim_ladybug::MaintenanceStatus::Unknown => {
                                    MaintenanceStatusResult::Unknown
                                }
                                pim_ladybug::MaintenanceStatus::Accepted { accepted } => {
                                    MaintenanceStatusResult::Accepted { accepted }
                                }
                                pim_ladybug::MaintenanceStatus::Completed {
                                    accepted,
                                    completed,
                                } => MaintenanceStatusResult::Completed {
                                    accepted,
                                    completed,
                                },
                            })
                        }),
                )
            }
            Request::Hello(_)
            | Request::Status
            | Request::Shutdown
            | Request::Maintenance(_)
            | Request::Begin { .. }
            | Request::Commit { .. }
            | Request::Rollback => Reply::err(core_err(pim_core::Error::Internal(
                "request routed incorrectly".into(),
            ))),
        }
    }
}

fn heads(h: pim_ladybug::SnapshotHeads) -> WireHeads {
    WireHeads {
        journal: h.journal,
        applied: h.applied,
    }
}

fn no_txn() -> pim_core::Error {
    pim_core::Error::Internal("no transaction is active".into())
}

fn reply_core(r: pim_core::Result<Value>) -> Reply {
    match r {
        Ok(v) => Reply::ok(v),
        Err(e) => Reply::err(core_err(e)),
    }
}

fn reply_store(r: pim_ladybug::Result<Value>) -> Reply {
    match r {
        Ok(v) => Reply::ok(v),
        Err(e) => Reply::err(store_err(e)),
    }
}
