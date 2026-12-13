//! The store operations pim-embed adds for the CLI (`status`, `prime`,
//! `app import|export|list|unbind`, `namespace create|default`, `ref rm`)
//! return the `data` the `pim` executable prints under `--json` for the
//! same arguments, on stores prepared the same way: an `edn:` store, a
//! missing `edn:` store for the create-mode operations, and a temporary
//! `ladybug:` store with this `pim` as its owner for the operations whose
//! open mode creates a Ladybug store (`app import`, `namespace create`,
//! `namespace default`) and for `prime` (its store summary).
//!
//! Masking, per side (scripts/binding-parity.sh `normalize`, rules 2-4:
//! keys ending in `_at` -> `<ts>`, key `store` -> `<store>`, the side's temp
//! dir -> `<tmp>`), with rule 1 widened: every 64-hex string and every
//! UUID-shaped string is replaced by `<hex:N>` / `<uuid:N>` in order of
//! first appearance (node references appear under keys other than `id`
//! here: `node`, `binding`, ...; content hashes then map alike on both
//! sides). Keys `store_id`, `journal_id`, `command_id` -> `<identity>`.
//!
//! Copyright (c) 2026 James Dixson (dixson3). MIT License.

mod support;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use clap::{Parser, Subcommand};
use pim_embed::args::*;
use pim_embed::front::OwnerCommand;
use pim_embed::{Outcome, Pim, app_open_mode, namespace_open_mode};
use serde_json::{Map, Value, json};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Export this process's owner environment once, before any store opens,
/// to the same private directories the `pim` children get.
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

// ---- the CLI's argument structs -------------------------------------------

#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    global: GlobalArgs,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    App(AppArgs),
    Namespace(NamespaceArgs),
    Ref(RefArgs),
    Prime(PrimeArgs),
}

fn parse(argv: &[&str]) -> Cmd {
    Cli::try_parse_from(std::iter::once("pim").chain(argv.iter().copied()))
        .unwrap_or_else(|e| panic!("{argv:?}: {e}"))
        .cmd
}

// ---- the two sides ---------------------------------------------------------

