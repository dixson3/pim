//! Issue 2.3: deployment shapes and namespace isolation for the git backend.
//! Every repository here is a tempfile repository.

use std::path::Path;
use std::process::Command;

use pim_core::ids::{Namespace, NodeId, ReplicaId};
use pim_core::{Iota, Journal, Mutation, Op, Props, Store};
use pim_git::{GitJournal, GitShape, TenantJournal};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .output()
        .expect("git on PATH");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn create(store: &mut Store<impl Journal>, ns: &Namespace, title: &str) -> NodeId {
    store
        .apply(
            ns,
            vec![Mutation::create(
                "issue",
                Props::from([("title".into(), serde_json::json!(title))]),
            )],
        )
        .unwrap()
        .created[0]
}

/// Every way tenant `b` could reach into tenant `a` fails, and `a`'s log
/// (read through an unrestricted handle by `a_log`) is unchanged. `b` is a
/// store over a tenant handle; `raw_b` is a second tenant handle for `b`
/// used to try forged appends.
fn assert_isolated<J: Journal>(
    b: &mut Store<J>,
    raw_b: &mut dyn Journal,
    ns_a: &Namespace,
    ns_b: &Namespace,
    a_node: NodeId,
    a_log: &dyn Fn() -> Vec<Iota>,
) {
    let before = a_log();
    assert!(!before.is_empty());

    // Read: the tenant handle refuses the other namespace outright and
    // never lists it.
    assert_eq!(b.journal().namespaces().unwrap(), vec![ns_b.clone()]);
    let err = b.journal().replay(ns_a).unwrap_err();
    assert_eq!(err.code(), "invalid_args", "{err}");
    // The rebuilt projection holds only b's nodes.
    b.rebuild().unwrap();
    assert!(b.get(&a_node).is_none());
    assert!(b.projection().nodes().count() > 0);
    assert!(b.projection().nodes().all(|n| &n.ns == ns_b));

    // Alter through the store: a's node is invisible from b ...
    for ns in [ns_a, ns_b] {
        let err = b
            .apply(ns, vec![Mutation::on(a_node, Op::Tombstone)])
            .unwrap_err();
        assert_eq!(err.code(), "not_found", "{ns}: {err}");
    }
    // ... and a create aimed at a's namespace is refused by the journal.
    let err = b
        .apply(ns_a, vec![Mutation::create("issue", Props::new())])
        .unwrap_err();
    assert_eq!(err.code(), "invalid_args", "{err}");

    // Alter through the raw handle: forged iotas for a's namespace, whether
    // addressed to a or smuggled in under b, are rejected.
    let forged = Iota {
        lamport: 999,
        replica: ReplicaId::new("mallory"),
        at: 1,
        ns: ns_a.clone(),
        target: a_node,
        by: None,
        op: Op::Tombstone,
    };
    for ns in [ns_a, ns_b] {
        let err = raw_b.append(ns, std::slice::from_ref(&forged)).unwrap_err();
        assert_eq!(err.code(), "invalid_args", "{ns}: {err}");
    }
    assert!(raw_b.replay(ns_a).is_err());

    assert_eq!(a_log(), before, "tenant a's log is untouched");
}

