//! `pim compress --redact-value / --redact-values-file` through the CLI
//! (#76): a value that contains a named literal is replaced by the marker,
//! a literal anywhere else refuses the command, and no file beside the
//! store, message or result holds a literal afterwards. Stores are tempdir
//! stores; cwd is explicit. Every assertion of absence reads the bytes of
//! every file in the store's directory.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

mod support;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use pim_core::merge::NodeRecord;
use pim_document::store_file::{Sidecar, StoreContent, read_store};
use pim_embed::REDACTION_MARKER as MARKER;
use serde_json::{Value, json};

const EDN: &str = "edn:notes.edn";
/// A literal that cannot occur by accident.
const SECRET: &str = "zqsecret7781xv";
/// Fifteen digits: fits an integer, and is longer than a millisecond time.
const DIGITS: &str = "482913577201643";

fn raw(cwd: &Path, args: &[&str]) -> Output {
    support::pim_command()
        .current_dir(cwd)
        .env("PIM_ACTOR", "tester")
        .env_remove("PIM_EDN_LOCK_TIMEOUT_MS")
        .arg("--json")
        .args(args)
        .output()
        .unwrap()
}

fn pim(cwd: &Path, args: &[&str]) -> (i32, Value) {
    let out = raw(cwd, args);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "pim {args:?}: stdout is not JSON ({e}): {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    });
    (out.status.code().unwrap(), v)
}

fn ok(cwd: &Path, args: &[&str]) -> Value {
    let (code, v) = pim(cwd, args);
    assert_eq!(code, 0, "pim {args:?}: {v}");
    v
}

