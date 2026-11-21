//! Plan `ladybugdb-option-b`, step `app-documents`: frozen EDN instances
//! and app commands on **LadybugDB** (check target `ladybug_documents`).
//!
//! Part 1 ports every P4 frozen-instance scenario of `document_p4.rs` (the
//! unchanged LadybugDB oracle) to LadybugDB with the same expectations: F-01
//! memory → freeze → reopen → export → reload with exact original events
//! (stamps, actors, replicas, `at`), O-10 to O-18 (idempotent restore,
//! non-empty and conflicting destinations, invalid documents refused before
//! the destination is read, u64 representability, clock continuation),
//! B-10 hard floats, C10.5 concurrent frozen writers, interrupted and
//! aborted restores into empty and absent destinations, safe-open, Git
//! parity and definition-vs-instance export. Refusals leave the store's
//! bytes unchanged (the only thing ever added is the owner protocol's empty
//! lock files under `owner/`).
//!
//! Part 2 covers what is new on LadybugDB: the owner protocol's exclusive
//! lock (a held lock is `lock_unavailable`, nothing changed), the frozen
//! store's native graph versus the Rust reference fold (visible and hidden
//! merge state), no dual authority after freeze, and app/generic/process
//! commands on LadybugDB sessions (per-session writer replicas on one
//! store, app errors rolling back whole commands).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Barrier};

use pim_app::document::file::{self, FileOptions};
use pim_app::document::frozen::{self, FrozenOptions, RestoreStatus};
use pim_app::document::surface;
use pim_app::document::{
    AppCatalog, Code, DocumentError, Instance, InstantiateOptions, ResumeOptions, SetRequest,
    export_instance, instantiate, resume,
};
use pim_core::{GraphRead, Iota, Journal, MemoryJournal, Namespace, NodeId, Op, ReplicaId, Store};
use pim_document::instance::{self, InstanceHeader};
use pim_git::GitJournal;
use pim_ladybug::{EngineConfig, LadybugStore};
use serde_json::{Value, json};

const ISSUE_TOML: &str = include_str!("../../../apps/compat/issue.toml");
const ISSUE_HASH: &str = "6756aa8d567d2049980ecea6f36a0fbf49f063c389c4d65b9be31804c86664c5";
const ACTOR: &str = "planner";
const REPLICA: &str = "r-test";
const NS: &str = "storage-plan";
const INSTANCE_ID: &str = "6f1c2b9e-0000-4000-8000-000000000001";
const F01: &str = "valid/issue-plan.edn";

fn fixture(rel: &str) -> Vec<u8> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../pim-document/tests/fixtures")
        .join(rel);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn catalog() -> AppCatalog {
    AppCatalog::new().with(ISSUE_TOML.as_bytes()).unwrap()
}

fn opts() -> InstantiateOptions {
    InstantiateOptions::new(ACTOR)
        .with_replica(REPLICA)
        .with_instance_id(INSTANCE_ID)
        .with_source("issue-plan.edn")
}

fn load() -> Instance {
    instantiate(&fixture(F01), &catalog(), &opts()).unwrap()
}

/// F-01 with runtime history: `research` claimed.
fn claimed() -> Instance {
    let mut i = load();
    i.claim("research", None).unwrap();
    i
}

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn ropts(actor: &str) -> ResumeOptions {
    ResumeOptions::new(actor)
}

/// Private, short owner runtime/state directories for this test binary
/// (set once, before any test touches a store).
fn owner_env() -> (PathBuf, PathBuf) {
    static DIRS: std::sync::OnceLock<(PathBuf, PathBuf)> = std::sync::OnceLock::new();
    DIRS.get_or_init(|| {
        use std::os::unix::fs::DirBuilderExt;
        let base = PathBuf::from(format!(
            "/tmp/pim-lbdoc-{}",
            std::env::var("USER").unwrap_or_default()
        ));
        let (rt, st) = (base.join("rt"), base.join("st"));
        for d in [&base, &rt, &st] {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(d)
                .unwrap();
        }
        // SAFETY: runs once under the OnceLock, before this binary's tests
        // read the owner environment (every store test starts here).
        unsafe {
            std::env::set_var("PIM_OWNER_RUNTIME_DIR", &rt);
            std::env::set_var("PIM_OWNER_STATE_DIR", &st);
        }
        (rt, st)
    })
    .clone()
}

fn tmpdir() -> tempfile::TempDir {
    owner_env();
    tempfile::tempdir().unwrap()
}

fn engine() -> EngineConfig {
    EngineConfig::default()
}

fn diag_code(e: &DocumentError) -> Code {
    match e {
        DocumentError::Diagnostics(d) => d[0].code,
        other => panic!("expected diagnostics, got {other:?}"),
    }
}

/// Every iota of a journal, `_config` first, in stamp order.
fn iotas_of(j: &impl Journal) -> Vec<Iota> {
    let mut names = j.namespaces().unwrap();
    names.sort_by_key(|n| (n.as_str() != "_config", n.as_str().to_string()));
    names.iter().flat_map(|n| j.replay(n).unwrap()).collect()
}

fn mem_iotas(i: &Instance) -> Vec<Iota> {
    iotas_of(i.store().journal())
}

/// The frozen store's original events: from the Git command journal of a
/// journal-authority store (the default format), or through a read-only
/// native open of a legacy native-authoritative store.
fn db_journal(db: &Path) -> MemoryJournal {
    let export = if LadybugStore::is_journal_store(db) {
        LadybugStore::read_journal_export(db).unwrap().0
    } else {
        LadybugStore::read_export(db, &engine()).unwrap()
    };
    export.to_memory_journal().unwrap()
}

/// Open a frozen store in its own format.
fn open_db(db: &Path) -> LadybugStore {
    if LadybugStore::is_journal_store(db) {
        LadybugStore::open_journal(db, &engine()).unwrap()
    } else {
        LadybugStore::open(db, &engine()).unwrap()
    }
}

fn db_iotas(db: &Path) -> Vec<Iota> {
    iotas_of(&db_journal(db))
}

fn canon(i: &Iota) -> String {
    let mut s = String::new();
    pim_core::model::canonical_json(&serde_json::to_value(i).unwrap(), &mut s);
    s
}

/// Exact iota equality: canonical bytes of the full iota (`at` included).
fn assert_same_iotas(a: &[Iota], b: &[Iota]) {
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(b) {
        assert_eq!(canon(x), canon(y));
        assert_eq!(x.at, y.at);
    }
    assert_eq!(a, b);
}

/// Every file of the store directory (relative path and bytes) plus the
/// sibling names derived from it (staging leftovers), read with no handle
/// open. The owner protocol's `owner/` directory is excluded but checked:
/// it may only ever hold the empty lock files.
fn snapshot(db: &Path) -> (Vec<(String, Vec<u8>)>, Vec<String>) {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            let rel = p.strip_prefix(root).unwrap().to_string_lossy().to_string();
            if rel == "owner" {
                for l in std::fs::read_dir(&p).unwrap() {
                    let l = l.unwrap();
                    let name = l.file_name().into_string().unwrap();
                    assert!(
                        name == "startup.lock" || name == "lifetime.lock",
                        "unexpected owner file {name}"
                    );
                    assert_eq!(l.metadata().unwrap().len(), 0, "lock files stay empty");
                }
                continue;
            }
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                out.push((rel, std::fs::read(&p).unwrap()));
            }
        }
    }
    let mut files = Vec::new();
    walk(db, db, &mut files);
    files.sort();
    let stem = db.file_name().unwrap().to_str().unwrap().to_string();
    let mut side: Vec<String> = std::fs::read_dir(db.parent().unwrap())
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().ok())
        .filter(|n| n.contains(&stem) && *n != stem)
        .collect();
    side.sort();
    (files, side)
}

