//! Completion guards: `pim node guard enable | seal | show` and the close
//! check of every validated write (ADR 0019).
//!
//! Author: James Dixson (`dixson3`). License: MIT.
//!
//! A task or epic of the issue app opts in with the prop
//! [`GUARD_PROP`]` = true`. The guard is about **completion only**: a
//! guarded issue is ready, can be claimed and moves through every other
//! status as before. Closing it requires, in the same command:
//!
//! 1. a **sealed hook set** for its current generation ([`SEALS_PROP`],
//!    written only by `guard seal`; possibly explicitly empty; immutable
//!    for that generation);
//! 2. for every sealed hook, an invocation (ADR 0016) bound to this owner,
//!    that hook and the current generation whose run **satisfies** the
//!    hook: outcome `succeeded` *recorded* on the run (ADR 0017; a legacy
//!    completed run with `recorded: false` does not count) with its output
//!    references present (the contract held). For a repeat series
//!    (ADR 0018) the satisfying round is the one decided `accept`;
//! 3. every child (`parent-child` edge into the issue) closed, counting
//!    children closed by the same batch.
//!
//! **Boundary.** [`check_batch`] runs inside
//! [`crate::process::guarded_apply`], the apply of every validated generic
//! verb and app command (`close`, `node close`, `node update --status`,
//! `doc close`, `doc set`, the Python and Node verbs), before the batch is
//! applied and inside the command's transaction. On LadybugDB that
//! transaction holds the store's writer lock from its first read, so a
//! concurrent close or hook change is either fully before or fully after
//! the check. Raw (`--raw`) writes attach no spec and are outside these
//! guarantees.
//!
//! **Generation.** Any validated transition of a guarded issue from
//! effective-closed to open (`reopen`, `node reopen`, `node update
//! --status`, `node update --set status=...`, `doc set`) increments its
//! `hook_generation` (ADR 0016) in the same batch: earlier successes stay
//! readable but no longer satisfy, and a new seal and new successful
//! invocations are needed.
//!
//! **Guard state** (rule `guard_state_protected`, envelope
//! `appspec_violation`). Validated writes (sets and creates) may not:
//! write [`GUARD_PROP`] on anything but an issue-app task or epic (the
//! prop is ignored on other nodes); set it to anything but `true` on a
//! guarded node; or write `hook_generation` or [`SEALS_PROP`] on any
//! issue-app task or epic, guarded or not.

use std::collections::BTreeSet;

use clap::{Args, Subcommand};
use pim_core::{
    ActorId, AppSpec, CommandStore, Error, GraphRead, Mutation, Namespace, Node, NodeId, Op, Result,
};
use pim_document::profile::is_alias;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::config;
use crate::context::Context;
use crate::invoke::{self, GENERATION_PROP};
use crate::process::{self, OUTCOME_PROP, OUTCOME_SUCCEEDED, RUN_OUTPUTS_PROP};
use crate::repeat::{ACCEPT, ROUND_DECISION_PROP};
use crate::store::{find_node, with_store};

/// Opt-in prop: `true` guards the node's completion.
pub const GUARD_PROP: &str = "completion_guard";
/// Seal history: `[{generation, hooks, by}]`, one entry per generation.
pub const SEALS_PROP: &str = "hook_seals";
/// Message prefix of a refused close (envelope `conflict`).
pub const CLOSE_GUARDED: &str = "close_guarded";
/// A seal already exists for this generation with other hooks (`conflict`).
pub const ALREADY_SEALED: &str = "already_sealed";
/// AppSpec rule of a refused write to guard state.
pub const RULE_GUARD_STATE_PROTECTED: &str = "guard_state_protected";
/// Kinds that may be guarded.
pub const GUARDED_KINDS: &[&str] = &["task", "epic"];
/// Containment edge (child -> parent).
pub const PARENT_CHILD: &str = "parent-child";

const CLOSED: &str = pim_core::model::STATUS_CLOSED;

/// True if `n` is an issue-app task or epic, the only nodes a guard
/// applies to.
pub fn is_guardable(n: &Node) -> bool {
    guardable(&n.kind, &n.props)
}

