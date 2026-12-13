//! Each operation family has one typed entry (the argument struct the CLI
//! parses) and a JSON entry (what the bindings call) that decodes into the
//! same struct and calls it. Per family, the typed entry runs on one fresh
//! `edn:` store and the JSON entry on another, both prepared the same way,
//! and the two result streams are equal after masking.
//!
//! Masking (the rules of scripts/binding-parity.sh `normalize`, applied per
//! side): (1) every 64-hex string that is the value of an `id` key anywhere
//! in the stream is replaced everywhere by `<id:N>`, N = order of first
//! appearance; (2) keys ending in `_at` -> `<ts>`; (3) key `store` ->
//! `<store>`; (4) the side's temp dir inside any string -> `<tmp>`. Added
//! here: (5) the comment timestamp key `at` -> `<ts>`; (6) keys `store_id`, `journal_id`,
//! `command_id` -> `<identity>`. Errors compare as `{code, message}`.
//!
//! Copyright (c) 2026 James Dixson (dixson3). MIT License.

use std::collections::BTreeMap;
use std::path::Path;

use clap::{Parser, Subcommand};
use pim_embed::args::*;
use pim_embed::{DocOpts, InitCommit, OpenOpts, Outcome, Pim, coerce_args};
use serde_json::{Map, Value, json};

const F01: &str = "../pim-document/tests/fixtures/valid/issue-plan.edn";

// ---- the CLI's argument structs, parsed with clap --------------------------

#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    global: GlobalArgs,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    Node(NodeArgs),
    Edge(EdgeArgs),
    Label(LabelArgs),
    Comment(CommentArgs),
    Ref(RefArgs),
    App(AppArgs),
    Namespace(NamespaceArgs),
    #[command(subcommand)]
    Graph(GraphCmd),
    Init(InitArgs),
    Compress(CompressArgs),
    Doc(DocArgs),
    Capabilities(CapabilitiesArgs),
}

#[derive(Subcommand)]
enum GraphCmd {
    Mount(MountArgs),
    Mounts(MountsArgs),
}

fn parse(argv: &[&str]) -> Cli {
    Cli::try_parse_from(std::iter::once("pim").chain(argv.iter().copied()))
        .unwrap_or_else(|e| panic!("{argv:?}: {e}"))
}

macro_rules! typed {
    ($argv:expr, $pat:pat => $out:expr) => {
        match parse($argv).cmd {
            $pat => $out,
            _ => unreachable!(),
        }
    };
}

fn node(argv: &[&str]) -> NodeCommand {
    typed!(&[&["node"], argv].concat(), Cmd::Node(a) => a.command)
}
fn edge(argv: &[&str]) -> EdgeCommand {
    typed!(&[&["edge"], argv].concat(), Cmd::Edge(a) => a.command)
}
fn label(argv: &[&str]) -> LabelCommand {
    typed!(&[&["label"], argv].concat(), Cmd::Label(a) => a.command)
}
fn comment(argv: &[&str]) -> CommentArgs {
    typed!(&[&["comment"], argv].concat(), Cmd::Comment(a) => a)
}
fn refs(argv: &[&str]) -> RefCommand {
    typed!(&[&["ref"], argv].concat(), Cmd::Ref(a) => a.command)
}
fn app(argv: &[&str]) -> AppCommand {
    typed!(&[&["app"], argv].concat(), Cmd::App(a) => a.command)
}
fn namespace(argv: &[&str]) -> NamespaceCommand {
    typed!(&[&["namespace"], argv].concat(), Cmd::Namespace(a) => a.command)
}

// ---- sides and masking ------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Via {
    Typed,
    Json,
}

struct Side {
    dir: tempfile::TempDir,
    pim: Pim,
    /// Node ids the preparation created, in order.
    ids: Vec<String>,
}

impl Side {
    fn path(&self) -> &Path {
        self.dir.path()
    }
}

