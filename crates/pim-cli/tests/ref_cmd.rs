//! Issue 2.5: `pim ref add|list|rm` end-to-end on both backends; refs
//! survive a cold rebuild and a git sync. All stores are tempfile stores.

mod support;

use std::path::Path;

use pim_core::{GraphRead, Journal, Mutation, Namespace, NodeId, Props, ReplicaId, Store};
use pim_git::GitJournal;
use serde_json::Value;

/// Translate the legacy `--db P` / `--git P` spelling these tests were
/// written with into the unified `--store ladybug:P|git:P --namespace local`
/// (`--db` named a SQLite file before SQLite was retired; it now names a
/// LadybugDB store directory).
fn translate(args: &[&str]) -> Vec<String> {
    let mut out = vec!["--namespace".to_string(), "local".to_string()];
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--db" => out.extend(["--store".into(), format!("ladybug:{}", it.next().unwrap())]),
            "--git" => out.extend(["--store".into(), format!("git:{}", it.next().unwrap())]),
            other => out.push(other.to_string()),
        }
    }
    out
}

fn pim(args: &[&str]) -> (i32, Value) {
    let scratch = tempfile::tempdir().unwrap();
    let out = support::pim_command()
        .current_dir(scratch.path())
        .arg("--json")
        .args(translate(args))
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout is not JSON ({e}): {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    });
    (out.status.code().unwrap(), v)
}

fn ok(args: &[&str]) -> Value {
    let (code, v) = pim(args);
    assert_eq!(code, 0, "pim {args:?}: {v}");
    assert_eq!(v["ok"], true);
    v["data"].clone()
}

fn seed<J: Journal>(journal: J) -> NodeId {
    let mut s = Store::new(journal, ReplicaId::new("seed"));
    s.apply(
        &Namespace::new("local"),
        vec![Mutation::create(
            "issue",
            Props::from([("title".into(), serde_json::json!("has refs"))]),
        )],
    )
    .unwrap()
    .created[0]
}

fn targets(data: &Value) -> Vec<String> {
    let mut t: Vec<String> = data["refs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["target"].as_str().unwrap().to_owned())
        .collect();
    t.sort();
    t
}

/// Drive add/list/rm against one store; `store` is `["--db", p]` or
/// `["--git", p]`. Returns the id of the ref left in place.
fn add_list_rm(store: &[&str], node: &NodeId, backend: &str) -> String {
    let prefix = &node.to_hex()[..12];
    let with = |args: &[&str]| -> Vec<String> {
        args.iter()
            .chain(store.iter())
            .map(|s| (*s).to_owned())
            .collect()
    };
    let call = |args: &[&str]| {
        let v = with(args);
        ok(&v.iter().map(String::as_str).collect::<Vec<_>>())
    };

    let d = call(&[
        "ref",
        "add",
        prefix,
        "--kind",
        "url",
        "--target",
        "https://example.invalid/spec",
        "--role",
        "source",
    ]);
    assert_eq!(d["backend"], backend);
    assert_eq!(d["node"], node.to_hex());
    assert_eq!(d["added"]["kind"], "url");
    assert_eq!(d["added"]["role"], "source");
    let keep = d["added"]["id"].as_str().unwrap().to_owned();

    let d = call(&["ref", "add", prefix, "--kind", "ticket", "--target", "T-42"]);
    assert_eq!(d["added"]["kind"], serde_json::json!({"custom": "ticket"}));
    let drop_id = d["added"]["id"].as_str().unwrap().to_owned();

    let d = call(&["ref", "list", prefix]);
    assert_eq!(targets(&d), vec!["T-42", "https://example.invalid/spec"]);

    let d = call(&["ref", "rm", prefix, &drop_id[..12]]);
    assert_eq!(d["removed"], drop_id);
    assert_eq!(targets(&d), vec!["https://example.invalid/spec"]);

    // Errors: unknown ref, unknown node, bad kind.
    let v = with(&["ref", "rm", prefix, &drop_id[..12]]);
    let (code, e) = pim(&v.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!((code, e["error"]["code"].as_str()), (3, Some("not_found")));
    let v = with(&["ref", "list", "ffffffffffff"]);
    let (code, _) = pim(&v.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!(code, 3);
    let v = with(&["ref", "add", prefix, "--kind", "custom:", "--target", "x"]);
    let (code, _) = pim(&v.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!(code, 2);

    keep
}

#[test]
fn external_ref_cli_ladybug_survives_rebuild() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("store");
    let node = {
        let st =
            pim_ladybug::LadybugStore::create(&db, &pim_ladybug::EngineConfig::default()).unwrap();
        let mut s = st.session(ReplicaId::new("seed")).unwrap();
        s.apply(
            &Namespace::new("local"),
            vec![Mutation::create(
                "issue",
                Props::from([("title".into(), serde_json::json!("has refs"))]),
            )],
        )
        .unwrap()
        .created[0]
    };
    let db_s = db.to_str().unwrap();

    let keep = add_list_rm(&["--db", db_s], &node, "ladybug");

    // Cold verified rebuild through the library: the graph rebuilt from the
    // original events carries exactly the surviving ref.
    support::stop_owner(&db);
    let st = pim_ladybug::LadybugStore::open(&db, &pim_ladybug::EngineConfig::default()).unwrap();
    st.rebuild().unwrap();
    let got = st
        .session(ReplicaId::new("r"))
        .unwrap()
        .node(&node)
        .unwrap()
        .unwrap();
    let refs = &got.refs;
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].id.to_hex(), keep);
    assert_eq!(refs[0].target, "https://example.invalid/spec");
    assert_eq!(refs[0].role.as_deref(), Some("source"));

    // Missing store is not_found, not silently created.
    let (code, _) = pim(&["ref", "list", "ab", "--db", "/nonexistent/store"]);
    assert_eq!(code, 3);
}

#[test]
fn external_ref_cli_git_survives_rebuild_and_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("central.git");
    let node = seed(GitJournal::central(&repo).unwrap());
    let repo_s = repo.to_str().unwrap();

    let keep = add_list_rm(&["--git", repo_s], &node, "git");

    let ns = Namespace::new("local");
    let j = GitJournal::open(&repo).unwrap();
    // seed + 2 adds + 1 rm = 4 WAL commits.
    assert_eq!(j.event_ids(&ns).unwrap().len(), 4);
    let store = Store::open(j, ReplicaId::new("r")).unwrap();
    let refs = &store.get(&node).unwrap().refs;
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].id.to_hex(), keep);

    // Through a snapshot as well.
    GitJournal::open(&repo)
        .unwrap()
        .snapshot(&ns)
        .unwrap()
        .unwrap();
    let d = ok(&["ref", "list", &node.to_hex(), "--git", repo_s]);
    assert_eq!(targets(&d), vec!["https://example.invalid/spec"]);
}

