//! Declarations and resolution (ADR 0014).
//!
//! 1. **Collect** every declaration with its span. Nodes and edges share one
//!    alias space per scope. A re-declared alias is `duplicate_alias` (the
//!    first declaration wins and is given as `related`); an inner-scope alias
//!    may not shadow an outer one.
//! 2. **Resolve** references after collection, so forward references work. A
//!    bare symbol resolves in its scope, then each enclosing scope; `S/A`
//!    resolves only inside scope `S`. Edge endpoints and label/ref targets
//!    must name nodes.
//!
//! The result is the resolved graph input ([`Definition`]): aliases resolved,
//! app vocabulary applied, values as JSON, everything in canonical order.
//! All diagnostics of this layer are collected and sorted (§D).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use pim_core::{Props, RefKind};

use crate::diag::{Code, Diagnostic, Span, sort_diagnostics};
use crate::envelope::Envelope;
use crate::profile::{
    ALIAS_LABEL_PREFIX, EDGE_RESERVED_PROPS, NODE_RESERVED_PROPS, is_alias, prop_value_nodes,
    props_to_json, value_to_json,
};
use crate::syntax::{Cst, CstId, NodeKind};
use crate::vocab::{
    AppCatalog, FormDef, GENERIC_FORMS, ResolvedApp, STRUCTURAL_FORMS, ScopeSpec, Vocabulary,
    build_vocabulary, read_app_ref, resolve_app,
};

/// A declared label.
#[derive(Clone, Debug, PartialEq)]
pub struct LabelDecl {
    /// Label text.
    pub label: String,
    /// The `(label ...)` form.
    pub span: Span,
}

/// A resolved node declaration.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeDecl {
    /// Qualified alias (`a` or `scope/a`).
    pub alias: String,
    /// Node kind.
    pub kind: String,
    /// Authored props (C1.6 values; no stamps, no injected status).
    pub props: Props,
    /// Declared labels, sorted by text (the alias carrier is not included).
    pub labels: Vec<LabelDecl>,
    /// Head symbol of the declaring form.
    pub form: String,
    /// The declaring form (its start is the opening paren).
    pub span: Span,
    /// The alias symbol.
    pub alias_span: Span,
    /// Enclosing scope alias, if declared inside a scope form.
    pub scope: Option<String>,
    /// The PROPS map node, if written.
    pub props_node: Option<CstId>,
    /// Value node of each authored prop (for span-based edits).
    pub prop_nodes: BTreeMap<String, CstId>,
}

/// A resolved edge declaration.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeDecl {
    /// Qualified alias.
    pub alias: String,
    /// Edge type.
    pub ty: String,
    /// Qualified alias of the `from` node.
    pub from: String,
    /// Qualified alias of the `to` node.
    pub to: String,
    /// Authored props (no `pim-alias` carrier).
    pub props: Props,
    /// Head symbol of the declaring form (or the scope form for generated
    /// membership edges).
    pub form: String,
    /// The declaring form (for a generated edge: the element's form).
    pub span: Span,
    /// True for a generated membership edge (C12).
    pub generated: bool,
    /// Value node of each authored prop (for value-anchored diagnostics).
    pub prop_nodes: BTreeMap<String, CstId>,
}

/// A resolved external reference (C3.2).
#[derive(Clone, Debug, PartialEq)]
pub struct RefDecl {
    /// Qualified alias of the target node.
    pub target: String,
    /// Reference kind.
    pub kind: RefKind,
    /// Locator, verbatim (never resolved).
    pub locator: String,
    /// Optional role.
    pub role: Option<String>,
    /// The `(ref ...)` form.
    pub span: Span,
}

/// Resolved graph input of a `:definition` document (C2.3 layer 3).
#[derive(Clone, Debug)]
pub struct Definition {
    /// Header `:id`.
    pub id: Option<String>,
    /// Header `:doc`.
    pub doc: Option<String>,
    /// Runtime namespace name.
    pub namespace: String,
    /// Span of the namespace symbol.
    pub namespace_span: Span,
    /// The bound app.
    pub app: ResolvedApp,
    /// Nodes sorted by qualified alias.
    pub nodes: Vec<NodeDecl>,
    /// Edges sorted by qualified alias (generated edges included).
    pub edges: Vec<EdgeDecl>,
    /// Refs sorted by (target, kind, locator, role).
    pub refs: Vec<RefDecl>,
}

impl Definition {
    /// The node with this qualified alias.
    pub fn node(&self, alias: &str) -> Option<&NodeDecl> {
        self.nodes.iter().find(|n| n.alias == alias)
    }

    /// The edge with this qualified alias.
    pub fn edge(&self, alias: &str) -> Option<&EdgeDecl> {
        self.edges.iter().find(|e| e.alias == alias)
    }
}

