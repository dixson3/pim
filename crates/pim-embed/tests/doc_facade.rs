//! `facade::doc` (plan edn-native-pim P7a): the binding entry point for PIM
//! EDN documents. It must return exactly what `pim --json doc` returns.
//!
//! Every comparison runs the facade and the CLI path on the same files.
//! The CLI path is the CLI's own clap definition (`GlobalArgs` +
//! `DocArgs`), then `doccmd::run`, then the §D error envelope. The two must
//! give equal `data` / `error` values. Only operations whose results do not
//! depend on the wall clock are compared byte for byte: reads, refusals,
//! no-ops, and `already_restored`.

use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};
use pim_app::doccmd::{self, DocArgs};
use pim_app::document::surface;
use pim_app::store::GlobalArgs;
use pim_embed::{DocOpts, doc};
use serde_json::{Value, json};

const F01: &str = "../pim-document/tests/fixtures/valid/issue-plan.edn";
const S01: &str = "../pim-document/tests/appdef/issue.app.edn";

#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    global: GlobalArgs,
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    Doc(DocArgs),
}

fn here(rel: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(rel)
        .display()
        .to_string()
}

/// `PIM_ACTOR=parity pim --json --replica r-p doc ARGS...`, as `{data}` or
/// `{error}`.
fn cli(args: &[&str], cwd: &Path) -> Value {
    let argv = ["pim", "--replica", "r-p", "doc"]
        .into_iter()
        .chain(args.iter().copied());
    let Cli {
        mut global,
        command: Cmd::Doc(d),
    } = Cli::try_parse_from(argv).unwrap();
    global.actor = Some("parity".into());
    match doccmd::run(&d, &global, cwd) {
        Ok((data, _)) => json!({ "data": data }),
        Err(e) => {
            let env: Value = serde_json::from_str(&surface::error_envelope(&e).to_json()).unwrap();
            json!({ "error": env["error"] })
        }
    }
}

fn opts(cwd: &Path) -> DocOpts {
    DocOpts {
        actor: Some("parity".into()),
        replica: Some("r-p".into()),
        cwd: Some(cwd.to_path_buf()),
    }
}

/// The facade, as `{data}` or `{error}`.
fn fac(op: &str, args: Value, cwd: &Path) -> Value {
    match doc(op, args, opts(cwd)) {
        Ok(data) => json!({ "data": data }),
        Err(e) => json!({ "error": e.to_json() }),
    }
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

fn setup() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let inst = dir.path().join("i.edn");
    let v = fac(
        "instantiate",
        json!({"definition": here(F01), "out": s(&inst), "instance-id": "inst-1"}),
        dir.path(),
    );
    assert_eq!(v["data"]["file"], s(&inst), "{v}");
    (dir, inst)
}

#[test]
fn reads_equal_the_cli() {
    let (dir, inst) = setup();
    let cwd = dir.path();
    let i = s(&inst);
    for (op, args, argv) in [
        (
            "validate",
            json!({"file": here(F01)}),
            vec!["validate", &*here(F01)],
        ),
        ("validate", json!({"file": i}), vec!["validate", i]),
        ("show", json!({"file": i}), vec!["show", i]),
        (
            "show",
            json!({"file": i, "alias": "research"}),
            vec!["show", i, "research"],
        ),
        ("ready", json!({"file": i}), vec!["ready", i]),
        ("export", json!({"file": i}), vec!["export", i]),
        (
            "export",
            json!({"file": i, "definition": true}),
            vec!["export", i, "--definition"],
        ),
        (
            "app-compile",
            json!({"file": here(S01)}),
            vec!["app-compile", &*here(S01)],
        ),
        (
            "app-export",
            json!({"file": here("../../apps/compat/issue.toml")}),
            vec!["app-export", &*here("../../apps/compat/issue.toml")],
        ),
        (
            "format",
            json!({"file": here(F01)}),
            vec!["format", &*here(F01)],
        ),
    ] {
        let f = fac(op, args, cwd);
        assert!(f.get("data").is_some(), "{op}: {f}");
        assert_eq!(f, cli(&argv, cwd), "{op}");
    }
}

