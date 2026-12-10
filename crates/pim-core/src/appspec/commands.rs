//! `[[commands]]`: app verbs declared as data (plan-002 S3, ADR 0003).
//!
//! This module only **parses and validates** the section; the runner that
//! expands a command into mutations lives in the CLI. A command is one of
//! three template kinds — `create`, `update` or `list` — over declared
//! arguments. There are **no expressions**: template strings support only
//! `{arg}` substitution plus the two built-ins `{actor}` and `{now}`.
//!
//! ```toml
//! [[commands]]
//! name = "remember"
//! description = "record a rule or guidance"
//! args = [
//!   { name = "text", positional = true, required = true },
//!   { name = "scope", flag = true, required = true },
//!   { name = "kind", flag = true, default = "rule", enum = ["rule", "guidance"] },
//!   { name = "supersedes", flag = true, node = true },
//! ]
//! [commands.create]
//! kind = "{kind}"
//! props = { text = "{text}" }
//! labels = ["scope:{scope}"]
//! edges = [{ when = "supersedes", to = "{supersedes}", type = "supersedes",
//!            same_kind = true, then_set_target = { status = "superseded" } }]
//!
//! [[commands]]
//! name = "claim"
//! args = [{ name = "id", positional = true, required = true, node = true }]
//! [commands.update]
//! target = "{id}"
//! set = { status = "in_progress", assignee = "{actor}" }
//! refuse_if = { assignee_set_to_other = true }
//!
//! [[commands]]
//! name = "recall"
//! args = [{ name = "scope", flag = true }]
//! [commands.list]
//! filter = { status = "active", labels = ["scope:{scope}"] }
//! show = ["text", "labels"]
//! ```
//!
//! # Optional arguments
//!
//! A template entry (prop, label, `set` key, filter label) whose placeholder
//! names an optional argument that was not given is **omitted**. An edge
//! template with `when = "<arg>"` is emitted only when that argument was
//! given. These two rules are the whole of the conditional logic.
//!
//! # Named checks
//!
//! Cross-node constraints the rest of the spec cannot express are a closed
//! set of named checks, implemented by the runner:
//!
//! | check | where | meaning |
//! |-------|-------|---------|
//! | `same_kind` | edge template | the edge's target has the same kind as the source (guidance G3) |
//! | `assignee_set_to_other` | `update.refuse_if` | refuse when the target's `assignee` is set to someone other than the actor |
//! | `blocked` | `update.refuse_if` | refuse (`conflict`, `not_ready`) when the app's readiness rules report the target as blocked |
//! | `status_not_in` | `update.refuse_if` | refuse when the target's effective status is not one of the listed statuses |
//!
//! Adding a third check is an ADR amendment. An unknown check name is a
//! parse error (`invalid_args`) at import time.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::AppSpec;
use crate::{Error, Result};

/// Built-in placeholder: the acting actor.
pub const BUILTIN_ACTOR: &str = "actor";
/// Built-in placeholder: the current time (unix milliseconds).
pub const BUILTIN_NOW: &str = "now";
/// Argument names a front end reserves for its own flags (the `pim` CLI's
/// global options, `--by`, `--help`, `--version`).
pub const RESERVED_ARG_NAMES: &[&str] = &[
    "store",
    "namespace",
    "app",
    "replica",
    "raw",
    "json",
    "by",
    "help",
    "version",
];
/// The closed set of named checks.
pub const NAMED_CHECKS: &[&str] = &[
    "same_kind",
    "assignee_set_to_other",
    "blocked",
    "status_not_in",
];

