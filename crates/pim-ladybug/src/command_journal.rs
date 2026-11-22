//! `GitCommandJournal`: the durable command-wide authority
//! (journal-authority architecture, ADR 0001/0006 amendments).
//!
//! A dedicated private bare repository holds one direct ref,
//! [`AUTHORITY_REF`], and one single-parent commit chain. Each commit's tree
//! holds exactly one blob, [`ENVELOPE_FILE`], the canonical CBOR encoding of
//! one complete [`CommandEnvelope`]. Reachability from the authority ref is
//! the only commitment rule: objects that exist without being reachable are
//! preparation, never committed commands.
//!
//! Publication protocol (all under the command-wide writer lease):
//!
//! 1. write blob, tree and commit objects; synchronize every loose object
//!    file the root needs, its fan-out directory and, when a fan-out
//!    directory was newly created, the `objects` directory;
//! 2. strictly re-read the authority ref (regular file, 40-hex direct id,
//!    not symbolic, not packed) and require it to equal the expected parent
//!    (`MustExistAndMatch`) — or to be absent for genesis (`MustNotExist`);
//!    create `authority.lock` exclusively, write the new id and synchronize
//!    it;
//! 3. atomically rename the lock over the ref and synchronize `refs/pim`.
//!    Only after that barrier is the command acknowledged.
//!
//! Any failure before step 3 is a certain rejection
//! ([`RejectReason::Preparation`]). A failure at or after the rename is
//! [`PublishOutcome::Unknown`] and blocks further publication through this
//! handle until [`CommandJournal::resolve`] decides it against the validated
//! chain (re-running the durability barriers before confirming).
//!
//! Durability barriers are explicit: on Apple platforms `fcntl(F_FULLFSYNC)`
//! on files and directories (plain `fsync` does not flush the device write
//! cache there); on Linux `fsync`. A barrier error is never ignored and
//! never downgraded to a weaker call. Durable-store admission
//! ([`qualify_filesystem`]) refuses filesystems outside the qualified set
//! and paths on which a file or directory barrier fails. This establishes
//! durable acknowledged publication under the documented working
//! filesystem/device contract; it is not a physical power-loss
//! certification of arbitrary media (see `docs/adr/0006`).
//!
//! Initialization has its own crash protocol: a marker file
//! ([`MARKER_FILE`]) is made durable in state `initializing` before the
//! genesis root is published with `MustNotExist`, then replaced by state
//! `initialized`. A marker in state `initialized` without an authority ref
//! is corruption and is refused; it never becomes a fresh empty journal.
//!
//! Automatic GC/maintenance and reflogs are disabled in the private
//! repository's config at initialization and re-checked at open.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gix::ObjectId;
use gix::objs::tree::{Entry, EntryKind};
use pim_core::authority::{
    CommandEnvelope, CommandJournal, CommandReceipt, HeadId, JournalIdentity, PublishOutcome,
    RejectReason, Rejection, Resolution, UnknownPublication, WriterLease, validate_chain,
    validate_successor,
};
use pim_core::{Error, ReplicaId, Result};
use serde::{Deserialize, Serialize};

/// The single authority ref.
pub const AUTHORITY_REF: &str = "refs/pim/authority";
/// The one blob of every authority tree.
pub const ENVELOPE_FILE: &str = "envelope.cbor";
/// Initialization marker, in the repository directory.
pub const MARKER_FILE: &str = "pim-command-journal.json";
/// Cross-process writer/maintenance lock file, in the repository directory.
pub const WRITER_LOCK_FILE: &str = "pim-writer.lock";
/// Envelope blob magic (format + version 1).
pub const ENVELOPE_MAGIC: &[u8; 8] = b"PIMCMDE1";

const AUTHOR_NAME: &str = "pim";
const AUTHOR_EMAIL: &str = "pim@local";
const CRASH_MARKER: &str = "pim-simulated-crash";

/// Config written at initialization and required at open: no automatic
/// GC, maintenance, pruning or reflogs in the private repository.
pub const REQUIRED_CONFIG: &[(&str, &str, &str)] = &[
    ("gc", "auto", "0"),
    ("gc", "autoDetach", "false"),
    ("gc", "pruneExpire", "never"),
    ("maintenance", "auto", "false"),
    ("core", "logAllRefUpdates", "false"),
];

fn git_err(e: impl std::fmt::Display) -> Error {
    Error::Git {
        message: e.to_string(),
        environment: false,
    }
}

fn corrupt(msg: impl Into<String>) -> Error {
    Error::Wal(format!("command journal authority: {}", msg.into()))
}

// ---------------------------------------------------------------------------
// Durability barriers and filesystem qualification
// ---------------------------------------------------------------------------

/// The platform barrier used for a file or directory descriptor.
pub const BARRIER: &str = if cfg!(target_vendor = "apple") {
    "fcntl(F_FULLFSYNC)"
} else {
    "fsync"
};

fn barrier_fd(file: &File) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    let fd = file.as_raw_fd();
    loop {
        #[cfg(target_vendor = "apple")]
        // SAFETY: fd is a valid open descriptor owned by `file`.
        let rc = unsafe { libc::fcntl(fd, libc::F_FULLFSYNC) };
        #[cfg(not(target_vendor = "apple"))]
        // SAFETY: fd is a valid open descriptor owned by `file`.
        let rc = unsafe { libc::fsync(fd) };
        if rc == 0 {
            return Ok(());
        }
        let err = std::io::Error::last_os_error();
        if err.kind() != ErrorKind::Interrupted {
            return Err(err);
        }
    }
}

/// Synchronize a regular file's data and metadata to the device.
pub fn sync_file(path: &Path) -> std::io::Result<()> {
    barrier_fd(&File::open(path)?)
}

/// Synchronize a directory (its entries) to the device.
pub fn sync_dir(path: &Path) -> std::io::Result<()> {
    barrier_fd(&File::open(path)?)
}