/// True if `s` is a valid runtime namespace name (C4.9: the
/// `pim_app::config::validate_namespace_name` rule, and `_config` is reserved).
pub fn is_namespace_name(s: &str) -> bool {
    !s.is_empty()
        && s != "_config"
        && !s.starts_with('.')
        && !s.ends_with(".lock")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Resolve the body of a `:definition` document.
pub fn resolve_definition(
    cst: &Cst,
    env: &Envelope,
    catalog: &AppCatalog,
) -> Result<Definition, Vec<Diagnostic>> {
    let mut diags = Vec::new();
    let mut ns_form = None;
    let mut misplaced = Vec::new();
    for &b in &env.body {
        if cst.head_symbol(b) == Some("namespace") {
            if ns_form.is_none() {
                ns_form = Some(b);
            } else {
                diags.push(
                    Diagnostic::at(
                        Code::MultiNamespaceUnsupported,
                        cst.node(b).span,
                        "a v1 definition holds exactly one namespace",
                    )
                    .with_form("namespace"),
                );
            }
        } else {
            misplaced.push(b);
        }
    }
    let finish = |mut diags: Vec<Diagnostic>, vocab: Option<&Vocabulary>| {
        for &m in &misplaced {
            diags.push(misplaced_form(cst, m, vocab));
        }
        sort_diagnostics(&mut diags);
        Err(diags)
    };
    let Some(ns) = ns_form else {
        diags.push(
            Diagnostic::at(
                Code::BadArity,
                cst.node(env.pim).span,
                "a `:definition` document needs exactly one `namespace` form",
            )
            .with_form("pim"),
        );
        return finish(diags, None);
    };
    let items = cst.children(ns);
    if items.len() < 3 {
        diags.push(
            Diagnostic::at(
                Code::BadArity,
                cst.node(ns).span,
                format!(
                    "`namespace` expects at least 2 args, got {}",
                    items.len() - 1
                ),
            )
            .with_form("namespace"),
        );
        return finish(diags, None);
    }
    let (ns_sym, header) = (items[1], items[2]);
    let namespace = match cst.symbol(ns_sym) {
        Some(s) if is_namespace_name(s) => Some(s.to_string()),
        _ => {
            diags.push(
                Diagnostic::at(
                    Code::BadArgument,
                    cst.node(ns_sym).span,
                    format!(
                        "namespace name must be a symbol matching [A-Za-z0-9._-]+ (not `_config`), got `{}`",
                        cst.source(ns_sym)
                    ),
                )
                .with_form("namespace"),
            );
            None
        }
    };
    if cst.node(header).kind != NodeKind::Map {
        diags.push(
            Diagnostic::at(
                Code::BadArgument,
                cst.node(header).span,
                "namespace header must be a map `{:app NAME}`",
            )
            .with_form("namespace"),
        );
        return finish(diags, None);
    }
    let app_ref = match read_app_ref(cst, header) {
        Ok(r) => r,
        Err(ds) => {
            diags.extend(ds);
            return finish(diags, None);
        }
    };
    let doc = match resolve_app(catalog, &app_ref) {
        Ok(d) => d,
        Err(d) => {
            diags.push(d);
            return finish(diags, None);
        }
    };
    let vocab = match build_vocabulary(doc, &app_ref) {
        Ok(v) => v,
        Err(ds) => {
            diags.extend(ds);
            return finish(diags, None);
        }
    };
    let mut c = Collector::new(cst, &vocab);
    for &d in &items[3..] {
        c.collect(d, 0, Ctx::Namespace);
    }
    let (nodes, edges, refs) = c.resolve();
    diags.extend(c.diags);
    let Some(namespace) = namespace else {
        return finish(diags, Some(&vocab));
    };
    if !diags.is_empty() || !misplaced.is_empty() {
        return finish(diags, Some(&vocab));
    }
    let def = Definition {
        id: env.id.clone(),
        doc: env.doc.clone(),
        namespace,
        namespace_span: cst.node(ns_sym).span,
        app: vocab.app.clone(),
        nodes,
        edges,
        refs,
    };
    // C12 profile validation for the process app (P6), before anything can
    // be applied.
    if vocab.app.name == crate::vocab::PROCESS_VOCABULARY.app {
        let ds = crate::process::validate_definition(cst, &def);
        if !ds.is_empty() {
            return Err(ds);
        }
    }
    Ok(def)
}

fn misplaced_form(cst: &Cst, id: CstId, vocab: Option<&Vocabulary>) -> Diagnostic {
    let n = cst.node(id);
    if let Some(head) = cst.head_symbol(id) {
        let known = STRUCTURAL_FORMS.contains(&head)
            || GENERIC_FORMS.contains(&head)
            || vocab.is_some_and(|v| v.form(head).is_some());
        if !known {
            return Diagnostic::at(
                Code::UnknownForm,
                cst.node(n.children[0]).span,
                format!("unknown form `{head}`"),
            )
            .with_form(head);
        }
        return Diagnostic::at(
            Code::FormNotAllowedHere,
            n.span,
            format!("`{head}` is not allowed in a `:definition` body; only `namespace` is"),
        )
        .with_form(head);
    }
    Diagnostic::at(
        Code::FormNotAllowedHere,
        n.span,
        format!(
            "a {} is not allowed in a `:definition` body; only `namespace` is",
            n.kind.describe()
        ),
    )
}

// ---------------------------------------------------------------------------
// Collection

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EntryRef {
    Node(usize),
    Edge(usize),
    /// Alias of an unknown or unsupported form: already diagnosed, so
    /// references to it resolve silently instead of cascading.
    Placeholder,
}

struct Entry {
    r: EntryRef,
    span: Span,
}

struct Scope {
    name: Option<String>,
    parent: Option<usize>,
    entries: BTreeMap<String, Entry>,
    /// The scope form itself was a duplicate alias: references into it are
    /// already diagnosed and resolve silently.
    duplicate: bool,
}

#[derive(Clone)]
struct RefArg {
    text: String,
    span: Span,
    scope: usize,
}

enum Endpoint {
    Ref(RefArg),
    Node(usize),
}

struct RawNode {
    decl: NodeDecl,
}

struct RawEdge {
    alias: String,
    ty: String,
    from: Option<Endpoint>,
    to: Option<Endpoint>,
    props: Props,
    form: String,
    span: Span,
    generated: bool,
    /// Refused (alias, type or props failed): endpoints are resolved for
    /// diagnostics only.
    refused: bool,
    prop_nodes: BTreeMap<String, CstId>,
}

struct RawLabel {
    target: RefArg,
    /// `None` if the text was refused (target still resolved).
    text: Option<String>,
    span: Span,
}

struct RawRef {
    target: RefArg,
    /// `None` if kind, locator or options were refused (target still
    /// resolved).
    body: Option<(RefKind, String, Option<String>)>,
    span: Span,
}

/// Where a declaration appears.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ctx {
    /// Directly in the namespace body.
    Namespace,
    /// Inside a scope form; the scope node's index if it was declared.
    Scope(Option<usize>),
}

