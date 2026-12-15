//! App verbs as data: the runner for an AppSpec's `[[commands]]`
//! (plan-002 S3, ADR 0003).
//!
//! The verbs available depend on the namespace's binding; the front end
//! resolves them first ([`resolve_commands`]; the CLI's argv pre-scan and
//! clap tree live in `pim-cli`). Arguments arrive as plain data
//! (`name -> value`) and are validated by [`crate::args::collect_args`].
//!
//! A command expands to mutations applied in **one** transactional
//! `Store::apply`. Templates support only `{arg}`, `{actor}` and `{now}`;
//! the only cross-node checks are the closed set `same_kind` and
//! `assignee_set_to_other`.

use std::collections::BTreeMap;
use std::path::Path;

use pim_core::appspec::commands::{
    BUILTIN_ACTOR, BUILTIN_NOW, CommandSpec, EdgeTemplate, Segment, parse_template,
};
use pim_core::appspec::{AppSpec, STATUS_PROP};
use pim_core::{ActorId, CommandStore, Error, Mutation, Node, NodeId, Op, Props, Result};
use serde_json::{Value, json};

use crate::config::{Ctx, UserInfo};
use crate::context::Context;
use crate::node::{ListArgs, create_node, list_output, status_ops};
use crate::store::{GlobalArgs, NodeIds, OpenMode, actor_for, find_node, with_store};

/// The resolved spec's commands, if a bound namespace can be resolved now.
/// Never errors: any failure yields the reason instead.
pub fn resolve_commands(global: &GlobalArgs, cwd: &Path) -> std::result::Result<AppSpec, String> {
    resolve_commands_typed(global, cwd).map_err(|u| u.reason())
}

/// Why the bound app's commands could not be resolved.
#[derive(Debug)]
pub enum Unresolved {
    /// Opening or reading the store failed (kept typed: a `not_current`
    /// freshness result or a typed command outcome is never re-labelled).
    Store(Error),
    /// The namespace is not bound to an app.
    Unbound(String),
}

impl Unresolved {
    /// Human reason (the wording of [`resolve_commands`]).
    pub fn reason(&self) -> String {
        match self {
            Unresolved::Store(e) => e.to_string(),
            Unresolved::Unbound(m) => m.clone(),
        }
    }

    /// The store error when it is a typed result that a front end must
    /// report as itself: a freshness/outcome result (`not_current`,
    /// `command_rejected`, `authority_outcome_unknown`,
    /// `committed_pending`) or a refusal of the store (`unsupported`,
    /// `duplicate_identity`, `rebuild_required`, `wal_error`, `db_busy`).
    pub fn typed(self) -> Option<Error> {
        match self {
            Unresolved::Store(e)
                if matches!(
                    e,
                    Error::NotCurrent { .. }
                        | Error::CommandOutcome(_)
                        | Error::Unsupported(_)
                        | Error::StoreRefused { .. }
                        | Error::Wal(_)
                        | Error::DbBusy(_)
                        | Error::LockWait { .. }
                ) =>
            {
                Some(e)
            }
            _ => None,
        }
    }
}

/// [`resolve_commands`] keeping the store error typed.
pub fn resolve_commands_typed(
    global: &GlobalArgs,
    cwd: &Path,
) -> std::result::Result<AppSpec, Unresolved> {
    let ctx = Ctx::open(global, cwd, OpenMode::ReadOnly).map_err(Unresolved::Store)?;
    let resolved = ctx.resolve(global).map_err(Unresolved::Store)?;
    resolved.spec.ok_or_else(|| {
        Unresolved::Unbound(format!("namespace {} is not bound to an app", resolved.ns))
    })
}

/// EDN lock mode for a resolved app command. Unknown operations take the writer lock.
pub fn open_mode(cmd: &CommandSpec, args: &BTreeMap<String, String>) -> OpenMode {
    let read = cmd.list.is_some()
        || match cmd.builtin.as_deref() {
            Some("readiness" | "gate.show") => true,
            Some("process") => matches!(
                args.get("op").map(String::as_str),
                Some("ready" | "show" | "invocations" | "caller" | "rounds")
            ),
            _ => false,
        };
    if read {
        OpenMode::ReadOnly
    } else {
        OpenMode::Existing
    }
}