/// Result of durable-store admission for a path.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilesystemQualification {
    /// Platform (`macos-aarch64`, `linux-x86_64`, ...).
    pub platform: String,
    /// Filesystem type name as reported by `statfs`.
    pub fs_type: String,
    /// The barrier the journal issues.
    pub barrier: String,
    /// File and directory barriers succeeded on a probe file.
    pub probe_ok: bool,
}

fn platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// The filesystem type of the filesystem holding `path` (which must exist).
pub fn filesystem_type(path: &Path) -> std::io::Result<String> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes())
        .map_err(|e| std::io::Error::new(ErrorKind::InvalidInput, e))?;
    // SAFETY: zeroed statfs is a valid out-parameter; c is NUL-terminated.
    let mut st: libc::statfs = unsafe { std::mem::zeroed() };
    // SAFETY: as above.
    if unsafe { libc::statfs(c.as_ptr(), &mut st) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    #[cfg(target_vendor = "apple")]
    {
        // SAFETY: f_fstypename is a NUL-terminated fixed array.
        let name = unsafe { std::ffi::CStr::from_ptr(st.f_fstypename.as_ptr()) };
        Ok(name.to_string_lossy().into_owned())
    }
    #[cfg(target_os = "linux")]
    {
        #[allow(clippy::unnecessary_cast)]
        let magic = st.f_type as u64;
        Ok(match magic {
            0xEF53 => "ext4".into(),
            0x5846_5342 => "xfs".into(),
            0x9123_683E => "btrfs".into(),
            0x0102_1994 => "tmpfs".into(),
            0x6969 => "nfs".into(),
            0xFF53_4D42 => "cifs".into(),
            0x794C_7630 => "overlayfs".into(),
            0x6573_5546 => "fuse".into(),
            other => format!("unknown-0x{other:x}"),
        })
    }
}

/// The filesystem types qualified for durable admission on this platform.
pub fn qualified_types() -> &'static [&'static str] {
    if cfg!(all(target_vendor = "apple", target_arch = "aarch64")) {
        &["apfs"]
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        &["ext4", "xfs", "btrfs"]
    } else {
        &[]
    }
}

/// Durable-store admission: refuse unqualified platforms/filesystems and
/// paths on which file or directory barriers fail. `dir` must exist.
pub fn qualify_filesystem(dir: &Path) -> Result<FilesystemQualification> {
    let fs_type = filesystem_type(dir).map_err(Error::Io)?;
    let q = FilesystemQualification {
        platform: platform(),
        fs_type: fs_type.clone(),
        barrier: BARRIER.into(),
        probe_ok: false,
    };
    if !qualified_types().contains(&fs_type.as_str()) {
        return Err(Error::Unsupported(format!(
            "durable command journal refused: filesystem {fs_type:?} on {} is not qualified (qualified: {:?})",
            q.platform,
            qualified_types()
        )));
    }
    // Unique per call: concurrent admissions (threads or processes) must
    // never share, or delete, each other's probe.
    static PROBE_SEQ: AtomicU64 = AtomicU64::new(0);
    let probe = dir.join(format!(
        ".pim-durability-probe-{}-{}-{}",
        std::process::id(),
        PROBE_SEQ.fetch_add(1, Ordering::SeqCst),
        random_id()?
    ));
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .map_err(|e| {
            Error::Unsupported(format!(
                "durable command journal refused: cannot create probe in {}: {e}",
                dir.display()
            ))
        })?;
    let res = f
        .write_all(b"probe")
        .and_then(|()| barrier_fd(&f))
        .and_then(|()| sync_dir(dir));
    drop(f);
    let _ = fs::remove_file(&probe);
    res.map_err(|e| {
        Error::Unsupported(format!(
            "durable command journal refused: {BARRIER} barrier failed on {}: {e}",
            dir.display()
        ))
    })?;
    Ok(FilesystemQualification {
        probe_ok: true,
        ..q
    })
}

// ---------------------------------------------------------------------------
// Fault hooks
// ---------------------------------------------------------------------------

/// A publication step, observed by a [`PublishHook`] *before* it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PublishStep {
    /// Write one object (blob, tree or commit) into the object database.
    WriteObject(ObjectId),
    /// Barrier on a loose object file.
    SyncObject(PathBuf),
    /// Barrier on a directory (fan-out, `objects`, `refs/pim`, ...).
    SyncDir(PathBuf),
    /// Exclusive creation of the ref lockfile.
    CreateLock,
    /// Write the new id into the lockfile.
    WriteLock,
    /// Barrier on the lockfile.
    SyncLock,
    /// Atomic rename of the lockfile over the authority ref.
    Rename,
    /// Barrier on `refs/pim` after the rename (the acknowledgement point).
    SyncRefDir,
}

/// Test/qualification hook: called before every publication step. An error
/// makes that step fail; an error whose message is [`simulated_crash`]
/// freezes the publication (no cleanup), modelling process death.
#[doc(hidden)]
pub trait PublishHook: Send + Sync {
    /// Called before `step` runs.
    fn before(&self, step: &PublishStep) -> std::io::Result<()>;
}

/// The error a hook returns to simulate process death at a step.
#[doc(hidden)]
pub fn simulated_crash() -> std::io::Error {
    std::io::Error::other(CRASH_MARKER)
}

fn is_crash(e: &std::io::Error) -> bool {
    e.to_string() == CRASH_MARKER
}

