//! File interchange through the public CLI, with the process cwd isolated.
mod support;

use serde_json::Value;
use std::path::Path;

#[track_caller]
fn call(cwd: &Path, args: &[&str], success: bool) -> Value {
    let result = support::pim_command()
        .current_dir(cwd)
        .arg("--json")
        .args(args)
        .output()
        .unwrap();
    let envelope: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(result.status.success(), success, "{args:?}: {envelope}");
    envelope
}

#[test]
fn app_dsn_roundtrips_and_never_overwrites() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let source = include_bytes!("../../../apps/issue.app.edn");
    std::fs::write(cwd.join("issue #1.edn"), source).unwrap();
    let src = "file:issue%20%231.edn";
    let dest = "file:export%20issue.edn";
    call(cwd, &["init", "--app", src], true);
    let first = call(cwd, &["app", "import", src], true);
    call(cwd, &["app", "export", "issue", "-o", dest], true);
    let exported = cwd.join("export issue.edn");
    assert_eq!(std::fs::read(&exported).unwrap(), source);
    let absolute = pim_document::format_file_dsn(&exported).unwrap();
    let again = call(cwd, &["app", "import", &absolute], true);
    assert_eq!(again["data"]["hash"], first["data"]["hash"]);
    assert_eq!(again["data"]["created"], false);
    for existing in [dest, "export issue.edn"] {
        call(cwd, &["app", "export", "issue", "-o", existing], false);
        assert_eq!(std::fs::read(&exported).unwrap(), source);
    }
    for bad in ["file://remote/a.edn", "file:x%2Fy.edn", "file:app.toml"] {
        assert_eq!(
            call(cwd, &["app", "import", bad], false)["error"]["code"],
            "invalid_args"
        );
    }
    support::stop_owner(&cwd.join(".pim/store"));
}

#[test]
fn doc_dsn_resolves_input_catalog_and_output() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    std::fs::write(
        cwd.join("issue app.edn"),
        include_bytes!("../../../apps/issue.app.edn"),
    )
    .unwrap();
    std::fs::write(
        cwd.join("plan.edn"),
        include_bytes!("../../pim-document/tests/fixtures/valid/issue-plan.generic.edn"),
    )
    .unwrap();
    call(
        cwd,
        &[
            "doc",
            "instantiate",
            "file:plan.edn",
            "file:graph%20one.edn",
            "--app-file",
            "file:issue%20app.edn",
        ],
        true,
    );
    call(
        cwd,
        &[
            "doc",
            "export",
            "file:graph%20one.edn",
            "--out",
            "file:copy.edn",
        ],
        true,
    );
    call(cwd, &["doc", "validate", "file:copy.edn"], true);
    assert_eq!(
        std::fs::read(cwd.join("graph one.edn")).unwrap(),
        std::fs::read(cwd.join("copy.edn")).unwrap()
    );
}

#[test]
fn graph_dsn_preserves_nodes_and_app_bindings() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let src = "ladybug:source";
    let dst = "ladybug:destination";
    call(cwd, &["--store", src, "init", "--app", "issue"], true);
    let node = call(cwd, &["--store", src, "create", "graph roundtrip"], true);
    let graph = "file:graph%20%231.edn";
    call(cwd, &["--store", src, "graph", "export", graph], true);
    let bytes = std::fs::read(cwd.join("graph #1.edn")).unwrap();
    call(cwd, &["--store", src, "graph", "export", graph], false);
    assert_eq!(std::fs::read(cwd.join("graph #1.edn")).unwrap(), bytes);
    call(cwd, &["--store", dst, "graph", "import", graph], true);
    // Re-import is idempotent. A restored store retains the source identity.
    call(cwd, &["--store", dst, "graph", "import", graph], true);
    support::stop_owner(&cwd.join("source"));
    std::fs::remove_dir_all(cwd.join("source")).unwrap();
    call(
        cwd,
        &["owner", "reconcile", "--store-dir", "destination"],
        true,
    );
    let id = node["data"]["node"]["id"].as_str().unwrap();
    let shown = call(cwd, &["--store", dst, "node", "show", id], true);
    assert_eq!(shown["data"]["node"]["props"]["title"], "graph roundtrip");
    let namespaces = call(cwd, &["--store", dst, "namespace", "list"], true);
    assert_eq!(namespaces["data"]["namespaces"][0]["app"], "issue");
    for bad in ["graph.edn", "file://remote/a.edn", "file:x%00.edn"] {
        assert_eq!(
            call(cwd, &["--store", dst, "graph", "import", bad], false)["error"]["code"],
            "invalid_args"
        );
    }
    for store in ["source", "destination"] {
        support::stop_owner(&cwd.join(store));
    }
}
