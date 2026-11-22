//! Canonical definition export (ADR 0014): `pim doc format`.
//!
//! [`format_definition`] compiles a `:definition` document through the
//! normal path ([`crate::compile_definition`]: syntax, envelope, role, app
//! resolution, vocabulary, declarations, resolution, C12 profile) and prints
//! the resolved [`Definition`] back as canonical PIM EDN declarations. It is
//! explicit only: nothing else in this crate reformats a document, and a
//! no-op read/write keeps bytes exactly (C2.2). Comments, layout,
//! declaration order and the choice of declaring forms are dropped by this
//! operation only.
//!
//! # Canonical layout
//!
//! ```text
//! (pim {:format :pim/document :version 1 :role :definition[ :id S][ :doc S]}
//!   (namespace NS {:app NAME[ :app_hash H]}
//!     DECL
//!     (process ALIAS PROPS?
//!       DECL ...)))
//! ```
//!
//! * One declaration per line; two spaces of indentation per nesting level
//!   (`namespace` at 2, its declarations at 4, scope elements at 6).
//!   Closing parens follow the last declaration on its line. The output
//!   ends with one newline.
//! * `:id` / `:doc` are kept when present; `:app_hash` is written exactly
//!   when the source pinned the app.
//! * Values use the C1.8 printer ([`crate::profile::print_value`]): keys
//!   sorted, simple keywords as keywords, other keys as strings, numbers as
//!   `canonical_json` prints them (C1.8a: `1.0`, `-0.0`, `5e-324`, i64
//!   range integers). Numbers are never routed through JSON text.
//! * **Form choice (deterministic, vocabulary-independent):** every node is
//!   a generic `(node ALIAS KIND PROPS?)`, every edge a generic
//!   `(edge ALIAS TYPE FROM TO PROPS?)` with the literal direction, every
//!   label `(label REF "text")` and every ref `(ref REF KIND "locator"
//!   OPTS?)`. App-derived forms (`epic`, `task`, `sequence-flow`, ...) and
//!   alias forms (`issue`, `depends-on`, `contains`, `start`, `end`) are
//!   never emitted: generic forms exist for every app, express every kind
//!   and type (including names that are not valid form heads) and need no
//!   argument-order mapping, so F-01/F-02/F-03 format byte-identically.
//!   The **only** non-generic form is the bound app's **scope form**
//!   (C12 `process`), which is required: scoped aliases (`p/x`) and the
//!   generated membership edges have no generic spelling. A namespace-level
//!   node whose kind is the scope kind is always printed as the scope form
//!   (a scope with no elements is semantically the same node); generated
//!   membership edges are implied by it and never printed.
//! * **Order:** the canonical order within each scope: (a) nodes by qualified alias (a
//!   scope node's form, with its body, sits at its node's position),
//!   (b) labels by (alias, text), (c) edges by qualified alias, (d) refs by
//!   (target, kind, locator, role). A label or ref is printed in its
//!   target's scope; an edge in its alias's scope.
//! * **References:** inside a scope, a member of that scope is written by
//!   its local alias; every other node by its qualified alias (bare for a
//!   namespace-level node). ADR 0014 forbids shadowing, so this never changes
//!   what a reference resolves to.
//!
//! The printed text is compiled again before it is returned; a semantic
//! hash that does not survive the round trip is `nonrepresentable_value`
//! and nothing is returned.

use pim_core::{Props, RefKind};
use serde_json::Value;

use crate::diag::{Code, Diagnostic};
use crate::profile::{is_form_name, is_simple_keyword, print_string, print_value};
use crate::resolve::Definition;
use crate::vocab::{AppCatalog, BUILTIN_TABLES, ScopeSpec};

/// A name printed as a symbol when it reads back as that symbol, else as a
/// string (app names; C1.8 strings).
pub fn print_name(s: &str) -> String {
    if is_form_name(s) {
        s.to_string()
    } else {
        print_string(s)
    }
}

/// A node kind or edge type: a keyword when it reads back as that simple
/// keyword, else a string.
pub fn print_kind(s: &str) -> String {
    if is_simple_keyword(s) {
        format!(":{s}")
    } else {
        print_string(s)
    }
}

/// A ref kind: `:url` ... `:blob`, or `{:custom "name"}`.
pub fn print_ref_kind(k: &RefKind) -> String {
    match k {
        RefKind::Url => ":url".into(),
        RefKind::Path => ":path".into(),
        RefKind::Node => ":node".into(),
        RefKind::Commit => ":commit".into(),
        RefKind::Blob => ":blob".into(),
        RefKind::Custom(c) => format!("{{:custom {}}}", print_string(c)),
    }
}

