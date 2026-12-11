//! plan-002 Issues 2.1–2.3: generic node verbs on both store locations
//! (explicit LadybugDB outside Git, and the default EDN store shared by
//! a Git project's worktrees), in bound, unbound and raw modes. Stores are tempfile stores; cwd is explicit.

mod support;

use std::path::Path;

use serde_json::Value;

fn pim(cwd: &Path, args: &[&str]) -> (i32, Value) {
    let out = support::pim_command()
        .current_dir(cwd)
        .env("PIM_ACTOR", "tester")
        .arg("--json")
        .args(args)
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

fn ok(cwd: &Path, args: &[&str]) -> Value {
    let (code, v) = pim(cwd, args);
    assert_eq!(code, 0, "pim {args:?}: {v}");
    v["data"].clone()
}

fn fail(cwd: &Path, args: &[&str]) -> (i32, String) {
    let (code, v) = pim(cwd, args);
    assert_ne!(code, 0, "pim {args:?} should fail: {v}");
    (code, v["error"]["code"].as_str().unwrap().to_string())
}

#[derive(Clone, Copy)]
enum Backend {
    /// An explicitly selected LadybugDB store.
    Ladybug,
    /// The implicit default inside a Git project: the EDN store
    /// under the Git common directory, shared by every worktree.
    GitProject,
}

impl Backend {
    fn store_path(self, dir: &Path) -> std::path::PathBuf {
        match self {
            Backend::Ladybug => dir.join("store"),
            Backend::GitProject => dir.join(".git/pim/store.edn"),
        }
    }
}

/// A store with namespace `local` bound to `app` (or unbound).
fn store(backend: Backend, app: Option<&str>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    if let Backend::GitProject = backend {
        support::git_init(dir.path());
    }
    let mut args = vec!["init"];
    if let Backend::Ladybug = backend {
        args.extend(["--store", "ladybug:store"]);
    }
    if let Some(a) = app {
        args.extend(["--app", a]);
    }
    let d = ok(dir.path(), &args);
    let store = d["store"].as_str().unwrap();
    match backend {
        Backend::Ladybug => assert!(store.starts_with("ladybug:"), "{d}"),
        Backend::GitProject => {
            assert!(
                store.starts_with("edn:") && store.ends_with(".git/pim/store.edn"),
                "{d}"
            );
        }
    }
    dir
}

fn id(data: &Value) -> String {
    data["node"]["id"].as_str().unwrap().to_string()
}

fn bound_create_show(backend: Backend) {
    let dir = store(backend, Some("issue"));
    let d = ok(
        dir.path(),
        &[
            "node",
            "create",
            "--kind",
            "task",
            "--prop",
            "title=Write tests",
            "--label",
            "priority:p1",
        ],
    );
    assert_eq!(d["ns"], "local");
    assert_eq!(d["app"], "issue");
    let n = &d["node"];
    assert_eq!(n["kind"], "task");
    assert_eq!(n["props"]["title"], "Write tests");
    assert_eq!(n["props"]["status"], "open", "initial_status from the spec");
    assert_eq!(n["props"]["app"], "issue");
    assert!(n["props"]["app_hash"].as_str().unwrap().len() == 64);
    assert_eq!(n["labels"][0], "priority:p1");
    for len in 1..12 {
        assert_eq!(
            fail(dir.path(), &["node", "show", &id(&d)[..len]]).1,
            "invalid_args"
        );
    }
    let shown = ok(dir.path(), &["node", "show", &id(&d)[..12]]);
    assert_eq!(shown["node"], d["node"]);
}

fn unbound_create(backend: Backend) {
    let dir = store(backend, None);
    let d = ok(
        dir.path(),
        &[
            "node",
            "create",
            "--kind",
            "anything",
            "--prop",
            "n=5",
            "--prop-str",
            "s=5",
        ],
    );
    assert_eq!(d["app"], Value::Null);
    assert_eq!(d["node"]["props"]["n"], 5, "JSON-then-string parsing");
    assert_eq!(d["node"]["props"]["s"], "5");
    assert!(
        d["node"]["props"].get("app").is_none(),
        "generic mode is unstamped"
    );
}

#[test]
fn node_ladybug_bound_create_and_show() {
    bound_create_show(Backend::Ladybug);
}

#[test]
fn node_git_project_bound_create_and_show() {
    bound_create_show(Backend::GitProject);
}

#[test]
fn node_ladybug_unbound_create() {
    unbound_create(Backend::Ladybug);
}

#[test]
fn node_git_project_unbound_create() {
    unbound_create(Backend::GitProject);
}

#[test]
fn node_raw_bypasses_validation_and_marks_actor() {
    for backend in [Backend::Ladybug, Backend::GitProject] {
        let dir = store(backend, Some("issue"));
        let d = ok(dir.path(), &["node", "create", "--kind", "bogus", "--raw"]);
        let n = &d["node"];
        assert_eq!(n["kind"], "bogus");
        assert!(n["props"].get("app").is_none(), "raw skips stamping");
        {
            let iotas = support::events_in(&backend.store_path(dir.path()), "local");
            let by = iotas
                .last()
                .unwrap()
                .by
                .as_ref()
                .unwrap()
                .as_str()
                .to_string();
            assert_eq!(
                by, "raw:tester",
                "raw writes record the actor as raw:<actor>"
            );
        }
        let (code, err) = fail(dir.path(), &["node", "create", "--kind", "bogus"]);
        assert_eq!((code, err.as_str()), (2, "appspec_violation"));
        // Raw may set the stamp fields explicitly; validated writes may not.
        assert_eq!(
            fail(
                dir.path(),
                &[
                    "node", "create", "--kind", "task", "--prop", "title=x", "--prop", "app=evil"
                ]
            )
            .1,
            "invalid_args"
        );
        let d = ok(
            dir.path(),
            &[
                "node",
                "create",
                "--kind",
                "task",
                "--prop",
                "app=imported",
                "--raw",
            ],
        );
        assert_eq!(d["node"]["props"]["app"], "imported");
    }
}

#[test]
fn appspec_reject_missing_prop_unknown_kind_and_illegal_transition() {
    let dir = store(Backend::Ladybug, Some("issue"));
    // Required prop missing (core path): appspec_violation, exit 2.
    let (code, v) = pim(dir.path(), &["node", "create", "--kind", "task"]);
    assert_eq!(code, 2, "{v}");
    assert_eq!(v["error"]["code"], "appspec_violation");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("missing_required_prop")
    );
    assert_eq!(
        fail(
            dir.path(),
            &["node", "create", "--kind", "nope", "--prop", "title=x"]
        ),
        (2, "appspec_violation".into())
    );
    // deferred -> in_progress is not a declared task transition.
    let t = id(&ok(
        dir.path(),
        &["node", "create", "--kind", "task", "--prop", "title=t"],
    ));
    ok(dir.path(), &["node", "update", &t, "--status", "deferred"]);
    let (code, v) = pim(
        dir.path(),
        &["node", "update", &t, "--status", "in_progress"],
    );
    assert_eq!(code, 2, "{v}");
    assert_eq!(v["error"]["code"], "appspec_violation");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("illegal_transition")
    );
}