/// A fresh `edn:` store on namespace `work` with `nodes` task nodes made
/// through the JSON entry, then `init --app issue` when `issue` is set.
fn fresh(nodes: usize, issue: bool) -> Side {
    let dir = tempfile::tempdir().unwrap();
    let store = format!("edn:{}", dir.path().join("s.edn").display());
    let mut pim = Pim::open(
        &store,
        Some("work"),
        OpenOpts {
            actor: Some("tester".into()),
            cwd: Some(dir.path().to_path_buf()),
            create: true,
            ..Default::default()
        },
    )
    .unwrap();
    if issue {
        pim.init(dir.path().to_str().unwrap(), "issue", Value::Null)
            .unwrap();
    }
    let ids = (0..nodes)
        .map(|i| {
            let kind = "task";
            pim.verb(
                "node_create",
                json!({"kind": kind, "prop-str": [format!("title=n{i}")]}),
            )
            .unwrap()
            .data["node"]["id"]
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
    Side { dir, pim, ids }
}

fn record(r: pim_core::Result<Outcome>) -> Value {
    match r {
        Ok(o) => json!({"data": o.data, "receipt": o.receipt}),
        Err(e) => json!({"error": {"code": e.code(), "message": e.to_string()}}),
    }
}

fn collect(v: &Value, ids: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                if k == "id"
                    && let Some(s) = x.as_str()
                    && s.len() == 64
                    && s.bytes().all(|b| b.is_ascii_hexdigit())
                    && !ids.iter().any(|i| i == s)
                {
                    ids.push(s.to_string());
                }
                collect(x, ids);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| collect(x, ids)),
        _ => {}
    }
}

fn mask_value(v: &Value, key: Option<&str>, ids: &[String], tmp: &[String]) -> Value {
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
                .map(|(k, x)| (k.clone(), mask_value(x, Some(k), ids, tmp)))
                .collect::<Map<_, _>>(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(|x| mask_value(x, None, ids, tmp)).collect()),
        Value::String(s) => {
            if let Some(n) = ids.iter().position(|i| i == s) {
                return json!(format!("<id:{}>", n + 1));
            }
            let mut s = s.clone();
            for t in tmp {
                s = s.replace(t.as_str(), "<tmp>");
            }
            json!(s)
        }
        other => other.clone(),
    }
}

/// Mask one side's stream (`tmp` = its temp dir).
fn mask(stream: &[Value], tmp: &Path) -> Vec<Value> {
    let mut ids = Vec::new();
    stream.iter().for_each(|v| collect(v, &mut ids));
    let real = std::fs::canonicalize(tmp).unwrap_or_else(|_| tmp.to_path_buf());
    let mut temps = vec![tmp.display().to_string(), real.display().to_string()];
    temps.sort_by_key(|t| std::cmp::Reverse(t.len()));
    stream
        .iter()
        .map(|v| mask_value(v, None, &ids, &temps))
        .collect()
}

type Step = fn(&mut Side, Via) -> pim_core::Result<Outcome>;

/// Run `steps` typed on one fresh store and as JSON on another; compare.
fn family(name: &str, nodes: usize, issue: bool, steps: &[Step]) {
    let run = |via: Via| {
        let mut side = fresh(nodes, issue);
        let stream: Vec<Value> = steps.iter().map(|s| record(s(&mut side, via))).collect();
        mask(&stream, side.path())
    };
    let (typed, json) = (run(Via::Typed), run(Via::Json));
    assert_eq!(typed.len(), json.len());
    for (i, (t, j)) in typed.iter().zip(&json).enumerate() {
        assert_eq!(t, j, "{name} step {i}");
    }
    let ok = typed.iter().filter(|v| v.get("data").is_some()).count();
    assert!(ok > 0, "{name}: no step succeeded: {typed:?}");
}

// ---- families -------------------------------------------------------------