/// The bound spec of the context's namespace, re-resolved now; the reason
/// when there is none (same wording as [`resolve_commands`]).
pub fn bound_spec(cx: &mut Context) -> std::result::Result<AppSpec, String> {
    cx.refresh().map_err(|e| e.to_string())?;
    let resolved = cx.resolve().map_err(|e| e.to_string())?;
    resolved
        .spec
        .ok_or_else(|| format!("namespace {} is not bound to an app", resolved.ns))
}

/// Run the bound app's command `name` (a template or builtin row) with
/// plain-data arguments, failing like the CLI does for a verb the bound app
/// does not expose.
pub fn run_command(
    cx: &mut Context,
    name: &str,
    args: &BTreeMap<String, String>,
    by: Option<&str>,
) -> Result<(Value, String)> {
    cx.transact(|cx| {
        let row = resolve_command(cx, name)?;
        run_in_command(&row, args, by, cx)
    })
}

/// Resolve a command by name in the context's currently bound app.
/// Live callers execute the returned row within the same transaction.
pub fn resolve_command(cx: &mut Context, name: &str) -> Result<CommandSpec> {
    let retired = crate::builtins::retired_verb(name);
    let spec = bound_spec(cx).map_err(|reason| {
        Error::InvalidArgs(
            crate::builtins::no_such_verb(name, retired, Some(&reason)).unwrap_or_default(),
        )
    })?;
    spec.commands
        .into_iter()
        .find(|c| c.name == name && !crate::builtins::GENERIC_VERBS.contains(&c.name.as_str()))
        .ok_or_else(|| {
            Error::InvalidArgs(
                crate::builtins::no_such_verb(name, retired, None)
                    .unwrap_or_else(|| format!("unrecognized subcommand '{name}'")),
            )
        })
}

/// Values of one invocation: argument name → value (given or default).
struct Values {
    vals: BTreeMap<String, String>,
    actor: String,
    now: String,
}

impl Values {
    /// Substitute a template. `None` when it references an optional
    /// argument that was not given (the entry is omitted).
    fn subst(&self, t: &str) -> Result<Option<String>> {
        let mut out = String::new();
        for seg in parse_template(t)? {
            match seg {
                Segment::Lit(l) => out.push_str(&l),
                Segment::Var(v) if v == BUILTIN_ACTOR => out.push_str(&self.actor),
                Segment::Var(v) if v == BUILTIN_NOW => out.push_str(&self.now),
                Segment::Var(v) => match self.vals.get(&v) {
                    Some(x) => out.push_str(x),
                    None => return Ok(None),
                },
            }
        }
        Ok(Some(out))
    }

    fn required(&self, what: &str, t: &str) -> Result<String> {
        self.subst(t)?.ok_or_else(|| {
            Error::InvalidArgs(format!("{what} {t:?} needs an argument that was not given"))
        })
    }

    fn node(&self, t: &str) -> Result<Option<NodeId>> {
        self.subst(t)?.map(|h| NodeId::parse(&h)).transpose()
    }
}

fn props_of(values: &Values, tmpl: &BTreeMap<String, String>) -> Result<Props> {
    let mut p = Props::new();
    for (k, t) in tmpl {
        if let Some(v) = values.subst(t)? {
            p.insert(k.clone(), Value::String(v));
        }
    }
    Ok(p)
}

fn labels_of(values: &Values, tmpl: &[String]) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for t in tmpl {
        if let Some(v) = values.subst(t)? {
            out.push(v);
        }
    }
    Ok(out)
}

fn get<S: CommandStore>(store: &S, id: &NodeId) -> Result<Node> {
    store
        .node(id)?
        .ok_or_else(|| Error::NotFound(format!("node {id}")))
}

fn on(id: NodeId, op: Op, by: &Option<ActorId>) -> Mutation {
    Mutation {
        target: Some(id),
        by: by.clone(),
        op,
    }
}

