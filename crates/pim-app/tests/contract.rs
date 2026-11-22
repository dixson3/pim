//! The consumer contract (ADR 0020) at the application layer: attempt
//! identity, the capability manifest, a store bound to process app
//! revision 1, and the read-only offline store.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pim_app::mount::MountArgs;
use pim_app::store::Opened;
use pim_app::{Context, StoreLocator};
use pim_core::{Iota, Journal, MemoryJournal, ReplicaId, Store};
use serde_json::{Value, json};

const ROUNDS: &str = include_str!("../../../docs/tutorial/review-rounds.edn");
const PUBLICATION: &str = include_str!("../../../docs/tutorial/publication.edn");
const PROCESS_V1: &str = include_str!("../../../apps/compat/process.v1.app.edn");
const V1_HASH: &str = "c306a45c2608c781ea54acd690cda8eb15959c9a47af6d18963b09f31d56095e";

struct Fx {
    _dir: tempfile::TempDir,
    root: PathBuf,
    cx: Context,
}

impl Fx {
    fn new(ns: &str) -> Fx {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let locator = StoreLocator {
            namespace: Some(ns.into()),
            actor: Some("w".into()),
            ..StoreLocator::default()
        };
        let store = Store::new(MemoryJournal::new(), ReplicaId::new("r-contract"));
        let cx = Context::in_memory(store, &locator, &root).unwrap();
        Fx {
            _dir: dir,
            root,
            cx,
        }
    }

    fn mount(&mut self, file: &str, text: &str, name: &str) -> Value {
        let p = self.root.join(file);
        std::fs::write(&p, text).unwrap();
        pim_app::mount::run_in(
            &MountArgs {
                file: p,
                name: Some(name.into()),
                by: None,
            },
            &mut self.cx,
        )
        .unwrap()
        .0
    }

    fn run(&mut self, args: &[(&str, &str)]) -> pim_core::Result<Value> {
        let args: BTreeMap<String, String> = args
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        pim_app::appcmd::run_command(&mut self.cx, "run", &args, None).map(|(v, _)| v)
    }

    fn iotas(&self) -> Vec<Iota> {
        let Opened::Memory(s) = &self.cx.handle.opened else {
            panic!("memory store")
        };
        let j = s.journal();
        j.namespaces()
            .unwrap()
            .iter()
            .flat_map(|ns| j.replay(ns).unwrap())
            .collect()
    }
}

fn code(e: pim_core::Error, envelope: &str, prefix: &str) {
    assert_eq!(e.code(), envelope, "{e}");
    assert!(e.to_string().contains(prefix), "{e}");
}

#[test]
fn attempt_identity_acknowledges_replays_and_refuses_conflicts_and_stale_replies() {
    let mut f = Fx::new("reviews");
    f.mount("rounds.edn", ROUNDS, "rv");
    let run = f.run(&[("op", "start"), ("target", "rv#round")]).unwrap()["run"]
        .as_str()
        .unwrap()
        .to_string();
    let occ = format!("{run}:rv#round/review");
    let a1 = f.run(&[("op", "claim"), ("target", &occ)]).unwrap()["attempt"]
        .as_str()
        .unwrap()
        .to_string();

    // A failure, replayed while it is still the latest attempt.
    let failed = f
        .run(&[
            ("op", "fail"),
            ("target", &occ),
            ("attempt", &a1),
            ("reason", "flaky"),
        ])
        .unwrap();
    assert_eq!(failed["replayed"], false);
    let before = f.iotas();
    let again = f
        .run(&[
            ("op", "fail"),
            ("target", &occ),
            ("attempt", &a1),
            ("reason", "flaky"),
        ])
        .unwrap();
    assert_eq!(
        (again["replayed"].clone(), again["ack"].clone()),
        (json!(true), failed["ack"].clone())
    );
    assert_eq!(f.iotas(), before, "a replay writes nothing");
    code(
        f.run(&[
            ("op", "fail"),
            ("target", &occ),
            ("attempt", &a1),
            ("reason", "other"),
        ])
        .unwrap_err(),
        "conflict",
        "result_conflict",
    );

    // A new attempt supersedes the first: replies for it are stale.
    let a2 = f.run(&[("op", "claim"), ("target", &occ)]).unwrap()["attempt"]
        .as_str()
        .unwrap()
        .to_string();
    let outputs = json!({"verdict": "accept"}).to_string();
    for (op, extra) in [
        ("fail", ("reason", "flaky")),
        ("complete", ("outputs", outputs.as_str())),
    ] {
        code(
            f.run(&[("op", op), ("target", &occ), ("attempt", &a1), extra])
                .unwrap_err(),
            "conflict",
            "stale_attempt",
        );
    }
    code(
        f.run(&[
            ("op", "complete"),
            ("target", &occ),
            ("attempt", "ffffffffffff"),
            ("outputs", &outputs),
        ])
        .unwrap_err(),
        "conflict",
        "unknown_attempt",
    );
    let digest = pim_app::process::result_digest(
        "complete",
        &Some(json!({"verdict": "accept"})),
        &None,
        None,
    );
    code(
        f.run(&[
            ("op", "complete"),
            ("target", &occ),
            ("attempt", &a2),
            ("outputs", &outputs),
            ("result-sha256", &"0".repeat(64)),
        ])
        .unwrap_err(),
        "invalid_args",
        "result_digest_mismatch",
    );
    assert_eq!(
        f.iotas().len(),
        before.len() + 3,
        "only the claim of a2 was written"
    );
    let done = f
        .run(&[
            ("op", "complete"),
            ("target", &occ),
            ("attempt", &a2),
            ("outputs", &outputs),
            ("result-sha256", &digest),
        ])
        .unwrap();
    assert_eq!(done["ack"]["result_sha256"], digest.as_str());
    assert_eq!(done["outcome"]["outcome"], "succeeded");
    let before = f.iotas();
    let replay = f
        .run(&[
            ("op", "complete"),
            ("target", &occ),
            ("attempt", &a2),
            ("outputs", &outputs),
        ])
        .unwrap();
    assert_eq!(replay["ack"], done["ack"]);
    assert_eq!(replay["replayed"], true);
    assert_eq!(
        replay["outcome"]["outcome"], "succeeded",
        "the run already completed"
    );
    assert_eq!(f.iotas(), before);
}

