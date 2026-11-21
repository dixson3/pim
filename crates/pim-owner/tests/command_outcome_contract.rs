//! command_outcome_contract: durable command outcomes through the owner
//! (plan `ladybugdb-journal-authority`, node `owner-client-outcomes`;
//! journal-authority contract section 4).
//!
//! Every assertion about what was committed is checked against an
//! independent oracle: the store's Git command journal read directly
//! (`LadybugStore::journal_head_at` / `journal_history_at`), never the
//! owner's own report.
//!
//! * Client-generated immutable command tokens, bound once at `begin` and
//!   carried through commit, reconnect and status lookup.
//! * Begin/commit key substitution is a typed rejection; same key + same
//!   digest replays the frozen receipt without execution; same key +
//!   different digest conflicts.
//! * Durable receipts reach the caller for explicit, implicit and
//!   zero-event commands.
//! * A lost reply (owner death after or before the commit) is resolved
//!   under the retained token, exactly once.
//! * Committed-but-unapplied commands are `committed_pending`; further
//!   writes are blocked (`AdmissionBlocked`), default reads are a typed
//!   `not_current`, request status stays available, and a restarted owner
//!   applies the command without re-executing it.
//! * Maintenance acceptance and completion are distinct journal commands.
//! * Reads report journal/applied heads bound inside one native snapshot.
//! * Independent stores and legacy stores keep their behaviour.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use pim_core::appspec::readiness::{GateRule, ReadinessQuery};
use pim_core::authority::{CommandEnvelope, CommandKind, CommandOutcome, HeadId, RejectReason};
use pim_core::model::Props;
use pim_core::{AppSpec, GraphRead, Mutation, Namespace, NodeId, Transactional};
use pim_ladybug::LadybugStore;
use pim_owner::client::{OwnerCommand, token_key};
use pim_owner::wire::{BeginResult, MaintenanceStatusResult, RequestKey, StatusResult};
use pim_owner::{Client, ClientOptions, OwnerError, RemoteSession, Runtime};
use serde_json::{Value, json};

const BIN: &str = env!("CARGO_BIN_EXE_pim-owner");
const ISSUE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../apps/compat/issue.toml"
));

struct Env {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    rt: PathBuf,
    st: PathBuf,
    stores: std::sync::Mutex<Vec<PathBuf>>,
    children: std::sync::Mutex<Vec<Child>>,
}