/// A new, empty persistent LadybugDB store at `db`.
fn empty_store(db: &Path) {
    drop(LadybugStore::create(db, &engine()).unwrap());
}

/// A store with an unrelated namespace (other data, not an instance).
fn other_store(dir: &Path) -> PathBuf {
    let db = dir.join("other.db");
    let store = LadybugStore::create(&db, &engine()).unwrap();
    let mut s = store.session(ReplicaId::new("o")).unwrap();
    s.apply(
        &Namespace::new("notes"),
        vec![pim_core::Mutation::create("note", pim_core::Props::new())],
    )
    .unwrap();
    drop(s);
    store.checkpoint().unwrap();
    drop(store);
    db
}

fn by_alias(i: &Instance) -> Vec<(String, String)> {
    let map = i.aliases();
    let mut out: Vec<(String, String)> = ["e1", "research", "decide", "choose-engine"]
        .iter()
        .map(|a| (a.to_string(), map.node(a).unwrap().to_hex()))
        .collect();
    out.sort();
    out
}

fn max_lamport(iotas: &[Iota]) -> u64 {
    iotas.iter().map(|i| i.lamport).max().unwrap()
}

// ------------------------------------------------------------ F-01 P4

/// F-01 P4 row: memory → LadybugDB freeze → reopen → export `.edn` → reload.
/// Exact iota equality (canonical bytes and `at`); the same ids, actors,
/// app binding, header metadata (B-1 lineage) and ready set; after a claim
/// on the frozen store the lamport is above the maximum and the writer has
/// a new replica.
#[test]
fn f01_memory_freeze_reopen_export_reload() {
    let dir = tmpdir();
    let db = dir.path().join("plan.db");
    let mut mem = claimed();
    let mem_export = export_instance(&mem).unwrap();
    let r = frozen::freeze(&mem, &db).unwrap();
    assert_eq!(r.status, RestoreStatus::Restored);
    assert_eq!(r.instance_id, INSTANCE_ID);
    assert_eq!(r.namespace, NS);
    assert_eq!(r.events, mem_iotas(&mem).len());

    // Reopen from LadybugDB (a new handle, the store's own strict decode).
    let mut fz = frozen::open_frozen(&db, &ropts("reader")).unwrap();
    assert_same_iotas(&db_iotas(&db), &mem_iotas(&mem));
    assert_same_iotas(&mem_iotas(&fz), &mem_iotas(&mem));
    assert_eq!(by_alias(&fz), by_alias(&mem), "same ids");
    let actors = |i: &Instance| -> Vec<Option<String>> {
        mem_iotas(i)
            .iter()
            .map(|x| x.by.as_ref().map(|a| a.as_str().to_string()))
            .collect()
    };
    assert_eq!(actors(&fz), actors(&mem));
    assert_eq!(fz.app().name, "issue");
    assert_eq!(fz.app().hash, ISSUE_HASH);
    assert_eq!(fz.namespace(), NS);
    // Header metadata survives LadybugDB through the journal lineage record.
    assert_eq!(fz.instance_id(), INSTANCE_ID);
    assert_eq!(fz.loaded().definition(), mem.loaded().definition());
    assert_eq!(
        fz.loaded().definition().source.as_deref(),
        Some("issue-plan.edn")
    );
    assert_eq!(fz.ready_aliases().unwrap(), mem.ready_aliases().unwrap());
    assert_eq!(fz.ready_aliases().unwrap(), strs(&["choose-engine", "e1"]));
    assert_eq!(fz.frontier(), mem.frontier());

    // Export from LadybugDB: byte-identical to the memory export (same header,
    // same events, same trailer).
    let sq_export = frozen::export_frozen(&db).unwrap();
    assert_eq!(sq_export, mem_export);
    let doc = pim_document::read_instance(&sq_export).unwrap();
    assert_eq!(doc.header.id, INSTANCE_ID);
    assert_eq!(doc.header.definition, mem.loaded().definition());
    // Reload the export.
    let mut back = resume(&sq_export, &ropts("x")).unwrap();
    assert_same_iotas(&mem_iotas(&back), &mem_iotas(&mem));
    assert_eq!(by_alias(&back), by_alias(&mem));
    assert_eq!(back.ready_aliases().unwrap(), mem.ready_aliases().unwrap());

    // Operate on the frozen store: close research, then claim decide.
    let restored_max = max_lamport(&db_iotas(&db));
    let restored_replicas: std::collections::BTreeSet<String> = db_iotas(&db)
        .iter()
        .map(|i| i.replica.as_str().to_string())
        .collect();
    let (_, c) = frozen::with_frozen(&db, &ropts("worker"), &FrozenOptions::default(), |i| {
        i.close("research", None, None)
    })
    .unwrap();
    assert!(c.written);
    assert_ne!(c.frontier, c.previous_frontier);
    let mut fz = frozen::open_frozen(&db, &ropts("reader")).unwrap();
    assert_eq!(
        fz.ready_aliases().unwrap(),
        strs(&["choose-engine", "decide", "e1"])
    );
    frozen::with_frozen(&db, &ropts("worker"), &FrozenOptions::default(), |i| {
        i.claim("decide", None)
    })
    .unwrap();
    let after = db_iotas(&db);
    let new: Vec<&Iota> = after.iter().filter(|i| i.lamport > restored_max).collect();
    assert_eq!(
        new.len(),
        after.len() - r.events,
        "every new iota is above the max"
    );
    let writers: std::collections::BTreeSet<&str> =
        new.iter().map(|i| i.replica.as_str()).collect();
    assert_eq!(writers.len(), 2, "one fresh replica per writer session");
    for w in &writers {
        assert!(w.starts_with("pim-doc-"), "{w}");
        assert!(!restored_replicas.contains(*w));
    }
    // The restored prefix is untouched.
    assert_same_iotas(&after[..r.events], &mem_iotas(&mem));
    // The source of the freeze is never written (C7.5): the memory
    // instance and its export are unchanged.
    assert_eq!(export_instance(&mem).unwrap(), mem_export);
}

/// Freezing an instance **file** leaves it byte-unchanged (C7.5) and the
/// frozen store re-exports exactly that file.
#[test]
fn freeze_file_leaves_source_unchanged() {
    let dir = tmpdir();
    let path = dir.path().join("plan.edn");
    file::instantiate_file(
        &fixture(F01),
        &catalog(),
        &opts(),
        &path,
        &FileOptions::default(),
    )
    .unwrap();
    file::with_instance(&path, &ropts("w"), &FileOptions::default(), |i| {
        i.claim("research", None)
    })
    .unwrap();
    let before = std::fs::read(&path).unwrap();
    let db = dir.path().join("plan.db");
    let r = frozen::freeze_file(&path, &db, file::DEFAULT_LOCK_TIMEOUT).unwrap();
    assert_eq!(r.status, RestoreStatus::Restored);
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(frozen::export_frozen(&db).unwrap(), before);
}

