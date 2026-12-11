//! `:app-definition` documents (ADR 0014).
//!
//! An app-definition is a **serialization of the existing AppSpec**. It is
//! compiled to canonical AppSpec TOML, which is then parsed and validated by
//! the unchanged `AppSpec::from_toml`; the ADR 0003 app hash is blake2b-256
//! of that generated TOML (Option A). Nothing here changes the AppSpec
//! structure, its semantics or how a spec is stored: the #50 subgraph form,
//! `[[forms]]` (B-3 option a) and EDN-as-spec-document (B-4 option b) stay
//! proposed.
//!
//! # Grammar (settled in P5)
//!
//! ```text
//! body        := "(" "app" NAME APP-META? app-decl* ")"      ; exactly one
//! APP-META    := {:version U32}                               ; closed; default 0
//! app-decl    := "(" "kind"       NAME MAP? ")"               ; [[kinds]]
//!              | "(" "label-set"  NAME MAP? ")"               ; [[label_sets]]
//!              | "(" "edge-type"  NAME MAP? ")"               ; [[edge_types]]
//!              | "(" "readiness"  MAP? ")"                    ; [readiness], at most once
//!              | "(" "transition" KIND-REF? MAP ")"           ; [[transitions]]
//!              | "(" "command"    NAME MAP? ")"               ; [[commands]]
//! NAME        := symbol | string          ; the row's `name` (never a map key)
//! KIND-REF    := symbol | string          ; must name a `kind` declared in this document
//! ```
//!
//! Map keys are keywords (or strings) spelled **exactly** as the TOML keys,
//! with no case conversion; the key set of each map is the closed key set of
//! the corresponding AppSpec structure (`deny_unknown_fields`). Value types:
//!
//! | type | written as | fields |
//! |------|------------|--------|
//! | status / value name | keyword or string | `statuses`, `initial_status`, `values`, `from`/`to` of `transition`, `actionable_statuses`, `done_statuses` |
//! | readiness role | keyword or string, one of `dependency blocker parent children` | `edge-type :readiness` |
//! | kind reference | symbol or string, resolved against `kind` declarations | `applies_to`, `edge-type :from/:to`, `gate_kinds`, `exclude_kinds`, the `transition` kind |
//! | text | string | `required_props`, `gate_labels`, and every string inside a `command` (templates are data) |
//! | bool / integer | `true`/`false`, integer | as in TOML; `:version` is 0..=u32::MAX |
//! | builtin default | bool, integer or string | `command :defaults` values |
//!
//! Symbols are references and appear only in NAME and KIND-REF positions;
//! a symbol anywhere else is `symbol_in_value`. Declaration order is kept
//! within each section (it is the TOML row order). `(form ...)` is the
//! **proposed** B-3 vocabulary declaration and is refused with
//! `unsupported_construct` ("form (B-3, proposed)"), never dropped.
//!
//! # Canonical TOML
//!
//! Sections in the order `[app]`, `[[kinds]]`, `[[label_sets]]`,
//! `[[edge_types]]`, `[readiness]`, `[[transitions]]`, `[[commands]]`; keys in
//! AppSpec field order; a field equal to its (empty or `false`) serde default
//! is omitted, while optional fields that are present, fields with non-empty
//! defaults (`statuses`, `actionable_statuses`, `done_statuses`) and the
//! `[readiness]` table when it differs from the default are always written.
//! `create`/`update`/`list` are `[commands.X]` sub-tables; every other nested
//! value is inline. The same rules give the canonical EDN export
//! ([`export_app_definition`]).

use std::collections::{BTreeMap, BTreeSet};

use pim_core::AppSpec;
use serde_json::{Map, Value};

use crate::diag::{Code, Diagnostic, Span, sort_diagnostics};
use crate::envelope::{self, Envelope, Role};
use crate::lower::source_hash;
use crate::profile::{is_form_name, is_simple_keyword, key_text, print_string};
use crate::syntax::{Cst, CstId, NodeKind};
use crate::vocab::{GENERIC_FORMS, STRUCTURAL_FORMS, app_hash};

/// The body form of an app-definition.
pub const APP_FORM: &str = "app";
/// Declaration forms of an app body, one per AppSpec section.
pub const APP_DECL_FORMS: &[&str] = &[
    "kind",
    "label-set",
    "edge-type",
    "readiness",
    "transition",
    "command",
];
/// The proposed B-3 vocabulary declaration (refused).
pub const PROPOSED_FORM: &str = "form";
/// Detail of the `(form ...)` refusal.
pub const PROPOSED_FORM_DETAIL: &str = "form (B-3, proposed)";
/// Readiness roles (`ReadinessRole`, kebab-case).
pub const READINESS_ROLES: &[&str] = &["dependency", "blocker", "parent", "children"];

// ---------------------------------------------------------------------------
// Schema: one table drives reading, TOML emission and EDN export.

