//! `pim batch`: several write operations as one atomic command (#64).
//!
//! The input is a JSON array of operations:
//!
//! ```json
//! [
//!   {"verb": "close", "args": {"id": "ab12", "reason": "swept"}},
//!   {"verb": "node update", "args": {"id": "cd34", "status": "open", "set": ["assignee=null"]}},
//!   {"verb": "label add", "args": {"id": "cd34", "label": "swept"}, "by": "sweeper"}
//! ]
//! ```
//!
//! `verb` is one of the generic write verbs in [`GENERIC_VERBS`] (their
//! `args` are the verb's CLI long names, as in the bindings) or a template
//! command of the app bound to the namespace (its `args` are the command's
//! declared arguments). `by` on an operation is the acting actor for that
//! operation where its `args` do not name one.
//!
//! Every operation runs in the batch's namespace inside one command
//! transaction ([`Context::transact`]): each sees the writes of the ones
//! before it, the first refusal rolls back all of them, and a success is
//! one journal command. The refusal keeps its error code; its message is
//! prefixed with the index and verb of the operation that was refused.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use clap::Args;
use pim_core::{Error, Result};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::args::from_value;
use crate::context::Context;
use crate::dag::{EdgeCommand, LabelCommand};
use crate::node::NodeCommand;
use crate::ref_cmd::RefCommand;
use crate::store::{GlobalArgs, OpenMode};

/// The generic write verbs a batch accepts (`_` may replace the space).
pub const GENERIC_VERBS: &[&str] = &[
    "node create",
    "node update",
    "node close",
    "node reopen",
    "node rm",
    "edge add",
    "edge rm",
    "label add",
    "label rm",
    "comment",
    "ref add",
    "ref rm",
];

/// `pim batch` arguments.
#[derive(Debug, Args)]
pub struct BatchArgs {
    /// File holding the JSON array of operations (default: standard input).
    #[arg(long, value_name = "PATH")]
    pub file: Option<PathBuf>,
}

/// One operation of a batch.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchOp {
    /// A generic write verb or a command of the bound app.
    pub verb: String,
    /// The verb's arguments (a JSON object).
    #[serde(default)]
    pub args: Value,
    /// Acting actor for this operation, when `args` names none.
    #[serde(default)]
    pub by: Option<String>,
}

/// Parse the JSON array of operations.
pub fn parse_ops(text: &str) -> Result<Vec<BatchOp>> {
    validate_ops(serde_json::from_str(text))
}

/// Decode operations supplied as plain data by a binding.
pub fn parse_ops_value(value: Value) -> Result<Vec<BatchOp>> {
    validate_ops(serde_json::from_value(value))
}

fn validate_ops(decoded: serde_json::Result<Vec<BatchOp>>) -> Result<Vec<BatchOp>> {
    let ops = decoded.map_err(|e| {
        Error::InvalidArgs(format!(
            "batch input must be a JSON array of {{verb, args?, by?}}: {e}"
        ))
    })?;
    if ops.is_empty() {
        return Err(Error::InvalidArgs("batch has no operations".into()));
    }
    Ok(ops)
}

/// Run `pim batch`.
pub fn run(args: &BatchArgs, global: &GlobalArgs, cwd: &Path) -> Result<(Value, String)> {
    let text = match &args.file {
        Some(p) => std::fs::read_to_string(if p.is_absolute() {
            p.clone()
        } else {
            cwd.join(p)
        })?,
        None => {
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s)?;
            s
        }
    };
    let ops = parse_ops(&text)?;
    let mut cx = Context::open(global, cwd, OpenMode::Existing)?;
    run_in(&ops, &mut cx)
}

/// Run a batch against an open [`Context`]: all operations or none.
pub fn run_in(ops: &[BatchOp], cx: &mut Context) -> Result<(Value, String)> {
    if ops.is_empty() {
        return Err(Error::InvalidArgs("batch has no operations".into()));
    }
    let results = cx.transact(|cx| {
        let mut results = Vec::with_capacity(ops.len());
        for (index, op) in ops.iter().enumerate() {
            let (data, _human) = run_op(op, cx).map_err(|e| at(index, &op.verb, e))?;
            results.push(json!({"index": index, "verb": op.verb, "data": data}));
        }
        Ok(results)
    })?;
    let human = format!("batch: {} operation(s) applied", results.len());
    Ok((
        json!({"store": cx.store_uri, "count": results.len(), "results": results}),
        human,
    ))
}

