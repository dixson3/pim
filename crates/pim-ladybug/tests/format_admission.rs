//! format_admission: current-format safety is decided before any writable
//! native open. Absent, empty, foreign, bare-native, scaffold,
//! truncated, corrupt, newer, incompatible-engine, inconsistent and
//! symlink-aliased inputs are refused and left byte-for-byte unchanged;
//! creation publishes atomically without clobbering; a valid store opens
//! (positive controls) and one canonical store has one Database object per
//! process.
//!
//! Repair design D9: a genuinely recovery-pending store (`common/pending.rs`)
//! passes byte-level admission and is recovered by a writable open;
//! irregular recovery artifacts, and malformed or foreign recovery intents,
//! are refused unchanged; an interrupted publication is refused by
//! admission (`RecoveryInterrupted`); a stale staging directory without an
//! intent never blocks an ordinary store.

#[path = "common/pending.rs"]
mod pending;

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use pim_core::{GraphRead, Mutation, Namespace, Props, ReplicaId};
use pim_ladybug::envelope::{self, DATABASE_FILE, ENVELOPE_FILE};
use pim_ladybug::{Engine, EngineConfig, Error, LadybugStore, Location};
use sha2::{Digest, Sha256};

/// A refusal classifier.
type Check = fn(&Error) -> bool;

fn cfg() -> EngineConfig {
    EngineConfig::default()
}

/// Every entry under `root` (or `root` itself): relative path -> kind +
/// content hash / link target. Used to prove refusals change nothing.
fn tree(root: &Path) -> BTreeMap<PathBuf, String> {
    fn walk(base: &Path, p: &Path, out: &mut BTreeMap<PathBuf, String>) {
        let rel = p.strip_prefix(base).unwrap().to_path_buf();
        let m = match fs::symlink_metadata(p) {
            Ok(m) => m,
            Err(_) => {
                out.insert(rel, "absent".into());
                return;
            }
        };
        if m.file_type().is_symlink() {
            out.insert(rel, format!("link:{}", fs::read_link(p).unwrap().display()));
        } else if m.is_dir() {
            out.insert(rel, "dir".into());
            let mut entries: Vec<_> = fs::read_dir(p)
                .unwrap()
                .map(|e| e.unwrap().path())
                .collect();
            entries.sort();
            for e in entries {
                walk(base, &e, out);
            }
        } else {
            let bytes = fs::read(p).unwrap();
            out.insert(
                rel,
                format!(
                    "file:{}:{}",
                    bytes.len(),
                    hex::encode(Sha256::digest(&bytes))
                ),
            );
        }
    }
    let mut out = BTreeMap::new();
    walk(root.parent().unwrap_or(root), root, &mut out);
    out
}

/// Create a valid store with one committed node, closed again.
fn make_store(path: &Path) -> String {
    let store = LadybugStore::create_detached(path, &cfg()).unwrap();
    let mut s = store.session(ReplicaId::new("r")).unwrap();
    s.apply(
        &Namespace::new("local"),
        vec![Mutation::create("issue", Props::new())],
    )
    .unwrap();
    store.store_uuid().to_string()
}

fn read_envelope(store: &Path) -> serde_json::Value {
    serde_json::from_slice(&fs::read(store.join(ENVELOPE_FILE)).unwrap()).unwrap()
}

fn write_envelope_value(store: &Path, v: &serde_json::Value) {
    fs::write(
        store.join(ENVELOPE_FILE),
        serde_json::to_vec_pretty(v).unwrap(),
    )
    .unwrap();
}

/// Open must fail with `check`, and every byte under `watch` must be
/// unchanged afterwards.
fn refused_unchanged(path: &Path, watch: &Path, check: impl Fn(&Error) -> bool) -> Error {
    let before = tree(watch);
    let err = LadybugStore::open_detached(path, &cfg()).unwrap_err();
    assert!(
        check(&err),
        "unexpected refusal for {}: {err:?}",
        path.display()
    );
    assert_eq!(tree(watch), before, "refusal modified {}", watch.display());
    // Refusals are stable: a second attempt refuses the same way.
    let again = LadybugStore::open_detached(path, &cfg()).unwrap_err();
    assert_eq!(again.to_string(), err.to_string());
    assert_eq!(tree(watch), before);
    err
}

// ---- positive controls ------------------------------------------------------