/// Run a command that must be refused: its error code and message.
fn refused(cwd: &Path, args: &[&str]) -> (String, String) {
    let out = raw(cwd, args);
    assert!(!out.status.success(), "pim {args:?} was not refused");
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    (
        v["error"]["code"].as_str().unwrap().to_string(),
        // Everything the process printed: no literal may be in any of it.
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

fn node_id(v: &Value) -> String {
    v["data"]["node"]["id"].as_str().unwrap().to_string()
}

fn files(dir: &Path) -> (PathBuf, PathBuf) {
    (dir.join("notes.edn"), dir.join("notes-log.edn"))
}

fn content(dir: &Path) -> StoreContent {
    let (file, log) = files(dir);
    let sidecar = fs::read(&log).ok();
    read_store(&fs::read(&file).unwrap(), sidecar.as_deref())
        .unwrap_or_else(|e| panic!("the store does not validate: {e:?}"))
}

/// The records of a compressed store file, by node id.
fn records(dir: &Path) -> BTreeMap<String, Value> {
    let c = content(dir);
    assert!(c.file.commands.is_empty(), "command forms remain");
    let snapshot = c.file.snapshot.expect("no snapshot");
    snapshot
        .base
        .records
        .iter()
        .map(|r: &NodeRecord| (r.node.id.to_hex(), r.to_value().unwrap()))
        .collect()
}

/// Every file under `dir`, by relative path.
fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for e in fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let name = path.strip_prefix(root).unwrap().display().to_string();
                out.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn has(bytes: &[u8], needle: &str) -> bool {
    bytes.windows(needle.len()).any(|w| w == needle.as_bytes())
}

/// No file under `dir` holds `literal`.
fn assert_absent(dir: &Path, literal: &str) {
    for (name, bytes) in tree(dir) {
        assert!(!has(&bytes, literal), "{name} holds the literal");
    }
}

fn holds(dir: &Path, literal: &str) -> bool {
    tree(dir).values().any(|b| has(b, literal))
}

fn copy_dir(from: &Path) -> tempfile::TempDir {
    let to = tempfile::tempdir().unwrap();
    for (name, bytes) in tree(from) {
        let dest = to.path().join(name);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::write(dest, bytes).unwrap();
    }
    to
}

/// A node holding `secret` in every value position: a prop, a nested prop
/// value, a comment body, an edge prop, a ref target and the close reason.
fn secret_node(cwd: &Path, other: &str, secret: &str) -> String {
    let id = node_id(&ok(cwd, &["create", "holder"]));
    let nested = json!({"deep": [1, {"at": format!("x {secret} y")}], "keep": true}).to_string();
    ok(
        cwd,
        &[
            "node",
            "update",
            &id,
            "--set-str",
            &format!("token={secret}"),
            "--set",
            &format!("nested={nested}"),
        ],
    );
    ok(cwd, &["comment", &id, "a harmless remark"]);
    ok(cwd, &["comment", &id, &format!("the body has {secret}")]);
    let note = format!("note=see {secret}");
    ok(
        cwd,
        &[
            "edge", "add", &id, other, "--type", "related", "--prop", &note,
        ],
    );
    let target = format!("https://example.invalid/{secret}");
    ok(
        cwd,
        &["ref", "add", &id, "--kind", "url", "--target", &target],
    );
    ok(
        cwd,
        &["close", &id, "--reason", &format!("because {secret}")],
    );
    id
}

struct Built {
    live: String,
    dead: String,
}

/// A store with one live and one tombstoned [`secret_node`].
fn build(cwd: &Path, sidecar: bool, secret: &str) -> Built {
    let mut init = vec!["init", "--store", EDN, "--app", "issue"];
    if sidecar {
        init.push("--sidecar-log");
    }
    ok(cwd, &init);
    let other = node_id(&ok(cwd, &["create", "plain"]));
    let live = secret_node(cwd, &other, secret);
    let dead = secret_node(cwd, &other, secret);
    ok(cwd, &["node", "rm", &dead, "--yes"]);
    assert!(holds(cwd, secret));
    assert_eq!(files(cwd).1.exists(), sidecar);
    Built { live, dead }
}

/// `node` (a node as `node show` returns it, or the `node` of a record)
/// has the marker in each of the six value positions.
fn assert_marked(node: &Value) {
    let m = json!(MARKER);
    assert_eq!(node["props"]["token"], m, "{node}");
    assert_eq!(node["props"]["nested"]["deep"][1]["at"], m, "{node}");
    assert_eq!(node["props"]["nested"]["deep"][0], json!(1), "{node}");
    assert_eq!(node["props"]["nested"]["keep"], json!(true), "{node}");
    assert_eq!(node["comments"][0]["body"], "a harmless remark", "{node}");
    assert_eq!(node["comments"][1]["body"], m, "{node}");
    assert_eq!(node["close_reason"], m, "{node}");
    assert_eq!(node["edges_out"][0]["props"]["note"], m, "{node}");
    assert_eq!(node["refs"][0]["target"], m, "{node}");
}

/// `value` with every string or number leaf that contains `literal`
/// replaced by the marker: what a redaction makes of a plain record.
fn expected(value: &Value, literal: &str) -> Value {
    match value {
        Value::String(s) if s.contains(literal) => json!(MARKER),
        Value::Number(n) if n.to_string().contains(literal) => json!(MARKER),
        Value::Array(items) => items.iter().map(|v| expected(v, literal)).collect(),
        Value::Object(map) => map
            .iter()
            .map(|(k, v)| (k.clone(), expected(v, literal)))
            .collect::<serde_json::Map<_, _>>()
            .into(),
        other => other.clone(),
    }
}

fn fields(v: &Value) -> Vec<String> {
    v["data"]["positions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["field"].as_str().unwrap().to_string())
        .collect()
}

// (a), (7): every value position, inline and sidecar, live and tombstoned.
#[test]
fn a_literal_in_every_value_position_is_replaced() {
    for sidecar in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let built = build(p, sidecar, SECRET);
        let plain = copy_dir(p);
        let before = content(p);

        let v = ok(p, &["compress", "--redact-value", SECRET]);
        assert_absent(p, SECRET);
        assert!(!files(p).1.exists(), "the sidecar remains");
        let d = &v["data"];
        assert_eq!(d["redacted"], json!(12), "{v}");
        assert_eq!(d["matched"], json!([12]), "{v}");
        assert_eq!(d["present_before"], json!([true]), "{v}");
        assert_eq!(d["sidecar_removed"], json!(sidecar), "{v}");
        assert_eq!(d["rewritten"], json!(true), "{v}");
        let mut got = fields(&v);
        got.sort();
        got.dedup();
        let named = |f: &str| got.iter().any(|g| g == f);
        for f in [
            "props.token",
            "props.nested.deep[1].at",
            "comments[1]",
            "close_reason",
        ] {
            assert!(named(f), "{f} not in {got:?}");
        }
        assert!(
            got.iter()
                .any(|g| g.starts_with("edges[") && g.ends_with("].props.note"))
        );
        assert!(
            got.iter()
                .any(|g| g.starts_with("refs[") && g.ends_with("].target"))
        );
        for pos in d["positions"].as_array().unwrap() {
            let node = pos["node"].as_str().unwrap();
            assert!(node == built.live || node == built.dead, "{pos}");
        }

        // The store opens and shows the marker; the tombstoned node is
        // read from the records of the file.
        assert_marked(&ok(p, &["node", "show", &built.live])["data"]["node"]);
        let recs = records(p);
        assert_marked(&recs[&built.dead]["node"]);
        assert_eq!(recs[&built.dead]["node"]["tombstoned"], json!(true));

        // Same store id, head and sequence number as before.
        let after = content(p);
        assert_eq!(after.file.header.id, before.file.header.id);
        assert_eq!(after.head(), before.head());
        assert_eq!(after.seq(), before.seq());

        // Node by node, the plain compression of the same store differs
        // only in the replaced values.
        ok(plain.path(), &["compress"]);
        let plain_records = records(plain.path());
        assert_eq!(
            plain_records.keys().collect::<Vec<_>>(),
            recs.keys().collect::<Vec<_>>()
        );
        let mut differing = 0;
        for (id, record) in &plain_records {
            assert_eq!(&expected(record, SECRET), &recs[id], "node {id}");
            differing += usize::from(record != &recs[id]);
        }
        assert_eq!(differing, 2);
        let plain_content = content(plain.path());
        assert_eq!(plain_content.head(), after.head());
        assert_eq!(plain_content.seq(), after.seq());

        // A new command appends, and a reopen replays it.
        let added = node_id(&ok(p, &["create", "afterwards"]));
        assert_eq!(content(p).commands().count(), 1);
        assert_eq!(content(p).seq(), after.seq() + 1);
        assert_eq!(
            ok(p, &["node", "show", &added])["data"]["node"]["props"]["title"],
            "afterwards"
        );
        assert_marked(&ok(p, &["node", "show", &built.live])["data"]["node"]);
        assert_absent(p, SECRET);
    }
}

// Without the arguments the result has the keys it had.
#[test]
fn a_plain_compress_reports_no_redaction() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    build(p, false, SECRET);
    let v = ok(p, &["compress"]);
    let mut keys: Vec<&str> = v["data"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "bytes_after",
            "bytes_before",
            "commands",
            "events",
            "log",
            "records",
            "rewritten",
            "sidecar_removed",
            "store"
        ]
    );
    assert!(holds(p, SECRET));
}