/// One `[[commands]]` row.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandSpec {
    /// Verb name, e.g. `remember`.
    pub name: String,
    /// One-line help text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Declared arguments.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<ArgSpec>,
    /// Create template.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub create: Option<CreateTemplate>,
    /// Update template.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update: Option<UpdateTemplate>,
    /// List template.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list: Option<ListTemplate>,
    /// Built-in verb this row enables, by registry id (e.g. `readiness`).
    /// The front end owns the registry and fixes the builtin's arguments;
    /// the row supplies only `name`, `description` and `defaults`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builtin: Option<String>,
    /// Flag defaults pinned for a builtin: flag name → scalar (bool,
    /// integer or string; checked by [`validate`]).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub defaults: BTreeMap<String, toml::Value>,
}

// `toml::Value` is only `PartialEq` (it can hold a float). `validate`
// restricts `defaults` to bool / integer / string, for which equality is
// reflexive, so `Eq` holds for every validated spec.
impl Eq for CommandSpec {}

/// One declared argument.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArgSpec {
    /// Name; also the placeholder `{name}` and, for flags, `--name`.
    pub name: String,
    /// Positional argument (in declaration order).
    #[serde(default)]
    pub positional: bool,
    /// `--name VALUE` flag.
    #[serde(default)]
    pub flag: bool,
    /// Must be given (unless it has a default).
    #[serde(default)]
    pub required: bool,
    /// Value used when not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// Allowed values.
    #[serde(default, rename = "enum", skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    /// The value is a node id (full hex or unique prefix) in the namespace.
    #[serde(default)]
    pub node: bool,
    /// Help text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
}

/// `[commands.create]`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateTemplate {
    /// Kind (literal or `{arg}`).
    pub kind: String,
    /// Props; string values are templates.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, String>,
    /// Labels; templates.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// Edges from the new node.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<EdgeTemplate>,
}

/// An edge from the created (or updated) node.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeTemplate {
    /// Emit only when this argument was given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    /// Target: `{arg}` of a `node = true` argument.
    pub to: String,
    /// Edge type.
    #[serde(rename = "type")]
    pub ty: String,
    /// Edge props; templates.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, String>,
    /// Named check: the target has the source's kind.
    #[serde(default)]
    pub same_kind: bool,
    /// Props set on the target in the same apply (e.g. `status`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub then_set_target: BTreeMap<String, String>,
}

/// `[commands.update]`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateTemplate {
    /// Target: `{arg}` of a `node = true` argument.
    pub target: String,
    /// Props to set; `status = "closed"` closes the node.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub set: BTreeMap<String, String>,
    /// Props to unset (the key is removed); not `status`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unset: Vec<String>,
    /// Labels to add.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub add_labels: Vec<String>,
    /// Labels to remove.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remove_labels: Vec<String>,
    /// Close reason (used when `set.status = "closed"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Comment appended to the target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    /// Edges from the target.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<EdgeTemplate>,
    /// Named refusal checks.
    #[serde(default)]
    pub refuse_if: RefuseIf,
}

/// `refuse_if`: named checks that refuse an update.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefuseIf {
    /// Refuse when the target's `assignee` is set to someone other than the
    /// actor.
    #[serde(default)]
    pub assignee_set_to_other: bool,
    /// Refuse when the app's readiness rules report the target as blocked.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub blocked: bool,
    /// Refuse unless the target's effective status is one of these
    /// (empty: no check).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub status_not_in: Vec<String>,
}

/// `[commands.list]`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListTemplate {
    /// Filter; string values are templates.
    #[serde(default)]
    pub filter: ListFilter,
    /// Extra prop columns for the human rendering.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub show: Vec<String>,
}

/// List filter.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListFilter {
    /// Only this kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Only this effective status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// Labels that must all be present.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// Top-level props that must equal the (string) value.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, String>,
    /// Only open nodes.
    #[serde(default)]
    pub open: bool,
}

/// A parsed template string: literal text and `{placeholder}` segments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Segment {
    /// Literal text.
    Lit(String),
    /// `{name}`.
    Var(String),
}

