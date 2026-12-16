//! The `edn:PATH` store (ADR 0021): a store kept in an EDN file beside the
//! user's work. The file holds the journal. There is no owner process and
//! no native graph: opening folds the file into the in-memory reference
//! store ([`pim_core::Store`]), and every committed command is appended to
//! the file as one `command` form.
//!
//! * **Open.** [`open`] takes a shared reader or exclusive writer advisory lock on
//!   `NAME.edn.lock` (derived from the canonical path of the store file, so
//!   a symlink to the store contends for the same lock). A gate command can
//!   release it temporarily via [`with_child_access`]. Waiting is bounded ([`DEFAULT_LOCK_TIMEOUT`],
//!   [`LOCK_TIMEOUT_ENV`]) and ends in `db_busy`. An open of an existing
//!   store that is missing is `not_found` and creates nothing, not even
//!   the lock file.
//! * **Create.** An open in create mode writes a missing store file whole:
//!   a header-only file in a temporary file in the same directory, synced,
//!   linked into place without replacing anything, and the directory
//!   synced. A failed creation leaves no file.
//! * **Load.** The store file, then the sidecar log when one exists, are
//!   read and validated by [`pim_document::store_file`]; snapshot records
//!   become the store's base ([`pim_core::Store::open_with_base`]) and the
//!   commands' events are replayed on top. A defect is refused (`wal_error`)
//!   and the files are left byte for byte as they were. A torn tail is
//!   ignored by a handle that only reads.
//! * **Write.** [`EdnJournal`] receives each committed command as one
//!   [`Journal::append_batch`] call. It prints the command, reads the
//!   printed form back and compares it (a command the reader would refuse
//!   is `invalid_args` with nothing written), then appends the line and
//!   syncs before returning. The first write of a handle first removes
//!   stale temporary files, truncates a torn tail and ends a committed
//!   final line that lacks its newline. A command with no events appends
//!   nothing.
//! * **Sidecar.** A command goes to the sidecar log `NAME-log.edn` when
//!   one exists, when the header says `:log :sidecar`, or when the handle
//!   was opened with `--sidecar-log`; otherwise to the store file. A
//!   sidecar that does not exist is created whole by the first such
//!   command, holding its header (the store id and the head and number it
//!   continues from) and that command. A store created with
//!   `--sidecar-log` records `:log :sidecar` in its header. A write that
//!   goes to the sidecar leaves the store file as it is, except for the
//!   tail repair above.
//! * **Compress.** [`compress`] rewrites the store file as its current
//!   state (header, records, snapshot) and removes the sidecar. A sidecar
//!   whose last command is the snapshot's head was already folded by a
//!   compression that crashed before removing it: a reader ignores it and
//!   a writer removes it before its first write.
//! * **Failed write.** A write or sync failure is reported as an error
//!   whose outcome is unknown; the handle then refuses every further write
//!   until the store is reopened, and the next open decides the outcome by
//!   the torn-tail rule.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use pim_core::{Error, Iota, Journal, MemoryJournal, Namespace, ReplicaId, Result, Store};
use pim_document::store_file::{
    self, Command, Defect, LogHeader, LogMode, Sidecar, Snapshot, StoreHeader, Tail,
    print_command_checked, print_log_header_checked, print_record_checked, print_snapshot,
    print_store_header_checked,
};

use crate::redact::{self, Literals, Position};
use crate::store::OpenMode;

/// Default wait for the store lock.
pub const DEFAULT_LOCK_TIMEOUT: Duration = Duration::from_secs(10);

/// Environment variable overriding the lock wait, in milliseconds. This is
/// the one environment read in `pim-app`: it is read where an `edn:` store
/// is opened, so every front end (CLI and bindings) honours it.
pub const LOCK_TIMEOUT_ENV: &str = "PIM_EDN_LOCK_TIMEOUT_MS";

const NO_FAULT: usize = usize::MAX;

/// The lock wait: [`LOCK_TIMEOUT_ENV`] if set, else
/// [`DEFAULT_LOCK_TIMEOUT`]. A value that is not a whole number of
/// milliseconds is `invalid_args`. Read only by [`lock_wait`], when no
/// option decides the wait.
pub fn lock_timeout_from_env() -> Result<Duration> {
    match std::env::var(LOCK_TIMEOUT_ENV) {
        Ok(raw) => raw
            .trim()
            .parse::<u64>()
            .map(Duration::from_millis)
            .map_err(|_| {
                Error::InvalidArgs(format!(
                    "{LOCK_TIMEOUT_ENV}={raw:?}: expected a whole number of milliseconds"
                ))
            }),
        Err(std::env::VarError::NotPresent) => Ok(DEFAULT_LOCK_TIMEOUT),
        Err(e) => Err(Error::InvalidArgs(format!("{LOCK_TIMEOUT_ENV}: {e}"))),
    }
}

/// The lock wait in force for one open of an `edn:` store, in this order:
/// the bound of this thread's active [`LockBudget`] (a value given for one
/// call), then `configured` (the value the handle or locator was opened
/// with, `lock_timeout_ms`), then [`LOCK_TIMEOUT_ENV`], then
/// [`DEFAULT_LOCK_TIMEOUT`]. The environment is not read when an option
/// decides, so an invalid value of the variable is `invalid_args` only when
/// no option overrides it. 0 means one attempt per acquisition.
pub fn lock_wait(configured: Option<u64>) -> Result<Duration> {
    if let Some(ms) = BUDGET.with(|b| b.borrow().as_ref().and_then(|s| s.bound)) {
        return Ok(Duration::from_millis(ms));
    }
    match configured {
        Some(ms) => Ok(Duration::from_millis(ms)),
        None => lock_timeout_from_env(),
    }
}

/// The waiting done so far by the call that owns this thread's budget.
#[derive(Debug, Default)]
struct BudgetState {
    /// A wait given for this call: overrides the handle's value and the
    /// environment ([`lock_wait`]).
    bound: Option<u64>,
    /// Time spent waiting for store locks, summed over the acquisitions.
    waited: Duration,
}

impl BudgetState {
    /// What is left of `wait` for the next acquisition (zero: one attempt).
    fn remaining(&self, wait: Duration) -> Duration {
        wait.saturating_sub(self.waited)
    }

    fn charge(&mut self, waited: Duration) {
        self.waited += waited;
    }
}

thread_local! {
    static BUDGET: std::cell::RefCell<Option<BudgetState>> =
        const { std::cell::RefCell::new(None) };
}

/// One call's budget for waiting on `edn:` store locks.
///
/// While the guard lives, the lock acquisitions on this thread share one
/// wait: each may wait only for what the earlier ones left of the wait in
/// force ([`lock_wait`]), and one that starts with nothing left makes one
/// attempt. The guard is per thread and not `Send`.
///
/// Scopes nest: [`LockBudget::enter`] inside a live budget joins it, and
/// the outermost scope's `bound` decides (an inner `bound` is ignored). So
/// every pim-app and pim-embed entry opens its own scope, and a front end
/// that opens one around several calls places them under one budget, or
/// bounds one call with `bound` without changing the handle's setting.
///
/// Two acquisitions are outside the budget: the re-acquire after a gate
/// child command ([`with_child_access`]) waits up to the full configured
/// wait again and is not charged, because the child's run time is not lock
/// waiting. Without a live budget each acquisition waits the full wait,
/// as the public [`open`], [`import`] and [`compress`] did before.
#[derive(Debug)]
#[must_use = "the budget ends when the guard is dropped"]
pub struct LockBudget {
    outermost: bool,
    _not_send: std::marker::PhantomData<*const ()>,
}

impl LockBudget {
    /// Open a budget on this thread, or join the live one. `bound`: a wait
    /// in whole milliseconds for this call only (highest precedence);
    /// ignored when joining.
    pub fn enter(bound: Option<u64>) -> LockBudget {
        let outermost = BUDGET.with(|b| {
            let mut b = b.borrow_mut();
            if b.is_some() {
                return false;
            }
            *b = Some(BudgetState {
                bound,
                waited: Duration::ZERO,
            });
            true
        });
        LockBudget {
            outermost,
            _not_send: std::marker::PhantomData,
        }
    }

    /// Run `f` under a budget ([`LockBudget::enter`]).
    pub fn scope<T>(bound: Option<u64>, f: impl FnOnce() -> T) -> T {
        let _budget = LockBudget::enter(bound);
        f()
    }

    /// The time this thread's live budget has spent waiting so far.
    pub fn waited() -> Option<Duration> {
        BUDGET.with(|b| b.borrow().as_ref().map(|s| s.waited))
    }
}

impl Drop for LockBudget {
    fn drop(&mut self) {
        if self.outermost {
            BUDGET.with(|b| *b.borrow_mut() = None);
        }
    }
}

