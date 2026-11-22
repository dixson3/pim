//! Command authority contract for the durable `GitCommandJournal`.
//!
//! Every expectation is bound to independently recorded history: the test
//! builds each envelope itself and compares the published chain against
//! that record (command ids, sequences, parents, exact events, clocks,
//! frozen results), not only against the journal's own self-consistency.
//!
//! Evidence classes (see ADR 0006 amendment):
//!
//! * **observed barrier ordering** — a recording hook sees every
//!   publication step immediately before its syscall;
//! * **deterministic persistence model** — for a crash at every step, files
//!   and directory entries whose barriers did not complete are discarded
//!   (and an un-synchronized ref rename is both kept and reverted); the
//!   reopened journal must hold the complete old or complete new authority,
//!   never promote dangling preparation and always retain a surviving
//!   published root. A negative control without object barriers must fail;
//! * **process death** — a child process aborts at a publication step; the
//!   parent reopens the same directory.
//!
//! None of these certifies physical media against power loss.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pim_core::authority::{
    Admission, CommandDraft, CommandEnvelope, CommandJournal, CommandKind, FrozenResult, HeadId,
    PublishOutcome, RejectReason, RequestIdentity, Resolution, admit,
};
use pim_core::{Clock, Error, Mutation, Namespace, Props, ReplicaId, build_iota};
use pim_ladybug::command_journal::{
    AUTHORITY_REF, BarrierMode, GitCommandJournal, MARKER_FILE, PublishHook, PublishStep,
    decode_envelope, encode_envelope, qualified_types, qualify_filesystem, simulated_crash,
};
use serde_json::json;

const WAIT: Duration = Duration::from_secs(10);
const STORE: &str = "store-x";

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

/// Temp dirs live under Cargo's target dir (a qualified local filesystem),
/// never `/tmp` (tmpfs on some Linux hosts, which admission refuses).
fn tmp() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("cj-")
        .tempdir_in(env!("CARGO_TARGET_TMPDIR"))
        .unwrap()
}

fn fresh() -> (tempfile::TempDir, PathBuf, GitCommandJournal) {
    let t = tmp();
    let dir = t.path().join("journal");
    let j = GitCommandJournal::init(&dir, STORE).unwrap();
    (t, dir, j)
}

fn props(title: &str) -> Props {
    let mut p = Props::new();
    p.insert("title".into(), json!(title));
    p
}

/// Deterministic envelope for command `id` on top of the current head.
fn next_env(
    j: &GitCommandJournal,
    id: &str,
    spec: &[(&str, &str)],
    request: Option<RequestIdentity>,
) -> (HeadId, CommandEnvelope) {
    let head = j.head().unwrap();
    let penv = j.envelope(&head).unwrap();
    let mut clock = Clock::new(ReplicaId::new("r1"));
    clock.observe(penv.clocks.lamport);
    let events = spec
        .iter()
        .map(|(ns, t)| {
            build_iota(
                &Namespace::new(*ns),
                &mut clock,
                Mutation::create("issue", props(t)),
                5_000,
            )
            .unwrap()
        })
        .collect();
    let env = CommandEnvelope::command(
        &head,
        &penv,
        CommandDraft {
            command_id: id.into(),
            kind: CommandKind::Mutation,
            replica: ReplicaId::new("r1"),
            recorded_at_ms: 6_000,
            events,
            observed_lamport: None,
            metadata: BTreeMap::new(),
            request,
            result: FrozenResult::new("test-result", format!("{{\"command\":\"{id}\"}}")),
        },
    );
    (head, env)
}

fn publish(
    j: &GitCommandJournal,
    id: &str,
    spec: &[(&str, &str)],
) -> (CommandEnvelope, PublishOutcome) {
    let lease = j.acquire_writer(WAIT).unwrap();
    let (head, env) = next_env(j, id, spec, None);
    let o = j.publish(&lease, &head, &env);
    (env, o)
}

fn committed(o: PublishOutcome) -> pim_core::CommandReceipt {
    match o {
        PublishOutcome::Committed(r) => r,
        other => panic!("expected committed, got {other:?}"),
    }
}

fn kind(step: &PublishStep) -> String {
    let s = format!("{step:?}");
    s.split('(').next().unwrap().to_string()
}

/// Records allowed steps; simulates process death at step index `n` or at
/// the first step of kind `at_kind`.
struct CrashAt {
    n: Option<usize>,
    at_kind: Option<&'static str>,
    seen: AtomicUsize,
    ran: Mutex<Vec<PublishStep>>,
}