/// Split a template into segments. `{` and `}` are reserved; a placeholder
/// name is `[A-Za-z0-9_-]+`.
pub fn parse_template(t: &str) -> Result<Vec<Segment>> {
    let bad = |m: &str| Error::InvalidArgs(format!("appspec: commands: template {t:?}: {m}"));
    let mut out = Vec::new();
    let mut lit = String::new();
    let mut chars = t.chars();
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                let mut name = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some(c) if c.is_ascii_alphanumeric() || c == '_' || c == '-' => {
                            name.push(c)
                        }
                        Some(_) => return Err(bad("invalid character in placeholder")),
                        None => return Err(bad("unclosed '{'")),
                    }
                }
                if name.is_empty() {
                    return Err(bad("empty placeholder"));
                }
                if !lit.is_empty() {
                    out.push(Segment::Lit(std::mem::take(&mut lit)));
                }
                out.push(Segment::Var(name));
            }
            '}' => return Err(bad("unmatched '}'")),
            c => lit.push(c),
        }
    }
    if !lit.is_empty() {
        out.push(Segment::Lit(lit));
    }
    Ok(out)
}

/// The placeholder names a template references.
pub fn placeholders(t: &str) -> Result<Vec<String>> {
    Ok(parse_template(t)?
        .into_iter()
        .filter_map(|s| match s {
            Segment::Var(v) => Some(v),
            Segment::Lit(_) => None,
        })
        .collect())
}

/// `Some(name)` if the template is exactly one placeholder.
pub fn sole_placeholder(t: &str) -> Result<Option<String>> {
    Ok(match parse_template(t)?.as_slice() {
        [Segment::Var(v)] => Some(v.clone()),
        _ => None,
    })
}

impl CommandSpec {
    /// Look up a declared argument.
    pub fn arg(&self, name: &str) -> Option<&ArgSpec> {
        self.args.iter().find(|a| a.name == name)
    }
}

struct Checker<'a> {
    spec: &'a AppSpec,
    cmd: &'a CommandSpec,
}

