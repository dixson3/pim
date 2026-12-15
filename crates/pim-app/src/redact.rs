//! Literal values named for removal by a redacting `pim compress` (#76),
//! and the passes that act on them: replacing a value that contains one,
//! finding one where it cannot be replaced, searching a file's bytes for
//! one, and keeping one out of every message and result.
//!
//! A literal is matched as an exact, case-sensitive substring. A literal is
//! referred to by its number (from 1, in the order given) and never by its
//! text.
//!
//! * **Value positions** ([`redact_records`]) are replaced whole by
//!   [`REDACTION_MARKER`]: string and number leaves at any depth inside a
//!   node prop value or an edge prop value, comment bodies, the close
//!   reason, and the target of an external ref. A number is matched on the
//!   decimal text the store file prints for it. Booleans and nulls stay.
//! * **Structure positions** ([`scan_records`]) are every other string and
//!   number a record carries (ids, namespace, kind, status, prop names,
//!   nested keys, label text, edge types, ref kind and role, actors,
//!   replicas, times and stamps), and every node of the `_config`
//!   namespace as a whole. A literal found there is not replaced: the
//!   caller refuses the command.
//! * **Protected values** ([`guard`]) are prop values in a value position
//!   that a process definition digest covers or that PIM reads back as an
//!   identifier, a compared string, a command or a number. They are left
//!   as they are and refuse the command like a structure position.
//!
//! Digests of replaced content (`result_sha256`, `params_sha256`,
//! `key_sha256`) and content-derived ids are not recomputed: they stay as
//! commitments to the removed value.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use pim_core::merge::NodeRecord;
use pim_core::{Edge, Error, Node, Result};
use pim_document::profile::{print_number, print_string};
use serde_json::Value;

use crate::config::CONFIG_NS;

pub mod guard;

use guard::{Guard, Why};

/// What a redacting `pim compress` writes in place of a value that
/// contained a named literal. It is fixed and carries no digest of the
/// value it replaced: a digest of a short secret can be searched.
pub const REDACTION_MARKER: &str = "[pim:redacted]";

/// What a message shows in place of a part that contains a literal.
const WITHHELD: &str = "<withheld>";

/// The literals of one redaction, validated: at least one, none empty, and
/// none a substring of [`REDACTION_MARKER`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Literals {
    values: Vec<String>,
    /// Each literal as the store file prints it inside a string, when that
    /// differs from the literal itself.
    escaped: Vec<Option<String>>,
}

impl Literals {
    /// Validate `values`, numbered from 1 in the order given.
    pub fn new(values: Vec<String>) -> Result<Self> {
        if values.is_empty() {
            return Err(Error::InvalidArgs(
                "a redaction was requested but no literal was given".into(),
            ));
        }
        for (i, v) in values.iter().enumerate() {
            if v.is_empty() {
                return Err(Error::InvalidArgs(format!(
                    "literal {} is empty; an empty literal matches every value",
                    i + 1
                )));
            }
            if REDACTION_MARKER.contains(v.as_str()) {
                return Err(Error::InvalidArgs(format!(
                    "literal {} is part of the redaction marker, which replaces every \
                     redacted value",
                    i + 1
                )));
            }
        }
        let escaped = values
            .iter()
            .map(|v| {
                let printed = print_string(v);
                let inner = &printed[1..printed.len() - 1];
                (inner != v).then(|| inner.to_string())
            })
            .collect();
        Ok(Literals { values, escaped })
    }

    /// Number of literals.
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Never true: a redaction has at least one literal.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// Indexes (from 0) of the literals `text` contains.
    fn hits(&self, text: &str) -> Vec<usize> {
        (0..self.values.len())
            .filter(|i| text.contains(self.values[*i].as_str()))
            .collect()
    }

    fn any(&self, text: &str) -> bool {
        self.values.iter().any(|v| text.contains(v.as_str()))
    }

    /// Per literal: whether `bytes` contain it, as its UTF-8 bytes or in
    /// the form the store file prints it inside a string.
    pub fn in_bytes(&self, bytes: &[u8]) -> Vec<bool> {
        (0..self.values.len())
            .map(|i| {
                contains(bytes, self.values[i].as_bytes())
                    || self.escaped[i]
                        .as_ref()
                        .is_some_and(|e| contains(bytes, e.as_bytes()))
            })
            .collect()
    }