// ------------------------------------------------------------ O-10, O-11

/// O-10: restoring the same instance twice into one LadybugDB file — the
/// second call is `already_restored` and writes nothing.
#[test]
fn o10_restore_twice_is_already_restored() {
    let dir = tmpdir();
    let db = dir.path().join("plan.db");
    let bytes = export_instance(&claimed()).unwrap();
    assert_eq!(
        frozen::restore(&bytes, &db).unwrap().status,
        RestoreStatus::Restored
    );
    let before = snapshot(&db);
    let r = frozen::restore(&bytes, &db).unwrap();
    assert_eq!(r.status, RestoreStatus::AlreadyRestored);
    assert_eq!(snapshot(&db), before, "no write");
    // The same instance's earlier revision (its journal minus the claim
    // events) is not "already" restored: a proper subset is
    // destination_not_empty.
    let doc = pim_document::read_instance(&bytes).unwrap();
    let mut sections = doc.sections.clone();
    let user = &mut sections[1].iotas;
    let claim_lamport = user.last().unwrap().lamport;
    user.retain(|i| i.lamport < claim_lamport);
    let earlier = instance::render_instance(&doc.header, &sections, true).unwrap();
    pim_document::read_instance(earlier.as_bytes()).unwrap();
    let e = frozen::restore(earlier.as_bytes(), &db).unwrap_err();
    assert_eq!(diag_code(&e), Code::DestinationNotEmpty);
    assert_eq!(snapshot(&db), before);
}

/// O-11: restore into a LadybugDB store holding other data →
/// `destination_not_empty`; the destination is byte-unchanged.
#[test]
fn o11_restore_into_store_with_other_data() {
    let dir = tmpdir();
    let db = other_store(dir.path());
    let before = snapshot(&db);
    let e = frozen::restore(&export_instance(&claimed()).unwrap(), &db).unwrap_err();
    assert_eq!(diag_code(&e), Code::DestinationNotEmpty);
    assert_eq!(surface::error_code(&e), "conflict");
    assert_eq!(snapshot(&db), before);
    // Also a store holding a different instance (other replica, other ids).
    let db2 = dir.path().join("two.db");
    let other = instantiate(
        &fixture(F01),
        &catalog(),
        &InstantiateOptions::new(ACTOR).with_replica("r-other"),
    )
    .unwrap();
    frozen::freeze(&other, &db2).unwrap();
    let before = snapshot(&db2);
    let e = frozen::freeze(&claimed(), &db2).unwrap_err();
    assert_eq!(diag_code(&e), Code::DestinationNotEmpty);
    assert_eq!(snapshot(&db2), before);
}

// ------------------------------------------------------- O-12 to O-16

fn claimed_text() -> String {
    String::from_utf8(export_instance(&claimed()).unwrap()).unwrap()
}

fn header_of(doc: &pim_document::InstanceDoc) -> InstanceHeader {
    doc.header.clone()
}

/// A document code from `restore`, plus proof the destination was left
/// alone: an absent path stays absent and a populated store is unchanged.
fn restore_refused(text: &str) -> Code {
    let dir = tmpdir();
    let absent = dir.path().join("absent.db");
    let e1 = frozen::restore(text.as_bytes(), &absent).unwrap_err();
    assert!(
        !absent.exists(),
        "an invalid document never creates the store"
    );
    let db = other_store(dir.path());
    let before = snapshot(&db);
    let e2 = frozen::restore(text.as_bytes(), &db).unwrap_err();
    assert_eq!(snapshot(&db), before);
    // The code does not depend on the destination (steps 1–9 first).
    assert_eq!(diag_code(&e1), diag_code(&e2));
    diag_code(&e1)
}

/// O-12a: the claim's `set status` value changed to `"closed"`, digests
/// kept → `digest_mismatch` (step 6); the destination is never compared.
#[test]
fn o12a_tampered_value_is_digest_mismatch() {
    let text = claimed_text();
    let t = text.replacen("\"value\" \"in_progress\"", "\"value\" \"closed\"", 1);
    assert_ne!(t, text);
    assert_eq!(restore_refused(&t), Code::DigestMismatch);
}

/// O-12b: the same alteration with the per-event and trailer digests
/// recomputed, restored into a store holding the original instance →
/// `restore_conflict` (10b over `destination_not_empty`); unchanged.
#[test]
fn o12b_shared_stamp_different_content_is_restore_conflict() {
    let text = claimed_text();
    let doc = pim_document::read_instance(text.as_bytes()).unwrap();
    let mut sections = doc.sections.clone();
    let ev = sections[1]
        .iotas
        .iter_mut()
        .find(|i| matches!(&i.op, Op::Set { field, value } if field == "status" && value == "in_progress"))
        .expect("the claim's status set");
    ev.op = Op::Set {
        field: "status".into(),
        value: json!("closed"),
    };
    let t = instance::render_instance(&header_of(&doc), &sections, true).unwrap();
    // Document-locally valid (a `set` derives no id, step 8 passes).
    pim_document::read_instance(t.as_bytes()).unwrap();

    let dir = tmpdir();
    let db = dir.path().join("plan.db");
    frozen::restore(text.as_bytes(), &db).unwrap();
    let before = snapshot(&db);
    let e = frozen::restore(t.as_bytes(), &db).unwrap_err();
    assert_eq!(diag_code(&e), Code::RestoreConflict);
    assert_eq!(surface::error_code(&e), "conflict");
    assert_eq!(snapshot(&db), before);
    // Into an empty store it is a valid, different instance.
    let db2 = dir.path().join("fresh.db");
    assert_eq!(
        frozen::restore(t.as_bytes(), &db2).unwrap().status,
        RestoreStatus::Restored
    );
}

/// O-13: the whole `_config` section removed, `:events`, trailer and
/// frontier recomputed → `incomplete_closure` (steps 2–8 pass).
#[test]
fn o13_missing_config_is_incomplete_closure() {
    let text = claimed_text();
    let doc = pim_document::read_instance(text.as_bytes()).unwrap();
    let sections = vec![doc.sections[1].clone()];
    let t = instance::render_instance(&header_of(&doc), &sections, true).unwrap();
    assert_eq!(restore_refused(&t), Code::IncompleteClosure);
}

/// O-14: (i) the last event removed with the trailer unchanged; (ii) the
/// `end` form removed → `partial_document` in both.
#[test]
fn o14_truncated_is_partial_document() {
    let text = claimed_text();
    let lines: Vec<&str> = text.lines().collect();
    let n = lines.len();
    let mut cut: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    cut.remove(n - 2);
    cut[n - 3].push(')');
    let t = format!("{}\n", cut.join("\n"));
    assert_eq!(restore_refused(&t), Code::PartialDocument);
    let no_end = format!("{})\n", lines[..n - 1].join("\n"));
    assert_eq!(restore_refused(&no_end), Code::PartialDocument);
}

