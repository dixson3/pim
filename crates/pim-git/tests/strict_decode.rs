//! plan-013 C4/C5 (#21): the actual Git consumers — WAL chunk decode,
//! snapshot decode, snapshot creation and warm rebuild — refuse unknown
//! typed fields instead of dropping them, never rewrite the refused input
//! and never manufacture a lossy replacement snapshot. Valid streams keep
//! exact identities through WAL, snapshot and reopen.
//!
//! Valid data comes from the real writer. Malformed data is hand-injected
//! with hermetic `git` plumbing into owned temporary repositories.

mod common;

use std::path::Path;
use std::process::{Command, Stdio};

use pim_core::ids::{Namespace, NodeId, ReplicaId};
use pim_core::{Iota, Journal, Op, Store};
use pim_git::GitJournal;
use serde_json::{Value, json};

fn git(gd: &Path, args: &[&str], stdin: Option<&[u8]>) -> String {
    let mut c = Command::new("git");
    c.env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "-c",
            "user.name=injector",
            "-c",
            "user.email=injector@invalid",
        ])
        .arg("--git-dir")
        .arg(gd)
        .args(args)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = c.spawn().expect("git on PATH");
    if let Some(b) = stdin {
        use std::io::Write;
        child.stdin.take().unwrap().write_all(b).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "setup: git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn blob(gd: &Path, bytes: &[u8]) -> String {
    git(gd, &["hash-object", "-w", "--stdin"], Some(bytes))
}

fn mktree(gd: &Path, entries: &[(&str, &str, &str)]) -> String {
    let spec: String = entries
        .iter()
        .map(|(mode, sha, name)| {
            let kind = if *mode == "040000" { "tree" } else { "blob" };
            format!("{mode} {kind} {sha}\t{name}\n")
        })
        .collect();
    git(gd, &["mktree"], Some(spec.as_bytes()))
}

fn refs(gd: &Path) -> String {
    git(
        gd,
        &[
            "for-each-ref",
            "--format=%(refname) %(objectname)",
            "refs/pim/",
        ],
        None,
    )
}

/// Serialize JSON iota values as a canonical chunk payload (CBOR).
fn cbor(iotas: &[Value]) -> Vec<u8> {
    let v = serde_cbor_2::value::to_value(iotas).unwrap();
    serde_cbor_2::to_vec(&v).unwrap()
}

/// Append a hand-made WAL commit carrying `iotas` (JSON) to `ns`.
fn inject_wal(gd: &Path, ns: &str, iotas: &[Value]) {
    let payload = cbor(iotas);
    let id = pim_git::event_id_hex(&payload);
    let chunk = blob(gd, &pim_git::encode_chunk_payload(&payload));
    let path = format!("events/2026/10/30/{id}.bin");
    let meta = blob(
        gd,
        json!({"format":"pim-wal","version":1,"ns":ns,"count":iotas.len(),"chunk":path})
            .to_string()
            .as_bytes(),
    );
    let leaf_name = format!("{id}.bin");
    let t_day = mktree(gd, &[("100644", &chunk, &leaf_name)]);
    let t_mon = mktree(gd, &[("040000", &t_day, "30")]);
    let t_year = mktree(gd, &[("040000", &t_mon, "10")]);
    let t_events = mktree(gd, &[("040000", &t_year, "2026")]);
    let root = mktree(
        gd,
        &[
            ("100644", &meta, "meta.json"),
            ("040000", &t_events, "events"),
        ],
    );
    let wal = format!("refs/pim/{ns}/wal");
    let parent = git(gd, &["rev-parse", &wal], None);
    let commit = git(
        gd,
        &["commit-tree", &root, "-p", &parent, "-m", "hand-injected"],
        None,
    );
    git(gd, &["update-ref", &wal, &commit], None);
}

/// Write a NEWER snapshot naming the current WAL head with `iotas` as payload.
fn inject_snapshot(gd: &Path, ns: &str, iotas: &[Value]) {
    let head = git(gd, &["rev-parse", &format!("refs/pim/{ns}/wal")], None);
    let meta = blob(
        gd,
        json!({"format":"pim-snapshot","version":1,"ns":ns,"count":iotas.len(),"wal_head":head})
            .to_string()
            .as_bytes(),
    );
    let snap = blob(gd, &cbor(iotas));
    let root = mktree(
        gd,
        &[
            ("100644", &meta, "meta.json"),
            ("100644", &snap, "snapshot.cbor"),
        ],
    );
    let commit = git(
        gd,
        &["commit-tree", &root, "-m", "hand-injected snapshot"],
        None,
    );
    git(
        gd,
        &[
            "update-ref",
            &format!("refs/pim/{ns}/snapshots/99999999999999"),
            &commit,
        ],
        None,
    );
}