impl Checker<'_> {
    fn bad(&self, m: String) -> Error {
        Error::InvalidArgs(format!("appspec: command {:?}: {m}", self.cmd.name))
    }

    fn template(&self, t: &str) -> Result<()> {
        for p in placeholders(t)? {
            if p != BUILTIN_ACTOR && p != BUILTIN_NOW && self.cmd.arg(&p).is_none() {
                return Err(self.bad(format!(
                    "template {t:?} references undeclared argument {p:?}"
                )));
            }
        }
        Ok(())
    }

    fn node_ref(&self, what: &str, t: &str) -> Result<()> {
        let name = sole_placeholder(t)?
            .ok_or_else(|| self.bad(format!("{what} {t:?} must be exactly one {{arg}}")))?;
        match self.cmd.arg(&name) {
            Some(a) if a.node => Ok(()),
            Some(_) => Err(self.bad(format!(
                "{what} {t:?}: argument {name:?} is not node = true"
            ))),
            None => Err(self.bad(format!(
                "{what} {t:?} references undeclared argument {name:?}"
            ))),
        }
    }

    /// The kinds a kind template can expand to (`None`: unknown at import).
    fn kinds_of(&self, t: &str) -> Result<Option<Vec<String>>> {
        self.template(t)?;
        match sole_placeholder(t)? {
            None if placeholders(t)?.is_empty() => Ok(Some(vec![t.to_string()])),
            None => Ok(None),
            Some(name) => {
                let arg = self.cmd.arg(&name).expect("checked by template()");
                Ok((!arg.choices.is_empty()).then(|| arg.choices.clone()))
            }
        }
    }

    fn edges(&self, edges: &[EdgeTemplate]) -> Result<()> {
        for e in edges {
            if let Some(w) = &e.when
                && self.cmd.arg(w).is_none()
            {
                return Err(self.bad(format!("edge `when` names undeclared argument {w:?}")));
            }
            self.node_ref("edge `to`", &e.to)?;
            if self.spec.edge_type(&e.ty).is_none() {
                return Err(self.bad(format!("edge type {:?} is not declared", e.ty)));
            }
            for t in e.props.values().chain(e.then_set_target.values()) {
                self.template(t)?;
            }
        }
        Ok(())
    }

    fn check(&self) -> Result<()> {
        let c = self.cmd;
        let mut names = BTreeSet::new();
        let mut seen_optional_positional = false;
        for a in &c.args {
            if a.name.is_empty()
                || !a
                    .name
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
            {
                return Err(self.bad(format!("invalid argument name {:?}", a.name)));
            }
            if a.name == BUILTIN_ACTOR
                || a.name == BUILTIN_NOW
                || RESERVED_ARG_NAMES.contains(&a.name.as_str())
            {
                return Err(self.bad(format!("argument name {:?} is reserved", a.name)));
            }
            if !names.insert(a.name.as_str()) {
                return Err(self.bad(format!("duplicate argument {:?}", a.name)));
            }
            if a.positional == a.flag {
                return Err(self.bad(format!(
                    "argument {:?} must be exactly one of positional / flag",
                    a.name
                )));
            }
            if let Some(d) = &a.default {
                if a.required {
                    return Err(self.bad(format!(
                        "argument {:?} is required and has a default",
                        a.name
                    )));
                }
                if !a.choices.is_empty() && !a.choices.contains(d) {
                    return Err(self.bad(format!(
                        "argument {:?} default {d:?} is not in its enum",
                        a.name
                    )));
                }
            }
            if a.positional {
                let optional = !a.required && a.default.is_none();
                if !optional && seen_optional_positional {
                    return Err(self.bad(format!(
                        "required positional {:?} follows an optional one",
                        a.name
                    )));
                }
                seen_optional_positional |= optional;
            }
        }
        let kinds = [
            c.create.is_some(),
            c.update.is_some(),
            c.list.is_some(),
            c.builtin.is_some(),
        ];
        if kinds.iter().filter(|k| **k).count() != 1 {
            return Err(
                self.bad("must declare exactly one of create / update / list / builtin".into())
            );
        }
        if let Some(b) = &c.builtin {
            if b.is_empty() {
                return Err(self.bad("builtin id must not be empty".into()));
            }
            if !c.args.is_empty() {
                return Err(
                    self.bad("a builtin's arguments are fixed; `args` is not allowed".into())
                );
            }
        } else if !c.defaults.is_empty() {
            return Err(self.bad("`defaults` applies only to a builtin".into()));
        }
        for (k, v) in &c.defaults {
            if !(v.is_bool() || v.is_integer() || v.is_str()) {
                return Err(self.bad(format!(
                    "defaults {k:?} must be a bool, integer or string, not {}",
                    v.type_str()
                )));
            }
        }
        if let Some(t) = &c.create {
            if let Some(ks) = self.kinds_of(&t.kind)? {
                for k in ks {
                    if self.spec.kind(&k).is_none() {
                        return Err(self.bad(format!("create kind {k:?} is not declared")));
                    }
                }
            }
            for v in t.props.values().chain(&t.labels) {
                self.template(v)?;
            }
            self.edges(&t.edges)?;
        }
        if let Some(t) = &c.update {
            self.node_ref("update `target`", &t.target)?;
            if let Some(k) = t.unset.iter().find(|k| {
                k.is_empty() || k.as_str() == super::STATUS_PROP || t.set.contains_key(*k)
            }) {
                return Err(self.bad(format!(
                    "`unset` {k:?} must be a prop name other than `status` that `set` does not write"
                )));
            }
            for v in t
                .set
                .values()
                .chain(&t.add_labels)
                .chain(&t.remove_labels)
                .chain(&t.reason)
                .chain(&t.comment)
            {
                self.template(v)?;
            }
            self.edges(&t.edges)?;
        }
        if let Some(t) = &c.list {
            for v in t
                .filter
                .kind
                .iter()
                .chain(&t.filter.status)
                .chain(&t.filter.labels)
                .chain(t.filter.props.values())
            {
                self.template(v)?;
            }
            if let Some(k) = &t.filter.kind
                && placeholders(k)?.is_empty()
                && self.spec.kind(k).is_none()
            {
                return Err(self.bad(format!("list kind {k:?} is not declared")));
            }
        }
        Ok(())
    }
}

