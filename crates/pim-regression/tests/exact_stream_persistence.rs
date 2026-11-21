//! plan-013 Issue 2.2: the pinned valid P1/P2/X1 stream keeps exact
//! identities, provenance and multi-app projections through the REPAIRED
//! production paths on both backends: fresh load, close and re-admission
//! (SQLite `open_existing`, app `OpenMode::Existing`), Git snapshot + WAL
//! tail, and warm rebuild. Valid input only; malformed input is covered by
//! the safe_open / strict_decode targets and H0 D17/D18/D21.

use std::collections::BTreeMap;
use std::path::Path;

use pim_app::store::{OpenMode, Opened, StoreUri, open_uri};
use pim_core::{Iota, Journal, Op, ReplicaId, Store};
use pim_git::GitJournal;
use pim_regression::adapter::{all_iotas, append_grouped};
use pim_regression::legacy_sqlite::SqliteJournal;
use pim_regression::loader::Corpus;

fn stream() -> Vec<Iota> {
    let c = Corpus::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/regression"))
        .unwrap();
    let s = c.streams.values().next().expect("pinned stream");
    assert!(s.spec.families.iter().any(|f| f == "P1") && s.spec.families.iter().any(|f| f == "X1"));
    s.iotas.clone()
}

fn per_ns(iotas: &[Iota]) -> BTreeMap<String, usize> {
    let mut m = BTreeMap::new();
    for i in iotas {
        *m.entry(i.ns.to_string()).or_default() += 1;
    }
    m
}

/// Birth identities recompute; patch targets name existing nodes.
fn identities_hold(iotas: &[Iota]) {
    let created: Vec<_> = iotas
        .iter()
        .filter(|i| i.op.is_create())
        .map(|i| i.target)
        .collect();
    for i in iotas {
        match &i.op {
            Op::Create { .. } => assert_eq!(i.derived_node_id(), i.target, "create birth id"),
            Op::EdgeAdd(e) => assert_eq!(i.derived_edge_id(), e.id, "edge birth id"),
            Op::RefAdd(r) => assert_eq!(i.derived_ref_id(), r.id, "ref birth id"),
            _ => assert!(
                created.contains(&i.target),
                "patch target is an existing node"
            ),
        }
    }
}

fn replica() -> ReplicaId {
    ReplicaId::new("replay")
}

