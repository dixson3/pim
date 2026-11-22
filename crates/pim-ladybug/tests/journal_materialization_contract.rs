//! journal_materialization_contract: journal-authority stores (Git command
//! journal + derived Ladybug materialization), contract sections 2–6.
//!
//! Every test binds an **independent** oracle — the command/request keys,
//! titles and order the test itself issued, and a Rust reference fold of the
//! journal's original events through `pim_core::Store` — instead of only
//! checking the recovered graph against itself.
//!
//! Covered:
//! * normal path: one authority publication per command, then one native
//!   transaction (graph, hidden state, derived events, clocks, request index,
//!   applied receipt); cross-namespace atomicity; savepoints; pre-authority
//!   rejection publishes nothing; receipt-only and clock state; exact retry,
//!   lost reply and key/digest conflict;
//! * outcomes: `Rejected`, `AuthorityOutcomeUnknown` (resolved to committed or
//!   not-published under ownership, still-unknown keeps blocking),
//!   `CommittedPending` after a genuine native failure or lost native
//!   acknowledgement, idempotent catch-up, fresh-read refusal while pending;
//! * Git publication crash before/after the ref replacement: dangling
//!   preparation is never promoted; a surviving root is authoritative
//!   without an acknowledgement and is materialized on reopen;
//! * process death (SIGKILL) after publication, inside and after the native
//!   transaction: reopen materializes the complete authoritative history;
//! * isolated native rebuild from the intact journal (missing / damaged
//!   native data), preserved failed native bytes with finite retention;
//!   read-only request status while native data is unavailable;
//! * authority damage (missing ref, missing objects, clean-boundary history
//!   loss with newer native evidence, foreign journal): refused with every
//!   byte unchanged, never a fallback or a rebuild over newer evidence;
//! * import as one atomic command of original events (no re-stamping),
//!   duplicates, conflicting stamps, reordered multi-replica history;
//!   journal-sourced export/replay/verify; concurrent admission.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use pim_core::authority::{CommandKind, CommandOutcome, MemoryFault};
use pim_core::merge::Merge;
use pim_core::model::{Op, Props};
use pim_core::{
    GraphRead, Iota, Journal, MemoryJournal, MergeTable, Mutation, Namespace, NodeId, NodeRecord,
    ReplicaId, Store, Transactional,
};
use pim_ladybug::command_journal::{PublishHook, PublishStep, simulated_crash};
use pim_ladybug::envelope::{JOURNAL_DIR, NATIVE_DIR, NATIVE_EVIDENCE_DIR};
use pim_ladybug::{
    EngineConfig, Error, Fault, LadybugStore, RequestOutcome, RequestStatus, Session,
};
use serde_json::json;
use sha2::{Digest, Sha256};

const CHILD_ENV: &str = "PIM_JM_CHILD";
const STORE_ENV: &str = "PIM_JM_STORE";
const MARKER_ENV: &str = "PIM_LADYBUG_HANG_MARKER";

fn cfg() -> EngineConfig {
    EngineConfig::default()
}

fn ns(s: &str) -> Namespace {
    Namespace::new(s)
}

fn policy() -> MergeTable {
    MergeTable::new()
        .with("tags", Merge::Union)
        .with("score", Merge::Max)
}

fn title(t: &str) -> Props {
    serde_json::from_value(json!({ "title": t })).unwrap()
}

/// Independent oracle: fold events with the Rust reference store.
fn reference(events: &[Iota]) -> BTreeMap<NodeId, NodeRecord> {
    let mut j = MemoryJournal::new();
    for iota in events {
        j.append(&iota.ns, std::slice::from_ref(iota)).unwrap();
    }
    let mut store = Store::open(j, ReplicaId::new("ref"))
        .unwrap()
        .with_policy(policy());
    store.rebuild().unwrap();
    store
        .projection()
        .records()
        .map(|r| (r.node.id, r.clone()))
        .collect()
}

fn create(path: &Path) -> LadybugStore {
    LadybugStore::create_journal_with_policy(path, &cfg(), policy()).unwrap()
}

fn open(path: &Path) -> pim_ladybug::Result<LadybugStore> {
    LadybugStore::open_journal_with_policy(path, &cfg(), policy())
}

