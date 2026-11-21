//! Instance export and resume (contracts.md C5.2, C7.2, C11.1, C11.3,
//! C11.4, C11.6), definition snapshot export (C5.2, C8.6) and whole-document
//! validation.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use pim_core::{Error, Journal, MemoryJournal, Namespace, NodeId, Op, ReplicaId, Store};
use pim_document::format::{print_kind, print_name, print_ref_kind};
use pim_document::instance::{CONFIG_NS, InstanceDoc, InstanceHeader, Section, frontier};
use pim_document::profile::{
    ALIAS_LABEL_PREFIX, EDGE_ALIAS_PROP, is_alias, print_string, print_value,
};
use pim_document::{AppCatalog, Code, Diagnostic, ResolvedApp, Role, Span};
use serde_json::Value;

use super::{DocumentError, Instance, Loaded, new_replica_id};
use crate::config::{self, STAMP_APP, STAMP_APP_HASH};
use crate::store::StoreLocator;

/// Options for [`resume`].
#[derive(Clone, Debug)]
pub struct ResumeOptions {
    /// Actor of the writer session (the default `by`).
    pub actor: String,
    /// Writer-session replica id. `None`: a fresh `pim-doc-<uuid-v4>`
    /// (C4.7, C10.6). Inject one only in tests.
    pub replica: Option<String>,
    /// Working directory the instance's app dispatch sees.
    pub cwd: Option<PathBuf>,
}

impl ResumeOptions {
    /// Options for `actor` with a fresh replica.
    pub fn new(actor: impl Into<String>) -> ResumeOptions {
        ResumeOptions {
            actor: actor.into(),
            replica: None,
            cwd: None,
        }
    }

    /// With an injected replica id.
    pub fn with_replica(mut self, replica: impl Into<String>) -> ResumeOptions {
        self.replica = Some(replica.into());
        self
    }
}

fn one(d: Diagnostic) -> DocumentError {
    DocumentError::Diagnostics(vec![d])
}

fn closure(msg: impl Into<String>) -> DocumentError {
    one(Diagnostic::error(Code::IncompleteClosure, None, msg))
}

/// The journal's sections: `_config` first, then every other namespace in
/// name order, each in stamp order.
fn sections_of<J: Journal>(store: &Store<J>) -> Result<Vec<Section>, Error> {
    let mut names = store.journal().namespaces()?;
    names.sort_by_key(|n| (n.as_str() != CONFIG_NS, n.as_str().to_string()));
    names
        .into_iter()
        .map(|ns| {
            Ok(Section {
                iotas: store.journal().replay(&ns)?,
                ns: ns.as_str().to_string(),
            })
        })
        .collect()
}

/// The instance lineage recorded in the store's `_config` journal.
pub(crate) fn lineage_of<J: Journal>(
    store: &Store<J>,
) -> Result<pim_document::instance::LineageRecord, DocumentError> {
    let config = store.journal().replay(&Namespace::new(CONFIG_NS))?;
    match pim_document::instance::lineage_record(&config) {
        Ok(Some(r)) => Ok(r),
        Ok(None) => Err(closure("the journal records no instance lineage")),
        Err(m) => Err(closure(format!("instance lineage: {m}"))),
    }
}

/// The revision (C10.2) of a store's journal.
pub(crate) fn frontier_of<J: Journal>(store: &Store<J>) -> String {
    let sections = sections_of(store).unwrap_or_default();
    frontier(sections.iter().map(|s| (s.ns.as_str(), s.iotas.as_slice())))
}

/// Export the instance as an `:instance` document (C11.1): every iota of
/// `_config` and of the user namespace, verbatim, in stamp order, with
/// per-event digests, the trailer and the `:frontier` revision. Deterministic:
/// the same journal and header always give the same bytes. A value with no
/// PIM EDN form is `nonrepresentable_value` (C11.6) and nothing is returned.
pub fn export_instance(inst: &Instance) -> Result<Vec<u8>, DocumentError> {
    let sections = sections_of(&inst.store)?;
    let record = lineage_of(&inst.store)?;
    // The header is a view of the journal's lineage record (never of
    // in-memory metadata).
    let header = InstanceHeader {
        id: record.instance_id,
        definition: record.definition,
        frontier: String::new(),
    };
    pim_document::print_instance(&header, &sections)
        .map(String::into_bytes)
        .map_err(one)
}

