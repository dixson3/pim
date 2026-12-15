//! [`doc`]: the binding-neutral entry point for PIM EDN documents (plan
//! edn-native-pim P7a), the binding mirror of `pim --json doc ...`.
//!
//! `doc(op, args, opts)` returns exactly the CLI's `--json` `data` value,
//! and a failure carries the CLI's error envelope body ([`DocError`]: `code`,
//! `message`, `details` with `document_code` / `rule` / `diagnostics`, from
//! the shared §D mapping in `pim_app::document::surface`).
//!
//! **No semantics live here.** The JSON arguments are turned into the
//! `pim doc` argv and parsed by the CLI's own clap definition
//! ([`pim_app::doccmd::DocArgs`]). The result is run through
//! [`pim_app::doccmd::run`], the function the CLI calls. Parsing is
//! therefore identical to the CLI's, and the output is the CLI's by
//! construction.
//!
//! **Arguments** are a strict JSON object, decoded per operation. Unknown
//! keys are refused (`invalid_args`), never dropped (cf. #47):
//!
//! * a positional is keyed by its name: `file`, `definition`, `out`,
//!   `alias`, `db`, `process`, `run`, `occurrence`;
//! * an option is keyed by its CLI long name: `instance-id`, `by`,
//!   `reason`, `expected-frontier`, `lock-timeout-ms`, `expected-sha256`,
//!   `out`, and so on;
//! * a switch is a JSON boolean: `frozen`, `definition` (on `export`);
//! * a repeatable option is a JSON array: `set`, `set-str`, `unset`,
//!   `add-label`, `rm-label`, `app-file`;
//! * a value is a string, or a non-negative integer for numeric options;
//!   `outputs` / `result` (on `run-complete`) take JSON text as a string,
//!   or any other JSON value, which is serialized;
//! * `null` means the key is absent.
//!
//! See [`DOC_OPS`] and the per-operation table in the crate README.
//!
//! **Paths, not bytes.** Every document argument is a filesystem path,
//! exactly where the CLI reads or writes a file. No operation takes
//! document content inline. A relative path resolves against
//! [`DocOpts::cwd`] when that is given, and otherwise against the
//! process's working directory, as the CLI's does. Returned paths are the
//! caller's as written: a relative path comes back relative (in `data`,
//! error messages and diagnostics), as the CLI run from `cwd` prints it.
//!
//! **Options** ([`DocOpts`]) are what the CLI takes from its environment or
//! its global flags: `actor` (`$PIM_ACTOR`), `replica` (`--replica`) and
//! `cwd`.
//!
//! Nothing here launches a process (C3.8).

use std::path::{Path, PathBuf};

use clap::{ArgAction, Args, Command, FromArgMatches};
use pim_app::doccmd::DocArgs;
use pim_app::document::surface;
use pim_app::envelope::Envelope;
use pim_app::{StoreLocator, from_value};
use pim_core::Error;
use serde::Deserialize;
use serde_json::{Map, Value, json};

/// The document operations, by their `pim doc` subcommand name.
pub const DOC_OPS: &[&str] = &[
    "validate",
    "instantiate",
    "show",
    "ready",
    "claim",
    "close",
    "reopen",
    "set",
    "update",
    "edit",
    "export",
    "format",
    "freeze",
    "restore",
    "app-compile",
    "app-export",
    "run-start",
    "run-ready",
    "run-show",
    "run-claim",
    "run-complete",
    "run-fail",
];

/// Argument ids whose values are filesystem paths (resolved against
/// [`DocOpts::cwd`]).
const PATH_IDS: &[&str] = &["file", "definition", "out", "db", "app_files"];

/// Argument ids that take a number (a JSON non-negative integer or a string).
const NUMERIC_IDS: &[&str] = &["lock_timeout_ms"];

/// Argument ids that take JSON text (`run-complete --outputs / --result`):
/// a string is passed as JSON text, as on the CLI; any other JSON value is
/// serialized for it.
const JSON_IDS: &[&str] = &["outputs", "result"];

