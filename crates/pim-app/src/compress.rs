//! `pim compress` and `--compress-on-close` (ADR 0021): rewrite an `edn:`
//! store as its current state. The work is [`crate::edn::compress`]; this
//! module resolves which store file is meant and reports the result.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use std::path::{Path, PathBuf};

use pim_core::{Error, Result};
use pim_document::store_file::LogMode;
use serde_json::{Value, json};

use crate::edn::{self, Compressed};
use crate::store::{self, GlobalArgs, StoreUri};

/// `pim compress` arguments.
#[derive(Debug, Clone, Default, clap::Args, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompressArgs {
    /// Store file to compress (default: the resolved store, which must be
    /// an `edn:` store).
    #[arg(value_name = "PATH")]
    pub path: Option<PathBuf>,
    /// Also set where later commands are journaled: `inline` (the store
    /// file) or `sidecar` (`NAME-log.edn`). Default: keep the setting.
    #[arg(long, value_name = "MODE", value_parser = ["inline", "sidecar"])]
    pub log: Option<String>,
}

/// The store file `pim compress` acts on: `path` if given, else the
/// resolved store. Any backend other than `edn:` is `unsupported`.
fn target(path: Option<&Path>, global: &GlobalArgs, cwd: &Path) -> Result<PathBuf> {
    if let Some(p) = path {
        let p = cwd.join(p);
        edn::check_path(&p)?;
        return Ok(p);
    }
    let local = store::find_local_config(cwd)?;
    match store::resolve_uri(global, cwd, local.as_ref())?.0 {
        StoreUri::Edn(p) => Ok(p),
        other => Err(Error::Unsupported(format!(
            "pim compress applies to edn: stores only, got {other}"
        ))),
    }
}

fn data(c: &Compressed) -> Value {
    json!({
        "store": StoreUri::Edn(c.path.clone()).to_string(),
        "log": c.log.as_str(),
        "commands": c.commands,
        "events": c.events,
        "records": c.records,
        "bytes_before": c.bytes_before,
        "bytes_after": c.bytes_after,
        "sidecar_removed": c.sidecar_removed,
        "rewritten": c.rewritten,
    })
}

/// Run `pim compress`.
pub fn run(args: &CompressArgs, global: &GlobalArgs, cwd: &Path) -> Result<(Value, String)> {
    let path = target(args.path.as_deref(), global, cwd)?;
    let log = match args.log.as_deref() {
        None => None,
        Some("inline") => Some(LogMode::Inline),
        Some("sidecar") => Some(LogMode::Sidecar),
        Some(other) => {
            return Err(Error::InvalidArgs(format!(
                "--log {other:?}: expected inline or sidecar"
            )));
        }
    };
    let _budget = edn::LockBudget::enter(None);
    let c = edn::compress(&path, edn::lock_wait(global.lock_timeout_ms)?, log)?;
    let human = format!(
        "compressed {}: {} commands ({} events) folded into {} records, {} -> {} bytes{}",
        c.path.display(),
        c.commands,
        c.events,
        c.records,
        c.bytes_before,
        c.bytes_after,
        if c.sidecar_removed {
            ", sidecar removed"
        } else {
            ""
        }
    );
    Ok((data(&c), human))
}

/// `--compress-on-close`: after a successful command, compress the `edn:`
/// store the global options resolve to. `Ok(None)` when the command has no
/// such store to compress (it used none, or the file does not exist). The
/// caller reports an error as a warning: the command's result stands.
///
/// Call it only after the command's store handle is closed: the
/// compression takes the store's lock itself and replaces the file.
pub fn on_close(global: &GlobalArgs, cwd: &Path) -> Result<Option<Compressed>> {
    let Ok(local) = store::find_local_config(cwd) else {
        return Ok(None);
    };
    let Ok((StoreUri::Edn(path), _)) = store::resolve_uri(global, cwd, local.as_ref()) else {
        return Ok(None);
    };
    if !path.exists() {
        return Ok(None);
    }
    // Under the command's budget when the caller holds one: what is left
    // of it, at least one attempt.
    let _budget = edn::LockBudget::enter(None);
    edn::compress(&path, edn::lock_wait(global.lock_timeout_ms)?, None).map(Some)
}
