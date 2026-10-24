//! The built-in verb registry (plan-004, ADR 0012 Amendment 1).
//!
//! Some app verbs are graph algorithms the closed `[[commands]]` template
//! language cannot express — readiness (transitive blocking) and gate
//! resolution (`all` / `any` / `n_of_m` composition over `human`,
//! `command`, `timer` and `external` conditions). Their meaning depends on
//! the bound AppSpec, so they are not generic verbs: a spec **enables** one
//! by naming it in a `[[commands]]` row,
//!
//! ```toml
//! [[commands]]
//! name = "ready"                 # app-idiomatic name
//! description = "tasks with nothing blocking them"
//! builtin = "readiness"          # registry id
//! defaults = { explain = false } # flag defaults the spec may pin
//! ```
//!
//! and the runner dispatches it here. The spec chooses the name, the
//! description and flag defaults; the arguments and flags are fixed per
//! builtin. The rule: generic verbs act on the DAG's shape; anything whose
//! meaning depends on the spec is an app verb — a template, or a builtin
//! the spec enables.

use std::collections::BTreeMap;
use std::path::Path;

use clap::{Arg, ArgAction, ArgMatches};
use pim_core::{AppSpec, Error, Result};
use serde_json::Value;

use crate::store::GlobalArgs;

pub mod gate_resolve;
pub mod gate_show;
pub mod readiness;

/// Where a builtin runs: the global options and the working directory. The
/// builtin opens the store and resolves the namespace itself (a write needs
/// a writable context, a read does not).
pub struct Invocation<'a> {
    /// Global options of this invocation.
    pub global: &'a GlobalArgs,
    /// Working directory (store discovery starts here).
    pub cwd: &'a Path,
}

/// One built-in verb.
pub trait Builtin: Sync {
    /// Registry id, e.g. `readiness` or `gate.resolve`.
    fn id(&self) -> &'static str;

    /// Fallback help text when the spec row has no `description`.
    fn about(&self) -> &'static str;

    /// The fixed argument and flag set.
    fn clap_args(&self) -> Vec<Arg>;

    /// Run against the resolved store: the JSON `data` payload and its
    /// human rendering.
    fn run(&self, inv: &Invocation<'_>, matches: &ArgMatches) -> Result<(Value, String)>;

    /// Check a spec row's `defaults`: every key names a flag of this
    /// builtin, boolean flags take a bool and value flags a string or
    /// integer.
    fn check_defaults(&self, defaults: &BTreeMap<String, toml::Value>) -> Result<()> {
        let args = self.clap_args();
        for (key, value) in defaults {
            let arg = args
                .iter()
                .find(|a| a.get_id() == key.as_str() && a.get_long().is_some())
                .ok_or_else(|| {
                    Error::InvalidArgs(format!(
                        "appspec: builtin {:?}: defaults key {key:?} is not a flag of this builtin",
                        self.id()
                    ))
                })?;
            let ok = if is_switch(arg) {
                value.is_bool()
            } else {
                value.is_str() || value.is_integer()
            };
            if !ok {
                return Err(Error::InvalidArgs(format!(
                    "appspec: builtin {:?}: defaults {key:?} = {value} has the wrong type for this flag",
                    self.id()
                )));
            }
        }
        Ok(())
    }
}

fn is_switch(arg: &Arg) -> bool {
    matches!(arg.get_action(), ArgAction::SetTrue | ArgAction::SetFalse)
}

static REGISTRY: &[&dyn Builtin] = &[
    &readiness::Readiness,
    &gate_resolve::GateResolve,
    &gate_show::GateShow,
];

/// Every builtin.
pub fn registry() -> &'static [&'static dyn Builtin] {
    REGISTRY
}

/// The registry ids.
pub fn ids() -> Vec<&'static str> {
    registry().iter().map(|b| b.id()).collect()
}

/// Look up a builtin by registry id.
pub fn lookup(id: &str) -> Option<&'static dyn Builtin> {
    registry().iter().copied().find(|b| b.id() == id)
}

