//! Source-preserving edit primitive (C8.5, P1 scope) on F-01.

mod common;

use common::*;
use pim_document::compile_definition;
use pim_document::profile::print_value;
use serde_json::{Value, json};

fn diff(a: &Value, b: &Value, path: String, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let keys: std::collections::BTreeSet<&String> = x.keys().chain(y.keys()).collect();
            for k in keys {
                match (x.get(k), y.get(k)) {
                    (Some(p), Some(q)) => diff(p, q, format!("{path}.{k}"), out),
                    _ => out.push(format!("{path}.{k}")),
                }
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                diff(p, q, format!("{path}[{i}]"), out);
            }
        }
        _ if a == b => {}
        _ => out.push(path),
    }
}

#[test]
fn replace_decide_title_only() {
    let before = compile("valid/issue-plan.edn");
    let decide = before.definition.node("decide").unwrap();
    let id = decide.prop_nodes["title"];
    assert_eq!(before.cst.source(id), "\"Write the decision record\"");
    let new_text = print_value(&json!("Write the ADR")).unwrap();
    let cst = before.cst.replace_node_text(id, &new_text).unwrap();
    let src = before.cst.text();
    let edited = cst.print();
    let span = before.cst.node(id).span;
    // Every byte outside the replaced span is unchanged (comments, layout).
    assert_eq!(&edited[..span.byte_start], &src[..span.byte_start]);
    assert_eq!(
        &edited[span.byte_start + new_text.len()..],
        &src[span.byte_end..]
    );
    assert_eq!(
        edited.len(),
        src.len() - (span.byte_end - span.byte_start) + new_text.len()
    );
    assert!(edited.contains(";; The Momotron plan itself becomes the top-level epic."));

    let after = compile_definition(edited.as_bytes(), &issue_catalog()).unwrap();
    let mut d = Vec::new();
    diff(&before.semantic, &after.semantic, String::new(), &mut d);
    assert_eq!(d, [".nodes[1].props.title"]);
    assert_eq!(after.semantic["nodes"][1]["alias"], "decide");
    assert_eq!(
        after.semantic["nodes"][1]["props"]["title"],
        "Write the ADR"
    );
    assert_ne!(before.semantic_hash, after.semantic_hash);
}

/// Correction 1, item 8: a replacement that glues onto a neighbouring token
/// is refused, and the source is never silently re-tokenized.
#[test]
fn replacement_must_not_change_token_boundaries() {
    let src = "(pim {:format :pim/document :version 1 :role :definition}\n  (namespace p {:app issue}\n    (task a {:title \"A\" :n\"x\"})\n    (task b {:title [a\"y\"]})))";
    let c = compile_definition(src.as_bytes(), &issue_catalog()).unwrap_err();
    // `[a"y"]` holds a symbol in a value; parse the CST directly instead.
    assert_eq!(c[0].code, pim_document::Code::SymbolInValue);
    let cst = pim_document::parse_str(src).unwrap();
    let find = |text: &str| (0..cst.len()).find(|i| cst.source(*i) == text).unwrap();
    // {:n"x"}: "x" -> 1 would read `:n1` (a different key).
    assert!(cst.replace_node_text(find("\"x\""), "1").is_err());
    // [a"y"]: "y" -> b would glue into the symbol `ab`.
    let e = cst.replace_node_text(find("\"y\""), "b").unwrap_err();
    assert_eq!(e.code, pim_document::Code::BadArgument);
    // Well-delimited replacements are accepted.
    let ok = cst.replace_node_text(find("\"x\""), "\"z\"").unwrap();
    assert!(ok.print().contains(":n\"z\""));
}
