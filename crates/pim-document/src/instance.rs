//! `:instance` documents (ADR 0014): the machine-written, verbatim journal export of one
//! instance.
//!
//! ```text
//! (pim {:format :pim/document :version 1 :role :instance}
//!   (instance {:id "<uuid>"
//!              :definition {:id "…" :semantic_sha256 "…" :source "…" :source_sha256 "…"}
//!              :frontier "<sha256>"})
//!   (journal "_config"
//!     (event {"at" … "by" … "lamport" … "ns" "_config" "op" {…} "replica" … "target" …}
//!            {:digest "<sha256 of Iota::canonical_bytes()>"})
//!     …)
//!   (journal "<user ns>" …)
//!   (end {:events N :digest "<sha256 over canonical JSON of every full iota>"}))
//! ```
//!
//! [`print_instance`] is the only writer: it is deterministic (fixed layout,
//! payload keys as sorted EDN strings, numbers per C1.8a) and self-checks
//! its output with [`read_instance`]. [`read_instance`] runs the
//! document-local checks of C11.3 in their total order and stops at the
//! first failure. The closure check (step 9) needs the `_config` model and
//! lives in `pim-app`; destination comparison (step 10) is P4.
//!
//! Nothing here touches a store: values are built straight from the CST
//! (C1.8b) and decoded with `serde_json::from_value`, never through JSON
//! text.

use std::collections::BTreeMap;

use pim_core::Iota;
use pim_core::model::canonical_json;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::diag::{Code, Diagnostic, Span};
use crate::envelope::{Role, require_role};
use crate::profile::{print_number, print_string, value_to_json};
use crate::syntax::{Cst, CstId, NodeKind};

/// The instance header form.
pub const INSTANCE_FORM: &str = "instance";
/// A journal section form.
pub const JOURNAL_FORM: &str = "journal";
/// An event form.
pub const EVENT_FORM: &str = "event";
/// The trailer form.
pub const END_FORM: &str = "end";
/// The `_config` namespace (always exported first).
pub const CONFIG_NS: &str = "_config";

/// `_config` kind whose node records an instance's lineage.
pub const BINDING_KIND: &str = "binding";
/// Binding prop: the instance id (header `:id`).
pub const PROP_INSTANCE_ID: &str = "document_instance_id";
/// Binding prop: the definition's header `:id`, or null.
pub const PROP_DEFINITION_ID: &str = "document_definition_id";
/// Binding prop: the last-applied definition's semantic hash.
pub const PROP_SEMANTIC_SHA256: &str = "document_semantic_sha256";
/// Binding prop: the last-applied definition's source hash.
pub const PROP_SOURCE_SHA256: &str = "document_source_sha256";
/// Binding prop: the definition source name, or null.
pub const PROP_SOURCE: &str = "document_source";
/// Binding prop: the last-applied definition's semantic form (ADR 0015).
pub const PROP_DEFINITION: &str = "document_definition";

/// An instance's lineage as recorded **in the journal**: the props of the
/// one `_config` `binding` node that carries [`PROP_INSTANCE_ID`]. The
/// instance header's `:id` and `:definition` are a view of it.
#[derive(Clone, Debug, PartialEq)]
pub struct LineageRecord {
    /// The binding node.
    pub binding: pim_core::NodeId,
    /// Instance id.
    pub instance_id: String,
    /// Header `:definition` view.
    pub definition: DefinitionRecord,
    /// The last-applied semantic form, if recorded.
    pub semantic: Option<Value>,
}