/// `pim --json ARGS` in `cwd`: the envelope.
fn pim(cwd: &Path, args: &[String]) -> Value {
    let out = support::pim_command()
        .current_dir(cwd)
        .env("PIM_ACTOR", "tester")
        .env("PATH", "/nonexistent")
        .arg("--json")
        .args(args)
        .output()
        .unwrap();
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "pim {args:?}: {e}: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

/// The CLI's `--json` result as `{data}` or `{error: {code, message}}`.
fn cli(cwd: &Path, globals: &[String], argv: &[&str]) -> Value {
    let args: Vec<String> = globals
        .iter()
        .cloned()
        .chain(argv.iter().map(|s| s.to_string()))
        .collect();
    let env = pim(cwd, &args);
    if env["ok"] == true {
        json!({"data": env["data"]})
    } else {
        json!({"error": {"code": env["error"]["code"], "message": env["error"]["message"]}})
    }
}

fn embedded(r: pim_core::Result<Outcome>) -> Value {
    match r {
        Ok(o) => json!({"data": o.data}),
        Err(e) => json!({"error": {"code": e.code(), "message": e.to_string()}}),
    }
}

fn owner() -> OwnerCommand {
    OwnerCommand::new(env!("CARGO_BIN_EXE_pim"), &["owner", "serve"]).unwrap()
}

fn global(store: &str) -> GlobalArgs {
    GlobalArgs {
        store: Some(store.into()),
        namespace: Some("work".into()),
        actor: Some("tester".into()),
        owner: Some(owner()),
        ..Default::default()
    }
}

/// One operation through pim-embed the way a front end runs a command: a
/// handle opened from the global options in the operation's mode.
fn embed(store: &str, cwd: &Path, argv: &[&str]) -> Value {
    let g = global(store);
    embedded(match parse(argv) {
        Cmd::App(a) => {
            let create = app_open_mode(&a.command) == OpenMode::Create;
            Pim::open_global(g, cwd, create).and_then(|mut p| p.app(&a.command))
        }
        Cmd::Namespace(a) => {
            let create = namespace_open_mode(&a.command) == OpenMode::Create;
            Pim::open_global(g, cwd, create).and_then(|mut p| p.namespaces(&a.command))
        }
        Cmd::Ref(a) => Pim::open_global(g, cwd, false).and_then(|mut p| p.refs(&a.command)),
        Cmd::Prime(a) => pim_embed::prime(&a, &g, cwd, VERSION),
    })
}

// ---- masking ---------------------------------------------------------------

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_uuid(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.iter().map(|p| p.len()).eq([8, 4, 4, 4, 12])
        && parts
            .iter()
            .all(|p| p.bytes().all(|b| b.is_ascii_hexdigit()))
}

struct Masker {
    seen: Vec<String>,
    temps: Vec<String>,
}

impl Masker {
    fn new(tmp: &Path) -> Masker {
        let real = std::fs::canonicalize(tmp).unwrap_or_else(|_| tmp.to_path_buf());
        let mut temps = vec![tmp.display().to_string(), real.display().to_string()];
        temps.sort_by_key(|t| std::cmp::Reverse(t.len()));
        Masker {
            seen: Vec::new(),
            temps,
        }
    }

    fn token(&mut self, s: &str, tag: &str) -> Value {
        let n = match self.seen.iter().position(|x| x == s) {
            Some(n) => n,
            None => {
                self.seen.push(s.to_string());
                self.seen.len() - 1
            }
        };
        json!(format!("<{tag}:{}>", n + 1))
    }

    fn mask(&mut self, v: &Value, key: Option<&str>) -> Value {
        if let Some(k) = key {
            if k.ends_with("_at") || k == "at" {
                return json!("<ts>");
            }
            if k == "store" {
                return json!("<store>");
            }
            if matches!(k, "store_id" | "journal_id" | "command_id") {
                return json!("<identity>");
            }
        }
        match v {
            Value::Object(m) => Value::Object(
                m.iter()
                    .map(|(k, x)| (k.clone(), self.mask(x, Some(k))))
                    .collect::<Map<_, _>>(),
            ),
            Value::Array(a) => Value::Array(a.iter().map(|x| self.mask(x, None)).collect()),
            Value::String(s) if is_hex64(s) => self.token(s, "hex"),
            Value::String(s) if is_uuid(s) => self.token(s, "uuid"),
            Value::String(s) => {
                let mut s = s.clone();
                for t in &self.temps {
                    s = s.replace(t.as_str(), "<tmp>");
                }
                json!(s)
            }
            other => other.clone(),
        }
    }
}

/// Compare the two sides' streams step by step after masking.
fn compare(name: &str, cli: (&[Value], &Path), embed: (&[Value], &Path)) {
    let (mut a, mut b) = (Masker::new(cli.1), Masker::new(embed.1));
    assert_eq!(cli.0.len(), embed.0.len());
    for (i, (x, y)) in cli.0.iter().zip(embed.0).enumerate() {
        let outcome = x
            .get("error")
            .map_or("ok".to_string(), |e| e["code"].to_string());
        eprintln!("{name} step {i}: {outcome}");
        assert_eq!(a.mask(x, None), b.mask(y, None), "{name} step {i}");
    }
}

fn app_file(name: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps")
        .join(name)
        .canonicalize()
        .unwrap()
        .display()
        .to_string()
}

/// A side: a temp dir, its store locator, and the `--store` globals.
struct Side {
    dir: tempfile::TempDir,
    store: String,
}

impl Side {
    fn new(scheme: &str) -> Side {
        let dir = tempfile::Builder::new()
            .prefix("eso")
            .tempdir_in("/tmp")
            .unwrap();
        let store = match scheme {
            "edn" => format!("edn:{}", dir.path().join("s.edn").display()),
            _ => format!("ladybug:{}", dir.path().join("store").display()),
        };
        Side { dir, store }
    }
    fn path(&self) -> PathBuf {
        self.dir.path().canonicalize().unwrap()
    }
    fn globals(&self) -> Vec<String> {
        ["--store", &self.store, "--namespace", "work"]
            .iter()
            .map(|s| s.to_string())
            .collect()
    }
    /// The same preparation on both sides, through the CLI: `init --app
    /// issue`, one task with one url reference. Returns (node, ref).
    fn prepare(&self) -> (String, String) {
        let cwd = self.path();
        let ok = |argv: &[&str]| {
            let v = cli(&cwd, &self.globals(), argv);
            assert!(v.get("data").is_some(), "prepare {argv:?}: {v}");
            v["data"].clone()
        };
        ok(&["init", "--app", "issue"]);
        let node = ok(&["node", "create", "--kind", "task", "--prop-str", "title=a"])["node"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        ok(&[
            "ref",
            "add",
            &node,
            "--kind",
            "url",
            "--target",
            "https://example.org/a",
        ]);
        let r = ok(&["ref", "list", &node])["refs"][0]["id"]
            .as_str()
            .unwrap()
            .to_string();
        (node, r)
    }
    fn stop_owner(&self) {
        if self.store.starts_with("ladybug:") {
            support::stop_owner(&self.dir.path().join("store"));
        }
    }
}

// ---- tests -----------------------------------------------------------------

#[test]
fn status_matches_the_cli() {
    env();
    let dir = tempfile::tempdir().unwrap();
    let cli_json = pim(dir.path(), &["status".to_string()]);
    let out = pim_embed::status(VERSION);
    assert_eq!(out.data, cli_json["data"]);
    assert_eq!(out.receipt, None);
    // Without --json the CLI prints the human rendering.
    let text = support::pim_command()
        .current_dir(dir.path())
        .arg("status")
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&text.stdout).trim_end(), out.human);
}

