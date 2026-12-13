//! Plan `ladybugdb-option-b`, step `bindings-packages`: the binding facades
//! (shared by Node and Python) on LadybugDB.
//!
//! * memory mode (`":memory:"` / `ladybug-memory:`) is owned by the handle
//!   and needs no owner;
//! * persistent mode (`ladybug:DIR` / a directory path) goes through the
//!   per-store owner, auto-started from the verified bundled `pim-owner`:
//!   several handles read each other's committed writes immediately, each
//!   with its own replica and actor, and share one owner process; independent
//!   stores get independent owners;
//! * a missing / tampered / older bundled owner, or an old package manifest,
//!   is refused before anything is created. Unrelated files remain unchanged.
//!
//! Real owner processes in an isolated runtime; owned temporary stores only.

mod support;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use pim_embed::Facade;
use pim_embed::{OpenOpts, Pim, bundle};
use pim_owner::identity::{self, OWNER_EXE, OWNER_MANIFEST};
use serde_json::{Value, json};
use support::*;

fn lb(store: &Path) -> String {
    format!("ladybug:{}", store.display())
}

fn open_facade(store: &Path, replica: &str) -> Facade {
    Facade::open_with(store.to_str().unwrap(), Some(replica), None, Some(bundle())).unwrap()
}

fn open_pim(store: &Path, cwd: &Path, replica: &str, actor: &str, create: bool) -> Pim {
    Pim::open(
        &lb(store),
        Some("work"),
        OpenOpts {
            actor: Some(actor.into()),
            replica: Some(replica.into()),
            cwd: Some(cwd.to_path_buf()),
            create,
            owner_dir: Some(bundle().to_path_buf()),
            ..OpenOpts::default()
        },
    )
    .unwrap()
}

fn err_text<T>(r: pim_core::Result<T>) -> String {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => format!("[{}] {e}", e.code()),
    }
}

#[test]
fn memory_mode_is_ladybug_owned_by_the_handle() {
    let empty = tmpdir();
    // No bundle needed (an empty owner dir is never consulted).
    let mut a = Facade::open_with(":memory:", None, None, Some(empty.path())).unwrap();
    assert_eq!(a.backend(), "ladybug");
    let id = a
        .create("issue", Some(&json!({"title": "m"})), None)
        .unwrap();
    assert_eq!(a.get(&id).unwrap().unwrap()["props"]["title"], "m");
    let hits = a.query(Some(&json!({"kind": "issue"})), None).unwrap();
    assert_eq!(hits.as_array().unwrap().len(), 1);
    // Another memory handle is an independent store.
    let b = Facade::open(":memory:", None, None).unwrap();
    assert!(b.get(&id).unwrap().is_none());
    // The high-level facade's memory locator.
    let mut p = Pim::open("ladybug-memory:", Some("work"), OpenOpts::default()).unwrap();
    assert_eq!(p.store_uri(), "ladybug-memory:");
    let v = p
        .verb(
            "node_create",
            json!({"kind": "task", "prop-str": ["title=x"]}),
        )
        .unwrap()
        .data;
    assert_eq!(v["node"]["props"]["title"], "x");
}