fn valid_repo(dir: &Path) -> (std::path::PathBuf, Vec<Iota>) {
    let repo = dir.join("j.git");
    let mut s = Store::new(GitJournal::init_bare(&repo).unwrap(), common::replica());
    common::drive(&mut s);
    let iotas = s.journal().replay(&common::ns()).unwrap();
    assert!(!iotas.is_empty(), "setup");
    (repo, iotas)
}

fn json_of(i: &Iota) -> Value {
    serde_json::to_value(i).unwrap()
}

/// A next iota (valid shape) following `prev`, as JSON.
fn next_comment(prev: &Iota) -> Value {
    json_of(&Iota {
        lamport: prev.lamport + 1,
        replica: ReplicaId::new("injector"),
        at: prev.at,
        ns: prev.ns.clone(),
        target: prev.target,
        by: None,
        op: Op::Comment { body: "c".into() },
    })
}

fn set(v: &mut Value, ptr: &str, key: &str, x: Value) {
    v.pointer_mut(ptr)
        .unwrap()
        .as_object_mut()
        .unwrap()
        .insert(key.into(), x);
}

/// Every consumer path must refuse; refs must be byte-identical afterwards
/// and no replacement snapshot may appear.
#[track_caller]
fn assert_refused_everywhere(repo: &Path, case: &str) {
    let ns = common::ns();
    let before = refs(repo);
    let j = GitJournal::open(repo).unwrap();
    assert!(
        j.replay(&ns).is_err(),
        "{case}: replay admitted unknown field"
    );
    assert!(
        Store::open(GitJournal::open(repo).unwrap(), common::replica()).is_err(),
        "{case}: Store::open admitted unknown field"
    );
    assert!(
        j.snapshot(&ns).is_err(),
        "{case}: snapshot re-encoded unknown structure"
    );
    assert_eq!(
        refs(repo),
        before,
        "{case}: refs changed (lossy snapshot or rewrite)"
    );
}

#[test]
fn unknown_field_in_wal_op_is_refused_without_lossy_snapshot() {
    let d = tempfile::tempdir().unwrap();
    let (repo, iotas) = valid_repo(d.path());
    let mut bad = next_comment(iotas.last().unwrap());
    set(&mut bad, "/op", "lang", json!("en"));
    inject_wal(&repo, "local", &[bad]);
    assert_refused_everywhere(&repo, "WAL op field");
}

#[test]
fn unknown_field_on_wal_iota_envelope_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let (repo, iotas) = valid_repo(d.path());
    let mut bad = next_comment(iotas.last().unwrap());
    set(&mut bad, "", "signature", json!("sig"));
    inject_wal(&repo, "local", &[bad]);
    assert_refused_everywhere(&repo, "WAL envelope field");
}

#[test]
fn unknown_field_in_wal_flattened_edge_and_unit_variant_is_refused() {
    for (case, patch) in [
        (
            "edge_add extra",
            json!({"op":"edge_add","id":"11".repeat(32),"from":"11".repeat(32),
                                  "to":"22".repeat(32),"type":"b","weight":3}),
        ),
        (
            "ref_add extra",
            json!({"op":"ref_add","id":"11".repeat(32),"kind":"url",
                                 "target":"t","checksum":"x"}),
        ),
        ("reopen extra", json!({"op":"reopen","why":"x"})),
        ("tombstone extra", json!({"op":"tombstone","why":"x"})),
    ] {
        let d = tempfile::tempdir().unwrap();
        let (repo, iotas) = valid_repo(d.path());
        let mut bad = next_comment(iotas.last().unwrap());
        bad["op"] = patch;
        inject_wal(&repo, "local", &[bad]);
        assert_refused_everywhere(&repo, case);
    }
}

#[test]
fn unknown_field_in_snapshot_payload_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let (repo, iotas) = valid_repo(d.path());
    let mut vals: Vec<Value> = iotas.iter().map(json_of).collect();
    set(&mut vals[0], "/op", "x_future", json!("identity-bearing"));
    inject_snapshot(&repo, "local", &vals);
    let before = refs(&repo);
    let ns = common::ns();
    assert!(
        GitJournal::open(&repo).unwrap().replay(&ns).is_err(),
        "snapshot with unknown field silently decoded"
    );
    assert!(Store::open(GitJournal::open(&repo).unwrap(), common::replica()).is_err());
    assert_eq!(refs(&repo), before);
}

