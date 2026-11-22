//! Vocabulary and app resolution (contracts.md C3, C6.1–C6.3).
//!
//! * **App resolution** uses only a caller-supplied [`AppCatalog`] of app
//!   document *bytes*. This crate never reads a file or the network to find an
//!   app, and a document cannot name a path or URL (`app_locator_unsupported`).
//!   The app identity is (name, blake2b-256 hex of the exact bytes), computed
//!   exactly like `pim-app`'s `config::spec_hash` (ADR 0012).
//! * **Forms** come from four sources that must be pairwise disjoint
//!   (`form_name_collision`, C3.5): structural forms, generic forms (`node`,
//!   `edge`, `label`, `ref`), app-derived forms (one per declared kind and
//!   edge type whose name is a plain symbol) and the built-in, data-only alias
//!   tables keyed by app name ([`ISSUE_ALIASES`]; the C12 process vocabulary
//!   [`PROCESS_VOCABULARY`] applies to the catalog app named `process`,
//!   shipped since P6; bundled as `apps/process.app.edn`).
//! * Alias-table targets must be declared by the app (`vocabulary_mismatch`),
//!   and an app may not declare the label set `pim-alias`
//!   (`reserved_label_set`). These checks run before any declaration is read.

use std::collections::{BTreeMap, BTreeSet};

use blake2::digest::consts::U32;
use blake2::{Blake2b, Digest};
use pim_core::AppSpec;

use crate::diag::{Code, Diagnostic, Span, sort_diagnostics};
use crate::profile::{is_alias, is_form_name};
use crate::syntax::{Cst, CstId, NodeKind};

/// blake2b-256 hex of an app document's exact bytes (ADR 0012 app hash;
/// identical to `pim_app::config::spec_hash`).
pub fn app_hash(bytes: &[u8]) -> String {
    let mut h = Blake2b::<U32>::new();
    h.update(bytes);
    hex::encode(h.finalize())
}

/// One app document in a catalog.
#[derive(Clone, Debug)]
pub struct AppDocument {
    /// `[app] name`.
    pub name: String,
    /// `[app] version`.
    pub version: u32,
    /// blake2b-256 hex of `text`.
    pub hash: String,
    /// The exact document text (pinned into `_config` at instantiate, P2).
    pub text: String,
    /// The parsed spec.
    pub spec: AppSpec,
    /// sha256 hex of the EDN app-definition source this entry was compiled
    /// from (P5 Option A); `None` for a TOML document.
    pub source_sha256: Option<String>,
    /// A historical revision (ADR 0020): resolved only by an explicit
    /// `:app_hash` pin, never by name alone.
    pub pinned_only: bool,
}

/// Why app bytes could not be added to a catalog. This is a caller error,
/// not a document diagnostic.
#[derive(Debug)]
pub enum CatalogError {
    /// The bytes are not UTF-8.
    NotUtf8,
    /// `AppSpec::from_toml` refused the document.
    Spec(pim_core::Error),
    /// An `:app-definition` document did not compile (§D diagnostics).
    Document(Vec<Diagnostic>),
}