fn parent(path: &Path) -> PathBuf {
    match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

fn file_name(path: &Path) -> Result<String> {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(str::to_string)
        .ok_or_else(|| Error::InvalidArgs(format!("{}: not a file path", path.display())))
}

/// Refuse a path that cannot name a store file (`*-log.edn`, or not
/// `NAME.edn`). No file is touched.
pub fn check_path(path: &Path) -> Result<()> {
    store_file::check_store_name(path)
        .map_err(|e| Error::InvalidArgs(format!("edn store {}: {}", path.display(), e.message)))
}

fn sync_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    File::open(dir).and_then(|d| d.sync_all())?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

fn temp_prefix(path: &Path) -> Result<String> {
    Ok(format!(".{}.tmp-", file_name(path)?))
}

/// Remove temporary files an interrupted creation or compression left next
/// to `path`. Only a lock holder writes them, so under the lock every one
/// is stale.
fn clean_temps(path: &Path) {
    let Ok(prefix) = temp_prefix(path) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(parent(path)) else {
        return;
    };
    for e in entries.flatten() {
        if e.file_name()
            .to_str()
            .is_some_and(|n| n.starts_with(&prefix))
        {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// [`clean_temps`] for a redacting compression. Match the names written
/// by the journal and compress so a neighboring store is left alone.
fn clean_temps_checked(path: &Path) -> Result<()> {
    let prefix = temp_prefix(path)?;
    for e in std::fs::read_dir(parent(path))? {
        let e = e?;
        let name = e.file_name();
        let is_temp = name
            .to_str()
            .and_then(|name| name.strip_prefix(&prefix))
            .and_then(|suffix| suffix.split_once('-'))
            .is_some_and(|(pid, nonce)| {
                !pid.is_empty()
                    && pid.bytes().all(|byte| byte.is_ascii_digit())
                    && nonce.len() == 16
                    && nonce
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            });
        if is_temp {
            match std::fs::remove_file(e.path()) {
                Ok(()) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => {
                    return Err(Error::Io(std::io::Error::new(
                        err.kind(),
                        format!(
                            "{}: the temporary file could not be removed and may hold a \
                             redacted value: {err}",
                            e.path().display()
                        ),
                    )));
                }
            }
        }
    }
    Ok(())
}

/// Create `path` with `bytes`, whole or not at all: a temporary file in the
/// same directory is written and synced, linked to `path` (which fails if
/// anything is there), removed, and the directory synced. Call only while
/// holding the lock.
fn create_whole(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = parent(path);
    let mut rnd = [0u8; 8];
    getrandom::fill(&mut rnd).map_err(|e| Error::Internal(format!("temp name: {e}")))?;
    let hex: String = rnd.iter().map(|b| format!("{b:02x}")).collect();
    let tmp = dir.join(format!(
        "{}{}-{hex}",
        temp_prefix(path)?,
        std::process::id()
    ));
    let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    let written = f.write_all(bytes).and_then(|_| f.sync_all());
    drop(f);
    let linked = written.and_then(|_| std::fs::hard_link(&tmp, path));
    let _ = std::fs::remove_file(&tmp);
    linked?;
    sync_dir(&dir)?;
    Ok(())
}

/// An advisory lock on `NAME.edn.lock`, released on drop. The
/// lock file is never deleted.
#[derive(Debug)]
struct Lock {
    file: File,
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

/// Take the store's lock, waiting up to the wait in force `timeout`, less
/// what this thread's [`LockBudget`] has already spent.
fn lock(store: &Path, timeout: Duration, shared: bool) -> Result<Lock> {
    lock_charged(store, timeout, shared, true)
}

/// [`lock`], waiting the full `timeout` and charging nothing to the budget
/// when `budgeted` is false.
fn lock_charged(store: &Path, timeout: Duration, shared: bool, budgeted: bool) -> Result<Lock> {
    let path = store_file::lock_path(store);
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&path)?;
    let budgeted = budgeted && BUDGET.with(|b| b.borrow().is_some());
    let remaining = if budgeted {
        BUDGET.with(|b| {
            b.borrow()
                .as_ref()
                .map_or(timeout, |s| s.remaining(timeout))
        })
    } else {
        timeout
    };
    let start = Instant::now();
    let outcome = loop {
        let attempt = if shared {
            file.try_lock_shared()
        } else {
            file.try_lock()
        };
        match attempt {
            Ok(()) => break Ok(()),
            Err(TryLockError::WouldBlock) => {
                let elapsed = start.elapsed();
                if elapsed >= remaining {
                    break Err(None);
                }
                std::thread::sleep((remaining - elapsed).min(Duration::from_millis(5)));
            }
            Err(TryLockError::Error(e)) => break Err(Some(e)),
        }
    };
    let elapsed = start.elapsed();
    let waited = if budgeted {
        BUDGET.with(|b| {
            let mut b = b.borrow_mut();
            let s = b.as_mut().expect("live budget");
            s.charge(elapsed);
            s.waited
        })
    } else {
        elapsed
    };
    match outcome {
        Ok(()) => Ok(Lock { file }),
        Err(Some(e)) => Err(e.into()),
        Err(None) => Err(lock_wait_error(store, &path, waited, timeout)),
    }
}

/// The `db_busy` of a lock wait that ran out: the message and
/// `waited_ms` give the time this call actually waited, `lock_timeout_ms`
/// the wait in force.
fn lock_wait_error(store: &Path, lock: &Path, waited: Duration, timeout: Duration) -> Error {
    let waited_ms = u64::try_from(waited.as_millis()).unwrap_or(u64::MAX);
    let lock_timeout_ms = u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX);
    Error::LockWait {
        message: format!(
            "{} is in use by another process (waited {waited_ms} ms for {}; lock wait \
             {lock_timeout_ms} ms)",
            store.display(),
            lock.display()
        ),
        waited_ms,
        lock_timeout_ms,
    }
}

/// A refused store file or sidecar, as a core error. The message names the
/// file and the byte offset.
fn defect(path: &Path, e: &store_file::StoreFileError) -> Error {
    Error::Wal(format!(
        "{}: {e}; the store was refused and nothing was changed",
        path.display()
    ))
}

/// The journal of an open `edn:` store: the events after the snapshot,
/// in memory, and the file they are appended to.
///
/// It holds the store's lock for as long as it lives.
#[derive(Debug)]
pub struct EdnJournal {
    /// Canonical path of the store file.
    path: PathBuf,
    /// The store file's header.
    header: StoreHeader,
    /// Canonical path of the sidecar log, whether or not it exists.
    sidecar_path: PathBuf,
    /// Whether a live sidecar exists. Commands are then appended to it.
    sidecar_live: bool,
    /// Whether commands go to the sidecar: one is live, the header says
    /// `:log :sidecar`, or the handle was opened with `--sidecar-log`. A
    /// sidecar that does not exist is created by the first command.
    to_sidecar: bool,
    /// Tails to repair before the first write: `(file, tail)`.
    repairs: Vec<(PathBuf, Tail)>,
    /// A sidecar that was already folded into the snapshot; removed before
    /// the first write.
    folded: Option<PathBuf>,
    /// True until the first write has done its housekeeping.
    first_write: bool,
    /// Head after the last committed command.
    head: String,
    /// Number of the last committed command.
    seq: u64,
    /// Events after the snapshot, for replay.
    events: MemoryJournal,
    /// Commands after the snapshot that this handle loaded.
    loaded_commands: usize,
    /// Set by a failed write: why this handle refuses further writes.
    failed: Option<String>,
    /// Fault injection: write only this many bytes of the next command,
    /// then fail ([`NO_FAULT`] for none).
    fault: AtomicUsize,
    lock: std::sync::Mutex<Option<Lock>>,
    read_only: bool,
    timeout: Duration,
}

impl EdnJournal {
    /// Canonical path of the store file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The store file's header.
    pub fn header(&self) -> &StoreHeader {
        &self.header
    }

    /// Head after the last committed command.
    pub fn head(&self) -> &str {
        &self.head
    }

    /// Number of the last committed command (0 for a store with none).
    pub fn seq(&self) -> u64 {
        self.seq
    }

    /// True once a write has failed: the handle refuses further writes.
    pub fn is_failed(&self) -> bool {
        self.failed.is_some()
    }

    /// Fault injection for crash tests: the next append writes only the
    /// first `bytes` bytes of its command line and then fails.
    #[doc(hidden)]
    pub fn inject_append_failure(&self, bytes: usize) {
        self.fault.store(bytes, Ordering::SeqCst);
    }

    /// Housekeeping before a handle's first write, under the lock: remove
    /// stale temporary files and a folded sidecar, truncate a torn tail,
    /// and end a committed final line that lacks its newline.
    fn prepare(&mut self) -> std::io::Result<()> {
        clean_temps(&self.path);
        clean_temps(&self.sidecar_path);
        if let Some(folded) = self.folded.take() {
            std::fs::remove_file(&folded)?;
            sync_dir(&parent(&folded))?;
        }
        for (file, tail) in std::mem::take(&mut self.repairs) {
            match tail {
                Tail::Clean => {}
                Tail::Torn { offset } => {
                    let f = OpenOptions::new().write(true).open(&file)?;
                    f.set_len(offset as u64)?;
                    f.sync_all()?;
                }
                Tail::Unterminated { .. } => {
                    let mut f = OpenOptions::new().append(true).open(&file)?;
                    f.write_all(b"\n")?;
                    f.sync_all()?;
                }
            }
        }
        Ok(())
    }

    /// The file the next command goes to.
    fn target(&self) -> &Path {
        if self.to_sidecar {
            &self.sidecar_path
        } else {
            &self.path
        }
    }

    /// Append one printed command line and sync it. When the command goes
    /// to a sidecar that does not exist, the sidecar is created whole with
    /// its header (this store, the head and number it continues from) and
    /// the command; the store file is not touched.
    fn write(&mut self, line: &str) -> std::io::Result<()> {
        if self.first_write {
            self.prepare()?;
            self.first_write = false;
        }
        if self.to_sidecar && !self.sidecar_live {
            if self.fault.swap(NO_FAULT, Ordering::SeqCst) != NO_FAULT {
                return Err(std::io::Error::other("injected append failure"));
            }
            let header = print_log_header_checked(&LogHeader {
                store: self.header.id.clone(),
                base: self.head.clone(),
                seq: self.seq,
            })
            .map_err(|e| std::io::Error::other(e.message))?;
            create_whole(&self.sidecar_path, format!("{header}{line}").as_bytes()).map_err(
                |e| match e {
                    Error::Io(e) => e,
                    other => std::io::Error::other(other.to_string()),
                },
            )?;
            self.sidecar_live = true;
            return Ok(());
        }
        let mut f = OpenOptions::new().write(true).open(self.target())?;
        f.seek(SeekFrom::End(0))?;
        let fault = self.fault.swap(NO_FAULT, Ordering::SeqCst);
        if fault != NO_FAULT {
            let part = &line.as_bytes()[..fault.min(line.len())];
            f.write_all(part)?;
            f.sync_all()?;
            return Err(std::io::Error::other("injected append failure"));
        }
        f.write_all(line.as_bytes())?;
        f.sync_all()
    }
}

/// Run a gate against the staged transaction while children can open the committed store.
/// A competing append, compression or tail repair invalidates the parent's journal offsets.
/// Discard the staged command in that case and leave the handle unable to append.
pub(crate) fn with_child_access<T>(
    store: &mut Store<EdnJournal>,
    run: impl FnOnce(&mut Store<EdnJournal>) -> Result<T>,
) -> Result<T> {
    use pim_core::Transactional;
    let journal = store.journal();
    if !store.in_transaction() || journal.read_only || journal.is_failed() {
        return Err(Error::Conflict(
            "gate execution needs an active EDN writer transaction".into(),
        ));
    }
    let mut held = journal.lock.lock().expect("EDN lock state");
    if held.is_none() {
        return Err(Error::Conflict(
            "EDN snapshot is stale; reopen the store".into(),
        ));
    }
    let before = journal.file_digests()?;
    drop(held.take());
    drop(held);
    let result = run(store);
    let journal = store.journal();
    // Not charged to the call's budget: the child's run time was not lock
    // waiting, and failing here would lose the child's result.
    let guard = lock_charged(&journal.path, journal.timeout, false, false)?;
    if journal.file_digests()? != before {
        return Err(Error::Conflict(
            "EDN store changed during gate execution; gate result discarded".into(),
        ));
    }
    *journal.lock.lock().expect("EDN lock state") = Some(guard);
    result
}

impl EdnJournal {
    fn file_digests(&self) -> Result<([u8; 64], Option<[u8; 64]>)> {
        use blake2::{Blake2b512, Digest};
        fn digest(mut file: File) -> Result<[u8; 64]> {
            let mut hash = Blake2b512::new();
            std::io::copy(&mut file, &mut hash)?;
            Ok(hash.finalize().into())
        }
        let store = digest(File::open(&self.path)?)?;
        let log = match File::open(&self.sidecar_path) {
            Ok(file) => Some(digest(file)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        Ok((store, log))
    }
}

impl Journal for EdnJournal {
    fn append(&mut self, ns: &Namespace, iotas: &[Iota]) -> Result<()> {
        self.append_batch(&[(ns.clone(), iotas.to_vec())])
    }

    /// One committed command: appended as one `command` form, or not at
    /// all.
    fn append_batch(&mut self, sections: &[(Namespace, Vec<Iota>)]) -> Result<()> {
        for (ns, iotas) in sections {
            if let Some(stray) = iotas.iter().find(|i| &i.ns != ns) {
                return Err(Error::InvalidArgs(format!(
                    "iota namespace {} does not match journal namespace {ns}",
                    stray.ns
                )));
            }
        }
        let events: Vec<Iota> = sections.iter().flat_map(|(_, v)| v.clone()).collect();
        if events.is_empty() {
            return Ok(());
        }
        if self.read_only {
            return Err(Error::Unsupported(
                "cannot write through a read-only EDN handle".into(),
            ));
        }
        if self.lock.get_mut().expect("EDN lock state").is_none() {
            return Err(Error::Conflict(
                "EDN snapshot no longer owns its writer lock; reopen the store".into(),
            ));
        }
        if let Some(why) = &self.failed {
            return Err(Error::Wal(format!(
                "{}: this handle saw a failed write ({why}) and refuses further writes; \
                 reopen the store",
                self.path.display()
            )));
        }
        let command = Command {
            seq: self.seq + 1,
            parent: self.head.clone(),
            events,
        };
        // Read back and compare before anything is written.
        let line = print_command_checked(&command).map_err(|e| {
            Error::InvalidArgs(format!(
                "the command cannot be written to an EDN store: {}",
                e.message
            ))
        })?;
        if let Err(e) = self.write(&line) {
            let why = format!("writing {}: {e}", self.target().display());
            self.failed = Some(why.clone());
            return Err(Error::Io(std::io::Error::new(
                e.kind(),
                format!(
                    "{why}; the outcome of this command is unknown and is decided when the \
                     store is next opened"
                ),
            )));
        }
        self.events.append_batch(sections)?;
        self.head = command.digest();
        self.seq = command.seq;
        Ok(())
    }

    fn replay(&self, ns: &Namespace) -> Result<Vec<Iota>> {
        self.events.replay(ns)
    }

    fn namespaces(&self) -> Result<Vec<Namespace>> {
        self.events.namespaces()
    }
}

/// The canonical path of the store file and whether it exists. In create
/// mode a missing parent directory is created, as for a `ladybug:` store.
fn locate(path: &Path, mode: OpenMode) -> Result<(PathBuf, bool)> {
    if path.exists() {
        return Ok((std::fs::canonicalize(path)?, true));
    }
    if mode != OpenMode::Create {
        return Err(Error::NotFound(format!("store edn:{}", path.display())));
    }
    if std::fs::symlink_metadata(path).is_ok() {
        return Err(Error::InvalidArgs(format!(
            "edn store {}: a symlink to a file that does not exist",
            path.display()
        )));
    }
    let dir = parent(path);
    std::fs::create_dir_all(&dir)?;
    Ok((std::fs::canonicalize(dir)?.join(file_name(path)?), false))
}

/// Open the `edn:` store at `path` for `replica`, waiting up to `timeout`
/// for its lock (see the module docs).
pub fn open(
    path: &Path,
    replica: ReplicaId,
    mode: OpenMode,
    timeout: Duration,
    sidecar_log: bool,
) -> Result<Store<EdnJournal>> {
    check_path(path)?;
    let (path, _) = locate(path, mode)?;
    // The canonical name decides: a symlink may point at anything.
    check_path(&path)?;
    let read_only = mode == OpenMode::ReadOnly;
    let guard = lock(&path, timeout, read_only)?;
    if !path.exists() {
        if mode != OpenMode::Create {
            // Removed while this open waited for the lock.
            return Err(Error::NotFound(format!("store edn:{}", path.display())));
        }
        clean_temps(&path);
        let id = crate::document::new_uuid_v4().map_err(|e| Error::Internal(e.to_string()))?;
        let header = print_store_header_checked(&StoreHeader {
            id,
            log: if sidecar_log {
                LogMode::Sidecar
            } else {
                LogMode::Inline
            },
        })
        .map_err(|e| Error::Internal(e.to_string()))?;
        create_whole(&path, header.as_bytes())?;
    }

    let sidecar_path = store_file::sidecar_path(&path);
    let bytes = read_store_bytes(&path)?;
    let sidecar_bytes = read_sidecar(&sidecar_path)?;
    let content = parse_store(&path, &bytes, &sidecar_path, sidecar_bytes.as_deref())?;

    let mut events = MemoryJournal::new();
    let mut loaded_commands = 0;
    for command in content.commands() {
        loaded_commands += 1;
        for e in &command.events {
            events.append(&e.ns, std::slice::from_ref(e))?;
        }
    }
    let mut repairs = vec![(path.clone(), content.file.tail)];
    let (sidecar_live, folded) = match &content.sidecar {
        Sidecar::Absent => (false, None),
        Sidecar::Live(log) => {
            repairs.push((sidecar_path.clone(), log.tail));
            (true, None)
        }
        Sidecar::Folded(_) => (false, Some(sidecar_path.clone())),
    };
    let to_sidecar = sidecar_live || sidecar_log || content.file.header.log == LogMode::Sidecar;
    let journal = EdnJournal {
        header: content.file.header.clone(),
        sidecar_path,
        sidecar_live,
        to_sidecar,
        repairs,
        folded,
        first_write: true,
        head: content.head(),
        seq: content.seq(),
        events,
        loaded_commands,
        failed: None,
        fault: AtomicUsize::new(NO_FAULT),
        lock: std::sync::Mutex::new(Some(guard)),
        read_only,
        timeout,
        path,
    };
    Store::open_with_base(journal, replica, content.base()).inspect(|_| trace_load("live"))
}

/// Opt-in benchmark probe at physical load boundaries, independent of query dispatch.
fn trace_load(kind: &str) {
    if std::env::var_os("PIM_EDN_LOAD_TRACE").as_deref() == Some(std::ffi::OsStr::new("1")) {
        let _ = writeln!(std::io::stderr().lock(), "pim-edn-load {kind}");
    }
}

/// The main file may disappear between path resolution and lock acquisition.
fn read_store_bytes(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Error::NotFound(format!("store edn:{}", path.display())),
        _ => e.into(),
    })
}

fn read_sidecar(path: &Path) -> Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn parse_store(
    path: &Path,
    bytes: &[u8],
    sidecar: &Path,
    log: Option<&[u8]>,
) -> Result<store_file::StoreContent> {
    store_file::read_store(bytes, log).map_err(|e| {
        let file = match e.file {
            store_file::FileKind::Store => path,
            store_file::FileKind::Sidecar => sidecar,
        };
        if e.defect == Defect::BadName {
            Error::InvalidArgs(e.to_string())
        } else {
            defect(file, &e)
        }
    })
}

fn captured_file(content: store_file::StoreContent) -> store_file::StoreFile {
    let mut file = content.file;
    if let Sidecar::Live(log) = content.sidecar {
        file.commands.extend(log.commands);
    }
    file.tail = Tail::Clean;
    file
}

/// Copy the main file and sidecar under the same lock used by EDN writers.
/// Parsing, replay and subsequent queries only need the owned bytes.
pub(crate) fn capture_committed(path: &Path, timeout: Duration) -> Result<store_file::StoreFile> {
    check_path(path)?;
    let (path, _) = locate(path, OpenMode::ReadOnly)?;
    check_path(&path)?;
    let sidecar = store_file::sidecar_path(&path);
    let (bytes, log) = {
        let _guard = lock(&path, timeout, true)?;
        (read_store_bytes(&path)?, read_sidecar(&sidecar)?)
    };
    let content = parse_store(&path, &bytes, &sidecar, log.as_deref())?;
    trace_load("capture");
    Ok(captured_file(content))
}

/// A detached, read-only graph and the EDN chain position that produced it.
pub struct ReadSession {
    store: Store<MemoryJournal>,
    pub store_id: String,
    pub head: String,
    pub seq: u64,
}

impl ReadSession {
    pub fn open(path: &Path, replica: ReplicaId, timeout: Duration) -> Result<Self> {
        let file = capture_committed(path, timeout)?;
        Ok(Self {
            store: replay_file(&file, replica)?,
            head: file.head(),
            seq: file.seq(),
            store_id: file.header.id,
        })
    }

    pub fn into_store(self) -> Store<MemoryJournal> {
        self.store
    }

    pub fn store(&self) -> &Store<MemoryJournal> {
        &self.store
    }
}

/// Lock-free offline inspection may see a complete command before the writer
/// has synced it (#84). Use `capture_committed` for a synchronized head.
/// Compression atomically replaces the main file before removing
/// the folded sidecar. Bracket the sidecar read with matching main-file reads
/// so a capture cannot miss commands during that transition.
pub(crate) fn capture(path: &Path, mut bytes: Vec<u8>) -> Result<store_file::StoreFile> {
    check_path(path)?;
    let sidecar = store_file::sidecar_path(path);
    for _ in 0..4 {
        let log = read_sidecar(&sidecar)?;
        let after = std::fs::read(path)?;
        if after != bytes {
            bytes = after;
            continue;
        }
        return Ok(captured_file(parse_store(
            path,
            &bytes,
            &sidecar,
            log.as_deref(),
        )?));
    }
    Err(Error::DbBusy(format!(
        "{} changed during capture",
        path.display()
    )))
}

/// Replay the retained command suffix on top of the snapshot's records and
/// clock. This is also the semantic validation used before an archive restore.
pub(crate) fn replay_file(
    file: &store_file::StoreFile,
    replica: ReplicaId,
) -> Result<Store<MemoryJournal>> {
    let mut journal = MemoryJournal::new();
    for event in file.commands.iter().flat_map(|command| &command.events) {
        journal.append(&event.ns, std::slice::from_ref(event))?;
    }
    let base = file
        .snapshot
        .as_ref()
        .map(|s| s.base.clone())
        .unwrap_or_default();
    Store::open_with_base(journal, replica, base)
}

/// Exact EDN restore keeps the identity and chain. A fork starts a new chain
/// at its own genesis, using the captured snapshot as the initial state at
/// sequence zero, then renumbering and rechaining the retained commands.
pub(crate) fn import_archive(
    path: &Path,
    timeout: Duration,
    sidecar_log: bool,
    mut file: store_file::StoreFile,
    fork: bool,
) -> Result<Imported> {
    if fork {
        file.header.id =
            crate::document::new_uuid_v4().map_err(|e| Error::Internal(e.to_string()))?;
        let mut head = file.genesis();
        if let Some(snapshot) = &mut file.snapshot {
            snapshot.seq = 0;
            snapshot.head = head.clone();
        }
        for (index, command) in file.commands.iter_mut().enumerate() {
            command.seq = index as u64 + 1;
            command.parent = head;
            head = command.digest();
        }
    }
    if sidecar_log {
        file.header.log = LogMode::Sidecar;
    }
    let text = file.print().map_err(|e| Error::InvalidArgs(e.message))?;
    if store_file::read_store_file(text.as_bytes()).map_err(|e| defect(path, &e))? != file {
        return Err(Error::Internal(
            "archive did not round-trip through EDN".into(),
        ));
    }
    replay_file(&file, ReplicaId::new("import"))?;
    Ok(Imported {
        path: publish_import(path, timeout, text.as_bytes())?,
        head: file.head(),
        id: file.header.id,
        log: file.header.log,
        commands: file.commands.len(),
        events: file.commands.iter().map(|c| c.events.len()).sum(),
    })
}

/// What [`import`] created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    /// Canonical path of the new store file.
    pub path: PathBuf,
    /// The new store's id.
    pub id: String,
    /// The header's `:log` setting.
    pub log: LogMode,
    /// Command forms written.
    pub commands: usize,
    /// Events in them.
    pub events: usize,
    /// Head after the last command.
    pub head: String,
}

/// Create a new `edn:` store at `path` holding `commands` (ADR 0021,
/// Entering and leaving): each inner vector is one command's events, in
/// order, written as one `command` form chained from the genesis of a new
/// store id. Events are carried as they are (identifiers, actors, replicas
/// and timestamps); a command without events is not written.
///
/// The whole file is printed and checked first (every command read back,
/// the file validated, its events replayed), so a source that cannot be
/// represented is refused before anything is touched. The file is then
/// created whole under the store's lock: a temporary file in the same
/// directory, synced, linked into place without replacing anything, and
/// the directory synced. An existing destination is `conflict` and is left
/// as it is. All commands go to the store file; `sidecar_log` only records
/// `:log :sidecar` in the header.
pub fn import(
    path: &Path,
    timeout: Duration,
    sidecar_log: bool,
    commands: &[Vec<Iota>],
) -> Result<Imported> {
    check_path(path)?;
    if std::fs::symlink_metadata(path).is_ok() {
        return Err(import_conflict(path));
    }
    let unfit = |e: store_file::FormError| {
        Error::InvalidArgs(format!(
            "the export cannot be written to an EDN store: {}",
            e.message
        ))
    };
    let header = StoreHeader {
        id: crate::document::new_uuid_v4().map_err(|e| Error::Internal(e.to_string()))?,
        log: if sidecar_log {
            LogMode::Sidecar
        } else {
            LogMode::Inline
        },
    };
    let mut text = print_store_header_checked(&header).map_err(unfit)?;
    let mut head = store_file::genesis_head(&header.id);
    let mut journal = MemoryJournal::new();
    let (mut seq, mut events) = (0u64, 0usize);
    for command in commands.iter().filter(|c| !c.is_empty()) {
        seq += 1;
        let form = Command {
            seq,
            parent: head,
            events: command.clone(),
        };
        text.push_str(&print_command_checked(&form).map_err(unfit)?);
        head = form.digest();
        events += command.len();
        for e in command {
            journal.append(&e.ns, std::slice::from_ref(e))?;
        }
    }
    // The file must validate and its events must replay before it exists.
    let read = store_file::read_store_file(text.as_bytes())
        .map_err(|e| Error::Internal(format!("the imported store does not validate: {e}")))?;
    if read.head() != head || read.seq() != seq || read.tail != Tail::Clean {
        return Err(Error::Internal(
            "the imported store does not read back as written".into(),
        ));
    }
    Store::open(journal, ReplicaId::new("import"))?;

    Ok(Imported {
        path: publish_import(path, timeout, text.as_bytes())?,
        id: header.id,
        log: header.log,
        commands: seq as usize,
        events,
        head,
    })
}

fn import_conflict(path: &Path) -> Error {
    Error::Conflict(format!(
        "{} exists; graph import needs a fresh edn: destination",
        path.display()
    ))
}

fn publish_import(path: &Path, timeout: Duration, bytes: &[u8]) -> Result<PathBuf> {
    check_path(path)?;
    let (path, present) = locate(path, OpenMode::Create)?;
    check_path(&path)?;
    if present {
        return Err(import_conflict(&path));
    }
    let _guard = lock(&path, timeout, false)?;
    for dest in [&path, &store_file::sidecar_path(&path)] {
        match std::fs::symlink_metadata(dest) {
            Ok(_) => return Err(import_conflict(dest)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    clean_temps(&path);
    create_whole(&path, bytes).map_err(|e| match e {
        Error::Io(io) if io.kind() == std::io::ErrorKind::AlreadyExists => import_conflict(&path),
        other => other,
    })?;
    Ok(path)
}

/// What [`compress`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compressed {
    /// Canonical path of the store file.
    pub path: PathBuf,
    /// The header's `:log` setting after the compression.
    pub log: LogMode,
    /// Commands folded into the snapshot (store file and sidecar).
    pub commands: usize,
    /// Events of those commands.
    pub events: usize,
    /// Records written.
    pub records: usize,
    /// Size of the store file plus its sidecar before.
    pub bytes_before: u64,
    /// Size of the store file after.
    pub bytes_after: u64,
    /// Whether a sidecar was removed.
    pub sidecar_removed: bool,
    /// False when the store file was already exactly its compressed form
    /// and had no sidecar: nothing was written.
    pub rewritten: bool,
    /// What a redaction did; `None` when none was requested.
    pub redaction: Option<Redaction>,
}

/// What the redaction of a [`compress_redacting`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redaction {
    /// Replaced values per literal, in literal order.
    pub matched: Vec<u64>,
    /// Per literal: whether its bytes (raw or in the printed form) were in
    /// the store file or its sidecar before the rewrite.
    pub present_before: Vec<bool>,
    /// One entry per replaced value.
    pub positions: Vec<Position>,
}

/// Rewrite the `edn:` store at `path` as its current state (ADR 0021,
/// Compress): header, one record per node and a snapshot, with no
/// commands; then remove the sidecar. `log` changes the header's `:log`
/// setting; `None` keeps it. The store id is kept, and the snapshot
/// records the head and number of the last command it covers, so the next
/// command chains from it.
///
/// The whole operation holds the store's lock. The new file is written
/// beside the store file (the canonical path, so a symlink is followed and
/// stays), every record form is read back and compared as it is printed,
/// the file is synced, read back whole and checked to load to the same
/// records and clock as the store it replaces, renamed over the store
/// file, and the directory synced; only then is the sidecar removed and
/// the directory synced again. A store that fails validation is refused
/// and nothing is changed.
pub fn compress(path: &Path, timeout: Duration, log: Option<LogMode>) -> Result<Compressed> {
    compress_redacting(path, timeout, log, None)
}

/// The definition digest of every live process node of `base`, in any
/// namespace, computed as a run's load computes it
/// ([`crate::process::read_definition`], then the graph's digest). A
/// definition that does not read is recorded by its error, so a redaction
/// that changes how it fails is caught as well.
fn definition_digests(
    base: &pim_core::BaseState,
    replica: &ReplicaId,
) -> Result<std::collections::BTreeMap<pim_core::NodeId, std::result::Result<String, String>>> {
    let store = Store::open_with_base(MemoryJournal::new(), replica.clone(), base.clone())?;
    let mut out = std::collections::BTreeMap::new();
    for record in &base.records {
        let node = &record.node;
        if node.tombstoned || node.kind != pim_document::process::PROCESS_KIND {
            continue;
        }
        let digest = crate::process::read_definition(&store, node.id)
            .map(|d| d.graph.digest())
            .map_err(|e| e.to_string());
        out.insert(node.id, digest);
    }
    Ok(out)
}

/// [`compress`], and with `literals` a redaction (#76): every value
/// position of the records that contains a literal is written as
/// [`crate::redact::REDACTION_MARKER`] (see [`crate::redact`]).
///
/// The command is refused with `invalid_args`, and nothing is written, when
/// a literal occurs in a structure position, when the records read back
/// from the text to be written still hold one, or when the bytes of that
/// text contain one (raw or in the printed form). The byte search is the
/// authority: it also covers the header, the snapshot line and a literal
/// given in the file's escaped form. It runs on the existing file when
/// that already equals its compressed form.
///
/// Before success is reported, every temporary file left beside the store
/// under the store file's or the sidecar's name is removed, since one left
/// by an interrupted run can hold a literal. A process killed between the
/// rename and the removal of the sidecar leaves the sidecar with the
/// values in it: a reader ignores it, the next write removes it, and so
/// does the next compression.
pub fn compress_redacting(
    path: &Path,
    timeout: Duration,
    log: Option<LogMode>,
    literals: Option<&Literals>,
) -> Result<Compressed> {
    let replica = ReplicaId::new("compress");
    let store = open(path, replica.clone(), OpenMode::Existing, timeout, false)?;
    let journal = store.journal();
    let path = journal.path.clone();
    let sidecar_path = journal.sidecar_path.clone();
    let mut base = store.base_state();
    let replaced = match literals {
        None => None,
        Some(literals) => {
            let digests = definition_digests(&base, &replica)?;
            let replaced = redact::redact_records(&mut base.records, literals);
            let found = redact::scan_records(&base.records, literals)?;
            if !found.is_empty() || !replaced.protected.is_empty() {
                return Err(redact::refuse_structure(
                    &found,
                    &replaced.protected,
                    literals,
                ));
            }
            // Second line of defence: no definition digest may differ.
            let after = definition_digests(&base, &replica)?;
            let changed: Vec<String> = digests
                .iter()
                .filter(|(id, digest)| after.get(*id) != Some(*digest))
                .map(|(id, _)| id.to_hex())
                .collect();
            if !changed.is_empty() || digests.len() != after.len() {
                return Err(redact::refuse_digest(&changed, literals));
            }
            Some(replaced)
        }
    };
    let header = StoreHeader {
        id: journal.header.id.clone(),
        log: log.unwrap_or(journal.header.log),
    };
    let snapshot = Snapshot {
        head: journal.head.clone(),
        seq: journal.seq,
        base: base.clone(),
    };
    let form = |e: store_file::FormError| {
        Error::Internal(format!(
            "{}: the store's state cannot be written as a compressed file: {}",
            path.display(),
            e.message
        ))
    };
    let mut text = print_store_header_checked(&header).map_err(form)?;
    for record in &base.records {
        text.push_str(&print_record_checked(record).map_err(form)?);
    }
    text.push_str(&print_snapshot(&snapshot).map_err(form)?);

    let before = std::fs::read(&path)?;
    let sidecar_len = match std::fs::metadata(&sidecar_path) {
        Ok(m) => Some(m.len()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let redaction = match (literals, replaced) {
        (Some(literals), Some(replaced)) => {
            // The records as the new file holds them, then the file's bytes.
            let read = store_file::read_store_file(text.as_bytes()).map_err(|e| {
                Error::Internal(format!(
                    "{}: the compressed text does not read back ({e}); the store was not changed",
                    path.display()
                ))
            })?;
            let records = read.snapshot.map(|s| s.base.records).unwrap_or_default();
            let found = redact::scan_records(&records, literals)?;
            if !found.is_empty() {
                return Err(redact::refuse_structure(&found, &[], literals));
            }
            let still = literals.in_bytes(text.as_bytes());
            if still.contains(&true) {
                return Err(redact::refuse_bytes(&still, literals));
            }
            let mut present_before = literals.in_bytes(&before);
            if sidecar_len.is_some() {
                let in_sidecar = literals.in_bytes(&std::fs::read(&sidecar_path)?);
                for (p, s) in present_before.iter_mut().zip(in_sidecar) {
                    *p |= s;
                }
            }
            Some(Redaction {
                matched: replaced.matched,
                present_before,
                positions: replaced.positions,
            })
        }
        _ => None,
    };
    let redacting = redaction.is_some();
    let dir = parent(&path);
    // A temporary file under either name can hold a literal.
    let clean_all = || -> Result<()> {
        clean_temps_checked(&path)?;
        clean_temps_checked(&sidecar_path)?;
        sync_dir(&dir)?;
        Ok(())
    };
    let mut report = Compressed {
        path: path.clone(),
        log: header.log,
        commands: journal.loaded_commands,
        events: journal.events.len(),
        records: base.records.len(),
        bytes_before: before.len() as u64 + sidecar_len.unwrap_or(0),
        bytes_after: text.len() as u64,
        sidecar_removed: sidecar_len.is_some(),
        rewritten: true,
        redaction,
    };
    if before == text.as_bytes() && sidecar_len.is_none() {
        // With a redaction: no value was replaced (the text would differ),
        // and the byte search above ran on this very text.
        report.rewritten = false;
        if redacting {
            clean_all()?;
        }
        return Ok(report);
    }

    // The new file must load to the state it replaces before it replaces it.
    let check = |bytes: &[u8]| -> Result<()> {
        let wrong = |why: &str| {
            Error::Internal(format!(
                "{}: the compressed file does not load to the same state ({why}); \
                 the store was not changed",
                path.display()
            ))
        };
        let read = store_file::read_store_file(bytes).map_err(|e| wrong(&e.to_string()))?;
        if read.header != header || !read.commands.is_empty() || read.tail != Tail::Clean {
            return Err(wrong("header, commands or tail"));
        }
        if read.snapshot.as_ref() != Some(&snapshot) {
            return Err(wrong("snapshot"));
        }
        let loaded = Store::open_with_base(MemoryJournal::new(), replica.clone(), base.clone())?;
        if loaded.base_state() != base {
            return Err(wrong("records or clock"));
        }
        Ok(())
    };

    if !redacting {
        clean_temps(&path);
    }
    let mut rnd = [0u8; 8];
    getrandom::fill(&mut rnd).map_err(|e| Error::Internal(format!("temp name: {e}")))?;
    let hex: String = rnd.iter().map(|b| format!("{b:02x}")).collect();
    let tmp = dir.join(format!(
        "{}{}-{hex}",
        temp_prefix(&path)?,
        std::process::id()
    ));
    let written = (|| -> Result<()> {
        let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        drop(f);
        check(&std::fs::read(&tmp)?)?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    sync_dir(&dir)?;
    if sidecar_len.is_some() {
        std::fs::remove_file(&sidecar_path).map_err(|e| {
            std::io::Error::new(
                e.kind(),
                format!(
                    "{}: the store file was compressed, but its sidecar log could not be \
                     removed and still holds the history{}; it is ignored by readers and \
                     removed by the next write or `pim compress`: {e}",
                    sidecar_path.display(),
                    if redacting {
                        ", redacted values included"
                    } else {
                        ""
                    }
                ),
            )
        })?;
        sync_dir(&dir)?;
    }
    if redacting {
        clean_all()?;
    }
    drop(store);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pim_core::{Mutation, Op, Props, Transactional};
    use serde_json::json;

    fn replica() -> ReplicaId {
        ReplicaId::new("r1")
    }

    fn quick() -> Duration {
        Duration::from_millis(200)
    }

    fn open_at(path: &Path, mode: OpenMode) -> Result<Store<EdnJournal>> {
        open(path, replica(), mode, quick(), false)
    }

    /// The budget arithmetic, without sleeping: what is left after each
    /// charge, the call bound's precedence over a handle value, nesting,
    /// and an acquisition that starts with nothing left (one attempt, the
    /// total reported). Uses options only, so the environment is not read.
    #[test]
    fn one_budget_bounds_the_sum_of_a_calls_waits() {
        let wait = Duration::from_secs(10);
        let mut s = BudgetState::default();
        assert_eq!(s.remaining(wait), wait);
        s.charge(Duration::from_secs(4));
        assert_eq!(s.remaining(wait), Duration::from_secs(6));
        s.charge(Duration::from_secs(7));
        assert_eq!(s.remaining(wait), Duration::ZERO, "never negative");

        assert_eq!(lock_wait(Some(300)).unwrap(), Duration::from_millis(300));
        {
            let _outer = LockBudget::enter(Some(0));
            assert_eq!(lock_wait(Some(300)).unwrap(), Duration::ZERO, "call first");
            let _inner = LockBudget::enter(Some(900));
            assert_eq!(
                lock_wait(None).unwrap(),
                Duration::ZERO,
                "outermost decides"
            );
        }
        assert_eq!(
            LockBudget::waited(),
            None,
            "the budget ended with its guard"
        );

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.edn");
        drop(open_at(&path, OpenMode::Create).unwrap());
        let holder = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(store_file::lock_path(&path))
            .unwrap();
        holder.lock().unwrap();
        let _budget = LockBudget::enter(None);
        BUDGET.with(|b| b.borrow_mut().as_mut().unwrap().charge(wait));
        let start = Instant::now();
        let err = lock(&path, wait, true).unwrap_err();
        assert!(start.elapsed() < Duration::from_secs(1), "one attempt");
        match err {
            Error::LockWait {
                waited_ms,
                lock_timeout_ms,
                ..
            } => {
                assert!((10_000..10_100).contains(&waited_ms), "{waited_ms}");
                assert_eq!(lock_timeout_ms, 10_000);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(err_code(&path, wait), "db_busy");
        drop(holder);
        assert!(
            lock(&path, wait, false).is_ok(),
            "free: one attempt succeeds"
        );
    }

    fn err_code(path: &Path, wait: Duration) -> &'static str {
        lock(path, wait, false).unwrap_err().code()
    }

    fn create(s: &mut Store<EdnJournal>, title: &str) -> pim_core::NodeId {
        s.apply(
            &Namespace::new("work"),
            vec![Mutation::create(
                "issue",
                Props::from([("title".into(), json!(title))]),
            )],
        )
        .unwrap()
        .created[0]
    }

    fn validate(path: &Path) -> store_file::StoreFile {
        store_file::read_store_file(&std::fs::read(path).unwrap()).unwrap()
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        v.sort();
        v
    }

    /// The second line of defence of a redaction: the digest of every
    /// live process, mounted or not, pinned by a run or not, is the one
    /// `process::read_definition` gives, and any change to what it reads
    /// shows.
    #[test]
    fn definition_digests_follow_what_the_run_load_reads() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("defs.edn");
        let mut s = open_at(&path, OpenMode::Create).unwrap();
        let ns = Namespace::new("work");
        let mut make = |kind: &str, title: &str| {
            let props = Props::from([("title".into(), json!(title))]);
            s.apply(&ns, vec![Mutation::create(kind, props)])
                .unwrap()
                .created[0]
        };
        let process = make("process", "a process");
        let (start, task, end) = (
            make("start-event", "begin"),
            make("task", "the step"),
            make("end-event", "done"),
        );
        let other = make("process", "no elements");
        let gone = make("process", "tombstoned");
        let mut muts: Vec<Mutation> = [start, task, end]
            .iter()
            .map(|e| Mutation::edge_add(*e, process, "element-of", Props::new()))
            .collect();
        let flow = Props::from([("outcome".into(), json!("ok"))]);
        muts.push(Mutation::edge_add(
            start,
            task,
            "sequence-flow",
            Props::new(),
        ));
        muts.push(Mutation::edge_add(task, end, "sequence-flow", flow));
        muts.push(Mutation::on(gone, Op::Tombstone));
        s.apply(&ns, muts).unwrap();
        let base = s.base_state();
        let before = definition_digests(&base, &replica()).unwrap();
        assert_eq!(
            before.keys().copied().collect::<Vec<_>>(),
            {
                let mut ids = vec![process, other];
                ids.sort();
                ids
            },
            "every live process, and no tombstoned one"
        );
        let expected = crate::process::read_definition(&s, process)
            .unwrap()
            .graph
            .digest();
        assert_eq!(before[&process], Ok(expected));

        let changed = |edit: &dyn Fn(&mut pim_core::Node)| {
            let mut base = base.clone();
            for r in &mut base.records {
                edit(&mut r.node);
            }
            let after = definition_digests(&base, &replica()).unwrap();
            (
                after[&process] != before[&process],
                after[&other] != before[&other],
            )
        };
        // An element prop and a flow's outcome are covered.
        assert_eq!(
            changed(&|n| {
                if n.id == task {
                    n.props.insert("title".into(), json!("[pim:redacted]"));
                }
            }),
            (true, false)
        );
        assert_eq!(
            changed(&|n| {
                for e in &mut n.edges_out {
                    if e.props.contains_key("outcome") {
                        e.props.insert("outcome".into(), json!("[pim:redacted]"));
                    }
                }
            }),
            (true, false)
        );
        // The process node's own props and the excluded stamps are not.
        assert_eq!(
            changed(&|n| {
                if n.id == process {
                    n.props.insert("title".into(), json!("[pim:redacted]"));
                }
                if n.id == task {
                    n.props.insert("status".into(), json!("[pim:redacted]"));
                }
            }),
            (false, false)
        );
    }

    #[test]
    fn a_redacting_compress_replaces_values_and_refuses_structure() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("redact.edn");
        let mut s = open_at(&path, OpenMode::Create).unwrap();
        let id = create(&mut s, "holds zqsecret7781xv here");
        create(&mut s, "plain");
        drop(s);
        let stale = dir.path().join(".redact-log.edn.tmp-1-00000000000000ab");
        std::fs::write(&stale, "zqsecret7781xv").unwrap();
        let before = std::fs::read(&path).unwrap();
        let lits = |v: &[&str]| Literals::new(v.iter().map(|s| s.to_string()).collect()).unwrap();

        // A literal in a kind, or in the file's syntax: nothing is written,
        // not even the stale temporary file is touched.
        for literal in ["issue", "snapshot"] {
            let e = compress_redacting(&path, quick(), None, Some(&lits(&[literal]))).unwrap_err();
            assert!(
                matches!(&e, Error::InvalidArgs(m) if !m.contains(literal)),
                "{e}"
            );
            assert_eq!(std::fs::read(&path).unwrap(), before);
            assert!(stale.exists());
        }

        let literals = lits(&["never-there", "zqsecret7781xv"]);
        let c = compress_redacting(&path, quick(), None, Some(&literals)).unwrap();
        let r = c.redaction.clone().unwrap();
        assert_eq!(r.matched, [0, 1]);
        assert_eq!(r.present_before, [false, true]);
        assert_eq!(
            r.positions,
            [Position {
                node: id.to_hex(),
                field: "props.title".into()
            }]
        );
        assert!(c.rewritten);
        assert!(!stale.exists());
        assert_eq!(names(dir.path()), ["redact.edn", "redact.edn.lock"]);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("zqsecret7781xv"));
        assert!(text.contains(redact::REDACTION_MARKER));
        assert_eq!(
            validate(&path).head(),
            store_file::read_store_file(&before).unwrap().head()
        );

        // Already compressed: nothing to write, the stale file still goes.
        std::fs::write(&stale, "zqsecret7781xv").unwrap();
        let again = compress_redacting(&path, quick(), None, Some(&literals)).unwrap();
        assert!(!again.rewritten);
        assert_eq!(again.redaction.unwrap().matched, [0, 0]);
        assert!(!stale.exists());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        // A plain compress reports no redaction.
        assert_eq!(compress(&path, quick(), None).unwrap().redaction, None);
    }

    #[test]
    fn session_keeps_the_compressed_base_and_sidecar_at_one_head() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.edn");
        let mut writer = open_at(&path, OpenMode::Create).unwrap();
        let base = create(&mut writer, "base");
        drop(writer);
        compress(&path, quick(), Some(LogMode::Sidecar)).unwrap();
        let mut writer = open_at(&path, OpenMode::Existing).unwrap();
        let suffix = create(&mut writer, "sidecar");
        let head = writer.journal().head().to_owned();
        let store_id = writer.journal().header().id.clone();
        drop(writer);

        let session = ReadSession::open(&path, replica(), quick()).unwrap();
        let mut writer = open_at(&path, OpenMode::Existing).unwrap();
        let later = create(&mut writer, "later");
        assert_eq!(session.store_id, store_id);
        assert_eq!(session.head, head);
        assert_eq!(session.seq, 2);
        assert!(session.store().get(&base).is_some());
        assert!(session.store().get(&suffix).is_some());
        assert!(session.store().get(&later).is_none());
    }

    #[test]
    fn missing_main_file_after_resolution_is_not_found_under_the_capture_lock() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.edn");
        drop(open_at(&path, OpenMode::Create).unwrap());
        let (resolved, _) = locate(&path, OpenMode::ReadOnly).unwrap();
        {
            let _writer = lock(&resolved, quick(), false).unwrap();
            std::fs::remove_file(&resolved).unwrap();
        }
        let _reader = lock(&resolved, quick(), true).unwrap();
        assert!(matches!(
            read_store_bytes(&resolved),
            Err(Error::NotFound(_))
        ));
        assert!(!resolved.exists());
    }

    #[test]
    fn failed_session_capture_releases_the_lock() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.edn");
        drop(open_at(&path, OpenMode::Create).unwrap());
        // Reading a directory as the sidecar fails inside the capture lock.
        std::fs::create_dir(store_file::sidecar_path(&path)).unwrap();
        assert!(ReadSession::open(&path, replica(), quick()).is_err());
        let _writer = lock(&path, quick(), false).unwrap();
    }

    #[test]
    fn a_sidecar_is_created_whole_and_then_appended_to() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.edn");
        let log = store_file::sidecar_path(&path);
        let mut s = open_at(&path, OpenMode::Create).unwrap();
        create(&mut s, "inline");
        let (head, seq) = (s.journal().head().to_string(), s.journal().seq());
        drop(s);
        let store_bytes = std::fs::read(&path).unwrap();

        // A read with the option creates nothing.
        drop(open(&path, replica(), OpenMode::Existing, quick(), true).unwrap());
        assert!(!log.exists());

        let mut s = open(&path, replica(), OpenMode::Existing, quick(), true).unwrap();
        create(&mut s, "first");
        create(&mut s, "second");
        drop(s);
        assert_eq!(std::fs::read(&path).unwrap(), store_bytes);
        let sidecar = store_file::read_sidecar(&std::fs::read(&log).unwrap()).unwrap();
        assert_eq!(sidecar.header.base, head);
        assert_eq!(sidecar.header.seq, seq);
        assert_eq!(sidecar.commands.len(), 2);
        assert_eq!(
            names(dir.path()),
            ["notes-log.edn", "notes.edn", "notes.edn.lock"]
        );

        // Without the option the sidecar is loaded and written to.
        let mut s = open_at(&path, OpenMode::Existing).unwrap();
        assert_eq!(s.journal().seq(), seq + 2);
        create(&mut s, "third");
        drop(s);
        assert_eq!(std::fs::read(&path).unwrap(), store_bytes);
        let s = open_at(&path, OpenMode::Existing).unwrap();
        assert_eq!(s.journal().seq(), seq + 3);
        drop(s);

        // A failed creation of the sidecar leaves no file and stops the handle.
        std::fs::remove_file(&log).unwrap();
        let mut s = open(&path, replica(), OpenMode::Existing, quick(), true).unwrap();
        s.journal().inject_append_failure(10);
        let ns = Namespace::new("work");
        let m = || vec![Mutation::create("issue", Props::new())];
        assert_eq!(s.apply(&ns, m()).unwrap_err().code(), "io_error");
        assert_eq!(s.apply(&ns, m()).unwrap_err().code(), "wal_error");
        drop(s);
        assert_eq!(names(dir.path()), ["notes.edn", "notes.edn.lock"]);
        assert_eq!(std::fs::read(&path).unwrap(), store_bytes);
    }

    #[test]
    fn create_writes_a_header_only_file_and_existing_creates_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.edn");
        let e = open_at(&path, OpenMode::Existing).err().unwrap();
        assert_eq!(e.code(), "not_found");
        assert!(names(dir.path()).is_empty(), "nothing is created");

        let s = open_at(&path, OpenMode::Create).unwrap();
        assert_eq!(s.journal().seq(), 0);
        assert_eq!(s.journal().header().log, LogMode::Inline);
        let id = s.journal().header().id.clone();
        drop(s);
        assert_eq!(names(dir.path()), ["notes.edn", "notes.edn.lock"]);
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 1);
        assert!(text.starts_with("(pim {:format :pim/store :version 1 :id "));
        assert!(text.ends_with(":log :inline})\n"));
        // Opening again keeps the store and its identity.
        let s = open_at(&path, OpenMode::Create).unwrap();
        assert_eq!(s.journal().header().id, id);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);

        // A missing parent directory is created in create mode only.
        let nested = dir.path().join("a/b/c.edn");
        assert_eq!(
            open_at(&nested, OpenMode::Existing).err().unwrap().code(),
            "not_found"
        );
        assert!(!dir.path().join("a").exists());
        open_at(&nested, OpenMode::Create).unwrap();
        assert!(nested.is_file());

        // A sidecar name is not a store.
        for bad in ["x-log.edn", "x.txt"] {
            let e = open_at(&dir.path().join(bad), OpenMode::Create)
                .err()
                .unwrap();
            assert_eq!(e.code(), "invalid_args", "{bad}");
            assert!(!dir.path().join(bad).exists());
        }
    }

    #[test]
    fn each_command_appends_one_form_and_reopens_to_the_same_state() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.edn");
        let mut s = open_at(&path, OpenMode::Create).unwrap();
        let a = create(&mut s, "a");
        // One transaction across two namespaces, several applies.
        s.begin().unwrap();
        let b = create(&mut s, "b");
        s.apply(
            &Namespace::new("_config"),
            vec![Mutation::create("binding", Props::new())],
        )
        .unwrap();
        s.apply(
            &Namespace::new("work"),
            vec![
                Mutation::edge_add(a, b, "blocks", Props::new()),
                Mutation::on(a, Op::LabelAdd { label: "p1".into() }),
            ],
        )
        .unwrap();
        s.commit().unwrap();
        // A transaction that writes nothing appends nothing.
        s.begin().unwrap();
        s.commit().unwrap();
        // A rolled-back transaction appends nothing.
        s.begin().unwrap();
        create(&mut s, "gone");
        s.rollback().unwrap();

        let file = validate(&path);
        assert_eq!(file.commands.len(), 2);
        assert_eq!(file.commands[1].events.len(), 4);
        assert_eq!(file.tail, Tail::Clean);
        assert_eq!(s.journal().seq(), 2);
        assert_eq!(s.journal().head(), file.head());

        let expected = s.projection().clone();
        let clock = s.clock().state();
        drop(s);
        let mut again = open_at(&path, OpenMode::Existing).unwrap();
        assert_eq!(again.projection(), &expected);
        assert_eq!(again.clock().state(), clock);
        again.rebuild().unwrap();
        assert_eq!(again.projection(), &expected);
        // The next command continues the chain.
        create(&mut again, "c");
        drop(again);
        let file = validate(&path);
        assert_eq!(file.commands.len(), 3);
        assert_eq!(file.commands[2].seq, 3);
    }

    #[test]
    fn a_second_handle_is_refused_with_db_busy_also_through_a_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.edn");
        let held = open_at(&path, OpenMode::Create).unwrap();
        let e = open_at(&path, OpenMode::Existing).err().unwrap();
        assert_eq!(e.code(), "db_busy");
        #[cfg(unix)]
        {
            let link = dir.path().join("alias.edn");
            std::os::unix::fs::symlink(&path, &link).unwrap();
            let e = open_at(&link, OpenMode::Existing).err().unwrap();
            assert_eq!(e.code(), "db_busy");
            drop(held);
            let s = open_at(&link, OpenMode::Existing).unwrap();
            assert_eq!(s.journal().path(), path.canonicalize().unwrap());
            assert!(!dir.path().join("alias.edn.lock").exists());
        }
        #[cfg(not(unix))]
        drop(held);
    }

    #[test]
    fn a_torn_tail_is_ignored_by_a_reader_and_truncated_by_a_writer() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.edn");
        let mut s = open_at(&path, OpenMode::Create).unwrap();
        create(&mut s, "a");
        let before = std::fs::read(&path).unwrap();
        create(&mut s, "b");
        let one = s.projection().clone();
        drop(s);
        let full = std::fs::read(&path).unwrap();
        let torn = &full[..full.len() - 7];
        std::fs::write(&path, torn).unwrap();

        // A read shows the state before the torn command and changes nothing.
        let s = open_at(&path, OpenMode::Existing).unwrap();
        assert_eq!(s.projection().records().count(), 1);
        assert_eq!(s.journal().seq(), 1);
        assert_ne!(s.projection(), &one);
        drop(s);
        assert_eq!(std::fs::read(&path).unwrap(), torn);

        // A write truncates the tail and commits.
        let mut s = open_at(&path, OpenMode::Existing).unwrap();
        create(&mut s, "c");
        drop(s);
        let file = validate(&path);
        assert_eq!(file.tail, Tail::Clean);
        assert_eq!(file.commands.len(), 2);
        assert!(std::fs::read(&path).unwrap().starts_with(&before));

        // A committed final line without its newline: the writer adds the
        // newline, so each command stays on its own line.
        let full = std::fs::read(&path).unwrap();
        std::fs::write(&path, &full[..full.len() - 1]).unwrap();
        let mut s = open_at(&path, OpenMode::Existing).unwrap();
        assert_eq!(s.journal().seq(), 2);
        create(&mut s, "d");
        drop(s);
        let file = validate(&path);
        assert_eq!(file.commands.len(), 3);
        assert!(std::fs::read(&path).unwrap().starts_with(&full));
    }

    #[test]
    fn defects_are_refused_and_the_file_is_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.edn");
        let mut s = open_at(&path, OpenMode::Create).unwrap();
        create(&mut s, "a");
        create(&mut s, "b");
        drop(s);
        let good = std::fs::read(&path).unwrap();
        let header_len = good.iter().position(|b| *b == b'\n').unwrap();

        // A flipped byte in an earlier command.
        let mut flipped = good.clone();
        flipped[header_len + 60] ^= 0x01;
        // Truncated inside the header.
        let short = good[..header_len / 2].to_vec();
        for bad in [flipped, short, Vec::new()] {
            std::fs::write(&path, &bad).unwrap();
            for mode in [OpenMode::Existing, OpenMode::Create] {
                let e = open_at(&path, mode).err().unwrap();
                assert_eq!(e.code(), "wal_error", "{e}");
                assert!(e.to_string().contains("byte "), "{e}");
                assert_eq!(std::fs::read(&path).unwrap(), bad);
            }
        }
        assert_eq!(names(dir.path()), ["s.edn", "s.edn.lock"]);
    }

    #[test]
    fn a_command_the_reader_would_refuse_is_refused_with_nothing_written() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.edn");
        let mut s = open_at(&path, OpenMode::Create).unwrap();
        let a = create(&mut s, "a");
        let before = std::fs::read(&path).unwrap();
        let e = s
            .apply(
                &Namespace::new("work"),
                vec![Mutation::on(
                    a,
                    Op::Set {
                        field: "n".into(),
                        value: json!(u64::MAX),
                    },
                )],
            )
            .unwrap_err();
        assert_eq!(e.code(), "invalid_args", "{e}");
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert!(!s.get(&a).unwrap().props.contains_key("n"));
        // The handle is not failed: the next command commits.
        assert!(!s.journal().is_failed());
        create(&mut s, "b");
        drop(s);
        assert_eq!(validate(&path).commands.len(), 2);
        open_at(&path, OpenMode::Existing).unwrap();
    }

    #[test]
    fn a_failed_append_stops_the_handle_and_the_file_still_validates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.edn");
        let mut s = open_at(&path, OpenMode::Create).unwrap();
        create(&mut s, "a");
        let committed = s.projection().clone();
        s.journal().inject_append_failure(40);
        let e = s
            .apply(
                &Namespace::new("work"),
                vec![Mutation::create("issue", Props::new())],
            )
            .unwrap_err();
        assert_eq!(e.code(), "io_error");
        assert!(e.to_string().contains("outcome of this command is unknown"));
        // Nothing of the failed command is visible, and the handle refuses
        // every further write.
        assert_eq!(s.projection(), &committed);
        assert!(s.journal().is_failed());
        for _ in 0..2 {
            let e = s
                .apply(
                    &Namespace::new("work"),
                    vec![Mutation::create("issue", Props::new())],
                )
                .unwrap_err();
            assert_eq!(e.code(), "wal_error");
            assert!(e.to_string().contains("reopen the store"), "{e}");
        }
        let torn = std::fs::read(&path).unwrap();
        drop(s);
        // Reads still work; the partial command is a torn tail.
        let file = validate(&path);
        assert_eq!(file.commands.len(), 1);
        assert!(matches!(file.tail, Tail::Torn { .. }));
        let mut s = open_at(&path, OpenMode::Existing).unwrap();
        assert_eq!(s.projection(), &committed);
        assert_eq!(std::fs::read(&path).unwrap(), torn);
        // A reopened handle writes again.
        create(&mut s, "b");
        drop(s);
        let file = validate(&path);
        assert_eq!((file.commands.len(), file.tail), (2, Tail::Clean));

        // A failure after the whole line reached the file: the command is
        // committed for the next open, unknown for this handle.
        let mut s = open_at(&path, OpenMode::Existing).unwrap();
        s.journal().inject_append_failure(usize::MAX - 1);
        s.apply(
            &Namespace::new("work"),
            vec![Mutation::create("issue", Props::new())],
        )
        .unwrap_err();
        assert_eq!(s.projection().records().count(), 2);
        drop(s);
        let s = open_at(&path, OpenMode::Existing).unwrap();
        assert_eq!(s.projection().records().count(), 3);
        assert_eq!(validate(&path).commands.len(), 3);
    }

    #[test]
    fn a_writer_removes_stale_temporary_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.edn");
        let mut s = open_at(&path, OpenMode::Create).unwrap();
        let stale = dir.path().join(".s.edn.tmp-123-abcd");
        let other = dir.path().join(".t.edn.tmp-123-abcd");
        std::fs::write(&stale, b"x").unwrap();
        std::fs::write(&other, b"x").unwrap();
        drop(s);
        // A handle that only reads leaves them alone.
        drop(open_at(&path, OpenMode::Existing).unwrap());
        assert!(stale.exists());
        s = open_at(&path, OpenMode::Existing).unwrap();
        create(&mut s, "a");
        assert!(!stale.exists());
        assert!(other.exists(), "another store's temporary file is not ours");
    }

    #[cfg(unix)]
    #[test]
    fn creation_in_a_directory_that_allows_no_new_files_leaves_nothing() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let ro = dir.path().join("ro");
        std::fs::create_dir(&ro).unwrap();
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
        // Root ignores directory permissions; nothing to test then.
        if File::create(ro.join("probe")).is_ok() {
            return;
        }
        let e = open_at(&ro.join("s.edn"), OpenMode::Create).err().unwrap();
        assert_eq!(e.code(), "io_error");
        assert!(names(&ro).is_empty());
        // With the lock file already there, the temporary file cannot be
        // created either, and nothing else appears.
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(ro.join("s.edn.lock"), b"").unwrap();
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
        let e = open_at(&ro.join("s.edn"), OpenMode::Create).err().unwrap();
        assert_eq!(e.code(), "io_error");
        assert_eq!(names(&ro), ["s.edn.lock"]);
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}
