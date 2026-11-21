//! Owner executable identity and the bundled-owner distribution strategy
//! (plan `ladybugdb-option-b`, contract section 5, step `bindings-packages`).
//!
//! # Strategy: the owner executable ships inside each binding package
//!
//! An installed language binding (Node addon, Python extension) never looks
//! an owner up on `PATH` and never accepts a caller-supplied executable. The
//! package contains, next to its native library:
//!
//! * `pim-owner` — the owner executable built from the same workspace, the
//!   same pinned LadybugDB engine and the same owner protocol;
//! * `pim-owner.manifest.json` ([`OwnerManifest`]) — the executable's
//!   SHA-256 and its [`OwnerIdentity`], written at packaging time.
//!
//! Before a persistent (`ladybug:PATH`) store is opened, [`verify_bundled`]
//! proves that the bundled executable is the one the binding was built for:
//!
//! 1. the build target is a supported owner platform (else `unsupported`);
//! 2. the executable and manifest exist (else `owner_unavailable`, naming the
//!    missing file — there is no fallback lookup);
//! 3. the manifest identity equals this binding's [`OwnerIdentity`]
//!    (else `owner_mismatch`);
//! 4. the executable's SHA-256 equals the manifest's (else `owner_mismatch`);
//! 5. the executable itself, run as `pim-owner identity` (bounded wait),
//!    reports the same [`OwnerIdentity`] (else `owner_mismatch`).
//!
//! Only then is the executable handed to the client as its
//! [`OwnerCommand`] (`pim-owner serve`). The owner handshake still checks
//! protocol, store UUID, canonical location, generation and native engine
//! on every connection, so an owner already running (started by the CLI or
//! another binding) is accepted only when it speaks the same protocol and
//! engine.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::client::OwnerCommand;
use crate::error::{OwnerError, Result};

/// File name of the bundled owner executable.
pub const OWNER_EXE: &str = "pim-owner";
/// File name of the bundled owner manifest.
pub const OWNER_MANIFEST: &str = "pim-owner.manifest.json";
/// Manifest schema tag.
pub const MANIFEST_SCHEMA: &str = "pim-owner-manifest/1";
/// Identity schema tag.
pub const IDENTITY_SCHEMA: &str = "pim-owner-identity/1";
/// Default bound on the `pim-owner identity` probe.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(10);

/// What an owner executable (or a binding expecting one) is built from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnerIdentity {
    /// [`IDENTITY_SCHEMA`].
    pub schema: String,
    /// PIM workspace version.
    pub pim_version: String,
    /// Owner protocol version ([`crate::wire::PROTOCOL_VERSION`]).
    pub protocol: u32,
    /// Linked native engine library source (the immutable pin).
    pub native_library_source: String,
    /// Linked native storage version.
    pub native_storage_version: u64,
    /// Build target triple.
    pub target: String,
}

/// The package manifest describing the bundled owner executable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnerManifest {
    /// [`MANIFEST_SCHEMA`].
    pub schema: String,
    /// Executable file name (relative to the manifest's directory).
    pub executable: String,
    /// SHA-256 (hex) of the executable.
    pub sha256: String,
    /// Identity the executable reports.
    pub identity: OwnerIdentity,
}

/// A bundled owner that passed [`verify_bundled`].
#[derive(Clone, Debug)]
pub struct VerifiedOwner {
    /// The command clients auto-start (`<exe> serve`).
    pub command: OwnerCommand,
    /// Verified SHA-256 of the executable.
    pub sha256: String,
    /// Identity the executable reported.
    pub identity: OwnerIdentity,
}

/// This build's owner identity. Fails with `unsupported` on a target the
/// native lock does not support, or if the linked engine is not the pin.
pub fn this_build() -> Result<OwnerIdentity> {
    let native = pim_ladybug::verify_linked()?;
    Ok(OwnerIdentity {
        schema: IDENTITY_SCHEMA.into(),
        pim_version: env!("CARGO_PKG_VERSION").into(),
        protocol: crate::wire::PROTOCOL_VERSION,
        native_library_source: native.library_source,
        native_storage_version: native.storage_version,
        target: native.target,
    })
}

/// Targets on which persistent owner mode is supported (native lock
/// `owner_support == "supported"`).
pub fn supported_owner_targets() -> Vec<String> {
    pim_ladybug::native::lock()
        .targets
        .iter()
        .filter(|(_, t)| t.owner_support == "supported")
        .map(|(k, _)| k.clone())
        .collect()
}