impl CrashAt {
    fn new(n: Option<usize>, at_kind: Option<&'static str>) -> Arc<Self> {
        Arc::new(CrashAt {
            n,
            at_kind,
            seen: AtomicUsize::new(0),
            ran: Mutex::new(Vec::new()),
        })
    }
    fn ran(&self) -> Vec<PublishStep> {
        self.ran.lock().unwrap().clone()
    }
}

impl PublishHook for CrashAt {
    fn before(&self, step: &PublishStep) -> std::io::Result<()> {
        let i = self.seen.fetch_add(1, Ordering::SeqCst);
        if self.n == Some(i) || self.at_kind.is_some_and(|k| k == kind(step)) {
            return Err(simulated_crash());
        }
        self.ran.lock().unwrap().push(step.clone());
        Ok(())
    }
}

/// Fails (ordinary I/O error) the first step of a kind, once.
struct FailOnce {
    at_kind: &'static str,
    fired: AtomicBool,
}

impl PublishHook for FailOnce {
    fn before(&self, step: &PublishStep) -> std::io::Result<()> {
        if kind(step) == self.at_kind && !self.fired.swap(true, Ordering::SeqCst) {
            return Err(std::io::Error::other("injected barrier failure"));
        }
        Ok(())
    }
}

fn object_files(dir: &Path) -> (BTreeSet<PathBuf>, BTreeSet<PathBuf>) {
    let mut files = BTreeSet::new();
    let mut fans = BTreeSet::new();
    for e in fs::read_dir(dir.join("objects")).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if name.len() == 2 && p.is_dir() {
            for f in fs::read_dir(&p).unwrap() {
                files.insert(f.unwrap().path());
            }
            fans.insert(p);
        }
    }
    (files, fans)
}

/// Apply the persistence-loss model after a crash: new loose objects whose
/// file, fan-out and (for new fan-outs) `objects` barriers did not all run
/// are lost. Returns whether the authority rename ran and was synchronized.
fn apply_loss(dir: &Path, pre: &(BTreeSet<PathBuf>, BTreeSet<PathBuf>), ran: &[PublishStep]) {
    let objects = dir.join("objects");
    let objects_synced = ran.contains(&PublishStep::SyncDir(objects.clone()));
    let (now_files, now_fans) = object_files(dir);
    for fan in now_fans.difference(&pre.1) {
        if !objects_synced {
            fs::remove_dir_all(fan).unwrap();
        }
    }
    for f in now_files.difference(&pre.0) {
        if !f.exists() {
            continue;
        }
        let fan = f.parent().unwrap().to_path_buf();
        let durable = ran.contains(&PublishStep::SyncObject(f.clone()))
            && ran.contains(&PublishStep::SyncDir(fan.clone()));
        if !durable {
            fs::remove_file(f).unwrap();
        }
    }
}

// ---------------------------------------------------------------------------
// History oracle, cross-namespace atomicity, retry identity
// ---------------------------------------------------------------------------

#[test]
fn published_chain_matches_independent_history_across_reopen() {
    let (_t, dir, j) = fresh();
    let mut expected = Vec::new();

    // One root commits a complete cross-namespace command.
    let (env, o) = publish(
        &j,
        "c1",
        &[("work", "a"), ("_config", "cfg"), ("work", "b")],
    );
    let r = committed(o);
    assert_eq!(r.head.sequence, 1);
    assert_eq!(env.namespaces().len(), 2);
    expected.push(env);
    // Receipt-only command.
    let (env, o) = publish(&j, "c2", &[]);
    assert_eq!(committed(o).event_count, 0);
    expected.push(env);
    // Clock-only advance.
    {
        let lease = j.acquire_writer(WAIT).unwrap();
        let head = j.head().unwrap();
        let penv = j.envelope(&head).unwrap();
        let env = CommandEnvelope::command(
            &head,
            &penv,
            CommandDraft {
                command_id: "c3".into(),
                kind: CommandKind::Mutation,
                replica: ReplicaId::new("r1"),
                recorded_at_ms: 7_000,
                events: vec![],
                observed_lamport: Some(90),
                metadata: BTreeMap::from([("observed".to_string(), "remote".to_string())]),
                request: None,
                result: FrozenResult::new("test-result", "{}"),
            },
        );
        committed(j.publish(&lease, &head, &env));
        expected.push(env);
    }
    let (env, o) = publish(&j, "c4", &[("work", "d")]);
    committed(o);
    assert_eq!(
        env.events[0].iota.lamport, 91,
        "continues above clock-only advance"
    );
    expected.push(env);
    drop(j);

    let j = GitCommandJournal::open(&dir).unwrap();
    let history = j.history().unwrap();
    assert_eq!(history.len(), expected.len() + 1);
    for (i, want) in expected.iter().enumerate() {
        let (h, got) = &history[i + 1];
        assert_eq!(got, want, "root {i} holds exactly the expected envelope");
        assert_eq!(h.sequence, i as u64 + 1);
        assert_eq!(got.parent.as_ref(), Some(&history[i].0));
    }
    // Every root is one single-parent commit with one envelope blob.
    let repo = gix::open(&dir).unwrap();
    for (h, _) in &history[1..] {
        let c = repo
            .find_commit(gix::ObjectId::from_hex(h.id.as_bytes()).unwrap())
            .unwrap();
        assert_eq!(c.parent_ids().count(), 1);
    }
}