/// Fold the lineage record from the `_config` iotas (stamp order): each
/// `binding` create's props, then `set` ops on it (last write wins; `null`
/// unsets). `Ok(None)` when no binding carries [`PROP_INSTANCE_ID`]; more
/// than one is an error message.
pub fn lineage_record(config: &[Iota]) -> Result<Option<LineageRecord>, String> {
    let mut nodes: BTreeMap<pim_core::NodeId, Map<String, Value>> = BTreeMap::new();
    let mut order = Vec::new();
    for i in config {
        match &i.op {
            pim_core::Op::Create { kind, props } if kind == BINDING_KIND => {
                nodes.insert(
                    i.target,
                    props.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
                );
                order.push(i.target);
            }
            pim_core::Op::Set { field, value } => {
                if let Some(p) = nodes.get_mut(&i.target) {
                    if value.is_null() {
                        p.remove(field);
                    } else {
                        p.insert(field.clone(), value.clone());
                    }
                }
            }
            _ => {}
        }
    }
    let carriers: Vec<_> = order
        .iter()
        .filter(|id| {
            nodes[*id]
                .get(PROP_INSTANCE_ID)
                .is_some_and(|v| !v.is_null())
        })
        .collect();
    let id = match carriers.as_slice() {
        [] => return Ok(None),
        [one] => **one,
        _ => return Err("more than one `_config` binding records an instance id".into()),
    };
    let p = &nodes[&id];
    let text = |k: &str| -> Result<Option<String>, String> {
        match p.get(k) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err(format!("binding prop `{k}` is not a string")),
        }
    };
    let need = |k: &str| -> Result<String, String> {
        text(k)?.ok_or_else(|| format!("binding prop `{k}` is missing"))
    };
    Ok(Some(LineageRecord {
        binding: id,
        instance_id: need(PROP_INSTANCE_ID)?,
        definition: DefinitionRecord {
            id: text(PROP_DEFINITION_ID)?,
            semantic_sha256: need(PROP_SEMANTIC_SHA256)?,
            source_sha256: need(PROP_SOURCE_SHA256)?,
            source: text(PROP_SOURCE)?,
        },
        semantic: p.get(PROP_DEFINITION).filter(|v| !v.is_null()).cloned(),
    }))
}

const HEADER_KEYS: &[&str] = &["id", "definition", "frontier"];
const DEFINITION_KEYS: &[&str] = &["id", "semantic_sha256", "source_sha256", "source"];

/// Provenance of the definition an instance was instantiated from (header
/// `:definition`). `id` is the definition's header `:id`, the lineage key
/// of `update` (C5.4); `source` is the caller-supplied source name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefinitionRecord {
    /// The definition's header `:id`, if it had one.
    pub id: Option<String>,
    /// Semantic hash of the definition (ADR 0015).
    pub semantic_sha256: String,
    /// sha256 of the definition's source bytes.
    pub source_sha256: String,
    /// Source name supplied by the caller (for example a file name).
    pub source: Option<String>,
}

/// The `(instance {...})` header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstanceHeader {
    /// Instance id (a uuid string), stable across resumes.
    pub id: String,
    /// Definition provenance.
    pub definition: DefinitionRecord,
    /// Revision (C10.2), see [`frontier`].
    pub frontier: String,
}

/// One `(journal "<ns>" ...)` section: the namespace's iotas in stamp order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// Namespace name.
    pub ns: String,
    /// Iotas, verbatim, strictly increasing by `(lamport, replica)`.
    pub iotas: Vec<Iota>,
}

/// A read and checked instance document (C11.3 steps 1–8 passed).
#[derive(Clone, Debug)]
pub struct InstanceDoc {
    /// The header.
    pub header: InstanceHeader,
    /// Sections in document order.
    pub sections: Vec<Section>,
    /// The frontier recomputed from the sections (equal to the header's).
    pub frontier: String,
    /// sha256 of the document bytes.
    pub source_hash: String,
}

impl InstanceDoc {
    /// Total number of events.
    pub fn event_count(&self) -> usize {
        self.sections.iter().map(|s| s.iotas.len()).sum()
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn canonical(v: &Value) -> String {
    let mut s = String::new();
    canonical_json(v, &mut s);
    s
}

fn iota_value(iota: &Iota) -> Value {
    serde_json::to_value(iota).expect("an iota is always serializable")
}

/// Per-event digest (C11.1): sha256 hex of [`Iota::canonical_bytes`]
/// (`at` excluded).
pub fn event_digest(iota: &Iota) -> String {
    sha256_hex(&iota.canonical_bytes())
}

/// Trailer digest (C11.1): sha256 hex over the concatenation, in order, of
/// `canonical_json(to_value(iota))` for every **full** iota (`at` included).
pub fn trailer_digest<'a>(iotas: impl IntoIterator<Item = &'a Iota>) -> String {
    let mut h = Sha256::new();
    for i in iotas {
        h.update(canonical(&iota_value(i)).as_bytes());
    }
    hex::encode(h.finalize())
}

/// Revision (C10.2): sha256 hex of the canonical JSON
/// `{ns: [iota_count, max_lamport, replica_of_max]}` over every namespace
/// with at least one iota. `replica_of_max` is the replica of the greatest
/// `(lamport, replica)` stamp.
pub fn frontier<'a>(sections: impl IntoIterator<Item = (&'a str, &'a [Iota])>) -> String {
    let mut m = Map::new();
    for (ns, iotas) in sections {
        let Some(max) = iotas.iter().max_by_key(|i| i.stamp()) else {
            continue;
        };
        m.insert(
            ns.to_string(),
            Value::Array(vec![
                Value::from(iotas.len() as u64),
                Value::from(max.lamport),
                Value::from(max.replica.as_str()),
            ]),
        );
    }
    sha256_hex(canonical(&Value::Object(m)).as_bytes())
}