fn guardable(kind: &str, props: &pim_core::Props) -> bool {
    props.get(config::STAMP_APP).and_then(Value::as_str) == Some("issue")
        && GUARDED_KINDS.contains(&kind)
}

/// True if `n` opted in: an issue-app task or epic whose [`GUARD_PROP`] is
/// `true`. The prop on any other node is ignored.
pub fn is_guarded(n: &Node) -> bool {
    is_guardable(n) && n.props.get(GUARD_PROP).and_then(Value::as_bool) == Some(true)
}

/// The sealed hooks of `n` for `generation`, if sealed.
pub fn seal_for(n: &Node, generation: u64) -> Option<Vec<String>> {
    n.props
        .get(SEALS_PROP)?
        .as_array()?
        .iter()
        .find(|s| s.get("generation").and_then(Value::as_u64) == Some(generation))?
        .get("hooks")?
        .as_array()?
        .iter()
        .map(|h| h.as_str().map(str::to_string))
        .collect()
}

/// The plan sealed for `generation` (ADR 0019): the only plan whose
/// invocations can satisfy this generation's hooks. `None` for an unsealed
/// generation or a seal written before plans were pinned.
pub fn sealed_plan(n: &Node, generation: u64) -> Option<String> {
    n.props
        .get(SEALS_PROP)?
        .as_array()?
        .iter()
        .find(|s| s.get("generation").and_then(Value::as_u64) == Some(generation))?
        .get("plan")?
        .as_str()
        .map(str::to_string)
}

fn closes(node: &Node, op: &Op) -> bool {
    node.status != CLOSED
        && match op {
            Op::Close { .. } => true,
            Op::Set { field, value } => {
                field == pim_core::appspec::STATUS_PROP && value.as_str() == Some(CLOSED)
            }
            _ => false,
        }
}

/// The effective status of `node` after `ops` (in batch order), folded as
/// the journal folds them: `Close`/`Reopen` move the lifecycle status, a
/// `status` prop write moves the app status, and a closed lifecycle wins
/// ([`AppSpec::effective_status`]).
fn effective_after<'a>(node: &Node, ops: impl Iterator<Item = &'a Op>) -> String {
    let mut n = node.clone();
    for op in ops {
        match op {
            Op::Close { .. } => n.status = CLOSED.to_string(),
            Op::Reopen => n.status = pim_core::model::STATUS_OPEN.to_string(),
            Op::Set { field, value } if field == pim_core::appspec::STATUS_PROP => {
                n.props.insert(field.clone(), value.clone());
            }
            _ => {}
        }
    }
    AppSpec::effective_status(&n).to_string()
}

/// The guard-state field `op` writes on a node of `kind` with `props`
/// (`guarded`: the node currently opted in), if the write is refused:
///
/// * [`GUARD_PROP`] on anything but an issue-app task or epic;
/// * [`GUARD_PROP`] set to anything but `true` on a guarded node;
/// * `hook_generation` or [`SEALS_PROP`] on an issue-app task or epic,
///   guarded or not (the generation keys invocations, ADR 0016).
fn protected<'a>(
    kind: &str,
    props: &pim_core::Props,
    guarded: bool,
    field: &'a str,
    value: &Value,
) -> Option<&'a str> {
    let issue_owner = guardable(kind, props);
    if field == GUARD_PROP && (!issue_owner || (guarded && value.as_bool() != Some(true))) {
        return Some(field);
    }
    if issue_owner && (field == GENERATION_PROP || field == SEALS_PROP) {
        return Some(field);
    }
    None
}

fn refuse_guard_state(field: &str, id: &str) -> Error {
    Error::appspec(
        RULE_GUARD_STATE_PROTECTED,
        format!(
            "`{field}` of node {id} is guard state: `{GUARD_PROP}` applies only to issue-app tasks and epics and is set by `node guard enable`; `{GENERATION_PROP}` and `{SEALS_PROP}` are written only by `node guard` and reopen; use --raw to bypass deliberately"
        ),
    )
}

