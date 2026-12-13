//! `pim compress` and `--compress-on-close` through the CLI (ADR 0021,
//! plan `edn-file-journal`, task `compress`): the store file is rewritten
//! as its current state and the effective graph does not change. Stores
//! are tempdir stores; cwd is explicit.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use pim_core::gate::{self, Condition, GateSpec};
use pim_core::{Namespace, Props, ReplicaId};
use pim_document::store_file::{LogMode, Sidecar, StoreContent, read_store};
use serde_json::{Value, json};

const EDN: &str = "edn:notes.edn";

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

/// Run a command that must be refused; its error code.
fn refused(cwd: &Path, args: &[&str]) -> String {
    let (code, v) = pim(cwd, args);
    assert_ne!(code, 0, "pim {args:?} was not refused: {v}");
    v["error"]["code"].as_str().unwrap().to_string()
}

fn node_id(v: &Value) -> String {
    v["data"]["node"]["id"].as_str().unwrap().to_string()
}

fn files(dir: &Path) -> (PathBuf, PathBuf) {
    (dir.join("notes.edn"), dir.join("notes-log.edn"))
}

/// The store file and its sidecar, validated together.
fn content(dir: &Path) -> StoreContent {
    let (file, log) = files(dir);
    let sidecar = fs::read(&log).ok();
    read_store(&fs::read(&file).unwrap(), sidecar.as_deref())
        .unwrap_or_else(|e| panic!("the store does not validate: {e:?}"))
}

/// The store file holds its state only: a snapshot, no command forms, and
/// there is no sidecar.
fn assert_state_only(dir: &Path) {
    let c = content(dir);
    assert!(c.file.snapshot.is_some(), "no snapshot");
    assert!(c.file.commands.is_empty(), "command forms remain");
    assert!(!files(dir).1.exists(), "the sidecar remains");
    let text = fs::read_to_string(files(dir).0).unwrap();
    assert!(!text.contains("\n(command "), "command forms remain");
    let temps: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.contains(".tmp-"))
        .collect();
    assert!(temps.is_empty(), "{temps:?}");
}

/// Ids a scripted store hands to later steps.
struct Built {
    a: String,
    b: String,
    c: String,
    doomed: String,
    gate: String,
    run: String,
}

/// A store built by a sequence with closes, reopens, label and edge
/// removal, null prop writes, comments, a gate resolution, a tombstone,
/// two more namespaces and a process run.
fn build(cwd: &Path, sidecar: bool) -> Built {
    let mut init = vec!["init", "--store", EDN, "--app", "issue"];
    if sidecar {
        init.push("--sidecar-log");
    }
    ok(cwd, &init);
    let a = node_id(&ok(cwd, &["create", "first task", "--priority", "p1"]));
    let b = node_id(&ok(cwd, &["create", "second task", "--needs", &a]));
    let c = node_id(&ok(cwd, &["create", "third task"]));
    let doomed = node_id(&ok(cwd, &["create", "doomed"]));
    ok(cwd, &["claim", &a]);
    ok(cwd, &["close", &a, "--reason", "done"]);
    ok(cwd, &["reopen", &a]);
    ok(cwd, &["close", &c, "--reason", "not needed"]);
    ok(cwd, &["label", "add", &b, "late"]);
    ok(cwd, &["label", "add", &b, "keep"]);
    ok(cwd, &["label", "rm", &b, "late"]);
    let edge = ok(cwd, &["edge", "add", &c, &a, "--type", "related"]);
    ok(cwd, &["edge", "add", &c, &b, "--type", "discovered-from"]);
    let listed = ok(cwd, &["edge", "list", &c]);
    let related = listed["data"]["edges"]
        .as_array()
        .unwrap_or_else(|| panic!("edges: {listed} after {edge}"))
        .iter()
        .find(|e| e["type"] == "related" || e["ty"] == "related")
        .unwrap_or_else(|| panic!("no related edge: {listed}"))["id"]
        .as_str()
        .unwrap()
        .to_string();
    ok(cwd, &["edge", "rm", &c, &related]);
    ok(
        cwd,
        &[
            "node",
            "update",
            &b,
            "--set",
            "note=draft",
            "--set",
            "size=3",
        ],
    );
    ok(cwd, &["node", "update", &b, "--set", "note=null"]);
    ok(cwd, &["comment", &b, "a remark"]);
    ok(cwd, &["comment", &a, "another remark"]);
    ok(
        cwd,
        &[
            "ref",
            "add",
            &b,
            "--kind",
            "url",
            "--target",
            "https://example.invalid/x",
        ],
    );

    // A gate, seeded through the library (the CLI has no verb for it),
    // then resolved through the issue app.
    let gate = {
        let mut store = pim_app::edn::open(
            &cwd.join("notes.edn"),
            ReplicaId::new("local"),
            pim_app::OpenMode::Existing,
            std::time::Duration::from_secs(10),
            false,
        )
        .unwrap();
        let spec = GateSpec::single(Condition::approver("alice"));
        let props = Props::from([("title".to_string(), json!("sign-off"))]);
        let m = gate::create_gate(&spec, props).unwrap();
        store
            .apply(&Namespace::new("local"), vec![m])
            .unwrap()
            .created[0]
            .to_hex()
    };
    let resolved = ok(cwd, &["resolve", &gate, "--by", "alice"]);
    assert_eq!(resolved["data"]["closed_now"], true, "{resolved}");

    ok(cwd, &["node", "rm", &doomed, "--yes"]);

    ok(cwd, &["namespace", "create", "other"]);
    ok(
        cwd,
        &[
            "--namespace",
            "other",
            "node",
            "create",
            "--kind",
            "note",
            "--prop",
            "title=elsewhere",
        ],
    );

    let definition =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/tutorial/publication.edn");
    fs::copy(definition, cwd.join("a.edn")).unwrap();
    ok(cwd, &["graph", "mount", "file:a.edn", "--as", "pub-a"]);
    let started = ok(
        cwd,
        &["--namespace", "reviews", "run", "start", "pub-a#publish"],
    );
    let run = started["data"]["run"].as_str().unwrap().to_string();
    let occurrence = started["data"]["actionable"][0]["occurrence"]
        .as_str()
        .unwrap()
        .to_string();
    ok(
        cwd,
        &["--namespace", "reviews", "run", "claim", &occurrence],
    );
    ok(
        cwd,
        &[
            "--namespace",
            "reviews",
            "run",
            "complete",
            &occurrence,
            "--result",
            "\"done\"",
        ],
    );
    Built {
        a,
        b,
        c,
        doomed,
        gate,
        run,
    }
}

