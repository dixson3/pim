//! native_artifact: the linked LadybugDB engine is the immutable pinned
//! release (never mutable `latest`), its static archive matches the pinned
//! checksum, it reports the pinned native/storage version, in-memory and
//! persistent construction work with transactional visibility, existing
//! paths are refused unchanged, and platform link dependencies are recorded.
//!
//! Set PIM_LADYBUG_NATIVE_REPORT=<file> to write a JSON evidence report.

use std::path::Path;

use lbug::{Connection, Database, SystemConfig, Value};
use pim_ladybug::native::{self, NativeIdentity, NativeLock};
use pim_ladybug::schema::{self, keys};
use pim_ladybug::{Engine, EngineConfig, Error, StorageKind};

const EXPECTED_SOURCE: &str = "release:LadybugDB/ladybug/v0.22.3";

fn count(c: &Connection<'_>, q: &str) -> i64 {
    match c.query(q).unwrap().next().unwrap().first() {
        Some(Value::Int64(n)) => *n,
        other => panic!("unexpected count {other:?}"),
    }
}

#[test]
fn linked_engine_is_the_immutable_pinned_release() {
    let id = native::verify_linked().expect("linked engine matches the native lock");
    assert_eq!(id.library_source, EXPECTED_SOURCE);
    assert!(
        !id.library_source.contains("latest"),
        "mutable latest must never be linked: {}",
        id.library_source
    );
    let lock = native::lock();
    assert_eq!(id.crate_version, lock.rust_crate.version);
    assert_eq!(id.storage_version, lock.storage_version);
    assert_eq!(id.target, native::BUILD_TARGET);
    // The cargo [env] pin reached rustc for this test crate too.
    assert_eq!(option_env!("LBUG_VERSION"), Some("0.22.3"));
}

#[test]
fn linked_archive_matches_pinned_checksum() {
    let check = native::verify_archive().expect("linked liblbug.a matches the lock");
    let target = native::target_lock().unwrap();
    assert_eq!(check.sha256, target.liblbug_a_sha256);
    assert_eq!(check.headers.len(), native::lock().headers.len());
    // The archive was selected from the version-keyed cache, not `latest`.
    let dir = check.path.parent().unwrap().to_string_lossy().into_owned();
    assert!(dir.contains("version-0.22.3"), "archive dir {dir}");
}

#[test]
fn identity_check_refuses_mutable_or_foreign_engines() {
    let lock = native::lock();
    let good = NativeIdentity {
        crate_version: lock.rust_crate.version.clone(),
        library_source: lock.library_source.clone(),
        library_dir: None,
        storage_version: lock.storage_version,
        target: "aarch64-apple-darwin".into(),
    };
    native::check_identity(&good, lock).expect("pinned identity accepted");
    for source in [
        "release:LadybugDB/ladybug/latest",
        "release:LadybugDB/ladybug/v0.22.2",
        "run:LadybugDB/ladybug/123",
        "external",
        "source",
        "release:someone-else/ladybug/v0.22.3",
    ] {
        let bad = NativeIdentity {
            library_source: source.into(),
            ..good.clone()
        };
        let err = native::check_identity(&bad, lock).unwrap_err();
        assert!(
            matches!(err, Error::NativeMismatch { .. }),
            "{source}: {err}"
        );
    }
    let bad_storage = NativeIdentity {
        storage_version: lock.storage_version + 1,
        ..good.clone()
    };
    assert!(matches!(
        native::check_identity(&bad_storage, lock),
        Err(Error::NativeMismatch {
            what: "native storage version",
            ..
        })
    ));
    let bad_crate = NativeIdentity {
        crate_version: "0.22.4".into(),
        ..good
    };
    assert!(matches!(
        native::check_identity(&bad_crate, lock),
        Err(Error::NativeMismatch {
            what: "lbug crate version",
            ..
        })
    ));
}

#[test]
fn unsupported_targets_are_refused_without_fallback() {
    let lock = native::lock();
    let supported: Vec<_> = lock.targets.keys().cloned().collect();
    assert_eq!(
        supported,
        vec!["aarch64-apple-darwin", "x86_64-unknown-linux-gnu"],
        "initial owner platforms"
    );
    for t in [
        "x86_64-pc-windows-msvc",
        "x86_64-apple-darwin",
        "aarch64-unknown-linux-gnu",
        "x86_64-unknown-linux-musl",
    ] {
        assert!(
            matches!(
                native::target_lock_for(lock, t),
                Err(Error::UnsupportedPlatform { .. })
            ),
            "{t}"
        );
    }
}