struct Collector<'a> {
    cst: &'a Cst,
    vocab: &'a Vocabulary,
    scopes: Vec<Scope>,
    nodes: Vec<RawNode>,
    edges: Vec<RawEdge>,
    labels: Vec<RawLabel>,
    refs: Vec<RawRef>,
    diags: Vec<Diagnostic>,
    /// Scope name -> scope ids (in declaration order), for `S/A` lookups.
    scope_index: HashMap<String, Vec<usize>>,
}

/// Infer the kind without resolving a path or normalizing a URL.
fn inferred_ref(locator: &str) -> Result<(RefKind, &str), &'static str> {
    if locator.trim().is_empty() {
        return Err("an inferred ref locator must not be blank");
    }
    let Some((scheme, rest)) = locator.split_once(':') else {
        return Ok((RefKind::Path, locator));
    };
    let mut bytes = scheme.bytes();
    let valid_scheme = bytes.next().is_some_and(|b| b.is_ascii_alphabetic())
        && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-'));
    let drive_path = scheme.len() == 1 && rest.starts_with(['/', '\\']) && !rest.starts_with("//");
    if !valid_scheme || drive_path {
        return Ok((RefKind::Path, locator));
    }
    if scheme.eq_ignore_ascii_case("file") {
        if rest.trim().is_empty() {
            return Err("a file: ref must include a locator");
        }
        let encoded = rest
            .as_bytes()
            .windows(3)
            .any(|w| w[0] == b'%' && w[1].is_ascii_hexdigit() && w[2].is_ascii_hexdigit());
        if !rest.starts_with("//") && !rest.contains(['?', '#']) && !encoded {
            return Ok((RefKind::Path, rest));
        }
    }
    Ok((RefKind::Url, locator))
}

/// Arity bounds: (min, max); `None` max = unbounded.
fn arity_message(name: &str, min: usize, max: Option<usize>, got: usize) -> String {
    match max {
        Some(m) if m == min => format!("`{name}` expects {min} args, got {got}"),
        Some(m) => format!("`{name}` expects {min}–{m} args, got {got}"),
        None => format!("`{name}` expects at least {min} arg, got {got}"),
    }
}

impl<'a> Collector<'a> {
    fn new(cst: &'a Cst, vocab: &'a Vocabulary) -> Self {
        Collector {
            cst,
            vocab,
            scopes: vec![Scope {
                name: None,
                parent: None,
                entries: BTreeMap::new(),
                duplicate: false,
            }],
            nodes: Vec::new(),
            edges: Vec::new(),
            labels: Vec::new(),
            refs: Vec::new(),
            diags: Vec::new(),
            scope_index: HashMap::new(),
        }
    }

    fn err(&mut self, d: Diagnostic) {
        self.diags.push(d);
    }

    fn span(&self, id: CstId) -> Span {
        self.cst.node(id).span
    }