/// Resume an `:instance` document (C5.2) into a fresh private memory store.
///
/// Validation (C11.3), stopping at the first failure: steps 1–8 are the
/// document-local checks of [`pim_document::read_instance`] (any other role
/// is `role_mismatch`, C5.3); step 9 is the closure check here. Step 10
/// (destination comparison) does not arise: the destination is always a
/// new store.
///
/// The verbatim iotas are appended to a new `MemoryJournal` **without**
/// `Store::apply` (never re-stamped or re-derived, C11.2), then the store is
/// rebuilt, so the clock continues above the maximum lamport (C11.4) under
/// a fresh writer-session replica (C4.7). The app comes from the
/// instance's own `_config` closure (C6.2 source 1); no catalog is used.
pub fn resume(bytes: &[u8], opts: &ResumeOptions) -> Result<Instance, DocumentError> {
    let doc = pim_document::read_instance(bytes).map_err(one)?;
    resume_doc(doc, opts)
}

/// [`resume`], also returning the read document (header, sections and the
/// recomputed frontier).
pub fn resume_checked(
    bytes: &[u8],
    opts: &ResumeOptions,
) -> Result<(Instance, InstanceDoc), DocumentError> {
    let doc = pim_document::read_instance(bytes).map_err(one)?;
    Ok((resume_doc(doc.clone(), opts)?, doc))
}

pub(crate) fn resume_doc(
    doc: InstanceDoc,
    opts: &ResumeOptions,
) -> Result<Instance, DocumentError> {
    let mut journal = MemoryJournal::new();
    for s in &doc.sections {
        journal.append(&Namespace::new(s.ns.as_str()), &s.iotas)?;
    }
    let replica = match &opts.replica {
        Some(r) => r.clone(),
        None => new_replica_id()?,
    };
    let mut store = Store::open(journal, ReplicaId::new(replica.as_str()))?;
    let (namespace, app, resolved) = check_closure(&store, &doc)?;
    store.set_appspec(resolved.spec);
    let created = store
        .journal()
        .replay(&Namespace::new(namespace.as_str()))?
        .iter()
        .filter(|i| i.op.is_create())
        .map(|i| i.target)
        .collect();
    let h = doc.header;
    let loaded = Loaded {
        namespace,
        app,
        definition_id: h.definition.id,
        semantic_hash: h.definition.semantic_sha256,
        source_hash: h.definition.source_sha256,
        replica,
        actor: opts.actor.clone(),
        created,
        instance_id: h.id,
        source: h.definition.source,
    };
    Ok(Instance {
        loaded,
        store,
        cwd: opts.cwd.clone().unwrap_or_else(|| PathBuf::from(".")),
    })
}