#[test]
fn node_ladybug_update_close_reopen_rm() {
    let dir = store(Backend::Ladybug, Some("issue"));
    let t = id(&ok(
        dir.path(),
        &["node", "create", "--kind", "task", "--prop", "title=t"],
    ));
    let d = ok(
        dir.path(),
        &[
            "node",
            "update",
            &t,
            "--status",
            "in_progress",
            "--set",
            "assignee=\"bob\"",
            "--add-label",
            "priority:p2",
        ],
    );
    assert_eq!(d["node"]["effective_status"], "in_progress");
    assert_eq!(d["node"]["props"]["assignee"], "bob");
    assert_eq!(
        fail(dir.path(), &["node", "update", &t, "--set", "app_hash=x"]).1,
        "invalid_args"
    );
    assert_eq!(fail(dir.path(), &["node", "update", &t]).1, "invalid_args");
    let d = ok(dir.path(), &["node", "close", &t, "--reason", "done"]);
    assert_eq!(d["node"]["status"], "closed");
    assert_eq!(d["node"]["close_reason"], "done");
    let d = ok(dir.path(), &["node", "reopen", &t]);
    assert_eq!(d["node"]["effective_status"], "open");
    let d = ok(dir.path(), &["node", "update", &t, "--status", "closed"]);
    assert_eq!(d["node"]["effective_status"], "closed");
    ok(dir.path(), &["node", "reopen", &t]);

    assert_eq!(fail(dir.path(), &["node", "rm", &t]).1, "invalid_args");
    let d = ok(dir.path(), &["node", "rm", &t, "--yes"]);
    assert_eq!(d["node"]["tombstoned"], true);
    // A write to a tombstoned node is a conflict (exit 4).
    assert_eq!(
        fail(dir.path(), &["node", "update", &t, "--set", "x=1"]),
        (4, "conflict".into())
    );
    assert_eq!(
        fail(dir.path(), &["node", "show", "ffffffffffff"]),
        (3, "not_found".into())
    );
}

