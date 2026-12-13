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

/// The `details` of the CLI envelope for `e`.
fn details(e: &pim_core::Error) -> Value {
    serde_json::to_value(pim_app::envelope::Envelope::from_error(e)).unwrap()["error"]["details"]
        .clone()
}

/// A refusal outside the attempt contract whose message names a reason:
/// no tag, empty `details`.
fn prefixed(e: pim_core::Error, envelope: &str, prefix: &str) {
    assert!(e.to_string().contains(prefix), "{e}");
    untyped(e, envelope);
}

/// A refusal under the attempt contract: the generic envelope code, the
/// message prefix as before, and the same reason in `details.contract_code`.
fn code(e: pim_core::Error, envelope: &str, prefix: &str) {
    assert_eq!(e.code(), envelope, "{e}");
    assert!(e.to_string().contains(prefix), "{e}");
    assert_eq!(e.contract_code(), Some(prefix), "{e}");
    assert_eq!(details(&e), json!({"contract_code": prefix}), "{e}");
}

/// A `not_running` refusal: a plain `conflict` whose message has no
/// contract prefix; only `details` names the reason.
fn not_running(e: pim_core::Error) {
    assert_eq!((e.code(), e.exit_code()), ("conflict", 4), "{e}");
    assert!(!e.to_string().contains("not_running"), "{e}");
    assert_eq!(details(&e), json!({"contract_code": "not_running"}), "{e}");
}