#[test]
fn created_store_is_published_admitted_and_reopens() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    let uuid = make_store(&path);

    // Publication left exactly the store (no staging leftovers, no WAL).
    let names: Vec<String> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["store".to_string()]);

    let admitted = envelope::inspect(&path).unwrap();
    let lock = pim_ladybug::native::lock();
    assert_eq!(
        admitted.envelope.format,
        envelope::MATERIALIZED_ENVELOPE_FORMAT
    );
    assert_eq!(admitted.envelope.store_uuid, uuid);
    assert_eq!(
        admitted.envelope.native_storage_version,
        lock.storage_version
    );
    assert_eq!(admitted.envelope.native_library_source, lock.library_source);
    let header = envelope::read_db_header(&admitted.database).unwrap();
    assert_eq!(header.database_id, admitted.envelope.native_database_id);
    assert_eq!(header.storage_version, 49);

    let store = LadybugStore::open_detached(&path, &cfg()).unwrap();
    assert_eq!(store.store_uuid(), uuid);
    assert_eq!(store.metadata().unwrap()["store_uuid"], uuid);
    assert_eq!(
        store.metadata().unwrap()["schema_version"],
        pim_ladybug::schema::STORE_SCHEMA_VERSION.to_string()
    );
    let s = store.session(ReplicaId::new("r")).unwrap();
    assert_eq!(s.all_nodes().unwrap().len(), 1);
}

#[test]
fn memory_store_has_no_envelope_and_its_own_identity() {
    let a = LadybugStore::memory(&cfg()).unwrap();
    let b = LadybugStore::memory(&cfg()).unwrap();
    assert_eq!(a.location(), &Location::Memory);
    assert!(a.envelope().is_none());
    assert_ne!(a.store_uuid(), b.store_uuid());
    assert_eq!(a.metadata().unwrap()["format"], "pim-ladybug");
}

#[test]
fn symlinked_store_root_resolves_to_the_canonical_store() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real");
    let uuid = make_store(&real);
    let alias = dir.path().join("alias");
    symlink(&real, &alias).unwrap();
    let store = LadybugStore::open_detached(&alias, &cfg()).unwrap();
    assert_eq!(store.store_uuid(), uuid);
    assert_eq!(
        store.location(),
        &Location::Persistent(fs::canonicalize(&real).unwrap())
    );
    // The alias and the real path are one store: a second Database object
    // in this process is refused (the native lock only covers other
    // processes).
    let err = LadybugStore::open_detached(&real, &cfg()).unwrap_err();
    assert!(matches!(err, Error::AlreadyOpen { .. }), "{err:?}");
    drop(store);
    LadybugStore::open_detached(&real, &cfg()).unwrap();
}

// ---- creation refusals ----------------------------------------------------------

#[test]
fn create_never_adopts_or_clobbers_an_existing_path() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file");
    fs::write(&file, b"keep me").unwrap();
    let empty = dir.path().join("empty");
    fs::create_dir(&empty).unwrap();
    let existing = dir.path().join("existing");
    make_store(&existing);
    let link = dir.path().join("link");
    symlink(dir.path().join("nowhere"), &link).unwrap();

    let before = tree(dir.path());
    for p in [&file, &empty, &existing, &link] {
        let err = LadybugStore::create_detached(p, &cfg()).unwrap_err();
        assert!(
            matches!(err, Error::PathExists { .. }),
            "{}: {err:?}",
            p.display()
        );
    }
    assert_eq!(tree(dir.path()), before);

    // The no-clobber rename itself refuses an existing (even empty)
    // destination, closing the check-then-rename race.
    let staging = dir.path().join("staging");
    fs::create_dir(&staging).unwrap();
    let err = envelope::rename_noclobber(&staging, &empty).unwrap_err();
    assert!(matches!(err, Error::PathExists { .. }), "{err:?}");
    assert!(staging.is_dir() && empty.is_dir());

    // A missing parent is an error and creates nothing.
    let deep = dir.path().join("no/such/parent/store");
    assert!(LadybugStore::create_detached(&deep, &cfg()).is_err());
    assert!(!dir.path().join("no").exists());
}

// ---- open refusals ------------------------------------------------------------------