struct NoHook;
impl PublishHook for NoHook {
    fn before(&self, _: &PublishStep) -> std::io::Result<()> {
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Envelope codec
// ---------------------------------------------------------------------------

/// Canonical encoding of an envelope blob: magic + canonical CBOR.
pub fn encode_envelope(env: &CommandEnvelope) -> Result<Vec<u8>> {
    let value = serde_cbor_2::value::to_value(env).map_err(|e| corrupt(e.to_string()))?;
    let mut out = ENVELOPE_MAGIC.to_vec();
    out.extend(serde_cbor_2::to_vec(&value).map_err(|e| corrupt(e.to_string()))?);
    Ok(out)
}

/// Strict decoding: magic, closed schema, and canonical re-encoding.
pub fn decode_envelope(bytes: &[u8]) -> Result<CommandEnvelope> {
    let payload = bytes
        .strip_prefix(ENVELOPE_MAGIC.as_slice())
        .ok_or_else(|| corrupt("envelope blob has no PIMCMDE1 header"))?;
    let env: CommandEnvelope =
        serde_cbor_2::from_slice(payload).map_err(|e| corrupt(format!("envelope: {e}")))?;
    if encode_envelope(&env)? != bytes {
        return Err(corrupt("envelope blob is not canonically encoded"));
    }
    Ok(env)
}

// ---------------------------------------------------------------------------
// Marker
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Marker {
    identity: JournalIdentity,
    state: String,
    genesis_replica: String,
    genesis_at_ms: i64,
}

const INITIALIZING: &str = "initializing";
const INITIALIZED: &str = "initialized";

fn write_durable(dir: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = dir.join(format!("{name}.tmp"));
    let _ = fs::remove_file(&tmp);
    let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    f.write_all(bytes)?;
    barrier_fd(&f)?;
    drop(f);
    fs::rename(&tmp, dir.join(name))?;
    sync_dir(dir)
}

fn read_marker(dir: &Path) -> Result<Option<Marker>> {
    match fs::read(dir.join(MARKER_FILE)) {
        Ok(b) => serde_json::from_slice(&b)
            .map(Some)
            .map_err(|e| corrupt(format!("marker: {e}"))),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::Io(e)),
    }
}

fn random_id() -> Result<String> {
    let mut b = [0u8; 16];
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut b))
        .map_err(Error::Io)?;
    Ok(hex::encode(b))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Strict ref access
// ---------------------------------------------------------------------------

/// Read the authority ref strictly. `Ok(None)` only when absent everywhere.
fn read_authority(git_dir: &Path) -> Result<Option<ObjectId>> {
    if let Ok(packed) = fs::read(git_dir.join("packed-refs"))
        && packed
            .split(|b| *b == b'\n')
            .any(|l| l.ends_with(AUTHORITY_REF.as_bytes()))
    {
        return Err(corrupt("authority ref is packed; refusing"));
    }
    let path = git_dir.join(AUTHORITY_REF);
    let meta = match fs::symlink_metadata(&path) {
        Ok(m) => m,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::Io(e)),
    };
    if !meta.file_type().is_file() {
        return Err(corrupt("authority ref is not a regular file (symlink?)"));
    }
    let bytes = fs::read(&path).map_err(Error::Io)?;
    if bytes.starts_with(b"ref:") {
        return Err(corrupt("authority ref is symbolic"));
    }
    let hex = bytes
        .strip_suffix(b"\n")
        .filter(|h| h.len() == 40 && h.iter().all(u8::is_ascii_hexdigit))
        .ok_or_else(|| corrupt("authority ref content is malformed"))?;
    ObjectId::from_hex(hex)
        .map(Some)
        .map_err(|e| corrupt(format!("authority ref: {e}")))
}

fn loose_path(git_dir: &Path, id: &ObjectId) -> PathBuf {
    let hex = id.to_hex().to_string();
    git_dir.join("objects").join(&hex[..2]).join(&hex[2..])
}

// ---------------------------------------------------------------------------
// The journal
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Cache {
    chain: Vec<(HeadId, CommandEnvelope)>,
    by_command: BTreeMap<String, usize>,
    by_request: BTreeMap<String, usize>,
}

impl Cache {
    fn push(&mut self, head: HeadId, env: CommandEnvelope) {
        let i = self.chain.len();
        self.by_command.insert(env.command_id.clone(), i);
        if let Some(r) = &env.request {
            self.by_request.insert(r.key.clone(), i);
        }
        self.chain.push((head, env));
    }

    fn receipt(&self, i: usize) -> CommandReceipt {
        let (h, e) = &self.chain[i];
        e.receipt(h.clone())
    }
}

/// Test-only barrier mode. `SkipObjectBarriers` exists solely as a
/// negative control for the persistence-model tests.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarrierMode {
    /// Full protocol.
    Full,
    /// Negative control: skip object/fan-out barriers. Never use.
    SkipObjectBarriers,
}

/// The durable command journal. See the module docs.
pub struct GitCommandJournal {
    dir: PathBuf,
    repo: gix::Repository,
    identity: JournalIdentity,
    qualification: FilesystemQualification,
    cache: Mutex<Cache>,
    active_lease: Arc<Mutex<Option<u64>>>,
    lease_seq: AtomicU64,
    unresolved: Mutex<Option<UnknownPublication>>,
    hook: Arc<dyn PublishHook>,
    mode: BarrierMode,
}

impl std::fmt::Debug for GitCommandJournal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GitCommandJournal")
            .field("dir", &self.dir)
            .field("journal_id", &self.identity.journal_id)
            .finish()
    }
}

struct LeaseGuard {
    _file: File,
    active: Arc<Mutex<Option<u64>>>,
}

impl Drop for LeaseGuard {
    fn drop(&mut self) {
        if let Ok(mut a) = self.active.lock() {
            *a = None;
        }
        // The flock is released when `_file` closes.
    }
}

/// Classified step failure inside publication.
enum StepErr {
    Crash,
    Fail(String),
}

impl GitCommandJournal {
    /// Initialize a new journal at `dir` (absent or empty), or resume an
    /// interrupted initialization of a journal in state `initializing`.
    /// Refuses any other existing content.
    pub fn init(dir: impl AsRef<Path>, store_id: &str) -> Result<Self> {
        Self::init_with_hook(dir, store_id, Arc::new(NoHook))
    }