#[derive(Clone, Copy, Debug)]
enum Ty {
    /// String only.
    Text,
    /// Keyword or string; exported as a keyword when possible.
    Name,
    /// `Name` restricted to a closed set.
    OneOf(&'static [&'static str]),
    Bool,
    U32,
    /// Bool, integer or string (builtin `defaults`).
    Scalar,
    /// Symbol or string naming a declared kind.
    KindRef,
    List(&'static Ty),
    /// Map with keyword/string keys and `Text` values.
    TextMap,
    /// Map with keyword/string keys and `Scalar` values.
    ScalarMap,
    Record(&'static [Field]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// Non-optional with an empty/false default: omitted when empty.
    Dflt,
    /// `Option`: written iff present (even if empty).
    Opt,
    /// Non-optional with a non-empty default: always written.
    Keep,
    /// Required (no serde default): always written.
    Req,
}

#[derive(Clone, Copy, Debug)]
struct Field {
    key: &'static str,
    ty: Ty,
    mode: Mode,
}

const fn f(key: &'static str, ty: Ty, mode: Mode) -> Field {
    Field { key, ty, mode }
}

use Mode::{Dflt, Keep, Opt, Req};

const NAMES: Ty = Ty::List(&Ty::Name);
const TEXTS: Ty = Ty::List(&Ty::Text);
const KINDS: Ty = Ty::List(&Ty::KindRef);

const APP_META: &[Field] = &[f("version", Ty::U32, Dflt)];
const KIND: &[Field] = &[
    f("required_props", TEXTS, Dflt),
    f("statuses", NAMES, Keep),
    f("initial_status", Ty::Name, Opt),
];
const LABEL_SET: &[Field] = &[
    f("values", NAMES, Dflt),
    f("exclusive", Ty::Bool, Dflt),
    f("applies_to", KINDS, Dflt),
];
const EDGE_TYPE: &[Field] = &[
    f("blocking", Ty::Bool, Dflt),
    f("from", KINDS, Dflt),
    f("to", KINDS, Dflt),
    f("required_props", TEXTS, Dflt),
    f("readiness", Ty::OneOf(READINESS_ROLES), Opt),
];
const READINESS: &[Field] = &[
    f("actionable_statuses", NAMES, Keep),
    f("done_statuses", NAMES, Keep),
    f("gate_kinds", KINDS, Dflt),
    f("gate_labels", TEXTS, Dflt),
    f("exclude_kinds", KINDS, Dflt),
];
const TRANSITION: &[Field] = &[f("from", Ty::Name, Req), f("to", NAMES, Dflt)];
const ARG: &[Field] = &[
    f("name", Ty::Text, Req),
    f("positional", Ty::Bool, Dflt),
    f("flag", Ty::Bool, Dflt),
    f("required", Ty::Bool, Dflt),
    f("default", Ty::Text, Opt),
    f("enum", TEXTS, Dflt),
    f("node", Ty::Bool, Dflt),
    f("help", Ty::Text, Opt),
];
const EDGE_TEMPLATE: &[Field] = &[
    f("when", Ty::Text, Opt),
    f("to", Ty::Text, Req),
    f("type", Ty::Text, Req),
    f("props", Ty::TextMap, Dflt),
    f("same_kind", Ty::Bool, Dflt),
    f("then_set_target", Ty::TextMap, Dflt),
];
const EDGES: Ty = Ty::List(&Ty::Record(EDGE_TEMPLATE));
const CREATE: &[Field] = &[
    f("kind", Ty::Text, Req),
    f("props", Ty::TextMap, Dflt),
    f("labels", TEXTS, Dflt),
    f("edges", EDGES, Dflt),
];
const REFUSE_IF: &[Field] = &[
    f("assignee_set_to_other", Ty::Bool, Dflt),
    f("blocked", Ty::Bool, Dflt),
    f("status_not_in", TEXTS, Dflt),
];
const UPDATE: &[Field] = &[
    f("target", Ty::Text, Req),
    f("set", Ty::TextMap, Dflt),
    f("unset", TEXTS, Dflt),
    f("add_labels", TEXTS, Dflt),
    f("remove_labels", TEXTS, Dflt),
    f("reason", Ty::Text, Opt),
    f("comment", Ty::Text, Opt),
    f("edges", EDGES, Dflt),
    f("refuse_if", Ty::Record(REFUSE_IF), Dflt),
];
const FILTER: &[Field] = &[
    f("kind", Ty::Text, Opt),
    f("status", Ty::Text, Opt),
    f("labels", TEXTS, Dflt),
    f("props", Ty::TextMap, Dflt),
    f("open", Ty::Bool, Dflt),
];
const LIST: &[Field] = &[
    f("filter", Ty::Record(FILTER), Dflt),
    f("show", TEXTS, Dflt),
];
const COMMAND: &[Field] = &[
    f("description", Ty::Text, Opt),
    f("args", Ty::List(&Ty::Record(ARG)), Dflt),
    f("create", Ty::Record(CREATE), Opt),
    f("update", Ty::Record(UPDATE), Opt),
    f("list", Ty::Record(LIST), Opt),
    f("builtin", Ty::Text, Opt),
    f("defaults", Ty::ScalarMap, Dflt),
];

/// One AppSpec section: EDN form, TOML key, and row schema.
struct Section {
    form: &'static str,
    toml: &'static str,
    fields: &'static [Field],
}

const SECTIONS: &[Section] = &[
    Section {
        form: "kind",
        toml: "kinds",
        fields: KIND,
    },
    Section {
        form: "label-set",
        toml: "label_sets",
        fields: LABEL_SET,
    },
    Section {
        form: "edge-type",
        toml: "edge_types",
        fields: EDGE_TYPE,
    },
    Section {
        form: "readiness",
        toml: "readiness",
        fields: READINESS,
    },
    Section {
        form: "transition",
        toml: "transitions",
        fields: TRANSITION,
    },
    Section {
        form: "command",
        toml: "commands",
        fields: COMMAND,
    },
];

fn section(form: &str) -> &'static Section {
    SECTIONS
        .iter()
        .find(|s| s.form == form)
        .expect("known section")
}

/// True if `v` equals what serde would give for an absent field of type
/// `ty` with an empty default (so it may be omitted).
fn is_empty_default(ty: Ty, v: &Value) -> bool {
    match (ty, v) {
        (_, Value::Null) => true,
        (Ty::Bool, Value::Bool(b)) => !b,
        (Ty::U32, Value::Number(n)) => n.as_u64() == Some(0),
        (Ty::List(_), Value::Array(a)) => a.is_empty(),
        (Ty::TextMap | Ty::ScalarMap, Value::Object(m)) => m.is_empty(),
        (Ty::Record(fields), Value::Object(m)) => fields
            .iter()
            .all(|fd| m.get(fd.key).is_none_or(|x| omitted(fd, x))),
        _ => false,
    }
}

/// True if field `fd` with value `v` is not written.
fn omitted(fd: &Field, v: &Value) -> bool {
    match fd.mode {
        Mode::Dflt => is_empty_default(fd.ty, v),
        Mode::Opt => v.is_null(),
        Mode::Keep | Mode::Req => false,
    }
}

/// The fields of a record object that are written, in schema order.
fn written<'a>(fields: &'static [Field], obj: &'a Map<String, Value>) -> Vec<(Field, &'a Value)> {
    fields
        .iter()
        .filter_map(|fd| obj.get(fd.key).map(|v| (*fd, v)))
        .filter(|(fd, v)| !omitted(fd, v))
        .collect()
}

// ---------------------------------------------------------------------------
// Compile