    /// `text` with every occurrence of a literal taken out: first replaced
    /// by a placeholder, and where a literal still occurs (it is part of
    /// the placeholder or was formed by a replacement) deleted until none
    /// is left.
    pub fn scrub(&self, text: &str) -> String {
        if !self.any(text) {
            return text.to_string();
        }
        let mut out = text.to_string();
        for v in &self.values {
            out = out.replace(v.as_str(), WITHHELD);
        }
        while self.any(&out) {
            for v in &self.values {
                out = out.replace(v.as_str(), "");
            }
        }
        out
    }

    /// [`Literals::scrub`] on every string value of `value`. Object keys
    /// are the fixed names of the result and are left alone.
    pub fn scrub_value(&self, value: &mut Value) {
        match value {
            Value::String(s) => {
                if self.any(s) {
                    *s = self.scrub(s);
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|v| self.scrub_value(v)),
            Value::Object(map) => map.values_mut().for_each(|v| self.scrub_value(v)),
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }

    /// `e` with the same code and its message scrubbed. Variants whose
    /// text is not a free message are returned as they are when no literal
    /// occurs in them, and as `invalid_args` with the scrubbed text
    /// otherwise.
    pub fn scrub_error(&self, e: Error) -> Error {
        let shown = e.to_string();
        if !self.any(&shown) {
            return e;
        }
        match e {
            Error::InvalidArgs(m) => Error::InvalidArgs(self.scrub(&m)),
            Error::NotFound(m) => Error::NotFound(self.scrub(&m)),
            Error::Conflict(m) => Error::Conflict(self.scrub(&m)),
            Error::DbBusy(m) => Error::DbBusy(self.scrub(&m)),
            Error::Wal(m) => Error::Wal(self.scrub(&m)),
            Error::Internal(m) => Error::Internal(self.scrub(&m)),
            Error::Unsupported(m) => Error::Unsupported(self.scrub(&m)),
            Error::Io(io) => Error::Io(std::io::Error::new(io.kind(), self.scrub(&io.to_string()))),
            _ => Error::InvalidArgs(self.scrub(&shown)),
        }
    }
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.len() >= needle.len() && {
        let first = needle[0];
        let last = hay.len() - needle.len();
        (0..=last).any(|i| hay[i] == first && &hay[i..i + needle.len()] == needle)
    }
}

/// One replaced value: the node (full hex id) and the field, never the
/// value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Position {
    /// Full hex id of the node whose record held the value.
    pub node: String,
    /// The field: `props.NAME` (with `.KEY` and `[INDEX]` for a nested
    /// value), `comments[INDEX]` (from 0, in the node's comment order),
    /// `close_reason`, `edges[EDGE ID].props.NAME`, `refs[REF ID].target`.
    pub field: String,
}

/// What [`redact_records`] replaced, and what it left because a rule of
/// [`guard`] protects it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Replaced {
    /// Replaced values per literal, in literal order. A value that
    /// contained two literals counts for both.
    pub matched: Vec<u64>,
    /// One entry per replaced value, in record order.
    pub positions: Vec<Position>,
    /// Values that contain a literal and were not replaced, with the
    /// reason. The caller refuses the command when there is one.
    pub protected: Vec<Found>,
}

/// Which props a leaf belongs to.
#[derive(Clone, Copy)]
enum Owner<'a> {
    Node(&'a Node),
    Edge(&'a Node, &'a Edge),
}

struct Pass<'a> {
    literals: &'a Literals,
    guard: &'a Guard,
    node: String,
    out: Replaced,
}