    /// Collect one declaration in `scope`. Scope forms nest at most one
    /// level (a nested scope is refused), so this recursion is bounded at two
    /// calls regardless of input depth.
    fn collect(&mut self, id: CstId, scope: usize, ctx: Ctx) {
        let cst = self.cst;
        let n = cst.node(id);
        if n.kind != NodeKind::List {
            self.err(Diagnostic::at(
                Code::BadArgument,
                n.span,
                format!("expected a declaration form, found a {}", n.kind.describe()),
            ));
            return;
        }
        let Some(&head) = n.children.first() else {
            self.err(Diagnostic::at(
                Code::BadArgument,
                n.span,
                "an empty list is not a declaration",
            ));
            return;
        };
        let Some(name) = cst.symbol(head) else {
            self.err(Diagnostic::at(
                Code::BadArgument,
                self.span(head),
                "a declaration head must be a symbol",
            ));
            return;
        };
        let args = &n.children[1..];
        if self.vocab.is_structural(name) {
            let place = if ctx != Ctx::Namespace {
                "a scope form"
            } else {
                "a namespace body"
            };
            self.err(
                Diagnostic::at(
                    Code::FormNotAllowedHere,
                    n.span,
                    format!("`{name}` is not allowed in {place}"),
                )
                .with_form(name),
            );
            self.placeholder(args, scope);
            return;
        }
        let Some(def) = self.vocab.form(name).cloned() else {
            self.err(
                Diagnostic::at(
                    Code::UnknownForm,
                    self.span(head),
                    format!("unknown form `{name}`"),
                )
                .with_form(name),
            );
            self.placeholder(args, scope);
            return;
        };
        let arity = |min: usize, max: Option<usize>| -> Option<Diagnostic> {
            let got = args.len();
            if got < min || max.is_some_and(|m| got > m) {
                Some(
                    Diagnostic::at(Code::BadArity, n.span, arity_message(name, min, max, got))
                        .with_form(name),
                )
            } else {
                None
            }
        };
        let bounds = match &def {
            FormDef::GenericNode => (2, Some(3)),
            FormDef::Node { .. } => (1, Some(2)),
            FormDef::GenericEdge => (4, Some(5)),
            FormDef::Edge { .. } => (3, Some(4)),
            FormDef::Label => (2, Some(2)),
            FormDef::Ref if args.get(1).is_some_and(|&id| cst.string(id).is_some()) => (2, Some(3)),
            FormDef::Ref => (3, Some(4)),
            FormDef::Scope(_) => (1, None),
            FormDef::Unsupported => {
                self.err(
                    Diagnostic::at(
                        Code::UnsupportedBpmnConstruct,
                        self.span(head),
                        format!("`{name}` is a BPMN construct outside the v1 process profile"),
                    )
                    .with_form(name),
                );
                self.placeholder(args, scope);
                return;
            }
        };
        if let Some(d) = arity(bounds.0, bounds.1) {
            self.err(d);
            // Label and ref forms take a reference first, not an alias.
            if !matches!(def, FormDef::Label | FormDef::Ref) {
                self.placeholder(args, scope);
            }
            return;
        }
        match def {
            FormDef::GenericNode => {
                let kind = self.kind_arg(args[1], name, "kind");
                self.node(id, name, scope, ctx, args[0], kind, args.get(2).copied());
            }
            FormDef::Node { kind } => {
                self.node(
                    id,
                    name,
                    scope,
                    ctx,
                    args[0],
                    Some(kind),
                    args.get(1).copied(),
                );
            }
            FormDef::GenericEdge => {
                let ty = self.kind_arg(args[1], name, "edge type");
                self.edge(
                    id,
                    name,
                    scope,
                    args[0],
                    ty,
                    args[2],
                    args[3],
                    args.get(4).copied(),
                );
            }
            FormDef::Edge { ty, from, to } => {
                let ends = [args[1], args[2]];
                self.edge(
                    id,
                    name,
                    scope,
                    args[0],
                    Some(ty),
                    ends[from],
                    ends[to],
                    args.get(3).copied(),
                );
            }
            FormDef::Label => self.label(id, name, scope, args),
            FormDef::Ref => self.reference(id, name, scope, args),
            FormDef::Scope(spec) => {
                if ctx != Ctx::Namespace {
                    self.err(
                        Diagnostic::at(
                            Code::FormNotAllowedHere,
                            n.span,
                            format!("`{name}` scopes do not nest"),
                        )
                        .with_form(name),
                    );
                    self.placeholder(args, scope);
                    return;
                }
                self.scope_form(id, name, scope, args, spec);
            }
            FormDef::Unsupported => {}
        }
    }

    /// Reserve the alias of a form that was refused as a whole, so references
    /// to it do not cascade into `unresolved_reference`. A placeholder never
    /// blocks or replaces a real declaration of the same alias, in either
    /// order: it is only inserted into a free slot, and [`Self::register`]
    /// silently replaces it.
    fn placeholder(&mut self, args: &[CstId], scope: usize) {
        if let Some(s) = args.first().and_then(|a| self.cst.symbol(*a))
            && is_alias(s)
            && !self.scopes[scope].entries.contains_key(s)
        {
            let span = self.span(args[0]);
            self.scopes[scope].entries.insert(
                s.to_string(),
                Entry {
                    r: EntryRef::Placeholder,
                    span,
                },
            );
        }
    }

