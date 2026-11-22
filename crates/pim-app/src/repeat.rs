//! Bounded review and rework: `run repeat` and `run rounds`
//! (ADR 0018).
//!
//! Author: James Dixson (`dixson3`). License: MIT.
//!
//! A **series** is the rounds one owner runs for one hook (plan, owner,
//! hook, generation, ADR 0016). Each **round** is a child invocation of an
//! acyclic round process whose key also holds the round's `iteration`
//! (1, 2, ...), so every round is its own preserved run. The binding pins
//! the round's inputs as `round`: `iteration`, `subject` (the revision under
//! review), `max_rounds`, `independent` and `revised_by` (who submitted the
//! subject). The iteration counter is therefore journal data.
//!
//! **Bound.** `max_rounds` comes from the owner occurrence's element prop
//! `:repeat {:max_rounds N}` (pinned by the parent definition's digest),
//! else from `--max-rounds`. It is pinned by round 1; a later request with
//! another bound is `invocation_drift`. `:repeat {:independent true}` (or
//! the first request's `--independent`) makes every round refuse a claim
//! by its reviser (`reviewer_not_independent`).
//!
//! **Verdict.** A round's verdict is the `verdict` output of its outcome
//! (ADR 0017): `accept` or `revise`. Only a `succeeded` round has one.
//!
//! **Decisions.** `run repeat ... --subject S` reports the latest subject
//! revision and advances the series. Every decision is recorded on the
//! round run as `round_decision` (`decision`, `reason`, `subject`, `by`)
//! in the same command as its effects:
//!
//! * the last round is still running on `S`: it is returned (resume; no
//!   write);
//! * the last round is running on an older subject: the review is stale,
//!   so it is cancelled and decided `continue` (or `exhaust` at the bound);
//! * the last round ended: `accept` when it succeeded with verdict
//!   `accept` on exactly `S`; else `exhaust` at the bound; else `continue`.
//!   A `revise` verdict needs a new subject before the next round
//!   (`revision_required`); an accept of an older subject is stale and
//!   continues;
//! * `continue` starts round `iteration + 1` on `S`;
//! * `accept` and `exhaust` are final: later requests return the series.
//!
//! **Owner.** An occurrence owner must be running while rounds start. On
//! `accept` its attempt completes with outputs `decision`, `subject`,
//! `rounds` and `round_run`; on `exhaust` the attempt is exhausted, so its
//! run settles at its error end (`exception`) or as `exhausted` (ADR 0017).

use pim_core::{CommandStore, Error, GraphRead, Namespace, Node, NodeId, Result};
use serde_json::{Value, json};

use crate::config::{self, UserInfo};
use crate::invoke::{self, INVOCATION_DRIFT, InvokeRequest};
use crate::process::{self, OCCURRENCE_KIND, Outcome, RUN_COMPLETED};

/// Run prop recording a round's decision.
pub const ROUND_DECISION_PROP: &str = "round_decision";
/// Decision: revise and run another round.
pub const CONTINUE: &str = "continue";
/// Decision: the latest subject revision passed.
pub const ACCEPT: &str = "accept";
/// Decision: the bound was reached without an accept.
pub const EXHAUST: &str = "exhaust";
/// Verdict output name.
pub const VERDICT: &str = "verdict";
/// A `revise` verdict needs a new subject first (envelope `conflict`).
pub const REVISION_REQUIRED: &str = "revision_required";
/// An occurrence owner is not running (envelope `conflict`).
pub const OWNER_NOT_RUNNING: &str = "owner_not_running";

/// One `run repeat` request.
#[derive(Clone, Debug, Default)]
pub struct RepeatRequest<'a> {
    /// Round process alias or id.
    pub process: &'a str,
    /// Owner (as for `run invoke`).
    pub owner: &'a str,
    /// Owner namespace (default: the run namespace).
    pub owner_namespace: Option<&'a str>,
    /// Hook name.
    pub hook: &'a str,
    /// Plan instance (default as for `run invoke`).
    pub plan: Option<&'a str>,
    /// The latest subject revision.
    pub subject: &'a str,
    /// Bound when the owner's definition declares none.
    pub max_rounds: Option<u64>,
    /// Require independent reviewers when the owner's definition does not
    /// say.
    pub independent: Option<bool>,
    /// Round parameters (pinned per round).
    pub params: Option<Value>,
    /// Acting actor.
    pub by: Option<&'a str>,
}

fn conflict(code: &str, msg: impl Into<String>) -> Error {
    Error::Conflict(format!("{code}: {}", msg.into()))
}