/// A compiled `:app-definition` document (Option A).
#[derive(Clone, Debug)]
pub struct CompiledApp {
    /// The checked envelope.
    pub envelope: Envelope,
    /// The compiled spec (validated by `AppSpec::from_toml`).
    pub spec: AppSpec,
    /// The canonical AppSpec TOML: the document that is imported and hashed.
    pub toml: String,
    /// ADR 0003 app hash: blake2b-256 hex of [`CompiledApp::toml`].
    pub app_hash: String,
    /// sha256 hex of the EDN source bytes.
    pub source_sha256: String,
    /// Span of the `app` form's opening paren (fallback anchor).
    pub app_span: Span,
    /// Every named declaration (and `readiness`), in document order.
    pub declarations: Vec<DeclSpan>,
}

/// Where a declaration is in the source, to anchor spec-level errors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclSpan {
    /// Declaration form (`kind`, `label-set`, `edge-type`, `command`,
    /// `readiness`).
    pub form: &'static str,
    /// Declared name (empty for `readiness`).
    pub name: String,
    /// The name symbol (the form's opening paren for `readiness`).
    pub span: Span,
}

/// The declaration a spec-level error message (from `AppSpec::from_toml` or
/// a front end's builtin check) names, if any: the earliest mention in
/// `message` of `kind "N"`, `label set "N"`, `edge type "N"` or
/// `command "N"` for a declared N (names Debug-quoted as the core writes
/// them), or `appspec: readiness references` for the readiness table.
pub fn locate_declaration<'a>(decls: &'a [DeclSpan], message: &str) -> Option<&'a DeclSpan> {
    let mut best: Option<(usize, &DeclSpan)> = None;
    for d in decls {
        let needle = match d.form {
            "kind" => format!("kind {:?}", d.name),
            "label-set" => format!("label set {:?}", d.name),
            "edge-type" => format!("edge type {:?}", d.name),
            "command" => format!("command {:?}", d.name),
            "readiness" => "appspec: readiness references".to_string(),
            _ => continue,
        };
        if let Some(i) = message.find(&needle)
            && best.is_none_or(|(b, _)| i < b)
        {
            best = Some((i, d));
        }
    }
    best.map(|(_, d)| d)
}

struct Reader<'a> {
    cst: &'a Cst,
    diags: Vec<Diagnostic>,
    /// Declared kind names → their `statuses` (or the default).
    kinds: BTreeMap<String, Vec<String>>,
    /// Kind references to check after collection: (name, node).
    kind_refs: Vec<(String, CstId)>,
    /// Status references to check: (kind or None = every kind, status, node).
    status_refs: Vec<(Option<String>, String, CstId)>,
    form: &'static str,
}

impl<'a> Reader<'a> {
    fn span(&self, id: CstId) -> Span {
        self.cst.node(id).span
    }

    fn push(&mut self, d: Diagnostic) {
        self.diags.push(d.with_form(self.form));
    }

    fn bad(&mut self, id: CstId, msg: String) {
        let d = Diagnostic::at(Code::BadArgument, self.span(id), msg);
        self.push(d);
    }

    /// Type mismatch at `id`: unsupported constructs and symbols get their
    /// profile codes, everything else `bad_argument`.
    fn mismatch(&mut self, id: CstId, what: &str, path: &str) {
        let n = self.cst.node(id);
        let detail = match n.kind {
            NodeKind::Set => Some("set".to_string()),
            NodeKind::Tagged => Some(format!("tag `{}`", self.cst.slice(n.open))),
            NodeKind::List => Some("list in value".to_string()),
            NodeKind::Char(_) => Some("character".to_string()),
            NodeKind::BigInt => Some(format!("bigint `{}`", self.cst.source(id))),
            NodeKind::BigDec => Some(format!("bigdec `{}`", self.cst.source(id))),
            _ => None,
        };
        if let Some(d) = detail {
            let d = Diagnostic::at(
                Code::UnsupportedConstruct,
                n.open,
                format!("unsupported construct: {d} (`{path}` expects {what})"),
            );
            self.push(d);
            return;
        }
        if let NodeKind::Symbol(s) = n.kind {
            let d = Diagnostic::at(
                Code::SymbolInValue,
                n.span,
                format!(
                    "symbol `{s}` in value position: `{path}` expects {what}; symbols only name declarations"
                ),
            );
            self.push(d);
            return;
        }
        self.bad(
            id,
            format!("`{path}` expects {what}, not a {}", n.kind.describe()),
        );
    }

    fn name_text(&self, id: CstId) -> Option<String> {
        match self.cst.kind(id) {
            NodeKind::Keyword(s) | NodeKind::String(s) => Some(s.clone()),
            _ => None,
        }
    }

