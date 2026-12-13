//! Native semantic parity (plan `ladybugdb-option-b`, step
//! `semantic-parity`): the real LadybugDB graph against the Rust reference.
//!
//! Every comparison reads the native graph through its fallible
//! `GraphRead` session (never a Rust projection rebuilt from the native
//! export) and compares the COMPLETE reducer records — visible node plus
//! hidden merge state — and original event identities. Writes are the real
//! reference path through pim-app over an in-memory journal.
//!
//! * `every_regression_fixture_*` — all 12 historical fixture families
//!   (issue, guidance, provenance, unbound, cross-namespace): per-command
//!   incremental parity, runner-shaped observations incl. checkpoints and
//!   queries, oracle verdicts unchanged, cold shuffled/duplicated rebuild,
//!   verified rebuild, persistent reopen.
//! * `multi_replica_*` — two replicas with concurrent issue/guidance/
//!   provenance/generic writes, typed values, label/edge/ref/node lifecycle,
//!   a merged blocking cycle and concurrent app pins with lineage props.
//! * `process_runs_*` — process app runs (start/claim/fail/rework/complete)
//!   with `run ready` / `run show` over the native graph.
//! * `storage_read_failures_*` — injected native read failures propagate
//!   from every application read path.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use pim_core::ids::{Namespace, NodeId, ReplicaId};
use pim_core::{GraphRead, Iota, Journal, Mutation, NodeRecord, Props, Store};
use pim_ladybug::{EngineConfig, Fault, LadybugStore};
use pim_regression::adapter::{self, Labels};
use pim_regression::fixture::{Fixture, Oracle};
use pim_regression::ladybug::{
    self, Driver, app_queries, native_journal_counts, observe_read, record_diff, reference_records,
    stamp,
};

use pim_regression::scratch::Scratch;
use serde_json::{Value, json};

fn corpus() -> BTreeMap<String, (Fixture, Oracle)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/regression");
    let mut corpus = BTreeMap::new();
    for family in [
        "A8", "A9", "F1", "G1", "G2", "I1", "I2", "N1", "P1", "P2", "X1", "X2",
    ] {
        let read =
            |folder: &str| std::fs::read(dir.join(folder).join(format!("{family}.json"))).unwrap();
        let fx: Fixture = serde_json::from_slice(&read("fixtures")).unwrap();
        let oracle: Oracle = serde_json::from_slice(&read("oracles")).unwrap();
        assert_eq!(fx.family, family);
        assert_eq!(oracle.family, family);
        assert_eq!(fx.schema, pim_regression::fixture::FIXTURE_SCHEMA);
        assert_eq!(oracle.schema, pim_regression::fixture::ORACLE_SCHEMA);
        corpus.insert(family.to_owned(), (fx, oracle));
    }
    corpus
}

fn cfg() -> EngineConfig {
    EngineConfig::default()
}

fn scratch() -> (tempfile::TempDir, Scratch) {
    let parent = tempfile::tempdir().unwrap();
    let s = Scratch::new(Some(parent.path())).unwrap();
    (parent, s)
}

/// Deterministic Fisher–Yates (xorshift64*).
fn shuffled(events: &[Iota], seed: u64) -> Vec<Iota> {
    let mut v = events.to_vec();
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    for i in (1..v.len()).rev() {
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        let r = x.wrapping_mul(0x2545_F491_4F6C_DD1D);
        v.swap(i, (r % (i as u64 + 1)) as usize);
    }
    v
}

fn by_stamp(events: &[Iota]) -> BTreeMap<(String, u64, String), Value> {
    events
        .iter()
        .map(|i| (stamp(i), serde_json::to_value(i).unwrap()))
        .collect()
}

/// Import `events` shuffled by `seed` in chunks, re-importing the previous
/// chunk each time (exact duplicates), and compare the native records with
/// the reference fold of exactly the imported set after every chunk.
/// Returns the final native records.
fn cold_import(
    store: &LadybugStore,
    events: &[Iota],
    seed: u64,
    chunk: usize,
) -> BTreeMap<NodeId, NodeRecord> {
    let order = shuffled(events, seed);
    let mut imported: Vec<Iota> = Vec::new();
    let mut prev: Vec<Iota> = Vec::new();
    for c in order.chunks(chunk.max(1)) {
        let mut batch = prev.clone();
        batch.extend(c.iter().cloned());
        // Duplicates inside one batch as well as against stored events.
        batch.extend(c.iter().take(1).cloned());
        let rep = store.import_events(&batch).unwrap();
        assert_eq!(rep.imported, c.len(), "seed {seed}: new events");
        assert_eq!(rep.duplicates, prev.len() + c.len().min(1));
        imported.extend(c.iter().cloned());
        let diff = record_diff(
            &store.records().unwrap(),
            &reference_records(&imported).unwrap(),
        );
        assert!(
            diff.is_empty(),
            "seed {seed} after {} events:\n{}",
            imported.len(),
            diff.join("\n")
        );
        prev = c.to_vec();
    }
    store.records().unwrap()
}

/// The complete-record, journal and application-read checks shared by
/// every scenario after the incremental load.
fn rebuild_reopen_and_cold_parity(
    label: &str,
    events: &[Iota],
    incremental: &LadybugStore,
    fx: &Fixture,
    labels: &Labels,
    namespaces: &[String],
    list_args: &[(&str, &str, BTreeMap<String, String>)],
) {
    let truth = reference_records(events).unwrap();
    let inc = incremental.records().unwrap();
    assert!(record_diff(&inc, &truth).is_empty(), "{label}: incremental");
    // Original identities: exactly the reference events, never re-stamped.
    let exported = ladybug::native_events(incremental).unwrap();
    assert_eq!(
        by_stamp(&exported),
        by_stamp(events),
        "{label}: original events"
    );
    assert_eq!(exported.len(), events.len());

    // The incremental store verifies against a clean fold of its events.
    let v = incremental.verify().unwrap();
    assert!(v.mismatched.is_empty(), "{label}: verify {v:?}");
    assert_eq!(v.events, events.len());
    assert_eq!(incremental.records().unwrap(), inc);

    let session = incremental.session(ReplicaId::new("r")).unwrap();
    let inc_obs = observe_read(
        &session,
        native_journal_counts(incremental).unwrap(),
        fx,
        labels,
    )
    .unwrap();
    let inc_app = app_queries(&session, namespaces, list_args, &fx.actor).unwrap();
    drop(session);
    // ... and both equal the reference store folded from the same events.
    let mut rj = pim_core::MemoryJournal::new();
    adapter::append_grouped(&mut rj, events).unwrap();
    let rs = Store::open(rj, ReplicaId::new("reference")).unwrap();
    let ref_obs = observe_read(
        rs.projection(),
        ladybug::journal_counts(rs.journal()).unwrap(),
        fx,
        labels,
    )
    .unwrap();
    assert_eq!(inc_obs, ref_obs, "{label}: native vs reference observation");
    assert_eq!(
        inc_app,
        app_queries(rs.projection(), namespaces, list_args, &fx.actor).unwrap(),
        "{label}: native vs reference application reads"
    );

    // Cold rebuilds (memory): shuffled orders, chunked, with duplicates.
    for (seed, chunk) in [(1u64, 1usize), (7, 3), (42, 11)] {
        let cold = LadybugStore::memory(&cfg()).unwrap();
        let recs = cold_import(&cold, events, seed, chunk);
        assert_eq!(recs, inc, "{label}: cold seed {seed} != incremental");
        let s = cold.session(ReplicaId::new("r")).unwrap();
        let obs = observe_read(&s, native_journal_counts(&cold).unwrap(), fx, labels).unwrap();
        assert_eq!(obs, inc_obs, "{label}: cold observation seed {seed}");
        assert_eq!(
            app_queries(&s, namespaces, list_args, &fx.actor).unwrap(),
            inc_app,
            "{label}: cold application reads seed {seed}"
        );
    }

    // Persistent: one import, close, reopen through admission.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    {
        let p = LadybugStore::create_detached(&path, &cfg()).unwrap();
        p.import_events(&shuffled(events, 99)).unwrap();
    }
    let p = LadybugStore::open_detached(&path, &cfg()).unwrap();
    assert_eq!(p.records().unwrap(), inc, "{label}: persistent reopen");
    assert_eq!(
        by_stamp(&ladybug::native_events(&p).unwrap()),
        by_stamp(events)
    );
    let s = p.session(ReplicaId::new("r")).unwrap();
    assert_eq!(
        observe_read(&s, native_journal_counts(&p).unwrap(), fx, labels).unwrap(),
        inc_obs,
        "{label}: persistent observation"
    );
    assert_eq!(
        app_queries(&s, namespaces, list_args, &fx.actor).unwrap(),
        inc_app,
        "{label}: persistent application reads"
    );
}

