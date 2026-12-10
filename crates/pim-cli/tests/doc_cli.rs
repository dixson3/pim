//! `pim doc` (plan edn-native-pim P3): CLI smoke of every subcommand with
//! the §D envelope mapping, O-02 (two real concurrent `pim` processes
//! claiming the same node) and O-09 (no subprocess is launched by parse,
//! instantiate or any operation).

mod support;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::Duration;

use serde_json::Value;

const F01: &str = "../pim-document/tests/fixtures/valid/issue-plan.edn";

fn pim() -> Command {
    let mut c = support::pim_command();
    c.env("PIM_ACTOR", "planner");
    // Frozen stores are LadybugDB stores locked through the owner protocol:
    // keep its per-user runtime/state directories private to this test run.
    let (rt, st) = owner_dirs();
    c.env("PIM_OWNER_RUNTIME_DIR", rt)
        .env("PIM_OWNER_STATE_DIR", st);
    c
}

/// Short private owner runtime/state directories for this test binary.
fn owner_dirs() -> (PathBuf, PathBuf) {
    static DIRS: std::sync::OnceLock<(PathBuf, PathBuf)> = std::sync::OnceLock::new();
    DIRS.get_or_init(|| {
        use std::os::unix::fs::DirBuilderExt;
        let base = PathBuf::from(format!(
            "/tmp/pim-doc-cli-{}",
            std::env::var("USER").unwrap_or_default()
        ));
        let (rt, st) = (base.join("rt"), base.join("st"));
        for d in [&base, &rt, &st] {
            let _ = std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(d);
        }
        (rt, st)
    })
    .clone()
}

fn f01() -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(F01)).unwrap()
}

