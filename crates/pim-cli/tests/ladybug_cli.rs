//! Plan `ladybugdb-option-b`, step `app-documents` (check target
//! `ladybug_cli`): the actual `pim` executable on the LadybugDB owner path.
//!
//! Every command here is a real `pim` process. `--store ladybug:DIR`
//! connects one owner session per invocation (its own writer replica and
//! actor) to the store's private owner, auto-starting `pim owner serve` from
//! this very executable (`PATH` is unusable, so nothing else can be
//! launched). Covered: generic, app and process verbs; many concurrent
//! client processes on one store (state-dependent checks serialize on the
//! owner, exactly one claim wins); app errors rolling back whole commands;
//! independent stores with independent owners; explicit Git and memory
//! locators; and the EDN freeze/restore lifecycle into absent, empty and
//! non-empty destinations with byte-preserving refusals and the owner lock.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;

const F01: &str = "../pim-document/tests/fixtures/valid/issue-plan.edn";

/// A private test environment: short runtime/state directories and every
/// store whose owner must be stopped when the test ends.
struct Env {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    stores: RefCell<Vec<PathBuf>>,
}

impl Env {
    fn new() -> Env {
        let tmp = tempfile::Builder::new()
            .prefix("lc")
            .tempdir_in("/tmp")
            .unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        Env {
            _tmp: tmp,
            root,
            stores: RefCell::new(Vec::new()),
        }
    }

