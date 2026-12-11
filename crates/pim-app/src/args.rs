//! Plain-data arguments: the seam between a front end (clap, or a binding's
//! JSON/dict) and the verbs.
//!
//! * Generic verbs take their derive structs (`node::CreateArgs`, ...),
//!   deserialized from one JSON object per call by [`from_value`]. Field
//!   names are the CLI long names (else the positional's id); JSON booleans.
//! * App commands and builtins take `BTreeMap<String, String>`, validated by
//!   [`collect_args`] — the single validation point for both the CLI (after
//!   clap) and the bindings: required / `enum` / default / unknown key, and
//!   for builtins switches as `"true"` / `"false"` (absent = the row's
//!   default, else `false`) plus `conflicts_with`. Errors are `invalid_args`
//!   with clap-like messages.

use std::collections::BTreeMap;

use pim_core::appspec::commands::{ArgSpec, CommandSpec};
use pim_core::{Error, Result};
use serde::de::DeserializeOwned;
use serde_json::Value;

/// One fixed argument of a builtin, as plain data. The CLI rebuilds a
/// `clap::Arg` from it; a binding passes `name -> value` in a map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArgDef {
    /// Argument id; for a flag also its long name (`--name`).
    pub name: &'static str,
    /// A `--name` flag; otherwise a required positional.
    pub long: bool,
    /// A value-less boolean switch (`"true"` / `"false"` in the map).
    pub switch: bool,
    /// Placeholder in help/usage, e.g. `GATE` (unused for switches).
    pub value_name: &'static str,
    /// Help text.
    pub help: &'static str,
    /// A switch this one may not be combined with.
    pub conflicts_with: Option<&'static str>,
}

impl ArgDef {
    /// How clap names the argument in messages: `--x`, `--x <V>` or `<V>`.
    pub fn display(&self) -> String {
        match (self.long, self.switch) {
            (true, true) => format!("--{}", self.name),
            (true, false) => format!("--{} <{}>", self.name, self.value_name),
            (false, _) => format!("<{}>", self.value_name),
        }
    }
}

/// Deserialize a generic verb's argument struct from a JSON object
/// (`null` = `{}`); any mismatch is `invalid_args`.
pub fn from_value<T: DeserializeOwned>(value: Value) -> Result<T> {
    let value = match value {
        Value::Null => Value::Object(serde_json::Map::new()),
        v => v,
    };
    serde_json::from_value(value).map_err(|e| Error::InvalidArgs(e.to_string()))
}

fn spec_display(a: &ArgSpec) -> String {
    let value = if a.node {
        "NODE".to_string()
    } else {
        a.name.to_ascii_uppercase()
    };
    if a.flag {
        format!("--{} <{value}>", a.name)
    } else {
        format!("<{value}>")
    }
}

fn missing(display: &str) -> Error {
    Error::InvalidArgs(format!(
        "the following required arguments were not provided: {display}"
    ))
}

fn unexpected(key: &str) -> Error {
    Error::InvalidArgs(format!("unexpected argument '{key}' found"))
}

fn invalid_value(value: &str, display: &str, possible: &[&str]) -> Error {
    Error::InvalidArgs(format!(
        "invalid value '{value}' for '{display}' [possible values: {}]",
        possible.join(", ")
    ))
}