    #[doc(hidden)]
    pub fn init_with_hook(
        dir: impl AsRef<Path>,
        store_id: &str,
        hook: Arc<dyn PublishHook>,
    ) -> Result<Self> {
        let marker = Marker {
            identity: JournalIdentity::new(random_id()?, store_id),
            state: INITIALIZING.into(),
            genesis_replica: "pim-genesis".into(),
            genesis_at_ms: now_ms(),
        };
        Self::init_marker(dir.as_ref(), marker, hook)
    }

    /// Initialize a journal at absent/empty `dir` whose genesis is exactly
    /// `genesis` (same journal identity, genesis replica and time), so that
    /// republishing a backed-up chain onto it reproduces the original root
    /// identities. Used only by full authority backup restore into a fresh,
    /// private staging location; it never adopts existing content.
    pub fn init_from_genesis(dir: impl AsRef<Path>, genesis: &CommandEnvelope) -> Result<Self> {
        let expected = CommandEnvelope::genesis(
            genesis.identity.clone(),
            genesis.replica.clone(),
            genesis.recorded_at_ms,
        );
        if &expected != genesis {
            return Err(corrupt(
                "backup genesis is not a canonical genesis envelope of its journal identity",
            ));
        }
        genesis.identity.check_supported()?;
        let dir = dir.as_ref();
        if read_marker(dir)?.is_some() {
            return Err(Error::Conflict(format!(
                "{} already holds a command journal; a restore never adopts one",
                dir.display()
            )));
        }
        let marker = Marker {
            identity: genesis.identity.clone(),
            state: INITIALIZING.into(),
            genesis_replica: genesis.replica.as_str().to_string(),
            genesis_at_ms: genesis.recorded_at_ms,
        };
        Self::init_marker(dir, marker, Arc::new(NoHook))
    }

    fn init_marker(dir: &Path, marker: Marker, hook: Arc<dyn PublishHook>) -> Result<Self> {
        let dir = dir.to_path_buf();
        let store_id = marker.identity.store_id.clone();
        if let Some(m) = read_marker(&dir)? {
            if m.state == INITIALIZING && m.identity.store_id == store_id {
                return Self::open_inner(&dir, hook, BarrierMode::Full, true);
            }
            return Err(Error::Conflict(format!(
                "{} already holds a command journal (state {})",
                dir.display(),
                m.state
            )));
        }
        let parent = dir
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let existed = dir.exists();
        if existed && fs::read_dir(&dir).map_err(Error::Io)?.next().is_some() {
            return Err(Error::Conflict(format!(
                "{} is not empty and has no command-journal marker; refusing to initialize over it",
                dir.display()
            )));
        }
        qualify_filesystem(if existed { &dir } else { &parent })?;
        fs::create_dir_all(&dir).map_err(Error::Io)?;
        gix::init_bare(&dir).map_err(git_err)?;
        let config = dir.join("config");
        let mut text = fs::read_to_string(&config).map_err(Error::Io)?;
        let mut section = String::new();
        for (s, k, v) in REQUIRED_CONFIG {
            if section != *s {
                text.push_str(&format!("[{s}]\n"));
                section = (*s).to_string();
            }
            text.push_str(&format!("\t{k} = {v}\n"));
        }
        fs::write(&config, text).map_err(Error::Io)?;
        fs::create_dir_all(dir.join("refs/pim")).map_err(Error::Io)?;
        // Make the skeleton durable bottom-up before the marker.
        let sync_all = || -> std::io::Result<()> {
            sync_file(&config)?;
            for d in ["refs/pim", "refs", "objects", ""] {
                sync_dir(&dir.join(d))?;
            }
            sync_dir(&parent)
        };
        sync_all().map_err(Error::Io)?;
        write_durable(
            &dir,
            MARKER_FILE,
            &serde_json::to_vec_pretty(&marker).map_err(|e| corrupt(e.to_string()))?,
        )
        .map_err(Error::Io)?;
        Self::open_inner(&dir, hook, BarrierMode::Full, true)
    }

    /// Open an initialized journal (completing a genesis that was published
    /// but not yet marked). Validates the complete chain.
    pub fn open(dir: impl AsRef<Path>) -> Result<Self> {
        Self::open_inner(dir.as_ref(), Arc::new(NoHook), BarrierMode::Full, false)
    }

    #[doc(hidden)]
    pub fn open_with(
        dir: impl AsRef<Path>,
        hook: Arc<dyn PublishHook>,
        mode: BarrierMode,
    ) -> Result<Self> {
        Self::open_inner(dir.as_ref(), hook, mode, false)
    }