fn memory() -> LadybugStore {
    LadybugStore::memory_journal_with_policy(&cfg(), policy()).unwrap()
}

/// One request-keyed command creating `titles` in `local`.
fn keyed(store: &LadybugStore, key: &str, titles: &[&str]) -> pim_ladybug::Result<RequestOutcome> {
    let mut s = store.session(ReplicaId::new("w")).unwrap();
    let muts: Vec<Mutation> = titles
        .iter()
        .map(|t| Mutation::create("task", title(t)))
        .collect();
    s.run_request(key, &format!("digest:{key}:{}", titles.join(",")), |s| {
        let r = s.apply(&ns("local"), muts)?;
        Ok(json!({ "created": r.created }))
    })
}

fn journal_events(store: &LadybugStore) -> Vec<Iota> {
    store
        .journal_history()
        .unwrap()
        .into_iter()
        .flat_map(|(_, e)| e.events.into_iter().map(|x| x.iota))
        .collect()
}

fn request_keys(store: &LadybugStore) -> Vec<String> {
    store
        .journal_history()
        .unwrap()
        .into_iter()
        .filter_map(|(_, e)| e.request.map(|r| r.key))
        .collect()
}

fn titles_of(store: &LadybugStore) -> BTreeSet<String> {
    store
        .records()
        .unwrap()
        .values()
        .filter_map(|r| r.visible().cloned())
        .filter_map(|n| {
            n.props
                .get("title")
                .and_then(|v| v.as_str())
                .map(String::from)
        })
        .collect()
}

/// The complete authority/materialization invariant against the oracle:
/// expected request keys in order, expected titles, applied head = journal
/// head, one applied row per command, graph = reference fold of the
/// journal's original events, and a clean journal-sourced verify.
fn assert_complete(store: &LadybugStore, keys: &[&str], titles: &[&str]) {
    assert_eq!(request_keys(store), keys, "authoritative request history");
    let want: BTreeSet<String> = titles.iter().map(|s| s.to_string()).collect();
    assert_eq!(titles_of(store), want, "visible titles");
    let head = store.journal_head().unwrap();
    assert_eq!(store.applied_head().unwrap(), head, "applied head");
    let history = store.journal_history().unwrap();
    let applied = store.applied_commands().unwrap();
    assert_eq!(
        applied.len(),
        history.len() - 1,
        "one applied row per command"
    );
    for (row, (h, e)) in applied.iter().zip(history.iter().skip(1)) {
        assert_eq!(
            (row.seq, &row.head, &row.command_id),
            (h.sequence, &h.id, &e.command_id)
        );
        assert_eq!(row.events as usize, e.events.len());
    }
    assert_eq!(store.records().unwrap(), reference(&journal_events(store)));
    let v = store.verify().unwrap();
    assert!(v.mismatched.is_empty(), "verify: {v:?}");
}