// (b): a values file with a byte order mark, CRLF line ends, an empty
// line and a literal with spaces around it.
#[test]
fn literals_come_from_a_values_file() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    ok(p, &["init", "--store", EDN, "--app", "issue"]);
    let second = " zqother 5512 ";
    let a = node_id(&ok(p, &["create", "one"]));
    let b = node_id(&ok(p, &["create", "two"]));
    ok(p, &["comment", &a, &format!("has {SECRET}")]);
    ok(p, &["comment", &a, &format!("and{second}too")]);
    ok(p, &["comment", &b, &format!("{SECRET} and{second}both")]);
    ok(
        p,
        &["comment", &b, "zqother 5512 without the spaces around"],
    );
    // The values file lives outside the store's directory.
    let outside = tempfile::tempdir().unwrap();
    let list = outside.path().join("values.txt");
    fs::write(&list, format!("\u{feff}{SECRET}\r\n\r\n{second}\r\n")).unwrap();

    let v = ok(
        p,
        &["compress", "--redact-values-file", list.to_str().unwrap()],
    );
    assert_eq!(v["data"]["matched"], json!([2, 2]), "{v}");
    assert_eq!(v["data"]["redacted"], json!(3), "{v}");
    assert_eq!(v["data"]["present_before"], json!([true, true]), "{v}");
    assert_absent(p, SECRET);
    assert_absent(p, second);
    let shown = ok(p, &["node", "show", &b]);
    let comments = &shown["data"]["node"]["comments"];
    assert_eq!(comments[0]["body"], MARKER);
    assert_eq!(
        comments[1]["body"],
        "zqother 5512 without the spaces around"
    );

    // Command-line values are numbered first, then the files in flag order.
    // Relative paths resolve from the working directory. The last file
    // ends with a literal CR without an LF terminator.
    ok(p, &["comment", &a, "zqthird-991"]);
    let trailing_cr = "zqfourth-988\r";
    ok(p, &["comment", &a, trailing_cr]);
    ok(p, &["comment", &a, "zqfourth-988"]);
    fs::write(p.join("more.txt"), format!("{SECRET}\nzqnever\n")).unwrap();
    let last = outside.path().join("last.txt");
    fs::write(&last, trailing_cr).unwrap();
    let v = ok(
        p,
        &[
            "compress",
            "--redact-value",
            "zqthird-991",
            "--redact-values-file",
            "more.txt",
            "--redact-values-file",
            last.to_str().unwrap(),
        ],
    );
    assert_eq!(v["data"]["matched"], json!([1, 0, 0, 1]), "{v}");
    // The values file itself is the caller's: it still names its literals.
    assert_eq!(
        v["data"]["present_before"],
        json!([true, false, false, true])
    );
    fs::remove_file(p.join("more.txt")).unwrap();
    assert_absent(p, "zqthird-991");
    assert_absent(p, trailing_cr);
}

/// A run of digits that the snapshot line of the compressed store holds
/// and no line before it does.
fn digits_only_in_the_snapshot(text: &str) -> Option<String> {
    let at = text.rfind("\n(snapshot ")?;
    let (records, snapshot) = text.split_at(at);
    let bytes = snapshot.as_bytes();
    (0..bytes.len().saturating_sub(4)).find_map(|i| {
        let run = &snapshot[i..i + 4];
        (bytes[i..i + 4].iter().all(u8::is_ascii_digit) && !records.contains(run))
            .then(|| run.to_string())
    })
}