#[test]
fn node_family() {
    family(
        "node",
        1,
        false,
        &[
            |s, v| match v {
                Via::Typed => s.pim.node(&node(&[
                    "create",
                    "--kind",
                    "task",
                    "--prop-str",
                    "title=x",
                    "--label",
                    "l",
                ])),
                Via::Json => s.pim.verb(
                    "node_create",
                    json!({"kind": "task", "prop-str": ["title=x"], "label": ["l"]}),
                ),
            },
            |s, v| {
                let id = s.ids[0].clone();
                match v {
                    Via::Typed => s.pim.node(&node(&["show", &id])),
                    Via::Json => s.pim.verb("node_show", json!({"id": id})),
                }
            },
            |s, v| {
                let id = s.ids[0].clone();
                match v {
                    Via::Typed => s.pim.node(&node(&["update", &id, "--set-str", "title=y"])),
                    Via::Json => s
                        .pim
                        .verb("node_update", json!({"id": id, "set-str": ["title=y"]})),
                }
            },
            |s, v| {
                let id = s.ids[0].clone();
                match v {
                    Via::Typed => s.pim.node(&node(&["close", &id, "--reason", "done"])),
                    Via::Json => s
                        .pim
                        .verb("node_close", json!({"id": id, "reason": "done"})),
                }
            },
            |s, v| {
                let id = s.ids[0].clone();
                match v {
                    Via::Typed => s.pim.node(&node(&["reopen", &id])),
                    Via::Json => s.pim.verb("node_reopen", json!({"id": id})),
                }
            },
            |s, v| match v {
                Via::Typed => s.pim.node(&node(&["list", "--kind", "task"])),
                Via::Json => s.pim.verb("node_list", json!({"kind": "task"})),
            },
            |s, v| {
                let id = s.ids[0].clone();
                match v {
                    Via::Typed => s.pim.node(&node(&["rm", &id])),
                    Via::Json => s.pim.verb("node_rm", json!({"id": id})),
                }
            },
            |s, v| {
                let id = s.ids[0].clone();
                match v {
                    Via::Typed => s.pim.node(&node(&["rm", &id, "--yes"])),
                    Via::Json => s.pim.verb("node_rm", json!({"id": id, "yes": true})),
                }
            },
        ],
    );
}

#[test]
fn edge_family() {
    family(
        "edge",
        2,
        false,
        &[
            |s, v| {
                let (a, b) = (s.ids[0].clone(), s.ids[1].clone());
                match v {
                    Via::Typed => s.pim.edge(&edge(&["add", &a, &b, "--type", "needs"])),
                    Via::Json => s
                        .pim
                        .verb("edge_add", json!({"from": a, "to": b, "type": "needs"})),
                }
            },
            |s, v| {
                let a = s.ids[0].clone();
                match v {
                    Via::Typed => s.pim.edge(&edge(&["list", &a])),
                    Via::Json => s.pim.verb("edge_list", json!({"id": a})),
                }
            },
            |s, v| {
                let b = s.ids[1].clone();
                match v {
                    Via::Typed => s.pim.edge(&edge(&["list", &b, "--incoming"])),
                    Via::Json => s.pim.verb("edge_list", json!({"id": b, "incoming": true})),
                }
            },
            |s, v| {
                let a = s.ids[0].clone();
                let listed = s.pim.verb("edge_list", json!({"id": a})).unwrap().data;
                let e = listed["edges"][0]["id"]
                    .as_str()
                    .unwrap_or("none")
                    .to_string();
                match v {
                    Via::Typed => s.pim.edge(&edge(&["rm", &a, &e])),
                    Via::Json => s.pim.verb("edge_rm", json!({"from": a, "edge": e})),
                }
            },
        ],
    );
}

#[test]
fn label_family() {
    family(
        "label",
        1,
        false,
        &[
            |s, v| {
                let id = s.ids[0].clone();
                match v {
                    Via::Typed => s.pim.label(&label(&["add", &id, "x"])),
                    Via::Json => s.pim.verb("label_add", json!({"id": id, "label": "x"})),
                }
            },
            |s, v| {
                let id = s.ids[0].clone();
                match v {
                    Via::Typed => s.pim.label(&label(&["rm", &id, "x"])),
                    Via::Json => s.pim.verb("label_rm", json!({"id": id, "label": "x"})),
                }
            },
            |s, v| {
                let id = s.ids[0].clone();
                match v {
                    Via::Typed => s.pim.label(&label(&["rm", &id, "absent"])),
                    Via::Json => s.pim.verb("label_rm", json!({"id": id, "label": "absent"})),
                }
            },
        ],
    );
}

