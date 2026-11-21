//! The live owner's endpoint record and the physical-identity claims.

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{OwnerError, Result};

/// Endpoint record format name.
pub const ENDPOINT_FORMAT: &str = "pim-owner-endpoint";
/// Claim record format name.
pub const CLAIM_FORMAT: &str = "pim-owner-claim";
/// Upper bound on endpoint/claim files.
const MAX_RECORD: u64 = 64 * 1024;

/// Written (atomically) only by the holder of the store's lifetime lock.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Endpoint {
    /// Always [`ENDPOINT_FORMAT`].
    pub format: String,
    /// Owner protocol version.
    pub protocol: u32,
    /// Physical store identity.
    pub store_uuid: String,
    /// Canonical store directory the owner opened.
    pub canonical: PathBuf,
    /// Random id of this owner instance.
    pub generation: String,
    /// Owner process id (diagnostic only; never proof of ownership).
    pub pid: u32,
    /// Unix socket path.
    pub socket: PathBuf,
    /// Native engine identity of the owner.
    pub native_library_source: String,
    /// Native storage version of the owner.
    pub native_storage_version: u64,
    /// Start time, unix ms.
    pub started_at_ms: i64,
}

/// Physical identity → canonical location claim.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    /// Always [`CLAIM_FORMAT`].
    pub format: String,
    /// Physical store identity.
    pub store_uuid: String,
    /// Canonical location bound to it.
    pub canonical: PathBuf,
    /// When the binding was recorded, unix ms.
    pub claimed_at_ms: i64,
}

fn read_record<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<Option<T>> {
    let md = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(OwnerError::io(path, e)),
    };
    if !md.is_file() || md.len() > MAX_RECORD {
        return Err(OwnerError::Protocol(format!(
            "{} is not a regular record file within {MAX_RECORD} bytes",
            path.display()
        )));
    }
    let bytes = std::fs::read(path).map_err(|e| OwnerError::io(path, e))?;
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|e| OwnerError::Protocol(format!("{}: unreadable record: {e}", path.display())))
}

/// Atomic replace: private temp file in the same directory, fsync, rename,
/// fsync the directory.
fn write_record<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let tmp = dir.join(format!(
        ".{}.tmp-{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("record"),
        std::process::id()
    ));
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|e| OwnerError::Protocol(format!("encode record: {e}")))?;
    {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&tmp)
            .map_err(|e| OwnerError::io(&tmp, e))?;
        f.write_all(&bytes).map_err(|e| OwnerError::io(&tmp, e))?;
        f.sync_all().map_err(|e| OwnerError::io(&tmp, e))?;
    }
    std::fs::rename(&tmp, path).map_err(|e| OwnerError::io(path, e))?;
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

impl Endpoint {
    /// Read the endpoint record; `Ok(None)` when absent.
    pub fn read(path: &Path) -> Result<Option<Endpoint>> {
        let ep: Option<Endpoint> = read_record(path)?;
        if let Some(e) = &ep
            && e.format != ENDPOINT_FORMAT
        {
            return Err(OwnerError::Protocol(format!(
                "{}: not an owner endpoint record",
                path.display()
            )));
        }
        Ok(ep)
    }

    /// Atomically publish (caller holds the lifetime lock).
    pub fn write(&self, path: &Path) -> Result<()> {
        write_record(path, self)
    }
}

impl Claim {
    /// Read a claim; `Ok(None)` when absent.
    pub fn read(path: &Path) -> Result<Option<Claim>> {
        read_record(path)
    }

    /// Atomically record a claim.
    pub fn write(&self, path: &Path) -> Result<()> {
        write_record(path, self)
    }
}

/// Remove a file if present (stale endpoint/socket cleanup by the proven
/// lifetime-lock holder only).
pub fn remove_if_present(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(OwnerError::io(path, e)),
    }
}

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}
