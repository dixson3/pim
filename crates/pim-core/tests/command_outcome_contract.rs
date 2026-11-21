//! Command outcome contract (journal-authority architecture).
//!
//! Checks the backend-independent command protocol of
//! `pim_core::authority` against the volatile `MemoryCommandJournal`, with
//! an independent oracle for expected history: every expected envelope is
//! recorded by the test as it is built, and the published chain is compared
//! against that record (command ids, sequences, parents, exact events,
//! clocks and frozen results), not only against itself.
//!
//! Covered: envelope construction (ordinals, namespaces, resulting clocks,
//! clock-only advances, receipt-only commands), successor/genesis/chain
//! validation, strict expected-parent publication, the four caller outcomes
//! and their classification, unknown-publication resolution (published,
//! not published, still unknown), exact retry replay, key/digest conflict,
//! the native-applied-head admission gate, lease ownership and concurrent
//! admission serialization.

use std::collections::BTreeMap;
use std::sync::{Arc, Barrier, Mutex};
use std::thread;
use std::time::Duration;

use pim_core::authority::{
    Admission, ClockState, CommandDraft, CommandEnvelope, CommandJournal, CommandKind,
    CommandOutcome, FrozenResult, HeadId, JournalIdentity, MemoryCommandJournal, MemoryFault,
    PublishOutcome, RejectReason, RequestIdentity, Resolution, admit, validate_chain,
    validate_genesis, validate_successor,
};
use pim_core::{Clock, Iota, Mutation, Namespace, Props, ReplicaId, build_iota};
use serde_json::json;

const WAIT: Duration = Duration::from_secs(5);

fn identity() -> JournalIdentity {
    JournalIdentity::new("journal-a", "store-a")
}

fn journal() -> MemoryCommandJournal {
    MemoryCommandJournal::new(identity(), ReplicaId::new("r1"), 1_000).unwrap()
}

fn props(title: &str) -> Props {
    let mut p = Props::new();
    p.insert("title".into(), json!(title));
    p
}

fn events(clock: &mut Clock, spec: &[(&str, &str)]) -> Vec<Iota> {
    spec.iter()
        .map(|(ns, title)| {
            build_iota(
                &Namespace::new(*ns),
                clock,
                Mutation::create("issue", props(title)),
                5_000,
            )
            .unwrap()
        })
        .collect()
}

fn draft(id: &str, evs: Vec<Iota>, request: Option<RequestIdentity>) -> CommandDraft {
    CommandDraft {
        command_id: id.into(),
        kind: CommandKind::Mutation,
        replica: ReplicaId::new("r1"),
        recorded_at_ms: 6_000,
        events: evs,
        observed_lamport: None,
        metadata: BTreeMap::new(),
        request,
        result: FrozenResult::new("test-result", format!("{{\"command\":\"{id}\"}}")),
    }
}

/// Admit + build + publish one command; returns the publication outcome and
/// the envelope that was published (the oracle's expected record).
fn run(j: &MemoryCommandJournal, d: CommandDraft) -> (PublishOutcome, Option<CommandEnvelope>) {
    let lease = j.acquire_writer(WAIT).unwrap();
    let head = j.head().unwrap();
    match admit(j, &lease, Some(&head), d.request.as_ref()).unwrap() {
        Admission::Fresh {
            parent,
            parent_envelope,
        } => {
            let env = CommandEnvelope::command(&parent, &parent_envelope, d);
            (j.publish(&lease, &parent, &env), Some(env))
        }
        other => panic!("expected fresh admission, got {other:?}"),
    }
}

fn committed(o: PublishOutcome) -> pim_core::CommandReceipt {
    match o {
        PublishOutcome::Committed(r) => r,
        other => panic!("expected committed, got {other:?}"),
    }
}