/// Build the clap subcommand `name` for builtin `b`, with the spec's flag
/// `defaults` applied (already checked by [`Builtin::check_defaults`]).
pub fn clap_command(
    b: &dyn Builtin,
    name: &str,
    about: String,
    defaults: &BTreeMap<String, toml::Value>,
) -> clap::Command {
    let mut cmd = clap::Command::new(name.to_string()).about(about);
    for mut arg in b.clap_args() {
        if let Some(v) = defaults.get(arg.get_id().as_str()) {
            let text = match v {
                toml::Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            arg = arg.default_value(text);
        }
        cmd = cmd.arg(arg);
    }
    cmd
}

/// The builtin a retired generic verb now lives in (`pim ready` / `pim gate`
/// before plan-004), for a pointed "no such verb" error.
pub fn retired_verb(name: &str) -> Option<&'static str> {
    match name {
        "ready" => Some("readiness"),
        "gate" => Some("gate.resolve` / `gate.show"),
        _ => None,
    }
}

/// One-line usage of builtin `b` under spec name `name`, e.g.
/// `ready [--explain]` or `resolve GATE [--run] [--by ACTOR]`.
pub fn usage(b: &dyn Builtin, name: &str) -> String {
    let mut out = name.to_string();
    for a in b.clap_args() {
        let value = a
            .get_value_names()
            .and_then(|v| v.first())
            .map(|v| v.to_string())
            .unwrap_or_else(|| a.get_id().as_str().to_ascii_uppercase());
        match a.get_long() {
            None => out.push_str(&format!(" {value}")),
            Some(long) if is_switch(&a) => out.push_str(&format!(" [--{long}]")),
            Some(long) => out.push_str(&format!(" [--{long} {value}]")),
        }
    }
    out
}

/// Names of the generic verbs of the `pim` front end, plus `help` (app
/// commands may not shadow them). `pim-cli` asserts this equals the list
/// derived from its clap tree.
pub const GENERIC_VERBS: &[&str] = &[
    "status",
    "init",
    "node",
    "edge",
    "label",
    "comment",
    "app",
    "namespace",
    "prime",
    "formula",
    "ref",
    "help",
];