// (c): a number prop is matched on its decimal text.
#[test]
fn a_digits_literal_stored_as_a_number_is_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    ok(p, &["init", "--store", EDN, "--app", "issue"]);
    let a = node_id(&ok(p, &["create", "one"]));
    let pin = format!("pin={DIGITS}");
    let list = format!("pins=[7, {DIGITS}, 1.5]");
    ok(p, &["node", "update", &a, "--set", &pin, "--set", &list]);
    assert_eq!(
        ok(p, &["node", "show", &a])["data"]["node"]["props"]["pin"],
        json!(482_913_577_201_643_u64)
    );

    // A short run of digits is also in ids, digests and times: refused,
    // with nothing written.
    ok(p, &["compress"]);
    let snapshot = tree(p);
    let text = fs::read_to_string(files(p).0).unwrap();
    let (code, message) = refused(p, &["compress", "--redact-value", "1"]);
    assert_eq!(code, "invalid_args", "{message}");
    assert_eq!(tree(p), snapshot);
    if let Some(run) = digits_only_in_the_snapshot(&text) {
        // In the head or a digest only: the byte search refuses it.
        let (code, message) = refused(p, &["compress", "--redact-value", &run]);
        assert_eq!(code, "invalid_args", "{message}");
        assert!(message.contains("literal 1 still occurs"), "{message}");
        assert!(!message.contains(&run), "{message}");
        assert_eq!(tree(p), snapshot);
    }

    let v = ok(p, &["compress", "--redact-value", DIGITS]);
    assert_eq!(v["data"]["matched"], json!([2]), "{v}");
    assert_eq!(fields(&v), ["props.pin", "props.pins[1]"]);
    assert_absent(p, DIGITS);
    let props = ok(p, &["node", "show", &a])["data"]["node"]["props"].clone();
    assert_eq!(props["pin"], MARKER);
    assert_eq!(props["pins"], json!([7, MARKER, 1.5]));
}