#[test]
fn chain_matches_independent_expected_history() {
    let j = journal();
    let mut clock = Clock::new(ReplicaId::new("r1"));
    let mut expected: Vec<CommandEnvelope> = Vec::new();

    // Cross-namespace command: one envelope, both namespaces, issue order.
    let evs = events(
        &mut clock,
        &[("work", "a"), ("_config", "c"), ("work", "b")],
    );
    let original = evs.clone();
    let (o, env) = run(
        &j,
        draft("c1", evs, Some(RequestIdentity::v1("k1", b"req-1"))),
    );
    let r1 = committed(o);
    let env = env.unwrap();
    assert_eq!(r1.head.sequence, 1);
    assert_eq!(r1.event_count, 3);
    assert_eq!(
        env.namespaces(),
        vec![Namespace::new("work"), Namespace::new("_config")]
    );
    let exact: Vec<Iota> = env.events.iter().map(|e| e.iota.clone()).collect();
    assert_eq!(exact, original, "exact original events, in issue order");
    assert_eq!(
        env.events.iter().map(|e| e.ordinal).collect::<Vec<_>>(),
        vec![0, 1, 2]
    );
    assert_eq!(env.clocks.lamport, 3);
    assert_eq!(env.clocks.namespaces[&Namespace::new("work")], 3);
    assert_eq!(env.clocks.namespaces[&Namespace::new("_config")], 2);
    expected.push(env);

    // Receipt-only (zero-event) retryable command: still one envelope with
    // unchanged clocks and its own frozen result.
    let (o, env) = run(
        &j,
        draft("c2", vec![], Some(RequestIdentity::v1("k2", b"noop"))),
    );
    let r2 = committed(o);
    let env = env.unwrap();
    assert_eq!(r2.event_count, 0);
    assert_eq!(env.clocks, expected[0].clocks);
    expected.push(env);

    // Clock-only metadata advance: not reconstructible from event maxima.
    let mut d = draft("c3", vec![], None);
    d.observed_lamport = Some(40);
    d.metadata.insert("observed".into(), "remote-head".into());
    let (o, env) = run(&j, d);
    committed(o);
    let env = env.unwrap();
    assert_eq!(env.clocks.lamport, 40);
    assert_eq!(env.clocks.namespaces[&Namespace::new("work")], 3);
    expected.push(env);

    // The next command's events continue above the clock-only advance.
    clock.observe(40);
    let evs = events(&mut clock, &[("work", "d")]);
    assert_eq!(evs[0].lamport, 41);
    let (o, env) = run(&j, draft("c4", evs, None));
    committed(o);
    expected.push(env.unwrap());

    let history = j.history().unwrap();
    assert_eq!(history.len(), expected.len() + 1, "genesis + every command");
    validate_genesis(&history[0].1, &identity()).unwrap();
    for (i, want) in expected.iter().enumerate() {
        let (head, got) = &history[i + 1];
        assert_eq!(got, want, "published envelope {i} equals the expected one");
        assert_eq!(head.sequence, i as u64 + 1);
        assert_eq!(got.parent.as_ref(), Some(&history[i].0));
    }
    validate_chain(&identity(), &history).unwrap();
}

#[test]
fn exact_retry_replays_frozen_receipt_and_conflicting_digest_is_refused() {
    let j = journal();
    let mut clock = Clock::new(ReplicaId::new("r1"));
    let req = RequestIdentity::v1("token-1", b"{\"op\":\"create\",\"title\":\"a\"}");
    let (o, _) = run(
        &j,
        draft(
            "c1",
            events(&mut clock, &[("work", "a")]),
            Some(req.clone()),
        ),
    );
    let original = committed(o);

    // Lost reply, head advances, then the same request is retried.
    let (o, _) = run(&j, draft("c2", events(&mut clock, &[("work", "b")]), None));
    committed(o);
    let lease = j.acquire_writer(WAIT).unwrap();
    let head = j.head().unwrap();
    match admit(&j, &lease, Some(&head), Some(&req)).unwrap() {
        Admission::Replay(r) => assert_eq!(r, original, "frozen original receipt"),
        other => panic!("expected replay, got {other:?}"),
    }

    let changed = RequestIdentity::v1("token-1", b"{\"op\":\"create\",\"title\":\"OTHER\"}");
    match admit(&j, &lease, Some(&head), Some(&changed)).unwrap() {
        Admission::Conflict { existing } => assert_eq!(existing, original),
        other => panic!("expected conflict, got {other:?}"),
    }
    drop(lease);
    // Nothing new was published by the replay or the conflict.
    assert_eq!(j.head().unwrap().sequence, 2);
}

#[test]
fn admission_requires_native_applied_head_equal_to_journal_head() {
    let j = journal();
    let mut clock = Clock::new(ReplicaId::new("r1"));
    let genesis = j.head().unwrap();
    let (o, _) = run(&j, draft("c1", events(&mut clock, &[("work", "a")]), None));
    let r = committed(o);
    let lease = j.acquire_writer(WAIT).unwrap();
    for applied in [None, Some(&genesis)] {
        match admit(&j, &lease, applied, None).unwrap() {
            Admission::Blocked {
                journal,
                applied: a,
            } => {
                assert_eq!(journal, r.head);
                assert_eq!(a.as_ref(), applied);
            }
            other => panic!("expected blocked, got {other:?}"),
        }
    }
    assert!(matches!(
        admit(&j, &lease, Some(&r.head), None).unwrap(),
        Admission::Fresh { .. }
    ));
}

