//! Ladybug loaders and native-vs-reference parity observation.
//!
//! The reference is unchanged: fixtures load through the real `pim-app`
//! [`Context`] on a scratch SQLite store, exactly as [`crate::runner`]
//! does. Every command's original events (from the reference journal,
//! never re-stamped) are imported into a **real native** LadybugDB store
//! ([`pim_ladybug::LadybugStore`]) and the native graph is read back only
//! through its fallible [`GraphRead`] session — never through a Rust
//! projection rebuilt from the native export (that would only prove journal
//! transport).
//!
//! * [`observe_read`] — the [`crate::adapter::observe`] observation computed
//!   over any [`GraphRead`] (proved equal to the historical observer on the
//!   reference by the parity tests, so it is a faithful twin, not a new
//!   oracle);
//! * [`app_queries`] — real application reads run over a [`GraphRead`]:
//!   the `readiness` builtin report, every list-template app command, `node
//!   show`, process `run ready` / `run show`, and the folded `_config` view
//!   (app pins / lineage);
//! * [`fixture_queries`] — a fixture's declared queries over a
//!   [`GraphRead`] in the [`crate::runner`] result shape;
//! * [`load_fixture`] — the per-command incremental loader: reference live
//!   load plus native import after every step, comparing complete reducer
//!   records (visible + hidden merge state) and observations each time.

use std::collections::{BTreeMap, BTreeSet};

use pim_app::config::{self, UserInfo};
use pim_app::store::{GlobalArgs, OpenMode, with_journal_store};
use pim_core::appspec::readiness::readiness;
use pim_core::ids::{Namespace, NodeId, ReplicaId};
use pim_core::{GraphRead, Iota, Journal, MemoryJournal, NodeRecord, Store};
use pim_ladybug::{EngineConfig, LadybugStore};
use serde_json::{Value, json};

use crate::adapter::{self, Env, Labels, SetupError, StepOutcome};
use crate::fixture::{Fixture, Query, Step};
use crate::scratch::Scratch;

/// A fresh process-local native store (default merge policy, as pim-app).
pub fn memory_store() -> Result<LadybugStore, SetupError> {
    Ok(LadybugStore::memory(&EngineConfig::default())?)
}

/// The stamp identity of an original event.
pub fn stamp(i: &Iota) -> (String, u64, String) {
    (i.ns.to_string(), i.lamport, i.replica.to_string())
}

/// Fold `events` (in the given order) with the Rust reference store and
/// return its complete reducer records.
pub fn reference_records(events: &[Iota]) -> Result<BTreeMap<NodeId, NodeRecord>, SetupError> {
    let mut j = MemoryJournal::new();
    for i in events {
        j.append(&i.ns, std::slice::from_ref(i))?;
    }
    let s = Store::open(j, ReplicaId::new("reference"))?;
    Ok(records_of(&s))
}

/// The complete reducer records of a reference store.
pub fn records_of<J: Journal>(s: &Store<J>) -> BTreeMap<NodeId, NodeRecord> {
    s.projection()
        .records()
        .map(|r| (r.node.id, r.clone()))
        .collect()
}

/// Human-readable differences between two record maps (empty = equal).
/// Distinguishes visible-node from hidden-merge-state mismatches.
pub fn record_diff(
    native: &BTreeMap<NodeId, NodeRecord>,
    reference: &BTreeMap<NodeId, NodeRecord>,
) -> Vec<String> {
    let mut out = Vec::new();
    let ids: BTreeSet<&NodeId> = native.keys().chain(reference.keys()).collect();
    for id in ids {
        match (native.get(id), reference.get(id)) {
            (Some(a), Some(b)) if a == b => {}
            (Some(a), Some(b)) => {
                if a.node != b.node {
                    out.push(format!(
                        "{}: visible node differs: native={:?} reference={:?}",
                        id.to_hex(),
                        a.node,
                        b.node
                    ));
                }
                if a.state != b.state {
                    out.push(format!(
                        "{}: hidden merge state differs: native={:?} reference={:?}",
                        id.to_hex(),
                        a.state,
                        b.state
                    ));
                }
            }
            (Some(_), None) => out.push(format!("{}: only in native", id.to_hex())),
            (None, Some(_)) => out.push(format!("{}: only in reference", id.to_hex())),
            (None, None) => {}
        }
    }
    out
}

