//! The bundled owner of an installed binding package (plan
//! `ladybugdb-option-b`, step `bindings-packages`).
//!
//! Strategy (one for both bindings, see `pim_owner::identity`): the package
//! ships `pim-owner` plus `pim-owner.manifest.json` in the directory of its
//! native library (`pim.<platform>.node` for Node, `pim/_native*.so` for
//! Python). This module finds that directory from the loaded library
//! itself (`dladdr` on a symbol of this crate), never from `PATH`, the
//! environment or a caller argument, and verifies the owner before a
//! persistent store is opened. Rust callers (tests, embedders) may name a
//! directory explicitly through [`OpenOpts::owner_dir`]; it is verified the
//! same way and is not reachable from JavaScript or Python.
//!
//! [`OpenOpts::owner_dir`]: super::OpenOpts::owner_dir

use std::path::{Path, PathBuf};

use pim_core::{Error, Result};
use pim_owner::client::OwnerCommand;
use pim_owner::identity;
use serde_json::{Value, json};

/// Path of the shared object (or executable) this code was loaded from.
pub fn loaded_library() -> Option<PathBuf> {
    // SAFETY: dladdr only reads loader bookkeeping for a code address of
    // this very image; `info` is fully written on success.
    unsafe {
        let mut info: libc::Dl_info = std::mem::zeroed();
        let addr = loaded_library as *const () as *const libc::c_void;
        if libc::dladdr(addr, &mut info) == 0 || info.dli_fname.is_null() {
            return None;
        }
        let name = std::ffi::CStr::from_ptr(info.dli_fname);
        let path = PathBuf::from(std::ffi::OsStr::from_encoded_bytes_unchecked(
            name.to_bytes(),
        ));
        std::fs::canonicalize(&path).ok().or(Some(path))
    }
}

/// The directory a bundled owner is expected in: `explicit` (Rust callers
/// only), else the loaded native library's directory.
pub fn bundle_dir(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(d) = explicit {
        return Ok(d.to_path_buf());
    }
    loaded_library()
        .as_deref()
        .and_then(identity::bundle_dir_of)
        .ok_or_else(|| {
            Error::Internal(
                "pim owner [owner_unavailable]: cannot locate this binding's native library \
                 to find its bundled owner"
                    .into(),
            )
        })
}

/// Verify the bundled owner and return the command clients auto-start.
pub fn owner_command(explicit: Option<&Path>) -> Result<OwnerCommand> {
    let dir = bundle_dir(explicit)?;
    identity::verify_bundled(&dir, identity::PROBE_TIMEOUT)
        .map(|v| v.command)
        .map_err(Into::into)
}

/// True when `store` names a persistent LadybugDB store (`ladybug:PATH`).
pub fn is_persistent_ladybug(store: &str) -> bool {
    store.starts_with("ladybug:") && store != "ladybug-memory:"
}

/// Diagnostic identity of this binding build: the linked native engine,
/// the owner identity it requires, its native library, the bundled owner's
/// verification outcome and the supported owner platforms.
pub fn native_identity(explicit: Option<&Path>) -> Value {
    let native = pim_ladybug::linked_identity();
    let verified = pim_ladybug::verify_linked()
        .map(|_| ())
        .map_err(|e| e.to_string());
    let expected = identity::this_build().map_err(|e| e.to_string());
    let library = loaded_library();
    let dir = bundle_dir(explicit).ok();
    let owner = match &dir {
        Some(d) => match identity::verify_bundled(d, identity::PROBE_TIMEOUT) {
            Ok(v) => json!({"ok": true, "path": v.command.exe, "sha256": v.sha256,
                "identity": v.identity}),
            Err(e) => json!({"ok": false, "path": d.join(identity::OWNER_EXE),
                "code": e.code(), "message": e.to_string()}),
        },
        None => json!({"ok": false, "code": "owner_unavailable",
            "message": "native library location unknown"}),
    };
    let lib_sha = library
        .as_deref()
        .and_then(|p| identity::sha256_file(p).ok());
    json!({
        "native": native,
        "native_verified": verified.is_ok(),
        "native_error": verified.err(),
        "expected_owner": expected.as_ref().ok(),
        "expected_owner_error": expected.as_ref().err(),
        "library": library,
        "library_sha256": lib_sha,
        "owner": owner,
        "supported_owner_targets": identity::supported_owner_targets(),
        "build_target": pim_ladybug::native::BUILD_TARGET,
    })
}