#[test]
fn absent_and_empty_paths_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let absent = dir.path().join("absent");
    refused_unchanged(&absent, dir.path(), |e| matches!(e, Error::Absent { .. }));
    assert!(!absent.exists(), "open never creates a store");

    let empty = dir.path().join("empty");
    fs::create_dir(&empty).unwrap();
    let err = refused_unchanged(&empty, &empty, |e| matches!(e, Error::NotAStore { .. }));
    assert!(err.to_string().contains("empty directory"));
    assert_eq!(fs::read_dir(&empty).unwrap().count(), 0);
}

#[test]
fn foreign_files_and_directories_are_refused_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("notes.txt");
    fs::write(&file, b"hello, not a database").unwrap();
    refused_unchanged(&file, &file, |e| matches!(e, Error::NotAStore { .. }));

    let foreign = dir.path().join("foreign");
    fs::create_dir(&foreign).unwrap();
    fs::write(foreign.join("data.bin"), [0u8, 1, 2, 3]).unwrap();
    // Even a plausible database file without an envelope is foreign.
    fs::write(foreign.join(DATABASE_FILE), vec![0u8; 8192]).unwrap();
    let err = refused_unchanged(&foreign, &foreign, |e| matches!(e, Error::NotAStore { .. }));
    assert!(err.to_string().contains("foreign directory"), "{err}");

    let other_format = dir.path().join("other-format");
    make_store(&other_format);
    let mut env = read_envelope(&other_format);
    env["format"] = "someone-elses-store".into();
    write_envelope_value(&other_format, &env);
    refused_unchanged(&other_format, &other_format, |e| {
        matches!(e, Error::NotAStore { .. })
    });
}

#[test]
fn foreign_file_is_refused_as_a_store_directory() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("pim.db");
    let mut bytes = b"unrelated application data".to_vec();
    bytes.resize(4096, 0);
    fs::write(&db, &bytes).unwrap();
    let err = refused_unchanged(&db, &db, |e| matches!(e, Error::NotAStore { .. }));
    assert_eq!(pim_core::Error::from(err).code(), "unsupported");
}

#[test]
fn bare_native_and_scaffold_databases_are_not_pim_stores() {
    let dir = tempfile::tempdir().unwrap();
    // A bare LadybugDB file (the baseline scaffold engine) at the store path.
    let bare = dir.path().join("bare.lbug");
    drop(Engine::create_persistent(&bare, &cfg()).unwrap());
    let err = refused_unchanged(&bare, dir.path(), |e| matches!(e, Error::NotAStore { .. }));
    assert!(err.to_string().contains("bare LadybugDB"), "{err}");

    // A scaffold database (schema version 0) inside a store directory whose
    // envelope claims the current format: byte admission passes (header id
    // matches) but the database's own metadata disagrees, so it is refused
    // via the read-only metadata check — never opened writable.
    let scaffold = dir.path().join("scaffold");
    let real = dir.path().join("real");
    make_store(&real);
    fs::create_dir(&scaffold).unwrap();
    drop(Engine::create_persistent(scaffold.join(DATABASE_FILE), &cfg()).unwrap());
    let header = envelope::read_db_header(&scaffold.join(DATABASE_FILE)).unwrap();
    let mut env = read_envelope(&real);
    env["native_database_id"] = header.database_id.into();
    write_envelope_value(&scaffold, &env);
    let err = refused_unchanged(&scaffold, &scaffold, |e| matches!(e, Error::Corrupt { .. }));
    assert!(err.to_string().contains("metadata"), "{err}");

    // An envelope declaring the scaffold schema is an unsupported format.
    let mut env = read_envelope(&real);
    env["schema_version"] = 0.into();
    write_envelope_value(&real, &env);
    refused_unchanged(&real, &real, |e| {
        matches!(e, Error::UnsupportedFormat { .. })
    });
}

