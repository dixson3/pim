//! Journal-authority document surfaces (plan `ladybugdb-journal-authority`,
//! node `documents-bindings`).
//!
//! Distinct contracts, each checked against an independent oracle rather
//! than the recovered store's own self-consistency:
//!
//! * **Frozen EDN documents** (`freeze` / `restore` / `with_frozen`): a new
//!   frozen store is a journal-authority store; its events become **one**
//!   atomic `Import` command of the Git command journal and are never
//!   re-stamped. Oracle: the source instance's own in-memory journal.
//! * **Event export/import** carries original events only; it does not
//!   promise request-deduplication history.
//! * **Full authority backup/restore** preserves the complete command chain
//!   (command boundaries, request identities, frozen results, root ids).
//!   Oracle: the history captured from the source before the backup, and
//!   exact-retry behaviour of a request committed before the backup.
//! * No-clobber, tamper/foreign refusal with nothing published, retired
//!   native-authoritative stores refused unchanged.
//! * Structured outcomes reach the application envelope: typed
//!   `committed_pending` / `authority_outcome_unknown` / `not_current`
//!   details and the success envelope's durable `command` receipt.
//!
//! MIT, James Dixson.

// Every test here runs on a LadybugDB store or its owner.
#![cfg(feature = "ladybug")]

use std::path::{Path, PathBuf};

use pim_app::document::frozen::{self, FrozenOptions, RestoreStatus};
use pim_app::document::{
    AppCatalog, Instance, InstantiateOptions, ResumeOptions, export_instance, instantiate,
};
use pim_app::envelope::{Envelope, error_details};
use pim_app::store::Opened;
use pim_app::{Context, node};
use pim_core::authority::{CommandKind, CommandOutcome, HeadId};
use pim_core::{Iota, Journal, Mutation, Namespace, Props, ReplicaId, Transactional};
use pim_ladybug::{AuthorityBackup, EngineConfig, LadybugStore, RequestOutcome, RequestStatus};
use serde_json::json;

const ISSUE_TOML: &str = include_str!("../../../apps/compat/issue.toml");
const F01: &str = "valid/issue-plan.edn";

fn fixture(rel: &str) -> Vec<u8> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../pim-document/tests/fixtures")
        .join(rel);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn load() -> Instance {
    let catalog = AppCatalog::new().with(ISSUE_TOML.as_bytes()).unwrap();
    let opts = InstantiateOptions::new("planner")
        .with_replica("r-test")
        .with_instance_id("6f1c2b9e-0000-4000-8000-000000000002")
        .with_source("issue-plan.edn");
    instantiate(&fixture(F01), &catalog, &opts).unwrap()
}

fn claimed() -> Instance {
    let mut i = load();
    i.claim("research", None).unwrap();
    i
}

