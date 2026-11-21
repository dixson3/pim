//! Real library adapter: loads a validated logical fixture through
//! `pim-app` (Context, generic verbs, app commands) into a scratch store,
//! and observes actual projections, journals, readiness and bindings.
//!
//! New entity ids are taken from the journal tail (truth), never from verb
//! output. Readiness comes from `pim_core::appspec::readiness::readiness`
//! over the bound spec resolved from `_config`. No semantics are
//! re-implemented here.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use pim_app::config;
use pim_app::store::{GlobalArgs, OpenMode, with_journal_store};
use pim_app::{Context, StoreLocator, from_value};
use pim_core::appspec::readiness::readiness;
use pim_core::ids::{EdgeId, Namespace, NodeId, RefId, ReplicaId};
use pim_core::{Iota, Journal, Op, Props, Store};
use serde_json::{Value, json};

use crate::fixture::{Fixture, Query, Step};
use crate::scratch::Scratch;

/// Harness/infrastructure failure (never a semantic result).
/// (No `Display` impl on purpose: it would collide with the blanket
/// `From<E: Display>` below; read `.0`.)
#[derive(Debug, Clone)]
pub struct SetupError(pub String);

impl<E: std::fmt::Display> From<E> for SetupError {
    fn from(e: E) -> Self {
        SetupError(e.to_string())
    }
}

/// Label → id maps, recorded per load (logical-label identity mode).
#[derive(Clone, Debug, Default, serde::Serialize, PartialEq, Eq)]
pub struct Labels {
    pub nodes: BTreeMap<String, String>,
    pub edges: BTreeMap<String, String>,
    pub refs: BTreeMap<String, String>,
}

impl Labels {
    fn resolve(&self, l: &str) -> Option<&String> {
        self.nodes
            .get(l)
            .or_else(|| self.edges.get(l))
            .or_else(|| self.refs.get(l))
    }

    /// The label of an id, else `#<12-hex>`.
    pub fn name_of(&self, hex: &str) -> String {
        for m in [&self.nodes, &self.edges, &self.refs] {
            if let Some((k, _)) = m.iter().find(|(_, v)| v.as_str() == hex) {
                return k.clone();
            }
        }
        format!("#{}", &hex[..hex.len().min(12)])
    }

    pub fn from_value(v: &Value) -> Result<Labels, SetupError> {
        serde_json::from_value::<BTreeMap<String, BTreeMap<String, String>>>(v.clone())
            .map(|mut m| Labels {
                nodes: m.remove("nodes").unwrap_or_default(),
                edges: m.remove("edges").unwrap_or_default(),
                refs: m.remove("refs").unwrap_or_default(),
            })
            .map_err(SetupError::from)
    }
}

/// Replace whole-string `$label` values with hex ids.
pub fn subst(v: &Value, labels: &Labels) -> Result<Value, String> {
    Ok(match v {
        Value::String(s) => match s.strip_prefix('$') {
            Some(l) => Value::String(
                labels
                    .resolve(l)
                    .cloned()
                    .ok_or_else(|| format!("unresolved label ${l}"))?,
            ),
            None => v.clone(),
        },
        Value::Array(a) => Value::Array(
            a.iter()
                .map(|x| subst(x, labels))
                .collect::<Result<_, _>>()?,
        ),
        Value::Object(m) => Value::Object(
            m.iter()
                .map(|(k, x)| subst(x, labels).map(|y| (k.clone(), y)))
                .collect::<Result<_, _>>()?,
        ),
        _ => v.clone(),
    })
}

pub fn locator(uri: &str, fx: &Fixture) -> StoreLocator {
    StoreLocator {
        store: Some(uri.to_string()),
        namespace: None,
        app: None,
        replica: Some(fx.replica.clone()),
        raw: false,
        actor: Some(fx.actor.clone()),
        owner: None,
    }
}

/// Every iota of every namespace.
pub fn all_iotas<J: Journal>(s: &Store<J>) -> Result<Vec<Iota>, SetupError> {
    let mut out = Vec::new();
    for ns in s.journal().namespaces()? {
        out.extend(s.journal().replay(&ns)?);
    }
    Ok(out)
}

fn stamp_key(i: &Iota) -> (String, u64, String) {
    (i.ns.to_string(), i.lamport, i.replica.to_string())
}