    /// Read one value of type `ty` at `id`. `None` after a diagnostic.
    fn value(&mut self, ty: Ty, id: CstId, path: &str) -> Option<Value> {
        let cst = self.cst;
        match ty {
            Ty::Text => match cst.string(id) {
                Some(s) => Some(Value::from(s)),
                None => {
                    self.mismatch(id, "a string", path);
                    None
                }
            },
            Ty::Name => match self.name_text(id) {
                Some(s) => Some(Value::from(s)),
                None => {
                    self.mismatch(id, "a keyword or string", path);
                    None
                }
            },
            Ty::OneOf(set) => match self.name_text(id) {
                Some(s) if set.contains(&s.as_str()) => Some(Value::from(s)),
                Some(s) => {
                    self.bad(
                        id,
                        format!("`{path}` must be one of {}, not {s:?}", set.join(" ")),
                    );
                    None
                }
                None => {
                    self.mismatch(id, &format!("one of {}", set.join(" ")), path);
                    None
                }
            },
            Ty::Bool => match cst.kind(id) {
                NodeKind::Bool(b) => Some(Value::Bool(*b)),
                _ => {
                    self.mismatch(id, "true or false", path);
                    None
                }
            },
            Ty::U32 => match cst.kind(id) {
                NodeKind::Integer(i) if u32::try_from(*i).is_ok() => Some(Value::from(*i)),
                NodeKind::Integer(i) => {
                    self.bad(id, format!("`{path}` must be in 0..=4294967295, not {i}"));
                    None
                }
                _ => {
                    self.mismatch(id, "a non-negative integer", path);
                    None
                }
            },
            Ty::Scalar => match cst.kind(id) {
                NodeKind::Bool(b) => Some(Value::Bool(*b)),
                NodeKind::Integer(i) => Some(Value::from(*i)),
                NodeKind::String(s) => Some(Value::from(s.as_str())),
                _ => {
                    self.mismatch(id, "a boolean, integer or string", path);
                    None
                }
            },
            Ty::KindRef => {
                let name = match cst.kind(id) {
                    NodeKind::Symbol(s) if is_form_name(s) => s.clone(),
                    NodeKind::String(s) => s.clone(),
                    _ => {
                        self.bad(
                            id,
                            format!(
                                "`{path}` expects a kind reference (a symbol or string), not `{}`",
                                cst.source(id)
                            ),
                        );
                        return None;
                    }
                };
                self.kind_refs.push((name.clone(), id));
                Some(Value::from(name))
            }
            Ty::List(inner) => {
                if *cst.node(id).kind != NodeKind::Vector {
                    self.mismatch(id, "a vector", path);
                    return None;
                }
                let mut out = Vec::new();
                let mut ok = true;
                for (i, &c) in cst.children(id).iter().enumerate() {
                    match self.value(*inner, c, &format!("{path}[{i}]")) {
                        Some(v) => out.push(v),
                        None => ok = false,
                    }
                }
                ok.then_some(Value::Array(out))
            }
            Ty::TextMap | Ty::ScalarMap => {
                let vt = if matches!(ty, Ty::TextMap) {
                    Ty::Text
                } else {
                    Ty::Scalar
                };
                let keys = self.map_keys(id, path)?;
                let mut out = Map::new();
                let mut ok = true;
                for (k, v) in keys {
                    match self.value(vt, v, &format!("{path}.{k}")) {
                        Some(x) => {
                            out.insert(k, x);
                        }
                        None => ok = false,
                    }
                }
                ok.then_some(Value::Object(out))
            }
            Ty::Record(fields) => self.record(fields, id, path, None),
        }
    }

    /// Keys of a map node (keyword or string), checked for duplicates.
    fn map_keys(&mut self, id: CstId, path: &str) -> Option<Vec<(String, CstId)>> {
        let cst = self.cst;
        if *cst.node(id).kind != NodeKind::Map {
            self.mismatch(id, "a map", path);
            return None;
        }
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        let mut ok = true;
        for (k, v) in cst.map_entries(id) {
            let Some(key) = key_text(cst, k) else {
                let d = Diagnostic::at(
                    Code::BadArgument,
                    self.span(k),
                    format!(
                        "map keys in `{path}` are keywords or strings, not `{}`",
                        cst.source(k)
                    ),
                );
                self.push(d);
                ok = false;
                continue;
            };
            if !seen.insert(key.to_string()) {
                let d = Diagnostic::at(
                    Code::DuplicatePropertyKey,
                    self.span(k),
                    format!("duplicate key `{key}` in `{path}`"),
                );
                self.push(d);
                ok = false;
                continue;
            }
            out.push((key.to_string(), v));
        }
        ok.then_some(out)
    }

    /// Read a record map against its closed field set. `positional` names a
    /// field given positionally (it may not be repeated as a key).
    fn record(
        &mut self,
        fields: &'static [Field],
        id: CstId,
        path: &str,
        positional: Option<&str>,
    ) -> Option<Value> {
        let keys = self.map_keys(id, path)?;
        let mut out = Map::new();
        let mut ok = true;
        for (k, v) in &keys {
            let Some(fd) = fields.iter().find(|fd| fd.key == k) else {
                let key_node = self
                    .cst
                    .map_entries(id)
                    .into_iter()
                    .find(|(kn, _)| key_text(self.cst, *kn) == Some(k.as_str()))
                    .map_or(*v, |(kn, _)| kn);
                let msg = if Some(k.as_str()) == positional {
                    format!(
                        "unsupported construct: field `{k}` in `{path}` is given positionally, not as a key"
                    )
                } else {
                    format!(
                        "unsupported construct: field `{k}` in `{path}`; the AppSpec structure has no such field (allowed: {})",
                        fields.iter().map(|f| f.key).collect::<Vec<_>>().join(" ")
                    )
                };
                let d = Diagnostic::at(Code::UnsupportedConstruct, self.span(key_node), msg);
                self.push(d);
                ok = false;
                continue;
            };
            match self.value(fd.ty, *v, &format!("{path}.{k}")) {
                Some(x) => {
                    out.insert(k.clone(), x);
                }
                None => ok = false,
            }
        }
        for fd in fields.iter().filter(|fd| fd.mode == Mode::Req) {
            if !keys.iter().any(|(k, _)| k == fd.key) {
                self.bad(
                    id,
                    format!("`{path}` is missing the required field `{}`", fd.key),
                );
                ok = false;
            }
        }
        ok.then_some(Value::Object(out))
    }

    /// A declaration name: plain symbol or non-empty string.
    fn decl_name(&mut self, id: CstId) -> Option<String> {
        match self.cst.kind(id) {
            NodeKind::Symbol(s) if is_form_name(s) => Some(s.clone()),
            NodeKind::String(s) if !s.is_empty() => Some(s.clone()),
            _ => {
                let msg = format!(
                    "`{}` expects a name (a symbol or non-empty string), not `{}`",
                    self.form,
                    self.cst.source(id)
                );
                self.bad(id, msg);
                None
            }
        }
    }
}

fn arity(cst: &Cst, list: CstId, form: &str, expect: &str, got: usize) -> Diagnostic {
    Diagnostic::at(
        Code::BadArity,
        cst.node(list).open,
        format!("`{form}` expects {expect}, got {got} argument(s)"),
    )
    .with_form(form)
}

/// The one `(app ...)` form of the body, or diagnostics.
fn app_form(cst: &Cst, env: &Envelope) -> Result<CstId, Vec<Diagnostic>> {
    let mut diags = Vec::new();
    let mut app = None;
    for &b in &env.body {
        match cst.head_symbol(b) {
            Some(APP_FORM) if app.is_none() => app = Some(b),
            Some(APP_FORM) => diags.push(
                Diagnostic::at(
                    Code::DuplicateDeclaration,
                    cst.node(b).open,
                    "an `:app-definition` holds exactly one `app` form",
                )
                .with_form(APP_FORM)
                .with_related(cst.node(app.expect("first app")).open, "first `app` form"),
            ),
            head => diags.push(misplaced(
                cst,
                b,
                head,
                "an `:app-definition` body; only `app` is",
            )),
        }
    }
    match app {
        Some(a) if diags.is_empty() => Ok(a),
        None => {
            diags.push(
                Diagnostic::at(
                    Code::BadArity,
                    cst.node(env.pim).open,
                    "an `:app-definition` document needs exactly one `app` form",
                )
                .with_form("pim"),
            );
            sort_diagnostics(&mut diags);
            Err(diags)
        }
        Some(_) => {
            sort_diagnostics(&mut diags);
            Err(diags)
        }
    }
}