/// O-15: an event with an extra field `"x"` → `unknown_event_field`.
#[test]
fn o15_extra_field_is_unknown_event_field() {
    let text = claimed_text();
    let t = text.replacen("{\"at\"", "{\"x\" 1 \"at\"", 1);
    assert_ne!(t, text);
    assert_eq!(restore_refused(&t), Code::UnknownEventField);
}

/// O-16: a create's `target` changed to another valid id with per-event
/// and trailer digests recomputed → `identity_mismatch`.
#[test]
fn o16_forged_id_is_identity_mismatch() {
    let text = claimed_text();
    let doc = pim_document::read_instance(text.as_bytes()).unwrap();
    let mut sections = doc.sections.clone();
    assert!(sections[1].iotas[0].op.is_create());
    sections[1].iotas[0].target = NodeId::from_bytes([7; 32]);
    let t = instance::render_instance(&header_of(&doc), &sections, true).unwrap();
    assert_eq!(restore_refused(&t), Code::IdentityMismatch);
}

/// Wrong role (a definition) → `role_mismatch`, before anything else.
#[test]
fn definition_is_role_mismatch() {
    let def = String::from_utf8(fixture(F01)).unwrap();
    assert_eq!(restore_refused(&def), Code::RoleMismatch);
}

// ---------------------------------------------------------------- O-17

/// O-17: a prop holding u64 18446744073709551615 — export is refused
/// (`nonrepresentable_value`), both freezing from memory (the store is
/// never created) and exporting a frozen store that acquired the value.
#[test]
fn o17_u64_prop_is_nonrepresentable() {
    let dir = tmpdir();
    let req = SetRequest {
        sets: vec![("big".into(), json!(u64::MAX))],
        ..SetRequest::default()
    };
    let mut mem = load();
    mem.set("e1", &req, None).unwrap();
    let db = dir.path().join("mem.db");
    let e = frozen::freeze(&mem, &db).unwrap_err();
    assert_eq!(diag_code(&e), Code::NonrepresentableValue);
    assert_eq!(surface::error_code(&e), "unsupported");
    assert!(!db.exists());

    let db = dir.path().join("plan.db");
    frozen::freeze(&load(), &db).unwrap();
    frozen::with_frozen(&db, &ropts("w"), &FrozenOptions::default(), |i| {
        i.set("e1", &req, None)
    })
    .unwrap();
    let e = frozen::export_frozen(&db).unwrap_err();
    assert_eq!(diag_code(&e), Code::NonrepresentableValue);
}

// ---------------------------------------------------------------- O-18

/// O-18: resume after restore, then claim → the new iota's lamport is
/// above the maximum restored lamport, under a new replica id.
#[test]
fn o18_claim_after_restore_continues_the_clock() {
    let dir = tmpdir();
    let db = dir.path().join("plan.db");
    let bytes = export_instance(&load()).unwrap();
    frozen::restore(&bytes, &db).unwrap();
    let restored = db_iotas(&db);
    let max = max_lamport(&restored);
    let ((), c) = frozen::with_frozen(
        &db,
        &ropts("w").with_replica("pim-doc-o18"),
        &FrozenOptions::default(),
        |i| i.claim("research", None).map(|_| ()),
    )
    .unwrap();
    assert!(c.written);
    let after = db_iotas(&db);
    let new = &after[restored.len()..];
    assert!(!new.is_empty());
    for i in new {
        assert!(i.lamport > max, "{} > {max}", i.lamport);
        assert_eq!(i.replica.as_str(), "pim-doc-o18");
        assert_ne!(i.replica.as_str(), REPLICA);
    }
}

// ------------------------------------------------- B-10 / G-18 (P4 part)

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545F4914F6CDD1D)
    }
}

/// B-10 / G-18 (instance documents): an instance holding hard floats (the
/// K-15 examples and 2,000 seeded random finite f64) freezes to LadybugDB,
/// reopens, and re-exports byte-identically: the same canonical bytes,
/// per-event digests, trailer and ids. Fails without serde_json's
/// `float_roundtrip` (the LadybugDB decoder would move values by one ULP).
#[test]
fn b10_hard_floats_freeze_and_export_exactly() {
    let mut floats = vec![
        json!(1.0715660391465826e-75),
        json!(-0.0),
        json!(5e-324),
        json!(1e+16),
        json!(1.5e-7),
    ];
    let mut rng = Rng(0x9E3779B97F4A7C15);
    while floats.len() < 2005 {
        let f = f64::from_bits(rng.next());
        if f.is_finite() {
            floats.push(json!(f));
        }
    }
    let nums: serde_json::Map<String, Value> = floats
        .iter()
        .enumerate()
        .map(|(k, v)| (format!("f{k}"), v.clone()))
        .collect();
    let mut mem = load();
    mem.set(
        "e1",
        &SetRequest {
            sets: vec![
                ("hard".into(), json!(1.0715660391465826e-75)),
                ("nums".into(), Value::Object(nums)),
            ],
            ..SetRequest::default()
        },
        None,
    )
    .unwrap();
    // Floats in an id-bearing create too: a new node through `update`
    // is out of scope here; the K-15 value is also placed in a definition
    // create prop.
    let def = String::from_utf8(fixture(F01)).unwrap().replacen(
        "{:title \"Decide\"}",
        "{:title \"Decide\" :weight 1.0715660391465826e-75}",
        1,
    );
    let created = instantiate(def.as_bytes(), &catalog(), &opts()).unwrap();
    for (k, inst) in [mem, created].into_iter().enumerate() {
        let dir = tmpdir();
        let db = dir.path().join("f.db");
        let export = export_instance(&inst).unwrap();
        frozen::freeze(&inst, &db).unwrap();
        let stored = db_iotas(&db);
        let original = mem_iotas(&inst);
        assert_eq!(stored.len(), original.len());
        for (a, b) in stored.iter().zip(&original) {
            assert_eq!(canon(a), canon(b), "case {k}");
            assert_eq!(instance::event_digest(a), instance::event_digest(b));
            if a.op.is_create() {
                assert_eq!(a.derived_node_id(), a.target, "id recomputes");
            }
        }
        assert_eq!(frozen::export_frozen(&db).unwrap(), export, "case {k}");
        // Git parity with the hard floats (CBOR replay).
        assert_git_parity(&db, &dir.path().join("parity.git"));
        // And already_restored compares exactly too.
        assert_eq!(
            frozen::restore(&export, &db).unwrap().status,
            RestoreStatus::AlreadyRestored
        );
    }
}

// ----------------------------------------------------- C10.5 concurrency