/// Import the shipped spec and bind each declared namespace (real `_config`
/// API, the same one `pim app import` / `pim app bind` use).
pub fn bind_apps(ctx: &mut Context, fx: &Fixture) -> Result<BTreeMap<String, String>, SetupError> {
    let mut digests = BTreeMap::new();
    for n in &fx.namespaces {
        let Some(app) = &n.app else { continue };
        let text = pim_app::init::shipped(app)
            .ok_or_else(|| SetupError(format!("no shipped app {app}")))?;
        ctx.enter_config()?;
        let actor = fx.actor.as_str();
        with_journal_store!(ctx.opened(), s => -> Result<(), SetupError> {
            let imp = config::import_spec(s, text, None, Some(actor))?;
            config::bind(s, &n.name, imp.node, Some(actor))?;
            Ok(())
        })?;
        digests.insert(app.clone(), config::spec_hash(text));
    }
    Ok(digests)
}

/// Outcome of one step.
#[derive(Clone, Debug)]
pub struct StepOutcome {
    pub value: Value,
    pub met: bool,
}

/// Run a generic verb exactly as the binding facade maps it.
pub fn verb(ctx: &mut Context, name: &str, args: Value) -> pim_core::Result<Value> {
    use pim_app::dag::{EdgeCommand, LabelCommand};
    use pim_app::node::NodeCommand;
    use pim_app::ref_cmd::RefCommand;
    use pim_app::{dag, node, ref_cmd};
    let (data, _) = match name {
        "node_create" => node::run_in(&NodeCommand::Create(from_value(args)?), ctx),
        "node_show" => node::run_in(&NodeCommand::Show(from_value(args)?), ctx),
        "node_update" => node::run_in(&NodeCommand::Update(from_value(args)?), ctx),
        "node_close" => node::run_in(&NodeCommand::Close(from_value(args)?), ctx),
        "node_reopen" => node::run_in(&NodeCommand::Reopen(from_value(args)?), ctx),
        "node_rm" => node::run_in(&NodeCommand::Rm(from_value(args)?), ctx),
        "node_list" => node::run_in(&NodeCommand::List(from_value(args)?), ctx),
        "edge_add" => dag::run_edge_in(&EdgeCommand::Add(from_value(args)?), ctx),
        "edge_rm" => dag::run_edge_in(&EdgeCommand::Rm(from_value(args)?), ctx),
        "edge_list" => dag::run_edge_in(&EdgeCommand::List(from_value(args)?), ctx),
        "label_add" => dag::run_label_in(&LabelCommand::Add(from_value(args)?), ctx),
        "label_rm" => dag::run_label_in(&LabelCommand::Rm(from_value(args)?), ctx),
        "comment" => dag::run_comment_in(&from_value(args)?, ctx),
        "ref_add" => ref_cmd::run_in(&RefCommand::Add(from_value(args)?), ctx),
        "ref_rm" => ref_cmd::run_in(&RefCommand::Rm(from_value(args)?), ctx),
        other => Err(pim_core::Error::InvalidArgs(format!(
            "verb {other:?} not supported by the harness"
        ))),
    }?;
    Ok(data)
}