impl std::fmt::Display for CatalogError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CatalogError::NotUtf8 => f.write_str("app document is not UTF-8"),
            CatalogError::Spec(e) => write!(f, "app document rejected: {e}"),
            CatalogError::Document(ds) => {
                write!(f, "app-definition rejected:")?;
                for d in ds {
                    write!(f, " [{}] {}", d.code, d.message)?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for CatalogError {}

/// Closed set of app documents a resolution may use (C6.2). Entries are
/// unique by (name, hash).
#[derive(Clone, Debug, Default)]
pub struct AppCatalog {
    entries: Vec<AppDocument>,
}

impl AppCatalog {
    /// An empty catalog.
    pub fn new() -> AppCatalog {
        AppCatalog::default()
    }

    /// The embedded shipped apps (`issue`, `guidance`, `provenance`,
    /// `process`), compiled from the bundled `apps/*.app.edn` definitions
    /// ([`crate::bundled`]): each entry is the canonical AppSpec TOML, hashed
    /// by its exact bytes, with the EDN source hash as
    /// [`AppDocument::source_sha256`] (as for any EDN app-definition).
    /// Built once and cloned.
    pub fn embedded() -> AppCatalog {
        static EMBEDDED: std::sync::OnceLock<AppCatalog> = std::sync::OnceLock::new();
        EMBEDDED
            .get_or_init(|| {
                let mut c = AppCatalog::new();
                for name in crate::bundled::PUBLIC_APPS {
                    let a = crate::bundled::shipped_app(name)
                        .unwrap_or_else(|| panic!("invariant: shipped app {name} is bundled"));
                    c.insert(
                        &a.toml,
                        a.spec.clone(),
                        Some(a.source_sha256.clone()),
                        false,
                    );
                }
                for a in crate::bundled::historical_apps() {
                    c.insert(&a.toml, a.spec.clone(), Some(a.source_sha256.clone()), true);
                }
                c
            })
            .clone()
    }

    /// Add app document bytes. Identical (name, hash) entries are kept once.
    pub fn add(&mut self, bytes: &[u8]) -> Result<&AppDocument, CatalogError> {
        let text = std::str::from_utf8(bytes).map_err(|_| CatalogError::NotUtf8)?;
        let spec = AppSpec::from_toml(text).map_err(CatalogError::Spec)?;
        Ok(self.insert(text, spec, None, false))
    }

    /// Add an EDN `:app-definition` document (P5, Option A): it is compiled
    /// to canonical AppSpec TOML, and the entry is that TOML (its hash is
    /// the ADR 0012 app hash of the generated TOML). The EDN source hash is
    /// kept as [`AppDocument::source_sha256`].
    ///
    /// **First source wins:** entries are unique by (name, hash), so when the
    /// same TOML is already present (added as TOML, or from another EDN
    /// source compiling to the same TOML) the existing entry is returned
    /// unchanged, with its original `source_sha256` (possibly `None`).
    ///
    /// **Layering:** this checks the document and the AppSpec structure only.
    /// Front-end builtin checks are not run here; use
    /// `pim_app::document::appdef::add_app_definition`, which runs them.
    pub fn add_app_definition(&mut self, bytes: &[u8]) -> Result<&AppDocument, CatalogError> {
        let c = crate::appdef::compile_app_definition(bytes).map_err(CatalogError::Document)?;
        Ok(self.insert(&c.toml, c.spec, Some(c.source_sha256), false))
    }

    /// Builder form of [`AppCatalog::add_app_definition`].
    pub fn with_app_definition(mut self, bytes: &[u8]) -> Result<AppCatalog, CatalogError> {
        self.add_app_definition(bytes)?;
        Ok(self)
    }

    fn insert(
        &mut self,
        text: &str,
        spec: AppSpec,
        source: Option<String>,
        pinned_only: bool,
    ) -> &AppDocument {
        let hash = app_hash(text.as_bytes());
        let pos = match self
            .entries
            .iter()
            .position(|e| e.name == spec.app.name && e.hash == hash)
        {
            Some(i) => i,
            None => {
                self.entries.push(AppDocument {
                    name: spec.app.name.clone(),
                    version: spec.app.version,
                    hash,
                    text: text.to_string(),
                    spec,
                    source_sha256: source,
                    pinned_only,
                });
                self.entries.len() - 1
            }
        };
        &self.entries[pos]
    }

    /// Add a copy of an entry of another catalog, keeping its EDN source
    /// hash. Identical (name, hash) entries are kept once.
    pub fn add_document(&mut self, doc: &AppDocument) -> &AppDocument {
        self.insert(
            &doc.text,
            doc.spec.clone(),
            doc.source_sha256.clone(),
            doc.pinned_only,
        )
    }

    /// Builder form of [`AppCatalog::add`].
    pub fn with(mut self, bytes: &[u8]) -> Result<AppCatalog, CatalogError> {
        self.add(bytes)?;
        Ok(self)
    }

    /// All entries, in insertion order.
    pub fn entries(&self) -> &[AppDocument] {
        &self.entries
    }
}

/// The app reference written in a namespace header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppRef {
    /// App name.
    pub name: String,
    /// Span of the `:app` value.
    pub name_span: Span,
    /// Pinned `:app_hash` and its span.
    pub pinned: Option<(String, Span)>,
}

/// The app a namespace is bound to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedApp {
    /// App name.
    pub name: String,
    /// `[app] version`.
    pub version: u32,
    /// blake2b-256 hex of the app document.
    pub hash: String,
    /// True if the document pinned `:app_hash`.
    pub pinned: bool,
    /// The exact app document text.
    pub text: String,
    /// Span of the `:app` value.
    pub span: Span,
    /// sha256 hex of the EDN app-definition the app was compiled from, if
    /// any (recorded as the optional `edn_source_sha256` prop of the
    /// `_config` appspec node).
    pub source_sha256: Option<String>,
}