/// Ops that set `set` on `node` (status via [`status_ops`]).
fn set_ops(
    node: &Node,
    set: &BTreeMap<String, String>,
    values: &Values,
    reason: Option<String>,
) -> Result<Vec<Op>> {
    let mut ops = Vec::new();
    let mut status = None;
    for (k, t) in set {
        let Some(v) = values.subst(t)? else { continue };
        if k == STATUS_PROP {
            status = Some(v);
        } else {
            ops.push(Op::Set {
                field: k.clone(),
                value: Value::String(v),
            });
        }
    }
    if let Some(s) = status {
        ops.extend(status_ops(node, &s, reason));
    }
    Ok(ops)
}

/// An edge template resolved against the current projection.
struct PlannedEdge {
    to: NodeId,
    ty: String,
    props: Props,
    target_ops: Vec<Op>,
}

/// Resolve edge templates from a source of kind `from_kind`: skip `when`
/// edges whose argument is absent, run the `same_kind` check, and compute
/// `then_set_target` ops. Needs only an immutable store, so it can run
/// before the source node exists.
fn plan_edges<S: CommandStore>(
    store: &S,
    from_kind: &str,
    edges: &[EdgeTemplate],
    values: &Values,
) -> Result<Vec<PlannedEdge>> {
    let mut out = Vec::new();
    for e in edges {
        if let Some(w) = &e.when
            && !values.vals.contains_key(w)
        {
            continue;
        }
        let Some(to) = values.node(&e.to)? else {
            continue;
        };
        let target = get(store, &to)?;
        if e.same_kind && target.kind != from_kind {
            return Err(Error::appspec(
                "same_kind",
                format!(
                    "{} edge must connect nodes of the same kind ({from_kind} -> {})",
                    e.ty, target.kind
                ),
            ));
        }
        out.push(PlannedEdge {
            to,
            ty: e.ty.clone(),
            props: props_of(values, &e.props)?,
            target_ops: set_ops(&target, &e.then_set_target, values, None)?,
        });
    }
    Ok(out)
}

/// Mutations for planned edges from `from`.
fn edge_muts(from: NodeId, planned: Vec<PlannedEdge>, by: &Option<ActorId>) -> Vec<Mutation> {
    let mut muts = Vec::new();
    for p in planned {
        let mut m = Mutation::edge_add(from, p.to, p.ty, p.props);
        m.by = by.clone();
        muts.push(m);
        muts.extend(p.target_ops.into_iter().map(|op| on(p.to, op, by)));
    }
    muts
}

/// Run one app command with plain-data arguments (validated and
/// defaulted by [`crate::args::collect_args`]). `by` is the acting actor of
/// a template command; a builtin takes its actor from its own `by`
/// argument, which `by` fills when not given.
/// The node filter of a list-template command.
fn list_filter(spec_cmd: &CommandSpec, values: &Values) -> Result<ListArgs> {
    let t = spec_cmd
        .list
        .as_ref()
        .ok_or_else(|| Error::Internal("command has no template".into()))?;
    Ok(ListArgs {
        kind: t
            .filter
            .kind
            .as_deref()
            .map(|k| values.subst(k))
            .transpose()?
            .flatten(),
        status: t
            .filter
            .status
            .as_deref()
            .map(|k| values.subst(k))
            .transpose()?
            .flatten(),
        labels: labels_of(values, &t.filter.labels)?,
        prop_eq: props_of(values, &t.filter.props)?.into_iter().collect(),
        open: t.filter.open,
        ..ListArgs::default()
    })
}

/// A read-only list-template command (`spec_cmd.list`) over any fallible
/// graph read: the same argument validation, node-argument resolution,
/// filter, order and output as [`run`] gives for that command, without a
/// `Context`. Storage errors propagate (never an empty listing). Create or
/// update templates and builtins are refused (`invalid_args`): they write.
pub fn run_list_read<R: pim_core::GraphRead + ?Sized>(
    store: &R,
    u: &UserInfo,
    spec_cmd: &CommandSpec,
    args: &BTreeMap<String, String>,
) -> Result<(Value, String)> {
    if spec_cmd.builtin.is_some() || spec_cmd.list.is_none() {
        return Err(Error::InvalidArgs(format!(
            "command {:?} is not a read-only list command",
            spec_cmd.name
        )));
    }
    let given = crate::args::collect_args(spec_cmd, args)?;
    let ns = u.resolved.ns.clone();
    let mut vals = BTreeMap::new();
    for a in &spec_cmd.args {
        if let Some(v) = given.get(&a.name) {
            let v = if a.node {
                find_node(store, &ns, v)?.to_hex()
            } else {
                v.clone()
            };
            vals.insert(a.name.clone(), v);
        }
    }
    let values = Values {
        vals,
        actor: actor_for(None, u.actor.as_deref(), false),
        now: pim_core::gate::now_ms().to_string(),
    };
    let nodes = crate::node::select_read(store, &ns, &list_filter(spec_cmd, &values)?)?;
    let refs: Vec<&Node> = nodes.iter().collect();
    let t = spec_cmd.list.as_ref().expect("checked above");
    let (mut data, human) = list_output(u, &refs, &t.show, &NodeIds::new(store)?);
    if let Value::Object(m) = &mut data {
        m.insert("command".into(), json!(spec_cmd.name));
    }
    Ok((data, human))
}

