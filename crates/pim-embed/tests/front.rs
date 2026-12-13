//! `pim_embed::front` and [`Pim::open_global`] give the same results as the
//! `pim-app` functions the CLI calls today: store resolution and discovery,
//! the refused-store and `--app` checks, the bound app's commands and the
//! unknown-verb answers, the envelopes and the document error envelope,
//! and compress-on-close. On `edn:` stores, and on `ladybug-memory:` where
//! the item concerns Ladybug stores. No owner process.
//!
//! Copyright (c) 2026 James Dixson (dixson3). MIT License.

use std::path::Path;

use clap::{Parser, Subcommand};
use pim_app::doccmd::DocArgs;
use pim_app::envelope::Envelope;
use pim_app::store::GlobalArgs;
use pim_embed::front;
use pim_embed::{OpenOpts, Pim, coerce_args};
use serde_json::{Value, json};

const F01: &str = "../pim-document/tests/fixtures/valid/issue-plan.edn";

fn edn(dir: &Path, name: &str) -> String {
    format!("edn:{}", dir.join(name).display())
}

fn global(store: &str, ns: &str) -> GlobalArgs {
    GlobalArgs {
        store: Some(store.into()),
        namespace: Some(ns.into()),
        actor: Some("tester".into()),
        ..Default::default()
    }
}

/// `pim --app issue init` through the function the CLI calls.
fn cli_init(g: &GlobalArgs, cwd: &Path) {
    let g = GlobalArgs {
        app: Some("issue".into()),
        ..g.clone()
    };
    pim_app::init::run(&pim_app::from_value(json!({})).unwrap(), &g, cwd).unwrap();
}

fn err_pair<T>(r: pim_core::Result<T>) -> (String, String) {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => (e.code().to_string(), e.to_string()),
    }
}

// Used only by the tests that need the Ladybug engine.
#[cfg_attr(not(feature = "ladybug"), allow(dead_code))]
fn json_of(env: &Envelope) -> Value {
    serde_json::from_str(&env.to_json()).unwrap()
}

#[test]
fn discovery_and_resolution_match_the_cli() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    // `pim --app issue init` with no --store: discovery outside Git
    // writes `.pim/pim.json` and the implicit `edn:` store.
    let implicit = GlobalArgs {
        actor: Some("tester".into()),
        ..Default::default()
    };
    cli_init(&implicit, cwd);
    let local = front::find_local_config(cwd).unwrap();
    let local_cli = pim_app::store::find_local_config(cwd).unwrap();
    assert_eq!(local.is_some(), local_cli.is_some());
    let resolved = front::resolve_uri(&implicit, cwd, local.as_ref()).unwrap();
    let resolved_cli = pim_app::store::resolve_uri(&implicit, cwd, local_cli.as_ref()).unwrap();
    assert_eq!(resolved, resolved_cli);
    assert!(
        matches!(resolved.0, front::StoreUri::Edn(_)),
        "{}",
        resolved.0
    );

    // The handle opened from the same global options lands on that store
    // and namespace, and reads what the CLI wrote.
    let mut p = Pim::open_global(implicit.clone(), cwd, false).unwrap();
    assert_eq!(p.store_uri(), resolved.0.to_string());
    let nodes = p.verb("node_list", json!({})).unwrap().data;
    let args: pim_app::node::NodeArgs = Cli::parse_node(&["node", "list"]);
    let (cli_nodes, _) = pim_app::node::run(&args, &implicit, cwd).unwrap();
    assert_eq!(nodes, cli_nodes);
    // `Pim::open` with an empty store discovers the same store.
    let opts = OpenOpts {
        cwd: Some(cwd.to_path_buf()),
        ..Default::default()
    };
    assert_eq!(
        Pim::open("", None, opts).unwrap().store_uri(),
        p.store_uri()
    );

    // An explicit `ladybug-memory:` store resolves as given.
    let mem = global("ladybug-memory:", "work");
    let r = front::resolve_uri(&mem, cwd, None).unwrap();
    assert_eq!(r, pim_app::store::resolve_uri(&mem, cwd, None).unwrap());
    let m = Pim::open_global(mem, cwd, false).unwrap();
    assert_eq!(m.store_uri(), "ladybug-memory:");
}

