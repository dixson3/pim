//! `Formula::validate`: structural checks on the un-hydrated template.

use std::collections::{BTreeMap, BTreeSet};

use crate::error::{Error, Result};
use crate::model::{Formula, GATE_TYPES, Step};
use crate::subst::{placeholders, scan};

impl Formula {
    /// Check: globally unique step ids (nested included); every `needs`
    /// resolves; no `needs` cycle; a loop sets exactly one of
    /// `count`/`range`; gate types are known; every `{{name}}` in
    /// title/description/labels/metadata is declared in `[vars]` (or is
    /// `loop.index` / the enclosing loop's `var`).
    pub fn validate(&self) -> Result<()> {
        let mut ids = BTreeSet::new();
        let mut needs: BTreeMap<&str, &[String]> = BTreeMap::new();
        let mut all: Vec<&Step> = Vec::new();
        collect(&self.steps, &mut all);
        for s in &all {
            if !ids.insert(s.id.as_str()) {
                return Err(Error::DuplicateStepId(s.id.clone()));
            }
            needs.insert(&s.id, &s.needs);
        }
        for s in &all {
            for n in &s.needs {
                if !ids.contains(n.as_str()) {
                    return Err(Error::UnknownNeed {
                        step: s.id.clone(),
                        needs: n.clone(),
                    });
                }
            }
        }
        check_cycles(&needs)?;
        let mut loop_vars: Vec<String> = Vec::new();
        check_steps(&self.steps, self, &mut loop_vars)?;
        Ok(())
    }
}

fn collect<'a>(steps: &'a [Step], out: &mut Vec<&'a Step>) {
    for s in steps {
        out.push(s);
        collect(&s.children, out);
    }
}

fn check_cycles(needs: &BTreeMap<&str, &[String]>) -> Result<()> {
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        Open,
        Done,
    }
    fn visit<'a>(
        id: &'a str,
        needs: &BTreeMap<&'a str, &'a [String]>,
        marks: &mut BTreeMap<&'a str, Mark>,
    ) -> Result<()> {
        match marks.get(id) {
            Some(Mark::Done) => return Ok(()),
            Some(Mark::Open) => return Err(Error::Cycle(id.to_string())),
            None => {}
        }
        marks.insert(id, Mark::Open);
        if let Some(deps) = needs.get(id) {
            for d in deps.iter() {
                visit(d.as_str(), needs, marks)?;
            }
        }
        marks.insert(id, Mark::Done);
        Ok(())
    }
    let mut marks = BTreeMap::new();
    for id in needs.keys() {
        visit(id, needs, &mut marks)?;
    }
    Ok(())
}

/// The bare (non-`{{}}`) variable name on the left of a condition, if any.
fn condition_var(c: &str) -> Option<String> {
    let lhs = c
        .split_once("==")
        .or_else(|| c.split_once("!="))
        .map(|(l, _)| l)
        .unwrap_or(c);
    let lhs = lhs.trim().trim_start_matches('!').trim();
    if lhs.starts_with("{{") || lhs.is_empty() || lhs.contains(char::is_whitespace) {
        None
    } else {
        Some(lhs.to_string())
    }
}

fn check_steps(steps: &[Step], f: &Formula, loop_vars: &mut Vec<String>) -> Result<()> {
    for s in steps {
        let mut pushed = 0;
        if let Some(l) = &s.r#loop {
            match (l.count, l.range) {
                (Some(_), Some(_)) => {
                    return Err(Error::InvalidLoop {
                        step: s.id.clone(),
                        reason: "both `count` and `range` set".into(),
                    });
                }
                (None, None) => {
                    return Err(Error::InvalidLoop {
                        step: s.id.clone(),
                        reason: "one of `count` or `range` is required".into(),
                    });
                }
                (_, Some((a, b))) if b < a => {
                    return Err(Error::InvalidLoop {
                        step: s.id.clone(),
                        reason: format!("range end {b} is less than start {a}"),
                    });
                }
                _ => {}
            }
            loop_vars.push("loop.index".into());
            pushed += 1;
            if let Some(v) = &l.var {
                loop_vars.push(v.clone());
                pushed += 1;
            }
        }
        if let Some(g) = &s.gate
            && !GATE_TYPES.contains(&g.r#type.as_str())
        {
            return Err(Error::InvalidGateType {
                step: s.id.clone(),
                gate_type: g.r#type.clone(),
            });
        }
        let mut names = placeholders(s);
        if let Some(c) = &s.condition {
            scan(c, &mut names);
            if let Some(bare) = condition_var(c) {
                names.push(bare);
            }
        }
        for name in names {
            if !f.vars.contains_key(&name) && !loop_vars.contains(&name) {
                return Err(Error::UndeclaredVar {
                    step: s.id.clone(),
                    name,
                });
            }
        }
        check_steps(&s.children, f, loop_vars)?;
        loop_vars.truncate(loop_vars.len() - pushed);
    }
    Ok(())
}