/// One round of a series.
struct Round {
    node: Node,
    iteration: u64,
    subject: String,
    round: Value,
}

impl Round {
    fn decision(&self) -> Option<&str> {
        self.node
            .props
            .get(ROUND_DECISION_PROP)
            .and_then(|d| d.get("decision"))
            .and_then(Value::as_str)
    }
}

fn rounds_of<R: GraphRead + ?Sized>(
    store: &R,
    owner: &NodeId,
    hook: &str,
    generation: u64,
    plan: Option<&str>,
) -> Result<Vec<Round>> {
    let owner = owner.to_hex();
    let mut out: Vec<Round> = invoke::all_runs(store)?
        .into_iter()
        .filter_map(|n| {
            let b = invoke::binding_of(&n)?;
            let round = b.get("round")?.clone();
            let ok = b.get("owner").and_then(Value::as_str) == Some(owner.as_str())
                && b.get("hook").and_then(Value::as_str) == Some(hook)
                && b.get("generation").and_then(Value::as_u64) == Some(generation)
                && plan.is_none_or(|p| b.get("plan").and_then(Value::as_str) == Some(p));
            ok.then(|| Round {
                iteration: round.get("iteration").and_then(Value::as_u64).unwrap_or(0),
                subject: round
                    .get("subject")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                round,
                node: n,
            })
        })
        .collect();
    out.sort_by_key(|r| (r.iteration, r.node.id));
    Ok(out)
}

/// The owner element's `:repeat` declaration, for an occurrence owner.
fn declared(owner: &Node) -> Option<&Value> {
    (owner.kind == OCCURRENCE_KIND)
        .then(|| {
            owner
                .props
                .get(process::SNAPSHOT_PROP)?
                .get("props")?
                .get("repeat")
        })
        .flatten()
}

fn round_view<R: GraphRead + ?Sized>(store: &R, r: &Round) -> Result<Value> {
    let view = process::load_run_read(store, r.node.id)?;
    let outcome = view.outcome_json();
    let mut reviewers: Vec<String> = view
        .occ
        .iter()
        .flat_map(|o| o.attempts.iter())
        .filter_map(|a| a.node.props.get("actor").and_then(Value::as_str))
        .map(str::to_string)
        .collect();
    reviewers.sort();
    reviewers.dedup();
    Ok(json!({
        "iteration": r.iteration,
        "run": r.node.id.to_hex(),
        "subject": r.subject,
        "revised_by": r.round.get("revised_by"),
        "reviewers": reviewers,
        "outcome": outcome["outcome"],
        "verdict": verdict(&outcome),
        "decision": r.node.props.get(ROUND_DECISION_PROP),
    }))
}

fn verdict(outcome: &Value) -> Option<String> {
    (outcome["outcome"] == process::OUTCOME_SUCCEEDED)
        .then(|| {
            outcome["outputs"][VERDICT]["value"]
                .as_str()
                .map(str::to_string)
        })
        .flatten()
}

fn series_view<R: GraphRead + ?Sized>(
    store: &R,
    owner: &Node,
    hook: &str,
    plan: Option<&str>,
    rounds: &[Round],
) -> Result<Value> {
    let status = match rounds.last().and_then(Round::decision) {
        Some(ACCEPT) => "accepted",
        Some(EXHAUST) => "exhausted",
        _ => "open",
    };
    let list = rounds
        .iter()
        .map(|r| round_view(store, r))
        .collect::<Result<Vec<_>>>()?;
    let first = rounds.first().map(|r| &r.round);
    Ok(json!({
        "owner": owner.id.to_hex(),
        "hook": hook,
        "plan": plan,
        "generation": invoke::generation_of(owner),
        "status": status,
        "max_rounds": first.and_then(|r| r.get("max_rounds")),
        "independent": first.and_then(|r| r.get("independent")),
        "rounds": list,
        "current": rounds.last().map(|r| r.node.id.to_hex()),
    }))
}