/// Read a namespace header `{:app NAME [:app_hash HEX64]}` (C6.1, C6.2).
/// All header problems are returned together.
pub fn read_app_ref(cst: &Cst, header: CstId) -> Result<AppRef, Vec<Diagnostic>> {
    let mut diags = Vec::new();
    let mut name = None;
    let mut pinned = None;
    for (k, v) in cst.map_entries(header) {
        match cst.keyword(k) {
            Some("app") => match app_name(cst, v) {
                Ok(n) => name = Some((n, cst.node(v).span)),
                Err(d) => diags.push(d),
            },
            Some("app_hash") => {
                let span = cst.node(v).span;
                match cst.string(v) {
                    Some(h) if h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()) => {
                        pinned = Some((h.to_string(), span));
                    }
                    _ => diags.push(Diagnostic::at(
                        Code::InvalidAppHash,
                        span,
                        "`:app_hash` must be a string of 64 hex digits",
                    )),
                }
            }
            _ => diags.push(Diagnostic::at(
                Code::UnknownHeaderKey,
                cst.node(k).span,
                format!("unknown namespace header key `{}`", cst.source(k)),
            )),
        }
    }
    let has_app = cst
        .map_entries(header)
        .iter()
        .any(|(k, _)| cst.keyword(*k) == Some("app"));
    if !has_app {
        diags.push(Diagnostic::at(
            Code::AppRequired,
            cst.node(header).span,
            "namespace header has no `:app`; generic unbound mode is not supported",
        ));
    }
    match name {
        Some((name, name_span)) if diags.is_empty() => Ok(AppRef {
            name,
            name_span,
            pinned,
        }),
        _ => {
            sort_diagnostics(&mut diags);
            Err(diags)
        }
    }
}

fn app_name(cst: &Cst, v: CstId) -> Result<String, Diagnostic> {
    let span = cst.node(v).span;
    let text = match &cst.node(v).kind {
        NodeKind::Symbol(s) | NodeKind::String(s) => s.as_str(),
        other => {
            return Err(Diagnostic::at(
                Code::BadArgument,
                span,
                format!(
                    "`:app` must be a symbol or string, not a {}",
                    other.describe()
                ),
            ));
        }
    };
    // A path, URL or document file name is a locator, never an app name.
    let file_like = [".toml", ".edn", ".pim"].iter().any(|e| text.ends_with(e));
    if text.contains(['/', '\\', ':']) || file_like {
        return Err(Diagnostic::at(
            Code::AppLocatorUnsupported,
            span,
            format!("`:app` must name a catalog app, not a path or URL: {text:?}"),
        ));
    }
    if !is_alias(text) {
        return Err(Diagnostic::at(
            Code::BadArgument,
            span,
            format!("invalid app name {text:?}"),
        ));
    }
    Ok(text.to_string())
}

/// Resolve an app reference against the catalog (C6.3).
pub fn resolve_app<'c>(catalog: &'c AppCatalog, r: &AppRef) -> Result<&'c AppDocument, Diagnostic> {
    // Historical revisions resolve only by an explicit pin (ADR 0020).
    let named: Vec<&AppDocument> = catalog
        .entries
        .iter()
        .filter(|e| e.name == r.name && (r.pinned.is_some() || !e.pinned_only))
        .collect();
    if named.is_empty() {
        return Err(Diagnostic::at(
            Code::AppUnresolved,
            r.name_span,
            format!("app `{}` is not in the catalog", r.name),
        ));
    }
    match &r.pinned {
        Some((h, span)) => named.into_iter().find(|e| &e.hash == h).ok_or_else(|| {
            Diagnostic::at(
                Code::AppHashMismatch,
                *span,
                format!(
                    "pinned app_hash does not match any catalog document of app `{}`",
                    r.name
                ),
            )
        }),
        None if named.len() > 1 => Err(Diagnostic::at(
            Code::AppAmbiguous,
            r.name_span,
            format!(
                "{} catalog documents are named `{}`; pin `:app_hash`",
                named.len(),
                r.name
            ),
        )),
        None => Ok(named[0]),
    }
}