#[test]
fn newer_or_incompatible_formats_are_refused_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    make_store(&path);
    let good = read_envelope(&path);

    let cases: Vec<(&str, serde_json::Value, Check)> = vec![
        ("envelope_version", 2.into(), |e| {
            matches!(e, Error::NewerFormat { .. })
        }),
        (
            "schema_version",
            (pim_ladybug::schema::STORE_SCHEMA_VERSION + 1).into(),
            |e| matches!(e, Error::NewerFormat { .. }),
        ),
        ("future_field", "x".into(), |e| {
            matches!(e, Error::NewerFormat { .. })
        }),
        ("native_storage_version", 50.into(), |e| {
            matches!(e, Error::NewerFormat { .. })
        }),
        ("native_storage_version", 48.into(), |e| {
            matches!(e, Error::IncompatibleEngine { .. })
        }),
        (
            "native_library_source",
            "release:LadybugDB/ladybug/latest".into(),
            |e| matches!(e, Error::IncompatibleEngine { .. }),
        ),
        ("database_file", "other.lbug".into(), |e| {
            matches!(e, Error::UnsupportedFormat { .. })
        }),
    ];
    for (field, value, check) in cases {
        let mut env = good.clone();
        env[field] = value;
        write_envelope_value(&path, &env);
        refused_unchanged(&path, &path, check);
    }
    // Damaged envelope JSON.
    fs::write(path.join(ENVELOPE_FILE), b"{\"format\": \"pim-ladybug-st").unwrap();
    refused_unchanged(&path, &path, |e| matches!(e, Error::Corrupt { .. }));
    // Oversized envelope.
    fs::write(path.join(ENVELOPE_FILE), vec![b' '; 70 * 1024]).unwrap();
    refused_unchanged(&path, &path, |e| matches!(e, Error::Corrupt { .. }));

    // Positive control: restoring the envelope makes the store admissible.
    write_envelope_value(&path, &good);
    LadybugStore::open_detached(&path, &cfg()).unwrap();
}

#[test]
fn truncated_corrupt_and_swapped_databases_are_refused_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    make_store(&path);
    let db = path.join(DATABASE_FILE);
    let original = fs::read(&db).unwrap();
    let original_env = fs::read(path.join(ENVELOPE_FILE)).unwrap();

    // Truncated below one page (the native library would treat this as a
    // NEW database and initialise it).
    fs::write(&db, &original[..1000]).unwrap();
    refused_unchanged(&path, &path, |e| matches!(e, Error::Corrupt { .. }));
    // Not page aligned.
    fs::write(&db, &original[..original.len() - 100]).unwrap();
    refused_unchanged(&path, &path, |e| matches!(e, Error::Corrupt { .. }));
    // Zero-length.
    fs::write(&db, b"").unwrap();
    refused_unchanged(&path, &path, |e| matches!(e, Error::Corrupt { .. }));
    // Damaged header magic.
    let mut bad = original.clone();
    bad[..4].copy_from_slice(b"XXXX");
    fs::write(&db, &bad).unwrap();
    refused_unchanged(&path, &path, |e| matches!(e, Error::Corrupt { .. }));
    // Header storage version differs from the envelope.
    let mut bad = original.clone();
    bad[4] = 50;
    fs::write(&db, &bad).unwrap();
    refused_unchanged(&path, &path, |e| matches!(e, Error::Corrupt { .. }));
    // Missing database file.
    fs::remove_file(&db).unwrap();
    refused_unchanged(&path, &path, |e| matches!(e, Error::Corrupt { .. }));

    // A database file from ANOTHER store (copied/swapped): the native
    // database id no longer matches the envelope.
    let other = dir.path().join("other");
    make_store(&other);
    fs::copy(other.join(DATABASE_FILE), &db).unwrap();
    let err = refused_unchanged(&path, &path, |e| matches!(e, Error::Corrupt { .. }));
    assert!(err.to_string().contains("database id"), "{err}");

    // Envelope and database consistent with each other but the envelope's
    // store identity was edited: refused by the read-only metadata check.
    fs::write(&db, &original).unwrap();
    let mut env = read_envelope(&path);
    env["store_uuid"] = "00000000-0000-4000-8000-000000000000".into();
    write_envelope_value(&path, &env);
    let err = refused_unchanged(&path, &path, |e| matches!(e, Error::Corrupt { .. }));
    assert!(err.to_string().contains("store_uuid"), "{err}");

    // Positive control: original bytes restored -> admissible again.
    fs::write(path.join(ENVELOPE_FILE), &original_env).unwrap();
    LadybugStore::open_detached(&path, &cfg()).unwrap();
}