/// Diagnostic for a body item that is not a permitted declaration.
fn misplaced(cst: &Cst, id: CstId, head: Option<&str>, place: &str) -> Diagnostic {
    let n = cst.node(id);
    match head {
        Some(PROPOSED_FORM) => Diagnostic::at(
            Code::UnsupportedConstruct,
            n.open,
            format!(
                "unsupported construct: {PROPOSED_FORM_DETAIL}; authoring vocabulary declarations are not part of AppSpec (decision B-3), and only the built-in alias tables exist"
            ),
        )
        .with_form(PROPOSED_FORM),
        Some(h)
            if STRUCTURAL_FORMS.contains(&h)
                || GENERIC_FORMS.contains(&h)
                || APP_DECL_FORMS.contains(&h)
                || h == APP_FORM =>
        {
            Diagnostic::at(
                Code::FormNotAllowedHere,
                n.span,
                format!("`{h}` is not allowed in {place}"),
            )
            .with_form(h)
        }
        Some(h) => Diagnostic::at(
            Code::UnknownForm,
            cst.node(n.children[0]).span,
            format!("unknown form `{h}`"),
        )
        .with_form(h),
        None => Diagnostic::at(
            Code::FormNotAllowedHere,
            n.span,
            format!("a {} is not allowed in {place}", n.kind.describe()),
        ),
    }
}

/// Compile an `:app-definition` document to an AppSpec and its canonical
/// TOML (Option A). Syntax and envelope stop at the first error; the body
/// returns every diagnostic, sorted. Reads no file and no network.
pub fn compile_app_definition(bytes: &[u8]) -> Result<CompiledApp, Vec<Diagnostic>> {
    envelope::refuse_store_file(bytes).map_err(|d| vec![d])?;
    let shape = crate::syntax::scan(bytes).map_err(|d| vec![d])?;
    envelope::check_shape(&shape).map_err(|d| vec![d])?;
    let cst = crate::syntax::parse(bytes).map_err(|d| vec![d])?;
    let env = envelope::read_envelope(&cst).map_err(|d| vec![d])?;
    envelope::require_role(&cst, &env, Role::AppDefinition).map_err(|d| vec![d])?;
    let (spec_json, declarations) = read_app(&cst, &env)?;
    let app_node = app_form(&cst, &env)?;
    let anchor = cst.node(app_node).open;
    // Spec-level errors are anchored on the declaration they name, else on
    // the `app` form.
    let core = |msg: String| {
        vec![match locate_declaration(&declarations, &msg) {
            Some(d) => {
                let diag = Diagnostic::at(Code::BadArgument, d.span, msg).with_form(d.form);
                if d.name.is_empty() {
                    diag
                } else {
                    diag.with_alias(d.name.clone())
                }
            }
            None => Diagnostic::at(Code::BadArgument, anchor, msg).with_form(APP_FORM),
        }]
    };
    let spec: AppSpec = serde_json::from_value(spec_json)
        .map_err(|e| core(format!("the app does not form an AppSpec: {e}")))?;
    let toml = spec_to_toml(&spec).map_err(|d| vec![d])?;
    let parsed = AppSpec::from_toml(&toml).map_err(|e| core(e.to_string()))?;
    if parsed != spec {
        return Err(core(
            "internal: canonical TOML does not reproduce the compiled AppSpec".into(),
        ));
    }
    Ok(CompiledApp {
        envelope: env,
        spec,
        app_hash: app_hash(toml.as_bytes()),
        toml,
        source_sha256: source_hash(bytes),
        app_span: anchor,
        declarations,
    })
}

