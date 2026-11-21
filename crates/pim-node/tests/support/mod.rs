//! Test support: an isolated owner runtime and a bundled-owner directory
//! assembled from the owner executable built with this crate
//! (`pim-node-test-owner`, the same `pim_owner::cli::main_entry` and engine
//! as `pim-owner`), with a manifest written by
//! `pim_owner::identity::manifest_for` exactly as packaging does.

#![allow(dead_code)]

use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use pim_owner::identity::{OWNER_EXE, OWNER_MANIFEST, manifest_for};

/// Short private owner runtime/state dirs (Unix socket paths are bounded),
/// exported once before any store is opened by this test binary.
pub fn owner_env() -> &'static Path {
    static BASE: OnceLock<PathBuf> = OnceLock::new();
    BASE.get_or_init(|| {
        let base = PathBuf::from(format!("/tmp/pim-nb-{}", std::process::id()));
        let (rt, st) = (base.join("rt"), base.join("st"));
        for d in [&base, &rt, &st] {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(d)
                .unwrap();
        }
        // SAFETY: runs once under the OnceLock, before this binary's tests
        // read the owner environment (every store test calls it first).
        unsafe {
            std::env::set_var("PIM_OWNER_RUNTIME_DIR", &rt);
            std::env::set_var("PIM_OWNER_STATE_DIR", &st);
        }
        base
    })
}

/// Copy the test owner executable into `dir` as the bundled `pim-owner`.
pub fn install_owner(dir: &Path) -> PathBuf {
    let exe = dir.join(OWNER_EXE);
    std::fs::copy(env!("CARGO_BIN_EXE_pim-node-test-owner"), &exe).unwrap();
    exe
}

/// Write the manifest for the owner in `dir`.
pub fn write_manifest(dir: &Path) {
    let m = manifest_for(&dir.join(OWNER_EXE)).unwrap();
    std::fs::write(
        dir.join(OWNER_MANIFEST),
        serde_json::to_vec_pretty(&m).unwrap(),
    )
    .unwrap();
}

/// A complete, valid bundle directory (shared by the test binary).
pub fn bundle() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = owner_env().join("bundle");
        std::fs::create_dir_all(&dir).unwrap();
        install_owner(&dir);
        write_manifest(&dir);
        dir
    })
}

/// A fresh directory for stores (under the system temp dir).
pub fn tmpdir() -> tempfile::TempDir {
    owner_env();
    tempfile::tempdir().unwrap()
}

/// Live owner pid of `store`, if any.
pub fn owner_pid(store: &Path) -> Option<u32> {
    let r = pim_owner::client::status(store, pim_owner::ClientOptions::new("test-status")).ok()?;
    r.owner.map(|o| o.pid)
}

/// Stop `store`'s owner (orderly) and return whether one was running.
pub fn stop_owner(store: &Path) -> bool {
    pim_owner::client::stop(
        store,
        pim_owner::ClientOptions::new("test-stop"),
        Duration::from_secs(20),
    )
    .unwrap()
}

/// Whether process `pid` exists.
pub fn alive(pid: u32) -> bool {
    // SAFETY: signal 0 only checks for existence/permission.
    unsafe { libc_kill(pid as i32, 0) == 0 }
}

unsafe extern "C" {
    #[link_name = "kill"]
    fn libc_kill(pid: i32, sig: i32) -> i32;
}