/// Validate a spec's builtin rows against this front end: every `builtin`
/// id is registered, no command name collides with a `generic` verb, and
/// every row's `defaults` fit its builtin. Called wherever the CLI parses a
/// spec (import, bind, resolve, the embedded copies).
pub fn check_spec(spec: &AppSpec, generic: &[&str]) -> Result<()> {
    spec.validate_builtins(&ids(), generic)?;
    for c in &spec.commands {
        if let Some(id) = &c.builtin {
            let b = lookup(id).expect("validate_builtins checked the id");
            b.check_defaults(&c.defaults)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn defaults(pairs: &[(&str, toml::Value)]) -> BTreeMap<String, toml::Value> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect()
    }

    #[test]
    fn registry_ids_unique() {
        let ids = ids();
        let set: BTreeSet<&str> = ids.iter().copied().collect();
        assert_eq!(set.len(), ids.len(), "{ids:?}");
        assert_eq!(ids, ["readiness", "gate.resolve", "gate.show"]);
        for id in &ids {
            assert_eq!(lookup(id).unwrap().id(), *id);
        }
        assert!(lookup("nope").is_none());
    }

    #[test]
    fn registry_flags_parse() {
        for b in registry() {
            let cmd = clap_command(*b, "x", b.about().into(), &BTreeMap::new());
            cmd.clone().debug_assert();
            // Every flag accepts its own value shape.
            for arg in b.clap_args() {
                let Some(long) = arg.get_long() else { continue };
                let mut argv = vec!["x".to_string()];
                if b.id() != "readiness" {
                    argv.push("abc".into());
                }
                argv.push(format!("--{long}"));
                if !is_switch(&arg) {
                    argv.push("v".into());
                }
                cmd.clone()
                    .try_get_matches_from(&argv)
                    .unwrap_or_else(|e| panic!("{}: {argv:?}: {e}", b.id()));
            }
        }
    }

    #[test]
    fn registry_defaults_checked_and_applied() {
        let r = lookup("readiness").unwrap();
        r.check_defaults(&defaults(&[("explain", toml::Value::Boolean(true))]))
            .unwrap();
        let e = r
            .check_defaults(&defaults(&[("nope", toml::Value::Boolean(true))]))
            .unwrap_err();
        assert_eq!(e.code(), "invalid_args");
        assert!(e.to_string().contains("not a flag"), "{e}");
        let e = r
            .check_defaults(&defaults(&[("explain", toml::Value::String("y".into()))]))
            .unwrap_err();
        assert!(e.to_string().contains("wrong type"), "{e}");
        // A positional is not a flag.
        let g = lookup("gate.resolve").unwrap();
        assert!(
            g.check_defaults(&defaults(&[("gate", toml::Value::String("a".into()))]))
                .is_err()
        );
        g.check_defaults(&defaults(&[("by", toml::Value::String("ci".into()))]))
            .unwrap();

        let on = defaults(&[("explain", toml::Value::Boolean(true))]);
        let m = clap_command(r, "pending", "p".into(), &on)
            .try_get_matches_from(["pending"])
            .unwrap();
        assert!(m.get_flag("explain"));
        let m = clap_command(r, "ready", "r".into(), &BTreeMap::new())
            .try_get_matches_from(["ready"])
            .unwrap();
        assert!(!m.get_flag("explain"));
        let m = clap_command(
            g,
            "resolve",
            "r".into(),
            &defaults(&[("by", toml::Value::String("ci".into()))]),
        )
        .try_get_matches_from(["resolve", "abc"])
        .unwrap();
        assert_eq!(m.get_one::<String>("by").map(String::as_str), Some("ci"));
    }

    // ---- golden envelope shapes (the `--json` `data` payloads) ----

    use pim_core::gate::{Composition, Condition, GateSpec, create_gate};
    use pim_core::{Mutation, Namespace, Op, Props, ReplicaId, Store};
    use pim_sqlite::SqliteJournal;
    use serde_json::json;

    struct Fixture {
        _dir: tempfile::TempDir,
        cwd: std::path::PathBuf,
        global: GlobalArgs,
        blocker: String,
        blocked: String,
        gate: String,
    }

    /// A store whose `local` namespace is bound to the shipped `issue` app,
    /// holding: blocker, blocked (blocks blocker), and a gate with a
    /// failing command condition or an `alice` approval (`any`).
    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("pim.db");
        let open =
            || Store::open(SqliteJournal::open(&db).unwrap(), ReplicaId::new("seed")).unwrap();
        let mut c = open().with_appspec(crate::config::config_spec());
        let text = crate::init::shipped("issue").unwrap();
        let imported = crate::config::import_spec(&mut c, text, None, None).unwrap();
        crate::config::bind(&mut c, "local", imported.node, None).unwrap();
        drop(c);
        let mut s = open();
        let ns = Namespace::new("local");
        let t = |x: &str| Props::from([("title".to_string(), json!(x))]);
        let g = GateSpec::new(
            Composition::Any,
            vec![
                Condition::command("build", "exit 7"),
                Condition::approver("alice"),
            ],
        );
        let ids = s
            .apply(
                &ns,
                vec![
                    Mutation::create("task", t("blocker")),
                    Mutation::create("task", t("blocked")),
                    create_gate(&g, t("gate")).unwrap(),
                ],
            )
            .unwrap()
            .created;
        s.apply(
            &ns,
            vec![
                Mutation::edge_add(ids[1], ids[0], "blocks", Props::new()),
                Mutation::on(
                    ids[2],
                    Op::LabelAdd {
                        label: "await:human".into(),
                    },
                ),
            ],
        )
        .unwrap();
        drop(s);
        let global = GlobalArgs {
            store: Some(format!("sqlite:{}", db.display())),
            namespace: Some("local".into()),
            ..GlobalArgs::default()
        };
        Fixture {
            cwd: dir.path().to_path_buf(),
            _dir: dir,
            global,
            blocker: ids[0].to_hex(),
            blocked: ids[1].to_hex(),
            gate: ids[2].to_hex(),
        }
    }

    fn call(f: &Fixture, id: &str, argv: &[&str]) -> Result<(Value, String)> {
        let b = lookup(id).unwrap();
        let m = clap_command(b, "x", String::new(), &BTreeMap::new())
            .try_get_matches_from(std::iter::once("x").chain(argv.iter().copied()))
            .unwrap();
        b.run(
            &Invocation {
                global: &f.global,
                cwd: &f.cwd,
            },
            &m,
        )
    }

    fn keys(v: &Value) -> Vec<&str> {
        v.as_object().unwrap().keys().map(String::as_str).collect()
    }

    #[test]
    fn builtin_envelope_readiness() {
        let f = fixture();
        let (v, human) = call(&f, "readiness", &[]).unwrap();
        assert_eq!(keys(&v), ["app", "ns", "ready"]);
        assert_eq!(v["app"], "issue");
        assert_eq!(v["ns"], "local");
        assert_eq!(
            v["ready"],
            json!([{"id": f.blocker, "kind": "task", "status": "open", "ready": true, "blocked": false}])
        );
        assert_eq!(human.lines().next(), Some("1 ready (issue):"));
        assert!(human.contains("[task] blocker"), "{human}");

        let (v, human) = call(&f, "readiness", &["--explain"]).unwrap();
        assert_eq!(keys(&v), ["app", "blocked", "ns", "ready"]);
        assert_eq!(
            v["blocked"],
            json!([{
                "id": f.blocked, "kind": "task", "status": "open", "ready": false, "blocked": true,
                "blockers": [{"node": f.blocker, "edge_type": "blocks", "role": "dependency"}]
            }])
        );
        assert!(human.contains("1 blocked:"), "{human}");
    }

    #[test]
    fn builtin_envelope_gate_show() {
        let f = fixture();
        let (v, human) = call(&f, "gate.show", &[&f.gate[..12]]).unwrap();
        assert_eq!(
            keys(&v),
            [
                "closed",
                "composition",
                "conditions",
                "gate",
                "passed",
                "required",
                "satisfied"
            ]
        );
        assert_eq!(v["gate"], f.gate.as_str());
        assert_eq!(v["closed"], false);
        assert_eq!(v["conditions"][0]["id"], "build");
        assert_eq!(v["conditions"][0]["kind"], "command");
        assert_eq!(keys(&v["conditions"][1]), ["id", "kind", "satisfied"]);
        assert!(human.contains(": open (0 of 1 required passed)"), "{human}");
    }

    #[test]
    fn builtin_envelope_gate_resolve() {
        let f = fixture();
        let (v, human) = call(&f, "gate.resolve", &[&f.gate, "--run", "--by", "ci"]).unwrap();
        assert_eq!(keys(&v), ["closed_now", "gate", "recorded", "state"]);
        assert_eq!(v["closed_now"], false);
        assert_eq!(v["recorded"][0]["condition"], "build");
        assert_eq!(v["recorded"][0]["outcome"], "fail");
        assert_eq!(v["recorded"][0]["exit_code"], 7);
        assert_eq!(v["state"]["satisfied"], false);
        assert!(human.ends_with("gate stays open"), "{human}");

        // Wrong approver: invalid_args.
        let e = call(
            &f,
            "gate.resolve",
            &[&f.gate, "--condition", "alice", "--by", "bob"],
        )
        .unwrap_err();
        assert_eq!(e.code(), "invalid_args");

        let (v, human) = call(&f, "gate.resolve", &[&f.gate, "--by", "alice"]).unwrap();
        assert_eq!(v["closed_now"], true);
        assert_eq!(v["state"]["closed"], true);
        assert!(human.ends_with("gate closed"), "{human}");

        // Already closed: conflict.
        let e = call(&f, "gate.resolve", &[&f.gate, "--by", "alice"]).unwrap_err();
        assert_eq!(e.code(), "conflict");
    }
}