#[test]
fn stale_parent_rejects_before_publication_without_rebase() {
    let j = journal();
    let mut clock = Clock::new(ReplicaId::new("r1"));
    let lease = j.acquire_writer(WAIT).unwrap();
    let g = j.head().unwrap();
    let genv = j.envelope(&g).unwrap();
    let a = CommandEnvelope::command(
        &g,
        &genv,
        draft("a", events(&mut clock, &[("work", "a")]), None),
    );
    let b = CommandEnvelope::command(
        &g,
        &genv,
        draft("b", events(&mut clock, &[("work", "b")]), None),
    );
    committed(j.publish(&lease, &g, &a));
    match j.publish(&lease, &g, &b) {
        PublishOutcome::Rejected(r) => assert_eq!(r.reason, RejectReason::StaleParent),
        other => panic!("expected stale parent, got {other:?}"),
    }
    let history = j.history().unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[1].1, a, "b was neither published nor rebased");
}

#[test]
fn invalid_envelopes_are_rejected_and_never_published() {
    let j = journal();
    let mut clock = Clock::new(ReplicaId::new("r1"));
    let lease = j.acquire_writer(WAIT).unwrap();
    let g = j.head().unwrap();
    let genv = j.envelope(&g).unwrap();
    let good = CommandEnvelope::command(
        &g,
        &genv,
        draft(
            "x",
            events(&mut clock, &[("work", "a"), ("work", "b")]),
            None,
        ),
    );

    let mut bad: Vec<(&str, CommandEnvelope)> = Vec::new();
    let mut e = good.clone();
    e.events[1].ordinal = 5;
    bad.push(("ordinal gap", e));
    let mut e = good.clone();
    e.events[0].ns = Namespace::new("other");
    bad.push(("namespace disagrees", e));
    let mut e = good.clone();
    e.clocks.lamport = 1;
    bad.push(("lamport below events", e));
    let mut e = good.clone();
    e.clocks.namespaces.insert(Namespace::new("work"), 1);
    bad.push(("namespace high-water regresses", e));
    let mut e = good.clone();
    e.clocks.namespaces.insert(Namespace::new("ghost"), 1);
    bad.push(("unjustified namespace", e));
    let mut e = good.clone();
    e.identity = JournalIdentity::new("journal-b", "store-a");
    bad.push(("foreign identity", e));
    let mut e = good.clone();
    e.sequence = 7;
    bad.push(("sequence gap", e));
    let mut e = good.clone();
    e.kind = CommandKind::Genesis;
    bad.push(("second genesis", e));
    let mut e = good.clone();
    let dup = e.events[0].clone();
    e.events[1] = pim_core::authority::EnvelopeEvent { ordinal: 1, ..dup };
    bad.push(("duplicate event", e));
    let mut e = good.clone();
    e.request = Some(RequestIdentity {
        digest_version: "md5".into(),
        ..RequestIdentity::v1("k", b"x")
    });
    bad.push(("unknown digest version", e));
    let mut e = good.clone();
    e.replay_schema = 99;
    bad.push(("future replay schema", e));

    for (what, env) in bad {
        match j.publish(&lease, &g, &env) {
            PublishOutcome::Rejected(r) => {
                assert_eq!(r.reason, RejectReason::InvalidEnvelope, "{what}")
            }
            other => panic!("{what}: expected rejection, got {other:?}"),
        }
        assert_eq!(j.head().unwrap(), g, "{what}: nothing published");
    }
    committed(j.publish(&lease, &g, &good));
}

#[test]
fn publication_requires_the_active_writer_lease() {
    let j = journal();
    let other = MemoryCommandJournal::new(
        JournalIdentity::new("journal-z", "store-a"),
        ReplicaId::new("r1"),
        0,
    )
    .unwrap();
    let foreign = other.acquire_writer(WAIT).unwrap();
    let g = j.head().unwrap();
    let env = CommandEnvelope::command(&g, &j.envelope(&g).unwrap(), draft("c", vec![], None));
    match j.publish(&foreign, &g, &env) {
        PublishOutcome::Rejected(r) => assert_eq!(r.reason, RejectReason::LeaseMismatch),
        other => panic!("expected lease mismatch, got {other:?}"),
    }
    // A second lease on the same journal cannot be acquired while held.
    let held = j.acquire_writer(WAIT).unwrap();
    assert!(j.acquire_writer(Duration::from_millis(20)).is_err());
    let stale_token = held.token();
    drop(held);
    let fresh = j.acquire_writer(WAIT).unwrap();
    assert_ne!(fresh.token(), stale_token);
    committed(j.publish(&fresh, &g, &env));
}

