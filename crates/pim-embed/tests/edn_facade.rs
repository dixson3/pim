//! An `edn:PATH` store through the shared facade (ADR 0021, plan
//! `edn-file-journal`, task `contract`): opened in create mode, written,
//! dropped and reopened. The locator needs no owner and no binding API.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use pim_embed::{OpenOpts, Pim, coerce_args};
use serde_json::{Value, json};

fn open_with_run(dir: &std::path::Path, run: &str) -> Pim {
    let (vocabulary, _) = include_str!("../../../apps/process.app.edn")
        .split_once("(command run ")
        .unwrap();
    let app = format!(
        r#"{vocabulary}
            (command alternate {{:builtin "process" :defaults {{:plan "alternate"}}}})
            (command run {run})))"#
    );
    std::fs::write(dir.join("review.edn"), app).unwrap();
    let mut pim = Pim::open(
        "edn:work.edn",
        Some("reviews"),
        OpenOpts {
            cwd: Some(dir.to_path_buf()),
            create: true,
            ..Default::default()
        },
    )
    .unwrap();
    pim.init(dir.to_str().unwrap(), "file:review.edn", Value::Null)
        .unwrap();
    pim
}

#[test]
fn read_session_uses_named_run_defaults_with_an_earlier_process_alias() {
    let dir = tempfile::tempdir().unwrap();
    let mut pim = open_with_run(
        dir.path(),
        r#"{:builtin "process" :defaults {:plan "named"}}"#,
    );
    let task = pim
        .verb(
            "node_create",
            json!({"kind": "task", "prop-str": ["executor=reviewer"]}),
        )
        .unwrap()
        .data;
    let target = &task["node"]["id"];
    let args = coerce_args(json!({"op": "rounds", "target": target, "hook": "review"})).unwrap();
    let expected = pim.run("run", &args, None).unwrap().data;
    assert_eq!(expected["plan"], "named");
    assert_eq!(
        pim.run("alternate", &args, None).unwrap().data["plan"],
        "alternate"
    );
    let session = pim.read_session().unwrap();
    assert_eq!(
        session
            .execute("rounds", json!({"target": target, "hook": "review"}))
            .unwrap(),
        expected
    );
}

#[test]
fn read_session_rejects_a_named_run_bound_to_another_builtin() {
    let dir = tempfile::tempdir().unwrap();
    let mut pim = open_with_run(dir.path(), r#"{:builtin "gate.resolve"}"#);
    let session = pim.read_session().unwrap();
    for method in ["run_show", "run_ready", "rounds", "invocations"] {
        let error = session.execute(method, json!({"target": "a"})).unwrap_err();
        assert_eq!(error.code(), "invalid_args");
        assert!(
            error.to_string().contains("must use the process builtin"),
            "{error}"
        );
    }
}

#[cfg(unix)]
#[test]
fn opening_an_edn_path_never_uses_its_lossy_display_name() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let project = tempfile::tempdir().unwrap();
    let exact = project.path().join(OsStr::from_bytes(b"project-\xff"));
    let replacement = project.path().join("project-\u{fffd}");
    std::fs::create_dir(&replacement).unwrap();
    let open = |cwd, create| {
        Pim::open(
            "edn:work.edn",
            None,
            OpenOpts {
                cwd: Some(cwd),
                create,
                ..Default::default()
            },
        )
    };
    open(replacement, true).unwrap();
    // The store under the display name exists. The requested store does not.
    assert!(open(exact.clone(), false).is_err());
    if std::fs::create_dir(&exact).is_ok() {
        open(exact.clone(), true).unwrap();
        assert!(exact.join("work.edn").is_file());
        assert!(open(exact, false).is_ok());
    }
}

#[test]
fn an_edn_store_is_created_written_dropped_and_reopened() {
    let d = tempfile::tempdir().unwrap();
    let open = |create| {
        Pim::open(
            "edn:notes.edn",
            Some("work"),
            OpenOpts {
                actor: Some("agent".into()),
                cwd: Some(d.path().to_path_buf()),
                create,
                ..Default::default()
            },
        )
    };
    let file = d.path().join("notes.edn");

    // Existing mode never creates the store.
    assert_eq!(open(false).err().unwrap().code(), "not_found");
    assert!(!file.exists());

    let mut pim = open(true).unwrap();
    assert!(pim.store_uri().starts_with("edn:"), "{}", pim.store_uri());
    let made = pim
        .verb(
            "node_create",
            json!({"kind": "task", "prop": ["title=kept"]}),
        )
        .unwrap();
    let id = made.data["node"]["id"].as_str().unwrap().to_string();
    // This backend returns no command receipt (capabilities: receipts false):
    // the committing call reports none, and neither does last_command.
    assert_eq!(made.receipt, None);
    assert!(pim.last_command().is_none());
    drop(pim);

    let written = std::fs::read_to_string(&file).unwrap().lines().count();

    // A fresh client sees the earlier client's write.
    let mut pim = open(false).unwrap();
    let listed = pim.verb("node_list", json!({})).unwrap().data;
    assert_eq!(listed["count"], 1);
    assert_eq!(listed["nodes"][0]["id"], json!(id));
    assert_eq!(listed["nodes"][0]["props"]["title"], "kept");
    pim.verb("node_close", json!({"id": id})).unwrap();
    drop(pim);

    let uri = format!("offline:{}", file.display());
    let mut raw = pim_embed::Facade::open(&uri, None, Some("work")).unwrap();
    assert_eq!(raw.get(&id).unwrap().unwrap()["id"], id);
    assert_eq!(
        raw.create("task", None, None).unwrap_err().code(),
        "unsupported"
    );

    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.starts_with("(pim {:format :pim/store"), "{text}");
    assert_eq!(
        text.lines().count(),
        written + 1,
        "the close appended one command form"
    );
}