    fn dir(&self, name: &str) -> PathBuf {
        let d = self.root.join(name);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A store path (registered for owner shutdown).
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
            // An unrelated `pim` earlier on PATH must never be launched.
            .env("PATH", "/nonexistent");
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

    /// `data` of a successful command.
    fn ok(&self, cwd: &Path, args: &[&str]) -> Value {
        let (v, code) = self.run(cwd, args);
        assert_eq!(code, 0, "pim {args:?}: {v}");
        assert_eq!(v["ok"], true, "pim {args:?}: {v}");
        v["data"].clone()
    }

    /// `(error code, exit code, envelope)` of a failing command.
    fn err(&self, cwd: &Path, args: &[&str]) -> (String, i32, Value) {
        let (v, code) = self.run(cwd, args);
        assert_eq!(v["ok"], false, "pim {args:?} should fail: {v}");
        (v["error"]["code"].as_str().unwrap().to_string(), code, v)
    }

    fn owner_status(&self, store: &Path) -> Value {
        self.ok(&self.root, &["owner", "status", "--store-dir", s(store)])
    }

    fn stop(&self, store: &Path) {
        let _ = self
            .cmd(&self.root, "tester")
            .args(["--json", "owner", "stop", "--store-dir", s(store)])
            .output();
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        for st in self.stores.borrow().iter() {
            if st.exists() {
                self.stop(st);
            }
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

/// Original events of a store with no live owner: from the Git command
/// journal of a journal-authority store (the default format), or a
/// read-only native open of a legacy native-authoritative store.
fn events(store: &Path) -> Vec<pim_core::Iota> {
    if pim_ladybug::LadybugStore::is_journal_store(store) {
        return pim_ladybug::LadybugStore::read_journal_export(store)
            .unwrap()
            .0
            .events();
    }
    pim_ladybug::LadybugStore::read_export(store, &pim_ladybug::EngineConfig::default())
        .unwrap()
        .events()
}

fn committed_lamport(env: &Env, store: &Path) -> u64 {
    env.owner_status(store)["owner"]["committed_lamport"]
        .as_u64()
        .unwrap()
}

/// Store files (relative path, bytes) outside the owner's lock directory.
fn snapshot(db: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            let rel = p.strip_prefix(root).unwrap().to_string_lossy().to_string();
            if rel == "owner" {
                continue;
            }
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                out.push((rel, std::fs::read(&p).unwrap()));
            }
        }
    }
    let mut v = Vec::new();
    walk(db, db, &mut v);
    v.sort();
    v
}

// ------------------------------------------------------------ verbs

/// `init`, generic verbs (node/edge/label/comment), the issue app's
/// template commands and readiness builtin all run through the owner; the
/// local config records the explicit LadybugDB store.
#[test]
fn generic_and_app_verbs_through_owner() {
    let env = Env::new();
    let proj = env.dir("proj");
    let st = env.store("s1");
    let d = env.ok(&proj, &["--store", &uri(&st), "init", "--app", "issue"]);
    assert_eq!(d["app"], "issue");
    assert!(d["store"].as_str().unwrap().starts_with("ladybug:"), "{d}");
    let cfg = std::fs::read_to_string(proj.join(".pim/pim.toml")).unwrap();
    assert!(cfg.contains("ladybug:"), "{cfg}");

    // From here on the store is found through .pim/pim.toml.
    let a = env.ok(&proj, &["create", "first"])["node"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let b = env.ok(&proj, &["create", "second", "--needs", &a])["node"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let ready = |env: &Env| -> Vec<String> {
        let v = env.ok(&proj, &["ready"]);
        v["ready"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["id"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(ready(&env), vec![a.clone()]);
    env.ok(&proj, &["claim", &a]);
    env.ok(&proj, &["close", &a]);
    assert_eq!(ready(&env), vec![b.clone()]);
    env.ok(&proj, &["label", "add", &b, "area:storage"]);
    env.ok(&proj, &["comment", &b, "routed through the owner"]);
    let shown = env.ok(&proj, &["node", "show", &b]);
    assert!(
        shown["node"]["labels"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l == "area:storage"),
        "{shown}"
    );
    let first = env.ok(&proj, &["node", "show", &a]);
    assert_eq!(first["node"]["status"], "closed");
    assert_eq!(first["node"]["props"]["assignee"], "tester");

    // One owner serves the store; nothing is left mid-transaction.
    let status = env.owner_status(&st);
    assert_eq!(status["owner"]["active_transactions"], 0, "{status}");
    assert_eq!(
        status["endpoint"]["native_library_source"],
        "release:LadybugDB/ladybug/v0.22.3"
    );
    let pid = status["owner"]["pid"].as_u64().unwrap();
    env.ok(&proj, &["node", "list"]);
    assert_eq!(env.owner_status(&st)["owner"]["pid"].as_u64().unwrap(), pid);
}

/// The process app's `run` verbs through the owner: start, claim and
/// complete a run (each one owner transaction).
#[test]
fn process_runs_through_owner() {
    let env = Env::new();
    let d = env.dir("proc");
    let st = env.store("sp");
    env.ok(&d, &["--store", &uri(&st), "init", "--app", "process"]);
    let node = |kind: &str, props: &[&str], labels: &[&str]| -> String {
        let mut a = vec!["node", "create", "--kind", kind];
        for p in props {
            a.extend(["--prop", p]);
        }
        for l in labels {
            a.extend(["--label", l]);
        }
        env.ok(&d, &a)["node"]["id"].as_str().unwrap().to_string()
    };
    let q = node("process", &["title=\"Q\""], &["pim-alias:q"]);
    let s2 = node("start-event", &[], &[]);
    let t2 = node("task", &["executor={\"kind\":\"agent\"}"], &[]);
    let e2 = node("end-event", &[], &[]);
    for x in [&s2, &t2, &e2] {
        env.ok(&d, &["edge", "add", x, &q, "--type", "element-of"]);
    }
    env.ok(&d, &["edge", "add", &s2, &t2, "--type", "sequence-flow"]);
    env.ok(&d, &["edge", "add", &t2, &e2, "--type", "sequence-flow"]);
    let v = env.ok(&d, &["run", "start", "q"]);
    let run = v["run"].as_str().unwrap().to_string();
    assert_eq!(v["actionable"][0]["element_id"], t2.as_str());
    let o = v["actionable"][0]["occurrence"]
        .as_str()
        .unwrap()
        .to_string();
    env.ok(&d, &["run", "claim", &o]);
    // A second claim of the same occurrence is refused on current state.
    let (code, _, v) = env.err(&d, &["run", "claim", &o]);
    assert_eq!(code, "conflict", "{v}");
    let v = env.ok(&d, &["run", "complete", &o, "--result", "\"done\""]);
    assert_eq!(v["run_status"], "completed");
    assert_eq!(env.ok(&d, &["run", "show", &run])["completed"], true);
}

// ------------------------------------------------- concurrent clients

/// Many `pim` client processes on one store at once: every create commits
/// with its own writer replica; two processes claiming the same task are
/// serialized by the owner and exactly one wins (the loser's
/// state-dependent check sees the winner's committed claim).
#[test]
fn concurrent_clients_one_store() {
    let env = Env::new();
    let d = env.dir("c");
    let st = env.store("sc");
    env.ok(&d, &["--store", &uri(&st), "init", "--app", "issue"]);
    let n = 8;
    let children: Vec<_> = (0..n)
        .map(|k| {
            env.cmd(&d, &format!("actor{k}"))
                .args(["--json", "--replica", &format!("r{k}"), "create"])
                .arg(format!("task {k}"))
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for c in children {
        let out = c.wait_with_output().unwrap();
        let v = json(&out);
        assert_eq!(v["ok"], true, "{v}");
    }
    let listed = env.ok(&d, &["node", "list"]);
    assert_eq!(listed["nodes"].as_array().unwrap().len(), n, "{listed}");

    let x = env.ok(&d, &["create", "contested"])["node"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let claimers: Vec<_> = ["alice", "bob"]
        .iter()
        .map(|who| {
            env.cmd(&d, who)
                .args(["--json", "--replica", &format!("r-{who}"), "claim", &x])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let outs: Vec<Value> = claimers
        .into_iter()
        .map(|c| json(&c.wait_with_output().unwrap()))
        .collect();
    let wins = outs.iter().filter(|v| v["ok"] == true).count();
    assert_eq!(wins, 1, "{outs:?}");
    let loss = outs.iter().find(|v| v["ok"] == false).unwrap();
    assert_eq!(loss["error"]["code"], "conflict", "{loss}");

    env.stop(&st);
    let evs = events(&st);
    let claims: Vec<_> = evs
        .iter()
        .filter(|i| matches!(&i.op, pim_core::Op::Set { field, .. } if field == "assignee"))
        .collect();
    assert_eq!(claims.len(), 1);
    let winner = claims[0].by.as_ref().unwrap().as_str().to_string();
    assert_eq!(claims[0].replica.as_str(), format!("r-{winner}"));
    // Every client's writer replica and actor are in the journal.
    for k in 0..n {
        assert!(
            evs.iter().any(|i| i.replica.as_str() == format!("r{k}")
                && i.by.as_ref().map(|a| a.as_str()) == Some(&format!("actor{k}"))),
            "replica r{k}"
        );
    }
    let stamps: std::collections::BTreeSet<_> = evs
        .iter()
        .map(|i| {
            (
                i.ns.as_str().to_string(),
                i.lamport,
                i.replica.as_str().to_string(),
            )
        })
        .collect();
    assert_eq!(stamps.len(), evs.len(), "unique stamps");
}

/// App errors through the owner roll back the whole command: nothing
/// commits (the owner's committed lamport is unchanged) and the error keeps
/// its stable code and exit status.
#[test]
fn app_errors_roll_back_through_owner() {
    let env = Env::new();
    let d = env.dir("e");
    let st = env.store("se");
    env.ok(&d, &["--store", &uri(&st), "init", "--app", "issue"]);
    let id = env.ok(&d, &["create", "t"])["node"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let before = committed_lamport(&env, &st);
    let (code, exit, _) = env.err(&d, &["node", "create", "--kind", "anything"]);
    assert_eq!(code, "appspec_violation");
    assert_ne!(exit, 0);
    let (code, _, _) = env.err(&d, &["claim", &"f".repeat(64)]);
    assert_eq!(code, "not_found");
    env.ok(&d, &["claim", &id]);
    let after_claim = committed_lamport(&env, &st);
    assert!(after_claim > before);
    let (code, exit, v) = self_conflict(&env, &d, &id);
    assert_eq!((code.as_str(), exit), ("conflict", 4), "{v}");
    assert_eq!(
        committed_lamport(&env, &st),
        after_claim,
        "nothing committed"
    );
    env.stop(&st);
    assert!(
        events(&st)
            .iter()
            .all(|i| i.by.as_ref().map(|a| a.as_str()) != Some("intruder")),
        "the refused claim wrote nothing"
    );
}

fn self_conflict(env: &Env, d: &Path, id: &str) -> (String, i32, Value) {
    let out = env
        .cmd(d, "intruder")
        .args(["--json", "claim", id])
        .output()
        .unwrap();
    let v = json(&out);
    (
        v["error"]["code"].as_str().unwrap_or("").to_string(),
        out.status.code().unwrap_or(-1),
        v,
    )
}

/// Independent stores have independent owners (different processes) and
/// independent histories.
#[test]
fn independent_stores_have_independent_owners() {
    let env = Env::new();
    let (da, db) = (env.dir("a"), env.dir("b"));
    let (sa, sb) = (env.store("sa"), env.store("sb"));
    env.ok(&da, &["--store", &uri(&sa), "init", "--app", "issue"]);
    env.ok(&db, &["--store", &uri(&sb), "init", "--app", "issue"]);
    env.ok(&da, &["create", "only in a"]);
    let pa = env.owner_status(&sa)["owner"]["pid"].as_u64().unwrap();
    let pb = env.owner_status(&sb)["owner"]["pid"].as_u64().unwrap();
    assert_ne!(pa, pb);
    assert_eq!(
        env.ok(&da, &["node", "list"])["nodes"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        env.ok(&db, &["node", "list"])["nodes"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    // Stopping one owner leaves the other serving.
    env.stop(&sa);
    assert_eq!(env.owner_status(&sb)["owner"]["pid"].as_u64().unwrap(), pb);
}

/// Locators: `ladybug-memory:` is process-local (nothing survives the
/// invocation); explicit Git stays Git; a missing `ladybug:` store is
/// `not_found` and nothing is created; a SQLite file named as a LadybugDB
/// store is refused unchanged.
#[test]
fn explicit_locators() {
    let env = Env::new();
    let d = env.dir("l");
    let v = env.ok(
        &d,
        &[
            "--store",
            "ladybug-memory:",
            "--namespace",
            "work",
            "node",
            "create",
            "--kind",
            "x",
        ],
    );
    assert!(v["node"]["id"].is_string());
    let v = env.ok(
        &d,
        &[
            "--store",
            "ladybug-memory:",
            "--namespace",
            "work",
            "node",
            "list",
        ],
    );
    assert_eq!(v["nodes"].as_array().unwrap().len(), 0);

    let git = d.join("central.git");
    let g = format!("git:{}", git.display());
    env.ok(&d, &["--store", &g, "init", "--app", "issue"]);
    env.ok(&d, &["--store", &g, "create", "in git"]);
    assert!(git.join("HEAD").exists(), "a bare Git repository");
    assert_eq!(
        env.ok(&d, &["--store", &g, "node", "list"])["nodes"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let missing = d.join("missing");
    let (code, _, _) = env.err(&d, &["--store", &uri(&missing), "node", "list"]);
    assert_eq!(code, "not_found");
    assert!(!missing.exists());

    // A pre-retirement SQLite journal (header magic; SQLite is retired, so
    // no SQLite library writes it any more).
    let sqlite = d.join("old.db");
    let mut legacy = b"SQLite format 3\0".to_vec();
    legacy.extend(std::iter::repeat_n(0x5a, 4080));
    std::fs::write(&sqlite, &legacy).unwrap();
    let (code, _, v) = env.err(
        &d,
        &["--store", &format!("sqlite:{}", sqlite.display()), "init"],
    );
    assert_eq!(code, "unsupported", "{v}");
    let bytes = std::fs::read(&sqlite).unwrap();
    assert_eq!(bytes, legacy);
    let (code, _, v) = env.err(&d, &["--store", &uri(&sqlite), "node", "list"]);
    assert_eq!(code, "unsupported", "{v}");
    assert!(
        v["error"]["message"].as_str().unwrap().contains("SQLite"),
        "{v}"
    );
    assert_eq!(std::fs::read(&sqlite).unwrap(), bytes, "unchanged");
}

// ------------------------------------------------ freeze / restore

/// The store's original events, exported through its live owner.
fn owner_export(env: &Env, d: &Path, db: &Path) -> Value {
    let v = env.ok(
        d,
        &[
            "owner",
            "client",
            "--store-dir",
            s(db),
            "--replica",
            "x",
            "export",
        ],
    );
    v["export"]["events"].clone()
}

fn doc_setup(env: &Env) -> (PathBuf, PathBuf) {
    let d = env.dir("doc");
    let def = d.join("issue-plan.edn");
    std::fs::write(
        &def,
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(F01)).unwrap(),
    )
    .unwrap();
    let inst = d.join("plan.edn");
    env.ok(&d, &["doc", "instantiate", s(&def), s(&inst)]);
    (d, inst)
}

/// The EDN lifecycle on LadybugDB through the CLI: freeze into an absent
/// path, idempotent restore, frozen operations, refusals of non-empty and
/// conflicting destinations with unchanged bytes, restore into an existing
/// empty store, invalid documents never touching the destination, the
/// frozen store served as an ordinary LadybugDB store, and the owner lock
/// excluding frozen writes while an owner runs.
#[test]
fn freeze_restore_lifecycle() {
    let env = Env::new();
    let (d, inst) = doc_setup(&env);
    let db = env.store("plan.db");
    let v = env.ok(&d, &["doc", "freeze", s(&inst), s(&db)]);
    assert_eq!(v["status"], "restored");
    // New frozen stores are journal-authority stores, not legacy
    // native-authoritative ones.
    assert!(pim_ladybug::LadybugStore::is_journal_store(&db));
    assert!(!db.join(pim_ladybug::envelope::ENVELOPE_FILE).exists());
    let v = env.ok(&d, &["doc", "restore", s(&inst), s(&db)]);
    assert_eq!(v["status"], "already_restored");
    env.ok(&d, &["doc", "--frozen", "claim", s(&db), "research"]);

    // The (now stale) document conflicts with the advanced store.
    let before = snapshot(&db);
    let (code, _, v) = env.err(&d, &["doc", "restore", s(&inst), s(&db)]);
    assert_eq!(code, "conflict", "{v}");
    assert_eq!(
        v["error"]["details"]["document_code"],
        "destination_not_empty"
    );
    assert_eq!(snapshot(&db), before, "byte-preserving refusal");

    // An existing empty store (created through the owner CLI).
    let empty = env.store("empty");
    env.ok(&d, &["owner", "init", "--store-dir", s(&empty)]);
    let v = env.ok(&d, &["doc", "restore", s(&inst), s(&empty)]);
    assert_eq!(v["status"], "restored");
    assert_eq!(
        env.ok(&d, &["doc", "--frozen", "export", s(&empty)])["text"],
        Value::String(String::from_utf8(std::fs::read(&inst).unwrap()).unwrap())
    );

    // An invalid document never touches either destination kind.
    let bad = d.join("bad.edn");
    let text = std::fs::read_to_string(&inst).unwrap();
    std::fs::write(&bad, text.replacen("{\"at\"", "{\"x\" 1 \"at\"", 1)).unwrap();
    let absent = d.join("absent.db");
    let (code, _, _) = env.err(&d, &["doc", "restore", s(&bad), s(&absent)]);
    assert_eq!(code, "invalid_args");
    assert!(!absent.exists());
    let before = snapshot(&db);
    let (_, _, v) = env.err(&d, &["doc", "restore", s(&bad), s(&db)]);
    assert_eq!(
        v["error"]["details"]["document_code"],
        "unknown_event_field"
    );
    assert_eq!(snapshot(&db), before);

    // The frozen store is an ordinary LadybugDB store: generic verbs reach
    // it through its owner (same events, same app binding).
    let listed = env.ok(
        &d,
        &[
            "--store",
            &uri(&db),
            "--namespace",
            "storage-plan",
            "node",
            "list",
        ],
    );
    assert!(listed["nodes"].as_array().unwrap().len() >= 4, "{listed}");
    // While that owner runs, frozen writes are excluded; nothing is
    // written (the owner's own open/checkpoint may rewrite file pages, so
    // the original events are compared here, not bytes).
    let before = owner_export(&env, &d, &db);
    let (code, _, v) = env.err(
        &d,
        &[
            "doc",
            "--frozen",
            "claim",
            s(&db),
            "decide",
            "--lock-timeout-ms",
            "300",
        ],
    );
    assert_eq!(code, "db_busy", "{v}");
    assert_eq!(v["error"]["details"]["document_code"], "lock_unavailable");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("live owner"),
        "{v}"
    );
    env.stop(&db);
    assert_eq!(serde_json::to_value(events(&db)).unwrap(), before);
    env.ok(&d, &["doc", "--frozen", "claim", s(&db), "decide"]);
    // The instance file was never written after the freeze.
    assert_eq!(std::fs::read_to_string(&inst).unwrap(), text);
}