#[test]
fn node_git_project_list_filters_and_order() {
    let dir = store(Backend::GitProject, Some("issue"));
    let a = id(&ok(
        dir.path(),
        &[
            "node",
            "create",
            "--kind",
            "task",
            "--prop",
            "title=a",
            "--label",
            "priority:p1",
        ],
    ));
    let b = id(&ok(
        dir.path(),
        &["node", "create", "--kind", "epic", "--prop", "title=b"],
    ));
    let c = id(&ok(
        dir.path(),
        &["node", "create", "--kind", "task", "--prop", "title=c"],
    ));
    ok(dir.path(), &["node", "close", &c]);
    ok(dir.path(), &["node", "create", "--kind", "loose", "--raw"]);

    let ids = |args: &[&str]| -> Vec<String> {
        let mut full = vec!["node", "list"];
        full.extend_from_slice(args);
        ok(dir.path(), &full)["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["id"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(ids(&[]).len(), 4);
    assert_eq!(
        ids(&["--kind", "task"]),
        vec![a.clone(), c.clone()],
        "created_at order"
    );
    assert_eq!(ids(&["--label", "priority:p1"]), vec![a.clone()]);
    assert_eq!(ids(&["--open", "--kind", "task"]), vec![a.clone()]);
    assert_eq!(ids(&["--closed"]), vec![c.clone()]);
    assert_eq!(
        ids(&["--status", "open", "--kind", "epic"]),
        vec![b.clone()]
    );
    assert_eq!(ids(&["--stamp", "issue"]).len(), 3, "raw node is unstamped");
    assert_eq!(ids(&["--limit", "1"]), vec![a.clone()]);

    // Human rendering is a table; --json output is unaffected by it.
    let out = support::pim_command()
        .current_dir(dir.path())
        .args(["node", "list"])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains("kind") && text.contains("title") && text.contains('┌'),
        "{text}"
    );
    let d = ok(dir.path(), &["node", "list"]);
    assert_eq!(d["count"], 4);
}

#[test]
fn node_ladybug_bind_refuses_foreign_stamps_without_force() {
    let dir = store(Backend::Ladybug, Some("issue"));
    ok(
        dir.path(),
        &["node", "create", "--kind", "task", "--prop", "title=t"],
    );
    ok(
        dir.path(),
        &[
            "app",
            "import",
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../apps/compat/guidance.toml"
            ),
        ],
    );
    assert_eq!(
        fail(dir.path(), &["app", "bind", "local", "guidance"]),
        (4, "conflict".into())
    );
    ok(dir.path(), &["app", "bind", "local", "guidance", "--force"]);
}

/// #62: `node list --prop KEY=VALUE` / `--prop-str` filter on a top-level
/// prop (repeatable, AND; `KEY=null` matches an unset prop).
#[test]
fn node_ladybug_list_filters_by_prop() {
    let dir = store(Backend::Ladybug, None);
    let p = dir.path();
    let mk = |props: &[&str]| {
        let mut args = vec!["node", "create", "--kind", "t"];
        for kv in props {
            args.extend(["--prop", kv]);
        }
        id(&ok(p, &args))
    };
    let a = mk(&["epic=E1", "n=7"]);
    let b = mk(&["epic=E1", "n=8"]);
    let c = mk(&["epic=E2"]);
    let ids = |args: &[&str]| -> Vec<String> {
        let mut full = vec!["node", "list"];
        full.extend(args);
        ok(p, &full)["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["id"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(ids(&["--prop", "epic=E1"]), [a.clone(), b.clone()]);
    assert_eq!(
        ids(&["--prop", "epic=E1", "--prop", "n=8"]),
        std::slice::from_ref(&b)
    );
    // `--prop` parses JSON (7 is a number); `--prop-str` compares a string.
    assert_eq!(ids(&["--prop", "n=7"]), std::slice::from_ref(&a));
    assert!(ids(&["--prop-str", "n=7"]).is_empty());
    assert_eq!(ids(&["--prop", "n=null"]), [c]);
    assert!(ids(&["--prop", "epic=nope"]).is_empty());
    let (_, code) = fail(p, &["node", "list", "--prop", "novalue"]);
    assert_eq!(code, "invalid_args");
}