/// Two handles (threads, each with its own connection) claim `research`
/// on one frozen store at once: exactly one succeeds; the other is refused
/// by the app (`assignee_set_to_other`) after its catch-up replay inside
/// the write transaction. The store holds exactly one claim.
#[test]
fn concurrent_frozen_claimers_exactly_one_wins() {
    for round in 0..5 {
        let dir = tmpdir();
        let db = dir.path().join("plan.db");
        frozen::freeze(&load(), &db).unwrap();
        let go = Arc::new(Barrier::new(2));
        let hs: Vec<_> = ["alice", "bob"]
            .into_iter()
            .map(|who| {
                let (db, go) = (db.clone(), go.clone());
                std::thread::spawn(move || {
                    go.wait();
                    frozen::with_frozen(&db, &ropts(who), &FrozenOptions::default(), |i| {
                        i.claim("research", None)
                    })
                    .map(|_| who)
                })
            })
            .collect();
        let rs: Vec<_> = hs.into_iter().map(|h| h.join().unwrap()).collect();
        let wins: Vec<&str> = rs.iter().filter_map(|r| r.as_ref().ok().copied()).collect();
        assert_eq!(wins.len(), 1, "round {round}: {rs:?}");
        let loss = rs.iter().find_map(|r| r.as_ref().err()).unwrap();
        assert_eq!(surface::error_code(loss), "conflict", "{loss}");
        assert!(loss.to_string().contains("is assigned to"), "{loss}");
        let claims = db_iotas(&db)
            .iter()
            .filter(|i| matches!(&i.op, Op::Set { field, .. } if field == "assignee"))
            .count();
        assert_eq!(claims, 1, "round {round}");
        let fz = frozen::open_frozen(&db, &ropts("r")).unwrap();
        let research = fz.store().get(&fz.node_id("research").unwrap()).unwrap();
        assert_eq!(research.props["assignee"], wins[0]);
    }
}

/// `--expected-frontier` on a frozen store: a stale revision is
/// `revision_conflict` and nothing is written.
#[test]
fn frozen_stale_frontier_is_revision_conflict() {
    let dir = tmpdir();
    let db = dir.path().join("plan.db");
    let r = frozen::freeze(&load(), &db).unwrap();
    frozen::with_frozen(&db, &ropts("a"), &FrozenOptions::default(), |i| {
        i.claim("research", None)
    })
    .unwrap();
    let before = snapshot(&db);
    let stale = FrozenOptions {
        expected_frontier: Some(r.frontier.clone()),
        ..FrozenOptions::default()
    };
    let e = frozen::with_frozen(&db, &ropts("b"), &stale, |i| {
        i.close("research", None, None)
    })
    .unwrap_err();
    assert_eq!(diag_code(&e), Code::RevisionConflict);
    assert_eq!(snapshot(&db), before);
    // A refused operation (blocked transition) also writes nothing.
    let e = frozen::with_frozen(&db, &ropts("b"), &FrozenOptions::default(), |i| {
        i.claim("research", None)
    })
    .unwrap_err();
    assert_eq!(surface::error_code(&e), "conflict");
    assert_eq!(snapshot(&db), before);
}

// ------------------------------------------------- interrupted restore

const CRASH_ENV: &str = "PIM_P4_CRASH_CHILD";

/// An injected error after every iota is appended and before commit: the
/// destination (an existing empty store) is unchanged and still empty.
#[test]
fn interrupted_restore_leaves_destination_unchanged() {
    let dir = tmpdir();
    let db = dir.path().join("plan.db");
    empty_store(&db);
    let before = snapshot(&db);
    let bytes = export_instance(&claimed()).unwrap();
    let e = frozen::restore_with(&bytes, &db, || {
        Err(pim_core::Error::Internal("injected".into()))
    })
    .unwrap_err();
    assert!(matches!(
        e,
        DocumentError::Core(pim_core::Error::Internal(_))
    ));
    assert_eq!(snapshot(&db), before);
    assert!(db_iotas(&db).is_empty());
    // The next restore succeeds normally.
    assert_eq!(
        frozen::restore(&bytes, &db).unwrap().status,
        RestoreStatus::Restored
    );
}

/// A real `abort()` in a child process inside the restore transaction,
/// after every append and before commit: the store's committed content is
/// unchanged (still empty), it is admitted again, and a later restore
/// succeeds.
#[test]
fn aborted_restore_process_leaves_destination_unchanged() {
    if let Some(p) = std::env::var_os(CRASH_ENV) {
        owner_env();
        let bytes = export_instance(&claimed()).unwrap();
        let _ = frozen::restore_with(&bytes, Path::new(&p), || std::process::abort());
        unreachable!("the hook aborts");
    }
    let dir = tmpdir();
    let db = dir.path().join("plan.db");
    empty_store(&db);
    let main_before = snapshot(&db);
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "aborted_restore_process_leaves_destination_unchanged",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CRASH_ENV, &db)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(!status.success(), "the child must have crashed");
    assert_eq!(snapshot(&db), main_before, "store bytes intact");
    assert!(db_iotas(&db).is_empty(), "no uncommitted iota is visible");
    let bytes = export_instance(&claimed()).unwrap();
    assert_eq!(
        frozen::restore(&bytes, &db).unwrap().status,
        RestoreStatus::Restored
    );
    assert_eq!(frozen::export_frozen(&db).unwrap(), bytes);
}

// ------------------------------------------------------- safe-open rules

/// Restore never adopts an arbitrary file: a non-LadybugDB file and an empty
/// file are refused by the existing admission rules and left unchanged; a
/// missing parent directory is not created.
#[test]
fn restore_respects_safe_open() {
    let dir = tmpdir();
    let bytes = export_instance(&load()).unwrap();
    let junk = dir.path().join("junk.db");
    std::fs::write(&junk, b"not a database").unwrap();
    assert!(frozen::restore(&bytes, &junk).is_err());
    assert_eq!(std::fs::read(&junk).unwrap(), b"not a database");
    let empty = dir.path().join("empty.db");
    std::fs::write(&empty, b"").unwrap();
    let e = frozen::restore(&bytes, &empty).unwrap_err();
    assert_eq!(surface::error_code(&e), "unsupported");
    assert_eq!(std::fs::read(&empty).unwrap(), b"");
    let nested = dir.path().join("no/such/dir/plan.db");
    assert!(frozen::restore(&bytes, &nested).is_err());
    assert!(!dir.path().join("no").exists());
    // Opening something that is not a frozen instance.
    let other = other_store(dir.path());
    let e = frozen::open_frozen(&other, &ropts("r")).unwrap_err();
    assert_eq!(diag_code(&e), Code::IncompleteClosure);
    let fresh = dir.path().join("fresh.db");
    empty_store(&fresh);
    let e = frozen::open_frozen(&fresh, &ropts("r")).unwrap_err();
    assert_eq!(diag_code(&e), Code::IncompleteClosure);
    let e = frozen::open_frozen(&dir.path().join("absent.db"), &ropts("r")).unwrap_err();
    assert_eq!(surface::error_code(&e), "not_found");
}

// ------------------------------------------------------- Git parity

/// Git is a parity consumer only: the iotas restored into LadybugDB, appended
/// verbatim through the existing `GitJournal` public path (one append per
/// namespace into a temporary bare repository), replay identically and
/// fold to the identical projection, ids and ready set.
#[test]
fn git_parity_of_restored_iotas() {
    let dir = tmpdir();
    let db = dir.path().join("plan.db");
    frozen::freeze(&claimed(), &db).unwrap();
    assert_git_parity(&db, &dir.path().join("parity.git"));
}