/// Every original event of a native store (one consistent export).
pub fn native_events(store: &LadybugStore) -> Result<Vec<Iota>, SetupError> {
    Ok(store.export()?.events())
}

/// Per-namespace event counts of a reference journal.
pub fn journal_counts<J: Journal>(j: &J) -> Result<Value, SetupError> {
    let mut m = serde_json::Map::new();
    for ns in j.namespaces()? {
        m.insert(ns.to_string(), json!(j.replay(&ns)?.len()));
    }
    Ok(Value::Object(m))
}

/// Per-namespace event counts of a native store (its own journal tables).
pub fn native_journal_counts(store: &LadybugStore) -> Result<Value, SetupError> {
    let mut m = serde_json::Map::new();
    for ns in store.namespaces()? {
        m.insert(ns.to_string(), json!(store.replay(&ns)?.len()));
    }
    Ok(Value::Object(m))
}

fn readiness_labels<R: GraphRead + ?Sized>(
    r: &R,
    spec: &pim_core::AppSpec,
    ns: &str,
    labels: &Labels,
) -> Result<Value, SetupError> {
    let rep = readiness(spec, r, &Namespace::new(ns))?;
    let names = |ids: Vec<NodeId>| {
        let mut v: Vec<String> = ids.iter().map(|i| labels.name_of(&i.to_hex())).collect();
        v.sort();
        v
    };
    Ok(json!({
        "ready": names(rep.ready_ids()),
        "blocked": names(rep.blocked_ids()),
        "cycles": names(rep.cycles.iter().copied().collect()),
    }))
}

