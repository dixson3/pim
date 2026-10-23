//! `Formula::hydrate`: resolve variables, drop conditional steps, expand
//! loops. `Formula::flatten`: pre-order list for the pour.
//!
//! # v1 semantics and divergences from beads
//!
//! Variable resolution follows beads `ApplyDefaults` / `ValidateVars`:
//! defaults fill unset vars, a `required` var with no value is an error, an
//! `enum` list constrains the final value, and a supplied var that is not
//! declared is an error. `{{name}}` placeholders are replaced in title,
//! description, labels and metadata string leaves at any depth; keys are
//! never rewritten. Unresolved placeholders are left verbatim.
//!
//! Conditions (beads `EvaluateStepCondition`): `var`, `!var`,
//! `var == "x"`, `var != "x"`; `{{var}}` is accepted in place of `var`.
//! Truthiness: empty, `false`, `0`, `no`, `off` are false. A false condition
//! drops the step and its children; any other step that `needs` a dropped
//! id loses that entry.
//!
//! Loops diverge from beads deliberately. In beads a loop step is a
//! container with a `body` list, iterations are named
//! `<loop>.iter<N>.<body-step>`, and only `{var}` (single-brace) loop
//! variables are substituted (`ApplyControlFlow` / `expandLoopIteration`);
//! `until`/`max` conditional loops expand once with a `loop:{...}` label
//! for runtime re-evaluation. Here, v1:
//!
//! * the loop step *itself* is the body: `loop.count = N` (or
//!   `loop.range = [a, b]`, N = b - a + 1) clones the step N times with
//!   ids `<id>-1 .. <id>-N`; children are cloned with the same suffix;
//! * `{{loop.index}}` (1-based) and `{{<loop.var>}}` (the index, or the
//!   range value) are substituted in each clone;
//! * iteration i+1 `needs` iteration i (beads chains the same way);
//! * a step outside the loop that `needs` the loop id (or any id inside
//!   the loop) is rewired to the *last* iteration; `needs` between
//!   steps inside the loop are rewired within the same iteration;
//! * `body`, `until` and `max` are reported as parse warnings, not
//!   supported.

use std::collections::{BTreeMap, BTreeSet};

use crate::error::{Error, Result};
use crate::model::{FlatStep, Formula, Step};
use crate::subst::substitute_step;

impl Formula {
    /// Resolve `vars` (defaults, required, enum), substitute placeholders,
    /// evaluate conditions and expand loops. Runs `validate` first.
    pub fn hydrate(&self, vars: &BTreeMap<String, String>) -> Result<Formula> {
        self.validate()?;
        let resolved = self.resolve_vars(vars)?;
        let mut cx = Cx::default();
        let steps = cx.process(&self.steps, &resolved)?;
        let mut out = Formula {
            steps,
            ..self.clone()
        };
        for s in &mut out.steps {
            cx.rewire(s);
        }
        Ok(out)
    }