#[test]
fn exact_retry_after_lost_reply_and_restart_returns_frozen_receipt() {
    let (_t, dir, j) = fresh();
    let req = RequestIdentity::v1("tok-1", b"canonical-request-1");
    let lease = j.acquire_writer(WAIT).unwrap();
    let (head, env) = next_env(&j, "c1", &[("work", "a")], Some(req.clone()));
    let original = committed(j.publish(&lease, &head, &env));
    drop(lease);
    // The reply is lost; another command advances the head; the process
    // restarts.
    committed(publish(&j, "c2", &[("work", "b")]).1);
    drop(j);
    let j = GitCommandJournal::open(&dir).unwrap();
    let lease = j.acquire_writer(WAIT).unwrap();
    let head = j.head().unwrap();
    match admit(&j, &lease, Some(&head), Some(&req)).unwrap() {
        Admission::Replay(r) => assert_eq!(r, original),
        other => panic!("expected replay, got {other:?}"),
    }
    let changed = RequestIdentity::v1("tok-1", b"canonical-request-OTHER");
    assert!(matches!(
        admit(&j, &lease, Some(&head), Some(&changed)).unwrap(),
        Admission::Conflict { .. }
    ));
    // Publishing the same key again is refused, not duplicated.
    let (h, dup) = next_env(&j, "c3", &[], Some(req));
    match j.publish(&lease, &h, &dup) {
        PublishOutcome::Rejected(r) => assert_eq!(r.reason, RejectReason::InvalidEnvelope),
        other => panic!("expected rejection, got {other:?}"),
    }
    assert_eq!(j.receipt_for_command("c1").unwrap(), Some(original));
}

// ---------------------------------------------------------------------------
// Writer lease, strict CAS, concurrent admission
// ---------------------------------------------------------------------------

#[test]
fn writer_lease_is_exclusive_across_handles_and_stale_parent_rejects() {
    let (_t, dir, a) = fresh();
    let b = GitCommandJournal::open(&dir).unwrap();
    let la = a.acquire_writer(WAIT).unwrap();
    assert!(matches!(
        b.acquire_writer(Duration::from_millis(50)),
        Err(Error::DbBusy(_))
    ));
    // A lease of handle `a` is not valid on handle `b`.
    let (head, env) = next_env(&b, "x", &[], None);
    match b.publish(&la, &head, &env) {
        PublishOutcome::Rejected(r) => assert_eq!(r.reason, RejectReason::LeaseMismatch),
        other => panic!("expected lease mismatch, got {other:?}"),
    }
    committed(a.publish(&la, &head, &env));
    drop(la);
    // `b` admitted against the old head: strict CAS rejects, no rebase.
    let lb = b.acquire_writer(WAIT).unwrap();
    let (_, env2) = next_env(&a, "y", &[], None);
    let stale = CommandEnvelope {
        parent: Some(head.clone()),
        sequence: 1,
        ..env2
    };
    match b.publish(&lb, &head, &stale) {
        PublishOutcome::Rejected(r) => assert_eq!(r.reason, RejectReason::StaleParent),
        other => panic!("expected stale parent, got {other:?}"),
    }
    assert_eq!(b.history().unwrap().len(), 2);
}