/// Target of a data-only alias form (C3.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AliasTarget {
    /// `(FORM ALIAS PROPS?)` declares a node of this kind.
    Kind(&'static str),
    /// `(FORM ALIAS A B PROPS?)` declares an edge of this type, with `from` /
    /// `to` the index (0 = A, 1 = B) of the endpoint argument.
    Edge {
        /// Edge type.
        ty: &'static str,
        /// Argument role names, for messages.
        args: [&'static str; 2],
        /// Index of the `from` argument.
        from: usize,
        /// Index of the `to` argument.
        to: usize,
    },
}

/// One alias form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AliasEntry {
    /// Form name.
    pub form: &'static str,
    /// What it declares.
    pub target: AliasTarget,
}

/// A scope form (C12): `(FORM ALIAS PROPS? ELEMENT...)` declares a node of
/// `kind`; each node declared inside gets a generated `membership_edge` edge
/// element→scope with alias `<scope>/<element>#<membership_edge>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScopeSpec {
    /// Form name.
    pub form: &'static str,
    /// Node kind of the scope node.
    pub kind: &'static str,
    /// Generated membership edge type.
    pub membership_edge: &'static str,
}

/// A built-in, data-only vocabulary table for one app name (C3.4; B-3 decides
/// where tables for other apps live).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AliasTable {
    /// App name the table applies to.
    pub app: &'static str,
    /// Alias forms.
    pub entries: &'static [AliasEntry],
    /// Optional scope form.
    pub scope: Option<ScopeSpec>,
    /// Known constructs outside the profile (`unsupported_bpmn_construct`).
    pub unsupported: &'static [&'static str],
}

/// Issue-app aliases (C3.4): `issue` = kind `task`;
/// `(depends-on A DEPENDENT PREREQUISITE)` = `blocks` DEPENDENT→PREREQUISITE;
/// `(contains A CONTAINER MEMBER)` = `parent-child` MEMBER→CONTAINER.
pub const ISSUE_ALIASES: AliasTable = AliasTable {
    app: "issue",
    entries: &[
        AliasEntry {
            form: "issue",
            target: AliasTarget::Kind("task"),
        },
        AliasEntry {
            form: "depends-on",
            target: AliasTarget::Edge {
                ty: "blocks",
                args: ["dependent", "prerequisite"],
                from: 0,
                to: 1,
            },
        },
        AliasEntry {
            form: "contains",
            target: AliasTarget::Edge {
                ty: "parent-child",
                args: ["container", "member"],
                from: 1,
                to: 0,
            },
        },
    ],
    scope: None,
    unsupported: &[],
};

/// The C12 process vocabulary (B-6 accepted for the plan's bounded P6
/// slice). Applies only to a catalog app named `process` (the shipped
/// `apps/process.app.edn`, or a caller-supplied one). Definitions under it are
/// also checked by C12 profile validation ([`crate::process`]).
pub const PROCESS_VOCABULARY: AliasTable = AliasTable {
    app: "process",
    entries: &[
        AliasEntry {
            form: "start",
            target: AliasTarget::Kind("start-event"),
        },
        AliasEntry {
            form: "end",
            target: AliasTarget::Kind("end-event"),
        },
    ],
    scope: Some(ScopeSpec {
        form: "process",
        kind: "process",
        membership_edge: "element-of",
    }),
    unsupported: &[
        "parallel-gateway",
        "inclusive-gateway",
        "event-based-gateway",
        "complex-gateway",
        "sub-process",
        "subprocess",
        "call-activity",
        "event-sub-process",
        "transaction",
        "gate",
        "multi-instance",
        "loop",
        "timer-event",
        "message-event",
        "signal-event",
        "conditional-event",
        "error-event",
        "escalation-event",
        "compensation-event",
        "cancel-event",
        "terminate-event",
        "boundary-event",
        "data-object",
        "data-store",
        "association",
        "message-flow",
        "collaboration",
        "choreography",
        "pool",
        "lane",
    ],
};

/// Every built-in table.
pub const BUILTIN_TABLES: &[&AliasTable] = &[&ISSUE_ALIASES, &PROCESS_VOCABULARY];

