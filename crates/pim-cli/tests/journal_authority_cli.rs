//! Journal-authority surfaces of the actual `pim` executable (plan
//! `ladybugdb-journal-authority`, node `documents-bindings`, check target
//! `journal_authority_cli`).
//!
//! Every command is a real `pim` process reaching its store's owner
//! (auto-started from this very executable). The oracle is the store's Git
//! command journal read independently and read-only
//! (`LadybugStore::journal_head_at` / `journal_history_at`), never the
//! CLI's own report or the derived native graph:
//!
//! * the default `ladybug:` store is a journal-authority store; each
//!   mutating command's success envelope carries its durable receipt
//!   (`command`) naming exactly the authority head it published; reads
//!   carry none; concurrent CLI processes get distinct, gap-free heads;
//! * a real committed-but-unmaterialized command (owner fault hook in this
//!   test build) is `committed_pending` (exit 7) with its receipt, further
//!   writes are blocked (`command_rejected`, exit 4) and a restarted owner
//!   materializes the command without re-executing it;
//! * full authority backup/restore through `pim owner backup` /
//!   `restore-backup`: exclusive with a live owner, no-clobber, tamper
//!   refusal, identical restored chain;
//! * retired formats: a native-authoritative store directory and the
//!   `git:` backend are refused with `unsupported`, no fallback, nothing
//!   created or modified;
//! * offline rebuild: `pim owner maintenance --action rebuild` repairs a
//!   store reported as `rebuild_required` and refuses when the native data
//!   shows history the journal lacks;
//! * `pim doc freeze` creates a journal-authority store with one import
//!   command.
//!
//! MIT, James Dixson.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use pim_core::authority::{CommandKind, HeadId};
use pim_ladybug::LadybugStore;
use serde_json::Value;

const F01: &str = "../pim-document/tests/fixtures/valid/issue-plan.edn";

struct Env {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    stores: RefCell<Vec<PathBuf>>,
    children: RefCell<Vec<Child>>,
}

impl Env {
    fn new() -> Env {
        let tmp = tempfile::Builder::new()
            .prefix("ja")
            .tempdir_in("/tmp")
            .unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        Env {
            _tmp: tmp,
            root,
            stores: RefCell::new(Vec::new()),
            children: RefCell::new(Vec::new()),
        }
    }

    fn dir(&self, name: &str) -> PathBuf {
        let d = self.root.join(name);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn store(&self, name: &str) -> PathBuf {
        let p = self.root.join(name);
        self.stores.borrow_mut().push(p.clone());
        p
    }

    fn cmd(&self, cwd: &Path, actor: &str) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_pim"));
        c.current_dir(cwd)
            .env("PIM_ACTOR", actor)
            .env("PIM_OWNER_RUNTIME_DIR", self.root.join("rt"))
            .env("PIM_OWNER_STATE_DIR", self.root.join("st"))
            .env_remove("PIM_OWNER_FAULT")
            .env("PATH", "/nonexistent")
            .stdin(Stdio::null());
        c
    }

    fn run(&self, cwd: &Path, args: &[&str]) -> (Value, i32) {
        let out = self
            .cmd(cwd, "tester")
            .arg("--json")
            .args(args)
            .output()
            .unwrap();
        (json(&out), out.status.code().unwrap_or(-1))
    }

    /// The whole success envelope.
    fn ok_env(&self, cwd: &Path, args: &[&str]) -> Value {
        let (v, code) = self.run(cwd, args);
        assert_eq!(code, 0, "pim {args:?}: {v}");
        assert_eq!(v["ok"], true, "pim {args:?}: {v}");
        v
    }

    fn ok(&self, cwd: &Path, args: &[&str]) -> Value {
        self.ok_env(cwd, args)["data"].clone()
    }