/// The close check and reopen bump of one validated batch (module docs).
/// Returns the batch to apply: `muts`, plus a generation increment for
/// every guarded issue it reopens.
pub fn check_batch<S: CommandStore + ?Sized>(
    store: &S,
    muts: Vec<Mutation>,
) -> Result<Vec<Mutation>> {
    if store.appspec().is_none() {
        // Raw / generic mode: outside the validated guarantees.
        return Ok(muts);
    }
    let mut closing: Vec<Node> = Vec::new();
    let mut reopening: Vec<(Node, Option<ActorId>)> = Vec::new();
    for m in &muts {
        let Some(t) = m.target else {
            // A create: its props may not carry guard state it could not
            // be given by a later write.
            if let Op::Create { kind, props } = &m.op {
                let opted = props.get(GUARD_PROP).and_then(Value::as_bool) == Some(true);
                for (field, value) in props {
                    if let Some(f) = protected(kind, props, opted, field, value) {
                        return Err(refuse_guard_state(f, "being created"));
                    }
                }
            }
            continue;
        };
        let Some(n) = store.node(&t)? else { continue };
        let guarded = is_guarded(&n);
        if let Op::Set { field, value } = &m.op
            && let Some(f) = protected(&n.kind, &n.props, guarded, field, value)
        {
            return Err(refuse_guard_state(f, &n.id.to_hex()));
        }
        if !guarded {
            continue;
        }
        if closes(&n, &m.op) && !closing.iter().any(|c| c.id == n.id) {
            closing.push(n);
        } else if !reopening.iter().any(|(r, _)| r.id == n.id)
            && AppSpec::effective_status(&n) == CLOSED
            && effective_after(
                &n,
                muts.iter()
                    .filter(|x| x.target == Some(n.id))
                    .map(|x| &x.op),
            ) != CLOSED
        {
            // Any validated transition from effective-closed to open
            // (`reopen`, `node reopen`, `--status`, a `status` prop write)
            // starts a new generation.
            reopening.push((n, m.by.clone()));
        }
    }
    let closed_now: BTreeSet<NodeId> = muts
        .iter()
        .filter_map(|m| {
            let t = m.target?;
            matches!(&m.op, Op::Close { .. }).then_some(t)
        })
        .collect();
    let mut problems = Vec::new();
    for n in &closing {
        let st = status(store, n, &closed_now)?;
        if !st.closable {
            problems.push(format!(
                "{} ({}): {}",
                n.id.to_hex(),
                n.props.get("title").and_then(Value::as_str).unwrap_or(""),
                st.problems.join("; ")
            ));
        }
    }
    if !problems.is_empty() {
        return Err(Error::Conflict(format!(
            "{CLOSE_GUARDED}: {}",
            problems.join(" | ")
        )));
    }
    let mut out = muts;
    for (n, by) in reopening {
        let mut m = Mutation::on(
            n.id,
            Op::Set {
                field: GENERATION_PROP.into(),
                value: json!(invoke::generation_of(&n) + 1),
            },
        );
        m.by = by;
        out.push(m);
    }
    Ok(out)
}

/// The guard state of one node.
pub struct GuardStatus {
    /// True when a close would pass.
    pub closable: bool,
    /// Why not.
    pub problems: Vec<String>,
    /// JSON view (`node guard show`).
    pub json: Value,
}

/// Does run `r` satisfy a hook? (recorded `succeeded` with output
/// references) Returns (satisfied, outcome, recorded).
fn evidence<R: GraphRead + ?Sized>(store: &R, r: &Node) -> Result<(bool, String, bool)> {
    let view = process::load_run_read(store, r.id)?;
    let recorded = view
        .run_props
        .get(OUTCOME_PROP)
        .and_then(Value::as_str)
        .is_some();
    let outcome = view.outcome().to_string();
    let refs = view
        .run_props
        .get(RUN_OUTPUTS_PROP)
        .is_some_and(Value::is_object);
    Ok((
        recorded && outcome == OUTCOME_SUCCEEDED && refs,
        outcome,
        recorded,
    ))
}

