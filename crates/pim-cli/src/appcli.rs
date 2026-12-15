//! The clap side of app verbs: the argv pre-scan, `clap::Command`s built
//! from a spec's `[[commands]]` rows (templates from `ArgSpec`, builtins
//! from their plain [`ArgDef`]s), flattening `ArgMatches` back into the
//! `name -> value` map an app command takes (`pim_embed::Pim::run`).
//!
//! The verbs available depend on the namespace's binding, which depends on
//! the global options — so those are resolved by an **argv pre-scan**
//! ([`prescan`]: `--k v` and `--k=v`, at any position) before the clap tree
//! is built. A first-pass clap parse is not used because it drops global
//! options that follow an unknown subcommand. When the store cannot be
//! opened or the namespace resolved, the static tree is used (so `--help`
//! works anywhere).

use std::collections::BTreeMap;

use clap::builder::PossibleValuesParser;
use clap::{Arg, ArgAction, ArgMatches};
use pim_embed::args::{ArgDef, BuiltinInfo, CommandSpec, GlobalArgs, builtin_info};

/// Global options that take a value.
const VALUE_GLOBALS: &[&str] = &["store", "namespace", "app", "replica", "lock-timeout-ms"];

/// What [`prescan`] found: the global options, the first subcommand token,
/// and the text of a `--lock-timeout-ms` value that is not a whole
/// non-negative number (`Some("")` when the value is missing).
pub type Prescan = (GlobalArgs, Option<String>, Option<String>);

/// Pre-scan `argv` (without the program name) for the global options and
/// the first subcommand token. An unparsable `--lock-timeout-ms` is not
/// refused here: the caller refuses it with [`lock_timeout_error`] before
/// it opens a store, and leaves a generic verb to clap.
pub fn prescan(argv: &[String]) -> Prescan {
    let mut g = GlobalArgs::default();
    let mut sub = None;
    let mut bad_lock = None;
    let mut i = 0;
    while i < argv.len() {
        let a = &argv[i];
        if a == "--" {
            break;
        }
        if let Some(rest) = a.strip_prefix("--") {
            let (key, inline) = match rest.split_once('=') {
                Some((k, v)) => (k, Some(v.to_string())),
                None => (rest, None),
            };
            if VALUE_GLOBALS.contains(&key) {
                let value = match inline {
                    Some(v) => Some(v),
                    None => {
                        i += 1;
                        argv.get(i).cloned()
                    }
                };
                match key {
                    "store" => g.store = value,
                    "namespace" => g.namespace = value,
                    "app" => g.app = value,
                    "lock-timeout-ms" => match value.as_deref().map(str::parse::<u64>) {
                        Some(Ok(ms)) => {
                            g.lock_timeout_ms = Some(ms);
                            bad_lock = None;
                        }
                        _ => bad_lock = Some(value.unwrap_or_default()),
                    },
                    _ => g.replica = value,
                }
            } else if key == "raw" {
                g.raw = true;
            } else if key == "sidecar-log" {
                g.sidecar_log = true;
            } else if key == "compress-on-close" {
                g.compress_on_close = true;
            }
        } else if sub.is_none() && !a.starts_with('-') {
            sub = Some(a.clone());
        }
        i += 1;
    }
    (g, sub, bad_lock)
}

/// The usage error for an unparsable `--lock-timeout-ms` value `raw`
/// (`""`: no value), as clap reports it for the flag's `u64` parser.
pub fn lock_timeout_error(raw: &str) -> clap::Error {
    let flag = Arg::new("lock_timeout_ms")
        .long("lock-timeout-ms")
        .value_name("MS")
        .value_parser(clap::value_parser!(u64));
    let cmd = clap::Command::new("pim")
        .override_usage("pim [OPTIONS] <COMMAND>")
        .arg(flag);
    let arg = if raw.is_empty() {
        "--lock-timeout-ms".to_string()
    } else {
        format!("--lock-timeout-ms={raw}")
    };
    match cmd.try_get_matches_from(["pim", arg.as_str()]) {
        Err(e) => e,
        Ok(_) => clap::Error::raw(
            clap::error::ErrorKind::InvalidValue,
            format!("invalid value '{raw}' for '--lock-timeout-ms <MS>'\n"),
        ),
    }
}