/// The Git parity check for the frozen store `db`, through a temporary
/// bare repository at `repo`.
fn assert_git_parity(db: &Path, repo: &Path) {
    let sq = db_journal(db);
    let mut git = GitJournal::init_bare(repo).unwrap();
    for ns in sq.namespaces().unwrap() {
        git.append(&ns, &sq.replay(&ns).unwrap()).unwrap();
    }
    let git = GitJournal::open(repo).unwrap();
    assert_eq!(git.namespaces().unwrap(), sq.namespaces().unwrap());
    assert_same_iotas(&iotas_of(&git), &iotas_of(&sq));
    for i in iotas_of(&git) {
        if i.op.is_create() {
            assert_eq!(
                i.derived_node_id(),
                i.target,
                "id recomputes after Git replay"
            );
        }
    }
    let r = ReplicaId::new("parity");
    let s_sq = Store::open(sq, r.clone()).unwrap();
    let s_git = Store::open(git, r).unwrap();
    let ns = Namespace::new(NS);
    let a: Vec<_> = s_sq.nodes(&ns).cloned().collect();
    let b: Vec<_> = s_git.nodes(&ns).cloned().collect();
    assert_eq!(a, b, "identical projection");
    assert_eq!(s_sq.clock().lamport(), s_git.clock().lamport());
    // The Git-replayed history exports the same instance document.
    let sections: Vec<instance::Section> = ["_config", NS]
        .iter()
        .map(|n| instance::Section {
            ns: n.to_string(),
            iotas: s_git.journal().replay(&Namespace::new(*n)).unwrap(),
        })
        .collect();
    let exported = frozen::export_frozen(db).unwrap();
    let doc = pim_document::read_instance(&exported).unwrap();
    let t = pim_document::print_instance(&header_of(&doc), &sections).unwrap();
    assert_eq!(t.into_bytes(), exported);
}

// ------------------------------------------- definition vs instance export

/// A reusable definition export is distinct from an instance export: no
/// history, no ids; instantiating it makes a **new** instance (new ids);
/// the instance export of the same frozen store reloads the same instance.
#[test]
fn definition_export_is_not_an_instance_export() {
    let dir = tmpdir();
    let db = dir.path().join("plan.db");
    let mem = claimed();
    frozen::freeze(&mem, &db).unwrap();
    let def = frozen::export_frozen_definition(&db).unwrap();
    let inst = frozen::export_frozen(&db).unwrap();
    assert_ne!(def, inst);
    let text = String::from_utf8(def.clone()).unwrap();
    assert!(text.contains(":role :definition"), "{text}");
    assert!(!text.contains("(journal"));
    assert!(!text.contains(INSTANCE_ID));
    let e = resume(&def, &ropts("x")).unwrap_err();
    assert_eq!(diag_code(&e), Code::RoleMismatch);
    let e = frozen::restore(&def, &dir.path().join("d.db")).unwrap_err();
    assert_eq!(diag_code(&e), Code::RoleMismatch);
    let fresh = instantiate(
        &def,
        &catalog(),
        &InstantiateOptions::new(ACTOR).with_replica("r-new"),
    )
    .unwrap();
    assert_ne!(by_alias(&fresh), by_alias(&mem), "a new instance");
    assert_ne!(fresh.instance_id(), INSTANCE_ID);
    let back = resume(&inst, &ropts("x")).unwrap();
    assert_eq!(by_alias(&back), by_alias(&mem), "the same instance");
}

// --------------------------------------- restore into a new path (corr. 1)

fn temp_names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().ok())
        .filter(|n| n.contains(".pim-staging-"))
        .collect();
    v.sort();
    v
}

/// An injected failure before publish leaves the final path absent and no
/// temporary store behind.
#[test]
fn interrupted_restore_into_new_path_leaves_it_absent() {
    let dir = tmpdir();
    let db = dir.path().join("plan.db");
    let bytes = export_instance(&claimed()).unwrap();
    let e = frozen::restore_with(&bytes, &db, || {
        Err(pim_core::Error::Internal("injected".into()))
    })
    .unwrap_err();
    assert!(matches!(
        e,
        DocumentError::Core(pim_core::Error::Internal(_))
    ));
    assert!(std::fs::symlink_metadata(&db).is_err(), "final path absent");
    let names: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
    assert!(names.is_empty(), "nothing left behind: {names:?}");
    // A normal restore then publishes the complete store, with no
    // temporary name or sidecar left.
    assert_eq!(
        frozen::restore(&bytes, &db).unwrap().status,
        RestoreStatus::Restored
    );
    assert!(temp_names(dir.path()).is_empty());
    assert_eq!(frozen::export_frozen(&db).unwrap(), bytes);
}

const NEW_PATH_CRASH_ENV: &str = "PIM_P4_NEW_PATH_CRASH_CHILD";

/// A real `abort()` inside the restore transaction for an absent path:
/// the final path stays absent (only a stale temporary name may remain,
/// which is never adopted); a later restore publishes normally.
#[test]
fn aborted_restore_into_new_path_leaves_it_absent() {
    if let Some(p) = std::env::var_os(NEW_PATH_CRASH_ENV) {
        owner_env();
        let bytes = export_instance(&claimed()).unwrap();
        let _ = frozen::restore_with(&bytes, Path::new(&p), || std::process::abort());
        unreachable!("the hook aborts");
    }
    let dir = tmpdir();
    let db = dir.path().join("plan.db");
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "aborted_restore_into_new_path_leaves_it_absent",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(NEW_PATH_CRASH_ENV, &db)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(!status.success(), "the child must have crashed");
    assert!(std::fs::symlink_metadata(&db).is_err(), "final path absent");
    assert!(
        !temp_names(dir.path()).is_empty(),
        "the crash left its temp store"
    );
    let bytes = export_instance(&claimed()).unwrap();
    assert_eq!(
        frozen::restore(&bytes, &db).unwrap().status,
        RestoreStatus::Restored
    );
    assert_eq!(frozen::export_frozen(&db).unwrap(), bytes);
}

/// Concurrent restores into one absent path: identical instances give one
/// `restored` and the rest `already_restored`; a different instance with a
/// shared stamp gives `restore_conflict`. The published store is complete
/// and no temporary name remains.
#[test]
fn concurrent_restores_into_new_path() {
    let text = claimed_text();
    let doc = pim_document::read_instance(text.as_bytes()).unwrap();
    let mut sections = doc.sections.clone();
    for i in sections[1].iotas.iter_mut() {
        if matches!(&i.op, Op::Set { field, value } if field == "status" && value == "in_progress")
        {
            i.op = Op::Set {
                field: "status".into(),
                value: json!("closed"),
            };
        }
    }
    let tampered = instance::render_instance(&header_of(&doc), &sections, true).unwrap();
    for round in 0..6 {
        let mixed = round % 2 == 1;
        let dir = tmpdir();
        let db = dir.path().join("plan.db");
        let n = 4;
        let go = Arc::new(Barrier::new(n));
        let hs: Vec<_> = (0..n)
            .map(|k| {
                let bytes = if mixed && k == 0 {
                    tampered.clone().into_bytes()
                } else {
                    text.clone().into_bytes()
                };
                let (db, go) = (db.clone(), go.clone());
                std::thread::spawn(move || {
                    go.wait();
                    (k, frozen::restore(&bytes, &db))
                })
            })
            .collect();
        let rs: Vec<_> = hs.into_iter().map(|h| h.join().unwrap()).collect();
        let restored: Vec<usize> = rs
            .iter()
            .filter(|(_, r)| matches!(r, Ok(x) if x.status == RestoreStatus::Restored))
            .map(|(k, _)| *k)
            .collect();
        assert_eq!(restored.len(), 1, "round {round}: {rs:?}");
        let winner_tampered = mixed && restored[0] == 0;
        for (k, r) in &rs {
            if *k == restored[0] {
                continue;
            }
            let is_tampered = mixed && *k == 0;
            match r {
                Ok(x) => {
                    assert_eq!(x.status, RestoreStatus::AlreadyRestored, "round {round}");
                    assert_eq!(is_tampered, winner_tampered);
                }
                Err(e) => {
                    assert_eq!(diag_code(e), Code::RestoreConflict, "round {round}: {e}");
                    assert_ne!(is_tampered, winner_tampered);
                }
            }
        }
        let want = if winner_tampered { &tampered } else { &text };
        assert_eq!(frozen::export_frozen(&db).unwrap(), want.as_bytes());
        assert!(temp_names(dir.path()).is_empty(), "round {round}");
    }
}