/// One store with `literal` in one structure position; returns the
/// strings that contain the literal, which the refusal must not show.
type Case = (&'static str, fn(&Path) -> Vec<String>);

const PART: &str = "zqstruct4409";

fn scratch(p: &Path) -> String {
    ok(p, &["namespace", "create", "scratch"]);
    node_id(&ok(
        p,
        &[
            "--namespace",
            "scratch",
            "node",
            "create",
            "--kind",
            "thing",
        ],
    ))
}

fn structure_cases() -> Vec<Case> {
    fn whole(s: &str) -> String {
        format!("pre{PART}post{s}")
    }
    vec![
        ("namespace", |p| {
            let ns = whole("ns");
            ok(p, &["namespace", "create", &ns]);
            ok(
                p,
                &["--namespace", &ns, "node", "create", "--kind", "thing"],
            );
            vec![ns]
        }),
        ("kind", |p| {
            ok(p, &["namespace", "create", "scratch"]);
            let kind = whole("kind");
            ok(
                p,
                &["--namespace", "scratch", "node", "create", "--kind", &kind],
            );
            vec![kind]
        }),
        ("prop name", |p| {
            let id = scratch(p);
            let name = whole("name");
            let set = format!("{name}=1");
            ok(
                p,
                &[
                    "--namespace",
                    "scratch",
                    "node",
                    "update",
                    &id,
                    "--set",
                    &set,
                ],
            );
            vec![name]
        }),
        ("nested key", |p| {
            let id = scratch(p);
            let key = whole("key");
            let set = format!("outer={}", json!({"in": [{&key: 1}]}));
            ok(
                p,
                &[
                    "--namespace",
                    "scratch",
                    "node",
                    "update",
                    &id,
                    "--set",
                    &set,
                ],
            );
            vec![key]
        }),
        ("label", |p| {
            let id = scratch(p);
            let label = whole("label");
            ok(p, &["--namespace", "scratch", "label", "add", &id, &label]);
            vec![label]
        }),
        ("removed label", |p| {
            let id = scratch(p);
            let label = whole("gone");
            ok(p, &["--namespace", "scratch", "label", "add", &id, &label]);
            ok(p, &["--namespace", "scratch", "label", "rm", &id, &label]);
            vec![label]
        }),
        ("edge type", |p| {
            let a = scratch(p);
            let b = node_id(&ok(
                p,
                &[
                    "--namespace",
                    "scratch",
                    "node",
                    "create",
                    "--kind",
                    "thing",
                ],
            ));
            let ty = whole("type");
            ok(
                p,
                &[
                    "--namespace",
                    "scratch",
                    "edge",
                    "add",
                    &a,
                    &b,
                    "--type",
                    &ty,
                ],
            );
            vec![ty]
        }),
        ("edge prop name", |p| {
            let a = scratch(p);
            let b = node_id(&ok(
                p,
                &[
                    "--namespace",
                    "scratch",
                    "node",
                    "create",
                    "--kind",
                    "thing",
                ],
            ));
            let name = whole("edgeprop");
            let prop = format!("{name}=1");
            ok(
                p,
                &[
                    "--namespace",
                    "scratch",
                    "edge",
                    "add",
                    &a,
                    &b,
                    "--type",
                    "related",
                    "--prop",
                    &prop,
                ],
            );
            vec![name]
        }),
        ("ref kind", |p| {
            let id = scratch(p);
            let kind = whole("refkind");
            ok(
                p,
                &[
                    "--namespace",
                    "scratch",
                    "ref",
                    "add",
                    &id,
                    "--kind",
                    &kind,
                    "--target",
                    "t",
                ],
            );
            vec![kind]
        }),
        ("ref role", |p| {
            let id = scratch(p);
            let role = whole("role");
            ok(
                p,
                &[
                    "--namespace",
                    "scratch",
                    "ref",
                    "add",
                    &id,
                    "--kind",
                    "url",
                    "--target",
                    "t",
                    "--role",
                    &role,
                ],
            );
            vec![role]
        }),
        ("actor", |p| {
            let id = scratch(p);
            let actor = whole("actor");
            ok(
                p,
                &[
                    "--namespace",
                    "scratch",
                    "comment",
                    &id,
                    "fine",
                    "--by",
                    &actor,
                ],
            );
            vec![actor]
        }),
        ("replica", |p| {
            let id = scratch(p);
            let replica = whole("replica");
            ok(
                p,
                &[
                    "--namespace",
                    "scratch",
                    "--replica",
                    &replica,
                    "comment",
                    &id,
                    "fine",
                ],
            );
            vec![replica]
        }),
    ]
}

// (d): a literal in a structure position refuses the command.
#[test]
fn a_literal_in_a_structure_position_is_refused() {
    for (what, make) in structure_cases() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        ok(p, &["init", "--store", EDN, "--app", "issue"]);
        let containing = make(p);
        for compressed in [false, true] {
            if compressed {
                ok(p, &["compress"]);
            }
            assert!(holds(p, PART), "{what}: the literal is not in the store");
            let before = tree(p);
            let out = raw(p, &["compress", "--redact-value", PART]);
            assert!(
                !out.status.success(),
                "{what}: not refused: {}",
                String::from_utf8_lossy(&out.stdout)
            );
            let (code, message) = refused(p, &["compress", "--redact-value", PART]);
            assert_eq!(code, "invalid_args", "{what}: {message}");
            assert_eq!(tree(p), before, "{what}: a file changed");
            assert!(!message.contains(PART), "{what}: {message}");
            for s in &containing {
                assert!(!message.contains(s.as_str()), "{what}: {message}");
            }
            assert!(message.contains("literal 1 in node "), "{what}: {message}");
        }
    }
}

// (d): the node status. `node update --status` writes the workflow status
// to the prop `status`, a value position; the record's own status field
// holds `open` or `closed` only, so that is the literal that reaches it.
#[test]
fn a_literal_in_the_status_field_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    ok(p, &["init", "--store", EDN, "--app", "issue"]);
    let a = node_id(&ok(p, &["create", "one"]));
    ok(p, &["close", &a, "--reason", "done"]);
    let before = tree(p);
    let (code, message) = refused(p, &["compress", "--redact-value", "closed"]);
    assert_eq!(code, "invalid_args", "{message}");
    assert!(message.contains(&format!("node {a} status")), "{message}");
    assert!(!message.contains("closed"), "{message}");
    assert_eq!(tree(p), before);
}

// (d): a literal that is part of an id.
#[test]
fn a_literal_inside_an_id_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    ok(p, &["init", "--store", EDN, "--app", "issue"]);
    let a = node_id(&ok(p, &["create", "one"]));
    let b = node_id(&ok(p, &["create", "two"]));
    ok(p, &["edge", "add", &a, &b, "--type", "related"]);
    let part = &b[20..44];
    let before = tree(p);
    let (code, message) = refused(p, &["compress", "--redact-value", part]);
    assert_eq!(code, "invalid_args", "{message}");
    assert!(!message.contains(part), "{message}");
    assert!(!message.contains(&b), "{message}");
    // The edge's source node is named in full; the node whose id holds
    // the literal is not.
    assert!(message.contains(&format!("node {a} edges[")), "{message}");
    assert!(message.contains("node <withheld> id"), "{message}");
    assert_eq!(tree(p), before);
}