/// Options for [`doc`]: what the CLI takes from its environment and global
/// flags. Unknown keys are `invalid_args`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct DocOpts {
    /// Default actor when an operation gets no `by` (the CLI's `$PIM_ACTOR`;
    /// default `cli`).
    pub actor: Option<String>,
    /// Writer-session replica (the CLI's `--replica`; default: a fresh
    /// `pim-doc-<uuid-v4>`).
    pub replica: Option<String>,
    /// Base for relative paths and the document session's working directory
    /// (default: the process's current directory).
    pub cwd: Option<PathBuf>,
}

impl DocOpts {
    /// Deserialize from a JSON object (`null` = defaults).
    pub fn from_value(value: Value) -> Result<DocOpts, Error> {
        from_value(value)
    }
}

/// A failed [`doc`] call: the CLI's error envelope body.
#[derive(Debug, Clone, PartialEq)]
pub struct DocError {
    /// Envelope code (`invalid_args`, `conflict`, `not_found`, ...).
    pub code: String,
    /// The envelope message.
    pub message: String,
    /// The envelope `details`: `document_code`, `rule`, `diagnostics` for a
    /// document diagnostic, else empty.
    pub details: Map<String, Value>,
    /// The CLI's process exit code for this error.
    pub exit_code: i32,
}

impl DocError {
    fn from_envelope(env: Envelope) -> DocError {
        match env {
            Envelope::Error {
                error, exit_code, ..
            } => DocError {
                code: error.code,
                message: error.message,
                details: error.details,
                exit_code,
            },
            Envelope::Success { .. } => DocError {
                code: "internal_error".into(),
                message: "a success envelope is not an error".into(),
                details: Map::new(),
                exit_code: 1,
            },
        }
    }

    /// `{code, message, details}`, the CLI envelope's `error` object.
    pub fn to_json(&self) -> Value {
        json!({"code": self.code, "message": self.message, "details": self.details})
    }
}

impl From<Error> for DocError {
    fn from(e: Error) -> DocError {
        DocError::from_envelope(Envelope::from_error(&e))
    }
}

impl std::fmt::Display for DocError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for DocError {}

/// The `pim doc` clap command (subcommands plus the global `--app-file` /
/// `--frozen`), built so global arguments are visible on subcommands.
fn doc_command() -> Command {
    let mut cmd = DocArgs::augment_args(Command::new("doc").bin_name("pim doc"));
    cmd.build();
    cmd
}

fn invalid(msg: impl Into<String>) -> DocError {
    Error::InvalidArgs(msg.into()).into()
}

fn scalar(key: &str, id: &str, v: &Value) -> Result<String, DocError> {
    let numeric = NUMERIC_IDS.contains(&id);
    match v {
        Value::String(s) => Ok(s.clone()),
        other if JSON_IDS.contains(&id) => Ok(other.to_string()),
        Value::Number(n) if numeric && n.is_u64() => Ok(n.to_string()),
        other if numeric => Err(invalid(format!(
            "argument {key:?} must be a non-negative integer, got {other}"
        ))),
        other => Err(invalid(format!(
            "argument {key:?} must be a string, got {other}"
        ))),
    }
}

/// A relative path argument: what the caller wrote, and what it resolved to.
type Resolved = Vec<(String, String)>;

fn resolve(id: &str, raw: String, base: Option<&Path>, rel: &mut Resolved) -> String {
    match base {
        // The document dispatcher decodes file DSNs relative to its cwd.
        Some(b)
            if PATH_IDS.contains(&id)
                && !raw.starts_with("file:")
                && Path::new(&raw).is_relative() =>
        {
            let abs = b.join(&raw).display().to_string();
            rel.push((abs.clone(), raw));
            abs
        }
        _ => raw,
    }
}

/// Put relative paths back as the caller wrote them (and as the CLI, run
/// from `cwd`, prints them): every occurrence of a resolved path inside a
/// string becomes the caller's relative path again.
fn unresolve(v: &mut Value, rel: &Resolved) {
    match v {
        Value::String(s) => *s = unresolve_str(s, rel),
        Value::Array(a) => a.iter_mut().for_each(|x| unresolve(x, rel)),
        Value::Object(m) => m.values_mut().for_each(|x| unresolve(x, rel)),
        _ => {}
    }
}

