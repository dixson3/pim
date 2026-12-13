//! The handle opens an `edn:` store per call in the mode the CLI uses for
//! the same operation. Observed through the file lock: while another
//! reader holds the store's shared lock, an operation the CLI opens
//! read-only runs, and one it opens for writing waits and fails with
//! `db_busy`. Each operation runs through the handle and through the
//! function the CLI calls (its clap definition, then `pim_app::*::run`, or
//! `appcmd::open_mode` and `appcmd::run` for app commands).
//!
//! Copyright (c) 2026 James Dixson (dixson3). MIT License.

use std::path::Path;

use clap::{Parser, Subcommand};
use pim_app::store::GlobalArgs;
use pim_app::{OpenMode, app, appcmd, dag, init, node, ref_cmd};
use pim_embed::{OpenOpts, Pim, coerce_args};
use serde_json::{Value, json};

#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    global: GlobalArgs,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    Init(init::InitArgs),
    Node(node::NodeArgs),
    Edge(dag::EdgeArgs),
    Label(dag::LabelArgs),
    Comment(dag::CommentArgs),
    Ref(ref_cmd::RefArgs),
    App(app::AppArgs),
    Namespace(app::NamespaceArgs),
}

/// The CLI's result code for `argv` (`ok` or the error code).
fn cli(argv: &[&str], cwd: &Path) -> String {
    let parsed = Cli::try_parse_from(std::iter::once("pim").chain(argv.iter().copied()))
        .unwrap_or_else(|e| panic!("{argv:?}: {e}"));
    let (g, cwd) = (&parsed.global, cwd);
    let r = match &parsed.cmd {
        Cmd::Init(a) => init::run(a, g, cwd),
        Cmd::Node(a) => node::run(a, g, cwd),
        Cmd::Edge(a) => dag::run_edge(a, g, cwd),
        Cmd::Label(a) => dag::run_label(a, g, cwd),
        Cmd::Comment(a) => dag::run_comment(a, g, cwd),
        Cmd::Ref(a) => ref_cmd::run(a, g, cwd),
        Cmd::App(a) => app::run(a, g, cwd),
        Cmd::Namespace(a) => app::run_namespace(a, g, cwd),
    };
    code(r.map(|_| ()))
}

/// The CLI's result code for app command `name` (as `main` runs it).
fn cli_app(store: &str, ns: &str, name: &str, args: Value, cwd: &Path) -> String {
    let global = GlobalArgs {
        store: Some(store.into()),
        namespace: Some(ns.into()),
        ..Default::default()
    };
    let spec = appcmd::resolve_commands_typed(&global, cwd).unwrap();
    let cmd = spec.commands.iter().find(|c| c.name == name).unwrap();
    let args = coerce_args(args).unwrap();
    let r = pim_app::open(&global, cwd, appcmd::open_mode(cmd, &args))
        .and_then(|mut cx| appcmd::run(cmd, &args, None, &mut cx));
    code(r.map(|_| ()))
}

fn code<T>(r: pim_core::Result<T>) -> String {
    match r {
        Ok(_) => "ok".into(),
        Err(e) => e.code().to_string(),
    }
}

fn handle(store: &str, ns: &str, cwd: &Path) -> Pim {
    let opts = OpenOpts {
        cwd: Some(cwd.to_path_buf()),
        create: true,
        ..Default::default()
    };
    Pim::open(store, Some(ns), opts).unwrap()
}

/// A shared (reader) lock on the `edn:` store at `path`, held while the
/// returned store lives.
fn hold_reader(path: &Path) -> impl Sized {
    pim_app::edn::open(
        path,
        pim_core::ReplicaId::new("holder"),
        OpenMode::ReadOnly,
        std::time::Duration::from_secs(5),
        false,
    )
    .unwrap()
}

