//! Whole-graph EDN interchange for Ladybug authority backups and EDN store
//! archives. An EDN archive carries one captured store ID, its optional
//! snapshot, and every retained command, including a live sidecar's suffix.
//! Its `journal_id` is the genesis hash derived from that store ID.
//!
//! A build without the `ladybug` feature exchanges EDN archives with `edn:`
//! stores and inspects EDN files offline. It refuses with `unsupported`
//! everything that reads or writes a Ladybug authority backup or store
//! directory, including every file that is neither an EDN archive nor an EDN
//! store file: only pim-ladybug's decoding recognises a backup, and an import
//! is never performed without the root verification the full build runs.

use std::path::{Path, PathBuf};

use pim_core::{Error, Result};
use pim_document::store_file;
#[cfg(feature = "ladybug")]
use pim_document::{instance::print_payload, profile::value_to_json};
#[cfg(feature = "ladybug")]
use pim_ladybug::{AuthorityBackup, EngineConfig, LadybugStore};
use serde_json::{Value, json};

use crate::document::{DocumentError, file::write_new_atomic};
use crate::store::{self, GlobalArgs, StoreUri};

fn invalid(e: impl std::fmt::Display) -> Error {
    Error::InvalidArgs(format!("graph document: {e}"))
}

#[cfg(feature = "ladybug")]
fn store_path(global: &GlobalArgs, cwd: &Path) -> Result<PathBuf> {
    let local = store::find_local_config(cwd)?;
    match store::resolve_uri(global, cwd, local.as_ref())?.0 {
        StoreUri::Ladybug(path) => Ok(path),
        uri => Err(Error::Unsupported(format!(
            "graph interchange requires a persistent ladybug journal, got {uri}"
        ))),
    }
}

/// Fork into a fresh physical store. Ladybug forks replay the original events
/// under a new journal identity. EDN forks keep the snapshot base, command
/// boundaries and event identities and build a chain under a new store ID.
pub fn fork(global: &GlobalArgs, cwd: &Path, file: &Path) -> Result<(Value, String)> {
    // One lock-wait budget for every open this function makes.
    let _budget = crate::edn::LockBudget::enter(None);
    let path = cwd.join(file);
    pim_document::check_extension(&path).map_err(invalid)?;
    if let Some(dst) = edn_destination(global, cwd)? {
        return import_edn(global, &dst, &path, true);
    }
    fork_ladybug(global, cwd, path)
}

#[cfg(not(feature = "ladybug"))]
fn fork_ladybug(global: &GlobalArgs, cwd: &Path, _path: PathBuf) -> Result<(Value, String)> {
    Err(refuse_ladybug_store(
        global,
        cwd,
        "graph import --fork into",
    ))
}

/// The refusal of graph interchange with a store that is not `edn:` in a
/// build without the Ladybug engine.
#[cfg(not(feature = "ladybug"))]
fn refuse_ladybug_store(global: &GlobalArgs, cwd: &Path, what: &str) -> Error {
    let local = match store::find_local_config(cwd) {
        Ok(local) => local,
        Err(e) => return e,
    };
    match store::resolve_uri(global, cwd, local.as_ref()) {
        Ok((uri, _)) => store::no_engine(format!(
            "{what} the store {uri}: graph interchange with a store that is not edn: \
             reads or writes a Ladybug authority backup"
        )),
        Err(e) => e,
    }
}

/// The refusal of `file` (neither an EDN archive nor an EDN store file) in a
/// build without the Ladybug engine.
#[cfg(not(feature = "ladybug"))]
fn refuse_backup(what: &str, file: &Path) -> Error {
    store::no_engine(format!(
        "{what} {}: it is not an EDN store archive or EDN store file, and only the Ladybug \
         engine can decode and verify a Ladybug authority backup",
        file.display()
    ))
}