    fn open_inner(
        dir: &Path,
        hook: Arc<dyn PublishHook>,
        mode: BarrierMode,
        may_create_genesis: bool,
    ) -> Result<Self> {
        let marker = read_marker(dir)?;
        let authority = if dir.join("HEAD").exists() {
            read_authority(dir)?
        } else {
            None
        };
        let Some(marker) = marker else {
            return Err(if authority.is_some() {
                corrupt("authority ref without a command-journal marker (foreign or damaged)")
            } else {
                Error::NotFound(format!("no command journal at {}", dir.display()))
            });
        };
        marker.identity.check_supported()?;
        if marker.state != INITIALIZING && marker.state != INITIALIZED {
            return Err(corrupt(format!("unknown marker state {:?}", marker.state)));
        }
        if marker.state == INITIALIZED && authority.is_none() {
            return Err(corrupt(
                "journal is initialized but the authority ref is missing; refusing to recreate it",
            ));
        }
        let qualification = qualify_filesystem(dir)?;
        let repo = gix::open(dir).map_err(git_err)?;
        let cfg = fs::read_to_string(dir.join("config")).map_err(Error::Io)?;
        for (_, k, v) in REQUIRED_CONFIG {
            if !cfg.contains(&format!("{k} = {v}")) {
                return Err(corrupt(format!(
                    "private repository config lacks {k} = {v} (automatic maintenance must stay disabled)"
                )));
            }
        }
        let j = GitCommandJournal {
            dir: dir.to_path_buf(),
            repo,
            identity: marker.identity.clone(),
            qualification,
            cache: Mutex::new(Cache::default()),
            active_lease: Arc::new(Mutex::new(None)),
            lease_seq: AtomicU64::new(0),
            unresolved: Mutex::new(None),
            hook,
            mode,
        };
        let genesis = CommandEnvelope::genesis(
            marker.identity.clone(),
            ReplicaId::new(marker.genesis_replica.clone()),
            marker.genesis_at_ms,
        );
        if authority.is_none() {
            if !may_create_genesis {
                return Err(Error::Conflict(
                    "command journal initialization is incomplete; resume it with init".into(),
                ));
            }
            let lease = j.acquire_writer(Duration::from_secs(10))?;
            match j.publish_root(&lease, None, &genesis) {
                PublishOutcome::Committed(_) => {}
                PublishOutcome::Rejected(r) => {
                    return Err(Error::Wal(format!("genesis not published: {}", r.detail)));
                }
                PublishOutcome::Unknown(u) => {
                    return Err(Error::Wal(format!(
                        "genesis publication outcome unknown at {}: {}",
                        u.stage, u.detail
                    )));
                }
            }
        }
        j.reload()?;
        {
            let cache = j.cache.lock().expect("cache");
            if cache.chain[0].1 != genesis {
                return Err(corrupt("genesis root does not match the marker identity"));
            }
        }
        if marker.state == INITIALIZING {
            let done = Marker {
                state: INITIALIZED.into(),
                ..marker
            };
            write_durable(
                dir,
                MARKER_FILE,
                &serde_json::to_vec_pretty(&done).map_err(|e| corrupt(e.to_string()))?,
            )
            .map_err(Error::Io)?;
        }
        Ok(j)
    }

    /// The repository directory.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The admission record for this journal's filesystem.
    pub fn qualification(&self) -> &FilesystemQualification {
        &self.qualification
    }

    /// The unresolved unknown publication blocking this handle, if any.
    pub fn unresolved(&self) -> Option<UnknownPublication> {
        self.unresolved.lock().expect("unresolved").clone()
    }

    fn read_root(&self, id: ObjectId) -> Result<(Vec<ObjectId>, CommandEnvelope)> {
        let commit = self
            .repo
            .find_commit(id)
            .map_err(|e| corrupt(format!("missing or invalid root {id}: {e}")))?;
        let parents: Vec<ObjectId> = commit.parent_ids().map(|p| p.detach()).collect();
        let tree = commit
            .tree()
            .map_err(|e| corrupt(format!("root {id} tree: {e}")))?;
        let decoded = tree
            .decode()
            .map_err(|e| corrupt(format!("root {id} tree: {e}")))?;
        let [entry] = decoded.entries.as_slice() else {
            return Err(corrupt(format!(
                "root {id} tree must hold exactly one entry"
            )));
        };
        if entry.filename != ENVELOPE_FILE || entry.mode.kind() != EntryKind::Blob {
            return Err(corrupt(format!(
                "root {id} tree entry is not {ENVELOPE_FILE}"
            )));
        }
        let blob_id = entry.oid.to_owned();
        let mut blob = self
            .repo
            .find_blob(blob_id)
            .map_err(|e| corrupt(format!("root {id} envelope blob: {e}")))?;
        let env = decode_envelope(&blob.take_data())?;
        Ok((parents, env))
    }

    /// Walk from `tip` back to `stop` (exclusive; `None` = to genesis),
    /// returning the roots oldest first. Validates commit/envelope linkage.
    fn walk(&self, tip: ObjectId, stop: Option<&HeadId>) -> Result<Vec<(HeadId, CommandEnvelope)>> {
        let mut out = Vec::new();
        let mut cursor = Some(tip);
        while let Some(id) = cursor {
            let hex = id.to_hex().to_string();
            if let Some(s) = stop
                && s.id == hex
            {
                out.reverse();
                return Ok(out);
            }
            let (parents, env) = self.read_root(id)?;
            match (&env.parent, parents.as_slice()) {
                (None, []) => cursor = None,
                (Some(p), [only]) if only.to_hex() == p.id => cursor = Some(*only),
                _ => {
                    return Err(corrupt(format!(
                        "root {hex} commit parents disagree with envelope parent"
                    )));
                }
            }
            if let Some(s) = stop
                && env.sequence <= s.sequence
            {
                return Err(corrupt(
                    "authority moved to a non-descendant of the validated head",
                ));
            }
            out.push((
                HeadId {
                    sequence: env.sequence,
                    id: hex,
                },
                env,
            ));
        }
        if stop.is_some() {
            return Err(corrupt(
                "authority moved to a non-descendant of the validated head",
            ));
        }
        out.reverse();
        Ok(out)
    }

    /// Bring the validated cache up to the current authority ref.
    fn reload(&self) -> Result<HeadId> {
        let tip = read_authority(&self.dir)?
            .ok_or_else(|| corrupt("authority ref is missing in an initialized journal"))?;
        let mut cache = self.cache.lock().expect("cache");
        let tip_hex = tip.to_hex().to_string();
        if let Some((h, _)) = cache.chain.last()
            && h.id == tip_hex
        {
            return Ok(h.clone());
        }
        if cache.chain.is_empty() {
            let chain = self.walk(tip, None)?;
            validate_chain(&self.identity, &chain)?;
            for (h, e) in chain {
                cache.push(h, e);
            }
        } else {
            let base = cache.chain.last().cloned().expect("non-empty");
            let suffix = self.walk(tip, Some(&base.0))?;
            let mut prev = base;
            for (h, e) in &suffix {
                validate_successor(&prev.0, &prev.1, e)?;
                if cache.by_command.contains_key(&e.command_id)
                    || e.request
                        .as_ref()
                        .is_some_and(|r| cache.by_request.contains_key(&r.key))
                {
                    return Err(corrupt(format!(
                        "duplicate command/request at {}",
                        h.sequence
                    )));
                }
                prev = (h.clone(), e.clone());
            }
            for (h, e) in suffix {
                cache.push(h, e);
            }
        }
        Ok(cache.chain.last().expect("genesis").0.clone())
    }