#[test]
fn symlinked_or_irregular_components_are_refused_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    make_store(&path);
    let outside = dir.path().join("outside");
    fs::create_dir(&outside).unwrap();

    // Database file aliased through a symlink.
    let db = path.join(DATABASE_FILE);
    fs::rename(&db, outside.join("moved.lbug")).unwrap();
    symlink(outside.join("moved.lbug"), &db).unwrap();
    refused_unchanged(&path, dir.path(), |e| {
        matches!(e, Error::BadComponent { .. })
    });
    fs::remove_file(&db).unwrap();
    fs::rename(outside.join("moved.lbug"), &db).unwrap();

    // Envelope aliased through a symlink.
    let env = path.join(ENVELOPE_FILE);
    fs::rename(&env, outside.join("env.json")).unwrap();
    symlink(outside.join("env.json"), &env).unwrap();
    refused_unchanged(&path, dir.path(), |e| {
        matches!(e, Error::BadComponent { .. })
    });
    fs::remove_file(&env).unwrap();
    fs::rename(outside.join("env.json"), &env).unwrap();

    // WAL aliased through a symlink (would let a foreign log be replayed).
    let wal = path.join(format!("{DATABASE_FILE}.wal"));
    fs::write(outside.join("foreign.wal"), b"not ours").unwrap();
    symlink(outside.join("foreign.wal"), &wal).unwrap();
    refused_unchanged(&path, dir.path(), |e| {
        matches!(e, Error::BadComponent { .. })
    });
    fs::remove_file(&wal).unwrap();

    // A directory where the database file should be.
    fs::rename(&db, outside.join("db.keep")).unwrap();
    fs::create_dir(&db).unwrap();
    refused_unchanged(&path, dir.path(), |e| {
        matches!(e, Error::BadComponent { .. })
    });
    fs::remove_dir(&db).unwrap();
    fs::rename(outside.join("db.keep"), &db).unwrap();

    // Dangling store-root symlink.
    let dangling = dir.path().join("dangling");
    symlink(dir.path().join("nope"), &dangling).unwrap();
    refused_unchanged(&dangling, dir.path(), |e| {
        matches!(e, Error::NotAStore { .. })
    });

    // Positive control: all components restored.
    LadybugStore::open_detached(&path, &cfg()).unwrap();
}

#[test]
fn unsupported_targets_fail_clearly() {
    // No fallback engine for a target outside the lock.
    let lock = pim_ladybug::native::lock();
    let err = pim_ladybug::native::target_lock_for(lock, "x86_64-pc-windows-msvc").unwrap_err();
    assert!(matches!(err, Error::UnsupportedPlatform { .. }));
    assert_eq!(err.code(), "unsupported");
}

// ---- D9: recovery-pending admission ------------------------------------------

const PENDING_CHILD: &str = "pending_child";

/// Child for the shared recovery-pending fixture (inert in a normal run).
#[test]
fn pending_child() {
    pending::pending_child_entry();
}

#[test]
fn recovery_pending_store_is_admitted_and_recovered_not_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = pending::pending_copy(dir.path(), "store", PENDING_CHILD);
    // Byte-level admission does not depend on native recovery state.
    let admitted = envelope::inspect(&path).unwrap();
    assert!(pim_ladybug::recovery::recovery_pending(&admitted.database).unwrap());
    let store = LadybugStore::open_detached(&path, &cfg()).unwrap();
    assert!(pending::recovery_leftovers(&path).is_empty());
    assert_eq!(
        store.export().unwrap().events().len(),
        (pending::ACKED + 1) * pending::PER
    );
    assert!(store.verify().unwrap().mismatched.is_empty());
    drop(store);
    assert!(!pim_ladybug::recovery::recovery_pending(&path.join(DATABASE_FILE)).unwrap());
}

#[test]
fn irregular_recovery_artifacts_are_refused_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = pending::pending_copy(dir.path(), "store", PENDING_CHILD);
    let outside = dir.path().join("outside");
    fs::create_dir(&outside).unwrap();
    for name in pending::pending_artifacts(&path) {
        let a = path.join(&name);
        fs::rename(&a, outside.join(&name)).unwrap();
        symlink(outside.join(&name), &a).unwrap();
        refused_unchanged(&path, dir.path(), |e| {
            matches!(e, Error::BadComponent { .. })
        });
        fs::remove_file(&a).unwrap();
        fs::rename(outside.join(&name), &a).unwrap();
    }
    // A directory where a shadow file belongs.
    let shadow = path.join("graph.lbug.shadow");
    if !shadow.exists() {
        fs::create_dir(&shadow).unwrap();
        refused_unchanged(&path, dir.path(), |e| {
            matches!(e, Error::BadComponent { .. })
        });
        fs::remove_dir(&shadow).unwrap();
    }
    // Restored: recovers normally.
    LadybugStore::open_detached(&path, &cfg()).unwrap();
}

