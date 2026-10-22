//! Issue 2.4: two tempfile clones sync through a bare tempfile remote and
//! converge on identical projections.

use std::path::Path;
use std::process::Command;

use pim_core::ids::{Namespace, NodeId, ReplicaId};
use pim_core::{Journal, Mutation, Op, Props, RefKind, Store};
use pim_git::{GitJournal, PullOutcome, SyncReport};

fn git_ok(dir: &Path, args: &[&str]) -> bool {
    Command::new("git")
        .arg("--git-dir")
        .arg(dir)
        .args(args)
        .status()
        .expect("git on PATH")
        .success()
}

fn rev(dir: &Path, name: &str) -> String {
    let out = Command::new("git")
        .arg("--git-dir")
        .arg(dir)
        .args(["rev-parse", name])
        .output()
        .unwrap();
    assert!(out.status.success(), "rev-parse {name}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn title(t: &str) -> Props {
    Props::from([("title".into(), serde_json::json!(t))])
}

fn set(target: NodeId, field: &str, value: serde_json::Value) -> Mutation {
    Mutation::on(
        target,
        Op::Set {
            field: field.into(),
            value,
        },
    )
}

fn outcome(report: &SyncReport, ns: &str) -> PullOutcome {
    report
        .namespaces
        .iter()
        .find(|n| n.ns.as_str() == ns)
        .unwrap_or_else(|| panic!("{ns} not in {report:?}"))
        .pull
        .clone()
}

/// Sync `store`'s journal with `remote` and rebuild its projection.
fn sync(store: &mut Store<GitJournal>, remote: &str) -> SyncReport {
    // Store only lends `&J`; sync runs on a second handle to the same repo
    // and the store re-folds afterwards.
    let mut handle = GitJournal::open(store.journal().repo().git_dir()).unwrap();
    let report = handle.sync(remote).unwrap();
    store.rebuild().unwrap();
    report
}

#[test]
fn sync_converges() {
    let dir = tempfile::tempdir().unwrap();
    let remote_path = dir.path().join("remote.git");
    GitJournal::init_bare(&remote_path).unwrap();
    let remote = remote_path.to_str().unwrap();

    // Two clones: one non-bare (project-local shape), one bare.
    let a_path = dir.path().join("a");
    let b_path = dir.path().join("b.git");
    let mut a = Store::new(GitJournal::init(&a_path).unwrap(), ReplicaId::new("a"));
    let mut b = Store::new(GitJournal::init_bare(&b_path).unwrap(), ReplicaId::new("b"));
    let ns = Namespace::new("local");

    // Round 1: independent work on both sides.
    let ra = a
        .apply(
            &ns,
            vec![
                Mutation::create("epic", title("from a")),
                Mutation::create("issue", title("a's issue")),
            ],
        )
        .unwrap();
    let (a_epic, a_issue) = (ra.created[0], ra.created[1]);
    a.apply(
        &ns,
        vec![
            Mutation::edge_add(a_epic, a_issue, "contains", Props::new()),
            Mutation::ref_add(a_issue, RefKind::Url, "https://example.invalid/a", None),
        ],
    )
    .unwrap();
    let b_issue = b
        .apply(&ns, vec![Mutation::create("issue", title("b's issue"))])
        .unwrap()
        .created[0];
    b.apply(
        &ns,
        vec![Mutation::on(b_issue, Op::LabelAdd { label: "b".into() })],
    )
    .unwrap();
    // A namespace only b has.
    let other = Namespace::new("other");
    b.apply(&other, vec![Mutation::create("rule", title("b only"))])
        .unwrap();

    let r = sync(&mut a, remote);
    assert_eq!(outcome(&r, "local"), PullOutcome::LocalAhead, "{r:?}");
    let a_pushed = rev(&remote_path, "refs/pim/local/wal");

    let r = sync(&mut b, remote);
    assert_eq!(
        outcome(&r, "local"),
        PullOutcome::Rebased {
            replayed: 2,
            skipped: 0
        },
        "{r:?}"
    );
    assert_eq!(outcome(&r, "other"), PullOutcome::LocalAhead);
    // History is never rewritten: a's pushed head is an ancestor of the
    // rebased remote head.
    assert!(git_ok(
        &remote_path,
        &[
            "merge-base",
            "--is-ancestor",
            &a_pushed,
            "refs/pim/local/wal"
        ]
    ));

    let r = sync(&mut a, remote);
    assert_eq!(outcome(&r, "local"), PullOutcome::FastForward, "{r:?}");
    assert_eq!(outcome(&r, "other"), PullOutcome::Created, "{r:?}");

    assert_converged(&a, &b, &remote_path, &[&ns, &other]);
    assert_eq!(a.projection().len(), 4);
    assert!(a.get(&b_issue).is_some() && b.get(&a_epic).is_some());

    // Round 2: concurrent edits that cross-reference and conflict. Both set
    // the same field on the same node; LWW by (lamport, replica) decides
    // identically on both sides.
    a.apply(
        &ns,
        vec![
            Mutation::edge_add(a_issue, b_issue, "blocks", Props::new()),
            set(b_issue, "status_note", serde_json::json!("from a")),
        ],
    )
    .unwrap();
    b.apply(
        &ns,
        vec![
            set(b_issue, "status_note", serde_json::json!("from b")),
            Mutation::on(
                a_epic,
                Op::Comment {
                    body: "hi from b".into(),
                },
            ),
        ],
    )
    .unwrap();
    // b syncs first this time, so a is the one that rebases.
    let r = sync(&mut b, remote);
    assert_eq!(outcome(&r, "local"), PullOutcome::LocalAhead, "{r:?}");
    let r = sync(&mut a, remote);
    assert_eq!(
        outcome(&r, "local"),
        PullOutcome::Rebased {
            replayed: 1,
            skipped: 0
        },
        "{r:?}"
    );
    let r = sync(&mut b, remote);
    assert_eq!(outcome(&r, "local"), PullOutcome::FastForward, "{r:?}");

    assert_converged(&a, &b, &remote_path, &[&ns, &other]);
    let note = &a.get(&b_issue).unwrap().props["status_note"];
    assert_eq!(note, &b.get(&b_issue).unwrap().props["status_note"]);
    assert_eq!(a.get(&a_issue).unwrap().edges_out.len(), 1);
    assert_eq!(b.get(&a_epic).unwrap().comments.len(), 1);

    // A further sync with nothing new is a no-op everywhere.
    let r = sync(&mut a, remote);
    assert!(
        r.namespaces.iter().all(|n| n.pull == PullOutcome::UpToDate),
        "{r:?}"
    );
    assert_eq!(r.attempts, 1);
}

/// A stale clone whose push is rejected re-pulls, rebases and pushes again;
/// an event the remote already carries under a different commit (because
/// another clone rebased it) is recognised by event id and not duplicated.
#[test]
fn sync_converges_after_rejected_push_and_dedupes_by_event_id() {
    let dir = tempfile::tempdir().unwrap();
    let remote_path = dir.path().join("remote.git");
    GitJournal::init_bare(&remote_path).unwrap();
    let remote = remote_path.to_str().unwrap();
    let ns = Namespace::new("local");

    let mut a = Store::new(
        GitJournal::init_bare(dir.path().join("a.git")).unwrap(),
        ReplicaId::new("a"),
    );
    a.apply(&ns, vec![Mutation::create("issue", title("one"))])
        .unwrap();
    sync(&mut a, remote);
    // a has an unpushed event "two".
    a.apply(&ns, vec![Mutation::create("issue", title("two"))])
        .unwrap();

    // c moves the remote on.
    let mut c = Store::new(
        GitJournal::init_bare(dir.path().join("c.git")).unwrap(),
        ReplicaId::new("c"),
    );
    sync(&mut c, remote);
    c.apply(&ns, vec![Mutation::create("issue", title("x"))])
        .unwrap();
    sync(&mut c, remote);

    // b starts as a byte-for-byte copy of a, so it carries a's original
    // commit of "two".
    let b_path = dir.path().join("b.git");
    assert!(
        Command::new("git")
            .args(["clone", "-q", "--bare", "--mirror"])
            .arg(dir.path().join("a.git"))
            .arg(&b_path)
            .status()
            .unwrap()
            .success()
    );
    let mut b = Store::open(GitJournal::open(&b_path).unwrap(), ReplicaId::new("b")).unwrap();
    b.apply(&ns, vec![Mutation::create("issue", title("three"))])
        .unwrap();

    // a rebases "two" onto c's "x" (new commit, same chunk) and pushes.
    let r = sync(&mut a, remote);
    assert_eq!(
        outcome(&r, "local"),
        PullOutcome::Rebased {
            replayed: 1,
            skipped: 0
        }
    );

    // b's direct push is rejected (non-fast-forward) ...
    assert!(b.journal().push(remote).is_err());
    // ... sync pulls, rebases only the unseen event and pushes.
    let r = sync(&mut b, remote);
    assert_eq!(
        outcome(&r, "local"),
        PullOutcome::Rebased {
            replayed: 1,
            skipped: 1
        },
        "{r:?}"
    );
    sync(&mut a, remote);
    sync(&mut c, remote);
    assert_converged(&a, &b, &remote_path, &[&ns]);
    assert_converged(&a, &c, &remote_path, &[&ns]);
    // one, x, two, three: four events, no duplicate of "two".
    assert_eq!(a.projection().len(), 4);
    let ids = a.journal().event_ids(&ns).unwrap();
    assert_eq!(ids.len(), 4);
    let unique: std::collections::BTreeSet<_> = ids.iter().collect();
    assert_eq!(unique.len(), 4);
}

fn assert_converged(
    a: &Store<GitJournal>,
    b: &Store<GitJournal>,
    remote: &Path,
    namespaces: &[&Namespace],
) {
    assert_eq!(a.projection(), b.projection(), "projections converge");
    assert_eq!(
        a.journal().namespaces().unwrap(),
        b.journal().namespaces().unwrap()
    );
    let remote_j = GitJournal::open(remote).unwrap();
    for ns in namespaces {
        assert_eq!(
            a.journal().replay(ns).unwrap(),
            b.journal().replay(ns).unwrap()
        );
        assert_eq!(
            a.journal().event_ids(ns).unwrap(),
            b.journal().event_ids(ns).unwrap(),
            "{ns}: same WAL"
        );
        assert_eq!(
            a.journal().wal_head(ns).unwrap(),
            remote_j.wal_head(ns).unwrap()
        );
        assert_eq!(
            b.journal().wal_head(ns).unwrap(),
            remote_j.wal_head(ns).unwrap()
        );
    }
    // Same projection from a cold rebuild of the remote itself.
    let cold = Store::open(remote_j, ReplicaId::new("c")).unwrap();
    assert_eq!(cold.projection(), a.projection());
}
