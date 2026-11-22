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
//!              [--generation N] [--params JSON] [--digest SHA256] [--retry [--expect-attempt N]]
//!                                         ensure the one run of (plan, owner, hook, generation)
//! run invocations OWNER [--owner-namespace NS]   the owner's invocations
//! run caller   RUN                        the run's invocation binding
//! run repeat   PROCESS --owner OWNER --hook HOOK --subject REV [--max-rounds N]
//!              [--independent] [--owner-namespace NS] [--plan PLAN] [--params JSON]
//!                                         advance a bounded review series (ADR 0018)
//! run rounds   OWNER --hook HOOK [--owner-namespace NS]   the series and its decisions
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
        "process runs: start, ready, claim, complete, fail, cancel, show, invoke, invocations, caller, repeat, rounds (activation, not dependency readiness)"
    }

    fn args(&self) -> Vec<ArgDef> {
        vec![
            positional(
                "op",
                "OP",
                "start | ready | show | claim | complete | fail | cancel | invoke | invocations | caller | repeat | rounds",
            ),
            positional(
                "target",
                "TARGET",
                "start/invoke/repeat: PROCESS; ready/show/cancel/caller: RUN; claim/complete/fail: OCCURRENCE or RUN:ELEMENT; invocations/rounds: OWNER",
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
            flag(
                "hook",
                "HOOK",
                "invoke/repeat/rounds: the logical hook name",
            ),
            flag(
                "subject",
                "REV",
                "repeat: the latest subject revision (a digest or revision id)",
            ),
            flag(
                "max-rounds",
                "N",
                "repeat: the series bound when the owner's definition declares none",
            ),
            ArgDef {
                name: "independent",
                long: true,
                switch: true,
                value_name: "",
                help: "repeat: a round's reviewer must differ from its reviser",
                conflicts_with: None,
            },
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
            ArgDef {
                name: "retry",
                long: true,
                switch: true,
                value_name: "",
                help: "invoke: start the next invocation attempt (only after one ended without success)",
                conflicts_with: None,
            },
            flag(
                "expect-attempt",
                "N",
                "invoke --retry: the attempt number to ensure (a replayed retry returns it)",
            ),
            flag(
                "digest",
                "SHA256",
                "invoke: refuse unless the process has this mount or definition digest",
            ),
            flag(
                "result-sha256",
                "SHA256",
                "complete/fail: refuse unless the submitted result has this digest (ADR 0020)",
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
            "complete" => &["outputs", "result", "attempt", "result-sha256", "by"],
            "fail" => &["reason", "attempt", "result-sha256", "by"],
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
                "retry",
                "expect-attempt",
                "by",
            ],
            "invocations" => &["owner-namespace"],
            "repeat" => &[
                "owner",
                "owner-namespace",
                "hook",
                "plan",
                "params",
                "subject",
                "max-rounds",
                "independent",
                "by",
            ],
            "rounds" => &["owner-namespace", "hook"],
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
            "subject",
            "max-rounds",
            "independent",
            "result-sha256",
            "retry",
            "expect-attempt",
        ]
        .iter()
        .find(|k| {
            // A switch is passed as "false" when absent.
            let given = match args.get(**k).map(String::as_str) {
                None => false,
                Some("false") => !matches!(**k, "independent" | "retry"),
                Some(_) => true,
            };
            given && !allowed.contains(k)
        }) {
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
        let required: &[&str] = match op {
            "invoke" => &["owner", "hook"],
            "repeat" => &["owner", "hook", "subject"],
            "rounds" => &["hook"],
            _ => &[],
        };
        {
            for k in required {
                if !args.contains_key(*k) {
                    return Err(Error::InvalidArgs(format!("`run {op}` needs --{k}")));
                }
            }
        }
        let max_rounds = args
            .get("max-rounds")
            .map(|g| {
                g.parse::<u64>().map_err(|_| {
                    Error::InvalidArgs(format!(
                        "--max-rounds must be a positive integer, got {g:?}"
                    ))
                })
            })
            .transpose()?;
        let independent =
            (args.get("independent").map(String::as_str) == Some("true")).then_some(true);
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
                round: None,
                retry: args.get("retry").map(String::as_str) == Some("true"),
                expect_attempt: args
                    .get("expect-attempt")
                    .map(|g| {
                        g.parse::<u64>().map_err(|_| {
                            Error::InvalidArgs(format!(
                                "--expect-attempt must be a positive integer, got {g:?}"
                            ))
                        })
                    })
                    .transpose()?,
            },
            repeat: crate::repeat::RepeatRequest {
                process: target,
                owner: args.get("owner").map_or("", String::as_str),
                owner_namespace: args.get("owner-namespace").map(String::as_str),
                hook: args.get("hook").map_or("", String::as_str),
                plan: args.get("plan").map(String::as_str),
                subject: args.get("subject").map_or("", String::as_str),
                max_rounds,
                independent,
                params: process::json_arg("params", args.get("params"))?,
                by: args.get("by").map(String::as_str),
            },
            outputs: process::json_arg("outputs", args.get("outputs"))?,
            result: process::json_arg("result", args.get("result"))?,
            by: args.get("by").map(String::as_str),
            attempt: args.get("attempt").map(String::as_str),
            reason: args.get("reason").map(String::as_str),
            result_sha256: args.get("result-sha256").map(String::as_str),
        };
        let write = !matches!(op, "ready" | "show" | "invocations" | "caller" | "rounds");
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
    repeat: crate::repeat::RepeatRequest<'a>,
    outputs: Option<Value>,
    result: Option<Value>,
    by: Option<&'a str>,
    attempt: Option<&'a str>,
    reason: Option<&'a str>,
    result_sha256: Option<&'a str>,
}

fn exec<S: CommandStore>(s: &mut S, u: &UserInfo, a: &Call<'_>) -> Result<(Value, String)> {
    match a.op {
        "start" => process::start(s, u, a.target, a.by),
        "ready" => process::ready(s, u, a.target),
        "show" => process::show(s, u, a.target),
        "claim" => process::claim(s, u, a.target, a.by),
        "complete" => process::complete_identified(
            s,
            u,
            a.target,
            a.attempt,
            a.outputs.clone(),
            a.result.clone(),
            a.result_sha256,
            a.by,
        ),
        "fail" => {
            process::fail_identified(s, u, a.target, a.attempt, a.reason, a.result_sha256, a.by)
        }
        "cancel" => process::cancel(s, u, a.target, a.reason, a.by),
        "invoke" => crate::invoke::invoke(s, u, &a.invoke),
        "invocations" => crate::invoke::invocations(s, u, a.target, a.invoke.owner_namespace),
        "caller" => crate::invoke::caller(s, u, a.target),
        "repeat" => crate::repeat::repeat(s, u, &a.repeat),
        "rounds" => crate::repeat::rounds(s, u, a.target, a.repeat.owner_namespace, a.repeat.hook),
        _ => unreachable!("checked by the caller"),
    }
}