/// Private owner runtime/state directories for this test binary.
fn owner_env() {
    static DIRS: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    DIRS.get_or_init(|| {
        use std::os::unix::fs::DirBuilderExt;
        let base = PathBuf::from(format!(
            "/tmp/pim-jdoc-{}",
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
        // SAFETY: once, before any test of this binary reads these.
        unsafe {
            std::env::set_var("PIM_OWNER_RUNTIME_DIR", &rt);
            std::env::set_var("PIM_OWNER_STATE_DIR", &st);
        }
    });
}

fn tmpdir() -> tempfile::TempDir {
    owner_env();
    tempfile::tempdir().unwrap()
}

fn engine() -> EngineConfig {
    EngineConfig::default()
}

/// Every iota of a journal, `_config` first, in stamp order (the oracle
/// ordering used for instance comparison).
fn iotas_of(j: &impl Journal) -> Vec<Iota> {
    let mut names = j.namespaces().unwrap();
    names.sort_by_key(|n| (n.as_str() != "_config", n.as_str().to_string()));
    names.iter().flat_map(|n| j.replay(n).unwrap()).collect()
}

fn sorted(mut v: Vec<Iota>) -> Vec<Iota> {
    v.sort_by(|a, b| {
        (a.ns.as_str(), a.lamport, a.replica.as_str()).cmp(&(
            b.ns.as_str(),
            b.lamport,
            b.replica.as_str(),
        ))
    });
    v
}

/// Staging leftovers next to a store.
fn staging_names(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().ok())
        .filter(|n| n.contains(".pim-staging-"))
        .collect()
}

/// Byte snapshot of a directory tree.
fn snapshot(root: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(base: &Path, p: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        let meta = std::fs::symlink_metadata(p).unwrap();
        if meta.is_dir() {
            let mut es: Vec<_> = std::fs::read_dir(p)
                .unwrap()
                .map(|e| e.unwrap().path())
                .collect();
            es.sort();
            for e in es {
                walk(base, &e, out);
            }
        } else {
            let rel = p.strip_prefix(base).unwrap().display().to_string();
            out.push((rel, std::fs::read(p).unwrap()));
        }
    }
    let mut out = Vec::new();
    if std::fs::symlink_metadata(root).is_ok() {
        walk(root, root, &mut out);
    }
    out
}

fn ns(s: &str) -> Namespace {
    Namespace::new(s)
}

fn create(title: &str) -> Vec<Mutation> {
    vec![Mutation::create(
        "issue",
        Props::from([("title".into(), json!(title))]),
    )]
}

// ---- frozen EDN documents ---------------------------------------------------

/// A freeze creates a journal-authority store whose history is genesis plus
/// exactly one `Import` command holding exactly the instance's original
/// events (never re-stamped), materialized natively at the journal head.
#[test]
fn freeze_publishes_one_import_command_with_the_instance_events() {
    let dir = tmpdir();
    let db = dir.path().join("plan.db");
    let inst = claimed();
    let oracle = sorted(iotas_of(inst.store().journal()));
    let doc = export_instance(&inst).unwrap();

    let r = frozen::freeze(&inst, &db).unwrap();
    assert_eq!(r.status, RestoreStatus::Restored);
    assert!(LadybugStore::is_journal_store(&db));
    assert!(
        !db.join(pim_ladybug::envelope::ENVELOPE_FILE).exists(),
        "no native envelope at the store root"
    );
    assert!(staging_names(dir.path()).is_empty(), "no staging left");

    let history = LadybugStore::journal_history_at(&db).unwrap();
    assert_eq!(history.len(), 2, "genesis + one import command");
    assert_eq!(history[0].1.kind, CommandKind::Genesis);
    assert!(
        matches!(history[1].1.kind, CommandKind::Import { .. }),
        "{:?}",
        history[1].1.kind
    );
    let imported: Vec<Iota> = history[1].1.events.iter().map(|e| e.iota.clone()).collect();
    assert_eq!(sorted(imported), oracle, "exact original events");

    // The derived graph is materialized at the authority head.
    let store = LadybugStore::open_journal(&db, &engine()).unwrap();
    assert_eq!(store.applied_head().unwrap(), history[1].0);
    assert!(store.verify().unwrap().mismatched.is_empty());
    drop(store);

    // The frozen export is byte-identical to the document.
    assert_eq!(frozen::export_frozen(&db).unwrap(), doc);
    // Idempotent restore publishes nothing.
    assert_eq!(
        frozen::restore(&doc, &db).unwrap().status,
        RestoreStatus::AlreadyRestored
    );
    assert_eq!(LadybugStore::journal_history_at(&db).unwrap(), history);
}

/// A frozen write appends exactly one command holding exactly the new
/// original events; every earlier root is unchanged.
#[test]
fn frozen_write_appends_one_command_and_keeps_earlier_roots() {
    let dir = tmpdir();
    let db = dir.path().join("plan.db");
    frozen::freeze(&claimed(), &db).unwrap();
    let before = LadybugStore::journal_history_at(&db).unwrap();

    // Oracle: the same operation on a private memory instance.
    let mut reference = claimed();
    let old = iotas_of(reference.store().journal()).len();
    reference.close("research", Some("done"), None).unwrap();
    let all = iotas_of(reference.store().journal());
    assert!(all.len() > old);

    frozen::with_frozen(
        &db,
        &ResumeOptions::new("w"),
        &FrozenOptions::default(),
        |i| i.close("research", Some("done"), None),
    )
    .unwrap();
    let after = LadybugStore::journal_history_at(&db).unwrap();
    assert_eq!(after.len(), before.len() + 1, "one more command");
    assert_eq!(&after[..before.len()], &before[..], "prefix unchanged");
    let new = &after[before.len()].1;
    assert!(matches!(new.kind, CommandKind::Import { .. }));
    assert_eq!(new.events.len(), all.len() - old, "exactly the new events");
    for e in &new.events {
        assert_eq!(e.iota.ns.as_str(), "storage-plan");
    }
    let store = LadybugStore::open_journal(&db, &engine()).unwrap();
    assert_eq!(store.applied_head().unwrap(), after.last().unwrap().0);
}

/// A failure before publication leaves the destination absent and removes
/// the private staging store.
#[test]
fn failed_restore_into_absent_path_publishes_nothing() {
    let dir = tmpdir();
    let db = dir.path().join("plan.db");
    let doc = export_instance(&claimed()).unwrap();
    let e = frozen::restore_with(&doc, &db, || {
        Err(pim_core::Error::Internal("injected".into()))
    });
    assert!(e.is_err());
    assert!(std::fs::symlink_metadata(&db).is_err(), "path stays absent");
    assert!(staging_names(dir.path()).is_empty(), "staging removed");
    // A missing parent directory is never created.
    let nested = dir.path().join("no/such/plan.db");
    assert!(frozen::restore(&doc, &nested).is_err());
    assert!(!dir.path().join("no").exists());
}

/// A directory in the retired native-authoritative layout (`pim-store.json`
/// with format `pim-ladybug-store`, database at the store root, no command
/// journal) is refused with `unsupported` and left byte-for-byte unchanged.
#[test]
fn a_retired_native_authoritative_store_is_refused_unchanged() {
    let dir = tmpdir();
    let db = dir.path().join("legacy.db");
    std::fs::create_dir(&db).unwrap();
    std::fs::write(
        db.join("pim-store.json"),
        br#"{"format": "pim-ladybug-store", "envelope_version": 1, "schema_version": 1}"#,
    )
    .unwrap();
    std::fs::write(db.join("graph.lbug"), vec![0x5a; 8192]).unwrap();
    let before = snapshot(&db);
    let inst = claimed();
    let doc = export_instance(&inst).unwrap();
    let refused = |e: pim_app::document::DocumentError| {
        assert_eq!(
            pim_app::document::surface::error_code(&e),
            "unsupported",
            "{e}"
        );
        let m = e.to_string();
        assert!(
            m.contains("pim-ladybug-store") && m.contains("retired"),
            "{m}"
        );
    };
    refused(frozen::restore(&doc, &db).unwrap_err());
    refused(frozen::export_frozen(&db).unwrap_err());
    assert!(!LadybugStore::is_journal_store(&db));
    assert!(LadybugStore::journal_history_at(&db).is_err());
    assert!(LadybugStore::backup_authority_at(&db).is_err());
    let e = pim_app::graph::offline_events(&db).unwrap_err();
    assert_eq!(e.code(), "unsupported", "{e}");
    assert_eq!(snapshot(&db), before);
}

// ---- full authority backup vs event export ----------------------------------

/// Build a journal store with keyed, unkeyed, cross-namespace and
/// receipt-only commands. Returns the request outcome of `req-1`.
fn populated(path: &Path) -> serde_json::Value {
    let store = LadybugStore::create_journal(path, &engine()).unwrap();
    let mut s = store.session(ReplicaId::new("w1")).unwrap();
    let first = s
        .run_request("req-1", "digest-1", |s| {
            let id = s.apply(&ns("work"), create("keyed"))?.created[0];
            Ok(json!({"created": id.to_hex()}))
        })
        .unwrap();
    let RequestOutcome::Committed { outcome, .. } = first else {
        panic!("req-1 commits")
    };
    // Unkeyed, two namespaces, one command.
    s.begin().unwrap();
    s.apply(&ns("work"), create("a")).unwrap();
    s.apply(&ns("other"), create("b")).unwrap();
    assert!(matches!(
        s.commit_command(None).unwrap(),
        Some(CommandOutcome::CommittedApplied { .. })
    ));
    // Keyed, zero events: a receipt-only command.
    s.begin().unwrap();
    assert!(matches!(
        s.commit_command(Some(("req-empty", "digest-e", &json!({"noop": true}))))
            .unwrap(),
        Some(CommandOutcome::CommittedApplied { .. })
    ));
    outcome
}

/// A full authority backup restores the exact command chain (same root
/// ids, boundaries, request identities and frozen results) and keeps
/// request deduplication; an event export restores the events only.
#[test]
fn authority_backup_restores_the_exact_chain_and_request_history() {
    let dir = tmpdir();
    let src = dir.path().join("src");
    let outcome1 = populated(&src);
    // Oracle captured from the source before the backup.
    let history = LadybugStore::journal_history_at(&src).unwrap();
    assert_eq!(history.len(), 4, "genesis + 3 commands");
    let events: Vec<Iota> = history
        .iter()
        .flat_map(|(_, e)| e.events.iter().map(|x| x.iota.clone()))
        .collect();

    let backup = LadybugStore::backup_authority_at(&src).unwrap();
    backup.check().unwrap();
    // The backup document round-trips through its file form.
    let text = serde_json::to_vec(&backup).unwrap();
    let backup: AuthorityBackup = serde_json::from_slice(&text).unwrap();

    let dst = dir.path().join("dst");
    let r = LadybugStore::restore_authority(&backup, &dst, &engine()).unwrap();
    assert_eq!(r.commands, 3);
    assert_eq!(r.head, history.last().unwrap().0);
    assert!(staging_names(dir.path()).is_empty());
    let restored = LadybugStore::journal_history_at(&dst).unwrap();
    assert_eq!(restored, history, "identical roots and envelopes");

    // Native graph materialized at the restored head and verified.
    let store = LadybugStore::open_journal(&dst, &engine()).unwrap();
    assert_eq!(store.applied_head().unwrap(), r.head);
    assert!(store.verify().unwrap().mismatched.is_empty());
    assert_eq!(
        sorted(store.native_events().unwrap()),
        sorted(events.clone())
    );

    // Request history survives: exact retry replays without executing,
    // a different digest conflicts, the receipt-only command is found.
    let mut s = store.session(ReplicaId::new("w2")).unwrap();
    match s
        .run_request("req-1", "digest-1", |_| panic!("must not run"))
        .unwrap()
    {
        RequestOutcome::Replayed(rr) => assert_eq!(rr.outcome, outcome1),
        other => panic!("{other:?}"),
    }
    assert!(
        s.run_request("req-1", "digest-other", |_| panic!("must not run"))
            .is_err()
    );
    assert!(matches!(
        LadybugStore::journal_request_status_at(&dst, "req-empty").unwrap(),
        RequestStatus::Committed(_)
    ));
    assert_eq!(
        store.journal_head().unwrap(),
        r.head,
        "replay/conflict published nothing"
    );
    drop(s);
    drop(store);

    // Event export: the same original events, but no command boundaries or
    // request history (a distinct, weaker contract).
    let (export, head) = LadybugStore::read_journal_export(&src).unwrap();
    assert_eq!(head, history.last().unwrap().0);
    let ev = dir.path().join("events");
    LadybugStore::create_journal_from_events(&ev, &engine(), &export.events(), |_| Ok(())).unwrap();
    let eh = LadybugStore::journal_history_at(&ev).unwrap();
    assert_eq!(eh.len(), 2, "one import command, not the original commands");
    let ee: Vec<Iota> = eh[1].1.events.iter().map(|x| x.iota.clone()).collect();
    assert_eq!(sorted(ee), sorted(events), "events never re-stamped");
    assert!(matches!(
        LadybugStore::journal_request_status_at(&ev, "req-1").unwrap(),
        RequestStatus::Unknown
    ));
}

/// Restore refuses, publishing nothing and leaving no staging behind: an
/// existing destination (bytes unchanged), a tampered envelope, a truncated
/// chain, a foreign command, and a non-genesis start.
#[test]
fn authority_restore_refuses_clobber_tamper_and_foreign_commands() {
    let dir = tmpdir();
    let src = dir.path().join("src");
    populated(&src);
    let backup = LadybugStore::backup_authority_at(&src).unwrap();

    // No clobber.
    let taken = dir.path().join("taken");
    std::fs::create_dir(&taken).unwrap();
    std::fs::write(taken.join("keep"), b"x").unwrap();
    let before = snapshot(&taken);
    assert!(LadybugStore::restore_authority(&backup, &taken, &engine()).is_err());
    assert_eq!(snapshot(&taken), before);

    let refused = |b: &AuthorityBackup, label: &str| {
        let dst = dir.path().join(format!("dst-{label}"));
        let e = LadybugStore::restore_authority(b, &dst, &engine()).unwrap_err();
        assert!(std::fs::symlink_metadata(&dst).is_err(), "{label}: absent");
        assert!(staging_names(dir.path()).is_empty(), "{label}: no staging");
        e
    };

    // Altered event payload: the republished root differs.
    let mut t = backup.clone();
    t.commands[2].envelope.recorded_at_ms += 1;
    let e = refused(&t, "tamper");
    assert_eq!(pim_core::Error::from(e).code(), "invalid_args");

    // Truncated chain (head no longer the last command).
    let mut t = backup.clone();
    t.commands.pop();
    refused(&t, "truncated");

    // A command of another journal.
    let mut t = backup.clone();
    t.commands[1].envelope.identity.journal_id = "foreign".into();
    refused(&t, "foreign");

    // Not starting at genesis.
    let mut t = backup.clone();
    t.commands.remove(0);
    refused(&t, "no-genesis");

    // A forged root id with an intact envelope.
    let mut t = backup.clone();
    let last = t.commands.len() - 1;
    t.commands[last].head = HeadId {
        sequence: t.commands[last].head.sequence,
        id: "0".repeat(40),
    };
    t.head = t.commands[last].head.clone();
    refused(&t, "forged-root");

    // The untouched backup still restores.
    let ok = dir.path().join("ok");
    LadybugStore::restore_authority(&backup, &ok, &engine()).unwrap();
}

// ---- default format and structured outcomes -----------------------------------

/// The default persistent store and the volatile memory store are
/// journal-authority stores.
#[test]
fn default_and_memory_stores_use_journal_authority() {
    let dir = tmpdir();
    let p = dir.path().join("store");
    pim_app::store::create_ladybug(&p).unwrap();
    assert!(LadybugStore::is_journal_store(&p));
    assert!(!p.join(pim_ladybug::envelope::ENVELOPE_FILE).exists());
    let mem = pim_app::ladybug::LadybugLocal::memory(ReplicaId::new("m")).unwrap();
    assert!(mem.store().is_journal_authority());
}

fn locator(store: &str) -> pim_app::StoreLocator {
    pim_app::StoreLocator {
        store: Some(store.into()),
        namespace: Some("work".into()),
        replica: Some("r-m".into()),
        actor: Some("tester".into()),
        ..pim_app::StoreLocator::default()
    }
}

fn create_node(cx: &mut Context, title: &str) -> serde_json::Value {
    node::run_in(
        &node::NodeCommand::Create(node::CreateArgs {
            kind: "task".into(),
            props: vec![],
            prop_strs: vec![format!("title={title}")],
            labels: vec![],
            by: None,
        }),
        cx,
    )
    .unwrap()
    .0
}

/// An application command records its durable receipt (head equal to the
/// authority head read independently); a read records none; the success
/// envelope carries it as `command`.
#[test]
fn application_commands_report_their_durable_receipt() {
    let dir = tmpdir();
    let mut cx = pim_app::open(
        &locator("ladybug-memory:"),
        dir.path(),
        pim_app::OpenMode::Create,
    )
    .unwrap();
    pim_app::init::run_in(&mut cx, dir.path(), Some("issue"), &Default::default()).unwrap();
    pim_app::clear_last_receipt();
    let data = create_node(&mut cx, "t");
    let receipt = pim_app::take_last_receipt().expect("a receipt");
    let head = match &cx.handle.opened {
        Opened::Ladybug(l) => l.store().journal_head().unwrap(),
        _ => unreachable!("memory store"),
    };
    assert_eq!(receipt.head, head, "receipt names the authority head");
    assert!(receipt.event_count >= 1);
    let env = Envelope::success(data).with_receipt(Some(receipt.clone()));
    let v: serde_json::Value = serde_json::from_str(&env.to_json()).unwrap();
    assert_eq!(v["command"]["status"], "committed_applied");
    assert_eq!(v["command"]["head"]["sequence"], head.sequence);
    assert_eq!(v["command"]["head"]["id"], head.id);
    assert_eq!(v["command"]["command_id"], receipt.command_id);

    // A read commits nothing and records no receipt.
    node::run_in(&node::NodeCommand::List(Default::default()), &mut cx).unwrap();
    assert!(pim_app::take_last_receipt().is_none());
    let env = Envelope::success(json!({})).with_receipt(None);
    assert!(
        serde_json::from_str::<serde_json::Value>(&env.to_json())
            .unwrap()
            .get("command")
            .is_none()
    );
}

/// Typed outcomes keep their structure in the error envelope: never
/// collapsed to a string or to an unqualified success/failure.
#[test]
fn typed_outcomes_keep_their_structure_in_the_envelope() {
    let store = LadybugStore::memory_journal(&engine()).unwrap();
    let mut s = store.session(ReplicaId::new("w")).unwrap();
    s.begin().unwrap();
    s.apply(&ns("work"), create("x")).unwrap();
    let Some(CommandOutcome::CommittedApplied { receipt }) = s.commit_command(None).unwrap() else {
        panic!("applied")
    };
    assert_eq!(store.journal_head().unwrap(), receipt.head);

    // committed_pending: committed, materialization pending (exit 7).
    let pending = pim_core::Error::CommandOutcome(Box::new(CommandOutcome::CommittedPending {
        receipt: receipt.clone(),
        applied: Some(HeadId {
            sequence: receipt.head.sequence - 1,
            id: "prev".into(),
        }),
        reason: "native write failed".into(),
    }));
    let env = Envelope::from_error(&pending);
    assert_eq!(env.code(), Some("committed_pending"));
    assert_eq!(env.exit_code(), 7);
    let v: serde_json::Value = serde_json::from_str(&env.to_json()).unwrap();
    let d = &v["error"]["details"];
    assert_eq!(d["command_status"], "committed_pending");
    assert_eq!(d["command"]["outcome"], "committed_pending");
    assert_eq!(d["command"]["receipt"]["head"]["id"], receipt.head.id);
    assert_eq!(d["command"]["receipt"]["command_id"], receipt.command_id);

    // authority_outcome_unknown: neither rejected nor committed (exit 6).
    let unknown =
        pim_core::Error::CommandOutcome(Box::new(CommandOutcome::AuthorityOutcomeUnknown {
            publication: pim_core::authority::UnknownPublication {
                journal_id: receipt.journal_id.clone(),
                command_id: "c-unknown".into(),
                sequence: receipt.head.sequence + 1,
                expected_parent: receipt.head.clone(),
                candidate: "cand".into(),
                stage: "ref-sync".into(),
                detail: "barrier failed".into(),
            },
        }));
    let env = Envelope::from_error(&unknown);
    assert_eq!(env.code(), Some("authority_outcome_unknown"));
    assert_eq!(env.exit_code(), 6);
    let d = error_details(&unknown);
    assert_eq!(d["command_status"], "authority_outcome_unknown");
    assert_eq!(d["command"]["publication"]["command_id"], "c-unknown");
    assert_eq!(d["command"]["publication"]["stage"], "ref-sync");

    // not_current: typed freshness result (exit 5).
    let nc = pim_core::Error::NotCurrent {
        journal: 4,
        applied: 3,
    };
    let env = Envelope::from_error(&nc);
    assert_eq!(env.code(), Some("not_current"));
    assert_eq!(env.exit_code(), 5);
    let d = error_details(&nc);
    assert_eq!(d["journal_head"], 4);
    assert_eq!(d["applied_head"], 3);

    // Ordinary errors keep empty details.
    assert!(error_details(&pim_core::Error::NotFound("x".into())).is_empty());
}