fn assert_oracle(oracle: &Oracle, stage: &str, obs: &Value) -> usize {
    let mut count = 0;
    for a in &oracle.assertions {
        if !a
            .stages
            .as_ref()
            .map_or(a.at == "final" || stage == "live", |s| {
                s.iter().any(|v| v == stage)
            })
        {
            continue;
        }
        let mut scoped;
        let scope = if a.at == "final" {
            obs
        } else {
            scoped = obs["scopes"][&a.at].clone();
            scoped
                .as_object_mut()
                .expect("missing checkpoint")
                .insert("@root".into(), obs.clone());
            &scoped
        };
        let verdict = pim_regression::oracle::judge(a, scope);
        assert!(verdict.is_match(), "{stage}/{}: {verdict:?}", a.id);
        count += 1;
    }
    count
}

// ---------------------------------------------------------------------------

#[test]
fn every_regression_fixture_has_native_parity_and_unchanged_verdicts() {
    if !pim_regression::isolation::reexec_hermetic(
        "every_regression_fixture_has_native_parity_and_unchanged_verdicts",
    ) {
        return;
    }
    let c = corpus();
    let (_p, scratch) = scratch();
    let mut apps: BTreeSet<String> = BTreeSet::new();
    let mut judged = 0usize;
    let mut compared = 0usize;
    let mut report = serde_json::Map::new();
    assert_eq!(c.len(), 12, "historical fixture families");
    for (family, (fx, oracle)) in &c {
        let native = LadybugStore::memory(&cfg()).unwrap();
        let p = ladybug::load_fixture(fx, &scratch, &native).unwrap();
        assert!(
            p.mismatches.is_empty(),
            "{family}: native parity mismatches:\n{}",
            p.mismatches.join("\n")
        );
        assert_eq!(p.compared_steps, fx.steps.len() + 1, "{family}");
        assert_eq!(p.native, p.reference, "{family}");
        assert_eq!(p.native_app, p.reference_app, "{family}");
        compared += p.compared_steps;
        for n in &fx.namespaces {
            apps.extend(n.app.clone());
        }

        // Oracle verdicts on the native-derived live observation equal the
        // reference verdicts, and the reference still matches its oracle
        // (historical expectations unchanged).
        assert_eq!(p.native["steps_unmet"], json!([]), "{family}");
        let mut fam_judged = assert_oracle(oracle, "live", &p.native);
        // Rebuild stage: reference fold of the journal vs cold native.
        let mut j = pim_core::MemoryJournal::new();
        adapter::append_grouped(&mut j, &p.events).unwrap();
        let rs = Store::open(j, ReplicaId::new(&fx.replica)).unwrap();
        let mut ref_rebuild = adapter::observe(&rs, fx, &p.labels).unwrap();
        let cold = LadybugStore::memory(&cfg()).unwrap();
        cold.import_events(&shuffled(&p.events, 5)).unwrap();
        let cs = cold.session(ReplicaId::new("r")).unwrap();
        let mut nat_rebuild =
            observe_read(&cs, native_journal_counts(&cold).unwrap(), fx, &p.labels).unwrap();
        drop(cs);
        let lm = serde_json::to_value(&p.labels).unwrap();
        ref_rebuild["label_map"] = lm.clone();
        nat_rebuild["label_map"] = lm;
        assert_eq!(nat_rebuild, ref_rebuild, "{family}: rebuild observation");
        for key in [
            "nodes",
            "unlabeled_nodes",
            "journal",
            "readiness",
            "bindings",
        ] {
            assert_eq!(p.native[key], nat_rebuild[key], "{family}: rebuilt {key}");
        }
        fam_judged += assert_oracle(oracle, "rebuild", &nat_rebuild);
        judged += fam_judged;

        rebuild_reopen_and_cold_parity(
            family,
            &p.events,
            &native,
            fx,
            &p.labels,
            &ladybug::fixture_namespaces(fx),
            &[],
        );
        report.insert(
            family.clone(),
            json!({
                "events": p.events.len(),
                "records": p.native_records.len(),
                "steps_compared": p.compared_steps,
                "assertions_judged": fam_judged,
                "apps": fx.namespaces.iter().map(|n| n.app.clone()).collect::<Vec<_>>(),
            }),
        );
    }
    for app in ["issue", "guidance", "provenance"] {
        assert!(apps.contains(app), "fixtures cover {app}");
    }
    assert!(judged >= 45, "oracle assertions judged: {judged}");
    println!(
        "LADYBUG_PARITY_FIXTURES {}",
        json!({"families": report, "assertions_judged": judged, "comparisons": compared})
    );
}

// ---------------------------------------------------------------------------

fn fixture(v: Value) -> Fixture {
    serde_json::from_value(v).unwrap()
}

fn base_fixture(family: &str, replica: &str, actor: &str) -> Fixture {
    fixture(json!({
        "schema": "pim-regression-fixture/v1",
        "family": family,
        "description": "ladybug parity scenario",
        "replica": replica,
        "actor": actor,
        "namespaces": [
            {"name": "work", "app": "issue"},
            {"name": "rules", "app": "guidance"},
            {"name": "prov", "app": "provenance"},
            {"name": "lab", "app": null},
            {"name": "pinned", "app": null},
        ],
        "steps": [],
    }))
}

fn ok(r: Result<Value, String>, what: &str) -> Value {
    r.unwrap_or_else(|e| panic!("{what}: {e}"))
}

fn node_id(v: &Value) -> String {
    v["node"]["id"].as_str().unwrap().to_string()
}

fn edge_id(d: &Driver<'_>, from: &str, ty: &str, to: &str) -> Vec<String> {
    let s = d.native.session(ReplicaId::new("probe")).unwrap();
    let from = NodeId::parse(from).unwrap();
    let to = NodeId::parse(to).unwrap();
    s.outgoing(&from)
        .unwrap()
        .into_iter()
        .filter(|e| e.ty == ty && e.to == to)
        .map(|e| e.id.to_hex())
        .collect()
}

fn ref_ids(d: &Driver<'_>, node: &str) -> Vec<String> {
    let s = d.native.session(ReplicaId::new("probe")).unwrap();
    s.node(&NodeId::parse(node).unwrap())
        .unwrap()
        .unwrap()
        .refs
        .iter()
        .map(|r| r.id.to_hex())
        .collect()
}

/// Bind `ns` to the shipped `app` spec with lineage props (an app pin).
fn pin(d: &mut Driver<'_>, ns: &str, app: &str, lineage: &str) {
    use pim_app::store::with_journal_store;
    let text = pim_app::init::shipped(app).unwrap();
    let actor = d.fx.actor.clone();
    d.ctx.enter_config().unwrap();
    with_journal_store!(d.ctx.opened(), s => -> Result<(), pim_core::Error> {
        let imp = pim_app::config::import_spec(s, text, None, Some(&actor))?;
        let extra = Props::from([
            ("lineage".to_string(), json!({"instance": lineage, "rev": 1.5})),
        ]);
        pim_app::config::bind_with(s, ns, imp.node, extra, Some(&actor))?;
        Ok(())
    })
    .unwrap();
    d.sync(&format!("pin {ns} {app}")).unwrap();
}