fn unresolve_str(s: &str, rel: &Resolved) -> String {
    let mut out = s.to_string();
    for (abs, raw) in rel {
        if out.contains(abs.as_str()) {
            out = out.replace(abs.as_str(), raw);
        }
    }
    out
}

/// Decode the strict JSON arguments of `op` into the `pim doc` argv.
fn argv(
    cmd: &Command,
    op: &str,
    args: Value,
    base: Option<&Path>,
    rel: &mut Resolved,
) -> Result<Vec<String>, DocError> {
    let sub = cmd
        .find_subcommand(op)
        .filter(|_| DOC_OPS.contains(&op))
        .ok_or_else(|| {
            invalid(format!(
                "unknown document operation {op:?} (operations: {})",
                DOC_OPS.join(", ")
            ))
        })?;
    let map = match args {
        Value::Null => Map::new(),
        Value::Object(m) => m,
        other => return Err(invalid(format!("arguments must be an object, got {other}"))),
    };
    let mut flags = Vec::new();
    let mut positionals: Vec<(usize, &str, Option<String>)> = Vec::new();
    for a in sub.get_arguments() {
        if a.is_positional() {
            positionals.push((
                a.get_index().unwrap_or(usize::MAX),
                a.get_id().as_str(),
                None,
            ));
        }
    }
    positionals.sort_by_key(|p| p.0);
    for (key, v) in map {
        let arg = sub
            .get_arguments()
            .filter(|a| !matches!(a.get_id().as_str(), "help" | "version"))
            .find(|a| {
                if a.is_positional() {
                    a.get_id().as_str() == key
                } else {
                    a.get_long() == Some(key.as_str())
                }
            })
            .ok_or_else(|| invalid(format!("unexpected argument '{key}' found")))?;
        let id = arg.get_id().as_str();
        if v.is_null() {
            continue;
        }
        if arg.is_positional() {
            let val = resolve(id, scalar(&key, id, &v)?, base, rel);
            if let Some(p) = positionals.iter_mut().find(|p| p.1 == id) {
                p.2 = Some(val);
            }
            continue;
        }
        match arg.get_action() {
            ArgAction::SetTrue => match v {
                Value::Bool(true) => flags.push(format!("--{key}")),
                Value::Bool(false) => {}
                other => {
                    return Err(invalid(format!(
                        "argument {key:?} is a switch and must be a boolean, got {other}"
                    )));
                }
            },
            ArgAction::Append => match v {
                Value::Array(items) => {
                    for item in &items {
                        let val = resolve(id, scalar(&key, id, item)?, base, rel);
                        flags.push(format!("--{key}={val}"));
                    }
                }
                other => {
                    return Err(invalid(format!(
                        "argument {key:?} is repeatable and must be an array, got {other}"
                    )));
                }
            },
            _ => {
                let val = resolve(id, scalar(&key, id, &v)?, base, rel);
                flags.push(format!("--{key}={val}"));
            }
        }
    }
    // Positionals are contiguous: a later one without an earlier one is a
    // missing argument, not a shifted one.
    let mut out = vec!["doc".to_string(), op.to_string()];
    out.extend(flags);
    out.push("--".into());
    let mut gap: Option<&str> = None;
    for (_, id, val) in &positionals {
        match (val, gap) {
            (Some(_), Some(missing)) => {
                return Err(invalid(format!(
                    "the following required arguments were not provided: {missing}"
                )));
            }
            (Some(v), None) => out.push(v.clone()),
            (None, None) => gap = Some(id),
            (None, Some(_)) => {}
        }
    }
    Ok(out)
}

/// Parse the JSON arguments of `op` into the CLI's [`DocArgs`] (exposed for
/// tests and front ends).
///
/// Errors from clap itself (a value clap refuses, such as a non-numeric
/// `lock-timeout-ms` given as a string) keep clap's message without its
/// usage and help lines. Their `code` (`invalid_args`) and exit code (2)
/// are the CLI's, but the wording is not byte-identical to the CLI's clap
/// output (which names `--flags` and prints a usage line).
pub fn parse_args(op: &str, args: Value, base: Option<&Path>) -> Result<DocArgs, DocError> {
    parse_args_rel(op, args, base, &mut Vec::new())
}

