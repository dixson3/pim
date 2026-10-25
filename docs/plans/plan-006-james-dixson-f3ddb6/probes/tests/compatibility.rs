//! plan-006 Issue 4.1: compatibility BASELINE (current reader / current
//! writer, real backends). Every case in the baseline section is labelled
//! `baseline-real`: it asserts what the UNCHANGED pim code does today over
//! real SQLite / Git journals and the pim-app in-process verb layer (the CLI
//! code path). Nothing here is a fix and nothing here is a candidate model.
//!
//! Legacy fixtures live in `fixtures/legacy/` (see `manifest.json`). They are
//! produced by a one-time FREEZE step (never by run.sh):
//!
//! ```sh
//! T=$(mktemp -d); PIM_PROBE_FREEZE=1 PIM_PROBE_TMP=$T CARGO_TARGET_DIR=/tmp/p6-probes-target \
//!   cargo test --locked --offline --manifest-path <probes>/Cargo.toml --test compatibility -- --nocapture
//! ```
//!
//! Every normal run (`run.sh compatibility`) COPIES the committed fixtures
//! into the per-run scratch dir before opening anything; the committed files
//! are never opened by a store, and their sha256 is re-checked at the start
//! and at the end of the run.
//!
//! Layout: helpers, legacy generator, freeze, baseline-real cases, driver,
//! then the `CANDIDATE MODEL CASES (Issue 4.2)` section (appended by Issue
//! 4.2; model cases never certify production behaviour).
//!
//! External tools: `git` (pim-git sync already shells out to it) and `tar`
//! (fixture Git store is committed as a tarball).
//!
//! MIT, James Dixson.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use pim_app::app::AppCommand;
use pim_app::context::Context;
use pim_app::dag::{EdgeCommand, LabelCommand};
use pim_app::envelope::Envelope;
use pim_app::node::{CreateArgs, ListArgs, NodeCommand, RmArgs, ShowArgs, UpdateArgs};
use pim_app::ref_cmd::RefCommand;
use pim_app::{OpenMode, StoreLocator};
use pim_core::appspec::readiness::readiness;
use pim_core::{AppSpec, Error, Iota, Journal, Mutation, Namespace, NodeId, Op, ReplicaId, Store};
use pim_git::GitJournal;
use pim_plan006_probes::{Cases, negative_control, scratch};
use pim_sqlite::SqliteJournal;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const ISSUE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../../apps/issue.toml"
));
const GUIDANCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../../apps/guidance.toml"
));
const PROVENANCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../../apps/provenance.toml"
));

/// Fixed generation inputs (so op bytes and ids are deterministic).
const REPLICA: &str = "legacy-r1";
const ACTOR: &str = "legacy-actor";
/// Normalised wall clock: `at = AT_BASE + lamport * 1000` (2026-01-01T00:00Z).
/// `at` is excluded from ids but NOT from semantics (`created_at` orders
/// `_config` bindings), so the fixture keeps the normalised value.
const AT_BASE: i64 = 1_767_225_600_000;
const NSS: [&str; 4] = ["_config", "prov", "rules", "work"];

// ================================================================ helpers

fn issue() -> AppSpec {
    AppSpec::from_toml(ISSUE).expect("issue spec")
}
fn guidance() -> AppSpec {
    AppSpec::from_toml(GUIDANCE).expect("guidance spec")
}
fn provenance() -> AppSpec {
    AppSpec::from_toml(PROVENANCE).expect("provenance spec")
}
fn ns(s: &str) -> Namespace {
    Namespace::new(s)
}

fn legacy_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/legacy")
}

fn freezing() -> bool {
    std::env::var("PIM_PROBE_FREEZE").as_deref() == Ok("1")
}

fn sha256_bytes(b: &[u8]) -> String {
    hex::encode(Sha256::digest(b))
}

fn sha256_file(p: &Path) -> String {
    sha256_bytes(&std::fs::read(p).unwrap_or_else(|e| panic!("read {}: {e}", p.display())))
}

/// Error text plus the stable envelope code the CLI would emit.
fn err_desc(e: &Error) -> String {
    format!("[{}] {e}", Envelope::from_error(e).code().unwrap_or("?"))
}

fn read_json(p: &Path) -> Value {
    serde_json::from_str(
        &std::fs::read_to_string(p).unwrap_or_else(|e| {
            panic!("missing fixture {} ({e}); run the freeze step", p.display())
        }),
    )
    .unwrap()
}

fn ops_doc() -> Value {
    read_json(&legacy_dir().join("ops.json"))
}

fn handle(doc: &Value, name: &str) -> String {
    doc["handles"][name]
        .as_str()
        .unwrap_or_else(|| panic!("no handle {name}"))
        .to_string()
}

fn nid(hexid: &str) -> NodeId {
    NodeId::parse(hexid).unwrap()
}