// (e): the `_config` namespace is never rewritten.
#[test]
fn a_literal_in_the_config_namespace_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    ok(p, &["init", "--store", EDN, "--app", "issue"]);
    ok(p, &["create", "one"]);
    ok(p, &["compress"]);
    // A name only the stored app definition holds.
    let literal = "discovered-from";
    let config: Vec<String> = records(p)
        .into_iter()
        .filter(|(_, r)| r["node"]["ns"] == "_config")
        .filter(|(_, r)| r.to_string().contains(literal))
        .map(|(id, _)| id)
        .collect();
    assert!(!config.is_empty());
    assert!(
        records(p)
            .values()
            .filter(|r| r["node"]["ns"] != "_config")
            .all(|r| !r.to_string().contains(literal))
    );
    let before = tree(p);
    let (code, message) = refused(p, &["compress", "--redact-value", literal]);
    assert_eq!(code, "invalid_args", "{message}");
    assert!(!message.contains(literal), "{message}");
    for id in &config {
        assert!(message.contains(&format!("node {id} props.")), "{message}");
    }
    assert_eq!(tree(p), before);
}

// (f): a literal in the file's own syntax.
#[test]
fn a_literal_in_the_syntax_of_the_file_is_refused_by_the_byte_search() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    build(p, true, SECRET);
    for literal in ["snapshot", "(record ", ":digest"] {
        let before = tree(p);
        let (code, message) = refused(
            p,
            &[
                "compress",
                "--redact-value",
                SECRET,
                "--redact-value",
                literal,
            ],
        );
        assert_eq!(code, "invalid_args", "{message}");
        assert!(message.contains("literal 2 still occurs"), "{message}");
        assert!(!message.contains(literal), "{message}");
        assert!(!message.contains(SECRET), "{message}");
        assert_eq!(tree(p), before);
    }
}

// (g): escapes and non-ASCII text.
#[test]
fn a_literal_is_given_decoded_not_as_the_file_prints_it() {
    let decoded = "zq\"quote\\slash\nline";
    let printed = "zq\\\"quote\\\\slash\\nline";
    let unicode = "zqé秘密✓";
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    ok(p, &["init", "--store", EDN, "--app", "issue"]);
    let a = node_id(&ok(p, &["create", "one"]));
    ok(p, &["comment", &a, &format!("x {decoded} y")]);
    ok(p, &["comment", &a, &format!("x {unicode} y")]);
    assert!(holds(p, printed));
    assert!(!holds(p, decoded));
    assert!(holds(p, unicode));

    // The escaped form matches no value, yet its bytes are in the file.
    for compressed in [false, true] {
        if compressed {
            ok(p, &["compress"]);
        }
        let before = tree(p);
        let (code, message) = refused(p, &["compress", &format!("--redact-value={printed}")]);
        assert_eq!(code, "invalid_args", "{message}");
        assert!(message.contains("literal 1 still occurs"), "{message}");
        assert!(!message.contains(printed), "{message}");
        assert_eq!(tree(p), before);
        assert!(holds(p, printed));
    }

    let v = ok(
        p,
        &[
            "compress",
            "--redact-value",
            decoded,
            "--redact-value",
            unicode,
        ],
    );
    assert_eq!(v["data"]["matched"], json!([1, 1]), "{v}");
    assert_eq!(v["data"]["present_before"], json!([true, true]), "{v}");
    assert_absent(p, printed);
    assert_absent(p, unicode);
    assert_absent(p, "quote");
    let comments = ok(p, &["node", "show", &a])["data"]["node"]["comments"].clone();
    assert_eq!(comments[0]["body"], MARKER);
    assert_eq!(comments[1]["body"], MARKER);
}

// (1): a literal that starts with a dash, in the `=` form.
#[test]
fn a_literal_that_starts_with_a_dash_uses_the_equals_form() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    ok(p, &["init", "--store", EDN, "--app", "issue"]);
    let a = node_id(&ok(p, &["create", "one"]));
    let dashed = "--zqdash-9917";
    ok(p, &["comment", &a, "--", &format!("flag {dashed} here")]);
    ok(
        p,
        &["comment", &a, "--", "the option --store is not a secret"],
    );
    assert!(holds(p, dashed));
    let v = ok(p, &["compress", &format!("--redact-value={dashed}")]);
    assert_eq!(v["data"]["matched"], json!([1]), "{v}");
    assert_absent(p, dashed);
    // A literal that reads like a global option is a literal.
    let v = ok(p, &["compress", "--redact-value=--store"]);
    assert_eq!(v["data"]["matched"], json!([1]), "{v}");
    assert!(v["data"]["store"].as_str().unwrap().ends_with("notes.edn"));
    assert_absent(p, "--store");
}

