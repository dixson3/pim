//! provenance.toml's rules as a rhai script (`rules/provenance.rhai`),
//! read and compiled at runtime: editing the script changes the rules with
//! no rebuild.

use std::collections::BTreeSet;
use std::path::Path;

use rhai::{AST, Array, Dynamic, Engine as Rhai, Map, Scope};
use serde_json::Value;

use crate::{Derived, Engine, Facts, Violation};

/// Default script path.
pub const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/rules/provenance.rhai");

/// The rhai engine with a compiled rule script.
pub struct RhaiEngine {
    engine: Rhai,
    ast: AST,
}

impl Default for RhaiEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl RhaiEngine {
    /// Load [`SCRIPT`].
    pub fn new() -> Self {
        Self::from_file(SCRIPT).expect("rules/provenance.rhai compiles")
    }

    /// Load and compile a rule script.
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        Self::from_source(&text)
    }

    /// Compile a rule script from source.
    pub fn from_source(text: &str) -> Result<Self, String> {
        let mut engine = Rhai::new();
        // Bound runaway scripts (a script, unlike Datalog, need not halt).
        engine.set_max_operations(5_000_000);
        // Debug builds default to a shallow expression-depth limit.
        engine.set_max_expr_depths(128, 64);
        let ast = engine.compile(text).map_err(|e| e.to_string())?;
        Ok(RhaiEngine { engine, ast })
    }

    fn inputs(facts: &Facts) -> (Array, Array) {
        let strs = |it: &mut dyn Iterator<Item = &String>| -> Array {
            it.map(|s| Dynamic::from(s.clone())).collect()
        };
        let nodes = facts
            .nodes
            .iter()
            .map(|n| {
                let mut m = Map::new();
                m.insert("name".into(), n.name.clone().into());
                m.insert("kind".into(), n.kind.clone().into());
                m.insert("status".into(), n.status.clone().into());
                m.insert("pre_status".into(), n.pre_status.clone().into());
                m.insert("props".into(), strs(&mut n.props.iter()).into());
                let labels: Array = n
                    .labels
                    .iter()
                    .map(|(s, v)| {
                        let pair: Array = vec![s.clone().into(), v.clone().into()];
                        pair.into()
                    })
                    .collect();
                m.insert("labels".into(), labels.into());
                m.insert("refs".into(), (n.refs as i64).into());
                m.into()
            })
            .collect();
        let edges = facts
            .edges
            .iter()
            .map(|e| {
                let mut m = Map::new();
                m.insert("id".into(), e.id.clone().into());
                m.insert("from".into(), e.from.clone().into());
                m.insert("to".into(), e.to.clone().into());
                m.insert("ty".into(), e.ty.clone().into());
                let c = match &e.confidence {
                    Value::Null => Dynamic::UNIT,
                    v => rhai::serde::to_dynamic(v).unwrap_or(Dynamic::UNIT),
                };
                m.insert("confidence".into(), c);
                m.into()
            })
            .collect();
        (nodes, edges)
    }

    fn call(&self, f: &str, facts: &Facts) -> Dynamic {
        let (nodes, edges) = Self::inputs(facts);
        self.engine
            .call_fn::<Dynamic>(&mut Scope::new(), &self.ast, f, (nodes, edges))
            .unwrap_or_else(|e| panic!("rhai {f}: {e}"))
    }
}

fn opt_int(d: &Dynamic) -> Option<i64> {
    d.as_int().ok()
}

impl Engine for RhaiEngine {
    fn name(&self) -> &'static str {
        "rhai"
    }

    fn violations(&self, facts: &Facts) -> BTreeSet<Violation> {
        self.call("violations", facts)
            .into_array()
            .expect("violations returns an array")
            .into_iter()
            .map(|v| {
                let pair = v.into_array().expect("[rule, subject]");
                (pair[0].to_string(), pair[1].to_string())
            })
            .collect()
    }

    fn derive(&self, facts: &Facts) -> Derived {
        let map = self
            .call("derive", facts)
            .try_cast::<Map>()
            .expect("derive returns a map");
        map.into_iter()
            .map(|(k, v)| {
                let pair = v.into_array().expect("[support, refute]");
                (k.to_string(), (opt_int(&pair[0]), opt_int(&pair[1])))
            })
            .collect()
    }
}