#[cfg(feature = "ladybug")]
fn fork_ladybug(global: &GlobalArgs, cwd: &Path, path: PathBuf) -> Result<(Value, String)> {
    let backup = decode_for_ladybug(&std::fs::read(&path)?)?;
    let dst = store_path(global, cwd)?;
    if std::fs::symlink_metadata(&dst).is_ok() {
        return Err(Error::Conflict(format!(
            "{} exists; a fork creates a new store",
            dst.display()
        )));
    }
    let events: Vec<pim_core::Iota> = backup
        .commands
        .iter()
        .flat_map(|c| c.envelope.events.iter().map(|e| e.iota.clone()))
        .collect();
    LadybugStore::create_journal_from_events(&dst, &EngineConfig::default(), &events, |_| Ok(()))?;
    let forked = LadybugStore::backup_authority_at(&dst)?;
    Ok((
        json!({"file": path, "store": dst, "events": events.len(),
               "source_store_id": backup.store_id, "store_id": forked.store_id,
               "journal_id": forked.journal_id, "forked": true}),
        format!(
            "Forked {} events into {} (new store identity {})",
            events.len(),
            dst.display(),
            forked.store_id
        ),
    ))
}

enum OfflineSource {
    #[cfg(feature = "ladybug")]
    Events(Vec<pim_core::Iota>),
    Edn(store_file::StoreFile),
}

/// What an `offline:` path holds: the one classification that
/// [`offline_source`] and [`store_identity`] share. A build without the
/// `ladybug` feature has only the two EDN cases: [`classify_offline`]
/// refuses a directory and every other file with `unsupported`.
enum OfflineCapture {
    /// A directory, read as a Ladybug store's command journal. Not yet
    /// checked to be one.
    #[cfg(feature = "ladybug")]
    Journal(PathBuf),
    /// An EDN store archive (`graph export` of an `edn:` store).
    Archive(store_file::StoreFile),
    /// A live EDN store file.
    Live(store_file::StoreFile),
    /// A Ladybug authority backup (`graph export` of a `ladybug:` store).
    #[cfg(feature = "ladybug")]
    Backup(AuthorityBackup),
}

/// Classify `path` for `what` (the operation, as a refusal names it).
fn classify_offline(path: &Path, what: &str) -> Result<OfflineCapture> {
    if path.is_dir() {
        return offline_directory(path, what);
    }
    pim_document::check_extension(path).map_err(invalid)?;
    let path = std::fs::canonicalize(path)?;
    let bytes = std::fs::read(&path)?;
    if store_file::is_archive(&bytes) {
        return Ok(OfflineCapture::Archive(
            store_file::read_archive(&bytes).map_err(invalid)?,
        ));
    }
    // A live store starts with a list, an authority backup with a map. EDN
    // permits whitespace and commas between tokens, including before a list.
    if bytes
        .iter()
        .find(|b| !b.is_ascii_whitespace() && **b != b',')
        == Some(&b'(')
    {
        return Ok(OfflineCapture::Live(crate::edn::capture(&path, bytes)?));
    }
    offline_backup(&path, &bytes, what)
}

#[cfg(feature = "ladybug")]
fn offline_directory(path: &Path, _what: &str) -> Result<OfflineCapture> {
    Ok(OfflineCapture::Journal(path.to_path_buf()))
}

#[cfg(not(feature = "ladybug"))]
fn offline_directory(path: &Path, what: &str) -> Result<OfflineCapture> {
    Err(store::no_engine(format!(
        "{what} the store directory {}: a stopped LadybugDB store needs the Ladybug engine",
        path.display()
    )))
}

#[cfg(feature = "ladybug")]
fn offline_backup(_path: &Path, bytes: &[u8], _what: &str) -> Result<OfflineCapture> {
    Ok(OfflineCapture::Backup(decode(bytes)?))
}

#[cfg(not(feature = "ladybug"))]
fn offline_backup(path: &Path, _bytes: &[u8], what: &str) -> Result<OfflineCapture> {
    Err(refuse_backup(what, path))
}

fn offline_source(path: &Path) -> Result<OfflineSource> {
    Ok(match classify_offline(path, "offline inspection of")? {
        #[cfg(feature = "ladybug")]
        OfflineCapture::Journal(dir) => {
            OfflineSource::Events(LadybugStore::read_journal_export(&dir)?.0.events())
        }
        OfflineCapture::Archive(file) | OfflineCapture::Live(file) => OfflineSource::Edn(file),
        #[cfg(feature = "ladybug")]
        OfflineCapture::Backup(backup) => OfflineSource::Events(
            backup
                .commands
                .into_iter()
                .flat_map(|c| c.envelope.events.into_iter().map(|e| e.iota))
                .collect(),
        ),
    })
}