#[test]
fn malformed_or_foreign_recovery_intents_are_refused_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    let uuid = make_store(&path);
    let intent = path.join(pim_ladybug::recovery::INTENT_FILE);

    // Unparseable / malformed intent: corrupt, refused by admission.
    fs::write(&intent, b"{not json").unwrap();
    refused_unchanged(&path, dir.path(), |e| matches!(e, Error::Corrupt { .. }));
    fs::write(
        &intent,
        br#"{"version":1,"staging":"../escape","recovered_sha256":"00","store_uuid":"x"}"#,
    )
    .unwrap();
    refused_unchanged(&path, dir.path(), |e| matches!(e, Error::Corrupt { .. }));

    // Well-formed intent of another store: admission reports an
    // interrupted publication; the writable open refuses to complete it.
    let foreign = serde_json::json!({
        "version": 1,
        "staging": ".pim-recovery-deadbeef",
        "recovered_sha256": "0".repeat(64),
        "store_uuid": "00000000-0000-4000-8000-000000000000",
    });
    fs::write(&intent, serde_json::to_vec(&foreign).unwrap()).unwrap();
    assert!(matches!(
        envelope::inspect(&path),
        Err(Error::RecoveryInterrupted { .. })
    ));
    refused_unchanged(&path, dir.path(), |e| matches!(e, Error::Corrupt { .. }));

    // Own-store intent whose recovered database is not in place: a
    // fabricated intent cannot make open adopt the current file.
    let mut own = foreign.clone();
    own["store_uuid"] = serde_json::json!(uuid);
    fs::write(&intent, serde_json::to_vec(&own).unwrap()).unwrap();
    let e = refused_unchanged(&path, dir.path(), |e| matches!(e, Error::Corrupt { .. }));
    assert!(e.to_string().contains("recovery intent"), "{e}");

    // Removing the intent restores an ordinary store.
    fs::remove_file(&intent).unwrap();
    LadybugStore::open_detached(&path, &cfg()).unwrap();
}

#[test]
fn stale_recovery_staging_without_intent_does_not_block_open() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    make_store(&path);
    let stale = path.join(".pim-recovery-0badc0de");
    fs::create_dir(&stale).unwrap();
    fs::write(stale.join(DATABASE_FILE), b"partial").unwrap();
    let store = LadybugStore::open_detached(&path, &cfg()).unwrap();
    assert_eq!(store.records().unwrap().len(), 1);
}

// ---- journal-authority format (journal-authority contract §1, §5) ----------

/// A journal-authority store with one committed command, closed again.
fn make_journal_store(path: &Path) {
    let store = LadybugStore::create_journal(path, &cfg()).unwrap();
    let mut s = store.session(ReplicaId::new("r")).unwrap();
    s.apply(
        &Namespace::new("local"),
        vec![Mutation::create("issue", Props::new())],
    )
    .unwrap();
}

#[test]
fn journal_authority_store_is_admitted_only_by_its_own_constructor() {
    let dir = tempfile::tempdir().unwrap();
    let jpath = dir.path().join("journal-store");
    make_journal_store(&jpath);
    // Positive control: published without staging leftovers; reopens.
    let names: Vec<String> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["journal-store".to_string()]);
    let env = envelope::read_journal_store(&jpath).unwrap().unwrap();
    assert_eq!(env.format, envelope::JOURNAL_STORE_FORMAT);
    {
        let store = LadybugStore::open_journal(&jpath, &cfg()).unwrap();
        assert_eq!(store.journal_identity().unwrap().journal_id, env.journal_id);
        assert_eq!(store.journal_head().unwrap().sequence, 1);
        let s = store.session(ReplicaId::new("r")).unwrap();
        assert_eq!(s.all_nodes().unwrap().len(), 1);
        // The materialization is a distinct format in metadata too.
        assert_eq!(
            store.metadata().unwrap()["format"],
            pim_ladybug::schema::MATERIALIZED_FORMAT_NAME
        );
    }
    // Native-directory admission never opens a journal-authority root...
    refused_unchanged(&jpath, &jpath, |e| {
        matches!(e, Error::JournalAuthorityStore { .. })
    });
    // ...and the journal-authority constructor never adopts a native
    // directory (its own materialization) as a store root.
    let native = jpath.join(envelope::NATIVE_DIR);
    let before = tree(&jpath);
    assert!(matches!(
        LadybugStore::open_journal(&native, &cfg()),
        Err(Error::WrongAuthority { .. })
    ));
    assert_eq!(tree(&jpath), before);
    // create_journal never clobbers.
    let before = tree(&jpath);
    assert!(matches!(
        LadybugStore::create_journal(&jpath, &cfg()),
        Err(Error::PathExists { .. })
    ));
    assert_eq!(tree(&jpath), before);
}