/// `run repeat`: report the latest subject revision and advance the series
/// (module docs).
pub fn repeat<S: CommandStore>(
    store: &mut S,
    u: &UserInfo,
    req: &RepeatRequest<'_>,
) -> Result<Outcome> {
    if req.subject.is_empty()
        || req.subject.len() > 256
        || req.subject.chars().any(char::is_control)
    {
        return Err(Error::InvalidArgs(
            "--subject must be 1..256 characters without control characters".into(),
        ));
    }
    let owner_ns = req
        .owner_namespace
        .map_or_else(|| u.resolved.ns.clone(), Namespace::new);
    config::validate_user_ns(owner_ns.as_str())?;
    let owner = invoke::find_owner(store, &owner_ns, req.owner)?;
    invoke::check_owner(&owner)?;
    // One series per plan: resolve the default plan as `run invoke` does,
    // so a series never mixes rounds of different plans.
    let plan = invoke::resolve_plan(store, &owner, req.plan)?;
    let req = &RepeatRequest {
        plan: Some(plan.as_str()),
        ..req.clone()
    };
    let generation = invoke::generation_of(&owner);
    let rounds = rounds_of(store, &owner.id, req.hook, generation, req.plan)?;

    // The bound and independence, pinned by round 1.
    let decl = declared(&owner);
    let decl_max = decl
        .and_then(|d| d.get("max_rounds"))
        .and_then(Value::as_u64);
    let decl_ind = decl
        .and_then(|d| d.get("independent"))
        .and_then(Value::as_bool);
    let pinned_max = rounds
        .first()
        .and_then(|r| r.round.get("max_rounds"))
        .and_then(Value::as_u64);
    let max_rounds = match (decl_max, req.max_rounds) {
        (Some(d), Some(r)) if d != r => {
            return Err(conflict(
                INVOCATION_DRIFT,
                format!("the owner's definition bounds the series at {d} rounds, not {r}"),
            ));
        }
        (Some(d), _) => d,
        (None, Some(r)) => r,
        (None, None) => pinned_max.ok_or_else(|| {
            Error::InvalidArgs(
                "a repeat series needs a bound: declare `:repeat {:max_rounds N}` on the owner task or pass --max-rounds".into(),
            )
        })?,
    };
    if max_rounds == 0 {
        return Err(Error::InvalidArgs("max_rounds must be at least 1".into()));
    }
    if let Some(p) = pinned_max
        && p != max_rounds
    {
        return Err(conflict(
            INVOCATION_DRIFT,
            format!("the series is bound at {p} rounds, not {max_rounds}"),
        ));
    }
    let independent = rounds
        .first()
        .and_then(|r| r.round.get("independent"))
        .and_then(Value::as_bool)
        .or(decl_ind)
        .or(req.independent)
        .unwrap_or(false);
    let actor = u.actor_for(req.by);

    // A decided series is final.
    if rounds.last().and_then(Round::decision).is_some() {
        let mut v = series_view(store, &owner, req.hook, req.plan, &rounds)?;
        v["action"] = json!("decided");
        let human = format!("series {} is {}", req.hook, v["status"]);
        return Ok((v, human));
    }

    let start_round = |store: &mut S, iteration: u64| -> Result<()> {
        if owner.kind == OCCURRENCE_KIND && !owner_running(store, &owner)? {
            return Err(conflict(
                OWNER_NOT_RUNNING,
                format!(
                    "occurrence {} must be claimed (running) while its rounds run",
                    owner.id.to_hex()
                ),
            ));
        }
        let round = json!({
            "iteration": iteration,
            "subject": req.subject,
            "max_rounds": max_rounds,
            "independent": independent,
            "revised_by": actor,
        });
        invoke::invoke(
            store,
            u,
            &InvokeRequest {
                process: req.process,
                owner: &owner.id.to_hex(),
                owner_namespace: Some(owner.ns.as_str()),
                hook: req.hook,
                plan: req.plan,
                generation: Some(generation),
                params: req.params.clone(),
                digest: None,
                by: req.by,
                round: Some(round),
                retry: false,
                expect_attempt: None,
            },
        )?;
        Ok(())
    };

    let Some(last) = rounds.last() else {
        start_round(store, 1)?;
        return finish(store, &owner, req, "started");
    };
    let last_view = process::load_run_read(store, last.node.id)?;
    let running = last_view.status != RUN_COMPLETED;
    if running && last.subject == req.subject {
        let mut v = series_view(store, &owner, req.hook, req.plan, &rounds)?;
        v["action"] = json!("resumed");
        return Ok((v, format!("round {} is in progress", last.iteration)));
    }
    let at_bound = last.iteration >= max_rounds;
    let (decision, reason) = if running {
        process::cancel(
            store,
            u,
            &last.node.id.to_hex(),
            Some(&format!("subject revised to {}", req.subject)),
            req.by,
        )?;
        let why = format!(
            "stale: the subject was revised from {} to {} during the review",
            last.subject, req.subject
        );
        (if at_bound { EXHAUST } else { CONTINUE }, why)
    } else {
        let outcome = last_view.outcome_json();
        let verdict = verdict(&outcome);
        match verdict.as_deref() {
            Some(ACCEPT) if last.subject == req.subject => (
                ACCEPT,
                format!("round {} accepted subject {}", last.iteration, last.subject),
            ),
            _ if at_bound => (
                EXHAUST,
                format!(
                    "round {} of {max_rounds} ended without accepting subject {} (outcome {}, verdict {})",
                    last.iteration,
                    req.subject,
                    outcome["outcome"].as_str().unwrap_or_default(),
                    verdict.as_deref().unwrap_or("none")
                ),
            ),
            Some(ACCEPT) => (
                CONTINUE,
                format!(
                    "stale: round {} accepted subject {}, but the latest is {}",
                    last.iteration, last.subject, req.subject
                ),
            ),
            Some(v) if last.subject == req.subject => {
                return Err(conflict(
                    REVISION_REQUIRED,
                    format!(
                        "round {} returned verdict `{v}` on subject {}; submit a revised subject for the next round",
                        last.iteration, last.subject
                    ),
                ));
            }
            _ => (
                CONTINUE,
                format!(
                    "round {} ended with outcome {} and verdict {}",
                    last.iteration,
                    outcome["outcome"].as_str().unwrap_or_default(),
                    verdict.as_deref().unwrap_or("none")
                ),
            ),
        }
    };
    let record = json!({
        "decision": decision,
        "reason": reason,
        "subject": req.subject,
        "by": actor,
    });
    let ns = last.node.ns.clone();
    let mut m = pim_core::Mutation::on(
        last.node.id,
        pim_core::Op::Set {
            field: ROUND_DECISION_PROP.into(),
            value: record,
        },
    );
    m.by = Some(pim_core::ActorId::new(actor.clone()));
    store.apply(&ns, vec![m])?;

    match decision {
        CONTINUE => start_round(store, last.iteration + 1)?,
        ACCEPT if owner.kind == OCCURRENCE_KIND && owner_running(store, &owner)? => {
            process::complete(
                store,
                u,
                &owner.id.to_hex(),
                None,
                Some(json!({
                    "decision": ACCEPT,
                    "subject": req.subject,
                    "rounds": last.iteration,
                    "round_run": last.node.id.to_hex(),
                })),
                None,
                req.by,
            )?;
        }
        EXHAUST if owner.kind == OCCURRENCE_KIND && owner_running(store, &owner)? => {
            process::exhaust(
                store,
                u,
                &owner.id.to_hex(),
                &format!("review rounds exhausted ({max_rounds}): {reason}"),
                req.by,
            )?;
        }
        _ => {}
    }
    finish(store, &owner, req, decision)
}