/// Frozen iotas in fixture order (journal namespace order, then lamport).
fn frozen_iotas(doc: &Value) -> Vec<Iota> {
    doc["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| serde_json::from_str(r["iota_json"].as_str().unwrap()).unwrap())
        .collect()
}

/// Copy the committed SQLite fixture into scratch (never opened in place).
fn fixture_db(label: &str) -> PathBuf {
    let p = scratch(label).join("legacy.db");
    std::fs::copy(legacy_dir().join("legacy.db"), &p).unwrap();
    p
}

/// Copy the committed Git tarball into scratch and extract it there.
fn fixture_git(label: &str) -> PathBuf {
    let dir = scratch(label);
    let tar = dir.join("legacy-git.tar.gz");
    std::fs::copy(legacy_dir().join("legacy-git.tar.gz"), &tar).unwrap();
    let st = Command::new("tar")
        .arg("-xzf")
        .arg(&tar)
        .arg("-C")
        .arg(&dir)
        .status()
        .expect("run tar");
    assert!(st.success(), "tar -xf failed");
    dir.join("legacy.git")
}

/// Run `git --git-dir <gd> <args>` with a fixed identity/date; returns stdout.
fn git(gd: &Path, args: &[&str], stdin: Option<&[u8]>) -> Vec<u8> {
    let mut c = Command::new("git");
    c.arg("--git-dir")
        .arg(gd)
        .args(args)
        .env("GIT_AUTHOR_NAME", "probe")
        .env("GIT_AUTHOR_EMAIL", "probe@local")
        .env("GIT_COMMITTER_NAME", "probe")
        .env("GIT_COMMITTER_EMAIL", "probe@local")
        .env("GIT_AUTHOR_DATE", "1767225600 +0000")
        .env("GIT_COMMITTER_DATE", "1767225600 +0000")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = c.spawn().expect("spawn git");
    if let Some(b) = stdin {
        child.stdin.take().unwrap().write_all(b).unwrap();
    } else {
        drop(child.stdin.take());
    }
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

fn git_s(gd: &Path, args: &[&str], stdin: Option<&[u8]>) -> String {
    String::from_utf8(git(gd, args, stdin))
        .unwrap()
        .trim()
        .to_string()
}

/// `refs/pim*` refs as `name oid` lines (partial-write detector).
fn git_refs(gd: &Path) -> Vec<String> {
    git_s(
        gd,
        &["for-each-ref", "--format=%(refname) %(objectname)"],
        None,
    )
    .lines()
    .map(str::to_string)
    .collect()
}

/// Minimal canonical CBOR (RFC 7049 §3.9 key order: length, then bytes) of
/// a JSON value without floats. Validated against `pim_git::canonical_cbor`
/// by case HARNESS-001 before any injected chunk is trusted.
fn cbor(v: &Value, out: &mut Vec<u8>) {
    fn head(major: u8, n: u64, out: &mut Vec<u8>) {
        let m = major << 5;
        if n < 24 {
            out.push(m | n as u8);
        } else if n <= 0xff {
            out.push(m | 24);
            out.push(n as u8);
        } else if n <= 0xffff {
            out.push(m | 25);
            out.extend((n as u16).to_be_bytes());
        } else if n <= 0xffff_ffff {
            out.push(m | 26);
            out.extend((n as u32).to_be_bytes());
        } else {
            out.push(m | 27);
            out.extend(n.to_be_bytes());
        }
    }
    match v {
        Value::Null => out.push(0xf6),
        Value::Bool(b) => out.push(if *b { 0xf5 } else { 0xf4 }),
        Value::Number(n) => {
            if let Some(u) = n.as_u64() {
                head(0, u, out)
            } else if let Some(i) = n.as_i64() {
                head(1, (-1 - i) as u64, out)
            } else {
                panic!("cbor: floats unsupported")
            }
        }
        Value::String(s) => {
            head(3, s.len() as u64, out);
            out.extend(s.as_bytes());
        }
        Value::Array(a) => {
            head(4, a.len() as u64, out);
            a.iter().for_each(|x| cbor(x, out));
        }
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort_by(|a, b| a.len().cmp(&b.len()).then(a.cmp(b)));
            head(5, keys.len() as u64, out);
            for k in keys {
                cbor(&Value::String(k.clone()), out);
                cbor(&m[k], out);
            }
        }
    }
}

fn cbor_of(v: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    cbor(v, &mut out);
    out
}

fn has_float(v: &Value) -> bool {
    match v {
        Value::Number(n) => n.is_f64(),
        Value::Array(a) => a.iter().any(has_float),
        Value::Object(m) => m.values().any(has_float),
        _ => false,
    }
}

/// Write one WAL commit in pim-git's layout with RAW chunk bytes and a
/// chosen `meta.json` version (the transport/remote-writer path; nothing is
/// decoded). Returns the commit id.
fn raw_wal_commit(
    gd: &Path,
    space: &str,
    chunk: &[u8],
    event_id: &str,
    count: usize,
    meta_version: u32,
) -> String {
    let wal = format!("refs/pim/{space}/wal");
    let blob = git_s(gd, &["hash-object", "-w", "--stdin"], Some(chunk));
    let mk = |entries: &str| git_s(gd, &["mktree"], Some(entries.as_bytes()));
    let d = mk(&format!("100644 blob {blob}\t{event_id}.bin\n"));
    let m = mk(&format!("040000 tree {d}\t01\n"));
    let y = mk(&format!("040000 tree {m}\t01\n"));
    let ev = mk(&format!("040000 tree {y}\t2026\n"));
    let meta = json!({
        "format": "pim-wal", "version": meta_version, "ns": space, "count": count,
        "chunk": format!("events/2026/01/01/{event_id}.bin"),
    });
    let meta_blob = git_s(
        gd,
        &["hash-object", "-w", "--stdin"],
        Some(serde_json::to_string(&meta).unwrap().as_bytes()),
    );
    let root = mk(&format!(
        "100644 blob {meta_blob}\tmeta.json\n040000 tree {ev}\tevents\n"
    ));
    let parent = Command::new("git")
        .arg("--git-dir")
        .arg(gd)
        .args(["rev-parse", "--verify", "-q", &wal])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let msg = format!("pim append ns={space} count={count}");
    let commit = if parent.is_empty() {
        git_s(gd, &["commit-tree", &root, "-m", &msg], None)
    } else {
        git_s(gd, &["commit-tree", &root, "-p", &parent, "-m", &msg], None)
    };
    git(gd, &["update-ref", &wal, &commit], None);
    commit
}

/// Append raw iota JSON values as one well-formed v1 chunk.
fn raw_append_json(gd: &Path, space: &str, iotas: &[Value]) -> String {
    let payload = cbor_of(&Value::Array(iotas.to_vec()));
    let chunk = pim_git::encode_chunk_payload(&payload);
    let eid = pim_git::event_id_hex(&payload);
    raw_wal_commit(gd, space, &chunk, &eid, iotas.len(), 1)
}

/// Write a snapshot commit with raw payload and a chosen meta version.
fn raw_snapshot(
    gd: &Path,
    space: &str,
    payload: &[u8],
    count: usize,
    version: u32,
    unix_ms: u64,
) -> String {
    let head = git_s(gd, &["rev-parse", &format!("refs/pim/{space}/wal")], None);
    let meta = json!({"format": "pim-snapshot", "version": version, "ns": space,
                      "count": count, "wal_head": head});
    let mb = git_s(
        gd,
        &["hash-object", "-w", "--stdin"],
        Some(serde_json::to_string(&meta).unwrap().as_bytes()),
    );
    let pb = git_s(gd, &["hash-object", "-w", "--stdin"], Some(payload));
    let root = git_s(
        gd,
        &["mktree"],
        Some(format!("100644 blob {mb}\tmeta.json\n100644 blob {pb}\tsnapshot.cbor\n").as_bytes()),
    );
    let c = git_s(gd, &["commit-tree", &root, "-m", "pim snapshot"], None);
    git(
        gd,
        &[
            "update-ref",
            &format!("refs/pim/{space}/snapshots/{unix_ms}"),
            &c,
        ],
        None,
    );
    c
}

/// A raw iota as JSON (the shape every backend serializes).
fn raw_iota(lamport: u64, space: &str, target: &str, op: Value) -> Value {
    json!({
        "lamport": lamport, "replica": "probe-remote", "at": AT_BASE + lamport as i64 * 1000,
        "ns": space, "target": target, "by": "probe-remote", "op": op,
    })
}

/// Insert one raw row into a SQLite journal file (bypasses `Journal`).
fn sqlite_insert_raw(db: &Path, space: &str, lamport: u64, target: &str, op_json: &str) {
    let j = SqliteJournal::open(db).unwrap();
    j.connection()
        .execute(
            "INSERT INTO iota (ns, lamport, replica, at, target, by, op) \
             VALUES (?1, ?2, 'probe-remote', ?3, ?4, 'probe-remote', ?5)",
            (
                space,
                lamport as i64,
                AT_BASE + lamport as i64 * 1000,
                target,
                op_json,
            ),
        )
        .unwrap();
}

/// Inspect a SQLite file WITHOUT `SqliteJournal::open` (which may write or
/// refuse): attach it to an in-memory journal's connection.
fn sqlite_inspect(db: &Path) -> (Vec<String>, Option<String>, String) {
    let j = SqliteJournal::in_memory().unwrap();
    let c = j.connection();
    c.execute("ATTACH DATABASE ?1 AS t", (db.to_str().unwrap(),))
        .unwrap();
    let mut st = c
        .prepare("SELECT type || ':' || name FROM t.sqlite_master ORDER BY name")
        .unwrap();
    let objects: Vec<String> = st
        .query_map((), |r| r.get::<_, String>(0))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    drop(st);
    let version: Option<String> = c
        .query_row(
            "SELECT value FROM t.meta WHERE key = 'schema_version'",
            (),
            |r| r.get::<_, String>(0),
        )
        .ok();
    let mode: String = c
        .query_row("PRAGMA t.journal_mode", (), |r| r.get::<_, String>(0))
        .unwrap();
    c.execute_batch("DETACH DATABASE t").unwrap();
    (objects, version, mode)
}

/// Max lamport in the frozen fixture.
fn max_lamport(doc: &Value) -> u64 {
    doc["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["lamport"].as_u64().unwrap())
        .max()
        .unwrap()
}

/// Frozen-comparable summary of a projection: node JSON plus effective
/// status and incoming-edge index, `_config` bindings and resolution, readiness of
/// the issue and provenance namespaces under their shipped specs.
fn summary<J: Journal>(s: &Store<J>) -> Value {
    let p = s.projection();
    let nodes: Vec<Value> = p
        .nodes()
        .map(|n| {
            let mut v = serde_json::to_value(n).unwrap();
            v["effective_status"] = json!(AppSpec::effective_status(n));
            let mut inc: Vec<String> = p.edges_in(&n.id).map(|e| e.id.to_hex()).collect();
            inc.sort();
            v["edges_in"] = json!(inc);
            v
        })
        .collect();
    let view = pim_app::config::fold(s).expect("config fold");
    let bindings: Vec<Value> = view
        .bindings
        .iter()
        .map(|b| {
            json!({"node": b.node.to_hex(), "namespace": b.namespace,
                   "appspec": b.appspec.to_hex(), "active": b.active, "created_at": b.created_at})
        })
        .collect();
    let resolved: BTreeMap<String, Value> = ["work", "rules", "prov"]
        .iter()
        .map(|n| {
            let app = view
                .binding(n)
                .and_then(|b| view.spec_by_node(&b.appspec))
                .map(|e| json!(e.name))
                .unwrap_or(Value::Null);
            (n.to_string(), app)
        })
        .collect();
    json!({
        "nodes": nodes,
        "config": {"bindings": bindings, "resolved": resolved},
        "readiness": {
            "work": serde_json::to_value(readiness(&issue(), p, &ns("work"))).unwrap(),
            "prov": serde_json::to_value(readiness(&provenance(), p, &ns("prov"))).unwrap(),
        },
    })
}

/// Every iota of every namespace, journal order.
fn all_iotas<J: Journal>(j: &J) -> Vec<Iota> {
    let mut out = Vec::new();
    for space in j.namespaces().unwrap() {
        out.extend(j.replay(&space).unwrap());
    }
    out
}

// ====================================================== legacy generator

/// Output of one run of the legacy generator.
struct Legacy {
    /// Iotas, journal namespace order then lamport, `at` NOT yet normalised.
    iotas: Vec<Iota>,
    /// Per-namespace append batch sizes (git generation only).
    batches: BTreeMap<String, Vec<usize>>,
    /// Named ids (nodes, edges, refs, bindings).
    handles: BTreeMap<String, String>,
    /// Kind of every node, for labels.
    kinds: BTreeMap<NodeId, String>,
}

fn node_cmd(cx: &mut Context, cmd: NodeCommand) -> Value {
    pim_app::node::run_in(&cmd, cx)
        .map(|(v, _)| v)
        .unwrap_or_else(|e| panic!("node cmd {cmd:?}: {e}"))
}

fn app_cmd(cx: &mut Context, name: &str, args: &[(&str, &str)]) -> Value {
    let a: BTreeMap<String, String> = args
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    pim_app::appcmd::run_command(cx, name, &a, None)
        .map(|(v, _)| v)
        .unwrap_or_else(|e| panic!("app {name} {args:?}: {e}"))
}

fn use_ns(cx: &mut Context, space: &str) {
    cx.locator.namespace = Some(space.into());
}

fn create(cx: &mut Context, kind: &str, kv: &[&str]) -> Value {
    node_cmd(
        cx,
        NodeCommand::Create(CreateArgs {
            kind: kind.into(),
            props: vec![],
            prop_strs: kv.iter().map(|s| s.to_string()).collect(),
            labels: vec![],
            by: None,
        }),
    )
}

fn update_status(cx: &mut Context, id: &str, status: &str) {
    node_cmd(
        cx,
        NodeCommand::Update(UpdateArgs {
            id: id.into(),
            sets: vec![],
            set_strs: vec![],
            status: Some(status.into()),
            add_labels: vec![],
            rm_labels: vec![],
            by: None,
        }),
    );
}

/// Node objects (with `id` + `kind`) anywhere in `v`.
fn node_objs(v: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    fn walk(v: &Value, out: &mut Vec<Value>) {
        match v {
            Value::Object(m) => {
                if let (Some(Value::String(id)), Some(_)) = (m.get("id"), m.get("kind"))
                    && id.len() == 64
                {
                    out.push(v.clone());
                }
                m.values().for_each(|x| walk(x, out));
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    walk(v, &mut out);
    out
}

/// Id of the node in the current namespace whose `props[key] == val`.
fn find(cx: &mut Context, key: &str, val: &str) -> String {
    let v = node_cmd(cx, NodeCommand::List(ListArgs::default()));
    let hits: BTreeSet<String> = node_objs(&v)
        .into_iter()
        .filter(|n| n["props"][key] == json!(val))
        .map(|n| n["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(hits.len(), 1, "exactly one node with {key}={val}: {hits:?}");
    hits.into_iter().next().unwrap()
}

fn show(cx: &mut Context, id: &str) -> Value {
    node_cmd(cx, NodeCommand::Show(ShowArgs { id: id.into() }))["node"].clone()
}

fn edge_id_to(cx: &mut Context, from: &str, to: &str, ty: &str) -> String {
    let n = show(cx, from);
    let ids: Vec<String> = n["edges_out"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["to"] == json!(to) && e["type"] == json!(ty))
        .map(|e| e["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(ids.len(), 1, "one {ty} edge {from}->{to}");
    ids[0].clone()
}

fn dag_edge(cx: &mut Context, cmd: Value, rm: bool) {
    let c = if rm {
        EdgeCommand::Rm(serde_json::from_value(cmd).unwrap())
    } else {
        EdgeCommand::Add(serde_json::from_value(cmd).unwrap())
    };
    pim_app::dag::run_edge_in(&c, cx).unwrap_or_else(|e| panic!("edge: {e}"));
}

/// Drive the shipped verbs (pim-app, the CLI code path) on a fresh store
/// at `store_uri` (relative to `dir`) to produce the legacy op history.
fn generate_into(dir: &Path, store_uri: &str) -> BTreeMap<String, String> {
    let loc = StoreLocator {
        store: Some(store_uri.into()),
        namespace: Some("work".into()),
        actor: Some(ACTOR.into()),
        replica: Some(REPLICA.into()),
        ..StoreLocator::default()
    };
    let mut cx = pim_app::open(&loc, dir, OpenMode::Create).expect("open generator ctx");
    let mut h = BTreeMap::new();
    let init = |cx: &mut Context, space: &str, app: &str| {
        use_ns(cx, space);
        pim_app::init::run_in(cx, dir, Some(app), &Default::default()).expect("init");
    };

    // ---- work: issue app (task / epic / gate) ----
    init(&mut cx, "work", "issue");
    app_cmd(&mut cx, "create", &[("title", "T1")]);
    let t1 = find(&mut cx, "title", "T1");
    app_cmd(&mut cx, "create", &[("title", "T2"), ("needs", &t1)]);
    let t2 = find(&mut cx, "title", "T2");
    app_cmd(
        &mut cx,
        "create",
        &[("title", "E"), ("kind", "epic"), ("priority", "p1")],
    );
    let e = find(&mut cx, "title", "E");
    app_cmd(&mut cx, "create", &[("title", "T3"), ("parent", &e)]);
    let t3 = find(&mut cx, "title", "T3");
    node_cmd(
        &mut cx,
        NodeCommand::Create(CreateArgs {
            kind: "gate".into(),
            props: vec![
                r#"gate={"composition":{"mode":"all"},"conditions":[{"id":"ok","kind":"human"}]}"#
                    .into(),
            ],
            prop_strs: vec!["title=G".into()],
            labels: vec![],
            by: None,
        }),
    );
    let g = find(&mut cx, "title", "G");
    dag_edge(
        &mut cx,
        json!({"from": t3, "to": g, "type": "blocks", "prop": ["note=legacy"]}),
        false,
    );
    let e_t3g = edge_id_to(&mut cx, &t3, &g, "blocks");
    let e_t2t1 = edge_id_to(&mut cx, &t2, &t1, "blocks");
    let e_t3e = edge_id_to(&mut cx, &t3, &e, "parent-child");
    update_status(&mut cx, &t2, "in_progress"); // Set status
    app_cmd(&mut cx, "close", &[("id", &t1), ("reason", "done")]); // Close
    app_cmd(&mut cx, "reopen", &[("id", &t1)]); // Set status=open + Reopen
    app_cmd(&mut cx, "create", &[("title", "T4")]);
    let t4 = find(&mut cx, "title", "T4");
    app_cmd(&mut cx, "close", &[("id", &t4), ("reason", "shipped")]);
    dag_edge(&mut cx, json!({"from": t3, "edge": e_t3g}), true); // EdgeRemove
    pim_app::dag::run_label_in(
        &LabelCommand::Rm(
            serde_json::from_value(json!({"id": e, "label": "priority:p1"})).unwrap(),
        ),
        &mut cx,
    )
    .expect("label rm");
    app_cmd(&mut cx, "create", &[("title", "T5"), ("needs", &t1)]);
    let t5 = find(&mut cx, "title", "T5");
    let e_t5t1 = edge_id_to(&mut cx, &t5, &t1, "blocks");
    node_cmd(
        &mut cx,
        NodeCommand::Rm(RmArgs {
            id: t5.clone(),
            yes: true,
            by: None,
        }),
    ); // Tombstone
    app_cmd(&mut cx, "resolve", &[("gate", &g)]); // GateResolve
    for (kind, target, role) in [
        ("url", "https://invalid.example/pim-legacy", Some("source")),
        ("path", "/nonexistent/pim-legacy-ref.txt", None),
    ] {
        let mut a = json!({"node": t1, "kind": kind, "target": target});
        if let Some(r) = role {
            a["role"] = json!(r);
        }
        pim_app::ref_cmd::run_in(
            &RefCommand::Add(serde_json::from_value(a).unwrap()),
            &mut cx,
        )
        .expect("ref add");
    }
    let refs = show(&mut cx, &t1)["refs"].clone();
    let rid = |k: &str| {
        refs.as_array()
            .unwrap()
            .iter()
            .find(|r| r["kind"] == json!(k))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let (ref_url, ref_path) = (rid("url"), rid("path"));
    pim_app::ref_cmd::run_in(
        &RefCommand::Rm(
            serde_json::from_value(json!({"node": t1, "reference": ref_path})).unwrap(),
        ),
        &mut cx,
    )
    .expect("ref rm");

    // ---- rules: guidance app (supersede / retire) ----
    init(&mut cx, "rules", "guidance");
    app_cmd(
        &mut cx,
        "remember",
        &[("text", "old rule"), ("scope", "global")],
    );
    let r1 = find(&mut cx, "text", "old rule");
    app_cmd(
        &mut cx,
        "remember",
        &[
            ("text", "new rule"),
            ("scope", "global"),
            ("supersedes", &r1),
        ],
    );
    let r2 = find(&mut cx, "text", "new rule");
    app_cmd(
        &mut cx,
        "remember",
        &[
            ("text", "temp guidance"),
            ("scope", "repo"),
            ("kind", "guidance"),
        ],
    );
    let r3 = find(&mut cx, "text", "temp guidance");
    app_cmd(&mut cx, "retire", &[("id", &r3), ("reason", "obsolete")]);
    let e_r2r1 = edge_id_to(&mut cx, &r2, &r1, "supersedes");

    // ---- prov: provenance app (claim / source / evidence / retract) ----
    init(&mut cx, "prov", "provenance");
    create(&mut cx, "source", &["title=S"]);
    let s = find(&mut cx, "title", "S");
    app_cmd(
        &mut cx,
        "claim-fact",
        &[("statement", "claim one"), ("source", &s)],
    );
    let k1 = find(&mut cx, "statement", "claim one");
    app_cmd(
        &mut cx,
        "support",
        &[
            ("claim", &k1),
            ("summary", "ev one"),
            ("evidence", "observation"),
        ],
    );
    let ev = find(&mut cx, "summary", "ev one");
    app_cmd(&mut cx, "claim-fact", &[("statement", "claim two")]);
    let k2 = find(&mut cx, "statement", "claim two");
    update_status(&mut cx, &k2, "retracted"); // claim retract
    app_cmd(&mut cx, "claim-fact", &[("statement", "claim three")]);
    let k3 = find(&mut cx, "statement", "claim three");
    update_status(&mut cx, &k3, "accepted");
    let e_evk1 = edge_id_to(&mut cx, &ev, &k1, "supports");
    let e_k1s = edge_id_to(&mut cx, &k1, &s, "cites");

    // ---- _config: rebind work twice (ADR 0012 Close-as-inactive-binding) ----
    for app in ["provenance", "issue"] {
        pim_app::app::run_in(
            &AppCommand::Bind(
                serde_json::from_value(json!({"ns": "work", "app": app, "force": true})).unwrap(),
            ),
            &mut cx,
        )
        .expect("app bind");
    }
    // bind_work_N handles are assigned in `generate` by create-iota lamport
    // order (the wall-clock `created_at` of this run may tie within 1 ms).
    for (k, v) in [
        ("t1", t1),
        ("t2", t2),
        ("t3", t3),
        ("t4", t4),
        ("t5", t5),
        ("e", e),
        ("g", g),
        ("r1", r1),
        ("r2", r2),
        ("r3", r3),
        ("s", s),
        ("k1", k1),
        ("k2", k2),
        ("k3", k3),
        ("ev", ev),
        ("edge_t2_t1", e_t2t1),
        ("edge_t3_g_removed", e_t3g),
        ("edge_t3_e", e_t3e),
        ("edge_t5_t1", e_t5t1),
        ("edge_r2_r1", e_r2r1),
        ("edge_ev_k1", e_evk1),
        ("edge_k1_s", e_k1s),
        ("ref_url", ref_url),
        ("ref_path_removed", ref_path),
    ] {
        h.insert(k.to_string(), v);
    }
    h
}

/// Run the generator on a fresh `git` or `sqlite` store and read it back.
fn generate(label: &str, backend: &str) -> Legacy {
    let dir = scratch(label);
    let (uri, path) = match backend {
        "git" => ("git:gen.git", dir.join("gen.git")),
        _ => ("sqlite:gen.db", dir.join("gen.db")),
    };
    let mut handles = generate_into(&dir, uri);
    let mut batches = BTreeMap::new();
    let (iotas, kinds) = if backend == "git" {
        let j = GitJournal::open(&path).unwrap();
        for space in j.namespaces().unwrap() {
            let log = git_s(
                &path,
                &[
                    "log",
                    "--reverse",
                    "--format=%s",
                    &format!("refs/pim/{space}/wal"),
                ],
                None,
            );
            let counts: Vec<usize> = log
                .lines()
                .map(|l| l.rsplit("count=").next().unwrap().parse().unwrap())
                .collect();
            batches.insert(space.to_string(), counts);
        }
        let s = Store::open(j, ReplicaId::new("reader")).unwrap();
        let k = s
            .projection()
            .nodes()
            .map(|n| (n.id, n.kind.clone()))
            .collect();
        (all_iotas(s.journal()), k)
    } else {
        let s = Store::open(
            SqliteJournal::open(&path).unwrap(),
            ReplicaId::new("reader"),
        )
        .unwrap();
        let k = s
            .projection()
            .nodes()
            .map(|n| (n.id, n.kind.clone()))
            .collect();
        (all_iotas(s.journal()), k)
    };
    let binds: Vec<String> = iotas
        .iter()
        .filter(|i| match &i.op {
            Op::Create { kind, props } => {
                kind == "binding" && props.get("namespace") == Some(&json!("work"))
            }
            _ => false,
        })
        .map(|i| i.target.to_hex())
        .collect();
    assert_eq!(binds.len(), 3, "work has 3 bindings");
    for (i, b) in binds.into_iter().enumerate() {
        handles.insert(format!("bind_work_{}", i + 1), b);
    }
    Legacy {
        iotas,
        batches,
        handles,
        kinds,
    }
}

fn normalise(i: &Iota) -> Iota {
    let mut i = i.clone();
    i.at = AT_BASE + i.lamport as i64 * 1000;
    i
}

fn op_tag(op: &Op) -> String {
    serde_json::to_value(op).unwrap()["op"]
        .as_str()
        .unwrap()
        .to_string()
}

/// Human label `<ns>:<op>:<kind>[:<detail>]` for coverage assertions.
fn label(i: &Iota, kinds: &BTreeMap<NodeId, String>) -> String {
    let kind = kinds.get(&i.target).cloned().unwrap_or_default();
    let detail = match &i.op {
        Op::Set { field, value } if matches!(field.as_str(), "status" | "active") => {
            format!(
                ":{field}={}",
                value.as_str().map_or(value.to_string(), str::to_string)
            )
        }
        Op::EdgeAdd(e) => format!(":{}", e.ty),
        _ => String::new(),
    };
    format!("{}:{}:{kind}{detail}", i.ns, op_tag(&i.op))
}

/// The frozen op records (normalised `at`).
fn records(l: &Legacy) -> Vec<Value> {
    l.iotas
        .iter()
        .enumerate()
        .map(|(seq, raw)| {
            let i = normalise(raw);
            let derived = match &i.op {
                Op::Create { .. } => {
                    assert_eq!(i.derived_node_id(), i.target, "node birth id");
                    Some(i.target.to_hex())
                }
                Op::EdgeAdd(e) => {
                    assert_eq!(i.derived_edge_id(), e.id, "edge birth id");
                    Some(e.id.to_hex())
                }
                Op::RefAdd(r) => {
                    assert_eq!(i.derived_ref_id(), r.id, "ref birth id");
                    Some(r.id.to_hex())
                }
                _ => None,
            };
            let canonical = i.canonical_bytes();
            json!({
                "seq": seq,
                "ns": i.ns.as_str(),
                "lamport": i.lamport,
                "label": label(&i, &l.kinds),
                "canonical": String::from_utf8(canonical.clone()).unwrap(),
                "canonical_sha256": sha256_bytes(&canonical),
                "derived_id": derived,
                "iota_json": serde_json::to_string(&i).unwrap(),
                "sqlite_op": serde_json::to_string(&i.op).unwrap(),
            })
        })
        .collect()
}

/// Labels the fixture must contain (S-CM-001 coverage).
const REQUIRED_LABELS: &[&str] = &[
    "work:create:task",
    "work:create:epic",
    "work:create:gate",
    "rules:create:rule",
    "rules:create:guidance",
    "prov:create:claim",
    "prov:create:source",
    "prov:create:evidence",
    "_config:create:appspec",
    "_config:create:binding",
    "_config:create:namespace",
    "_config:create:settings",
    "work:close:task",
    "work:reopen:task",
    "work:set:task:status=in_progress",
    "work:set:task:status=open",
    "work:tombstone:task",
    "work:edge_add:task:blocks",
    "work:edge_add:task:parent-child",
    "work:edge_remove:task",
    "work:label_add:epic",
    "work:label_remove:epic",
    "work:ref_add:task",
    "work:ref_remove:task",
    "work:gate_resolve:gate",
    "rules:set:rule:status=superseded",
    "rules:set:guidance:status=retired",
    "rules:comment:guidance",
    "rules:edge_add:rule:supersedes",
    "prov:set:claim:status=retracted",
    "prov:set:claim:status=accepted",
    "prov:edge_add:evidence:supports",
    "prov:edge_add:claim:cites",
    "_config:set:binding:active=false",
    "_config:close:binding",
];

/// Write `iotas` in `batches` (per namespace) to a journal; for git also
/// snapshot `work` half-way and `rules` at the end.
fn write_batches<J: Journal>(
    j: &mut J,
    iotas: &[Iota],
    batches: &BTreeMap<String, Vec<usize>>,
    mut after_batch: impl FnMut(&mut J, &str, usize, usize),
) {
    for space in NSS {
        let mine: Vec<Iota> = iotas
            .iter()
            .filter(|i| i.ns.as_str() == space)
            .cloned()
            .collect();
        let counts = &batches[space];
        assert_eq!(counts.iter().sum::<usize>(), mine.len(), "{space} batches");
        let mut at = 0;
        for (bi, n) in counts.iter().enumerate() {
            j.append(&ns(space), &mine[at..at + n]).unwrap();
            at += n;
            after_batch(j, space, bi, counts.len());
        }
    }
}

fn git_snapshot_policy(j: &mut GitJournal, space: &str, bi: usize, nb: usize) {
    let snap = (space == "work" && bi + 1 == nb / 2) || (space == "rules" && bi + 1 == nb);
    if snap {
        j.snapshot(&ns(space)).unwrap().expect("snapshot");
    }
}

// ================================================================= freeze

/// FREEZE (PIM_PROBE_FREEZE=1 only): write every fixture file + manifest.
fn freeze() -> String {
    let l = generate("freeze-gen-git", "git");
    let recs = records(&l);
    let iotas: Vec<Iota> = l.iotas.iter().map(normalise).collect();
    let dir = legacy_dir();
    std::fs::create_dir_all(&dir).unwrap();

    // SQLite fixture.
    let db = dir.join("legacy.db");
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", db.display()));
    }
    {
        let mut j = SqliteJournal::open(&db).unwrap();
        write_batches(&mut j, &iotas, &l.batches, |_, _, _, _| {});
    }
    assert!(!Path::new(&format!("{}-wal", db.display())).exists());

    // Git fixture (bare repo, chunks + WAL + snapshots), stored as a tarball.
    let gdir = scratch("freeze-git");
    let gpath = gdir.join("legacy.git");
    let mut gj = GitJournal::init_bare(&gpath).unwrap();
    write_batches(&mut gj, &iotas, &l.batches, git_snapshot_policy);
    let event_ids: BTreeMap<String, Vec<String>> = NSS
        .iter()
        .map(|s| (s.to_string(), gj.event_ids(&ns(s)).unwrap()))
        .collect();
    drop(gj);
    let _ = std::fs::remove_file(dir.join("legacy-git.tar"));
    let tar = dir.join("legacy-git.tar.gz");
    let st = Command::new("tar")
        .env("COPYFILE_DISABLE", "1")
        .arg("-czf")
        .arg(&tar)
        .arg("-C")
        .arg(&gdir)
        .arg("legacy.git")
        .status()
        .unwrap();
    assert!(st.success());

    let doc = json!({
        "description": "plan-006 Issue 4.1 legacy fixture: op history produced by the shipped \
                        verbs (pim-app, CLI code path) at pim e0d3abc; canonical hash-input \
                        bytes (at excluded), sha256, birth ids and journal JSON; at normalised \
                        to AT_BASE + lamport*1000",
        "params": {"replica": REPLICA, "actor": ACTOR, "at_base": AT_BASE,
                    "namespaces": NSS, "pim_commit": "e0d3abc"},
        "handles": l.handles,
        "batches": l.batches,
        "git_event_ids": event_ids,
        "records": recs,
    });
    std::fs::write(
        dir.join("ops.json"),
        serde_json::to_string_pretty(&doc).unwrap() + "\n",
    )
    .unwrap();

    let s = Store::open(
        SqliteJournal::open(fixture_db("freeze-proj")).unwrap(),
        ReplicaId::new("reader"),
    )
    .unwrap();
    std::fs::write(
        dir.join("projection.json"),
        serde_json::to_string_pretty(&summary(&s)).unwrap() + "\n",
    )
    .unwrap();

    let mut files = BTreeMap::new();
    for f in [
        "ops.json",
        "projection.json",
        "legacy.db",
        "legacy-git.tar.gz",
    ] {
        let p = dir.join(f);
        files.insert(
            f.to_string(),
            json!({"sha256": sha256_file(&p), "bytes": std::fs::metadata(&p).unwrap().len()}),
        );
    }
    let manifest = json!({
        "description": "plan-006 Issue 4.1 legacy fixtures. Never open these files in place: \
                        tests copy them to a per-run temp dir first. legacy-git.tar.gz holds the \
                        bare repo legacy.git (refs/pim/<ns>/wal + snapshots).",
        "freeze_command": "PIM_PROBE_FREEZE=1 cargo test --locked --offline --manifest-path \
                           <probes>/Cargo.toml --test compatibility -- --nocapture",
        "pim_commit": "e0d3abc",
        "files": files,
    });
    std::fs::write(
        dir.join("manifest.json"),
        serde_json::to_string_pretty(&manifest).unwrap() + "\n",
    )
    .unwrap();
    format!(
        "FROZE {} ({} iotas, {} files)",
        dir.display(),
        recs.len(),
        files.len()
    )
}

// ===================================================== BASELINE-REAL CASES
// Everything in this section measures the UNCHANGED code (layer: real).

/// FIX-000 / FIX-999: committed fixtures match the manifest sha256.
fn fix_manifest() -> String {
    let m = read_json(&legacy_dir().join("manifest.json"));
    let files = m["files"].as_object().unwrap();
    assert_eq!(files.len(), 4);
    for (f, meta) in files {
        let p = legacy_dir().join(f);
        assert_eq!(
            json!(sha256_file(&p)),
            meta["sha256"],
            "{f} sha256 differs from manifest"
        );
    }
    let names: Vec<&String> = files.keys().collect();
    format!(
        "{} fixture files match manifest sha256: {names:?}",
        files.len()
    )
}

/// HARNESS-001: the probe's CBOR encoder and raw WAL commit writer reproduce
/// pim-git byte-for-byte (so injected chunks differ ONLY where tampered).
fn harness_raw_git() -> String {
    let doc = ops_doc();
    let iotas = frozen_iotas(&doc);
    let mut checked = 0;
    for i in &iotas {
        let v = serde_json::to_value(i).unwrap();
        if has_float(&v) {
            continue;
        }
        let ours = cbor_of(&Value::Array(vec![v]));
        let theirs = pim_git::canonical_cbor(std::slice::from_ref(i)).unwrap();
        assert_eq!(ours, theirs, "cbor mismatch at lamport {}", i.lamport);
        checked += 1;
    }
    assert!(checked > 0);
    // Raw commit of a VALID chunk is read back by GitJournal like its own.
    let gd = scratch("harness-git").join("h.git");
    GitJournal::init_bare(&gd).unwrap();
    let t1 = handle(&doc, "t1");
    let v = raw_iota(1, "work", &t1, json!({"op": "comment", "body": "raw"}));
    raw_append_json(&gd, "work", std::slice::from_ref(&v));
    let j = GitJournal::open(&gd).unwrap();
    let back = j.replay(&ns("work")).unwrap();
    assert_eq!(back.len(), 1);
    assert_eq!(serde_json::to_value(&back[0]).unwrap(), v);
    let (_, eid) = pim_git::encode_chunk(&back).unwrap();
    assert_eq!(j.event_ids(&ns("work")).unwrap(), vec![eid]);
    format!(
        "probe CBOR == pim_git::canonical_cbor for {checked}/{} fixture iotas (float-free); raw \
         WAL commit replayed by GitJournal with identical iota and event id",
        iotas.len()
    )
}

/// S-CM-001 (regen): current code regenerates the frozen op bytes and birth
/// ids from the same inputs; fixture covers every required op/app kind.
fn cm001_regen(backend: &'static str) -> impl FnOnce() -> String {
    move || {
        let doc = ops_doc();
        let l = generate(&format!("regen-{backend}"), backend);
        let recs = records(&l);
        assert_eq!(
            json!(recs),
            doc["records"],
            "op bytes/ids differ from fixture"
        );
        assert_eq!(json!(l.handles), doc["handles"], "handles differ");
        if backend == "git" {
            assert_eq!(json!(l.batches), doc["batches"], "batches differ");
        }
        let labels: BTreeSet<String> = recs
            .iter()
            .map(|r| r["label"].as_str().unwrap().to_string())
            .collect();
        let missing: Vec<&&str> = REQUIRED_LABELS
            .iter()
            .filter(|x| !labels.contains(**x))
            .collect();
        assert!(missing.is_empty(), "fixture lacks {missing:?}");
        let tags: BTreeSet<String> = l.iotas.iter().map(|i| op_tag(&i.op)).collect();
        assert_eq!(tags.len(), 13, "all 13 Op variants present: {tags:?}");
        // Birth ids recomputed from the FROZEN records too.
        let births = frozen_iotas(&doc)
            .iter()
            .filter(|i| {
                let d = match &i.op {
                    Op::Create { .. } => Some(i.derived_node_id() == i.target),
                    Op::EdgeAdd(e) => Some(i.derived_edge_id() == e.id),
                    Op::RefAdd(r) => Some(i.derived_ref_id() == r.id),
                    _ => None,
                };
                assert_ne!(d, Some(false), "frozen birth id mismatch");
                d.is_some()
            })
            .count();
        format!(
            "{backend}: {} iotas regenerated byte-identical (canonical, sha256, journal JSON, \
             SQLite op text, {births} birth ids) incl. all 13 Op variants and {} required \
             labels; handles equal",
            recs.len(),
            REQUIRED_LABELS.len()
        )
    }
}

/// S-CM-001 / CM-07 (legacy reader, SQLite): a copy of the frozen DB opened
/// by current code yields the frozen iotas, op text and projection.
fn cm001_read_sqlite() -> String {
    let doc = ops_doc();
    let db = fixture_db("read-sqlite");
    let before = sha256_file(&db);
    let j = SqliteJournal::open(&db).unwrap();
    assert_eq!(j.schema_version().unwrap(), 1);
    let got = all_iotas(&j);
    assert_eq!(got, frozen_iotas(&doc), "replayed iotas differ");
    let mut st = j
        .connection()
        .prepare("SELECT op FROM iota ORDER BY ns, lamport, replica")
        .unwrap();
    let ops: Vec<String> = st
        .query_map((), |r| r.get::<_, String>(0))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    drop(st);
    let want: Vec<String> = doc["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["sqlite_op"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(ops, want, "stored op column text");
    let s = Store::open(j, ReplicaId::new("reader")).unwrap();
    assert_eq!(
        summary(&s),
        read_json(&legacy_dir().join("projection.json")),
        "projection differs from frozen"
    );
    drop(s);
    let after = sha256_file(&db);
    format!(
        "{} iotas and op column text equal frozen; projection (nodes, effective status, \
         incoming index, bindings, readiness) equals projection.json; db bytes after \
         open+replay unchanged={}",
        got.len(),
        before == after
    )
}

/// S-CM-001 / CM-07 (legacy reader, Git): same over the frozen bare repo
/// (snapshot + WAL tail), plus chunk event ids.
fn cm001_read_git() -> String {
    let doc = ops_doc();
    let gd = fixture_git("read-git");
    let refs_before = git_refs(&gd);
    let j = GitJournal::open(&gd).unwrap();
    let snaps: Vec<usize> = NSS
        .iter()
        .map(|s| j.snapshots(&ns(s)).unwrap().len())
        .collect();
    assert_eq!(snaps, vec![0, 0, 1, 1], "snapshots in rules and work");
    for s in NSS {
        assert_eq!(
            json!(j.event_ids(&ns(s)).unwrap()),
            doc["git_event_ids"][s],
            "{s} event ids"
        );
    }
    let got = all_iotas(&j);
    assert_eq!(got, frozen_iotas(&doc));
    let s = Store::open(j, ReplicaId::new("reader")).unwrap();
    assert_eq!(
        summary(&s),
        read_json(&legacy_dir().join("projection.json"))
    );
    assert_eq!(git_refs(&gd), refs_before, "reading wrote no ref");
    let chunks: usize = NSS
        .iter()
        .map(|s| doc["git_event_ids"][s].as_array().unwrap().len())
        .sum();
    format!(
        "{} iotas from {chunks} chunks (work: snapshot + WAL tail, rules: snapshot at head) equal \
         frozen; event ids equal; projection equals projection.json; no ref written",
        got.len()
    )
}

/// S-CM-006 + S-CM-010: SQLite replay == Git replay (snapshot+WAL) == Git
/// full WAL == cold rebuild == after git sync == re-append on fresh stores
/// == cross-backend ship; same ids/bytes; no triggers fired.
fn cm006_equivalence() -> String {
    let doc = ops_doc();
    let frozen = read_json(&legacy_dir().join("projection.json"));
    let iotas = frozen_iotas(&doc);
    let batches: BTreeMap<String, Vec<usize>> =
        serde_json::from_value(doc["batches"].clone()).unwrap();
    let fired = Arc::new(AtomicUsize::new(0));

    // 1. SQLite fixture, cold (Store::new + trigger + rebuild).
    let db = fixture_db("eq-sqlite");
    let mut sq = Store::new(SqliteJournal::open(&db).unwrap(), ReplicaId::new("eq"));
    let f1 = fired.clone();
    sq.on_close(move |_, _| {
        f1.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    sq.rebuild().unwrap();
    // 2. Git fixture (snapshot + WAL), cold.
    let gd = fixture_git("eq-git");
    let mut gi = Store::new(GitJournal::open(&gd).unwrap(), ReplicaId::new("eq"));
    let f2 = fired.clone();
    gi.on_close(move |_, _| {
        f2.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    gi.rebuild().unwrap();
    assert_eq!(sq.projection(), gi.projection(), "sqlite vs git");
    // 3. Git full WAL (snapshot refs deleted on a second copy).
    let gd2 = fixture_git("eq-git-nosnap");
    for line in git_refs(&gd2) {
        let name = line.split(' ').next().unwrap();
        if name.contains("/snapshots/") {
            git(&gd2, &["update-ref", "-d", name], None);
        }
    }
    let gfull = Store::open(GitJournal::open(&gd2).unwrap(), ReplicaId::new("eq")).unwrap();
    assert_eq!(
        gfull.projection(),
        gi.projection(),
        "full WAL vs snapshot+WAL"
    );
    // 4. Sync between two Git stores through a bare remote.
    let sd = scratch("eq-sync");
    let remote = sd.join("remote.git");
    GitJournal::init_bare(&remote).unwrap();
    let remote = remote.to_str().unwrap().to_string();
    GitJournal::open(&gd).unwrap().sync(&remote).unwrap();
    let mut b = Store::new(
        GitJournal::init_bare(sd.join("b.git")).unwrap(),
        ReplicaId::new("b"),
    );
    let f3 = fired.clone();
    b.on_close(move |_, _| {
        f3.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    let mut bj = GitJournal::open(sd.join("b.git")).unwrap();
    let rep = bj.sync(&remote).unwrap();
    let pulls: Vec<String> = rep
        .namespaces
        .iter()
        .map(|n| format!("{}={:?}", n.ns, n.pull))
        .collect();
    b.rebuild().unwrap();
    assert_eq!(b.projection(), sq.projection(), "after sync");
    for s in NSS {
        assert_eq!(
            json!(b.journal().event_ids(&ns(s)).unwrap()),
            doc["git_event_ids"][s],
            "sync preserved chunk bytes ({s})"
        );
        assert!(
            b.journal().snapshots(&ns(s)).unwrap().is_empty(),
            "snapshot refs are not transported by sync"
        );
    }
    // 5. Re-append the frozen iotas in the frozen batches to fresh stores.
    let mut fsq = SqliteJournal::open(scratch("eq-fresh-sqlite").join("f.db")).unwrap();
    write_batches(&mut fsq, &iotas, &batches, |_, _, _, _| {});
    let mut fgi = GitJournal::init_bare(scratch("eq-fresh-git").join("f.git")).unwrap();
    write_batches(&mut fgi, &iotas, &batches, |_, _, _, _| {});
    for s in NSS {
        assert_eq!(
            json!(fgi.event_ids(&ns(s)).unwrap()),
            doc["git_event_ids"][s],
            "fresh git append reproduces chunk event ids ({s})"
        );
    }
    let fsq = Store::open(fsq, ReplicaId::new("eq")).unwrap();
    let fgi = Store::open(fgi, ReplicaId::new("eq")).unwrap();
    assert_eq!(fsq.projection(), sq.projection());
    assert_eq!(fgi.projection(), sq.projection());
    // 6. Cross-backend ship (decode + re-encode): SQLite -> fresh Git.
    let mut xg = GitJournal::init_bare(scratch("eq-ship").join("x.git")).unwrap();
    for s in sq.journal().namespaces().unwrap() {
        let it = sq.journal().replay(&s).unwrap();
        xg.append(&s, &it).unwrap();
    }
    let xg = Store::open(xg, ReplicaId::new("eq")).unwrap();
    assert_eq!(xg.projection(), sq.projection());
    // 7. Warm handles: rebuild again equals; frozen summary equal.
    sq.rebuild().unwrap();
    assert_eq!(summary(&sq), frozen);
    assert_eq!(summary(&b), frozen);
    let total = fired.load(Ordering::SeqCst);
    assert_eq!(total, 0, "rebuild/sync dispatched triggers");
    assert_eq!(
        sq.triggers_dispatched() + gi.triggers_dispatched() + b.triggers_dispatched(),
        0
    );
    format!(
        "7 projections equal (sqlite cold, git snapshot+WAL cold, git full-WAL, git after sync \
         [{}], fresh sqlite/git re-append, sqlite->git ship) and == projection.json; fresh git \
         append and sync reproduce all chunk event ids (sync transports no snapshot ref, B \
         replays full WAL); on_close dispatched 0 across rebuild/sync",
        pulls.join(",")
    )
}

/// S-CM-001 / CM-11 input: Close/Reopen vs tombstone vs edge-removed vs
/// retired/superseded/retracted vs inactive binding survive replay with
/// their current (distinct) semantics. No mapping is applied.
fn cm001_semantics<J: Journal>(s: Store<J>, label: &str) -> String {
    let doc = ops_doc();
    let h = |n: &str| nid(&handle(&doc, n));
    let node = |n: &str| s.get(&h(n)).unwrap().clone();
    let eff = |n: &str| AppSpec::effective_status(&node(n)).to_string();
    // Close then Reopen: core open, props.status open, no close fields.
    let t1 = node("t1");
    assert!(t1.is_open() && t1.closed_at.is_none() && t1.close_reason.is_none());
    assert_eq!(eff("t1"), "open");
    // Closed: core closed, reason kept, effective closed.
    let t4 = node("t4");
    assert_eq!(t4.status, "closed");
    assert_eq!(t4.close_reason.as_deref(), Some("shipped"));
    assert_eq!(t4.closed_at, Some(t4.created_at + 1000));
    // Set status only: core open, effective in_progress.
    assert!(node("t2").is_open());
    assert_eq!(eff("t2"), "in_progress");
    // Tombstone: monotone flag, core status untouched, edges retained.
    let t5 = node("t5");
    assert!(t5.tombstoned && t5.is_open());
    assert_eq!(t5.edges_out.len(), 1);
    assert_eq!(t5.edges_out[0].id.to_hex(), handle(&doc, "edge_t5_t1"));
    // Removed edge: absent from both indexes; journal keeps add + remove.
    let rm = handle(&doc, "edge_t3_g_removed");
    assert!(node("t3").edges_out.iter().all(|e| e.id.to_hex() != rm));
    assert!(
        s.projection()
            .edges_in(&h("g"))
            .all(|e| e.id.to_hex() != rm)
    );
    let journal_mentions = s
        .journal()
        .replay(&ns("work"))
        .unwrap()
        .iter()
        .filter(|i| match &i.op {
            Op::EdgeAdd(e) => e.id.to_hex() == rm,
            Op::EdgeRemove { id } => id.to_hex() == rm,
            _ => false,
        })
        .count();
    assert_eq!(journal_mentions, 2);
    // Gate: GateResolve recorded; core status per current code.
    let g = node("g");
    assert_eq!(g.gate_resolved_by.len(), 1);
    // Guidance: superseded / retired are props only; core open.
    for (n, st) in [("r1", "superseded"), ("r2", "active"), ("r3", "retired")] {
        assert!(node(n).is_open(), "{n} core open");
        assert_eq!(eff(n), st);
    }
    assert_eq!(node("r3").comments.len(), 1);
    // Claims: retracted / accepted are props only; core open.
    for (n, st) in [("k1", "proposed"), ("k2", "retracted"), ("k3", "accepted")] {
        assert!(node(n).is_open());
        assert_eq!(eff(n), st);
    }
    // Refs: removed path ref gone, url ref kept; nothing resolved.
    let t1r: Vec<String> = t1.refs.iter().map(|r| r.id.to_hex()).collect();
    assert_eq!(t1r, vec![handle(&doc, "ref_url")]);
    // Readiness under the shipped specs.
    let rw = readiness(&issue(), s.projection(), &ns("work"));
    let rp = readiness(&provenance(), s.projection(), &ns("prov"));
    assert!(
        !rw.nodes.contains_key(&h("t5")),
        "tombstoned not a candidate"
    );
    assert!(rw.nodes[&h("t2")].blocked, "t2 blocked by reopened t1");
    assert!(
        rp.nodes[&h("k1")].blocked,
        "k1 held by open supporting evidence"
    );
    assert!(!rp.nodes[&h("k2")].blocked && !rp.nodes[&h("k2")].ready);
    // _config: rebinding Closed the earlier bindings (active=false + Close).
    let view = pim_app::config::fold(&s).unwrap();
    let mut bstate = Vec::new();
    for i in 1..=3 {
        let b = node(&format!("bind_work_{i}"));
        bstate.push(format!("{}:{}:active={}", i, b.status, b.props["active"]));
    }
    assert_eq!(
        bstate,
        vec![
            "1:closed:active=false",
            "2:closed:active=false",
            "3:open:active=true"
        ]
    );
    assert_eq!(node("bind_work_1").close_reason.as_deref(), Some("rebound"));
    assert_eq!(
        view.binding("work").unwrap().node.to_hex(),
        handle(&doc, "bind_work_3")
    );
    assert!(!view.is_ambiguous("work"));
    format!(
        "{label}: t1 Close+Reopen -> core open/eff open; t4 closed (reason kept); t2 Set \
         status -> core open/eff in_progress; t5 tombstoned core-open with edge kept; removed \
         edge absent from both indexes, 2 journal iotas; r1 superseded/r3 retired/k2 retracted/k3 \
         accepted all core-open (props only); bindings {bstate:?} (Close = inactive binding), \
         work resolves to bind_work_3"
    )
}

/// S-CM-011: pim-app opens a copy of the legacy store; node JSON carries
/// `status` + `effective_status`; envelope shape; read-only verbs leave the
/// db bytes unchanged.
fn cm011_app_reader() -> String {
    let doc = ops_doc();
    let db = fixture_db("app-reader");
    let before = sha256_file(&db);
    let dir = db.parent().unwrap().to_path_buf();
    let loc = StoreLocator {
        store: Some(format!("sqlite:{}", db.display())),
        namespace: Some("work".into()),
        actor: Some("reader".into()),
        replica: Some("reader".into()),
        ..StoreLocator::default()
    };
    let mut cx = pim_app::open(&loc, &dir, OpenMode::Existing).expect("open legacy store");
    let t2 = show(&mut cx, &handle(&doc, "t2"));
    let keys: BTreeSet<&str> = t2.as_object().unwrap().keys().map(String::as_str).collect();
    assert!(keys.contains("status") && keys.contains("effective_status"));
    assert_eq!(t2["status"], json!("open"));
    assert_eq!(t2["effective_status"], json!("in_progress"));
    let t5 = show(&mut cx, &handle(&doc, "t5"));
    assert_eq!(t5["tombstoned"], json!(true));
    let ready = app_cmd(&mut cx, "ready", &[]);
    let env = serde_json::to_value(Envelope::success(&ready)).unwrap();
    let ekeys: Vec<&str> = env
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(ekeys, vec!["data", "ok", "schema_version"]);
    assert_eq!(env["schema_version"], json!(1));
    drop(cx);
    let after = sha256_file(&db);
    let wal_left = Path::new(&format!("{}-wal", db.display())).exists();
    format!(
        "pim-app open(Existing) of legacy copy ok; node JSON keys {:?}; t2 status=open \
         effective_status=in_progress; tombstoned t5 shown by full id; envelope keys {ekeys:?} \
         schema_version=1; db bytes unchanged after open+show+ready={} (-wal left={wal_left})",
        keys,
        before == after
    )
}

/// S-CM-002: SQLite schema/version refusal timing and partial writes.
fn cm002_sqlite_version() -> String {
    let mut rows = Vec::new();
    let tamper = |label: &str, sql: &str| -> PathBuf {
        let db = fixture_db(label);
        let j = SqliteJournal::open(&db).unwrap();
        j.connection().execute_batch(sql).unwrap();
        drop(j);
        db
    };
    // (a) newer version: refused at open; bytes?
    for v in ["2", "0"] {
        let db = tamper(
            &format!("v{v}"),
            &format!("UPDATE meta SET value = '{v}' WHERE key = 'schema_version'"),
        );
        let before = sha256_file(&db);
        let e = SqliteJournal::open(&db).unwrap_err();
        assert!(matches!(e, Error::Internal(_)), "{e:?}");
        assert!(
            e.to_string()
                .contains(&format!("unsupported schema_version {v}"))
        );
        let after = sha256_file(&db);
        let (objs, ver, _) = sqlite_inspect(&db);
        assert_eq!(ver.as_deref(), Some(v));
        rows.push(format!(
            "schema_version={v}: refused at SqliteJournal::open {}; file bytes unchanged={}; \
             objects={}",
            err_desc(&e),
            before == after,
            objs.len()
        ));
    }
    // (b) future schema: version 2 AND the iota table renamed.
    let db = tamper(
        "v2-renamed",
        "UPDATE meta SET value = '2' WHERE key = 'schema_version'; \
         DROP INDEX iota_ns_target; ALTER TABLE iota RENAME TO iota_v2;",
    );
    let (objs_before, _, _) = sqlite_inspect(&db);
    assert!(!objs_before.contains(&"table:iota".to_string()));
    let e = SqliteJournal::open(&db).unwrap_err();
    let (objs_after, _, _) = sqlite_inspect(&db);
    let created: Vec<&String> = objs_after
        .iter()
        .filter(|o| !objs_before.contains(o))
        .collect();
    assert!(
        created.contains(&&"table:iota".to_string()),
        "CREATE TABLE ran before the version check: {created:?}"
    );
    rows.push(format!(
        "schema_version=2 + renamed table: refused {} AFTER creating {created:?} (PARTIAL WRITE)",
        err_desc(&e)
    ));
    // (c) version 2 on a rollback-journal (DELETE mode) db.
    let db = tamper(
        "v2-delete-mode",
        "UPDATE meta SET value = '2' WHERE key = 'schema_version'; PRAGMA journal_mode = DELETE;",
    );
    let (_, _, mode_before) = sqlite_inspect(&db);
    let _ = SqliteJournal::open(&db).unwrap_err();
    let (_, _, mode_after) = sqlite_inspect(&db);
    rows.push(format!(
        "schema_version=2 in journal_mode={mode_before}: refused; journal_mode after = \
         {mode_after} (PRAGMA journal_mode=WAL runs before the check{})",
        if mode_before != mode_after {
            "; PARTIAL WRITE: header converted"
        } else {
            ""
        }
    ));
    assert_eq!(mode_before, "delete");
    assert_eq!(mode_after, "wal");
    // (d) no schema_version row: silently adopted as version 1.
    let db = tamper(
        "no-version",
        "DELETE FROM meta WHERE key = 'schema_version'",
    );
    let j = SqliteJournal::open(&db).unwrap();
    assert_eq!(j.schema_version().unwrap(), 1);
    drop(j);
    let (_, ver, _) = sqlite_inspect(&db);
    assert_eq!(ver.as_deref(), Some("1"));
    rows.push(
        "missing schema_version row: open succeeds and WRITES schema_version=1 \
               (silent adoption)"
            .into(),
    );
    // (e) extra column (additive schema change): accepted, ignored.
    let db = tamper(
        "extra-col",
        "ALTER TABLE iota ADD COLUMN participation TEXT DEFAULT 'excluded'",
    );
    let s = Store::open(SqliteJournal::open(&db).unwrap(), ReplicaId::new("r")).unwrap();
    assert_eq!(
        summary(&s),
        read_json(&legacy_dir().join("projection.json"))
    );
    rows.push("extra iota column: open+rebuild ok, column ignored, projection == frozen".into());
    rows.join(" || ")
}

/// S-CM-003 (SQLite, unknown op variant): refusal timing, namespace scope,
/// partial writes, pim-app.
fn cm003_sqlite_unknown_op() -> String {
    let doc = ops_doc();
    let t1 = handle(&doc, "t1");
    let lam = max_lamport(&doc) + 1;
    let op = r#"{"op":"exclude","reason":"hidden"}"#;
    let db = fixture_db("unk-op");
    // A live writer opened BEFORE the poison arrives.
    let mut live = Store::open(SqliteJournal::open(&db).unwrap(), ReplicaId::new("live")).unwrap();
    sqlite_insert_raw(&db, "work", lam, &t1, op);
    let j = SqliteJournal::open(&db).expect("open is NOT a refusal point");
    let n = j.len().unwrap();
    let spaces = j.namespaces().unwrap().len();
    let e_replay = j.replay(&ns("work")).unwrap_err();
    assert!(
        e_replay.to_string().contains("unknown variant `exclude`"),
        "{e_replay}"
    );
    let other_ok = j.replay(&ns("rules")).unwrap().len();
    let e_open = Store::open(j, ReplicaId::new("r")).map(|_| ()).unwrap_err();
    // rebuild on a warm handle: Err, previous projection retained.
    let before = live.projection().clone();
    let e_rb = live.rebuild().unwrap_err();
    assert_eq!(
        live.projection(),
        &before,
        "failed rebuild keeps old projection"
    );
    // Partial-write risk: the live writer still appends after the poison.
    let t = live
        .apply(
            &ns("work"),
            vec![Mutation::create(
                "task",
                serde_json::from_value(json!({"title": "late"})).unwrap(),
            )],
        )
        .expect("append after poison accepted");
    assert_eq!(t.iotas, 1);
    let n2 = SqliteJournal::open(&db).unwrap().len().unwrap();
    assert_eq!(n2, n + 1);
    // pim-app: poison in ONE namespace refuses the WHOLE store at open.
    let db2 = fixture_db("unk-op-prov");
    sqlite_insert_raw(&db2, "prov", lam, &handle(&doc, "k1"), op);
    let loc = StoreLocator {
        store: Some(format!("sqlite:{}", db2.display())),
        namespace: Some("work".into()),
        ..StoreLocator::default()
    };
    let e_app = pim_app::open(&loc, db2.parent().unwrap(), OpenMode::Existing)
        .map(|_| ())
        .unwrap_err();
    format!(
        "row with op `exclude` in work: SqliteJournal::open ok, len={n}, namespaces={spaces} ok; \
         replay(work) {}; replay(rules) ok ({other_ok}); Store::open {}; warm rebuild {} with \
         previous projection retained; live writer append AFTER poison accepted (len {n}->{n2}: \
         PARTIAL-WRITE RISK); pim-app open with poison only in prov refused {}",
        err_desc(&e_replay),
        err_desc(&e_open),
        err_desc(&e_rb),
        err_desc(&e_app)
    )
}

/// S-CM-003 (SQLite, unknown fields): silently dropped; lossy re-encode;
/// birth id of a future-writer create not recomputable.
fn cm003_sqlite_unknown_field() -> String {
    let doc = ops_doc();
    let t1 = handle(&doc, "t1");
    let lam = max_lamport(&doc) + 1;
    let db = fixture_db("unk-field");
    sqlite_insert_raw(
        &db,
        "work",
        lam,
        &t1,
        r#"{"op":"comment","body":"x","visibility":"hidden"}"#,
    );
    // A "future writer" create whose id hashes an extra op field.
    let mut fut = raw_iota(
        lam + 1,
        "work",
        &"0".repeat(64),
        json!({"op": "create", "kind": "task", "props": {"title": "future"}, "participation": "excluded"}),
    );
    fut.as_object_mut().unwrap().remove("at");
    let mut canon = String::new();
    pim_core::model::canonical_json(&fut, &mut canon);
    let fut_id = sha256_bytes(canon.as_bytes());
    sqlite_insert_raw(
        &db,
        "work",
        lam + 1,
        &fut_id,
        &serde_json::to_string(&fut["op"]).unwrap(),
    );
    let s = Store::open(SqliteJournal::open(&db).unwrap(), ReplicaId::new("r")).unwrap();
    let it = s.journal().replay(&ns("work")).unwrap();
    let c = it.iter().find(|i| i.lamport == lam).unwrap();
    assert_eq!(c.op, Op::Comment { body: "x".into() });
    assert_eq!(s.get(&nid(&t1)).unwrap().comments.len(), 1);
    let f = it.iter().find(|i| i.lamport == lam + 1).unwrap();
    let node = s
        .get(&nid(&fut_id))
        .expect("future node folded under its stored id");
    assert_eq!(node.kind, "task");
    let recomputed = f.derived_node_id().to_hex();
    assert_ne!(
        recomputed, fut_id,
        "decoded create no longer hashes to its id"
    );
    // Re-encode through the current writer (ship to fresh SQLite and Git).
    let mut x = SqliteJournal::open(scratch("unk-field-x").join("x.db")).unwrap();
    x.append(&ns("work"), &it).unwrap();
    let txt: String = x
        .connection()
        .query_row(
            "SELECT op FROM iota WHERE lamport = ?1",
            (lam as i64,),
            |r| r.get::<_, String>(0),
        )
        .unwrap();
    assert!(!txt.contains("visibility"));
    let (chunk, _) = pim_git::encode_chunk(&it[it.len() - 2..]).unwrap();
    assert!(!chunk.windows(10).any(|w| w == b"visibility"));
    format!(
        "op with unknown field `visibility`: replay ok, decoded as Comment{{body}} (field \
         silently DROPPED); re-append to SQLite/Git loses it (lossy); future-writer create with \
         unknown op field folds under stored id {} but recomputed birth id is {} (MISMATCH: \
         ids not verifiable by an old reader)",
        &fut_id[..12],
        &recomputed[..12]
    )
}

/// S-CM-004: Git chunk / WAL meta / snapshot version handling.
fn cm004_git_versions() -> String {
    let doc = ops_doc();
    let t1 = handle(&doc, "t1");
    let lam = max_lamport(&doc) + 1;
    let frozen = read_json(&legacy_dir().join("projection.json"));
    let ok_iota = raw_iota(lam, "work", &t1, json!({"op": "comment", "body": "v"}));
    let payload = cbor_of(&Value::Array(vec![ok_iota.clone()]));
    let eid = pim_git::event_id_hex(&payload);
    let mut rows = Vec::new();

    // (a) chunk header version 2.
    let gd = fixture_git("gv-chunk");
    let mut chunk = pim_git::encode_chunk_payload(&payload);
    chunk[8..10].copy_from_slice(&2u16.to_le_bytes());
    raw_wal_commit(&gd, "work", &chunk, &eid, 1, 1);
    let j = GitJournal::open(&gd).expect("open ok");
    let ids = j
        .event_ids(&ns("work"))
        .expect("event_ids reads meta only")
        .len();
    let e = j.replay(&ns("work")).unwrap_err();
    assert!(
        e.to_string().contains("chunk: unsupported version 2"),
        "{e}"
    );
    let rules_ok = j.replay(&ns("rules")).is_ok();
    let e_snap = j.snapshot(&ns("work")).unwrap_err();
    let e_open = Store::open(j, ReplicaId::new("r")).map(|_| ()).unwrap_err();
    rows.push(format!(
        "chunk v2: GitJournal::open ok, event_ids ok ({ids}), replay(work) {}, replay(rules) \
         ok={rules_ok}, snapshot(work) {}, Store::open {}",
        err_desc(&e),
        err_desc(&e_snap),
        err_desc(&e_open)
    ));

    // (b) WAL meta.json version 2.
    let gd = fixture_git("gv-meta");
    raw_wal_commit(
        &gd,
        "work",
        &pim_git::encode_chunk_payload(&payload),
        &eid,
        1,
        2,
    );
    let j = GitJournal::open(&gd).unwrap();
    let e_ids = j.event_ids(&ns("work")).unwrap_err();
    let e = j.replay(&ns("work")).unwrap_err();
    assert!(
        e.to_string()
            .contains("unsupported wal commit format pim-wal/2"),
        "{e}"
    );
    rows.push(format!(
        "WAL meta v2: open ok, event_ids {}, replay(work) {} (even with an older snapshot \
         present: the tail walk reads every meta)",
        err_desc(&e_ids),
        err_desc(&e)
    ));

    // (c) newer snapshot with meta version 2: skipped, fallback works.
    let gd = fixture_git("gv-snap");
    let all_work: Vec<Value> = GitJournal::open(&gd)
        .unwrap()
        .replay(&ns("work"))
        .unwrap()
        .iter()
        .map(|i| serde_json::to_value(i).unwrap())
        .collect();
    raw_snapshot(
        &gd,
        "work",
        b"\xff not cbor",
        all_work.len(),
        2,
        u64::MAX / 2,
    );
    let s = Store::open(GitJournal::open(&gd).unwrap(), ReplicaId::new("r")).unwrap();
    assert_eq!(summary(&s), frozen);
    let nsnap = s.journal().snapshots(&ns("work")).unwrap().len();
    rows.push(format!(
        "snapshot meta v2 (newest of {nsnap}, garbage payload): skipped, older snapshot/WAL \
         used, projection == frozen"
    ));

    // (d) newest snapshot, meta v1, payload with an unknown op: fatal.
    let gd = fixture_git("gv-snap-poison");
    let mut poisoned = GitJournal::open(&gd)
        .unwrap()
        .replay(&ns("work"))
        .unwrap()
        .iter()
        .map(|i| serde_json::to_value(i).unwrap())
        .collect::<Vec<_>>();
    poisoned.push(raw_iota(lam, "work", &t1, json!({"op": "exclude"})));
    if poisoned.iter().any(has_float) {
        panic!("float in work iotas");
    }
    raw_snapshot(
        &gd,
        "work",
        &cbor_of(&Value::Array(poisoned.clone())),
        poisoned.len(),
        1,
        u64::MAX / 2,
    );
    let e = GitJournal::open(&gd)
        .unwrap()
        .replay(&ns("work"))
        .unwrap_err();
    rows.push(format!(
        "snapshot meta v1 with unknown op in payload: replay(work) {} (NOT skipped; no fallback \
         to the intact WAL)",
        err_desc(&e)
    ));
    rows.join(" || ")
}

/// S-CM-003 (Git): unknown op / unknown field inside a v1 chunk.
fn cm003_git_unknown() -> String {
    let doc = ops_doc();
    let t1 = handle(&doc, "t1");
    let lam = max_lamport(&doc) + 1;
    // Unknown op variant.
    let gd = fixture_git("gu-op");
    let refs0 = git_refs(&gd);
    raw_append_json(
        &gd,
        "work",
        &[raw_iota(
            lam,
            "work",
            &t1,
            json!({"op": "exclude", "reason": "hidden"}),
        )],
    );
    let j = GitJournal::open(&gd).unwrap();
    let e = j.replay(&ns("work")).unwrap_err();
    assert!(e.to_string().contains("unknown variant"), "{e}");
    let others: usize = ["_config", "prov", "rules"]
        .iter()
        .map(|s| j.replay(&ns(s)).unwrap().len())
        .sum();
    let e_open = Store::open(j, ReplicaId::new("r")).map(|_| ()).unwrap_err();
    let refs1 = git_refs(&gd);
    assert_eq!(refs1.len(), refs0.len());
    // Unknown field (op-level and iota-level).
    let gd = fixture_git("gu-field");
    let mut v = raw_iota(
        lam,
        "work",
        &t1,
        json!({"op": "comment", "body": "y", "visibility": "hidden"}),
    );
    v["participation"] = json!("excluded");
    raw_append_json(&gd, "work", &[v]);
    let mut j = GitJournal::open(&gd).unwrap();
    let it = j.replay(&ns("work")).unwrap();
    let c = it.iter().find(|i| i.lamport == lam).unwrap();
    assert_eq!(c.op, Op::Comment { body: "y".into() });
    let head = j.wal_head(&ns("work")).unwrap().unwrap().to_string();
    let wal_tree = git_s(&gd, &["ls-tree", "-r", &head], None);
    let chunk_oid = wal_tree
        .lines()
        .find(|l| l.ends_with(".bin"))
        .unwrap()
        .split_whitespace()
        .nth(2)
        .unwrap()
        .to_string();
    let chunk_bytes = git(&gd, &["cat-file", "blob", &chunk_oid], None);
    let kept = chunk_bytes.windows(10).any(|w| w == b"visibility");
    let snap = j.snapshot(&ns("work")).unwrap().unwrap().to_string();
    let sbytes = git(
        &gd,
        &["cat-file", "blob", &format!("{snap}:snapshot.cbor")],
        None,
    );
    let in_snap = sbytes.windows(10).any(|w| w == b"visibility")
        || sbytes.windows(13).any(|w| w == b"participation");
    assert!(kept && !in_snap);
    j = GitJournal::open(&gd).unwrap();
    let s = Store::open(j, ReplicaId::new("r")).unwrap();
    assert_eq!(s.get(&nid(&t1)).unwrap().comments.len(), 1);
    format!(
        "unknown op in v1 chunk: replay(work) {}, other namespaces ok ({others} iotas), \
         Store::open {}, no ref written by readers || unknown op field + unknown iota field: \
         replay ok, fields DROPPED on decode; WAL chunk blob still holds them (bytes preserved \
         in git); GitJournal::snapshot re-encodes WITHOUT them (lossy snapshot)",
        err_desc(&e),
        err_desc(&e_open)
    )
}

/// S-CM-005: Git sync transports unknown-op / newer-meta chunks without
/// decoding; refusal happens at rebuild; local refs move first.
fn cm005_git_sync() -> String {
    let doc = ops_doc();
    let t1 = handle(&doc, "t1");
    let lam = max_lamport(&doc) + 1;
    let sd = scratch("sync-unk");
    let remote = sd.join("remote.git");
    GitJournal::init_bare(&remote).unwrap();
    let remote = remote.to_str().unwrap().to_string();
    let a_gd = fixture_git("sync-a");
    let b_gd = fixture_git("sync-b");
    let c_gd = fixture_git("sync-c");
    let mut a = Store::open(GitJournal::open(&a_gd).unwrap(), ReplicaId::new("a")).unwrap();
    let fired = Arc::new(AtomicUsize::new(0));
    let f = fired.clone();
    a.on_close(move |_, _| {
        f.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    GitJournal::open(&a_gd).unwrap().sync(&remote).unwrap();
    // C diverges locally with a valid write before the poison arrives.
    let mut c = Store::open(GitJournal::open(&c_gd).unwrap(), ReplicaId::new("c")).unwrap();
    c.apply(
        &ns("work"),
        vec![Mutation::on(
            nid(&t1),
            Op::Comment {
                body: "c-local".into(),
            },
        )],
    )
    .unwrap();
    // B writes an unknown-op chunk and pushes it.
    raw_append_json(
        &b_gd,
        "work",
        &[raw_iota(lam, "work", &t1, json!({"op": "exclude"}))],
    );
    let rb = GitJournal::open(&b_gd)
        .unwrap()
        .sync(&remote)
        .expect("push of poison ok");
    // A pulls (fast-forward): sync ok, rebuild refused, old projection kept.
    let before = a.projection().clone();
    let ra = GitJournal::open(&a_gd)
        .unwrap()
        .sync(&remote)
        .expect("pull ok");
    let pull_a = format!(
        "{:?}",
        ra.namespaces
            .iter()
            .find(|n| n.ns.as_str() == "work")
            .unwrap()
            .pull
    );
    let e_a = a.rebuild().unwrap_err();
    assert_eq!(a.projection(), &before);
    // A's stale handle still writes on top of the poisoned chain.
    let w = a.apply(
        &ns("work"),
        vec![Mutation::on(
            nid(&t1),
            Op::Close {
                reason: Some("after".into()),
            },
        )],
    );
    let a_wrote = w.is_ok();
    let a_fired = fired.load(Ordering::SeqCst);
    let e_a_open = Store::open(GitJournal::open(&a_gd).unwrap(), ReplicaId::new("a2"))
        .map(|_| ())
        .unwrap_err();
    // C (diverged) pulls: rebase by event id reads meta only -> ok.
    let rc = GitJournal::open(&c_gd)
        .unwrap()
        .sync(&remote)
        .expect("diverged pull ok");
    let pull_c = format!(
        "{:?}",
        rc.namespaces
            .iter()
            .find(|n| n.ns.as_str() == "work")
            .unwrap()
            .pull
    );
    let e_c = c.rebuild().unwrap_err();

    // WAL meta v2 on the remote.
    let sd2 = scratch("sync-meta");
    let remote2 = sd2.join("remote.git");
    GitJournal::init_bare(&remote2).unwrap();
    let remote2 = remote2.to_str().unwrap().to_string();
    let d_gd = fixture_git("sync-d");
    let e_gd = fixture_git("sync-e");
    let f_gd = fixture_git("sync-f");
    GitJournal::open(&d_gd).unwrap().sync(&remote2).unwrap();
    let payload = cbor_of(&Value::Array(vec![raw_iota(
        lam,
        "work",
        &t1,
        json!({"op": "comment", "body": "m"}),
    )]));
    raw_wal_commit(
        &d_gd,
        "work",
        &pim_git::encode_chunk_payload(&payload),
        &pim_git::event_id_hex(&payload),
        1,
        2,
    );
    GitJournal::open(&d_gd)
        .unwrap()
        .sync(&remote2)
        .expect("push meta v2");
    let re = GitJournal::open(&e_gd)
        .unwrap()
        .sync(&remote2)
        .expect("ff pull of meta v2");
    let pull_e = format!(
        "{:?}",
        re.namespaces
            .iter()
            .find(|n| n.ns.as_str() == "work")
            .unwrap()
            .pull
    );
    let e_e = Store::open(GitJournal::open(&e_gd).unwrap(), ReplicaId::new("e"))
        .map(|_| ())
        .unwrap_err();
    // F diverges, then pulls: integrate reads the remote meta -> error.
    let mut fstore = Store::open(GitJournal::open(&f_gd).unwrap(), ReplicaId::new("f")).unwrap();
    fstore
        .apply(
            &ns("work"),
            vec![Mutation::on(
                nid(&t1),
                Op::Comment {
                    body: "f-local".into(),
                },
            )],
        )
        .unwrap();
    let f_head = fstore
        .journal()
        .wal_head(&ns("work"))
        .unwrap()
        .unwrap()
        .to_string();
    let refs_f0 = git_refs(&f_gd);
    let e_f = GitJournal::open(&f_gd).unwrap().sync(&remote2).unwrap_err();
    let refs_f1 = git_refs(&f_gd);
    let f_head2 = GitJournal::open(&f_gd)
        .unwrap()
        .wal_head(&ns("work"))
        .unwrap()
        .unwrap()
        .to_string();
    assert_eq!(f_head, f_head2, "failed sync left the local WAL ref");
    let staged: Vec<&String> = refs_f1.iter().filter(|r| !refs_f0.contains(r)).collect();
    format!(
        "unknown-op chunk: B push ok (attempts={}); A ff pull {pull_a} ok then rebuild {} with \
         previous projection kept; A stale handle append after pull ok={a_wrote} (on_close \
         fired {a_fired}: local apply only), fresh open {}; C diverged pull {pull_c} ok \
         (meta-only rebase), rebuild {} || WAL meta v2: E ff pull {pull_e} ok, open {}; F \
         diverged pull refused {} with local WAL ref unchanged but {} staging ref(s) written",
        rb.attempts,
        err_desc(&e_a),
        err_desc(&e_a_open),
        err_desc(&e_c),
        err_desc(&e_e),
        err_desc(&e_f),
        staged.len()
    )
}

/// S-CM-013: a journal holding writes the bound spec would reject replays
/// without rejection (replay is unvalidated).
fn cm013_looser_journal() -> String {
    let doc = ops_doc();
    let lam = max_lamport(&doc) + 1;
    let db = fixture_db("looser");
    let t2 = handle(&doc, "t2");
    let r2 = handle(&doc, "r2");
    sqlite_insert_raw(
        &db,
        "work",
        lam,
        &t2,
        r#"{"op":"set","field":"status","value":"bogus"}"#,
    );
    sqlite_insert_raw(
        &db,
        "rules",
        lam + 1,
        &r2,
        r#"{"op":"close","reason":"raw"}"#,
    );
    // The same writes through the bound spec are rejected locally.
    let mut strict = Store::open(
        SqliteJournal::open(fixture_db("looser-local")).unwrap(),
        ReplicaId::new("s"),
    )
    .unwrap()
    .with_appspec(issue());
    let e_local = strict
        .apply(
            &ns("work"),
            vec![Mutation::on(
                nid(&t2),
                Op::Set {
                    field: "status".into(),
                    value: json!("bogus"),
                },
            )],
        )
        .unwrap_err();
    let mut s = Store::open(SqliteJournal::open(&db).unwrap(), ReplicaId::new("s")).unwrap();
    s.set_appspec(Some(guidance()));
    s.rebuild()
        .expect("replay under a stricter spec never rejects");
    let st2 = AppSpec::effective_status(s.get(&nid(&t2)).unwrap()).to_string();
    let r2n = s.get(&nid(&r2)).unwrap();
    assert_eq!(st2, "bogus");
    assert_eq!(r2n.status, "closed");
    let rw = readiness(&issue(), s.projection(), &ns("work"));
    format!(
        "local Set status=bogus under issue spec rejected {}; the same iota + a core Close on a \
         guidance rule replayed with specs attached: rebuild ok, t2 effective=`bogus` (ready={}, \
         blocked={}), r2 core closed / effective {}",
        err_desc(&e_local),
        rw.nodes[&nid(&t2)].ready,
        rw.nodes[&nid(&t2)].blocked,
        AppSpec::effective_status(r2n)
    )
}

/// S-CM-014: `_config` binding Close semantics under replayed Reopen / Set.
fn cm014_binding_close() -> String {
    let doc = ops_doc();
    let lam = max_lamport(&doc) + 1;
    let b1 = handle(&doc, "bind_work_1");
    let b2 = handle(&doc, "bind_work_2");
    let b3 = handle(&doc, "bind_work_3");
    let probe = |label: &str, rows: &[(&str, &str)]| {
        let db = fixture_db(label);
        for (k, (target, op)) in rows.iter().enumerate() {
            sqlite_insert_raw(&db, "_config", lam + k as u64, target, op);
        }
        let s = Store::open(SqliteJournal::open(&db).unwrap(), ReplicaId::new("r")).unwrap();
        let v = pim_app::config::fold(&s).unwrap();
        let active: Vec<String> = v
            .active_bindings("work")
            .iter()
            .map(|b| b.node.to_hex())
            .collect();
        (
            active,
            v.binding("work").map(|b| b.node.to_hex()),
            v.is_ambiguous("work"),
        )
    };
    let base = probe("bind-base", &[]);
    assert_eq!(base, (vec![b3.clone()], Some(b3.clone()), false));
    let reopen = probe("bind-reopen", &[(&b1, r#"{"op":"reopen"}"#)]);
    assert_eq!(
        reopen.0,
        vec![b3.clone()],
        "Reopen alone does not reactivate"
    );
    let set = probe(
        "bind-set",
        &[(&b2, r#"{"op":"set","field":"active","value":true}"#)],
    );
    assert_eq!(
        set.0,
        vec![b3.clone()],
        "active=true on a closed binding is inactive"
    );
    let both = probe(
        "bind-both",
        &[
            (&b1, r#"{"op":"reopen"}"#),
            (&b1, r#"{"op":"set","field":"active","value":true}"#),
        ],
    );
    assert_eq!(both.0, vec![b1.clone(), b3.clone()]);
    assert!(both.2);
    assert_eq!(both.1, Some(b3.clone()));
    "fixture: 3 work bindings, active=[bind_work_3]; replayed Reopen(bind_work_1) alone -> \
     still inactive (active=false); Set active=true on closed bind_work_2 -> still inactive; \
     Reopen+Set on bind_work_1 -> 2 active, ambiguous=true, winner bind_work_3 (greatest \
     created_at,id). Binding activity = core open AND props.active"
        .into()
}

/// All baseline-real cases, in order.
fn baseline_real_cases(c: &mut Cases) {
    let mut real = |id: &str, f: Box<dyn FnOnce() -> String>| {
        c.run(&format!("{id} baseline-real"), f);
    };
    if freezing() {
        real("FREEZE", Box::new(freeze));
    }
    real("FIX-000", Box::new(fix_manifest));
    real("HARNESS-001", Box::new(harness_raw_git));
    real("S-CM-001[regen-git]", Box::new(cm001_regen("git")));
    real("S-CM-001[regen-sqlite]", Box::new(cm001_regen("sqlite")));
    real("S-CM-001[read-sqlite]", Box::new(cm001_read_sqlite));
    real("S-CM-001[read-git]", Box::new(cm001_read_git));
    real(
        "S-CM-001[semantics-sqlite]",
        Box::new(|| {
            cm001_semantics(
                Store::open(
                    SqliteJournal::open(fixture_db("sem-sqlite")).unwrap(),
                    ReplicaId::new("r"),
                )
                .unwrap(),
                "sqlite",
            )
        }),
    );
    real(
        "S-CM-001[semantics-git]",
        Box::new(|| {
            cm001_semantics(
                Store::open(
                    GitJournal::open(fixture_git("sem-git")).unwrap(),
                    ReplicaId::new("r"),
                )
                .unwrap(),
                "git",
            )
        }),
    );
    real("S-CM-006+S-CM-010", Box::new(cm006_equivalence));
    real("S-CM-011", Box::new(cm011_app_reader));
    real("S-CM-002[sqlite-version]", Box::new(cm002_sqlite_version));
    real(
        "S-CM-003[sqlite-unknown-op]",
        Box::new(cm003_sqlite_unknown_op),
    );
    real(
        "S-CM-003[sqlite-unknown-field]",
        Box::new(cm003_sqlite_unknown_field),
    );
    real("S-CM-003[git-unknown]", Box::new(cm003_git_unknown));
    real("S-CM-004[git-versions]", Box::new(cm004_git_versions));
    real("S-CM-005[git-sync]", Box::new(cm005_git_sync));
    real("S-CM-013", Box::new(cm013_looser_journal));
    real("S-CM-014", Box::new(cm014_binding_close));
    real("FIX-999", Box::new(fix_manifest));
    real(
        "NC-001",
        Box::new(|| {
            assert!(
                !negative_control(),
                "negative control: PIM_PROBE_NEGATIVE_CONTROL=1 forces this case to fail"
            );
            "negative control off (PIM_PROBE_NEGATIVE_CONTROL unset)".into()
        }),
    );
}

// ================================================================= driver

#[test]
fn compatibility() {
    let mut c = Cases::new("compatibility");
    baseline_real_cases(&mut c);
    candidate_model_cases(&mut c);
    c.finish();
}

// === CANDIDATE MODEL CASES (Issue 4.2) ===
// Issue 4.2 replaces the body below with merge/migration MODEL cases
// (layer: model; never proof of production behaviour). Label each case
// `model` the way the section above labels `baseline-real`.

fn candidate_model_cases(_c: &mut Cases) {}
