//! `Formula::parse` / `Formula::load`: TOML → model, with unknown keys
//! collected as warnings so unsupported beads features are visible.

use std::path::Path;

use toml::{Table, Value};

use crate::error::{Error, Result};
use crate::model::{Formula, Parsed, Step};

const TOP_KEYS: &[&str] = &["formula", "description", "version", "type", "vars", "steps"];
const VAR_KEYS: &[&str] = &[
    "default",
    "required",
    "description",
    "enum",
    "values",
    "type",
];
const STEP_KEYS: &[&str] = &[
    "id",
    "title",
    "description",
    "type",
    "labels",
    "metadata",
    "priority",
    "needs",
    "depends_on",
    "condition",
    "children",
    "loop",
    "gate",
];
const LOOP_KEYS: &[&str] = &["count", "range", "var"];
const GATE_KEYS: &[&str] = &["type", "await_id", "timeout", "approvers"];

impl Formula {
    /// Parse formula TOML. Unknown keys at any level (beads `extends`,
    /// `advice`, `compose`, `phase`, `loop.body`, `on_complete`, ...) are
    /// reported in `Parsed::warnings`, never dropped silently. Does not
    /// run `validate`.
    pub fn parse(src: &str) -> Result<Parsed> {
        let table: Table = toml::from_str(src).map_err(|e| Error::Parse(e.to_string()))?;
        let mut warnings = Vec::new();
        collect_unknown(&table, "", TOP_KEYS, &mut warnings);
        if let Some(Value::Table(vars)) = table.get("vars") {
            for (name, v) in vars {
                if let Value::Table(t) = v {
                    collect_unknown(t, &format!("vars.{name}"), VAR_KEYS, &mut warnings);
                }
            }
        }
        if let Some(Value::Array(steps)) = table.get("steps") {
            walk_steps(steps, "steps", &mut warnings);
        }

        let mut formula: Formula = table
            .try_into()
            .map_err(|e: toml::de::Error| Error::Parse(e.to_string()))?;
        for s in &mut formula.steps {
            merge_depends_on(s);
        }
        Ok(Parsed { formula, warnings })
    }

    /// Read and parse a formula file.
    pub fn load(path: impl AsRef<Path>) -> Result<Parsed> {
        let path = path.as_ref();
        let src = std::fs::read_to_string(path).map_err(|source| Error::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Self::parse(&src)
    }

    /// Serialize back to TOML.
    pub fn to_toml(&self) -> Result<String> {
        toml::to_string(self).map_err(|e| Error::Parse(e.to_string()))
    }
}

fn merge_depends_on(step: &mut Step) {
    for d in std::mem::take(&mut step.depends_on) {
        if !step.needs.contains(&d) {
            step.needs.push(d);
        }
    }
    for c in &mut step.children {
        merge_depends_on(c);
    }
}

fn walk_steps(steps: &[Value], path: &str, warnings: &mut Vec<String>) {
    for (i, s) in steps.iter().enumerate() {
        let Value::Table(t) = s else { continue };
        let here = format!("{path}[{i}]");
        collect_unknown(t, &here, STEP_KEYS, warnings);
        if let Some(Value::Table(l)) = t.get("loop") {
            collect_unknown(l, &format!("{here}.loop"), LOOP_KEYS, warnings);
        }
        if let Some(Value::Table(g)) = t.get("gate") {
            collect_unknown(g, &format!("{here}.gate"), GATE_KEYS, warnings);
        }
        if let Some(Value::Array(c)) = t.get("children") {
            walk_steps(c, &format!("{here}.children"), warnings);
        }
    }
}

fn collect_unknown(table: &Table, path: &str, known: &[&str], warnings: &mut Vec<String>) {
    for key in table.keys() {
        if !known.contains(&key.as_str()) {
            let at = if path.is_empty() {
                key.clone()
            } else {
                format!("{path}.{key}")
            };
            warnings.push(format!("unsupported key `{at}` ignored"));
        }
    }
}