/// Structural form names (C3.1).
pub const STRUCTURAL_FORMS: &[&str] = &[
    "pim",
    "namespace",
    "app",
    "instance",
    "journal",
    "event",
    "end",
    "process",
];

/// Generic form names (C3.2).
pub const GENERIC_FORMS: &[&str] = &["node", "edge", "label", "ref"];

/// The label set name an app may not declare (C3.5).
pub const RESERVED_LABEL_SET: &str = "pim-alias";

/// What a form head declares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormDef {
    /// `(node ALIAS KIND PROPS?)`
    GenericNode,
    /// `(edge ALIAS TYPE FROM TO PROPS?)`
    GenericEdge,
    /// `(label TARGET "text")`
    Label,
    /// `(ref TARGET REFKIND "locator" OPTS?)`
    Ref,
    /// `(FORM ALIAS PROPS?)`: a node of `kind`.
    Node {
        /// Node kind.
        kind: String,
    },
    /// `(FORM ALIAS A B PROPS?)`: an edge of `ty`.
    Edge {
        /// Edge type.
        ty: String,
        /// Index (0 = A, 1 = B) of the `from` argument.
        from: usize,
        /// Index of the `to` argument.
        to: usize,
    },
    /// A scope form (C12).
    Scope(ScopeSpec),
    /// A known construct outside the profile.
    Unsupported,
}

/// The resolved vocabulary of one namespace.
#[derive(Clone, Debug)]
pub struct Vocabulary {
    /// The bound app.
    pub app: ResolvedApp,
    /// The bound app's spec.
    pub spec: AppSpec,
    forms: BTreeMap<String, FormDef>,
    structural: BTreeSet<&'static str>,
}

impl Vocabulary {
    /// The definition of a form head, if any.
    pub fn form(&self, name: &str) -> Option<&FormDef> {
        self.forms.get(name)
    }

    /// True if `name` is a structural form (never a declaration).
    pub fn is_structural(&self, name: &str) -> bool {
        self.structural.contains(name)
    }

    /// All declaration form names.
    pub fn form_names(&self) -> impl Iterator<Item = &str> {
        self.forms.keys().map(String::as_str)
    }
}