// =================================================== Part 2: LadybugDB

/// The frozen store is a real LadybugDB store whose native graph (visible
/// nodes AND hidden merge state, rebuilt from the original events) equals
/// the Rust reference fold of the same journal, before and after a frozen
/// write; `verify` finds no mismatch.
#[test]
fn frozen_store_native_graph_matches_reference_fold() {
    let dir = tmpdir();
    let db = dir.path().join("plan.db");
    frozen::freeze(&claimed(), &db).unwrap();
    let check = |label: &str| {
        let store = open_db(&db);
        assert!(store.verify().unwrap().mismatched.is_empty(), "{label}");
        let native = store.records().unwrap();
        let reference = Store::open(db_journal_live(&store), ReplicaId::new("ref")).unwrap();
        let want: std::collections::BTreeMap<NodeId, pim_core::NodeRecord> = reference
            .projection()
            .records()
            .map(|r| (r.node.id, r.clone()))
            .collect();
        assert_eq!(native, want, "{label}: native records == reference fold");
        // Application reads through a native session agree too.
        let s = store.session(ReplicaId::new("reader")).unwrap();
        let ns = Namespace::new(NS);
        let mut a = s.nodes_in(&ns).unwrap();
        let mut b: Vec<_> = reference.nodes(&ns).cloned().collect();
        a.sort_by_key(|n| n.id);
        b.sort_by_key(|n| n.id);
        assert_eq!(a, b, "{label}");
    };
    check("restored");
    frozen::with_frozen(&db, &ropts("w"), &FrozenOptions::default(), |i| {
        i.close("research", Some("done"), None)
    })
    .unwrap();
    check("after a frozen write");
}

/// The original events of an open store (consistent export).
fn db_journal_live(store: &LadybugStore) -> MemoryJournal {
    store.export().unwrap().to_memory_journal().unwrap()
}

/// The owner protocol's exclusive lock serializes frozen commands with any
/// other holder: while another holder (an owner, maintenance, or another
/// frozen command) has the store, a frozen write waits its bounded lock
/// timeout and is `lock_unavailable`; nothing changed. Released, it runs.
#[test]
fn held_store_lock_is_lock_unavailable_and_unchanged() {
    let dir = tmpdir();
    let db = dir.path().join("plan.db");
    frozen::freeze(&load(), &db).unwrap();
    let before = snapshot(&db);
    let (held_tx, held_rx) = std::sync::mpsc::channel::<()>();
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let holder = {
        let db = db.clone();
        std::thread::spawn(move || {
            let rt = pim_owner::Runtime::from_env().unwrap();
            pim_owner::owner::exclusive_maintenance(
                &db,
                &rt,
                std::time::Duration::from_secs(5),
                |_| {
                    held_tx.send(()).unwrap();
                    release_rx.recv().unwrap();
                    Ok(())
                },
            )
            .unwrap();
        })
    };
    held_rx.recv().unwrap();
    let quick = FrozenOptions {
        busy_timeout: std::time::Duration::from_millis(300),
        ..FrozenOptions::default()
    };
    let e =
        frozen::with_frozen(&db, &ropts("w"), &quick, |i| i.claim("research", None)).unwrap_err();
    assert_eq!(diag_code(&e), Code::LockUnavailable, "{e}");
    assert_eq!(snapshot(&db), before);
    release_tx.send(()).unwrap();
    holder.join().unwrap();
    frozen::with_frozen(&db, &ropts("w"), &quick, |i| i.claim("research", None)).unwrap();
    assert_ne!(snapshot(&db), before);
}

/// No dual authority after freeze: frozen writes go to the store only; the
/// instance file that was frozen is never written again, and the store's
/// export diverges from it.
#[test]
fn no_dual_authority_after_freeze() {
    let dir = tmpdir();
    let path = dir.path().join("plan.edn");
    file::instantiate_file(
        &fixture(F01),
        &catalog(),
        &opts(),
        &path,
        &FileOptions::default(),
    )
    .unwrap();
    let file_bytes = std::fs::read(&path).unwrap();
    let db = dir.path().join("plan.db");
    frozen::freeze_file(&path, &db, file::DEFAULT_LOCK_TIMEOUT).unwrap();
    let (_, c) = frozen::with_frozen(&db, &ropts("w"), &FrozenOptions::default(), |i| {
        i.claim("research", None)
    })
    .unwrap();
    assert!(c.written);
    assert_eq!(std::fs::read(&path).unwrap(), file_bytes, "file untouched");
    assert_ne!(frozen::export_frozen(&db).unwrap(), file_bytes);
    // A no-op frozen command writes nothing and never opens writable.
    let before = snapshot(&db);
    let (_, c) =
        frozen::with_frozen(&db, &ropts("w"), &FrozenOptions::default(), |_| Ok(())).unwrap();
    assert!(!c.written);
    assert_eq!(snapshot(&db), before);
}