// (h): a plain compress has already dropped an overwritten value.
#[test]
fn an_overwritten_value_is_gone_and_counts_zero() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    ok(p, &["init", "--store", EDN, "--app", "issue"]);
    let a = node_id(&ok(p, &["create", "one"]));
    let set = format!("token={SECRET}");
    ok(p, &["node", "update", &a, "--set-str", &set]);
    ok(p, &["node", "update", &a, "--set-str", "token=rotated"]);
    assert!(holds(p, SECRET));
    let history = copy_dir(p);

    // History held it: present before, nothing to replace.
    let v = ok(history.path(), &["compress", "--redact-value", SECRET]);
    assert_eq!(v["data"]["matched"], json!([0]), "{v}");
    assert_eq!(v["data"]["redacted"], json!(0), "{v}");
    assert_eq!(v["data"]["present_before"], json!([true]), "{v}");
    assert_eq!(v["data"]["positions"], json!([]), "{v}");
    assert_absent(history.path(), SECRET);

    ok(p, &["compress"]);
    assert_absent(p, SECRET);
    let compressed = tree(p);
    let out = raw(p, &["compress", "--redact-value", SECRET]);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["data"]["matched"], json!([0]), "{v}");
    assert_eq!(v["data"]["present_before"], json!([false]), "{v}");
    assert_eq!(v["data"]["rewritten"], json!(false), "{v}");
    assert_eq!(tree(p), compressed);
    assert_eq!(
        ok(p, &["node", "show", &a])["data"]["node"]["props"]["token"],
        "rotated"
    );

    // The human output states the counts and what a zero means.
    let out = support::pim_command()
        .current_dir(p)
        .args(["compress", "--redact-value", SECRET])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("redacted 0 value(s)"), "{text}");
    assert!(
        text.contains("literal 1: 0 value(s) replaced; not present in the files before"),
        "{text}"
    );
    assert!(
        text.contains("A count of 0 does not mean the literal was never stored"),
        "{text}"
    );
    assert!(!text.contains(SECRET), "{text}");
}

// (i): temporary files an interrupted run left beside the store.
#[test]
fn stale_temporary_files_are_removed() {
    let stale = |p: &Path| {
        let names = [
            ".notes.edn.tmp-4242-00000000000000ff",
            ".notes-log.edn.tmp-4242-00000000000000ff",
        ];
        for n in names {
            fs::write(p.join(n), format!("partial {SECRET}")).unwrap();
        }
        // Not a temporary file of this store: left alone.
        fs::write(p.join(".other.edn.tmp-1-aa"), "unrelated").unwrap();
        names
    };
    // The rewriting path.
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    build(p, true, SECRET);
    let neighbor = p.join(".notes.edn.tmp-neighbor.edn");
    ok(
        p,
        &[
            "init",
            "--store",
            "edn:.notes.edn.tmp-neighbor.edn",
            "--app",
            "issue",
        ],
    );
    let neighbor_before = fs::read(&neighbor).unwrap();
    let names = stale(p);
    let v = ok(p, &["compress", "--redact-value", SECRET]);
    assert_eq!(v["data"]["rewritten"], json!(true));
    for n in names {
        assert!(!p.join(n).exists(), "{n} remains");
    }
    assert!(p.join(".other.edn.tmp-1-aa").exists());
    assert_eq!(fs::read(&neighbor).unwrap(), neighbor_before);
    assert_absent(p, SECRET);

    // Already compressed, nothing matches.
    let names = stale(p);
    assert!(holds(p, SECRET));
    let file = fs::read(files(p).0).unwrap();
    let v = ok(p, &["compress", "--redact-value", SECRET]);
    assert_eq!(v["data"]["rewritten"], json!(false), "{v}");
    assert_eq!(v["data"]["matched"], json!([0]), "{v}");
    for n in names {
        assert!(!p.join(n).exists(), "{n} remains");
    }
    assert_eq!(fs::read(files(p).0).unwrap(), file);
    assert_eq!(fs::read(&neighbor).unwrap(), neighbor_before);
    assert_absent(p, SECRET);
}

// (5): a sidecar left by a kill between the rename and its removal.
#[test]
fn a_rerun_removes_a_sidecar_left_after_the_rename() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    let built = build(p, true, SECRET);
    let (file, log) = files(p);
    let old_log = fs::read(&log).unwrap();
    ok(p, &["compress", "--redact-value", SECRET]);
    assert_absent(p, SECRET);
    let redacted = fs::read(&file).unwrap();

    // The crash: the redacted store file is in place, the sidecar is not
    // yet removed and still holds the value.
    fs::write(&log, &old_log).unwrap();
    assert!(matches!(content(p).sidecar, Sidecar::Folded(_)));
    assert!(holds(p, SECRET));
    // A reader ignores the sidecar and shows the redacted state.
    assert_marked(&ok(p, &["node", "show", &built.live])["data"]["node"]);
    assert_eq!(fs::read(&log).unwrap(), old_log);

    // The rerun finishes the removal.
    let v = ok(p, &["compress", "--redact-value", SECRET]);
    assert_eq!(v["data"]["matched"], json!([0]), "{v}");
    assert_eq!(v["data"]["present_before"], json!([true]), "{v}");
    assert_eq!(v["data"]["sidecar_removed"], json!(true), "{v}");
    assert!(!log.exists());
    assert_eq!(fs::read(&file).unwrap(), redacted);
    assert_absent(p, SECRET);

    // So does the next write of any command.
    fs::write(&log, &old_log).unwrap();
    ok(p, &["create", "next"]);
    // This store journals to a sidecar: the stale one is replaced by a
    // new one that continues the store file.
    assert!(matches!(content(p).sidecar, Sidecar::Live(_)));
    assert_absent(p, SECRET);
}