/// All original events, in journal order. A snapshot has no recoverable
/// event prefix. Use [`offline_store`] for inspecting a compressed store.
pub fn offline_events(path: &Path) -> Result<Vec<pim_core::Iota>> {
    match offline_source(path)? {
        #[cfg(feature = "ladybug")]
        OfflineSource::Events(events) => Ok(events),
        OfflineSource::Edn(file) if file.snapshot.is_none() => Ok(file
            .commands
            .into_iter()
            .flat_map(|command| command.events)
            .collect()),
        OfflineSource::Edn(_) => Err(Error::Unsupported(
            "a snapshot does not carry the original event prefix".into(),
        )),
    }
}

/// Load one offline capture into memory, including snapshot records and clock.
pub fn offline_store(path: &Path) -> Result<pim_core::Store<pim_core::MemoryJournal>> {
    #[cfg(feature = "ladybug")]
    use pim_core::Journal;
    let replica = pim_core::ReplicaId::new("offline");
    match offline_source(path)? {
        OfflineSource::Edn(file) => crate::edn::replay_file(&file, replica),
        #[cfg(feature = "ladybug")]
        OfflineSource::Events(events) => {
            let mut journal = pim_core::MemoryJournal::new();
            for event in &events {
                journal.append(&event.ns, std::slice::from_ref(event))?;
            }
            pim_core::Store::open(journal, replica)
        }
    }
}

/// The identity and head of an open store, read-only and without a
/// receipt: `{backend, store_id, journal_id, head, seq}`, with the field
/// names of the EDN read-session cursor, the command receipt and
/// `graph export`. The head's shape follows the backend:
///
/// - `edn:` (and `offline:` over an EDN store file): `head` is the command
///   chain's hash string and `seq` the number of the last committed command,
///   as in the cursor and the EDN export. `journal_id` is the chain's genesis
///   head, a value distinct from `store_id` (`graph export` reports it as
///   `journal_id`). Read under the shared lock a read takes.
/// - `ladybug-memory:` and `ladybug:` (and `offline:` over a Ladybug
///   authority backup): `head` is `{sequence, id}`, as in the receipt and the
///   Ladybug export, and `seq` is `head.sequence`. A `ladybug:` store served
///   by its owner is read from the store directory's command journal (the
///   journal head, which the receipt and `graph export` report), without a
///   request to the owner.
/// - `offline:` over a directory (a Ladybug store's command journal, which
///   `offline:` reads as its events): every field but `backend` is null. A
///   directory that is not a Ladybug store is refused, as reading its events
///   is.
///
/// `opened` is the handle's open store: a store owned by this process
/// (`ladybug-memory:`, or `ladybug:` under its lifetime lock) is read
/// through it; every other backend is read from `uri`.
///
/// A build without the `ladybug` feature reports the identity of an `edn:`
/// store and of an `offline:` EDN store file or EDN archive. It refuses a
/// `ladybug:` store, an `offline:` directory and every other `offline:` file
/// (a Ladybug authority backup, or a file only the engine could recognise as
/// one) with `unsupported`.
pub fn store_identity(uri: &StoreUri, opened: Option<&store::Opened>) -> Result<Value> {
    store_identity_with(uri, opened, None)
}