/// Read the `(app ...)` body into the AppSpec JSON shape (TOML keys).
fn read_app(cst: &Cst, env: &Envelope) -> Result<(Value, Vec<DeclSpan>), Vec<Diagnostic>> {
    let app = app_form(cst, env)?;
    let items = cst.children(app);
    let mut r = Reader {
        cst,
        diags: Vec::new(),
        kinds: BTreeMap::new(),
        kind_refs: Vec::new(),
        status_refs: Vec::new(),
        form: APP_FORM,
    };
    if items.len() < 2 {
        return Err(vec![arity(
            cst,
            app,
            APP_FORM,
            "a name, an optional {:version N} and declarations",
            0,
        )]);
    }
    let mut meta = Map::new();
    if let Some(name) = r.decl_name(items[1]) {
        meta.insert("name".into(), Value::from(name));
    }
    let mut decls = &items[2..];
    if let Some(&m) = decls.first()
        && *cst.node(m).kind == NodeKind::Map
    {
        if let Some(Value::Object(o)) = r.record(APP_META, m, "app", Some("name")) {
            meta.extend(o);
        }
        decls = &decls[1..];
    }
    let mut rows: BTreeMap<&'static str, Vec<Value>> = BTreeMap::new();
    let mut readiness: Option<(Value, CstId)> = None;
    // Named declarations: (section, name) → first name node.
    let mut names: BTreeMap<(&'static str, String), CstId> = BTreeMap::new();
    let mut spans: Vec<DeclSpan> = Vec::new();
    for &d in decls {
        let head = cst.head_symbol(d);
        let Some(sec) = head.and_then(|h| SECTIONS.iter().find(|s| s.form == h)) else {
            let diag = misplaced(cst, d, head, "an `app` body");
            r.diags.push(diag);
            continue;
        };
        r.form = sec.form;
        let args = &cst.children(d)[1..];
        match sec.form {
            "readiness" => {
                if args.len() > 1 {
                    r.diags
                        .push(arity(cst, d, sec.form, "an optional map", args.len()));
                    continue;
                }
                if let Some((_, first)) = &readiness {
                    let diag = Diagnostic::at(
                        Code::DuplicateDeclaration,
                        cst.node(d).open,
                        "`readiness` is declared twice",
                    )
                    .with_form(sec.form)
                    .with_related(cst.node(*first).open, "first `readiness`");
                    r.diags.push(diag);
                    continue;
                }
                let v = match args.first() {
                    Some(&m) => r.record(sec.fields, m, "readiness", None),
                    None => Some(Value::Object(Map::new())),
                };
                if let Some(v) = v {
                    readiness = Some((v, d));
                    spans.push(DeclSpan {
                        form: sec.form,
                        name: String::new(),
                        span: cst.node(d).open,
                    });
                }
            }
            "transition" => {
                let (kind, map) = match args {
                    [m] => (None, *m),
                    [k, m] => (Some(*k), *m),
                    _ => {
                        r.diags.push(arity(
                            cst,
                            d,
                            sec.form,
                            "an optional kind reference and a map",
                            args.len(),
                        ));
                        continue;
                    }
                };
                let kind_name = kind.and_then(|k| r.value(Ty::KindRef, k, "transition kind"));
                let row = r.record(sec.fields, map, "transition", Some("kind"));
                if let (Some(Value::Object(mut o)), true) =
                    (row, kind.is_none() || kind_name.is_some())
                {
                    let kn = kind_name
                        .as_ref()
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    for (k, v) in cst.map_entries(map) {
                        match key_text(cst, k) {
                            Some("from") => r.status_refs.push((kn.clone(), text_of(cst, v), v)),
                            Some("to") => {
                                for &s in cst.children(v) {
                                    r.status_refs.push((kn.clone(), text_of(cst, s), s));
                                }
                            }
                            _ => {}
                        }
                    }
                    let mut row = Map::new();
                    if let Some(k) = kind_name {
                        row.insert("kind".into(), k);
                    }
                    row.append(&mut o);
                    rows.entry(sec.toml).or_default().push(Value::Object(row));
                }
            }
            _ => {
                if args.is_empty() || args.len() > 2 {
                    r.diags.push(arity(
                        cst,
                        d,
                        sec.form,
                        "a name and an optional map",
                        args.len(),
                    ));
                    continue;
                }
                let Some(name) = r.decl_name(args[0]) else {
                    continue;
                };
                if let Some(first) = names.get(&(sec.toml, name.clone())) {
                    let diag = Diagnostic::at(
                        Code::DuplicateDeclaration,
                        cst.node(args[0]).span,
                        format!("{} `{name}` is declared twice", sec.form),
                    )
                    .with_form(sec.form)
                    .with_alias(name.clone())
                    .with_related(cst.node(*first).span, "first declaration");
                    r.diags.push(diag);
                    continue;
                }
                names.insert((sec.toml, name.clone()), args[0]);
                spans.push(DeclSpan {
                    form: sec.form,
                    name: name.clone(),
                    span: cst.node(args[0]).span,
                });
                let path = format!("{} {name}", sec.form);
                let body = match args.get(1) {
                    Some(&m) => r.record(sec.fields, m, &path, Some("name")),
                    None => Some(Value::Object(Map::new())),
                };
                if sec.form == "kind" {
                    let body_ok = body.is_some();
                    let statuses = args
                        .get(1)
                        .and_then(|&m| {
                            cst.map_entries(m)
                                .into_iter()
                                .find(|(k, _)| key_text(cst, *k) == Some("statuses"))
                        })
                        .map(|(_, v)| cst.children(v).iter().map(|&s| text_of(cst, s)).collect())
                        .unwrap_or_else(|| vec!["open".to_string(), "closed".to_string()]);
                    r.kinds.insert(name.clone(), statuses);
                    if body_ok
                        && let Some(&m) = args.get(1)
                        && let Some((_, v)) = cst
                            .map_entries(m)
                            .into_iter()
                            .find(|(k, _)| key_text(cst, *k) == Some("initial_status"))
                    {
                        r.status_refs.push((Some(name.clone()), text_of(cst, v), v));
                    }
                }
                if let Some(Value::Object(mut o)) = body {
                    let mut row = Map::new();
                    row.insert("name".into(), Value::from(name));
                    row.append(&mut o);
                    rows.entry(sec.toml).or_default().push(Value::Object(row));
                }
            }
        }
    }
    r.form = APP_FORM;
    // References, after collection (forward references are fine).
    for (name, id) in std::mem::take(&mut r.kind_refs) {
        if !r.kinds.contains_key(&name) {
            let d = Diagnostic::at(
                Code::UnresolvedReference,
                cst.node(id).span,
                format!("`{name}` names no `kind` declared in this app"),
            )
            .with_alias(name);
            r.diags.push(d);
        }
    }
    for (kind, status, id) in std::mem::take(&mut r.status_refs) {
        let targets: Vec<(&String, &Vec<String>)> = match &kind {
            Some(k) => r.kinds.get_key_value(k).into_iter().collect(),
            None => r.kinds.iter().collect(),
        };
        if let Some((k, _)) = targets.iter().find(|(_, st)| !st.contains(&status)) {
            let d = Diagnostic::at(
                Code::UnresolvedReference,
                cst.node(id).span,
                format!("status `{status}` is not declared by kind `{k}`"),
            )
            .with_alias(status.clone());
            r.diags.push(d);
        }
    }
    if !r.diags.is_empty() {
        sort_diagnostics(&mut r.diags);
        return Err(r.diags);
    }
    let mut spec = Map::new();
    spec.insert("app".into(), Value::Object(meta));
    for (k, v) in rows {
        spec.insert(k.into(), Value::Array(v));
    }
    if let Some((v, _)) = readiness {
        spec.insert("readiness".into(), v);
    }
    Ok((Value::Object(spec), spans))
}

/// Name text of a keyword/string/symbol node (for reference checks; other
/// kinds were already diagnosed).
fn text_of(cst: &Cst, id: CstId) -> String {
    match cst.kind(id) {
        NodeKind::Keyword(s) | NodeKind::String(s) | NodeKind::Symbol(s) => s.clone(),
        _ => cst.source(id).to_string(),
    }
}

// ---------------------------------------------------------------------------
// Canonical TOML

fn toml_key(k: &str) -> String {
    if !k.is_empty()
        && k.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        k.to_string()
    } else {
        toml_string(k)
    }
}