/// The JSON of every read verb: node list and, for every node, node show,
/// edge list in both directions and ref list, in every namespace; ready
/// --explain, namespace list, app list, prime, run show, graph mounts and
/// the gate.
fn reads(cwd: &Path, built: &Built, runs: &[&str]) -> Vec<(String, Value)> {
    let mut out: Vec<(String, Value)> = Vec::new();
    let mut read = |args: &[&str]| -> Value {
        let v = ok(cwd, args);
        out.push((args.join(" "), v.clone()));
        v
    };
    for ns in ["local", "other", "reviews"] {
        let listed = read(&["--namespace", ns, "node", "list"]);
        let mut ids: Vec<String> = listed["data"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["id"].as_str().unwrap().to_string())
            .collect();
        assert!(!ids.is_empty(), "{ns} is empty");
        // Listing order follows creation time; visit nodes in id order.
        ids.sort();
        if ns == "local" {
            // The tombstone is inspected by its full id.
            assert!(!ids.contains(&built.doomed));
            ids.push(built.doomed.clone());
            for id in [&built.a, &built.b, &built.c, &built.gate] {
                assert!(ids.contains(id), "{id} is not listed");
            }
        }
        for id in &ids {
            read(&["--namespace", ns, "node", "show", id]);
            if id == &built.doomed {
                continue;
            }
            read(&["--namespace", ns, "edge", "list", id]);
            read(&["--namespace", ns, "edge", "list", id, "--incoming"]);
            read(&["--namespace", ns, "ref", "list", id]);
        }
    }
    read(&["node", "list", "--prop", "status=closed"]);
    read(&["ready", "--explain"]);
    read(&["gate", &built.gate]);
    read(&["namespace", "list"]);
    read(&["app", "list"]);
    read(&["prime"]);
    read(&["graph", "mounts"]);
    for run in std::iter::once(built.run.as_str()).chain(runs.iter().copied()) {
        read(&["--namespace", "reviews", "run", "show", run]);
    }
    out
}

fn assert_same(got: &[(String, Value)], expected: &[(String, Value)], what: &str) {
    let names = |v: &[(String, Value)]| v.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>();
    let (g, e) = (names(got), names(expected));
    if let Some(i) = g.iter().zip(&e).position(|(a, b)| a != b) {
        panic!("{what}: read {i} is `{}`, expected `{}`", g[i], e[i]);
    }
    assert_eq!(g.len(), e.len(), "{what}: different number of reads");
    for ((name, g), (_, e)) in got.iter().zip(expected) {
        assert_eq!(g, e, "{what}: `{name}` differs");
    }
}

