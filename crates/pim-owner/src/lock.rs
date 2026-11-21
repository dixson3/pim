//! Advisory `flock(2)` locks on lock files that are never unlinked.
//!
//! `flock` locks belong to the open file description, so two opens in the
//! same process conflict exactly like two processes, and the kernel releases
//! the lock when the holder dies (a free lifetime lock therefore *proves*
//! there is no live holder).

use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::error::{OwnerError, Result};

/// A held exclusive lock; released on drop (or process death).
#[derive(Debug)]
pub struct FileLock {
    file: File,
    path: PathBuf,
}

fn open_lock_file(path: &Path) -> Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)
        .map_err(|e| OwnerError::io(path, e))
}

impl FileLock {
    /// Try once, without waiting. `Ok(None)` = held by someone else.
    pub fn try_exclusive(path: &Path) -> Result<Option<FileLock>> {
        let file = open_lock_file(path)?;
        // SAFETY: plain flock on a valid fd.
        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if rc == 0 {
            return Ok(Some(FileLock {
                file,
                path: path.to_path_buf(),
            }));
        }
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::EWOULDBLOCK) {
            Ok(None)
        } else {
            Err(OwnerError::io(path, err))
        }
    }

    /// Wait at most `timeout`. `Ok(None)` = still held at the deadline.
    pub fn exclusive_within(path: &Path, timeout: Duration) -> Result<Option<FileLock>> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(l) = Self::try_exclusive(path)? {
                return Ok(Some(l));
            }
            if Instant::now() >= deadline {
                return Ok(None);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Like [`FileLock::exclusive_within`], but a timeout is an error.
    pub fn acquire(path: &Path, timeout: Duration, what: &str) -> Result<FileLock> {
        Self::exclusive_within(path, timeout)?.ok_or_else(|| {
            OwnerError::Timeout(format!(
                "{what} {} still held after {} ms",
                path.display(),
                timeout.as_millis()
            ))
        })
    }

    /// Lock file path.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        // SAFETY: plain flock on a valid fd. Closing would release it too.
        unsafe {
            libc::flock(self.file.as_raw_fd(), libc::LOCK_UN);
        }
    }
}

/// True if someone else holds `path` exclusively right now. Briefly takes
/// the lock when it is free, so callers must hold the startup lock (owners
/// only try the lifetime lock under it) to avoid racing a starting owner.
pub fn is_held(path: &Path) -> Result<bool> {
    if !path.exists() {
        return Ok(false);
    }
    Ok(FileLock::try_exclusive(path)?.is_none())
}
