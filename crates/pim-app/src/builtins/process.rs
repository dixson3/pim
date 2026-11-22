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
//! run cancel   RUN [--reason TEXT]        end the run with outcome `cancelled`
//! run invoke   PROCESS --owner OWNER --hook HOOK [--owner-namespace NS] [--plan PLAN]
//!              [--generation N] [--params JSON] [--digest SHA256]
//!                                         ensure the one run of (plan, owner, hook, generation)
//! run invocations OWNER [--owner-namespace NS]   the owner's invocations
//! run caller   RUN                        the run's invocation binding
//! ```
//!
//! `invoke`, `invocations` and `caller` are invocation bindings
//! ([`crate::invoke`], ADR 0016).
//!
//! PROCESS is a process alias or node id (prefix); RUN a run node id
//! (prefix); OCCURRENCE an occurrence node id (prefix) or `RUN:ELEMENT`
//! with ELEMENT the element's alias (for example `3f2a…:research/retrieve`).
//! `--by` is the acting actor. `ready` is **process activation**, not AppSpec
//! dependency readiness (the `readiness` builtin).
//!
//! Every write is one atomic apply of ordinary mutations under the bound
//! spec. Nothing is executed: results are reported by the caller. On a
//! LadybugDB store every write runs inside the command's owner/native write
//! transaction, so concurrent writers are serial; Git stores refuse `run`
//! writes (`unsupported`) and serve `ready` / `show` only. Document instances (`pim doc run-*`) are
//! serialized by the document lock or the frozen store's transaction.

use std::collections::BTreeMap;

use pim_core::{CommandStore, Error, Result};
use serde_json::Value;

use super::{ArgDef, Builtin};
use crate::config::UserInfo;
use crate::context::Context;
use crate::process::{self, OPS};
use crate::store::Opened;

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
        "process runs: start, ready, claim, complete, fail, cancel, show, invoke, invocations, caller (activation, not dependency readiness)"
    }

    fn args(&self) -> Vec<ArgDef> {
        vec![
            positional(
                "op",
                "OP",
                "start | ready | show | claim | complete | fail | cancel | invoke | invocations | caller",
            ),
            positional(
                "target",
                "TARGET",
                "start/invoke: PROCESS; ready/show/cancel/caller: RUN; claim/complete/fail: OCCURRENCE or RUN:ELEMENT; invocations: OWNER",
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
            flag(
                "reason",
                "TEXT",
                "fail/cancel: why the attempt failed or the run was cancelled",
            ),
            flag(
                "attempt",
                "ID",
                "complete/fail: refuse unless this is the running attempt",
            ),
            flag(
                "owner",
                "OWNER",
                "invoke: the calling task, epic or occurrence (id, prefix or alias)",
            ),
            flag(
                "owner-namespace",
                "NS",
                "invoke/invocations: the owner's namespace (default: this namespace)",
            ),
            flag("hook", "HOOK", "invoke: the logical hook name"),
            flag(
                "plan",
                "PLAN",
                "invoke: plan instance (default: the owner's mount name, else its calling plan)",
            ),
            flag(
                "generation",
                "N",
                "invoke: refuse unless the owner is at this hook generation",
            ),
            flag(
                "params",
                "JSON",
                "invoke: parameters (a JSON object, pinned)",
            ),
            flag(
                "digest",
                "SHA256",
                "invoke: refuse unless the process has this mount or definition digest",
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
            "cancel" => &["reason", "by"],
            "start" | "claim" => &["by"],
            "invoke" => &[
                "owner",
                "owner-namespace",
                "hook",
                "plan",
                "generation",
                "params",
                "digest",
                "by",
            ],
            "invocations" => &["owner-namespace"],
            _ => &[],
        };
        if let Some(k) = [
            "outputs",
            "result",
            "reason",
            "attempt",
            "by",
            "owner",
            "owner-namespace",
            "hook",
            "plan",
            "generation",
            "params",
            "digest",
        ]
        .iter()
        .find(|k| args.contains_key(**k) && !allowed.contains(k))
        {
            return Err(Error::InvalidArgs(format!(
                "--{k} does not apply to `run {op}`"
            )));
        }
        let generation = args
            .get("generation")
            .map(|g| {
                g.parse::<u64>().map_err(|_| {
                    Error::InvalidArgs(format!(
                        "--generation must be a non-negative integer, got {g:?}"
                    ))
                })
            })
            .transpose()?;
        if op == "invoke" {
            for k in ["owner", "hook"] {
                if !args.contains_key(k) {
                    return Err(Error::InvalidArgs(format!("`run invoke` needs --{k}")));
                }
            }
        }
        let a = Call {
            op,
            target,
            invoke: crate::invoke::InvokeRequest {
                process: target,
                owner: args.get("owner").map_or("", String::as_str),
                owner_namespace: args.get("owner-namespace").map(String::as_str),
                hook: args.get("hook").map_or("", String::as_str),
                plan: args.get("plan").map(String::as_str),
                generation,
                params: process::json_arg("params", args.get("params"))?,
                digest: args.get("digest").map(String::as_str),
                by: args.get("by").map(String::as_str),
            },
            outputs: process::json_arg("outputs", args.get("outputs"))?,
            result: process::json_arg("result", args.get("result"))?,
            by: args.get("by").map(String::as_str),
            attempt: args.get("attempt").map(String::as_str),
            reason: args.get("reason").map(String::as_str),
        };
        let write = !matches!(op, "ready" | "show" | "invocations" | "caller");
        let ctx = cx.user()?;
        process::check_spec(ctx.info.resolved.spec.as_ref())?;
        let u = &ctx.info;
        match &mut *ctx.opened {
            Opened::Memory(s) => exec(s, u, &a),
            // The command already holds the store's owner/native write
            // transaction (writer lock taken at begin, reads current): the
            // operation's checks and writes are serialized against every
            // other client and commit together.
            Opened::Ladybug(s) => exec(s, u, &a),
            Opened::Owner(s) => exec(s, u, &a),
            Opened::Git(_) if write => Err(Error::Unsupported(format!(
                "`run {op}` does not write to a Git store (no serializing write transaction); \
                 run processes in a LadybugDB store or through `pim doc` / `pim doc --frozen`"
            ))),
            Opened::Git(s) => exec(s, u, &a),
            // A caller-supplied reference journal (regression oracles):
            // the command's own reference transaction.
            Opened::Reference(s) => exec(s, u, &a),
        }
    }
}

/// One validated `run` call.
struct Call<'a> {
    op: &'a str,
    target: &'a str,
    invoke: crate::invoke::InvokeRequest<'a>,
    outputs: Option<Value>,
    result: Option<Value>,
    by: Option<&'a str>,
    attempt: Option<&'a str>,
    reason: Option<&'a str>,
}

fn exec<S: CommandStore>(s: &mut S, u: &UserInfo, a: &Call<'_>) -> Result<(Value, String)> {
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
        "cancel" => process::cancel(s, u, a.target, a.reason, a.by),
        "invoke" => crate::invoke::invoke(s, u, &a.invoke),
        "invocations" => crate::invoke::invocations(s, u, a.target, a.invoke.owner_namespace),
        "caller" => crate::invoke::caller(s, u, a.target),
        _ => unreachable!("checked by the caller"),
    }
}