/// Drop the store path and wall-clock values, and the order they give.
fn scrub(v: &Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(
            m.iter()
                .filter(|(k, _)| k.as_str() != "store")
                .map(|(k, v)| (k.clone(), scrub(v)))
                .collect(),
        ),
        // `node list` orders by creation time, then id: nodes that one
        // command creates may share a millisecond in one store and not in
        // the other, so listed nodes are compared in id order.
        Value::Array(a) => {
            let mut items: Vec<Value> = a.iter().map(scrub).collect();
            if !items.is_empty() && items.iter().all(|i| i["id"].is_string()) {
                items.sort_by(|x, y| x["id"].as_str().cmp(&y["id"].as_str()));
            }
            Value::Array(items)
        }
        Value::Number(n) if n.as_u64().is_some_and(|n| n >= 1_000_000_000_000) => json!(0),
        other => other.clone(),
    }
}

fn copy_store(from: &Path, to: &Path) {
    for name in ["notes.edn", "notes-log.edn", "a.edn"] {
        if from.join(name).exists() {
            fs::copy(from.join(name), to.join(name)).unwrap();
        }
    }
    fs::create_dir(to.join(".pim")).unwrap();
    fs::copy(from.join(".pim/pim.json"), to.join(".pim/pim.json")).unwrap();
}

#[test]
fn compress_keeps_every_read_and_drops_every_command() {
    for sidecar in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let built = build(p, sidecar);
        let before = reads(p, &built, &[]);
        let was = content(p);
        assert_eq!(files(p).1.exists(), sidecar);
        let folded = was.commands().count();
        let events: usize = was.commands().map(|c| c.events.len()).sum();
        let bytes: u64 = [files(p).0, files(p).1]
            .iter()
            .filter_map(|f| fs::metadata(f).ok())
            .map(|m| m.len())
            .sum();

        let report = ok(p, &["compress"]);
        let d = &report["data"];
        assert_eq!(d["commands"], json!(folded), "{report}");
        assert_eq!(d["events"], json!(events), "{report}");
        assert_eq!(d["bytes_before"], json!(bytes), "{report}");
        assert_eq!(
            d["bytes_after"],
            json!(fs::metadata(files(p).0).unwrap().len())
        );
        assert_eq!(d["sidecar_removed"], json!(sidecar));
        assert_eq!(d["log"], if sidecar { "sidecar" } else { "inline" });
        assert!(folded > 25, "{folded}");

        assert_state_only(p);
        let now = content(p);
        let snapshot = now.file.snapshot.as_ref().unwrap();
        assert_eq!(d["records"], json!(snapshot.base.records.len()));
        assert_eq!(now.file.header, was.file.header, "id and :log are kept");
        assert_eq!(snapshot.head, was.head(), "the chain continues");
        assert_eq!(snapshot.seq, was.seq());
        assert_same(&reads(p, &built, &[]), &before, "after compress");

        // Compressing again changes nothing.
        let once = fs::read(files(p).0).unwrap();
        let again = ok(p, &["compress"]);
        assert_eq!(again["data"]["commands"], json!(0));
        assert_eq!(fs::read(files(p).0).unwrap(), once);
        assert_same(&reads(p, &built, &[]), &before, "after compressing twice");
    }
}