#[test]
fn a_refused_store_is_refused_as_the_cli_refuses_it() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let g = global("git:/nowhere", "work");
    let refusal = front::refused_store(&g, cwd).expect("git: is refused");
    // The CLI's own check (crates/pim-cli/src/main.rs `refused_store`).
    let cli = pim_app::store::find_local_config(cwd)
        .and_then(|l| pim_app::store::resolve_uri(&g, cwd, l.as_ref()).map(|_| ()))
        .unwrap_err();
    assert_eq!(refusal.code(), "unsupported");
    assert_eq!(
        (refusal.code(), refusal.to_string()),
        (cli.code(), cli.to_string())
    );
    assert_eq!(
        err_pair(Pim::open_global(g, cwd, true)),
        (cli.code().to_string(), cli.to_string())
    );
    // A store that resolves is not refused.
    assert!(front::refused_store(&global(&edn(cwd, "s.edn"), "work"), cwd).is_none());
}

#[test]
fn the_app_check_matches_the_cli() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let store = edn(cwd, "s.edn");
    cli_init(&global(&store, "work"), cwd);
    for (app, expect) in [("guidance", Some("conflict")), ("issue", None)] {
        let g = GlobalArgs {
            app: Some(app.into()),
            ..global(&store, "work")
        };
        let args = Cli::parse_node(&["node", "create", "--kind", "task", "--prop-str", "title=t"]);
        let cli = pim_app::node::run(&args, &g, cwd).map(|r| r.0);
        let embed = Pim::open_global(g, cwd, false).and_then(|mut p| {
            p.verb(
                "node_create",
                json!({"kind": "task", "prop-str": ["title=t"]}),
            )
            .map(|o| o.data)
        });
        match expect {
            Some(code) => {
                let (c, m) = err_pair(cli);
                assert_eq!(c, code);
                assert_eq!(err_pair(embed), (c, m));
            }
            None => {
                assert_eq!(cli.unwrap()["node"]["kind"], "task");
                assert_eq!(embed.unwrap()["node"]["kind"], "task");
            }
        }
    }
}

#[cfg(feature = "ladybug")]
#[test]
fn init_keeps_the_app_check_on_a_retained_context() {
    // `open_global` on a non-`edn:` store opens its retained context on the
    // first call. When that call is `init`, which runs without the `--app`
    // check, later calls must still check `--app`.
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let g = GlobalArgs {
        app: Some("guidance".into()),
        ..global("ladybug-memory:", "work")
    };
    let mut p = Pim::open_global(g, cwd, true).unwrap();
    let args: pim_embed::args::InitArgs = pim_app::from_value(json!({})).unwrap();
    p.init_with(cwd, Some("issue"), &args, pim_embed::InitCommit::Steps)
        .unwrap();
    let created = p.verb(
        "node_create",
        json!({"kind": "task", "prop-str": ["title=t"]}),
    );
    assert_eq!(err_pair(created).0, "conflict");
}

#[test]
fn app_commands_and_unknown_verbs_match_the_cli() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let store = edn(cwd, "s.edn");
    cli_init(&global(&store, "work"), cwd);
    // Bound: the same commands.
    let bound = global(&store, "work");
    let spec = front::app_commands(&bound, cwd).unwrap();
    let cli = pim_app::appcmd::resolve_commands_typed(&bound, cwd).unwrap();
    let names = |s: &front::AppSpec| {
        s.commands
            .iter()
            .map(|c| c.name.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&spec), names(&cli));
    assert!(names(&spec).contains(&"ready".to_string()));

    // Unbound (and on `ladybug-memory:`): the same reason, and the same
    // answer for a retired verb as the CLI (`builtins::no_such_verb`).
    #[allow(unused_mut)]
    let mut unbound = vec![global(&store, "other")];
    // `ladybug-memory:` needs the Ladybug engine to open.
    #[cfg(feature = "ladybug")]
    unbound.push(global("ladybug-memory:", "work"));
    for g in unbound {
        let reason = front::app_commands(&g, cwd).unwrap_err().reason();
        let cli_reason = pim_app::appcmd::resolve_commands_typed(&g, cwd)
            .unwrap_err()
            .reason();
        assert_eq!(reason, cli_reason);
        for name in ["ready", "gate", "frobnicate"] {
            let unresolved = front::app_commands(&g, cwd).err();
            let embed = front::unknown_command(&g, cwd, name, unresolved).map(|e| e.to_string());
            let retired = pim_app::builtins::retired_verb(name);
            let cli = pim_app::builtins::no_such_verb(name, retired, Some(&cli_reason))
                .map(|m| pim_core::Error::InvalidArgs(m).to_string());
            assert_eq!(embed, cli, "{name}");
        }
    }
    // The bindings' `run` raises the same `invalid_args` for a retired verb
    // on an unbound namespace.
    let g = global(&store, "other");
    let unresolved = front::app_commands(&g, cwd).err();
    let answer = front::unknown_command(&g, cwd, "ready", unresolved).unwrap();
    let mut p = Pim::open_global(g, cwd, false).unwrap();
    let ran = p.run("ready", &coerce_args(Value::Null).unwrap(), None);
    assert_eq!(
        err_pair(ran),
        (answer.code().to_string(), answer.to_string())
    );

    // A refused store comes first.
    let refused = global("git:/x", "work");
    let e = front::unknown_command(&refused, cwd, "ready", None).unwrap();
    assert_eq!(e.code(), "unsupported");
}