/// [`store_identity`] with the lock wait of the handle or locator
/// (`lock_timeout_ms`, see [`crate::edn::lock_wait`]) for an `edn:` store.
pub fn store_identity_with(
    uri: &StoreUri,
    opened: Option<&store::Opened>,
    lock_timeout_ms: Option<u64>,
) -> Result<Value> {
    let _budget = crate::edn::LockBudget::enter(None);
    let backend = uri.backend();
    let edn = |file: &store_file::StoreFile| {
        json!({"backend": backend, "store_id": file.header.id, "journal_id": file.genesis(),
               "head": file.head(), "seq": file.seq()})
    };
    #[cfg(not(feature = "ladybug"))]
    let _ = opened;
    #[cfg(feature = "ladybug")]
    let ladybug = |store_id: &str, journal_id: &str, head: &pim_core::authority::HeadId| {
        json!({"backend": backend, "store_id": store_id, "journal_id": journal_id,
               "head": {"sequence": head.sequence, "id": head.id}, "seq": head.sequence})
    };
    #[cfg(feature = "ladybug")]
    if let Some(store::Opened::Ladybug(local)) = opened {
        let store = local.store();
        let identity = store.journal_identity()?;
        let head = store.journal_head()?;
        return Ok(ladybug(&identity.store_id, &identity.journal_id, &head));
    }
    match uri {
        StoreUri::Edn(path) => {
            let file =
                crate::edn::capture_committed(path, crate::edn::lock_wait(lock_timeout_ms)?)?;
            Ok(edn(&file))
        }
        #[cfg(feature = "ladybug")]
        StoreUri::Ladybug(path) => {
            let b = LadybugStore::backup_authority_at(path)?;
            Ok(ladybug(&b.store_id, &b.journal_id, &b.head))
        }
        #[cfg(not(feature = "ladybug"))]
        StoreUri::Ladybug(_) => Err(store::no_engine(format!("store identity of {uri}"))),
        StoreUri::Offline(path) => match classify_offline(path, "store identity of")? {
            #[cfg(feature = "ladybug")]
            OfflineCapture::Journal(dir) => {
                // Refuse a directory that is not a Ladybug store, as reading
                // its events would; the identity fields stay null.
                LadybugStore::journal_head_at(&dir)?;
                Ok(json!({"backend": backend,
                    "store_id": null, "journal_id": null, "head": null, "seq": null}))
            }
            OfflineCapture::Archive(file) | OfflineCapture::Live(file) => Ok(edn(&file)),
            #[cfg(feature = "ladybug")]
            OfflineCapture::Backup(b) => Ok(ladybug(&b.store_id, &b.journal_id, &b.head)),
        },
        StoreUri::LadybugMemory | StoreUri::Memory => Err(Error::Unsupported(format!(
            "store identity: no open {backend} store on this handle"
        ))),
    }
}

/// The store file of an `edn:` destination, if the resolved store is one.
fn edn_destination(global: &GlobalArgs, cwd: &Path) -> Result<Option<PathBuf>> {
    let local = store::find_local_config(cwd)?;
    Ok(match store::resolve_uri(global, cwd, local.as_ref())?.0 {
        StoreUri::Edn(path) => Some(path),
        _ => None,
    })
}

/// Restore an EDN archive exactly or fork it with a fresh identity. A Ladybug
/// authority backup always creates a fresh EDN identity after [`verify_roots`]
/// checks its recorded Git heads.
fn import_edn(global: &GlobalArgs, dst: &Path, path: &Path, fork: bool) -> Result<(Value, String)> {
    // Refuse an existing destination before reading the export.
    if std::fs::symlink_metadata(dst).is_ok() {
        return Err(Error::Conflict(format!(
            "{} exists; a graph import into an edn: store creates a new store",
            dst.display()
        )));
    }
    let bytes = std::fs::read(path)?;
    if store_file::is_archive(&bytes) {
        let file = store_file::read_archive(&bytes).map_err(invalid)?;
        let source_id = file.header.id.clone();
        let made = crate::edn::import_archive(
            dst,
            crate::edn::lock_wait(global.lock_timeout_ms)?,
            global.sidecar_log,
            file,
            fork,
        )?;
        let action = if fork { "Forked" } else { "Imported" };
        return Ok((
            json!({"file": path, "store": StoreUri::Edn(made.path.clone()).to_string(),
            "source_store_id": source_id, "store_id": made.id, "journal_id": store_file::genesis_head(&made.id),
            "head": made.head, "commands": made.commands, "events": made.events, "log": made.log.as_str(), "forked": fork}),
            format!(
                "{action} {} retained commands ({} events) into {}",
                made.commands,
                made.events,
                made.path.display()
            ),
        ));
    }
    import_backup_edn(global, dst, path, &bytes, fork)
}

/// Without the engine a file that is not an archive is refused before the
/// full build's `--fork` check, so a fork of a backup is `unsupported` too.
#[cfg(not(feature = "ladybug"))]
fn import_backup_edn(
    _global: &GlobalArgs,
    _dst: &Path,
    path: &Path,
    _bytes: &[u8],
    fork: bool,
) -> Result<(Value, String)> {
    let what = if fork {
        "graph import --fork of"
    } else {
        "graph import of"
    };
    Err(refuse_backup(what, path))
}