    fn check_lease(&self, lease: &WriterLease) -> bool {
        lease.journal_id() == self.identity.journal_id
            && *self.active_lease.lock().expect("lease") == Some(lease.token())
    }

    fn step(&self, s: PublishStep) -> std::result::Result<(), StepErr> {
        self.hook.before(&s).map_err(|e| {
            if is_crash(&e) {
                StepErr::Crash
            } else {
                StepErr::Fail(format!("{s:?}: {e}"))
            }
        })
    }

    fn io_step(
        &self,
        s: PublishStep,
        f: impl FnOnce() -> std::io::Result<()>,
    ) -> std::result::Result<(), StepErr> {
        let label = format!("{s:?}");
        self.step(s)?;
        f().map_err(|e| StepErr::Fail(format!("{label}: {e}")))
    }

    /// Barriers making the loose objects `ids` durable (file, fan-out
    /// directory, and `objects` when a fan-out directory is new).
    fn sync_objects(
        &self,
        ids: &[ObjectId],
        new_fanouts: &[PathBuf],
    ) -> std::result::Result<(), StepErr> {
        if self.mode == BarrierMode::SkipObjectBarriers {
            return Ok(());
        }
        let mut fanouts = Vec::new();
        for id in ids {
            let p = loose_path(&self.dir, id);
            if !p.is_file() {
                return Err(StepErr::Fail(format!(
                    "object {id} is not a loose object; cannot apply its barrier"
                )));
            }
            let fan = p.parent().expect("fan-out").to_path_buf();
            if !fanouts.contains(&fan) {
                fanouts.push(fan);
            }
            self.io_step(PublishStep::SyncObject(p.clone()), || sync_file(&p))?;
        }
        for fan in &fanouts {
            self.io_step(PublishStep::SyncDir(fan.clone()), || sync_dir(fan))?;
        }
        if !new_fanouts.is_empty() || ids.is_empty() {
            let objects = self.dir.join("objects");
            self.io_step(PublishStep::SyncDir(objects.clone()), || sync_dir(&objects))?;
        }
        Ok(())
    }

    fn write_objects(
        &self,
        env: &CommandEnvelope,
        parent: Option<ObjectId>,
    ) -> std::result::Result<(ObjectId, Vec<ObjectId>, Vec<PathBuf>), StepErr> {
        let fail = |e: Error| StepErr::Fail(e.to_string());
        let blob_bytes = encode_envelope(env).map_err(fail)?;
        let blob_id =
            gix::objs::compute_hash(self.repo.object_hash(), gix::objs::Kind::Blob, &blob_bytes)
                .map_err(|e| StepErr::Fail(e.to_string()))?;
        let tree = gix::objs::Tree {
            entries: vec![Entry {
                mode: EntryKind::Blob.into(),
                filename: ENVELOPE_FILE.into(),
                oid: blob_id,
            }],
        };
        let sig = gix::actor::Signature {
            name: AUTHOR_NAME.into(),
            email: AUTHOR_EMAIL.into(),
            time: gix::date::Time::new(env.recorded_at_ms.div_euclid(1000), 0),
        };
        // Snapshot existing fan-out directories before any write, so a
        // fan-out created by any of the three writes is known to be new.
        let existing: std::collections::BTreeSet<PathBuf> = fs::read_dir(self.dir.join("objects"))
            .map_err(|e| StepErr::Fail(format!("objects dir: {e}")))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        let mut new_fanouts = Vec::new();
        let mut track = |id: &ObjectId| {
            let fan = loose_path(&self.dir, id)
                .parent()
                .expect("fan")
                .to_path_buf();
            if !existing.contains(&fan) && !new_fanouts.contains(&fan) {
                new_fanouts.push(fan);
            }
        };
        track(&blob_id);
        self.step(PublishStep::WriteObject(blob_id))?;
        self.repo
            .write_blob(&blob_bytes)
            .map_err(|e| StepErr::Fail(e.to_string()))?;
        let tree_id = self
            .repo
            .write_object(&tree)
            .map_err(|e| StepErr::Fail(e.to_string()))?
            .detach();
        track(&tree_id);
        let commit = gix::objs::Commit {
            tree: tree_id,
            parents: parent.into_iter().collect(),
            author: sig.clone(),
            committer: sig,
            encoding: None,
            message: format!("pim command {} {}\n", env.sequence, env.command_id).into(),
            extra_headers: Vec::new(),
        };
        let commit_id = self
            .repo
            .write_object(&commit)
            .map_err(|e| StepErr::Fail(e.to_string()))?
            .detach();
        track(&commit_id);
        Ok((commit_id, vec![blob_id, tree_id, commit_id], new_fanouts))
    }

