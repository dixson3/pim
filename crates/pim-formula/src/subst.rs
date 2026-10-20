//! `{{name}}` placeholder scanning and substitution over a step's
//! substitutable fields: title, description, labels, metadata string leaves.

use std::collections::BTreeMap;

use toml::Value;

use crate::model::Step;

/// Scan `s` for `{{name}}` placeholders. Names match
/// `[A-Za-z_][A-Za-z0-9_.]*` (the dot admits `loop.index`).
pub fn scan(s: &str, out: &mut Vec<String>) {
    let mut rest = s;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else { break };
        let name = &after[..end];
        if is_name(name) && !out.iter().any(|n| n == name) {
            out.push(name.to_string());
        }
        rest = &after[end + 2..];
    }
}

fn is_name(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
}

/// Replace every `{{name}}` that has a value in `vars`; unknown placeholders
/// are left verbatim (beads `Substitute` behaviour).
pub fn substitute(s: &str, vars: &BTreeMap<String, String>) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("}}") {
            Some(end) if is_name(&after[..end]) => {
                let name = &after[..end];
                match vars.get(name) {
                    Some(v) => out.push_str(v),
                    None => {
                        out.push_str("{{");
                        out.push_str(name);
                        out.push_str("}}");
                    }
                }
                rest = &after[end + 2..];
            }
            _ => {
                out.push_str("{{");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// All placeholder names referenced by one step (not its children).
pub fn placeholders(step: &Step) -> Vec<String> {
    let mut out = Vec::new();
    scan(&step.title, &mut out);
    if let Some(d) = &step.description {
        scan(d, &mut out);
    }
    for l in &step.labels {
        scan(l, &mut out);
    }
    for v in step.metadata.values() {
        scan_value(v, &mut out, 0);
    }
    out
}

const MAX_DEPTH: usize = 32;

fn scan_value(v: &Value, out: &mut Vec<String>, depth: usize) {
    if depth >= MAX_DEPTH {
        return;
    }
    match v {
        Value::String(s) => scan(s, out),
        Value::Array(a) => a.iter().for_each(|e| scan_value(e, out, depth + 1)),
        Value::Table(t) => t.values().for_each(|e| scan_value(e, out, depth + 1)),
        _ => {}
    }
}

/// Substitute into one step's fields in place (not its children).
pub fn substitute_step(step: &mut Step, vars: &BTreeMap<String, String>) {
    step.title = substitute(&step.title, vars);
    if let Some(d) = &step.description {
        step.description = Some(substitute(d, vars));
    }
    for l in &mut step.labels {
        *l = substitute(l, vars);
    }
    for v in step.metadata.values_mut() {
        substitute_value(v, vars, 0);
    }
}

fn substitute_value(v: &mut Value, vars: &BTreeMap<String, String>, depth: usize) {
    if depth >= MAX_DEPTH {
        return;
    }
    match v {
        Value::String(s) => *s = substitute(s, vars),
        Value::Array(a) => a
            .iter_mut()
            .for_each(|e| substitute_value(e, vars, depth + 1)),
        Value::Table(t) => t
            .iter_mut()
            .for_each(|(_, e)| substitute_value(e, vars, depth + 1)),
        _ => {}
    }
}