fn json(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "{e}: stdout={} stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

fn doc(args: &[&str]) -> (Value, i32) {
    let out = pim().arg("--json").arg("doc").args(args).output().unwrap();
    (json(&out), out.status.code().unwrap_or(-1))
}

fn ok(args: &[&str]) -> Value {
    let (v, code) = doc(args);
    assert_eq!(code, 0, "{args:?}: {v}");
    assert_eq!(v["ok"], true);
    v["data"].clone()
}

fn err(args: &[&str]) -> (String, String, i32, Value) {
    let (v, code) = doc(args);
    assert_eq!(v["ok"], false, "{args:?}: {v}");
    (
        v["error"]["code"].as_str().unwrap().to_string(),
        v["error"]["details"]["document_code"]
            .as_str()
            .unwrap_or("")
            .to_string(),
        code,
        v,
    )
}

fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let def = dir.path().join("issue-plan.edn");
    std::fs::write(&def, f01()).unwrap();
    let inst = dir.path().join("plan.edn");
    ok(&["instantiate", s(&def), s(&inst)]);
    (dir, def, inst)
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

fn ready(inst: &Path) -> Vec<String> {
    ok(&["ready", s(inst)])["ready"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect()
}

#[test]
fn doc_subcommands_smoke() {
    let (dir, def, inst) = setup();
    let v = ok(&["validate", s(&def)]);
    assert_eq!(v["role"], "definition");
    let v = ok(&["validate", s(&inst)]);
    assert_eq!(v["role"], "instance");
    assert_eq!(v["events"], 15);

    assert_eq!(ready(&inst), ["choose-engine", "e1", "research"]);
    let v = ok(&["show", s(&inst)]);
    assert_eq!(v["namespace"], "storage-plan");
    assert_eq!(v["nodes"].as_array().unwrap().len(), 4);
    let v = ok(&["show", s(&inst), "decide"]);
    assert_eq!(v["node"]["props"]["title"], "Write the decision record");

    let frontier = ok(&["show", s(&inst)])["frontier"]
        .as_str()
        .unwrap()
        .to_string();
    let v = ok(&[
        "claim",
        s(&inst),
        "research",
        "--by",
        "worker",
        "--expected-frontier",
        &frontier,
    ]);
    assert_eq!(v["written"], true);
    assert_eq!(v["previous_frontier"], frontier.as_str());
    assert_eq!(ready(&inst), ["choose-engine", "e1"]);
    // Stale revision: conflict / revision_conflict, exit 4.
    let (code, dcode, exit, _) = err(&[
        "close",
        s(&inst),
        "research",
        "--expected-frontier",
        &frontier,
    ]);
    assert_eq!(
        (code.as_str(), dcode.as_str(), exit),
        ("conflict", "revision_conflict", 4)
    );
    ok(&["close", s(&inst), "research", "--reason", "done"]);
    assert_eq!(ready(&inst), ["choose-engine", "decide", "e1"]);
    ok(&["reopen", s(&inst), "research"]);
    assert_eq!(ready(&inst), ["choose-engine", "e1", "research"]);

    // set: EDN values, strings, labels; reserved keys refused.
    let v = ok(&[
        "set",
        s(&inst),
        "e1",
        "--set",
        "size=3",
        "--set",
        "tags=[\"a\" \"b\"]",
        "--set-str",
        "note=plain text",
        "--add-label",
        "priority:p2",
    ]);
    assert_eq!(v["result"]["node"]["props"]["size"], 3);
    assert_eq!(v["result"]["node"]["props"]["note"], "plain text");
    let (code, dcode, exit, v) = err(&["set", s(&inst), "e1", "--set", "app_hash=\"x\""]);
    assert_eq!(
        (code.as_str(), dcode.as_str(), exit),
        ("invalid_args", "reserved_property", 2)
    );
    assert_eq!(
        v["error"]["details"]["diagnostics"][0]["code"],
        "reserved_property"
    );
    let (code, _, exit, _) = err(&["set", s(&inst), "e1", "--set", "x=sym"]);
    assert_eq!((code.as_str(), exit), ("invalid_args", 2));

    // update: additive revision; removal refused as unsupported.
    let rev = dir.path().join("rev.edn");
    let text = String::from_utf8(f01()).unwrap().replace(
        "    (label decide \"priority:p1\")\n",
        "    (label decide \"priority:p1\")\n    (issue review {:title \"Review\"})\n",
    );
    std::fs::write(&rev, &text).unwrap();
    let v = ok(&["update", s(&inst), s(&rev)]);
    assert_eq!(v["result"]["created"][0]["alias"], "review");
    let gone = dir.path().join("gone.edn");
    std::fs::write(
        &gone,
        text.replace("    (issue review {:title \"Review\"})\n", ""),
    )
    .unwrap();
    let (code, dcode, _, _) = err(&["update", s(&inst), s(&gone)]);
    assert_eq!(
        (code.as_str(), dcode.as_str()),
        ("unsupported", "structural_removal_unsupported")
    );

    // export: the canonical instance equals the file; a definition snapshot to a new file.
    let v = ok(&["export", s(&inst)]);
    assert_eq!(
        v["text"].as_str().unwrap().as_bytes(),
        std::fs::read(&inst).unwrap()
    );
    let snap = dir.path().join("snap.edn");
    ok(&["export", s(&inst), "--definition", "--out", s(&snap)]);
    assert_eq!(ok(&["validate", s(&snap)])["role"], "definition");
    let (code, dcode, _, _) = err(&["export", s(&inst), "--definition", "--out", s(&snap)]);
    assert_eq!(
        (code.as_str(), dcode.as_str()),
        ("conflict", "destination_not_empty")
    );

    // instantiate over an existing file: conflict / destination_not_empty.
    let before = std::fs::read(&inst).unwrap();
    let (code, dcode, exit, _) = err(&["instantiate", s(&def), s(&inst)]);
    assert_eq!(
        (code.as_str(), dcode.as_str(), exit),
        ("conflict", "destination_not_empty", 4)
    );
    assert_eq!(std::fs::read(&inst).unwrap(), before);

    // edit: localized, then stale.
    let sha = ok(&["validate", s(&def)]);
    assert_eq!(sha["valid"], true);
    let src = f01();
    let wrong = "0".repeat(64);
    let (code, dcode, _, _) = err(&[
        "edit",
        s(&def),
        "decide",
        "--set-str",
        "title=Write the ADR",
        "--expected-sha256",
        &wrong,
    ]);
    assert_eq!(
        (code.as_str(), dcode.as_str()),
        ("conflict", "stale_document")
    );
    assert_eq!(std::fs::read(&def).unwrap(), src);
    let v = ok(&[
        "edit",
        s(&def),
        "decide",
        "--set-str",
        "title=Write the ADR",
    ]);
    assert_eq!(v["patches"].as_array().unwrap().len(), 1);
    let after = String::from_utf8(std::fs::read(&def).unwrap()).unwrap();
    assert_eq!(
        after,
        String::from_utf8(src)
            .unwrap()
            .replace("\"Write the decision record\"", "\"Write the ADR\"")
    );

    // Diagnostics: syntax → invalid_args with a located diagnostic;
    // unresolved app → not_found; the wrong role → invalid_args.
    let bad = dir.path().join("bad.edn");
    std::fs::write(
        &bad,
        "(pim {:format :pim/document :version 1 :role :definition}\n  (namespace p {:app nosuch}))",
    )
    .unwrap();
    let (code, dcode, exit, v) = err(&["validate", s(&bad)]);
    assert_eq!(
        (code.as_str(), dcode.as_str(), exit),
        ("not_found", "app_unresolved", 3)
    );
    assert_eq!(v["error"]["details"]["diagnostics"][0]["span"]["line"], 2);
    assert_eq!(v["error"]["details"]["diagnostics"][0]["file"], s(&bad));
    std::fs::write(&bad, "(pim {").unwrap();
    let (code, dcode, _, _) = err(&["validate", s(&bad)]);
    assert_eq!(
        (code.as_str(), dcode.as_str()),
        ("invalid_args", "unbalanced_delimiter")
    );
    let (code, dcode, _, _) = err(&["claim", s(&def), "research"]);
    assert_eq!(
        (code.as_str(), dcode.as_str()),
        ("invalid_args", "role_mismatch")
    );
    // `:repeat` is checked at compile time (ADR 0018): `invalid_repeat`.
    let rounds = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/tutorial/review-rounds.edn"),
    )
    .unwrap();
    let bad_repeat = rounds.replace(
        ":repeat {:max_rounds 3 :independent true}",
        ":repeat {:max_rounds 0 :bogus 1}",
    );
    assert_ne!(bad_repeat, rounds);
    std::fs::write(&bad, bad_repeat).unwrap();
    let (code, _, _, v) = err(&["validate", s(&bad)]);
    assert_eq!(code, "invalid_args", "{v}");
    assert_eq!(
        v["error"]["details"]["diagnostics"][0]["rule"], "invalid_repeat",
        "{v}"
    );
    let toml = dir.path().join("x.toml");
    std::fs::write(&toml, "x").unwrap();
    let (code, dcode, _, _) = err(&["validate", s(&toml)]);
    assert_eq!(
        (code.as_str(), dcode.as_str()),
        ("unsupported", "unsupported_extension")
    );
    // Store options do not apply.
    let out = pim()
        .args([
            "--json",
            "--store",
            "ladybug:/nonexistent",
            "doc",
            "ready",
            s(&inst),
        ])
        .output()
        .unwrap();
    assert_eq!(json(&out)["error"]["code"], "invalid_args");

    // Human output.
    let out = pim().args(["doc", "ready", s(&inst)]).output().unwrap();
    assert!(out.status.success());
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .contains("choose-engine")
    );
}