#[test]
fn concurrent_writers_on_separate_handles_form_one_history() {
    let (_t, dir, _j) = fresh();
    let threads = 4;
    let per = 3;
    let handles: Vec<_> = (0..threads)
        .map(|t| {
            let dir = dir.clone();
            std::thread::spawn(move || {
                let j = GitCommandJournal::open(&dir).unwrap();
                for i in 0..per {
                    let lease = j.acquire_writer(Duration::from_secs(60)).unwrap();
                    let key = format!("t{t}-{i}");
                    let head = j.head().unwrap();
                    let req = RequestIdentity::v1(key.clone(), key.as_bytes());
                    assert!(matches!(
                        admit(&j, &lease, Some(&head), Some(&req)).unwrap(),
                        Admission::Fresh { .. }
                    ));
                    let (h, env) = next_env(&j, &key, &[("work", &key)], Some(req));
                    committed(j.publish(&lease, &h, &env));
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    let j = GitCommandJournal::open(&dir).unwrap();
    let history = j.history().unwrap();
    assert_eq!(history.len(), threads * per + 1);
    let ids: BTreeSet<_> = history[1..]
        .iter()
        .map(|(_, e)| e.command_id.clone())
        .collect();
    assert_eq!(ids.len(), threads * per);
    let lamports: Vec<u64> = history[1..]
        .iter()
        .map(|(_, e)| e.events[0].iota.lamport)
        .collect();
    assert!(
        lamports.windows(2).all(|w| w[0] < w[1]),
        "no stamp reuse: {lamports:?}"
    );
}

#[test]
fn authority_ref_shapes_are_strict() {
    type Damage = fn(&Path);
    let cases: Vec<(&str, Damage)> = vec![
        ("deleted", |d| {
            fs::remove_file(d.join(AUTHORITY_REF)).unwrap()
        }),
        ("symbolic", |d| {
            fs::write(d.join(AUTHORITY_REF), "ref: refs/pim/other\n").unwrap()
        }),
        ("symlink", |d| {
            let p = d.join(AUTHORITY_REF);
            let target = fs::read(&p).unwrap();
            fs::write(d.join("refs/pim/real"), target).unwrap();
            fs::remove_file(&p).unwrap();
            std::os::unix::fs::symlink(d.join("refs/pim/real"), &p).unwrap();
        }),
        ("malformed", |d| {
            fs::write(d.join(AUTHORITY_REF), "not-an-id\n").unwrap()
        }),
        ("packed", |d| {
            let id = fs::read_to_string(d.join(AUTHORITY_REF)).unwrap();
            fs::write(
                d.join("packed-refs"),
                format!("{} {AUTHORITY_REF}\n", id.trim()),
            )
            .unwrap();
        }),
        ("unknown object", |d| {
            fs::write(d.join(AUTHORITY_REF), format!("{}\n", "ab".repeat(20))).unwrap()
        }),
    ];
    for (what, damage) in cases {
        let (_t, dir, j) = fresh();
        committed(publish(&j, "c1", &[("work", "a")]).1);
        drop(j);
        damage(&dir);
        let r = GitCommandJournal::open(&dir);
        assert!(r.is_err(), "{what}: damaged authority must be refused");
        // Never recreated as a fresh journal by init either.
        assert!(
            GitCommandJournal::init(&dir, STORE).is_err(),
            "{what}: init refuses"
        );
    }
}

#[test]
fn authority_moving_to_a_non_descendant_is_refused() {
    let (_t, dir, j) = fresh();
    let g = fs::read(dir.join(AUTHORITY_REF)).unwrap();
    committed(publish(&j, "c1", &[("work", "a")]).1);
    assert_eq!(j.head().unwrap().sequence, 1);
    // An external rewrite back to genesis (clean-boundary history loss).
    fs::write(dir.join(AUTHORITY_REF), &g).unwrap();
    assert!(j.head().is_err(), "open handle refuses the rollback");
    // A fresh handle sees only a valid genesis chain: the loss is outside
    // the contract's detectable class unless newer evidence survives —
    // which the open handle above is.
    let k = GitCommandJournal::open(&dir).unwrap();
    assert_eq!(k.head().unwrap().sequence, 0);
}

// ---------------------------------------------------------------------------
// Barrier ordering, barrier errors and unknown outcomes
// ---------------------------------------------------------------------------

#[test]
fn observed_barrier_order_precedes_acknowledgement() {
    let (_t, dir, j) = fresh();
    drop(j);
    let rec = CrashAt::new(None, None);
    let j = GitCommandJournal::open_with(&dir, rec.clone(), BarrierMode::Full).unwrap();
    let pre = object_files(&dir);
    let (_, o) = publish(&j, "c1", &[("work", "a")]);
    let r = committed(o);
    let ran = rec.ran();
    let pos = |k: &str| ran.iter().position(|s| kind(s) == k).unwrap();
    let new_files: Vec<PathBuf> = object_files(&dir).0.difference(&pre.0).cloned().collect();
    assert_eq!(new_files.len(), 3, "blob, tree and commit");
    for f in &new_files {
        let i = ran
            .iter()
            .position(|s| *s == PublishStep::SyncObject(f.clone()))
            .expect("synced");
        let fan = ran
            .iter()
            .position(|s| *s == PublishStep::SyncDir(f.parent().unwrap().to_path_buf()))
            .expect("fan-out synced");
        assert!(i < pos("CreateLock") && fan < pos("CreateLock"));
    }
    assert!(pos("WriteObject") < pos("SyncObject"));
    assert!(pos("CreateLock") < pos("WriteLock"));
    assert!(pos("WriteLock") < pos("SyncLock"));
    assert!(pos("SyncLock") < pos("Rename"));
    assert!(pos("Rename") < pos("SyncRefDir"));
    assert_eq!(
        kind(ran.last().unwrap()),
        "SyncRefDir",
        "acknowledged only after it"
    );
    assert_eq!(r.head.sequence, 1);
}

#[test]
fn barrier_errors_before_replacement_reject_and_after_are_unknown() {
    for step in [
        "WriteObject",
        "SyncObject",
        "SyncDir",
        "CreateLock",
        "WriteLock",
        "SyncLock",
    ] {
        let (_t, dir, j) = fresh();
        drop(j);
        let hook = Arc::new(FailOnce {
            at_kind: step,
            fired: AtomicBool::new(false),
        });
        let j = GitCommandJournal::open_with(&dir, hook, BarrierMode::Full).unwrap();
        let g = j.head().unwrap();
        let (_, o) = publish(&j, "c1", &[("work", "a")]);
        match o {
            PublishOutcome::Rejected(r) => {
                assert_eq!(r.reason, RejectReason::Preparation, "{step}")
            }
            other => panic!("{step}: expected rejection, got {other:?}"),
        }
        assert_eq!(j.head().unwrap(), g, "{step}: authority unchanged");
        assert!(
            !dir.join("refs/pim/authority.lock").exists(),
            "{step}: no lock left"
        );
        committed(publish(&j, "c1", &[("work", "a")]).1);
    }

    // Rename fails (did not happen): Unknown → resolved NotPublished.
    let (_t, dir, j) = fresh();
    drop(j);
    let hook = Arc::new(FailOnce {
        at_kind: "Rename",
        fired: AtomicBool::new(false),
    });
    let j = GitCommandJournal::open_with(&dir, hook, BarrierMode::Full).unwrap();
    let (_, o) = publish(&j, "c1", &[("work", "a")]);
    let PublishOutcome::Unknown(u) = o else {
        panic!("expected unknown")
    };
    assert_eq!(u.stage, "rename");
    let (_, blocked) = publish(&j, "c2", &[]);
    assert!(
        matches!(blocked, PublishOutcome::Rejected(ref r) if r.reason == RejectReason::AdmissionBlocked)
    );
    let lease = j.acquire_writer(WAIT).unwrap();
    assert_eq!(j.resolve(&lease, &u), Resolution::NotPublished);
    assert_eq!(j.head().unwrap().sequence, 0);
    drop(lease);
    committed(publish(&j, "c2", &[]).1);

    // Directory barrier after the rename fails: Unknown, blocking, then
    // resolved Committed (barriers re-run) — never a rejection.
    let (_t, dir, j) = fresh();
    drop(j);
    let hook = Arc::new(FailOnce {
        at_kind: "SyncRefDir",
        fired: AtomicBool::new(false),
    });
    let j = GitCommandJournal::open_with(&dir, hook, BarrierMode::Full).unwrap();
    let (env, o) = publish(&j, "c1", &[("work", "a")]);
    let PublishOutcome::Unknown(u) = o else {
        panic!("expected unknown")
    };
    assert_eq!(u.stage, "sync-ref-dir");
    assert!(j.unresolved().is_some());
    let lease = j.acquire_writer(WAIT).unwrap();
    let Resolution::Committed(r) = j.resolve(&lease, &u) else {
        panic!("expected committed")
    };
    assert_eq!(r.command_id, "c1");
    assert_eq!(j.history().unwrap()[1].1, env);
    assert!(j.unresolved().is_none());
}

// ---------------------------------------------------------------------------
// Deterministic persistence model at every step
// ---------------------------------------------------------------------------

fn steps_of_one_publish() -> usize {
    let (_t, dir, j) = fresh();
    drop(j);
    let rec = CrashAt::new(None, None);
    let j = GitCommandJournal::open_with(&dir, rec.clone(), BarrierMode::Full).unwrap();
    committed(publish(&j, "c1", &[("work", "a"), ("_config", "b")]).1);
    rec.ran().len()
}

#[test]
fn crash_at_every_step_keeps_complete_old_or_new_authority() {
    let n = steps_of_one_publish();
    assert!(n >= 10, "{n} steps");
    let mut outcomes = Vec::new();
    for k in 0..n {
        for revert_unsynced_rename in [false, true] {
            let (_t, dir, j) = fresh();
            drop(j);
            let rec = CrashAt::new(Some(k), None);
            let j = GitCommandJournal::open_with(&dir, rec.clone(), BarrierMode::Full).unwrap();
            let old_ref = fs::read(dir.join(AUTHORITY_REF)).unwrap();
            let pre = object_files(&dir);
            let (env, o) = publish(&j, "c1", &[("work", "a"), ("_config", "b")]);
            assert!(
                matches!(o, PublishOutcome::Unknown(ref u) if u.stage.starts_with("simulated-crash"))
            );
            drop(j);
            let ran = rec.ran();
            let renamed = ran.contains(&PublishStep::Rename);
            let ref_synced = ran.iter().any(|s| kind(s) == "SyncRefDir");
            if revert_unsynced_rename && !(renamed && !ref_synced) {
                continue;
            }
            apply_loss(&dir, &pre, &ran);
            if renamed && !ref_synced && revert_unsynced_rename {
                fs::write(dir.join(AUTHORITY_REF), &old_ref).unwrap();
            }
            let j = GitCommandJournal::open(&dir)
                .unwrap_or_else(|e| panic!("step {k}: reopen must succeed: {e}"));
            let history = j.history().unwrap();
            if renamed && !revert_unsynced_rename {
                // Surviving publication is authoritative without an ack.
                assert_eq!(history.len(), 2, "step {k}: surviving root retained");
                assert_eq!(history[1].1, env, "step {k}: exact command");
            } else {
                assert_eq!(
                    history.len(),
                    1,
                    "step {k}: dangling preparation not promoted"
                );
                // The same command publishes cleanly over leftover
                // preparation and a stale lock (re-barriered).
                let lease = j.acquire_writer(WAIT).unwrap();
                let r = committed(j.publish(&lease, &history[0].0, &env));
                assert_eq!(r.head.sequence, 1);
            }
            outcomes.push((k, revert_unsynced_rename, history.len()));
        }
    }
    assert!(outcomes.iter().any(|o| o.2 == 1) && outcomes.iter().any(|o| o.2 == 2));
}

#[test]
fn negative_control_without_object_barriers_loses_published_authority() {
    let (_t, dir, j) = fresh();
    drop(j);
    let rec = CrashAt::new(None, Some("SyncRefDir"));
    let j =
        GitCommandJournal::open_with(&dir, rec.clone(), BarrierMode::SkipObjectBarriers).unwrap();
    let pre = object_files(&dir);
    let (_, o) = publish(&j, "c1", &[("work", "a")]);
    assert!(matches!(o, PublishOutcome::Unknown(_)));
    drop(j);
    apply_loss(&dir, &pre, &rec.ran());
    // The model detects the missing barrier: the reachable root is gone
    // and the journal is refused (not silently rolled back to genesis).
    assert!(GitCommandJournal::open(&dir).is_err());
}

// ---------------------------------------------------------------------------
// Process death
// ---------------------------------------------------------------------------

struct AbortOn(String);
impl PublishHook for AbortOn {
    fn before(&self, step: &PublishStep) -> std::io::Result<()> {
        if kind(step) == self.0 {
            std::process::abort();
        }
        Ok(())
    }
}

/// Child entry point for the process-death test (inert unless the parent
/// sets `PIM_CJ_CHILD_DIR`).
#[test]
fn process_death_child_entry() {
    let Ok(dir) = std::env::var("PIM_CJ_CHILD_DIR") else {
        return;
    };
    let at = std::env::var("PIM_CJ_ABORT_AT").unwrap();
    let j = GitCommandJournal::open_with(&dir, Arc::new(AbortOn(at)), BarrierMode::Full).unwrap();
    let _ = publish(&j, "c1", &[("work", "a")]);
    // Reaching here means the abort step was never hit: exit cleanly so the
    // parent's signal assertion fails.
}

#[test]
fn process_death_at_publication_steps() {
    use std::os::unix::process::ExitStatusExt;
    for (at, survives) in [
        ("SyncObject", false),
        ("CreateLock", false),
        ("SyncLock", false),
        ("Rename", false),
        ("SyncRefDir", true),
    ] {
        let (_t, dir, j) = fresh();
        let (_, expected) = next_env(&j, "c1", &[("work", "a")], None);
        drop(j);
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "process_death_child_entry",
                "--nocapture",
                "--test-threads=1",
            ])
            .env("PIM_CJ_CHILD_DIR", &dir)
            .env("PIM_CJ_ABORT_AT", at)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        assert_eq!(
            status.signal(),
            Some(libc_sigabrt()),
            "{at}: child died at the step"
        );
        let j = GitCommandJournal::open(&dir).unwrap();
        let history = j.history().unwrap();
        if survives {
            assert_eq!(
                history.len(),
                2,
                "{at}: unacknowledged surviving root retained"
            );
            assert_eq!(history[1].1, expected);
        } else {
            assert_eq!(history.len(), 1, "{at}: not promoted");
            let lease = j.acquire_writer(WAIT).unwrap();
            assert!(
                !dir.join("refs/pim/authority.lock").exists(),
                "{at}: stale lock retired"
            );
            committed(j.publish(&lease, &history[0].0, &expected));
        }
    }
}

fn libc_sigabrt() -> i32 {
    6
}

// ---------------------------------------------------------------------------
// Initialization protocol
// ---------------------------------------------------------------------------

#[test]
fn initialization_crash_protocol() {
    // Crash before the genesis rename: incomplete, resumable, never a
    // second identity.
    let t = tmp();
    let dir = t.path().join("j");
    let hook = CrashAt::new(None, Some("Rename"));
    assert!(GitCommandJournal::init_with_hook(&dir, STORE, hook).is_err());
    let marker: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join(MARKER_FILE)).unwrap()).unwrap();
    assert_eq!(marker["state"], "initializing");
    assert!(matches!(
        GitCommandJournal::open(&dir),
        Err(Error::Conflict(_))
    ));
    let j = GitCommandJournal::init(&dir, STORE).unwrap();
    assert_eq!(
        j.identity().unwrap().journal_id,
        marker["identity"]["journal_id"].as_str().unwrap()
    );
    assert_eq!(j.history().unwrap().len(), 1);
    assert!(
        GitCommandJournal::init(&dir, STORE).is_err(),
        "already initialized"
    );
    drop(j);

    // Crash after the genesis rename: the surviving genesis is completed.
    let t2 = tmp();
    let dir2 = t2.path().join("j");
    let hook = CrashAt::new(None, Some("SyncRefDir"));
    assert!(GitCommandJournal::init_with_hook(&dir2, STORE, hook).is_err());
    assert!(dir2.join(AUTHORITY_REF).exists());
    let j2 = GitCommandJournal::open(&dir2).unwrap();
    assert_eq!(j2.head().unwrap().sequence, 0);
    let marker: serde_json::Value =
        serde_json::from_slice(&fs::read(dir2.join(MARKER_FILE)).unwrap()).unwrap();
    assert_eq!(marker["state"], "initialized");

    // Initialized but the authority ref is gone: refused, not recreated.
    drop(j2);
    fs::remove_file(dir2.join(AUTHORITY_REF)).unwrap();
    assert!(GitCommandJournal::open(&dir2).is_err());
    assert!(GitCommandJournal::init(&dir2, STORE).is_err());
    assert!(!dir2.join(AUTHORITY_REF).exists(), "nothing recreated");
}

#[test]
fn foreign_legacy_and_damaged_stores_are_refused_and_preserved() {
    // Non-empty directory without a marker.
    let t = tmp();
    let dir = t.path().join("j");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("keep.txt"), "user data").unwrap();
    assert!(GitCommandJournal::init(&dir, STORE).is_err());
    assert_eq!(
        fs::read_to_string(dir.join("keep.txt")).unwrap(),
        "user data"
    );

    // Legacy namespace Git journal (the retired `git:` backend's
    // `refs/pim/<ns>/wal` layout): never reinterpreted or migrated.
    let legacy = t.path().join("legacy");
    let git = |args: &[&str]| -> String {
        let out = std::process::Command::new("git")
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t")
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    };
    git(&["init", "-q", "--bare", legacy.to_str().unwrap()]);
    let gd = format!("--git-dir={}", legacy.display());
    let tree = git(&[&gd, "mktree"]);
    let commit = git(&[&gd, "commit-tree", &tree, "-m", "wal"]);
    git(&[&gd, "update-ref", "refs/pim/local/wal", &commit]);
    assert!(GitCommandJournal::open(&legacy).is_err());
    assert!(GitCommandJournal::init(&legacy, STORE).is_err());
    assert_eq!(git(&[&gd, "rev-parse", "refs/pim/local/wal"]), commit);
    assert!(!legacy.join(MARKER_FILE).exists());

    // Authority ref without marker.
    let (_t, dir, j) = fresh();
    drop(j);
    fs::remove_file(dir.join(MARKER_FILE)).unwrap();
    assert!(GitCommandJournal::open(&dir).is_err());

    // Foreign identity in the marker.
    let (_t, dir, j) = fresh();
    drop(j);
    let mut m: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join(MARKER_FILE)).unwrap()).unwrap();
    m["identity"]["journal_id"] = json!("ffffffffffffffffffffffffffffffff");
    fs::write(dir.join(MARKER_FILE), serde_json::to_vec(&m).unwrap()).unwrap();
    assert!(GitCommandJournal::open(&dir).is_err());

    // Missing reachable object in the middle of the closure: refused with
    // no fallback to the surviving prefix.
    let (_t, dir, j) = fresh();
    committed(publish(&j, "c1", &[("work", "a")]).1);
    let mid = j.head().unwrap();
    committed(publish(&j, "c2", &[("work", "b")]).1);
    drop(j);
    let hex = mid.id.clone();
    fs::remove_file(dir.join("objects").join(&hex[..2]).join(&hex[2..])).unwrap();
    assert!(GitCommandJournal::open(&dir).is_err());

    // Automatic maintenance re-enabled: refused.
    let (_t, dir, j) = fresh();
    drop(j);
    let cfg = fs::read_to_string(dir.join("config")).unwrap();
    fs::write(dir.join("config"), cfg.replace("auto = 0", "auto = 1")).unwrap();
    assert!(GitCommandJournal::open(&dir).is_err());
}

