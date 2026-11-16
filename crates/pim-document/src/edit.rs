//! Localized source edits of a `:definition` document (contracts.md C8.5).
//!
//! An edit patches only the bytes of the changed value, the inserted map
//! entry or the inserted PROPS map; every other byte (comments, layout,
//! declaration order) is kept. After each patch the whole document is
//! re-read and recompiled, and its semantic form (§L.5) must equal the
//! previous semantic form with exactly the intended change applied;
//! otherwise the edit is refused and nothing is returned. A stale source
//! (sha256 differs from the one the caller read) is `stale_document`.
//!
//! Pure: no file access. `pim-app` adds locking and the atomic write.

use pim_core::model::canonical_json;
use serde_json::Value;

use crate::diag::{Code, Diagnostic};
use crate::lower::source_hash;
use crate::profile::{NODE_RESERVED_PROPS, is_simple_keyword, print_string, print_value};
use crate::syntax::{Cst, CstId, NodeKind, parse_str};
use crate::{AppCatalog, Compiled, compile_definition};

/// One source edit of a node declaration's authored props.
#[derive(Clone, Debug, PartialEq)]
pub enum EditOp {
    /// Set prop `key` of node `alias` to `value` (replace the value, or
    /// insert the entry / a PROPS map).
    SetProp {
        /// Qualified node alias.
        alias: String,
        /// JSON key.
        key: String,
        /// New value (C1.6 domain).
        value: Value,
    },
    /// Remove prop `key` from node `alias` (an absent key is refused).
    UnsetProp {
        /// Qualified node alias.
        alias: String,
        /// JSON key.
        key: String,
    },
}

/// A verified edit.
#[derive(Clone, Debug)]
pub struct EditOutcome {
    /// The patched document text.
    pub text: String,
    /// sha256 of the source the edit was applied to.
    pub previous_sha256: String,
    /// sha256 of [`EditOutcome::text`].
    pub source_sha256: String,
    /// The recompiled result.
    pub compiled: Compiled,
    /// `(start, end)` byte ranges of the original text that were replaced,
    /// per edit, in the coordinates of the text before that edit.
    pub patches: Vec<(usize, usize)>,
}

fn canon(v: &Value) -> String {
    let mut s = String::new();
    canonical_json(v, &mut s);
    s
}

fn key_text(key: &str) -> String {
    if is_simple_keyword(key) {
        format!(":{key}")
    } else {
        print_string(key)
    }
}

/// The list node whose span equals `span` (the declaring form).
fn form_at(cst: &Cst, span: crate::Span) -> Option<CstId> {
    (0..cst.len()).find(|i| cst.node(*i).span == span && cst.kind(*i) == NodeKind::List)
}

fn alias_of(op: &EditOp) -> (&str, &str) {
    match op {
        EditOp::SetProp { alias, key, .. } | EditOp::UnsetProp { alias, key } => (alias, key),
    }
}

/// The semantic form with `op` applied to node `alias`'s props.
fn intended(semantic: &Value, op: &EditOp) -> Value {
    let mut out = semantic.clone();
    let (alias, key) = alias_of(op);
    if let Some(nodes) = out["nodes"].as_array_mut()
        && let Some(n) = nodes.iter_mut().find(|n| n["alias"] == alias)
    {
        if !n["props"].is_object() {
            n["props"] = Value::Object(Default::default());
        }
        let props = n["props"].as_object_mut().expect("object");
        match op {
            EditOp::SetProp { value, .. } => {
                props.insert(key.to_string(), value.clone());
            }
            EditOp::UnsetProp { .. } => {
                props.remove(key);
            }
        }
    }
    out
}

fn splice(text: &str, a: usize, b: usize, with: &str) -> String {
    let mut s = String::with_capacity(text.len() + with.len());
    s.push_str(&text[..a]);
    s.push_str(with);
    s.push_str(&text[b..]);
    s
}