#[test]
fn decode_chunk_refuses_unknown_fields_for_every_op_variant() {
    let base = |op: Value| json!({"lamport":1,"replica":"r","at":1,"ns":"local","target":"11".repeat(32),"op":op});
    let h = "11".repeat(32);
    let ops = vec![
        json!({"op":"create","kind":"k"}),
        json!({"op":"set","field":"f","value":1}),
        json!({"op":"close"}),
        json!({"op":"reopen"}),
        json!({"op":"tombstone"}),
        json!({"op":"edge_add","id":h,"from":h,"to":h,"type":"b"}),
        json!({"op":"edge_remove","id":h}),
        json!({"op":"label_add","label":"l"}),
        json!({"op":"label_remove","label":"l"}),
        json!({"op":"ref_add","id":h,"kind":"url","target":"t"}),
        json!({"op":"ref_remove","id":h}),
        json!({"op":"comment","body":"b"}),
        json!({"op":"gate_resolve","by":"a"}),
    ];
    assert_eq!(ops.len(), 13);
    let mut dropped = Vec::new();
    for op in ops {
        let name = op["op"].as_str().unwrap().to_string();
        let good = pim_git::encode_chunk_payload(&cbor(&[base(op.clone())]));
        assert!(
            pim_git::decode_chunk(&good).is_ok(),
            "{name}: valid CBOR must decode"
        );
        let mut bad_op = op;
        bad_op
            .as_object_mut()
            .unwrap()
            .insert("x_future".into(), json!(1));
        let bad = pim_git::encode_chunk_payload(&cbor(&[base(bad_op)]));
        if pim_git::decode_chunk(&bad).is_ok() {
            dropped.push(name);
        }
    }
    assert!(
        dropped.is_empty(),
        "CBOR unknown field dropped by {dropped:?}"
    );
}

#[test]
fn warm_rebuild_failure_keeps_prior_projection() {
    let d = tempfile::tempdir().unwrap();
    let (repo, iotas) = valid_repo(d.path());
    let mut s = Store::open(GitJournal::open(&repo).unwrap(), common::replica()).unwrap();
    let before = common::normalized_nodes(s.projection());
    let mut bad = next_comment(iotas.last().unwrap());
    set(&mut bad, "/op", "lang", json!("en"));
    inject_wal(&repo, "local", &[bad]);
    assert!(s.rebuild().is_err(), "rebuild admitted unknown field");
    assert_eq!(
        common::normalized_nodes(s.projection()),
        before,
        "projection replaced"
    );
}

#[test]
fn valid_stream_keeps_exact_identities_through_wal_snapshot_and_reopen() {
    let d = tempfile::tempdir().unwrap();
    let (repo, iotas) = valid_repo(d.path());
    let ns = common::ns();
    let j = GitJournal::open(&repo).unwrap();
    j.snapshot(&ns).unwrap().expect("snapshot written");
    let after_snap = GitJournal::open(&repo).unwrap().replay(&ns).unwrap();
    assert_eq!(
        after_snap, iotas,
        "exact iotas (ids, actors, ns, replica, lamport, at)"
    );
    for i in &after_snap {
        if i.op.is_create() {
            assert_eq!(i.derived_node_id(), i.target, "create birth id");
        }
        if let Op::EdgeAdd(e) = &i.op {
            assert_eq!(i.derived_edge_id(), e.id, "edge birth id");
        }
        if let Op::RefAdd(r) = &i.op {
            assert_eq!(i.derived_ref_id(), r.id, "ref birth id");
        }
    }
    // Patch targets are existing identities.
    let created: Vec<NodeId> = iotas
        .iter()
        .filter(|i| i.op.is_create())
        .map(|i| i.target)
        .collect();
    for i in iotas.iter().filter(|i| !i.op.is_create()) {
        assert!(
            created.contains(&i.target),
            "patch target is a created node"
        );
    }
    let s = Store::open(GitJournal::open(&repo).unwrap(), common::replica()).unwrap();
    let mut mem = Store::new(pim_core::MemoryJournal::new(), common::replica());
    common::drive(&mut mem);
    assert_eq!(
        common::normalized_nodes(s.projection()),
        common::normalized_nodes(mem.projection())
    );
    let _ = Namespace::new("unused");
}