fn toml_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 || c == '\u{7f}' => {
                out.push_str(&format!("\\u{:04X}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn nonrep(path: &str, what: &str) -> Diagnostic {
    Diagnostic::error(
        Code::NonrepresentableValue,
        None,
        format!("field `{path}`: {what} has no app-definition representation"),
    )
}

/// Inline TOML text of `v` of type `ty`.
fn toml_inline(ty: Ty, v: &Value, path: &str) -> Result<String, Diagnostic> {
    Ok(match (ty, v) {
        (Ty::Bool, Value::Bool(b)) => b.to_string(),
        (Ty::U32, Value::Number(n)) if n.as_u64().is_some() => n.to_string(),
        (Ty::Scalar, Value::Bool(b)) => b.to_string(),
        (Ty::Scalar, Value::Number(n)) if n.as_i64().is_some() => n.to_string(),
        (Ty::Text | Ty::Name | Ty::OneOf(_) | Ty::KindRef | Ty::Scalar, Value::String(s)) => {
            toml_string(s)
        }
        (Ty::List(inner), Value::Array(a)) => {
            let items = a
                .iter()
                .enumerate()
                .map(|(i, x)| toml_inline(*inner, x, &format!("{path}[{i}]")))
                .collect::<Result<Vec<_>, _>>()?;
            if matches!(inner, Ty::Record(_)) && !items.is_empty() {
                format!(
                    "[\n{}]",
                    items
                        .iter()
                        .map(|i| format!("  {i},\n"))
                        .collect::<String>()
                )
            } else {
                format!("[{}]", items.join(", "))
            }
        }
        (Ty::TextMap | Ty::ScalarMap, Value::Object(m)) => {
            let vt = if matches!(ty, Ty::TextMap) {
                Ty::Text
            } else {
                Ty::Scalar
            };
            let items = m
                .iter()
                .map(|(k, x)| {
                    Ok(format!(
                        "{} = {}",
                        toml_key(k),
                        toml_inline(vt, x, &format!("{path}.{k}"))?
                    ))
                })
                .collect::<Result<Vec<_>, Diagnostic>>()?;
            inline_table(&items)
        }
        (Ty::Record(fields), Value::Object(m)) => {
            let items = written(fields, m)
                .into_iter()
                .map(|(fd, x)| {
                    Ok(format!(
                        "{} = {}",
                        toml_key(fd.key),
                        toml_inline(fd.ty, x, &format!("{path}.{}", fd.key))?
                    ))
                })
                .collect::<Result<Vec<_>, Diagnostic>>()?;
            inline_table(&items)
        }
        (_, other) => return Err(nonrep(path, &describe(other))),
    })
}

fn inline_table(items: &[String]) -> String {
    if items.is_empty() {
        "{}".into()
    } else {
        format!("{{ {} }}", items.join(", "))
    }
}

fn describe(v: &Value) -> String {
    match v {
        Value::Number(n) if n.is_f64() => format!("the float {n}"),
        Value::Number(n) => format!("the number {n}"),
        Value::Object(_) => "a table or datetime".into(),
        Value::Array(_) => "an array".into(),
        Value::Null => "null".into(),
        Value::Bool(_) => "a boolean".into(),
        Value::String(_) => "a string".into(),
    }
}

/// The spec as JSON (TOML keys), refusing `defaults` values the
/// app-definition cannot carry (anything but bool, integer, string).
fn spec_json(spec: &AppSpec) -> Result<Map<String, Value>, Diagnostic> {
    for (i, c) in spec.commands.iter().enumerate() {
        for (k, v) in &c.defaults {
            let ok = matches!(
                v,
                toml::Value::Boolean(_) | toml::Value::Integer(_) | toml::Value::String(_)
            );
            if !ok {
                return Err(nonrep(
                    &format!("commands[{i}].defaults.{k}"),
                    &format!("a TOML {}", v.type_str()),
                ));
            }
        }
    }
    match serde_json::to_value(spec) {
        Ok(Value::Object(m)) => Ok(m),
        Ok(_) | Err(_) => Err(Diagnostic::error(
            Code::NonrepresentableValue,
            None,
            "the AppSpec does not serialize to a JSON object",
        )),
    }
}

fn rows<'a>(spec: &'a Map<String, Value>, key: &str) -> &'a [Value] {
    spec.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Canonical AppSpec TOML of `spec` (see the module docs). This text is
/// the document an EDN app-definition is imported and hashed as.
pub fn spec_to_toml(spec: &AppSpec) -> Result<String, Diagnostic> {
    let j = spec_json(spec)?;
    let mut out = String::new();
    out.push_str("[app]\n");
    out.push_str(&format!("name = {}\n", toml_string(&spec.app.name)));
    out.push_str(&format!("version = {}\n", spec.app.version));
    let row_table =
        |out: &mut String, sec: &Section, i: usize, row: &Value| -> Result<(), Diagnostic> {
            let obj = row.as_object().cloned().unwrap_or_default();
            out.push_str(&format!("\n[[{}]]\n", sec.toml));
            let base = format!("{}[{i}]", sec.toml);
            for lead in ["name", "kind"] {
                if (lead == "name") != (sec.form == "transition")
                    && let Some(Value::String(s)) = obj.get(lead)
                {
                    out.push_str(&format!("{lead} = {}\n", toml_string(s)));
                }
            }
            let mut subs = Vec::new();
            for (fd, v) in written(sec.fields, &obj) {
                let path = format!("{base}.{}", fd.key);
                if let (Ty::Record(fields), Value::Object(m)) = (fd.ty, v)
                    && sec.form == "command"
                {
                    subs.push((fd.key, fields, m, path));
                    continue;
                }
                out.push_str(&format!(
                    "{} = {}\n",
                    toml_key(fd.key),
                    toml_inline(fd.ty, v, &path)?
                ));
            }
            for (key, fields, m, path) in subs {
                out.push_str(&format!("[{}.{key}]\n", sec.toml));
                for (fd, v) in written(fields, m) {
                    out.push_str(&format!(
                        "{} = {}\n",
                        toml_key(fd.key),
                        toml_inline(fd.ty, v, &format!("{path}.{}", fd.key))?
                    ));
                }
            }
            Ok(())
        };
    for form in ["kind", "label-set", "edge-type"] {
        let sec = section(form);
        for (i, row) in rows(&j, sec.toml).iter().enumerate() {
            row_table(&mut out, sec, i, row)?;
        }
    }
    if spec.readiness != pim_core::appspec::ReadinessSpec::default() {
        let sec = section("readiness");
        let obj = j
            .get("readiness")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        out.push_str("\n[readiness]\n");
        for (fd, v) in written(sec.fields, &obj) {
            out.push_str(&format!(
                "{} = {}\n",
                toml_key(fd.key),
                toml_inline(fd.ty, v, &format!("readiness.{}", fd.key))?
            ));
        }
    }
    for form in ["transition", "command"] {
        let sec = section(form);
        for (i, row) in rows(&j, sec.toml).iter().enumerate() {
            row_table(&mut out, sec, i, row)?;
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Canonical EDN export

fn edn_name(s: &str) -> String {
    if is_form_name(s) {
        s.to_string()
    } else {
        print_string(s)
    }
}

fn edn_keyword_or_string(s: &str) -> String {
    if is_simple_keyword(s) {
        format!(":{s}")
    } else {
        print_string(s)
    }
}

fn edn_inline(ty: Ty, v: &Value, path: &str) -> Result<String, Diagnostic> {
    Ok(match (ty, v) {
        (Ty::Bool, Value::Bool(b)) => b.to_string(),
        (Ty::U32, Value::Number(n)) if n.as_u64().is_some() => n.to_string(),
        (Ty::Scalar, Value::Bool(b)) => b.to_string(),
        (Ty::Scalar, Value::Number(n)) if n.as_i64().is_some() => n.to_string(),
        (Ty::Text | Ty::Scalar, Value::String(s)) => print_string(s),
        (Ty::Name | Ty::OneOf(_), Value::String(s)) => edn_keyword_or_string(s),
        (Ty::KindRef, Value::String(s)) => edn_name(s),
        (Ty::List(inner), Value::Array(a)) => format!(
            "[{}]",
            a.iter()
                .enumerate()
                .map(|(i, x)| edn_inline(*inner, x, &format!("{path}[{i}]")))
                .collect::<Result<Vec<_>, _>>()?
                .join(" ")
        ),
        (Ty::TextMap | Ty::ScalarMap, Value::Object(m)) => {
            let vt = if matches!(ty, Ty::TextMap) {
                Ty::Text
            } else {
                Ty::Scalar
            };
            let items = m
                .iter()
                .map(|(k, x)| {
                    Ok(format!(
                        "{} {}",
                        edn_keyword_or_string(k),
                        edn_inline(vt, x, &format!("{path}.{k}"))?
                    ))
                })
                .collect::<Result<Vec<_>, Diagnostic>>()?;
            format!("{{{}}}", items.join(" "))
        }
        (Ty::Record(fields), Value::Object(m)) => {
            format!("{{{}}}", edn_entries(fields, m, path)?.join(" "))
        }
        (_, other) => return Err(nonrep(path, &describe(other))),
    })
}

fn edn_entries(
    fields: &'static [Field],
    m: &Map<String, Value>,
    path: &str,
) -> Result<Vec<String>, Diagnostic> {
    written(fields, m)
        .into_iter()
        .map(|(fd, x)| {
            Ok(format!(
                ":{} {}",
                fd.key,
                edn_inline(fd.ty, x, &format!("{path}.{}", fd.key))?
            ))
        })
        .collect()
}

/// Canonical `:app-definition` EDN for any AppSpec. Every field the AppSpec
/// structure admits is written (or is its default); a value with no
/// app-definition form (a `defaults` value other than bool, integer or
/// string) is refused with `nonrepresentable_value` naming the field, never
/// dropped. Compiling the result gives a spec equal to `spec`.
pub fn export_app_definition(spec: &AppSpec) -> Result<String, Diagnostic> {
    let j = spec_json(spec)?;
    let mut out = String::from("(pim {:format :pim/document :version 1 :role :app-definition}\n");
    out.push_str(&format!(
        "  (app {} {{:version {}}}",
        edn_name(&spec.app.name),
        spec.app.version
    ));
    let decl = |out: &mut String, sec: &Section, i: usize, row: &Value| -> Result<(), Diagnostic> {
        let obj = row.as_object().cloned().unwrap_or_default();
        let path = format!("{}[{i}]", sec.toml);
        let lead = match (sec.form, obj.get("name"), obj.get("kind")) {
            ("transition", _, Some(Value::String(k))) => format!(" {}", edn_name(k)),
            ("transition", _, _) => String::new(),
            (_, Some(Value::String(n)), _) => format!(" {}", edn_name(n)),
            _ => return Err(nonrep(&format!("{path}.name"), "a missing name")),
        };
        let entries = edn_entries(sec.fields, &obj, &path)?;
        out.push_str(&format!("\n    ({}{lead}", sec.form));
        if !entries.is_empty() || sec.form == "transition" {
            // Commands put each top-level entry on its own line.
            let sep = if sec.form == "command" {
                format!("\n{}", " ".repeat(7 + sec.form.len() + lead.len()))
            } else {
                " ".to_string()
            };
            out.push_str(&format!(" {{{}}}", entries.join(&sep)));
        }
        out.push(')');
        Ok(())
    };
    for form in ["kind", "label-set", "edge-type"] {
        let sec = section(form);
        for (i, row) in rows(&j, sec.toml).iter().enumerate() {
            decl(&mut out, sec, i, row)?;
        }
    }
    if spec.readiness != pim_core::appspec::ReadinessSpec::default() {
        let sec = section("readiness");
        let obj = j
            .get("readiness")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        out.push_str(&format!(
            "\n    (readiness {{{}}})",
            edn_entries(sec.fields, &obj, "readiness")?.join(" ")
        ));
    }
    for form in ["transition", "command"] {
        let sec = section(form);
        for (i, row) in rows(&j, sec.toml).iter().enumerate() {
            decl(&mut out, sec, i, row)?;
        }
    }
    out.push_str("))\n");
    Ok(out)
}

/// Export AppSpec TOML text as a canonical app-definition: the text is
/// parsed and validated with `AppSpec::from_toml` first.
pub fn export_app_toml(toml_text: &str) -> Result<String, Diagnostic> {
    let spec = AppSpec::from_toml(toml_text)
        .map_err(|e| Diagnostic::error(Code::BadArgument, None, format!("AppSpec TOML: {e}")))?;
    export_app_definition(&spec)
}
