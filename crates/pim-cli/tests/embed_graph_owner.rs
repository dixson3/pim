//! `pim_embed::{graph_export, graph_import, graph_fork}` and
//! `pim_embed::owner::owner` against the `pim` executable.
//!
//! Graph (on `edn:` stores; `ladybug-memory:` serves no graph export):
//! the data equals the CLI's `--json` data after masking exactly the
//! fields that differ between two stores and two files: `file`, `store`,
//! `head`, `journal_id`, `store_id`, `source_store_id` ([`GRAPH_MASKED`]).
//! An export from pim-embed imports through the CLI and the reverse, with
//! equal node and edge content, and a second export to an existing file is
//! refused as the CLI refuses it.
//!
//! Owner (on temporary `ladybug:` store directories, this `pim` as the
//! owner): `init`, `status`, `start`, `stop` give the CLI's envelope and
//! exit code after masking the owner's process facts ([`OWNER_MASKED`]);
//! `locate` and `identity` likewise.
//!
//! Copyright (c) 2026 James Dixson (dixson3). MIT License.

mod support;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use clap::Parser;
use pim_embed::args::GlobalArgs;
use pim_embed::owner::{OwnerCmd, OwnerCommand, owner};
use serde_json::{Map, Value, json};

/// The graph fields that differ between two stores and two files.
const GRAPH_MASKED: &[&str] = &[
    "file",
    "store",
    "head",
    "journal_id",
    "store_id",
    "source_store_id",
];

/// The owner fields that differ between two owner processes and two store
/// directories (process ids and generations, resident memory, socket and
/// directory paths, start times and uptimes, store identity claims).
const OWNER_MASKED: &[&str] = &[
    "pid",
    "canonical",
    "generation",
    "max_rss_bytes",
    "socket",
    "store",
    "store_dir",
    "store_uuid",
    "started_at",
    "started_at_ms",
    "uptime_ms",
    "runtime_dir",
    "state_dir",
    "log",
    "lock",
    "path",
    "git_common_dir",
    "git_dir",
    "worktree",
];

fn env() {
    static DONE: OnceLock<()> = OnceLock::new();
    DONE.get_or_init(|| {
        let root = support::owner_root();
        // SAFETY: every test calls this first; the OnceLock serializes it
        // before any thread reads the environment.
        unsafe {
            std::env::set_var("PIM_OWNER_RUNTIME_DIR", root.join("rt"));
            std::env::set_var("PIM_OWNER_STATE_DIR", root.join("st"));
            std::env::set_var("PIM_OWNER_IDLE_TIMEOUT_MS", support::OWNER_IDLE_MS);
        }
    });
}

/// `pim --json ARGS` in `cwd`: (envelope, exit code).
fn pim(cwd: &Path, args: &[&str]) -> (Value, i32) {
    let out = support::pim_command()
        .current_dir(cwd)
        .env("PIM_ACTOR", "tester")
        .env("PATH", "/nonexistent")
        .arg("--json")
        .args(args)
        .output()
        .unwrap();
    let v = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "pim {args:?}: {e}: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    });
    (v, out.status.code().unwrap_or(-1))
}

fn ok(cwd: &Path, args: &[&str]) -> Value {
    let (v, code) = pim(cwd, args);
    assert_eq!(
        (v["ok"].clone(), code),
        (json!(true), 0),
        "pim {args:?}: {v}"
    );
    v["data"].clone()
}