#[test]
fn lock_is_self_consistent_and_matches_workspace_pin() {
    let lock: &NativeLock = native::lock();
    assert_eq!(lock.schema, "pim-ladybug-native-lock/1");
    assert_eq!(lock.release_tag, format!("v{}", lock.rust_crate.version));
    assert_eq!(
        lock.library_source,
        format!("release:{}/{}", lock.upstream_repository, lock.release_tag)
    );
    assert_eq!(lock.release_commit.len(), 40);
    let hex64 = |s: &str| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit());
    for (name, t) in &lock.targets {
        assert!(hex64(&t.archive_sha256), "{name}");
        assert!(hex64(&t.liblbug_a_sha256), "{name}");
        assert_eq!(t.owner_support, "supported");
    }
    assert!(lock.headers.values().all(|h| hex64(h)));
    let cfg = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.cargo/config.toml"),
    )
    .expect("workspace .cargo/config.toml");
    assert!(cfg.contains(&format!(
        "LBUG_VERSION = {{ value = \"{}\", force = true }}",
        lock.rust_crate.version
    )));
    assert!(cfg.contains("LBUG_LINUX_VARIANT = { value = \"compat\", force = true }"));
    // The manifest pins the exact crate version too.
    let manifest =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap();
    assert!(manifest.contains(&format!("lbug = \"={}\"", lock.rust_crate.version)));
}

#[test]
fn tampered_or_missing_archives_are_refused() {
    let lock = native::lock();
    let target = native::target_lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(
        native::verify_archive_dir(dir.path(), target, lock),
        Err(Error::ArchiveUnavailable { .. })
    ));
    std::fs::write(dir.path().join("liblbug.a"), b"not the pinned engine").unwrap();
    assert!(matches!(
        native::verify_archive_dir(dir.path(), target, lock),
        Err(Error::ChecksumMismatch { .. })
    ));
    // Right archive, tampered header.
    let real = native::verify_archive().unwrap();
    let real_dir = real.path.parent().unwrap();
    std::fs::copy(real_dir.join("liblbug.a"), dir.path().join("liblbug.a")).unwrap();
    for h in lock.headers.keys() {
        std::fs::copy(real_dir.join(h), dir.path().join(h)).unwrap();
    }
    native::verify_archive_dir(dir.path(), target, lock).expect("faithful copy verifies");
    std::fs::write(dir.path().join("lbug.hpp"), b"// altered").unwrap();
    assert!(matches!(
        native::verify_archive_dir(dir.path(), target, lock),
        Err(Error::ChecksumMismatch { .. })
    ));
}

fn assert_scaffold_metadata(meta: &std::collections::BTreeMap<String, String>) {
    assert_eq!(meta[keys::FORMAT], schema::FORMAT_NAME);
    assert_eq!(meta[keys::SCHEMA_VERSION], "0");
    assert_eq!(meta[keys::NATIVE_LIBRARY_SOURCE], EXPECTED_SOURCE);
    assert_eq!(meta[keys::NATIVE_CRATE_VERSION], "0.22.3");
    assert_eq!(
        meta[keys::NATIVE_STORAGE_VERSION],
        native::lock().storage_version.to_string()
    );
    assert_eq!(meta.len(), 5);
}

/// Writer-local visibility, commit publication and rollback on one Database
/// object through two connections.
fn exercise_transactions(engine: &Engine) {
    let w = engine.connection().unwrap();
    let r = engine.connection().unwrap();
    w.query("CREATE NODE TABLE Probe(id INT64, PRIMARY KEY(id))")
        .unwrap();
    pim_ladybug::engine::in_transaction(&w, |c| {
        c.query("CREATE (:Probe {id: 1})")?;
        assert_eq!(count(c, "MATCH (p:Probe) RETURN count(p)"), 1);
        assert_eq!(count(&r, "MATCH (p:Probe) RETURN count(p)"), 0);
        Ok(())
    })
    .unwrap();
    assert_eq!(count(&r, "MATCH (p:Probe) RETURN count(p)"), 1);
    // A failing statement (duplicate primary key) aborts the transaction;
    // the original error is returned, not the rollback's.
    let err = pim_ladybug::engine::in_transaction(&w, |c| {
        c.query("CREATE (:Probe {id: 2})")?;
        c.query("CREATE (:Probe {id: 1})")?;
        Ok(())
    })
    .unwrap_err();
    let msg = err.to_string();
    assert!(matches!(err, Error::Native(_)), "{msg}");
    assert!(
        !msg.contains("No active transaction"),
        "rollback masked cause: {msg}"
    );
    assert_eq!(count(&r, "MATCH (p:Probe) RETURN count(p)"), 1);
    assert_eq!(count(&w, "MATCH (p:Probe) RETURN count(p)"), 1);
}

#[test]
fn in_memory_construction_reports_identity_and_is_transactional() {
    let engine = Engine::in_memory(&EngineConfig::default()).unwrap();
    assert_eq!(engine.kind(), &StorageKind::Memory);
    assert_eq!(engine.identity().library_source, EXPECTED_SOURCE);
    assert_scaffold_metadata(&engine.metadata().unwrap());
    exercise_transactions(&engine);
    // Two in-memory engines are independent.
    let other = Engine::in_memory(&EngineConfig::default()).unwrap();
    let conn = other.connection().unwrap();
    let Err(err) = conn.query("MATCH (p:Probe) RETURN count(p)") else {
        panic!("table must be absent in an independent engine");
    };
    assert!(err.to_string().contains("Probe"), "{err}");
}