#[test]
fn unidentified_submissions_keep_working_and_record_their_digest() {
    let mut f = Fx::new("reviews");
    f.mount("rounds.edn", ROUNDS, "rv");
    let run = f.run(&[("op", "start"), ("target", "rv#round")]).unwrap()["run"]
        .as_str()
        .unwrap()
        .to_string();
    let occ = format!("{run}:rv#round/review");
    let a = f.run(&[("op", "claim"), ("target", &occ)]).unwrap()["attempt"]
        .as_str()
        .unwrap()
        .to_string();
    let outputs = json!({"verdict": "accept"}).to_string();
    let v = f
        .run(&[("op", "complete"), ("target", &occ), ("outputs", &outputs)])
        .unwrap();
    assert_eq!(v["ack"]["attempt"], a.as_str());
    // Legacy: an unidentified repeat is refused as before …
    assert_eq!(
        f.run(&[("op", "complete"), ("target", &occ), ("outputs", &outputs)])
            .unwrap_err()
            .code(),
        "conflict"
    );
    // … and the identified repeat is acknowledged.
    let r = f
        .run(&[
            ("op", "complete"),
            ("target", &occ),
            ("attempt", &a),
            ("outputs", &outputs),
        ])
        .unwrap();
    assert_eq!(r["replayed"], true);
}

#[test]
fn doc_mode_run_complete_replays_with_attempt_identity() {
    use pim_app::document::{AppCatalog, CompleteRequest, InstantiateOptions, instantiate};
    let mut i = instantiate(
        PUBLICATION,
        &AppCatalog::embedded(),
        &InstantiateOptions::new("w").with_replica("r-doc"),
    )
    .unwrap();
    let run = i.run_start("publish", None).unwrap()["run"]
        .as_str()
        .unwrap()
        .to_string();
    let occ = format!("{run}:publish/inspect");
    let a = i.run_claim(&occ, None).unwrap()["attempt"]
        .as_str()
        .unwrap()
        .to_string();
    let req = CompleteRequest {
        outputs: Some(json!({"route": "accept"})),
        attempt: Some(a.clone()),
        ..Default::default()
    };
    let first = i.run_complete(&occ, &req, None).unwrap();
    let frontier = i.frontier();
    let again = i.run_complete(&occ, &req, None).unwrap();
    assert_eq!(again["replayed"], true);
    assert_eq!(again["ack"], first["ack"]);
    assert_eq!(i.frontier(), frontier, "nothing written");
    let other = CompleteRequest {
        outputs: Some(json!({"route": "revise"})),
        attempt: Some(a),
        ..Default::default()
    };
    let e = i.run_complete(&occ, &other, None).unwrap_err();
    assert!(e.to_string().contains("result_conflict"), "{e}");
}