/// Execute one step against `ctx`, recording its outcome and the journal
/// delta, and assigning labels from newly appended iotas.
pub fn run_step(
    ctx: &mut Context,
    fx: &Fixture,
    step: &Step,
    labels: &mut Labels,
    env: &Env<'_>,
) -> Result<StepOutcome, SetupError> {
    let Some(common) = step.common() else {
        return Ok(StepOutcome {
            value: json!({"ok": true}),
            met: true,
        });
    };
    let before: BTreeSet<_> = with_journal_store!(&ctx.handle.opened, s => all_iotas(s))?
        .iter()
        .map(stamp_key)
        .collect();
    ctx.locator.namespace = Some(common.ns.clone());
    let by = common.by.clone().unwrap_or_else(|| fx.actor.clone());
    let mut result = Value::Null;
    let outcome: Result<(), String> = (|| match step {
        Step::Verb {
            verb: name, args, ..
        } => {
            let args = subst(args, labels)?;
            verb(ctx, name, args).map(|_| ()).map_err(code_of)
        }
        Step::Command { name, args, .. } => {
            let mut a = BTreeMap::new();
            for (k, v) in args {
                let s = subst(&Value::String(v.clone()), labels)?;
                a.insert(k.clone(), s.as_str().unwrap_or_default().to_string());
            }
            pim_app::appcmd::run_command(ctx, name, &a, Some(&by))
                .map(|_| ())
                .map_err(code_of)
        }
        Step::CreateGate {
            title, approver, ..
        } => {
            use pim_core::gate::{Condition, GateSpec, create_gate};
            let props = Props::from([("title".to_string(), json!(title))]);
            let m = create_gate(
                &GateSpec::single(Condition::approver(approver.as_str())),
                props,
            )
            .map_err(code_of)?
            .by(by.as_str());
            let uctx = ctx.user().map_err(code_of)?;
            let ns = uctx.info.resolved.ns.clone();
            with_journal_store!(&mut *uctx.opened, s => s.apply(&ns, vec![m.clone()]))
                .map(|_| ())
                .map_err(code_of)
        }
        Step::Read { query, .. } => {
            result = run_query(ctx, query, labels, env).map_err(|e| format!("setup:{}", e.0))?;
            Ok(())
        }
        Step::Checkpoint { .. } | Step::SnapshotPoint { .. } => Ok(()),
    })();
    if let Err(e) = &outcome
        && let Some(msg) = e.strip_prefix("setup:")
    {
        return Err(SetupError(msg.to_string()));
    }
    let after = with_journal_store!(&ctx.handle.opened, s => all_iotas(s))?;
    let new: Vec<&Iota> = after
        .iter()
        .filter(|i| !before.contains(&stamp_key(i)))
        .collect();
    if outcome.is_ok() {
        assign(
            &common.label,
            &new,
            labels,
            |i| match &i.op {
                Op::Create { .. } => Some(i.target.to_hex()),
                _ => None,
            },
            "node",
        )?;
        assign(
            &common.edge_label,
            &new,
            labels,
            |i| match &i.op {
                Op::EdgeAdd(e) => Some(e.id.to_hex()),
                _ => None,
            },
            "edge",
        )?;
        assign(
            &common.ref_label,
            &new,
            labels,
            |i| match &i.op {
                Op::RefAdd(r) => Some(r.id.to_hex()),
                _ => None,
            },
            "ref",
        )?;
    }
    let error = outcome.as_ref().err().cloned();
    let met = error == common.expect.error && (error.is_none() || new.is_empty());
    Ok(StepOutcome {
        value: json!({
            "ok": error.is_none(),
            "error": error,
            "journal_delta": new.len(),
            "expected_error": common.expect.error,
            "expectation_met": met,
            "result": result,
        }),
        met,
    })
}

fn assign(
    label: &Option<String>,
    new: &[&Iota],
    labels: &mut Labels,
    pick: impl Fn(&Iota) -> Option<String>,
    kind: &str,
) -> Result<(), SetupError> {
    let Some(l) = label else { return Ok(()) };
    let id = new
        .iter()
        .find_map(|i| pick(i))
        .ok_or_else(|| SetupError(format!("step meant to create {kind} ${l} appended none")))?;
    let map = match kind {
        "node" => &mut labels.nodes,
        "edge" => &mut labels.edges,
        _ => &mut labels.refs,
    };
    map.insert(l.clone(), id);
    Ok(())
}

fn code_of(e: pim_core::Error) -> String {
    e.code().to_string()
}

/// What a query needs beyond the context.
pub struct Env<'a> {
    pub scratch: &'a Scratch,
    pub backend: &'a str,
}