    fn publish_root(
        &self,
        lease: &WriterLease,
        expected: Option<&HeadId>,
        env: &CommandEnvelope,
    ) -> PublishOutcome {
        let reject =
            |reason, detail: String| PublishOutcome::Rejected(Rejection { reason, detail });
        if !self.check_lease(lease) {
            return reject(
                RejectReason::LeaseMismatch,
                "lease is not the active writer lease of this journal".into(),
            );
        }
        if let Some(u) = self.unresolved() {
            return reject(
                RejectReason::AdmissionBlocked,
                format!("unresolved unknown publication of command {}", u.command_id),
            );
        }
        let parent_oid = match expected {
            Some(h) => match ObjectId::from_hex(h.id.as_bytes()) {
                Ok(o) => Some(o),
                Err(e) => return reject(RejectReason::InvalidEnvelope, e.to_string()),
            },
            None => None,
        };
        let (commit_id, ids, new_fanouts) = match self
            .write_objects(env, parent_oid)
            .and_then(|(c, ids, nf)| self.sync_objects(&ids, &nf).map(|_| (c, ids, nf)))
        {
            Ok(v) => v,
            Err(StepErr::Crash) => return self.crashed(env, expected, "prepare"),
            Err(StepErr::Fail(d)) => return reject(RejectReason::Preparation, d),
        };
        let _ = (ids, new_fanouts);
        let candidate = commit_id.to_hex().to_string();
        let unknown = |stage: &str, detail: String| {
            let u = UnknownPublication {
                journal_id: self.identity.journal_id.clone(),
                command_id: env.command_id.clone(),
                sequence: env.sequence,
                expected_parent: expected.cloned().unwrap_or(HeadId {
                    sequence: 0,
                    id: String::new(),
                }),
                candidate: candidate.clone(),
                stage: stage.into(),
                detail,
            };
            *self.unresolved.lock().expect("unresolved") = Some(u.clone());
            PublishOutcome::Unknown(u)
        };

        // Strict CAS under the lease.
        let current = match read_authority(&self.dir) {
            Ok(c) => c,
            Err(e) => return reject(RejectReason::Preparation, e.to_string()),
        };
        if current != parent_oid {
            return reject(
                RejectReason::StaleParent,
                format!(
                    "authority is {:?}, expected {:?}",
                    current.map(|c| c.to_hex().to_string()),
                    expected.map(|h| &h.id)
                ),
            );
        }
        let refdir = self.dir.join("refs/pim");
        let lock = refdir.join("authority.lock");
        let target = self.dir.join(AUTHORITY_REF);
        let mut created_lock = false;
        let lock_res = (|| -> std::result::Result<(), StepErr> {
            self.step(PublishStep::CreateLock)?;
            let mut f = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&lock)
                .map_err(|e| StepErr::Fail(format!("CreateLock: {e}")))?;
            created_lock = true;
            self.io_step(PublishStep::WriteLock, || {
                f.write_all(format!("{candidate}\n").as_bytes())
            })?;
            self.io_step(PublishStep::SyncLock, || barrier_fd(&f))
        })();
        match lock_res {
            Ok(()) => {}
            Err(StepErr::Crash) => return self.crashed(env, expected, "lock"),
            Err(StepErr::Fail(d)) => {
                if created_lock {
                    let _ = fs::remove_file(&lock);
                }
                return reject(RejectReason::Preparation, d);
            }
        }
        // Possible authority replacement from here on.
        match self.io_step(PublishStep::Rename, || fs::rename(&lock, &target)) {
            Ok(()) => {}
            Err(StepErr::Crash) => return self.crashed(env, expected, "rename"),
            Err(StepErr::Fail(d)) => return unknown("rename", d),
        }
        match self.io_step(PublishStep::SyncRefDir, || sync_dir(&refdir)) {
            Ok(()) => {}
            Err(StepErr::Crash) => return self.crashed(env, expected, "sync-ref-dir"),
            Err(StepErr::Fail(d)) => return unknown("sync-ref-dir", d),
        }
        let head = HeadId {
            sequence: env.sequence,
            id: candidate.clone(),
        };
        match self.reload() {
            Ok(h) if h == head => {}
            Ok(h) => {
                return unknown(
                    "confirm",
                    format!(
                        "authority is {} after publication, expected {}",
                        h.id, head.id
                    ),
                );
            }
            Err(e) => return unknown("confirm", e.to_string()),
        }
        PublishOutcome::Committed(env.receipt(head))
    }

    /// Simulated process death: no cleanup, handle poisoned.
    fn crashed(
        &self,
        env: &CommandEnvelope,
        expected: Option<&HeadId>,
        stage: &str,
    ) -> PublishOutcome {
        let u = UnknownPublication {
            journal_id: self.identity.journal_id.clone(),
            command_id: env.command_id.clone(),
            sequence: env.sequence,
            expected_parent: expected.cloned().unwrap_or(HeadId {
                sequence: 0,
                id: String::new(),
            }),
            candidate: String::new(),
            stage: format!("simulated-crash:{stage}"),
            detail: "simulated process death; reopen the journal".into(),
        };
        *self.unresolved.lock().expect("unresolved") = Some(u.clone());
        PublishOutcome::Unknown(u)
    }

    /// Re-run every durability barrier of a published root and the ref.
    fn rebarrier(&self, head: &HeadId) -> std::io::Result<()> {
        let id = ObjectId::from_hex(head.id.as_bytes())
            .map_err(|e| std::io::Error::new(ErrorKind::InvalidData, e))?;
        let commit = self
            .repo
            .find_commit(id)
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        let tree = commit
            .tree_id()
            .map_err(|e| std::io::Error::other(e.to_string()))?
            .detach();
        let blob = {
            let t = commit
                .tree()
                .map_err(|e| std::io::Error::other(e.to_string()))?;
            let d = t
                .decode()
                .map_err(|e| std::io::Error::other(e.to_string()))?;
            d.entries
                .first()
                .map(|e| e.oid.to_owned())
                .ok_or_else(|| std::io::Error::other("empty tree"))?
        };
        for o in [blob, tree, id] {
            let p = loose_path(&self.dir, &o);
            sync_file(&p)?;
            sync_dir(p.parent().expect("fan"))?;
        }
        sync_dir(&self.dir.join("objects"))?;
        sync_file(&self.dir.join(AUTHORITY_REF))?;
        sync_dir(&self.dir.join("refs/pim"))
    }
}