// ------------------------------------------------------------------ print

enum Out<'a> {
    Val(&'a Value),
    Lit(&'static str),
    Key(&'a str),
}

/// EDN text of a JSON value with **string** keys (C11.1, C11.6: event
/// payload keys are exact JSON keys), sorted, numbers per C1.8a. A u64
/// above `i64::MAX` is `nonrepresentable_value`.
pub fn print_payload(v: &Value) -> Result<String, Diagnostic> {
    let mut out = String::new();
    let mut work = vec![Out::Val(v)];
    while let Some(w) = work.pop() {
        match w {
            Out::Lit(s) => out.push_str(s),
            Out::Key(k) => out.push_str(&print_string(k)),
            Out::Val(v) => match v {
                Value::Null => out.push_str("nil"),
                Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
                Value::Number(n) => out.push_str(&print_number(n)?),
                Value::String(s) => out.push_str(&print_string(s)),
                Value::Array(items) => {
                    work.push(Out::Lit("]"));
                    for (i, item) in items.iter().enumerate().rev() {
                        work.push(Out::Val(item));
                        if i > 0 {
                            work.push(Out::Lit(" "));
                        }
                    }
                    work.push(Out::Lit("["));
                }
                Value::Object(m) => {
                    let mut entries: Vec<(&String, &Value)> = m.iter().collect();
                    entries.sort_by(|a, b| a.0.cmp(b.0));
                    work.push(Out::Lit("}"));
                    for (i, (k, v)) in entries.into_iter().enumerate().rev() {
                        work.push(Out::Val(v));
                        work.push(Out::Lit(" "));
                        work.push(Out::Key(k));
                        if i > 0 {
                            work.push(Out::Lit(" "));
                        }
                    }
                    work.push(Out::Lit("{"));
                }
            },
        }
    }
    Ok(out)
}

fn print_header(h: &InstanceHeader) -> String {
    let d = &h.definition;
    let mut def = Vec::new();
    if let Some(id) = &d.id {
        def.push(format!(":id {}", print_string(id)));
    }
    def.push(format!(
        ":semantic_sha256 {}",
        print_string(&d.semantic_sha256)
    ));
    if let Some(s) = &d.source {
        def.push(format!(":source {}", print_string(s)));
    }
    def.push(format!(":source_sha256 {}", print_string(&d.source_sha256)));
    format!(
        "  (instance {{:id {}\n             :definition {{{}}}\n             :frontier {}}})",
        print_string(&h.id),
        def.join(" "),
        print_string(&h.frontier)
    )
}

/// Print an instance document (C11.1). `header.frontier` is ignored and
/// recomputed from `sections`. Sections are printed in the given order
/// (callers put `_config` first); empty sections are omitted. The output is
/// re-read with [`read_instance`] before it is returned: a value outside
/// the profile (u64 above `i64::MAX`), or an export that would exceed the
/// reader's depth or size limits, is `nonrepresentable_value` (C11.6) and
/// nothing is returned.
pub fn print_instance(header: &InstanceHeader, sections: &[Section]) -> Result<String, Diagnostic> {
    let out = render_instance(header, sections, true)?;
    let sections: Vec<&Section> = sections.iter().filter(|s| !s.iotas.is_empty()).collect();
    match read_instance(out.as_bytes()) {
        Ok(doc)
            if doc
                .sections
                .iter()
                .map(|s| &s.iotas)
                .eq(sections.iter().map(|s| &s.iotas)) =>
        {
            Ok(out)
        }
        Ok(_) => Err(Diagnostic::error(
            Code::NonrepresentableValue,
            None,
            "the instance does not survive an export round trip",
        )),
        Err(d) => Err(Diagnostic::error(
            Code::NonrepresentableValue,
            None,
            format!("the instance has no valid PIM EDN export: {}", d.message),
        )
        .with_rule(d.code.as_str())),
    }
}

/// The layout of [`print_instance`] **without** the read-back check. With
/// `recompute_frontier` false, `header.frontier` is printed as given.
/// Digests are always computed from the iotas. For tooling and tests that
/// need a document [`read_instance`] would refuse (for example forged ids);
/// exports use [`print_instance`].
pub fn render_instance(
    header: &InstanceHeader,
    sections: &[Section],
    recompute_frontier: bool,
) -> Result<String, Diagnostic> {
    let sections: Vec<&Section> = sections.iter().filter(|s| !s.iotas.is_empty()).collect();
    let header = InstanceHeader {
        frontier: if recompute_frontier {
            frontier(sections.iter().map(|s| (s.ns.as_str(), s.iotas.as_slice())))
        } else {
            header.frontier.clone()
        },
        ..header.clone()
    };
    let mut out = String::from("(pim {:format :pim/document :version 1 :role :instance}\n");
    out.push_str(&print_header(&header));
    let mut count = 0usize;
    for s in &sections {
        out.push_str(&format!("\n  ({JOURNAL_FORM} {}", print_string(&s.ns)));
        for iota in &s.iotas {
            out.push_str("\n    ");
            out.push_str(&print_event(iota)?);
            count += 1;
        }
        out.push(')');
    }
    let trailer = trailer_digest(sections.iter().flat_map(|s| s.iotas.iter()));
    out.push_str(&format!(
        "\n  ({END_FORM} {{:events {count} :digest {}}}))\n",
        print_string(&trailer)
    ));
    Ok(out)
}

// ------------------------------------------------------------------- read

struct Ev {
    form: CstId,
    payload: CstId,
    meta: CstId,
}

struct Sec {
    ns: String,
    events: Vec<Ev>,
}

fn open(cst: &Cst, id: CstId) -> Span {
    cst.node(id).open
}

fn span(cst: &Cst, id: CstId) -> Span {
    cst.node(id).span
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A closed keyword-keyed map: `(key, value)` by key name, or the first
/// unknown key.
fn closed_map(
    cst: &Cst,
    map: CstId,
    allowed: &[&str],
) -> Result<BTreeMap<String, CstId>, Diagnostic> {
    let mut out = BTreeMap::new();
    for (k, v) in cst.map_entries(map) {
        match cst.keyword(k) {
            Some(name) if allowed.contains(&name) => {
                out.insert(name.to_string(), v);
            }
            _ => {
                return Err(Diagnostic::at(
                    Code::UnknownHeaderKey,
                    span(cst, k),
                    format!("unknown key `{}`", cst.source(k)),
                ));
            }
        }
    }
    Ok(out)
}

fn need<'m>(
    cst: &Cst,
    map: CstId,
    m: &'m BTreeMap<String, CstId>,
    key: &str,
    form: &str,
) -> Result<&'m CstId, Diagnostic> {
    m.get(key).ok_or_else(|| {
        Diagnostic::at(
            Code::MissingHeaderKey,
            span(cst, map),
            format!("missing key `:{key}`"),
        )
        .with_form(form)
    })
}

fn string_at(cst: &Cst, id: CstId, what: &str, hex: bool) -> Result<String, Diagnostic> {
    match cst.string(id) {
        Some(s) if (!hex || is_hex64(s)) && !s.is_empty() => Ok(s.to_string()),
        _ => Err(Diagnostic::at(
            Code::BadArgument,
            span(cst, id),
            if hex {
                format!("`{what}` must be 64 lowercase hex digits")
            } else {
                format!("`{what}` must be a non-empty string")
            },
        )),
    }
}

fn read_header(cst: &Cst, form: CstId) -> Result<(InstanceHeader, CstId), Diagnostic> {
    let kids = cst.children(form);
    if kids.len() != 2 {
        return Err(Diagnostic::at(
            Code::BadArity,
            open(cst, form),
            format!("`instance` expects 1 argument, got {}", kids.len() - 1),
        )
        .with_form(INSTANCE_FORM));
    }
    let map = kids[1];
    if cst.kind(map) != NodeKind::Map {
        return Err(Diagnostic::at(
            Code::BadArgument,
            span(cst, map),
            "`instance` expects a header map",
        )
        .with_form(INSTANCE_FORM));
    }
    let m = closed_map(cst, map, HEADER_KEYS)?;
    let id = *need(cst, map, &m, "id", INSTANCE_FORM)?;
    let def = *need(cst, map, &m, "definition", INSTANCE_FORM)?;
    let frontier_node = *need(cst, map, &m, "frontier", INSTANCE_FORM)?;
    let id = string_at(cst, id, ":id", false)?;
    if cst.kind(def) != NodeKind::Map {
        return Err(Diagnostic::at(
            Code::BadArgument,
            span(cst, def),
            "`:definition` must be a map",
        ));
    }
    let dm = closed_map(cst, def, DEFINITION_KEYS)?;
    let semantic = *need(cst, def, &dm, "semantic_sha256", INSTANCE_FORM)?;
    let source_sha = *need(cst, def, &dm, "source_sha256", INSTANCE_FORM)?;
    let definition = DefinitionRecord {
        id: dm
            .get("id")
            .map(|v| string_at(cst, *v, ":definition :id", false))
            .transpose()?,
        semantic_sha256: string_at(cst, semantic, ":semantic_sha256", true)?,
        source_sha256: string_at(cst, source_sha, ":source_sha256", true)?,
        source: dm
            .get("source")
            .map(|v| string_at(cst, *v, ":definition :source", false))
            .transpose()?,
    };
    let frontier = string_at(cst, frontier_node, ":frontier", true)?;
    Ok((
        InstanceHeader {
            id,
            definition,
            frontier,
        },
        frontier_node,
    ))
}

fn misplaced(cst: &Cst, form: CstId, where_: &str) -> Diagnostic {
    match cst.head_symbol(form) {
        Some(h @ (INSTANCE_FORM | JOURNAL_FORM | EVENT_FORM | END_FORM | "namespace" | "app")) => {
            Diagnostic::at(
                Code::FormNotAllowedHere,
                open(cst, form),
                format!("`{h}` is not allowed {where_}"),
            )
            .with_form(h)
        }
        Some(h) => Diagnostic::at(
            Code::UnknownForm,
            span(cst, cst.children(form)[0]),
            format!("unknown form `{h}` {where_}"),
        )
        .with_form(h),
        None => Diagnostic::at(
            Code::BadArgument,
            span(cst, form),
            format!(
                "expected a form {where_}, got a {}",
                cst.kind(form).describe()
            ),
        ),
    }
}

/// Shape of one `(event PAYLOAD META)` form: two map arguments, both
/// admitted data (C1 profile codes).
fn event_shape(cst: &Cst, ev: CstId) -> Result<Ev, Diagnostic> {
    let ek = cst.children(ev);
    if ek.len() != 3 {
        return Err(Diagnostic::at(
            Code::BadArity,
            open(cst, ev),
            format!("`event` expects 2 arguments, got {}", ek.len() - 1),
        )
        .with_form(EVENT_FORM));
    }
    for &m in &ek[1..] {
        if cst.kind(m) != NodeKind::Map {
            return Err(Diagnostic::at(
                Code::BadArgument,
                span(cst, m),
                "`event` expects a payload map and a digest map",
            )
            .with_form(EVENT_FORM));
        }
        // Profile check (C1 codes) of the whole data subtree.
        value_to_json(cst, m).map_err(|mut ds| ds.remove(0))?;
    }
    Ok(Ev {
        form: ev,
        payload: ek[1],
        meta: ek[2],
    })
}

/// Read one `(event PAYLOAD {:digest D})` form outside an instance
/// document (the store file's `command` form, ADR 0021): the same shape,
/// strict decode and per-event digest check as [`read_instance`] steps 1,
/// 3 and 6. `form` must be a list whose head is `event`.
pub(crate) fn read_event_form(cst: &Cst, form: CstId) -> Result<Iota, Diagnostic> {
    let ev = event_shape(cst, form)?;
    let (iota, digest) = decode(cst, &ev)?;
    if event_digest(&iota) != digest {
        return Err(Diagnostic::at(
            Code::DigestMismatch,
            open(cst, form),
            "event digest does not match its content",
        ));
    }
    Ok(iota)
}

/// Print one event form on a single line: `(event PAYLOAD {:digest D})`,
/// exactly as an instance document carries it.
pub fn print_event(iota: &Iota) -> Result<String, Diagnostic> {
    let payload = print_payload(&iota_value(iota))?;
    Ok(format!(
        "({EVENT_FORM} {payload} {{:digest {}}})",
        print_string(&event_digest(iota))
    ))
}

fn read_section(cst: &Cst, form: CstId) -> Result<Sec, Diagnostic> {
    let kids = cst.children(form);
    let Some(&ns_node) = kids.get(1) else {
        return Err(Diagnostic::at(
            Code::BadArity,
            open(cst, form),
            "`journal` expects a namespace string and events",
        )
        .with_form(JOURNAL_FORM));
    };
    let ns = match cst.string(ns_node) {
        Some(s) if s == CONFIG_NS || crate::resolve::is_namespace_name(s) => s.to_string(),
        _ => {
            return Err(Diagnostic::at(
                Code::BadArgument,
                span(cst, ns_node),
                "`journal` expects a namespace name string",
            )
            .with_form(JOURNAL_FORM));
        }
    };
    let mut events = Vec::new();
    for &ev in &kids[2..] {
        if cst.head_symbol(ev) != Some(EVENT_FORM) {
            return Err(misplaced(cst, ev, "in a `journal` section"));
        }
        events.push(event_shape(cst, ev)?);
    }
    Ok(Sec { ns, events })
}

/// Every key in the payload subtree is a string and no value is a keyword
/// (event payloads are exact JSON; keywords are a definition-only spelling).
fn strict_payload(cst: &Cst, root: CstId) -> Result<(), Diagnostic> {
    let end = cst.node(root).subtree_end;
    let mut i = root;
    while i < end {
        let n = cst.node(i);
        if n.discarded {
            i = n.subtree_end;
            continue;
        }
        if let NodeKind::Keyword(k) = n.kind {
            let is_key =
                n.index.is_multiple_of(2) && n.parent.is_some_and(|p| cst.kind(p) == NodeKind::Map);
            return Err(Diagnostic::at(
                Code::UnknownEventField,
                n.span,
                if is_key {
                    format!("event payload key `:{k}` must be a string")
                } else {
                    format!("event payload value `:{k}` must be a string, not a keyword")
                },
            ));
        }
        i += 1;
    }
    Ok(())
}

fn decode(cst: &Cst, ev: &Ev) -> Result<(Iota, String), Diagnostic> {
    strict_payload(cst, ev.payload)?;
    let at = open(cst, ev.form);
    let bad = |m: String| Diagnostic::at(Code::UnknownEventField, at, m).with_form(EVENT_FORM);
    let payload = value_to_json(cst, ev.payload).map_err(|mut ds| ds.remove(0))?;
    let iota: Iota = serde_json::from_value(payload.clone())
        .map_err(|e| bad(format!("malformed event: {e}")))?;
    if canonical(&iota_value(&iota)) != canonical(&payload) {
        return Err(bad(
            "event payload is not in the canonical wire form of its iota".into(),
        ));
    }
    let entries = cst.map_entries(ev.meta);
    let digest = match entries.as_slice() {
        [(k, v)] if cst.keyword(*k) == Some("digest") => cst.string(*v),
        _ => None,
    };
    let Some(digest) = digest else {
        return Err(Diagnostic::at(
            Code::UnknownEventField,
            span(cst, ev.meta),
            "event metadata must be exactly `{:digest \"<sha256>\"}`",
        )
        .with_form(EVENT_FORM));
    };
    Ok((iota, digest.to_string()))
}

/// Read an instance document and run C11.3 steps 1–8 in order, stopping
/// at the first failure:
///
/// 1. syntax, envelope, role (`role_mismatch` unless `:instance`), the
///    instance header (closed: `:id`, `:definition`, `:frontier`) and the
///    body shape (`(instance ...)`, `(journal "<ns>" (event P M)...)`,
///    `(end {:events N :digest D})`), with the C1 profile codes for data;
/// 2. trailer present and last, `:events` = number of events
///    (`partial_document`);
/// 3. strict decode (`unknown_event_field`; payloads must be the canonical
///    wire form, string keys, no keywords; metadata exactly `{:digest S}`);
/// 4. event `ns` = section (`namespace_mismatch`);
/// 5. stamps strictly increasing per section (`invalid_event_order`);
/// 6. per-event digests (`digest_mismatch`);
/// 7. trailer digest (`digest_mismatch`), then the header `:frontier`
///    against the recomputed revision, then the header `:id` and
///    `:definition` against the journal's [`lineage_record`] (each
///    `digest_mismatch`: the header is a view of digest-protected journal
///    data, never an independent authority). A journal with no lineage
///    record passes this step and is refused by the closure check (step 9,
///    `incomplete_closure`);
/// 8. recomputed content ids (`identity_mismatch`).
///
/// A namespace may appear in only one section (`duplicate_declaration`,
/// step 1).
pub fn read_instance(bytes: &[u8]) -> Result<InstanceDoc, Diagnostic> {
    // (1) Syntax, envelope, role.
    crate::envelope::refuse_store_file(bytes)?;
    let shape = crate::syntax::scan(bytes)?;
    crate::envelope::check_shape(&shape)?;
    let cst = crate::syntax::parse(bytes)?;
    let env = crate::envelope::read_envelope(&cst)?;
    require_role(&cst, &env, Role::Instance)?;
    let Some((&first, rest)) = env.body.split_first() else {
        return Err(Diagnostic::at(
            Code::MissingHeaderKey,
            open(&cst, env.pim),
            "an instance document starts with `(instance {...})`",
        ));
    };
    if cst.head_symbol(first) != Some(INSTANCE_FORM) {
        return Err(Diagnostic::at(
            Code::MissingHeaderKey,
            span(&cst, first),
            "an instance document starts with `(instance {...})`",
        ));
    }
    let (header, frontier_node) = read_header(&cst, first)?;
    let mut sections: Vec<Sec> = Vec::new();
    let mut ends: Vec<(usize, CstId)> = Vec::new();
    for (pos, &form) in rest.iter().enumerate() {
        match cst.head_symbol(form) {
            Some(JOURNAL_FORM) => {
                let s = read_section(&cst, form)?;
                if sections.iter().any(|x| x.ns == s.ns) {
                    return Err(Diagnostic::at(
                        Code::DuplicateDeclaration,
                        span(&cst, cst.children(form)[1]),
                        format!("namespace `{}` has more than one journal section", s.ns),
                    )
                    .with_form(JOURNAL_FORM));
                }
                sections.push(s);
            }
            Some(END_FORM) => {
                let kids = cst.children(form);
                let ok = kids.len() == 2 && cst.kind(kids[1]) == NodeKind::Map && {
                    let e = cst.map_entries(kids[1]);
                    e.len() == 2
                        && e.iter().any(|(k, v)| {
                            cst.keyword(*k) == Some("events")
                                && matches!(cst.kind(*v), NodeKind::Integer(n) if *n >= 0)
                        })
                        && e.iter().any(|(k, v)| {
                            cst.keyword(*k) == Some("digest") && cst.string(*v).is_some()
                        })
                };
                if !ok {
                    return Err(Diagnostic::at(
                        Code::BadArgument,
                        span(&cst, form),
                        "the trailer must be `(end {:events N :digest \"<sha256>\"})`",
                    )
                    .with_form(END_FORM));
                }
                ends.push((pos, kids[1]));
            }
            _ => return Err(misplaced(&cst, form, "in an instance body")),
        }
    }

    // (2) Trailer present, last and complete.
    let total: usize = sections.iter().map(|s| s.events.len()).sum();
    let end_map = match ends.as_slice() {
        [(pos, map)] if *pos + 1 == rest.len() => *map,
        [] => {
            return Err(Diagnostic::at(
                Code::PartialDocument,
                cst.node(env.pim).close.unwrap_or(span(&cst, env.pim)),
                "the instance has no `(end ...)` trailer; it is incomplete",
            ));
        }
        [(_, map), ..] => {
            return Err(Diagnostic::at(
                Code::PartialDocument,
                span(&cst, *map),
                "the `(end ...)` trailer must be the last form, exactly once",
            ));
        }
    };
    let entry = |key: &str| {
        cst.map_entries(end_map)
            .into_iter()
            .find(|(k, _)| cst.keyword(*k) == Some(key))
            .map(|(_, v)| v)
            .expect("checked in step 1")
    };
    let events_node = entry("events");
    let declared = match cst.kind(events_node) {
        NodeKind::Integer(n) => *n as u64,
        _ => unreachable!("checked in step 1"),
    };
    if declared != total as u64 {
        return Err(Diagnostic::at(
            Code::PartialDocument,
            span(&cst, events_node),
            format!("the trailer declares {declared} event(s) but the document holds {total}"),
        ));
    }
    let trailer = cst.string(entry("digest")).unwrap_or_default().to_string();

    // (3) Strict decode.
    let mut decoded: Vec<Vec<(Iota, String)>> = Vec::with_capacity(sections.len());
    for s in &sections {
        let mut out = Vec::with_capacity(s.events.len());
        for ev in &s.events {
            out.push(decode(&cst, ev)?);
        }
        decoded.push(out);
    }

    // (4) Namespace of every event.
    for (s, evs) in sections.iter().zip(&decoded) {
        for (ev, (iota, _)) in s.events.iter().zip(evs) {
            if iota.ns.as_str() != s.ns {
                return Err(Diagnostic::at(
                    Code::NamespaceMismatch,
                    open(&cst, ev.form),
                    format!(
                        "event namespace `{}` differs from its journal section `{}`",
                        iota.ns.as_str(),
                        s.ns
                    ),
                ));
            }
        }
    }

    // (5) Strictly increasing stamps per section.
    for (s, evs) in sections.iter().zip(&decoded) {
        for (k, w) in evs.windows(2).enumerate() {
            if w[0].0.stamp() >= w[1].0.stamp() {
                return Err(Diagnostic::at(
                    Code::InvalidEventOrder,
                    open(&cst, s.events[k + 1].form),
                    format!(
                        "event ({}, {}) does not follow ({}, {}) in `{}`",
                        w[1].0.lamport, w[1].0.replica, w[0].0.lamport, w[0].0.replica, s.ns
                    ),
                ));
            }
        }
    }

    // (6) Per-event digests.
    for (s, evs) in sections.iter().zip(&decoded) {
        for (ev, (iota, digest)) in s.events.iter().zip(evs) {
            if event_digest(iota) != *digest {
                return Err(Diagnostic::at(
                    Code::DigestMismatch,
                    open(&cst, ev.form),
                    "event digest does not match its content",
                ));
            }
        }
    }

    // (7) Trailer digest, then the recorded revision.
    if trailer_digest(decoded.iter().flatten().map(|(i, _)| i)) != trailer {
        return Err(Diagnostic::at(
            Code::DigestMismatch,
            span(&cst, entry("digest")),
            "trailer digest does not match the events",
        ));
    }
    let out_sections: Vec<Section> = sections
        .iter()
        .zip(decoded)
        .map(|(s, evs)| Section {
            ns: s.ns.clone(),
            iotas: evs.into_iter().map(|(i, _)| i).collect(),
        })
        .collect();
    let computed = frontier(
        out_sections
            .iter()
            .map(|s| (s.ns.as_str(), s.iotas.as_slice())),
    );
    if computed != header.frontier {
        return Err(Diagnostic::at(
            Code::DigestMismatch,
            span(&cst, frontier_node),
            "header `:frontier` does not match the journal",
        ));
    }
    let config: &[Iota] = out_sections
        .iter()
        .find(|s| s.ns == CONFIG_NS)
        .map_or(&[], |s| s.iotas.as_slice());
    let header_at = open(&cst, first);
    match lineage_record(config) {
        Ok(Some(r)) if r.instance_id == header.id && r.definition == header.definition => {}
        Ok(Some(_)) => {
            return Err(Diagnostic::at(
                Code::DigestMismatch,
                header_at,
                "header `:id` / `:definition` differ from the lineage recorded in the journal",
            ));
        }
        // No record at all: the `_config` closure is incomplete, which step
        // 9 (the closure check, in `pim-app`) refuses as
        // `incomplete_closure` (fixture O-13). A header can never stand in
        // for the record.
        Ok(None) => {}
        Err(m) => {
            return Err(Diagnostic::at(
                Code::DigestMismatch,
                header_at,
                format!("instance lineage in the journal is unreadable: {m}"),
            ));
        }
    }

    // (8) Content identity.
    for (s, sec) in sections.iter().zip(&out_sections) {
        for (ev, iota) in s.events.iter().zip(&sec.iotas) {
            let ok = match &iota.op {
                pim_core::Op::Create { .. } => iota.derived_node_id() == iota.target,
                pim_core::Op::EdgeAdd(e) => e.from == iota.target && iota.derived_edge_id() == e.id,
                pim_core::Op::RefAdd(r) => iota.derived_ref_id() == r.id,
                _ => true,
            };
            if !ok {
                return Err(Diagnostic::at(
                    Code::IdentityMismatch,
                    open(&cst, ev.form),
                    "recorded id differs from the id derived from the event",
                ));
            }
        }
    }

    Ok(InstanceDoc {
        header,
        sections: out_sections,
        frontier: computed,
        source_hash: sha256_hex(bytes),
    })
}