#[test]
fn external_ref_cli_git_project_local_survives_sync() {
    let dir = tempfile::tempdir().unwrap();
    let remote = dir.path().join("remote.git");
    GitJournal::init_bare(&remote).unwrap();
    let remote_s = remote.to_str().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    let node = seed(GitJournal::init(&a).unwrap());
    GitJournal::init(&b).unwrap();
    let sync = |p: &Path| {
        GitJournal::project_local(p)
            .unwrap()
            .sync(remote_s)
            .unwrap();
    };

    // a: add via the CLI from inside the project (project-local discovery
    // from a subdirectory), then sync; b pulls.
    std::fs::create_dir_all(a.join("sub")).unwrap();
    let a_sub = a.join("sub");
    let a_s = a_sub.to_str().unwrap();
    let d = ok(&[
        "ref",
        "add",
        &node.to_hex(),
        "--kind",
        "commit",
        "--target",
        "deadbeef",
        "--git",
        a_s,
        "--replica",
        "a",
    ]);
    let rid = d["added"]["id"].as_str().unwrap().to_owned();
    sync(&a);
    sync(&b);
    let b_s = b.to_str().unwrap();
    let d = ok(&["ref", "list", &node.to_hex(), "--git", b_s]);
    assert_eq!(targets(&d), vec!["deadbeef"]);
    assert_eq!(d["refs"][0]["id"], rid);

    // b: concurrent add while a removes; after syncing both ways they agree.
    ok(&[
        "ref",
        "add",
        &node.to_hex(),
        "--kind",
        "path",
        "--target",
        "docs/x.md",
        "--git",
        b_s,
        "--replica",
        "b",
    ]);
    ok(&[
        "ref",
        "rm",
        &node.to_hex(),
        &rid,
        "--git",
        a_s,
        "--replica",
        "a",
    ]);
    sync(&a);
    sync(&b);
    sync(&a);
    let da = ok(&["ref", "list", &node.to_hex(), "--git", a_s]);
    let db = ok(&["ref", "list", &node.to_hex(), "--git", b_s]);
    assert_eq!(targets(&da), vec!["docs/x.md"]);
    assert_eq!(da["refs"], db["refs"]);
}