#[test]
fn exact_stream_survives_readmission_snapshot_and_rebuild_on_both_backends() {
    if !pim_regression::isolation::reexec_hermetic(
        "exact_stream_survives_readmission_snapshot_and_rebuild_on_both_backends",
    ) {
        return;
    }
    let iotas = stream();
    assert!(!iotas.is_empty());
    identities_hold(&iotas);
    let namespaces = per_ns(&iotas);
    assert!(namespaces.len() >= 2, "multi-app stream: {namespaces:?}");
    let d = tempfile::tempdir().unwrap();

    // ---- SQLite: fresh load, close, re-admission, rebuild, app layer.
    let db = d.path().join("s.db");
    let fresh = {
        let mut j = SqliteJournal::create_new(&db).unwrap();
        append_grouped(&mut j, &iotas).unwrap();
        Store::open(j, replica()).unwrap().projection().clone()
    };
    for round in 0..2 {
        let mut s = Store::open(SqliteJournal::open_existing(&db).unwrap(), replica()).unwrap();
        let got = all_iotas(&s).unwrap();
        assert_eq!(got, iotas, "sqlite re-admission {round}: exact iotas");
        assert_eq!(per_ns(&got), namespaces);
        assert_eq!(
            s.projection(),
            &fresh,
            "sqlite re-admission {round}: projection"
        );
        s.rebuild().unwrap();
        assert_eq!(s.projection(), &fresh, "sqlite warm rebuild {round}");
    }
    // SQLite is retired from the product: the app layer refuses the store
    // unchanged; the harness's reference context still re-admits it.
    let bytes = std::fs::read(&db).unwrap();
    let e = match open_uri(&StoreUri::Sqlite(db.clone()), "replay", OpenMode::Existing) {
        Err(e) => e,
        Ok(_) => panic!("the product must refuse a SQLite store"),
    };
    assert_eq!(e.code(), "unsupported", "{e}");
    assert_eq!(std::fs::read(&db).unwrap(), bytes, "refused unchanged");
    let journal: pim_app::store::ReferenceJournal =
        Box::new(SqliteJournal::open_existing(&db).unwrap());
    match Store::open(journal, ReplicaId::new("replay")) {
        Ok(s) => {
            assert_eq!(all_iotas(&s).unwrap(), iotas, "reference Existing sqlite");
            assert_eq!(s.projection(), &fresh);
        }
        Err(e) => panic!("reference re-admission: {e}"),
    }

    // ---- Git: fresh load, reopen, snapshot per namespace, WAL tail, rebuild.
    let repo = d.path().join("g.git");
    {
        let mut j = GitJournal::init_bare(&repo).unwrap();
        append_grouped(&mut j, &iotas).unwrap();
    }
    let check_git = |label: &str| {
        let mut s = Store::open(GitJournal::open(&repo).unwrap(), replica()).unwrap();
        assert_eq!(all_iotas(&s).unwrap(), iotas, "git {label}: exact iotas");
        assert_eq!(
            s.projection(),
            &fresh,
            "git {label}: projection equals sqlite"
        );
        s.rebuild().unwrap();
        assert_eq!(s.projection(), &fresh, "git {label}: warm rebuild");
    };
    check_git("reopen (full WAL)");
    let j = GitJournal::open(&repo).unwrap();
    for ns in j.namespaces().unwrap() {
        assert!(j.snapshot(&ns).unwrap().is_some(), "snapshot {ns}");
    }
    drop(j);
    check_git("reopen (snapshot)");
    match open_uri(&StoreUri::Git(repo.clone()), "replay", OpenMode::Existing).unwrap() {
        Opened::Git(s) => assert_eq!(all_iotas(&s).unwrap(), iotas, "app Existing git"),
        _ => panic!("git expected"),
    }

    // A valid WAL tail after the snapshot is replayed after it, exactly.
    let ns = iotas[0].ns.clone();
    let last = iotas
        .iter()
        .filter(|i| i.ns == ns)
        .map(|i| i.lamport)
        .max()
        .unwrap();
    let tail = Iota {
        lamport: last + 1,
        replica: ReplicaId::new("tail"),
        at: 1,
        ns: ns.clone(),
        target: iotas[0].target,
        by: None,
        op: Op::Comment {
            body: "after snapshot".into(),
        },
    };
    {
        let mut j = GitJournal::open(&repo).unwrap();
        j.append(&ns, std::slice::from_ref(&tail)).unwrap();
    }
    let j = GitJournal::open(&repo).unwrap();
    let replayed = j.replay(&ns).unwrap();
    assert_eq!(
        replayed.last(),
        Some(&tail),
        "tail replayed after the snapshot"
    );
    assert_eq!(
        &replayed[..replayed.len() - 1],
        &iotas
            .iter()
            .filter(|i| i.ns == ns)
            .cloned()
            .collect::<Vec<_>>()[..]
    );
}

/// pim-68y: the replay-exact cells expect the AppSpec digests STORED in the
/// pinned stream (recomputed from its `_config` TOML bytes), which are the
/// historical raw-TOML hashes. The shipped defaults are now compiled from
/// apps/*.app.edn and hash differently; the stored bytes stay authoritative.
#[test]
fn replay_exact_expects_the_stored_historical_appspec_digests() {
    let c = Corpus::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/regression"))
        .unwrap();
    let p1 = pim_regression::result::stream_appspec_digests(&c, "P1");
    assert_eq!(
        p1.get("provenance").map(String::as_str),
        Some("0ea5031f1a97a6b201417315bf880bb6fc8d52b513515c84808b4377734ebfa5")
    );
    let shipped = pim_app::config::spec_hash(pim_app::init::shipped("provenance").unwrap());
    assert_ne!(p1["provenance"], shipped);
    let cell = c
        .manifest
        .cells
        .iter()
        .find(|x| x.id == "P1.main/sqlite/library/replay-exact")
        .unwrap();
    assert_eq!(
        pim_regression::result::expected_appspec_digests(&c, cell),
        p1
    );
}