    fn kind_arg(&mut self, id: CstId, form: &str, what: &str) -> Option<String> {
        let cst = self.cst;
        match cst.keyword(id).or_else(|| cst.string(id)) {
            Some(s) if !s.is_empty() => Some(s.to_string()),
            _ => {
                self.err(
                    Diagnostic::at(
                        Code::BadArgument,
                        self.span(id),
                        format!("`{form}` {what} must be a non-empty keyword or string"),
                    )
                    .with_form(form),
                );
                None
            }
        }
    }

    fn alias_arg(&mut self, id: CstId, form: &str) -> Option<String> {
        let Some(s) = self.cst.symbol(id) else {
            self.err(
                Diagnostic::at(
                    Code::BadArgument,
                    self.span(id),
                    format!(
                        "`{form}` alias must be a symbol, got `{}`",
                        self.cst.source(id)
                    ),
                )
                .with_form(form),
            );
            return None;
        };
        if !is_alias(s) {
            self.err(
                Diagnostic::at(
                    Code::InvalidAlias,
                    self.span(id),
                    format!("invalid alias `{s}`"),
                )
                .with_alias(s)
                .with_form(form),
            );
            return None;
        }
        Some(s.to_string())
    }

    fn ref_arg(&mut self, id: CstId, form: &str, scope: usize) -> Option<RefArg> {
        let Some(s) = self.cst.symbol(id) else {
            self.err(
                Diagnostic::at(
                    Code::BadArgument,
                    self.span(id),
                    format!(
                        "`{form}` reference must be a symbol, got `{}`",
                        self.cst.source(id)
                    ),
                )
                .with_form(form),
            );
            return None;
        };
        let ok = match s.split_once('/') {
            Some((a, b)) => is_alias(a) && is_alias(b),
            None => is_alias(s),
        };
        if !ok {
            self.err(
                Diagnostic::at(
                    Code::InvalidAlias,
                    self.span(id),
                    format!("invalid reference `{s}`"),
                )
                .with_alias(s)
                .with_form(form),
            );
            return None;
        }
        Some(RefArg {
            text: s.to_string(),
            span: self.span(id),
            scope,
        })
    }

    fn props_arg(
        &mut self,
        id: Option<CstId>,
        form: &str,
        reserved: &[&str],
    ) -> Option<(Props, Option<CstId>)> {
        let Some(id) = id else {
            return Some((Props::new(), None));
        };
        if self.cst.node(id).kind != NodeKind::Map {
            self.err(
                Diagnostic::at(
                    Code::BadArgument,
                    self.span(id),
                    format!("`{form}` props must be a map"),
                )
                .with_form(form),
            );
            return None;
        }
        match props_to_json(self.cst, id, reserved) {
            Ok(p) => Some((p, Some(id))),
            Err(ds) => {
                self.diags.extend(ds);
                None
            }
        }
    }

    fn qualify(&self, scope: usize, local: &str) -> String {
        match &self.scopes[scope].name {
            Some(s) => format!("{s}/{local}"),
            None => local.to_string(),
        }
    }