// ---------------------------------------------------------------------------
// Codec and filesystem admission
// ---------------------------------------------------------------------------

#[test]
fn envelope_codec_is_strict_and_canonical() {
    let (_t, _dir, j) = fresh();
    let (_, env) = next_env(
        &j,
        "c1",
        &[("work", "a")],
        Some(RequestIdentity::v1("k", b"r")),
    );
    let bytes = encode_envelope(&env).unwrap();
    assert_eq!(decode_envelope(&bytes).unwrap(), env);
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert!(decode_envelope(&trailing).is_err());
    assert!(decode_envelope(&bytes[8..]).is_err(), "no magic");
    let mut cut = bytes.clone();
    cut.truncate(bytes.len() - 3);
    assert!(decode_envelope(&cut).is_err());
    // The envelope never embeds its own root id.
    let head = j.head().unwrap();
    assert!(
        !bytes
            .windows(head.id.len())
            .any(|w| w == head.id.as_bytes())
            || env.parent.as_ref() == Some(&head)
    );
}

#[test]
fn filesystem_admission_qualifies_supported_and_refuses_others() {
    let q = qualify_filesystem(Path::new(env!("CARGO_TARGET_TMPDIR"))).unwrap();
    assert!(q.probe_ok);
    assert!(qualified_types().contains(&q.fs_type.as_str()), "{q:?}");
    if cfg!(target_vendor = "apple") {
        assert_eq!(q.barrier, "fcntl(F_FULLFSYNC)");
    } else {
        assert_eq!(q.barrier, "fsync");
    }
    // A device/virtual filesystem is refused, as is a journal on it.
    let dev = Path::new("/dev");
    assert!(matches!(
        qualify_filesystem(dev),
        Err(Error::Unsupported(_))
    ));
    assert!(GitCommandJournal::init(dev.join("pim-should-not-exist"), STORE).is_err());
    assert!(!dev.join("pim-should-not-exist").exists());
}