// (j): export, offline inspection and import of the redacted store.
#[test]
fn an_export_of_the_redacted_store_holds_no_literal() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    let built = build(p, false, SECRET);
    ok(p, &["compress", "--redact-value", SECRET]);
    ok(p, &["graph", "export", "file:backup.edn"]);
    assert!(!has(&fs::read(p.join("backup.edn")).unwrap(), SECRET));
    assert_absent(p, SECRET);
    for store in ["offline:backup.edn", "offline:notes.edn"] {
        let shown = ok(p, &["--store", store, "node", "show", &built.live]);
        assert_marked(&shown["data"]["node"]);
    }

    let restored = tempfile::tempdir().unwrap();
    let r = restored.path();
    fs::copy(p.join("backup.edn"), r.join("backup.edn")).unwrap();
    ok(r, &["--store", EDN, "graph", "import", "file:backup.edn"]);
    assert_absent(r, SECRET);
    let shown = ok(r, &["--store", EDN, "node", "show", &built.live]);
    assert_marked(&shown["data"]["node"]);
}

// (k): arguments that are refused.
#[test]
fn bad_literals_and_values_files_are_invalid_args() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    build(p, false, SECRET);
    let before = tree(p);
    fs::write(p.join("latin1.txt"), b"caf\xe9\n").unwrap();
    fs::write(p.join("empty.txt"), b"\xef\xbb\xbf\r\n\n").unwrap();
    fs::create_dir(p.join("folder")).unwrap();
    for args in [
        &["compress", "--redact-value="][..],
        &["compress", "--redact-value", SECRET, "--redact-value", ""][..],
        &["compress", "--redact-value", "pim"][..],
        &["compress", "--redact-value", "[pim:redacted]"][..],
        &[
            "compress",
            "--redact-value",
            SECRET,
            "--redact-value",
            "redacted",
        ][..],
        &["compress", "--redact-values-file", "missing.txt"][..],
        &["compress", "--redact-values-file", "folder"][..],
        &["compress", "--redact-values-file", "latin1.txt"][..],
        &["compress", "--redact-values-file", "empty.txt"][..],
        &[
            "compress",
            "--redact-value",
            SECRET,
            "--redact-values-file",
            "missing.txt",
        ][..],
    ] {
        let (code, message) = refused(p, args);
        assert_eq!(code, "invalid_args", "{args:?}: {message}");
        assert!(!message.contains(SECRET), "{args:?}: {message}");
    }
    for extra in ["latin1.txt", "empty.txt"] {
        fs::remove_file(p.join(extra)).unwrap();
    }
    fs::remove_dir(p.join("folder")).unwrap();
    assert_eq!(tree(p), before);

    // The help says what a command line exposes and what is matched.
    let help = support::pim_command()
        .args(["compress", "--help"])
        .output()
        .unwrap();
    let help = String::from_utf8(help.stdout).unwrap();
    for needle in [
        "--redact-value <TEXT>",
        "--redact-values-file <FILE>",
        "process list",
        "shell history",
        "base64",
        "--redact-value=TEXT",
    ] {
        assert!(help.contains(needle), "{needle}: {help}");
    }
    let prime = support::pim_command().arg("prime").output().unwrap();
    let prime = String::from_utf8(prime.stdout).unwrap();
    assert!(
        prime.contains(
            "compress [PATH] [--log inline|sidecar] [--redact-value TEXT]... \
             [--redact-values-file FILE]"
        ),
        "{prime}"
    );
}

// (l): no redaction for a Ladybug store.
#[test]
fn redaction_is_refused_on_a_ladybug_store() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    for store in ["ladybug-memory:", "ladybug:store"] {
        let (code, message) = refused(p, &["--store", store, "compress", "--redact-value", SECRET]);
        assert_eq!(code, "unsupported", "{store}: {message}");
        assert!(!message.contains(SECRET), "{message}");
    }
    assert_eq!(fs::read_dir(p).unwrap().count(), 0, "nothing is created");
}