#[cfg(feature = "ladybug")]
fn import_backup_edn(
    global: &GlobalArgs,
    dst: &Path,
    path: &Path,
    bytes: &[u8],
    fork: bool,
) -> Result<(Value, String)> {
    if fork {
        return Err(Error::InvalidArgs("--fork does not apply when importing a Ladybug backup into edn:; this import already assigns a new store ID".into()));
    }
    let backup = decode(bytes)?;
    verify_roots(&backup)?;
    let commands: Vec<Vec<pim_core::Iota>> = backup
        .commands
        .iter()
        .map(|c| c.envelope.events.iter().map(|e| e.iota.clone()).collect())
        .collect();
    let made = crate::edn::import(
        dst,
        crate::edn::lock_wait(global.lock_timeout_ms)?,
        global.sidecar_log,
        &commands,
    )?;
    Ok((
        json!({"file": path, "store": StoreUri::Edn(made.path.clone()).to_string(),
               "source_store_id": backup.store_id, "store_id": made.id,
               "commands": made.commands, "events": made.events,
               "head": made.head, "log": made.log.as_str()}),
        format!(
            "Imported {} commands ({} events) into {} (new store identity {})",
            made.commands,
            made.events,
            made.path.display(),
            made.id
        ),
    ))
}

/// Check that the export's commands reproduce its recorded heads. The
/// heads of a `ladybug:` journal are Git commit ids, so the only check of
/// an export's content is to republish it: the export is restored into a
/// private scratch directory, which is removed again. A changed event,
/// actor or timestamp anywhere in the export is refused here.
#[cfg(feature = "ladybug")]
fn verify_roots(backup: &AuthorityBackup) -> Result<()> {
    let id = crate::document::new_uuid_v4().map_err(|e| Error::Internal(e.to_string()))?;
    let scratch = std::env::temp_dir().join(format!("pim-import-{id}"));
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(&scratch)?;
    let restored =
        LadybugStore::restore_authority(backup, scratch.join("store"), &EngineConfig::default());
    let _ = std::fs::remove_dir_all(&scratch);
    restored?;
    Ok(())
}

#[cfg(feature = "ladybug")]
fn decode_for_ladybug(bytes: &[u8]) -> Result<AuthorityBackup> {
    if store_file::is_archive(bytes) {
        return Err(Error::Unsupported("an EDN store archive can only be imported into edn:; it has no Ladybug command envelopes or Git heads".into()));
    }
    decode(bytes)
}

#[cfg(feature = "ladybug")]
fn decode(bytes: &[u8]) -> Result<AuthorityBackup> {
    let cst = pim_document::parse(bytes).map_err(invalid)?;
    let [root] = *cst.roots() else {
        return Err(invalid("expected one authority backup map"));
    };
    let value = value_to_json(&cst, root).map_err(|ds| invalid(&ds[0]))?;
    let backup: AuthorityBackup = serde_json::from_value(value.clone()).map_err(invalid)?;
    // Some nested wire types accept unknown fields or defaults. Require the
    // entire input to survive typed decoding, including every event field.
    if serde_json::to_value(&backup).map_err(invalid)? != value {
        return Err(invalid("unexpected or missing authority backup fields"));
    }
    backup.check()?;
    Ok(backup)
}

#[cfg(feature = "ladybug")]
fn report(action: &str, backup: &AuthorityBackup, path: &Path) -> (Value, String) {
    let commands = backup.commands.len() - 1; // exclude genesis
    let events: usize = backup
        .commands
        .iter()
        .map(|c| c.envelope.events.len())
        .sum();
    (
        json!({"file": path, "head": backup.head, "journal_id": backup.journal_id,
               "store_id": backup.store_id, "commands": commands, "events": events}),
        format!(
            "{action} {commands} commands ({events} events) at {}",
            path.display()
        ),
    )
}

