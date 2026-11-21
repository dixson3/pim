//! Per-store owner files and the per-user runtime/state directories.

use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{OwnerError, Result};

/// Owner sub-directory inside a store directory (ignored by store
/// admission; never part of the replaceable database files).
pub const OWNER_DIR: &str = "owner";
/// macOS `sun_path` is 104 bytes including the NUL.
const MAX_SOCKET_PATH: usize = 100;

/// Owner files of one canonical store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorePaths {
    /// Canonical store directory.
    pub store: PathBuf,
    /// Physical store identity (from the envelope).
    pub store_uuid: String,
    /// `<store>/owner`.
    pub owner_dir: PathBuf,
    /// Serializes owner startup and liveness probes.
    pub startup_lock: PathBuf,
    /// Held by the live owner for its whole life.
    pub lifetime_lock: PathBuf,
    /// The live owner's endpoint record.
    pub endpoint: PathBuf,
    /// stderr of auto-started owners.
    pub log: PathBuf,
    /// The owner's Unix socket.
    pub socket: PathBuf,
    /// Identity claim file.
    pub claim: PathBuf,
}

/// What read-only admission found at a store location.
#[derive(Clone, Debug)]
pub enum AdmittedStore {
    /// A legacy native-authoritative store (`pim-store.json`).
    Native(pim_ladybug::envelope::Admitted),
    /// A journal-authority store (`pim-journal-store.json`): the Git command
    /// journal is the authority; the native graph is derived.
    Journal {
        /// Canonical store directory.
        canonical: PathBuf,
        /// Top-level envelope (store/journal identity).
        envelope: pim_ladybug::envelope::JournalStoreEnvelope,
    },
}

impl AdmittedStore {
    /// Canonical store directory.
    pub fn canonical(&self) -> &Path {
        match self {
            AdmittedStore::Native(a) => &a.canonical,
            AdmittedStore::Journal { canonical, .. } => canonical,
        }
    }

    /// Physical store identity.
    pub fn store_uuid(&self) -> &str {
        match self {
            AdmittedStore::Native(a) => &a.envelope.store_uuid,
            AdmittedStore::Journal { envelope, .. } => &envelope.store_id,
        }
    }

    /// True for a journal-authority store.
    pub fn is_journal(&self) -> bool {
        matches!(self, AdmittedStore::Journal { .. })
    }
}

/// Read-only admission of either store format (never creates, repairs,
/// adopts or migrates anything; a journal-authority root is never opened
/// through the legacy path and vice versa).
pub fn admit_store(store: &Path) -> Result<AdmittedStore> {
    match pim_ladybug::envelope::inspect(store) {
        Ok(a) => Ok(AdmittedStore::Native(a)),
        Err(pim_ladybug::Error::JournalAuthorityStore { .. }) => {
            let canonical = std::fs::canonicalize(store).map_err(|e| OwnerError::io(store, e))?;
            let envelope =
                pim_ladybug::envelope::read_journal_store(&canonical)?.ok_or_else(|| {
                    OwnerError::Store(pim_ladybug::Error::NotAStore {
                        path: store.to_path_buf(),
                        reason: "journal store envelope vanished".into(),
                    })
                })?;
            Ok(AdmittedStore::Journal {
                canonical,
                envelope,
            })
        }
        Err(e) => Err(e.into()),
    }
}

impl StorePaths {
    /// Admit `store` read-only (byte-level safe-open: never creates, repairs
    /// or modifies anything) and derive its owner paths.
    pub fn admit(store: &Path, runtime: &Runtime) -> Result<(StorePaths, AdmittedStore)> {
        let admitted = admit_store(store)?;
        let canonical = admitted.canonical().to_path_buf();
        let owner_dir = canonical.join(OWNER_DIR);
        let paths = StorePaths {
            startup_lock: owner_dir.join("startup.lock"),
            lifetime_lock: owner_dir.join("lifetime.lock"),
            endpoint: owner_dir.join("endpoint.json"),
            log: owner_dir.join("owner.log"),
            socket: runtime.socket_for(&canonical)?,
            claim: runtime.claim_for(admitted.store_uuid()),
            store_uuid: admitted.store_uuid().to_string(),
            owner_dir,
            store: canonical,
        };
        Ok((paths, admitted))
    }

    /// Create the owner directory (0700) if needed. This is the first
    /// write an owner/probe makes inside a store, and happens only after
    /// identity/relocation checks passed.
    pub fn ensure_owner_dir(&self) -> Result<()> {
        if !self.owner_dir.exists() {
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(&self.owner_dir)
                .or_else(|e| {
                    if e.kind() == std::io::ErrorKind::AlreadyExists {
                        Ok(())
                    } else {
                        Err(e)
                    }
                })
                .map_err(|e| OwnerError::io(&self.owner_dir, e))?;
        }
        check_private_dir(&self.owner_dir)
    }
}