#[test]
fn a_compressed_copy_and_its_original_stay_equal_under_the_same_commands() {
    for sidecar in [false, true] {
        let original = tempfile::tempdir().unwrap();
        let built = build(original.path(), sidecar);
        let compressed = tempfile::tempdir().unwrap();
        copy_store(original.path(), compressed.path());
        ok(compressed.path(), &["compress"]);
        assert_state_only(compressed.path());

        let further = |cwd: &Path| -> Vec<(String, Value)> {
            let mut out = Vec::new();
            let mut write = |args: &[&str]| -> Value {
                let v = ok(cwd, args);
                out.push((args.join(" "), scrub(&v)));
                v
            };
            let n = node_id(&write(&["create", "after", "--needs", &built.b]));
            write(&["edge", "add", &n, &built.a, "--type", "related"]);
            write(&[
                "ref",
                "add",
                &n,
                "--kind",
                "url",
                "--target",
                "https://example.invalid/y",
            ]);
            write(&["comment", &n, "a later remark"]);
            write(&["label", "add", &built.b, "late"]);
            write(&["node", "update", &built.b, "--set", "note=again"]);
            write(&["reopen", &built.c]);
            write(&["close", &built.a, "--reason", "finally"]);
            write(&[
                "--namespace",
                "other",
                "node",
                "create",
                "--kind",
                "note",
                "--prop",
                "title=more",
            ]);
            let started = write(&["--namespace", "reviews", "run", "start", "pub-a#publish"]);
            let run = started["data"]["run"].as_str().unwrap().to_string();
            let occurrence = started["data"]["actionable"][0]["occurrence"]
                .as_str()
                .unwrap()
                .to_string();
            write(&["--namespace", "reviews", "run", "claim", &occurrence]);
            out.push(("new ids".into(), json!([n, run, occurrence])));
            out.extend(
                reads(cwd, &built, &[&run])
                    .into_iter()
                    .map(|(name, v)| (name, scrub(&v))),
            );
            out
        };
        let expected = further(original.path());
        let got = further(compressed.path());
        assert_same(&got, &expected, "compressed copy");
        // The compressed copy journals where its header says.
        assert_eq!(files(compressed.path()).1.exists(), sidecar);
        assert!(content(original.path()).commands().count() > 30);
        assert_eq!(content(compressed.path()).commands().count(), 11);
    }
}

#[test]
fn a_sidecar_left_by_a_crash_after_the_rename_is_ignored_then_removed() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    let (file, log) = files(p);
    ok(p, &["init", "--store", EDN, "--app", "issue"]);
    let a = node_id(&ok(p, &["create", "inline"]));
    ok(p, &["create", "in the log", "--sidecar-log"]);
    ok(p, &["close", &a, "--reason", "done"]);
    let old_log = fs::read(&log).unwrap();
    let before = ok(p, &["node", "list"]);

    ok(p, &["compress"]);
    assert_state_only(p);
    let compressed = fs::read(&file).unwrap();
    // The crash: the new store file is in place, the old sidecar is still there.
    fs::write(&log, &old_log).unwrap();
    assert!(matches!(content(p).sidecar, Sidecar::Folded(_)));

    // A reader shows the same state and removes nothing.
    assert_eq!(ok(p, &["node", "list"]), before);
    assert_eq!(fs::read(&log).unwrap(), old_log);
    assert_eq!(fs::read(&file).unwrap(), compressed);

    // The next write removes the stale sidecar and appends to the store file.
    ok(p, &["reopen", &a]);
    assert!(!log.exists());
    let now = content(p);
    assert_eq!(now.file.commands.len(), 1);
    assert!(fs::read(&file).unwrap().starts_with(&compressed));
    assert_eq!(
        ok(p, &["node", "list", "--prop", "status=open"])["data"]["count"],
        json!(2)
    );
}

#[test]
fn a_store_that_fails_validation_is_not_compressed() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    let (file, log) = files(p);
    ok(p, &["init", "--store", EDN, "--app", "issue"]);
    ok(p, &["create", "kept"]);
    ok(p, &["create", "in the log", "--sidecar-log"]);
    let good = fs::read(&file).unwrap();
    let good_log = fs::read(&log).unwrap();
    let names = |p: &Path| {
        let mut v: Vec<String> = fs::read_dir(p)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        v.sort();
        v
    };
    let listing = names(p);

    let second_line = good.iter().position(|b| *b == b'\n').unwrap() + 1;
    let mut flipped = good.clone();
    flipped[second_line + 120] ^= 0x01;
    fs::write(&file, &flipped).unwrap();
    assert_eq!(refused(p, &["compress"]), "wal_error");
    assert_eq!(
        refused(p, &["compress", "notes.edn", "--log", "inline"]),
        "wal_error"
    );
    assert_eq!(fs::read(&file).unwrap(), flipped);
    assert_eq!(fs::read(&log).unwrap(), good_log);
    assert_eq!(names(p), listing);

    // A damaged sidecar refuses it as well.
    fs::write(&file, &good).unwrap();
    let mut bad_log = good_log.clone();
    let at = bad_log.len() - 40;
    bad_log[at] ^= 0x01;
    fs::write(&log, &bad_log).unwrap();
    assert_eq!(refused(p, &["compress"]), "wal_error");
    assert_eq!(fs::read(&file).unwrap(), good);
    assert_eq!(fs::read(&log).unwrap(), bad_log);
    assert_eq!(names(p), listing);

    fs::write(&log, &good_log).unwrap();
    ok(p, &["compress"]);
    assert_state_only(p);
}