/// Export one captured head to a new EDN file with atomic no-clobber publication.
pub fn export(global: &GlobalArgs, cwd: &Path, file: &Path) -> Result<(Value, String)> {
    // One lock-wait budget for every open this function makes.
    let _budget = crate::edn::LockBudget::enter(None);
    let path = cwd.join(file);
    pim_document::check_extension(&path).map_err(invalid)?;
    if let Some(src) = edn_destination(global, cwd)? {
        crate::edn::check_path(&src)?;
        let src = std::fs::canonicalize(&src).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Error::NotFound(format!("store edn:{}", src.display()))
            } else {
                e.into()
            }
        })?;
        let sidecar = store_file::sidecar_path(&src);
        // Resolve the output directory as publication does, including symlinks.
        // Case-insensitive names also alias on common macOS filesystems.
        if path
            .file_name()
            .zip(sidecar.file_name())
            .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
            && Some(std::fs::canonicalize(path.parent().unwrap_or(cwd))?.as_path()) == src.parent()
        {
            return Err(Error::Conflict(format!(
                "{} is the source store's reserved sidecar",
                path.display()
            )));
        }
        let file =
            crate::edn::capture_committed(&src, crate::edn::lock_wait(global.lock_timeout_ms)?)?;
        crate::edn::replay_file(&file, pim_core::ReplicaId::new("export"))?;
        let text = store_file::print_archive(&file).map_err(|e| invalid(e.message))?;
        if store_file::read_archive(text.as_bytes()).map_err(invalid)? != file {
            return Err(invalid("EDN did not preserve the captured store"));
        }
        publish(&path, text.as_bytes())?;
        let commands = file.commands.len();
        let events: usize = file.commands.iter().map(|c| c.events.len()).sum();
        return Ok((
            json!({"file": path, "head": file.head(), "store_id": file.header.id, "journal_id": file.genesis(),
            "commands": commands, "events": events, "snapshot_seq": file.snapshot.as_ref().map(|s| s.seq)}),
            format!(
                "Exported {commands} retained commands ({events} events) at {}",
                path.display()
            ),
        ));
    }
    export_ladybug(global, cwd, &path)
}

#[cfg(not(feature = "ladybug"))]
fn export_ladybug(global: &GlobalArgs, cwd: &Path, _path: &Path) -> Result<(Value, String)> {
    Err(refuse_ladybug_store(global, cwd, "graph export from"))
}

#[cfg(feature = "ladybug")]
fn export_ladybug(global: &GlobalArgs, cwd: &Path, path: &Path) -> Result<(Value, String)> {
    let path = path.to_path_buf();
    let backup = LadybugStore::backup_authority_at(store_path(global, cwd)?)?;
    let mut text =
        print_payload(&serde_json::to_value(&backup).map_err(invalid)?).map_err(invalid)?;
    text.push('\n');
    // Check reader limits and representation before publishing a backup.
    if decode(text.as_bytes())? != backup {
        return Err(invalid("EDN did not preserve the authority backup"));
    }
    publish(&path, text.as_bytes())?;
    Ok(report("Exported", &backup, &path))
}

fn publish(path: &Path, bytes: &[u8]) -> Result<()> {
    write_new_atomic(path, bytes).map_err(|e| match e {
        DocumentError::Core(e) => e,
        DocumentError::Diagnostics(_) if e.code() == "destination_not_empty" => {
            Error::Conflict(e.to_string())
        }
        _ => invalid(e),
    })
}

/// Restore in private staging, or accept an exact retry against an existing
/// journal. Never append a partial chain or replace a directory entry.
///
/// With an `edn:` destination the import instead creates a new store file
/// from the export ([`import_edn`]).
pub fn import(global: &GlobalArgs, cwd: &Path, file: &Path) -> Result<(Value, String)> {
    // One lock-wait budget for every open this function makes.
    let _budget = crate::edn::LockBudget::enter(None);
    let path = cwd.join(file);
    pim_document::check_extension(&path).map_err(invalid)?;
    if let Some(dst) = edn_destination(global, cwd)? {
        return import_edn(global, &dst, &path, false);
    }
    import_ladybug(global, cwd, path)
}

#[cfg(not(feature = "ladybug"))]
fn import_ladybug(global: &GlobalArgs, cwd: &Path, _path: PathBuf) -> Result<(Value, String)> {
    Err(refuse_ladybug_store(global, cwd, "graph import into"))
}