/// A store whose process namespace is bound to process app revision 1
/// (hash c306a45c…) keeps working: mounts resolve to the bound revision and
/// runs, invocations and attempt identity work; a document pinned to
/// revision 1 compiles against the embedded catalog.
#[test]
fn a_store_bound_to_process_revision_one_still_works() {
    let mut f = Fx::new("reviews");
    std::fs::write(f.root.join("process-v1.app.edn"), PROCESS_V1).unwrap();
    let root = f.root.clone();
    let v = pim_app::init::run_in(
        &mut f.cx,
        &root,
        Some("file:process-v1.app.edn"),
        &Default::default(),
    )
    .unwrap()
    .0;
    assert_eq!(
        v["hash"]
            .as_str()
            .unwrap_or(v["app"]["hash"].as_str().unwrap_or_default()),
        V1_HASH,
        "{v}"
    );
    let m = f.mount("rounds.edn", ROUNDS, "rv");
    assert_eq!(
        m["app_hash"], V1_HASH,
        "an unpinned definition resolves to the bound revision"
    );
    let run = f.run(&[("op", "start"), ("target", "rv#round")]).unwrap()["run"]
        .as_str()
        .unwrap()
        .to_string();
    let occ = format!("{run}:rv#round/review");
    let a = f.run(&[("op", "claim"), ("target", &occ)]).unwrap()["attempt"]
        .as_str()
        .unwrap()
        .to_string();
    let outputs = json!({"verdict": "accept"}).to_string();
    let v = f
        .run(&[
            ("op", "complete"),
            ("target", &occ),
            ("attempt", &a),
            ("outputs", &outputs),
        ])
        .unwrap();
    assert_eq!(v["outcome"]["outcome"], "succeeded");

    let pinned = PUBLICATION.replace(
        "{:app process}",
        &format!("{{:app process :app_hash \"{V1_HASH}\"}}"),
    );
    let c =
        pim_document::compile_definition(pinned.as_bytes(), &pim_document::AppCatalog::embedded())
            .unwrap();
    assert_eq!(c.definition.app.hash, V1_HASH);
}

#[test]
fn the_manifest_is_versioned_and_requirements_are_checked() {
    let m = pim_app::capabilities::manifest();
    assert_eq!(m["format"], "pim-capabilities");
    assert_eq!(m["contract"]["version"], 2);
    assert_eq!(m["contract"]["compatible"], json!([2]));
    assert_eq!(m, pim_app::capabilities::manifest(), "deterministic");
    // `invoke` and `guarded_close` are version 2: the sealed plan pin and
    // invocation attempts (ADR 0016, 0019).
    for (cap, v) in [
        ("graph_mount", 1),
        ("invoke", 2),
        ("run_outcomes", 1),
        ("run_cancel", 1),
        ("repeat_rounds", 1),
        ("guarded_close", 2),
        ("attempt_identity", 1),
        ("export_restore", 1),
        ("offline_inspection", 1),
    ] {
        assert_eq!(m["capabilities"][cap]["version"], v, "{cap}");
    }
    assert!(m["build"]["source_dirty"].is_boolean());
    assert!(
        pim_app::capabilities::check(None, &["invoke@2".into(), "guarded_close@2".into()]).is_ok()
    );
    assert_eq!(m["apps"]["process"]["historical"], json!([V1_HASH]));
    // Contract 2 is served; contract 1 is refused (ADR 0020 lists what
    // contract 2 removed).
    assert!(pim_app::capabilities::check(Some(2), &["guarded_close@1".into()]).is_ok());
    let e = pim_app::capabilities::check(Some(1), &[]).unwrap_err();
    assert!(e.to_string().contains("contract version 1"), "{e}");
    code(e, "unsupported", "contract_unsupported");
    let e = pim_app::capabilities::check(Some(3), &[]).unwrap_err();
    code(e, "unsupported", "contract_unsupported");
    let e = pim_app::capabilities::check(Some(2), &["nope".into(), "invoke@9".into()]).unwrap_err();
    code(e, "unsupported", "contract_unsupported");
}

#[test]
fn a_missing_offline_source_is_refused() {
    // Offline answers, read-only refusal, exports and stopped stores are
    // exercised end to end in crates/pim-cli/tests/parity_cli.rs.
    let dir = tempfile::tempdir().unwrap();
    let bad = pim_app::graph::offline_store(&dir.path().join("missing.edn"));
    assert!(bad.is_err());
    let locator = StoreLocator {
        store: Some(format!(
            "offline:{}",
            Path::new("/nonexistent/x.edn").display()
        )),
        ..StoreLocator::default()
    };
    let e = match pim_app::open(&locator, dir.path(), pim_app::OpenMode::Existing) {
        Ok(_) => panic!("a missing export cannot open"),
        Err(e) => e,
    };
    assert_ne!(e.code(), "internal_error", "{e}");
}