/// Replace the values of `keys` (anywhere) by `"<masked>"`.
fn mask(v: &Value, keys: &[&str]) -> Value {
    match v {
        Value::Object(m) => Value::Object(
            m.iter()
                .map(|(k, x)| {
                    let x = if keys.contains(&k.as_str()) {
                        json!("<masked>")
                    } else {
                        mask(x, keys)
                    };
                    (k.clone(), x)
                })
                .collect::<Map<_, _>>(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(|x| mask(x, keys)).collect()),
        other => other.clone(),
    }
}

fn tmp() -> (tempfile::TempDir, PathBuf) {
    let d = tempfile::Builder::new()
        .prefix("ego")
        .tempdir_in("/tmp")
        .unwrap();
    let p = d.path().canonicalize().unwrap();
    (d, p)
}

/// The global options `g` followed by `rest`.
fn join<'a>(g: &[&'a str], rest: &[&'a str]) -> Vec<&'a str> {
    g.iter().chain(rest).copied().collect()
}

fn edn(dir: &Path, name: &str) -> String {
    format!("edn:{}", dir.join(name).display())
}

fn global(store: &str) -> GlobalArgs {
    GlobalArgs {
        store: Some(store.into()),
        namespace: Some("work".into()),
        actor: Some("tester".into()),
        ..Default::default()
    }
}

/// The same source store on each side: namespace `work` (generic), two
/// tasks and an edge, through the CLI.
fn source(dir: &Path) -> String {
    let store = edn(dir, "src.edn");
    let g = ["--store", store.as_str(), "--namespace", "work"];
    ok(dir, &join(&g, &["namespace", "create", "work"]));
    let a = ok(
        dir,
        &join(
            &g,
            &["node", "create", "--kind", "task", "--prop-str", "title=a"],
        ),
    )["node"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let b = ok(
        dir,
        &join(
            &g,
            &["node", "create", "--kind", "task", "--prop-str", "title=b"],
        ),
    )["node"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    ok(dir, &join(&g, &["edge", "add", &a, &b, "--type", "needs"]));
    store
}

/// Node and edge content of `store` (through the CLI): the node list and
/// each node's outgoing edges, without the `store` field.
fn content(dir: &Path, store: &str) -> Value {
    let g = ["--store", store, "--namespace", "work"];
    let nodes = ok(dir, &join(&g, &["node", "list"]));
    let edges: Vec<Value> = nodes["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| {
            let id = n["id"].as_str().unwrap();
            mask(&ok(dir, &join(&g, &["edge", "list", id])), &["store"])
        })
        .collect();
    json!({"nodes": mask(&nodes, &["store"]), "edges": edges})
}

fn data(r: pim_core::Result<pim_embed::Outcome>) -> Value {
    let out = r.unwrap();
    assert_eq!(out.receipt, None, "edn: stores issue no receipt");
    out.data
}

#[test]
fn graph_export_import_and_fork_match_the_cli() {
    env();
    let (_a, a) = tmp(); // CLI side
    let (_b, b) = tmp(); // pim-embed side
    let (sa, sb) = (source(&a), source(&b));

    // Export.
    let (cli_env, _) = pim(&a, &["--store", &sa, "graph", "export", "file:out.edn"]);
    assert!(cli_env.get("command").is_none(), "no receipt on edn:");
    let embed = data(pim_embed::graph_export(&global(&sb), &b, "file:out.edn"));
    assert_eq!(
        mask(&embed, GRAPH_MASKED),
        mask(&cli_env["data"], GRAPH_MASKED)
    );
    assert!(b.join("out.edn").exists());

    // A second export to an existing file is refused as the CLI refuses it
    // (the same existing file on both sides, so the message is equal).
    let taken = a.join("out.edn");
    let taken_dsn = format!("file:{}", taken.display());
    let (cli_err, code) = pim(&a, &["--store", &sa, "graph", "export", &taken_dsn]);
    let e = pim_embed::graph_export(&global(&sb), &b, &taken_dsn).unwrap_err();
    assert_eq!(
        (json!(e.code()), json!(e.to_string())),
        (
            cli_err["error"]["code"].clone(),
            cli_err["error"]["message"].clone()
        )
    );
    assert_eq!(e.code(), "conflict");
    assert_eq!(code, pim_embed::front::error_envelope(&e).exit_code());

    // The pim-embed export imports through the CLI, the CLI export through
    // pim-embed: each restored store has its source's node and edge content.
    let (ia, ib) = (edn(&a, "imported.edn"), edn(&b, "imported.edn"));
    let b_out = format!("file:{}", b.join("out.edn").display());
    let a_out = format!("file:{}", a.join("out.edn").display());
    let cli_import = ok(&a, &["--store", &ia, "graph", "import", &b_out]);
    let embed_import = data(pim_embed::graph_import(&global(&ib), &b, &a_out));
    assert_eq!(
        mask(&embed_import, GRAPH_MASKED),
        mask(&cli_import, GRAPH_MASKED)
    );
    assert_eq!(
        content(&a, &ia),
        content(&b, &sb),
        "CLI import of the pim-embed export"
    );
    assert_eq!(
        content(&b, &ib),
        content(&a, &sa),
        "pim-embed import of the CLI export"
    );
    assert_eq!(embed_import["forked"], false);

    // Fork: the same content under a fresh identity.
    let (fa, fb) = (edn(&a, "forked.edn"), edn(&b, "forked.edn"));
    let cli_fork = ok(
        &a,
        &["--store", &fa, "graph", "import", "--fork", "file:out.edn"],
    );
    let embed_fork = data(pim_embed::graph_fork(&global(&fb), &b, "file:out.edn"));
    assert_eq!(
        mask(&embed_fork, GRAPH_MASKED),
        mask(&cli_fork, GRAPH_MASKED)
    );
    assert_eq!(embed_fork["forked"], true);
    assert_ne!(embed_fork["store_id"], embed_fork["source_store_id"]);
    assert_eq!(content(&b, &fb), content(&b, &sb));

    // A DSN that is not `file:` is the CLI's `invalid_args`.
    let (cli_bad, _) = pim(&a, &["--store", &sa, "graph", "export", "out.edn"]);
    let e = pim_embed::graph_export(&global(&sb), &b, "out.edn").unwrap_err();
    assert_eq!(json!(e.code()), cli_bad["error"]["code"]);
    assert_eq!(json!(e.to_string()), cli_bad["error"]["message"]);
}

#[derive(Parser)]
struct OwnerCli {
    #[command(subcommand)]
    cmd: OwnerCmd,
}

fn owner_cmd(argv: &[&str]) -> OwnerCmd {
    OwnerCli::try_parse_from(std::iter::once("owner").chain(argv.iter().copied()))
        .unwrap_or_else(|e| panic!("{argv:?}: {e}"))
        .cmd
}

/// The CLI's `pim owner ...` and pim-embed's `owner` for the same
/// arguments: (envelope, exit code) each, masked.
fn owner_pair(argv_cli: &[&str], argv_embed: &[&str], cwd: &Path) -> (Value, Value) {
    let args: Vec<&str> = ["owner"].iter().chain(argv_cli).copied().collect();
    let (cli, code) = pim(cwd, &args);
    let exe = OwnerCommand::new(env!("CARGO_BIN_EXE_pim"), &["owner", "serve"]).unwrap();
    let out = owner(&owner_cmd(argv_embed), &exe);
    let embed: Value = serde_json::from_str(&out.envelope.to_json()).unwrap();
    assert!(!out.always_json);
    (
        json!({"envelope": mask(&cli, OWNER_MASKED), "exit": code}),
        json!({"envelope": mask(&embed, OWNER_MASKED), "exit": out.exit_code}),
    )
}

#[test]
fn the_owner_lifecycle_matches_the_cli() {
    env();
    let (_d, d) = tmp();
    let (sa, sb) = (d.join("a"), d.join("b"));
    let (sa, sb) = (sa.to_str().unwrap(), sb.to_str().unwrap());
    let steps: &[&[&str]] = &[
        &["init"],
        &["status"],
        &["start"],
        &["status"],
        &["stop"],
        &["status"],
        &["init"],
    ];
    let mut successes = 0;
    for step in steps {
        let with = |s: &str| -> Vec<String> {
            step.iter()
                .map(|x| x.to_string())
                .chain(["--store-dir".to_string(), s.to_string()])
                .collect()
        };
        let (ca, cb) = (with(sa), with(sb));
        let ca: Vec<&str> = ca.iter().map(String::as_str).collect();
        let cb: Vec<&str> = cb.iter().map(String::as_str).collect();
        let (cli, embed) = owner_pair(&ca, &cb, &d);
        // Refusal messages name the side's store directory.
        let unpath = |v: &Value, dir: &str| -> Value {
            serde_json::from_str(&v.to_string().replace(dir, "<store-dir>")).unwrap()
        };
        let (cli, embed) = (unpath(&cli, sa), unpath(&embed, sb));
        assert_eq!(embed, cli, "owner {step:?}");
        if cli["envelope"]["ok"] == true {
            successes += 1;
        }
    }
    // init, the statuses, start and stop succeed; the second init of an
    // existing store is refused.
    assert_eq!(successes, 6, "the lifecycle ran");
    for s in [sa, sb] {
        support::stop_owner(Path::new(s));
    }
}

#[test]
fn owner_locate_and_identity_match_the_cli() {
    env();
    let (_d, d) = tmp();
    let s = d.join("lb");
    let s = s.to_str().unwrap();
    let (cli, embed) = owner_pair(
        &["locate", "--store-dir", s],
        &["locate", "--store-dir", s],
        &d,
    );
    assert_eq!(embed, cli);
    // Identity: the engine and protocol the linked owner code reports; the
    // same in the `pim` executable and in this test binary.
    let (cli, embed) = owner_pair(&["identity"], &["identity"], &d);
    assert_eq!(embed, cli);
    assert_eq!(cli["envelope"]["ok"], true);
}