#[cfg(feature = "ladybug")]
fn import_ladybug(global: &GlobalArgs, cwd: &Path, path: PathBuf) -> Result<(Value, String)> {
    let backup = decode_for_ladybug(&std::fs::read(&path)?)?;
    let dst = store_path(global, cwd)?;
    match std::fs::symlink_metadata(&dst) {
        Ok(meta) if meta.is_dir() && LadybugStore::backup_authority_at(&dst)? == backup => {}
        Ok(_) => {
            return Err(Error::Conflict(format!(
                "{} differs from the graph backup",
                dst.display()
            )));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            LadybugStore::restore_authority(&backup, &dst, &EngineConfig::default())?;
        }
        Err(e) => return Err(e.into()),
    }
    Ok(report("Imported", &backup, &path))
}

#[cfg(all(test, feature = "ladybug"))]
mod tests {
    use super::*;
    use pim_core::{Mutation, Namespace, Props, ReplicaId, Transactional};

    fn global(store: &str) -> GlobalArgs {
        GlobalArgs {
            store: Some(format!("ladybug:{store}")),
            ..Default::default()
        }
    }

    #[test]
    fn journal_roundtrip_reopens_and_retries_without_new_commands() {
        let dir = tempfile::tempdir().unwrap();
        let cwd = dir.path();
        let src = cwd.join("source");
        let dst = cwd.join("restored");
        let file = Path::new("whole.edn");
        let cfg = EngineConfig::default();
        {
            let store = LadybugStore::create_journal(&src, &cfg).unwrap();
            let mut s = store.session(ReplicaId::new("original-writer")).unwrap();
            s.begin().unwrap();
            for ns in ["_config", "issues", "rules"] {
                s.apply(
                    &Namespace::new(ns),
                    vec![Mutation::create("record", Props::new())],
                )
                .unwrap();
            }
            s.commit_command(Some(("request-one", "digest-one", &json!({"ok": true}))))
                .unwrap();
        }
        let expected = LadybugStore::backup_authority_at(&src).unwrap();
        let (summary, _) = export(&global("source"), cwd, file).unwrap();
        assert_eq!(summary["events"], 3);
        let archive = std::fs::read(cwd.join(file)).unwrap();
        assert_eq!(decode(&archive).unwrap(), expected);
        assert!(export(&global("source"), cwd, file).is_err());
        assert_eq!(std::fs::read(cwd.join(file)).unwrap(), archive);
        for _ in 0..2 {
            import(&global("restored"), cwd, file).unwrap();
            assert_eq!(LadybugStore::backup_authority_at(&dst).unwrap(), expected);
        }
        let reopened = LadybugStore::open_journal(&dst, &cfg).unwrap();
        assert_eq!(reopened.applied_head().unwrap(), expected.head);
        assert_eq!(reopened.native_events().unwrap().len(), 3);
        assert!(reopened.verify().unwrap().mismatched.is_empty());
    }

    #[test]
    fn malformed_and_tampered_documents_and_mismatched_targets_fail_closed() {
        let dir = tempfile::tempdir().unwrap();
        let cwd = dir.path();
        let file = Path::new("backup.edn");
        let src = cwd.join("src");
        let foreign = cwd.join("foreign");
        for p in [&src, &foreign] {
            drop(LadybugStore::create_journal(p, &EngineConfig::default()).unwrap());
        }
        let before = LadybugStore::backup_authority_at(&foreign).unwrap();
        export(&global("src"), cwd, file).unwrap();
        assert!(import(&global("foreign"), cwd, file).is_err());
        assert_eq!(LadybugStore::backup_authority_at(&foreign).unwrap(), before);

        let mut tampered = LadybugStore::backup_authority_at(&src).unwrap();
        tampered.head.id = "0".repeat(tampered.head.id.len());
        tampered.commands[0].head = tampered.head.clone();
        let text = print_payload(&serde_json::to_value(tampered).unwrap()).unwrap();
        for bad in [text.as_str(), "{", "{} {}", "{\"format\" 1 \"format\" 2}"] {
            std::fs::write(cwd.join(file), bad).unwrap();
            assert!(import(&global("absent"), cwd, file).is_err());
            assert!(!cwd.join("absent").exists());
        }
    }
}