pub fn run(
    spec_cmd: &CommandSpec,
    args: &BTreeMap<String, String>,
    by: Option<&str>,
    cx: &mut Context,
) -> Result<(Value, String)> {
    // One complete command: on a shared (owner-served) store, the
    // command's reads, id predictions and writes must all happen in one
    // owner transaction, or another client could commit in between.
    cx.transact(|cx| run_in_command(spec_cmd, args, by, cx))
}

/// [`run`] inside an already open command transaction.
pub(crate) fn run_in_command(
    spec_cmd: &CommandSpec,
    args: &BTreeMap<String, String>,
    by: Option<&str>,
    cx: &mut Context,
) -> Result<(Value, String)> {
    if let Some(id) = &spec_cmd.builtin {
        let b = crate::builtins::lookup(id)
            .ok_or_else(|| Error::InvalidArgs(format!("unknown builtin {id:?}")))?;
        let mut given = args.clone();
        if let Some(by) = by {
            if !b.args().iter().any(|a| a.name == "by") {
                return Err(Error::InvalidArgs(format!(
                    "builtin {id:?} takes no actor (`by`)"
                )));
            }
            given.entry("by".into()).or_insert_with(|| by.to_string());
        }
        let args = crate::args::collect_args(spec_cmd, &given)?;
        // The data shape is the builtin's own (pinned by builtin_envelope_*).
        return b.run(cx, &args);
    }
    let given = crate::args::collect_args(spec_cmd, args)?;
    if cx.raw {
        return Err(Error::InvalidArgs(format!(
            "--raw does not apply to app command {:?}; use the generic verbs",
            spec_cmd.name
        )));
    }
    let ctx = cx.user()?;
    let u: &UserInfo = &ctx.info;
    // The spec the tree was built from must still be the bound one.
    let bound = u
        .resolved
        .spec
        .as_ref()
        .and_then(|s| s.commands.iter().find(|c| c.name == spec_cmd.name))
        .ok_or_else(|| {
            Error::InvalidArgs(format!(
                "command {:?} is not provided by the app bound to namespace {}",
                spec_cmd.name, u.resolved.ns
            ))
        })?;
    if bound != spec_cmd {
        return Err(Error::Conflict(
            "the namespace binding changed mid-invocation".into(),
        ));
    }
    let ns = u.resolved.ns.clone();
    let actor = actor_for(by, u.actor.as_deref(), false);
    let by = Some(ActorId::new(actor.clone()));
    with_store!(&mut *ctx.opened, s => -> Result<(Value, String)> {
        let mut vals = BTreeMap::new();
        for a in &spec_cmd.args {
            if let Some(v) = given.get(&a.name) {
                let v = if a.node { find_node(s, &ns, v)?.to_hex() } else { v.clone() };
                vals.insert(a.name.clone(), v);
            }
        }
        let values = Values {
            vals,
            actor: actor.clone(),
            now: pim_core::gate::now_ms().to_string(),
        };
        let mut head = u.head();
        head.insert("command".into(), json!(spec_cmd.name));

        if let Some(t) = &spec_cmd.create {
            let kind = values.required("create kind", &t.kind)?;
            let props = props_of(&values, &t.props)?;
            let labels = labels_of(&values, &t.labels)?;
            let planned = plan_edges(s, &kind, &t.edges, &values)?;
            let id = create_node(
                s,
                u,
                &kind,
                props,
                &labels,
                |new_id| Ok(edge_muts(new_id, planned, &by)),
                by.clone(),
            )?;
            let node = get(s, &id)?;
            head.insert("node".into(), crate::node::node_json(&node));
            let human = format!("{}: created {}", spec_cmd.name, crate::node::render_node(&node, &NodeIds::new(s)?));
            return Ok((Value::Object(head), human));
        }

        if let Some(t) = &spec_cmd.update {
            let id = values
                .node(&t.target)?
                .ok_or_else(|| Error::InvalidArgs("update target not given".into()))?;
            let node = get(s, &id)?;
            if t.refuse_if.assignee_set_to_other
                && let Some(Value::String(who)) = node.props.get("assignee")
                && !who.is_empty()
                && who != &actor
            {
                return Err(Error::Conflict(format!(
                    "{} is assigned to {who}, not {actor}",
                    NodeIds::new(s)?.display(&id)
                )));
            }
            if !t.refuse_if.status_not_in.is_empty() {
                let st = AppSpec::effective_status(&node);
                if !t.refuse_if.status_not_in.iter().any(|x| x == st) {
                    return Err(Error::Conflict(format!(
                        "{} is {st}; {} needs status {}",
                        NodeIds::new(s)?.display(&id),
                        spec_cmd.name,
                        t.refuse_if.status_not_in.join(" or ")
                    )));
                }
            }
            if t.refuse_if.blocked
                && let Some(spec) = u.resolved.spec.as_ref()
            {
                let report = pim_core::appspec::readiness::readiness_view_of(spec, &*s, &ns)?;
                if let Some(r) = report.nodes.get(&id).filter(|r| r.blocked) {
                    let ids = NodeIds::new(s)?;
                    let by: Vec<String> = r
                        .blockers
                        .iter()
                        .map(|b| format!("{} via {}", ids.display(&b.node), b.edge_type))
                        .collect();
                    return Err(Error::Conflict(format!(
                        "not_ready: {} is blocked by {}",
                        ids.display(&id),
                        by.join(", ")
                    )));
                }
            }
            let reason = t.reason.as_deref().map(|r| values.subst(r)).transpose()?.flatten();
            let mut muts: Vec<Mutation> = set_ops(&node, &t.set, &values, reason)?
                .into_iter()
                .map(|op| on(id, op, &by))
                .collect();
            // Unset only what is set: no journal entry for an absent prop.
            for k in t.unset.iter().filter(|k| node.props.get(*k).is_some_and(|v| !v.is_null())) {
                muts.push(on(id, Op::Set { field: k.clone(), value: Value::Null }, &by));
            }
            for l in labels_of(&values, &t.add_labels)? {
                muts.push(on(id, Op::LabelAdd { label: l }, &by));
            }
            for l in labels_of(&values, &t.remove_labels)? {
                muts.push(on(id, Op::LabelRemove { label: l }, &by));
            }
            if let Some(c) = &t.comment
                && let Some(body) = values.subst(c)?
            {
                muts.push(on(id, Op::Comment { body }, &by));
            }
            muts.extend(edge_muts(id, plan_edges(s, &node.kind, &t.edges, &values)?, &by));
            if muts.is_empty() {
                return Err(Error::InvalidArgs(format!("{}: nothing to do", spec_cmd.name)));
            }
            crate::process::guarded_apply(s, &ns, muts)?;
            let node = get(s, &id)?;
            head.insert("node".into(), crate::node::node_json(&node));
            let human = format!("{}: {}", spec_cmd.name, crate::node::render_node(&node, &NodeIds::new(s)?));
            return Ok((Value::Object(head), human));
        }

        let filter = list_filter(spec_cmd, &values)?;
        let t = spec_cmd.list.as_ref().expect("list_filter checked the template");
        let owned = crate::node::select_read(s, &ns, &filter)?;
        let nodes: Vec<&pim_core::Node> = owned.iter().collect();
        let (mut data, human) = list_output(u, &nodes, &t.show, &NodeIds::new(s)?);
        if let Value::Object(m) = &mut data {
            m.insert("command".into(), json!(spec_cmd.name));
        }
        Ok((data, human))
    })
}