fn owner_running<R: GraphRead + ?Sized>(store: &R, owner: &Node) -> Result<bool> {
    Ok(store
        .node(&owner.id)?
        .is_some_and(|n| pim_core::AppSpec::effective_status(&n) == process::RUNNING))
}

fn finish<S: CommandStore>(
    store: &mut S,
    owner: &Node,
    req: &RepeatRequest<'_>,
    action: &str,
) -> Result<Outcome> {
    let generation = invoke::generation_of(owner);
    let rounds = rounds_of(store, &owner.id, req.hook, generation, req.plan)?;
    let mut v = series_view(store, owner, req.hook, req.plan, &rounds)?;
    v["action"] = json!(action);
    let human = format!(
        "series {}: {action}; {} round(s), {}",
        req.hook,
        rounds.len(),
        v["status"].as_str().unwrap_or_default()
    );
    Ok((v, human))
}

/// `run rounds OWNER --hook H [--plan P]`: the series of the owner's
/// current generation in one plan (default resolved as for `run invoke`).
pub fn rounds<R: GraphRead + ?Sized>(
    store: &R,
    u: &UserInfo,
    owner: &str,
    owner_namespace: Option<&str>,
    hook: &str,
    plan: Option<&str>,
) -> Result<Outcome> {
    let ns = owner_namespace.map_or_else(|| u.resolved.ns.clone(), Namespace::new);
    let owner = invoke::find_owner(store, &ns, owner)?;
    let plan = invoke::resolve_plan(store, &owner, plan)?;
    let rounds = rounds_of(
        store,
        &owner.id,
        hook,
        invoke::generation_of(&owner),
        Some(&plan),
    )?;
    let v = series_view(store, &owner, hook, Some(&plan), &rounds)?;
    let human = format!(
        "series {hook}: {} round(s), {}",
        rounds.len(),
        v["status"].as_str().unwrap_or_default()
    );
    Ok((v, human))
}