#[cfg(unix)]
#[test]
fn compressing_through_a_symlink_rewrites_the_file_it_points_to() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    ok(p, &["init", "--store", EDN, "--app", "issue"]);
    ok(p, &["create", "kept"]);
    let real = fs::canonicalize(p.join("notes.edn")).unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let link = elsewhere.path().join("link.edn");
    std::os::unix::fs::symlink(&real, &link).unwrap();

    // By path argument, from another directory.
    let report = ok(elsewhere.path(), &["compress", "link.edn"]);
    assert_eq!(
        report["data"]["store"],
        json!(format!("edn:{}", real.display()))
    );
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_link(&link).unwrap(), real);
    assert_state_only(p);
    let names: Vec<String> = fs::read_dir(elsewhere.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names, ["link.edn"]);

    // By locator.
    ok(p, &["create", "more"]);
    assert_eq!(content(p).file.commands.len(), 1);
    ok(elsewhere.path(), &["--store", "edn:link.edn", "compress"]);
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_state_only(p);
    assert_eq!(ok(p, &["node", "list"])["data"]["count"], json!(2));
}

#[test]
fn compress_log_changes_where_later_commands_go() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    let (file, log) = files(p);
    ok(p, &["init", "--store", EDN, "--app", "issue"]);
    ok(p, &["create", "one"]);

    let report = ok(p, &["compress", "--log", "sidecar"]);
    assert_eq!(report["data"]["log"], "sidecar");
    assert_state_only(p);
    assert_eq!(content(p).file.header.log, LogMode::Sidecar);
    let compressed = fs::read(&file).unwrap();

    // The next write creates the sidecar and leaves the store file alone.
    ok(p, &["create", "two"]);
    assert_eq!(fs::read(&file).unwrap(), compressed);
    let Sidecar::Live(sidecar) = content(p).sidecar else {
        panic!("no live sidecar")
    };
    assert_eq!(sidecar.commands.len(), 1);
    assert_eq!(sidecar.header.base, content(p).file.head());

    // And back: the sidecar is folded and later commands are inline.
    let report = ok(p, &["compress", "--log", "inline"]);
    assert_eq!(report["data"]["log"], "inline");
    assert_eq!(report["data"]["sidecar_removed"], true);
    assert_state_only(p);
    assert_eq!(content(p).file.header.log, LogMode::Inline);
    ok(p, &["create", "three"]);
    assert!(!log.exists());
    assert_eq!(content(p).file.commands.len(), 1);
    assert_eq!(ok(p, &["node", "list"])["data"]["count"], json!(3));

    assert_eq!(refused(p, &["compress", "--log", "both"]), "invalid_args");
}

#[test]
fn compress_on_close_leaves_a_state_only_file_after_each_command() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    // `init` appends several commands on one handle; the compression runs
    // once the handle is closed, and a read then shows the whole result.
    ok(
        p,
        &[
            "--compress-on-close",
            "init",
            "--store",
            EDN,
            "--app",
            "issue",
        ],
    );
    assert_state_only(p);
    let namespaces = ok(p, &["namespace", "list"]);
    assert_eq!(namespaces["data"]["namespaces"][0]["namespace"], "local");
    assert_eq!(namespaces["data"]["namespaces"][0]["default"], true);
    let apps = ok(p, &["app", "list"]);
    assert!(apps.to_string().contains("issue"), "{apps}");

    // An app verb (its globals come from the argv pre-scan).
    let a = node_id(&ok(p, &["create", "first", "--compress-on-close"]));
    assert_state_only(p);
    // Generic verbs, in either position.
    ok(
        p,
        &[
            "--compress-on-close",
            "node",
            "update",
            &a,
            "--set",
            "note=x",
        ],
    );
    assert_state_only(p);
    ok(p, &["comment", &a, "a remark", "--compress-on-close"]);
    assert_state_only(p);
    // With a sidecar requested as well: the command is folded at once.
    ok(
        p,
        &["create", "second", "--sidecar-log", "--compress-on-close"],
    );
    assert_state_only(p);
    // Without the option commands accumulate again.
    ok(p, &["close", &a, "--reason", "done"]);
    assert_eq!(content(p).file.commands.len(), 1);
    // A read with the option compresses too.
    let listed = ok(p, &["node", "list", "--compress-on-close"]);
    assert_eq!(listed["data"]["count"], json!(2));
    assert_state_only(p);
    let shown = ok(p, &["node", "show", &a]);
    assert_eq!(shown["data"]["node"]["props"]["note"], "x");
    assert_eq!(shown["data"]["node"]["status"], "closed");

    // A failed command is not followed by a compression.
    ok(p, &["reopen", &a]);
    let with_command = fs::read(files(p).0).unwrap();
    assert_eq!(
        refused(p, &["node", "show", "abcdefabcdef", "--compress-on-close"]),
        "not_found"
    );
    assert_eq!(fs::read(files(p).0).unwrap(), with_command);
}