#[test]
fn comment_family() {
    family(
        "comment",
        1,
        false,
        &[
            |s, v| {
                let id = s.ids[0].clone();
                match v {
                    Via::Typed => s.pim.comment(&comment(&[&id, "hello", "--by", "ann"])),
                    Via::Json => s
                        .pim
                        .verb("comment", json!({"id": id, "text": "hello", "by": "ann"})),
                }
            },
            |s, v| match v {
                Via::Typed => s.pim.comment(&comment(&["missing", "x"])),
                Via::Json => s.pim.verb("comment", json!({"id": "missing", "text": "x"})),
            },
        ],
    );
}

#[test]
fn ref_family() {
    family(
        "ref",
        1,
        false,
        &[
            |s, v| {
                let id = s.ids[0].clone();
                match v {
                    Via::Typed => s.pim.refs(&refs(&[
                        "add",
                        &id,
                        "--kind",
                        "url",
                        "--target",
                        "https://example.org/a",
                    ])),
                    Via::Json => s.pim.verb(
                        "ref_add",
                        json!({"node": id, "kind": "url", "target": "https://example.org/a"}),
                    ),
                }
            },
            |s, v| {
                let id = s.ids[0].clone();
                match v {
                    Via::Typed => s.pim.refs(&refs(&["list", &id])),
                    Via::Json => s.pim.verb("ref_list", json!({"node": id})),
                }
            },
        ],
    );
}

#[test]
fn app_family() {
    family(
        "app",
        0,
        true,
        &[
            |s, v| match v {
                Via::Typed => s.pim.app(&app(&["show", "issue"])),
                Via::Json => s.pim.verb("app_show", json!({"app": "issue"})),
            },
            |s, v| match v {
                Via::Typed => s.pim.app(&app(&["bind", "other", "issue"])),
                Via::Json => s
                    .pim
                    .verb("app_bind", json!({"ns": "other", "app": "issue"})),
            },
            |s, v| match v {
                Via::Typed => s.pim.app(&app(&["show", "nope"])),
                Via::Json => s.pim.verb("app_show", json!({"app": "nope"})),
            },
        ],
    );
}

#[test]
fn namespace_family() {
    family(
        "namespace",
        0,
        true,
        &[|s, v| match v {
            Via::Typed => s.pim.namespaces(&namespace(&["list"])),
            Via::Json => s.pim.verb("namespace_list", Value::Null),
        }],
    );
}

fn fixture(rel: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(rel)
        .display()
        .to_string()
}

#[test]
fn graph_mount_family() {
    family(
        "graph mount",
        0,
        false,
        &[
            |s, v| {
                let f = fixture(F01);
                match v {
                    Via::Typed => typed!(&["graph", "mount", &f, "--as", "plan"],
                        Cmd::Graph(GraphCmd::Mount(a)) => s.pim.mount(&a)),
                    Via::Json => s.pim.verb("graph_mount", json!({"file": f, "as": "plan"})),
                }
            },
            |s, v| match v {
                Via::Typed => typed!(&["graph", "mounts"],
                    Cmd::Graph(GraphCmd::Mounts(a)) => s.pim.mounts(&a)),
                Via::Json => s.pim.verb("graph_mounts", json!({})),
            },
        ],
    );
}