/// Prefix the message of a refusal with the operation it came from. Only
/// the message changes; the error code is the operation's own.
fn at(index: usize, verb: &str, e: Error) -> Error {
    let p = |m: String| format!("batch operation {index} ({verb}): {m}");
    match e {
        Error::InvalidArgs(m) => Error::InvalidArgs(p(m)),
        Error::NotFound(m) => Error::NotFound(p(m)),
        Error::Conflict(m) => Error::Conflict(p(m)),
        Error::AppSpecViolation { rule, message } => Error::AppSpecViolation {
            rule,
            message: p(message),
        },
        Error::Contract {
            contract_code,
            error,
        } => at(index, verb, *error).with_contract_code(contract_code),
        other => other,
    }
}

/// `args` with the operation's `by` filled in when the object has none.
fn with_by(op: &BatchOp) -> Result<Value> {
    let mut args = match &op.args {
        Value::Null => serde_json::Map::new(),
        Value::Object(m) => m.clone(),
        _ => return Err(Error::InvalidArgs("`args` must be a JSON object".into())),
    };
    if let Some(by) = &op.by {
        args.entry("by").or_insert_with(|| json!(by));
    }
    Ok(Value::Object(args))
}

/// An app command's plain-data arguments: strings as given, booleans and
/// numbers in their JSON text form.
fn string_args(args: &Value) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    let obj = match args {
        Value::Null => return Ok(out),
        Value::Object(m) => m,
        _ => return Err(Error::InvalidArgs("`args` must be a JSON object".into())),
    };
    for (k, v) in obj {
        let s = match v {
            Value::String(s) => s.clone(),
            Value::Bool(_) | Value::Number(_) => v.to_string(),
            Value::Null => continue,
            _ => {
                return Err(Error::InvalidArgs(format!(
                    "argument {k:?} must be a string, number or boolean"
                )));
            }
        };
        out.insert(k.clone(), s);
    }
    Ok(out)
}

fn run_op(op: &BatchOp, cx: &mut Context) -> Result<(Value, String)> {
    use crate::{dag, node, ref_cmd};
    let generic = op.verb.replace('_', " ");
    if !GENERIC_VERBS.contains(&generic.as_str()) {
        // A command of the bound app; an unknown name is its `invalid_args`.
        if matches!(
            generic.split(' ').next(),
            Some("node" | "edge" | "label" | "ref")
        ) {
            return Err(Error::InvalidArgs(format!(
                "verb {:?} is not a batch verb (generic verbs: {})",
                op.verb,
                GENERIC_VERBS.join(", ")
            )));
        }
        let mut args = string_args(&op.args)?;
        let by = args.remove("by").or_else(|| op.by.clone());
        return crate::appcmd::run_command(cx, &op.verb, &args, by.as_deref());
    }
    let args = with_by(op)?;
    match generic.as_str() {
        "node create" => node::run_in(&NodeCommand::Create(from_value(args)?), cx),
        "node update" => node::run_in(&NodeCommand::Update(from_value(args)?), cx),
        "node close" => node::run_in(&NodeCommand::Close(from_value(args)?), cx),
        "node reopen" => node::run_in(&NodeCommand::Reopen(from_value(args)?), cx),
        "node rm" => node::run_in(&NodeCommand::Rm(from_value(args)?), cx),
        "edge add" => dag::run_edge_in(&EdgeCommand::Add(from_value(args)?), cx),
        "edge rm" => dag::run_edge_in(&EdgeCommand::Rm(from_value(args)?), cx),
        "label add" => dag::run_label_in(&LabelCommand::Add(from_value(args)?), cx),
        "label rm" => dag::run_label_in(&LabelCommand::Rm(from_value(args)?), cx),
        "comment" => dag::run_comment_in(&from_value(args)?, cx),
        "ref add" => ref_cmd::run_in(&RefCommand::Add(from_value(args)?), cx),
        "ref rm" => ref_cmd::run_in(&RefCommand::Rm(from_value(args)?), cx),
        _ => unreachable!("checked against GENERIC_VERBS"),
    }
}