/// Relative path -> content hash for every entry under `root`.
fn tree(root: &Path) -> BTreeMap<PathBuf, String> {
    fn walk(base: &Path, p: &Path, out: &mut BTreeMap<PathBuf, String>) {
        let rel = p.strip_prefix(base).unwrap().to_path_buf();
        let m = fs::symlink_metadata(p).unwrap();
        if m.is_dir() {
            out.insert(rel, "dir".into());
            let mut es: Vec<_> = fs::read_dir(p)
                .unwrap()
                .map(|e| e.unwrap().path())
                .collect();
            es.sort();
            for e in es {
                walk(base, &e, out);
            }
        } else {
            let b = fs::read(p).unwrap();
            out.insert(rel, hex::encode(Sha256::digest(&b)));
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn outcome_of(s: &mut Session<'_>) -> CommandOutcome {
    s.commit_command(None)
        .unwrap()
        .expect("a published command")
}

// ---- normal path ---------------------------------------------------------------

#[test]
fn commands_publish_once_then_materialize_completely() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    {
        let store = create(&path);
        assert!(store.is_journal_authority());
        let genesis = store.journal_head().unwrap();
        assert_eq!(genesis.sequence, 0);
        assert_eq!(store.applied_head().unwrap(), genesis);
        keyed(&store, "k1", &["a", "b"]).unwrap();
        keyed(&store, "k2", &["c"]).unwrap();
        // Cross-namespace command: one envelope, both namespaces.
        let mut s = store.session(ReplicaId::new("x")).unwrap();
        s.begin().unwrap();
        s.apply(&ns("alpha"), vec![Mutation::create("issue", title("d"))])
            .unwrap();
        s.apply(&ns("beta"), vec![Mutation::create("issue", title("e"))])
            .unwrap();
        // Savepoint: the rolled-back write never reaches the authority.
        let sp = s.savepoint().unwrap();
        s.apply(
            &ns("beta"),
            vec![Mutation::create("issue", title("dropped"))],
        )
        .unwrap();
        s.rollback_to(sp).unwrap();
        match outcome_of(&mut s) {
            CommandOutcome::CommittedApplied { receipt } => {
                assert_eq!(receipt.event_count, 2);
                assert_eq!(receipt.head.sequence, 3);
            }
            o => panic!("{o:?}"),
        }
        let (_, env) = store.journal_history().unwrap().pop().unwrap();
        assert_eq!(env.namespaces(), vec![ns("alpha"), ns("beta")]);
        assert_eq!(env.kind, CommandKind::Mutation);
        assert_complete(&store, &["k1", "k2"], &["a", "b", "c", "d", "e"]);

        // Pre-authority rejection (admission) publishes nothing.
        let head = store.journal_head().unwrap();
        let missing = NodeId::from_bytes([9; 32]);
        let a = store.records().unwrap().keys().next().copied().unwrap();
        let err = s
            .apply(
                &ns("local"),
                vec![
                    Mutation::create("task", title("never")),
                    Mutation::edge_add(a, missing, "blocks", Props::new()),
                ],
            )
            .unwrap_err();
        assert_eq!(err.code(), "not_found");
        s.begin().unwrap();
        s.apply(&ns("local"), vec![Mutation::create("task", title("rb"))])
            .unwrap();
        s.rollback().unwrap();
        assert_eq!(store.journal_head().unwrap(), head);
        // Unkeyed transaction without events: nothing to publish.
        s.begin().unwrap();
        assert!(s.commit_command(None).unwrap().is_none());
        assert_eq!(store.journal_head().unwrap(), head);
    }
    // Reopen: the journal is the authority, clocks come from the envelope.
    let store = open(&path).unwrap();
    assert_complete(&store, &["k1", "k2"], &["a", "b", "c", "d", "e"]);
    let head_env = store.journal_history().unwrap().pop().unwrap().1;
    let s = store.session(ReplicaId::new("y")).unwrap();
    assert_eq!(
        s.committed_clock().unwrap().lamport(),
        head_env.clocks.lamport
    );
    // Export / replay are sourced from the journal.
    let mut ev = journal_events(&store);
    pim_core::journal::sort_iotas(&mut ev);
    let mut ex = store.export().unwrap().events();
    pim_core::journal::sort_iotas(&mut ex);
    assert_eq!(ex, ev);
    assert_eq!(store.replay(&ns("beta")).unwrap().len(), 1);
    // In-place rebuild is not offered on this path.
    assert!(matches!(store.rebuild(), Err(Error::WrongAuthority { .. })));
}

#[test]
fn exact_retry_lost_reply_conflict_and_receipt_only_commands() {
    let store = memory();
    // Receipt-only command: zero events, still one frozen envelope.
    let o = store
        .session(ReplicaId::new("w"))
        .unwrap()
        .run_request("noop", "d0", |_| Ok(json!({ "noop": true })))
        .unwrap();
    assert!(matches!(o, RequestOutcome::Committed { .. }));
    let (h, env) = store.journal_history().unwrap().pop().unwrap();
    assert!(env.events.is_empty());
    assert_eq!(env.request.as_ref().unwrap().key, "noop");
    assert_eq!(store.applied_head().unwrap(), h);

    let first = keyed(&store, "k", &["one"]).unwrap();
    let RequestOutcome::Committed { outcome, .. } = first else {
        panic!("first execution");
    };
    let head = store.journal_head().unwrap();
    // Lost reply: the exact retry returns the frozen result without
    // executing the body or publishing anything.
    let mut s = store.session(ReplicaId::new("w")).unwrap();
    let again = s
        .run_request("k", "digest:k:one", |_| panic!("body must not run"))
        .unwrap();
    match again {
        RequestOutcome::Replayed(r) => {
            assert_eq!(r.outcome, outcome);
            assert_eq!(r.commit_seq, head.sequence);
        }
        o => panic!("{o:?}"),
    }
    // Same key, different canonical request: conflict, nothing published.
    let err = s
        .run_request("k", "digest:k:other", |_| panic!("body must not run"))
        .unwrap_err();
    assert_eq!(err.code(), "conflict");
    assert_eq!(store.journal_head().unwrap(), head);
    match s.request_status("k").unwrap() {
        RequestStatus::Committed(r) => assert_eq!(r.commit_seq, head.sequence),
        RequestStatus::Unknown => panic!("committed request"),
    }
    assert_eq!(s.request_status("absent").unwrap(), RequestStatus::Unknown);
    assert_complete(&store, &["noop", "k"], &["one"]);
}

// ---- outcome classification ------------------------------------------------------

fn stage(s: &mut Session<'_>, t: &str) {
    s.begin().unwrap();
    s.apply(&ns("local"), vec![Mutation::create("task", title(t))])
        .unwrap();
}

#[test]
fn rejected_unknown_and_resolution_outcomes_are_distinct() {
    let store = memory();
    keyed(&store, "base", &["base"]).unwrap();
    let mut s = store.session(ReplicaId::new("w")).unwrap();

    // Preparation failure: certainly not committed.
    let head = store.journal_head().unwrap();
    store
        .inject_journal_fault(MemoryFault::FailPreparation)
        .unwrap();
    stage(&mut s, "rejected");
    assert!(matches!(
        outcome_of(&mut s),
        CommandOutcome::Rejected { .. }
    ));
    assert_eq!(store.journal_head().unwrap(), head);
    assert_eq!(store.applied_head().unwrap(), head);

    // Published, then the confirmation failed: unknown, not a rejection,
    // and never applied natively before resolution.
    store
        .inject_journal_fault(MemoryFault::PublishThenFail)
        .unwrap();
    stage(&mut s, "published");
    let CommandOutcome::AuthorityOutcomeUnknown { publication } = outcome_of(&mut s) else {
        panic!("unknown expected");
    };
    assert_eq!(publication.sequence, head.sequence + 1);
    assert_eq!(store.unresolved_publication().unwrap(), publication);
    assert_eq!(store.applied_head().unwrap(), head);
    // A default read is not silently stale.
    let err = s.all_nodes().unwrap_err();
    assert!(err.to_string().contains("not current"), "{err}");
    // A further resolution failure keeps blocking admission.
    store
        .inject_journal_fault(MemoryFault::FailResolution)
        .unwrap();
    assert!(s.begin().is_err());
    assert!(store.unresolved_publication().is_some());
    // Resolution under ownership: committed, then caught up.
    s.begin().unwrap();
    s.rollback().unwrap();
    assert!(store.unresolved_publication().is_none());

    // Failure at replacement without publication: resolves not-published.
    store
        .inject_journal_fault(MemoryFault::FailAtReplacement)
        .unwrap();
    stage(&mut s, "never");
    assert!(matches!(
        outcome_of(&mut s),
        CommandOutcome::AuthorityOutcomeUnknown { .. }
    ));
    s.begin().unwrap();
    s.rollback().unwrap();
    assert!(store.unresolved_publication().is_none());
    assert_complete(&store, &["base"], &["base", "published"]);
}

#[test]
fn native_failure_after_publication_is_committed_pending_never_rolled_back() {
    let store = memory();
    keyed(&store, "base", &["base"]).unwrap();
    let mut s = store.session(ReplicaId::new("w")).unwrap();

    // Genuine native statement failure inside the materialization.
    store.inject_fault(Some(Fault::NativeStatementAfterWrites));
    stage(&mut s, "pending");
    let CommandOutcome::CommittedPending { receipt, .. } = outcome_of(&mut s) else {
        panic!("pending expected");
    };
    store.inject_fault(None);
    assert_eq!(store.journal_head().unwrap(), receipt.head);
    assert_eq!(
        store.applied_head().unwrap().sequence,
        receipt.head.sequence - 1
    );
    let err = s.node(&NodeId::from_bytes([1; 32])).unwrap_err();
    assert!(err.to_string().contains("not current"), "{err}");
    let mut seen = false;
    let err = s
        .read_snapshot(&mut || {
            seen = true;
            Ok(())
        })
        .unwrap_err();
    assert!(!seen && err.to_string().contains("not current"), "{err}");
    // Catch-up on the next admission applies the committed command once.
    keyed(&store, "after", &["after"]).unwrap();
    assert_complete(&store, &["base", "after"], &["base", "pending", "after"]);

    // Lost native acknowledgement: pending to the caller, but the native
    // marker resolves it; catch-up is idempotent (no duplicate).
    store.inject_fault(Some(Fault::LostCommitAck));
    stage(&mut s, "lost-ack");
    assert!(matches!(
        outcome_of(&mut s),
        CommandOutcome::CommittedPending { .. }
    ));
    store.inject_fault(None);
    assert_eq!(store.applied_head().unwrap(), store.journal_head().unwrap());
    store.try_catch_up(Duration::from_secs(5)).unwrap();
    assert_complete(
        &store,
        &["base", "after"],
        &["base", "pending", "after", "lost-ack"],
    );
}

// ---- Git publication crashes ------------------------------------------------------

struct CrashAt {
    step: fn(&PublishStep) -> bool,
    armed: AtomicBool,
}

impl PublishHook for CrashAt {
    fn before(&self, step: &PublishStep) -> std::io::Result<()> {
        if (self.step)(step) && self.armed.swap(false, Ordering::SeqCst) {
            return Err(simulated_crash());
        }
        Ok(())
    }
}

fn crash_case(step: fn(&PublishStep) -> bool, survives: bool) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    drop(create(&path));
    {
        let hook = Arc::new(CrashAt {
            step,
            armed: AtomicBool::new(false),
        });
        let store =
            LadybugStore::open_journal_with_hook(&path, &cfg(), policy(), hook.clone()).unwrap();
        keyed(&store, "base", &["base"]).unwrap();
        hook.armed.store(true, Ordering::SeqCst);
        let err = keyed(&store, "victim", &["victim"]).unwrap_err();
        assert_eq!(err.code(), "authority_outcome_unknown", "{err}");
        // Never applied natively before resolution.
        assert_eq!(store.applied_head().unwrap().sequence, 1);
        // Process "dies" here: no acknowledgement, no resolution.
    }
    let store = open(&path).unwrap();
    if survives {
        // The surviving published root is authoritative without an ack.
        assert_complete(&store, &["base", "victim"], &["base", "victim"]);
        assert!(matches!(
            store
                .session(ReplicaId::new("r"))
                .unwrap()
                .request_status("victim"),
            Ok(RequestStatus::Committed(_))
        ));
    } else {
        // Dangling preparation is never promoted.
        assert_complete(&store, &["base"], &["base"]);
        assert_eq!(
            store
                .session(ReplicaId::new("r"))
                .unwrap()
                .request_status("victim")
                .unwrap(),
            RequestStatus::Unknown
        );
        // And the store keeps working.
        keyed(&store, "next", &["next"]).unwrap();
        assert_complete(&store, &["base", "next"], &["base", "next"]);
    }
}

#[test]
fn crash_before_ref_replacement_never_promotes_preparation() {
    crash_case(|s| matches!(s, PublishStep::Rename), false);
    crash_case(|s| matches!(s, PublishStep::SyncLock), false);
}

#[test]
fn crash_after_ref_replacement_keeps_the_surviving_command() {
    crash_case(|s| matches!(s, PublishStep::SyncRefDir), true);
}

#[test]
fn unknown_publication_resolves_in_process_against_the_chain() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    drop(create(&path));
    let hook = Arc::new(CrashAt {
        step: |s| matches!(s, PublishStep::SyncRefDir),
        armed: AtomicBool::new(true),
    });
    let store = LadybugStore::open_journal_with_hook(&path, &cfg(), policy(), hook).unwrap();
    let err = keyed(&store, "victim", &["v"]).unwrap_err();
    assert_eq!(err.code(), "authority_outcome_unknown");
    assert!(store.unresolved_publication().is_some());
    // Read-only request status answers from the journal while pending.
    assert!(matches!(
        store
            .session(ReplicaId::new("r"))
            .unwrap()
            .request_status("victim"),
        Ok(RequestStatus::Committed(_))
    ));
    // The exact retry resolves (barriers re-run), applies, and replays.
    let mut s = store.session(ReplicaId::new("w")).unwrap();
    let r = s
        .run_request("victim", "digest:victim:v", |_| {
            panic!("must not re-execute")
        })
        .unwrap();
    assert!(matches!(r, RequestOutcome::Replayed(_)));
    // The next admission resolves and catches up.
    keyed(&store, "next", &["n"]).unwrap();
    assert!(store.unresolved_publication().is_none());
    assert_complete(&store, &["victim", "next"], &["v", "n"]);
}