#[cfg(feature = "ladybug")]
#[test]
fn refusals_noops_and_restores_equal_the_cli() {
    let (dir, inst) = setup();
    let cwd = dir.path();
    let i = s(&inst);
    let f = fac(
        "claim",
        json!({"file": i, "alias": "research", "by": "alice"}),
        cwd,
    );
    assert_eq!(f["data"]["written"], true, "{f}");

    // A second claim by someone else: the §D conflict envelope.
    let f = fac(
        "claim",
        json!({"file": i, "alias": "research", "by": "bob"}),
        cwd,
    );
    assert_eq!(f["error"]["code"], "conflict", "{f}");
    assert_eq!(f["error"]["details"]["document_code"], "conflict");
    assert_eq!(f, cli(&["claim", i, "research", "--by", "bob"], cwd));

    // An appspec refusal carries `rule`.
    let f = fac("close", json!({"file": i, "alias": "nope"}), cwd);
    assert_eq!(f, cli(&["close", i, "nope"], cwd));

    // An unchanged definition: a no-op update (written: false).
    let f = fac("update", json!({"file": i, "definition": here(F01)}), cwd);
    assert_eq!(f["data"]["written"], false, "{f}");
    assert_eq!(f, cli(&["update", i, &here(F01)], cwd));

    // A stale expected frontier.
    let stale = "0".repeat(64);
    let f = fac(
        "set",
        json!({"file": i, "alias": "decide", "set-str": ["owner=x"], "expected-frontier": stale}),
        cwd,
    );
    assert_eq!(
        f["error"]["details"]["document_code"], "revision_conflict",
        "{f}"
    );
    assert_eq!(
        f,
        cli(
            &[
                "set",
                i,
                "decide",
                "--set-str",
                "owner=x",
                "--expected-frontier",
                &stale
            ],
            cwd
        )
    );

    // freeze, then the frozen variants read the same as the CLI.
    let db = cwd.join("f.db");
    let f = fac("freeze", json!({"file": i, "db": s(&db)}), cwd);
    assert_eq!(f["data"]["status"], "restored", "{f}");
    for (op, args, argv) in [
        (
            "ready",
            json!({"file": s(&db), "frozen": true}),
            vec!["--frozen", "ready", s(&db)],
        ),
        (
            "show",
            json!({"file": s(&db), "frozen": true}),
            vec!["show", "--frozen", s(&db)],
        ),
        (
            "export",
            json!({"file": s(&db), "frozen": true}),
            vec!["export", s(&db), "--frozen"],
        ),
    ] {
        assert_eq!(fac(op, args, cwd), cli(&argv, cwd), "frozen {op}");
    }
    // --frozen on an operation without a frozen form: the CLI's refusal.
    let f = fac("validate", json!({"file": i, "frozen": true}), cwd);
    assert_eq!(f["error"]["code"], "invalid_args");
    assert_eq!(f, cli(&["validate", i, "--frozen"], cwd));

    // restore twice into a new store: restored, then already_restored.
    let r = cwd.join("r.db");
    assert_eq!(
        fac("restore", json!({"file": i, "db": s(&r)}), cwd)["data"]["status"],
        "restored"
    );
    let f = fac("restore", json!({"file": i, "db": s(&r)}), cwd);
    assert_eq!(f["data"]["status"], "already_restored");
    assert_eq!(f, cli(&["restore", i, s(&r)], cwd));

    // instantiate onto an existing file: destination_not_empty.
    let f = fac(
        "instantiate",
        json!({"definition": here(F01), "out": i}),
        cwd,
    );
    assert_eq!(
        f["error"]["details"]["document_code"],
        "destination_not_empty"
    );
    assert_eq!(f, cli(&["instantiate", &here(F01), i], cwd));
}