/// Run a read-only query and normalize it to labels.
pub fn run_query(
    ctx: &mut Context,
    q: &Query,
    labels: &Labels,
    env: &Env<'_>,
) -> Result<Value, SetupError> {
    match q {
        Query::Command {
            ns,
            command,
            args,
            extract,
            ..
        } => {
            ctx.locator.namespace = Some(ns.clone());
            let mut a = BTreeMap::new();
            for (k, v) in args {
                let s = subst(&Value::String(v.clone()), labels).map_err(SetupError)?;
                a.insert(k.clone(), s.as_str().unwrap_or_default().to_string());
            }
            match pim_app::appcmd::run_command(ctx, command, &a, None) {
                Err(e) => Ok(json!({"error": e.code()})),
                Ok((data, _)) => {
                    let mut out = serde_json::Map::new();
                    for key in extract {
                        let mut names: Vec<String> = data[key.as_str()]
                            .as_array()
                            .map(|a| {
                                a.iter()
                                    .filter_map(|n| n["id"].as_str())
                                    .map(|h| labels.name_of(h))
                                    .collect()
                            })
                            .unwrap_or_default();
                        names.sort();
                        out.insert(key.clone(), json!(names));
                    }
                    Ok(Value::Object(out))
                }
            }
        }
        Query::Show { ns, node, .. } => {
            ctx.locator.namespace = Some(ns.clone());
            let id = subst(&Value::String(node.clone()), labels).map_err(SetupError)?;
            match verb(ctx, "node_show", json!({"id": id})) {
                Err(e) => Ok(json!({"error": e.code()})),
                Ok(data) => {
                    let n = &data["node"];
                    Ok(json!({
                        "found": true,
                        "id": n["id"],
                        "status": n["status"],
                        "effective_status": n["effective_status"],
                        "text": n["props"]["text"],
                    }))
                }
            }
        }
        Query::SubsetReadiness { ns, copy, .. } => {
            let iotas = with_journal_store!(&ctx.handle.opened, s => all_iotas(s))?;
            let view = with_journal_store!(&ctx.handle.opened, s => config::fold(s))?;
            let spec =
                resolve_spec(&view, ns)?.ok_or_else(|| SetupError(format!("{ns} is not bound")))?;
            let dir = env.scratch.fresh_dir("subset")?;
            let picked: Vec<Iota> = iotas
                .into_iter()
                .filter(|i| copy.iter().any(|c| c == i.ns.as_str()))
                .collect();
            let r = match env.backend {
                "sqlite" => {
                    let mut j = crate::legacy_sqlite::SqliteJournal::open(dir.join("subset.db"))?;
                    append_grouped(&mut j, &picked)?;
                    readiness_labels(
                        &Store::open(j, ReplicaId::new("subset"))?,
                        &spec,
                        ns,
                        labels,
                    )?
                }
                _ => {
                    let mut j = pim_git::GitJournal::init_bare(dir.join("subset.git"))?;
                    append_grouped(&mut j, &picked)?;
                    readiness_labels(
                        &Store::open(j, ReplicaId::new("subset"))?,
                        &spec,
                        ns,
                        labels,
                    )?
                }
            };
            Ok(r)
        }
    }
}

/// Append exact iotas to `j`, one append per contiguous namespace run.
pub fn append_grouped<J: Journal>(j: &mut J, iotas: &[Iota]) -> Result<(), SetupError> {
    let mut i = 0;
    while i < iotas.len() {
        let ns = iotas[i].ns.clone();
        let mut k = i;
        while k < iotas.len() && iotas[k].ns == ns {
            k += 1;
        }
        j.append(&ns, &iotas[i..k])?;
        i = k;
    }
    Ok(())
}

pub fn resolve_spec(
    view: &config::ConfigView,
    ns: &str,
) -> Result<Option<pim_core::AppSpec>, SetupError> {
    let g = GlobalArgs {
        namespace: Some(ns.to_string()),
        ..GlobalArgs::default()
    };
    Ok(config::resolve(view, &g, None)?.spec)
}

fn readiness_labels<J: Journal>(
    s: &Store<J>,
    spec: &pim_core::AppSpec,
    ns: &str,
    labels: &Labels,
) -> pim_core::Result<Value> {
    let r = readiness(spec, s, &Namespace::new(ns))?;
    let names = |ids: Vec<NodeId>| {
        let mut v: Vec<String> = ids.iter().map(|i| labels.name_of(&i.to_hex())).collect();
        v.sort();
        v
    };
    Ok(json!({
        "ready": names(r.ready_ids()),
        "blocked": names(r.blocked_ids()),
        "cycles": names(r.cycles.iter().copied().collect()),
    }))
}

