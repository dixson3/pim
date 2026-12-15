//! The JSON argument form of a redacting `compress` (#76): the fields
//! `redact-value` and `redact-values-file`, and the rule that no error
//! shows a supplied value. On a tempdir `edn:` store.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use std::path::Path;

use pim_embed::{OpenOpts, Pim, REDACTION_MARKER};
use serde_json::{Value, json};

const SECRET: &str = "zqsecret7781xv";

fn open(dir: &Path) -> Pim {
    Pim::open(
        "edn:work.edn",
        Some("work"),
        OpenOpts {
            cwd: Some(dir.to_path_buf()),
            create: true,
            ..Default::default()
        },
    )
    .unwrap()
}

/// A store with one node whose prop `token` holds the secret; its id.
fn seeded(pim: &mut Pim) -> String {
    let made = pim
        .verb(
            "node_create",
            json!({"kind": "thing", "prop-str": [format!("token={SECRET}")]}),
        )
        .unwrap();
    made.data["node"]["id"].as_str().unwrap().to_string()
}

fn token(pim: &mut Pim, id: &str) -> Value {
    pim.verb("node_show", json!({"id": id})).unwrap().data["node"]["props"]["token"].clone()
}

fn in_store(dir: &Path) -> bool {
    std::fs::read_dir(dir).unwrap().any(|e| {
        let bytes = std::fs::read(e.unwrap().path()).unwrap();
        bytes.windows(SECRET.len()).any(|w| w == SECRET.as_bytes())
    })
}

#[test]
fn the_marker_names_pim_and_redaction() {
    assert_eq!(REDACTION_MARKER, pim_app::compress::REDACTION_MARKER);
    assert!(REDACTION_MARKER.is_ascii());
    assert!(REDACTION_MARKER.contains("pim"));
    assert!(REDACTION_MARKER.contains("redacted"));
}

#[test]
fn mistyped_fields_are_refused_without_showing_the_value() {
    let dir = tempfile::tempdir().unwrap();
    let mut pim = open(dir.path());
    let id = seeded(&mut pim);
    let before = std::fs::read(dir.path().join("work.edn")).unwrap();
    for (args, names) in [
        // A string where the list is expected.
        (json!({"redact-value": SECRET}), "redact-value: expected"),
        // A number, an object and a null inside the list.
        (
            json!({"redact-value": [SECRET, 482913577201643_u64]}),
            "redact-value: expected",
        ),
        (
            json!({"redact-value": [{"secret": SECRET}]}),
            "redact-value: expected",
        ),
        (
            json!({"redact-value": [SECRET, null]}),
            "redact-value: expected",
        ),
        (
            json!({"redact-value": {"value": SECRET}}),
            "redact-value: expected",
        ),
        // A non-string for the values-file path.
        (
            json!({"redact-values-file": [SECRET]}),
            "redact-values-file: expected",
        ),
        (
            json!({"redact-values-file": 482913577201643_u64}),
            "redact-values-file: expected",
        ),
        (
            json!({"redact-value": [SECRET], "redact-values-file": true}),
            "redact-values-file: expected",
        ),
    ] {
        let e = pim.compress(args.clone()).unwrap_err();
        assert_eq!(e.code(), "invalid_args", "{args}: {e}");
        let text = e.to_string();
        assert!(text.contains(names), "{args}: {text}");
        assert!(!text.contains(SECRET), "{args}: {text}");
        assert!(!text.contains("482913577201643"), "{args}: {text}");
    }
    // The CLI's names are the only ones.
    let e = pim.compress(json!({"redact_value": []})).unwrap_err();
    assert_eq!(e.code(), "invalid_args");
    assert_eq!(
        std::fs::read(dir.path().join("work.edn")).unwrap(),
        before,
        "a refused call wrote"
    );
    assert_eq!(token(&mut pim, &id), json!(SECRET));
}

#[test]
fn null_and_absent_mean_no_redaction() {
    let dir = tempfile::tempdir().unwrap();
    let mut pim = open(dir.path());
    let id = seeded(&mut pim);
    // What a binding sends for arguments the caller did not give.
    for args in [
        json!({"path": null, "log": null, "redact-value": null, "redact-values-file": null}),
        json!({"redact-value": []}),
        json!({}),
        Value::Null,
    ] {
        let out = pim.compress(args.clone()).unwrap();
        let data = out.data.as_object().unwrap();
        for key in ["redacted", "matched", "present_before", "positions"] {
            assert!(!data.contains_key(key), "{args}: {key} in {}", out.data);
        }
        assert_eq!(data.len(), 9, "{}", out.data);
        assert_eq!(token(&mut pim, &id), json!(SECRET));
    }
    assert!(in_store(dir.path()));
}

#[test]
fn the_json_form_redacts_from_the_list_and_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut pim = open(dir.path());
    let id = seeded(&mut pim);
    let other = pim
        .verb(
            "node_create",
            json!({"kind": "thing", "prop-str": ["note=zqsecond-4471 is here"]}),
        )
        .unwrap()
        .data["node"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    // The values file is outside the store's directory; a relative path
    // would resolve from the handle's working directory.
    let outside = tempfile::tempdir().unwrap();
    let list = outside.path().join("values.txt");
    std::fs::write(&list, "zqsecond-4471\r\n").unwrap();

    // An empty literal in the list is refused by its number.
    let e = pim
        .compress(json!({"redact-value": [SECRET, ""]}))
        .unwrap_err();
    assert_eq!(e.code(), "invalid_args");
    assert!(e.to_string().contains("literal 2 is empty"), "{e}");
    assert!(!e.to_string().contains(SECRET), "{e}");

    let out = pim
        .compress(json!({"redact-value": [SECRET], "redact-values-file": list}))
        .unwrap();
    assert_eq!(out.data["redacted"], json!(2), "{}", out.data);
    assert_eq!(out.data["matched"], json!([1, 1]));
    assert_eq!(out.data["present_before"], json!([true, true]));
    assert_eq!(
        out.data["positions"],
        json!([
            {"node": id, "field": "props.token"},
            {"node": other, "field": "props.note"},
        ])
        .as_array()
        .map(|a| {
            let mut a = a.clone();
            a.sort_by_key(|p| p["node"].as_str().unwrap().to_string());
            Value::Array(a)
        })
        .unwrap()
    );
    assert!(!out.human.contains(SECRET));
    assert!(!in_store(dir.path()));
    assert_eq!(token(&mut pim, &id), json!(REDACTION_MARKER));

    // The handle keeps working on the redacted store.
    seeded(&mut pim);
    assert!(in_store(dir.path()));
}