#[test]
fn unknown_publication_is_never_a_rejection_and_resolves_against_the_chain() {
    let j = journal();
    let lease = j.acquire_writer(WAIT).unwrap();

    // Published, then failed before confirmation → Unknown → Committed.
    let g = j.head().unwrap();
    let a = CommandEnvelope::command(&g, &j.envelope(&g).unwrap(), draft("a", vec![], None));
    j.inject(MemoryFault::PublishThenFail);
    let u = match j.publish(&lease, &g, &a) {
        PublishOutcome::Unknown(u) => u,
        other => panic!("expected unknown, got {other:?}"),
    };
    assert_eq!(u.command_id, "a");
    assert_eq!(u.expected_parent, g);
    j.inject(MemoryFault::FailResolution);
    assert!(matches!(j.resolve(&lease, &u), Resolution::StillUnknown(_)));
    let r = match j.resolve(&lease, &u) {
        Resolution::Committed(r) => r,
        other => panic!("expected committed, got {other:?}"),
    };
    assert_eq!(r.head.sequence, 1);
    assert_eq!(
        j.history().unwrap()[1].1,
        a,
        "surviving publication is authoritative"
    );

    // Failed at replacement without publishing → Unknown → NotPublished.
    let h = j.head().unwrap();
    let b = CommandEnvelope::command(&h, &j.envelope(&h).unwrap(), draft("b", vec![], None));
    j.inject(MemoryFault::FailAtReplacement);
    let u = match j.publish(&lease, &h, &b) {
        PublishOutcome::Unknown(u) => u,
        other => panic!("expected unknown, got {other:?}"),
    };
    assert_eq!(j.resolve(&lease, &u), Resolution::NotPublished);
    assert_eq!(j.head().unwrap(), h);

    // Preparation failure is a certain rejection.
    j.inject(MemoryFault::FailPreparation);
    match j.publish(&lease, &h, &b) {
        PublishOutcome::Rejected(r) => assert_eq!(r.reason, RejectReason::Preparation),
        other => panic!("expected rejection, got {other:?}"),
    }
    // Resolution requires the lease.
    drop(lease);
    let other = MemoryCommandJournal::new(identity(), ReplicaId::new("r1"), 0).unwrap();
    let wrong = other.acquire_writer(WAIT).unwrap();
    assert!(matches!(j.resolve(&wrong, &u), Resolution::StillUnknown(_)));
}

#[test]
fn caller_outcomes_keep_four_distinct_states() {
    let j = journal();
    let lease = j.acquire_writer(WAIT).unwrap();
    let g = j.head().unwrap();
    let a = CommandEnvelope::command(&g, &j.envelope(&g).unwrap(), draft("a", vec![], None));
    let p = j.publish(&lease, &g, &a);
    let applied = CommandOutcome::from_publication(p.clone(), |r| Ok(r.head.clone()));
    assert_eq!(applied.code(), "committed_applied");
    let pending = CommandOutcome::from_publication(p.clone(), |_| Err("native busy".into()));
    assert_eq!(pending.code(), "committed_pending");
    assert!(pending.is_committed());
    let behind = CommandOutcome::from_publication(p, |_| Ok(g.clone()));
    match &behind {
        CommandOutcome::CommittedPending { applied, .. } => assert_eq!(applied.as_ref(), Some(&g)),
        other => panic!("expected pending, got {other:?}"),
    }

    let h = j.head().unwrap();
    let b = CommandEnvelope::command(&h, &j.envelope(&h).unwrap(), draft("b", vec![], None));
    j.inject(MemoryFault::FailAtReplacement);
    let mut called = false;
    let unknown = CommandOutcome::from_publication(j.publish(&lease, &h, &b), |_| {
        called = true;
        Ok(h.clone())
    });
    assert!(
        !called,
        "no native application on an unconfirmed publication"
    );
    assert_eq!(unknown.code(), "authority_outcome_unknown");
    assert!(!unknown.is_committed());

    let rejected = CommandOutcome::from_publication(j.publish(&lease, &g, &b), |_| unreachable!());
    assert_eq!(rejected.code(), "rejected");

    // Structured wire form keeps the discriminant and the receipt.
    for o in [&applied, &pending, &unknown, &rejected] {
        let v = serde_json::to_value(o).unwrap();
        assert_eq!(v["outcome"], o.code());
        let back: CommandOutcome = serde_json::from_value(v).unwrap();
        assert_eq!(&back, o);
    }
}