#[test]
fn guard_family() {
    family(
        "guard",
        1,
        false,
        &[
            |s, v| {
                let id = s.ids[0].clone();
                match v {
                    Via::Typed => s.pim.node(&node(&["guard", "enable", &id])),
                    Via::Json => s.pim.verb("guard_enable", json!({"id": id})),
                }
            },
            |s, v| {
                let id = s.ids[0].clone();
                match v {
                    Via::Typed => s.pim.node(&node(&["guard", "seal", &id, "--none"])),
                    Via::Json => s.pim.verb("guard_seal", json!({"id": id, "none": true})),
                }
            },
            |s, v| {
                let id = s.ids[0].clone();
                match v {
                    Via::Typed => s.pim.node(&node(&["guard", "show", &id])),
                    Via::Json => s.pim.verb("guard_show", json!({"id": id})),
                }
            },
        ],
    );
}

#[test]
fn init_family() {
    family(
        "init",
        0,
        false,
        &[
            |s, v| {
                let dir = s.path().to_path_buf();
                match v {
                    Via::Typed => typed!(&["init"], Cmd::Init(a) =>
                        s.pim.init_with(&dir, Some("issue"), &a, InitCommit::OneCommand)),
                    Via::Json => s.pim.init(dir.to_str().unwrap(), "issue", json!({})),
                }
            },
            |s, v| {
                let dir = s.path().to_path_buf();
                match v {
                    Via::Typed => typed!(&["init", "--force"], Cmd::Init(a) =>
                        s.pim.init_with(&dir, Some("guidance"), &a, InitCommit::OneCommand)),
                    Via::Json => {
                        s.pim
                            .init(dir.to_str().unwrap(), "guidance", json!({"force": true}))
                    }
                }
            },
            |s, v| {
                let dir = s.path().to_path_buf();
                match v {
                    Via::Typed => typed!(&["init"], Cmd::Init(a) =>
                        s.pim.init_with(&dir, Some("file:missing.edn"), &a, InitCommit::OneCommand)),
                    Via::Json => s
                        .pim
                        .init(dir.to_str().unwrap(), "file:missing.edn", json!({})),
                }
            },
        ],
    );
}

#[test]
fn batch_family() {
    family(
        "batch",
        1,
        false,
        &[
            |s, v| {
                let id = s.ids[0].clone();
                let ops = json!([
                    {"verb": "node_create", "args": {"kind": "task"}},
                    {"verb": "label_add", "args": {"id": id, "label": "b"}},
                    {"verb": "comment", "args": {"id": id, "text": "c"}, "by": "ann"},
                ]);
                match v {
                    Via::Typed => s.pim.batch_ops(&parse_ops(&ops.to_string()).unwrap()),
                    Via::Json => s.pim.batch(ops),
                }
            },
            |s, v| {
                let ops = json!([{"verb": "node_frob"}]);
                match v {
                    Via::Typed => s.pim.batch_ops(&parse_ops(&ops.to_string()).unwrap()),
                    Via::Json => s.pim.batch(ops),
                }
            },
        ],
    );
}

#[test]
fn compress_family() {
    family(
        "compress",
        2,
        false,
        &[
            |s, v| match v {
                Via::Typed => typed!(&["compress"], Cmd::Compress(a) => s.pim.compress_with(a)),
                Via::Json => s.pim.compress(json!({})),
            },
            |s, v| match v {
                Via::Typed => typed!(&["compress", "--log", "sidecar"],
                    Cmd::Compress(a) => s.pim.compress_with(a)),
                Via::Json => s.pim.compress(json!({"log": "sidecar"})),
            },
            |s, _| s.pim.verb("node_list", json!({})),
        ],
    );
}

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn app_command_family() {
    family(
        "app command",
        1,
        true,
        &[
            |s, v| match v {
                Via::Typed => s.pim.run("create", &map(&[("title", "t")]), None),
                Via::Json => {
                    let a = coerce_args(json!({"title": "t"})).unwrap();
                    s.pim.run("create", &a, None)
                }
            },
            |s, v| {
                let id = s.ids[0].clone();
                match v {
                    Via::Typed => s.pim.run("claim", &map(&[("id", &id)]), Some("alice")),
                    Via::Json => {
                        let a = coerce_args(json!({"id": id})).unwrap();
                        s.pim.run("claim", &a, Some("alice"))
                    }
                }
            },
            |s, v| match v {
                Via::Typed => s.pim.run("ready", &map(&[("explain", "true")]), None),
                Via::Json => {
                    let a = coerce_args(json!({"explain": true})).unwrap();
                    s.pim.run("ready", &a, None)
                }
            },
            |s, v| match v {
                Via::Typed => s.pim.run("frob", &map(&[]), None),
                Via::Json => s.pim.run("frob", &coerce_args(Value::Null).unwrap(), None),
            },
        ],
    );
}