#[cfg(feature = "ladybug")]
#[test]
fn envelopes_match_the_cli() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    // A failure: the CLI's `Envelope::from_error` of the same error.
    let store = edn(cwd, "s.edn");
    let g = global(&store, "work");
    let mut p = Pim::open_global(g.clone(), cwd, true).unwrap();
    let missing = "0".repeat(64);
    let embed = p.verb("node_show", json!({"id": missing})).unwrap_err();
    let args = Cli::parse_node(&["node", "show", &missing]);
    let cli = pim_app::node::run(&args, &g, cwd).unwrap_err();
    assert_eq!(
        front::error_envelope(&embed).to_json(),
        Envelope::from_error(&cli).to_json()
    );
    // A success without a receipt (`edn:`): `{ok, data}` with no command.
    let out = p.verb("node_list", json!({})).unwrap();
    let cli = pim_app::node::run(&Cli::parse_node(&["node", "list"]), &g, cwd).unwrap();
    assert_eq!(
        out.envelope().to_json(),
        Envelope::success(&cli.0).with_receipt(None).to_json()
    );
    // A success with a receipt (`ladybug-memory:`): the CLI attaches the
    // thread's receipt to the envelope; the handle attaches its own.
    let mem = global("ladybug-memory:", "work");
    let mut cx = pim_app::open(&mem, cwd, pim_app::OpenMode::Create).unwrap();
    pim_app::clear_last_receipt();
    let create = Cli::parse_node(&["node", "create", "--kind", "task"]);
    let (data, _) = pim_app::node::run_in(&create.command, &mut cx).unwrap();
    let cli = json_of(&Envelope::success(&data).with_receipt(pim_app::take_last_receipt()));
    let mut m = Pim::open_global(mem, cwd, false).unwrap();
    let out = m.verb("node_create", json!({"kind": "task"})).unwrap();
    let embed = json_of(&out.envelope());
    let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    assert_eq!(keys(&embed), keys(&cli));
    assert_eq!(keys(&embed["command"]), keys(&cli["command"]));
    assert_eq!(&embed["command"], out.receipt.as_ref().unwrap());
    assert_eq!(embed["data"], out.data);
}

#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    global: GlobalArgs,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    Node(pim_app::node::NodeArgs),
    Doc(DocArgs),
}

impl Cli {
    fn parse(argv: &[&str]) -> Cli {
        Cli::try_parse_from(std::iter::once("pim").chain(argv.iter().copied())).unwrap()
    }
    fn parse_node(argv: &[&str]) -> pim_app::node::NodeArgs {
        match Cli::parse(argv).cmd {
            Cmd::Node(a) => a,
            Cmd::Doc(_) => unreachable!(),
        }
    }
}

#[test]
fn doc_run_matches_the_cli() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = Path::new(env!("CARGO_MANIFEST_DIR"));
    let missing = dir.path().join("missing.edn");
    let missing = missing.to_str().unwrap();
    // A success, a missing file and a document error (`ready` on a
    // definition, not an instance).
    for (argv, ok) in [
        (vec!["doc", "validate", F01], true),
        (vec!["doc", "validate", missing], false),
        (vec!["doc", "ready", F01], false),
    ] {
        let Cli { global, cmd } = Cli::parse(&argv);
        let Cmd::Doc(args) = cmd else { unreachable!() };
        // What the CLI does (crates/pim-cli/src/main.rs, `Command::Doc`).
        let (env, human) = match pim_embed::doc_run(&args, &global, cwd) {
            Ok(out) => (out.envelope(), out.human),
            Err(e) => (front::doc_error_envelope(&e), e.to_string()),
        };
        // The pim-app call it replaces: no receipt for a document file.
        let (cli_env, cli_human) = match pim_app::doccmd::run(&args, &global, cwd) {
            Ok((data, human)) => (Envelope::success(data), human),
            Err(e) => (
                pim_app::document::surface::error_envelope(&e),
                e.to_string(),
            ),
        };
        assert_eq!(env.to_json(), cli_env.to_json(), "{argv:?}");
        assert_eq!(human, cli_human, "{argv:?}");
        assert_eq!(env.is_ok(), ok, "{argv:?}: {}", env.to_json());
    }
}

