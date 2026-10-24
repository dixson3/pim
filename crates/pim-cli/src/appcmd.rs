//! App verbs as data: the runner for an AppSpec's `[[commands]]`
//! (plan-002 S3, ADR 0012).
//!
//! The verbs available depend on the namespace's binding, which depends on
//! the global options — so those are resolved by an **argv pre-scan**
//! ([`prescan`]: `--k v` and `--k=v`, at any position) before the clap tree
//! is built. A first-pass clap parse is not used because it drops global
//! options that follow an unknown subcommand. When the store cannot be
//! opened or the namespace resolved, the static tree is used (so `--help`
//! works anywhere).
//!
//! A command expands to mutations applied in **one** transactional
//! `Store::apply`. Templates support only `{arg}`, `{actor}` and `{now}`;
//! the only cross-node checks are the closed set `same_kind` and
//! `assignee_set_to_other`.

use std::collections::BTreeMap;
use std::path::Path;

use clap::builder::PossibleValuesParser;
use clap::{Arg, ArgAction, ArgMatches};
use pim_core::appspec::commands::{
    BUILTIN_ACTOR, BUILTIN_NOW, CommandSpec, EdgeTemplate, Segment, parse_template,
};
use pim_core::appspec::{AppSpec, STATUS_PROP};
use pim_core::{ActorId, Error, Journal, Mutation, Node, NodeId, Op, Props, Result, Store};
use serde_json::{Value, json};

use crate::config::{Ctx, UserCtx, UserInfo};
use crate::node::{ListArgs, create_node, list_output, select, status_ops};
use crate::store::{GlobalArgs, OpenMode, actor_for, find_node, with_store};

/// Global options that take a value.
const VALUE_GLOBALS: &[&str] = &["store", "namespace", "app", "replica"];

/// Pre-scan `argv` (without the program name) for the global options and
/// the first subcommand token.
pub fn prescan(argv: &[String]) -> (GlobalArgs, Option<String>) {
    let mut g = GlobalArgs::default();
    let mut sub = None;
    let mut i = 0;
    while i < argv.len() {
        let a = &argv[i];
        if a == "--" {
            break;
        }
        if let Some(rest) = a.strip_prefix("--") {
            let (key, inline) = match rest.split_once('=') {
                Some((k, v)) => (k, Some(v.to_string())),
                None => (rest, None),
            };
            if VALUE_GLOBALS.contains(&key) {
                let value = match inline {
                    Some(v) => Some(v),
                    None => {
                        i += 1;
                        argv.get(i).cloned()
                    }
                };
                match key {
                    "store" => g.store = value,
                    "namespace" => g.namespace = value,
                    "app" => g.app = value,
                    _ => g.replica = value,
                }
            } else if key == "raw" {
                g.raw = true;
            }
        } else if sub.is_none() && !a.starts_with('-') {
            sub = Some(a.clone());
        }
        i += 1;
    }
    (g, sub)
}

/// The resolved spec's commands, if a bound namespace can be resolved now.
/// Never errors: any failure yields the reason instead.
pub fn resolve_commands(global: &GlobalArgs, cwd: &Path) -> std::result::Result<AppSpec, String> {
    let ctx = Ctx::open(global, cwd, OpenMode::Existing).map_err(|e| e.to_string())?;
    let resolved = ctx.resolve(global).map_err(|e| e.to_string())?;
    resolved
        .spec
        .ok_or_else(|| format!("namespace {} is not bound to an app", resolved.ns))
}