/// C11.3 step 9: every non-create target (and every edge's `to`) has a
/// create in its section; the active binding carries the instance lineage
/// record (`document_*` props); exactly one user namespace has an active binding
/// to an `appspec` node of the document whose `hash` is the blake2b of its
/// `toml`; every section other than `_config` is that namespace; every
/// `app`/`app_hash` stamp matches the binding.
fn check_closure(
    store: &Store<MemoryJournal>,
    doc: &InstanceDoc,
) -> Result<(String, ResolvedApp, config::Resolved), DocumentError> {
    for s in &doc.sections {
        let creates: BTreeSet<NodeId> = s
            .iotas
            .iter()
            .filter(|i| i.op.is_create())
            .map(|i| i.target)
            .collect();
        for i in &s.iotas {
            let mut needed = vec![];
            if !i.op.is_create() {
                needed.push(i.target);
            }
            if let Op::EdgeAdd(e) = &i.op {
                needed.push(e.to);
            }
            if let Some(missing) = needed.iter().find(|n| !creates.contains(n)) {
                return Err(closure(format!(
                    "event ({}, {}) in `{}` refers to node {} that has no create in the document",
                    i.lamport,
                    i.replica,
                    s.ns,
                    missing.to_hex()
                )));
            }
        }
    }
    let view = config::fold(store).map_err(|e| closure(format!("`_config` closure: {e}")))?;
    let bound: Vec<&config::BindingEntry> = view.bindings.iter().filter(|b| b.active).collect();
    let namespace = match bound.as_slice() {
        [] => {
            return Err(closure(
                "the instance has no active app binding in its `_config` journal",
            ));
        }
        [b] => b.namespace.clone(),
        _ => {
            return Err(one(Diagnostic::error(
                Code::MultiNamespaceUnsupported,
                None,
                "an instance binds exactly one user namespace in v1",
            )));
        }
    };
    if let Some(other) = doc
        .sections
        .iter()
        .find(|s| s.ns != CONFIG_NS && s.ns != namespace)
    {
        return Err(closure(format!(
            "journal `{}` has no app binding (the instance binds `{namespace}`)",
            other.ns
        )));
    }
    let b = bound[0];
    match pim_document::instance::lineage_record(
        &store.journal().replay(&Namespace::new(CONFIG_NS))?,
    ) {
        Ok(Some(r)) if r.binding == b.node => {}
        Ok(Some(_)) => {
            return Err(closure(
                "the instance lineage is not recorded on the namespace's active binding",
            ));
        }
        Ok(None) => {
            return Err(closure(
                "the `_config` journal records no instance lineage (document_* binding props)",
            ));
        }
        Err(m) => return Err(closure(format!("instance lineage: {m}"))),
    }
    let entry = view.spec_by_node(&b.appspec).ok_or_else(|| {
        closure(format!(
            "the binding of `{namespace}` names appspec node {} that is not in the document",
            b.appspec.to_hex()
        ))
    })?;
    if config::spec_hash(&entry.toml) != entry.hash {
        return Err(closure(format!(
            "appspec `{}`'s recorded hash does not match its document",
            entry.name
        )));
    }
    let locator = StoreLocator {
        namespace: Some(namespace.clone()),
        app: Some(format!("{}@{}", entry.name, entry.hash)),
        ..StoreLocator::default()
    };
    let resolved = config::resolve(&view, &locator, None)
        .map_err(|e| closure(format!("app `{}`: {e}", entry.name)))?;
    if let Some(s) = doc.sections.iter().find(|s| s.ns == namespace) {
        for i in &s.iotas {
            if let Op::Create { props, .. } = &i.op {
                let app_ok = props
                    .get(STAMP_APP)
                    .is_none_or(|v| v == entry.name.as_str());
                let hash_ok = props
                    .get(STAMP_APP_HASH)
                    .is_none_or(|v| v == entry.hash.as_str());
                if !app_ok || !hash_ok {
                    return Err(closure(format!(
                        "node {} is stamped with another app than the bound `{}@{}`",
                        i.target.to_hex(),
                        entry.name,
                        entry.hash
                    )));
                }
            }
        }
    }
    let version = u32::try_from(entry.version)
        .map_err(|_| closure(format!("appspec `{}` version is out of range", entry.name)))?;
    let app = ResolvedApp {
        name: entry.name.clone(),
        version,
        hash: entry.hash.clone(),
        pinned: true,
        text: entry.toml.clone(),
        span: Span::new(pim_document::Pos::START, pim_document::Pos::START),
        source_sha256: entry.edn_source_sha256.clone(),
    };
    Ok((namespace, app, resolved))
}

// ------------------------------------------------------------ definition

fn props_text(props: &BTreeMap<String, Value>) -> Result<String, DocumentError> {
    if props.is_empty() {
        return Ok(String::new());
    }
    let obj: serde_json::Map<String, Value> =
        props.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    Ok(format!(
        " {}",
        print_value(&Value::Object(obj)).map_err(one)?
    ))
}