/// The guard state of node `n`, treating `closed_now` as closed (children
/// closed by the same batch).
pub fn status<R: GraphRead + ?Sized>(
    store: &R,
    n: &Node,
    closed_now: &BTreeSet<NodeId>,
) -> Result<GuardStatus> {
    let generation = invoke::generation_of(n);
    let mut problems = Vec::new();
    let seal = seal_for(n, generation);
    let owner = n.id.to_hex();
    let mut runs: Vec<Node> = invoke::all_runs(store)?
        .into_iter()
        .filter(|r| {
            invoke::binding_of(r)
                .and_then(|b| b.get("owner"))
                .and_then(Value::as_str)
                == Some(owner.as_str())
        })
        .collect();
    // History in invocation order: generation, plan, round, attempt.
    runs.sort_by_key(|r| {
        let b = invoke::binding_of(r).expect("filtered on the binding");
        (
            b.get("generation").and_then(Value::as_u64).unwrap_or(0),
            b.get("plan")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            b.get("round")
                .and_then(|x| x.get("iteration"))
                .and_then(Value::as_u64)
                .unwrap_or(0),
            invoke::attempt_of(b),
            r.id,
        )
    });
    let mut hooks = Vec::new();
    match &seal {
        None => problems.push(format!(
            "no sealed hook set for generation {generation} (run `node guard seal`)"
        )),
        Some(list) => {
            let plan = sealed_plan(n, generation);
            for h in list {
                // Every run of this hook (history), and the deciding one:
                // the latest invocation attempt (or latest round) of the
                // sealed plan in this generation.
                let mut views = Vec::new();
                let mut older = 0usize;
                let mut latest: Option<((u64, u64), &Node)> = None;
                for r in &runs {
                    let b = invoke::binding_of(r).expect("filtered on the binding");
                    if b.get("hook").and_then(Value::as_str) != Some(h.as_str()) {
                        continue;
                    }
                    let g = b.get("generation").and_then(Value::as_u64).unwrap_or(0);
                    let p = b.get("plan").and_then(Value::as_str);
                    if g != generation {
                        older += 1;
                    } else if plan.is_some() && p == plan.as_deref() {
                        let order = (
                            b.get("round")
                                .and_then(|x| x.get("iteration"))
                                .and_then(Value::as_u64)
                                .unwrap_or(0),
                            invoke::attempt_of(b),
                        );
                        if latest.is_none_or(|(o, _)| order > o) {
                            latest = Some((order, r));
                        }
                    }
                }
                let mut state = if plan.is_none() {
                    "unpinned"
                } else if older > 0 {
                    "stale"
                } else {
                    "missing"
                };
                let decider = latest.map(|(_, r)| r.id);
                for r in &runs {
                    let b = invoke::binding_of(r).expect("filtered on the binding");
                    if b.get("hook").and_then(Value::as_str) != Some(h.as_str()) {
                        continue;
                    }
                    let (ok, outcome, recorded) = evidence(store, r)?;
                    let round = b.get("round").is_some();
                    let decision = r
                        .props
                        .get(ROUND_DECISION_PROP)
                        .and_then(|d| d.get("decision"))
                        .and_then(Value::as_str);
                    let deciding = Some(r.id) == decider;
                    let counts = ok && (!round || decision == Some(ACCEPT));
                    if deciding {
                        let terminal = process::TERMINAL_OUTCOMES.contains(&outcome.as_str());
                        state = if counts {
                            "satisfied"
                        } else if (terminal && !ok && !round)
                            || decision == Some(crate::repeat::EXHAUST)
                        {
                            "failed"
                        } else {
                            "pending"
                        };
                    }
                    views.push(json!({
                        "run": r.id.to_hex(),
                        "plan": b.get("plan"),
                        "generation": b.get("generation"),
                        "attempt": invoke::attempt_of(b),
                        "outcome": outcome,
                        "recorded": recorded,
                        "round": b.get("round").and_then(|x| x.get("iteration")),
                        "round_decision": decision,
                        "deciding": deciding,
                        "satisfies": deciding && counts,
                    }));
                }
                if state != "satisfied" {
                    problems.push(format!("hook `{h}` is {state} for generation {generation}"));
                }
                hooks.push(json!({"hook": h, "status": state, "plan": plan, "runs": views}));
            }
        }
    }
    let mut children = Vec::new();
    for e in store
        .incoming(&n.id)?
        .into_iter()
        .filter(|e| e.ty == PARENT_CHILD)
    {
        let Some(c) = store.node(&e.from)?.filter(|c| !c.tombstoned) else {
            continue;
        };
        let closed = c.status == CLOSED || closed_now.contains(&c.id);
        if !closed {
            problems.push(format!(
                "child {} is {}",
                c.id.to_hex(),
                AppSpec::effective_status(&c)
            ));
        }
        children.push(json!({"id": c.id.to_hex(), "kind": c.kind, "closed": closed}));
    }
    let closable = problems.is_empty();
    let json = json!({
        "node": n.id.to_hex(),
        "guarded": is_guarded(n),
        "generation": generation,
        "status": AppSpec::effective_status(n),
        "sealed": seal.is_some(),
        "hooks_sealed": seal,
        "plan": sealed_plan(n, generation),
        "seals": n.props.get(SEALS_PROP).cloned().unwrap_or(json!([])),
        "hooks": hooks,
        "children": children,
        "closable": closable,
        "problems": problems,
    });
    Ok(GuardStatus {
        closable,
        problems,
        json,
    })
}