/// Build the vocabulary for a resolved app and run the C3.5 checks. Every
/// diagnostic is anchored at the `:app` value.
pub fn build_vocabulary(doc: &AppDocument, r: &AppRef) -> Result<Vocabulary, Vec<Diagnostic>> {
    let span = r.name_span;
    let spec = &doc.spec;
    let mut diags = Vec::new();
    if spec.label_sets.iter().any(|l| l.name == RESERVED_LABEL_SET) {
        diags.push(Diagnostic::at(
            Code::ReservedLabelSet,
            span,
            format!(
                "app `{}` declares the reserved label set `{RESERVED_LABEL_SET}`",
                doc.name
            ),
        ));
    }
    let table = BUILTIN_TABLES.iter().find(|t| t.app == doc.name).copied();
    let has_kind = |k: &str| spec.kinds.iter().any(|x| x.name == k);
    let has_edge = |t: &str| spec.edge_types.iter().any(|x| x.name == t);
    let mismatch = |what: &str, form: &str| {
        Diagnostic::at(
            Code::VocabularyMismatch,
            span,
            format!(
                "alias form `{form}` targets {what}, which app `{}` does not declare",
                doc.name
            ),
        )
        .with_form(form)
    };
    // (name, category, definition)
    let mut cands: Vec<(String, &'static str, Option<FormDef>)> = Vec::new();
    let mut claimed: BTreeSet<&'static str> = BTreeSet::new();
    let mut scope_kind = None;
    if let Some(t) = table {
        for e in t.entries {
            claimed.insert(e.form);
            let def = match e.target {
                AliasTarget::Kind(k) => {
                    if !has_kind(k) {
                        diags.push(mismatch(&format!("kind `{k}`"), e.form));
                    }
                    FormDef::Node { kind: k.into() }
                }
                AliasTarget::Edge { ty, from, to, .. } => {
                    if !has_edge(ty) {
                        diags.push(mismatch(&format!("edge type `{ty}`"), e.form));
                    }
                    FormDef::Edge {
                        ty: ty.into(),
                        from,
                        to,
                    }
                }
            };
            cands.push((e.form.into(), "an alias form", Some(def)));
        }
        if let Some(s) = t.scope {
            claimed.insert(s.form);
            scope_kind = Some(s.kind);
            if !has_kind(s.kind) {
                diags.push(mismatch(&format!("kind `{}`", s.kind), s.form));
            }
            if !has_edge(s.membership_edge) {
                diags.push(mismatch(
                    &format!("edge type `{}`", s.membership_edge),
                    s.form,
                ));
            }
            cands.push((s.form.into(), "a scope form", Some(FormDef::Scope(s))));
        }
        for u in t.unsupported {
            claimed.insert(u);
            cands.push((
                (*u).into(),
                "a known unsupported construct",
                Some(FormDef::Unsupported),
            ));
        }
    }
    // Structural names the active vocabulary declares itself (C12 `process`
    // scope and `end` alias) are not structural inside its namespace body.
    let structural: BTreeSet<&'static str> = STRUCTURAL_FORMS
        .iter()
        .copied()
        .filter(|s| !claimed.contains(s))
        .collect();
    for s in &structural {
        cands.push(((*s).into(), "a structural form", None));
    }
    for (g, def) in GENERIC_FORMS.iter().zip([
        FormDef::GenericNode,
        FormDef::GenericEdge,
        FormDef::Label,
        FormDef::Ref,
    ]) {
        cands.push(((*g).into(), "a generic form", Some(def)));
    }
    for k in &spec.kinds {
        if is_form_name(&k.name) && scope_kind != Some(k.name.as_str()) {
            cands.push((
                k.name.clone(),
                "an app kind",
                Some(FormDef::Node {
                    kind: k.name.clone(),
                }),
            ));
        }
    }
    for e in &spec.edge_types {
        if is_form_name(&e.name) {
            cands.push((
                e.name.clone(),
                "an app edge type",
                Some(FormDef::Edge {
                    ty: e.name.clone(),
                    from: 0,
                    to: 1,
                }),
            ));
        }
    }
    let mut by_name: BTreeMap<&str, Vec<&'static str>> = BTreeMap::new();
    for (n, cat, _) in &cands {
        by_name.entry(n.as_str()).or_default().push(cat);
    }
    for (n, cats) in &by_name {
        if cats.len() > 1 {
            diags.push(
                Diagnostic::at(
                    Code::FormNameCollision,
                    span,
                    format!("form name `{n}` is claimed by {}", cats.join(" and ")),
                )
                .with_form(*n),
            );
        }
    }
    if !diags.is_empty() {
        sort_diagnostics(&mut diags);
        return Err(diags);
    }
    let forms = cands
        .into_iter()
        .filter_map(|(n, _, d)| d.map(|d| (n, d)))
        .collect();
    Ok(Vocabulary {
        app: ResolvedApp {
            name: doc.name.clone(),
            version: doc.version,
            hash: doc.hash.clone(),
            pinned: r.pinned.is_some(),
            text: doc.text.clone(),
            span,
            source_sha256: doc.source_sha256.clone(),
        },
        spec: spec.clone(),
        forms,
        structural,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_issue_hash_is_the_compiled_toml_hash() {
        let c = AppCatalog::embedded();
        let issue = &c.entries()[0];
        let bundled = crate::bundled::shipped_app("issue").unwrap();
        assert_eq!(issue.text, bundled.toml);
        assert_eq!(issue.hash, app_hash(bundled.toml.as_bytes()));
        assert_eq!(
            issue.source_sha256.as_deref(),
            Some(bundled.source_sha256.as_str())
        );
        // Not the historical raw-TOML hash (ADR 0012 hashes the exact bytes).
        assert_ne!(
            issue.hash,
            "6756aa8d567d2049980ecea6f36a0fbf49f063c389c4d65b9be31804c86664c5"
        );
    }

    #[test]
    fn embedded_catalog_has_four_apps() {
        let c = AppCatalog::embedded();
        let names: Vec<&str> = c
            .entries()
            .iter()
            .filter(|e| !e.pinned_only)
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(names, ["issue", "guidance", "provenance", "process"]);
        // ADR 0020: historical revisions are pin-only entries.
        let pinned: Vec<(&str, u32)> = c
            .entries()
            .iter()
            .filter(|e| e.pinned_only)
            .map(|e| (e.name.as_str(), e.version))
            .collect();
        assert_eq!(pinned, [("process", 1)]);
    }
}