/// Export a reusable `:definition` snapshot of the instance's current
/// projection (C5.2): no history and no ids. It is canonical (C8.6):
/// generic `node`/`edge`/`label`/`ref` forms, §L.3 order, C1.8 values,
/// two-space indentation, one declaration per line. Each node's `status`
/// is its effective status. The header keeps the
/// definition `:id` (lineage) and the namespace header pins the bound app
/// by hash. Node props exclude the `app`/`app_hash` stamps, labels exclude
/// the alias carriers, edge props exclude `pim-alias`. Live nodes without
/// an alias get a generated `pim-anon-<n>` alias (by node id order).
/// Instantiating the output yields a **new** instance (C5.4).
///
/// Refused: `ambiguous_alias` / `invalid_alias` carriers; a scoped alias
/// (`scope/alias`, process instances) is `unsupported` in this version.
pub fn export_definition(inst: &Instance) -> Result<Vec<u8>, DocumentError> {
    let map = inst.try_aliases()?;
    let diags = map.diagnostics();
    if !diags.is_empty() {
        return Err(DocumentError::Diagnostics(diags));
    }
    let ns = inst.ns();
    let store = &inst.store;
    let live: Vec<&pim_core::Node> = store.nodes(&ns).filter(|n| !n.tombstoned).collect();
    let mut alias_of: BTreeMap<NodeId, String> = BTreeMap::new();
    for (a, ids) in &map.nodes {
        if !is_alias(a) {
            return Err(DocumentError::Unsupported(format!(
                "exporting the scoped alias `{a}` as a definition is not available in this version"
            )));
        }
        alias_of.insert(ids[0], a.clone());
    }
    let taken: BTreeSet<String> = map.nodes.keys().chain(map.edges.keys()).cloned().collect();
    let mut used = taken.clone();
    let mut next = 1usize;
    let mut fresh = |used: &mut BTreeSet<String>| loop {
        let a = format!("pim-anon-{next}");
        next += 1;
        if used.insert(a.clone()) {
            return a;
        }
    };
    for n in &live {
        alias_of.entry(n.id).or_insert_with(|| fresh(&mut used));
    }

    let mut nodes: Vec<(&String, &pim_core::Node)> =
        live.iter().map(|n| (&alias_of[&n.id], *n)).collect();
    nodes.sort_by(|a, b| a.0.cmp(b.0));
    let mut out = String::from("(pim {:format :pim/document :version 1 :role :definition");
    if let Some(id) = &inst.loaded.definition_id {
        out.push_str(&format!(" :id {}", print_string(id)));
    }
    out.push_str("}\n");
    let app = inst.app();
    out.push_str(&format!(
        "  (namespace {} {{:app {} :app_hash {}}}",
        print_name(inst.namespace()),
        print_name(&app.name),
        print_string(&app.hash)
    ));
    let mut labels = Vec::new();
    let mut edges = Vec::new();
    let mut refs = Vec::new();
    for (alias, n) in &nodes {
        let mut props: BTreeMap<String, Value> = n
            .props
            .iter()
            .filter(|(k, _)| k.as_str() != STAMP_APP && k.as_str() != STAMP_APP_HASH)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        // The snapshot holds the effective status (a closed node's `status`
        // prop may still read e.g. `in_progress`; the lifecycle wins).
        //
        // Closed-status equivalence: a node closed by an `Op::Close` is
        // exported as `:status "closed"`. Re-instantiated, it is a node whose
        // `status` prop is `"closed"` while its core lifecycle is open.
        // `AppSpec::effective_status` returns `"closed"` for both (the prop
        // string wins over an open lifecycle), so readiness, `done_statuses`
        // and every status-based query treat them identically. What differs
        // is history, which a definition never carries: `closed_at`,
        // `close_reason` and the core `Node::status` field. Reopening either
        // goes through the app's `reopen` command (`status` -> `open`).
        props.insert(
            pim_core::appspec::STATUS_PROP.into(),
            Value::from(crate::node::status_of(n)),
        );
        out.push_str(&format!(
            "\n    (node {alias} {}{})",
            print_kind(&n.kind),
            props_text(&props)?
        ));
        for l in n
            .labels
            .iter()
            .filter(|l| !l.starts_with(ALIAS_LABEL_PREFIX))
        {
            labels.push(format!("\n    (label {alias} {})", print_string(l)));
        }
        for e in store.projection().edges_out(&n.id) {
            let Some(to) = alias_of.get(&e.to) else {
                continue; // the far end is tombstoned or in another namespace
            };
            let ealias = match e.props.get(EDGE_ALIAS_PROP) {
                Some(Value::String(a)) => a.clone(),
                _ => fresh(&mut used),
            };
            let props: BTreeMap<String, Value> = e
                .props
                .iter()
                .filter(|(k, _)| k.as_str() != EDGE_ALIAS_PROP)
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            edges.push((
                ealias.clone(),
                format!(
                    "\n    (edge {ealias} {} {alias} {to}{})",
                    print_kind(&e.ty),
                    props_text(&props)?
                ),
            ));
        }
        for r in &n.refs {
            let kind = print_ref_kind(&r.kind);
            let role = r
                .role
                .as_ref()
                .map(|x| format!(" {{:role {}}}", print_string(x)))
                .unwrap_or_default();
            refs.push((
                (
                    (*alias).clone(),
                    kind.clone(),
                    r.target.clone(),
                    r.role.clone(),
                ),
                format!(
                    "\n    (ref {alias} {kind} {}{role})",
                    print_string(&r.target)
                ),
            ));
        }
    }
    edges.sort();
    refs.sort();
    for l in labels {
        out.push_str(&l);
    }
    for (_, e) in edges {
        out.push_str(&e);
    }
    for (_, r) in refs {
        out.push_str(&r);
    }
    out.push_str("))\n");
    Ok(out.into_bytes())
}