/// `pim node guard` arguments.
#[derive(Debug, Args)]
pub struct GuardArgs {
    #[command(subcommand)]
    pub command: GuardCommand,
}

/// `pim node guard` subcommands.
#[derive(Debug, Subcommand, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuardCommand {
    /// Guard the completion of a task or epic (opt-in; cannot be undone by
    /// validated writes).
    Enable(GuardTarget),
    /// Seal the hook set of the node's current generation (once).
    Seal(SealArgs),
    /// The guard state: generation, seal, hooks and children.
    Show(GuardShowArgs),
}

/// A guarded node.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuardTarget {
    /// Node id, prefix or alias.
    pub id: String,
    /// Acting actor.
    #[arg(long)]
    #[serde(default)]
    pub by: Option<String>,
}

/// `pim node guard show` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuardShowArgs {
    /// Node id, prefix or alias.
    pub id: String,
}

/// `pim node guard seal` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SealArgs {
    /// Node id, prefix or alias.
    pub id: String,
    /// A required hook (repeatable).
    #[arg(long = "hook", value_name = "HOOK")]
    #[serde(default, rename = "hook")]
    pub hooks: Vec<String>,
    /// Seal an explicitly empty hook set.
    #[arg(long, conflicts_with = "hooks")]
    #[serde(default)]
    pub none: bool,
    /// The plan whose invocations satisfy the hooks (default: the owner's
    /// mount name; required otherwise).
    #[arg(long)]
    #[serde(default)]
    pub plan: Option<String>,
    /// Acting actor.
    #[arg(long)]
    #[serde(default)]
    pub by: Option<String>,
}

fn find<R: GraphRead + ?Sized>(store: &R, ns: &Namespace, target: &str) -> Result<Node> {
    let label = format!("{}{target}", pim_document::profile::ALIAS_LABEL_PREFIX);
    let hits: Vec<NodeId> = store
        .nodes_in(ns)?
        .into_iter()
        .filter(|n| !n.tombstoned && n.labels.contains(&label))
        .map(|n| n.id)
        .collect();
    let id = match hits.as_slice() {
        [one] => *one,
        [] => find_node(store, ns, target)?,
        _ => {
            return Err(Error::InvalidArgs(format!("alias `{target}` is ambiguous")));
        }
    };
    store
        .node(&id)?
        .filter(|n| !n.tombstoned)
        .ok_or_else(|| Error::NotFound(format!("node {target}")))
}