#[test]
fn retired_native_authoritative_stores_are_refused_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    // The retired layout: `pim-store.json` with format `pim-ladybug-store`
    // and the database at the store root, no command journal.
    let legacy = dir.path().join("legacy");
    make_store(&legacy);
    let mut env = read_envelope(&legacy);
    env["format"] = serde_json::json!(envelope::RETIRED_ENVELOPE_FORMAT);
    write_envelope_value(&legacy, &env);
    assert!(envelope::is_retired_store(&legacy));
    let before = tree(&legacy);
    let retired = |e: &Error| {
        assert!(matches!(e, Error::RetiredFormat { .. }), "{e:?}");
        assert_eq!(e.code(), "unsupported");
        let m = e.to_string();
        assert!(
            m.contains("pim-ladybug-store") && m.contains("retired"),
            "{m}"
        );
    };
    for _ in 0..2 {
        retired(&envelope::inspect(&legacy).unwrap_err());
        retired(&LadybugStore::open_detached(&legacy, &cfg()).unwrap_err());
        retired(&LadybugStore::open_journal(&legacy, &cfg()).unwrap_err());
        retired(&LadybugStore::rebuild_native(&legacy, &cfg()).unwrap_err());
        retired(&LadybugStore::read_journal_export(&legacy).unwrap_err());
        retired(&LadybugStore::backup_authority_at(&legacy).unwrap_err());
        assert!(LadybugStore::journal_request_status_at(&legacy, "x").is_err());
    }
    assert_eq!(tree(&legacy), before, "retired store bytes changed");
    // A detached native directory is not a store root either.
    let detached = dir.path().join("detached");
    make_store(&detached);
    let before = tree(&detached);
    assert!(matches!(
        LadybugStore::open_journal(&detached, &cfg()),
        Err(Error::WrongAuthority { .. })
    ));
    assert_eq!(tree(&detached), before);
    // Absent / empty / foreign paths are refused by the journal path too.
    assert!(matches!(
        LadybugStore::open_journal(dir.path().join("absent"), &cfg()),
        Err(Error::Absent { .. })
    ));
    let empty = dir.path().join("empty");
    fs::create_dir(&empty).unwrap();
    assert!(matches!(
        LadybugStore::open_journal(&empty, &cfg()),
        Err(Error::NotAStore { .. })
    ));
}

#[test]
fn newer_or_damaged_journal_store_envelopes_are_refused_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let jpath = dir.path().join("j");
    make_journal_store(&jpath);
    let file = jpath.join(envelope::JOURNAL_STORE_FILE);
    let good: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let cases: Vec<(&str, serde_json::Value, Check)> = vec![
        ("version", 2.into(), |e| {
            matches!(e, Error::NewerFormat { .. })
        }),
        ("version", 0.into(), |e| {
            matches!(e, Error::UnsupportedFormat { .. })
        }),
        ("future_field", "x".into(), |e| {
            matches!(e, Error::NewerFormat { .. })
        }),
        ("journal_id", "foreign".into(), |e| {
            matches!(e, Error::AuthorityRefused { .. })
        }),
    ];
    for (field, value, check) in cases {
        let mut v = good.clone();
        v[field] = value;
        fs::write(&file, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
        let before = tree(&jpath);
        let e = LadybugStore::open_journal(&jpath, &cfg()).unwrap_err();
        assert!(check(&e), "{field}: {e:?}");
        assert_eq!(tree(&jpath), before);
    }
    fs::write(&file, b"{\"format\": \"pim-journal-st").unwrap();
    assert!(matches!(
        LadybugStore::open_journal(&jpath, &cfg()),
        Err(Error::Corrupt { .. })
    ));
    fs::write(&file, serde_json::to_vec_pretty(&good).unwrap()).unwrap();
    LadybugStore::open_journal(&jpath, &cfg()).unwrap();
}
