//! PIM EDN profile (contracts.md C1.2–C1.8b, C3.7): which EDN values are
//! admitted as data, how they map to JSON, and canonical value printing.
//!
//! * `nil`→`null`, booleans, i64 integers, finite f64 floats, strings,
//!   keywords→strings (`:a/b`→`"a/b"`), vectors→arrays, maps→objects.
//! * Map keys are keywords or strings, copied verbatim. No case conversion
//!   is ever applied (`:min_sources` stays `min_sources`).
//! * Sets, tags, characters, `N`/`M` numbers and lists in value position are
//!   `unsupported_construct`; symbols are `symbol_in_value`.
//! * Float printing is exactly `pim_core::model::canonical_json`'s text
//!   (C1.8a); reading uses `str::parse::<f64>` plus `Number::from_f64`
//!   (C1.8b), so print → read → `canonical_json` is the identity on bytes.

use std::collections::{BTreeMap, BTreeSet};

use pim_core::Props;
use pim_core::model::canonical_json;
use serde_json::{Map, Number, Value};

use crate::diag::{Code, Diagnostic};
use crate::syntax::{Cst, CstId, NodeKind, classify_symbol};

/// Create props written by the loader only (ADR 0012 stamps).
pub const NODE_RESERVED_PROPS: &[&str] = &["app", "app_hash"];
/// Edge props written by the loader only (C4.2 alias carrier).
pub const EDGE_RESERVED_PROPS: &[&str] = &[EDGE_ALIAS_PROP];
/// Edge prop that carries an edge's qualified alias (C4.2).
pub const EDGE_ALIAS_PROP: &str = "pim-alias";
/// Label prefix that carries a node's qualified alias (C4.2).
pub const ALIAS_LABEL_PREFIX: &str = "pim-alias:";
/// Label prefix that records a mount: `pim-mount:<name>@<sha256>` on every
/// node a mount created (ADR 0015).
pub const MOUNT_LABEL_PREFIX: &str = "pim-mount:";
/// Separator between a mount name and a document alias in a mounted alias
/// (`<name>#<qualified alias>`). Neither part can contain it (§G).
pub const MOUNT_SEPARATOR: char = '#';

/// True if `s` is a valid declaration alias:
/// `^[A-Za-z][A-Za-z0-9_.-]{0,63}$` (§G). No `/`, `:` or `#`.
pub fn is_alias(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= 64
        && b[0].is_ascii_alphabetic()
        && b[1..]
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'-'))
}

/// True if `s` reads back as exactly the plain symbol `s` with no `/`
/// (a name usable as a form head).
pub fn is_form_name(s: &str) -> bool {
    !s.contains('/') && matches!(classify_symbol(s), Ok(NodeKind::Symbol(ref x)) if x == s)
}

/// True if `:k` reads back as the keyword `k` and `k` has no `/`. Such object
/// keys print as keywords; every other key prints as a string (C1.8).
pub fn is_simple_keyword(k: &str) -> bool {
    !k.contains('/')
        && matches!(classify_symbol(&format!(":{k}")), Ok(NodeKind::Keyword(ref x)) if x == k)
}

fn unsupported(cst: &Cst, id: CstId, detail: String) -> Diagnostic {
    Diagnostic::at(
        Code::UnsupportedConstruct,
        cst.node(id).open,
        format!("unsupported construct: {detail}"),
    )
}

