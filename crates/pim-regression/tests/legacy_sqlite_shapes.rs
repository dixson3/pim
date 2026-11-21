//! Issue 2.3: deployment shapes and namespace isolation for the sqlite
//! backend. Every database here lives in a tempfile directory.

//! (Historical: moved from the retired `pim-sqlite` crate; runs against
//! the harness-only `pim_regression::legacy_sqlite` reference journal.)

use pim_regression::legacy_sqlite as pim_sqlite;

use pim_core::ids::{Namespace, NodeId, ReplicaId};
use pim_core::{Iota, Journal, Mutation, Op, Props, Store};
use pim_sqlite::{PROJECT_DB, SqliteJournal};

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
/// (read through an unrestricted handle by `a_log`) is unchanged.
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

    assert_eq!(b.journal().namespaces().unwrap(), vec![ns_b.clone()]);
    let err = b.journal().replay(ns_a).unwrap_err();
    assert_eq!(err.code(), "invalid_args", "{err}");
    b.rebuild().unwrap();
    assert!(b.get(&a_node).is_none());
    assert!(b.projection().nodes().count() > 0);
    assert!(b.projection().nodes().all(|n| &n.ns == ns_b));

    for ns in [ns_a, ns_b] {
        let err = b
            .apply(ns, vec![Mutation::on(a_node, Op::Tombstone)])
            .unwrap_err();
        assert_eq!(err.code(), "not_found", "{ns}: {err}");
    }
    let err = b
        .apply(ns_a, vec![Mutation::create("issue", Props::new())])
        .unwrap_err();
    assert_eq!(err.code(), "invalid_args", "{err}");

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

    assert_eq!(a_log(), before, "tenant a's rows are untouched");
}

/// Central shape: one database file, `ns` column as partition key; each
/// tenant has its own connection.
#[test]
fn namespace_isolation_central_db() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("central.sqlite");
    SqliteJournal::central(&path).unwrap();

    let (ns_a, ns_b) = (Namespace::new("tenant-a"), Namespace::new("tenant-b"));
    let mut a = Store::new(
        SqliteJournal::open_tenant(&path, ns_a.clone()).unwrap(),
        ReplicaId::new("ra"),
    );
    let mut b = Store::new(
        SqliteJournal::open_tenant(&path, ns_b.clone()).unwrap(),
        ReplicaId::new("rb"),
    );
    let a_node = create(&mut a, &ns_a, "secret of a");
    create(&mut b, &ns_b, "b's own");

    let mut raw_b = SqliteJournal::open_tenant(&path, ns_b.clone()).unwrap();
    let a_log = || SqliteJournal::open(&path).unwrap().replay(&ns_a).unwrap();
    assert_isolated(&mut b, &mut raw_b, &ns_a, &ns_b, a_node, &a_log);

    // Tenant row counts are per namespace; the file holds both.
    assert_eq!(a.journal().len().unwrap(), 1);
    assert_eq!(b.journal().len().unwrap(), 1);
    let all = SqliteJournal::open(&path).unwrap();
    assert_eq!(all.len().unwrap(), 2);
    assert_eq!(all.namespaces().unwrap(), vec![ns_a.clone(), ns_b.clone()]);

    let a2 = Store::open(
        SqliteJournal::open_tenant(&path, ns_a.clone()).unwrap(),
        ReplicaId::new("ra"),
    )
    .unwrap();
    assert_eq!(a2.projection().len(), 1);
    assert!(a2.get(&a_node).is_some());

    assert!(SqliteJournal::open_tenant(&path, Namespace::new("")).is_err());
}

/// Project-local shape: `<project>/.pim/pim.db`.
#[test]
fn namespace_isolation_project_local_db() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();

    let local = SqliteJournal::project_local(&project).unwrap();
    let path = project.join(PROJECT_DB);
    assert!(path.is_file(), "database created at {}", path.display());
    assert_eq!(SqliteJournal::project_db_path(&project), path);

    let (ns_a, ns_b) = (Namespace::new("work"), Namespace::new("personal"));
    let mut a = Store::new(
        local.into_tenant(ns_a.clone()).unwrap(),
        ReplicaId::new("ra"),
    );
    let mut b = Store::new(
        SqliteJournal::project_local(&project)
            .unwrap()
            .into_tenant(ns_b.clone())
            .unwrap(),
        ReplicaId::new("rb"),
    );
    let a_node = create(&mut a, &ns_a, "work item");
    create(&mut b, &ns_b, "personal item");

    let mut raw_b = SqliteJournal::open_tenant(&path, ns_b.clone()).unwrap();
    let a_log = || {
        SqliteJournal::project_local(&project)
            .unwrap()
            .replay(&ns_a)
            .unwrap()
    };
    assert_isolated(&mut b, &mut raw_b, &ns_a, &ns_b, a_node, &a_log);
}