/// Front-end check of builtin rows: every `builtin` id is in `known` (the
/// front end's registry), and no command name is in `generic` (the front
/// end's generic verb names — reserved at import, not merely shadowed at
/// dispatch).
pub fn validate_builtins(spec: &AppSpec, known: &[&str], generic: &[&str]) -> Result<()> {
    for c in &spec.commands {
        if generic.contains(&c.name.as_str()) {
            return Err(Error::InvalidArgs(format!(
                "appspec: command {:?} collides with a generic verb",
                c.name
            )));
        }
        if let Some(b) = &c.builtin
            && !known.contains(&b.as_str())
        {
            return Err(Error::InvalidArgs(format!(
                "appspec: command {:?}: unknown builtin {b:?} (known: {})",
                c.name,
                known.join(", ")
            )));
        }
    }
    Ok(())
}

/// Validate every `[[commands]]` row of `spec`.
pub fn validate(spec: &AppSpec) -> Result<()> {
    let mut names = BTreeSet::new();
    for cmd in &spec.commands {
        if cmd.name.is_empty()
            || !cmd
                .name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            || cmd.name.starts_with('-')
        {
            return Err(Error::InvalidArgs(format!(
                "appspec: command name {:?} must be lowercase [a-z0-9-]",
                cmd.name
            )));
        }
        if !names.insert(cmd.name.as_str()) {
            return Err(Error::InvalidArgs(format!(
                "appspec: duplicate command {:?}",
                cmd.name
            )));
        }
        Checker { spec, cmd }.check()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shipped(name: &str) -> String {
        // The pre-EDN TOML documents, kept as compatibility fixtures (the
        // authoritative sources are apps/*.app.edn, compiled in pim-document).
        let path = format!(
            "{}/../../apps/compat/{name}.toml",
            env!("CARGO_MANIFEST_DIR")
        );
        std::fs::read_to_string(path).unwrap()
    }

    /// A shipped spec (`apps/compat/<name>.toml`), which carries its commands.
    fn with_commands(name: &str) -> AppSpec {
        AppSpec::from_toml(&shipped(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    fn err(text: &str) -> String {
        let e = AppSpec::from_toml(text).unwrap_err();
        assert_eq!(e.code(), "invalid_args", "{e}");
        e.to_string()
    }

    const BASE: &str =
        "[app]\nname = \"t\"\n\n[[kinds]]\nname = \"note\"\n\n[[edge_types]]\nname = \"rel\"\n";

    #[test]
    fn commands_parse_in_all_three_shipped_specs() {
        let issue = with_commands("issue");
        let names: Vec<&str> = issue.commands.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "create", "claim", "close", "reopen", "ready", "resolve", "gate"
            ]
        );
        let g = with_commands("guidance");
        let names: Vec<&str> = g.commands.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["remember", "recall", "retire"]);
        let remember = &g.commands[0];
        assert!(remember.create.as_ref().unwrap().edges[0].same_kind);
        let p = with_commands("provenance");
        let names: Vec<&str> = p.commands.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            ["claim-fact", "cite", "support", "refute", "pending"]
        );
        let claim = &issue.commands[1];
        assert!(
            claim
                .update
                .as_ref()
                .unwrap()
                .refuse_if
                .assignee_set_to_other
        );
    }

    const KNOWN: &[&str] = &["readiness", "gate.resolve", "gate.show"];
    const GENERIC: &[&str] = &["node", "edge", "status", "help"];

    #[test]
    fn builtin_spec_parses_with_defaults() {
        let s = AppSpec::from_toml(&format!(
            "{BASE}\n[[commands]]\nname = \"ready\"\ndescription = \"d\"\nbuiltin = \"readiness\"\n\
             defaults = {{ explain = true, n = 3, by = \"ci\" }}\n\n\
             [[commands]]\nname = \"next\"\nbuiltin = \"readiness\"\n"
        ))
        .unwrap();
        let c = &s.commands[0];
        assert_eq!(c.builtin.as_deref(), Some("readiness"));
        assert_eq!(c.defaults["explain"], toml::Value::Boolean(true));
        assert_eq!(c.defaults["n"], toml::Value::Integer(3));
        assert_eq!(c.defaults["by"], toml::Value::String("ci".into()));
        // Two names for one builtin are fine.
        assert_eq!(s.commands[1].builtin.as_deref(), Some("readiness"));
        s.validate_builtins(KNOWN, GENERIC).unwrap();
        // Round-trips through serde (the stored form).
        let back = AppSpec::from_toml(&toml::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn builtin_spec_rejected_shapes() {
        let cmd = |body: &str| format!("{BASE}\n[[commands]]\n{body}");
        // Exactly one of create / update / list / builtin.
        assert!(
            err(&cmd(
                "name = \"c\"\nbuiltin = \"readiness\"\n[commands.list]\n"
            ))
            .contains("exactly one of create / update / list / builtin")
        );
        assert!(err(&cmd("name = \"c\"\nbuiltin = \"\"\n")).contains("must not be empty"));
        // Arguments are fixed per builtin.
        assert!(
            err(&cmd(
                "name = \"c\"\nbuiltin = \"readiness\"\nargs = [{ name = \"x\", flag = true }]\n"
            ))
            .contains("fixed")
        );
        // `defaults` only on a builtin.
        assert!(
            err(&cmd(
                "name = \"c\"\ndefaults = { a = true }\n[commands.list]\n"
            ))
            .contains("only to a builtin")
        );
        // Scalars only.
        for bad in ["1.5", "[1]", "{ x = 1 }", "1979-05-27"] {
            let e = err(&cmd(&format!(
                "name = \"c\"\nbuiltin = \"readiness\"\ndefaults = {{ a = {bad} }}\n"
            )));
            assert!(
                e.contains("must be a bool, integer or string"),
                "{bad}: {e}"
            );
        }
    }

    #[test]
    fn builtin_spec_rejects_unknown() {
        let s = AppSpec::from_toml(&format!(
            "{BASE}\n[[commands]]\nname = \"c\"\nbuiltin = \"ghost\"\n"
        ))
        .unwrap();
        let e = s.validate_builtins(KNOWN, GENERIC).unwrap_err();
        assert_eq!(e.code(), "invalid_args");
        assert!(e.to_string().contains("unknown builtin \"ghost\""), "{e}");
    }

    #[test]
    fn builtin_spec_rejects_generic_name() {
        // A builtin row and a template row alike may not take a generic
        // verb's name.
        for body in [
            "name = \"node\"\nbuiltin = \"readiness\"\n",
            "name = \"status\"\n[commands.list]\n",
        ] {
            let s = AppSpec::from_toml(&format!("{BASE}\n[[commands]]\n{body}")).unwrap();
            let e = s.validate_builtins(KNOWN, GENERIC).unwrap_err();
            assert_eq!(e.code(), "invalid_args");
            assert!(
                e.to_string().contains("collides with a generic verb"),
                "{e}"
            );
        }
    }

    #[test]
    fn commands_spec_without_commands_still_parses() {
        let s = AppSpec::from_toml(BASE).unwrap();
        assert!(s.commands.is_empty());
    }

    #[test]
    fn commands_templates_parse() {
        assert_eq!(
            parse_template("scope:{scope}").unwrap(),
            vec![Segment::Lit("scope:".into()), Segment::Var("scope".into())]
        );
        assert_eq!(sole_placeholder("{id}").unwrap(), Some("id".into()));
        assert_eq!(sole_placeholder("x{id}").unwrap(), None);
        for bad in ["{", "}", "{}", "{a b}", "a{b"] {
            assert!(parse_template(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn commands_rejected_shapes_are_invalid_args() {
        let cmd = |body: &str| format!("{BASE}\n[[commands]]\n{body}");
        // Unknown named check.
        assert!(
            err(&cmd(
                "name = \"c\"\nargs = [{ name = \"id\", positional = true, node = true }]\n\
             [commands.update]\ntarget = \"{id}\"\nrefuse_if = { is_tuesday = true }\n"
            ))
            .contains("parse error")
        );
        // Expressions are not a template feature.
        assert!(
            err(&cmd(
                "name = \"c\"\n[commands.create]\nkind = \"note\"\nprops = { x = \"{a + b}\" }\n"
            ))
            .contains("invalid character")
        );
        // Undeclared argument.
        assert!(
            err(&cmd(
                "name = \"c\"\n[commands.create]\nkind = \"note\"\nprops = { x = \"{nope}\" }\n"
            ))
            .contains("undeclared argument")
        );
        // Undeclared kind / edge type.
        assert!(
            err(&cmd("name = \"c\"\n[commands.create]\nkind = \"ghost\"\n"))
                .contains("not declared")
        );
        assert!(
            err(&cmd(
                "name = \"c\"\nargs = [{ name = \"to\", flag = true, node = true }]\n\
             [commands.create]\nkind = \"note\"\nedges = [{ to = \"{to}\", type = \"ghost\" }]\n"
            ))
            .contains("not declared")
        );
        // Enum kind values must all be declared.
        assert!(err(&cmd(
            "name = \"c\"\nargs = [{ name = \"k\", flag = true, default = \"note\", enum = [\"note\", \"ghost\"] }]\n\
             [commands.create]\nkind = \"{k}\"\n"
        ))
        .contains("\"ghost\""));
        // Zero or two template kinds.
        assert!(err(&cmd("name = \"c\"\n")).contains("exactly one"));
        assert!(
            err(&cmd(
                "name = \"c\"\n[commands.create]\nkind = \"note\"\n[commands.list]\nshow = []\n"
            ))
            .contains("exactly one")
        );
        // Update target must be a node argument.
        assert!(
            err(&cmd(
                "name = \"c\"\nargs = [{ name = \"id\", positional = true }]\n\
             [commands.update]\ntarget = \"{id}\"\n"
            ))
            .contains("not node = true")
        );
        // Argument shape errors.
        assert!(
            err(&cmd(
                "name = \"c\"\nargs = [{ name = \"a\" }]\n[commands.list]\n"
            ))
            .contains("exactly one of positional / flag")
        );
        assert!(err(&cmd(
            "name = \"c\"\nargs = [{ name = \"a\", flag = true, default = \"z\", enum = [\"x\"] }]\n[commands.list]\n"
        ))
        .contains("not in its enum"));
        assert!(
            err(&cmd(
                "name = \"c\"\nargs = [{ name = \"actor\", flag = true }]\n[commands.list]\n"
            ))
            .contains("reserved")
        );
        assert!(
            err(&cmd(
                "name = \"c\"\nargs = [{ name = \"namespace\", flag = true }]\n[commands.list]\n"
            ))
            .contains("reserved")
        );
        // Command names.
        assert!(err(&cmd("name = \"Bad Name\"\n[commands.list]\n")).contains("lowercase"));
        assert!(err(&format!(
            "{BASE}\n[[commands]]\nname = \"c\"\n[commands.list]\n\n[[commands]]\nname = \"c\"\n[commands.list]\n"
        ))
        .contains("duplicate command"));
    }
}
