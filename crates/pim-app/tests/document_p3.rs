//! Plan edn-native-pim P3 (pim-pan.4): operate on a PIM EDN issue plan and
//! continue safely. Covers the `ready-P3` rows of
//! docs/plans/edn-native-pim/fixture-matrix.md (F-01 P3 rows, S-02, O-01,
//! O-03, O-04, O-05–O-08; O-02 and O-09 run real `pim` processes in
//! `crates/pim-cli/tests/doc_cli.rs`) plus instance-format integrity
//! (C11.3), `nonrepresentable_value` (C11.6), definition export, update and
//! the §D surface mapping.

use std::path::{Path, PathBuf};
use std::time::Duration;

use pim_app::document::file::{self, FileOptions};
use pim_app::document::surface;
use pim_app::document::{
    self, AppCatalog, Code, DocumentError, EditOp, Instance, InstantiateOptions, ResumeOptions,
    SetRequest, Validated, export_definition, export_instance, instantiate, resume, update,
};
use pim_core::{Iota, Journal, NodeId, Op};
use pim_document::instance::{self, InstanceHeader, Section};
use serde_json::{Value, json};

const ISSUE_TOML: &str = include_str!("../../../apps/compat/issue.toml");
const ISSUE_HASH: &str = "6756aa8d567d2049980ecea6f36a0fbf49f063c389c4d65b9be31804c86664c5";
const ACTOR: &str = "planner";
const REPLICA: &str = "r-test";
const NS: &str = "storage-plan";
const INSTANCE_ID: &str = "6f1c2b9e-0000-4000-8000-000000000001";
const F01: &str = "valid/issue-plan.edn";
const GOLDEN: &str = "tests/fixtures/s02-instance-issue-plan.edn";

