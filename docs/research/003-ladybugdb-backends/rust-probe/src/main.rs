use lbug::{Connection, Database, SystemConfig, Value};
use std::{
    error::Error,
    path::PathBuf,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn config() -> SystemConfig {
    SystemConfig::default()
        .buffer_pool_size(64 * 1024 * 1024)
        .max_num_threads(2)
}
fn query(c: &Connection<'_>, sql: &str) -> Result<()> {
    c.query(sql)?;
    Ok(())
}
fn count(c: &Connection<'_>, sql: &str) -> Result<i64> {
    let row = c.query(sql)?.next().ok_or("missing count")?;
    match row.first() {
        Some(Value::Int64(n)) => Ok(*n),
        other => Err(format!("unexpected count {other:?}").into()),
    }
}
fn counts(c: &Connection<'_>) -> Result<(i64, i64, i64)> {
    Ok((
        count(c, "MATCH (e:Event) RETURN count(e)")?,
        count(c, "MATCH (n:Entity) RETURN count(n)")?,
        count(c, "MATCH ()-[r:Link]->() RETURN count(r)")?,
    ))
}
fn schema(c: &Connection<'_>) -> Result<()> {
    query(
        c,
        "CREATE NODE TABLE Event(id INT64, payload STRING, PRIMARY KEY(id))",
    )?;
    query(
        c,
        "CREATE NODE TABLE Entity(id INT64, title STRING, PRIMARY KEY(id))",
    )?;
    query(c, "CREATE REL TABLE Link(FROM Entity TO Entity)")
}
fn batch(c: &Connection<'_>, id: i64) -> Result<()> {
    let mut stmt = c.prepare("CREATE (:Event {id: $id, payload: $payload})")?;
    c.execute(
        &mut stmt,
        vec![
            ("id", Value::Int64(id)),
            ("payload", Value::String(format!("event-{id}"))),
        ],
    )?;
    query(
        c,
        &format!(
            "CREATE (:Entity {{id: {}, title: 'source'}}), (:Entity {{id: {}, title: 'target'}})",
            id * 2,
            id * 2 + 1
        ),
    )?;
    query(
        c,
        &format!(
            "MATCH (a:Entity), (b:Entity) WHERE a.id = {} AND b.id = {} CREATE (a)-[:Link]->(b)",
            id * 2,
            id * 2 + 1
        ),
    )
}
fn exercise(db: &Database, label: &str) -> Result<()> {
    let writer = Connection::new(db)?;
    let observer = Connection::new(db)?;
    schema(&writer)?;
    query(&writer, "BEGIN TRANSACTION")?;
    batch(&writer, 1)?;
    assert_eq!(counts(&writer)?, (1, 2, 1));
    assert_eq!(counts(&observer)?, (0, 0, 0));
    query(&writer, "COMMIT")?;
    assert_eq!(counts(&observer)?, (1, 2, 1));
    query(&writer, "BEGIN TRANSACTION")?;
    batch(&writer, 2)?;
    assert_eq!(counts(&writer)?, (2, 4, 2));
    assert_eq!(counts(&observer)?, (1, 2, 1));
    query(&writer, "ROLLBACK")?;
    assert_eq!(counts(&writer)?, (1, 2, 1));
    assert_eq!(counts(&observer)?, (1, 2, 1));
    query(&writer, "BEGIN TRANSACTION")?;
    batch(&writer, 3)?;
    let duplicate = writer.query("CREATE (:Event {id: 1, payload: 'duplicate'})");
    assert!(duplicate.is_err(), "duplicate PK must fail");
    println!(
        "{label}: expected duplicate-key error: {}",
        duplicate.err().unwrap()
    );
    // Engines may abort the transaction automatically on a query error.
    let rollback = writer.query("ROLLBACK");
    println!(
        "{label}: rollback after error: {}",
        match rollback {
            Ok(_) => "ok".into(),
            Err(e) => e.to_string(),
        }
    );
    assert_eq!(counts(&writer)?, (1, 2, 1));
    assert_eq!(counts(&observer)?, (1, 2, 1));
    println!("PASS {label}: journal+nodes+edge commit, explicit rollback, failed transaction; two shared connections visibility");
    Ok(())
}
fn main() -> Result<()> {
    let start = Instant::now();
    println!(
        "lbug={} library_source={} storage_version={}",
        lbug::VERSION,
        lbug::get_library_source(),
        lbug::get_storage_version()
    );
    exercise(&Database::in_memory(config())?, "memory")?;
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("scratch")
        .join(format!(
            "databases-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
    std::fs::create_dir_all(&root)?;
    let a_path = root.join("a.db");
    let b_path = root.join("b.db");
    {
        let a = Database::new(&a_path, config())?;
        let b = Database::new(&b_path, config())?;
        exercise(&a, "disk-a")?;
        exercise(&b, "disk-b")?;
        let ca = Connection::new(&a)?;
        let cb = Connection::new(&b)?;
        query(&ca, "CREATE (:Event {id: 99, payload: 'only-a'})")?;
        assert_eq!(counts(&ca)?, (2, 2, 1));
        assert_eq!(counts(&cb)?, (1, 2, 1));
        println!("PASS independent simultaneously open Database objects at different paths");
    }
    {
        let a = Database::new(&a_path, config())?;
        let b = Database::new(&b_path, config())?;
        assert_eq!(counts(&Connection::new(&a)?)?, (2, 2, 1));
        assert_eq!(counts(&Connection::new(&b)?)?, (1, 2, 1));
        println!("PASS clean close/reopen persistence (not crash durability)");
    }
    println!(
        "PASS all API checks; elapsed_seconds={:.6}; data={}",
        start.elapsed().as_secs_f64(),
        root.display()
    );
    Ok(())
}