/// Foreign, empty, symlinked and SQLite destinations follow safe-open: a
/// directory that is not a store and an empty directory are refused
/// unchanged; a symlink alias reaches the same store (already restored);
/// a legacy SQLite frozen store (SQLite is retired) is refused unchanged
/// by restore, open, export and frozen operations.
#[test]
fn restore_destination_kinds() {
    let dir = tmpdir();
    let bytes = export_instance(&load()).unwrap();
    let foreign = dir.path().join("foreign");
    std::fs::create_dir(&foreign).unwrap();
    std::fs::write(foreign.join("notes.txt"), b"mine").unwrap();
    let e = frozen::restore(&bytes, &foreign).unwrap_err();
    assert_eq!(surface::error_code(&e), "unsupported", "{e}");
    assert_eq!(std::fs::read(foreign.join("notes.txt")).unwrap(), b"mine");
    assert_eq!(std::fs::read_dir(&foreign).unwrap().count(), 1);
    let empty_dir = dir.path().join("empty-dir");
    std::fs::create_dir(&empty_dir).unwrap();
    assert!(frozen::restore(&bytes, &empty_dir).is_err());
    assert_eq!(std::fs::read_dir(&empty_dir).unwrap().count(), 0);

    let db = dir.path().join("plan.db");
    frozen::restore(&bytes, &db).unwrap();
    let alias = dir.path().join("alias.db");
    std::os::unix::fs::symlink(&db, &alias).unwrap();
    assert_eq!(
        frozen::restore(&bytes, &alias).unwrap().status,
        RestoreStatus::AlreadyRestored
    );

    let legacy = dir.path().join("legacy.db");
    let mut old = b"SQLite format 3\0".to_vec();
    old.extend(std::iter::repeat_n(0x5a, 4080));
    std::fs::write(&legacy, &old).unwrap();
    let e = frozen::restore(&bytes, &legacy).unwrap_err();
    assert_eq!(surface::error_code(&e), "unsupported", "{e}");
    assert!(e.to_string().contains("SQLite"), "{e}");
    let e = frozen::export_frozen(&legacy).unwrap_err();
    assert_eq!(surface::error_code(&e), "unsupported", "{e}");
    assert!(frozen::open_frozen(&legacy, &ropts("r")).is_err());
    let e = frozen::with_frozen(&legacy, &ropts("w"), &FrozenOptions::default(), |_| Ok(()))
        .unwrap_err();
    assert_eq!(surface::error_code(&e), "unsupported", "{e}");
    assert_eq!(std::fs::read(&legacy).unwrap(), old, "unchanged");
    let siblings: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("legacy"))
        .collect();
    assert_eq!(siblings, ["legacy.db"], "nothing created beside it");
}

// ------------------------------------------- app commands on LadybugDB

fn ladybug_memory(dir: &Path, replica: &str, actor: &str) -> pim_app::Context {
    let loc = pim_app::StoreLocator {
        store: Some("ladybug-memory:".into()),
        namespace: Some("work".into()),
        replica: Some(replica.into()),
        actor: Some(actor.into()),
        ..pim_app::StoreLocator::default()
    };
    pim_app::open(&loc, dir, pim_app::OpenMode::Create).unwrap()
}

fn create_cmd(kind: &str, title: &str) -> pim_app::node::NodeCommand {
    pim_app::node::NodeCommand::Create(pim_app::node::CreateArgs {
        kind: kind.into(),
        props: vec![],
        prop_strs: vec![format!("title={title}")],
        labels: vec![],
        by: None,
    })
}

fn events_of(cx: &pim_app::Context) -> Vec<Iota> {
    match &cx.handle.opened {
        pim_app::store::Opened::Ladybug(l) => l.store().export().unwrap().events(),
        _ => panic!("not a ladybug handle"),
    }
}

/// Generic and app verbs on LadybugDB sessions: two client sessions on one
/// store (own writer replicas and actors) see each other's committed
/// state; an app error rolls back the whole command (config stages and
/// user writes); concurrent claims serialize so exactly one wins.
#[test]
fn app_commands_on_ladybug_sessions() {
    let dir = tmpdir();
    let d = dir.path();
    let mut a = ladybug_memory(d, "r-alice", "alice");
    assert_eq!(a.handle.opened.backend(), "ladybug");
    pim_app::init::run_in(&mut a, d, Some("issue"), &Default::default()).unwrap();
    let (v, _) = pim_app::node::run_in(&create_cmd("task", "t1"), &mut a).unwrap();
    assert_eq!(v["app"], "issue");
    let id = v["node"]["id"].as_str().unwrap().to_string();
    let mut b = a.new_session("r-bob", Some("bob".into())).unwrap();
    // b reads a's committed node.
    let (v, _) = pim_app::node::run_in(
        &pim_app::node::NodeCommand::Show(pim_app::node::ShowArgs { id: id.clone() }),
        &mut b,
    )
    .unwrap();
    assert_eq!(v["node"]["props"]["title"], "t1");

    // App errors roll back the whole command.
    let before = events_of(&a).len();
    let e = pim_app::node::run_in(&create_cmd("anything", "x"), &mut b).unwrap_err();
    assert_eq!(e.code(), "appspec_violation");
    let e = a
        .transact(|cx| {
            pim_app::node::run_in(&create_cmd("task", "inside"), cx)?;
            pim_app::node::run_in(&create_cmd("anything", "refused"), cx)?;
            Ok(())
        })
        .unwrap_err();
    assert_eq!(e.code(), "appspec_violation");
    assert!(!a.handle.opened.in_transaction());
    assert_eq!(events_of(&a).len(), before, "nothing from any stage");
    let mut args = std::collections::BTreeMap::new();
    args.insert("id".to_string(), "f".repeat(64));
    let e = pim_app::appcmd::run_command(&mut b, "claim", &args, None).unwrap_err();
    assert_eq!(e.code(), "not_found");
    assert_eq!(events_of(&a).len(), before);

    // Concurrent claims from both sessions: exactly one wins; the loser's
    // check ran on current committed state.
    args.insert("id".to_string(), id.clone());
    let go = Barrier::new(2);
    let (ra, rb) = std::thread::scope(|sc| {
        let (go, args) = (&go, &args);
        let (a, b) = (&mut a, &mut b);
        let ha = sc.spawn(move || {
            go.wait();
            pim_app::appcmd::run_command(a, "claim", args, None)
        });
        let hb = sc.spawn(move || {
            go.wait();
            pim_app::appcmd::run_command(b, "claim", args, None)
        });
        (ha.join().unwrap(), hb.join().unwrap())
    });
    assert_eq!(ra.is_ok() as u8 + rb.is_ok() as u8, 1, "{ra:?} / {rb:?}");
    let loss = ra.as_ref().err().or(rb.as_ref().err()).unwrap();
    assert_eq!(loss.code(), "conflict", "{loss}");
    let evs = events_of(&a);
    let claims: Vec<&Iota> = evs
        .iter()
        .filter(|i| matches!(&i.op, Op::Set { field, .. } if field == "assignee"))
        .collect();
    assert_eq!(claims.len(), 1);
    let winner = if ra.is_ok() { "alice" } else { "bob" };
    assert_eq!(claims[0].by.as_ref().unwrap().as_str(), winner);
    assert_eq!(
        claims[0].replica.as_str(),
        if ra.is_ok() { "r-alice" } else { "r-bob" },
        "the writer session's own replica"
    );
    // Both sessions' replicas and actors are preserved in the journal.
    let replicas: std::collections::BTreeSet<&str> =
        evs.iter().map(|i| i.replica.as_str()).collect();
    assert!(replicas.contains("r-alice"));
    // Stamps are unique (no shared replica clock collision).
    let stamps: std::collections::BTreeSet<_> = evs
        .iter()
        .map(|i| {
            (
                i.ns.as_str().to_string(),
                i.lamport,
                i.replica.as_str().to_string(),
            )
        })
        .collect();
    assert_eq!(stamps.len(), evs.len());
    // A non-Ladybug handle cannot fork sessions.
    let e = match pim_app::Context::in_memory(
        Store::open(MemoryJournal::new(), ReplicaId::new("m")).unwrap(),
        &pim_app::StoreLocator::default(),
        d,
    )
    .unwrap()
    .new_session("x", None)
    {
        Err(e) => e,
        Ok(_) => panic!("expected unsupported"),
    };
    assert_eq!(e.code(), "unsupported");
}