#[test]
fn edn_open_modes_match_the_cli() {
    // SAFETY: the only test in this binary; set before any store is opened.
    unsafe { std::env::set_var(pim_app::edn::LOCK_TIMEOUT_ENV, "300") };
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let path = cwd.join("s.edn");
    let store = format!("edn:{}", path.display());
    let s = store.as_str();

    // Setup, with no lock held: a generic namespace with one node and an
    // issue-bound namespace.
    let mut p = handle(s, "work", cwd);
    let id = p
        .verb(
            "node_create",
            json!({"kind": "task", "prop-str": ["title=a"]}),
        )
        .unwrap()
        .data["node"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let mut q = handle(s, "iss", cwd);
    q.init(cwd.to_str().unwrap(), "issue", Value::Null).unwrap();

    let held = hold_reader(&path);
    let g = ["--store", s, "--namespace", "work"];
    let with =
        |rest: &[&str]| -> Vec<String> { g.iter().chain(rest).map(|s| s.to_string()).collect() };
    let cases: Vec<(&str, Value, Vec<String>)> = vec![
        ("node_list", json!({}), with(&["node", "list"])),
        ("node_show", json!({"id": id}), with(&["node", "show", &id])),
        ("edge_list", json!({"id": id}), with(&["edge", "list", &id])),
        ("ref_list", json!({"node": id}), with(&["ref", "list", &id])),
        (
            "app_show",
            json!({"app": "issue"}),
            with(&["app", "show", "issue"]),
        ),
        ("namespace_list", Value::Null, with(&["namespace", "list"])),
        (
            "guard_show",
            json!({"id": id}),
            with(&["node", "guard", "show", &id]),
        ),
        (
            "node_create",
            json!({"kind": "task"}),
            with(&["node", "create", "--kind", "task"]),
        ),
        (
            "label_add",
            json!({"id": id, "label": "x"}),
            with(&["label", "add", &id, "x"]),
        ),
        (
            "comment",
            json!({"id": id, "text": "t"}),
            with(&["comment", &id, "t"]),
        ),
    ];
    let mut reads = 0;
    let mut writes = 0;
    for (verb, args, argv) in &cases {
        let embed = code(p.verb(verb, args.clone()));
        let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
        let by_cli = cli(&argv, cwd);
        assert_eq!(embed, by_cli, "{verb}: handle {embed}, CLI {by_cli}");
        match embed.as_str() {
            "ok" => reads += 1,
            "db_busy" => writes += 1,
            other => panic!("{verb}: unexpected {other}"),
        }
    }
    assert_eq!(
        (reads, writes),
        (7, 3),
        "the lock separates reads and writes"
    );

    // App commands: `ready` opens read-only, `create` for writing.
    for (name, args) in [("ready", json!({})), ("create", json!({"title": "t"}))] {
        let coerced = coerce_args(args.clone()).unwrap();
        let embed = code(q.run(name, &coerced, None));
        let cli = cli_app(s, "iss", name, args, cwd);
        assert_eq!(embed, cli, "app command {name}");
        assert_eq!(embed, if name == "ready" { "ok" } else { "db_busy" });
    }
    drop(held);

    // `init` opens in create mode, as `pim init` does: a store file that
    // is gone is created again, by the handle and by the CLI.
    let fresh = |name: &str| {
        let p = cwd.join(name);
        (format!("edn:{}", p.display()), p)
    };
    let (u1, p1) = fresh("h.edn");
    let mut h = handle(&u1, "work", cwd);
    std::fs::remove_file(&p1).unwrap();
    let embed = code(h.init(cwd.to_str().unwrap(), "issue", Value::Null));
    let (u2, p2) = fresh("c.edn");
    let by_cli = cli(
        &[
            "--store",
            &u2,
            "--namespace",
            "work",
            "--app",
            "issue",
            "init",
        ],
        cwd,
    );
    assert_eq!((embed.as_str(), by_cli.as_str()), ("ok", "ok"));
    assert!(p1.exists() && p2.exists());
    // A generic write on a store that is gone is `not_found` on both.
    std::fs::remove_file(&p1).unwrap();
    let embed = code(h.verb("node_create", json!({"kind": "task"})));
    let by_cli = cli(
        &[
            "--store",
            &u1,
            "--namespace",
            "work",
            "node",
            "create",
            "--kind",
            "task",
        ],
        cwd,
    );
    assert_eq!(
        (embed.as_str(), by_cli.as_str()),
        ("not_found", "not_found")
    );
}
