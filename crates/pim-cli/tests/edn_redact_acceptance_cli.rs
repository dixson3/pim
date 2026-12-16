//! The acceptance test of issue #76 through the CLI: one synthetic literal
//! written as a prop value, a comment body and a run attempt's outputs of
//! a temporary `edn:` store, with part of the history in a sidecar log, is
//! redacted and then absent, read as bytes, from the store, an export and
//! a store restored from that export. The same test runs through Python
//! (`crates/pim-py/tests/test_redact.py`) and Node
//! (`crates/pim-node/tests/redact.test.cjs`).
//!
//! Author: James Dixson (`dixson3`). License: MIT.

mod support;

use std::fs;
use std::path::Path;

use pim_embed::REDACTION_MARKER as MARKER;
use serde_json::{Value, json};

const EDN: &str = "edn:notes.edn";
/// A literal no other part of the store or of PIM holds.
const SECRET: &str = "zqcli-secret-73026-xv";

/// One task whose `note` output the run copies to its own outputs.
const TALLY: &str = r#"(pim {:format :pim/document :version 1 :role :definition :id "tally"}
  (namespace counts {:app process}
    (process tally {:title "Count things"}
      (start begin)
      (task count {:title "Count" :executor {:kind :agent :role "counter"}})
      (end done {:outputs {:note {:type :string :from :count}}})
      (sequence-flow f1 begin count)
      (sequence-flow f2 count done))))
"#;

/// The `data` of `pim --json --store edn:notes.edn --namespace NS ARGS`,
/// which must succeed.
fn ok(cwd: &Path, ns: &str, args: &[&str]) -> Value {
    let out = support::pim_command()
        .current_dir(cwd)
        .env("PIM_ACTOR", "lead")
        .env_remove("PIM_EDN_LOCK_TIMEOUT_MS")
        .args(["--json", "--store", EDN, "--namespace", ns])
        .args(args)
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("pim {args:?}: stdout is not JSON ({e}): {text}"));
    assert!(v["ok"] == true, "pim {args:?}: {text}");
    v["data"].clone()
}

fn text(v: &Value) -> String {
    v.as_str()
        .unwrap_or_else(|| panic!("not a string: {v}"))
        .to_string()
}

/// The files under `dir` whose bytes hold `literal`, by relative path.
fn holders(dir: &Path, literal: &str) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, literal: &[u8], out: &mut Vec<String>) {
        for e in fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            if path.is_dir() {
                walk(root, &path, literal, out);
            } else if fs::read(&path)
                .unwrap()
                .windows(literal.len())
                .any(|w| w == literal)
            {
                out.push(path.strip_prefix(root).unwrap().display().to_string());
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, literal.as_bytes(), &mut out);
    out.sort();
    out
}

struct Ids {
    note: String,
    attempt: String,
    run: String,
}

/// A sidecar-log store with `SECRET` in a prop value and a comment body
/// (folded into the store file by a plain compress) and in a second
/// comment and a run attempt's outputs (in the sidecar log).
fn build(dir: &Path) -> Ids {
    ok(dir, "work", &["init", "--sidecar-log"]);
    let note = text(&ok(dir, "work", &["node", "create", "--kind", "note"])["node"]["id"]);
    let body = format!("body=the key is {SECRET} today");
    ok(dir, "work", &["node", "update", &note, "--set-str", &body]);
    let first = format!("first mention of {SECRET}");
    ok(dir, "work", &["comment", &note, &first]);
    let plain = ok(dir, "work", &["compress"]);
    assert_eq!(plain["sidecar_removed"], true, "{plain}");
    assert_eq!(holders(dir, SECRET), ["notes.edn"]);

    let second = format!("second mention of {SECRET}");
    ok(dir, "work", &["comment", &note, &second]);
    fs::write(dir.join("tally.edn"), TALLY).unwrap();
    ok(
        dir,
        "counts",
        &["graph", "mount", "file:tally.edn", "--as", "ct"],
    );
    let started = ok(dir, "counts", &["run", "start", "ct#tally"]);
    let occurrence = text(&started["actionable"][0]["occurrence"]);
    let attempt = text(&ok(dir, "counts", &["run", "claim", &occurrence])["attempt"]);
    let outputs = json!({"note": format!("counted with {SECRET}")}).to_string();
    ok(
        dir,
        "counts",
        &["run", "complete", &occurrence, "--outputs", &outputs],
    );
    assert_eq!(holders(dir, SECRET), ["notes-log.edn", "notes.edn"]);
    Ids {
        note,
        attempt,
        run: text(&started["run"]),
    }
}

/// The store in `dir` opens and `node show` gives the marker in each
/// position.
fn assert_marked(dir: &Path, ids: &Ids) {
    let note = ok(dir, "work", &["node", "show", &ids.note])["node"].clone();
    assert_eq!(note["props"]["body"], MARKER, "{note}");
    let bodies: Vec<&Value> = note["comments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| &c["body"])
        .collect();
    assert_eq!(bodies, [MARKER, MARKER], "{note}");
    let attempt = ok(dir, "counts", &["node", "show", &ids.attempt])["node"].clone();
    assert_eq!(attempt["props"]["outputs"], json!({"note": MARKER}));
    let run = ok(dir, "counts", &["node", "show", &ids.run])["node"].clone();
    assert_eq!(run["props"]["outputs"]["note"]["value"], MARKER, "{run}");
}

#[test]
fn a_redaction_leaves_no_copy_in_the_store_an_export_or_a_restore() {
    let outer = tempfile::tempdir().unwrap();
    let dir = outer.path().join("store");
    fs::create_dir(&dir).unwrap();
    let ids = build(&dir);
    // The values file is outside the store directory: it holds the literal.
    let values = outer.path().join("values.txt");
    fs::write(&values, format!("{SECRET}\n")).unwrap();

    let result = ok(
        &dir,
        "work",
        &["compress", "--redact-values-file", values.to_str().unwrap()],
    );
    assert_eq!(result["redacted"], 5, "{result}");
    assert_eq!(result["matched"], json!([5]), "{result}");
    assert_eq!(result["sidecar_removed"], true, "{result}");
    let mut fields: Vec<String> = result["positions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| format!("{} {}", text(&p["node"]), text(&p["field"])))
        .collect();
    fields.sort();
    let mut expected = vec![
        format!("{} props.body", ids.note),
        format!("{} comments[0]", ids.note),
        format!("{} comments[1]", ids.note),
        format!("{} props.outputs.note", ids.attempt),
        format!("{} props.outputs.note.value", ids.run),
    ];
    expected.sort();
    assert_eq!(fields, expected);
    assert!(!result.to_string().contains(SECRET), "{result}");

    assert!(!dir.join("notes-log.edn").exists(), "the sidecar remains");
    assert_eq!(holders(&dir, SECRET), Vec::<String>::new());
    assert_marked(&dir, &ids);

    ok(&dir, "work", &["graph", "export", "file:backup.edn"]);
    assert!(fs::metadata(dir.join("backup.edn")).unwrap().len() > 0);
    assert_eq!(holders(&dir, SECRET), Vec::<String>::new());

    let restored = outer.path().join("restored");
    fs::create_dir(&restored).unwrap();
    fs::copy(dir.join("backup.edn"), restored.join("backup.edn")).unwrap();
    ok(&restored, "work", &["graph", "import", "file:backup.edn"]);
    assert!(restored.join("notes.edn").exists());
    assert_eq!(holders(&restored, SECRET), Vec::<String>::new());
    assert_marked(&restored, &ids);
}