// ---- process death ------------------------------------------------------------------

#[test]
fn child_entry() {
    let Ok(mode) = std::env::var(CHILD_ENV) else {
        return;
    };
    let path = PathBuf::from(std::env::var(STORE_ENV).unwrap());
    let store = open(&path).expect("child open");
    for i in 0..3 {
        keyed(&store, &format!("base-{i}"), &[&format!("b{i}")]).unwrap();
    }
    store.inject_fault(Some(match mode.as_str() {
        "after-publish" => Fault::HangAfterPublish,
        "before-commit" => Fault::HangBeforeCommit,
        "after-commit" => Fault::HangAfterCommit,
        other => panic!("unknown mode {other}"),
    }));
    let _ = keyed(&store, "victim", &["v1", "v2"]);
    unreachable!("hang fault returned");
}

fn spawn_child(mode: &str, store: &Path, marker: &Path) -> Child {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child_entry", "--nocapture", "--test-threads=1"])
        .env(CHILD_ENV, mode)
        .env(STORE_ENV, store)
        .env(MARKER_ENV, marker)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap()
}

fn sigkill(child: &mut Child) {
    // SAFETY: kill a child we spawned.
    unsafe {
        libc::kill(child.id() as i32, libc::SIGKILL);
    }
    assert!(!child.wait().unwrap().success());
}

