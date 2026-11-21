//! Native engine identity: the immutable LadybugDB release this build links,
//! and the checks that refuse anything else.
//!
//! Three layers enforce the pin (contract section 4):
//!
//! 1. The workspace `.cargo/config.toml` forces `LBUG_VERSION`, so the
//!    `lbug` build script downloads the immutable release tag instead of
//!    the mutable `latest`.
//! 2. `build.rs` refuses to compile this crate when that pin is absent or an
//!    override would select another library (external dir, CI run, source
//!    build, shared library, other repository).
//! 3. [`verify_linked`] (called by every engine constructor) compares what
//!    was actually linked — the library source compiled into `lbug` and the
//!    storage version reported by the native library — with the lock, and
//!    refuses unsupported targets. [`verify_archive`] additionally hashes the
//!    linked static archive where the build tree is still present (tests and
//!    packaging); a deployed binary carries no archive, so that check is a
//!    build/packaging gate, not a runtime one.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};

/// The lock file, compiled in.
pub const NATIVE_LOCK_JSON: &str = include_str!("../native/ladybug-native.lock.json");

/// Target triple this crate was compiled for.
pub const BUILD_TARGET: &str = env!("PIM_LADYBUG_TARGET");

/// Parsed native lock.
#[derive(Debug, Clone, Deserialize)]
pub struct NativeLock {
    pub schema: String,
    pub engine: String,
    pub upstream_repository: String,
    pub release_tag: String,
    pub release_commit: String,
    pub rust_crate: CrateLock,
    pub library_source: String,
    pub storage_version: u64,
    pub link_kind: String,
    pub headers: std::collections::BTreeMap<String, String>,
    pub targets: std::collections::BTreeMap<String, TargetLock>,
    pub forbidden_build_overrides: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CrateLock {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TargetLock {
    pub archive: String,
    #[serde(default)]
    pub linux_variant: Option<String>,
    pub archive_sha256: String,
    pub liblbug_a_sha256: String,
    pub owner_support: String,
}

/// The compiled-in lock. Panics only if the crate was built with a lock file
/// that does not parse, which `build.rs` already rejects.
pub fn lock() -> &'static NativeLock {
    static LOCK: OnceLock<NativeLock> = OnceLock::new();
    LOCK.get_or_init(|| {
        serde_json::from_str(NATIVE_LOCK_JSON).expect("native lock parsed by build.rs")
    })
}

/// What this process actually linked and reports.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct NativeIdentity {
    /// `lbug` crate version compiled in.
    pub crate_version: String,
    /// Library selection compiled into `lbug` by its build script.
    pub library_source: String,
    /// Directory of the linked static archive at build time, if any.
    pub library_dir: Option<String>,
    /// Storage version reported by the linked native library.
    pub storage_version: u64,
    /// Target triple of this build.
    pub target: String,
}

/// Report the linked identity without judging it.
pub fn linked_identity() -> NativeIdentity {
    NativeIdentity {
        crate_version: lbug::VERSION.to_string(),
        library_source: lbug::get_library_source().to_string(),
        library_dir: lbug::get_library_dir().map(str::to_string),
        storage_version: lbug::get_storage_version(),
        target: BUILD_TARGET.to_string(),
    }
}

/// Lock entry for this build's target, or `UnsupportedPlatform`.
pub fn target_lock() -> Result<&'static TargetLock> {
    target_lock_for(lock(), BUILD_TARGET)
}

/// Lock entry for `target`, or `UnsupportedPlatform` (no fallback artifact).
pub fn target_lock_for<'a>(lock: &'a NativeLock, target: &str) -> Result<&'a TargetLock> {
    lock.targets
        .get(target)
        .ok_or_else(|| Error::UnsupportedPlatform {
            target: target.to_string(),
            supported: lock.targets.keys().cloned().collect(),
        })
}

/// Verify the linked engine against the lock: supported target, exact crate
/// version, immutable release library source and storage version. Engine
/// constructors call this before opening any database.
pub fn verify_linked() -> Result<NativeIdentity> {
    target_lock()?;
    check_identity(&linked_identity(), lock())
}

/// Pure comparison used by [`verify_linked`]; exposed so the refusal paths
/// can be exercised without relinking a different engine.
pub fn check_identity(id: &NativeIdentity, lock: &NativeLock) -> Result<NativeIdentity> {
    if id.crate_version != lock.rust_crate.version {
        return Err(Error::NativeMismatch {
            what: "lbug crate version",
            expected: lock.rust_crate.version.clone(),
            actual: id.crate_version.clone(),
        });
    }
    if id.library_source != lock.library_source {
        return Err(Error::NativeMismatch {
            what: "native library source (mutable `latest`, CI run, external or source builds are refused)",
            expected: lock.library_source.clone(),
            actual: id.library_source.clone(),
        });
    }
    if id.storage_version != lock.storage_version {
        return Err(Error::NativeMismatch {
            what: "native storage version",
            expected: lock.storage_version.to_string(),
            actual: id.storage_version.to_string(),
        });
    }
    Ok(id.clone())
}

/// Archive verification result.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ArchiveCheck {
    pub path: PathBuf,
    pub sha256: String,
    pub headers: Vec<(String, String)>,
}

/// Hash the linked static archive (and its headers) in the build tree and
/// compare with the lock for this target. Returns `ArchiveUnavailable` when
/// the build tree is gone (e.g. an installed binary).
pub fn verify_archive() -> Result<ArchiveCheck> {
    let target = target_lock()?;
    let dir = lbug::get_library_dir().ok_or_else(|| Error::ArchiveUnavailable {
        reason: "lbug reports no prebuilt library directory".into(),
    })?;
    verify_archive_dir(Path::new(dir), target, lock())
}

/// Verify an extracted release directory (liblbug.a, lbug.h, lbug.hpp).
pub fn verify_archive_dir(
    dir: &Path,
    target: &TargetLock,
    lock: &NativeLock,
) -> Result<ArchiveCheck> {
    let archive = dir.join("liblbug.a");
    if !archive.is_file() {
        return Err(Error::ArchiveUnavailable {
            reason: format!("{} is not present", archive.display()),
        });
    }
    let sha = sha256_file(&archive)?;
    if sha != target.liblbug_a_sha256 {
        return Err(Error::ChecksumMismatch {
            path: archive,
            expected: target.liblbug_a_sha256.clone(),
            actual: sha,
        });
    }
    let mut headers = Vec::new();
    for (name, expected) in &lock.headers {
        let path = dir.join(name);
        let got = sha256_file(&path)?;
        if &got != expected {
            return Err(Error::ChecksumMismatch {
                path,
                expected: expected.clone(),
                actual: got,
            });
        }
        headers.push((name.clone(), got));
    }
    Ok(ArchiveCheck {
        path: archive,
        sha256: sha,
        headers,
    })
}

/// SHA-256 of a file, streamed.
pub fn sha256_file(path: &Path) -> Result<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).map_err(|e| Error::Io {
        path: path.to_path_buf(),
        source: e,
    })?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(|e| Error::Io {
            path: path.to_path_buf(),
            source: e,
        })?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}