/// Validate the arguments `given` to app command `spec` and fill in
/// defaults: the map the command runs with. Builtin rows are checked
/// against the builtin's [`ArgDef`]s and the row's `defaults`.
pub fn collect_args(
    spec: &CommandSpec,
    given: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>> {
    if let Some(id) = &spec.builtin {
        let b = crate::builtins::lookup(id)
            .ok_or_else(|| Error::InvalidArgs(format!("unknown builtin {id:?}")))?;
        return collect_builtin(&b.args(), &spec.defaults, given);
    }
    if let Some(key) = given
        .keys()
        .find(|k| !spec.args.iter().any(|a| &a.name == *k))
    {
        return Err(unexpected(key));
    }
    let mut out = BTreeMap::new();
    for a in &spec.args {
        match given.get(&a.name).or(a.default.as_ref()) {
            Some(v) => {
                if !a.choices.is_empty() && !a.choices.contains(v) {
                    let possible: Vec<&str> = a.choices.iter().map(String::as_str).collect();
                    return Err(invalid_value(v, &spec_display(a), &possible));
                }
                out.insert(a.name.clone(), v.clone());
            }
            None if a.required => return Err(missing(&spec_display(a))),
            None => {}
        }
    }
    Ok(out)
}

/// [`collect_args`] for a builtin's fixed [`ArgDef`]s with a spec row's
/// flag `defaults` (already checked by `Builtin::check_defaults`).
pub fn collect_builtin(
    defs: &[ArgDef],
    defaults: &BTreeMap<String, toml::Value>,
    given: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>> {
    if let Some(key) = given.keys().find(|k| !defs.iter().any(|d| d.name == *k)) {
        return Err(unexpected(key));
    }
    let mut out = BTreeMap::new();
    for d in defs {
        let default = defaults.get(d.name).map(|v| match v {
            toml::Value::String(s) => s.clone(),
            other => other.to_string(),
        });
        let value = given.get(d.name).cloned().or(default);
        if d.switch {
            let v = value.unwrap_or_else(|| "false".into());
            if v != "true" && v != "false" {
                return Err(invalid_value(&v, &d.display(), &["true", "false"]));
            }
            out.insert(d.name.to_string(), v);
        } else {
            match value {
                Some(v) => {
                    out.insert(d.name.to_string(), v);
                }
                None if !d.long => return Err(missing(&d.display())),
                None => {}
            }
        }
    }
    for d in defs {
        if let Some(other) = d.conflicts_with
            && out.get(d.name).is_some_and(|v| v == "true")
            && out.get(other).is_some_and(|v| v == "true")
        {
            return Err(Error::InvalidArgs(format!(
                "the argument '--{}' cannot be used with '--{other}'",
                d.name
            )));
        }
    }
    Ok(out)
}

/// A switch from a collected map.
pub fn switch(args: &BTreeMap<String, String>, name: &str) -> bool {
    args.get(name).is_some_and(|v| v == "true")
}

#[cfg(test)]
mod tests {
    use super::*;
    use pim_core::AppSpec;

    const SPEC: &str = r#"
[app]
name = "t"
version = 1

[[kinds]]
name = "task"

[[commands]]
name = "remember"
[[commands.args]]
name = "text"
positional = true
required = true
[[commands.args]]
name = "prio"
flag = true
default = "p2"
enum = ["p1", "p2", "p3"]
[[commands.args]]
name = "note"
flag = true
[commands.create]
kind = "task"
props = { title = "{text}" }

[[commands]]
name = "ready"
builtin = "readiness"

[[commands]]
name = "pending"
builtin = "readiness"
defaults = { explain = true }

[[commands]]
name = "resolve"
builtin = "gate.resolve"
"#;

    fn cmd(name: &str) -> CommandSpec {
        let spec = AppSpec::from_toml(SPEC).unwrap();
        crate::builtins::check_spec(&spec, crate::builtins::GENERIC_VERBS).unwrap();
        spec.commands.into_iter().find(|c| c.name == name).unwrap()
    }

    fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn err(spec: &str, given: &[(&str, &str)]) -> Error {
        collect_args(&cmd(spec), &map(given)).unwrap_err()
    }

    #[test]
    fn collect_args_default_fill() {
        let got = collect_args(&cmd("remember"), &map(&[("text", "hi")])).unwrap();
        assert_eq!(got, map(&[("prio", "p2"), ("text", "hi")]));
        let got = collect_args(
            &cmd("remember"),
            &map(&[("text", "hi"), ("prio", "p1"), ("note", "n")]),
        )
        .unwrap();
        assert_eq!(got, map(&[("note", "n"), ("prio", "p1"), ("text", "hi")]));
    }

    #[test]
    fn collect_args_missing_required() {
        let e = err("remember", &[("prio", "p1")]);
        assert_eq!(e.code(), "invalid_args");
        assert!(
            e.to_string()
                .contains("required arguments were not provided: <TEXT>"),
            "{e}"
        );
        let e = err("resolve", &[]);
        assert_eq!(e.code(), "invalid_args");
        assert!(e.to_string().contains("<GATE>"), "{e}");
    }

    #[test]
    fn collect_args_bad_enum() {
        let e = err("remember", &[("text", "hi"), ("prio", "p9")]);
        assert_eq!(e.code(), "invalid_args");
        assert!(
            e.to_string()
                .contains("invalid value 'p9' for '--prio <PRIO>' [possible values: p1, p2, p3]"),
            "{e}"
        );
    }

    #[test]
    fn collect_args_unknown_key() {
        let e = err("remember", &[("text", "hi"), ("bogus", "x")]);
        assert_eq!(e.code(), "invalid_args");
        assert!(e.to_string().contains("unexpected argument 'bogus'"), "{e}");
        let e = err("ready", &[("verbose", "true")]);
        assert_eq!(e.code(), "invalid_args");
    }

    #[test]
    fn collect_args_switch_present() {
        let got = collect_args(&cmd("ready"), &map(&[("explain", "true")])).unwrap();
        assert_eq!(got, map(&[("explain", "true")]));
        let got = collect_args(&cmd("pending"), &map(&[("explain", "false")])).unwrap();
        assert_eq!(got, map(&[("explain", "false")]));
    }

    #[test]
    fn collect_args_switch_absent() {
        // Absent = false, unless the spec row pins a default.
        let got = collect_args(&cmd("ready"), &BTreeMap::new()).unwrap();
        assert_eq!(got, map(&[("explain", "false")]));
        let got = collect_args(&cmd("pending"), &BTreeMap::new()).unwrap();
        assert_eq!(got, map(&[("explain", "true")]));
        let got = collect_args(&cmd("resolve"), &map(&[("gate", "abc")])).unwrap();
        assert_eq!(
            got,
            map(&[("gate", "abc"), ("reject", "false"), ("run", "false")])
        );
    }

    #[test]
    fn collect_args_switch_invalid() {
        let e = err("ready", &[("explain", "yes")]);
        assert_eq!(e.code(), "invalid_args");
        assert!(
            e.to_string()
                .contains("invalid value 'yes' for '--explain' [possible values: true, false]"),
            "{e}"
        );
        let e = err(
            "resolve",
            &[("gate", "abc"), ("reject", "true"), ("run", "true")],
        );
        assert_eq!(e.code(), "invalid_args");
        assert!(
            e.to_string()
                .contains("'--reject' cannot be used with '--run'"),
            "{e}"
        );
    }
}

/// The serde path of the generic verbs matches their clap definitions.
#[cfg(test)]
mod verb_args {
    use std::collections::BTreeSet;

    use clap::{Args, Command};
    use serde::de::{self, Deserialize, Deserializer, Visitor};
    use serde_json::json;

    use crate::{app, dag, init, node, prime, ref_cmd};

    /// A deserializer that records the field list a derived `Deserialize`
    /// asks for (post-`rename`), then bails out.
    struct Fields(Option<&'static [&'static str]>);

    impl<'de> Deserializer<'de> for &mut Fields {
        type Error = de::value::Error;

        fn deserialize_any<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Self::Error> {
            Err(de::Error::custom("not a struct"))
        }

        fn deserialize_struct<V: Visitor<'de>>(
            self,
            _: &'static str,
            fields: &'static [&'static str],
            _: V,
        ) -> Result<V::Value, Self::Error> {
            self.0 = Some(fields);
            Err(de::Error::custom("captured"))
        }

        serde::forward_to_deserialize_any! {
            bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
            bytes byte_buf option unit unit_struct newtype_struct seq tuple
            tuple_struct map enum identifier ignored_any
        }
    }

    fn serde_fields<'de, T: Deserialize<'de>>() -> BTreeSet<String> {
        let mut f = Fields(None);
        let _ = T::deserialize(&mut f);
        f.0.expect("derived Deserialize on a struct")
            .iter()
            .map(|s| s.to_string())
            .collect()
    }

    fn clap_names(cmd: &Command) -> BTreeSet<String> {
        cmd.get_arguments()
            .map(|a| {
                a.get_long()
                    .map(str::to_string)
                    .unwrap_or_else(|| a.get_id().to_string())
            })
            .collect()
    }

    /// Every generic verb (`pim <verb> [<sub>]`) with arguments, mapped to
    /// its argument struct's serde field names.
    fn table() -> Vec<(&'static str, BTreeSet<String>)> {
        vec![
            ("node create", serde_fields::<node::CreateArgs>()),
            ("node show", serde_fields::<node::ShowArgs>()),
            ("node update", serde_fields::<node::UpdateArgs>()),
            ("node close", serde_fields::<node::CloseArgs>()),
            ("node reopen", serde_fields::<node::ReopenArgs>()),
            ("node rm", serde_fields::<node::RmArgs>()),
            ("node list", serde_fields::<node::ListArgs>()),
            ("edge add", serde_fields::<dag::EdgeAddArgs>()),
            ("edge rm", serde_fields::<dag::EdgeRmArgs>()),
            ("edge list", serde_fields::<dag::EdgeListArgs>()),
            ("label add", serde_fields::<dag::LabelAddArgs>()),
            ("label rm", serde_fields::<dag::LabelRmArgs>()),
            ("comment", serde_fields::<dag::CommentArgs>()),
            ("app import", serde_fields::<app::ImportArgs>()),
            ("app export", serde_fields::<app::ExportArgs>()),
            ("app show", serde_fields::<app::AppShowArgs>()),
            ("app bind", serde_fields::<app::BindArgs>()),
            ("app unbind", serde_fields::<app::UnbindArgs>()),
            (
                "namespace create",
                serde_fields::<app::NamespaceCreateArgs>(),
            ),
            (
                "namespace default",
                serde_fields::<app::NamespaceDefaultArgs>(),
            ),
            ("ref add", serde_fields::<ref_cmd::AddArgs>()),
            ("ref list", serde_fields::<ref_cmd::NodeArgs>()),
            ("ref rm", serde_fields::<ref_cmd::RmArgs>()),
            ("init", serde_fields::<init::InitArgs>()),
            ("prime", serde_fields::<prime::PrimeArgs>()),
            (
                "capabilities",
                serde_fields::<crate::capabilities::CapabilitiesArgs>(),
            ),
        ]
    }

    /// The clap tree of every generic verb (`pim-cli`'s `Command` enum,
    /// minus `status`, which has no arguments struct).
    fn verbs() -> Vec<Command> {
        vec![
            node::NodeArgs::augment_args(Command::new("node")),
            dag::EdgeArgs::augment_args(Command::new("edge")),
            dag::LabelArgs::augment_args(Command::new("label")),
            dag::CommentArgs::augment_args(Command::new("comment")),
            app::AppArgs::augment_args(Command::new("app")),
            app::NamespaceArgs::augment_args(Command::new("namespace")),
            ref_cmd::RefArgs::augment_args(Command::new("ref")),
            init::InitArgs::augment_args(Command::new("init")),
            prime::PrimeArgs::augment_args(Command::new("prime")),
            crate::capabilities::CapabilitiesArgs::augment_args(Command::new("capabilities")),
        ]
    }

    #[test]
    fn argnames_match_clap() {
        let table = table();
        let mut seen = BTreeSet::new();
        let mut leaves = Vec::new();
        for verb in verbs() {
            if verb.get_subcommands().next().is_none() {
                leaves.push((verb.get_name().to_string(), verb.clone()));
            }
            for sub in verb.get_subcommands() {
                leaves.push((
                    format!("{} {}", verb.get_name(), sub.get_name()),
                    sub.clone(),
                ));
            }
        }
        // Every generic verb of the pim front end is covered.
        let names: BTreeSet<&str> = leaves
            .iter()
            .map(|(n, _)| n.split(' ').next().unwrap())
            .collect();
        let expected: BTreeSet<&str> = crate::builtins::GENERIC_VERBS
            .iter()
            .copied()
            // `doc` (PIM EDN documents, plan edn-native-pim P3) is CLI-only:
            // it has no JSON-args binding surface yet (P8 gap). `owner`
            // (per-store owner lifecycle, plan ladybugdb-option-b) is
            // CLI-only administration with no binding surface. `batch`
            // (#64) reads its operations from stdin or a file, not from
            // an argument object. `compress` (ADR 0021) is CLI-only
            // maintenance of an `edn:` store file in this slice.
            .filter(|v| {
                !matches!(
                    *v,
                    "status" | "help" | "graph" | "doc" | "owner" | "batch" | "compress"
                )
            })
            .collect();
        assert_eq!(names, expected);
        for (path, cmd) in &leaves {
            let clap = clap_names(cmd);
            match table.iter().find(|(p, _)| p == path) {
                Some((_, serde)) => {
                    assert_eq!(
                        &clap, serde,
                        "{path}: clap long/positional names != serde fields"
                    );
                    seen.insert(path.clone());
                }
                None => assert!(clap.is_empty(), "{path} has arguments but no serde struct"),
            }
        }
        let all: BTreeSet<String> = table.iter().map(|(p, _)| p.to_string()).collect();
        assert_eq!(seen, all, "table entries without a clap verb");
    }

    #[test]
    fn argnames_serde_defaults_and_unknown_keys() {
        // Only the required fields are needed; Vec/bool/Option default.
        let a: node::CreateArgs = super::from_value(json!({"kind": "task"})).unwrap();
        assert!(a.props.is_empty() && a.labels.is_empty() && a.by.is_none());
        let a: dag::EdgeAddArgs = super::from_value(
            json!({"from": "a", "to": "b", "type": "blocks", "to-namespace": "x"}),
        )
        .unwrap();
        assert_eq!(a.to_namespace.as_deref(), Some("x"));
        let a: node::ListArgs = super::from_value(serde_json::Value::Null).unwrap();
        assert!(!a.open && a.limit.is_none());
        for bad in [
            json!({"kind": "t", "bogus": 1}),
            json!({}),
            json!({"kind": 3}),
        ] {
            let e = super::from_value::<node::CreateArgs>(bad).unwrap_err();
            assert_eq!(e.code(), "invalid_args", "{e}");
        }
    }

    /// clap's `conflicts_with` (`node list --open --closed`) is re-checked
    /// in the verb body, so the serde path fails the same way.
    #[test]
    fn conflicts_rechecked() {
        let dir = tempfile::tempdir().unwrap();
        let loc = crate::StoreLocator {
            store: Some("ladybug-memory:".into()),
            namespace: Some("work".into()),
            ..Default::default()
        };
        let mut cx = crate::open(&loc, dir.path(), crate::OpenMode::Create).unwrap();
        let args: node::ListArgs =
            super::from_value(json!({"open": true, "closed": true})).unwrap();
        let e = node::run_in(&node::NodeCommand::List(args), &mut cx).unwrap_err();
        assert_eq!(e.code(), "invalid_args");
        assert!(
            e.to_string()
                .ends_with("the argument '--open' cannot be used with '--closed'"),
            "{e}"
        );
        let args: node::ListArgs = super::from_value(json!({"open": true})).unwrap();
        node::run_in(&node::NodeCommand::List(args), &mut cx).unwrap();
    }
}