fn fixture(rel: &str) -> Vec<u8> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../pim-document/tests/fixtures")
        .join(rel);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn f01_text() -> String {
    String::from_utf8(fixture(F01)).unwrap()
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

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

/// Every iota of every namespace, `_config` first, in stamp order.
fn all_iotas(i: &Instance) -> Vec<Iota> {
    let j = i.store().journal();
    let mut names = j.namespaces().unwrap();
    names.sort_by_key(|n| n.as_str() != "_config");
    names.iter().flat_map(|n| j.replay(n).unwrap()).collect()
}

fn diag_code(e: &DocumentError) -> Code {
    match e {
        DocumentError::Diagnostics(d) => d[0].code,
        other => panic!("expected diagnostics, got {other:?}"),
    }
}

fn tmpdir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

/// An instance file of F-01 in `dir`.
fn instance_file(dir: &Path) -> PathBuf {
    let out = dir.join("plan.edn");
    file::instantiate_file(
        &fixture(F01),
        &catalog(),
        &opts(),
        &out,
        &FileOptions::default(),
    )
    .unwrap();
    out
}

fn ropts(actor: &str) -> ResumeOptions {
    ResumeOptions::new(actor)
}

// ------------------------------------------------------------ F-01 walk

/// F-01 P3 rows: claim → ready, close → ready, claim+close decide → ready.
#[test]
fn f01_walk_in_memory() {
    let mut inst = load();
    assert_eq!(
        inst.ready_aliases().unwrap(),
        strs(&["choose-engine", "e1", "research"])
    );
    inst.claim("research", None).unwrap();
    assert_eq!(
        inst.ready_aliases().unwrap(),
        strs(&["choose-engine", "e1"])
    );
    let r = inst
        .store()
        .get(&inst.node_id("research").unwrap())
        .unwrap();
    assert_eq!(r.props["status"], "in_progress");
    assert_eq!(r.props["assignee"], ACTOR);

    inst.close("research", None, None).unwrap();
    assert_eq!(
        inst.ready_aliases().unwrap(),
        strs(&["choose-engine", "decide", "e1"])
    );
    inst.claim("decide", None).unwrap();
    inst.close("decide", Some("done"), None).unwrap();
    assert_eq!(
        inst.ready_aliases().unwrap(),
        strs(&["choose-engine", "e1"])
    );

    // Blocked / illegal moves fail and change nothing.
    let before = all_iotas(&inst);
    let e = inst
        .set(
            "e1",
            &SetRequest {
                sets: vec![("status".into(), json!("nonsense"))],
                ..SetRequest::default()
            },
            None,
        )
        .unwrap_err();
    assert_eq!(e.code(), "appspec_violation");
    assert_eq!(all_iotas(&inst), before);
}

/// F-01 P3 row "save → close → reopen": the reopened instance has the same
/// ids, the identical ordered iota list including `at`, the same ready set,
/// and a new writer-session replica; new writes continue above the max
/// lamport.
#[test]
fn f01_save_close_reopen_resumes_the_same_instance() {
    let mut inst = load();
    inst.claim("research", None).unwrap();
    let saved = export_instance(&inst).unwrap();
    let iotas = all_iotas(&inst);
    let aliases = inst.aliases();
    let ready = inst.ready_aliases().unwrap();
    let frontier = inst.frontier();
    drop(inst); // close

    let mut back = resume(&saved, &ropts("worker")).unwrap();
    assert_eq!(all_iotas(&back), iotas, "verbatim, `at` included");
    assert_eq!(back.aliases(), aliases);
    assert_eq!(back.ready_aliases().unwrap(), ready);
    assert_eq!(back.frontier(), frontier);
    assert_eq!(back.instance_id(), INSTANCE_ID);
    assert_eq!(back.namespace(), NS);
    assert_eq!(back.app().hash, ISSUE_HASH);
    assert_eq!(
        back.loaded().definition_id.as_deref(),
        Some("example-research-plan")
    );
    // Byte-identical re-export.
    assert_eq!(export_instance(&back).unwrap(), saved);

    // A new writer session: fresh replica, clock above the max lamport.
    assert_ne!(back.replica(), REPLICA);
    assert!(back.replica().starts_with("pim-doc-"));
    let max = iotas.iter().map(|i| i.lamport).max().unwrap();
    back.close("research", None, None).unwrap();
    let after = all_iotas(&back);
    let new: Vec<&Iota> = after.iter().filter(|i| !iotas.contains(i)).collect();
    assert!(!new.is_empty());
    assert!(new.iter().all(|i| i.lamport > max));
    assert!(new.iter().all(|i| i.replica.as_str() == back.replica()));
    assert_eq!(
        back.ready_aliases().unwrap(),
        strs(&["choose-engine", "decide", "e1"])
    );

    // Two resumes of one document are two writer sessions (C5.4, C10.6).
    let a = resume(&saved, &ropts("a")).unwrap();
    let b = resume(&saved, &ropts("b")).unwrap();
    assert_ne!(a.replica(), b.replica());
}

/// The F-01 walk through instance files (document mode), each step its own
/// lock/resume/export/atomic-replace cycle.
#[test]
fn f01_walk_through_instance_file() {
    let dir = tmpdir();
    let path = instance_file(dir.path());
    let ready = |p: &Path| {
        file::open_instance(p, &ropts("r"))
            .unwrap()
            .ready_aliases()
            .unwrap()
    };
    assert_eq!(ready(&path), strs(&["choose-engine", "e1", "research"]));
    let (_, c) = file::with_instance(&path, &ropts("worker"), &FileOptions::default(), |i| {
        i.claim("research", None)
    })
    .unwrap();
    assert!(c.written);
    assert_ne!(c.frontier, c.previous_frontier);
    assert_eq!(ready(&path), strs(&["choose-engine", "e1"]));
    file::with_instance(&path, &ropts("worker"), &FileOptions::default(), |i| {
        i.close("research", None, None)
    })
    .unwrap();
    assert_eq!(ready(&path), strs(&["choose-engine", "decide", "e1"]));
    for verb in ["claim", "close"] {
        file::with_instance(&path, &ropts("worker"), &FileOptions::default(), |i| {
            if verb == "claim" {
                i.claim("decide", None)
            } else {
                i.close("decide", None, None)
            }
        })
        .unwrap();
    }
    assert_eq!(ready(&path), strs(&["choose-engine", "e1"]));

    // Each session wrote under its own replica; ids never changed.
    let inst = file::open_instance(&path, &ropts("r")).unwrap();
    let replicas: std::collections::BTreeSet<String> = all_iotas(&inst)
        .iter()
        .map(|i| i.replica.to_string())
        .collect();
    assert_eq!(replicas.len(), 5, "{replicas:?}"); // instantiate + 4 sessions
    assert_eq!(inst.loaded().created.len(), 4);

    // A no-op operation writes nothing.
    let before = std::fs::read(&path).unwrap();
    let (_, c) = file::with_instance(&path, &ropts("r"), &FileOptions::default(), |i| {
        i.ready_aliases()
    })
    .unwrap();
    assert!(!c.written);
    assert_eq!(std::fs::read(&path).unwrap(), before);

    // Instantiating over an existing file is refused (C5.4).
    let e = file::instantiate_file(
        &fixture(F01),
        &catalog(),
        &opts(),
        &path,
        &FileOptions::default(),
    )
    .unwrap_err();
    assert_eq!(diag_code(&e), Code::DestinationNotEmpty);
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

// ---------------------------------------------------------------- S-02

/// The S-02 instance: F-01 after claiming `research` (by `worker`), with
/// injected replica, instance id and source; `at` normalized to
/// `1763200000000 + lamport` so the file is reproducible (ids exclude `at`).
fn s02_bytes() -> Vec<u8> {
    let mut inst = load();
    inst.claim("research", Some("worker")).unwrap();
    let raw = export_instance(&inst).unwrap();
    let doc = pim_document::read_instance(&raw).unwrap();
    let sections: Vec<Section> = doc
        .sections
        .into_iter()
        .map(|mut s| {
            for i in &mut s.iotas {
                i.at = 1_763_200_000_000 + i.lamport as i64;
            }
            s
        })
        .collect();
    instance::print_instance(&doc.header, &sections)
        .unwrap()
        .into_bytes()
}

/// S-02: generate and pin the real instance file. `PIM_BLESS=1` rewrites
/// the golden file.
#[test]
fn s02_golden_instance_file() {
    let bytes = s02_bytes();
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN);
    if std::env::var_os("PIM_BLESS").is_some() {
        std::fs::create_dir_all(golden.parent().unwrap()).unwrap();
        std::fs::write(&golden, &bytes).unwrap();
    }
    let pinned = std::fs::read(&golden).expect("golden S-02 file (run with PIM_BLESS=1)");
    assert_eq!(
        String::from_utf8_lossy(&bytes),
        String::from_utf8_lossy(&pinned)
    );

    // Structure (sketch S-02): header, `_config` closure, user journal,
    // trailer; 2 + 13 + 2 = 17 events.
    let doc = pim_document::read_instance(&pinned).unwrap();
    assert_eq!(doc.header.id, INSTANCE_ID);
    assert_eq!(
        doc.header.definition.id.as_deref(),
        Some("example-research-plan")
    );
    assert_eq!(
        doc.header.definition.source.as_deref(),
        Some("issue-plan.edn")
    );
    assert_eq!(
        doc.sections
            .iter()
            .map(|s| (s.ns.as_str(), s.iotas.len()))
            .collect::<Vec<_>>(),
        [("_config", 2), (NS, 15)]
    );
    assert_eq!(doc.event_count(), 17);
    let claim = &doc.sections[1].iotas[13..];
    assert!(
        claim
            .iter()
            .all(|i| i.by.as_ref().map(|b| b.as_str()) == Some("worker"))
    );
    assert_eq!(
        claim
            .iter()
            .map(|i| match &i.op {
                Op::Set { field, value } => (field.clone(), value.clone()),
                o => panic!("{o:?}"),
            })
            .collect::<Vec<_>>(),
        // The claim template's `set` map is applied in key order.
        [
            ("assignee".to_string(), json!("worker")),
            ("status".to_string(), json!("in_progress"))
        ]
    );

    // Resume → export is the identity on the pinned bytes.
    let back = resume(&pinned, &ropts("x")).unwrap();
    assert_eq!(export_instance(&back).unwrap(), pinned);
    assert_eq!(
        Instance::ready_aliases(&mut resume(&pinned, &ropts("x")).unwrap()).unwrap(),
        strs(&["choose-engine", "e1"])
    );
    // Full validation (steps 1–9).
    match document::validate(&pinned, &catalog()).unwrap() {
        Validated::Instance { events, id, .. } => {
            assert_eq!(events, 17);
            assert_eq!(id, INSTANCE_ID);
        }
        v => panic!("{v:?}"),
    }
}

// ---------------------------------------------------------------- O-01

/// O-01: a stale `expected_frontier` is `revision_conflict`; the file is
/// unchanged. The current revision is accepted.
#[test]
fn o01_stale_expected_frontier() {
    let dir = tmpdir();
    let path = instance_file(dir.path());
    let stale = file::open_instance(&path, &ropts("r")).unwrap().frontier();
    file::with_instance(&path, &ropts("a"), &FileOptions::default(), |i| {
        i.claim("research", None)
    })
    .unwrap();
    let before = std::fs::read(&path).unwrap();
    let e = file::with_instance(
        &path,
        &ropts("b"),
        &FileOptions::default().expecting(stale.clone()),
        |i| i.close("research", None, None),
    )
    .unwrap_err();
    assert_eq!(diag_code(&e), Code::RevisionConflict);
    assert_eq!(surface::error_code(&e), "conflict");
    assert_eq!(std::fs::read(&path).unwrap(), before);

    let current = pim_document::read_instance(&before).unwrap().frontier;
    let (_, c) = file::with_instance(
        &path,
        &ropts("a"),
        &FileOptions::default().expecting(current.clone()),
        |i| i.close("research", None, None),
    )
    .unwrap();
    assert_eq!(c.previous_frontier, current);
}

// ---------------------------------------------------------------- O-03

/// O-03: batch {set title on `decide`, status `deferred`→`in_progress`} is
/// `appspec_violation` [`illegal_transition`]; file, clock and journal
/// unchanged.
#[test]
fn o03_invalid_batch_changes_nothing() {
    let dir = tmpdir();
    let path = instance_file(dir.path());
    let deferred = SetRequest {
        sets: vec![("status".into(), json!("deferred"))],
        ..SetRequest::default()
    };
    file::with_instance(&path, &ropts("a"), &FileOptions::default(), |i| {
        i.set("decide", &deferred, None)
    })
    .unwrap();
    let batch = SetRequest {
        sets: vec![
            ("title".into(), json!("Renamed")),
            ("status".into(), json!("in_progress")),
        ],
        ..SetRequest::default()
    };

    // In memory: journal, projection and clock unchanged.
    let mut inst = file::open_instance(&path, &ropts("a")).unwrap();
    let (iotas, lamport) = (all_iotas(&inst), inst.store().clock().lamport());
    let e = inst.set("decide", &batch, None).unwrap_err();
    match &e {
        DocumentError::Core(pim_core::Error::AppSpecViolation { rule, .. }) => {
            assert_eq!(rule, "illegal_transition")
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(all_iotas(&inst), iotas);
    assert_eq!(inst.store().clock().lamport(), lamport);
    let d = inst.store().get(&inst.node_id("decide").unwrap()).unwrap();
    assert_eq!(d.props["title"], "Write the decision record");

    // On the file: bytes unchanged.
    let before = std::fs::read(&path).unwrap();
    let e = file::with_instance(&path, &ropts("a"), &FileOptions::default(), |i| {
        i.set("decide", &batch, None)
    })
    .unwrap_err();
    assert_eq!(e.code(), "appspec_violation");
    assert_eq!(
        surface::error_envelope(&e).code(),
        Some("appspec_violation")
    );
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

// ---------------------------------------------------------------- O-04

const CRASH_ENV: &str = "PIM_P3_CRASH_CHILD";

fn abort_hook(_: &Path) {
    std::process::abort();
}

/// O-04: a writer process killed after the temp write and before the
/// rename leaves the last committed file intact and reloadable; the next
/// writer removes the stale temp file. The crash is a real `abort()` in a
/// child process (this test binary re-executed).
#[test]
fn o04_crash_between_temp_write_and_rename() {
    if let Some(p) = std::env::var_os(CRASH_ENV) {
        let fopts = FileOptions {
            before_rename: Some(abort_hook),
            ..FileOptions::default()
        };
        let _ = file::with_instance(Path::new(&p), &ropts("crasher"), &fopts, |i| {
            i.claim("research", None)
        });
        unreachable!("the hook aborts");
    }
    let dir = tmpdir();
    let path = instance_file(dir.path());
    let before = std::fs::read(&path).unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "o04_crash_between_temp_write_and_rename",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CRASH_ENV, &path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(!status.success(), "the child must have crashed");
    let temps = |d: &Path| -> Vec<String> {
        std::fs::read_dir(d)
            .unwrap()
            .filter_map(|e| e.unwrap().file_name().into_string().ok())
            .filter(|n| n.starts_with(".plan.edn.tmp-"))
            .collect()
    };
    assert_eq!(temps(dir.path()).len(), 1, "the crash left its temp file");
    assert_eq!(std::fs::read(&path).unwrap(), before, "last commit intact");
    let mut inst = file::open_instance(&path, &ropts("r")).unwrap();
    assert_eq!(
        inst.ready_aliases().unwrap(),
        strs(&["choose-engine", "e1", "research"])
    );
    // The next writer cleans the stale temp and commits normally.
    file::with_instance(&path, &ropts("w"), &FileOptions::default(), |i| {
        i.claim("research", None)
    })
    .unwrap();
    assert!(temps(dir.path()).is_empty());
    assert!(dir.path().join("plan.edn.lock").exists());
}

// ---------------------------------------------------------- O-05, O-06

fn write_def(dir: &Path) -> PathBuf {
    let p = dir.join("issue-plan.edn");
    std::fs::write(&p, fixture(F01)).unwrap();
    p
}

fn sha(b: &[u8]) -> String {
    pim_document::source_hash(b)
}

/// O-05: `edit` with a stale source hash is `stale_document`; the source
/// is unchanged.
#[test]
fn o05_edit_with_stale_hash() {
    let dir = tmpdir();
    let p = write_def(dir.path());
    let stale = sha(b"something else");
    let edit = [EditOp::SetProp {
        alias: "decide".into(),
        key: "title".into(),
        value: json!("Write the ADR"),
    }];
    let e =
        file::edit_file(&p, Some(&stale), &catalog(), &edit, &FileOptions::default()).unwrap_err();
    assert_eq!(diag_code(&e), Code::StaleDocument);
    assert_eq!(surface::error_code(&e), "conflict");
    assert_eq!(std::fs::read(&p).unwrap(), fixture(F01));
}

fn semantic_diff(a: &Value, b: &Value, path: String, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let keys: std::collections::BTreeSet<&String> = x.keys().chain(y.keys()).collect();
            for k in keys {
                match (x.get(k), y.get(k)) {
                    (Some(p), Some(q)) => semantic_diff(p, q, format!("{path}.{k}"), out),
                    _ => out.push(format!("{path}.{k}")),
                }
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                semantic_diff(p, q, format!("{path}[{i}]"), out);
            }
        }
        _ if a == b => {}
        _ => out.push(path),
    }
}

fn diff_of(before: &[u8], after: &[u8]) -> Vec<String> {
    let a = pim_document::compile_definition(before, &catalog()).unwrap();
    let b = pim_document::compile_definition(after, &catalog()).unwrap();
    let mut d = Vec::new();
    semantic_diff(&a.semantic, &b.semantic, String::new(), &mut d);
    d
}

/// O-06: `edit` `decide`'s title changes only that string's bytes; comments
/// and layout are preserved; the reparse diff is exactly {decide.title}.
#[test]
fn o06_edit_title_is_localized() {
    let dir = tmpdir();
    let p = write_def(dir.path());
    let src = fixture(F01);
    let edit = [EditOp::SetProp {
        alias: "decide".into(),
        key: "title".into(),
        value: json!("Write the ADR"),
    }];
    let o = file::edit_file(
        &p,
        Some(&sha(&src)),
        &catalog(),
        &edit,
        &FileOptions::default(),
    )
    .unwrap();
    let after = std::fs::read(&p).unwrap();
    assert_eq!(o.text.as_bytes(), after.as_slice());
    let old = "\"Write the decision record\"";
    let new = "\"Write the ADR\"";
    let at = f01_text().find(old).unwrap();
    assert_eq!(o.patches, [(at, at + old.len())]);
    assert_eq!(&after[..at], &src[..at]);
    assert_eq!(&after[at..at + new.len()], new.as_bytes());
    assert_eq!(&after[at + new.len()..], &src[at + old.len()..]);
    assert_eq!(diff_of(&src, &after), [".nodes[1].props.title"]);
    assert_eq!(o.previous_sha256, sha(&src));
    assert_eq!(o.source_sha256, sha(&after));
    assert!(
        String::from_utf8(after)
            .unwrap()
            .contains(";; A Momotron `type: process` step.")
    );
}

/// C8.5 insertion and removal: a new prop on `e1` is one inserted map
/// entry; a prop on a node without a PROPS map inserts one map; an unset
/// removes the entry. Each reparse diff is exactly the intended one, and a
/// reserved key or unknown alias is refused with the file unchanged.
#[test]
fn edit_inserts_and_removes_entries() {
    let dir = tmpdir();
    let p = write_def(dir.path());
    let src = fixture(F01);
    let ins = [EditOp::SetProp {
        alias: "e1".into(),
        key: "owner".into(),
        value: json!({"team": "storage", "size": 3}),
    }];
    file::edit_file(&p, None, &catalog(), &ins, &FileOptions::default()).unwrap();
    let after = std::fs::read(&p).unwrap();
    assert_eq!(diff_of(&src, &after), [".nodes[2].props.owner"]);
    assert!(
        String::from_utf8_lossy(&after)
            .contains("(epic e1 {:title \"Decide\" :owner {:size 3 :team \"storage\"}})")
    );
    let un = [EditOp::UnsetProp {
        alias: "e1".into(),
        key: "owner".into(),
    }];
    file::edit_file(&p, None, &catalog(), &un, &FileOptions::default()).unwrap();
    assert_eq!(std::fs::read(&p).unwrap(), src, "unset restores the bytes");

    for (op, code) in [
        (
            EditOp::SetProp {
                alias: "e1".into(),
                key: "app_hash".into(),
                value: json!("x"),
            },
            Code::ReservedProperty,
        ),
        (
            EditOp::SetProp {
                alias: "nosuch".into(),
                key: "title".into(),
                value: json!("x"),
            },
            Code::UnresolvedReference,
        ),
        (
            EditOp::UnsetProp {
                alias: "e1".into(),
                key: "nosuch".into(),
            },
            Code::BadArgument,
        ),
    ] {
        let e = file::edit_file(&p, None, &catalog(), &[op], &FileOptions::default()).unwrap_err();
        assert_eq!(diag_code(&e), code);
        assert_eq!(std::fs::read(&p).unwrap(), src);
    }

    // A declaration without a PROPS map gets one.
    let bare = f01_text().replace(
        "(label decide \"priority:p1\")",
        "(label decide \"priority:p1\")\n    (node lone :task) ; keep me",
    );
    let out = pim_document::edit_definition(
        bare.as_bytes(),
        None,
        &catalog(),
        &[EditOp::SetProp {
            alias: "lone".into(),
            key: "title".into(),
            value: json!("Lone"),
        }],
    )
    .unwrap();
    assert!(
        out.text
            .contains("(node lone :task {:title \"Lone\"}) ; keep me")
    );
    assert_eq!(
        diff_of(bare.as_bytes(), out.text.as_bytes()),
        [".nodes[3].props.title"]
    );
}

// ---------------------------------------------------------- O-07, O-08

/// O-07: an `update` that changes `decision-input`'s props is
/// `edge_payload_update_unsupported` (#28); nothing is written.
#[test]
fn o07_update_edge_payload_refused() {
    let mut inst = load();
    let before = all_iotas(&inst);
    let changed = f01_text().replace(
        "{:reason \"Decision must cite the research\"}",
        "{:reason \"Changed\"}",
    );
    let e = update(&mut inst, changed.as_str()).unwrap_err();
    assert_eq!(diag_code(&e), Code::EdgePayloadUpdateUnsupported);
    assert_eq!(surface::error_code(&e), "unsupported");
    assert_eq!(all_iotas(&inst), before);
}

/// O-08: an `update` that drops the `e1` declaration (and its membership
/// edges) is `structural_removal_unsupported`; nothing is written.
#[test]
fn o08_update_structural_removal_refused() {
    let mut inst = load();
    let before = all_iotas(&inst);
    let dropped = f01_text()
        .replace("    (epic e1 {:title \"Decide\"})\n", "")
        .replace("    (contains membership-e1 choose-engine e1)\n", "")
        .replace("    (contains membership-research e1 research)\n", "")
        .replace("    (contains membership-decide e1 decide)\n", "");
    let e = update(&mut inst, dropped.as_str()).unwrap_err();
    let DocumentError::Diagnostics(ds) = &e else {
        panic!("{e:?}")
    };
    assert!(
        ds.iter()
            .all(|d| d.code == Code::StructuralRemovalUnsupported)
    );
    let mut aliases: Vec<&str> = ds.iter().filter_map(|d| d.alias.as_deref()).collect();
    aliases.sort();
    assert_eq!(
        aliases,
        [
            "e1",
            "membership-decide",
            "membership-e1",
            "membership-research"
        ]
    );
    assert_eq!(surface::error_code(&e), "unsupported");
    assert_eq!(all_iotas(&inst), before);
}

/// `update` lineage, kind changes and a successful additive revision:
/// new node + edge + changed title, existing ids unchanged, runtime status
/// untouched, recorded definition hashes replaced.
#[test]
fn update_lineage_and_additive_revision() {
    let mut inst = load();
    let other_id = f01_text().replace("\"example-research-plan\"", "\"another-plan\"");
    assert_eq!(
        diag_code(&update(&mut inst, other_id.as_str()).unwrap_err()),
        Code::LineageMismatch
    );
    let kind = f01_text().replace("(epic e1 {", "(issue e1 {");
    assert_eq!(
        diag_code(&update(&mut inst, kind.as_str()).unwrap_err()),
        Code::StructuralRemovalUnsupported
    );

    inst.claim("research", None).unwrap();
    let ids = inst.aliases();
    let revised = f01_text()
        .replace(
            ":title \"Write the decision record\"",
            ":title \"Write the ADR\"",
        )
        .replace(
            "    (label decide \"priority:p1\")\n",
            "    (label decide \"priority:p1\")\n    (issue review {:title \"Review the ADR\"})\n    (depends-on review-needs-decide review decide)\n",
        );
    let r = update(&mut inst, revised.as_str()).unwrap();
    assert_eq!(r.created.len(), 1);
    assert_eq!(r.created[0].0, "review");
    // Graph: create + 1 carrier label + 1 edge + 1 title set; lineage
    // (P3 correction 1): semantic hash, semantic form, source hash Sets on
    // the `_config` binding.
    assert_eq!(r.iotas, 7);
    let after = inst.aliases();
    for (a, v) in &ids.nodes {
        assert_eq!(after.nodes[a], *v, "{a}");
    }
    assert_eq!(after.node("review").unwrap(), r.created[0].1);
    assert!(after.edge("review-needs-decide").is_ok());
    let s = inst.store();
    assert_eq!(
        s.get(&after.node("decide").unwrap()).unwrap().props["title"],
        "Write the ADR"
    );
    let research = s.get(&after.node("research").unwrap()).unwrap();
    assert_eq!(research.props["status"], "in_progress", "status untouched");
    let compiled = pim_document::compile_definition(revised.as_bytes(), &catalog()).unwrap();
    assert_eq!(inst.semantic_hash(), compiled.semantic_hash);

    // Re-applying the same revision is a no-op.
    let again = update(&mut inst, revised.as_str()).unwrap();
    assert_eq!(again.iotas, 0);
}

// ---------------------------------------------- C11.6, C11.3 integrity

/// C11.6: a u64 above `i64::MAX` has no PIM EDN form; export refuses it
/// with `nonrepresentable_value` and a file operation that would export it
/// leaves the file unchanged.
#[test]
fn nonrepresentable_value_refused_on_export() {
    let mut inst = load();
    let req = SetRequest {
        sets: vec![("big".into(), json!(u64::MAX))],
        ..SetRequest::default()
    };
    inst.set("e1", &req, None).unwrap();
    let e = export_instance(&inst).unwrap_err();
    assert_eq!(diag_code(&e), Code::NonrepresentableValue);
    assert_eq!(surface::error_code(&e), "unsupported");

    let dir = tmpdir();
    let path = instance_file(dir.path());
    let before = std::fs::read(&path).unwrap();
    let e = file::with_instance(&path, &ropts("a"), &FileOptions::default(), |i| {
        i.set("e1", &req, None)
    })
    .unwrap_err();
    assert_eq!(diag_code(&e), Code::NonrepresentableValue);
    assert_eq!(std::fs::read(&path).unwrap(), before);

    // i64 extremes and floats survive the round trip exactly.
    let mut inst = load();
    let req = SetRequest {
        sets: vec![
            ("min".into(), json!(i64::MIN)),
            ("f".into(), json!(1.0715660391465826e-75)),
            ("neg0".into(), json!(-0.0)),
            ("tiny".into(), json!(5e-324)),
        ],
        ..SetRequest::default()
    };
    inst.set("e1", &req, None).unwrap();
    let bytes = export_instance(&inst).unwrap();
    let back = resume(&bytes, &ropts("x")).unwrap();
    assert_eq!(all_iotas(&back), all_iotas(&inst));
    assert_eq!(export_instance(&back).unwrap(), bytes);
}

fn s02_text() -> String {
    String::from_utf8(s02_bytes()).unwrap()
}

fn resume_code(text: &str) -> Code {
    diag_code(&resume(text.as_bytes(), &ropts("x")).unwrap_err())
}

fn header_of(doc: &pim_document::InstanceDoc) -> InstanceHeader {
    doc.header.clone()
}

/// C11.3 on resume: truncation and tampering are refused in check order.
#[test]
fn resume_refuses_truncated_and_tampered_documents() {
    let text = s02_text();
    let lines: Vec<&str> = text.lines().collect();
    let n = lines.len();

    // Byte truncation: the innermost unclosed opener, exact code and anchor.
    for (cut, at) in [
        (10, (1, 6)),
        (text.len() / 2, (7, 1030)),
        (text.len() - 3, (24, 3)),
    ] {
        let e = resume(&text.as_bytes()[..cut], &ropts("x")).unwrap_err();
        let DocumentError::Diagnostics(d) = &e else {
            panic!("{e:?}")
        };
        assert_eq!(d[0].code, Code::UnbalancedDelimiter, "cut {cut}");
        assert_eq!(d[0].line_col(), Some(at), "cut {cut}");
    }
    // Last event removed, trailer unchanged → partial_document (O-14 i).
    let mut cut: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    cut.remove(n - 2); // the last event (it also closed its journal)
    cut[n - 3].push(')');
    let t = format!("{}\n", cut.join("\n"));
    assert_eq!(resume_code(&t), Code::PartialDocument);
    // Trailer removed → partial_document (O-14 ii).
    let no_end = format!("{})\n", lines[..n - 1].join("\n"));
    assert_eq!(resume_code(&no_end), Code::PartialDocument);

    // A value changed, digests kept → digest_mismatch (O-12a).
    let t = text.replacen("\"value\" \"in_progress\"", "\"value\" \"closed\"", 1);
    assert_ne!(t, text);
    assert_eq!(resume_code(&t), Code::DigestMismatch);
    // `at` changed: only the trailer covers it.
    let t = text.replacen("\"at\" 1763200000003", "\"at\" 1763200000999", 1);
    assert_ne!(t, text);
    assert_eq!(resume_code(&t), Code::DigestMismatch);
    // An extra field → unknown_event_field (O-15).
    let t = text.replacen("{\"at\"", "{\"x\" 1 \"at\"", 1);
    assert_eq!(resume_code(&t), Code::UnknownEventField);
    // A keyword key → unknown_event_field.
    let t = text.replacen("{\"at\"", "{:at", 1);
    assert_eq!(resume_code(&t), Code::UnknownEventField);
    // Wrong role → role_mismatch; a definition is not resumable.
    assert_eq!(resume_code(&f01_text()), Code::RoleMismatch);
    // The header frontier must match the journal.
    let doc = pim_document::read_instance(text.as_bytes()).unwrap();
    let t = text.replacen(&doc.frontier, &"0".repeat(64), 1);
    assert_eq!(resume_code(&t), Code::DigestMismatch);

    // Forged id with consistent digests → identity_mismatch (O-16).
    let mut sections = doc.sections.clone();
    sections[1].iotas[0].target = NodeId::from_bytes([7; 32]);
    let t = instance::render_instance(&header_of(&doc), &sections, true).unwrap();
    assert_eq!(resume_code(&t), Code::IdentityMismatch);
    // Stamps out of order → invalid_event_order.
    let mut sections = doc.sections.clone();
    sections[1].iotas.swap(0, 1);
    let t = instance::render_instance(&header_of(&doc), &sections, true).unwrap();
    assert_eq!(resume_code(&t), Code::InvalidEventOrder);
    // Event in the wrong section → namespace_mismatch.
    let mut sections = doc.sections.clone();
    let moved = sections[0].iotas.pop().unwrap();
    sections[1].iotas.insert(0, moved);
    let t = instance::render_instance(&header_of(&doc), &sections, true).unwrap();
    assert_eq!(resume_code(&t), Code::NamespaceMismatch);
    // `_config` removed, digests recomputed → incomplete_closure (O-13).
    let sections = vec![doc.sections[1].clone()];
    let t = instance::render_instance(&header_of(&doc), &sections, true).unwrap();
    assert_eq!(resume_code(&t), Code::IncompleteClosure);
    // A set on a node whose create is missing → incomplete_closure.
    let mut sections = doc.sections.clone();
    sections[1].iotas.remove(1); // `decide`'s create
    let t = instance::render_instance(&header_of(&doc), &sections, true).unwrap();
    assert_eq!(resume_code(&t), Code::IncompleteClosure);

    // N-39's header-only instance: missing `:definition`.
    let n39 = String::from_utf8(fixture("invalid/instance-role-to-instantiate.edn")).unwrap();
    assert_eq!(resume_code(&n39), Code::MissingHeaderKey);
}

// ------------------------------------------------- definition export

/// `export_definition` (C5.2): a projection snapshot with no history and
/// no ids; instantiating it yields a **new** instance with the same graph;
/// export is a fixpoint.
#[test]
fn export_definition_instantiates_a_new_instance() {
    let mut inst = load();
    inst.claim("research", None).unwrap();
    let def = export_definition(&inst).unwrap();
    let text = String::from_utf8(def.clone()).unwrap();
    assert!(text.starts_with(
        "(pim {:format :pim/document :version 1 :role :definition :id \"example-research-plan\"}\n"
    ));
    assert!(!text.contains("pim-alias"));
    assert!(!text.contains(&inst.node_id("research").unwrap().to_hex()));
    assert!(text.contains(":status \"in_progress\""));

    let mut fresh = instantiate(&def, &catalog(), &InstantiateOptions::new(ACTOR)).unwrap();
    assert_ne!(fresh.instance_id(), inst.instance_id());
    assert_ne!(
        fresh.node_id("research").unwrap(),
        inst.node_id("research").unwrap()
    );
    assert_eq!(
        fresh.ready_aliases().unwrap(),
        inst.ready_aliases().unwrap()
    );
    assert_eq!(export_definition(&fresh).unwrap(), def, "fixpoint");
    // A definition snapshot is not an instance.
    assert_eq!(
        diag_code(&resume(&def, &ropts("x")).unwrap_err()),
        Code::RoleMismatch
    );
}

// ------------------------------------------------------------- locking

/// C10.1: a held lock makes a writer wait and then fail with
/// `lock_unavailable` (`db_busy` on the surface); the file is unchanged.
#[test]
fn held_lock_is_lock_unavailable() {
    let dir = tmpdir();
    let path = instance_file(dir.path());
    let before = std::fs::read(&path).unwrap();
    let held = file::lock(&path, Duration::from_secs(1)).unwrap();
    let fopts = FileOptions {
        lock_timeout: Duration::from_millis(50),
        ..FileOptions::default()
    };
    let e =
        file::with_instance(&path, &ropts("a"), &fopts, |i| i.claim("research", None)).unwrap_err();
    assert_eq!(diag_code(&e), Code::LockUnavailable);
    assert_eq!(surface::error_code(&e), "db_busy");
    assert_eq!(std::fs::read(&path).unwrap(), before);
    drop(held);
    file::with_instance(&path, &ropts("a"), &fopts, |i| i.claim("research", None)).unwrap();
}

// -------------------------------------------------------------- surface

/// §D: one mapping onto the existing envelope codes, with
/// `details.diagnostics` and `details.document_code`.
#[test]
fn surface_mapping() {
    let cases = [
        (Code::InvalidToken, "invalid_args"),
        (Code::UnknownForm, "invalid_args"),
        (Code::AppRequired, "invalid_args"),
        (Code::AppUnresolved, "not_found"),
        (Code::UnsupportedConstruct, "unsupported"),
        (Code::UnsupportedExtension, "unsupported"),
        (Code::UnsupportedBpmnConstruct, "unsupported"),
        (Code::AppspecViolation, "appspec_violation"),
        (Code::Conflict, "conflict"),
        (Code::RevisionConflict, "conflict"),
        (Code::RestoreConflict, "conflict"),
        (Code::DestinationNotEmpty, "conflict"),
        (Code::StaleDocument, "conflict"),
        (Code::LockUnavailable, "db_busy"),
        (Code::StructuralRemovalUnsupported, "unsupported"),
        (Code::EdgePayloadUpdateUnsupported, "unsupported"),
        (Code::NonrepresentableValue, "unsupported"),
        (Code::LineageMismatch, "invalid_args"),
        (Code::PartialDocument, "invalid_args"),
        (Code::DigestMismatch, "invalid_args"),
    ];
    for (code, env) in cases {
        assert_eq!(surface::envelope_code(code), env, "{code}");
    }
    let e = DocumentError::Diagnostics(vec![
        pim_document::Diagnostic::error(Code::RevisionConflict, None, "stale").with_rule("r"),
    ]);
    let env = surface::error_envelope(&e);
    let v: Value = serde_json::from_str(&env.to_json()).unwrap();
    assert_eq!(v["error"]["code"], "conflict");
    assert_eq!(v["error"]["details"]["document_code"], "revision_conflict");
    assert_eq!(v["error"]["details"]["rule"], "r");
    assert_eq!(
        v["error"]["details"]["diagnostics"][0]["code"],
        "revision_conflict"
    );
    assert_eq!(env.exit_code(), 4);
}

/// `validate` covers every role: a definition compiles, an instance gets
/// steps 1–9. An app-definition is compiled (P5): the S-01 sketch's
/// proposed `(form ...)` declarations are `unsupported_construct`, which
/// the surface maps to `unsupported`.
#[test]
fn validate_every_role() {
    match document::validate(&fixture(F01), &catalog()).unwrap() {
        Validated::Definition { namespace, app, .. } => {
            assert_eq!((namespace.as_str(), app.as_str()), (NS, "issue"))
        }
        v => panic!("{v:?}"),
    }
    let e = document::validate(
        &fixture("sketch/app-definition-issue.sketch.edn"),
        &catalog(),
    )
    .unwrap_err();
    assert_eq!(diag_code(&e), Code::UnsupportedConstruct);
    assert_eq!(surface::error_code(&e), "unsupported");
    let e = document::validate(&fixture("invalid/unknown-form.edn"), &catalog()).unwrap_err();
    assert_eq!(diag_code(&e), Code::UnknownForm);
}

// ------------------------------------------------ P3 correction 1 (F1–F3)

fn revise(f: impl Fn(String) -> String) -> String {
    f(f01_text())
}

fn set_req(k: &str, v: Value) -> SetRequest {
    SetRequest {
        sets: vec![(k.into(), v)],
        ..SetRequest::default()
    }
}

/// F1: runtime changes survive an update with the unchanged definition:
/// nothing is written (`iotas: 0`) and the instance file is unchanged.
#[test]
fn f1_unchanged_definition_writes_nothing_after_runtime_changes() {
    let dir = tmpdir();
    let path = instance_file(dir.path());
    file::with_instance(&path, &ropts("w"), &FileOptions::default(), |i| {
        i.claim("research", None)?;
        i.set("decide", &set_req("title", json!("Runtime title")), None)?;
        i.set(
            "decide",
            &SetRequest {
                rm_labels: vec!["priority:p1".into()],
                ..SetRequest::default()
            },
            None,
        )
    })
    .unwrap();
    let before = std::fs::read(&path).unwrap();
    let ((), c) = file::with_instance(&path, &ropts("u"), &FileOptions::default(), |i| {
        let r = update(i, f01_text().as_str())?;
        assert_eq!(r, document::UpdateReport::default(), "iotas: 0");
        Ok(())
    })
    .unwrap();
    assert!(!c.written);
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let inst = file::open_instance(&path, &ropts("r")).unwrap();
    let d = inst.store().get(&inst.node_id("decide").unwrap()).unwrap();
    assert_eq!(d.props["title"], "Runtime title");
    assert!(
        !d.labels.contains("priority:p1"),
        "a runtime label removal stands"
    );
    let r = inst
        .store()
        .get(&inst.node_id("research").unwrap())
        .unwrap();
    assert_eq!(r.props["status"], "in_progress");
}

/// F1: an author change applies where the live value still equals the
/// previously authored one (props, status through transitions, labels
/// added and removed); the recorded definition advances, so re-applying the
/// same revision is a no-op.
#[test]
fn f1_author_changes_apply() {
    let mut inst = load();
    inst.claim("research", None).unwrap(); // runtime, untouched below
    let revised = revise(|t| {
        t.replace(
            "(epic e1 {:title \"Decide\"})",
            "(epic e1 {:title \"Decide engine\" :status :deferred})",
        )
        .replace(
            "    (label decide \"priority:p1\")\n",
            "    (label e1 \"area:db\")\n",
        )
        .replace(":process \"research\"\n", "")
    });
    let r = update(&mut inst, revised.as_str()).unwrap();
    let s = inst.store();
    let e1 = s.get(&inst.node_id("e1").unwrap()).unwrap();
    assert_eq!(e1.props["title"], "Decide engine");
    assert_eq!(e1.props["status"], "deferred");
    assert!(e1.labels.contains("area:db"));
    let decide = s.get(&inst.node_id("decide").unwrap()).unwrap();
    assert!(
        !decide.labels.contains("priority:p1"),
        "author removal applied"
    );
    let research = s.get(&inst.node_id("research").unwrap()).unwrap();
    // An unset is a `Set null` (as `pim node update --set k=null`).
    assert!(
        research.props.get("process").is_none_or(Value::is_null),
        "author unset applied"
    );
    assert_eq!(
        research.props["status"], "in_progress",
        "runtime status kept"
    );
    // graph: title, status, label add, label remove, unset = 5; lineage 3.
    assert_eq!(r.iotas, 8);
    let rec = pim_document::instance::lineage_record(
        &inst
            .store()
            .journal()
            .replay(&pim_core::Namespace::new("_config"))
            .unwrap(),
    )
    .unwrap()
    .unwrap();
    let compiled = pim_document::compile_definition(revised.as_bytes(), &catalog()).unwrap();
    assert_eq!(rec.semantic.as_ref(), Some(&compiled.semantic));
    assert_eq!(rec.definition.semantic_sha256, compiled.semantic_hash);
    assert_eq!(update(&mut inst, revised.as_str()).unwrap().iotas, 0);
    // The exported header is the journal's view.
    let doc = pim_document::read_instance(&export_instance(&inst).unwrap()).unwrap();
    assert_eq!(
        doc.header.definition.semantic_sha256,
        compiled.semantic_hash
    );
}

/// F1: an author change against a runtime-modified value is
/// `revision_conflict` naming the alias and prop; nothing is written.
#[test]
fn f1_author_change_against_runtime_change_conflicts() {
    let dir = tmpdir();
    let path = instance_file(dir.path());
    file::with_instance(&path, &ropts("w"), &FileOptions::default(), |i| {
        i.set("decide", &set_req("title", json!("Runtime title")), None)
    })
    .unwrap();
    let before = std::fs::read(&path).unwrap();
    let revised = revise(|t| t.replace("\"Write the decision record\"", "\"Author title\""));
    let e = file::with_instance(&path, &ropts("u"), &FileOptions::default(), |i| {
        update(i, revised.as_str())
    })
    .unwrap_err();
    let DocumentError::Diagnostics(d) = &e else {
        panic!("{e:?}")
    };
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].code, Code::RevisionConflict);
    assert_eq!(d[0].alias.as_deref(), Some("decide"));
    assert!(d[0].message.contains("prop `title`"), "{}", d[0].message);
    assert_eq!(surface::error_code(&e), "conflict");
    assert_eq!(std::fs::read(&path).unwrap(), before);

    // In memory: journal and clock unchanged.
    let mut inst = file::open_instance(&path, &ropts("u")).unwrap();
    let (iotas, lamport) = (all_iotas(&inst), inst.store().clock().lamport());
    assert_eq!(
        diag_code(&update(&mut inst, revised.as_str()).unwrap_err()),
        Code::RevisionConflict
    );
    assert_eq!(all_iotas(&inst), iotas);
    assert_eq!(inst.store().clock().lamport(), lamport);
}