impl Pass<'_> {
    fn replaced(&mut self, hits: &[usize], field: &str) -> bool {
        if hits.is_empty() {
            return false;
        }
        for i in hits {
            self.out.matched[*i] += 1;
        }
        self.out.positions.push(Position {
            node: self.node.clone(),
            field: field.to_string(),
        });
        true
    }

    fn protect(&mut self, hits: &[usize], path: &[String], why: Why) {
        for i in hits {
            self.out.protected.push(Found {
                literal: i + 1,
                node: self.node.clone(),
                path: path.to_vec(),
                name: false,
                why: Some(why),
            });
        }
    }

    /// A comment body, close reason or ref target, at record path `path`.
    fn text(&mut self, s: &mut String, field: &str, path: &[&str]) {
        let hits = self.literals.hits(s);
        if hits.is_empty() {
            return;
        }
        if self.guard.is_id(s) {
            let path: Vec<String> = path.iter().map(|p| p.to_string()).collect();
            self.protect(&hits, &path, Why::Id);
        } else if self.replaced(&hits, field) {
            *s = REDACTION_MARKER.to_string();
        }
    }

    /// A prop value. `field` names it in a [`Position`]; `path` is its
    /// place in the record form, of which the last `depth` segments are
    /// the prop name and what is below it.
    fn value(
        &mut self,
        owner: Owner<'_>,
        v: &mut Value,
        field: &str,
        path: &mut Vec<String>,
        depth: usize,
    ) {
        match v {
            Value::String(_) | Value::Number(_) => {
                let text = match &*v {
                    Value::Number(n) => number_text(n),
                    other => other.as_str().unwrap_or_default().to_string(),
                };
                let hits = self.literals.hits(&text);
                if hits.is_empty() {
                    return;
                }
                let below = &path[path.len() - depth..];
                let why = match owner {
                    Owner::Node(node) => self.guard.node_leaf(node, below, v),
                    Owner::Edge(node, edge) => self.guard.edge_leaf(node, edge, below, v),
                };
                match why {
                    Some(why) => self.protect(&hits, path, why),
                    None => {
                        self.replaced(&hits, field);
                        *v = Value::String(REDACTION_MARKER.to_string());
                    }
                }
            }
            Value::Array(items) => {
                for (i, item) in items.iter_mut().enumerate() {
                    path.push(index_label(item, i));
                    self.value(owner, item, &format!("{field}[{i}]"), path, depth + 1);
                    path.pop();
                }
            }
            Value::Object(map) => {
                for (k, item) in map.iter_mut() {
                    path.push(k.clone());
                    self.value(owner, item, &format!("{field}.{k}"), path, depth + 1);
                    path.pop();
                }
            }
            Value::Null | Value::Bool(_) => {}
        }
    }
}

/// How the record form's path names item `i` of a list: by the item's
/// `id` when it has one.
fn index_label(item: &Value, i: usize) -> String {
    match item.get("id").and_then(Value::as_str) {
        Some(id) => format!("[{id}]"),
        None => format!("[{i}]"),
    }
}

/// The decimal text the store file prints for `n`.
fn number_text(n: &serde_json::Number) -> String {
    print_number(n).unwrap_or_else(|_| n.to_string())
}

/// Replace every value position of `records` that contains a literal by
/// [`REDACTION_MARKER`], except where a rule of [`guard`] protects the
/// value: those are returned as [`Replaced::protected`]. Records of the
/// `_config` namespace are not touched: [`scan_records`] reports a literal
/// there.
pub fn redact_records(records: &mut [NodeRecord], literals: &Literals) -> Replaced {
    let guard = Guard::new(records);
    let mut pass = Pass {
        literals,
        guard: &guard,
        node: String::new(),
        out: Replaced {
            matched: vec![0; literals.len()],
            positions: Vec::new(),
            protected: Vec::new(),
        },
    };
    for record in records {
        if record.node.ns.as_str() == CONFIG_NS {
            continue;
        }
        // The rules read the node as it was; the replacement works on a
        // copy of its props.
        let before = record.node.clone();
        let node = &mut record.node;
        pass.node = node.id.to_hex();
        for (name, value) in node.props.iter_mut() {
            let mut path = vec!["node".to_string(), "props".to_string(), name.clone()];
            pass.value(
                Owner::Node(&before),
                value,
                &format!("props.{name}"),
                &mut path,
                1,
            );
        }
        for (i, comment) in node.comments.iter_mut().enumerate() {
            let index = format!("[{i}]");
            pass.text(
                &mut comment.body,
                &format!("comments[{i}]"),
                &["node", "comments", &index, "body"],
            );
        }
        if let Some(reason) = node.close_reason.as_mut() {
            pass.text(reason, "close_reason", &["node", "close_reason"]);
        }
        for (edge, edge_before) in node.edges_out.iter_mut().zip(&before.edges_out) {
            let id = edge.id.to_hex();
            for (name, value) in edge.props.iter_mut() {
                let mut path = vec![
                    "node".to_string(),
                    "edges_out".to_string(),
                    format!("[{id}]"),
                    "props".to_string(),
                    name.clone(),
                ];
                pass.value(
                    Owner::Edge(&before, edge_before),
                    value,
                    &format!("edges[{id}].props.{name}"),
                    &mut path,
                    1,
                );
            }
        }
        for r in &mut node.refs {
            let id = r.id.to_hex();
            let index = format!("[{id}]");
            pass.text(
                &mut r.target,
                &format!("refs[{id}].target"),
                &["node", "refs", &index, "target"],
            );
        }
    }
    pass.out
}