/// Check that the subtree at `root` is admitted data. Errors are collected
/// in document order. If `reserved` is given, keys of the root map listed
/// there are `reserved_property`.
fn check_data(cst: &Cst, root: CstId, reserved: &[&str], diags: &mut Vec<Diagnostic>) {
    let end = cst.node(root).subtree_end;
    let root_discarded = cst.node(root).discarded;
    let mut i = root;
    while i < end {
        let n = cst.node(i);
        if n.discarded && !root_discarded {
            i = n.subtree_end;
            continue;
        }
        // Map keys are checked by their map.
        if i != root
            && n.index.is_multiple_of(2)
            && n.parent.is_some_and(|p| cst.node(p).kind == NodeKind::Map)
        {
            i = n.subtree_end;
            continue;
        }
        let detail = match &n.kind {
            NodeKind::Set => Some("set".to_string()),
            NodeKind::Tagged => Some(format!("tag `{}`", cst.slice(n.open))),
            NodeKind::List => Some("list in value".to_string()),
            NodeKind::Char(_) => Some("character".to_string()),
            NodeKind::BigInt => Some(format!("bigint `{}`", cst.source(i))),
            NodeKind::BigDec => Some(format!("bigdec `{}`", cst.source(i))),
            _ => None,
        };
        if let Some(d) = detail {
            diags.push(unsupported(cst, i, d));
            i = n.subtree_end;
            continue;
        }
        match &n.kind {
            NodeKind::Symbol(s) => diags.push(symbol_in_value(cst, i, s)),
            NodeKind::Map => check_keys(cst, i, if i == root { reserved } else { &[] }, diags),
            _ => {}
        }
        i += 1;
    }
}

fn symbol_in_value(cst: &Cst, id: CstId, s: &str) -> Diagnostic {
    Diagnostic::at(
        Code::SymbolInValue,
        cst.node(id).span,
        format!("symbol `{s}` in value position; values are data, references are declarations"),
    )
}

fn check_keys(cst: &Cst, map: CstId, reserved: &[&str], diags: &mut Vec<Diagnostic>) {
    let mut seen = BTreeSet::new();
    for (k, _) in cst.map_entries(map) {
        let kn = cst.node(k);
        let key = match &kn.kind {
            NodeKind::Keyword(s) | NodeKind::String(s) => s.clone(),
            NodeKind::Symbol(s) => {
                diags.push(symbol_in_value(cst, k, s));
                continue;
            }
            other => {
                diags.push(unsupported(
                    cst,
                    k,
                    format!("{} as map key", other.describe()),
                ));
                continue;
            }
        };
        if !seen.insert(key.clone()) {
            diags.push(Diagnostic::at(
                Code::DuplicatePropertyKey,
                kn.span,
                format!("duplicate property key `{key}`"),
            ));
        } else if reserved.contains(&key.as_str()) {
            diags.push(Diagnostic::at(
                Code::ReservedProperty,
                kn.span,
                format!("reserved property `{key}` is written by the loader only"),
            ));
        }
    }
}

/// JSON key of a map key node (keyword name or string).
pub fn key_text(cst: &Cst, id: CstId) -> Option<&str> {
    cst.keyword(id).or_else(|| cst.string(id))
}

/// Build the JSON value of an already-checked subtree. Iterative.
fn build(cst: &Cst, root: CstId) -> Value {
    let end = cst.node(root).subtree_end;
    let root_discarded = cst.node(root).discarded;
    let mut vals: Vec<Option<Value>> = vec![None; end - root];
    for i in (root..end).rev() {
        let n = cst.node(i);
        if n.discarded && !root_discarded {
            continue;
        }
        let v = match &n.kind {
            NodeKind::Nil => Value::Null,
            NodeKind::Bool(b) => Value::Bool(*b),
            NodeKind::Integer(v) => Value::from(*v),
            NodeKind::Float(f) => Number::from_f64(*f).map_or(Value::Null, Value::Number),
            NodeKind::String(s) | NodeKind::Keyword(s) => Value::String(s.clone()),
            NodeKind::Vector => Value::Array(
                n.children
                    .iter()
                    .map(|c| vals[c - root].take().unwrap_or(Value::Null))
                    .collect(),
            ),
            NodeKind::Map => {
                let mut m = Map::new();
                for (k, v) in cst.map_entries(i) {
                    let key = key_text(cst, k).unwrap_or_default().to_string();
                    m.insert(key, vals[v - root].take().unwrap_or(Value::Null));
                }
                Value::Object(m)
            }
            // Refused by `check_data`; never reached for checked input.
            _ => Value::Null,
        };
        vals[i - root] = Some(v);
    }
    vals[0].take().unwrap_or(Value::Null)
}

/// Map one data value (C1.6). Errors are collected in document order.
pub fn value_to_json(cst: &Cst, id: CstId) -> Result<Value, Vec<Diagnostic>> {
    let mut diags = Vec::new();
    check_data(cst, id, &[], &mut diags);
    if diags.is_empty() {
        Ok(build(cst, id))
    } else {
        Err(diags)
    }
}