fn parse_args_rel(
    op: &str,
    args: Value,
    base: Option<&Path>,
    rel: &mut Resolved,
) -> Result<DocArgs, DocError> {
    let cmd = doc_command();
    let argv = argv(&cmd, op, args, base, rel)?;
    let matches = cmd
        .try_get_matches_from(&argv)
        .map_err(|e| invalid(clap_message(&e.to_string())))?;
    DocArgs::from_arg_matches(&matches).map_err(|e| invalid(clap_message(&e.to_string())))
}

/// clap's error text without the `error:` prefix, the usage and the help
/// hint, on one line: `the following required arguments were not provided:
/// <ALIAS>`, `invalid value 'soon' for '--lock-timeout-ms <MS>': ...`.
fn clap_message(text: &str) -> String {
    let body: Vec<&str> = text
        .lines()
        .take_while(|l| !l.starts_with("Usage:") && !l.starts_with("For more information"))
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let joined = body.join(" ");
    joined
        .strip_prefix("error: ")
        .unwrap_or(&joined)
        .to_string()
}

/// [`doc`] with the options as JSON (`null` = defaults): the entry point the
/// napi and pyo3 bindings call. Unknown option keys are `invalid_args`.
pub fn doc_value(op: &str, args: Value, opts: Value) -> Result<Value, DocError> {
    let opts = DocOpts::from_value(opts)?;
    doc(op, args, opts)
}