#[test]
fn persistent_construction_persists_and_stores_are_independent() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.lbdb");
    let b = dir.path().join("b.lbdb");
    {
        let ea = Engine::create_persistent(&a, &EngineConfig::default()).unwrap();
        let eb = Engine::create_persistent(&b, &EngineConfig::default()).unwrap();
        assert_eq!(ea.kind(), &StorageKind::Persistent(a.clone()));
        exercise_transactions(&ea);
        assert_scaffold_metadata(&eb.metadata().unwrap());
    }
    assert!(a.exists() && b.exists());
    // Reopen through the raw native API (safe-open admission is a later
    // plan step) and check durable state.
    for (path, probes) in [(&a, Some(1)), (&b, None)] {
        let db = Database::new(path, SystemConfig::default().buffer_pool_size(64 << 20)).unwrap();
        let c = Connection::new(&db).unwrap();
        assert_scaffold_metadata(&pim_ladybug::engine::read_metadata(&c).unwrap());
        match probes {
            Some(n) => assert_eq!(count(&c, "MATCH (p:Probe) RETURN count(p)"), n),
            None => assert!(c.query("MATCH (p:Probe) RETURN count(p)").is_err()),
        }
    }
}

#[test]
fn persistent_construction_refuses_existing_paths_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = EngineConfig::default();
    let file = dir.path().join("existing.lbdb");
    std::fs::write(&file, b"foreign bytes").unwrap();
    let empty = dir.path().join("empty.lbdb");
    std::fs::write(&empty, b"").unwrap();
    let subdir = dir.path().join("dir.lbdb");
    std::fs::create_dir(&subdir).unwrap();
    let orphan = dir.path().join("orphan.lbdb");
    std::fs::write(dir.path().join("orphan.lbdb.wal"), b"wal").unwrap();
    let link = dir.path().join("link.lbdb");
    std::os::unix::fs::symlink(dir.path().join("absent-target"), &link).unwrap();
    for p in [&file, &empty, &subdir, &orphan, &link] {
        let err = Engine::create_persistent(p, &cfg).unwrap_err();
        assert!(
            matches!(err, Error::PathExists { .. }),
            "{}: {err}",
            p.display()
        );
    }
    assert_eq!(std::fs::read(&file).unwrap(), b"foreign bytes");
    assert_eq!(std::fs::read(&empty).unwrap(), b"");
    assert_eq!(
        std::fs::read(dir.path().join("orphan.lbdb.wal")).unwrap(),
        b"wal"
    );
    assert!(!orphan.exists());
    assert!(!dir.path().join("absent-target").exists());
}

fn dynamic_dependencies() -> Vec<String> {
    let exe = std::env::current_exe().unwrap();
    let (tool, args): (&str, Vec<&std::ffi::OsStr>) = if cfg!(target_os = "macos") {
        ("otool", vec!["-L".as_ref(), exe.as_os_str()])
    } else {
        ("ldd", vec![exe.as_os_str()])
    };
    let out = std::process::Command::new(tool)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("{tool} is required to record link dependencies: {e}"));
    assert!(out.status.success(), "{tool} failed");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .skip(usize::from(cfg!(target_os = "macos")))
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

#[test]
fn platform_link_dependencies_are_recorded_and_engine_is_static() {
    let deps = dynamic_dependencies();
    assert!(
        !deps.iter().any(|d| d.contains("liblbug")),
        "engine must be statically linked: {deps:?}"
    );
    let report = serde_json::json!({
        "identity": native::verify_linked().unwrap(),
        "archive": native::verify_archive().unwrap(),
        "target": native::BUILD_TARGET,
        "dynamic_dependencies": deps,
        "lock": serde_json::from_str::<serde_json::Value>(native::NATIVE_LOCK_JSON).unwrap(),
    });
    if let Some(path) = std::env::var_os("PIM_LADYBUG_NATIVE_REPORT") {
        std::fs::write(path, serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    }
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}

/// Canary for the owner-runtime step. The native file lock refuses a second
/// read-write Database object from ANOTHER process (spike evidence), but in
/// this pinned build a second object on the same path inside the SAME
/// process is not refused. PIM's own lifetime lock must therefore exclude
/// in-process duplicates too; this test fails (prompting a finding update)
/// if the engine behaviour changes.
#[test]
fn same_process_second_writer_is_not_excluded_by_the_native_lock() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("dup.lbdb");
    let first = Engine::create_persistent(&p, &EngineConfig::default()).unwrap();
    let second = Database::new(&p, SystemConfig::default().buffer_pool_size(64 << 20));
    assert!(
        second.is_ok(),
        "native lock now refuses in-process duplicates; update the owner-runtime finding"
    );
    drop(second);
    drop(first);
}
