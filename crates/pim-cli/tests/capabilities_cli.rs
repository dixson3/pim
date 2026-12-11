//! The backend entries of the capabilities manifest state what each
//! backend is observed to do (ADR 0021, plan `edn-file-journal`, task
//! `contract`): `receipts` is whether a committed write returns a command
//! receipt, `graph_export` is whether `graph export` is served. Stores are
//! tempdir stores; cwd is explicit.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

mod support;

use std::path::Path;

use serde_json::{Value, json};

fn pim(cwd: &Path, args: &[&str]) -> (bool, Value) {
    let out = support::pim_command()
        .current_dir(cwd)
        .env("PIM_ACTOR", "tester")
        .arg("--json")
        .args(args)
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "pim {args:?}: stdout is not JSON ({e}): {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    });
    (out.status.success(), v)
}

/// What one backend does: a write is committed, a committed write carries
/// a receipt, `graph export` writes its file.
#[derive(Debug, PartialEq)]
struct Observed {
    writable: bool,
    receipts: bool,
    graph_export: bool,
}

fn observe(cwd: &Path, store: &str, namespace: &str, export: &str) -> Observed {
    let (wrote, v) = pim(cwd, &["--store", store, "namespace", "create", namespace]);
    if !wrote {
        assert_eq!(v["error"]["code"], "unsupported", "{store}: {v}");
    }
    let receipts = wrote && v["command"]["command_id"].is_string();
    let out = format!("file:{export}");
    let (exported, v) = pim(cwd, &["--store", store, "graph", "export", &out]);
    if exported {
        assert!(cwd.join(export).is_file(), "{store}: {v}");
    } else {
        assert_eq!(v["error"]["code"], "unsupported", "{store}: {v}");
        assert!(!cwd.join(export).exists(), "{store}: {v}");
    }
    Observed {
        writable: wrote,
        receipts,
        graph_export: exported,
    }
}

#[test]
fn backend_entries_state_what_each_backend_does() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    let (ok, v) = pim(p, &["capabilities"]);
    assert!(ok, "{v}");
    let m = &v["data"];
    assert_eq!(m, &pim_app::capabilities::manifest());

    assert_eq!(
        m["contract"],
        json!({"name": "pim-plan-contract", "version": 3, "compatible": [3]})
    );
    let (ok, v) = pim(p, &["capabilities", "--require-contract", "3"]);
    assert!(ok, "{v}");
    let (ok, v) = pim(p, &["capabilities", "--require-contract", "2"]);
    assert!(!ok, "{v}");
    assert_eq!(v["error"]["code"], "unsupported");

    let backends = m["backends"].as_object().unwrap();
    let names: Vec<&str> = backends.keys().map(String::as_str).collect();
    assert_eq!(names, ["edn", "ladybug", "ladybug-memory", "offline"]);
    for (name, entry) in backends {
        let keys: Vec<&str> = entry
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            [
                "graph_export",
                "owner",
                "receipts",
                "runs",
                "uri",
                "writable"
            ],
            "{name}"
        );
    }
    assert_eq!(
        backends["edn"],
        json!({"uri": "edn:PATH", "writable": true, "owner": false, "runs": true,
               "receipts": false, "graph_export": true})
    );
    for feature in ["export_restore", "offline_inspection"] {
        assert_eq!(
            m["capabilities"][feature]["backends"],
            json!(["ladybug", "edn"])
        );
    }
    assert_eq!(
        m["capabilities"]["export_restore"]["owner_reconcile_backends"],
        json!(["ladybug"])
    );
    // The fields that predate this task keep their values.
    for (name, uri, writable, owner, runs) in [
        ("ladybug", "ladybug:PATH", true, true, true),
        ("ladybug-memory", "ladybug-memory:", true, false, true),
        ("offline", "offline:PATH", false, false, false),
    ] {
        let e = &backends[name];
        assert_eq!(e["uri"], uri);
        assert_eq!(e["writable"], writable, "{name}");
        assert_eq!(e["owner"], owner, "{name}");
        assert_eq!(e["runs"], runs, "{name}");
    }

    // `ladybug:` first: its export is the offline backend's source.
    let observed = [
        (
            "ladybug",
            observe(p, "ladybug:store", "work", "ladybug.edn"),
        ),
        (
            "ladybug-memory",
            observe(p, "ladybug-memory:", "work", "memory.edn"),
        ),
        (
            "offline",
            observe(p, "offline:ladybug.edn", "other", "offline.edn"),
        ),
        ("edn", observe(p, "edn:notes.edn", "work", "edn.edn")),
    ];
    support::stop_owner(&p.join("store"));
    for (name, seen) in observed {
        let e = &backends[name];
        let stated = Observed {
            writable: e["writable"].as_bool().unwrap(),
            receipts: e["receipts"].as_bool().unwrap(),
            graph_export: e["graph_export"].as_bool().unwrap(),
        };
        assert_eq!(stated, seen, "{name}");
    }
}

#[test]
fn help_and_prime_name_the_edn_locator() {
    let dir = tempfile::tempdir().unwrap();
    let help = support::pim_command()
        .current_dir(dir.path())
        .arg("--help")
        .output()
        .unwrap();
    assert!(help.status.success());
    let text = String::from_utf8(help.stdout).unwrap();
    assert!(text.contains("edn:PATH"), "{text}");

    let (ok, v) = pim(dir.path(), &["prime"]);
    assert!(ok, "{v}");
    let store = v["data"]["global_options"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["name"].as_str().unwrap().starts_with("--store"))
        .unwrap();
    assert!(
        store["name"].as_str().unwrap().contains("edn:PATH"),
        "{store}"
    );

    let human = support::pim_command()
        .current_dir(dir.path())
        .arg("prime")
        .output()
        .unwrap();
    assert!(
        String::from_utf8(human.stdout)
            .unwrap()
            .contains("edn:PATH")
    );
    assert!(!dir.path().join(".pim").exists());
}