#[test]
fn multi_replica_merged_history_matches_reference() {
    if !pim_regression::isolation::reexec_hermetic("multi_replica_merged_history_matches_reference")
    {
        return;
    }
    let (_p, scratch) = scratch();
    let fa = base_fixture("MRA", "replica-a", "alice");
    let na = LadybugStore::memory(&cfg()).unwrap();
    let mut a = Driver::open(&fa, &scratch, &na, &[]).unwrap();

    // ---- shared prefix (replica A)
    let t1 = node_id(&ok(
        a.command("work", "create", &[("title", "Ship record")], None)
            .unwrap(),
        "t1",
    ));
    let t2 = node_id(&ok(
        a.command(
            "work",
            "create",
            &[("title", "Write docs"), ("priority", "p1")],
            None,
        )
        .unwrap(),
        "t2",
    ));
    let r_old = node_id(&ok(
        a.command(
            "rules",
            "remember",
            &[
                ("text", "Use uv run"),
                ("scope", "repo"),
                ("strength", "must"),
            ],
            None,
        )
        .unwrap(),
        "rule",
    ));
    let src = node_id(&ok(
        a.verb(
            "prov",
            "node_create",
            json!({"kind": "source", "prop-str": ["title=Paper"], "label": ["source:paper"]}),
        )
        .unwrap(),
        "source",
    ));
    let c1 = node_id(&ok(
        a.command(
            "prov",
            "claim-fact",
            &[("statement", "Water boils at 100C"), ("source", &src)],
            None,
        )
        .unwrap(),
        "claim",
    ));
    let s1 = node_id(&ok(
        a.verb(
            "lab",
            "node_create",
            json!({
                "kind": "sample",
                "prop": ["score=0.1", "tiny=5e-324", "tags=[\"a\",\"b\"]"],
                "label": ["hot"],
            }),
        )
        .unwrap(),
        "s1",
    ));
    let s2 = node_id(&ok(
        a.verb(
            "lab",
            "node_create",
            json!({"kind": "sample", "prop-str": ["title=two"]}),
        )
        .unwrap(),
        "s2",
    ));
    ok(
        a.verb(
            "lab",
            "edge_add",
            json!({"from": s1, "to": s2, "type": "relates", "prop": ["w=0.25"]}),
        )
        .unwrap(),
        "edge",
    );
    ok(a.verb("lab", "ref_add", json!({"node": s1, "kind": "url", "target": "https://example.invalid/1", "role": "evidence"})).unwrap(), "ref");
    let e1 = edge_id(&a, &s1, "relates", &s2);
    assert_eq!(e1.len(), 1);
    let r1 = ref_ids(&a, &s1);
    assert_eq!(r1.len(), 1);
    let prefix = a.events().unwrap();

    // ---- replica B receives the prefix
    let fb = base_fixture("MRB", "replica-b", "bob");
    let nb = LadybugStore::memory(&cfg()).unwrap();
    let mut b = Driver::open(&fb, &scratch, &nb, &prefix).unwrap();

    // ---- concurrent writes on A
    ok(
        a.command("work", "claim", &[("id", &t1)], None).unwrap(),
        "claim t1",
    );
    ok(
        a.verb(
            "work",
            "edge_add",
            json!({"from": t1, "to": t2, "type": "blocks"}),
        )
        .unwrap(),
        "t1 blocks t2",
    );
    ok(
        a.verb(
            "work",
            "edge_add",
            json!({"from": t1, "to": t2, "type": "parent-child"}),
        )
        .unwrap(),
        "t2 parent of t1",
    );
    ok(
        a.command(
            "rules",
            "remember",
            &[
                ("text", "Use uv run --frozen"),
                ("scope", "repo"),
                ("supersedes", &r_old),
            ],
            None,
        )
        .unwrap(),
        "supersede",
    );
    ok(
        a.command(
            "prov",
            "support",
            &[
                ("claim", &c1),
                ("summary", "measured"),
                ("confidence", "0.95"),
                ("evidence", "measurement"),
            ],
            None,
        )
        .unwrap(),
        "support",
    );
    ok(
        a.verb(
            "lab",
            "node_update",
            json!({"id": s1, "set": ["score=0.30000000000000004", "neg=-0.0"]}),
        )
        .unwrap(),
        "update A",
    );
    ok(
        a.verb("lab", "label_rm", json!({"id": s1, "label": "hot"}))
            .unwrap(),
        "label rm",
    );
    ok(
        a.verb("lab", "edge_rm", json!({"from": s1, "edge": e1[0]}))
            .unwrap(),
        "edge rm",
    );
    ok(
        a.verb(
            "lab",
            "edge_add",
            json!({"from": s1, "to": s2, "type": "relates", "prop": ["w=0.25"]}),
        )
        .unwrap(),
        "edge re-add",
    );
    ok(
        a.verb("lab", "ref_rm", json!({"node": s1, "reference": r1[0]}))
            .unwrap(),
        "ref rm",
    );
    ok(
        a.verb("lab", "node_close", json!({"id": s2, "reason": "done"}))
            .unwrap(),
        "close s2",
    );
    ok(
        a.verb("lab", "comment", json!({"id": s1, "text": "from A ✓"}))
            .unwrap(),
        "comment A",
    );
    pin(&mut a, "pinned", "issue", "doc-a");

    // ---- concurrent writes on B
    let t3 = node_id(&ok(
        b.command("work", "create", &[("title", "Triage")], None)
            .unwrap(),
        "t3",
    ));
    ok(
        b.command("work", "close", &[("id", &t3), ("reason", "dup")], None)
            .unwrap(),
        "close t3",
    );
    ok(
        b.verb(
            "work",
            "comment",
            json!({"id": t1, "text": "concurrent with A's claim"}),
        )
        .unwrap(),
        "comment t1",
    );
    ok(
        b.verb(
            "work",
            "edge_add",
            json!({"from": t2, "to": t1, "type": "blocks"}),
        )
        .unwrap(),
        "t2 blocks t1",
    );
    ok(
        b.verb(
            "work",
            "edge_add",
            json!({"from": t2, "to": t1, "type": "parent-child"}),
        )
        .unwrap(),
        "t1 parent of t2",
    );
    ok(
        b.verb("work", "comment", json!({"id": t2, "text": "needs review"}))
            .unwrap(),
        "comment t2",
    );
    ok(
        b.command(
            "prov",
            "refute",
            &[
                ("claim", &c1),
                ("summary", "altitude"),
                ("confidence", "0.6"),
            ],
            None,
        )
        .unwrap(),
        "refute",
    );
    ok(
        b.command(
            "rules",
            "retire",
            &[("id", &r_old), ("reason", "obsolete")],
            None,
        )
        .unwrap(),
        "retire",
    );
    ok(
        b.verb(
            "lab",
            "node_update",
            json!({"id": s1, "set": [
                "score=1.7976931348623157e308",
                "big=18446744073709551615",
                "small=-9223372036854775808",
                "nested={\"k\":[1,2.5,null,true,\"ü\\u0000\"]}",
            ]}),
        )
        .unwrap(),
        "update B",
    );
    ok(
        b.verb("lab", "label_add", json!({"id": s1, "label": "hot"}))
            .unwrap(),
        "label re-add",
    );
    ok(
        b.verb("lab", "label_add", json!({"id": s1, "label": "cold"}))
            .unwrap(),
        "label add",
    );
    ok(
        b.verb(
            "lab",
            "edge_add",
            json!({"from": s1, "to": s2, "type": "relates", "prop": ["w=0.25"]}),
        )
        .unwrap(),
        "parallel edge",
    );
    ok(
        b.verb(
            "lab",
            "ref_add",
            json!({"node": s1, "kind": "doi", "target": "10.1/x"}),
        )
        .unwrap(),
        "ref B",
    );
    ok(
        b.verb("lab", "node_rm", json!({"id": s2, "yes": true}))
            .unwrap(),
        "tombstone s2",
    );
    ok(
        b.verb("lab", "comment", json!({"id": s1, "text": "from B"}))
            .unwrap(),
        "comment B",
    );
    pin(&mut b, "pinned", "guidance", "doc-b");

    for d in [&a, &b] {
        assert!(
            d.mismatches.is_empty(),
            "{}: per-command parity:\n{}",
            d.fx.replica,
            d.mismatches.join("\n")
        );
    }
    assert!(a.compared >= 20 && b.compared >= 14);

    // ---- merge: the union of both journals
    let ea = a.events().unwrap();
    let eb = b.events().unwrap();
    let mut merged: BTreeMap<(String, u64, String), Iota> = BTreeMap::new();
    for i in ea.iter().chain(eb.iter()) {
        if let Some(prev) = merged.insert(stamp(i), i.clone()) {
            assert_eq!(
                serde_json::to_value(&prev).unwrap(),
                serde_json::to_value(i).unwrap(),
                "a stamp names one event"
            );
        }
    }
    let events: Vec<Iota> = merged.into_values().collect();
    let replicas: BTreeSet<String> = events.iter().map(|i| i.replica.to_string()).collect();
    assert!(
        replicas.contains("replica-a") && replicas.contains("replica-b"),
        "{replicas:?}"
    );
    // The reference fold is order-independent (sanity for the oracle).
    let truth = reference_records(&events).unwrap();
    for seed in [3u64, 11] {
        assert_eq!(reference_records(&shuffled(&events, seed)).unwrap(), truth);
    }

    let native = LadybugStore::memory(&cfg()).unwrap();
    let recs = cold_import(&native, &events, 2024, 4);
    assert!(record_diff(&recs, &truth).is_empty());

    // Merged semantics observed natively equal the reference.
    let ns = |s: &str| Namespace::new(s);
    let tid = |h: &str| NodeId::parse(h).unwrap();
    let mut rj = pim_core::MemoryJournal::new();
    adapter::append_grouped(&mut rj, &events).unwrap();
    let rstore = Store::open(rj, ReplicaId::new("merge-ref")).unwrap();
    let session = native.session(ReplicaId::new("merge")).unwrap();
    let view = pim_app::config::fold(&session).unwrap();
    let spec = ladybug::user_info(&session, "work", "alice")
        .unwrap()
        .resolved
        .spec
        .unwrap();
    let nr = pim_core::appspec::readiness::readiness(&spec, &session, &ns("work")).unwrap();
    let rr =
        pim_core::appspec::readiness::readiness(&spec, rstore.projection(), &ns("work")).unwrap();
    assert_eq!(nr, rr, "merged readiness: native vs reference");
    // Merged blocking cycles (blocks t1<->t2 and parent-child t1<->t2): valid
    // history, stored and reported, not rejected or repaired. Every member
    // is listed (#15).
    assert_eq!(
        nr.cycles,
        BTreeSet::from([tid(&t1), tid(&t2)]),
        "merged cycle members"
    );
    assert!(
        nr.is_blocked(&tid(&t1)) && nr.is_blocked(&tid(&t2)),
        "mutual blocks"
    );
    assert_eq!(nr.ready_ids(), rr.ready_ids());
    assert_eq!(nr.blocked_ids(), rr.blocked_ids());
    // Concurrent pins: both bindings active → ambiguous, natively too.
    assert!(view.is_ambiguous("pinned"));
    let s1n = session.node(&tid(&s1)).unwrap().unwrap();
    assert!(s1n.props.contains_key("big") && s1n.props.contains_key("neg"));
    assert_eq!(s1n.props["tiny"], json!(5e-324));
    assert_eq!(
        session.outgoing(&tid(&s1)).unwrap().len(),
        2,
        "parallel identical edges kept"
    );
    assert!(session.node(&tid(&s2)).unwrap().unwrap().tombstoned);

    let nss: Vec<String> = ["work", "rules", "prov", "lab", "pinned"]
        .map(String::from)
        .to_vec();
    let list_args: Vec<(&str, &str, BTreeMap<String, String>)> = vec![
        (
            "rules",
            "recall",
            BTreeMap::from([("scope".to_string(), "repo".to_string())]),
        ),
        (
            "rules",
            "recall",
            BTreeMap::from([("kind".to_string(), "rule".to_string())]),
        ),
    ];
    let nat_app = app_queries(&session, &nss, &list_args, "alice").unwrap();
    let ref_app = app_queries(rstore.projection(), &nss, &list_args, "alice").unwrap();
    assert_eq!(nat_app, ref_app, "merged application reads");
    assert!(
        !nat_app["work"]["readiness"]["data"]["cycles"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    // History may hold the merged cycle; a NEW cycle-closing write is still
    // refused by write-time admission, natively as in the reference.
    let mut w = native.session(ReplicaId::new("writer")).unwrap();
    w.set_appspec(Some(spec.clone()));
    let mut add = Mutation::edge_add(tid(&t1), tid(&t2), "blocks", Props::new());
    add.by = Some(pim_core::ActorId::new("alice"));
    let before = native.records().unwrap();
    let ne = w.apply(&ns("work"), vec![add.clone()]).unwrap_err();
    let mut rs = Store::open(
        {
            let mut j = pim_core::MemoryJournal::new();
            adapter::append_grouped(&mut j, &events).unwrap();
            j
        },
        ReplicaId::new("writer"),
    )
    .unwrap();
    rs.set_appspec(Some(spec));
    let re = rs.apply(&ns("work"), vec![add]).unwrap_err();
    assert_eq!(ne.code(), re.code(), "{ne} / {re}");
    assert_eq!(
        native.records().unwrap(),
        before,
        "refused write changed nothing"
    );
    drop(w);
    drop(session);

    let mut fx = base_fixture("MR", "replica-a", "alice");
    fx.steps.clear();
    let mut labels = Labels::default();
    for (l, h) in [
        ("t1", &t1),
        ("t2", &t2),
        ("s1", &s1),
        ("s2", &s2),
        ("c1", &c1),
        ("r_old", &r_old),
    ] {
        labels.nodes.insert(l.to_string(), h.clone());
    }
    rebuild_reopen_and_cold_parity(
        "multi-replica",
        &events,
        &native,
        &fx,
        &labels,
        &nss,
        &list_args,
    );
    let _ = view;
    println!(
        "LADYBUG_PARITY_MULTI_REPLICA {}",
        json!({"events": events.len(), "replicas": replicas, "records": truth.len(),
               "comparisons": a.compared + b.compared})
    );
}

// ---------------------------------------------------------------------------
// Merged cycles and same-id edge replacement (#14, #15, #16): both backends
// fold the same history to the same readiness.

fn issue_spec() -> pim_core::AppSpec {
    let app = pim_document::shipped_app("issue").unwrap();
    pim_core::AppSpec::from_toml(&app.toml).unwrap()
}

/// A reference writer with no blocking set: it accepts the cycle-closing
/// edges a merge would bring in, so its journal is merged history.
fn merged_writer() -> Store<pim_core::MemoryJournal> {
    Store::new(pim_core::MemoryJournal::new(), ReplicaId::new("r1"))
        .with_blocking_edge_types(BTreeSet::new())
}

fn task_node(s: &mut Store<pim_core::MemoryJournal>, n: &Namespace, title: &str) -> NodeId {
    let p = Props::from([("title".to_string(), json!(title))]);
    s.apply(n, vec![Mutation::create("task", p)])
        .unwrap()
        .created[0]
}

fn link(s: &mut Store<pim_core::MemoryJournal>, n: &Namespace, from: NodeId, to: NodeId, ty: &str) {
    s.apply(n, vec![Mutation::edge_add(from, to, ty, Props::new())])
        .unwrap();
}

/// The reference store folded from `events`.
fn reference_store(events: &[Iota]) -> Store<pim_core::MemoryJournal> {
    let mut j = pim_core::MemoryJournal::new();
    adapter::append_grouped(&mut j, events).unwrap();
    Store::open(j, ReplicaId::new("reference")).unwrap()
}

/// Readiness of `ns` on the reference store, on a native Ladybug store
/// importing the same events (bulk adjacency path), and on the projection
/// rebuilt from the reference records; all three must be equal.
fn readiness_parity(
    label: &str,
    events: &[Iota],
    ns: &Namespace,
) -> pim_core::appspec::readiness::ReadinessReport {
    use pim_core::appspec::readiness::readiness;
    let spec = issue_spec();
    let rs = reference_store(events);
    let rr = readiness(&spec, rs.projection(), ns).unwrap();
    let native = LadybugStore::memory(&cfg()).unwrap();
    native.import_events(events).unwrap();
    assert!(
        record_diff(
            &native.records().unwrap(),
            &reference_records(events).unwrap()
        )
        .is_empty(),
        "{label}: records"
    );
    let session = native.session(ReplicaId::new("r")).unwrap();
    assert!(
        session.namespace_adjacency(ns).unwrap().is_some(),
        "{label}: native reads adjacency in bulk"
    );
    let nr = readiness(&spec, &session, ns).unwrap();
    assert_eq!(nr, rr, "{label}: native vs reference readiness");
    let rebuilt = pim_core::Projection::from_records(rs.projection().records().cloned());
    assert_eq!(
        readiness(&spec, &rebuilt, ns).unwrap(),
        rr,
        "{label}: from_records readiness"
    );
    rr
}

#[test]
fn merged_cycles_have_equal_readiness_on_both_backends() {
    let n = Namespace::new("work");

    // A merged parent-child cycle under a blocked member.
    let mut s = merged_writer();
    let (x, y, z) = (
        task_node(&mut s, &n, "x"),
        task_node(&mut s, &n, "y"),
        task_node(&mut s, &n, "z"),
    );
    link(&mut s, &n, x, y, "parent-child");
    link(&mut s, &n, y, x, "parent-child");
    link(&mut s, &n, y, z, "blocks");
    let events = s.journal().replay(&n).unwrap();
    let r = readiness_parity("parent cycle", &events, &n);
    assert_eq!(r.cycles, BTreeSet::from([x, y]));
    assert!(r.is_blocked(&x) && r.is_blocked(&y) && !r.is_blocked(&z));

    // A merged blocks cycle.
    let mut s = merged_writer();
    let (a, b) = (task_node(&mut s, &n, "a"), task_node(&mut s, &n, "b"));
    link(&mut s, &n, a, b, "blocks");
    link(&mut s, &n, b, a, "blocks");
    let events = s.journal().replay(&n).unwrap();
    let r = readiness_parity("blocks cycle", &events, &n);
    assert_eq!(r.cycles, BTreeSet::from([a, b]));
    assert!(r.is_blocked(&a) && r.is_blocked(&b));

    // A cycle only through a tombstoned node: both backends return the
    // tombstoned node's edges (Ladybug from its bulk adjacency), and
    // readiness drops it.
    let mut s = merged_writer();
    let (a, t) = (task_node(&mut s, &n, "a"), task_node(&mut s, &n, "t"));
    link(&mut s, &n, a, t, "blocks");
    link(&mut s, &n, t, a, "blocks");
    s.apply(&n, vec![Mutation::on(t, pim_core::Op::Tombstone)])
        .unwrap();
    let events = s.journal().replay(&n).unwrap();
    let native = LadybugStore::memory(&cfg()).unwrap();
    native.import_events(&events).unwrap();
    let session = native.session(ReplicaId::new("r")).unwrap();
    let bulk = session.namespace_adjacency(&n).unwrap().unwrap();
    assert!(
        bulk.incoming
            .get(&a)
            .is_some_and(|es| es.iter().any(|e| e.from == t)),
        "native bulk adjacency returns the tombstoned node's edge"
    );
    drop(session);
    let r = readiness_parity("tombstoned cycle", &events, &n);
    assert!(r.cycles.is_empty(), "{:?}", r.cycles);
    assert!(r.is_ready(&a));
}

/// Incoming edges of `ids` through a `GraphRead`, sorted by edge id.
fn incoming_of<G: GraphRead + ?Sized>(g: &G, ids: &[NodeId]) -> Vec<Vec<pim_core::Edge>> {
    ids.iter()
        .map(|id| {
            let mut v = g.incoming(id).unwrap();
            v.sort_by_key(|a| a.id);
            v
        })
        .collect()
}

/// #14: a same-id `EdgeAdd` that moves E's parent-child edge from K1 to K2,
/// with W waiting for K1's children. The losing iota is listed (and
/// journaled) first, the order that left a stale incoming entry under K1
/// in the reference fold; Ladybug recreates the relationship row and never
/// had one. The EDN store goes through `pim_app::edn::import`, the on-disk
/// Ladybug store through `import_events`; both are compared with each other
/// and with `Projection::from_records`, then again after a cold reopen.
#[test]
fn same_id_edge_replacement_has_equal_reads_on_both_backends() {
    use pim_core::appspec::readiness::readiness;
    use pim_core::{Edge, EdgeId, Op};
    let n = Namespace::new("work");
    let spec = issue_spec();
    let mut s = merged_writer();
    let (w, k1, k2, e) = (
        task_node(&mut s, &n, "W"),
        task_node(&mut s, &n, "K1"),
        task_node(&mut s, &n, "K2"),
        task_node(&mut s, &n, "E"),
    );
    link(&mut s, &n, w, k1, "waits-for");
    let mut events = s.journal().replay(&n).unwrap();
    let l = s.clock().lamport();
    let add = |lamport: u64, replica: &str, to: NodeId, id: EdgeId| Iota {
        lamport,
        replica: ReplicaId::new(replica),
        at: 2_000_000_000_000 + lamport as i64,
        ns: n.clone(),
        target: e,
        by: None,
        op: Op::EdgeAdd(Edge {
            id,
            from: e,
            to,
            ty: "parent-child".into(),
            props: Props::new(),
        }),
    };
    let mut loser = add(l + 1, "r1", k1, EdgeId::ZERO);
    let id = loser.derived_edge_id();
    if let Op::EdgeAdd(edge) = &mut loser.op {
        edge.id = id;
    }
    let winner = add(l + 2, "r2", k2, id);
    events.push(loser);
    events.push(winner);

    let truth =
        pim_core::Projection::from_records(reference_records(&events).unwrap().into_values());
    let ids = [w, k1, k2, e];
    let want_in = incoming_of(&truth, &ids);
    assert!(want_in[1].iter().all(|x| x.id != id), "no entry under K1");
    assert_eq!(want_in[2].iter().filter(|x| x.id == id).count(), 1);
    let want_r = readiness(&spec, &truth, &n).unwrap();
    // E is no longer K1's child: W waits for nothing.
    assert!(!want_r.is_blocked(&w), "{:?}", want_r.nodes[&w].blockers);

    let dir = tempfile::tempdir().unwrap();
    let timeout = std::time::Duration::from_secs(5);
    let edn_path = dir.path().join("graph.edn");
    let commands: Vec<Vec<Iota>> = events.iter().map(|i| vec![i.clone()]).collect();
    pim_app::edn::import(&edn_path, timeout, false, &commands).unwrap();
    let lb_path = dir.path().join("graph.lbug");
    {
        let lb = LadybugStore::create_detached(&lb_path, &cfg()).unwrap();
        lb.import_events(&events).unwrap();
        let session = lb.session(ReplicaId::new("r")).unwrap();
        assert_eq!(incoming_of(&session, &ids), want_in, "ladybug incoming");
        assert_eq!(
            readiness(&spec, &session, &n).unwrap(),
            want_r,
            "ladybug readiness"
        );
    }
    for pass in ["first open", "cold reopen"] {
        let edn = pim_app::edn::open(
            &edn_path,
            ReplicaId::new("r"),
            pim_app::OpenMode::ReadOnly,
            timeout,
            false,
        )
        .unwrap();
        assert_eq!(incoming_of(&edn, &ids), want_in, "edn incoming ({pass})");
        assert_eq!(
            readiness(&spec, &edn, &n).unwrap(),
            want_r,
            "edn readiness ({pass})"
        );
        drop(edn);
        let lb = LadybugStore::open_detached(&lb_path, &cfg()).unwrap();
        let session = lb.session(ReplicaId::new("r")).unwrap();
        assert_eq!(
            incoming_of(&session, &ids),
            want_in,
            "ladybug incoming ({pass})"
        );
        assert_eq!(
            readiness(&spec, &session, &n).unwrap(),
            want_r,
            "ladybug readiness ({pass})"
        );
    }
}

/// A merged parent-child cycle P <-> C where P is held by an open task Z
/// and has the lower id. Before #16 the walk entered the cycle at P and
/// left C ready, so `claim C` succeeded; C is now blocked through P and
/// the issue app's `claim` (`:refuse_if {:blocked true}`) refuses it.
#[test]
fn claim_refuses_a_node_blocked_under_a_merged_parent_cycle() {
    if !pim_regression::isolation::reexec_hermetic(
        "claim_refuses_a_node_blocked_under_a_merged_parent_cycle",
    ) {
        return;
    }
    let (_p, scratch) = scratch();
    let fa = base_fixture("MCA", "replica-a", "alice");
    let na = LadybugStore::memory(&cfg()).unwrap();
    let mut a = Driver::open(&fa, &scratch, &na, &[]).unwrap();
    let create = |d: &mut Driver<'_>, title: &str| {
        node_id(&ok(
            d.command("work", "create", &[("title", title)], None)
                .unwrap(),
            title,
        ))
    };
    let z = create(&mut a, "Z open blocker");
    let u = create(&mut a, "U");
    let v = create(&mut a, "V");
    let (parent, child) = if u < v { (u, v) } else { (v, u) };
    let edge = |d: &mut Driver<'_>, from: &str, to: &str, ty: &str| {
        ok(
            d.verb(
                "work",
                "edge_add",
                json!({"from": from, "to": to, "type": ty}),
            )
            .unwrap(),
            ty,
        );
    };
    edge(&mut a, &parent, &z, "blocks");
    let prefix = a.events().unwrap();
    let fb = base_fixture("MCB", "replica-b", "bob");
    let nb = LadybugStore::memory(&cfg()).unwrap();
    let mut b = Driver::open(&fb, &scratch, &nb, &prefix).unwrap();
    edge(&mut a, &child, &parent, "parent-child");
    edge(&mut b, &parent, &child, "parent-child");
    let mut merged: BTreeMap<(String, u64, String), Iota> = BTreeMap::new();
    for i in a.events().unwrap().into_iter().chain(b.events().unwrap()) {
        merged.insert(stamp(&i), i);
    }
    let events: Vec<Iota> = merged.into_values().collect();

    let fc = base_fixture("MCC", "replica-c", "carol");
    let nc = LadybugStore::memory(&cfg()).unwrap();
    let mut c = Driver::open(&fc, &scratch, &nc, &events).unwrap();
    let err = c
        .command("work", "claim", &[("id", &child)], None)
        .unwrap()
        .unwrap_err();
    assert!(err.contains("not_ready"), "{err}");
    assert!(c.mismatches.is_empty(), "{}", c.mismatches.join("\n"));
}