    fn register(&mut self, scope: usize, local: &str, r: EntryRef, span: Span) -> bool {
        if let Some(first) = self.scopes[scope]
            .entries
            .get(local)
            .filter(|e| e.r != EntryRef::Placeholder)
        {
            let d = Diagnostic::at(
                Code::DuplicateAlias,
                span,
                format!("alias `{local}` is already declared in this scope"),
            )
            .with_alias(local)
            .with_related(first.span, "first declared here");
            self.err(d);
            return false;
        }
        self.scopes[scope]
            .entries
            .insert(local.to_string(), Entry { r, span });
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn node(
        &mut self,
        id: CstId,
        form: &str,
        scope: usize,
        ctx: Ctx,
        alias: CstId,
        kind: Option<String>,
        props: Option<CstId>,
    ) -> Option<usize> {
        let local = self.alias_arg(alias, form);
        let props = self.props_arg(props, form, NODE_RESERVED_PROPS);
        let local = local?;
        let alias_span = self.span(alias);
        let idx = self.nodes.len();
        if !self.register(scope, &local, EntryRef::Node(idx), alias_span) {
            return None;
        }
        // Push even if the kind or props failed (their diagnostics are
        // already recorded), so registered indices stay valid.
        let (props, props_node) = props.unwrap_or_default();
        let kind = kind.unwrap_or_default();
        let qualified = self.qualify(scope, &local);
        let prop_nodes = props_node
            .map(|m| prop_value_nodes(self.cst, m))
            .unwrap_or_default();
        self.nodes.push(RawNode {
            decl: NodeDecl {
                alias: qualified.clone(),
                kind,
                props,
                labels: Vec::new(),
                form: form.to_string(),
                span: self.span(id),
                alias_span,
                scope: self.scopes[scope].name.clone(),
                props_node,
                prop_nodes,
            },
        });
        if let Ctx::Scope(Some(p)) = ctx {
            // Generated membership edge element -> scope node (C12).
            let membership = self
                .scope_spec_of(p)
                .map(|s| s.membership_edge.to_string())
                .unwrap_or_default();
            let scope_form = self.nodes[p].decl.form.clone();
            self.edges.push(RawEdge {
                alias: format!("{qualified}#{membership}"),
                ty: membership,
                from: Some(Endpoint::Node(idx)),
                to: Some(Endpoint::Node(p)),
                props: Props::new(),
                form: scope_form,
                span: self.span(id),
                generated: true,
                refused: false,
                prop_nodes: BTreeMap::new(),
            });
        }
        Some(idx)
    }

    fn scope_spec_of(&self, node: usize) -> Option<ScopeSpec> {
        match self.vocab.form(&self.nodes[node].decl.form) {
            Some(FormDef::Scope(s)) => Some(*s),
            _ => None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn edge(
        &mut self,
        id: CstId,
        form: &str,
        scope: usize,
        alias: CstId,
        ty: Option<String>,
        from: CstId,
        to: CstId,
        props: Option<CstId>,
    ) {
        let local = self.alias_arg(alias, form);
        let from = self.ref_arg(from, form, scope);
        let to = self.ref_arg(to, form, scope);
        let props = self.props_arg(props, form, EDGE_RESERVED_PROPS);
        let idx = self.edges.len();
        let fresh = local
            .as_ref()
            .is_some_and(|l| self.register(scope, l, EntryRef::Edge(idx), self.span(alias)));
        let refused = !fresh || ty.is_none() || props.is_none();
        let prop_nodes = props
            .as_ref()
            .and_then(|p| p.1)
            .map(|m| prop_value_nodes(self.cst, m))
            .unwrap_or_default();
        // Always kept, so the endpoints are resolved (and diagnosed) even
        // when the edge itself is refused (§D: collect every diagnostic).
        self.edges.push(RawEdge {
            alias: local.map(|l| self.qualify(scope, &l)).unwrap_or_default(),
            ty: ty.unwrap_or_default(),
            from: from.map(Endpoint::Ref),
            to: to.map(Endpoint::Ref),
            props: props.map(|p| p.0).unwrap_or_default(),
            form: form.to_string(),
            span: self.span(id),
            generated: false,
            refused,
            prop_nodes,
        });
    }

    fn label(&mut self, id: CstId, form: &str, scope: usize, args: &[CstId]) {
        let target = self.ref_arg(args[0], form, scope);
        let text = match self.cst.string(args[1]) {
            Some("") => {
                self.err(
                    Diagnostic::at(
                        Code::BadArgument,
                        self.span(args[1]),
                        "a label must not be empty",
                    )
                    .with_form(form),
                );
                None
            }
            Some(t) if t.starts_with(ALIAS_LABEL_PREFIX) => {
                self.err(Diagnostic::at(
                    Code::ReservedProperty,
                    self.span(args[1]),
                    format!(
                        "labels starting with `{ALIAS_LABEL_PREFIX}` are written by the loader only"
                    ),
                ));
                None
            }
            Some(t) => Some(t.to_string()),
            None => {
                self.err(
                    Diagnostic::at(
                        Code::BadArgument,
                        self.span(args[1]),
                        "a label must be a string",
                    )
                    .with_form(form),
                );
                None
            }
        };
        if let Some(target) = target {
            self.labels.push(RawLabel {
                target,
                text,
                span: self.span(id),
            });
        }
    }

    fn reference(&mut self, id: CstId, form: &str, scope: usize, args: &[CstId]) {
        let cst = self.cst;
        let target = self.ref_arg(args[0], form, scope);
        let (reference, options) = if let Some(s) = cst.string(args[1]) {
            let reference = inferred_ref(s).map_err(|msg| {
                self.err(
                    Diagnostic::at(Code::BadArgument, self.span(args[1]), msg).with_form(form),
                );
            });
            (reference.ok(), args.get(2))
        } else {
            let kind = self.ref_kind(args[1], form);
            let locator = cst.string(args[2]);
            if locator.is_none() {
                self.err(
                    Diagnostic::at(
                        Code::BadArgument,
                        self.span(args[2]),
                        "a ref locator must be a string",
                    )
                    .with_form(form),
                );
            }
            (kind.zip(locator), args.get(3))
        };
        let role = match options {
            None => Some(None),
            Some(&opts) => self.ref_opts(opts, form),
        };
        if let Some(target) = target {
            let body = reference
                .zip(role)
                .map(|((kind, locator), role)| (kind, locator.to_string(), role));
            self.refs.push(RawRef {
                target,
                body,
                span: self.span(id),
            });
        }
    }

    fn ref_kind(&mut self, id: CstId, form: &str) -> Option<RefKind> {
        let cst = self.cst;
        let kind = match cst.keyword(id) {
            Some("url") => Some(RefKind::Url),
            Some("path") => Some(RefKind::Path),
            Some("node") => Some(RefKind::Node),
            Some("commit") => Some(RefKind::Commit),
            Some("blob") => Some(RefKind::Blob),
            Some(_) => None,
            None if cst.node(id).kind == NodeKind::Map => match cst.map_entries(id).as_slice() {
                [(k, v)] if cst.keyword(*k) == Some("custom") => cst
                    .string(*v)
                    .filter(|s| !s.is_empty())
                    .map(|s| RefKind::Custom(s.to_string())),
                _ => None,
            },
            None => None,
        };
        if kind.is_none() {
            self.err(
                Diagnostic::at(
                    Code::BadArgument,
                    self.span(id),
                    "ref kind must be :url, :path, :node, :commit, :blob or {:custom \"name\"}",
                )
                .with_form(form),
            );
        }
        kind
    }

    fn ref_opts(&mut self, id: CstId, form: &str) -> Option<Option<String>> {
        let cst = self.cst;
        let ok = cst.node(id).kind == NodeKind::Map;
        let entries = if ok { cst.map_entries(id) } else { Vec::new() };
        match entries.as_slice() {
            [] if ok => Some(None),
            [(k, v)] if cst.keyword(*k) == Some("role") && cst.string(*v).is_some() => {
                Some(cst.string(*v).map(str::to_string))
            }
            _ => {
                self.err(
                    Diagnostic::at(
                        Code::BadArgument,
                        self.span(id),
                        "ref options must be {:role \"...\"}",
                    )
                    .with_form(form),
                );
                None
            }
        }
    }

    fn scope_form(&mut self, id: CstId, form: &str, scope: usize, args: &[CstId], spec: ScopeSpec) {
        let has_props = args
            .get(1)
            .is_some_and(|a| self.cst.node(*a).kind == NodeKind::Map);
        let props = if has_props { Some(args[1]) } else { None };
        let elements = &args[if has_props { 2 } else { 1 }..];
        let Some(local) = self
            .cst
            .symbol(args[0])
            .filter(|s| is_alias(s))
            .map(str::to_string)
        else {
            // Report through the regular alias check; skip the body.
            self.alias_arg(args[0], form);
            return;
        };
        let idx = self.node(
            id,
            form,
            scope,
            Ctx::Namespace,
            args[0],
            Some(spec.kind.to_string()),
            props,
        );
        let inner = self.scopes.len();
        self.scope_index
            .entry(local.clone())
            .or_default()
            .push(inner);
        self.scopes.push(Scope {
            name: Some(local),
            parent: Some(scope),
            entries: BTreeMap::new(),
            // The alias was valid, so `None` means a duplicate scope alias.
            duplicate: idx.is_none(),
        });
        for &e in elements {
            // If the scope node failed (duplicate alias), the elements are
            // still checked, without membership edges.
            self.collect(e, inner, Ctx::Scope(idx));
        }
    }

    // -----------------------------------------------------------------------
    // Resolution

    /// Resolve a reference. A real declaration always wins over a
    /// placeholder; `Some(Placeholder)` means "already diagnosed, stay
    /// silent".
    fn lookup(&self, arg: &RefArg) -> Option<EntryRef> {
        let mut silent = false;
        if let Some((sc, a)) = arg.text.split_once('/') {
            for &i in self.scope_index.get(sc).map(Vec::as_slice).unwrap_or(&[]) {
                let s = &self.scopes[i];
                if let Some(e) = s.entries.get(a) {
                    // Members of a duplicate scope are already behind a
                    // `duplicate_alias`; placeholders are already diagnosed.
                    if s.duplicate || e.r == EntryRef::Placeholder {
                        silent = true;
                    } else {
                        return Some(e.r);
                    }
                }
            }
            return silent.then_some(EntryRef::Placeholder);
        }
        let mut s = Some(arg.scope);
        while let Some(i) = s {
            match self.scopes[i].entries.get(&arg.text).map(|e| e.r) {
                Some(EntryRef::Placeholder) => silent = true,
                Some(r) => return Some(r),
                None => {}
            }
            s = self.scopes[i].parent;
        }
        silent.then_some(EntryRef::Placeholder)
    }

    fn resolve_node(&mut self, arg: &RefArg, what: &str) -> Option<usize> {
        match self.lookup(arg) {
            Some(EntryRef::Node(i)) if i < self.nodes.len() => Some(i),
            Some(EntryRef::Node(_)) | Some(EntryRef::Placeholder) => None,
            Some(EntryRef::Edge(_)) => {
                self.err(
                    Diagnostic::at(
                        Code::BadArgument,
                        arg.span,
                        format!("`{}` names an edge; {what} must name a node", arg.text),
                    )
                    .with_alias(arg.text.clone()),
                );
                None
            }
            None => {
                self.err(
                    Diagnostic::at(
                        Code::UnresolvedReference,
                        arg.span,
                        format!("unresolved reference `{}`", arg.text),
                    )
                    .with_alias(arg.text.clone()),
                );
                None
            }
        }
    }

    fn resolve(&mut self) -> (Vec<NodeDecl>, Vec<EdgeDecl>, Vec<RefDecl>) {
        // Shadowing (ADR 0014): an inner alias may not shadow an outer one.
        let mut shadow = Vec::new();
        for s in &self.scopes {
            let mut parent = s.parent;
            while let Some(p) = parent {
                for (name, e) in &s.entries {
                    if e.r == EntryRef::Placeholder {
                        continue;
                    }
                    if let Some(outer) = self.scopes[p]
                        .entries
                        .get(name)
                        .filter(|o| o.r != EntryRef::Placeholder)
                    {
                        shadow.push(
                            Diagnostic::at(
                                Code::DuplicateAlias,
                                e.span,
                                format!("alias `{name}` shadows an outer declaration"),
                            )
                            .with_alias(name.clone())
                            .with_related(outer.span, "outer declaration"),
                        );
                    }
                }
                parent = self.scopes[p].parent;
            }
        }
        self.diags.extend(shadow);

        let mut edges = Vec::new();
        let raw_edges = std::mem::take(&mut self.edges);
        for e in &raw_edges {
            let end = |ep: &Option<Endpoint>, me: &mut Self| match ep {
                Some(Endpoint::Node(i)) => Some(*i),
                Some(Endpoint::Ref(r)) => me.resolve_node(r, "an edge endpoint"),
                None => None,
            };
            let from = end(&e.from, self);
            let to = end(&e.to, self);
            if e.refused {
                continue;
            }
            if let (Some(f), Some(t)) = (from, to) {
                edges.push(EdgeDecl {
                    alias: e.alias.clone(),
                    ty: e.ty.clone(),
                    from: self.nodes[f].decl.alias.clone(),
                    to: self.nodes[t].decl.alias.clone(),
                    props: e.props.clone(),
                    form: e.form.clone(),
                    span: e.span,
                    generated: e.generated,
                    prop_nodes: e.prop_nodes.clone(),
                });
            }
        }
        let mut seen_labels = BTreeSet::new();
        for l in std::mem::take(&mut self.labels) {
            let Some(i) = self.resolve_node(&l.target, "a label target") else {
                continue;
            };
            let Some(text) = l.text else { continue };
            if !seen_labels.insert((i, text.clone())) {
                self.err(
                    Diagnostic::at(
                        Code::DuplicateDeclaration,
                        l.span,
                        format!(
                            "label {:?} is already declared on `{}`",
                            text, self.nodes[i].decl.alias
                        ),
                    )
                    .with_alias(self.nodes[i].decl.alias.clone())
                    .with_form("label"),
                );
                continue;
            }
            self.nodes[i].decl.labels.push(LabelDecl {
                label: text,
                span: l.span,
            });
        }
        let mut refs = Vec::new();
        let mut seen_refs = BTreeSet::new();
        for r in std::mem::take(&mut self.refs) {
            let Some(i) = self.resolve_node(&r.target, "a ref target") else {
                continue;
            };
            let Some((kind, locator, role)) = r.body else {
                continue;
            };
            let target = self.nodes[i].decl.alias.clone();
            let key = (
                target.clone(),
                ref_kind_key(&kind),
                locator.clone(),
                role.clone(),
            );
            if !seen_refs.insert(key) {
                self.err(
                    Diagnostic::at(
                        Code::DuplicateDeclaration,
                        r.span,
                        format!("an identical ref is already declared on `{target}`"),
                    )
                    .with_alias(target)
                    .with_form("ref"),
                );
                continue;
            }
            refs.push(RefDecl {
                target,
                kind,
                locator,
                role,
                span: r.span,
            });
        }
        let mut nodes: Vec<NodeDecl> = std::mem::take(&mut self.nodes)
            .into_iter()
            .map(|n| n.decl)
            .collect();
        for n in &mut nodes {
            n.labels.sort_by(|a, b| a.label.cmp(&b.label));
        }
        nodes.sort_by(|a, b| a.alias.cmp(&b.alias));
        edges.sort_by(|a, b| a.alias.cmp(&b.alias));
        refs.sort_by(|a, b| {
            (&a.target, ref_kind_key(&a.kind), &a.locator, &a.role).cmp(&(
                &b.target,
                ref_kind_key(&b.kind),
                &b.locator,
                &b.role,
            ))
        });
        (nodes, edges, refs)
    }
}

/// Sort key of a ref kind: its canonical JSON wire form (`"url"`,
/// `{"custom":"x"}`).
pub fn ref_kind_key(k: &RefKind) -> String {
    let mut s = String::new();
    let v = serde_json::to_value(k).unwrap_or(serde_json::Value::Null);
    pim_core::model::canonical_json(&v, &mut s);
    s
}

/// Map a single data value node (exposed for callers that read header-level
/// values with the same profile rules).
pub fn data_value(cst: &Cst, id: CstId) -> Result<serde_json::Value, Vec<Diagnostic>> {
    value_to_json(cst, id)
}
