use lbug::{Connection, Database, SystemConfig, Value};
use pim_core::{
    ids::{Namespace, ReplicaId},
    journal::{Journal, MemoryJournal},
    model::{Iota, Op, Props},
    store::{Mutation, Store},
};
use std::{
    error::Error,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn original() -> Result<Store<MemoryJournal>> {
    let mut store = Store::new(MemoryJournal::new(), ReplicaId::new("rust-probe-original"));
    for name in ["tasks", "rules"] {
        let ns = Namespace::new(name);
        let ids = store
            .apply(
                &ns,
                vec![
                    Mutation::create(
                        "item",
                        Props::from([(
                            "title".into(),
                            serde_json::json!("original \"quoted\"\nλ"),
                        )]),
                    )
                    .by("James Dixson"),
                    Mutation::create("item", Props::new()),
                    Mutation::create("item", Props::new()),
                ],
            )?
            .created;
        store.apply(
            &ns,
            vec![
                Mutation::on(
                    ids[0],
                    Op::Set {
                        field: "title".into(),
                        value: serde_json::json!("updated"),
                    },
                ),
                Mutation::on(
                    ids[0],
                    Op::LabelAdd {
                        label: "keep".into(),
                    },
                ),
                Mutation::on(
                    ids[0],
                    Op::LabelAdd {
                        label: "remove".into(),
                    },
                ),
                Mutation::on(
                    ids[0],
                    Op::LabelRemove {
                        label: "remove".into(),
                    },
                ),
                Mutation::edge_add(ids[0], ids[1], "related", Props::new()),
                Mutation::edge_add(ids[0], ids[2], "related", Props::new()),
                Mutation::on(
                    ids[0],
                    Op::Comment {
                        body: "retained comment".into(),
                    },
                ),
                Mutation::on(
                    ids[0],
                    Op::Close {
                        reason: Some("done".into()),
                    },
                ),
                Mutation::on(ids[0], Op::Reopen),
            ],
        )?;
        let removed = store
            .get(&ids[0])
            .unwrap()
            .edges_out
            .iter()
            .find(|e| e.to == ids[2])
            .unwrap()
            .id;
        store.apply(
            &ns,
            vec![
                Mutation::on(ids[0], Op::EdgeRemove { id: removed }),
                Mutation::on(ids[2], Op::Tombstone),
            ],
        )?;
    }
    Ok(store)
}
fn read_events(
    db: &Database,
    expected: &[Iota],
    original: &Store<MemoryJournal>,
    label: &str,
) -> Result<()> {
    let c = Connection::new(db)?;
    let mut journal = MemoryJournal::new();
    let mut actual = Vec::new();
    for (idx, row) in c
        .query("MATCH (e:Event) RETURN e.idx, e.payload ORDER BY e.idx")?
        .enumerate()
    {
        assert_eq!(row[0], Value::Int64(idx as i64));
        let Value::String(payload) = &row[1] else {
            return Err("non-string payload".into());
        };
        let iota: Iota = serde_json::from_str(payload)?;
        assert_eq!(
            &iota, &expected[idx],
            "original identity/stamp/payload changed"
        );
        assert_eq!(
            payload,
            &serde_json::to_string(&expected[idx])?,
            "payload bytes changed"
        );
        journal.append(&iota.ns, std::slice::from_ref(&iota))?;
        actual.push(iota);
    }
    assert_eq!(actual, expected);
    let replay = Store::open(journal, ReplicaId::new("replay-only-no-restamping"))?;
    // Derived Projection::eq includes private NodeMeta and the incoming-edge index.
    assert_eq!(replay.projection(), original.projection());
    assert_eq!(replay.clock().lamport(), original.clock().lamport());
    assert_eq!(
        replay.journal().namespaces()?,
        original.journal().namespaces()?
    );
    println!("PASS {label}: {} exact original Iotas across 2 namespaces; full Projection equality including private merge metadata and incoming-edge index", actual.len());
    Ok(())
}
fn write_events(db: &Database, events: &[Iota]) -> Result<()> {
    let c = Connection::new(db)?;
    c.query("CREATE NODE TABLE Event(idx INT64, payload STRING, PRIMARY KEY(idx))")?;
    c.query("BEGIN TRANSACTION")?;
    let mut insert = c.prepare("CREATE (:Event {idx: $idx, payload: $payload})")?;
    for (idx, event) in events.iter().enumerate() {
        c.execute(
            &mut insert,
            vec![
                ("idx", Value::Int64(idx as i64)),
                ("payload", Value::String(serde_json::to_string(event)?)),
            ],
        )?;
    }
    c.query("COMMIT")?;
    Ok(())
}
fn main() -> Result<()> {
    let started = Instant::now();
    let original = original()?;
    let mut events = Vec::new();
    for ns in original.journal().namespaces()? {
        events.extend(original.journal().replay(&ns)?);
    }
    let config = || {
        SystemConfig::default()
            .buffer_pool_size(64 * 1024 * 1024)
            .max_num_threads(2)
    };
    {
        let db = Database::in_memory(config())?;
        write_events(&db, &events)?;
        read_events(&db, &events, &original, "in-memory journal roundtrip")?;
    }
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("scratch")
        .join(format!(
            "pim-parity-{}-{}.db",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
    std::fs::create_dir_all(path.parent().unwrap())?;
    {
        let db = Database::new(&path, config())?;
        write_events(&db, &events)?;
    }
    {
        let db = Database::new(&path, config())?;
        read_events(&db, &events, &original, "disk reopen journal roundtrip")?;
    }
    println!(
        "PASS pim-core journal serialization/replay parity; elapsed_seconds={:.6}",
        started.elapsed().as_secs_f64()
    );
    println!("LIMIT: this does not prove Ladybug-native materializer equivalence, concurrency, or crash durability");
    Ok(())
}