/// [`adapter::observe`] over any fallible graph read. `journal` is the
/// per-namespace event count of the same store.
pub fn observe_read<R: GraphRead + ?Sized>(
    r: &R,
    journal: Value,
    fx: &Fixture,
    labels: &Labels,
) -> Result<Value, SetupError> {
    let fixture_ns: BTreeSet<&str> = fx.namespaces.iter().map(|n| n.name.as_str()).collect();
    let mut nodes = serde_json::Map::new();
    for (label, hex) in &labels.nodes {
        let id = NodeId::parse(hex)?;
        let v = match r.node(&id)? {
            None => Value::Null,
            Some(n) => {
                let mut edges_out = Vec::new();
                for e in &n.edges_out {
                    edges_out.push(json!({
                        "id": e.id.to_hex(),
                        "label": labels.edges.iter().find(|(_, v)| **v == e.id.to_hex()).map(|(k, _)| k.clone()),
                        "type": e.ty,
                        "to": labels.name_of(&e.to.to_hex()),
                        "to_present": r.node(&e.to)?.is_some(),
                        "props": e.props,
                    }));
                }
                let mut edges_in: Vec<Value> = r
                    .incoming(&id)?
                    .iter()
                    .map(|e| json!({"id": e.id.to_hex(), "type": e.ty, "from": labels.name_of(&e.from.to_hex())}))
                    .collect();
                edges_in.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
                json!({
                    "id": hex,
                    "ns": n.ns.as_str(),
                    "kind": n.kind,
                    "status": n.status,
                    "effective_status": pim_app::node::status_of(&n),
                    "labels": n.labels,
                    "props": n.props,
                    "edges_out": edges_out,
                    "edges_out_ids": n.edges_out.iter().map(|e| e.id.to_hex()).collect::<Vec<_>>(),
                    "edges_in": edges_in,
                    "refs": n.refs.iter().map(|x| json!({
                        "id": x.id.to_hex(),
                        "label": labels.refs.iter().find(|(_, v)| **v == x.id.to_hex()).map(|(k, _)| k.clone()),
                        "kind": x.kind,
                        "target": x.target,
                        "role": x.role,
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
    let unlabeled = r
        .all_nodes()?
        .iter()
        .filter(|n| fixture_ns.contains(n.ns.as_str()) && !labelled.contains(&n.id.to_hex()))
        .count();
    let view = config::fold(r)?;
    let mut ready = serde_json::Map::new();
    let mut bindings = serde_json::Map::new();
    for n in &fx.namespaces {
        let res = resolve(&view, &n.name)?;
        bindings.insert(
            n.name.clone(),
            match &res.binding {
                Some(b) => json!({"app": b.app, "hash": b.hash, "ambiguous": b.ambiguous}),
                None => Value::Null,
            },
        );
        if let Some(spec) = &res.spec {
            ready.insert(n.name.clone(), readiness_labels(r, spec, &n.name, labels)?);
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

fn resolve(view: &config::ConfigView, ns: &str) -> Result<config::Resolved, SetupError> {
    let g = GlobalArgs {
        namespace: Some(ns.to_string()),
        ..GlobalArgs::default()
    };
    Ok(config::resolve(view, &g, None)?)
}

/// The user context a read-only app query runs under in `ns`.
pub fn user_info<R: GraphRead + ?Sized>(
    r: &R,
    ns: &str,
    actor: &str,
) -> Result<UserInfo, SetupError> {
    let view = config::fold(r)?;
    Ok(UserInfo {
        store_uri: "parity:".into(),
        resolved: resolve(&view, ns)?,
        raw: false,
        actor: Some(actor.to_string()),
    })
}

/// An application read's outcome as data. An application refusal is a
/// result (`{"error": code}`); a storage failure (`internal_error`) is NOT —
/// it propagates, so it can never be mistaken for an answer.
fn result_value(r: pim_core::Result<(Value, String)>) -> Result<Value, SetupError> {
    match r {
        Ok((data, human)) => Ok(json!({"data": data, "human": human})),
        Err(e) if e.code() == "internal_error" => Err(SetupError(e.to_string())),
        Err(e) => Ok(json!({"error": e.code(), "message": e.to_string()})),
    }
}

/// Real application reads over `r` for each of `namespaces`: the folded
/// `_config` view (specs, bindings incl. closed/ambiguous ones, settings,
/// namespaces), and per namespace the effective binding, the `readiness`
/// builtin report (with `--explain`), every list-template command callable
/// without arguments plus `list_args` variants, `node show` of every visible
/// node, and process `run ready` / `run show` of every run. Wall-clock
/// fields are data of the same original events on both sides, so nothing is
/// normalized. Storage errors are returned (`Err`), application refusals
/// are recorded as `{"error": code}`.
pub fn app_queries<R: GraphRead + ?Sized>(
    r: &R,
    namespaces: &[String],
    list_args: &[(&str, &str, BTreeMap<String, String>)],
    actor: &str,
) -> Result<Value, SetupError> {
    let view = config::fold(r)?;
    let mut out = serde_json::Map::new();
    out.insert("config".into(), serde_json::to_value(&view)?);
    for ns in namespaces {
        let u = user_info(r, ns, actor)?;
        let mut q = serde_json::Map::new();
        q.insert(
            "binding".into(),
            json!(u.resolved.binding.as_ref().map(|b| json!({
                "app": b.app, "hash": b.hash, "ambiguous": b.ambiguous,
                "binding": b.node.to_hex(), "appspec": b.appspec.to_hex(),
            }))),
        );
        let nsid = Namespace::new(ns.as_str());
        let mut shows = serde_json::Map::new();
        for n in r.nodes_in(&nsid)? {
            let v = result_value(pim_app::node::show_read(r, &u, &n.id.to_hex()))?;
            shows.insert(n.id.to_hex(), v);
        }
        q.insert("show".into(), Value::Object(shows));
        if let Some(spec) = u.resolved.spec.clone() {
            if spec
                .commands
                .iter()
                .any(|c| c.builtin.as_deref() == Some("readiness"))
            {
                q.insert(
                    "readiness".into(),
                    result_value(pim_app::builtins::readiness::report(true, r, &nsid, &spec))?,
                );
            }
            let mut lists = serde_json::Map::new();
            for c in spec.commands.iter().filter(|c| c.list.is_some()) {
                if c.args.iter().all(|a| !a.required) {
                    lists.insert(
                        c.name.clone(),
                        result_value(pim_app::appcmd::run_list_read(r, &u, c, &BTreeMap::new()))?,
                    );
                }
                for (i, (lns, name, args)) in list_args.iter().enumerate() {
                    if *lns == ns.as_str() && *name == c.name {
                        lists.insert(
                            format!("{}#{i}", c.name),
                            result_value(pim_app::appcmd::run_list_read(r, &u, c, args))?,
                        );
                    }
                }
            }
            q.insert("lists".into(), Value::Object(lists));
            if spec
                .commands
                .iter()
                .any(|c| c.builtin.as_deref() == Some("process"))
            {
                let mut runs = serde_json::Map::new();
                for n in r
                    .nodes_in(&nsid)?
                    .into_iter()
                    .filter(|n| n.kind == "process-run" && !n.tombstoned)
                {
                    let h = n.id.to_hex();
                    runs.insert(
                        h.clone(),
                        json!({
                            "ready": result_value(pim_app::process::ready(r, &u, &h))?,
                            "show": result_value(pim_app::process::show(r, &u, &h))?,
                        }),
                    );
                }
                q.insert("runs".into(), Value::Object(runs));
            }
        }
        out.insert(ns.clone(), Value::Object(q));
    }
    Ok(Value::Object(out))
}

/// Readiness of a subset copy: `(copied namespaces, namespace) -> result`.
pub type SubsetFn<'a> = dyn Fn(&[String], &str) -> Result<Value, SetupError> + 'a;

fn extract_names(data: &Value, extract: &[String], labels: &Labels) -> Value {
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
    Value::Object(out)
}

/// One fixture query over `r` in [`adapter::run_query`]'s result shape.
/// `subset` folds the selected original events into a fresh store of the
/// same backend kind and returns its readiness (`X1`).
pub fn fixture_query<R: GraphRead + ?Sized>(
    r: &R,
    q: &Query,
    fx: &Fixture,
    labels: &Labels,
    subset: &SubsetFn<'_>,
) -> Result<Value, SetupError> {
    match q {
        Query::Command {
            ns,
            command,
            args,
            extract,
            ..
        } => {
            let u = user_info(r, ns, &fx.actor)?;
            let mut a = BTreeMap::new();
            for (k, v) in args {
                let s = adapter::subst(&Value::String(v.clone()), labels).map_err(SetupError)?;
                a.insert(k.clone(), s.as_str().unwrap_or_default().to_string());
            }
            let spec = u.resolved.spec.clone();
            let Some(cmd) = spec
                .as_ref()
                .and_then(|s| s.commands.iter().find(|c| &c.name == command))
            else {
                return Ok(json!({"error": "invalid_args"}));
            };
            let res = match cmd.builtin.as_deref() {
                Some("readiness") => pim_app::collect_args(cmd, &a).and_then(|given| {
                    pim_app::builtins::readiness::report(
                        pim_app::args::switch(&given, "explain"),
                        r,
                        &u.resolved.ns,
                        spec.as_ref().expect("bound"),
                    )
                }),
                Some(other) => {
                    return Err(SetupError(format!(
                        "fixture query builtin {other:?} has no read-only parity path"
                    )));
                }
                None => pim_app::appcmd::run_list_read(r, &u, cmd, &a),
            };
            match res {
                Err(e) if e.code() == "internal_error" => Err(SetupError(e.to_string())),
                Err(e) => Ok(json!({"error": e.code()})),
                Ok((data, _)) => Ok(extract_names(&data, extract, labels)),
            }
        }
        Query::Show { ns, node, .. } => {
            let u = user_info(r, ns, &fx.actor)?;
            let id = adapter::subst(&Value::String(node.clone()), labels).map_err(SetupError)?;
            match pim_app::node::show_read(r, &u, id.as_str().unwrap_or_default()) {
                Err(e) if e.code() == "internal_error" => Err(SetupError(e.to_string())),
                Err(e) => Ok(json!({"error": e.code()})),
                Ok((data, _)) => {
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
        Query::SubsetReadiness { ns, copy, .. } => subset(copy, ns),
    }
}

/// Every fixture query over `r`, in the [`crate::runner`] `queries` shape
/// (a read never appends, so `journal_delta` is 0 by construction and is
/// checked by the caller against the native journal).
pub fn fixture_queries<R: GraphRead + ?Sized>(
    r: &R,
    fx: &Fixture,
    labels: &Labels,
    subset: &SubsetFn<'_>,
) -> Result<Value, SetupError> {
    let mut m = serde_json::Map::new();
    for q in &fx.queries {
        let v = fixture_query(r, q, fx, labels, subset)?;
        m.insert(
            q.name().to_string(),
            json!({"result": v, "journal_delta": 0}),
        );
    }
    Ok(Value::Object(m))
}

/// Native readiness of a subset copy (`X1`): the selected namespaces'
/// original events imported into a fresh native store, readiness of `ns`
/// under the spec bound in `full`.
pub fn native_subset<R: GraphRead + ?Sized>(
    full: &R,
    events: &[Iota],
    copy: &[String],
    ns: &str,
    labels: &Labels,
) -> Result<Value, SetupError> {
    let view = config::fold(full)?;
    let spec = resolve(&view, ns)?
        .spec
        .ok_or_else(|| SetupError(format!("{ns} is not bound")))?;
    let picked: Vec<Iota> = events
        .iter()
        .filter(|i| copy.iter().any(|c| c == i.ns.as_str()))
        .cloned()
        .collect();
    let store = memory_store()?;
    store.import_events(&picked)?;
    let s = store.session(ReplicaId::new("subset"))?;
    readiness_labels(&s, &spec, ns, labels)
}

/// The per-command incremental loader: a real reference store (pim-app
/// [`pim_app::Context`] on scratch SQLite) plus a native store that receives
/// each command's new original events as one import (one native
/// transaction). [`Driver::sync`] compares, after every command, complete
/// reducer records against the live reference projection, the
/// [`observe_read`] observation of the native session against the
/// historical [`adapter::observe`] of the reference, and the generic
/// observer on the reference against the historical one (twin fidelity).
pub struct Driver<'n> {
    pub fx: Fixture,
    pub ctx: pim_app::Context,
    pub native: &'n LadybugStore,
    pub labels: Labels,
    pub mismatches: Vec<String>,
    pub compared: usize,
    seen: BTreeSet<(String, u64, String)>,
}

impl<'n> Driver<'n> {
    /// A fresh reference store with the fixture's apps bound (`preload`
    /// empty), or one whose journal starts as exactly `preload` (a replica
    /// that received another replica's history; apps are not re-bound).
    pub fn open(
        fx: &Fixture,
        scratch: &Scratch,
        native: &'n LadybugStore,
        preload: &[Iota],
    ) -> Result<Self, SetupError> {
        let tag = format!("{}-{}", fx.family, fx.replica);
        let dir = scratch.fresh_dir(&format!("{tag}-ladybug-ref"))?;
        let cwd = scratch.fresh_dir(&format!("{tag}-ladybug-cwd"))?;
        let store_path = dir.join("store.db");
        scratch.owned(&store_path)?;
        let uri = format!("sqlite:{}", store_path.display());
        let ctx = if preload.is_empty() {
            let mut ctx = adapter::open_ctx(&uri, fx, &cwd, OpenMode::Create)?;
            adapter::bind_apps(&mut ctx, fx)?;
            ctx
        } else {
            {
                let mut j = crate::legacy_sqlite::SqliteJournal::open(&store_path)?;
                adapter::append_grouped(&mut j, preload)?;
            }
            adapter::open_ctx(&uri, fx, &cwd, OpenMode::Existing)?
        };
        let mut d = Driver {
            fx: fx.clone(),
            ctx,
            native,
            labels: Labels::default(),
            mismatches: Vec::new(),
            compared: 0,
            seen: BTreeSet::new(),
        };
        d.sync("open")?;
        Ok(d)
    }

    /// Every original event of the reference journal.
    pub fn events(&self) -> Result<Vec<Iota>, SetupError> {
        with_journal_store!(&self.ctx.handle.opened, s => adapter::all_iotas(s))
    }

    /// Complete reducer records of the reference store.
    pub fn reference_records(&self) -> BTreeMap<NodeId, NodeRecord> {
        with_journal_store!(&self.ctx.handle.opened, s => records_of(s))
    }

    /// The historical observation of the reference store.
    pub fn reference_observation(&self) -> Result<Value, SetupError> {
        with_journal_store!(&self.ctx.handle.opened, s => adapter::observe(s, &self.fx, &self.labels))
    }

    /// The same observation computed from the native graph.
    pub fn native_observation(&self) -> Result<Value, SetupError> {
        let session = self.native.session(ReplicaId::new("parity-reader"))?;
        observe_read(
            &session,
            native_journal_counts(self.native)?,
            &self.fx,
            &self.labels,
        )
    }

    /// Real application reads on both sides (native, reference).
    pub fn app_queries(
        &self,
        namespaces: &[String],
        list_args: &[(&str, &str, BTreeMap<String, String>)],
    ) -> Result<(Value, Value), SetupError> {
        let session = self.native.session(ReplicaId::new("parity-reader"))?;
        let nat = app_queries(&session, namespaces, list_args, &self.fx.actor)?;
        let reference = with_journal_store!(&self.ctx.handle.opened, s =>
            app_queries(s.projection(), namespaces, list_args, &self.fx.actor))?;
        Ok((nat, reference))
    }

    /// Import the reference's new original events into the native store and
    /// compare (see the type docs). Mismatches are recorded, not returned.
    pub fn sync(&mut self, at: &str) -> Result<(), SetupError> {
        let all = self.events()?;
        let new: Vec<Iota> = all
            .iter()
            .filter(|i| !self.seen.contains(&stamp(i)))
            .cloned()
            .collect();
        if !new.is_empty() {
            let rep = self.native.import_events(&new)?;
            if rep.imported != new.len() {
                self.mismatches.push(format!(
                    "{at}: imported {} of {} new events",
                    rep.imported,
                    new.len()
                ));
            }
        }
        self.seen.extend(new.iter().map(stamp));
        let reference = self.reference_records();
        for d in record_diff(&self.native.records()?, &reference) {
            self.mismatches.push(format!("{at}: {d}"));
        }
        let hist = self.reference_observation()?;
        let twin = with_journal_store!(&self.ctx.handle.opened, s => -> Result<Value, SetupError> {
            observe_read(s.projection(), journal_counts(s.journal())?, &self.fx, &self.labels)
        })?;
        if twin != hist {
            self.mismatches.push(format!(
                "{at}: generic observer differs from the historical one on the reference"
            ));
        }
        let nat = self.native_observation()?;
        if nat != hist {
            self.mismatches.push(format!(
                "{at}: native observation differs:\n native={nat}\n reference={hist}"
            ));
        }
        self.compared += 1;
        Ok(())
    }

    /// Run one fixture step on the reference, then [`Driver::sync`].
    /// Returns the step's outcome value (as the runner records it).
    pub fn step(&mut self, step: &Step, scratch: &Scratch) -> Result<Value, SetupError> {
        let env = Env {
            scratch,
            backend: "sqlite",
        };
        let v = match step {
            Step::Checkpoint { .. } | Step::SnapshotPoint { .. } => Value::Null,
            _ => {
                let StepOutcome { value, .. } =
                    adapter::run_step(&mut self.ctx, &self.fx, step, &mut self.labels, &env)?;
                value
            }
        };
        self.sync(step.id())?;
        Ok(v)
    }

    /// Run an app command (`pim_app::appcmd::run_command`) on the reference
    /// in namespace `ns`, then [`Driver::sync`]. Application refusals are
    /// returned as `Ok(Err("code: message"))`.
    pub fn command(
        &mut self,
        ns: &str,
        name: &str,
        args: &[(&str, &str)],
        by: Option<&str>,
    ) -> Result<Result<Value, String>, SetupError> {
        self.ctx.locator.namespace = Some(ns.to_string());
        let a: BTreeMap<String, String> = args
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let r = pim_app::appcmd::run_command(&mut self.ctx, name, &a, by);
        self.sync(&format!("{ns}:{name}"))?;
        Ok(r.map(|(d, _)| d).map_err(|e| format!("{}: {e}", e.code())))
    }

    /// Run a generic verb on the reference in `ns`, then [`Driver::sync`].
    pub fn verb(
        &mut self,
        ns: &str,
        name: &str,
        args: Value,
    ) -> Result<Result<Value, String>, SetupError> {
        self.ctx.locator.namespace = Some(ns.to_string());
        let r = adapter::verb(&mut self.ctx, name, args);
        self.sync(&format!("{ns}:{name}"))?;
        Ok(r.map_err(|e| format!("{}: {e}", e.code())))
    }
}

/// What the incremental loader observed for one fixture, in the
/// [`crate::runner`] `live` observation shape on both sides.
#[derive(Debug)]
pub struct FixtureParity {
    /// Logical labels assigned by the reference load.
    pub labels: Labels,
    /// The historical reference `live` observation (SQLite, real
    /// Context/app commands, checkpoint scopes, queries, label map).
    pub reference: Value,
    /// The same observation with every graph-derived part (final state,
    /// checkpoint scopes, queries) computed from the native graph. Step
    /// outcome scopes are the reference's write outcomes (writes are not
    /// routed through Ladybug in this step).
    pub native: Value,
    /// Comparisons made (binding + every step).
    pub compared_steps: usize,
    /// Every mismatch found (empty = parity).
    pub mismatches: Vec<String>,
    /// Every original event of the reference journal.
    pub events: Vec<Iota>,
    /// Final complete reducer records of the native store.
    pub native_records: BTreeMap<NodeId, NodeRecord>,
    /// Real application reads (native, reference).
    pub native_app: Value,
    pub reference_app: Value,
}

/// The namespaces a fixture declares.
pub fn fixture_namespaces(fx: &Fixture) -> Vec<String> {
    fx.namespaces.iter().map(|n| n.name.clone()).collect()
}

/// Load `fx` incrementally into `native` (see [`Driver`]) and build the
/// runner-shaped `live` observation on both sides.
pub fn load_fixture(
    fx: &Fixture,
    scratch: &Scratch,
    native: &LadybugStore,
) -> Result<FixtureParity, SetupError> {
    let mut d = Driver::open(fx, scratch, native, &[])?;
    let mut ref_scopes = serde_json::Map::new();
    let mut nat_scopes = serde_json::Map::new();
    for step in &fx.steps {
        let v = d.step(step, scratch)?;
        match step {
            Step::Checkpoint { id } => {
                ref_scopes.insert(id.clone(), d.reference_observation()?);
                nat_scopes.insert(id.clone(), d.native_observation()?);
            }
            Step::SnapshotPoint { id } => {
                let v = json!({"snapshots_written": 0, "not_applicable": "sqlite"});
                ref_scopes.insert(id.clone(), v.clone());
                nat_scopes.insert(id.clone(), v);
            }
            _ => {
                ref_scopes.insert(step.id().to_string(), v.clone());
                nat_scopes.insert(step.id().to_string(), v);
            }
        }
    }
    let env = Env {
        scratch,
        backend: "sqlite",
    };
    let mut reference = d.reference_observation()?;
    let mut rq = serde_json::Map::new();
    for q in &fx.queries {
        let before = d.events()?.len();
        let v = adapter::run_query(&mut d.ctx, q, &d.labels, &env)?;
        let after = d.events()?.len();
        rq.insert(
            q.name().to_string(),
            json!({"result": v, "journal_delta": after - before}),
        );
    }
    reference["queries"] = Value::Object(rq);
    reference["scopes"] = Value::Object(ref_scopes);

    let session = native.session(ReplicaId::new("parity-reader"))?;
    let nevents = native_events(native)?;
    let labels = d.labels.clone();
    let subset = |copy: &[String], ns: &str| native_subset(&session, &nevents, copy, ns, &labels);
    let mut nat = observe_read(&session, native_journal_counts(native)?, fx, &labels)?;
    nat["queries"] = fixture_queries(&session, fx, &labels, &subset)?;
    nat["scopes"] = Value::Object(nat_scopes);
    for o in [&mut reference, &mut nat] {
        let unmet = crate::runner::unmet_steps(&o["scopes"]);
        o["steps_unmet"] = json!(unmet);
        o["label_map"] = serde_json::to_value(&labels)?;
    }
    drop(session);
    let mut mismatches = std::mem::take(&mut d.mismatches);
    if nat != reference {
        mismatches.push(format!(
            "final: native observation (with queries and scopes) differs:\n native={nat}\n reference={reference}"
        ));
    }
    let (native_app, reference_app) = d.app_queries(&fixture_namespaces(fx), &[])?;
    if native_app != reference_app {
        mismatches.push("final: application reads differ".into());
    }
    let events = d.events()?;
    Ok(FixtureParity {
        labels,
        reference,
        native: nat,
        compared_steps: d.compared,
        mismatches,
        events,
        native_records: native.records()?,
        native_app,
        reference_app,
    })
}