#[test]
fn prime_before_any_store_matches_the_cli() {
    env();
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let cli_v = cli(a.path(), &[], &["prime"]);
    let g = GlobalArgs {
        actor: Some("tester".into()),
        ..Default::default()
    };
    let embed_v = embedded(pim_embed::prime(&PrimeArgs {}, &g, b.path(), VERSION));
    compare(
        "prime, no store",
        (&[cli_v], a.path()),
        (&[embed_v], b.path()),
    );
    assert!(!a.path().join(".pim").exists() && !b.path().join(".pim").exists());
}

/// The step list of `store_ops_match_the_cli_on_edn`, with the prepared
/// node and reference ids of the side.
fn steps(node: &str, r: &str) -> Vec<Vec<String>> {
    let guidance = app_file("guidance.app.edn");
    [
        vec!["prime"],
        vec!["app", "list"],
        vec!["app", "export", "issue"],
        vec!["app", "import", &guidance],
        vec!["app", "list"],
        vec!["app", "unbind", "work"],
        vec!["namespace", "create", "other"],
        vec!["namespace", "default", "other"],
        vec!["namespace", "default"],
        vec!["ref", "rm", node, r],
        vec!["ref", "rm", node, r],
        vec!["app", "export", "nope"],
    ]
    .into_iter()
    .map(|v| v.into_iter().map(str::to_string).collect())
    .collect()
}

fn run(side: &Side, ids: (String, String), embedded_side: bool) -> Vec<Value> {
    let cwd = side.path();
    steps(&ids.0, &ids.1)
        .iter()
        .map(|argv| {
            let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
            if embedded_side {
                embed(&side.store, &cwd, &argv)
            } else {
                cli(&cwd, &side.globals(), &argv)
            }
        })
        .collect()
}

#[test]
fn store_ops_match_the_cli_on_edn() {
    env();
    let (a, b) = (Side::new("edn"), Side::new("edn"));
    let (ia, ib) = (a.prepare(), b.prepare());
    let (va, vb) = (run(&a, ia, false), run(&b, ib, true));
    compare("edn", (&va, &a.path()), (&vb, &b.path()));
    // The steps did what they say (on the CLI side; the sides are equal).
    assert!(va[3]["data"].is_object(), "app import: {}", va[3]);
    assert!(va[9]["data"].is_object(), "ref rm: {}", va[9]);
    assert!(
        va[10]["error"].is_object(),
        "a second ref rm fails: {}",
        va[10]
    );
    assert!(
        va[11]["error"].is_object(),
        "export of an unknown app fails"
    );

    // `prime` lists the bound app's commands: the same names.
    let names = |v: &Value| -> Vec<String> {
        v["data"]["app_commands"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["name"].as_str().unwrap().to_string())
            .collect()
    };
    assert!(!names(&va[0]).is_empty(), "{}", va[0]);
    assert_eq!(names(&va[0]), names(&vb[0]));
}

#[test]
fn create_mode_ops_on_a_missing_edn_store_match_the_cli() {
    env();
    for argv in [
        vec![
            "app".to_string(),
            "import".into(),
            app_file("issue.app.edn"),
        ],
        vec!["namespace".into(), "create".into(), "work".into()],
        vec!["namespace".into(), "default".into(), "work".into()],
    ] {
        let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
        let (a, b) = (Side::new("edn"), Side::new("edn"));
        let va = cli(&a.path(), &a.globals(), &argv);
        let vb = embed(&b.store, &b.path(), &argv);
        compare(
            &format!("{argv:?}"),
            (std::slice::from_ref(&va), &a.path()),
            (&[vb], &b.path()),
        );
        assert!(va["data"].is_object(), "{argv:?} creates the store: {va}");
        assert!(a.path().join("s.edn").exists() && b.path().join("s.edn").exists());
    }
}

#[test]
fn create_mode_ops_and_prime_on_a_ladybug_store_match_the_cli() {
    env();
    let (a, b) = (Side::new("ladybug"), Side::new("ladybug"));
    let issue = app_file("issue.app.edn");
    let argvs: Vec<Vec<&str>> = vec![
        vec!["app", "import", &issue],
        vec!["namespace", "create", "work"],
        vec!["namespace", "default", "work"],
        vec!["app", "list"],
        vec!["prime"],
    ];
    let mut va = Vec::new();
    let mut vb = Vec::new();
    for argv in &argvs {
        va.push(cli(&a.path(), &a.globals(), argv));
        vb.push(embed(&b.store, &b.path(), argv));
    }
    a.stop_owner();
    b.stop_owner();
    compare("ladybug", (&va, &a.path()), (&vb, &b.path()));
    assert!(
        va[0]["data"].is_object(),
        "app import creates the store: {}",
        va[0]
    );
    assert!(a.path().join("store").exists() && b.path().join("store").exists());
}
