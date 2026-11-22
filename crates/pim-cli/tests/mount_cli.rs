//! `pim graph mount` / `pim graph mounts` (ADR 0015) on a persistent,
//! owner-served LadybugDB store.
//!
//! Author: James Dixson (`dixson3`). License: MIT.
//!
//! Load A, B, A into a nonempty store; a refused conflicting binding leaves
//! the whole journal unchanged (byte-identical graph exports before and
//! after); a run of A survives B; graph export → import into a fresh store
//! preserves every mount (names, digests, node ids) and the run.

mod support;

use std::path::Path;

use serde_json::Value;

const PUBLICATION: &str = include_str!("../../../docs/tutorial/publication.edn");

fn call(cwd: &Path, args: &[&str], ok: bool) -> Value {
    let out = support::pim_command()
        .current_dir(cwd)
        .env("PIM_ACTOR", "planner")
        .arg("--json")
        .args(args)
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "{args:?}: {e}: {} {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    });
    assert_eq!(v["ok"], ok, "{args:?}: {v}");
    v
}

fn mounts(cwd: &Path, store: &str) -> Value {
    call(cwd, &["--store", store, "graph", "mounts"], true)["data"]["mounts"].clone()
}

#[test]
fn mount_a_b_a_conflict_and_round_trip_through_graph_export() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let src = "ladybug:source";
    let dst = "ladybug:destination";
    std::fs::write(cwd.join("a.edn"), PUBLICATION).unwrap();
    std::fs::write(
        cwd.join("b.edn"),
        PUBLICATION.replace(
            "{:title \"Review the draft\"",
            "{:title \"Review the draft twice\"",
        ),
    )
    .unwrap();

    // A nonempty store.
    call(cwd, &["--store", src, "init", "--app", "issue"], true);
    call(cwd, &["--store", src, "create", "existing work"], true);

    let a = call(
        cwd,
        &[
            "--store",
            src,
            "graph",
            "mount",
            "file:a.edn",
            "--as",
            "pub-a",
        ],
        true,
    )["data"]
        .clone();
    assert_eq!(a["status"], "mounted");
    let rv = ["--store", src, "--namespace", "reviews"];
    let run = call(
        cwd,
        &[&rv[..], &["run", "start", "pub-a#publish"]].concat(),
        true,
    )["data"]["run"]
        .as_str()
        .unwrap()
        .to_string();
    let b = call(
        cwd,
        &[
            "--store",
            src,
            "graph",
            "mount",
            "file:b.edn",
            "--as",
            "pub-b",
        ],
        true,
    )["data"]
        .clone();
    assert_eq!(b["status"], "mounted");
    let again = call(cwd, &["--store", src, "graph", "mount", "a.edn"], true)["data"].clone();
    assert_eq!(again["status"], "existing");
    assert_eq!(again["name"], "pub-a");
    assert_eq!(again["nodes"], a["nodes"]);

    // A refused conflicting binding writes nothing: the exported journal is
    // byte-identical before and after.
    call(
        cwd,
        &["--store", src, "graph", "export", "file:before.edn"],
        true,
    );
    let e = call(
        cwd,
        &[
            "--store",
            src,
            "graph",
            "mount",
            "file:b.edn",
            "--as",
            "pub-a",
        ],
        false,
    );
    assert_eq!(e["error"]["code"], "conflict");
    assert!(
        e["error"]["message"]
            .as_str()
            .unwrap()
            .contains("mount_conflict")
    );
    call(
        cwd,
        &["--store", src, "graph", "export", "file:after.edn"],
        true,
    );
    assert_eq!(
        std::fs::read(cwd.join("before.edn")).unwrap(),
        std::fs::read(cwd.join("after.edn")).unwrap()
    );

    let shown = call(cwd, &[&rv[..], &["run", "show", &run]].concat(), true)["data"].clone();
    assert_eq!(shown["status"], "running");
    assert_eq!(shown["process_key"], "pub-a#publish");
    assert_eq!(shown["definition_current"], true);
    let listed = mounts(cwd, src);
    assert_eq!(listed.as_array().unwrap().len(), 2);

    // Round trip into a fresh store.
    call(
        cwd,
        &["--store", dst, "graph", "import", "file:after.edn"],
        true,
    );
    support::stop_owner(&cwd.join("source"));
    std::fs::remove_dir_all(cwd.join("source")).unwrap();
    call(
        cwd,
        &["owner", "reconcile", "--store-dir", "destination"],
        true,
    );
    assert_eq!(mounts(cwd, dst), listed);
    let restored = call(
        cwd,
        &[
            "--store",
            dst,
            "graph",
            "mount",
            "file:a.edn",
            "--as",
            "pub-a",
        ],
        true,
    )["data"]
        .clone();
    assert_eq!(restored["status"], "existing");
    assert_eq!(restored["sha256"], a["sha256"]);
    assert_eq!(restored["nodes"], a["nodes"]);
    let dv = ["--store", dst, "--namespace", "reviews"];
    let shown2 = call(cwd, &[&dv[..], &["run", "show", &run]].concat(), true)["data"].clone();
    assert_eq!(shown2["process"], shown["process"]);
    assert_eq!(shown2["definition_sha256"], shown["definition_sha256"]);
    support::stop_owner(&cwd.join("destination"));
}
