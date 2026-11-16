//! Builtin `process`: process activation over runs of an acyclic process
//! definition ([`crate::process`]; contracts.md C12, decisions-P6.md
//! Decision 2 = A). The `process` app enables it as the verb `run`:
//!
//! ```text
//! run start    PROCESS                    start a run; returns its id and the actionable set
//! run ready    RUN                        the run's actionable occurrences
//! run show     RUN                        occurrence states, attempts, selections
//! run claim    OCCURRENCE                 open a new attempt on an actionable occurrence
//! run complete OCCURRENCE [--outputs JSON] [--result JSON] [--attempt ID]
//! run fail     OCCURRENCE [--reason TEXT] [--attempt ID]
//! ```
//!
//! PROCESS is a process alias or node id (prefix); RUN a run node id
//! (prefix); OCCURRENCE an occurrence node id (prefix) or `RUN:ELEMENT`
//! with ELEMENT the element's alias (for example `3f2a…:research/retrieve`).
//! `--by` is the acting actor. `ready` is **process activation**, not AppSpec
//! dependency readiness (the `readiness` builtin).
//!
//! Every write is one atomic apply of ordinary mutations under the bound
//! spec. Nothing is executed: results are reported by the caller. On a
//! generic SQLite store writes run in one `BEGIN IMMEDIATE` write
//! transaction (catch-up replay, validate, append), so concurrent writers
//! are serial; Git stores refuse `run` writes (`unsupported`) and serve
//! `ready` / `show` only. Document instances (`pim doc run-*`) are
//! serialized by the document lock or the frozen store's transaction.

use std::collections::BTreeMap;

use std::path::Path;

use pim_core::{Error, Journal, MemoryJournal, Result, Store};
use pim_sqlite::SqliteJournal;
use serde_json::Value;

use super::{ArgDef, Builtin};
use crate::config::UserInfo;
use crate::context::Context;
use crate::document::frozen::DEFAULT_BUSY_TIMEOUT;
use crate::process::{self, OPS};
use crate::store::{Opened, StoreUri};

/// The `process` builtin.
pub struct Process;

const fn positional(name: &'static str, value_name: &'static str, help: &'static str) -> ArgDef {
    ArgDef {
        name,
        long: false,
        switch: false,
        value_name,
        help,
        conflicts_with: None,
    }
}

const fn flag(name: &'static str, value_name: &'static str, help: &'static str) -> ArgDef {
    ArgDef {
        name,
        long: true,
        switch: false,
        value_name,
        help,
        conflicts_with: None,
    }
}

impl Builtin for Process {
    fn id(&self) -> &'static str {
        "process"
    }

    fn about(&self) -> &'static str {
        "process runs: start, ready, claim, complete, fail, show (activation, not dependency readiness)"
    }

    fn args(&self) -> Vec<ArgDef> {
        vec![
            positional("op", "OP", "start | ready | show | claim | complete | fail"),
            positional(
                "target",
                "TARGET",
                "start: PROCESS; ready/show: RUN; claim/complete/fail: OCCURRENCE or RUN:ELEMENT",
            ),
            flag(
                "outputs",
                "JSON",
                "complete: the attempt's outputs (a JSON object)",
            ),
            flag(
                "result",
                "JSON",
                "complete: the attempt's result (any JSON value)",
            ),
            flag("reason", "TEXT", "fail: why the attempt failed"),
            flag(
                "attempt",
                "ID",
                "complete/fail: refuse unless this is the running attempt",
            ),
            flag("by", "ACTOR", "Acting actor"),
        ]
    }

    fn run(&self, cx: &mut Context, args: &BTreeMap<String, String>) -> Result<(Value, String)> {
        let op = args.get("op").map(String::as_str).unwrap_or_default();
        let target = args.get("target").map(String::as_str).unwrap_or_default();
        if !OPS.contains(&op) {
            return Err(Error::InvalidArgs(format!(
                "invalid value '{op}' for '<OP>' [possible values: {}]",
                OPS.join(", ")
            )));
        }
        let allowed: &[&str] = match op {
            "complete" => &["outputs", "result", "attempt", "by"],
            "fail" => &["reason", "attempt", "by"],
            "start" | "claim" => &["by"],
            _ => &[],
        };
        if let Some(k) = ["outputs", "result", "reason", "attempt", "by"]
            .iter()
            .find(|k| args.contains_key(**k) && !allowed.contains(k))
        {
            return Err(Error::InvalidArgs(format!(
                "--{k} does not apply to `run {op}`"
            )));
        }
        let a = Call {
            op,
            target,
            outputs: process::json_arg("outputs", args.get("outputs"))?,
            result: process::json_arg("result", args.get("result"))?,
            by: args.get("by").map(String::as_str),
            attempt: args.get("attempt").map(String::as_str),
            reason: args.get("reason").map(String::as_str),
        };
        let write = !matches!(op, "ready" | "show");
        let db = match &cx.handle.uri {
            StoreUri::Sqlite(p) => Some(p.clone()),
            _ => None,
        };
        let ctx = cx.user()?;
        process::check_spec(ctx.info.resolved.spec.as_ref())?;
        let u = &ctx.info;
        match &mut *ctx.opened {
            Opened::Memory(s) => exec(s, u, &a),
            Opened::Git(_) if write => Err(Error::Unsupported(format!(
                "`run {op}` does not write to a Git store (no serializing write transaction); \
                 run processes in a SQLite store or through `pim doc` / `pim doc --frozen`"
            ))),
            Opened::Git(s) => exec(s, u, &a),
            Opened::Sqlite(s) if write => {
                let db = db.ok_or_else(|| Error::Internal("SQLite store without a path".into()))?;
                sqlite_write(s, &db, u, &a)
            }
            Opened::Sqlite(s) => exec(s, u, &a),
        }
    }
}