/// Per-user runtime (sockets) and state (identity claims) directories.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Runtime {
    /// Socket directory.
    pub sockets: PathBuf,
    /// State directory (claims).
    pub state: PathBuf,
}

fn euid() -> u32 {
    // SAFETY: geteuid has no preconditions.
    unsafe { libc::geteuid() }
}

impl Runtime {
    /// From `$PIM_OWNER_RUNTIME_DIR` / `$PIM_OWNER_STATE_DIR` or the
    /// defaults (`/tmp/pim-owner-<uid>`; `$XDG_STATE_HOME/pim/owner` or
    /// `~/.local/state/pim/owner`). Both are created `0700` if absent and
    /// must be private to this user.
    pub fn from_env() -> Result<Runtime> {
        let sockets = match std::env::var_os("PIM_OWNER_RUNTIME_DIR") {
            Some(p) if !p.is_empty() => PathBuf::from(p),
            _ => PathBuf::from(format!("/tmp/pim-owner-{}", euid())),
        };
        let state = match std::env::var_os("PIM_OWNER_STATE_DIR") {
            Some(p) if !p.is_empty() => PathBuf::from(p),
            _ => match std::env::var_os("XDG_STATE_HOME") {
                Some(x) if !x.is_empty() => PathBuf::from(x).join("pim").join("owner"),
                _ => match std::env::var_os("HOME") {
                    Some(h) if !h.is_empty() => PathBuf::from(h)
                        .join(".local")
                        .join("state")
                        .join("pim")
                        .join("owner"),
                    _ => {
                        return Err(OwnerError::Locator(
                            "cannot determine the owner state directory: set PIM_OWNER_STATE_DIR"
                                .into(),
                        ));
                    }
                },
            },
        };
        let rt = Runtime { sockets, state };
        rt.ensure()?;
        Ok(rt)
    }

    /// Explicit directories (created/checked like [`Runtime::from_env`]).
    pub fn at(sockets: PathBuf, state: PathBuf) -> Result<Runtime> {
        let rt = Runtime { sockets, state };
        rt.ensure()?;
        Ok(rt)
    }

    fn ensure(&self) -> Result<()> {
        ensure_private_dir(&self.sockets)?;
        ensure_private_dir(&self.state)?;
        ensure_private_dir(&self.state.join("claims"))
    }

    /// Socket path for a canonical store (keyed by the canonical location,
    /// never a branch, basename or fixed port).
    pub fn socket_for(&self, canonical: &Path) -> Result<PathBuf> {
        let digest = Sha256::digest(canonical.as_os_str().as_encoded_bytes());
        let p = self
            .sockets
            .join(format!("{}.sock", &hex::encode(digest)[..32]));
        if p.as_os_str().len() > MAX_SOCKET_PATH {
            return Err(OwnerError::InsecureRuntime {
                path: self.sockets.clone(),
                reason: format!(
                    "socket path {} is longer than {MAX_SOCKET_PATH} bytes; set \
                     PIM_OWNER_RUNTIME_DIR to a shorter private directory",
                    p.display()
                ),
            });
        }
        Ok(p)
    }

    /// Identity claim file for a physical store UUID.
    pub fn claim_for(&self, store_uuid: &str) -> PathBuf {
        let safe: String = store_uuid
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        self.state.join("claims").join(format!("{safe}.json"))
    }
}

/// Create `dir` (and parents) with mode 0700 if absent, then require it to
/// be a private directory of this user.
pub fn ensure_private_dir(dir: &Path) -> Result<()> {
    if std::fs::symlink_metadata(dir).is_err() {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(|e| OwnerError::io(dir, e))?;
    }
    check_private_dir(dir)
}

/// Require a real (non-symlink) directory owned by this user, with no group
/// or other permissions.
pub fn check_private_dir(dir: &Path) -> Result<()> {
    let md = std::fs::symlink_metadata(dir).map_err(|e| OwnerError::io(dir, e))?;
    let bad = |reason: String| {
        Err(OwnerError::InsecureRuntime {
            path: dir.to_path_buf(),
            reason,
        })
    };
    if md.file_type().is_symlink() {
        return bad("is a symlink".into());
    }
    if !md.is_dir() {
        return bad("is not a directory".into());
    }
    if md.uid() != euid() {
        return bad(format!("owned by uid {}, not {}", md.uid(), euid()));
    }
    let mode = md.permissions().mode() & 0o777;
    if mode & 0o077 != 0 {
        return bad(format!(
            "mode {mode:o} grants group/other access (need 0700)"
        ));
    }
    Ok(())
}