/// Run `pim node guard` against an open [`Context`], as one command.
pub fn run_in(command: &GuardCommand, cx: &mut Context) -> Result<(Value, String)> {
    cx.transact(|cx| {
        let ctx = cx.user()?;
        let u = &ctx.info;
        let ns = u.resolved.ns.clone();
        with_store!(&mut *ctx.opened, s => -> Result<(Value, String)> {
            match command {
                GuardCommand::Show(a) => {
                    let n = find(s, &ns, &a.id)?;
                    let st = status(s, &n, &BTreeSet::new())?;
                    let human = format!(
                        "{} guarded={} generation={} sealed={} closable={}{}",
                        n.id.to_hex(),
                        is_guarded(&n),
                        invoke::generation_of(&n),
                        st.json["sealed"],
                        st.closable,
                        if st.problems.is_empty() { String::new() } else { format!(": {}", st.problems.join("; ")) }
                    );
                    Ok((st.json, human))
                }
                GuardCommand::Enable(a) => {
                    let n = find(s, &ns, &a.id)?;
                    check_guardable(&n)?;
                    if !is_guarded(&n) {
                        let mut m = Mutation::on(n.id, Op::Set { field: GUARD_PROP.into(), value: json!(true) });
                        m.by = Some(ActorId::new(u.actor_for(a.by.as_deref())));
                        s.apply(&ns, vec![m])?;
                    }
                    let n = find(s, &ns, &n.id.to_hex())?;
                    let st = status(s, &n, &BTreeSet::new())?;
                    Ok((st.json, format!("guarded {}", n.id.to_hex())))
                }
                GuardCommand::Seal(a) => {
                    let n = find(s, &ns, &a.id)?;
                    if !is_guarded(&n) {
                        return Err(Error::InvalidArgs(format!(
                            "node {} is not guarded (run `node guard enable` first)",
                            n.id.to_hex()
                        )));
                    }
                    if a.hooks.is_empty() && !a.none {
                        return Err(Error::InvalidArgs(
                            "name the required hooks with --hook, or seal an empty set with --none".into(),
                        ));
                    }
                    if let Some(h) = a.hooks.iter().find(|h| !is_alias(h)) {
                        return Err(Error::InvalidArgs(format!("hook {h:?} is not a valid hook name")));
                    }
                    if n.status == CLOSED {
                        return Err(Error::Conflict(format!(
                            "{ALREADY_SEALED}: node {} is closed; reopen it to start a new generation",
                            n.id.to_hex()
                        )));
                    }
                    let hooks: Vec<String> = a.hooks.iter().cloned().collect::<BTreeSet<_>>().into_iter().collect();
                    let generation = invoke::generation_of(&n);
                    let plan = match a.plan.clone().or_else(|| invoke::mount_of(&n).map(|m| m.0)) {
                        Some(p) if !p.is_empty() && p.len() <= 128 && !p.chars().any(char::is_control) => p,
                        Some(p) => return Err(Error::InvalidArgs(format!("invalid plan {p:?}"))),
                        None => {
                            return Err(Error::InvalidArgs(format!(
                                "node {} is not mounted; name its plan with --plan",
                                n.id.to_hex()
                            )));
                        }
                    };
                    match seal_for(&n, generation) {
                        Some(existing)
                            if existing == hooks
                                && sealed_plan(&n, generation).as_deref() == Some(plan.as_str()) => {}
                        Some(existing) => {
                            return Err(Error::Conflict(format!(
                                "{ALREADY_SEALED}: generation {generation} of {} is sealed with [{}] for plan {}",
                                n.id.to_hex(),
                                existing.join(", "),
                                sealed_plan(&n, generation).unwrap_or_else(|| "(none)".into())
                            )));
                        }
                        None => {
                            let actor = u.actor_for(a.by.as_deref());
                            let mut seals = n.props.get(SEALS_PROP).and_then(Value::as_array).cloned().unwrap_or_default();
                            seals.push(json!({"generation": generation, "hooks": hooks, "plan": plan, "by": actor}));
                            let mut m = Mutation::on(n.id, Op::Set { field: SEALS_PROP.into(), value: json!(seals) });
                            m.by = Some(ActorId::new(actor));
                            s.apply(&ns, vec![m])?;
                        }
                    }
                    let n = find(s, &ns, &n.id.to_hex())?;
                    let st = status(s, &n, &BTreeSet::new())?;
                    Ok((st.json, format!("sealed generation {generation} of {} for plan {plan}: [{}]", n.id.to_hex(), hooks.join(", "))))
                }
            }
        })
    })
}

fn check_guardable(n: &Node) -> Result<()> {
    let issue = n.props.get(config::STAMP_APP).and_then(Value::as_str) == Some("issue");
    if issue && GUARDED_KINDS.contains(&n.kind.as_str()) {
        Ok(())
    } else {
        Err(Error::InvalidArgs(format!(
            "node {} is a `{}` node; only issue-app tasks and epics can be guarded",
            n.id.to_hex(),
            n.kind
        )))
    }
}