/// One validated `run` call.
struct Call<'a> {
    op: &'a str,
    target: &'a str,
    outputs: Option<Value>,
    result: Option<Value>,
    by: Option<&'a str>,
    attempt: Option<&'a str>,
    reason: Option<&'a str>,
}

fn exec<J: Journal>(s: &mut Store<J>, u: &UserInfo, a: &Call<'_>) -> Result<(Value, String)> {
    match a.op {
        "start" => process::start(s, u, a.target, a.by),
        "ready" => process::ready(s, u, a.target),
        "show" => process::show(s, u, a.target),
        "claim" => process::claim(s, u, a.target, a.by),
        "complete" => process::complete(
            s,
            u,
            a.target,
            a.attempt,
            a.outputs.clone(),
            a.result.clone(),
            a.by,
        ),
        "fail" => process::fail(s, u, a.target, a.attempt, a.reason, a.by),
        _ => unreachable!("checked by the caller"),
    }
}

/// A `run` write on a generic SQLite store, in one `BEGIN IMMEDIATE`
/// write transaction (C10.5, as `pim doc --frozen`): catch-up replay of
/// the whole journal under the write lock into a scratch store, the
/// operation (validation and apply) there, then append exactly the new
/// iotas. Concurrent writers are serial: the loser re-reads the winner's
/// state and is refused (`conflict`). The live handle is rebuilt after the
/// commit.
fn sqlite_write(
    live: &mut Store<SqliteJournal>,
    db: &Path,
    u: &UserInfo,
    a: &Call<'_>,
) -> Result<(Value, String)> {
    let mut journal = SqliteJournal::open_existing_waiting(db, DEFAULT_BUSY_TIMEOUT)?;
    journal.set_busy_timeout(DEFAULT_BUSY_TIMEOUT)?;
    let replica = live.clock().replica().clone();
    let spec = live.appspec().cloned();
    let out = journal.write_transaction(|tx| {
        let mut mem = MemoryJournal::new();
        for ns in tx.namespaces()? {
            let iotas = tx.replay(&ns)?;
            mem.append(&ns, &iotas)?;
        }
        let before = mem.clone();
        let mut scratch = Store::open(mem, replica.clone())?;
        scratch.set_appspec(spec.clone());
        let out = exec(&mut scratch, u, a)?;
        for ns in scratch.journal().namespaces()? {
            let old = before.replay(&ns).unwrap_or_default();
            let new = scratch.journal().replay(&ns)?;
            if new.len() < old.len() || new[..old.len()] != old[..] {
                return Err(Error::Internal(format!(
                    "run write rewrote history of `{ns}`; rolled back"
                )));
            }
            tx.append(&ns, &new[old.len()..])?;
        }
        Ok(out)
    })?;
    live.rebuild()?;
    Ok(out)
}