    fn err(&self, cwd: &Path, args: &[&str]) -> (String, i32, Value) {
        let (v, code) = self.run(cwd, args);
        assert_eq!(v["ok"], false, "pim {args:?} should fail: {v}");
        (v["error"]["code"].as_str().unwrap().to_string(), code, v)
    }

    fn stop(&self, store: &Path) {
        let _ = self
            .cmd(&self.root, "tester")
            .args(["--json", "owner", "stop", "--store-dir", s(store)])
            .output();
    }

    /// Start `pim owner serve` explicitly with a test-only fault hook.
    fn serve_faulted(&self, store: &Path, fault: &str) {
        use std::io::{BufRead, BufReader};
        let mut c = self.cmd(&self.root, "owner");
        c.args([
            "owner",
            "serve",
            "--store-dir",
            s(store),
            "--idle-timeout-ms",
            "60000",
        ])
        .env("PIM_OWNER_FAULT", fault)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
        let mut child = c.spawn().unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.as_mut().unwrap())
            .read_line(&mut line)
            .unwrap();
        let ready: Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(ready["ready"], true, "{ready}");
        self.children.borrow_mut().push(child);
    }

    fn wait_children(&self) {
        let deadline = Instant::now() + Duration::from_secs(20);
        for c in self.children.borrow_mut().iter_mut() {
            loop {
                if c.try_wait().unwrap().is_some() {
                    break;
                }
                if Instant::now() > deadline {
                    let _ = c.kill();
                    let _ = c.wait();
                    panic!("faulted owner did not exit");
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        for st in self.stores.borrow().iter() {
            if st.exists() {
                self.stop(st);
            }
        }
        for c in self.children.borrow_mut().iter_mut() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

fn json(out: &Output) -> Value {
    let stdout = String::from_utf8_lossy(&out.stdout);
    serde_json::from_str(stdout.lines().last().unwrap_or("")).unwrap_or_else(|e| {
        panic!(
            "{e}: stdout={stdout} stderr={}",
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

fn uri(p: &Path) -> String {
    format!("ladybug:{}", p.display())
}

/// Independent oracle: the authority head read from the Git journal.
fn head(store: &Path) -> HeadId {
    LadybugStore::journal_head_at(store).unwrap()
}

fn head_of(receipt: &Value) -> HeadId {
    HeadId {
        sequence: receipt["head"]["sequence"].as_u64().unwrap(),
        id: receipt["head"]["id"].as_str().unwrap().to_string(),
    }
}

fn snapshot(root: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(base: &Path, p: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for e in std::fs::read_dir(p).unwrap() {
            let p = e.unwrap().path();
            let rel = p.strip_prefix(base).unwrap().to_string_lossy().to_string();
            if rel == "owner" {
                continue;
            }
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                out.push((rel, std::fs::read(&p).unwrap()));
            }
        }
    }
    let mut v = Vec::new();
    walk(root, root, &mut v);
    v.sort();
    v
}

fn node_id(v: &Value) -> String {
    v["data"]["node"]["id"].as_str().unwrap().to_string()
}

/// A project bound to the issue app on a new default-format store.
fn project(env: &Env, name: &str) -> (PathBuf, PathBuf) {
    let proj = env.dir(&format!("{name}-proj"));
    let st = env.store(name);
    env.ok(&proj, &["--store", &uri(&st), "init", "--app", "issue"]);
    (proj, st)
}

// ---- default format and receipts -----------------------------------------------

/// The default store is a journal-authority store. Every mutating command
/// reports a receipt naming exactly the head it published (one sequence
/// step, envelope with the same command id in the independently read
/// history); reads report none and publish nothing.
#[test]
fn default_store_commands_report_their_authority_head() {
    let env = Env::new();
    let (proj, st) = project(&env, "s1");
    assert!(LadybugStore::is_journal_store(&st));
    assert!(!st.join(pim_ladybug::envelope::ENVELOPE_FILE).exists());

    let mut seen: Vec<String> = Vec::new();
    for step in 0..3 {
        let before = head(&st);
        let args: Vec<String> = match step {
            0 => vec!["create".into(), "first".into()],
            1 => vec!["create".into(), "second".into()],
            _ => vec!["comment".into(), seen[0].clone(), "hello".into()],
        };
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let v = env.ok_env(&proj, &args);
        let cmd = &v["command"];
        assert_eq!(cmd["status"], "committed_applied", "{v}");
        let h = head_of(cmd);
        let now = head(&st);
        assert_eq!(h, now, "receipt names the authority head");
        assert_eq!(now.sequence, before.sequence + 1, "exactly one command");
        let history = LadybugStore::journal_history_at(&st).unwrap();
        let env_at = &history.last().unwrap().1;
        assert_eq!(env_at.command_id, cmd["command_id"].as_str().unwrap());
        assert_eq!(env_at.kind, CommandKind::Mutation);
        assert_eq!(
            cmd["event_count"].as_u64().unwrap() as usize,
            env_at.events.len()
        );
        if args[0] == "create" {
            seen.push(node_id(&v));
        }
    }
    // Reads: no receipt, nothing published.
    let before = head(&st);
    let v = env.ok_env(&proj, &["node", "list"]);
    assert!(v.get("command").is_none(), "{v}");
    let v = env.ok_env(&proj, &["node", "show", &seen[0]]);
    assert!(v.get("command").is_none(), "{v}");
    assert_eq!(head(&st), before);
}

/// Concurrent CLI processes on one store: every success has a distinct
/// receipt head, the heads are exactly the new suffix of the independently
/// read chain, and every command id is in it.
#[test]
fn concurrent_cli_clients_get_distinct_gap_free_receipts() {
    let env = Env::new();
    let (proj, st) = project(&env, "s2");
    let base = head(&st);
    let kids: Vec<Child> = (0..6)
        .map(|i| {
            env.cmd(&proj, &format!("c{i}"))
                .args(["--json", "create", &format!("t{i}")])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let mut heads = BTreeSet::new();
    let mut ids = BTreeSet::new();
    for k in kids {
        let out = k.wait_with_output().unwrap();
        let v = json(&out);
        assert_eq!(out.status.code(), Some(0), "{v}");
        let h = head_of(&v["command"]);
        assert!(heads.insert(h.sequence), "duplicate head {h:?}");
        ids.insert(v["command"]["command_id"].as_str().unwrap().to_string());
    }
    let history = LadybugStore::journal_history_at(&st).unwrap();
    let tail: Vec<_> = history
        .iter()
        .filter(|(h, _)| h.sequence > base.sequence)
        .collect();
    assert_eq!(tail.len(), 6, "one command per client, nothing else");
    let want: BTreeSet<u64> = tail.iter().map(|(h, _)| h.sequence).collect();
    assert_eq!(heads, want, "gap-free, exactly the published heads");
    let published: BTreeSet<String> = tail.iter().map(|(_, e)| e.command_id.clone()).collect();
    assert_eq!(ids, published);
}

/// A real committed command whose native materialization fails is
/// `committed_pending` (exit 7) with its durable receipt, never a plain
/// failure or success; further writes are blocked before publication;
/// after the faulted owner stops, a fresh owner materializes the command
/// (no re-execution: the chain does not grow) and it becomes readable.
#[test]
fn committed_pending_is_typed_and_resolves_without_reexecution() {
    let env = Env::new();
    let (proj, st) = project(&env, "s3");
    env.stop(&st);
    let base = head(&st);
    env.serve_faulted(&st, "native-after-writes");

    let (code, exit, v) = env.err(&proj, &["create", "pending-one"]);
    assert_eq!(code, "committed_pending", "{v}");
    assert_eq!(exit, 7);
    let d = &v["error"]["details"];
    assert_eq!(d["command_status"], "committed_pending");
    let committed = head(&st);
    assert_eq!(committed.sequence, base.sequence + 1, "durably committed");
    assert_eq!(head_of(&d["command"]["receipt"]), committed);
    let cid = d["command"]["receipt"]["command_id"]
        .as_str()
        .unwrap()
        .to_string();

    // Further work is blocked with a typed result (admission rejection or
    // the not-current freshness result of the command's reads), never an
    // unknown-verb or generic error; nothing new is published.
    for args in [
        vec!["create", "blocked"],
        vec![
            "node",
            "create",
            "--kind",
            "task",
            "--prop-str",
            "title=blocked",
        ],
    ] {
        let (code, exit, v) = env.err(&proj, &args);
        match code.as_str() {
            "command_rejected" => {
                assert_eq!(exit, 4);
                assert_eq!(v["error"]["details"]["command_status"], "rejected");
            }
            "not_current" => {
                assert_eq!(exit, 5);
                assert_eq!(
                    v["error"]["details"]["journal_head"].as_u64(),
                    Some(committed.sequence),
                    "{v}"
                );
            }
            other => panic!("{args:?}: expected a typed outcome, got {other}: {v}"),
        }
        assert_eq!(head(&st), committed);
    }

    // Stop the faulted owner; the next client auto-starts a healthy one,
    // which catches up from the journal.
    env.stop(&st);
    env.wait_children();
    let listed = env.ok(&proj, &["node", "list"]);
    let titles: Vec<String> = listed["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["props"]["title"].as_str().unwrap_or("").to_string())
        .collect();
    assert!(titles.iter().any(|t| t == "pending-one"), "{listed}");
    assert!(!titles.iter().any(|t| t == "blocked"), "{listed}");
    let history = LadybugStore::journal_history_at(&st).unwrap();
    assert_eq!(head(&st), committed, "no re-execution");
    assert_eq!(history.last().unwrap().1.command_id, cid);
    // Writes are admitted again.
    let v = env.ok_env(&proj, &["create", "after"]);
    assert_eq!(head_of(&v["command"]).sequence, committed.sequence + 1);
}

// ---- full authority backup / restore -------------------------------------------

#[test]
fn owner_backup_and_restore_preserve_the_exact_chain() {
    let env = Env::new();
    let (proj, st) = project(&env, "s4");
    let a = node_id(&env.ok_env(&proj, &["create", "a"]));
    env.ok(&proj, &["claim", &a]);
    let out = env.root.join("s4.backup.json");

    // Exclusive with a live owner: refused, nothing written.
    let (_, _, v) = env.err(
        &env.root,
        &[
            "owner",
            "backup",
            "--store-dir",
            s(&st),
            "--out",
            s(&out),
            "--lock-wait-ms",
            "300",
        ],
    );
    assert!(!out.exists(), "{v}");

    env.stop(&st);
    let history = LadybugStore::journal_history_at(&st).unwrap();
    let d = env.ok(
        &env.root,
        &["owner", "backup", "--store-dir", s(&st), "--out", s(&out)],
    );
    assert_eq!(d["commands"].as_u64().unwrap() as usize, history.len() - 1);
    assert_eq!(d["head"]["id"], history.last().unwrap().0.id);
    let bytes = std::fs::read(&out).unwrap();

    // Never overwritten.
    env.err(
        &env.root,
        &["owner", "backup", "--store-dir", s(&st), "--out", s(&out)],
    );
    assert_eq!(std::fs::read(&out).unwrap(), bytes);

    // Restore: identical chain, materialized, served like any store.
    let dst = env.store("s4-restored");
    let r = env.ok(
        &env.root,
        &[
            "owner",
            "restore-backup",
            "--from",
            s(&out),
            "--store-dir",
            s(&dst),
        ],
    );
    assert_eq!(r["head"]["id"], history.last().unwrap().0.id);
    assert_eq!(LadybugStore::journal_history_at(&dst).unwrap(), history);
    // While the original exists the restored copy carries the same store
    // identity: serving it is refused as a duplicate, never silently forked.
    let show = [
        "--store",
        &uri(&dst),
        "--namespace",
        "local",
        "node",
        "show",
        &a,
    ];
    let (code, _, _) = env.err(&proj, &show);
    assert_eq!(code, "duplicate_identity");
    assert!(std::fs::read(&out).is_ok());
    // Disaster recovery: the original is lost; after explicit
    // reconciliation the restored store serves the same history.
    std::fs::remove_dir_all(&st).unwrap();
    env.ok(&env.root, &["owner", "reconcile", "--store-dir", s(&dst)]);
    let shown = env.ok(&proj, &show);
    assert_eq!(shown["node"]["props"]["assignee"], "tester", "{shown}");
    assert_eq!(LadybugStore::journal_history_at(&dst).unwrap(), history);

    // No clobber of an existing destination.
    env.stop(&dst);
    let before = snapshot(&dst);
    env.err(
        &env.root,
        &[
            "owner",
            "restore-backup",
            "--from",
            s(&out),
            "--store-dir",
            s(&dst),
        ],
    );
    assert_eq!(snapshot(&dst), before);

    // A tampered backup is invalid input; nothing is published.
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    let last = doc["commands"].as_array().unwrap().len() - 1;
    doc["commands"][last]["envelope"]["recorded_at_ms"] = Value::from(1);
    let bad = env.root.join("bad.json");
    std::fs::write(&bad, serde_json::to_vec(&doc).unwrap()).unwrap();
    let bad_dst = env.root.join("bad-dst");
    let (code, exit, _) = env.err(
        &env.root,
        &[
            "owner",
            "restore-backup",
            "--from",
            s(&bad),
            "--store-dir",
            s(&bad_dst),
        ],
    );
    assert_eq!((code.as_str(), exit), ("invalid_args", 2));
    assert!(!bad_dst.exists());
}

// ---- explicit formats ---------------------------------------------------------------

/// A directory in the retired native-authoritative layout: `pim-store.json`
/// with format `pim-ladybug-store` and the database at the store root, no
/// command journal.
fn retired_layout(path: &Path) {
    std::fs::create_dir(path).unwrap();
    std::fs::write(
        path.join("pim-store.json"),
        br#"{"format": "pim-ladybug-store", "envelope_version": 1, "schema_version": 1}"#,
    )
    .unwrap();
    std::fs::write(path.join("graph.lbug"), vec![0x5a; 8192]).unwrap();
}

#[test]
fn retired_store_formats_are_refused_and_left_untouched() {
    let env = Env::new();
    let proj = env.dir("p5");

    // A retired native-authoritative store: refused with `unsupported` by
    // every command that would open or serve it, byte-for-byte unchanged.
    let legacy = env.root.join("legacy");
    retired_layout(&legacy);
    let before = snapshot(&legacy);
    let lout = env.root.join("legacy.json");
    let u = uri(&legacy);
    let off = format!("offline:{}", legacy.display());
    let cases: Vec<Vec<&str>> = vec![
        vec!["--store", &u, "--namespace", "work", "node", "list"],
        vec![
            "--store",
            &u,
            "--namespace",
            "work",
            "node",
            "create",
            "--kind",
            "task",
        ],
        vec!["--store", &u, "init", "--app", "issue"],
        vec!["--store", &off, "--namespace", "work", "node", "list"],
        vec!["owner", "start", "--store-dir", s(&legacy)],
        vec!["owner", "status", "--store-dir", s(&legacy)],
        vec!["owner", "reconcile", "--store-dir", s(&legacy)],
        vec![
            "owner",
            "maintenance",
            "--store-dir",
            s(&legacy),
            "--action",
            "rebuild",
        ],
        vec![
            "owner",
            "backup",
            "--store-dir",
            s(&legacy),
            "--out",
            s(&lout),
        ],
    ];
    for args in &cases {
        let (code, _, v) = env.err(&proj, args);
        assert_eq!(code, "unsupported", "{args:?}: {v}");
        let m = v["error"]["message"].as_str().unwrap_or_default();
        assert!(
            m.contains("pim-ladybug-store") && m.contains("retired"),
            "{args:?}: {v}"
        );
        assert_eq!(snapshot(&legacy), before, "{args:?} modified the store");
    }
    assert!(!lout.exists());
    assert!(!LadybugStore::is_journal_store(&legacy), "never converted");

    // Explicit git: the retired Git journal backend is refused before any
    // filesystem access, with no fallback store and no receipt.
    let git = env.root.join("j.git");
    let (code, _exit, v) = env.err(
        &proj,
        &[
            "--store",
            &format!("git:{}", git.display()),
            "--namespace",
            "work",
            "node",
            "create",
            "--kind",
            "task",
            "--prop-str",
            "title=g",
        ],
    );
    assert_eq!(code, "unsupported", "{v}");
    assert!(v.get("command").is_none(), "{v}");
    assert!(!git.exists(), "nothing created");

    // `owner init` defaults to journal authority; `--journal` is accepted.
    let j1 = env.store("j1");
    env.ok(&env.root, &["owner", "init", "--store-dir", s(&j1)]);
    let j2 = env.store("j2");
    env.ok(
        &env.root,
        &["owner", "init", "--store-dir", s(&j2), "--journal"],
    );
    assert!(LadybugStore::is_journal_store(&j1) && LadybugStore::is_journal_store(&j2));
    // No flag creates a native-authoritative store.
    let (v, exit) = env.run(
        &env.root,
        &[
            "owner",
            "init",
            "--store-dir",
            s(&env.root.join("j3")),
            "--legacy-native",
        ],
    );
    assert_ne!(exit, 0, "{v}");
    assert!(!env.root.join("j3").exists());
}

// ---- offline rebuild ---------------------------------------------------------------

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dst = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_tree(&e.path(), &dst);
        } else {
            std::fs::copy(e.path(), &dst).unwrap();
        }
    }
}

/// A store whose `native/` is gone reports `rebuild_required`; the offline
/// rebuild repairs it from the journal, which it never writes, and the
/// store then answers the same queries.
#[test]
fn offline_rebuild_repairs_a_store_reported_as_rebuild_required() {
    let env = Env::new();
    let (proj, st) = project(&env, "s7");
    let a = node_id(&env.ok_env(&proj, &["create", "first"]));
    env.ok(&proj, &["create", "second"]);
    env.ok(&proj, &["comment", &a, "hello"]);
    let queries: [&[&str]; 3] = [&["node", "list"], &["ready"], &["node", "show", &a]];
    let answers = |env: &Env| -> Vec<Value> { queries.iter().map(|q| env.ok(&proj, q)).collect() };
    let live = answers(&env);
    let rebuild = [
        "owner",
        "maintenance",
        "--store-dir",
        s(&st),
        "--action",
        "rebuild",
    ];

    // Refused while an owner runs: the rebuild is offline.
    let (code, _, v) = env.err(&env.root, &rebuild);
    assert_eq!(code, "already_owned", "{v}");
    env.stop(&st);

    let journal = snapshot(&st.join("journal"));
    let head_before = head(&st);
    std::fs::rename(st.join("native"), env.root.join("native-moved-away")).unwrap();
    for q in queries {
        let (code, exit, v) = env.err(&proj, q);
        assert_eq!((code.as_str(), exit), ("rebuild_required", 1), "{v}");
        let m = v["error"]["message"].as_str().unwrap();
        assert!(m.contains("pim owner maintenance --action rebuild"), "{m}");
        assert!(!m.contains("LadybugStore"), "{m}");
    }
    let (code, _, v) = env.err(&env.root, &["owner", "start", "--store-dir", s(&st)]);
    assert_eq!(code, "rebuild_required", "{v}");
    assert!(!st.join("native").exists(), "a refusal repairs nothing");
    assert_eq!(snapshot(&st.join("journal")), journal);

    let r = env.ok(&env.root, &rebuild);
    assert_eq!(r["action"], "rebuild", "{r}");
    assert_eq!(r["journal_modified"], false, "{r}");
    assert_eq!(
        r["head"]["sequence"].as_u64().unwrap(),
        head_before.sequence
    );
    assert_eq!(r["head"]["id"], head_before.id);
    assert_eq!(r["commands"].as_u64().unwrap(), head_before.sequence);
    assert!(r["events"].as_u64().unwrap() >= 3, "{r}");
    assert!(r["records"].as_u64().unwrap() >= 2, "{r}");
    assert!(
        r["preserved"].is_null(),
        "no native directory to preserve: {r}"
    );
    assert_eq!(snapshot(&st.join("journal")), journal, "journal untouched");
    assert_eq!(head(&st), head_before);

    assert_eq!(answers(&env), live, "same answers after the rebuild");
    env.stop(&st);

    // With a native directory present the replaced one is preserved.
    let r = env.ok(&env.root, &rebuild);
    let kept = PathBuf::from(r["preserved"].as_str().unwrap());
    assert!(
        kept.starts_with(st.join("native-evidence")) && kept.is_dir(),
        "{r}"
    );
    assert_eq!(snapshot(&st.join("journal")), journal);
    assert_eq!(answers(&env), live);
}

/// The rebuild refuses, changing nothing, when the native data shows
/// history the journal no longer holds.
#[test]
fn offline_rebuild_refuses_when_authority_history_is_missing() {
    let env = Env::new();
    let (proj, st) = project(&env, "s8");
    env.ok(&proj, &["create", "first"]);
    env.stop(&st);
    let old_journal = env.root.join("old-journal");
    copy_tree(&st.join("journal"), &old_journal);
    env.ok(&proj, &["create", "second"]);
    env.ok(&proj, &["create", "third"]);
    env.stop(&st);
    // The journal rolls back to an older valid prefix while the native
    // data is applied at the newer head.
    std::fs::remove_dir_all(st.join("journal")).unwrap();
    copy_tree(&old_journal, &st.join("journal"));
    let before = (snapshot(&st.join("journal")), snapshot(&st.join("native")));
    let (code, _, v) = env.err(
        &env.root,
        &[
            "owner",
            "maintenance",
            "--store-dir",
            s(&st),
            "--action",
            "rebuild",
        ],
    );
    assert_eq!(code, "authority_refused", "{v}");
    assert_eq!(
        (snapshot(&st.join("journal")), snapshot(&st.join("native"))),
        before,
        "refusal changed bytes"
    );
    assert!(!st.join("native-evidence").exists());
    // The store is not served either.
    let (v, exit) = env.run(&proj, &["node", "list"]);
    assert_ne!(exit, 0, "{v}");
}

// ---- EDN freeze -----------------------------------------------------------------

#[test]
fn doc_freeze_creates_a_journal_store_with_one_import() {
    let env = Env::new();
    let d = env.dir("p6");
    let def = d.join("issue-plan.edn");
    std::fs::write(
        &def,
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(F01)).unwrap(),
    )
    .unwrap();
    let inst = d.join("plan.edn");
    env.ok(&d, &["doc", "instantiate", s(&def), s(&inst)]);
    let db = env.store("plan.db");
    let v = env.ok(&d, &["doc", "freeze", s(&inst), s(&db)]);
    assert_eq!(v["status"], "restored");
    let history = LadybugStore::journal_history_at(&db).unwrap();
    assert_eq!(history.len(), 2);
    assert!(matches!(history[1].1.kind, CommandKind::Import { .. }));
    let exported = env.ok(&d, &["doc", "--frozen", "export", s(&db)]);
    assert_eq!(
        exported["text"].as_str().unwrap(),
        std::fs::read_to_string(&inst).unwrap()
    );
}