/// An error outside the attempt contract: no tag, empty `details`.
fn untyped(e: pim_core::Error, envelope: &str) {
    assert_eq!(e.code(), envelope, "{e}");
    assert_eq!(e.contract_code(), None, "{e}");
    assert_eq!(details(&e), json!({}), "{e}");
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
    let e = f
        .run(&[("op", "complete"), ("target", &occ), ("outputs", &outputs)])
        .unwrap_err();
    assert_eq!(
        e.to_string(),
        format!("conflict: run {run} is completed"),
        "the message is unchanged"
    );
    not_running(e);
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

/// `complete` and `fail` on a run that ended or an occurrence without a
/// running attempt are refused `not_running`, identified or not. The guard
/// is shared with other operations, whose refusals stay untyped, as do
/// errors outside the attempt contract.
#[test]
fn submissions_with_nothing_running_are_typed_and_other_refusals_are_not() {
    let mut f = Fx::new("reviews");
    f.mount("rounds.edn", ROUNDS, "rv");
    let run = f.run(&[("op", "start"), ("target", "rv#round")]).unwrap()["run"]
        .as_str()
        .unwrap()
        .to_string();
    let occ = format!("{run}:rv#round/review");
    let outputs = json!({"verdict": "accept"}).to_string();

    // Never claimed: nothing is running on the occurrence.
    let before = f.iotas();
    for args in [
        vec![("op", "complete"), ("target", &occ), ("outputs", &outputs)],
        vec![("op", "fail"), ("target", &occ), ("reason", "flaky")],
    ] {
        let e = f.run(&args).unwrap_err();
        assert!(
            e.to_string().contains("not running (claim it first)"),
            "{e}"
        );
        not_running(e);
    }
    // The same guard refuses `exhaust`, which submits no result: untyped.
    let e = {
        let ctx = f.cx.user().unwrap();
        let Opened::Memory(s) = &mut *ctx.opened else {
            panic!("memory store")
        };
        pim_app::process::exhaust(s, &ctx.info, &occ, "rounds exhausted", None).unwrap_err()
    };
    assert!(
        e.to_string().contains("not running (claim it first)"),
        "{e}"
    );
    untyped(e, "conflict");
    // Errors outside the contract keep their code and empty details.
    untyped(
        f.run(&[("op", "complete"), ("target", &"0".repeat(64))])
            .unwrap_err(),
        "not_found",
    );
    untyped(
        f.run(&[("op", "complete"), ("target", &occ), ("outputs", "[1]")])
            .unwrap_err(),
        "invalid_args",
    );
    assert_eq!(f.iotas(), before, "a refusal writes nothing");

    // A cancelled run: the attempt was settled without a submitted result,
    // so the identified reply is stale and the unidentified one finds
    // nothing running. A second cancel is refused untyped.
    let a = f.run(&[("op", "claim"), ("target", &occ)]).unwrap()["attempt"]
        .as_str()
        .unwrap()
        .to_string();
    untyped(
        f.run(&[("op", "claim"), ("target", &occ)]).unwrap_err(),
        "conflict",
    );
    f.run(&[("op", "cancel"), ("target", &run)]).unwrap();
    let before = f.iotas();
    code(
        f.run(&[
            ("op", "complete"),
            ("target", &occ),
            ("attempt", &a),
            ("outputs", &outputs),
        ])
        .unwrap_err(),
        "conflict",
        "stale_attempt",
    );
    not_running(
        f.run(&[("op", "fail"), ("target", &occ), ("reason", "late")])
            .unwrap_err(),
    );
    untyped(
        f.run(&[("op", "cancel"), ("target", &run)]).unwrap_err(),
        "conflict",
    );
    assert_eq!(f.iotas(), before, "a refusal writes nothing");
}

/// A document run reports the same reasons: `pim doc` keeps its
/// `document_code` and `diagnostics` on a conflict and adds
/// `contract_code`; an `invalid_args` refusal carries the code alone.
#[test]
fn doc_mode_refusals_carry_the_contract_code_beside_document_details() {
    use pim_app::document::{
        AppCatalog, CompleteRequest, DocumentError, InstantiateOptions, instantiate, surface,
    };
    let env = |e: &DocumentError| serde_json::to_value(surface::error_envelope(e)).unwrap();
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
    let accept = |attempt: Option<&str>, digest: Option<&str>| CompleteRequest {
        outputs: Some(json!({"route": "accept"})),
        attempt: attempt.map(str::to_string),
        result_sha256: digest.map(str::to_string),
        ..Default::default()
    };

    // Nothing claimed yet.
    let frontier = i.frontier();
    for e in [
        i.run_complete(&occ, &accept(None, None), None).unwrap_err(),
        i.run_fail(&occ, Some("flaky"), None, None).unwrap_err(),
    ] {
        let v = env(&e);
        assert_eq!(v["error"]["code"], "conflict", "{v}");
        assert_eq!(v["error"]["details"]["contract_code"], "not_running");
        assert_eq!(v["error"]["details"]["document_code"], "conflict");
        assert_eq!(
            v["error"]["details"]["diagnostics"][0]["message"],
            v["error"]["message"]
        );
    }
    // A claim on a pending occurrence is the only way in; a second claim
    // is an ordinary conflict with the document details alone.
    let a = i.run_claim(&occ, None).unwrap()["attempt"]
        .as_str()
        .unwrap()
        .to_string();
    let v = env(&i.run_claim(&occ, None).unwrap_err());
    assert_eq!(v["error"]["details"]["document_code"], "conflict");
    assert!(v["error"]["details"].get("contract_code").is_none(), "{v}");

    let v = env(&i
        .run_complete(&occ, &accept(Some("ffffffffffff"), None), None)
        .unwrap_err());
    assert_eq!(v["error"]["code"], "conflict");
    assert_eq!(v["error"]["details"]["contract_code"], "unknown_attempt");
    assert_eq!(v["error"]["details"]["document_code"], "conflict");
    let frontier_claimed = i.frontier();
    assert_ne!(frontier, frontier_claimed, "only the claim was written");
    for e in [
        i.run_complete(&occ, &accept(Some(&a), Some(&"0".repeat(64))), None)
            .unwrap_err(),
        i.run_fail_identified(&occ, Some("flaky"), Some(&a), Some(&"0".repeat(64)), None)
            .unwrap_err(),
    ] {
        let v = env(&e);
        assert_eq!(v["error"]["code"], "invalid_args", "{v}");
        assert_eq!(
            v["error"]["details"],
            json!({"contract_code": "result_digest_mismatch"})
        );
    }
    assert_eq!(i.frontier(), frontier_claimed, "a refusal writes nothing");

    // The attempt is still open: the corrected submission is recorded,
    // and a different result for it is then a `result_conflict`.
    let digest =
        pim_app::process::result_digest("complete", &Some(json!({"route": "accept"})), &None, None);
    let done = i
        .run_complete(&occ, &accept(Some(&a), Some(&digest)), None)
        .unwrap();
    assert_eq!(done["ack"]["result_sha256"], digest.as_str());
    let v = env(&i
        .run_fail(&occ, Some("too late"), Some(&a), None)
        .unwrap_err());
    assert_eq!(v["error"]["code"], "conflict");
    assert_eq!(v["error"]["details"]["contract_code"], "result_conflict");
    assert_eq!(v["error"]["details"]["document_code"], "conflict");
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
    assert_eq!(m["contract"]["version"], 3);
    assert_eq!(m["contract"]["compatible"], json!([3]));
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
        ("attempt_identity", 2),
        ("export_restore", 1),
        ("offline_inspection", 1),
    ] {
        assert_eq!(m["capabilities"][cap]["version"], v, "{cap}");
    }
    // `attempt_identity` 2 names the reasons carried in
    // `details.contract_code`; a consumer pinned to version 1 is served.
    assert_eq!(
        m["capabilities"]["attempt_identity"]["contract_codes"],
        json!([
            "result_conflict",
            "stale_attempt",
            "unknown_attempt",
            "result_digest_mismatch",
            "output_contract_violation",
            "not_running"
        ])
    );
    assert!(
        pim_app::capabilities::check(None, &["attempt_identity@1".into()]).is_ok()
            && pim_app::capabilities::check(None, &["attempt_identity@2".into()]).is_ok()
    );
    assert!(m["build"]["source_dirty"].is_boolean());
    // The build without the engine is asserted in tests/no_engine.rs.
    #[cfg(feature = "ladybug")]
    assert_eq!(m["build"]["features"], json!({"ladybug": true}));
    assert!(
        pim_app::capabilities::check(None, &["invoke@2".into(), "guarded_close@2".into()]).is_ok()
    );
    assert_eq!(m["apps"]["process"]["historical"], json!([V1_HASH]));
    // Contract 3 changes the default backend for unqualified opens.
    assert!(pim_app::capabilities::check(Some(3), &["guarded_close@1".into()]).is_ok());
    let e = pim_app::capabilities::check(Some(1), &[]).unwrap_err();
    assert!(e.to_string().contains("contract version 1"), "{e}");
    prefixed(e, "unsupported", "contract_unsupported");
    let e = pim_app::capabilities::check(Some(2), &[]).unwrap_err();
    prefixed(e, "unsupported", "contract_unsupported");
    let e = pim_app::capabilities::check(Some(3), &["nope".into(), "invoke@9".into()]).unwrap_err();
    prefixed(e, "unsupported", "contract_unsupported");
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