/// Patch the text for one op; returns the new text and the replaced range.
fn patch(c: &Compiled, op: &EditOp) -> Result<(String, (usize, usize)), Diagnostic> {
    let (alias, key) = alias_of(op);
    let cst = &c.cst;
    let text = cst.text();
    let node = c.definition.node(alias).ok_or_else(|| {
        Diagnostic::error(
            Code::UnresolvedReference,
            None,
            format!("no node declaration has alias `{alias}`"),
        )
        .with_alias(alias)
    })?;
    if NODE_RESERVED_PROPS.contains(&key) {
        return Err(Diagnostic::at(
            Code::ReservedProperty,
            node.span,
            format!("reserved property `{key}` is written by the loader only"),
        )
        .with_alias(alias));
    }
    match op {
        EditOp::SetProp { value, .. } => {
            let printed = print_value(value)?;
            if let Some(&v) = node.prop_nodes.get(key) {
                let new = cst.replace_node_text(v, &printed)?;
                let s = cst.node(v).span;
                return Ok((new.print(), (s.byte_start, s.byte_end)));
            }
            let entry = format!("{} {printed}", key_text(key));
            if let Some(map) = node.props_node {
                let n = cst.node(map);
                let close = n.close.expect("a map has a closing brace").byte_start;
                let (at, ins) = match cst.children(map).last() {
                    Some(last) => (cst.node(*last).span.byte_end, format!(" {entry}")),
                    None => (close, entry),
                };
                return Ok((splice(text, at, at, &ins), (at, at)));
            }
            let form = form_at(cst, node.span).ok_or_else(|| {
                Diagnostic::at(Code::BadArgument, node.span, "declaration not found")
            })?;
            let last = *cst.children(form).last().expect("a declaration has a head");
            let at = cst.node(last).span.byte_end;
            Ok((splice(text, at, at, &format!(" {{{entry}}}")), (at, at)))
        }
        EditOp::UnsetProp { .. } => {
            let (Some(&v), Some(map)) = (node.prop_nodes.get(key), node.props_node) else {
                return Err(Diagnostic::at(
                    Code::BadArgument,
                    node.span,
                    format!("node `{alias}` has no authored prop `{key}`"),
                )
                .with_alias(alias));
            };
            let k = cst
                .map_entries(map)
                .into_iter()
                .find(|(_, val)| *val == v)
                .map(|(k, _)| k)
                .expect("value node belongs to the map");
            let mut a = cst.node(k).span.byte_start;
            let mut b = cst.node(v).span.byte_end;
            let bytes = text.as_bytes();
            let is_blank = |c: u8| matches!(c, b' ' | b'\t' | b',');
            if cst.map_entries(map).first().map(|(k0, _)| *k0) == Some(k) {
                while b < bytes.len() && is_blank(bytes[b]) {
                    b += 1;
                }
            } else {
                while a > 0 && is_blank(bytes[a - 1]) {
                    a -= 1;
                }
            }
            Ok((splice(text, a, b, ""), (a, b)))
        }
    }
}

/// Apply `edits` in order to a `:definition` document.
///
/// `expected_sha256`, when given, must equal the sha256 of `bytes`
/// (`stale_document` otherwise). Each edit is patched, re-read and
/// recompiled against `catalog`; the new semantic form must equal the
/// intended one exactly, or the whole edit is refused (`bad_argument`).
pub fn edit_definition(
    bytes: &[u8],
    expected_sha256: Option<&str>,
    catalog: &AppCatalog,
    edits: &[EditOp],
) -> Result<EditOutcome, Vec<Diagnostic>> {
    let previous = source_hash(bytes);
    if let Some(want) = expected_sha256
        && want != previous
    {
        return Err(vec![Diagnostic::error(
            Code::StaleDocument,
            None,
            format!("the source changed since it was read (sha256 {previous}, expected {want})"),
        )]);
    }
    if edits.is_empty() {
        return Err(vec![Diagnostic::error(
            Code::BadArgument,
            None,
            "nothing to edit",
        )]);
    }
    let mut compiled = compile_definition(bytes, catalog)?;
    let mut patches = Vec::new();
    for op in edits {
        let want = intended(&compiled.semantic, op);
        let (text, range) = patch(&compiled, op).map_err(|d| vec![d])?;
        let refuse = |why: String| {
            vec![
                Diagnostic::error(
                    Code::BadArgument,
                    None,
                    format!("the patched source was refused ({why}); nothing was written"),
                )
                .with_alias(alias_of(op).0),
            ]
        };
        parse_str(&text).map_err(|d| refuse(d.message))?;
        let next = compile_definition(text.as_bytes(), catalog)
            .map_err(|ds| refuse(ds[0].message.clone()))?;
        if canon(&next.semantic) != canon(&want) {
            return Err(refuse("its meaning differs from the intended edit".into()));
        }
        patches.push(range);
        compiled = next;
    }
    let text = compiled.cst.text().to_string();
    Ok(EditOutcome {
        source_sha256: source_hash(text.as_bytes()),
        previous_sha256: previous,
        text,
        compiled,
        patches,
    })
}