#[cfg(unix)]
#[test]
fn a_failed_compress_on_close_is_a_warning_and_the_command_stands() {
    use std::os::unix::fs::PermissionsExt;
    let outer = tempfile::tempdir().unwrap();
    let p = outer.path().join("work");
    fs::create_dir(&p).unwrap();
    ok(&p, &["init", "--store", EDN, "--app", "issue"]);
    let a = node_id(&ok(&p, &["create", "kept"]));
    let before = content(&p).file.commands.len();

    // The directory takes no new files: the append works, the rewrite cannot.
    fs::set_permissions(&p, fs::Permissions::from_mode(0o555)).unwrap();
    let out = raw(&p, &["--compress-on-close", "node", "close", &a]);
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(out.status.success(), "{out:?}");
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(v["data"]["node"]["status"], "closed");
    let warning = String::from_utf8(out.stderr).unwrap();
    assert!(
        warning.contains("warning: --compress-on-close"),
        "stderr: {warning}"
    );
    let now = content(&p);
    assert!(now.file.snapshot.is_none());
    assert_eq!(now.file.commands.len(), before + 1);
}

#[test]
fn compress_with_a_path_does_not_resolve_the_store() {
    // With a path, `pim compress` acts on that file and does not resolve
    // the store, so a `--store` that does not resolve (the retired `git:`
    // scheme) is not an error.
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    ok(p, &["--store", EDN, "namespace", "create", "work"]);
    assert_eq!(
        refused(p, &["--store", "git:/nowhere", "compress"]),
        "unsupported"
    );
    let v = ok(p, &["--store", "git:/nowhere", "compress", "notes.edn"]);
    let file = fs::canonicalize(files(p).0).unwrap();
    let store = format!("edn:{}", file.display());
    assert_eq!(v["data"]["store"], store.as_str(), "{v}");
    assert_state_only(p);
}

#[test]
fn compress_is_refused_where_it_does_not_apply() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    assert_eq!(
        refused(p, &["--store", "ladybug-memory:", "compress"]),
        "unsupported"
    );
    for rest in [
        &["namespace", "create", "work"][..],
        &["create", "a task"][..],
        &["node", "list", "--namespace", "work"][..],
    ] {
        let args: Vec<&str> = ["--store", "ladybug-memory:", "--compress-on-close"]
            .iter()
            .chain(rest)
            .copied()
            .collect();
        assert_eq!(refused(p, &args), "unsupported", "{args:?}");
    }
    assert_eq!(refused(p, &["--store", EDN, "compress"]), "not_found");
    assert_eq!(refused(p, &["compress", "notes.edn"]), "not_found");
    assert_eq!(refused(p, &["compress", "notes-log.edn"]), "invalid_args");
    assert_eq!(fs::read_dir(p).unwrap().count(), 0, "nothing is created");

    // `pim prime` and `pim --help` name the verb and the option.
    let prime = ok(p, &["prime"]);
    let has = |list: &str, name: &str| {
        prime["data"][list]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["name"].as_str().unwrap().starts_with(name))
    };
    assert!(has("global_options", "--compress-on-close"), "{prime}");
    assert!(has("commands", "compress"), "{prime}");
    let help = support::pim_command()
        .current_dir(p)
        .arg("--help")
        .output()
        .unwrap();
    let help = String::from_utf8(help.stdout).unwrap();
    assert!(
        help.contains("--compress-on-close") && help.contains("compress"),
        "{help}"
    );

    // An app may not define a command named `compress`.
    fs::write(
        p.join("x.toml"),
        "[app]\nname = \"x\"\nversion = 1\n\n[[commands]]\nname = \"compress\"\nbuiltin = \"ready.list\"\n",
    )
    .unwrap();
    let (code, v) = pim(p, &["--store", EDN, "app", "import", "x.toml"]);
    assert_ne!(code, 0, "{v}");
    assert!(
        v["error"]["message"].as_str().unwrap().contains("compress"),
        "{v}"
    );
}