#[test]
fn builtin_family() {
    family(
        "builtin",
        1,
        true,
        &[
            |s, v| match v {
                Via::Typed => s.pim.builtin("readiness", &map(&[("explain", "true")])),
                Via::Json => {
                    let a = coerce_args(json!({"explain": true})).unwrap();
                    s.pim.builtin("readiness", &a)
                }
            },
            |s, v| match v {
                Via::Typed => s.pim.builtin("frobnicate", &map(&[])),
                Via::Json => s
                    .pim
                    .builtin("frobnicate", &coerce_args(Value::Null).unwrap()),
            },
        ],
    );
}

#[test]
fn doc_family() {
    let run = |via: Via| -> Vec<Value> {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("run.edn");
        let out = out.to_str().unwrap();
        let f = fixture(F01);
        let mut stream = Vec::new();
        let opts = || DocOpts {
            actor: Some("tester".into()),
            replica: Some("r1".into()),
            cwd: Some(dir.path().to_path_buf()),
        };
        let mut step = |argv: Vec<&str>, op: &str, args: Value| {
            let v = match via {
                Via::Typed => {
                    let Cli { mut global, cmd } =
                        parse(&[&["--replica", "r1", "doc"], &argv[..]].concat());
                    global.actor = Some("tester".into());
                    let Cmd::Doc(a) = cmd else { unreachable!() };
                    match pim_embed::doc_run(&a, &global, dir.path()) {
                        Ok(o) => json!({"data": o.data, "receipt": o.receipt}),
                        Err(e) => {
                            let env: Value = serde_json::from_str(
                                &pim_app::document::surface::error_envelope(&e).to_json(),
                            )
                            .unwrap();
                            json!({"error": {"code": env["error"]["code"], "message": env["error"]["message"]}})
                        }
                    }
                }
                Via::Json => match pim_embed::doc(op, args, opts()) {
                    Ok(data) => json!({"data": data, "receipt": null}),
                    Err(e) => json!({"error": {"code": e.code, "message": e.message}}),
                },
            };
            stream.push(v);
        };
        step(vec!["validate", &f], "validate", json!({"file": f}));
        step(
            vec!["instantiate", &f, out, "--instance-id", "inst-1"],
            "instantiate",
            json!({"definition": f, "out": out, "instance-id": "inst-1"}),
        );
        step(vec!["ready", out], "ready", json!({"file": out}));
        step(
            vec!["validate", "missing.edn"],
            "validate",
            json!({"file": "missing.edn"}),
        );
        mask(&stream, dir.path())
    };
    let (typed, json) = (run(Via::Typed), run(Via::Json));
    assert_eq!(typed, json);
    assert!(
        typed[0].get("data").is_some() && typed[3].get("error").is_some(),
        "{typed:?}"
    );
}

#[test]
fn capabilities_family() {
    for (argv, value) in [
        (vec!["capabilities"], Value::Null),
        (
            vec!["capabilities", "--require-contract", "999"],
            json!({"require-contract": 999}),
        ),
    ] {
        let typed =
            typed!(&argv, Cmd::Capabilities(a) => pim_embed::capabilities_run(&a)).map(|o| o.data);
        let json = pim_embed::capabilities(value);
        match (typed, json) {
            (Ok(a), Ok(b)) => assert_eq!(a, b),
            (Err(a), Err(b)) => assert_eq!((a.code(), a.to_string()), (b.code(), b.to_string())),
            (a, b) => panic!("{argv:?}: {a:?} vs {b:?}"),
        }
    }
}