#[test]
fn chain_validation_refuses_damage_without_prefix_fallback() {
    let j = journal();
    let mut clock = Clock::new(ReplicaId::new("r1"));
    for i in 0..3 {
        let req = RequestIdentity::v1(format!("k{i}"), format!("r{i}").as_bytes());
        let (o, _) = run(
            &j,
            draft(
                &format!("c{i}"),
                events(&mut clock, &[("work", "x")]),
                Some(req),
            ),
        );
        committed(o);
    }
    let chain = j.history().unwrap();
    validate_chain(&identity(), &chain).unwrap();

    let mut c = chain.clone();
    c.remove(2);
    assert!(
        validate_chain(&identity(), &c).is_err(),
        "missing middle root"
    );
    let mut c = chain.clone();
    c[3].1.request = c[1].1.request.clone();
    assert!(
        validate_chain(&identity(), &c).is_err(),
        "request key published twice"
    );
    let mut c = chain.clone();
    c[2].1.command_id = c[1].1.command_id.clone();
    assert!(
        validate_chain(&identity(), &c).is_err(),
        "command id published twice"
    );
    let mut c = chain.clone();
    c[0].1.events = c[1].1.events.clone();
    assert!(
        validate_chain(&identity(), &c).is_err(),
        "genesis with events"
    );
    assert!(
        validate_chain(&JournalIdentity::new("journal-b", "store-a"), &chain).is_err(),
        "foreign identity"
    );
    let mut c = chain.clone();
    c[2].1.clocks = ClockState::default();
    assert!(validate_successor(&c[1].0, &c[1].1, &c[2].1).is_err());
    assert!(
        validate_chain(&identity(), &chain[1..]).is_err(),
        "no genesis"
    );
}

#[test]
fn concurrent_admission_serializes_into_one_history() {
    let j = Arc::new(journal());
    let threads = 8;
    let per = 5;
    let barrier = Arc::new(Barrier::new(threads));
    let published = Arc::new(Mutex::new(Vec::new()));
    let handles: Vec<_> = (0..threads)
        .map(|t| {
            let (j, barrier, published) = (j.clone(), barrier.clone(), published.clone());
            thread::spawn(move || {
                barrier.wait();
                for i in 0..per {
                    let lease = j.acquire_writer(Duration::from_secs(30)).unwrap();
                    let head = j.head().unwrap();
                    let key = format!("t{t}-{i}");
                    let req = RequestIdentity::v1(key.clone(), key.as_bytes());
                    let Admission::Fresh {
                        parent,
                        parent_envelope,
                    } = admit(&*j, &lease, Some(&head), Some(&req)).unwrap()
                    else {
                        panic!("fresh expected")
                    };
                    let mut clock = Clock::new(ReplicaId::new(format!("t{t}")));
                    clock.observe(parent_envelope.clocks.lamport);
                    let evs = events(&mut clock, &[("work", &key)]);
                    let env = CommandEnvelope::command(
                        &parent,
                        &parent_envelope,
                        draft(&key, evs, Some(req)),
                    );
                    let r = committed(j.publish(&lease, &parent, &env));
                    published.lock().unwrap().push((r.head.sequence, key));
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    let history = j.history().unwrap();
    assert_eq!(history.len(), threads * per + 1);
    let mut published = published.lock().unwrap().clone();
    published.sort();
    for (seq, key) in &published {
        assert_eq!(&history[*seq as usize].1.command_id, key);
    }
    // Strictly increasing lamports: no stamp was reused across admissions.
    let lamports: Vec<u64> = history[1..]
        .iter()
        .map(|(_, e)| e.events[0].iota.lamport)
        .collect();
    assert!(lamports.windows(2).all(|w| w[0] < w[1]), "{lamports:?}");
}

#[test]
fn envelope_identity_and_format_are_versioned() {
    let id = identity();
    id.check_supported().unwrap();
    let mut wrong = id.clone();
    wrong.format_version = 2;
    assert!(wrong.check_supported().is_err());
    let g = CommandEnvelope::genesis(id.clone(), ReplicaId::new("r1"), 0);
    validate_genesis(&g, &id).unwrap();
    let mut v = g.clone();
    v.version = 99;
    assert!(validate_genesis(&v, &id).is_err());
    // The envelope never embeds the identifier of the root publishing it.
    let text = serde_json::to_string(&g).unwrap();
    let head = HeadId {
        sequence: 0,
        id: "x".into(),
    };
    assert!(!text.contains("\"head\""));
    let _ = head;
}