impl Env {
    fn new() -> Env {
        let tmp = tempfile::Builder::new()
            .prefix("co")
            .tempdir_in("/tmp")
            .unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        Env {
            rt: root.join("rt"),
            st: root.join("st"),
            root,
            _tmp: tmp,
            stores: Default::default(),
            children: Default::default(),
        }
    }

    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(BIN);
        c.args(args)
            .env("PIM_OWNER_RUNTIME_DIR", &self.rt)
            .env("PIM_OWNER_STATE_DIR", &self.st)
            .env_remove("PIM_OWNER_FAULT")
            .stdin(Stdio::null());
        c
    }

    fn init(&self, name: &str, journal: bool) -> PathBuf {
        let p = self.root.join(name);
        let mut args = vec!["init", "--store-dir", p.to_str().unwrap()];
        // Journal authority is the default format; the legacy
        // native-authoritative store must be requested explicitly.
        args.push(if journal {
            "--journal"
        } else {
            "--legacy-native"
        });
        let out = self.cmd(&args).output().unwrap();
        assert!(out.status.success(), "init: {out:?}");
        self.stores.lock().unwrap().push(p.clone());
        p
    }

    /// Start an owner explicitly (optionally with a test-only fault);
    /// returns its index in `children`.
    fn serve(&self, store: &Path, fault: Option<&str>) -> usize {
        use std::io::{BufRead, BufReader};
        let mut c = self.cmd(&[
            "serve",
            "--store-dir",
            store.to_str().unwrap(),
            "--idle-timeout-ms",
            "60000",
        ]);
        c.stdout(Stdio::piped()).stderr(Stdio::null());
        if let Some(f) = fault {
            c.env("PIM_OWNER_FAULT", f);
        }
        let mut child = c.spawn().unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.as_mut().unwrap())
            .read_line(&mut line)
            .unwrap();
        let ready: Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(ready["ready"], json!(true), "{ready}");
        let mut c = self.children.lock().unwrap();
        c.push(child);
        c.len() - 1
    }

    /// Wait (bounded) for the explicitly started owner `idx` to exit and
    /// return its exit code. A replacement owner auto-started by the
    /// client's resolution may hold the store meanwhile.
    fn wait_child(&self, idx: usize) -> Option<i32> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(st) = self.children.lock().unwrap()[idx].try_wait().unwrap() {
                return st.code();
            }
            assert!(Instant::now() < deadline, "faulted owner did not exit");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn opts(&self, replica: &str) -> ClientOptions {
        let mut o = ClientOptions::new(replica);
        o.runtime = Some(Runtime::at(self.rt.clone(), self.st.clone()).unwrap());
        o.owner = Some(OwnerCommand::new(BIN, &["serve"]).unwrap());
        o.serve_args = vec!["--idle-timeout-ms".into(), "60000".into()];
        o
    }

    fn client(&self, store: &Path, replica: &str) -> Client {
        Client::connect(store, self.opts(replica)).unwrap()
    }

    fn session(&self, store: &Path, replica: &str) -> RemoteSession {
        self.client(store, replica).into_session()
    }

    fn stop(&self, store: &Path) {
        let _ = self
            .cmd(&[
                "stop",
                "--store-dir",
                store.to_str().unwrap(),
                "--wait-ms",
                "5000",
            ])
            .stdout(Stdio::null())
            .status();
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        for s in self.stores.lock().unwrap().iter() {
            if s.exists() {
                self.stop(s);
            }
        }
        for c in self.children.lock().unwrap().iter_mut() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

fn ns(s: &str) -> Namespace {
    Namespace::new(s)
}

fn titled(t: &str) -> Props {
    serde_json::from_value(json!({ "title": t })).unwrap()
}

fn tasks(titles: &[&str]) -> Vec<Mutation> {
    titles
        .iter()
        .map(|t| Mutation::create("task", titled(t)))
        .collect()
}

/// Independent oracle: the authority head read straight from the journal.
fn head(store: &Path) -> HeadId {
    LadybugStore::journal_head_at(store).unwrap()
}

/// Independent oracle: the validated authoritative history.
fn history(store: &Path) -> Vec<(HeadId, CommandEnvelope)> {
    LadybugStore::journal_history_at(store).unwrap()
}

/// Envelopes published under request key `key`.
fn published_under(store: &Path, key: &str) -> Vec<(HeadId, CommandEnvelope)> {
    history(store)
        .into_iter()
        .filter(|(_, e)| e.request.as_ref().is_some_and(|r| r.key == key))
        .collect()
}

fn command_outcome(e: OwnerError) -> CommandOutcome {
    match e {
        OwnerError::Command(o) => *o,
        other => panic!("expected a typed command outcome, got {other:?}"),
    }
}

#[test]
fn explicit_transaction_binds_a_client_token_and_returns_the_durable_receipt() {
    let env = Env::new();
    let store = env.init("s", true);
    let mut s = env.session(&store, "w");
    assert!(s.is_journal());
    let before = head(&store);

    s.begin().unwrap();
    let token = s.bound_token().cloned().expect("token generated at begin");
    assert!(token.id.starts_with("cmd-"));
    let created = s.apply(&ns("work"), tasks(&["a", "b"])).unwrap().created;
    let report = s.commit().unwrap();
    let receipt = report.receipt.expect("durable receipt reaches the caller");

    // Independent oracle: exactly one new root, carrying this token, the
    // exact original events and the receipt's identity.
    let after = head(&store);
    assert_eq!(after.sequence, before.sequence + 1);
    assert_eq!(receipt.head, after);
    let under = published_under(&store, &token.id);
    assert_eq!(under.len(), 1);
    let (h, env_) = &under[0];
    assert_eq!(h, &after);
    assert_eq!(env_.command_id, receipt.command_id);
    assert_eq!(env_.events.len(), 2);
    assert_eq!(receipt.event_count, 2);
    let ids: Vec<NodeId> = env_.events.iter().map(|e| e.iota.target).collect();
    assert_eq!(ids, created);
    assert_eq!(s.last_token(), Some(&token));
    assert!(s.bound_token().is_none(), "token is unbound after commit");

    // Status lookup by the retained token returns the same receipt.
    match s.request_status(&token.id).unwrap() {
        StatusResult::Committed { receipt: r } => assert_eq!(r.receipt.as_deref(), Some(&receipt)),
        other => panic!("{other:?}"),
    }

    // Exact retry (same token, same digest): frozen receipt, no execution.
    match s.begin_request(token.clone()).unwrap() {
        BeginResult::Replayed { receipt: r } => assert_eq!(r.receipt.as_deref(), Some(&receipt)),
        other => panic!("{other:?}"),
    }
    assert!(!s.in_transaction());
    assert_eq!(head(&store), after, "replay published nothing");
}

#[test]
fn key_substitution_and_digest_conflict_are_typed_rejections_that_publish_nothing() {
    let env = Env::new();
    let store = env.init("s", true);
    let mut s = env.session(&store, "w");
    let k1 = token_key("cmd-substitution-1");
    let k2 = token_key("cmd-substitution-2");
    let before = head(&store);

    assert_eq!(s.begin_request(k1.clone()).unwrap(), BeginResult::Begun);
    s.apply(&ns("work"), tasks(&["x"])).unwrap();
    let o = command_outcome(s.commit_request(Some(k2.clone()), None).unwrap_err());
    match &o {
        CommandOutcome::Rejected { rejection } => {
            assert_eq!(rejection.reason, RejectReason::KeySubstitution)
        }
        other => panic!("{other:?}"),
    }
    let core: pim_core::Error = OwnerError::Command(Box::new(o)).into();
    assert_eq!(core.code(), "command_rejected");
    assert_eq!(core.exit_code(), 4);
    assert!(
        core.command_outcome().is_some(),
        "outcome survives into core"
    );
    assert!(!s.in_transaction());
    assert_eq!(head(&store), before, "rejection published nothing");
    for k in [&k1, &k2] {
        assert_eq!(
            s.request_status(&k.id).unwrap(),
            StatusResult::Unknown,
            "{}",
            k.id
        );
    }

    // Commit k1 for real, then reuse its id with different content.
    assert_eq!(s.begin_request(k1.clone()).unwrap(), BeginResult::Begun);
    s.apply(&ns("work"), tasks(&["y"])).unwrap();
    s.commit_request(None, None).unwrap();
    let committed = head(&store);
    let conflicting = RequestKey {
        id: k1.id.clone(),
        digest: "different-canonical-request".into(),
    };
    let e = s.begin_request(conflicting).unwrap_err();
    assert_eq!(e.code(), "conflict", "{e}");
    assert!(!s.in_transaction());
    assert_eq!(head(&store), committed, "conflict executed nothing");
    assert_eq!(published_under(&store, &k1.id).len(), 1);
}

#[test]
fn zero_event_and_implicit_commands_keep_their_durable_receipts() {
    let env = Env::new();
    let store = env.init("s", true);
    let mut s = env.session(&store, "w");

    // A keyed command with no events is a receipt-only envelope.
    let k = token_key("cmd-noop");
    let before = head(&store);
    assert_eq!(s.begin_request(k.clone()).unwrap(), BeginResult::Begun);
    let c = s.commit_request(None, None).unwrap();
    let r = c.receipt.expect("receipt for a zero-event command");
    assert_eq!(r.event_count, 0);
    let under = published_under(&store, &k.id);
    assert_eq!(under.len(), 1);
    assert!(under[0].1.events.is_empty());
    assert_eq!(under[0].0.sequence, before.sequence + 1);
    match s.begin_request(k.clone()).unwrap() {
        BeginResult::Replayed { receipt } => assert_eq!(receipt.receipt.as_deref(), Some(&r)),
        other => panic!("{other:?}"),
    }
    assert_eq!(head(&store).sequence, before.sequence + 1);

    // An implicit (outside-a-transaction) apply gets its own token and
    // returns its durable commit.
    let rep = s.apply(&ns("work"), tasks(&["i1", "i2", "i3"])).unwrap();
    let commit = rep.commit.expect("implicit apply keeps its commit report");
    let receipt = commit.receipt.expect("implicit apply keeps its receipt");
    let token = s.last_token().cloned().unwrap();
    assert_eq!(receipt.head, head(&store));
    assert_eq!(
        receipt.request.as_ref().map(|q| q.key.as_str()),
        Some(token.id.as_str())
    );
    let under = published_under(&store, &token.id);
    assert_eq!(under.len(), 1);
    assert_eq!(under[0].1.events.len(), 3);
    assert_eq!(rep.created.len(), 3);
}

#[test]
fn a_lost_reply_after_commit_resolves_to_the_frozen_receipt_exactly_once() {
    let env = Env::new();
    let store = env.init("s", true);
    let faulted = env.serve(&store, Some("exit-after-commit"));
    let mut s = env.session(&store, "w");
    let before = head(&store);
    s.begin().unwrap();
    let token = s.bound_token().cloned().unwrap();
    s.apply(&ns("work"), tasks(&["lost"])).unwrap();
    // The owner commits, then dies before replying. The client resolves
    // the outcome under the retained token on a new owner.
    let report = s.commit().unwrap();
    assert_eq!(env.wait_child(faulted), Some(87), "died after commit");
    let receipt = report.receipt.expect("resolved to the frozen receipt");
    assert_eq!(head(&store).sequence, before.sequence + 1, "exactly once");
    assert_eq!(receipt.head, head(&store));
    let under = published_under(&store, &token.id);
    assert_eq!(under.len(), 1, "no re-execution under the token");
    assert_eq!(under[0].1.command_id, receipt.command_id);
    // The session keeps working on the resolved connection.
    s.apply(&ns("work"), tasks(&["after"])).unwrap();
    assert_eq!(head(&store).sequence, before.sequence + 2);
}

#[test]
fn a_lost_reply_before_commit_resolves_to_a_typed_rejection() {
    let env = Env::new();
    let store = env.init("s", true);
    let faulted = env.serve(&store, Some("exit-before-commit"));
    let mut s = env.session(&store, "w");
    let before = head(&store);
    s.begin().unwrap();
    let token = s.bound_token().cloned().unwrap();
    s.apply(&ns("work"), tasks(&["never"])).unwrap();
    let e = s.commit().unwrap_err();
    assert_eq!(env.wait_child(faulted), Some(86), "died before commit");
    match e.command_outcome() {
        Some(CommandOutcome::Rejected { rejection }) => {
            assert_eq!(rejection.reason, RejectReason::Preparation)
        }
        other => panic!("expected a typed rejection, got {other:?} ({e})"),
    }
    assert_eq!(head(&store), before, "nothing published");
    assert!(published_under(&store, &token.id).is_empty());
    assert_eq!(s.last_token(), Some(&token), "token retained for status");
    assert_eq!(s.request_status(&token.id).unwrap(), StatusResult::Unknown);
}

#[test]
fn pending_materialization_blocks_writes_and_refuses_stale_reads_until_applied() {
    let env = Env::new();
    let store = env.init("s", true);
    {
        let mut s = env.session(&store, "w");
        s.apply(&ns("work"), tasks(&["base"])).unwrap();
    }
    env.stop(&store);
    let base = head(&store);

    env.serve(&store, Some("native-after-writes"));
    let mut s = env.session(&store, "w");
    s.begin().unwrap();
    let token = s.bound_token().cloned().unwrap();
    let created = s.apply(&ns("work"), tasks(&["pending"])).unwrap().created;
    let e = s.commit().unwrap_err();
    let receipt = match e.command_outcome() {
        Some(CommandOutcome::CommittedPending { receipt, .. }) => receipt.clone(),
        other => panic!("expected committed_pending, got {other:?} ({e})"),
    };
    assert_eq!(e.code(), "committed_pending");
    assert_eq!(e.exit_code(), 7);
    // Durably committed: the journal advanced, under this token.
    let committed = head(&store);
    assert_eq!(committed.sequence, base.sequence + 1);
    assert_eq!(receipt.head, committed);
    assert_eq!(published_under(&store, &token.id).len(), 1);

    // New writes are blocked, not validated against stale graph state.
    let e = s.begin().unwrap_err();
    match e.command_outcome() {
        Some(CommandOutcome::Rejected { rejection }) => {
            assert_eq!(rejection.reason, RejectReason::AdmissionBlocked)
        }
        other => panic!("expected AdmissionBlocked, got {other:?} ({e})"),
    }
    assert!(!s.in_transaction());
    let e = s.apply(&ns("work"), tasks(&["blocked"])).unwrap_err();
    assert!(
        matches!(
            e.command_outcome(),
            Some(CommandOutcome::Rejected { rejection })
                if rejection.reason == RejectReason::AdmissionBlocked
        ),
        "{e}"
    );
    assert_eq!(head(&store), committed, "blocked writes published nothing");

    // Default reads: a typed availability result after the bounded
    // catch-up attempt, never stale data or an empty answer.
    let e = s.node(&created[0]).unwrap_err();
    match e {
        pim_core::Error::NotCurrent { journal, applied } => {
            assert_eq!(journal, committed.sequence);
            assert_eq!(applied, base.sequence);
        }
        other => panic!("expected not_current, got {other:?}"),
    }
    assert_eq!(
        pim_core::Error::NotCurrent {
            journal: 1,
            applied: 0
        }
        .exit_code(),
        5
    );
    // Read-only request status stays available during native failure.
    match s.request_status(&token.id).unwrap() {
        StatusResult::Committed { receipt: r } => assert_eq!(r.receipt.as_deref(), Some(&receipt)),
        other => panic!("{other:?}"),
    }
    drop(s);
    env.stop(&store);
    for c in env.children.lock().unwrap().iter_mut() {
        let _ = c.kill();
        let _ = c.wait();
    }

    // A healthy owner applies the committed command without re-executing.
    let mut r = env.session(&store, "r");
    let heads = r
        .with_client(|c| c.heads())
        .unwrap()
        .expect("journal store reports heads");
    assert_eq!(heads.journal, committed);
    assert_eq!(heads.applied, committed);
    let n = r
        .node(&created[0])
        .unwrap()
        .expect("applied after recovery");
    assert_eq!(n.id, created[0]);
    assert_eq!(head(&store), committed, "recovery published nothing");
    assert_eq!(published_under(&store, &token.id).len(), 1);
    r.apply(&ns("work"), tasks(&["unblocked"])).unwrap();
    assert_eq!(head(&store).sequence, committed.sequence + 1);
}

#[test]
fn maintenance_acceptance_and_completion_are_distinct_journal_commands() {
    let env = Env::new();
    let store = env.init("s", true);
    let mut c = env.client(&store, "m");
    let before = head(&store);
    assert_eq!(
        c.maintenance_status("ck-1", "checkpoint").unwrap(),
        MaintenanceStatusResult::Unknown
    );
    let v = c.checkpoint("ck-1").unwrap();
    assert_eq!(v["journaled"], json!(true));
    assert_eq!(v["replayed"], json!(false));
    assert_eq!(v["result"]["ok"], json!(true), "{v}");
    let (accepted, completed) = match c.maintenance_status("ck-1", "checkpoint").unwrap() {
        MaintenanceStatusResult::Completed {
            accepted,
            completed,
        } => (accepted, completed),
        other => panic!("{other:?}"),
    };
    assert_eq!(accepted.head.sequence, before.sequence + 1);
    assert_eq!(completed.head.sequence, before.sequence + 2);
    // Independent oracle: two event-free maintenance envelopes, accepted
    // strictly before completed, deterministic operation/target/version.
    let h = history(&store);
    let phases: Vec<(u64, String)> = h
        .iter()
        .filter_map(|(id, e)| match &e.kind {
            CommandKind::Maintenance {
                operation,
                target,
                version,
                phase,
            } => {
                assert_eq!(
                    (operation.as_str(), target.as_str(), *version),
                    ("checkpoint", "native", 1)
                );
                assert!(e.events.is_empty());
                Some((id.sequence, phase.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        phases,
        vec![
            (before.sequence + 1, "accepted".to_string()),
            (before.sequence + 2, "completed".to_string())
        ]
    );
    // Exact retry replays; nothing new is published.
    let again = c.checkpoint("ck-1").unwrap();
    assert_eq!(again["replayed"], json!(true));
    assert_eq!(head(&store).sequence, before.sequence + 2);
    // Unknown operation names are refused.
    assert_eq!(
        c.maintenance_status("ck-1", "vacuum").unwrap_err().code(),
        "invalid_args"
    );
}

#[test]
fn reads_report_journal_and_applied_heads_bound_inside_one_snapshot() {
    let env = Env::new();
    let store = env.init("s", true);
    let spec = AppSpec::from_toml(ISSUE).unwrap();
    let q = ReadinessQuery {
        spec,
        ns: ns("work"),
        gate: GateRule::ResolvedOrSatisfiedAt { now_ms: 1 },
        display: true,
        title_props: vec!["title".into()],
    };
    let stop = AtomicBool::new(false);
    let mut w = env.session(&store, "w");
    let r = env.session(&store, "r");
    std::thread::scope(|sc| {
        let writer = sc.spawn(|| {
            for i in 0..25 {
                let t1 = format!("a{i}");
                let t2 = format!("b{i}");
                w.apply(&ns("work"), tasks(&[&t1, &t2])).unwrap();
            }
            stop.store(true, Ordering::SeqCst);
        });
        let mut observed = 0;
        while !stop.load(Ordering::SeqCst) || observed < 3 {
            let at = r.with_client(|c| c.readiness_at(&q)).unwrap();
            let heads = at.heads.expect("journal store reports heads");
            assert!(heads.applied.sequence >= heads.journal.sequence);
            // The data is exactly the applied head's state: count the
            // creates in `work` the authoritative history holds up to it.
            let expected = history(&store)
                .iter()
                .filter(|(h, _)| h.sequence <= heads.applied.sequence)
                .flat_map(|(_, e)| e.events.iter())
                .filter(|e| e.ns == ns("work") && e.iota.op.is_create())
                .count();
            assert_eq!(
                at.view.report.nodes.len(),
                expected,
                "snapshot at {:?} is never half-observed",
                heads.applied
            );
            assert!(head(&store).sequence >= heads.applied.sequence);
            observed += 1;
        }
        writer.join().unwrap();
    });
    let h = r.with_client(|c| c.heads()).unwrap().unwrap();
    assert_eq!(h.journal, head(&store));
    assert_eq!(h.applied, head(&store));
}

#[test]
fn independent_stores_and_legacy_stores_keep_their_behaviour() {
    let env = Env::new();
    let a = env.init("a", true);
    let b = env.init("b", true);
    let legacy = env.init("legacy", false);
    let mut sa = env.session(&a, "w");
    let sb = env.session(&b, "w");
    let hb = head(&b);
    sa.apply(&ns("work"), tasks(&["only-a"])).unwrap();
    assert_eq!(head(&b), hb, "store b is independent");
    let (ua, ub) = (
        sa.with_client(|c| c.welcome().store_uuid.clone()),
        sb.with_client(|c| c.welcome().store_uuid.clone()),
    );
    assert_ne!(ua, ub);
    let (pa, pb) = (
        sa.with_client(|c| c.welcome().pid),
        sb.with_client(|c| c.welcome().pid),
    );
    assert_ne!(pa, pb, "one owner per store");

    // Legacy native-authoritative store: unchanged unkeyed protocol, no
    // journal receipt, never opened through the journal path.
    let mut sl = env.session(&legacy, "w");
    assert!(!sl.is_journal());
    sl.begin().unwrap();
    assert!(sl.bound_token().is_none());
    sl.apply(&ns("work"), tasks(&["l"])).unwrap();
    assert!(sl.commit().unwrap().receipt.is_none());
    assert!(LadybugStore::journal_head_at(&legacy).is_err());
    let none = sl.with_client(|c| c.heads()).unwrap();
    assert!(none.is_none());
}

#[test]
fn unknown_outcomes_have_their_own_code_and_exit() {
    use pim_core::authority::UnknownPublication;
    let o = CommandOutcome::AuthorityOutcomeUnknown {
        publication: UnknownPublication {
            journal_id: "j".into(),
            command_id: "c".into(),
            sequence: 3,
            expected_parent: HeadId {
                sequence: 2,
                id: "p".into(),
            },
            candidate: "x".into(),
            stage: "ref-barrier".into(),
            detail: "fsync failed".into(),
        },
    };
    let e = pim_core::Error::CommandOutcome(Box::new(o.clone()));
    assert_eq!(e.code(), "authority_outcome_unknown");
    assert_eq!(e.exit_code(), 6);
    // Owner wire round trip keeps the structured outcome.
    let w = pim_owner::wire::WireError::from_core(&e);
    assert_eq!(w.outcome.as_deref(), Some(&o));
    let back: pim_core::Error = OwnerError::from_wire(w).into();
    assert_eq!(back.command_outcome(), Some(&o));
}
