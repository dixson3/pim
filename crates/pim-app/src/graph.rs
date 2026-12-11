//! Whole-graph EDN interchange for persistent journal-authority stores.
//!
//! The document is one string-keyed EDN map in the `AuthorityBackup` wire
//! schema (`pim-authority-backup`, version 1). Its `commands` vector starts
//! at genesis and ends at the captured head, across every namespace.

use std::path::{Path, PathBuf};

use pim_core::{Error, Result};
use pim_document::{instance::print_payload, profile::value_to_json};
use pim_ladybug::{AuthorityBackup, EngineConfig, LadybugStore};
use serde_json::{Value, json};

use crate::document::{DocumentError, file::write_new_atomic};
use crate::store::{self, GlobalArgs, StoreUri};

fn invalid(e: impl std::fmt::Display) -> Error {
    Error::InvalidArgs(format!("graph document: {e}"))
}

fn store_path(global: &GlobalArgs, cwd: &Path) -> Result<PathBuf> {
    let local = store::find_local_config(cwd)?;
    match store::resolve_uri(global, cwd, local.as_ref())?.0 {
        StoreUri::Ladybug(path) => Ok(path),
        uri => Err(Error::Unsupported(format!(
            "graph interchange requires a persistent ladybug journal, got {uri}"
        ))),
    }
}

/// Same-host fork (ADR 0020): create a **new** store at the destination
/// from the export's original events (node and edge ids, actors,
/// replicas and timestamps unchanged) under a fresh physical store and
/// journal identity, so it can be served next to the original. Command
/// boundaries and receipts of the original journal are not carried over.
/// An existing destination is refused.
pub fn fork(global: &GlobalArgs, cwd: &Path, file: &Path) -> Result<(Value, String)> {
    if let Some(dst) = edn_destination(global, cwd)? {
        return Err(Error::InvalidArgs(format!(
            "--fork does not apply to the edn: destination {}: a graph import into an edn: \
             store always creates a new store identity",
            dst.display()
        )));
    }
    let path = cwd.join(file);
    pim_document::check_extension(&path).map_err(invalid)?;
    let backup = decode(&std::fs::read(&path)?)?;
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

/// The original events of a graph export file (`.edn`) or a store
/// directory, in journal order, read without an owner (ADR 0020).
pub fn offline_events(path: &Path) -> Result<Vec<pim_core::Iota>> {
    if path.is_dir() {
        // Read-only: one captured head of the command journal. A retired
        // native-authoritative store is refused with `unsupported`.
        return Ok(LadybugStore::read_journal_export(path)?.0.events());
    }
    pim_document::check_extension(path).map_err(invalid)?;
    let backup = decode(&std::fs::read(path)?)?;
    Ok(backup
        .commands
        .iter()
        .flat_map(|c| c.envelope.events.iter().map(|e| e.iota.clone()))
        .collect())
}

/// A private memory store replayed from [`offline_events`] (the
/// `offline:PATH` store).
pub fn offline_store(path: &Path) -> Result<pim_core::Store<pim_core::MemoryJournal>> {
    use pim_core::Journal;
    let mut journal = pim_core::MemoryJournal::new();
    for iota in offline_events(path)? {
        let ns = iota.ns.clone();
        journal.append(&ns, std::slice::from_ref(&iota))?;
    }
    pim_core::Store::open(journal, pim_core::ReplicaId::new("offline"))
}

/// The store file of an `edn:` destination, if the resolved store is one.
fn edn_destination(global: &GlobalArgs, cwd: &Path) -> Result<Option<PathBuf>> {
    let local = store::find_local_config(cwd)?;
    Ok(match store::resolve_uri(global, cwd, local.as_ref())?.0 {
        StoreUri::Edn(path) => Some(path),
        _ => None,
    })
}

/// Create a new `edn:` store at `dst` from the graph export at `path`
/// (ADR 0021, Entering and leaving): the same events with the same command
/// boundaries, identifiers, actors, replicas and timestamps, under a new
/// store id. The genesis command and commands without events are not
/// written. The store file is created whole or not at all, and an existing
/// destination is `conflict`. The export file is only read.
/// The export is first checked to reproduce its own recorded heads
/// ([`verify_roots`]).
fn import_edn(global: &GlobalArgs, dst: &Path, path: &Path) -> Result<(Value, String)> {
    // Refuse an existing destination before reading the export.
    if std::fs::symlink_metadata(dst).is_ok() {
        return Err(Error::Conflict(format!(
            "{} exists; a graph import into an edn: store creates a new store",
            dst.display()
        )));
    }
    let backup = decode(&std::fs::read(path)?)?;
    verify_roots(&backup)?;
    let commands: Vec<Vec<pim_core::Iota>> = backup
        .commands
        .iter()
        .map(|c| c.envelope.events.iter().map(|e| e.iota.clone()).collect())
        .collect();
    let made = crate::edn::import(
        dst,
        crate::edn::lock_timeout_from_env()?,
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
    let path = cwd.join(file);
    pim_document::check_extension(&path).map_err(invalid)?;
    let backup = LadybugStore::backup_authority_at(store_path(global, cwd)?)?;
    let mut text =
        print_payload(&serde_json::to_value(&backup).map_err(invalid)?).map_err(invalid)?;
    text.push('\n');
    // Check reader limits and representation before publishing a backup.
    if decode(text.as_bytes())? != backup {
        return Err(invalid("EDN did not preserve the authority backup"));
    }
    write_new_atomic(&path, text.as_bytes()).map_err(|e| match e {
        DocumentError::Core(e) => e,
        DocumentError::Diagnostics(_) if e.code() == "destination_not_empty" => {
            Error::Conflict(e.to_string())
        }
        _ => invalid(e),
    })?;
    Ok(report("Exported", &backup, &path))
}

/// Restore in private staging, or accept an exact retry against an existing
/// journal. Never append a partial chain or replace a directory entry.
///
/// With an `edn:` destination the import instead creates a new store file
/// from the export ([`import_edn`]).
pub fn import(global: &GlobalArgs, cwd: &Path, file: &Path) -> Result<(Value, String)> {
    let path = cwd.join(file);
    pim_document::check_extension(&path).map_err(invalid)?;
    if let Some(dst) = edn_destination(global, cwd)? {
        return import_edn(global, &dst, &path);
    }
    let backup = decode(&std::fs::read(&path)?)?;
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

#[cfg(test)]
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