// ---------------------------------------------------------------------------

fn run_cmd(d: &mut Driver<'_>, args: &[(&str, &str)]) -> Result<Value, String> {
    d.command("proc", "run", args, None).unwrap()
}

fn occurrence(v: &Value) -> String {
    v["actionable"][0]["occurrence"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn process_runs_match_reference_over_the_native_graph() {
    if !pim_regression::isolation::reexec_hermetic(
        "process_runs_match_reference_over_the_native_graph",
    ) {
        return;
    }
    let (_p, scratch) = scratch();
    let fx = fixture(json!({
        "schema": "pim-regression-fixture/v1",
        "family": "PR",
        "description": "process runs",
        "replica": "fixture",
        "actor": "planner",
        "namespaces": [{"name": "proc", "app": "process"}, {"name": "work", "app": "issue"}],
        "steps": [],
    }));
    let native = LadybugStore::memory(&cfg()).unwrap();
    let mut d = Driver::open(&fx, &scratch, &native, &[]).unwrap();
    let mk = |d: &mut Driver<'_>, kind: &str, props: &[&str], labels: &[&str]| {
        node_id(&ok(
            d.verb(
                "proc",
                "node_create",
                json!({"kind": kind, "prop": props, "label": labels}),
            )
            .unwrap(),
            kind,
        ))
    };
    let edge = |d: &mut Driver<'_>, from: &str, to: &str, ty: &str, props: &[&str]| {
        ok(
            d.verb(
                "proc",
                "edge_add",
                json!({"from": from, "to": to, "type": ty, "prop": props}),
            )
            .unwrap(),
            ty,
        );
    };
    // q: start -> task (rework 1) -> gateway -(ship)-> end
    //                                     \-(polish)-> polish task -> end
    let q = mk(&mut d, "process", &["title=\"Q\""], &["pim-alias:q"]);
    let st = mk(&mut d, "start-event", &[], &[]);
    let t = mk(
        &mut d,
        "task",
        &["executor={\"kind\":\"agent\"}", "rework={\"max_cycles\":1}"],
        &[],
    );
    let g = mk(
        &mut d,
        "exclusive-gateway",
        &["outcomes=[\"ship\",\"polish\"]"],
        &[],
    );
    let polish = mk(
        &mut d,
        "task",
        &["executor={\"kind\":\"human\"}"],
        &["pim-alias:polish"],
    );
    let en = mk(&mut d, "end-event", &[], &[]);
    for x in [&st, &t, &g, &polish, &en] {
        edge(&mut d, x, &q, "element-of", &[]);
    }
    edge(&mut d, &st, &t, "sequence-flow", &[]);
    edge(&mut d, &t, &g, "sequence-flow", &[]);
    edge(&mut d, &g, &en, "sequence-flow", &["outcome=\"ship\""]);
    edge(
        &mut d,
        &g,
        &polish,
        "sequence-flow",
        &["outcome=\"polish\""],
    );
    edge(&mut d, &polish, &en, "sequence-flow", &[]);

    // Run 1: claim, fail, rework claim, complete with a route → completed.
    let r1 = ok(
        run_cmd(&mut d, &[("op", "start"), ("target", "q")]),
        "start",
    );
    let run1 = r1["run"].as_str().unwrap().to_string();
    let o1 = occurrence(&r1);
    ok(
        run_cmd(&mut d, &[("op", "claim"), ("target", &o1)]),
        "claim",
    );
    ok(
        run_cmd(
            &mut d,
            &[("op", "fail"), ("target", &o1), ("reason", "flaky")],
        ),
        "fail",
    );
    ok(
        run_cmd(&mut d, &[("op", "claim"), ("target", &o1)]),
        "rework claim",
    );
    let done = ok(
        run_cmd(
            &mut d,
            &[
                ("op", "complete"),
                ("target", &o1),
                ("outputs", "{\"x\":0.1,\"route\":\"ship\"}"),
                ("result", "\"done\""),
            ],
        ),
        "complete",
    );
    // Drive the gateway (route "ship") and the end event to completion.
    let mut cur = done;
    for _ in 0..4 {
        let Some(o) = cur["actionable"]
            .get(0)
            .and_then(|a| a["occurrence"].as_str())
        else {
            break;
        };
        let o = o.to_string();
        ok(
            run_cmd(&mut d, &[("op", "claim"), ("target", &o)]),
            "claim next",
        );
        cur = ok(
            run_cmd(&mut d, &[("op", "complete"), ("target", &o)]),
            "complete next",
        );
    }
    assert_eq!(cur["run_status"], "completed", "{cur}");
    // Exceeded rework / completed occurrence: refused on the reference, no journal change.
    let n_before = d.events().unwrap().len();
    assert!(run_cmd(&mut d, &[("op", "claim"), ("target", &o1)]).is_err());
    assert_eq!(d.events().unwrap().len(), n_before);
    // Run 2: started and claimed, still running.
    let r2 = ok(
        run_cmd(&mut d, &[("op", "start"), ("target", "q")]),
        "start 2",
    );
    let run2 = r2["run"].as_str().unwrap().to_string();
    ok(
        run_cmd(&mut d, &[("op", "claim"), ("target", &occurrence(&r2))]),
        "claim 2",
    );
    // An issue in the same store (readiness app alongside the process app).
    ok(
        d.command("work", "create", &[("title", "follow up")], None)
            .unwrap(),
        "issue",
    );

    assert!(
        d.mismatches.is_empty(),
        "per-command parity:\n{}",
        d.mismatches.join("\n")
    );
    let nss = vec!["proc".to_string(), "work".to_string()];
    let (nat, reference) = d.app_queries(&nss, &[]).unwrap();
    assert_eq!(nat, reference, "process/issue application reads");
    let runs = nat["proc"]["runs"].as_object().unwrap();
    assert_eq!(runs.len(), 2);
    assert_eq!(
        runs[&run1]["show"]["data"]["status"], "completed",
        "{}",
        runs[&run1]
    );
    assert_eq!(runs[&run2]["show"]["data"]["status"], "running");
    // Its only actionable occurrence is claimed (running attempt).
    assert!(
        runs[&run2]["ready"]["data"]["actionable"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        runs[&run2]["show"]["data"]["occurrences"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["status"] == "running"),
        "{}",
        runs[&run2]
    );
    assert_eq!(runs[&run1]["ready"]["data"]["completed"], true);

    // The real `run show` / `run ready` (Context, reference) agree with the
    // native read for each run.
    for run in [&run1, &run2] {
        for op in ["show", "ready"] {
            let real = ok(run_cmd(&mut d, &[("op", op), ("target", run)]), op);
            assert_eq!(real, runs[run.as_str()][op]["data"], "{op} {run}");
        }
    }

    let events = d.events().unwrap();
    let labels = Labels::default();
    rebuild_reopen_and_cold_parity("process", &events, &native, &fx, &labels, &nss, &[]);
    println!(
        "LADYBUG_PARITY_PROCESS {}",
        json!({"events": events.len(), "runs": 2, "comparisons": d.compared})
    );
}

// ---------------------------------------------------------------------------

/// The error a sweep accepts: the native read failure itself, surfaced as
/// `internal_error` (pim-core) or as a harness error carrying the genuine
/// native message.
fn is_native_failure(code_or_msg: &str) -> bool {
    code_or_msg == "internal_error" || code_or_msg.contains("NoSuchPimTable")
}

/// Sweep every native read position of `f`: with the first `n` reads
/// succeeding and every later one failing, `f` must return either the
/// fault-free answer (n >= its read count) or the native failure — never a
/// different answer (a swallowed error). Returns the read count.
fn sweep<T: PartialEq + std::fmt::Debug>(
    stores: &[&LadybugStore],
    what: &str,
    f: impl Fn() -> Result<T, String>,
) -> u64 {
    for st in stores {
        st.inject_fault(None);
    }
    let want = f().unwrap_or_else(|e| panic!("{what}: fault-free run failed: {e}"));
    for n in 0..100_000u64 {
        for st in stores {
            st.inject_fault(Some(Fault::ReadFailureAfter(n)));
        }
        let got = f();
        for st in stores {
            st.inject_fault(None);
        }
        match got {
            Ok(v) => {
                assert_eq!(
                    v, want,
                    "{what}: read {n} failed but a different answer was returned"
                );
                return n;
            }
            Err(e) => assert!(is_native_failure(&e), "{what}: read {n}: {e}"),
        }
    }
    panic!("{what}: never completed");
}

fn code<T>(r: pim_core::Result<T>) -> Result<T, String> {
    r.map_err(|e| e.code().to_string())
}

fn setup<T>(r: Result<T, adapter::SetupError>) -> Result<T, String> {
    r.map_err(|e| e.0)
}

fn internal(r: pim_core::Result<impl std::fmt::Debug>, what: &str) {
    match r {
        Err(e) => assert_eq!(e.code(), "internal_error", "{what}: {e}"),
        Ok(v) => panic!("{what}: a storage failure became a result: {v:?}"),
    }
}

#[test]
fn storage_read_failures_propagate_through_application_reads() {
    if !pim_regression::isolation::reexec_hermetic(
        "storage_read_failures_propagate_through_application_reads",
    ) {
        return;
    }
    let c = corpus();
    let (_p, scratch) = scratch();
    let (fx, _) = &c["I1"];
    let native = LadybugStore::memory(&cfg()).unwrap();
    let p = ladybug::load_fixture(fx, &scratch, &native).unwrap();
    assert!(p.mismatches.is_empty());
    let (gx, _) = &c["G1"];
    let gnative = LadybugStore::memory(&cfg()).unwrap();
    let gp = ladybug::load_fixture(gx, &scratch, &gnative).unwrap();

    let s = native.session(ReplicaId::new("r")).unwrap();
    let gs = gnative.session(ReplicaId::new("r")).unwrap();
    let u = ladybug::user_info(&s, "work", "alice").unwrap();
    let gu = ladybug::user_info(&gs, "rules", "alice").unwrap();
    let spec = u.resolved.spec.clone().unwrap();
    let gspec = gu.resolved.spec.clone().unwrap();
    let recall = gspec
        .commands
        .iter()
        .find(|c| c.name == "recall")
        .unwrap()
        .clone();
    let t1 = p.labels.nodes["t1"].clone();
    let work = Namespace::new("work");

    let probe = |s: &pim_ladybug::Session<'_>, gs: &pim_ladybug::Session<'_>, fail: bool| {
        let check = |r: pim_core::Result<String>, what: &str| {
            if fail {
                internal(r, what);
            } else {
                let v = r.unwrap_or_else(|e| panic!("{what}: {e}"));
                assert!(!v.is_empty() && v != "[]" && v != "null", "{what}: {v}");
            }
        };
        let dbg = |v: &dyn std::fmt::Debug| format!("{v:?}");
        check(
            pim_app::config::fold(s).map(|v| dbg(&v.bindings)),
            "config fold",
        );
        check(
            pim_core::appspec::readiness::readiness(&spec, s, &work).map(|r| dbg(&r.nodes)),
            "readiness",
        );
        check(
            pim_app::builtins::readiness::report(true, s, &work, &spec).map(|r| r.0.to_string()),
            "readiness builtin",
        );
        check(
            pim_app::node::show_read(s, &u, &t1).map(|r| r.0.to_string()),
            "node show",
        );
        check(
            pim_app::store::find_node(s, &work, &t1[..12]).map(|i| i.to_hex()),
            "find_node prefix",
        );
        check(
            pim_app::node::select_read(s, &work, &Default::default()).map(|v| dbg(&v)),
            "select",
        );
        check(
            pim_app::store::NodeIds::new(s).map(|i| i.display(&NodeId::parse(&t1).unwrap())),
            "node ids",
        );
        check(
            pim_app::appcmd::run_list_read(gs, &gu, &recall, &BTreeMap::new())
                .map(|r| r.0["nodes"].to_string()),
            "recall list",
        );
        check(
            pim_app::process::find_process(s, &work, "nope")
                .map(|i| i.to_hex())
                .or_else(|e| {
                    if e.code() == "not_found" {
                        Ok("not_found".into())
                    } else {
                        Err(e)
                    }
                }),
            "find_process",
        );
        let obs = observe_read(s, json!({}), fx, &p.labels);
        let app = app_queries(s, &["work".to_string()], &[], "alice");
        if fail {
            assert!(obs.is_err(), "observe");
            assert!(app.is_err(), "app queries");
        } else {
            assert!(obs.is_ok() && app.is_ok());
        }
    };
    probe(&s, &gs, false);
    let snap = native.records().unwrap();
    native.inject_fault(Some(Fault::ReadFailure));
    gnative.inject_fault(Some(Fault::ReadFailure));
    probe(&s, &gs, true);
    // A fixture query under failure is a harness error, never an empty answer.
    let none = |_: &[String], _: &str| -> Result<Value, adapter::SetupError> { Ok(Value::Null) };
    for q in &fx.queries {
        assert!(
            ladybug::fixture_query(&s, q, fx, &p.labels, &none).is_err(),
            "{}",
            q.name()
        );
    }
    native.inject_fault(None);
    gnative.inject_fault(None);
    assert_eq!(native.records().unwrap(), snap);
    probe(&s, &gs, false);
    let _ = gp;

    // Every read position of every application read path.
    let one = [&native];
    let mut swept = BTreeMap::new();
    let all = [&native, &gnative];
    swept.insert(
        "config fold",
        sweep(&one, "config fold", || {
            code(pim_app::config::fold(&s).map(|v| serde_json::to_value(&v).unwrap()))
        }),
    );
    swept.insert(
        "readiness",
        sweep(&one, "readiness", || {
            code(
                pim_core::appspec::readiness::readiness(&spec, &s, &work)
                    .map(|r| format!("{:?}", r.nodes)),
            )
        }),
    );
    swept.insert(
        "readiness builtin",
        sweep(&one, "readiness builtin", || {
            code(pim_app::builtins::readiness::report(true, &s, &work, &spec))
        }),
    );
    swept.insert(
        "node show",
        sweep(&one, "node show", || {
            code(pim_app::node::show_read(&s, &u, &t1))
        }),
    );
    swept.insert(
        "find_node",
        sweep(&one, "find_node", || {
            code(pim_app::store::find_node(&s, &work, &t1[..12]))
        }),
    );
    swept.insert(
        "select",
        sweep(&one, "select", || {
            code(pim_app::node::select_read(&s, &work, &Default::default()))
        }),
    );
    swept.insert(
        "recall",
        sweep(&[&gnative], "recall", || {
            code(pim_app::appcmd::run_list_read(
                &gs,
                &gu,
                &recall,
                &BTreeMap::new(),
            ))
        }),
    );
    swept.insert(
        "observe",
        sweep(&one, "observe", || {
            setup(observe_read(&s, json!({}), fx, &p.labels))
        }),
    );
    swept.insert(
        "app queries",
        sweep(&all, "app queries", || {
            setup(app_queries(&s, &["work".to_string()], &[], "alice"))
        }),
    );
    for q in &fx.queries {
        let none =
            |_: &[String], _: &str| -> Result<Value, adapter::SetupError> { Ok(Value::Null) };
        let n = sweep(&one, q.name(), || {
            setup(ladybug::fixture_query(&s, q, fx, &p.labels, &none))
        });
        assert!(n > 0);
    }
    for (k, n) in &swept {
        assert!(*n > 0, "{k}: performs native reads");
    }
    assert!(
        swept["readiness builtin"] >= 3 && swept["app queries"] >= 5,
        "{swept:?}"
    );
    println!("LADYBUG_PARITY_READ_SWEEP {}", json!(swept));
}

#[test]
fn process_reads_propagate_storage_failures() {
    if !pim_regression::isolation::reexec_hermetic("process_reads_propagate_storage_failures") {
        return;
    }
    let (_p, scratch) = scratch();
    let fx = fixture(json!({
        "schema": "pim-regression-fixture/v1",
        "family": "PF",
        "description": "process read failures",
        "replica": "fixture",
        "actor": "planner",
        "namespaces": [{"name": "proc", "app": "process"}],
        "steps": [],
    }));
    let native = LadybugStore::memory(&cfg()).unwrap();
    let mut d = Driver::open(&fx, &scratch, &native, &[]).unwrap();
    let mut mk = |kind: &str, props: &[&str], labels: &[&str]| {
        node_id(&ok(
            d.verb(
                "proc",
                "node_create",
                json!({"kind": kind, "prop": props, "label": labels}),
            )
            .unwrap(),
            kind,
        ))
    };
    let q = mk("process", &["title=\"Q\""], &["pim-alias:q"]);
    let st = mk("start-event", &[], &[]);
    let t = mk("task", &["executor={\"kind\":\"agent\"}"], &[]);
    let en = mk("end-event", &[], &[]);
    for x in [&st, &t, &en] {
        ok(
            d.verb(
                "proc",
                "edge_add",
                json!({"from": x, "to": q, "type": "element-of"}),
            )
            .unwrap(),
            "member",
        );
    }
    ok(
        d.verb(
            "proc",
            "edge_add",
            json!({"from": st, "to": t, "type": "sequence-flow"}),
        )
        .unwrap(),
        "f1",
    );
    ok(
        d.verb(
            "proc",
            "edge_add",
            json!({"from": t, "to": en, "type": "sequence-flow"}),
        )
        .unwrap(),
        "f2",
    );
    let r = ok(
        run_cmd(&mut d, &[("op", "start"), ("target", "q")]),
        "start",
    );
    let run = r["run"].as_str().unwrap().to_string();
    assert!(d.mismatches.is_empty(), "{}", d.mismatches.join("\n"));

    let s = native.session(ReplicaId::new("r")).unwrap();
    let u = ladybug::user_info(&s, "proc", "planner").unwrap();
    let qid = NodeId::parse(&q).unwrap();
    assert!(pim_app::process::show(&s, &u, &run).is_ok());
    assert!(pim_app::process::ready(&s, &u, &run).is_ok());
    assert!(pim_app::process::definition(&s, qid).is_ok());
    native.inject_fault(Some(Fault::ReadFailure));
    internal(
        pim_app::process::show(&s, &u, &run).map(|o| o.0),
        "run show",
    );
    internal(
        pim_app::process::ready(&s, &u, &run).map(|o| o.0),
        "run ready",
    );
    internal(
        pim_app::process::definition(&s, qid).map(|d| d.key),
        "definition",
    );
    internal(
        pim_app::process::find_run(&s, &Namespace::new("proc"), &run),
        "find_run",
    );
    internal(
        pim_app::process::load_run_read(&s, NodeId::parse(&run).unwrap()).map(|v| v.status),
        "load_run_read",
    );
    native.inject_fault(None);
    assert_eq!(
        pim_app::process::show(&s, &u, &run).unwrap().0["status"],
        "running"
    );
    let one = [&native];
    let pns = Namespace::new("proc");
    let runid = NodeId::parse(&run).unwrap();
    let mut swept = BTreeMap::new();
    swept.insert(
        "run show",
        sweep(&one, "run show", || {
            code(pim_app::process::show(&s, &u, &run))
        }),
    );
    swept.insert(
        "run ready",
        sweep(&one, "run ready", || {
            code(pim_app::process::ready(&s, &u, &run))
        }),
    );
    swept.insert(
        "definition",
        sweep(&one, "definition", || {
            code(pim_app::process::definition(&s, qid).map(|d| format!("{:?}", d.graph)))
        }),
    );
    swept.insert(
        "find_process",
        sweep(&one, "find_process", || {
            code(pim_app::process::find_process(&s, &pns, "q"))
        }),
    );
    swept.insert(
        "load_run_read",
        sweep(&one, "load_run_read", || {
            code(pim_app::process::load_run_read(&s, runid).map(|v| v.to_json()))
        }),
    );
    swept.insert(
        "process app reads",
        sweep(&one, "process app reads", || {
            setup(app_queries(&s, &["proc".to_string()], &[], "planner"))
        }),
    );
    for (k, n) in &swept {
        assert!(*n > 0, "{k}: performs native reads");
    }
    for k in [
        "run show",
        "run ready",
        "definition",
        "load_run_read",
        "process app reads",
    ] {
        assert!(swept[k] > 1, "{k}: multi-read path ({})", swept[k]);
    }
    println!("LADYBUG_PARITY_PROCESS_READ_SWEEP {}", json!(swept));
}