fn death_case(mode: &str, expected_point: &str) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    drop(create(&path));
    let marker = dir.path().join("marker");
    let mut child = spawn_child(mode, &path, &marker);
    let t = Instant::now();
    let point = loop {
        if let Ok(s) = fs::read_to_string(&marker)
            && !s.is_empty()
        {
            break s;
        }
        if t.elapsed() > Duration::from_secs(90) {
            sigkill(&mut child);
            panic!("child never reached {expected_point}");
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(point, expected_point);
    sigkill(&mut child);
    // Reopen twice: recovery is repeatable and idempotent.
    for _ in 0..2 {
        let store = open(&path).unwrap();
        assert_complete(
            &store,
            &["base-0", "base-1", "base-2", "victim"],
            &["b0", "b1", "b2", "v1", "v2"],
        );
    }
}

#[test]
fn death_after_publication_before_native_application() {
    death_case("after-publish", "after-publish");
}

#[test]
fn death_inside_native_materialization() {
    death_case("before-commit", "before-commit");
}

#[test]
fn death_after_native_commit_without_reply() {
    death_case("after-commit", "after-commit");
}

// ---- native rebuild ---------------------------------------------------------------

#[test]
fn missing_or_damaged_native_data_is_rebuilt_from_the_intact_journal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    {
        let store = create(&path);
        keyed(&store, "k1", &["a"]).unwrap();
        keyed(&store, "k2", &["b", "c"]).unwrap();
    }
    let keys = ["k1", "k2"];
    let titles = ["a", "b", "c"];

    // Damaged native database: refused unchanged; status still answers.
    let db = path.join(NATIVE_DIR).join("graph.lbug");
    let damaged = vec![0u8; 100];
    fs::write(&db, &damaged).unwrap();
    let before = tree(&path);
    assert!(matches!(
        open(&path),
        Err(Error::NativeRebuildRequired { .. })
    ));
    assert_eq!(tree(&path), before);
    assert!(matches!(
        LadybugStore::journal_request_status_at(&path, "k2"),
        Ok(RequestStatus::Committed(_))
    ));
    let r = LadybugStore::rebuild_native_with_policy(&path, &cfg(), policy()).unwrap();
    assert_eq!((r.commands, r.events), (2, 3));
    let preserved = r.preserved.clone().unwrap();
    assert_eq!(fs::read(preserved.join("graph.lbug")).unwrap(), damaged);
    assert!(r.evidence_bytes >= damaged.len() as u64);
    assert_complete(&open(&path).unwrap(), &keys, &titles);

    // Missing native directory.
    fs::remove_dir_all(path.join(NATIVE_DIR)).unwrap();
    assert!(matches!(
        open(&path),
        Err(Error::NativeRebuildRequired { .. })
    ));
    let r = LadybugStore::rebuild_native_with_policy(&path, &cfg(), policy()).unwrap();
    assert!(r.preserved.is_none());
    assert_complete(&open(&path).unwrap(), &keys, &titles);

    // Finite retention of preserved native data.
    let mut pruned = 0;
    for _ in 0..4 {
        pruned += LadybugStore::rebuild_native_with_policy(&path, &cfg(), policy())
            .unwrap()
            .pruned
            .len();
    }
    assert_eq!(
        fs::read_dir(path.join(NATIVE_EVIDENCE_DIR))
            .unwrap()
            .count(),
        3
    );
    assert_eq!(pruned, 2);
    let store = open(&path).unwrap();
    assert_complete(&store, &keys, &titles);
    // Rebuilding while the store is open in this process is refused.
    assert!(LadybugStore::rebuild_native(&path, &cfg()).is_err());
}