/// ` {PROPS}` (with the leading space), or nothing for empty props.
fn props_suffix(p: &Props) -> Result<String, Diagnostic> {
    if p.is_empty() {
        return Ok(String::new());
    }
    let obj: serde_json::Map<String, Value> =
        p.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    Ok(format!(" {}", print_value(&Value::Object(obj))?))
}

/// The scope of a qualified alias (`p/x` -> `Some("p")`).
fn scope_of(alias: &str) -> Option<&str> {
    alias.split_once('/').map(|(s, _)| s)
}

/// The local part of a qualified alias.
fn local_of(alias: &str) -> &str {
    alias.split_once('/').map_or(alias, |(_, a)| a)
}

/// How `target` is written from inside `scope` (see the module docs).
fn reference(target: &str, scope: Option<&str>) -> String {
    match (scope_of(target), scope) {
        (Some(s), Some(cur)) if s == cur => local_of(target).to_string(),
        _ => target.to_string(),
    }
}

/// Print the declarations of one scope (`None` = the namespace body) at
/// `indent`, in canonical order (ADR 0014).
fn print_scope(
    def: &Definition,
    scope: Option<&str>,
    spec: Option<ScopeSpec>,
    indent: usize,
    out: &mut String,
) -> Result<(), Diagnostic> {
    let pad = " ".repeat(indent);
    let in_scope = |alias: &str| scope_of(alias) == scope;
    // (a) nodes.
    for n in def.nodes.iter().filter(|n| in_scope(&n.alias)) {
        let local = local_of(&n.alias);
        if let Some(sp) = spec.filter(|sp| scope.is_none() && sp.kind == n.kind) {
            out.push_str(&format!(
                "\n{pad}({} {local}{}",
                sp.form,
                props_suffix(&n.props)?
            ));
            print_scope(def, Some(&n.alias), spec, indent + 2, out)?;
            out.push(')');
        } else {
            out.push_str(&format!(
                "\n{pad}(node {local} {}{})",
                print_kind(&n.kind),
                props_suffix(&n.props)?
            ));
        }
    }
    // (b) labels.
    for n in def.nodes.iter().filter(|n| in_scope(&n.alias)) {
        for l in &n.labels {
            out.push_str(&format!(
                "\n{pad}(label {} {})",
                reference(&n.alias, scope),
                print_string(&l.label)
            ));
        }
    }
    // (c) edges (generated membership edges are implied by the scope form).
    for e in def
        .edges
        .iter()
        .filter(|e| !e.generated && in_scope(&e.alias))
    {
        out.push_str(&format!(
            "\n{pad}(edge {} {} {} {}{})",
            local_of(&e.alias),
            print_kind(&e.ty),
            reference(&e.from, scope),
            reference(&e.to, scope),
            props_suffix(&e.props)?
        ));
    }
    // (d) refs.
    for r in def.refs.iter().filter(|r| in_scope(&r.target)) {
        let role = r
            .role
            .as_ref()
            .map(|x| format!(" {{:role {}}}", print_string(x)))
            .unwrap_or_default();
        out.push_str(&format!(
            "\n{pad}(ref {} {} {}{role})",
            reference(&r.target, scope),
            print_ref_kind(&r.kind),
            print_string(&r.locator)
        ));
    }
    Ok(())
}

/// The bound app's scope form, if its vocabulary has one (C12).
fn scope_spec(def: &Definition) -> Option<ScopeSpec> {
    BUILTIN_TABLES
        .iter()
        .find(|t| t.app == def.app.name)
        .and_then(|t| t.scope)
}

/// Canonical PIM EDN text of a resolved definition (C8.6; layout in the
/// module docs). Fails only with `nonrepresentable_value` (a u64 above
/// `i64::MAX`, which the reader never produces).
pub fn print_definition(def: &Definition) -> Result<String, Diagnostic> {
    let mut out = String::from("(pim {:format :pim/document :version 1 :role :definition");
    if let Some(id) = &def.id {
        out.push_str(&format!(" :id {}", print_string(id)));
    }
    if let Some(doc) = &def.doc {
        out.push_str(&format!(" :doc {}", print_string(doc)));
    }
    out.push_str("}\n");
    out.push_str(&format!(
        "  (namespace {} {{:app {}",
        def.namespace,
        print_name(&def.app.name)
    ));
    if def.app.pinned {
        out.push_str(&format!(" :app_hash {}", print_string(&def.app.hash)));
    }
    out.push('}');
    print_scope(def, None, scope_spec(def), 4, &mut out)?;
    out.push_str("))\n");
    Ok(out)
}