/// F1: lineage is journal data. A forged header `:id` or `:definition`
/// (digests otherwise intact) is `digest_mismatch` at step 7, so it can
/// neither change identity nor defeat `lineage_mismatch`.
#[test]
fn f1_forged_header_is_digest_mismatch() {
    let text = s02_text();
    let forged_id = text.replacen(INSTANCE_ID, "6f1c2b9e-0000-4000-8000-00000000ffff", 1);
    assert_eq!(resume_code(&forged_id), Code::DigestMismatch);
    let forged_def = text.replacen(
        ":definition {:id \"example-research-plan\"",
        ":definition {:id \"another-plan\"",
        1,
    );
    assert_ne!(forged_def, text);
    assert_eq!(resume_code(&forged_def), Code::DigestMismatch);
}

/// F2: every name of one instance file shares one lock; an operation
/// through a symlink replaces the target and keeps the link.
#[cfg(unix)]
#[test]
fn f2_symlinked_instance_shares_one_lock() {
    let dir = tmpdir();
    let path = instance_file(dir.path());
    let link = dir.path().join("link.edn");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    assert_eq!(
        file::lock_path(&link).unwrap(),
        file::lock_path(&path).unwrap()
    );
    let held = file::lock(&link, Duration::from_secs(1)).unwrap();
    let fopts = FileOptions {
        lock_timeout: Duration::from_millis(50),
        ..FileOptions::default()
    };
    let e =
        file::with_instance(&path, &ropts("a"), &fopts, |i| i.claim("research", None)).unwrap_err();
    assert_eq!(diag_code(&e), Code::LockUnavailable);
    drop(held);
    file::with_instance(&link, &ropts("a"), &fopts, |i| i.claim("research", None)).unwrap();
    assert!(
        std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    let inst = file::open_instance(&path, &ropts("r")).unwrap();
    let mut inst = inst;
    assert_eq!(
        inst.ready_aliases().unwrap(),
        strs(&["choose-engine", "e1"])
    );
    assert!(!dir.path().join("link.edn.lock").exists());
}

/// F3: a no-op operation on a valid but non-canonical instance file leaves
/// its bytes alone; a real change rewrites it canonically; explicit export
/// is the canonical form.
#[test]
fn f3_noop_keeps_non_canonical_bytes() {
    let dir = tmpdir();
    let path = instance_file(dir.path());
    let canonical = std::fs::read(&path).unwrap();
    let odd = format!(
        ";; hand-annotated copy\n{}",
        String::from_utf8(canonical.clone()).unwrap().replacen(
            "\n  (journal",
            "\n\n  ;; history\n  (journal",
            1
        )
    );
    std::fs::write(&path, &odd).unwrap();
    for op in ["ready", "update", "set-same"] {
        let ((), c) = file::with_instance(&path, &ropts("a"), &FileOptions::default(), |i| {
            match op {
                "ready" => {
                    i.ready_aliases()?;
                }
                "update" => {
                    update(i, f01_text().as_str())?;
                }
                _ => {
                    i.set("e1", &SetRequest::default(), None).unwrap_err();
                }
            }
            Ok(())
        })
        .unwrap();
        assert!(!c.written, "{op}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), odd, "{op}");
    }
    let inst = file::open_instance(&path, &ropts("a")).unwrap();
    assert_eq!(export_instance(&inst).unwrap(), canonical);
    file::with_instance(&path, &ropts("a"), &FileOptions::default(), |i| {
        i.claim("research", None)
    })
    .unwrap();
    let now = std::fs::read(&path).unwrap();
    assert!(!String::from_utf8_lossy(&now).contains(";; history"));
    let inst = file::open_instance(&path, &ropts("a")).unwrap();
    assert_eq!(export_instance(&inst).unwrap(), now);
}
