//! #64: `pim batch` applies a JSON array of write operations as one atomic
//! command. Stores are tempfile stores; cwd is explicit.

mod support;

use std::io::Write;
use std::path::Path;
use std::process::Stdio;

use serde_json::{Value, json};

fn pim_stdin(cwd: &Path, args: &[&str], stdin: Option<&str>) -> (i32, Value) {
    let mut child = support::pim_command()
        .current_dir(cwd)
        .env("PIM_ACTOR", "tester")
        .arg("--json")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(s) = stdin {
        child.stdin.take().unwrap().write_all(s.as_bytes()).unwrap();
    }
    drop(child.stdin.take());
    let out = child.wait_with_output().unwrap();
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
    let (code, v) = pim_stdin(cwd, args, None);
    assert_eq!(code, 0, "pim {args:?}: {v}");
    v["data"].clone()
}

fn id(d: &Value) -> String {
    d["node"]["id"].as_str().unwrap().to_string()
}

#[test]
fn batch_is_one_atomic_command_with_per_operation_results() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    ok(p, &["init", "--app", "issue"]);
    let epic = id(&ok(p, &["create", "sweep", "--kind", "epic"]));
    let a = id(&ok(p, &["create", "a", "--parent", &epic]));
    let b = id(&ok(p, &["create", "b", "--parent", &epic]));

    // App verbs, generic verbs and label verbs in one command; a later
    // operation sees the earlier ones.
    let ops = json!([
        {"verb": "close", "args": {"id": a, "reason": "swept"}},
        {"verb": "node update", "args": {"id": b, "status": "closed", "set": ["note=late"]}},
        {"verb": "label_add", "args": {"id": b, "label": "swept"}, "by": "sweeper"},
        {"verb": "close", "args": {"id": epic}},
    ]);
    let (code, v) = pim_stdin(p, &["batch"], Some(&ops.to_string()));
    assert_eq!(code, 0, "{v}");
    let d = &v["data"];
    assert_eq!(d["count"], 4);
    let r = d["results"].as_array().unwrap();
    assert_eq!(r[0]["index"], 0);
    assert_eq!(r[0]["verb"], "close");
    assert_eq!(r[0]["data"]["node"]["close_reason"], "swept");
    assert_eq!(r[1]["data"]["node"]["props"]["note"], "late");
    assert_eq!(r[3]["data"]["node"]["effective_status"], "closed");
    let shown = ok(p, &["node", "show", &b]);
    assert_eq!(shown["node"]["effective_status"], "closed");
    assert!(
        shown["node"]["labels"]
            .as_array()
            .unwrap()
            .contains(&json!("swept"))
    );

    // All or nothing: the second operation is refused, so the first is
    // not applied. The error keeps its code and names the operation.
    let n = id(&ok(p, &["create", "n"]));
    let ops = json!([
        {"verb": "close", "args": {"id": n}},
        {"verb": "node update", "args": {"id": n, "status": "bogus"}},
    ]);
    let (code, v) = pim_stdin(p, &["batch"], Some(&ops.to_string()));
    assert_ne!(code, 0, "{v}");
    assert_eq!(v["error"]["code"], "appspec_violation");
    let msg = v["error"]["message"].as_str().unwrap();
    assert!(msg.contains("batch operation 1 (node update)"), "{msg}");
    let shown = ok(p, &["node", "show", &n]);
    assert_eq!(shown["node"]["effective_status"], "open");
    assert_eq!(shown["node"]["props"]["status"], "open");

    // --file reads the same input; malformed input is invalid_args.
    std::fs::write(
        p.join("ops.json"),
        json!([{"verb": "close", "args": {"id": n}}]).to_string(),
    )
    .unwrap();
    assert_eq!(ok(p, &["batch", "--file", "ops.json"])["count"], 1);
    for bad in [
        "[]",
        "{}",
        r#"[{"verb":"node list"}]"#,
        r#"[{"verb":"close","extra":1}]"#,
    ] {
        let (code, v) = pim_stdin(p, &["batch"], Some(bad));
        assert_ne!(code, 0, "{bad}: {v}");
        assert_eq!(v["error"]["code"], "invalid_args", "{bad}: {v}");
    }
}