// ---- authority damage ----------------------------------------------------------------

fn refused_unchanged(path: &Path) {
    let before = tree(path);
    let e = open(path).unwrap_err();
    assert!(matches!(e, Error::AuthorityRefused { .. }), "{e:?}");
    let e = LadybugStore::rebuild_native_with_policy(path, &cfg(), policy()).unwrap_err();
    assert!(matches!(e, Error::AuthorityRefused { .. }), "{e:?}");
    let after = tree(path);
    let changed: Vec<&PathBuf> = before
        .keys()
        .chain(after.keys())
        .filter(|k| before.get(*k) != after.get(*k))
        .collect();
    assert!(changed.is_empty(), "refusal changed bytes: {changed:?}");
}

#[test]
fn damaged_missing_or_foreign_authority_is_refused_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    let head = {
        let store = create(&path);
        keyed(&store, "k1", &["a"]).unwrap();
        store.journal_head().unwrap()
    };
    let refpath = path.join(JOURNAL_DIR).join("refs/pim/authority");
    let ref_bytes = fs::read(&refpath).unwrap();

    // Missing authority ref in an initialized journal.
    fs::remove_file(&refpath).unwrap();
    refused_unchanged(&path);
    fs::write(&refpath, &ref_bytes).unwrap();

    // Missing reachable object (the head commit).
    let obj = path
        .join(JOURNAL_DIR)
        .join("objects")
        .join(&head.id[..2])
        .join(&head.id[2..]);
    let obj_bytes = fs::read(&obj).unwrap();
    fs::remove_file(&obj).unwrap();
    refused_unchanged(&path);
    fs::write(&obj, &obj_bytes).unwrap();

    // Foreign journal (another store's identity).
    let other = dir.path().join("other");
    drop(create(&other));
    let mine = dir.path().join("mine-journal");
    fs::rename(path.join(JOURNAL_DIR), &mine).unwrap();
    copy_dir(&other.join(JOURNAL_DIR), &path.join(JOURNAL_DIR));
    refused_unchanged(&path);
    fs::remove_dir_all(path.join(JOURNAL_DIR)).unwrap();
    fs::rename(&mine, path.join(JOURNAL_DIR)).unwrap();

    // Positive control.
    assert_complete(&open(&path).unwrap(), &["k1"], &["a"]);
}