/// Normalized observation of a store. Declared normalization: wall-clock
/// fields (`created_at`, `closed_at`, comment `at`) are omitted; every id,
/// multiplicity, lineage edge, ref, comment actor and tombstone is kept.
pub fn observe<J: Journal>(
    s: &Store<J>,
    fx: &Fixture,
    labels: &Labels,
) -> Result<Value, SetupError> {
    let proj = s.projection();
    let fixture_ns: BTreeSet<&str> = fx.namespaces.iter().map(|n| n.name.as_str()).collect();
    let mut nodes = serde_json::Map::new();
    for (label, hex) in &labels.nodes {
        let id = NodeId::parse(hex)?;
        let v = match proj.get(&id) {
            None => Value::Null,
            Some(n) => {
                let edges_out: Vec<Value> = n
                    .edges_out
                    .iter()
                    .map(|e| {
                        json!({
                            "id": e.id.to_hex(),
                            "label": labels.edges.iter().find(|(_, v)| **v == e.id.to_hex()).map(|(k, _)| k.clone()),
                            "type": e.ty,
                            "to": labels.name_of(&e.to.to_hex()),
                            "to_present": proj.get(&e.to).is_some(),
                            "props": e.props,
                        })
                    })
                    .collect();
                let mut edges_in: Vec<Value> = proj
                    .edges_in(&id)
                    .map(|e| json!({"id": e.id.to_hex(), "type": e.ty, "from": labels.name_of(&e.from.to_hex())}))
                    .collect();
                edges_in.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
                json!({
                    "id": hex,
                    "ns": n.ns.as_str(),
                    "kind": n.kind,
                    "status": n.status,
                    "effective_status": pim_app::node::status_of(n),
                    "labels": n.labels,
                    "props": n.props,
                    "edges_out": edges_out,
                    "edges_out_ids": n.edges_out.iter().map(|e| e.id.to_hex()).collect::<Vec<_>>(),
                    "edges_in": edges_in,
                    "refs": n.refs.iter().map(|r| json!({
                        "id": r.id.to_hex(),
                        "label": labels.refs.iter().find(|(_, v)| **v == r.id.to_hex()).map(|(k, _)| k.clone()),
                        "kind": r.kind,
                        "target": r.target,
                        "role": r.role,
                    })).collect::<Vec<_>>(),
                    "comments": n.comments.iter().map(|c| json!({"body": c.body, "by": c.by})).collect::<Vec<_>>(),
                    "close_reason": n.close_reason,
                    "tombstoned": n.tombstoned,
                    "gate_resolved_by": n.gate_resolved_by,
                })
            }
        };
        nodes.insert(label.clone(), v);
    }
    let labelled: BTreeSet<&String> = labels.nodes.values().collect();
    let unlabeled = proj
        .nodes()
        .filter(|n| fixture_ns.contains(n.ns.as_str()) && !labelled.contains(&n.id.to_hex()))
        .count();
    let mut journal = serde_json::Map::new();
    for ns in s.journal().namespaces()? {
        journal.insert(ns.to_string(), json!(s.journal().replay(&ns)?.len()));
    }
    let view = config::fold(s)?;
    let mut ready = serde_json::Map::new();
    let mut bindings = serde_json::Map::new();
    for n in &fx.namespaces {
        let g = GlobalArgs {
            namespace: Some(n.name.clone()),
            ..GlobalArgs::default()
        };
        let res = config::resolve(&view, &g, None)?;
        bindings.insert(
            n.name.clone(),
            match &res.binding {
                Some(b) => json!({"app": b.app, "hash": b.hash, "ambiguous": b.ambiguous}),
                None => Value::Null,
            },
        );
        if let Some(spec) = &res.spec {
            ready.insert(n.name.clone(), readiness_labels(s, spec, &n.name, labels)?);
        }
    }
    Ok(json!({
        "nodes": nodes,
        "unlabeled_nodes": unlabeled,
        "journal": journal,
        "readiness": ready,
        "bindings": bindings,
    }))
}

/// Raw parts of a parsed edge/ref id, used by the replay validator.
pub fn derived_ok(i: &Iota) -> bool {
    match &i.op {
        Op::Create { .. } => i.derived_node_id() == i.target,
        Op::EdgeAdd(e) => i.derived_edge_id() == e.id && e.from == i.target,
        Op::RefAdd(r) => i.derived_ref_id() == r.id,
        _ => true,
    }
}

/// Parse ids for compile-time use of the id types (silences unused imports
/// on some cfgs).
pub fn _ids(_: EdgeId, _: RefId) {}

/// Open a Context on an explicit scratch URI; `cwd` must be inside scratch.
///
/// A historical `sqlite:PATH` cell (SQLite is retired from the product,
/// which refuses that locator) runs on the harness-only reference journal
/// [`crate::legacy_sqlite`], handed to the same `pim-app` dispatch through
/// [`Context::with_reference`] with the same open-mode semantics the
/// retired backend had (`Existing` admits an existing store only, `Create`
/// creates or admits). Every other URI opens through `pim-app` as before.
pub fn open_ctx(
    uri: &str,
    fx: &Fixture,
    cwd: &Path,
    mode: OpenMode,
) -> Result<Context, SetupError> {
    let loc = locator(uri, fx);
    if let Some(raw) = uri.strip_prefix("sqlite:") {
        let path = std::path::PathBuf::from(raw);
        let journal = match mode {
            OpenMode::Existing => crate::legacy_sqlite::SqliteJournal::open_existing(&path)?,
            OpenMode::Create => {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                crate::legacy_sqlite::SqliteJournal::open(&path)?
            }
        };
        let journal: pim_app::store::ReferenceJournal = Box::new(journal);
        let store = Store::open(journal, ReplicaId::new(&fx.replica))?;
        return Ok(Context::with_reference(
            store,
            pim_app::store::StoreUri::Sqlite(path),
            &loc,
            cwd,
        )?);
    }
    Ok(Context::open(&loc, cwd, mode)?)
}