impl CommandJournal for GitCommandJournal {
    fn identity(&self) -> Result<JournalIdentity> {
        Ok(self.identity.clone())
    }

    fn head(&self) -> Result<HeadId> {
        self.reload()
    }

    fn acquire_writer(&self, wait: Duration) -> Result<WriterLease> {
        let deadline = Instant::now() + wait;
        let path = self.dir.join(WRITER_LOCK_FILE);
        loop {
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(&path)
                .map_err(Error::Io)?;
            match file.try_lock() {
                Ok(()) => {
                    let mut active = self.active_lease.lock().expect("lease");
                    // A leftover ref lockfile under the exclusive writer
                    // lock belongs to a dead writer: its candidate was never
                    // authority (the rename did not happen).
                    let stale = self.dir.join("refs/pim/authority.lock");
                    if stale.exists() {
                        fs::remove_file(&stale).map_err(Error::Io)?;
                        sync_dir(&self.dir.join("refs/pim")).map_err(Error::Io)?;
                    }
                    let token = self.lease_seq.fetch_add(1, Ordering::SeqCst) + 1;
                    *active = Some(token);
                    return Ok(WriterLease::new(
                        self.identity.journal_id.clone(),
                        token,
                        Box::new(LeaseGuard {
                            _file: file,
                            active: self.active_lease.clone(),
                        }),
                    ));
                }
                Err(std::fs::TryLockError::WouldBlock) => {}
                Err(std::fs::TryLockError::Error(e)) => return Err(Error::Io(e)),
            }
            if Instant::now() >= deadline {
                return Err(Error::DbBusy("command journal writer lease is held".into()));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn envelope(&self, head: &HeadId) -> Result<CommandEnvelope> {
        self.reload()?;
        let cache = self.cache.lock().expect("cache");
        cache
            .chain
            .get(head.sequence as usize)
            .filter(|(h, _)| h == head)
            .map(|(_, e)| e.clone())
            .ok_or_else(|| {
                Error::NotFound(format!("root {} is not on the authority chain", head.id))
            })
    }

    fn history(&self) -> Result<Vec<(HeadId, CommandEnvelope)>> {
        self.reload()?;
        let chain = self.cache.lock().expect("cache").chain.clone();
        validate_chain(&self.identity, &chain)?;
        Ok(chain)
    }

    fn receipt_for_request(&self, key: &str) -> Result<Option<CommandReceipt>> {
        self.reload()?;
        let cache = self.cache.lock().expect("cache");
        Ok(cache.by_request.get(key).map(|i| cache.receipt(*i)))
    }

    fn receipt_for_command(&self, command_id: &str) -> Result<Option<CommandReceipt>> {
        self.reload()?;
        let cache = self.cache.lock().expect("cache");
        Ok(cache.by_command.get(command_id).map(|i| cache.receipt(*i)))
    }

    fn publish(
        &self,
        lease: &WriterLease,
        expected: &HeadId,
        envelope: &CommandEnvelope,
    ) -> PublishOutcome {
        let reject =
            |reason, detail: String| PublishOutcome::Rejected(Rejection { reason, detail });
        if !self.check_lease(lease) {
            return reject(
                RejectReason::LeaseMismatch,
                "lease is not the active writer lease of this journal".into(),
            );
        }
        let head = match self.reload() {
            Ok(h) => h,
            Err(e) => return reject(RejectReason::Preparation, e.to_string()),
        };
        if &head != expected {
            return reject(
                RejectReason::StaleParent,
                format!(
                    "authority head is {}, expected {}",
                    head.sequence, expected.sequence
                ),
            );
        }
        let parent_env = match self.envelope(&head) {
            Ok(e) => e,
            Err(e) => return reject(RejectReason::Preparation, e.to_string()),
        };
        if let Err(e) = validate_successor(&head, &parent_env, envelope) {
            return reject(RejectReason::InvalidEnvelope, e.to_string());
        }
        {
            let cache = self.cache.lock().expect("cache");
            if cache.by_command.contains_key(&envelope.command_id)
                || envelope
                    .request
                    .as_ref()
                    .is_some_and(|r| cache.by_request.contains_key(&r.key))
            {
                return reject(
                    RejectReason::InvalidEnvelope,
                    "command id or request key already published".into(),
                );
            }
        }
        self.publish_root(lease, Some(expected), envelope)
    }

    fn resolve(&self, lease: &WriterLease, unknown: &UnknownPublication) -> Resolution {
        if !self.check_lease(lease) || unknown.journal_id != self.identity.journal_id {
            return Resolution::StillUnknown(unknown.clone());
        }
        let still = |detail: String| {
            let mut u = unknown.clone();
            u.detail = detail;
            Resolution::StillUnknown(u)
        };
        let head = match self.reload() {
            Ok(h) => h,
            Err(e) => return still(format!("authority unreadable: {e}")),
        };
        let found = {
            let cache = self.cache.lock().expect("cache");
            cache
                .by_command
                .get(&unknown.command_id)
                .map(|i| cache.receipt(*i))
        };
        let clear = || *self.unresolved.lock().expect("unresolved") = None;
        match found {
            Some(receipt) => match self.rebarrier(&receipt.head) {
                Ok(()) => {
                    clear();
                    Resolution::Committed(receipt)
                }
                Err(e) => still(format!("durability barrier failed during resolution: {e}")),
            },
            None => {
                // Under the exclusive lease nobody else can rename a lock
                // into place, and a leftover lock is removed: the candidate
                // can never become reachable.
                let lock = self.dir.join("refs/pim/authority.lock");
                if lock.exists()
                    && (fs::remove_file(&lock).is_err()
                        || sync_dir(&self.dir.join("refs/pim")).is_err())
                {
                    return still("could not retire the leftover ref lockfile".into());
                }
                let _ = head;
                clear();
                Resolution::NotPublished
            }
        }
    }
}