/// Refuse persistent owner mode on `target` unless the native lock marks
/// it supported (no fallback artifact is ever chosen).
pub fn owner_platform_for(target: &str) -> Result<()> {
    let lock = pim_ladybug::native::lock();
    let entry = pim_ladybug::native::target_lock_for(lock, target)?;
    if entry.owner_support != "supported" {
        return Err(OwnerError::Store(pim_ladybug::Error::UnsupportedPlatform {
            target: target.into(),
            supported: supported_owner_targets(),
        }));
    }
    Ok(())
}

/// [`owner_platform_for`] this build's target.
pub fn owner_platform() -> Result<()> {
    owner_platform_for(pim_ladybug::native::BUILD_TARGET)
}

/// SHA-256 (hex) of the file at `path`.
pub fn sha256_file(path: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let mut f = std::fs::File::open(path).map_err(|e| OwnerError::io(path, e))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf).map_err(|e| OwnerError::io(path, e))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

/// Build the manifest for the owner executable at `exe` (packaging time):
/// probes the executable's reported identity, which must equal this build's.
pub fn manifest_for(exe: &Path) -> Result<OwnerManifest> {
    let expected = this_build()?;
    let reported = probe(exe, PROBE_TIMEOUT)?;
    check_same(exe, "executable", &expected, &reported)?;
    Ok(OwnerManifest {
        schema: MANIFEST_SCHEMA.into(),
        executable: OWNER_EXE.into(),
        sha256: sha256_file(exe)?,
        identity: reported,
    })
}

fn missing(exe: &Path, reason: String) -> OwnerError {
    OwnerError::OwnerExecutableMissing {
        exe: exe.to_path_buf(),
        reason,
    }
}

fn mismatch(exe: &Path, reason: String) -> OwnerError {
    OwnerError::OwnerExecutableMismatch {
        exe: exe.to_path_buf(),
        reason,
    }
}

fn check_same(
    exe: &Path,
    who: &str,
    expected: &OwnerIdentity,
    actual: &OwnerIdentity,
) -> Result<()> {
    let diff = |what: &str, e: String, a: String| {
        mismatch(
            exe,
            format!(
                "owner version mismatch: the {who} reports {what} {a}, this binding expects {e}"
            ),
        )
    };
    if actual.schema != expected.schema {
        return Err(diff(
            "identity schema",
            expected.schema.clone(),
            actual.schema.clone(),
        ));
    }
    if actual.pim_version != expected.pim_version {
        return Err(diff(
            "pim version",
            expected.pim_version.clone(),
            actual.pim_version.clone(),
        ));
    }
    if actual.protocol != expected.protocol {
        return Err(diff(
            "owner protocol",
            expected.protocol.to_string(),
            actual.protocol.to_string(),
        ));
    }
    if actual.native_library_source != expected.native_library_source
        || actual.native_storage_version != expected.native_storage_version
    {
        return Err(diff(
            "native engine",
            format!(
                "{} (storage {})",
                expected.native_library_source, expected.native_storage_version
            ),
            format!(
                "{} (storage {})",
                actual.native_library_source, actual.native_storage_version
            ),
        ));
    }
    if actual.target != expected.target {
        return Err(diff(
            "target",
            expected.target.clone(),
            actual.target.clone(),
        ));
    }
    Ok(())
}

/// Run `<exe> identity` (bounded by `timeout`) and parse what it reports.
pub fn probe(exe: &Path, timeout: Duration) -> Result<OwnerIdentity> {
    let mut child = Command::new(exe)
        .arg("identity")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| mismatch(exe, format!("cannot run the owner executable: {e}")))?;
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait().map_err(|e| OwnerError::io(exe, e))? {
            Some(s) => break s,
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(mismatch(
                    exe,
                    format!(
                        "`{} identity` did not answer within {} ms",
                        exe.display(),
                        timeout.as_millis()
                    ),
                ));
            }
            None => std::thread::sleep(Duration::from_millis(10)),
        }
    };
    let mut out = String::new();
    if let Some(mut s) = child.stdout.take() {
        let _ = s.read_to_string(&mut out);
    }
    let envelope: serde_json::Value = serde_json::from_str(out.trim()).map_err(|_| {
        mismatch(
            exe,
            format!("`identity` (exit {status}) did not print an identity envelope"),
        )
    })?;
    if envelope["ok"] != serde_json::Value::Bool(true) {
        return Err(mismatch(
            exe,
            format!("`identity` failed: {}", envelope["error"]),
        ));
    }
    serde_json::from_value(envelope["data"].clone())
        .map_err(|e| mismatch(exe, format!("malformed owner identity: {e}")))
}

