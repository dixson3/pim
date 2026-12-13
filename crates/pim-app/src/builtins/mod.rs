//! The built-in verb registry (plan-004, ADR 0003).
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

use pim_core::{AppSpec, Error, Result};
use serde_json::Value;

pub use crate::args::ArgDef;
use crate::context::Context;

pub mod gate_resolve;
pub mod gate_show;
pub mod process;
pub mod readiness;

/// One built-in verb.
pub trait Builtin: Sync {
    /// Registry id, e.g. `readiness` or `gate.resolve`.
    fn id(&self) -> &'static str;

    /// Fallback help text when the spec row has no `description`.
    fn about(&self) -> &'static str;

    /// The fixed argument and flag set, as plain data.
    fn args(&self) -> Vec<ArgDef>;

    /// Run against the context's resolved namespace with arguments already
    /// validated by [`crate::args::collect_args`] (switches `"true"` /
    /// `"false"`): the JSON `data` payload and its human rendering.
    fn run(&self, cx: &mut Context, args: &BTreeMap<String, String>) -> Result<(Value, String)>;

    /// Check a spec row's `defaults`: every key names a flag of this
    /// builtin, boolean flags take a bool and value flags a string or
    /// integer.
    fn check_defaults(&self, defaults: &BTreeMap<String, toml::Value>) -> Result<()> {
        let args = self.args();
        for (key, value) in defaults {
            let arg = args
                .iter()
                .find(|a| a.name == key.as_str() && a.long)
                .ok_or_else(|| {
                    Error::InvalidArgs(format!(
                        "appspec: builtin {:?}: defaults key {key:?} is not a flag of this builtin",
                        self.id()
                    ))
                })?;
            let ok = if arg.switch {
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

static REGISTRY: &[&dyn Builtin] = &[
    &readiness::Readiness,
    &gate_resolve::GateResolve,
    &gate_show::GateShow,
    &process::Process,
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

/// Run builtin `id` the way the CLI would run the bound app's verb for it:
/// the bound spec must enable it in a `[[commands]]` row (the first such
/// row's `defaults` apply), else the same `invalid_args` "no such verb"
/// error the CLI gives for a verb the bound app does not expose.
pub fn run_builtin(
    cx: &mut Context,
    id: &str,
    args: &BTreeMap<String, String>,
) -> Result<(Value, String)> {
    cx.transact(|cx| run_builtin_command(cx, id, args))
}

fn run_builtin_command(
    cx: &mut Context,
    id: &str,
    args: &BTreeMap<String, String>,
) -> Result<(Value, String)> {
    if lookup(id).is_none() {
        return Err(Error::InvalidArgs(format!(
            "unknown builtin {id:?} (registry: {})",
            ids().join(", ")
        )));
    }
    let spec = crate::appcmd::bound_spec(cx).map_err(|reason| {
        Error::InvalidArgs(no_such_verb(id, Some(id), Some(&reason)).unwrap_or_default())
    })?;
    let row = spec
        .commands
        .iter()
        .find(|c| c.builtin.as_deref() == Some(id) && !GENERIC_VERBS.contains(&c.name.as_str()))
        .ok_or_else(|| Error::InvalidArgs(no_such_verb(id, Some(id), None).unwrap_or_default()))?;
    crate::appcmd::run_in_command(row, args, None, cx)
}

/// The message for an unknown verb `name`: `retired` names the builtin an
/// app must enable to get it, `unresolved` why no app verbs were available.
/// `None` when neither applies (the front end's own "unknown verb" error).
pub fn no_such_verb(name: &str, retired: Option<&str>, unresolved: Option<&str>) -> Option<String> {
    Some(match (retired, unresolved) {
        (Some(id), Some(reason)) => {
            format!("no such verb {name:?}; bind an app that exposes `{id}` ({reason})")
        }
        (Some(id), None) => {
            format!("no such verb {name:?} in the bound app; bind an app that exposes `{id}`")
        }
        (None, Some(reason)) => {
            format!("unknown command {name:?} (no app commands available: {reason})")
        }
        (None, None) => return None,
    })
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
    for a in b.args() {
        match (a.long, a.switch) {
            (false, _) => out.push_str(&format!(" {}", a.value_name)),
            (true, true) => out.push_str(&format!(" [--{}]", a.name)),
            (true, false) => out.push_str(&format!(" [--{} {}]", a.name, a.value_name)),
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
    "batch",
    "compress",
    "app",
    "namespace",
    "prime",
    "ref",
    "graph",
    "doc",
    "owner",
    "capabilities",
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

    /// `compress` and `batch` are reserved generic verb names (ADR 0021):
    /// an app that defines a command with one is refused, and no bundled
    /// or historical app definition does.
    #[test]
    fn reserved_names_refuse_app_commands_and_no_shipped_app_uses_them() {
        assert!(GENERIC_VERBS.contains(&"compress"));
        let apps = pim_document::bundled::bundled_apps()
            .iter()
            .chain(pim_document::bundled::historical_apps());
        let mut checked = 0;
        for app in apps {
            check_spec(&app.spec, GENERIC_VERBS)
                .unwrap_or_else(|e| panic!("{} ({}): {e}", app.name, app.path));
            checked += 1;
        }
        assert!(checked > 5, "{checked}");
        for name in ["compress", "batch"] {
            let toml = format!(
                "[app]\nname = \"x\"\nversion = 1\n\n[[commands]]\nname = \"{name}\"\nbuiltin = \"ready.list\"\n"
            );
            let spec = AppSpec::from_toml(&toml).unwrap();
            let e = check_spec(&spec, GENERIC_VERBS).unwrap_err();
            assert!(e.to_string().contains(name), "{e}");
        }
    }

    #[test]
    fn registry_ids_unique() {
        let ids = ids();
        let set: BTreeSet<&str> = ids.iter().copied().collect();
        assert_eq!(set.len(), ids.len(), "{ids:?}");
        assert_eq!(ids, ["readiness", "gate.resolve", "gate.show", "process"]);
        for id in &ids {
            assert_eq!(lookup(id).unwrap().id(), *id);
        }
        assert!(lookup("nope").is_none());
    }

    #[test]
    fn registry_argdefs_well_formed() {
        for b in registry() {
            let args = b.args();
            for a in &args {
                assert!(
                    a.long || !a.switch,
                    "{}: positional switch {}",
                    b.id(),
                    a.name
                );
                assert!(
                    a.switch || !a.value_name.is_empty(),
                    "{}: {}",
                    b.id(),
                    a.name
                );
                if let Some(c) = a.conflicts_with {
                    assert!(
                        args.iter().any(|o| o.name == c && o.switch),
                        "{}: {c}",
                        b.id()
                    );
                }
            }
        }
        assert_eq!(
            usage(lookup("readiness").unwrap(), "ready"),
            "ready [--explain]"
        );
        assert_eq!(
            usage(lookup("gate.resolve").unwrap(), "resolve"),
            "resolve GATE [--condition ID] [--reject] [--run] [--reason TEXT] [--by ACTOR] [--cwd DIR]"
        );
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
    }

    // ---- golden envelope shapes (the `--json` `data` payloads) ----

    use pim_core::gate::{Composition, Condition, GateSpec, create_gate};
    use pim_core::{CommandStore, MemoryJournal, Mutation, Namespace, Op, Props, ReplicaId, Store};
    use serde_json::json;

    struct Fixture {
        _dir: tempfile::TempDir,
        cx: std::cell::RefCell<crate::Context>,
        blocker: String,
        blocked: String,
        gate: String,
    }

    /// A store whose `local` namespace is bound to the shipped `issue` app,
    /// holding: blocker, blocked (blocks blocker), and a gate with a
    /// failing command condition or an `alice` approval (`any`).
    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let mut c = Store::new(MemoryJournal::new(), ReplicaId::new("seed"))
            .with_appspec(crate::config::config_spec());
        let text = crate::init::shipped("issue").unwrap();
        let imported = crate::config::import_spec(&mut c, text, None, None).unwrap();
        crate::config::bind(&mut c, "local", imported.node, None).unwrap();
        CommandStore::set_appspec(&mut c, None);
        let mut s = c;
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
        // `builtin_envelope_gate_resolve` runs a gate command: opt in.
        let locator = crate::StoreLocator {
            namespace: Some("local".into()),
            gate_commands: crate::GateCommandPolicy::Shell,
            ..Default::default()
        };
        let cx = crate::Context::in_memory(s, &locator, dir.path()).unwrap();
        Fixture {
            _dir: dir,
            cx: std::cell::RefCell::new(cx),
            blocker: ids[0].to_hex(),
            blocked: ids[1].to_hex(),
            gate: ids[2].to_hex(),
        }
    }

    /// Run builtin `id` with CLI-style `argv` (`--flag`, `--key value`,
    /// positionals in order), through the plain-data path.
    fn call(f: &Fixture, id: &str, argv: &[&str]) -> Result<(Value, String)> {
        let b = lookup(id).unwrap();
        let defs = b.args();
        let mut given = BTreeMap::new();
        let mut positional = defs.iter().filter(|d| !d.long);
        let mut it = argv.iter();
        while let Some(a) = it.next() {
            if let Some(name) = a.strip_prefix("--") {
                let d = defs.iter().find(|d| d.name == name).unwrap();
                let v = if d.switch {
                    "true".to_string()
                } else {
                    it.next().unwrap().to_string()
                };
                given.insert(name.to_string(), v);
            } else {
                given.insert(positional.next().unwrap().name.to_string(), a.to_string());
            }
        }
        let args = crate::args::collect_builtin(&defs, &BTreeMap::new(), &given)?;
        let mut cx = f.cx.borrow_mut();
        cx.refresh()?;
        b.run(&mut cx, &args)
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

    /// Builtins and app commands by name/id: enablement and defaults come
    /// from the bound spec, as on the CLI.
    #[test]
    fn builtin_dispatch_by_id_and_name() {
        let f = fixture();
        let mut cx = f.cx.borrow_mut();
        let (v, _) = run_builtin(&mut cx, "readiness", &BTreeMap::new()).unwrap();
        assert_eq!(v["app"], "issue");
        assert!(v.get("blocked").is_none());
        let explain = BTreeMap::from([("explain".to_string(), "true".to_string())]);
        let (v, _) = crate::appcmd::run_command(&mut cx, "ready", &explain, None).unwrap();
        assert!(v.get("blocked").is_some());
        let e = run_builtin(
            &mut cx,
            "readiness",
            &BTreeMap::from([("x".into(), "1".into())]),
        )
        .unwrap_err();
        assert_eq!(e.code(), "invalid_args");
        let claim = BTreeMap::from([("id".to_string(), f.blocker.clone())]);
        let (v, _) = crate::appcmd::run_command(&mut cx, "claim", &claim, Some("zed")).unwrap();
        assert_eq!(v["node"]["props"]["assignee"], "zed");

        // An unbound namespace: the CLI's "no such verb" error.
        cx.locator.namespace = Some("scratch".into());
        let e = run_builtin(&mut cx, "gate.show", &BTreeMap::new()).unwrap_err();
        assert_eq!(e.code(), "invalid_args");
        assert!(e.to_string().contains("no such verb \"gate.show\""), "{e}");
        let e = crate::appcmd::run_command(&mut cx, "ready", &BTreeMap::new(), None).unwrap_err();
        assert!(
            e.to_string()
                .contains("bind an app that exposes `readiness`"),
            "{e}"
        );
        assert_eq!(
            run_builtin(&mut cx, "nope", &BTreeMap::new())
                .unwrap_err()
                .code(),
            "invalid_args"
        );
    }
}