#[test]
fn persistent_clients_share_one_owner_with_their_own_identities() {
    let dir = tmpdir();
    let store = dir.path().join("store");
    let mut a = open_facade(&store, "rep-a");
    let mut b = open_facade(&store, "rep-b");
    assert_eq!(a.backend(), "ladybug");
    let pid = owner_pid(&store).expect("an owner serves the store");
    assert!(alive(pid));

    // Current reads: b sees a's committed write without reopening, and
    // vice versa.
    let id = a
        .create("issue", Some(&json!({"title": "shared"})), None)
        .unwrap();
    assert_eq!(b.get(&id).unwrap().unwrap()["props"]["title"], "shared");
    b.apply(
        &json!([{"target": id, "by": "bob", "op": {"op": "label_add", "label": "seen"}}]),
        None,
    )
    .unwrap();
    assert_eq!(a.get(&id).unwrap().unwrap()["labels"], json!(["seen"]));

    // Per-session identities: each handle's events carry its own replica.
    a.apply(
        &json!([{"target": id, "by": "alice", "op": {"op": "comment", "body": "from a"}}]),
        None,
    )
    .unwrap();
    b.apply(
        &json!([{"target": id, "by": "bob", "op": {"op": "comment", "body": "from b"}}]),
        None,
    )
    .unwrap();
    let node = a.get(&id).unwrap().unwrap();
    let by_body = |body: &str| -> Value {
        node["comments"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["body"] == body)
            .cloned()
            .unwrap()
    };
    assert_eq!(by_body("from a")["stamp"]["replica"], "rep-a", "{node}");
    assert_eq!(by_body("from a")["by"], "alice");
    assert_eq!(by_body("from b")["stamp"]["replica"], "rep-b", "{node}");
    assert_eq!(by_body("from b")["by"], "bob");

    // The high-level facade joins the same owner (own replica and actor):
    // app init, an app command, and a generic read from another handle.
    let cwd = dir.path().join("proj");
    std::fs::create_dir_all(&cwd).unwrap();
    let mut p = open_pim(&store, &cwd, "rep-c", "carol", true);
    p.init(cwd.to_str().unwrap(), "issue", Value::Null).unwrap();
    let created = p
        .run(
            "create",
            &[("title".to_string(), "via app".to_string())]
                .into_iter()
                .collect(),
            None,
        )
        .unwrap();
    assert!(p.last_command().is_some(), "create committed a command");
    assert_eq!(
        created.receipt.as_ref(),
        p.last_command(),
        "the owner-served call returns its own receipt"
    );
    let created = created.data;
    assert_eq!(p.read_session().err().unwrap().code(), "unsupported");
    assert!(
        p.last_command().is_none(),
        "failed capture clears the receipt"
    );
    let tid = created["node"]["id"].as_str().unwrap().to_owned();
    let mut q = open_pim(&store, &cwd, "rep-d", "dave", false);
    q.verb("comment", json!({"id": tid, "text": "dave was here"}))
        .unwrap();
    let shown = p.verb("node_show", json!({"id": tid})).unwrap().data;
    let text = shown.to_string();
    assert!(text.contains("dave was here"), "{shown}");
    assert!(text.contains("rep-d"), "{shown}");
    assert_eq!(b.get(&tid).unwrap().unwrap()["props"]["title"], "via app");

    // One owner process served all four handles.
    assert_eq!(owner_pid(&store), Some(pid));
    drop((a, b, p, q));
    assert!(stop_owner(&store));
    for _ in 0..200 {
        if !alive(pid) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert!(!alive(pid), "owner {pid} exited after an orderly stop");
    assert_eq!(owner_pid(&store), None);

    // A reopen auto-starts a new owner and reads the durable state.
    let c = open_facade(&store, "rep-e");
    assert_eq!(c.get(&id).unwrap().unwrap()["labels"], json!(["seen"]));
    let pid2 = owner_pid(&store).unwrap();
    assert_ne!(pid2, pid);
    drop(c);
    assert!(stop_owner(&store));
}

#[test]
fn independent_stores_have_independent_owners() {
    let dir = tmpdir();
    let (s1, s2) = (dir.path().join("one"), dir.path().join("two"));
    let mut a = open_facade(&s1, "r1");
    let b = open_facade(&s2, "r2");
    let id = a.create("issue", None, None).unwrap();
    assert!(b.get(&id).unwrap().is_none(), "stores are independent");
    let (p1, p2) = (owner_pid(&s1).unwrap(), owner_pid(&s2).unwrap());
    assert_ne!(p1, p2);
    drop((a, b));
    assert!(stop_owner(&s1));
    assert_eq!(owner_pid(&s1), None);
    assert_eq!(
        owner_pid(&s2),
        Some(p2),
        "stopping one store's owner leaves the other"
    );
    assert!(stop_owner(&s2));
}

fn copy_bundle(to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for f in [OWNER_EXE, OWNER_MANIFEST] {
        std::fs::copy(bundle().join(f), to.join(f)).unwrap();
    }
}

fn refused(owner_dir: &Path, want: &[&str]) {
    let dir = tmpdir();
    let store = dir.path().join("never");
    let e = err_text(Facade::open_with(
        store.to_str().unwrap(),
        None,
        None,
        Some(owner_dir),
    ));
    for w in want {
        assert!(e.contains(w), "{e:?} lacks {w:?}");
    }
    let e2 = err_text(Pim::open(
        &lb(&store),
        None,
        OpenOpts {
            create: true,
            owner_dir: Some(owner_dir.to_path_buf()),
            ..OpenOpts::default()
        },
    ));
    for w in want {
        assert!(e2.contains(w), "{e2:?} lacks {w:?}");
    }
    assert!(
        std::fs::symlink_metadata(&store).is_err(),
        "nothing created at the store path"
    );
    assert_eq!(owner_pid(&store), None);
}

#[test]
fn missing_or_mismatched_bundled_owners_are_refused_before_open() {
    let root = tmpdir();

    // Missing executable (empty package directory).
    let empty = root.path().join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    refused(
        &empty,
        &["owner_unavailable", "missing", "never search PATH"],
    );

    // Executable without its manifest.
    let no_manifest = root.path().join("no-manifest");
    copy_bundle(&no_manifest);
    std::fs::remove_file(no_manifest.join(OWNER_MANIFEST)).unwrap();
    refused(&no_manifest, &["owner_unavailable", "manifest"]);

    // Tampered executable (checksum differs from the manifest).
    let tampered = root.path().join("tampered");
    copy_bundle(&tampered);
    let mut bytes = std::fs::read(tampered.join(OWNER_EXE)).unwrap();
    bytes.extend_from_slice(b"\0tampered");
    std::fs::write(tampered.join(OWNER_EXE), bytes).unwrap();
    refused(&tampered, &["owner_mismatch", "checksum"]);

    // An older owner build, consistently packaged (manifest checksum
    // matches the executable): its reported identity differs.
    let older = root.path().join("older");
    std::fs::create_dir_all(&older).unwrap();
    let mut old_id = identity::this_build().unwrap();
    old_id.pim_version = "0.0.9".into();
    let script = format!(
        "#!/bin/sh\necho '{}'\n",
        json!({"ok": true, "data": old_id})
    );
    let exe = older.join(OWNER_EXE);
    std::fs::write(&exe, script).unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    let manifest = identity::OwnerManifest {
        schema: identity::MANIFEST_SCHEMA.into(),
        executable: OWNER_EXE.into(),
        sha256: identity::sha256_file(&exe).unwrap(),
        identity: identity::this_build().unwrap(),
    };
    std::fs::write(
        older.join(OWNER_MANIFEST),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();
    refused(
        &older,
        &[
            "owner_mismatch",
            "owner version mismatch",
            "pim version",
            "0.0.9",
        ],
    );

    // A package manifest written for another owner protocol.
    let old_manifest = root.path().join("old-manifest");
    copy_bundle(&old_manifest);
    let mut m: identity::OwnerManifest =
        serde_json::from_slice(&std::fs::read(old_manifest.join(OWNER_MANIFEST)).unwrap()).unwrap();
    m.identity.protocol += 1;
    std::fs::write(
        old_manifest.join(OWNER_MANIFEST),
        serde_json::to_vec(&m).unwrap(),
    )
    .unwrap();
    refused(&old_manifest, &["owner_mismatch", "owner protocol"]);
}

#[test]
fn foreign_file_is_refused_unchanged() {
    let dir = tmpdir();
    let db = dir.path().join("foreign.db");
    let before = b"unrelated application data";
    std::fs::write(&db, before).unwrap();
    let e = err_text(Facade::open_with(
        db.to_str().unwrap(),
        None,
        None,
        Some(bundle()),
    ));
    assert!(e.starts_with("[unsupported]"), "{e}");
    assert_eq!(std::fs::read(&db).unwrap(), before, "bytes unchanged");
    assert_eq!(owner_pid(&db), None);
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dst = to.join(e.file_name());
        let ty = e.file_type().unwrap();
        if ty.is_dir() {
            copy_tree(&e.path(), &dst);
        } else if ty.is_file() {
            std::fs::copy(e.path(), &dst).unwrap();
        }
    }
}

/// Store refusals keep their envelope code through the binding facades
/// (Node and Python format the same `pim_core::Error`): a verbatim copy of
/// a store whose original holds the identity is `duplicate_identity`, and a
/// retired native-authoritative store directory is `unsupported`.
#[test]
fn store_refusals_keep_their_codes_through_the_bindings() {
    let dir = tmpdir();
    let store = dir.path().join("store");
    let mut a = open_facade(&store, "r");
    a.create("issue", None, None).unwrap();
    drop(a);
    assert!(stop_owner(&store));
    let copy = dir.path().join("copy");
    copy_tree(&store, &copy);
    let e = err_text(Facade::open_with(
        copy.to_str().unwrap(),
        Some("r"),
        None,
        Some(bundle()),
    ));
    assert!(e.starts_with("[duplicate_identity]"), "{e}");
    let e = err_text(Pim::open(
        &lb(&copy),
        Some("work"),
        OpenOpts {
            cwd: Some(dir.path().to_path_buf()),
            owner_dir: Some(bundle().to_path_buf()),
            ..OpenOpts::default()
        },
    ));
    assert!(e.starts_with("[duplicate_identity]"), "{e}");
    assert_eq!(owner_pid(&copy), None);

    let legacy = dir.path().join("legacy");
    std::fs::create_dir(&legacy).unwrap();
    let envelope =
        br#"{"format": "pim-ladybug-store", "envelope_version": 1, "schema_version": 1}"#;
    std::fs::write(legacy.join("pim-store.json"), envelope).unwrap();
    std::fs::write(legacy.join("graph.lbug"), vec![0x5a; 8192]).unwrap();
    let e = err_text(Facade::open_with(
        legacy.to_str().unwrap(),
        None,
        None,
        Some(bundle()),
    ));
    assert!(
        e.starts_with("[unsupported]") && e.contains("retired"),
        "{e}"
    );
    assert_eq!(
        std::fs::read(legacy.join("pim-store.json")).unwrap(),
        envelope
    );
    let mut names: Vec<_> = std::fs::read_dir(&legacy)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["graph.lbug", "pim-store.json"], "nothing added");
}