#[cfg(feature = "ladybug")]
#[test]
fn relative_paths_use_the_cwd_option() {
    let (dir, _inst) = setup();
    let f = fac("ready", json!({"file": "i.edn"}), dir.path());
    assert_eq!(
        f["data"]["ready"],
        json!(["choose-engine", "e1", "research"])
    );
    // Relative paths come back as written (as the CLI run from cwd prints them).
    let f = fac(
        "restore",
        json!({"file": "i.edn", "db": "r2.db"}),
        dir.path(),
    );
    assert_eq!(f["data"]["file"], "i.edn", "{f}");
    assert_eq!(f["data"]["store"], "r2.db", "{f}");
    let f = fac("show", json!({"file": "missing.edn"}), dir.path());
    let msg = f["error"]["message"].as_str().unwrap();
    assert!(
        msg.contains("missing.edn") && !msg.contains(s(dir.path())),
        "{f}"
    );
}

#[test]
fn strict_args_and_diagnostics() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    // Unknown keys are refused, not dropped.
    let e = doc(
        "ready",
        json!({"file": "x.edn", "frontier": "y"}),
        opts(cwd),
    )
    .unwrap_err();
    assert_eq!(
        (e.code.as_str(), e.message.as_str(), e.exit_code),
        (
            "invalid_args",
            "invalid arguments: unexpected argument 'frontier' found",
            2
        )
    );
    // A document diagnostic travels with document_code and diagnostics.
    let bad = cwd.join("bad.edn");
    std::fs::write(&bad, "(pim {:format :pim/document").unwrap();
    let f = fac("validate", json!({"file": s(&bad)}), cwd);
    assert_eq!(f["error"]["code"], "invalid_args", "{f}");
    assert!(f["error"]["details"]["document_code"].is_string(), "{f}");
    assert!(f["error"]["details"]["diagnostics"].is_array(), "{f}");
    assert_eq!(f, cli(&["validate", s(&bad)], cwd));
    // Missing file: the CLI's plain core envelope.
    let missing = cwd.join("missing.edn");
    let f = fac("show", json!({"file": s(&missing)}), cwd);
    assert_eq!(f, cli(&["show", s(&missing)], cwd));
}

const F04: &str = "../pim-document/tests/fixtures/valid/research-process.edn";

/// P6: a full T1 trace through the facade's `run-*` operations; after every
/// write the run reads (`run-ready`, `run-show`) and the refusals equal the
/// CLI's on the same file. `outputs` may be a JSON value or JSON text.
#[test]
fn process_run_trace_equals_the_cli() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let inst = cwd.join("r.edn");
    let i = s(&inst);
    let v = fac(
        "instantiate",
        json!({"definition": here(F04), "out": i, "instance-id": "inst-p"}),
        cwd,
    );
    assert_eq!(v["data"]["file"], i, "{v}");
    let started = fac("run-start", json!({"file": i, "process": "research"}), cwd);
    let run = started["data"]["result"]["run"]
        .as_str()
        .unwrap()
        .to_string();
    let compare = |run: &str| {
        for op in ["run-ready", "run-show"] {
            let f = fac(op, json!({"file": i, "run": run}), cwd);
            assert!(f.get("data").is_some(), "{op}: {f}");
            assert_eq!(f, cli(&[op, i, run], cwd), "{op}");
        }
    };
    compare(&run);
    let steps: [(&str, Value); 6] = [
        ("retrieve", json!({"sources": 3})),
        ("assess", json!("{\"ok\":true}")),
        ("synthesize", Value::Null),
        ("critique", json!({"route": "accept"})),
        ("sufficient", Value::Null),
        ("package", json!({"report": "r.md"})),
    ];
    for (el, outputs) in steps {
        let occ = format!("{run}:research/{el}");
        let c = fac("run-claim", json!({"file": i, "occurrence": occ}), cwd);
        assert_eq!(c["data"]["written"], true, "{el}: {c}");
        let d = fac(
            "run-complete",
            json!({"file": i, "occurrence": occ, "outputs": outputs}),
            cwd,
        );
        assert_eq!(d["data"]["written"], true, "{el}: {d}");
        compare(&run);
        // A second completion is the same refusal on both paths: nothing
        // is running, and the reason travels in `details.contract_code`
        // beside the document details (ADR 0020).
        let args = json!({"file": i, "occurrence": occ});
        let f = fac("run-complete", args, cwd);
        assert_eq!(f["error"]["code"], "conflict", "{el}: {f}");
        assert_eq!(
            f["error"]["details"]["contract_code"], "not_running",
            "{el}: {f}"
        );
        assert_eq!(
            f["error"]["details"]["document_code"], "conflict",
            "{el}: {f}"
        );
        assert_eq!(f, cli(&["run-complete", i, &occ], cwd), "{el}");
    }
    let show = fac("run-show", json!({"file": i, "run": run}), cwd);
    assert_eq!(show["data"]["status"], "completed");
    // Refusals: unknown process, a non-actionable claim, a bad flag.
    for (op, args, argv) in [
        (
            "run-start",
            json!({"file": i, "process": "nope"}),
            vec!["run-start", i, "nope"],
        ),
        (
            "run-claim",
            json!({"file": i, "occurrence": format!("{run}:research/refine")}),
            vec!["run-claim", i, &*format!("{run}:research/refine")],
        ),
    ] {
        let f = fac(op, args, cwd);
        assert!(f.get("error").is_some(), "{op}: {f}");
        // Outside the attempt contract: no contract code.
        assert!(
            f["error"]["details"].get("contract_code").is_none(),
            "{op}: {f}"
        );
        assert_eq!(f, cli(&argv, cwd), "{op}");
    }
    let e = fac(
        "run-ready",
        json!({"file": i, "run": run, "outputs": {"x": 1}}),
        cwd,
    );
    assert_eq!(e["error"]["code"], "invalid_args", "{e}");
}