/// Verify the owner bundled in `dir` (see the module docs) and return the
/// command clients may auto-start.
pub fn verify_bundled(dir: &Path, timeout: Duration) -> Result<VerifiedOwner> {
    owner_platform()?;
    let expected = this_build()?;
    let exe = dir.join(OWNER_EXE);
    let manifest_path = dir.join(OWNER_MANIFEST);
    if !dir.is_absolute() {
        return Err(missing(
            &exe,
            format!("package directory {} is not absolute", dir.display()),
        ));
    }
    match std::fs::symlink_metadata(&exe) {
        Ok(m) if m.is_file() => {}
        Ok(_) => {
            return Err(missing(
                &exe,
                "the bundled owner is not a regular file; reinstall the package".into(),
            ));
        }
        Err(_) => {
            return Err(missing(
                &exe,
                "the bundled owner executable is missing; reinstall the package \
                 (installed bindings never search PATH for an owner)"
                    .into(),
            ));
        }
    }
    let text = std::fs::read_to_string(&manifest_path).map_err(|_| {
        missing(
            &exe,
            format!(
                "the owner manifest {} is missing or unreadable; reinstall the package",
                manifest_path.display()
            ),
        )
    })?;
    let manifest: OwnerManifest = serde_json::from_str(&text)
        .map_err(|e| mismatch(&exe, format!("malformed owner manifest: {e}")))?;
    if manifest.schema != MANIFEST_SCHEMA || manifest.executable != OWNER_EXE {
        return Err(mismatch(
            &exe,
            format!(
                "unsupported owner manifest ({} for {:?})",
                manifest.schema, manifest.executable
            ),
        ));
    }
    check_same(&exe, "package manifest", &expected, &manifest.identity)?;
    let sha = sha256_file(&exe)?;
    if sha != manifest.sha256 {
        return Err(mismatch(
            &exe,
            format!(
                "owner executable checksum {sha} differs from the package manifest {}",
                manifest.sha256
            ),
        ));
    }
    let reported = probe(&exe, timeout)?;
    check_same(&exe, "owner executable", &expected, &reported)?;
    let command = OwnerCommand::new(&exe, &["serve"])?;
    Ok(VerifiedOwner {
        command,
        sha256: sha,
        identity: reported,
    })
}

/// Where the bundled owner of a package whose native library lives at
/// `library` is expected.
pub fn bundle_dir_of(library: &Path) -> Option<PathBuf> {
    library.parent().map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_build_is_supported_and_pinned() {
        let id = this_build().unwrap();
        assert_eq!(id.protocol, crate::wire::PROTOCOL_VERSION);
        assert_eq!(
            id.native_library_source,
            "release:LadybugDB/ladybug/v0.22.3"
        );
        owner_platform().unwrap();
    }

    #[test]
    fn unsupported_owner_platforms_are_refused() {
        for t in [
            "x86_64-pc-windows-msvc",
            "aarch64-unknown-linux-gnu",
            "x86_64-apple-darwin",
        ] {
            let e = owner_platform_for(t).unwrap_err();
            assert_eq!(e.code(), "unsupported", "{t}");
            assert!(e.to_string().contains(t), "{e}");
        }
        for t in ["aarch64-apple-darwin", "x86_64-unknown-linux-gnu"] {
            owner_platform_for(t).unwrap();
        }
    }

    #[test]
    fn identity_comparison_names_the_difference() {
        let e = this_build().unwrap();
        let mut a = e.clone();
        a.pim_version = "0.0.1".into();
        let err = check_same(Path::new("/x/pim-owner"), "owner executable", &e, &a).unwrap_err();
        assert_eq!(err.code(), "owner_mismatch");
        assert!(err.to_string().contains("owner version mismatch"), "{err}");
        let mut a = e.clone();
        a.protocol += 1;
        assert!(check_same(Path::new("/x"), "x", &e, &a).is_err());
        let mut a = e.clone();
        a.native_storage_version += 1;
        assert!(check_same(Path::new("/x"), "x", &e, &a).is_err());
        check_same(Path::new("/x"), "x", &e, &e.clone()).unwrap();
    }
}