#[test]
fn compress_on_close_matches_the_cli() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    // One store with history, copied three times.
    let base = cwd.join("base.edn");
    let mut p = Pim::open(
        &format!("edn:{}", base.display()),
        Some("work"),
        OpenOpts {
            create: true,
            ..Default::default()
        },
    )
    .unwrap();
    for t in ["a", "b", "c"] {
        p.verb(
            "node_create",
            json!({"kind": "task", "prop-str": [format!("title={t}")]}),
        )
        .unwrap();
    }
    drop(p);
    let copy = |name: &str| {
        let path = cwd.join(name);
        std::fs::copy(&base, &path).unwrap();
        path
    };
    let (cli, embed, handle) = (copy("cli.edn"), copy("embed.edn"), copy("handle.edn"));
    let flagged = |path: &Path| GlobalArgs {
        compress_on_close: true,
        ..global(&format!("edn:{}", path.display()), "work")
    };
    // The CLI's call, and pim-embed's.
    let a = pim_app::compress::on_close(&flagged(&cli), cwd)
        .unwrap()
        .unwrap();
    let b = front::compress_on_close(&flagged(&embed), cwd)
        .unwrap()
        .unwrap();
    assert_eq!((a.commands, a.events), (b.commands, b.events));
    assert!(a.commands >= 3, "{a:?}");
    // A binding handle opened with compress-on-close compresses after a
    // call; a front end's handle (`open_global`) leaves it to the front end.
    let mut h = Pim::open(
        &format!("edn:{}", handle.display()),
        Some("work"),
        OpenOpts {
            compress_on_close: true,
            ..Default::default()
        },
    )
    .unwrap();
    h.verb("node_list", json!({})).unwrap();
    let front_end = copy("front-end.edn");
    let mut f = Pim::open_global(flagged(&front_end), cwd, false).unwrap();
    f.verb("node_list", json!({})).unwrap();
    let bytes = |p: &Path| std::fs::read(p).unwrap();
    assert_eq!(
        bytes(&front_end),
        bytes(&base),
        "open_global does not compress"
    );
    assert_ne!(bytes(&cli), bytes(&base), "compression rewrote the file");
    assert_eq!(bytes(&embed), bytes(&cli));
    assert_eq!(bytes(&handle), bytes(&cli));
    // Not an `edn:` store: nothing to compress, as for the CLI.
    let mem = GlobalArgs {
        compress_on_close: true,
        ..global("ladybug-memory:", "work")
    };
    assert!(front::compress_on_close(&mem, cwd).unwrap().is_none());
    assert!(pim_app::compress::on_close(&mem, cwd).unwrap().is_none());
}

#[cfg(feature = "ladybug")]
#[test]
fn env_actor_is_opt_in() {
    // `Pim::open` never reads the environment: with no actor option the
    // handle records what pim-app records for no actor, whatever
    // `$PIM_ACTOR` or `$USER` say. The actor shows on a comment (`by`).
    let dir = tempfile::tempdir().unwrap();
    let mut p = Pim::open("ladybug-memory:", Some("work"), OpenOpts::default()).unwrap();
    let id = p.verb("node_create", json!({"kind": "task"})).unwrap().data["node"]["id"].clone();
    let by = p
        .verb("comment", json!({"id": id, "text": "t"}))
        .unwrap()
        .data["node"]["comments"][0]["by"]
        .clone();
    let mut cx = pim_app::open(
        &GlobalArgs {
            store: Some("ladybug-memory:".into()),
            namespace: Some("work".into()),
            ..Default::default()
        },
        dir.path(),
        pim_app::OpenMode::Create,
    )
    .unwrap();
    let create = Cli::parse_node(&["node", "create", "--kind", "task"]);
    let (made, _) = pim_app::node::run_in(&create.command, &mut cx).unwrap();
    let comment: pim_app::dag::CommentArgs =
        pim_app::from_value(json!({"id": made["node"]["id"], "text": "t"})).unwrap();
    let (cli, _) = pim_app::dag::run_comment_in(&comment, &mut cx).unwrap();
    assert!(by.is_string(), "{by}");
    assert_eq!(by, cli["node"]["comments"][0]["by"]);
    // The environment's actor is not used (unless it happens to equal the
    // fallback).
    if let Some(actor) = front::env_actor().filter(|a| json!(a) != by) {
        assert_ne!(by, json!(actor));
    }
}