/// Run document operation `op` (one of [`DOC_OPS`]) with its JSON argument
/// object; returns the CLI's `--json` `data`.
pub fn doc(op: &str, args: Value, opts: DocOpts) -> Result<Value, DocError> {
    let here = std::env::current_dir().map_err(Error::Io)?;
    let base = opts.cwd.as_ref().map(|c| {
        if c.is_absolute() {
            c.clone()
        } else {
            here.join(c)
        }
    });
    let mut rel = Vec::new();
    let parsed = parse_args_rel(op, args, base.as_deref(), &mut rel)?;
    let global = StoreLocator {
        store: None,
        namespace: None,
        app: None,
        replica: opts.replica,
        raw: false,
        actor: opts.actor,
        #[cfg(feature = "ladybug")]
        owner: None,
        sidecar_log: false,
        compress_on_close: false,
        // A document operation opens no `edn:` store; its instance-file
        // lock wait is the document argument `lock_timeout_ms`.
        lock_timeout_ms: None,
        // No document operation runs a gate command.
        gate_commands: pim_app::GateCommandPolicy::Refuse,
    };
    let cwd = base.unwrap_or(here);
    match crate::ops::doc_run(&parsed, &global, &cwd) {
        Ok(crate::Outcome { mut data, .. }) => {
            unresolve(&mut data, &rel);
            Ok(data)
        }
        Err(e) => {
            let mut err = DocError::from_envelope(surface::error_envelope(&e));
            err.message = unresolve_str(&err.message, &rel);
            let mut details = Value::Object(std::mem::take(&mut err.details));
            unresolve(&mut details, &rel);
            if let Value::Object(m) = details {
                err.details = m;
            }
            Err(err)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv_of(op: &str, args: Value) -> Result<Vec<String>, DocError> {
        argv(&doc_command(), op, args, None, &mut Vec::new())
    }

    #[test]
    fn no_positional_shadows_an_option() {
        let cmd = doc_command();
        for sub in cmd.get_subcommands() {
            let longs: Vec<&str> = sub.get_arguments().filter_map(|a| a.get_long()).collect();
            for a in sub.get_arguments().filter(|a| a.is_positional()) {
                assert!(
                    !longs.contains(&a.get_id().as_str()),
                    "{}: positional {} is also an option",
                    sub.get_name(),
                    a.get_id()
                );
            }
        }
    }

    #[test]
    fn clap_messages_keep_the_names() {
        let e = parse_args(
            "claim",
            json!({"file": "f", "alias": "a", "lock-timeout-ms": "soon"}),
            None,
        )
        .unwrap_err();
        assert!(
            e.message.contains("soon") && e.message.contains("lock-timeout-ms"),
            "{e}"
        );
        assert!(!e.message.contains("Usage"), "{e}");
        let e = parse_args("claim", json!({"file": "f"}), None).unwrap_err();
        assert!(e.message.contains("<ALIAS>"), "{e}");
    }

    #[test]
    fn doc_value_rejects_unknown_opts() {
        let e = doc_value("ready", json!({"file": "x.edn"}), json!({"actr": "me"})).unwrap_err();
        assert_eq!((e.code.as_str(), e.exit_code), ("invalid_args", 2));
        assert!(e.message.contains("actr"), "{e}");
    }

    #[test]
    fn every_op_is_a_subcommand() {
        let cmd = doc_command();
        let mut subs: Vec<&str> = cmd
            .get_subcommands()
            .map(|c| c.get_name())
            .filter(|n| *n != "help")
            .collect();
        let mut ops = DOC_OPS.to_vec();
        subs.sort_unstable();
        ops.sort_unstable();
        assert_eq!(subs, ops);
    }

    #[test]
    fn argv_shapes() {
        let v = argv_of(
            "set",
            json!({"file": "-i.edn", "alias": "a", "set": ["k=1", "j=[1 2]"],
                   "add-label": ["x"], "frozen": true, "lock-timeout-ms": 5}),
        )
        .unwrap();
        assert_eq!(v[..2], ["doc", "set"]);
        assert!(v.contains(&"--set=k=1".to_string()));
        assert!(v.contains(&"--frozen".to_string()));
        assert!(v.contains(&"--lock-timeout-ms=5".to_string()));
        assert_eq!(v[v.len() - 3..], ["--", "-i.edn", "a"]);
        // A false switch and a null value are absent.
        let v = argv_of(
            "export",
            json!({"file": "f", "definition": false, "out": null}),
        )
        .unwrap();
        assert_eq!(v, ["doc", "export", "--", "f"]);
    }

    #[test]
    fn strict_args() {
        for (op, args) in [
            ("claim", json!({"file": "f", "alias": "a", "bogus": 1})),
            ("ready", json!({"file": "f", "help": true})),
            ("claim", json!({"file": "f", "alias": "a", "frozen": "yes"})),
            ("set", json!({"file": "f", "alias": "a", "set": "k=1"})),
            ("claim", json!({"file": "f", "alias": 3})),
            ("claim", json!({"alias": "a"})),
            ("claim", json!({"file": "f"})),
            ("claim", json!(["f", "a"])),
            ("nope", json!({})),
            ("help", json!({})),
            (
                "claim",
                json!({"file": "f", "alias": "a", "lock-timeout-ms": -1}),
            ),
            (
                "claim",
                json!({"file": "f", "alias": "a", "lock-timeout-ms": "soon"}),
            ),
        ] {
            let e = parse_args(op, args.clone(), None).unwrap_err();
            assert_eq!(e.code, "invalid_args", "{op} {args}: {e}");
            assert_eq!(e.exit_code, 2);
        }
        let e = parse_args(
            "claim",
            json!({"file": "f", "alias": "a", "bogus": 1}),
            None,
        )
        .unwrap_err();
        assert_eq!(
            e.message,
            "invalid arguments: unexpected argument 'bogus' found"
        );
    }

    #[test]
    fn relative_paths_resolve_against_cwd() {
        let v = argv(
            &doc_command(),
            "freeze",
            json!({"file": "i.edn", "db": "/abs/f.db"}),
            Some(Path::new("/base")),
            &mut Vec::new(),
        )
        .unwrap();
        assert_eq!(v[v.len() - 2..], ["/base/i.edn", "/abs/f.db"]);
    }

    #[test]
    fn opts_reject_unknown() {
        assert_eq!(
            DocOpts::from_value(json!({"store": "x"}))
                .unwrap_err()
                .code(),
            "invalid_args"
        );
        DocOpts::from_value(Value::Null).unwrap();
    }
}