#[test]
fn native_identity_reports_the_pinned_engine_and_the_bundle() {
    let v = bundle::native_identity(Some(bundle()));
    assert_eq!(
        v["native"]["library_source"],
        "release:LadybugDB/ladybug/v0.22.3"
    );
    assert_eq!(v["native"]["storage_version"], 49);
    assert_eq!(v["native_verified"], true);
    assert_eq!(v["owner"]["ok"], true, "{v}");
    assert_eq!(v["owner"]["identity"], v["expected_owner"]);
    let targets = v["supported_owner_targets"].as_array().unwrap();
    assert!(targets.contains(&json!("aarch64-apple-darwin")));
    assert!(targets.contains(&json!("x86_64-unknown-linux-gnu")));
    let empty = tmpdir();
    let v = bundle::native_identity(Some(empty.path()));
    assert_eq!(v["owner"]["ok"], false);
    assert_eq!(v["owner"]["code"], "owner_unavailable");
}

/// `Pim::store_identity` on an owner-served `ladybug:` store: the journal
/// head matches the receipt of the last committing call and the head
/// `graph export` records; a fork reports a new store identity.
#[test]
fn store_identity_on_a_persistent_store_matches_receipt_and_export() {
    let dir = tmpdir();
    let store = dir.path().join("store");
    let mut pim = open_pim(&store, dir.path(), "rep-a", "alice", true);
    pim.init(dir.path().to_str().unwrap(), "issue", Value::Null)
        .unwrap();
    pim.verb(
        "node_create",
        json!({"kind": "task", "prop-str": ["title=one"]}),
    )
    .unwrap();
    let receipt = pim.last_command().cloned().expect("a committing call");
    let id = pim.store_identity().unwrap();
    assert!(pim.last_command().is_none(), "a read clears the receipt");
    assert_eq!(id["backend"], "ladybug");
    assert_eq!(id["journal_id"], receipt["journal_id"]);
    assert_eq!(id["head"], receipt["head"]);
    assert_eq!(id["seq"], id["head"]["sequence"]);
    assert!(id["store_id"].is_string());

    let global = pim_embed::args::GlobalArgs {
        store: Some(lb(&store)),
        ..Default::default()
    };
    let exported = pim_embed::graph_export(&global, dir.path(), "file:out.edn").unwrap();
    assert_eq!(exported.data["head"], id["head"]);
    assert_eq!(exported.data["store_id"], id["store_id"]);
    assert_eq!(
        pim.store_identity().unwrap(),
        id,
        "an export writes nothing"
    );

    let forked = dir.path().join("forked");
    let fork_global = pim_embed::args::GlobalArgs {
        store: Some(lb(&forked)),
        ..Default::default()
    };
    pim_embed::graph_fork(&fork_global, dir.path(), "file:out.edn").unwrap();
    let f = open_pim(&forked, dir.path(), "rep-b", "bob", false)
        .store_identity()
        .unwrap();
    assert_ne!(f["store_id"], id["store_id"]);
    assert_eq!(f["backend"], "ladybug");
}