#[test]
fn clean_boundary_history_loss_with_newer_native_evidence_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    {
        let store = create(&path);
        keyed(&store, "k1", &["a"]).unwrap();
    }
    let backup = dir.path().join("old-journal");
    copy_dir(&path.join(JOURNAL_DIR), &backup);
    {
        let store = open(&path).unwrap();
        keyed(&store, "k2", &["b"]).unwrap();
        keyed(&store, "k3", &["c"]).unwrap();
    }
    // The journal rolls back to an older valid prefix while native data
    // shows the newer applied head: authority loss, never a fallback.
    fs::remove_dir_all(path.join(JOURNAL_DIR)).unwrap();
    copy_dir(&backup, &path.join(JOURNAL_DIR));
    refused_unchanged(&path);
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            fs::copy(e.path(), &dest).unwrap();
        }
    }
}

// ---- import, reordered history, concurrency ------------------------------------------

fn multi_replica_history() -> Vec<Iota> {
    let src = LadybugStore::memory_with_policy(&cfg(), policy()).unwrap();
    let mut a = src.session(ReplicaId::new("ra")).unwrap();
    let mut b = src.session(ReplicaId::new("rb")).unwrap();
    let x = a
        .apply(&ns("local"), vec![Mutation::create("task", title("x"))])
        .unwrap()
        .created[0];
    let y = b
        .apply(&ns("other"), vec![Mutation::create("task", title("y"))])
        .unwrap()
        .created[0];
    a.apply(
        &ns("local"),
        vec![Mutation::on(
            x,
            Op::Set {
                field: "tags".into(),
                value: json!(["p"]),
            },
        )],
    )
    .unwrap();
    b.apply(
        &ns("local"),
        vec![Mutation::on(
            x,
            Op::Set {
                field: "score".into(),
                value: json!(3),
            },
        )],
    )
    .unwrap();
    a.apply(
        &ns("local"),
        vec![Mutation::edge_add(x, y, "blocks", Props::new())],
    )
    .unwrap();
    src.export().unwrap().events()
}

