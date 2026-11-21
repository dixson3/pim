//! Engine construction: in-memory and new persistent databases, both gated
//! on [`crate::native::verify_linked`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lbug::{Connection, Database, SystemConfig, Value};

use crate::error::{Error, Result};
use crate::native::{self, NativeIdentity};
use crate::schema::{self, keys};

/// Resource bounds for one Database object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineConfig {
    /// Native buffer pool size in bytes.
    pub buffer_pool_bytes: u64,
    /// Native query execution threads.
    pub max_threads: u64,
    /// Upper bound on one database's size, in bytes (a power of two). The
    /// engine reserves this much virtual address space per Database object
    /// (its own default is 8 TiB, which exhausts a process's address space
    /// after a handful of concurrent databases); it is a runtime resource
    /// bound, not part of the on-disk format.
    pub max_db_bytes: u64,
    /// Native WAL size, in bytes, at which the engine checkpoints
    /// automatically after a commit (performance budget
    /// `auto_checkpoint_threshold_mib` = 8 MiB). A runtime bound, not part
    /// of the on-disk format.
    pub checkpoint_threshold_bytes: u64,
}

/// Default [`EngineConfig::max_db_bytes`]: 256 GiB.
pub const DEFAULT_MAX_DB_BYTES: u64 = 1 << 38;

/// Default [`EngineConfig::checkpoint_threshold_bytes`]: 8 MiB.
pub const DEFAULT_CHECKPOINT_THRESHOLD_BYTES: u64 = 8 * 1024 * 1024;

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            buffer_pool_bytes: 64 * 1024 * 1024,
            max_threads: 2,
            max_db_bytes: DEFAULT_MAX_DB_BYTES,
            checkpoint_threshold_bytes: DEFAULT_CHECKPOINT_THRESHOLD_BYTES,
        }
    }
}

impl EngineConfig {
    fn system(&self) -> SystemConfig {
        SystemConfig::default()
            .buffer_pool_size(self.buffer_pool_bytes)
            .max_num_threads(self.max_threads)
            .max_db_size(self.max_db_bytes)
            .checkpoint_threshold(
                i64::try_from(self.checkpoint_threshold_bytes).unwrap_or(i64::MAX),
            )
    }
}

/// Where the database lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageKind {
    /// Process-local, discarded on drop.
    Memory,
    /// A new on-disk database created at this path.
    Persistent(PathBuf),
}

/// A verified LadybugDB Database object with the scaffold schema.
pub struct Engine {
    db: Database,
    kind: StorageKind,
    identity: NativeIdentity,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine")
            .field("kind", &self.kind)
            .field("identity", &self.identity)
            .finish_non_exhaustive()
    }
}

impl Engine {
    /// Create an in-memory engine.
    pub fn in_memory(config: &EngineConfig) -> Result<Self> {
        let identity = native::verify_linked()?;
        let db = Database::in_memory(config.system())?;
        let engine = Self {
            db,
            kind: StorageKind::Memory,
            identity,
        };
        engine.init_scaffold()?;
        Ok(engine)
    }

    /// Create a new persistent database at `path`.
    ///
    /// The path (and its `.wal` sibling) must not exist: an existing file,
    /// directory or symlink is refused unchanged — never adopted, stamped or
    /// repaired. Opening existing stores requires the PIM-owned safe-open
    /// envelope, which is a later plan step. The parent must exist.
    pub fn create_persistent(path: impl AsRef<Path>, config: &EngineConfig) -> Result<Self> {
        let path = path.as_ref();
        let identity = native::verify_linked()?;
        for p in [path.to_path_buf(), wal_path(path)] {
            if p.symlink_metadata().is_ok() {
                return Err(Error::PathExists { path: p });
            }
        }
        let db = Database::new(path, config.system())?;
        let engine = Self {
            db,
            kind: StorageKind::Persistent(path.to_path_buf()),
            identity,
        };
        engine.init_scaffold()?;
        Ok(engine)
    }

    /// Verified native identity.
    pub fn identity(&self) -> &NativeIdentity {
        &self.identity
    }

    /// Storage kind.
    pub fn kind(&self) -> &StorageKind {
        &self.kind
    }

    /// A new connection on this Database object.
    pub fn connection(&self) -> Result<Connection<'_>> {
        Ok(Connection::new(&self.db)?)
    }

    /// Read the scaffold metadata.
    pub fn metadata(&self) -> Result<BTreeMap<String, String>> {
        read_metadata(&self.connection()?)
    }

    fn init_scaffold(&self) -> Result<()> {
        let conn = self.connection()?;
        let rows = [
            (keys::FORMAT, schema::FORMAT_NAME.to_string()),
            (
                keys::SCHEMA_VERSION,
                schema::SCAFFOLD_SCHEMA_VERSION.to_string(),
            ),
            (
                keys::NATIVE_LIBRARY_SOURCE,
                self.identity.library_source.clone(),
            ),
            (
                keys::NATIVE_CRATE_VERSION,
                self.identity.crate_version.clone(),
            ),
            (
                keys::NATIVE_STORAGE_VERSION,
                self.identity.storage_version.to_string(),
            ),
        ];
        in_transaction(&conn, |c| {
            for ddl in schema::SCAFFOLD_DDL {
                c.query(ddl)?;
            }
            let mut stmt = c.prepare("CREATE (:PimStoreMeta {key: $key, value: $value})")?;
            for (k, v) in &rows {
                c.execute(
                    &mut stmt,
                    vec![
                        ("key", Value::String((*k).to_string())),
                        ("value", Value::String(v.clone())),
                    ],
                )?;
            }
            Ok(())
        })
    }
}

/// The write-ahead-log sibling LadybugDB uses for a database file.
pub fn wal_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".wal");
    PathBuf::from(s)
}

/// Run `f` inside an explicit native transaction. On error the transaction
/// is rolled back if still active and the ORIGINAL error is returned (a
/// failed statement may already have aborted it; that rollback error is
/// not allowed to mask the cause).
pub fn in_transaction<T>(
    conn: &Connection<'_>,
    f: impl FnOnce(&Connection<'_>) -> Result<T>,
) -> Result<T> {
    conn.query("BEGIN TRANSACTION")?;
    match f(conn) {
        Ok(v) => {
            conn.query("COMMIT")?;
            Ok(v)
        }
        Err(e) => {
            let _ = conn.query("ROLLBACK");
            Err(e)
        }
    }
}

/// Read `PimStoreMeta` rows. A missing table or failed query is an error.
pub fn read_metadata(conn: &Connection<'_>) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for row in conn.query("MATCH (m:PimStoreMeta) RETURN m.key, m.value")? {
        match (row.first(), row.get(1)) {
            (Some(Value::String(k)), Some(Value::String(v))) => {
                out.insert(k.clone(), v.clone());
            }
            other => {
                return Err(Error::Format(format!(
                    "unexpected PimStoreMeta row {other:?}"
                )));
            }
        }
    }
    Ok(out)
}