/// Canonical export of a `:definition` document (C8.6, `pim doc format`).
///
/// Compiles `bytes` exactly as [`crate::compile_definition`] does (so a
/// wrong role is `role_mismatch` and malformed input gets the usual syntax,
/// profile and resolution codes), prints the canonical text and checks that
/// it compiles back to the same semantic hash and header `:id` / `:doc`.
/// Pure: no store, journal, file or process is touched.
pub fn format_definition(bytes: &[u8], catalog: &AppCatalog) -> Result<Vec<u8>, Vec<Diagnostic>> {
    let compiled = crate::compile_definition(bytes, catalog)?;
    let text = print_definition(&compiled.definition).map_err(|d| vec![d])?;
    verify_round_trip(
        &compiled.definition,
        &compiled.semantic_hash,
        &text,
        catalog,
    )
    .map_err(|d| vec![d])?;
    Ok(text.into_bytes())
}

/// The round-trip guard: `text` must compile, with the same semantic hash
/// and the same header `:id` and `:doc` (which the semantic form excludes)
/// as the input. Anything else is `nonrepresentable_value`.
fn verify_round_trip(
    def: &Definition,
    semantic_hash: &str,
    text: &str,
    catalog: &AppCatalog,
) -> Result<(), Diagnostic> {
    let lost = |what: &str| {
        Diagnostic::error(
            Code::NonrepresentableValue,
            None,
            format!("the definition's {what} does not survive a canonical round trip"),
        )
    };
    match crate::compile_definition(text.as_bytes(), catalog) {
        Ok(back) if back.semantic_hash != semantic_hash => Err(lost("semantic form")),
        Ok(back) if back.definition.id != def.id => Err(lost("header `:id`")),
        Ok(back) if back.definition.doc != def.doc => Err(lost("header `:doc`")),
        Ok(_) => Ok(()),
        Err(ds) => Err(Diagnostic::error(
            Code::NonrepresentableValue,
            None,
            format!(
                "the definition has no valid canonical form: {}",
                ds.first().map_or("", |d| d.message.as_str())
            ),
        )
        .with_rule(ds.first().map_or("", |d| d.code.as_str()))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = "(pim {:format :pim/document :version 1 :role :definition :id \"a\" :doc \"d\"}\n  (namespace n {:app issue}\n    (node x :task)))\n";

    #[test]
    fn guard_accepts_the_canonical_text() {
        let cat = AppCatalog::embedded();
        let c = crate::compile_definition(SRC.as_bytes(), &cat).unwrap();
        let text = print_definition(&c.definition).unwrap();
        assert_eq!(text, SRC);
        verify_round_trip(&c.definition, &c.semantic_hash, &text, &cat).unwrap();
    }

    /// A printed header that lost or changed `:id` / `:doc` is refused even
    /// though the semantic hash (which excludes them) is unchanged.
    #[test]
    fn guard_refuses_header_drift() {
        let cat = AppCatalog::embedded();
        let c = crate::compile_definition(SRC.as_bytes(), &cat).unwrap();
        for (bad, what) in [
            (SRC.replace(" :id \"a\"", " :id \"b\""), ":id"),
            (SRC.replace(" :id \"a\"", ""), ":id"),
            (SRC.replace(" :doc \"d\"", " :doc \"e\""), ":doc"),
            (SRC.replace(" :doc \"d\"", ""), ":doc"),
        ] {
            let back = crate::compile_definition(bad.as_bytes(), &cat).unwrap();
            assert_eq!(back.semantic_hash, c.semantic_hash);
            let d = verify_round_trip(&c.definition, &c.semantic_hash, &bad, &cat).unwrap_err();
            assert_eq!(d.code, Code::NonrepresentableValue, "{bad}");
            assert!(d.message.contains(what), "{}", d.message);
        }
        // Semantic drift and an uncompilable text are refused too.
        let drift = SRC.replace(":task", ":epic");
        let d = verify_round_trip(&c.definition, &c.semantic_hash, &drift, &cat).unwrap_err();
        assert!(d.message.contains("semantic form"), "{}", d.message);
        let d = verify_round_trip(&c.definition, &c.semantic_hash, "(pim", &cat).unwrap_err();
        assert_eq!(d.code, Code::NonrepresentableValue);
        assert!(d.rule.is_some());
    }
}