#[test]
fn import_is_one_atomic_command_of_original_events() {
    let mut events = multi_replica_history();
    events.reverse(); // reordered delivery
    let store = memory();
    let head0 = store.journal_head().unwrap();
    let r = store.import_events(&events).unwrap();
    assert_eq!((r.imported, r.duplicates), (events.len(), 0));
    let history = store.journal_history().unwrap();
    assert_eq!(history.len(), 2, "exactly one import command");
    let (_, env) = &history[1];
    assert!(matches!(env.kind, CommandKind::Import { .. }));
    // Original events, never re-stamped.
    let mut got: Vec<Iota> = env.events.iter().map(|e| e.iota.clone()).collect();
    let mut want = events.clone();
    pim_core::journal::sort_iotas(&mut got);
    pim_core::journal::sort_iotas(&mut want);
    assert_eq!(got, want);
    assert_eq!(store.records().unwrap(), reference(&events));
    // Re-import: duplicates only, no command.
    let r = store.import_events(&events).unwrap();
    assert_eq!((r.imported, r.duplicates), (0, events.len()));
    assert_eq!(store.journal_history().unwrap().len(), 2);
    // A different event at an occupied stamp refuses the whole import.
    let mut bad = events[0].clone();
    bad.at += 1;
    let head = store.journal_head().unwrap();
    assert!(store.import_events(&[bad]).is_err());
    assert_eq!(store.journal_head().unwrap(), head);
    assert_ne!(head, head0);
    assert!(store.verify().unwrap().mismatched.is_empty());
}

#[test]
fn concurrent_admission_serializes_one_chain() {
    let dir = tempfile::tempdir().unwrap();
    let store = create(&dir.path().join("store"));
    std::thread::scope(|sc| {
        for t in 0..4 {
            let store = &store;
            sc.spawn(move || {
                for i in 0..5 {
                    keyed(store, &format!("t{t}-{i}"), &[&format!("n{t}-{i}")]).unwrap();
                }
            });
        }
    });
    let history = store.journal_history().unwrap();
    assert_eq!(history.len(), 21);
    for (i, (h, _)) in history.iter().enumerate() {
        assert_eq!(h.sequence, i as u64);
    }
    let keys: BTreeSet<String> = request_keys(&store).into_iter().collect();
    let want: BTreeSet<String> = (0..4)
        .flat_map(|t| (0..5).map(move |i| format!("t{t}-{i}")))
        .collect();
    assert_eq!(keys, want);
    assert_eq!(titles_of(&store).len(), 20);
    assert_eq!(store.applied_head().unwrap(), history.last().unwrap().0);
    assert_eq!(store.records().unwrap(), reference(&journal_events(&store)));
}