/// Map a PROPS map (C1.6, C1.7, C3.7). `reserved` lists loader-owned keys
/// (for example [`NODE_RESERVED_PROPS`]). The node must be a map.
pub fn props_to_json(cst: &Cst, map: CstId, reserved: &[&str]) -> Result<Props, Vec<Diagnostic>> {
    let mut diags = Vec::new();
    check_data(cst, map, reserved, &mut diags);
    if !diags.is_empty() {
        return Err(diags);
    }
    match build(cst, map) {
        Value::Object(m) => Ok(m.into_iter().collect()),
        _ => Ok(Props::new()),
    }
}

/// The value node of each key of a PROPS map, by JSON key (for span-based
/// edits).
pub fn prop_value_nodes(cst: &Cst, map: CstId) -> BTreeMap<String, CstId> {
    cst.map_entries(map)
        .into_iter()
        .filter_map(|(k, v)| key_text(cst, k).map(|s| (s.to_string(), v)))
        .collect()
}

/// Print a string with C1.8 escaping: raw UTF-8; only `"`, `\` and C0
/// controls are escaped (`\t \r \n` named, other C0 as `\uXXXX`).
pub fn print_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Number text (C1.8a): exactly what `canonical_json` emits. A u64 above
/// `i64::MAX` has no PIM EDN form (`nonrepresentable_value`, C11.6).
pub fn print_number(n: &Number) -> Result<String, Diagnostic> {
    if n.as_i64().is_none() && n.is_u64() {
        return Err(Diagnostic::error(
            Code::NonrepresentableValue,
            None,
            format!("integer {n} is outside i64 and has no PIM EDN form"),
        ));
    }
    let mut s = String::new();
    canonical_json(&Value::Number(n.clone()), &mut s);
    Ok(s)
}

enum Out<'a> {
    Val(&'a Value),
    Lit(&'static str),
    Key(&'a str),
}

/// Canonical EDN text of a JSON value (C1.8, C1.8a): `nil`, booleans,
/// numbers as `canonical_json` prints them, C1.8 strings, `[a b]` vectors and
/// `{:k v}` maps with keys sorted. Formatting never changes the JSON value.
pub fn print_value(v: &Value) -> Result<String, Diagnostic> {
    let mut out = String::new();
    let mut work = vec![Out::Val(v)];
    while let Some(w) = work.pop() {
        match w {
            Out::Lit(s) => out.push_str(s),
            Out::Key(k) => {
                if is_simple_keyword(k) {
                    out.push(':');
                    out.push_str(k);
                } else {
                    out.push_str(&print_string(k));
                }
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::parse_str;
    use serde_json::json;

    fn canon(v: &Value) -> String {
        let mut s = String::new();
        canonical_json(v, &mut s);
        s
    }

    #[test]
    fn alias_grammar() {
        assert!(is_alias("a"));
        assert!(is_alias("membership-e1"));
        assert!(!is_alias("plan/research"));
        assert!(!is_alias("1a"));
        assert!(!is_alias(&"a".repeat(65)));
        assert!(is_alias(&"a".repeat(64)));
    }

    #[test]
    fn print_read_identity() {
        let v = json!({"b": [1, -0.0, 1.0, 1e300, 5e-324, "x\"\\\n\u{1}é"], "a/b": null,
                       "min_sources": 3, "1x": true, "": {}});
        let text = print_value(&v).unwrap();
        assert_eq!(
            text,
            "{\"\" {} \"1x\" true \"a/b\" nil :b [1 -0.0 1.0 1e+300 5e-324 \"x\\\"\\\\\\n\\u0001é\"] :min_sources 3}"
        );
        let cst = parse_str(&text).unwrap();
        let back = value_to_json(&cst, cst.roots()[0]).unwrap();
        assert_eq!(canon(&back), canon(&v));
    }

    #[test]
    fn u64_is_nonrepresentable() {
        let e = print_value(&json!(u64::MAX)).unwrap_err();
        assert_eq!(e.code, Code::NonrepresentableValue);
    }
}