/// A literal found where it cannot be replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Number of the literal, from 1.
    pub literal: usize,
    /// Full hex id of the node whose record holds it.
    pub node: String,
    /// Where in the record, as path segments.
    path: Vec<String>,
    /// The literal is in the name at the end of `path`, not in a value.
    name: bool,
    /// The rule of [`guard`] that protects the value, for a prop value
    /// that would otherwise be replaced.
    pub why: Option<Why>,
}

struct Scan<'a> {
    literals: &'a Literals,
    node: String,
    path: Vec<String>,
    found: Vec<Found>,
}

impl Scan<'_> {
    fn check(&mut self, text: &str, name: bool) {
        for i in self.literals.hits(text) {
            self.found.push(Found {
                literal: i + 1,
                node: self.node.clone(),
                path: self.path.clone(),
                name,
                why: None,
            });
        }
    }

    fn walk(&mut self, v: &Value) {
        match v {
            Value::String(s) => self.check(s, false),
            Value::Number(n) => self.check(&number_text(n), false),
            Value::Array(items) => {
                for (i, item) in items.iter().enumerate() {
                    self.path.push(index_label(item, i));
                    self.walk(item);
                    self.path.pop();
                }
            }
            Value::Object(map) => {
                for (k, item) in map {
                    self.path.push(k.clone());
                    self.check(k, true);
                    self.walk(item);
                    self.path.pop();
                }
            }
            Value::Null | Value::Bool(_) => {}
        }
    }
}

/// Every occurrence of a literal in any string, number or name of
/// `records`, in their record form. After [`redact_records`] these are the
/// structure positions; on records read back from a printed file they are
/// whatever the file still holds.
pub fn scan_records(records: &[NodeRecord], literals: &Literals) -> Result<Vec<Found>> {
    let mut scan = Scan {
        literals,
        node: String::new(),
        path: Vec::new(),
        found: Vec::new(),
    };
    for record in records {
        scan.node = record.node.id.to_hex();
        scan.walk(&record.to_value()?);
    }
    Ok(scan.found)
}

/// The field a [`Found`] names, in the vocabulary of [`Position::field`]:
/// node fields by their name (`kind`, `labels[0]`, `props.NAME`,
/// `edges[EDGE ID].type`), merge stamps under `stamps.`. A part that
/// contains a literal is withheld.
fn field(found: &Found, literals: &Literals) -> String {
    let mut parts: Vec<String> = found.path.clone();
    match parts.first().map(String::as_str) {
        Some("node") => {
            parts.remove(0);
            if parts.first().map(String::as_str) == Some("edges_out") {
                parts[0] = "edges".into();
            }
        }
        _ => parts.insert(0, "stamps".into()),
    }
    let mut out = String::new();
    for part in &parts {
        let index = part.starts_with('[');
        let shown = match (literals.any(part), index) {
            (false, _) => part.clone(),
            (true, true) => format!("[{WITHHELD}]"),
            (true, false) => WITHHELD.to_string(),
        };
        if !out.is_empty() && !index {
            out.push('.');
        }
        out.push_str(&shown);
    }
    if found.name {
        out.push_str(" (name)");
    }
    out
}