/// Build the clap subcommand for one app command. A `builtin` row takes
/// its fixed arguments from the registry, with the row's `defaults`
/// applied; an unknown id (rejected at import) yields `None`.
pub fn clap_command(app: &str, spec: &CommandSpec) -> Option<clap::Command> {
    if let Some(id) = &spec.builtin {
        let b = crate::builtins::lookup(id)?;
        let about = format!(
            "[{app}] {}",
            spec.description.as_deref().unwrap_or(b.about())
        );
        return Some(crate::builtins::clap_command(
            b,
            &spec.name,
            about,
            &spec.defaults,
        ));
    }
    let about = format!(
        "[{app}] {}",
        spec.description.as_deref().unwrap_or("app command")
    );
    let mut cmd = clap::Command::new(spec.name.clone()).about(about);
    for a in &spec.args {
        let mut arg = Arg::new(a.name.clone()).action(ArgAction::Set);
        if a.flag {
            arg = arg.long(a.name.clone());
        }
        let value_name = if a.node {
            "NODE".to_string()
        } else {
            a.name.to_ascii_uppercase()
        };
        arg = arg.value_name(value_name);
        if let Some(h) = &a.help {
            arg = arg.help(h.clone());
        } else if a.node {
            arg = arg.help("node id (full hex or a unique prefix)");
        }
        if !a.choices.is_empty() {
            arg = arg.value_parser(PossibleValuesParser::new(a.choices.clone()));
        }
        if let Some(d) = &a.default {
            arg = arg.default_value(d.clone());
        }
        if a.required && a.default.is_none() {
            arg = arg.required(true);
        }
        cmd = cmd.arg(arg);
    }
    Some(
        cmd.arg(
            Arg::new("by")
                .long("by")
                .value_name("ACTOR")
                .help("Acting actor (default: $PIM_ACTOR, $USER)"),
        ),
    )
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

fn get<J: Journal>(store: &Store<J>, id: &NodeId) -> Result<Node> {
    store
        .get(id)
        .cloned()
        .ok_or_else(|| Error::NotFound(format!("node {}", id.short())))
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
fn plan_edges<J: Journal>(
    store: &Store<J>,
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

/// Run one app command.
pub fn run(
    spec_cmd: &CommandSpec,
    matches: &ArgMatches,
    global: &GlobalArgs,
    cwd: &Path,
) -> Result<(Value, String)> {
    if let Some(id) = &spec_cmd.builtin {
        let b = crate::builtins::lookup(id)
            .ok_or_else(|| Error::InvalidArgs(format!("unknown builtin {id:?}")))?;
        // The data shape is the builtin's own (pinned by builtin_envelope_*).
        return b.run(&crate::builtins::Invocation { global, cwd }, matches);
    }
    if global.raw {
        return Err(Error::InvalidArgs(format!(
            "--raw does not apply to app command {:?}; use the generic verbs",
            spec_cmd.name
        )));
    }
    let mut ctx = UserCtx::open(global, cwd)?;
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
    let actor = actor_for(matches.get_one::<String>("by").map(String::as_str), false);
    let by = Some(ActorId::new(actor.clone()));
    with_store!(&mut ctx.opened, s => -> Result<(Value, String)> {
        let mut vals = BTreeMap::new();
        for a in &spec_cmd.args {
            if let Some(v) = matches.get_one::<String>(&a.name) {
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
            head.insert("node".into(), serde_json::to_value(&node).unwrap_or(Value::Null));
            let human = format!("{}: created {}", spec_cmd.name, crate::node::render_node(&node));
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
                    id.short()
                )));
            }
            let reason = t.reason.as_deref().map(|r| values.subst(r)).transpose()?.flatten();
            let mut muts: Vec<Mutation> = set_ops(&node, &t.set, &values, reason)?
                .into_iter()
                .map(|op| on(id, op, &by))
                .collect();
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
            s.apply(&ns, muts)?;
            let node = get(s, &id)?;
            head.insert("node".into(), serde_json::to_value(&node).unwrap_or(Value::Null));
            let human = format!("{}: {}", spec_cmd.name, crate::node::render_node(&node));
            return Ok((Value::Object(head), human));
        }

        let t = spec_cmd
            .list
            .as_ref()
            .ok_or_else(|| Error::Internal("command has no template".into()))?;
        let filter = ListArgs {
            kind: t.filter.kind.as_deref().map(|k| values.subst(k)).transpose()?.flatten(),
            status: t.filter.status.as_deref().map(|k| values.subst(k)).transpose()?.flatten(),
            labels: labels_of(&values, &t.filter.labels)?,
            open: t.filter.open,
            ..ListArgs::default()
        };
        let nodes = select(s, &ns, &filter);
        let (mut data, human) = list_output(u, &nodes, &t.show);
        if let Value::Object(m) = &mut data {
            m.insert("command".into(), json!(spec_cmd.name));
        }
        Ok((data, human))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn dynamic_help_prescan_finds_globals_anywhere() {
        let (g, sub) = prescan(&argv(
            "--json claim abc --namespace work --store=sqlite:x.db --raw",
        ));
        assert_eq!(sub.as_deref(), Some("claim"));
        assert_eq!(g.namespace.as_deref(), Some("work"));
        assert_eq!(g.store.as_deref(), Some("sqlite:x.db"));
        assert!(g.raw);
        let (g, sub) = prescan(&argv("--app=issue --replica r2 ready"));
        assert_eq!(sub.as_deref(), Some("ready"));
        assert_eq!(g.app.as_deref(), Some("issue"));
        assert_eq!(g.replica.as_deref(), Some("r2"));
        // Nothing after `--` is an option.
        let (g, _) = prescan(&argv("remember -- --namespace x"));
        assert_eq!(g.namespace, None);
        let (_, sub) = prescan(&argv("--help"));
        assert_eq!(sub, None);
    }
}