/// A `clap::Arg` from a builtin's plain [`ArgDef`].
pub fn arg_of(d: &ArgDef) -> Arg {
    let mut arg = Arg::new(d.name);
    if d.long {
        arg = arg.long(d.name);
    }
    arg = if d.switch {
        arg.action(ArgAction::SetTrue)
    } else {
        arg.action(ArgAction::Set).value_name(d.value_name)
    };
    if !d.long {
        arg = arg.required(true);
    }
    if let Some(other) = d.conflicts_with {
        arg = arg.conflicts_with(other);
    }
    arg.help(d.help)
}

/// Build the clap subcommand `name` for builtin `b`, with the spec's flag
/// `defaults` applied (already checked when the spec was imported).
pub fn builtin_command(
    b: &BuiltinInfo,
    name: &str,
    about: String,
    defaults: &BTreeMap<String, toml::Value>,
) -> clap::Command {
    let mut cmd = clap::Command::new(name.to_string()).about(about);
    for d in &b.args {
        let mut arg = arg_of(d);
        if let Some(v) = defaults.get(d.name) {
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

/// Build the clap subcommand for one app command. A `builtin` row takes
/// its fixed arguments from the registry, with the row's `defaults`
/// applied; an unknown id (rejected at import) yields `None`.
pub fn clap_command(app: &str, spec: &CommandSpec) -> Option<clap::Command> {
    if let Some(id) = &spec.builtin {
        let b = builtin_info(id)?;
        let about = format!("[{app}] {}", spec.description.as_deref().unwrap_or(b.about));
        return Some(builtin_command(&b, &spec.name, about, &spec.defaults));
    }
    let about = format!(
        "[{app}] {}",
        spec.description.as_deref().unwrap_or("app command")
    );
    let mut cmd = clap::Command::new(spec.name.clone()).about(about);
    for a in &spec.args {
        let mut arg = Arg::new(a.name.clone()).action(ArgAction::Set);
        if a.flag {
            arg = arg.long(a.name.clone());
        }
        let value_name = if a.node {
            "NODE".to_string()
        } else {
            a.name.to_ascii_uppercase()
        };
        arg = arg.value_name(value_name);
        if let Some(h) = &a.help {
            arg = arg.help(h.clone());
        } else if a.node {
            arg = arg.help("node id (full hex or a unique prefix)");
        }
        if !a.choices.is_empty() {
            arg = arg.value_parser(PossibleValuesParser::new(a.choices.clone()));
        }
        if let Some(d) = &a.default {
            arg = arg.default_value(d.clone());
        }
        if a.required && a.default.is_none() {
            arg = arg.required(true);
        }
        cmd = cmd.arg(arg);
    }
    Some(
        cmd.arg(
            Arg::new("by")
                .long("by")
                .value_name("ACTOR")
                .help("Acting actor (default: $PIM_ACTOR, $USER)"),
        ),
    )
}

/// Flatten the matches of app command `spec` into the plain-data map
/// (switches as `"true"` / `"false"`) plus a template's `--by`.
pub fn flatten(spec: &CommandSpec, m: &ArgMatches) -> (BTreeMap<String, String>, Option<String>) {
    let mut out = BTreeMap::new();
    if let Some(b) = spec.builtin.as_deref().and_then(builtin_info) {
        for d in &b.args {
            if d.switch {
                out.insert(d.name.to_string(), m.get_flag(d.name).to_string());
            } else if let Some(v) = m.get_one::<String>(d.name) {
                out.insert(d.name.to_string(), v.clone());
            }
        }
        return (out, None);
    }
    for a in &spec.args {
        if let Some(v) = m.get_one::<String>(&a.name) {
            out.insert(a.name.clone(), v.clone());
        }
    }
    (out, m.get_one::<String>("by").cloned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn argv(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn dynamic_help_prescan_finds_globals_anywhere() {
        let (g, sub, _) = prescan(&argv(
            "--json claim abc --namespace work --store=ladybug:x --raw",
        ));
        assert_eq!(sub.as_deref(), Some("claim"));
        assert_eq!(g.namespace.as_deref(), Some("work"));
        assert_eq!(g.store.as_deref(), Some("ladybug:x"));
        assert!(g.raw);
        let (g, sub, _) = prescan(&argv("--app=issue --replica r2 ready"));
        assert_eq!(sub.as_deref(), Some("ready"));
        assert_eq!(g.app.as_deref(), Some("issue"));
        assert_eq!(g.replica.as_deref(), Some("r2"));
        // Nothing after `--` is an option.
        let (g, _, _) = prescan(&argv("remember -- --namespace x"));
        assert_eq!(g.namespace, None);
        let (_, sub, _) = prescan(&argv("--help"));
        assert_eq!(sub, None);
    }

    #[test]
    fn prescan_reads_the_lock_wait_in_both_forms() {
        for line in [
            "--lock-timeout-ms 200 ready",
            "ready --lock-timeout-ms 200",
            "--lock-timeout-ms=200 ready",
            "ready --lock-timeout-ms=200",
        ] {
            let (g, sub, bad) = prescan(&argv(line));
            assert_eq!(sub.as_deref(), Some("ready"), "{line}");
            assert_eq!(g.lock_timeout_ms, Some(200), "{line}");
            assert_eq!(bad, None, "{line}");
        }
        for (line, raw) in [
            ("--lock-timeout-ms abc ready", "abc"),
            ("ready --lock-timeout-ms=-5", "-5"),
            ("ready --lock-timeout-ms=1.5", "1.5"),
            ("ready --lock-timeout-ms", ""),
        ] {
            let (g, sub, bad) = prescan(&argv(line));
            assert_eq!(sub.as_deref(), Some("ready"), "{line}");
            assert_eq!(g.lock_timeout_ms, None, "{line}");
            assert_eq!(bad.as_deref(), Some(raw), "{line}");
            let e = lock_timeout_error(raw);
            assert!(e.to_string().contains("--lock-timeout-ms"), "{e}");
        }
    }

    // ---- argdef_roundtrip_*: clap args rebuilt from ArgDef parse argv
    // exactly like the hand-written clap definitions they replace. ----

    fn legacy_gate() -> Arg {
        Arg::new("gate")
            .value_name("GATE")
            .required(true)
            .action(ArgAction::Set)
            .help("Gate node id (full hex or a unique prefix)")
    }

    /// The `clap_args()` of each builtin before plan-005 1.2, verbatim.
    fn legacy_args(id: &str) -> Vec<Arg> {
        match id {
            "readiness" => vec![
                Arg::new("explain")
                    .long("explain")
                    .action(ArgAction::SetTrue)
                    .help("Also list blocked nodes and what blocks them"),
            ],
            "gate.show" => vec![legacy_gate()],
            "gate.resolve" => vec![
                legacy_gate(),
                Arg::new("condition")
                    .long("condition")
                    .value_name("ID")
                    .help("Condition id to resolve / run"),
                Arg::new("reject")
                    .long("reject")
                    .action(ArgAction::SetTrue)
                    .conflicts_with("run")
                    .help("Record a failure (rejection) instead of a pass"),
                Arg::new("run")
                    .long("run")
                    .action(ArgAction::SetTrue)
                    .help("Run the gate's command conditions"),
                Arg::new("reason")
                    .long("reason")
                    .value_name("TEXT")
                    .help("Note stored with the result"),
                Arg::new("by")
                    .long("by")
                    .value_name("ACTOR")
                    .help("Acting actor (default: $PIM_ACTOR, then $USER, then `cli`)"),
                Arg::new("cwd")
                    .long("cwd")
                    .value_name("DIR")
                    .value_parser(clap::value_parser!(PathBuf))
                    .help("Working directory for command conditions"),
            ],
            other => panic!("no legacy definition for {other}"),
        }
    }

    /// The pre-1.2 `builtins::clap_command`, over the legacy args.
    fn legacy_command(
        id: &str,
        name: &str,
        defaults: &BTreeMap<String, toml::Value>,
    ) -> clap::Command {
        let mut cmd = clap::Command::new(name.to_string()).about("about");
        for mut arg in legacy_args(id) {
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

    /// Flatten legacy matches the way the old `Builtin::run` adapters read them.
    fn legacy_flatten(id: &str, m: &ArgMatches) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for a in legacy_args(id) {
            let k = a.get_id().as_str().to_string();
            if matches!(a.get_action(), ArgAction::SetTrue) {
                out.insert(k.clone(), m.get_flag(&k).to_string());
            } else if k == "cwd" {
                if let Some(p) = m.get_one::<PathBuf>(&k) {
                    out.insert(k, p.display().to_string());
                }
            } else if let Some(v) = m.get_one::<String>(&k) {
                out.insert(k, v.clone());
            }
        }
        out
    }

    fn row(id: &str, defaults: BTreeMap<String, toml::Value>) -> CommandSpec {
        CommandSpec {
            name: "x".into(),
            builtin: Some(id.into()),
            defaults,
            ..CommandSpec::default()
        }
    }

    /// Parse every argv with the legacy and the rebuilt command: same help,
    /// same success/failure (and clap message), same flattened values, and
    /// the flattened map passes `collect_args` unchanged.
    fn roundtrip(id: &str, defaults: &[(&str, toml::Value)], argvs: &[&str]) {
        let defaults: BTreeMap<String, toml::Value> = defaults
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect();
        let b = builtin_info(id).unwrap();
        let legacy = legacy_command(id, "x", &defaults);
        let rebuilt = builtin_command(&b, "x", "about".into(), &defaults);
        rebuilt.clone().debug_assert();
        assert_eq!(
            legacy.clone().render_help().to_string(),
            rebuilt.clone().render_help().to_string(),
            "{id}: help differs"
        );
        assert_eq!(
            legacy.clone().render_usage().to_string(),
            rebuilt.clone().render_usage().to_string()
        );
        let spec = row(id, defaults.clone());
        for line in argvs {
            let argv: Vec<&str> = std::iter::once("x")
                .chain(line.split_whitespace())
                .collect();
            let old = legacy.clone().try_get_matches_from(&argv);
            let new = rebuilt.clone().try_get_matches_from(&argv);
            match (old, new) {
                (Ok(o), Ok(n)) => {
                    let (flat, by) = flatten(&spec, &n);
                    assert_eq!(by, None);
                    assert_eq!(legacy_flatten(id, &o), flat, "{id}: {line:?}");
                    let collected = pim_embed::args::collect_args(&spec, &flat)
                        .unwrap_or_else(|e| panic!("{id}: {line:?}: {e}"));
                    assert_eq!(collected, flat, "{id}: {line:?}: collect_args changed it");
                }
                (Err(o), Err(n)) => {
                    assert_eq!(o.kind(), n.kind(), "{id}: {line:?}");
                    assert_eq!(o.to_string(), n.to_string(), "{id}: {line:?}");
                }
                (o, n) => panic!(
                    "{id}: {line:?}: legacy ok={} rebuilt ok={}",
                    o.is_ok(),
                    n.is_ok()
                ),
            }
        }
    }

    #[test]
    fn argdef_roundtrip_readiness() {
        roundtrip(
            "readiness",
            &[],
            &[
                "",
                "--explain",
                "--explain --explain",
                "--explain=true",
                "abc",
                "--nope",
            ],
        );
    }

    #[test]
    fn argdef_roundtrip_gate_show() {
        roundtrip(
            "gate.show",
            &[],
            &["abc", "", "abc def", "abc --run", "--help-me"],
        );
    }

    #[test]
    fn argdef_roundtrip_gate_resolve() {
        roundtrip(
            "gate.resolve",
            &[],
            &[
                "abc",
                "",
                "abc --run",
                "abc --reject",
                "abc --reject --run",
                "abc --run --reject",
                "abc --condition c1 --reason because --by alice",
                "abc --condition=c1 --by=ci --cwd /tmp",
                "abc --cwd rel/dir --run",
                "abc --condition",
                "abc --bogus",
                "--run abc",
            ],
        );
    }

    #[test]
    fn argdef_roundtrip_defaults() {
        roundtrip(
            "readiness",
            &[("explain", toml::Value::Boolean(true))],
            &["", "--explain"],
        );
        roundtrip(
            "gate.resolve",
            &[
                ("by", toml::Value::String("ci".into())),
                ("reason", toml::Value::Integer(7)),
            ],
            &["abc", "abc --by alice", "abc --run"],
        );
    }

    /// Every flag of every builtin accepts its own value shape.
    #[test]
    fn argdef_roundtrip_registry_flags_parse() {
        for b in pim_embed::args::builtin_registry() {
            let cmd = builtin_command(&b, "x", b.about.into(), &BTreeMap::new());
            for d in &b.args {
                if !d.long {
                    continue;
                }
                let mut argv = vec!["x".to_string()];
                // One value per positional (readiness has none, the gate
                // builtins one, `process` two: OP and TARGET).
                argv.extend(b.args.iter().filter(|a| !a.long).map(|_| "abc".to_string()));
                argv.push(format!("--{}", d.name));
                if !d.switch {
                    argv.push("v".into());
                }
                cmd.clone()
                    .try_get_matches_from(&argv)
                    .unwrap_or_else(|e| panic!("{}: {argv:?}: {e}", b.id));
            }
        }
    }
}