// -------------------------------------------------------------- validate

/// What [`validate`] found valid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Validated {
    /// A compiled `:definition` (namespace, app name, semantic hash).
    Definition {
        /// Namespace.
        namespace: String,
        /// Bound app name.
        app: String,
        /// Semantic hash.
        semantic_sha256: String,
    },
    /// A fully checked `:instance` (C11.3 steps 1–9).
    Instance {
        /// Instance id.
        id: String,
        /// User namespace.
        namespace: String,
        /// Revision.
        frontier: String,
        /// Number of events.
        events: usize,
    },
    /// A compiled `:app-definition` (P5, Option A).
    AppDefinition {
        /// `[app] name`.
        name: String,
        /// `[app] version`.
        version: u32,
        /// ADR 0012 hash of the generated canonical TOML.
        app_hash: String,
        /// sha256 of the EDN source.
        source_sha256: String,
    },
}

/// Validate a document of any role (C5.2): a `:definition` is compiled
/// against `catalog`; an `:instance` gets every document-local C11.3 check
/// plus the closure check (it is resumed into a throwaway store; the app
/// comes from its own `_config`, not the catalog); an `:app-definition` is
/// compiled to its AppSpec and checked against this front end's builtins
/// (P5).
pub fn validate(bytes: &[u8], catalog: &AppCatalog) -> Result<Validated, DocumentError> {
    let cst = pim_document::parse(bytes).map_err(one)?;
    let env = pim_document::read_envelope(&cst).map_err(one)?;
    match env.role {
        Role::Definition => {
            let c = pim_document::compile_definition(bytes, catalog)?;
            Ok(Validated::Definition {
                namespace: c.definition.namespace.clone(),
                app: c.definition.app.name.clone(),
                semantic_sha256: c.semantic_hash,
            })
        }
        Role::Instance => {
            let (inst, doc) = resume_checked(
                bytes,
                &ResumeOptions::new("validate").with_replica("pim-doc-validate"),
            )?;
            Ok(Validated::Instance {
                id: inst.loaded.instance_id.clone(),
                namespace: inst.loaded.namespace.clone(),
                frontier: doc.frontier.clone(),
                events: doc.event_count(),
            })
        }
        Role::AppDefinition => {
            let c = super::appdef::compile_app(bytes)?;
            Ok(Validated::AppDefinition {
                name: c.spec.app.name.clone(),
                version: c.spec.app.version,
                app_hash: c.app_hash,
                source_sha256: c.source_sha256,
            })
        }
    }
}