    /// Defaults + supplied values; errors on missing required, undeclared
    /// supplied name, or enum violation.
    pub fn resolve_vars(
        &self,
        supplied: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, String>> {
        for name in supplied.keys() {
            if !self.vars.contains_key(name) {
                return Err(Error::UnexpectedVar(name.clone()));
            }
        }
        let mut out = BTreeMap::new();
        for (name, def) in &self.vars {
            let value = supplied.get(name).cloned().or_else(|| def.default.clone());
            match value {
                None if def.required => return Err(Error::MissingVar(name.clone())),
                None => {}
                Some(v) => {
                    if let Some(allowed) = &def.r#enum
                        && !allowed.contains(&v)
                    {
                        return Err(Error::EnumViolation {
                            name: name.clone(),
                            value: v,
                            allowed: allowed.clone(),
                        });
                    }
                    out.insert(name.clone(), v);
                }
            }
        }
        Ok(out)
    }

    /// Pre-order flattening with parent links. Each `FlatStep::step` has
    /// its `children` cleared (they appear as their own entries).
    pub fn flatten(&self) -> Vec<FlatStep> {
        let mut out = Vec::new();
        flatten_into(&self.steps, None, &mut out);
        out
    }
}

fn flatten_into(steps: &[Step], parent: Option<&str>, out: &mut Vec<FlatStep>) {
    for s in steps {
        let mut copy = s.clone();
        copy.children.clear();
        out.push(FlatStep {
            id: s.id.clone(),
            parent: parent.map(str::to_string),
            step: copy,
        });
        flatten_into(&s.children, Some(&s.id), out);
    }
}

/// Bookkeeping accumulated during hydration, applied by `rewire`.
#[derive(Default)]
struct Cx {
    dropped: BTreeSet<String>,
    /// original id (loop step or anything inside it) → last-iteration id.
    loop_last: BTreeMap<String, String>,
}

impl Cx {
    fn process(&mut self, steps: &[Step], vars: &BTreeMap<String, String>) -> Result<Vec<Step>> {
        let mut out = Vec::new();
        for s in steps {
            if let Some(c) = &s.condition
                && !eval_condition(c, vars).ok_or_else(|| Error::InvalidCondition {
                    step: s.id.clone(),
                    condition: c.clone(),
                })?
            {
                collect_ids(s, &mut self.dropped);
                continue;
            }
            match &s.r#loop {
                None => {
                    let mut c = s.clone();
                    substitute_step(&mut c, vars);
                    c.children = self.process(&s.children, vars)?;
                    out.push(c);
                }
                Some(l) => {
                    let values: Vec<i64> = match (l.count, l.range) {
                        (Some(n), _) => (1..=i64::from(n)).collect(),
                        (None, Some((a, b))) => (a..=b).collect(),
                        (None, None) => Vec::new(),
                    };
                    let mut body_ids = BTreeSet::new();
                    collect_ids(s, &mut body_ids);
                    let n = values.len();
                    for (i, value) in values.iter().enumerate() {
                        let index = i + 1;
                        let mut iter_vars = vars.clone();
                        iter_vars.insert("loop.index".into(), index.to_string());
                        if let Some(v) = &l.var {
                            iter_vars.insert(v.clone(), value.to_string());
                        }
                        let mut c = s.clone();
                        c.r#loop = None;
                        c.condition = None;
                        c.id = format!("{}-{index}", s.id);
                        substitute_step(&mut c, &iter_vars);
                        rewrite_needs(&mut c.needs, &body_ids, index);
                        if index > 1 {
                            let prev = format!("{}-{}", s.id, index - 1);
                            if !c.needs.contains(&prev) {
                                c.needs.push(prev);
                            }
                        }
                        c.children = self.process(&s.children, &iter_vars)?;
                        suffix_children(&mut c.children, &body_ids, index);
                        if index == n {
                            for id in &body_ids {
                                self.loop_last.insert(id.clone(), format!("{id}-{n}"));
                            }
                        }
                        out.push(c);
                    }
                }
            }
        }
        Ok(out)
    }

    fn rewire(&self, step: &mut Step) {
        let mut needs = Vec::new();
        for n in std::mem::take(&mut step.needs) {
            if self.dropped.contains(&n) {
                continue;
            }
            let n = self.loop_last.get(&n).cloned().unwrap_or(n);
            if !needs.contains(&n) {
                needs.push(n);
            }
        }
        step.needs = needs;
        for c in &mut step.children {
            self.rewire(c);
        }
    }
}

fn collect_ids(step: &Step, out: &mut BTreeSet<String>) {
    out.insert(step.id.clone());
    for c in &step.children {
        collect_ids(c, out);
    }
}

fn rewrite_needs(needs: &mut [String], body_ids: &BTreeSet<String>, index: usize) {
    for n in needs.iter_mut() {
        if body_ids.contains(n.as_str()) {
            *n = format!("{n}-{index}");
        }
    }
}

fn suffix_children(children: &mut [Step], body_ids: &BTreeSet<String>, index: usize) {
    for c in children.iter_mut() {
        // Children already processed (loops inside loops get their own
        // suffix first); only rename ids that are still original body ids.
        if body_ids.contains(&c.id) {
            c.id = format!("{}-{index}", c.id);
        }
        rewrite_needs(&mut c.needs, body_ids, index);
        suffix_children(&mut c.children, body_ids, index);
    }
}

/// Evaluate a step condition. `None` = unparseable.
pub fn eval_condition(cond: &str, vars: &BTreeMap<String, String>) -> Option<bool> {
    let cond = cond.trim();
    if cond.is_empty() {
        return Some(true);
    }
    let lookup = |name: &str| -> String {
        let name = name
            .trim()
            .strip_prefix("{{")
            .and_then(|s| s.strip_suffix("}}"))
            .unwrap_or(name.trim())
            .trim();
        vars.get(name).cloned().unwrap_or_default()
    };
    if let Some((l, r)) = cond.split_once("==") {
        return Some(lookup(l) == unquote(r));
    }
    if let Some((l, r)) = cond.split_once("!=") {
        return Some(lookup(l) != unquote(r));
    }
    if let Some(neg) = cond.strip_prefix('!') {
        return Some(!truthy(&lookup(neg)));
    }
    if cond.contains(char::is_whitespace) {
        return None;
    }
    Some(truthy(&lookup(cond)))
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    let stripped = s
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .or_else(|| s.strip_prefix('\'').and_then(|t| t.strip_suffix('\'')));
    stripped.unwrap_or(s).to_string()
}

fn truthy(v: &str) -> bool {
    !matches!(
        v.trim().to_ascii_lowercase().as_str(),
        "" | "false" | "0" | "no" | "off"
    )
}
