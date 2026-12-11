//! Invalid store locators must leave existing data and configuration intact.
mod support;

use std::path::Path;

#[track_caller]
fn refused(cwd: &Path, args: &[&str]) {
    let output = support::pim_command()
        .current_dir(cwd)
        .arg("--json")
        .args(args)
        .output()
        .unwrap();
    let envelope: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(!output.status.success(), "{args:?}: {envelope}");
    assert!(envelope["error"]["code"].is_string(), "{envelope}");
}

#[test]
fn unknown_scheme_preserves_explicit_and_configured_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let data = root.join("records");
    std::fs::write(&data, b"user data").unwrap();
    let store = "unknown:records";
    for cmd in [vec!["init"], vec!["node", "list"], vec!["no-such-verb"]] {
        let mut args = vec!["--store", store];
        args.extend(cmd);
        refused(root, &args);
        assert!(!root.join(".pim").exists());
        assert_eq!(std::fs::read(&data).unwrap(), b"user data");
    }
    std::fs::create_dir(root.join(".pim")).unwrap();
    let config = root.join(".pim/pim.json");
    let bytes = br#"{"store":"unknown:records"}"#;
    std::fs::write(&config, bytes).unwrap();
    for args in [vec!["init"], vec!["node", "list"]] {
        refused(root, &args);
        assert_eq!(std::fs::read(&config).unwrap(), bytes);
        assert_eq!(std::fs::read(&data).unwrap(), b"user data");
        assert!(!root.join(".pim/store").exists());
        assert!(!root.join(".pim/store.edn").exists());
    }
}