/// Central shape: one bare repository, one ref namespace per tenant.
#[test]
fn namespace_isolation_central_bare_repo() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("central.git");
    let central = GitJournal::central(&path).unwrap();
    assert_eq!(central.shape(), GitShape::Central);

    let (ns_a, ns_b) = (Namespace::new("tenant-a"), Namespace::new("tenant-b"));
    let mut a = Store::new(central.tenant(&ns_a).unwrap(), ReplicaId::new("ra"));
    let mut b = Store::new(central.tenant(&ns_b).unwrap(), ReplicaId::new("rb"));
    let a_node = create(&mut a, &ns_a, "secret of a");
    create(&mut b, &ns_b, "b's own");

    // Each tenant's WAL is its own ref.
    let refs = git(&path, &["for-each-ref", "--format=%(refname)", "refs/pim/"]);
    assert_eq!(
        refs.lines().collect::<Vec<_>>(),
        vec!["refs/pim/tenant-a/wal", "refs/pim/tenant-b/wal"]
    );

    let mut raw_b: TenantJournal = GitJournal::central(&path)
        .unwrap()
        .into_tenant(ns_b.clone())
        .unwrap();
    let a_log = || GitJournal::open(&path).unwrap().replay(&ns_a).unwrap();
    let a_head = central.wal_head(&ns_a).unwrap();
    assert_isolated(&mut b, &mut raw_b, &ns_a, &ns_b, a_node, &a_log);
    assert_eq!(central.wal_head(&ns_a).unwrap(), a_head, "ref not moved");

    // b's attempts left b intact and functional.
    let b_node = create(&mut b, &ns_b, "after the attempts");
    assert!(b.get(&b_node).is_some());

    // The unrestricted journal still sees both tenants; tenant a's cold
    // rebuild sees only its own node.
    assert_eq!(
        GitJournal::open(&path).unwrap().namespaces().unwrap(),
        vec![ns_a.clone(), ns_b.clone()]
    );
    let a2 = Store::open(central.tenant(&ns_a).unwrap(), ReplicaId::new("ra")).unwrap();
    assert_eq!(a2.projection().len(), 1);
    assert!(a2.get(&a_node).is_some());

    // A tenant cannot be named so as to escape its ref component.
    for bad in ["../tenant-a", "tenant-a/wal", "", ".x"] {
        assert!(central.tenant(&Namespace::new(bad)).is_err(), "{bad}");
    }
}

/// Project-local shape: the project's own (tempfile) repository. The WAL
/// lives beside the project history without touching it.
#[test]
fn namespace_isolation_project_local_repo() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir_all(project.join("src")).unwrap();
    git(&project, &["init", "-q", "-b", "main"]);
    std::fs::write(project.join("src/lib.rs"), "// project code\n").unwrap();
    git(&project, &["add", "."]);
    git(&project, &["commit", "-q", "-m", "initial"]);
    let head = git(&project, &["rev-parse", "HEAD"]);

    // Discovered from a subdirectory, like a CLI run inside the project.
    let local = GitJournal::project_local(project.join("src")).unwrap();
    assert_eq!(local.shape(), GitShape::ProjectLocal);

    let (ns_a, ns_b) = (Namespace::new("work"), Namespace::new("personal"));
    let mut a = Store::new(local.tenant(&ns_a).unwrap(), ReplicaId::new("ra"));
    let mut b = Store::new(local.tenant(&ns_b).unwrap(), ReplicaId::new("rb"));
    let a_node = create(&mut a, &ns_a, "work item");
    create(&mut b, &ns_b, "personal item");

    let mut raw_b = GitJournal::project_local(&project)
        .unwrap()
        .into_tenant(ns_b.clone())
        .unwrap();
    let a_log = || {
        GitJournal::project_local(&project)
            .unwrap()
            .replay(&ns_a)
            .unwrap()
    };
    assert_isolated(&mut b, &mut raw_b, &ns_a, &ns_b, a_node, &a_log);

    // Project history, index and working tree are untouched.
    assert_eq!(git(&project, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(&project, &["status", "--porcelain"]).trim(), "");
    assert_eq!(git(&project, &["branch", "--list"]).trim(), "* main");
    assert_eq!(
        git(&project, &["ls-files"]).lines().collect::<Vec<_>>(),
        vec!["src/lib.rs"]
    );
}

#[test]
fn shapes_reject_the_wrong_repository_kind() {
    let dir = tempfile::tempdir().unwrap();
    let bare = dir.path().join("bare.git");
    GitJournal::init_bare(&bare).unwrap();
    let err = GitJournal::project_local(&bare).unwrap_err();
    assert_eq!(err.exit_code(), 5, "{err}");

    let work = dir.path().join("work");
    GitJournal::init(&work).unwrap();
    let err = GitJournal::central(&work).unwrap_err();
    assert_eq!(err.exit_code(), 5, "{err}");

    let err = GitJournal::project_local(dir.path().join("nowhere")).unwrap_err();
    assert_eq!(err.exit_code(), 5, "{err}");
}
