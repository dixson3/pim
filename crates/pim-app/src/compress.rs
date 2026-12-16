//! `pim compress` and `--compress-on-close` (ADR 0021): rewrite an `edn:`
//! store as its current state. The work is [`crate::edn::compress`]; this
//! module resolves which store file is meant and reports the result.
//!
//! With `--redact-value` or `--redact-values-file` the compression also
//! replaces every value that contains a named literal (#76): see
//! [`crate::redact`] for what is replaced and what is refused. No message
//! or result of this command contains a literal.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use std::path::{Path, PathBuf};

use pim_core::{Error, Result};
use pim_document::store_file::LogMode;
use serde_json::{Value, json};

use crate::edn::{self, Compressed};
use crate::redact::Literals;
pub use crate::redact::REDACTION_MARKER;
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
    /// Replace every value that contains TEXT by a fixed marker while
    /// compressing (repeatable). A value on a command line is visible in
    /// the process list and the shell history: prefer
    /// --redact-values-file. Only the exact text is matched,
    /// case-sensitively: an encoded copy of a value (base64, URL-encoded,
    /// or split across two values) is a different literal and is not
    /// found. For TEXT that starts with a dash use --redact-value=TEXT or
    /// the values file. A literal in a name, an id, a label, a `_config`
    /// node, a process definition or a value PIM reads back (a digest, a
    /// status, an assignee, run state, a gate's commands) refuses the
    /// command.
    #[arg(long = "redact-value", value_name = "TEXT")]
    #[serde(
        default,
        rename = "redact-value",
        deserialize_with = "redact_value_field"
    )]
    pub redact_value: Vec<String>,
    /// Like --redact-value, with one literal per line of FILE (repeatable).
    /// FILE is UTF-8 with LF or CRLF line ends. A leading byte order mark
    /// and empty lines are ignored. Every other character, including
    /// spaces, is part of the literal.
    #[arg(long = "redact-values-file", value_name = "FILE")]
    #[serde(
        default,
        rename = "redact-values-file",
        deserialize_with = "redact_values_file_field"
    )]
    pub redact_values_file: Vec<PathBuf>,
}

/// `redact-value` of the JSON form: a list of strings; absent and `null`
/// mean none. The error names the field and the expected type only: serde's
/// own message would quote the value, which may be a literal.
fn redact_value_field<'de, D>(d: D) -> std::result::Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize;
    use serde::de::Error as _;
    let wrong = || D::Error::custom("redact-value: expected a list of strings");
    match Value::deserialize(d)? {
        Value::Null => Ok(Vec::new()),
        Value::Array(items) => items
            .into_iter()
            .map(|v| match v {
                Value::String(s) => Ok(s),
                _ => Err(wrong()),
            })
            .collect(),
        _ => Err(wrong()),
    }
}

/// `redact-values-file` of the JSON form: a path string; absent and `null`
/// mean none. See [`redact_value_field`] for the error.
fn redact_values_file_field<'de, D>(d: D) -> std::result::Result<Vec<PathBuf>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize;
    use serde::de::Error as _;
    match Value::deserialize(d)? {
        Value::Null => Ok(Vec::new()),
        Value::String(s) => Ok(vec![PathBuf::from(s)]),
        _ => Err(D::Error::custom(
            "redact-values-file: expected a string (a file path)",
        )),
    }
}

/// The literals of a values file: one per line. A leading byte order mark
/// is ignored, the line end (LF or CRLF) is not part of the literal, every
/// other character is, and empty lines are ignored.
fn file_literals(text: &str) -> Vec<String> {
    text.strip_prefix('\u{feff}')
        .unwrap_or(text)
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

/// The literals `args` name, command-line values first and then each file
/// in flag order. `None` means no redaction was requested.
fn literals(args: &CompressArgs, cwd: &Path) -> Result<Option<Literals>> {
    let mut values = args.redact_value.clone();
    if args.redact_values_file.is_empty() && values.is_empty() {
        return Ok(None);
    }
    for (index, file) in args.redact_values_file.iter().enumerate() {
        let number = index + 1;
        let path = cwd.join(file);
        let read = std::fs::read(&path)
            .map_err(|e| format!("--redact-values-file #{number}: the file cannot be read: {e}"))
            .and_then(|bytes| {
                String::from_utf8(bytes).map_err(|_| {
                    format!("--redact-values-file #{number}: the file is not valid UTF-8")
                })
            });
        match read {
            Ok(text) => values.extend(file_literals(&text)),
            Err(message) => {
                let message = if values.is_empty() {
                    message
                } else {
                    Literals::new(values)?.scrub(&message)
                };
                return Err(Error::InvalidArgs(message));
            }
        }
    }
    if values.is_empty() {
        return Err(Error::InvalidArgs(
            "--redact-values-file: no literal was supplied".into(),
        ));
    }
    Literals::new(values).map(Some)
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
    let mut data = json!({
        "store": StoreUri::Edn(c.path.clone()).to_string(),
        "log": c.log.as_str(),
        "commands": c.commands,
        "events": c.events,
        "records": c.records,
        "bytes_before": c.bytes_before,
        "bytes_after": c.bytes_after,
        "sidecar_removed": c.sidecar_removed,
        "rewritten": c.rewritten,
    });
    if let Some(r) = &c.redaction {
        let positions: Vec<Value> = r
            .positions
            .iter()
            .map(|p| json!({"node": p.node, "field": p.field}))
            .collect();
        data["redacted"] = json!(r.positions.len());
        data["matched"] = json!(r.matched);
        data["present_before"] = json!(r.present_before);
        data["positions"] = Value::Array(positions);
    }
    data
}

fn human(c: &Compressed) -> String {
    let mut human = format!(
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
    if let Some(r) = &c.redaction {
        human.push_str(&format!("\nredacted {} value(s)", r.positions.len()));
        for (i, (matched, present)) in r.matched.iter().zip(&r.present_before).enumerate() {
            human.push_str(&format!(
                "\n  literal {}: {matched} value(s) replaced; {} in the files before",
                i + 1,
                if *present { "present" } else { "not present" }
            ));
        }
        human.push_str(
            "\nA count of 0 does not mean the literal was never stored: a compression drops \
             overwritten values with the history. No literal occurs in the text of the store \
             file now.",
        );
    }
    human
}

/// Run `pim compress`.
pub fn run(args: &CompressArgs, global: &GlobalArgs, cwd: &Path) -> Result<(Value, String)> {
    let literals = literals(args, cwd)?;
    match &literals {
        None => run_with(args, global, cwd, None),
        // Nothing this command returns may contain a literal: a path, an
        // id or an operating system message can.
        Some(l) => match run_with(args, global, cwd, Some(l)) {
            Ok((mut data, human)) => {
                l.scrub_value(&mut data);
                Ok((data, l.scrub(&human)))
            }
            Err(e) => Err(l.scrub_error(e)),
        },
    }
}

fn run_with(
    args: &CompressArgs,
    global: &GlobalArgs,
    cwd: &Path,
    literals: Option<&Literals>,
) -> Result<(Value, String)> {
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
    let c = edn::compress_redacting(
        &path,
        edn::lock_wait(global.lock_timeout_ms)?,
        log,
        literals,
    )?;
    Ok((data(&c), human(&c)))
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