/// C8.6 `format` through the facade: the CLI's data and refusals, strict
/// args, relative paths, and a new `out` file only.
#[test]
fn format_equals_the_cli() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let src = cwd.join("src.edn");
    std::fs::copy(here(F01), &src).unwrap();
    let golden = std::fs::read_to_string(here(
        "../pim-document/tests/format/issue-plan.canonical.edn",
    ))
    .unwrap();
    let (srcs, out) = (s(&src).to_string(), cwd.join("c.edn"));
    let f = fac("format", json!({"file": srcs}), cwd);
    assert_eq!(f["data"]["text"], golden.as_str(), "{f}");
    assert_eq!(f, cli(&["format", &srcs], cwd));
    // Relative paths resolve against the cwd option.
    assert_eq!(fac("format", json!({"file": "src.edn"}), cwd), f);
    // A new file (relative `out` comes back as written); then the same
    // path again is destination_not_empty.
    let f = fac("format", json!({"file": "src.edn", "out": "c.edn"}), cwd);
    assert_eq!(f["data"]["file"], "c.edn", "{f}");
    assert_eq!(std::fs::read_to_string(&out).unwrap(), golden);
    let f = fac("format", json!({"file": srcs, "out": s(&out)}), cwd);
    assert_eq!(
        f["error"]["details"]["document_code"], "destination_not_empty",
        "{f}"
    );
    assert_eq!(f, cli(&["format", &srcs, "--out", s(&out)], cwd));
    // Wrong role: the exact role_mismatch envelope, as on the CLI.
    let inst = here("../pim-app/tests/fixtures/s02-instance-issue-plan.edn");
    let f = fac("format", json!({"file": inst}), cwd);
    assert_eq!(
        f["error"]["details"]["document_code"], "role_mismatch",
        "{f}"
    );
    assert_eq!(f, cli(&["format", &inst], cwd));
    // Strict args: an unknown option and a switch it does not have.
    for args in [
        json!({"file": "src.edn", "definition": true}),
        json!({"file": "src.edn", "bogus": 1}),
        json!({"out": "x.edn"}),
    ] {
        let e = fac("format", args.clone(), cwd);
        assert_eq!(e["error"]["code"], "invalid_args", "{args}: {e}");
    }
    assert_eq!(
        std::fs::read(&src).unwrap(),
        std::fs::read(here(F01)).unwrap()
    );
}