/// The refusal for literals found where they cannot be replaced: each
/// position as its literal's number, the node id and the field, and for a
/// value that a rule of [`guard`] protects (`protected`, from
/// [`Replaced::protected`]) the reason. Nothing was written.
pub fn refuse_structure(found: &[Found], protected: &[Found], literals: &Literals) -> Error {
    let same =
        |a: &Found, b: &Found| a.literal == b.literal && a.node == b.node && a.path == b.path;
    let mut lines: Vec<String> = Vec::new();
    let unseen = protected
        .iter()
        .filter(|p| !found.iter().any(|f| same(f, p)));
    for f in found.iter().chain(unseen) {
        let node = if literals.any(&f.node) {
            WITHHELD
        } else {
            f.node.as_str()
        };
        let why = f
            .why
            .or_else(|| protected.iter().find(|p| !f.name && same(f, p))?.why)
            .map(|w| format!(" ({})", w.as_str()))
            .unwrap_or_default();
        let line = format!(
            "literal {} in node {node} {}{why}",
            f.literal,
            field(f, literals)
        );
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    Error::InvalidArgs(literals.scrub(&format!(
        "a literal occurs where it cannot be replaced (a name, an id, a label, a kind, another \
         structure field, a node of the {CONFIG_NS} namespace, or a value PIM reads back or \
         covers with a digest): {}; nothing was written",
        lines.join("; ")
    )))
}

/// The refusal for a redaction after which a process definition would no
/// longer have the digest it had: `changed` names the process nodes.
pub fn refuse_digest(changed: &[String], literals: &Literals) -> Error {
    Error::InvalidArgs(literals.scrub(&format!(
        "the redaction would change the definition digest of process {}; nothing was written",
        changed.join(", ")
    )))
}

/// The refusal for literals whose bytes are in the text of the file to be
/// written (or of an already compressed file) outside a replaceable value.
pub fn refuse_bytes(present: &[bool], literals: &Literals) -> Error {
    let numbers: Vec<String> = present
        .iter()
        .enumerate()
        .filter(|(_, p)| **p)
        .map(|(i, _)| (i + 1).to_string())
        .collect();
    Error::InvalidArgs(literals.scrub(&format!(
        "literal {} still occurs in the store file's text outside a replaceable value (in the \
         file's own syntax, a head, a digest or the clock, or it was given in the file's escaped \
         form instead of its decoded form); nothing was written",
        numbers.join(", ")
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lits(v: &[&str]) -> Literals {
        Literals::new(v.iter().map(|s| s.to_string()).collect()).unwrap()
    }

    #[test]
    fn empty_and_marker_literals_are_refused_by_number() {
        for (values, number) in [
            (vec!["ok", ""], "literal 2"),
            (vec!["pim"], "literal 1"),
            (vec!["zz", "yy", REDACTION_MARKER], "literal 3"),
        ] {
            let e = Literals::new(values.iter().map(|s| s.to_string()).collect()).unwrap_err();
            let Error::InvalidArgs(m) = e else {
                panic!("{e}")
            };
            assert!(m.starts_with(number), "{m}");
        }
        assert!(matches!(
            Literals::new(Vec::new()),
            Err(Error::InvalidArgs(_))
        ));
    }

    #[test]
    fn bytes_are_searched_raw_and_in_the_printed_form() {
        let l = lits(&["a\"b", "plain", "line\nbreak"]);
        assert_eq!(l.in_bytes(b"x a\"b y"), [true, false, false]);
        assert_eq!(l.in_bytes(br#"x a\"b y"#), [true, false, false]);
        assert_eq!(l.in_bytes(br"a plain line\nbreak"), [false, true, true]);
        assert_eq!(l.in_bytes(b""), [false, false, false]);
    }

    #[test]
    fn scrub_leaves_no_literal_even_one_inside_the_placeholder() {
        let l = lits(&["secret", "held", "<>"]);
        let out = l.scrub("the secret is withheld <> here");
        assert!(!l.any(&out), "{out}");
        assert!(out.starts_with("the "), "{out}");
        assert_eq!(l.scrub("nothing here"), "nothing here");
        let e = l.scrub_error(Error::Io(std::io::Error::other("/tmp/secret/x")));
        assert!(matches!(e, Error::Io(_)));
        assert!(!e.to_string().contains("secret"));
    }
}
