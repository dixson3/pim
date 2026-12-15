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
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use pim_core::merge::NodeRecord;
use pim_core::{Error, Result};
use pim_document::profile::{print_number, print_string};
use serde_json::Value;

use crate::config::CONFIG_NS;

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

/// What [`redact_records`] replaced.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Replaced {
    /// Replaced values per literal, in literal order. A value that
    /// contained two literals counts for both.
    pub matched: Vec<u64>,
    /// One entry per replaced value, in record order.
    pub positions: Vec<Position>,
}

struct Pass<'a> {
    literals: &'a Literals,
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

    fn text(&mut self, s: &mut String, field: &str) {
        let hits = self.literals.hits(s);
        if self.replaced(&hits, field) {
            *s = REDACTION_MARKER.to_string();
        }
    }

    fn value(&mut self, v: &mut Value, field: &str) {
        match v {
            Value::String(s) => self.text(s, field),
            Value::Number(n) => {
                let hits = self.literals.hits(&number_text(n));
                if self.replaced(&hits, field) {
                    *v = Value::String(REDACTION_MARKER.to_string());
                }
            }
            Value::Array(items) => {
                for (i, item) in items.iter_mut().enumerate() {
                    self.value(item, &format!("{field}[{i}]"));
                }
            }
            Value::Object(map) => {
                for (k, item) in map.iter_mut() {
                    self.value(item, &format!("{field}.{k}"));
                }
            }
            Value::Null | Value::Bool(_) => {}
        }
    }
}

/// The decimal text the store file prints for `n`.
fn number_text(n: &serde_json::Number) -> String {
    print_number(n).unwrap_or_else(|_| n.to_string())
}

/// Replace every value position of `records` that contains a literal by
/// [`REDACTION_MARKER`]. Records of the `_config` namespace are not
/// touched: [`scan_records`] reports a literal there.
pub fn redact_records(records: &mut [NodeRecord], literals: &Literals) -> Replaced {
    let mut pass = Pass {
        literals,
        node: String::new(),
        out: Replaced {
            matched: vec![0; literals.len()],
            positions: Vec::new(),
        },
    };
    for record in records {
        let node = &mut record.node;
        if node.ns.as_str() == CONFIG_NS {
            continue;
        }
        pass.node = node.id.to_hex();
        for (name, value) in node.props.iter_mut() {
            pass.value(value, &format!("props.{name}"));
        }
        for (i, comment) in node.comments.iter_mut().enumerate() {
            pass.text(&mut comment.body, &format!("comments[{i}]"));
        }
        if let Some(reason) = node.close_reason.as_mut() {
            pass.text(reason, "close_reason");
        }
        for edge in &mut node.edges_out {
            let id = edge.id.to_hex();
            for (name, value) in edge.props.iter_mut() {
                pass.value(value, &format!("edges[{id}].props.{name}"));
            }
        }
        for r in &mut node.refs {
            pass.text(&mut r.target, &format!("refs[{}].target", r.id.to_hex()));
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
            });
        }
    }

    fn walk(&mut self, v: &Value) {
        match v {
            Value::String(s) => self.check(s, false),
            Value::Number(n) => self.check(&number_text(n), false),
            Value::Array(items) => {
                for (i, item) in items.iter().enumerate() {
                    let label = match item.get("id").and_then(Value::as_str) {
                        Some(id) => format!("[{id}]"),
                        None => format!("[{i}]"),
                    };
                    self.path.push(label);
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

/// The refusal for literals found in structure positions: each position as
/// its literal's number, the node id and the field. Nothing was written.
pub fn refuse_structure(found: &[Found], literals: &Literals) -> Error {
    let mut lines: Vec<String> = Vec::new();
    for f in found {
        let node = if literals.any(&f.node) {
            WITHHELD
        } else {
            f.node.as_str()
        };
        let line = format!(
            "literal {} in node {node} {}",
            f.literal,
            field(f, literals)
        );
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    Error::InvalidArgs(literals.scrub(&format!(
        "a literal occurs where it cannot be replaced (a name, an id, a label, a kind, another \
         structure field, or a node of the {CONFIG_NS} namespace): {}; nothing was written",
        lines.join("; ")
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