fn claim_child(inst: &Path, by: &str) -> Child {
    pim()
        .args(["--json", "doc", "claim", s(inst), "research", "--by", by])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn assignee_events(inst: &Path) -> usize {
    String::from_utf8(std::fs::read(inst).unwrap())
        .unwrap()
        .matches("\"field\" \"assignee\"")
        .count()
}

/// O-02: two real concurrent processes claim `research`. Exactly one
/// succeeds; the other gets `conflict` (`assignee_set_to_other`, after
/// re-reading under the lock); the file holds exactly one claim. Round 0
/// holds the lock while both processes start, so both are provably
/// contending when it is released; later rounds race freely.
#[test]
fn o02_concurrent_claimers_exactly_one_wins() {
    for round in 0..4 {
        let (_dir, _def, inst) = setup();
        let held = (round == 0)
            .then(|| pim_app::document::file::lock(&inst, Duration::from_secs(5)).unwrap());
        let mut a = claim_child(&inst, "alice");
        let mut b = claim_child(&inst, "bob");
        if held.is_some() {
            std::thread::sleep(Duration::from_millis(300));
            assert!(a.try_wait().unwrap().is_none(), "alice waits for the lock");
            assert!(b.try_wait().unwrap().is_none(), "bob waits for the lock");
        }
        drop(held);
        let oa = a.wait_with_output().unwrap();
        let ob = b.wait_with_output().unwrap();
        let (va, vb) = (json(&oa), json(&ob));
        let results = [(&va, oa.status.code()), (&vb, ob.status.code())];
        let wins: Vec<_> = results.iter().filter(|(v, _)| v["ok"] == true).collect();
        let losses: Vec<_> = results.iter().filter(|(v, _)| v["ok"] == false).collect();
        assert_eq!(wins.len(), 1, "round {round}: {va} / {vb}");
        assert_eq!(losses.len(), 1);
        let (lv, lcode) = losses[0];
        assert_eq!(lv["error"]["code"], "conflict", "round {round}: {lv}");
        assert_eq!(*lcode, Some(4));
        assert!(
            lv["error"]["message"]
                .as_str()
                .unwrap()
                .contains("is assigned to"),
            "{lv}"
        );
        assert_eq!(assignee_events(&inst), 1, "round {round}");
        let show = ok(&["show", s(&inst), "research"]);
        let winner = if va["ok"] == true { "alice" } else { "bob" };
        assert_eq!(show["node"]["props"]["assignee"], winner);
        assert_eq!(ok(&["validate", s(&inst)])["valid"], true);
    }
}

/// O-09: parse, validate, instantiate and every operation run with `PATH`
/// pointing only at trap executables (including `test`, which F-01's
/// `decide` check names, and agent/shell names). Any process launch would
/// leave a mark; none does.
#[test]
fn o09_no_subprocess_or_agent_is_launched() {
    let dir = tempfile::tempdir().unwrap();
    let trap = dir.path().join("trap");
    std::fs::create_dir(&trap).unwrap();
    let marker = dir.path().join("spawned.log");
    for name in [
        "test", "sh", "bash", "zsh", "env", "git", "python", "python3", "uv", "node", "npx",
        "claude", "acpx", "codex", "agent", "worker", "momotron", "make", "cargo", "herdr",
    ] {
        let p = trap.join(name);
        std::fs::write(
            &p,
            format!("#!/bin/sh\necho \"{name} $*\" >> '{}'\n", marker.display()),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    let def = dir.path().join("issue-plan.edn");
    std::fs::write(&def, f01()).unwrap();
    let inst = dir.path().join("plan.edn");
    let run = |args: &[&str]| {
        let out = pim()
            .env("PATH", &trap)
            .current_dir(dir.path())
            .arg("--json")
            .arg("doc")
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    };
    run(&["validate", s(&def)]);
    run(&["instantiate", s(&def), s(&inst)]);
    run(&["validate", s(&inst)]);
    run(&["ready", s(&inst)]);
    run(&["show", s(&inst), "decide"]);
    run(&["claim", s(&inst), "research"]);
    run(&["close", s(&inst), "research"]);
    run(&["claim", s(&inst), "decide"]);
    run(&["close", s(&inst), "decide"]);
    run(&["reopen", s(&inst), "decide"]);
    run(&["set", s(&inst), "decide", "--set-str", "note=x"]);
    run(&["update", s(&inst), s(&def)]);
    run(&["export", s(&inst), "--definition"]);
    run(&["edit", s(&def), "decide", "--set-str", "title=y"]);
    assert!(
        !marker.exists(),
        "a process was launched: {}",
        std::fs::read_to_string(&marker).unwrap_or_default()
    );
    // The trap itself works.
    let out = Command::new(trap.join("test")).arg("-s").output().unwrap();
    assert!(out.status.success());
    assert!(marker.exists());
}

/// F6 (P3 correction 1): `conflict` and `appspec_violation` passed through
/// from app dispatch carry `details.document_code`, `details.rule` (for
/// appspec violations) and `details.diagnostics` in the `pim doc` envelope.
#[test]
fn passthrough_errors_carry_details() {
    let (_dir, _def, inst) = setup();
    ok(&["claim", s(&inst), "research", "--by", "alice"]);
    let (code, dcode, exit, v) = err(&["claim", s(&inst), "research", "--by", "bob"]);
    assert_eq!(
        (code.as_str(), dcode.as_str(), exit),
        ("conflict", "conflict", 4)
    );
    let d = &v["error"]["details"]["diagnostics"][0];
    assert_eq!(d["code"], "conflict");
    assert!(
        d["message"].as_str().unwrap().contains("is assigned to"),
        "{v}"
    );

    let (code, dcode, exit, v) = err(&["set", s(&inst), "decide", "--set", "status=\"bogus\""]);
    assert_eq!(
        (code.as_str(), dcode.as_str(), exit),
        ("appspec_violation", "appspec_violation", 2)
    );
    assert_eq!(v["error"]["details"]["rule"], "unknown_status", "{v}");
    assert_eq!(
        v["error"]["details"]["diagnostics"][0]["rule"],
        "unknown_status"
    );
}

// ------------------------------------------------------------------ P4

/// P4 CLI: `freeze` / `restore` / `--frozen` spelling and envelopes.
/// freeze → already restored (exit 0, no write) → frozen ready/claim/close
/// → restore of the stale file is `conflict` (`destination_not_empty`) →
/// export from the store reloads; the source file never changes.
#[test]
fn p4_freeze_restore_and_frozen_operations() {
    let (dir, def, inst) = setup();
    ok(&["claim", s(&inst), "research"]);
    let source = std::fs::read(&inst).unwrap();
    let db = dir.path().join("plan.db");
    let v = ok(&["freeze", s(&inst), s(&db)]);
    assert_eq!(v["status"], "restored");
    assert_eq!(v["events"], 17);
    assert_eq!(v["namespace"], "storage-plan");
    let v = ok(&["freeze", s(&inst), s(&db)]);
    assert_eq!(v["status"], "already_restored");
    let v = ok(&["restore", s(&inst), s(&db)]);
    assert_eq!(v["status"], "already_restored");

    let ready_frozen = || -> Vec<String> {
        ok(&["--frozen", "ready", s(&db)])["ready"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(ready_frozen(), ["choose-engine", "e1"]);
    let v = ok(&["--frozen", "close", s(&db), "research"]);
    assert_eq!(v["written"], true);
    assert_eq!(ready_frozen(), ["choose-engine", "decide", "e1"]);
    // A stale expected frontier on the store.
    let (code, dcode, exit, _) = err(&[
        "--frozen",
        "claim",
        s(&db),
        "decide",
        "--expected-frontier",
        &"0".repeat(64),
    ]);
    assert_eq!(
        (code.as_str(), dcode.as_str(), exit),
        ("conflict", "revision_conflict", 4)
    );
    let v = ok(&["--frozen", "show", s(&db), "research"]);
    assert_eq!(v["node"]["effective_status"], "closed");

    // The instance file is stale now; restoring it again is refused.
    let (code, dcode, _, _) = err(&["restore", s(&inst), s(&db)]);
    assert_eq!(
        (code.as_str(), dcode.as_str()),
        ("conflict", "destination_not_empty")
    );
    assert_eq!(
        std::fs::read(&inst).unwrap(),
        source,
        "source never written"
    );

    // Export from the store (instance and definition), then reload.
    let out = dir.path().join("re.edn");
    ok(&["--frozen", "export", s(&db), "--out", s(&out)]);
    let v = ok(&["validate", s(&out)]);
    // One more than before #67: the close also writes `status = "closed"`.
    assert_eq!(v["events"], 19);
    assert_eq!(ready(&out), ["choose-engine", "decide", "e1"]);
    let text = ok(&["--frozen", "export", s(&db), "--definition"])["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(text.contains(":role :definition"));

    // Integrity refusals keep their document codes on the CLI.
    let bad = dir.path().join("bad.edn");
    let t = String::from_utf8(source.clone()).unwrap().replacen(
        "\"value\" \"in_progress\"",
        "\"value\" \"closed\"",
        1,
    );
    std::fs::write(&bad, t).unwrap();
    let (code, dcode, exit, _) = err(&["restore", s(&bad), s(&dir.path().join("x.db"))]);
    assert_eq!(
        (code.as_str(), dcode.as_str(), exit),
        ("invalid_args", "digest_mismatch", 2)
    );
    assert!(!dir.path().join("x.db").exists());
    let (code, dcode, _, _) = err(&["restore", s(&def), s(&dir.path().join("x.db"))]);
    assert_eq!(
        (code.as_str(), dcode.as_str()),
        ("invalid_args", "role_mismatch")
    );
    // --frozen does not apply to file-only commands.
    let (code, _, _, _) = err(&["--frozen", "validate", s(&inst)]);
    assert_eq!(code, "invalid_args");
}

/// C10.5 across processes: two real `pim` processes claim `research` on one
/// frozen store. Exactly one succeeds; the other gets `conflict` after its
/// catch-up inside its serialized frozen command; the store holds exactly
/// one claim. Round 0 holds the store's exclusive (owner-protocol) lock
/// while both start: both wait for it, then serialize.
#[test]
fn p4_concurrent_frozen_claimers_exactly_one_wins() {
    for round in 0..4 {
        let (dir, _def, inst) = setup();
        let db = dir.path().join("plan.db");
        ok(&["freeze", s(&inst), s(&db)]);
        let (held_tx, held_rx) = std::sync::mpsc::channel::<()>();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let holder = (round == 0).then(|| {
            let db = db.clone();
            std::thread::spawn(move || {
                let (rt, st) = owner_dirs();
                let rt = pim_owner::Runtime::at(rt, st).unwrap();
                pim_owner::owner::exclusive_maintenance(&db, &rt, Duration::from_secs(10), |_| {
                    held_tx.send(()).unwrap();
                    release_rx.recv().unwrap();
                    Ok(())
                })
                .unwrap();
            })
        });
        if holder.is_some() {
            held_rx.recv().unwrap();
        }
        let child = |who: &str| {
            pim()
                .args([
                    "--json",
                    "doc",
                    "--frozen",
                    "claim",
                    s(&db),
                    "research",
                    "--by",
                    who,
                ])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        };
        let mut a = child("alice");
        let mut b = child("bob");
        if let Some(h) = holder {
            std::thread::sleep(Duration::from_millis(300));
            assert!(
                a.try_wait().unwrap().is_none(),
                "alice waits for the store lock"
            );
            assert!(
                b.try_wait().unwrap().is_none(),
                "bob waits for the store lock"
            );
            release_tx.send(()).unwrap();
            h.join().unwrap();
        }
        let oa = a.wait_with_output().unwrap();
        let ob = b.wait_with_output().unwrap();
        let (va, vb) = (json(&oa), json(&ob));
        let results = [(&va, oa.status.code()), (&vb, ob.status.code())];
        let wins: Vec<_> = results.iter().filter(|(v, _)| v["ok"] == true).collect();
        let losses: Vec<_> = results.iter().filter(|(v, _)| v["ok"] == false).collect();
        assert_eq!(wins.len(), 1, "round {round}: {va} / {vb}");
        let (lv, lcode) = losses[0];
        assert_eq!(lv["error"]["code"], "conflict", "round {round}: {lv}");
        assert_eq!(*lcode, Some(4));
        assert!(
            lv["error"]["message"]
                .as_str()
                .unwrap()
                .contains("is assigned to"),
            "{lv}"
        );
        // New frozen stores are journal-authority stores (Git command
        // journal + derived Ladybug graph); nobody holds it now. The claims
        // are read from the authoritative journal, not the native graph.
        assert!(
            pim_ladybug::LadybugStore::is_journal_store(&db),
            "journal-authority store"
        );
        assert!(
            !db.join(pim_ladybug::envelope::ENVELOPE_FILE).exists(),
            "no native envelope at the store root"
        );
        let (export, _head) = pim_ladybug::LadybugStore::read_journal_export(&db).unwrap();
        let claims = export
            .events()
            .iter()
            .filter(|i| i.ns.as_str() == "storage-plan")
            .filter(|i| matches!(&i.op, pim_core::Op::Set { field, .. } if field == "assignee"))
            .count();
        assert_eq!(claims, 1, "round {round}");
        let winner = if va["ok"] == true { "alice" } else { "bob" };
        let show = ok(&["--frozen", "show", s(&db), "research"]);
        assert_eq!(show["node"]["props"]["assignee"], winner);
    }
}

// ------------------------------------------------------------------ P5

const S01: &str = "../pim-document/tests/appdef/issue.app.edn";
const SKETCH: &str = "../pim-document/tests/fixtures/sketch/app-definition-issue.sketch.edn";
const EDN_ISSUE_HASH: &str = "bc4ad21526ca8df47c28bde93bf5d0d48f04f1d654d5e2d0d69c344d40dab505";
/// blake2b-256 of the pre-EDN `apps/compat/issue.toml` (the historical
/// shipped hash).
const OLD_ISSUE_HASH: &str = "6756aa8d567d2049980ecea6f36a0fbf49f063c389c4d65b9be31804c86664c5";

fn here(rel: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(rel)
        .to_str()
        .unwrap()
        .to_string()
}

/// P5 CLI: `app-compile`, `app-export`, `validate` of an app-definition and
/// `--app-file` with an `.edn` app-definition (pinned, since the embedded
/// TOML `issue` app is always in the catalog).
#[test]
fn p5_app_definitions() {
    let dir = tempfile::tempdir().unwrap();
    let s01 = here(S01);
    let v = ok(&["app-compile", &s01]);
    assert_eq!(v["app"], "issue");
    assert_eq!(v["version"], 1);
    assert_eq!(v["app_hash"], EDN_ISSUE_HASH);
    let toml = v["toml"].as_str().unwrap();
    assert!(toml.starts_with("[app]\nname = \"issue\"\nversion = 1\n"));
    let v = ok(&["validate", &s01]);
    assert_eq!(v["role"], "app-definition");
    assert_eq!(v["app_hash"], EDN_ISSUE_HASH);
    // Human output: exactly the TOML (see p5_app_compile_stdout_is_the_hashed_toml).
    let out = pim().args(["doc", "app-compile", &s01]).output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.starts_with("[app]\n"), "{text}");

    // Export the shipped TOML; the export compiles to the same canonical
    // TOML, hence the same app hash, as S-01.
    let exported = dir.path().join("issue.app.edn");
    let issue_toml = here("../../apps/compat/issue.toml");
    let v = ok(&["app-export", &issue_toml, "--out", s(&exported)]);
    assert_eq!(v["role"], "app-definition");
    assert_eq!(
        ok(&["app-compile", s(&exported)])["app_hash"],
        EDN_ISSUE_HASH
    );
    let v = ok(&["app-export", &issue_toml]);
    assert_eq!(
        v["text"].as_str().unwrap(),
        std::fs::read_to_string(&exported).unwrap()
    );
    let (code, dcode, exit, _) = err(&["app-export", &issue_toml, "--out", s(&exported)]);
    assert_eq!(
        (code.as_str(), dcode.as_str(), exit),
        ("conflict", "destination_not_empty", 4)
    );

    // `(form ...)` is refused (B-3 proposed), with the file named.
    let (code, dcode, _, v) = err(&["app-compile", &here(SKETCH)]);
    assert_eq!(
        (code.as_str(), dcode.as_str()),
        ("unsupported", "unsupported_construct")
    );
    let d = &v["error"]["details"]["diagnostics"][0];
    assert!(
        d["message"]
            .as_str()
            .unwrap()
            .contains("form (B-3, proposed)")
    );
    assert_eq!(d["file"], here(SKETCH));
    // A bad `--app-file` app-definition refuses the whole command.
    let (code, dcode, _, _) = err(&["--app-file", &here(SKETCH), "validate", &s01]);
    assert_eq!(
        (code.as_str(), dcode.as_str()),
        ("unsupported", "unsupported_construct")
    );

    // Instantiate F-01 with the EDN-defined app. S-01 is issue revision 1,
    // byte-equal in canonical TOML to the pin-only historical entry
    // (apps/compat/issue.v1.app.edn), so the explicit `--app-file` adds no
    // second `issue` entry: no ambiguity, and the unpinned definition
    // resolves to the bundled default (revision 2, apps/issue.app.edn).
    let def = dir.path().join("issue-plan.edn");
    std::fs::write(&def, f01()).unwrap();
    let inst = dir.path().join("plan.edn");
    let default_hash = ok(&["app-compile", &here("../../apps/issue.app.edn")])["app_hash"].clone();
    assert_ne!(default_hash, EDN_ISSUE_HASH);
    let v = ok(&["--app-file", &s01, "instantiate", s(&def), s(&inst)]);
    assert_eq!(v["instance"]["app"]["hash"], default_hash);
    std::fs::remove_file(&inst).unwrap();
    // The pre-EDN TOML (apps/compat/issue.toml) next to the default is a
    // second `issue` document: unpinned is ambiguous.
    let compat = here("../../apps/compat/issue.toml");
    let (code, dcode, _, _) = err(&["--app-file", &compat, "instantiate", s(&def), s(&inst)]);
    assert_eq!(
        (code.as_str(), dcode.as_str()),
        ("invalid_args", "app_ambiguous")
    );
    assert!(!inst.exists());
    let pin = |h: &str| {
        String::from_utf8(f01()).unwrap().replacen(
            "{:app issue}",
            &format!("{{:app issue :app_hash \"{h}\"}}"),
            1,
        )
    };
    // Pinned to the historical hash: refused by the default alone, resolved
    // with the compatibility TOML.
    std::fs::write(&def, pin(OLD_ISSUE_HASH)).unwrap();
    let (code, dcode, _, _) = err(&["instantiate", s(&def), s(&inst)]);
    assert_eq!(
        (code.as_str(), dcode.as_str()),
        ("invalid_args", "app_hash_mismatch")
    );
    let v = ok(&["--app-file", &compat, "instantiate", s(&def), s(&inst)]);
    assert_eq!(v["instance"]["app"]["hash"], OLD_ISSUE_HASH);
    assert!(ok(&["validate", s(&inst)])["role"] == "instance");
    std::fs::remove_file(&inst).unwrap();

    let pinned = pin(EDN_ISSUE_HASH);
    std::fs::write(&def, pinned).unwrap();
    ok(&["--app-file", &s01, "instantiate", s(&def), s(&inst)]);
    assert_eq!(ready(&inst), ["choose-engine", "e1", "research"]);
    ok(&["claim", s(&inst), "research"]);
    ok(&["close", s(&inst), "research"]);
    assert_eq!(ready(&inst), ["choose-engine", "decide", "e1"]);
    // The instance carries its pinned app: no --app-file needed to reopen.
    let v = ok(&["validate", s(&inst)]);
    assert_eq!(v["role"], "instance");
    let text = std::fs::read_to_string(&inst).unwrap();
    assert!(text.contains(EDN_ISSUE_HASH));
    assert!(text.contains("edn_source_sha256"));
    // The pinned EDN hash is the shipped default: it resolves with no app file.
    let other = dir.path().join("plan2.edn");
    ok(&["instantiate", s(&def), s(&other)]);
}

/// Correction 1: human `app-compile` stdout is exactly the canonical TOML
/// (its blake2b-256 is the reported `app_hash`); the hash line is stderr.
#[test]
fn p5_app_compile_stdout_is_the_hashed_toml() {
    let s01 = here(S01);
    let out = pim().args(["doc", "app-compile", &s01]).output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8(out.stdout).unwrap();
    let reported = ok(&["app-compile", &s01]);
    assert_eq!(pim_app::config::spec_hash(&stdout), EDN_ISSUE_HASH);
    assert_eq!(reported["app_hash"], EDN_ISSUE_HASH);
    assert_eq!(stdout, reported["toml"].as_str().unwrap());
    assert!(stdout.starts_with("[app]\n"));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        format!("# app_hash {EDN_ISSUE_HASH}\n")
    );
    // `--json` writes nothing to stderr.
    let out = pim()
        .args(["--json", "doc", "app-compile", &s01])
        .output()
        .unwrap();
    assert!(out.stderr.is_empty());
}

/// Correction 1: an instance pinned to the EDN v1 app keeps using v1 when
/// a newer v2 app-definition is passed in the catalog (`--app-file`).
#[test]
fn p5_pinned_instance_ignores_newer_catalog_app() {
    let dir = tempfile::tempdir().unwrap();
    let s01 = here(S01);
    // v2: version 2 and no `reopen` command.
    let text = std::fs::read_to_string(&s01).unwrap();
    let text = text.replacen("(app issue {:version 1}", "(app issue {:version 2}", 1);
    let start = text.find("    (command reopen").unwrap();
    let end = start + text[start..].find("\n    ;; Built-in").unwrap();
    let v2_text = format!("{}{}", &text[..start], &text[end + 1..]);
    let v2 = dir.path().join("v2.edn");
    std::fs::write(&v2, &v2_text).unwrap();
    let v2_hash = ok(&["app-compile", s(&v2)])["app_hash"]
        .as_str()
        .unwrap()
        .to_string();
    assert_ne!(v2_hash, EDN_ISSUE_HASH);

    let def = dir.path().join("issue-plan.edn");
    let pinned = String::from_utf8(f01()).unwrap().replacen(
        "{:app issue}",
        &format!("{{:app issue :app_hash \"{EDN_ISSUE_HASH}\"}}"),
        1,
    );
    std::fs::write(&def, pinned).unwrap();
    let inst = dir.path().join("plan.edn");
    ok(&["--app-file", &s01, "instantiate", s(&def), s(&inst)]);

    let v2a = s(&v2).to_string();
    let with_v2 = |args: &[&str]| {
        let mut a = vec!["--app-file", v2a.as_str()];
        a.extend_from_slice(args);
        ok(&a)
    };
    let ready = |v: Value| -> Vec<String> {
        v["ready"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(
        ready(with_v2(&["ready", s(&inst)])),
        ["choose-engine", "e1", "research"]
    );
    with_v2(&["claim", s(&inst), "research"]);
    with_v2(&["close", s(&inst), "research"]);
    assert_eq!(
        ready(with_v2(&["ready", s(&inst)])),
        ["choose-engine", "decide", "e1"]
    );
    // `reopen` exists only in the pinned v1 spec.
    with_v2(&["reopen", s(&inst), "research"]);
    assert_eq!(
        ready(with_v2(&["ready", s(&inst)])),
        ["choose-engine", "e1", "research"]
    );
    let saved = std::fs::read_to_string(&inst).unwrap();
    assert!(saved.contains(EDN_ISSUE_HASH));
    assert!(!saved.contains(&v2_hash));
}

/// Every entry of `dir`, sorted (to prove nothing else was created).
fn listing(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

/// C8.6 `pim doc format`: stdout by default (exactly the canonical bytes),
/// `--out` creates a new file only, the source is never modified, and no
/// store, lock or temp file is left behind.
#[test]
fn format_stdout_and_new_file_only() {
    let dir = tempfile::tempdir().unwrap();
    let def = dir.path().join("src.edn");
    std::fs::write(&def, f01()).unwrap();
    let golden = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../pim-document/tests/format/issue-plan.canonical.edn"),
    )
    .unwrap();

    // Human mode: stdout is exactly the canonical bytes.
    let out = pim()
        .current_dir(dir.path())
        .args(["doc", "format", "src.edn"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, golden);
    // JSON mode carries the same text.
    let v = ok(&["format", s(&def)]);
    assert_eq!(v["role"], "definition");
    assert_eq!(v["text"].as_str().unwrap().as_bytes(), golden.as_slice());
    assert_eq!(listing(dir.path()), ["src.edn"]);

    // --out: a new file with the same bytes.
    let o = dir.path().join("canon.edn");
    let v = ok(&["format", s(&def), "--out", s(&o)]);
    assert_eq!(v["file"], s(&o));
    assert_eq!(std::fs::read(&o).unwrap(), golden);
    assert_eq!(listing(dir.path()), ["canon.edn", "src.edn"]);

    // An existing --out (including the source itself) is refused unchanged.
    std::fs::write(&o, b"keep me").unwrap();
    for target in [&o, &def] {
        let (code, dcode, exit, _) = err(&["format", s(&def), "--out", s(target)]);
        assert_eq!(
            (code.as_str(), dcode.as_str(), exit),
            ("conflict", "destination_not_empty", 4)
        );
    }
    assert_eq!(std::fs::read(&o).unwrap(), b"keep me");
    assert_eq!(std::fs::read(&def).unwrap(), f01(), "source unchanged");
    assert_eq!(listing(dir.path()), ["canon.edn", "src.edn"]);

    // A missing parent directory is not_found, naming the --out path.
    let missing = dir.path().join("nope").join("c.edn");
    let (code, _, exit, v) = err(&["format", s(&def), "--out", s(&missing)]);
    assert_eq!((code.as_str(), exit), ("not_found", 3), "{v}");
    assert!(
        v["error"]["message"].as_str().unwrap().contains(&format!(
            "{}: parent directory does not exist",
            missing.display()
        )),
        "{v}"
    );
    assert_eq!(listing(dir.path()), ["canon.edn", "src.edn"]);

    // A wrong extension for --out is refused before anything is written.
    let (_, dcode, _, _) = err(&["format", s(&def), "--out", s(&dir.path().join("x.txt"))]);
    assert_eq!(dcode, "unsupported_extension");
    assert_eq!(listing(dir.path()), ["canon.edn", "src.edn"]);
}

/// Refusals keep the exact document codes, and create no output file.
#[test]
fn format_refusals() {
    let dir = tempfile::tempdir().unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let o = dir.path().join("o.edn");
    for (input, want) in [
        (
            "../pim-app/tests/fixtures/s02-instance-issue-plan.edn",
            "role_mismatch",
        ),
        (
            "../pim-document/tests/appdef/issue.app.edn",
            "role_mismatch",
        ),
        (
            "../pim-document/tests/fixtures/invalid/unbalanced.edn",
            "unbalanced_delimiter",
        ),
        (
            "../pim-document/tests/fixtures/invalid/app-unresolved.edn",
            "app_unresolved",
        ),
        (
            "../pim-document/tests/fixtures/invalid/unresolved-reference.edn",
            "unresolved_reference",
        ),
    ] {
        let p = root.join(input);
        let (_, dcode, _, v) = err(&["format", s(&p), "--out", s(&o)]);
        assert_eq!(dcode, want, "{input}: {v}");
        assert!(listing(dir.path()).is_empty(), "{input}");
    }
    // --frozen does not apply.
    let (code, _, exit, _) = err(&["--frozen", "format", s(&root.join(F01))]);
    assert_eq!((code.as_str(), exit), ("invalid_args", 2));
}

/// `--app-file` adds a caller app to the catalog, as for the other verbs.
#[test]
fn format_accepts_app_file() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("myapp.toml");
    let toml = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/compat/issue.toml"),
    )
    .unwrap()
    .replacen("name = \"issue\"", "name = \"myapp\"", 1);
    assert!(toml.contains("name = \"myapp\""));
    std::fs::write(&app, toml).unwrap();
    let def = dir.path().join("d.edn");
    std::fs::write(
        &def,
        "(pim {:format :pim/document :version 1 :role :definition}\n  (namespace n {:app myapp}\n    (task a {:title \"A\"}) ; comment\n    (epic b)))\n",
    )
    .unwrap();
    let (_, dcode, _, _) = err(&["format", s(&def)]);
    assert_eq!(dcode, "app_unresolved");
    let v = ok(&["--app-file", s(&app), "format", s(&def)]);
    assert_eq!(
        v["text"],
        "(pim {:format :pim/document :version 1 :role :definition}\n  (namespace n {:app myapp}\n    (node a :task {:title \"A\"})\n    (node b :epic)))\n"
    );
}

/// `pim doc --help`: the summary names every subcommand, in the order of
/// the Commands list.
#[test]
fn doc_help_lists_every_subcommand() {
    let out = pim().args(["doc", "--help"]).output().unwrap();
    let help = String::from_utf8(out.stdout).unwrap();
    let summary: Vec<&str> = help
        .lines()
        .next()
        .unwrap()
        .trim_start_matches("PIM EDN documents:")
        .split([' ', ','])
        .filter(|w| !w.is_empty())
        .collect();
    let commands: Vec<&str> = help
        .split("Commands:\n")
        .nth(1)
        .unwrap()
        .lines()
        .take_while(|l| l.starts_with("  "))
        .map(|l| l.split_whitespace().next().unwrap())
        .filter(|c| *c != "help")
        .collect();
    assert_eq!(commands.len(), 22, "{commands:?}");
    assert_eq!(summary, commands);
    let ex = commands.iter().position(|c| *c == "export").unwrap();
    assert_eq!(commands[ex + 1], "format");
}
