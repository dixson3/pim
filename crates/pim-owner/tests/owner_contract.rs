//! owner_contract: private per-store owners, discovery and concurrent
//! clients, exercised with actual subprocesses of the `pim-owner` binary
//! (owners and clients), real linked Git worktrees, aliases, copies and
//! moves, several independent stores, wrong/stale/live endpoints, startup
//! races, lost acknowledgements and owner death.
//!
//! Every test uses its own private runtime/state directories and stores, so
//! tests are independent and run in parallel. Owners auto-started by
//! clients get a bounded idle timeout (long enough not to race the
//! assertions under machine load) and are stopped at the end of each test
//! (a guard also stops/kills leftovers on failure).

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

use pim_core::model::Props;
use pim_core::{AppSpec, GraphRead, Mutation, Namespace, Transactional};
use pim_ladybug::{EngineConfig, LadybugStore};
use pim_owner::client::OwnerCommand;
use pim_owner::wire::{self, BeginResult, Hello, Reply, Request, RunResult, StatusResult};
use pim_owner::{Client, ClientOptions, OwnerError, RemoteSession, Runtime};
use serde_json::{Value, json};

const BIN: &str = env!("CARGO_BIN_EXE_pim-owner");

// ---- harness ---------------------------------------------------------------------------

/// Per-test environment: a private runtime dir (short, under /tmp, for the
/// socket path limit), a state dir and a scratch dir.
struct Env {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    rt: PathBuf,
    st: PathBuf,
    stores: std::sync::Mutex<Vec<PathBuf>>,
    children: std::sync::Mutex<Vec<u32>>,
}

impl Env {
    fn new() -> Env {
        let tmp = tempfile::Builder::new()
            .prefix("po")
            .tempdir_in("/tmp")
            .unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        Env {
            rt: root.join("rt"),
            st: root.join("st"),
            root,
            _tmp: tmp,
            stores: Default::default(),
            children: Default::default(),
        }
    }

    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(BIN);
        c.args(args)
            .env("PIM_OWNER_RUNTIME_DIR", &self.rt)
            .env("PIM_OWNER_STATE_DIR", &self.st)
            .env_remove("PIM_OWNER_FAULT")
            .stdin(Stdio::null());
        c
    }

    /// Run to completion; parse the final JSON envelope line.
    fn run(&self, args: &[&str]) -> (i32, Value) {
        let out = self.cmd(args).output().unwrap();
        parse_out(&out)
    }

    fn ok(&self, args: &[&str]) -> Value {
        let (code, v) = self.run(args);
        assert_eq!(code, 0, "{args:?} failed: {v}");
        assert_eq!(v["ok"], json!(true), "{args:?}: {v}");
        v["data"].clone()
    }

    fn err(&self, args: &[&str]) -> (String, String) {
        let (code, v) = self.run(args);
        assert_ne!(code, 0, "{args:?} unexpectedly succeeded: {v}");
        (
            v["error"]["code"].as_str().unwrap_or("").to_string(),
            v["error"]["message"].as_str().unwrap_or("").to_string(),
        )
    }

    fn init(&self, name: &str) -> PathBuf {
        let p = self.root.join(name);
        let d = self.ok(&["init", "--store-dir", p.to_str().unwrap()]);
        assert!(d["store_uuid"].is_string());
        self.track(&p);
        p
    }

    fn track(&self, p: &Path) {
        self.stores.lock().unwrap().push(p.to_path_buf());
    }

    /// `client` op against `store` with auto-start (owner idles out fast).
    fn client(&self, store: &Path, replica: &str, op: &[&str]) -> (i32, Value) {
        let mut args = vec![
            "client",
            "--store-dir",
            store.to_str().unwrap(),
            "--owner-idle-timeout-ms",
            "60000",
            "--replica",
            replica,
        ];
        args.extend_from_slice(op);
        self.run(&args)
    }

    fn client_ok(&self, store: &Path, replica: &str, op: &[&str]) -> Value {
        let (code, v) = self.client(store, replica, op);
        assert_eq!(code, 0, "client {op:?} failed: {v}");
        v["data"].clone()
    }

    /// Foreground `serve` with extra flags/env; waits for the ready line.
    fn serve(&self, store: &Path, flags: &[&str], envs: &[(&str, &str)]) -> (Child, Value) {
        let mut args = vec!["serve", "--store-dir", store.to_str().unwrap()];
        args.extend_from_slice(flags);
        let mut c = self.cmd(&args);
        c.stdout(Stdio::piped()).stderr(Stdio::piped());
        for (k, v) in envs {
            c.env(k, v);
        }
        let mut child = c.spawn().unwrap();
        self.children.lock().unwrap().push(child.id());
        let mut line = String::new();
        BufReader::new(child.stdout.as_mut().unwrap())
            .read_line(&mut line)
            .unwrap();
        let ready: Value = serde_json::from_str(line.trim())
            .unwrap_or_else(|e| panic!("serve did not become ready ({e}): {line:?}"));
        assert_eq!(ready["ready"], json!(true), "{ready}");
        (child, ready)
    }

    fn runtime(&self) -> Runtime {
        Runtime::at(self.rt.clone(), self.st.clone()).unwrap()
    }

    fn opts(&self, replica: &str) -> ClientOptions {
        let mut o = ClientOptions::new(replica);
        o.runtime = Some(self.runtime());
        o.owner = Some(OwnerCommand::new(BIN, &["serve"]).unwrap());
        o.serve_args = vec!["--idle-timeout-ms".into(), "60000".into()];
        o
    }

    fn session(&self, store: &Path, replica: &str) -> RemoteSession {
        Client::connect(store, self.opts(replica))
            .unwrap()
            .into_session()
    }

    fn stop(&self, store: &Path) {
        let _ = self.run(&["stop", "--store-dir", store.to_str().unwrap()]);
    }

    fn status(&self, store: &Path) -> Value {
        self.ok(&["status", "--store-dir", store.to_str().unwrap()])
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        for s in self.stores.lock().unwrap().iter() {
            if s.exists() {
                let _ = self
                    .cmd(&[
                        "stop",
                        "--store-dir",
                        s.to_str().unwrap(),
                        "--wait-ms",
                        "3000",
                    ])
                    .stdout(Stdio::null())
                    .status();
            }
        }
        for pid in self.children.lock().unwrap().iter() {
            unsafe {
                libc::kill(*pid as i32, libc::SIGCONT);
                libc::kill(*pid as i32, libc::SIGKILL);
            }
        }
    }
}

fn parse_out(out: &Output) -> (i32, Value) {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let last = stdout.lines().last().unwrap_or("");
    let v: Value = serde_json::from_str(last).unwrap_or_else(|e| {
        panic!(
            "no JSON envelope ({e}); stdout={stdout:?} stderr={}",
            String::from_utf8_lossy(&out.stderr)
        )
    });
    (out.status.code().unwrap_or(-1), v)
}

fn alive(pid: u64) -> bool {
    unsafe { libc::kill(pid as i32, 0) == 0 }
}

fn wait_exit(child: &mut Child, timeout: Duration) -> std::process::ExitStatus {
    let t = Instant::now();
    loop {
        if let Some(s) = child.try_wait().unwrap() {
            return s;
        }
        assert!(t.elapsed() < timeout, "process {} did not exit", child.id());
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn sigkill(child: &mut Child) {
    unsafe {
        libc::kill(child.id() as i32, libc::SIGKILL);
    }
    let _ = child.wait();
}

fn events(v: &Value) -> Vec<Value> {
    v["export"]["events"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

fn export(env: &Env, store: &Path) -> Vec<Value> {
    events(&env.client_ok(store, "reader", &["export"]))
}

fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd {
            let p = e.unwrap().path();
            let md = std::fs::symlink_metadata(&p).unwrap();
            if md.is_dir() {
                out.extend(snapshot(&p));
            } else if md.is_file() {
                out.insert(p.clone(), std::fs::read(&p).unwrap());
            }
        }
    }
    out
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &t);
        } else {
            std::fs::copy(e.path(), t).unwrap();
        }
    }
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn raw_hello(socket: &Path, hello: Hello) -> Reply {
    let mut s = UnixStream::connect(socket).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    wire::write_frame(&mut s, &Request::Hello(hello)).unwrap();
    serde_json::from_slice(&wire::read_frame(&mut s, 1 << 20).unwrap()).unwrap()
}

fn hello_for(env: &Env, store: &Path) -> (Hello, PathBuf) {
    let (paths, _) = pim_owner::StorePaths::admit(store, &env.runtime()).unwrap();
    let ep = pim_owner::endpoint::Endpoint::read(&paths.endpoint)
        .unwrap()
        .expect("endpoint");
    let native = pim_ladybug::verify_linked().unwrap();
    (
        Hello {
            protocol: wire::PROTOCOL_VERSION,
            store_uuid: paths.store_uuid.clone(),
            canonical: paths.store.display().to_string(),
            generation: Some(ep.generation.clone()),
            native_library_source: native.library_source,
            native_storage_version: native.storage_version,
            replica: "raw".into(),
            actor: None,
            client: "raw".into(),
        },
        ep.socket,
    )
}

fn create_mut(title: &str) -> Mutation {
    let mut p = Props::new();
    p.insert("title".into(), json!(title));
    Mutation::create("task", p)
}

// ---- detached owner does not hold the caller's descriptors ---------------------------------

/// An auto-started owner outlives the client that spawned it, so it must not
/// keep any descriptor the client inherited. Otherwise a caller capturing the
/// client's output (a pipe) waits for EOF until the owner idles out. The
/// client is handed a non-close-on-exec pipe write end; once the client has
/// exited and the test drops its own copy, the read end must reach EOF while
/// the owner is still running.
#[test]
fn auto_started_owner_does_not_inherit_client_descriptors() {
    use std::os::fd::AsRawFd;
    use std::os::unix::process::CommandExt;
    use std::sync::mpsc;

    let env = Env::new();
    let store = env.init("s");
    let (mut rd, wr) = std::io::pipe().unwrap();
    let wr_fd = wr.as_raw_fd();
    const INHERITED: i32 = 9;
    let mut c = env.cmd(&[
        "client",
        "--store-dir",
        store.to_str().unwrap(),
        "--owner-idle-timeout-ms",
        "60000",
        "--replica",
        "r",
        "create",
        "--title",
        "inherit",
    ]);
    // SAFETY: dup2 is async-signal-safe; the new descriptor has no
    // close-on-exec flag, so the client (and anything it spawns without
    // sanitising descriptors) inherits it.
    unsafe {
        c.pre_exec(move || {
            if libc::dup2(wr_fd, INHERITED) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let (code, v) = parse_out(&c.output().unwrap());
    assert_eq!(code, 0, "{v}");
    drop(wr);

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = tx.send(rd.read_to_end(&mut buf));
    });
    let got = rx.recv_timeout(Duration::from_secs(10));
    assert!(
        matches!(got, Ok(Ok(0))),
        "inherited pipe not closed after the client exited: the detached owner holds it ({got:?})"
    );
    assert_eq!(env.status(&store)["state"], json!("running"));
}

// ---- many clients, one store ---------------------------------------------------------------

#[test]
fn many_client_processes_share_one_owner_with_their_own_identities() {
    let env = Env::new();
    let store = env.init("s");
    // Eight client processes start at once against a store with no owner:
    // they race to start it, converge on one, and write concurrently.
    let n = 8;
    let barrier = Arc::new(Barrier::new(n));
    let handles: Vec<_> = (0..n)
        .map(|i| {
            let b = barrier.clone();
            let store = store.clone();
            let mut c = env.cmd(&[
                "client",
                "--store-dir",
                store.to_str().unwrap(),
                "--owner-idle-timeout-ms",
                "60000",
                "--replica",
                &format!("r{i}"),
                "--actor",
                &format!("actor-{i}"),
                "create",
                "--count",
                "3",
                "--title",
                &format!("from {i}"),
            ]);
            std::thread::spawn(move || {
                b.wait();
                parse_out(&c.output().unwrap())
            })
        })
        .collect();
    let mut generations = BTreeSet::new();
    let mut created = BTreeSet::new();
    for h in handles {
        let (code, v) = h.join().unwrap();
        assert_eq!(code, 0, "{v}");
        generations.insert(
            v["data"]["owner"]["generation"]
                .as_str()
                .unwrap()
                .to_string(),
        );
        for id in v["data"]["created"].as_array().unwrap() {
            created.insert(id.as_str().unwrap().to_string());
        }
    }
    assert_eq!(
        generations.len(),
        1,
        "all clients reached one owner: {generations:?}"
    );
    assert_eq!(created.len(), n * 3);
    let st = env.status(&store);
    assert_eq!(st["state"], json!("running"));
    assert_eq!(
        st["owner"]["generation"].as_str().unwrap(),
        generations.iter().next().unwrap()
    );

    // Each client's replica and actor were preserved on its events.
    let evs = export(&env, &store);
    assert_eq!(evs.len(), n * 3);
    for i in 0..n {
        let mine: Vec<&Value> = evs
            .iter()
            .filter(|e| e["replica"] == json!(format!("r{i}")))
            .collect();
        assert_eq!(mine.len(), 3, "replica r{i}");
        assert!(mine.iter().all(|e| e["by"] == json!(format!("actor-{i}"))));
    }
    // Stamps are unique (serialized admission with clock catch-up).
    let stamps: BTreeSet<(u64, String)> = evs
        .iter()
        .map(|e| {
            (
                e["lamport"].as_u64().unwrap(),
                e["replica"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(stamps.len(), evs.len());

    // Coherent current reads: a write by one process is immediately visible
    // to the next process's read, through the same owner.
    for k in 0..3 {
        let w = env.client_ok(&store, "w", &["create", "--title", &format!("seq {k}")]);
        let id = w["created"][0].as_str().unwrap().to_string();
        let r = env.client_ok(&store, "r", &["list"]);
        assert!(
            r["ids"].as_array().unwrap().contains(&json!(id)),
            "stale read"
        );
    }
    // Clients never open the database themselves: the owner holds it.
    assert!(LadybugStore::open_journal(&store, &EngineConfig::default()).is_err());
    env.stop(&store);
    assert_eq!(env.status(&store)["state"], json!("stopped"));
}

#[test]
fn concurrent_owner_startup_converges_and_a_second_live_owner_is_refused() {
    let env = Env::new();
    let store = env.init("s");
    let n = 6;
    let barrier = Arc::new(Barrier::new(n));
    let handles: Vec<_> = (0..n)
        .map(|_| {
            let b = barrier.clone();
            let mut c = env.cmd(&["serve", "--store-dir", store.to_str().unwrap()]);
            c.stdout(Stdio::piped()).stderr(Stdio::null());
            std::thread::spawn(move || {
                b.wait();
                c.spawn().unwrap()
            })
        })
        .collect();
    let mut children: Vec<Child> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    for c in &children {
        env.children.lock().unwrap().push(c.id());
    }
    // All but one exit with already_owned (exit 3); one keeps serving.
    let t = Instant::now();
    let mut refused = 0;
    let mut running = Vec::new();
    while t.elapsed() < Duration::from_secs(30) {
        refused = 0;
        running.clear();
        for (i, c) in children.iter_mut().enumerate() {
            match c.try_wait().unwrap() {
                Some(s) => {
                    assert_eq!(s.code(), Some(3), "loser must exit already_owned");
                    refused += 1;
                }
                None => running.push(i),
            }
        }
        if refused == n - 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(refused, n - 1, "exactly one owner survives");
    assert_eq!(running.len(), 1);
    let mut loser_out = String::new();
    let loser = (0..n).find(|i| !running.contains(i)).unwrap();
    children[loser]
        .stdout
        .as_mut()
        .unwrap()
        .read_to_string(&mut loser_out)
        .unwrap();
    assert!(loser_out.contains("already_owned"), "{loser_out}");

    let winner_pid = children[running[0]].id();
    let st = env.status(&store);
    assert_eq!(st["owner"]["pid"].as_u64(), Some(u64::from(winner_pid)));
    // A later owner is refused too, and the live one is untouched.
    let (code, v) = env.run(&["serve", "--store-dir", store.to_str().unwrap()]);
    assert_eq!(code, 3, "{v}");
    assert_eq!(v["error"]["code"], json!("already_owned"));
    assert!(alive(u64::from(winner_pid)));
    // Offline exclusive maintenance is refused while an owner lives.
    let (code, _) = env.err(&[
        "maintenance",
        "--store-dir",
        store.to_str().unwrap(),
        "--offline-hold-ms",
        "10",
    ]);
    assert_eq!(code, "already_owned");
    env.stop(&store);
    let s = wait_exit(&mut children[running[0]], Duration::from_secs(20));
    assert!(s.success());
}

// ---- independent stores -------------------------------------------------------------------

#[test]
fn independent_stores_have_independent_owners_and_write_queues() {
    let env = Env::new();
    let stores: Vec<PathBuf> = (0..3).map(|i| env.init(&format!("s{i}"))).collect();
    // Store 0's owner has a short writer-queue bound.
    let (mut owner0, ready0) = env.serve(&stores[0], &["--writer-timeout-ms", "300"], &[]);
    let mut pids = BTreeSet::new();
    pids.insert(ready0["pid"].as_u64().unwrap());
    for s in &stores[1..] {
        let v = env.client_ok(s, "w", &["create"]);
        pids.insert(v["owner"]["pid"].as_u64().unwrap());
    }
    assert_eq!(pids.len(), 3, "one owner per store, none shared");

    // A long transaction holds store 0's writer lock.
    let mut holder = env
        .cmd(&[
            "client",
            "--store-dir",
            stores[0].to_str().unwrap(),
            "--replica",
            "holder",
            "hold-txn",
            "--ms",
            "2500",
        ])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(holder.stdout.as_mut().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert!(line.contains("open"), "{line}");

    // Other stores are unaffected (their own owners and write queues).
    for s in &stores[1..] {
        let t = Instant::now();
        env.client_ok(s, "fast", &["create"]);
        assert!(
            t.elapsed() < Duration::from_millis(2000),
            "store {s:?} was blocked"
        );
    }
    // A second writer on store 0 waits at most the bound, then db_busy.
    let t = Instant::now();
    let (code, v) = env.client(&stores[0], "late", &["create"]);
    assert_ne!(code, 0);
    assert_eq!(v["error"]["code"], json!("db_busy"), "{v}");
    assert!(t.elapsed() < Duration::from_millis(2400));
    // Readers are not blocked by the open transaction and do not see it.
    let r = env.client_ok(&stores[0], "reader", &["list"]);
    assert_eq!(r["count"], json!(0));

    let (code, out) = parse_out(&holder.wait_with_output().unwrap());
    assert_eq!(code, 0, "{out}");
    let r = env.client_ok(&stores[0], "reader", &["list"]);
    assert_eq!(r["count"], json!(1));
    env.client_ok(&stores[0], "late", &["create"]);

    // Per-store resource evidence: every owner is a separate process with
    // its own bounded footprint.
    let mut rss = Vec::new();
    for s in &stores {
        let st = env.status(s);
        rss.push(st["owner"]["max_rss_bytes"].as_u64().unwrap());
        assert_eq!(st["owner"]["max_connections"], json!(64));
    }
    eprintln!("per-store owner max RSS bytes: {rss:?}");
    for s in &stores {
        env.stop(s);
    }
    assert!(wait_exit(&mut owner0, Duration::from_secs(20)).success());
}

// ---- worktrees / routing --------------------------------------------------------------------

#[test]
fn linked_worktrees_share_the_common_store_and_isolation_is_explicit() {
    let env = Env::new();
    let main = env.root.join("repo");
    std::fs::create_dir_all(&main).unwrap();
    git(&main, &["init", "-q", "-b", "main"]);
    std::fs::write(main.join("README"), "x").unwrap();
    git(&main, &["add", "README"]);
    git(&main, &["commit", "-q", "-m", "init"]);
    let wt = env.root.join("wt");
    git(
        &main,
        &[
            "worktree",
            "add",
            "-q",
            wt.to_str().unwrap(),
            "-b",
            "feature",
        ],
    );
    let sub = wt.join("deep/dir");
    std::fs::create_dir_all(&sub).unwrap();

    let locate = |cwd: &Path, isolated: bool| -> Value {
        let mut a = vec!["locate", "--cwd", cwd.to_str().unwrap()];
        if isolated {
            a.push("--isolated");
        }
        env.ok(&a)
    };
    let shared = PathBuf::from(locate(&main, false)["resolved"]["store"].as_str().unwrap());
    assert_eq!(shared, main.join(".git/pim/store"));
    for cwd in [&wt, &sub] {
        let l = locate(cwd, false);
        assert_eq!(
            l["resolved"]["store"].as_str().unwrap(),
            shared.to_str().unwrap()
        );
        assert_eq!(l["resolved"]["how"], json!("git-common"));
    }
    let iso = PathBuf::from(locate(&wt, true)["resolved"]["store"].as_str().unwrap());
    assert_eq!(iso, main.join(".git/worktrees/wt/pim/isolated-store"));
    assert_ne!(iso, shared);
    let iso_main = PathBuf::from(locate(&main, true)["resolved"]["store"].as_str().unwrap());
    assert_ne!(iso_main, shared);

    // Create the shared store from the linked worktree; write from it.
    env.ok(&["init", "--cwd", wt.to_str().unwrap()]);
    env.track(&shared);
    let disc = |cwd: &Path, op: &[&str], isolated: bool| -> Value {
        let mut a = vec![
            "client",
            "--cwd",
            cwd.to_str().unwrap(),
            "--owner-idle-timeout-ms",
            "60000",
        ];
        if isolated {
            a.push("--isolated");
        }
        a.extend_from_slice(op);
        env.ok(&a)
    };
    let w = disc(&wt, &["create", "--title", "from worktree"], false);
    let id = w["created"][0].clone();
    // The main checkout and a subdirectory see it through the same owner.
    let r_main = disc(&main, &["list"], false);
    let r_sub = disc(&sub, &["list"], false);
    assert!(r_main["ids"].as_array().unwrap().contains(&id));
    assert_eq!(r_main["ids"], r_sub["ids"]);
    assert_eq!(w["owner"]["generation"], r_main["owner"]["generation"]);

    // Explicit isolation: a separate store with its own owner and data.
    env.ok(&["init", "--cwd", wt.to_str().unwrap(), "--isolated"]);
    env.track(&iso);
    let ri = disc(&wt, &["list"], true);
    assert_eq!(
        ri["count"],
        json!(0),
        "isolated store must not see shared data"
    );
    assert_ne!(ri["owner"]["generation"], r_main["owner"]["generation"]);
    disc(&wt, &["create", "--title", "isolated"], true);
    let r_main2 = disc(&main, &["list"], false);
    assert_eq!(r_main2["count"], json!(1), "isolated writes stay isolated");

    // A different repository resolves to its own store.
    let other = env.root.join("other");
    std::fs::create_dir_all(&other).unwrap();
    git(&other, &["init", "-q"]);
    let o = locate(&other, false);
    assert_ne!(
        o["resolved"]["store"].as_str().unwrap(),
        shared.to_str().unwrap()
    );
    // Outside any repository, discovery refuses (explicit locator needed).
    let outside = env.root.join("plain");
    std::fs::create_dir_all(&outside).unwrap();
    let (code, _) = env.err(&["locate", "--cwd", outside.to_str().unwrap()]);
    assert_eq!(code, "invalid_args");
    env.stop(&shared);
    env.stop(&iso);
}

#[test]
fn aliases_reach_one_owner_copies_and_moves_are_refused_until_reconciled() {
    let env = Env::new();
    let store = env.init("s");
    let w = env.client_ok(&store, "w", &["create", "--title", "orig"]);
    let gen0 = w["owner"]["generation"].clone();
    // Symlink alias and a `..` spelling reach the same owner.
    let link = env.root.join("alias");
    std::os::unix::fs::symlink(&store, &link).unwrap();
    let dotted = env.root.join("x/../s");
    std::fs::create_dir_all(env.root.join("x")).unwrap();
    for alias in [&link, &dotted] {
        let r = env.client_ok(alias, "a", &["list"]);
        assert_eq!(r["owner"]["generation"], gen0, "alias {alias:?}");
        assert_eq!(r["count"], json!(1));
    }

    // A copy taken while the owner runs carries the owner's endpoint; a
    // copy taken after stop carries none. Both are refused unchanged.
    let live_copy = env.root.join("live-copy");
    copy_dir(&store, &live_copy);
    env.stop(&store);
    let cold_copy = env.root.join("cold-copy");
    copy_dir(&store, &cold_copy);
    for copy in [&live_copy, &cold_copy] {
        let before = snapshot(copy);
        let (code, msg) = env.err(&["client", "--store-dir", copy.to_str().unwrap(), "list"]);
        assert_eq!(code, "duplicate_identity", "{copy:?}: {msg}");
        let (code, _) = env.err(&["serve", "--store-dir", copy.to_str().unwrap()]);
        assert_eq!(code, "duplicate_identity");
        let (code, _) = env.err(&["reconcile", "--store-dir", copy.to_str().unwrap()]);
        assert_eq!(code, "duplicate_identity");
        assert_eq!(snapshot(copy), before, "refusal must not modify the copy");
    }

    // A move keeps the identity; the stale claim/endpoint is refused until
    // the explicit reconciliation.
    let envelope_before = std::fs::read(store.join("pim-journal-store.json")).unwrap();
    let moved = env.root.join("moved");
    std::fs::rename(&store, &moved).unwrap();
    env.track(&moved);
    std::fs::remove_dir_all(&live_copy).unwrap();
    std::fs::remove_dir_all(&cold_copy).unwrap();
    let before = snapshot(&moved);
    let (code, msg) = env.err(&["client", "--store-dir", moved.to_str().unwrap(), "list"]);
    assert_eq!(code, "store_relocated", "{msg}");
    assert_eq!(snapshot(&moved), before);
    let r = env.ok(&["reconcile", "--store-dir", moved.to_str().unwrap()]);
    assert_eq!(r["previous"].as_str().unwrap(), store.to_str().unwrap());
    let l = env.client_ok(&moved, "m", &["list"]);
    assert_eq!(l["count"], json!(1), "data intact after move");
    assert_ne!(l["owner"]["generation"], gen0);
    assert_eq!(
        std::fs::read(moved.join("pim-journal-store.json")).unwrap(),
        envelope_before,
        "identity/envelope not mutated by reconciliation"
    );
    env.stop(&moved);
}

/// A directory in the retired native-authoritative layout: `pim-store.json`
/// with format `pim-ladybug-store` and the database at the store root, no
/// command journal.
fn retired_layout(path: &Path) {
    drop(LadybugStore::create_detached(path, &EngineConfig::default()).unwrap());
    let env_path = path.join("pim-store.json");
    let mut v: Value = serde_json::from_slice(&std::fs::read(&env_path).unwrap()).unwrap();
    v["format"] = json!("pim-ladybug-store");
    std::fs::write(&env_path, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
}

#[test]
fn a_retired_native_authoritative_store_is_refused_and_left_untouched() {
    let env = Env::new();
    let legacy = env.root.join("legacy");
    retired_layout(&legacy);
    let s = legacy.to_str().unwrap();
    let before = snapshot(&legacy);
    let out = env.root.join("legacy-backup.json");
    let cases: Vec<Vec<&str>> = vec![
        vec!["serve", "--store-dir", s],
        vec!["start", "--store-dir", s],
        vec!["status", "--store-dir", s],
        vec!["client", "--store-dir", s, "list"],
        vec!["client", "--store-dir", s, "create"],
        vec!["reconcile", "--store-dir", s],
        vec!["maintenance", "--store-dir", s, "--action", "verify"],
        vec!["maintenance", "--store-dir", s, "--action", "rebuild"],
        vec!["maintenance", "--store-dir", s, "--offline-hold-ms", "1"],
        vec!["backup", "--store-dir", s, "--out", out.to_str().unwrap()],
    ];
    for args in &cases {
        let (code, msg) = env.err(args);
        assert_eq!(code, "unsupported", "{args:?}: {msg}");
        assert!(
            msg.contains("pim-ladybug-store") && msg.contains("retired"),
            "{args:?}: {msg}"
        );
        assert_eq!(snapshot(&legacy), before, "{args:?} modified the store");
    }
    assert!(!out.exists());
    // No flag creates such a store any more.
    let out = env
        .cmd(&[
            "init",
            "--store-dir",
            env.root.join("x").to_str().unwrap(),
            "--legacy-native",
        ])
        .output()
        .unwrap();
    assert!(!out.status.success(), "{out:?}");
    assert!(!env.root.join("x").exists());
    // The library owner refuses it the same way.
    let e = pim_owner::StorePaths::admit(&legacy, &env.runtime()).unwrap_err();
    assert_eq!(e.code(), "unsupported");
    assert_eq!(snapshot(&legacy), before);
}

// ---- endpoints ---------------------------------------------------------------------------------

#[test]
fn stale_endpoints_are_replaced_only_after_proving_no_live_owner() {
    let env = Env::new();
    let store = env.init("s");
    let (mut owner, ready) = env.serve(&store, &[], &[]);
    env.client_ok(&store, "w", &["create"]);
    sigkill(&mut owner);
    let (paths, _) = pim_owner::StorePaths::admit(&store, &env.runtime()).unwrap();
    assert!(
        paths.endpoint.exists() && paths.socket.exists(),
        "dead owner leaves files"
    );
    assert_eq!(env.status(&store)["state"], json!("stale_endpoint"));
    // Without permission to start an owner, a dead owner is just absent.
    let (code, _) = env.err(&[
        "client",
        "--store-dir",
        store.to_str().unwrap(),
        "--no-start",
        "list",
    ]);
    assert_eq!(code, "owner_unavailable");
    // A client recovers: new owner, new generation, data intact.
    let r = env.client_ok(&store, "r", &["list"]);
    assert_eq!(r["count"], json!(1));
    assert_ne!(r["owner"]["generation"], ready["generation"]);
    let ep = pim_owner::endpoint::Endpoint::read(&paths.endpoint)
        .unwrap()
        .unwrap();
    assert_eq!(json!(ep.generation), r["owner"]["generation"]);
    env.stop(&store);
}

#[test]
fn wrong_and_mismatched_endpoints_are_refused_and_live_owners_never_killed() {
    let env = Env::new();
    let a = env.init("a");
    let b = env.init("b");
    let (_oa, ra) = env.serve(&a, &[], &[]);
    let (_ob, rb) = env.serve(&b, &[], &[]);
    let (pa, _) = pim_owner::StorePaths::admit(&a, &env.runtime()).unwrap();
    let (pb, _) = pim_owner::StorePaths::admit(&b, &env.runtime()).unwrap();
    let ep_a = std::fs::read(&pa.endpoint).unwrap();
    let ep_b = std::fs::read(&pb.endpoint).unwrap();
    let mut ep_a_json: Value = serde_json::from_slice(&ep_a).unwrap();

    // (1) A's endpoint replaced by B's record while A's owner lives.
    std::fs::write(&pa.endpoint, &ep_b).unwrap();
    let (code, _) = env.err(&["client", "--store-dir", a.to_str().unwrap(), "list"]);
    assert_eq!(code, "owner_mismatch");
    // (2) A's identity but B's socket: B's owner refuses the handshake.
    let mut wrong_sock = ep_a_json.clone();
    wrong_sock["socket"] = json!(pb.socket);
    std::fs::write(&pa.endpoint, serde_json::to_vec(&wrong_sock).unwrap()).unwrap();
    let (code, msg) = env.err(&["client", "--store-dir", a.to_str().unwrap(), "list"]);
    assert_eq!(code, "owner_mismatch", "{msg}");
    // (3) Wrong generation while live.
    let mut wrong_gen = ep_a_json.clone();
    wrong_gen["generation"] = json!("not-the-generation");
    std::fs::write(&pa.endpoint, serde_json::to_vec(&wrong_gen).unwrap()).unwrap();
    let (code, _) = env.err(&["client", "--store-dir", a.to_str().unwrap(), "list"]);
    assert_eq!(code, "owner_mismatch");
    // (4) Newer protocol advertised.
    ep_a_json["protocol"] = json!(999);
    std::fs::write(&pa.endpoint, serde_json::to_vec(&ep_a_json).unwrap()).unwrap();
    let (code, _) = env.err(&["client", "--store-dir", a.to_str().unwrap(), "list"]);
    assert_eq!(code, "protocol_mismatch");
    // None of this killed or replaced either live owner.
    for (r, s) in [(&ra, &a), (&rb, &b)] {
        assert!(alive(r["pid"].as_u64().unwrap()));
        let _ = s;
    }
    std::fs::write(&pa.endpoint, &ep_a).unwrap();
    let r = env.client_ok(&a, "a", &["list"]);
    assert_eq!(r["owner"]["generation"], ra["generation"]);
    let r = env.client_ok(&b, "b", &["list"]);
    assert_eq!(r["owner"]["generation"], rb["generation"]);

    // Raw handshakes: protocol, identity and engine checks on the owner.
    let (mut h, sock) = hello_for(&env, &a);
    h.protocol = 999;
    let rep = raw_hello(&sock, h.clone());
    assert_eq!(rep.error.unwrap().code, "protocol_mismatch");
    h.protocol = wire::PROTOCOL_VERSION;
    h.native_library_source = "release:LadybugDB/ladybug/latest".into();
    assert_eq!(
        raw_hello(&sock, h.clone()).error.unwrap().code,
        "owner_mismatch"
    );
    let (hb, _) = hello_for(&env, &b);
    assert_eq!(raw_hello(&sock, hb).error.unwrap().code, "owner_mismatch");
    // The owner itself checks each identity field (not only the client).
    let (mut h2, _) = hello_for(&env, &a);
    h2.store_uuid = "00000000-0000-0000-0000-000000000000".into();
    assert_eq!(raw_hello(&sock, h2).error.unwrap().code, "owner_mismatch");
    let (mut h3, _) = hello_for(&env, &a);
    h3.generation = Some("stale-generation".into());
    assert_eq!(raw_hello(&sock, h3).error.unwrap().code, "owner_mismatch");
    let (h, _) = hello_for(&env, &a);
    assert!(raw_hello(&sock, h).ok);
    // Socket and runtime directory are private to this user.
    let mode = std::fs::metadata(&sock).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    let mode = std::fs::metadata(&env.rt).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);

    // (5) Stale wrong endpoint (A stopped): replaced by A's new owner; B is
    // untouched.
    env.stop(&a);
    std::fs::write(&pa.endpoint, &ep_b).unwrap();
    let r = env.client_ok(&a, "a", &["list"]);
    assert_ne!(r["owner"]["generation"], ra["generation"]);
    let r = env.client_ok(&b, "b", &["list"]);
    assert_eq!(r["owner"]["generation"], rb["generation"]);
    env.stop(&a);
    env.stop(&b);
}

#[test]
fn a_live_unresponsive_owner_is_reported_not_killed() {
    let env = Env::new();
    let store = env.init("s");
    let (owner, ready) = env.serve(&store, &[], &[]);
    let pid = owner.id() as i32;
    unsafe {
        libc::kill(pid, libc::SIGSTOP);
    }
    let t = Instant::now();
    let (code, msg) = env.err(&["client", "--store-dir", store.to_str().unwrap(), "list"]);
    assert_eq!(code, "owner_unresponsive", "{msg}");
    assert!(
        t.elapsed() < Duration::from_secs(15),
        "bounded: {:?}",
        t.elapsed()
    );
    assert!(alive(u64::from(owner.id())), "never killed");
    // No second owner was started (the lifetime lock is still held).
    let (paths, _) = pim_owner::StorePaths::admit(&store, &env.runtime()).unwrap();
    assert!(pim_owner::lock::is_held(&paths.lifetime_lock).unwrap());
    unsafe {
        libc::kill(pid, libc::SIGCONT);
    }
    let r = env.client_ok(&store, "r", &["list"]);
    assert_eq!(r["owner"]["generation"], ready["generation"]);
    env.stop(&store);
}

// ---- outcomes ----------------------------------------------------------------------------------

#[test]
fn lost_acknowledgements_and_owner_death_resolve_through_request_status() {
    let env = Env::new();
    let store = env.init("s");
    let s = store.to_str().unwrap();
    let create = |id: &str| {
        env.run(&[
            "client",
            "--store-dir",
            s,
            "--owner-idle-timeout-ms",
            "60000",
            "create",
            "--count",
            "2",
            "--request-id",
            id,
        ])
    };
    let req_status =
        |id: &str| env.client_ok(&store, "q", &["request-status", id])["status"]["status"].clone();

    // (a) Owner dies after the native commit, before replying.
    let (mut o, _) = env.serve(&store, &[], &[("PIM_OWNER_FAULT", "exit-after-commit")]);
    let (code, v) = create("after");
    assert_ne!(code, 0);
    assert_eq!(v["error"]["code"], json!("commit_unknown"), "{v}");
    assert_eq!(wait_exit(&mut o, Duration::from_secs(10)).code(), Some(87));
    assert_eq!(req_status("after"), json!("committed"));
    let (code, v) = create("after");
    assert_eq!(code, 0);
    assert_eq!(v["data"]["run"]["status"], json!("replayed"));
    assert_eq!(export(&env, &store).len(), 2, "no duplicate execution");
    env.stop(&store);

    // (b) Owner dies before committing.
    let (mut o, _) = env.serve(&store, &[], &[("PIM_OWNER_FAULT", "exit-before-commit")]);
    let (_, v) = create("before");
    assert_eq!(v["error"]["code"], json!("commit_unknown"));
    assert_eq!(wait_exit(&mut o, Duration::from_secs(10)).code(), Some(86));
    assert_eq!(req_status("before"), json!("unknown"));
    let (_, v) = create("before");
    assert_eq!(v["data"]["run"]["status"], json!("committed"));
    let (_, v) = create("before");
    assert_eq!(v["data"]["run"]["status"], json!("replayed"));
    assert_eq!(export(&env, &store).len(), 4);
    env.stop(&store);

    // (c) Owner killed while blocked inside the native transaction that
    // applies the command. The command was published to the journal
    // first, so it is committed; the next owner materializes it.
    let marker = env.root.join("marker");
    let (mut o, _) = env.serve(
        &store,
        &[],
        &[
            ("PIM_OWNER_FAULT", "hang-before-commit"),
            ("PIM_LADYBUG_HANG_MARKER", marker.to_str().unwrap()),
        ],
    );
    let pending = env
        .cmd(&[
            "client",
            "--store-dir",
            s,
            "--no-start",
            "create",
            "--count",
            "2",
            "--request-id",
            "mid",
        ])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let t = Instant::now();
    while !marker.exists() {
        assert!(t.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(5));
    }
    sigkill(&mut o);
    let (_, v) = parse_out(&pending.wait_with_output().unwrap());
    assert_eq!(v["error"]["code"], json!("commit_unknown"), "{v}");
    assert_eq!(req_status("mid"), json!("committed"));
    let verify = env.ok(&["maintenance", "--store-dir", s, "--action", "verify"]);
    assert_eq!(verify["mismatched"], json!(0));
    assert_eq!(verify["events"], json!(6), "the published command applied");
    let (_, v) = create("mid");
    assert_eq!(v["data"]["run"]["status"], json!("replayed"));
    env.stop(&store);

    // (d) Lost native acknowledgement with a live owner: the journal
    // publication was confirmed, so the command is committed and pending.
    let (_o, ready) = env.serve(&store, &[], &[("PIM_OWNER_FAULT", "lost-ack")]);
    let (_, v) = create("lost");
    assert_eq!(v["error"]["code"], json!("committed_pending"), "{v}");
    assert!(alive(ready["pid"].as_u64().unwrap()));
    assert_eq!(req_status("lost"), json!("committed"));
    env.stop(&store);

    // (e) The caller disappears right after sending: the admitted request
    // still completes (caller loss is not cancellation).
    let (_o, _) = env.serve(&store, &[], &[]);
    {
        let (h, sock) = hello_for(&env, &store);
        let mut st = UnixStream::connect(&sock).unwrap();
        wire::write_frame(&mut st, &Request::Hello(h)).unwrap();
        let _ = wire::read_frame(&mut st, 1 << 20).unwrap();
        wire::write_frame(
            &mut st,
            &Request::Run {
                id: "gone".into(),
                batches: vec![wire::Batch {
                    ns: Namespace::new("local"),
                    mutations: vec![create_mut("gone").into()],
                }],
            },
        )
        .unwrap();
        st.shutdown(std::net::Shutdown::Both).unwrap();
    }
    let t = Instant::now();
    while req_status("gone") != json!("committed") {
        assert!(
            t.elapsed() < Duration::from_secs(10),
            "admitted request never completed"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    // (f) Reusing an id with different content conflicts.
    let (_, v) = env.run(&[
        "client",
        "--store-dir",
        s,
        "create",
        "--count",
        "1",
        "--request-id",
        "after",
    ]);
    assert_eq!(v["error"]["code"], json!("conflict"));
    let verify = env.ok(&["maintenance", "--store-dir", s, "--action", "verify"]);
    assert_eq!(verify["mismatched"], json!(0));
    assert_eq!(verify["events"], json!(9));
    env.stop(&store);
}

// ---- remote sessions -------------------------------------------------------------------------

#[test]
fn remote_sessions_are_transactional_coherent_and_keep_their_own_context() {
    let env = Env::new();
    let store = env.init("s");
    let ns = Namespace::new("local");
    let mut a = env.session(&store, "ra");
    let b = env.session(&store, "rb");

    // Transaction-owned reads: A sees its working state, B does not.
    a.begin().unwrap();
    let x = a.apply(&ns, vec![create_mut("x")]).unwrap().created[0];
    assert!(a.node(&x).unwrap().is_some());
    assert!(a.merge_record(&x).unwrap().unwrap().is_created());
    assert!(b.node(&x).unwrap().is_none(), "uncommitted work invisible");
    let sp = a.savepoint().unwrap();
    let y = a.apply(&ns, vec![create_mut("y")]).unwrap().created[0];
    a.rollback_to(sp).unwrap();
    assert!(a.node(&y).unwrap().is_none());
    let report = a.commit().unwrap();
    assert_eq!(report.iotas, 1);
    assert_eq!(b.node(&x).unwrap().unwrap().props["title"], json!("x"));
    assert_eq!(b.merge_record(&x).unwrap(), a.merge_record(&x).unwrap());
    assert_eq!(b.committed_clock().unwrap().lamport(), report.lamport);

    // Rollback publishes nothing.
    a.begin().unwrap();
    let z = a.apply(&ns, vec![create_mut("z")]).unwrap().created[0];
    a.rollback().unwrap();
    assert!(b.node(&z).unwrap().is_none());

    // Edges and adjacency are served by the owner.
    let mut b = b;
    let w = b.apply(&ns, vec![create_mut("w")]).unwrap().created[0];
    b.apply(
        &ns,
        vec![Mutation::on(
            w,
            pim_core::Op::EdgeAdd(pim_core::Edge {
                id: pim_core::EdgeId::ZERO,
                from: w,
                to: x,
                ty: "relates".into(),
                props: Props::new(),
            }),
        )],
    )
    .unwrap();
    assert_eq!(a.incoming(&x).unwrap().len(), 1);
    assert_eq!(a.outgoing(&w).unwrap()[0].to, x);

    // Per-session app context: A validates against a spec, B does not.
    let spec = AppSpec::from_toml(
        "[app]\nname='mini'\n[[kinds]]\nname='task'\nrequired_props=['title']\n\
         statuses=['open','closed']\ninitial_status='open'\n",
    )
    .unwrap();
    a.set_context(Some(spec), None).unwrap();
    let err = a
        .apply(&ns, vec![Mutation::create("bug", Props::new())])
        .unwrap_err();
    assert_eq!(err.code(), "appspec_violation");
    assert_eq!(err.appspec_rule(), Some("unknown_kind"));
    b.apply(&ns, vec![Mutation::create("bug", Props::new())])
        .unwrap();

    // Request-keyed explicit transactions: replay and conflict.
    let key = pim_owner::client::request_key("k1", &json!({"cmd": "one"}));
    assert_eq!(a.begin_request(key.clone()).unwrap(), BeginResult::Begun);
    a.apply(&ns, vec![create_mut("keyed")]).unwrap();
    a.commit_request(Some(key.clone()), Some(json!({"done": 1})))
        .unwrap();
    match b_status(&b, "k1") {
        StatusResult::Committed { receipt } => assert_eq!(receipt.outcome, json!({"done": 1})),
        other => panic!("{other:?}"),
    }
    let mut b = b;
    match b.begin_request(key).unwrap() {
        BeginResult::Replayed { receipt } => assert_eq!(receipt.id, "k1"),
        other => panic!("expected replay, got {other:?}"),
    }
    let other = pim_owner::client::request_key("k1", &json!({"cmd": "two"}));
    assert!(matches!(
        b.begin_request(other),
        Err(OwnerError::Remote { ref code, .. }) if code == "conflict"
    ));
    // Single-shot run over the library client.
    let mut c = Client::connect(&store, env.opts("rc")).unwrap();
    let r = c
        .run("run-1", vec![(ns.clone(), vec![create_mut("r")])])
        .unwrap();
    assert!(matches!(r, RunResult::Committed { .. }));
    let r = c
        .run("run-1", vec![(ns.clone(), vec![create_mut("r")])])
        .unwrap();
    assert!(matches!(r, RunResult::Replayed { .. }));
    drop((a, b, c));
    env.stop(&store);
}

fn b_status(s: &RemoteSession, id: &str) -> StatusResult {
    s.request_status(id).unwrap()
}

// ---- bounds and lifecycle -----------------------------------------------------------------------

#[test]
fn connections_messages_and_abandoned_transactions_are_bounded() {
    let env = Env::new();
    let store = env.init("s");
    let (_o, _) = env.serve(
        &store,
        &[
            "--max-connections",
            "2",
            "--max-message-bytes",
            "4096",
            "--txn-idle-timeout-ms",
            "400",
        ],
        &[],
    );
    let mut no_start = env.opts("x");
    no_start.owner = None;
    let c1 = Client::connect(&store, no_start.clone()).unwrap();
    let c2 = Client::connect(&store, no_start.clone()).unwrap();
    let e = Client::connect(&store, no_start.clone()).unwrap_err();
    assert_eq!(e.code(), "owner_busy", "{e}");
    drop((c1, c2));
    std::thread::sleep(Duration::from_millis(300));

    // An oversized frame is refused and only that connection closes.
    let (h, sock) = hello_for(&env, &store);
    let mut st = UnixStream::connect(&sock).unwrap();
    st.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    wire::write_frame(&mut st, &Request::Hello(h)).unwrap();
    let _ = wire::read_frame(&mut st, 1 << 20).unwrap();
    st.write_all(&(1_000_000u32).to_be_bytes()).unwrap();
    let rep: Reply = serde_json::from_slice(&wire::read_frame(&mut st, 1 << 20).unwrap()).unwrap();
    assert_eq!(rep.error.unwrap().code, "message_too_large");
    drop(st);
    std::thread::sleep(Duration::from_millis(200));

    // An abandoned transaction is rolled back after the idle bound and the
    // writer lock is released for others.
    let ns = Namespace::new("local");
    let mut a = Client::connect(&store, no_start.clone())
        .unwrap()
        .into_session();
    a.begin().unwrap();
    let ghost = a.apply(&ns, vec![create_mut("ghost")]).unwrap().created[0];
    std::thread::sleep(Duration::from_millis(1200));
    assert!(
        a.apply(&ns, vec![create_mut("late")]).is_err(),
        "connection was closed"
    );
    let mut b = Client::connect(&store, no_start.clone())
        .unwrap()
        .into_session();
    b.apply(&ns, vec![create_mut("after")]).unwrap();
    assert!(
        b.node(&ghost).unwrap().is_none(),
        "abandoned work never published"
    );
    drop(b);
    // The abandoned transaction no longer counts as active work: status
    // shows none and exclusive maintenance is admitted.
    let mut c = Client::connect(&store, no_start).unwrap();
    assert_eq!(c.status().unwrap().active_transactions, 0);
    c.maintenance(wire::MaintenanceAction::Verify).unwrap();
    drop(c);
    env.stop(&store);
}

#[test]
fn idle_exit_signals_and_orderly_shutdown_never_interrupt_admitted_work() {
    let env = Env::new();
    let store = env.init("s");
    let (paths, _) = pim_owner::StorePaths::admit(&store, &env.runtime()).unwrap();

    // Idle exit with no clients: endpoint/socket removed, lock released.
    let (mut o, _) = env.serve(&store, &["--idle-timeout-ms", "300"], &[]);
    let s = wait_exit(&mut o, Duration::from_secs(10));
    assert!(s.success());
    assert!(!paths.endpoint.exists() && !paths.socket.exists());
    assert_eq!(env.status(&store)["state"], json!("stopped"));

    // Idle timeout shorter than an open transaction: no interruption.
    let (mut o, _) = env.serve(
        &store,
        &["--idle-timeout-ms", "300", "--txn-idle-timeout-ms", "5000"],
        &[],
    );
    let (code, v) = env.run(&[
        "client",
        "--store-dir",
        store.to_str().unwrap(),
        "--no-start",
        "hold-txn",
        "--ms",
        "1200",
    ]);
    assert_eq!(code, 0, "{v}");
    assert!(wait_exit(&mut o, Duration::from_secs(10)).success());
    let n = export(&env, &store).len();
    assert_eq!(n, 1, "the long transaction committed");
    env.stop(&store);

    // Orderly stop waits for the active transaction to finish.
    let (mut o, _) = env.serve(&store, &[], &[]);
    let mut holder = env
        .cmd(&[
            "client",
            "--store-dir",
            store.to_str().unwrap(),
            "--no-start",
            "hold-txn",
            "--ms",
            "1500",
        ])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(holder.stdout.as_mut().unwrap())
        .read_line(&mut line)
        .unwrap();
    let t = Instant::now();
    let stopped = env.ok(&["stop", "--store-dir", store.to_str().unwrap()]);
    assert_eq!(stopped["was_running"], json!(true));
    assert!(
        t.elapsed() >= Duration::from_millis(800),
        "stop must drain the transaction"
    );
    let (code, v) = parse_out(&holder.wait_with_output().unwrap());
    assert_eq!(code, 0, "drained transaction committed: {v}");
    assert!(wait_exit(&mut o, Duration::from_secs(10)).success());
    assert_eq!(export(&env, &store).len(), 2);
    env.stop(&store);

    // SIGTERM is an orderly shutdown too.
    let (mut o, _) = env.serve(&store, &[], &[]);
    unsafe {
        libc::kill(o.id() as i32, libc::SIGTERM);
    }
    assert!(wait_exit(&mut o, Duration::from_secs(10)).success());
    assert!(!paths.endpoint.exists());

    // An insecure runtime directory is refused.
    std::fs::set_permissions(&env.rt, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (code, _) = env.err(&["client", "--store-dir", store.to_str().unwrap(), "list"]);
    assert_eq!(code, "insecure_runtime");
    std::fs::set_permissions(&env.rt, std::fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn maintenance_excludes_clients_online_and_offline() {
    let env = Env::new();
    let store = env.init("s");
    let s = store.to_str().unwrap();
    // The wait covers a held transaction plus its journal publication
    // (durable barriers), and stays below the 1500 ms hold further down.
    let (_o, _) = env.serve(&store, &["--maintenance-wait-ms", "800"], &[]);
    env.client_ok(&store, "w", &["create", "--count", "3"]);
    let v = env.ok(&["maintenance", "--store-dir", s, "--action", "verify"]);
    assert_eq!(v["mismatched"], json!(0));
    // The rebuild replaces `native/`, so it is offline: refused while an
    // owner runs, with nothing changed.
    let (code, _) = env.err(&["maintenance", "--store-dir", s, "--action", "rebuild"]);
    assert_eq!(code, "already_owned");

    // Online exclusive maintenance: clients wait (bounded) then fail.
    let hold = env
        .cmd(&[
            "maintenance",
            "--store-dir",
            s,
            "--action",
            "hold",
            "--ms",
            "1500",
        ])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let (code, v) = env.client(&store, "w", &["create"]);
    assert_ne!(code, 0);
    assert_eq!(v["error"]["code"], json!("maintenance"), "{v}");
    let (code, _) = parse_out(&hold.wait_with_output().unwrap());
    assert_eq!(code, 0);
    env.client_ok(&store, "w", &["create"]);

    // Maintenance waits for an active transaction (never interrupts it).
    let mut holder = env
        .cmd(&[
            "client",
            "--store-dir",
            s,
            "--no-start",
            "hold-txn",
            "--ms",
            "100",
        ])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(holder.stdout.as_mut().unwrap())
        .read_line(&mut line)
        .unwrap();
    let v = env.ok(&["maintenance", "--store-dir", s, "--action", "verify"]);
    assert_eq!(
        v["events"],
        json!(5),
        "verify ran after the transaction committed"
    );
    assert_eq!(parse_out(&holder.wait_with_output().unwrap()).0, 0);
    env.stop(&store);

    // Offline exclusive maintenance holds the owner locks: a client that
    // needs an owner only gets one after maintenance ends.
    let mut off = env
        .cmd(&["maintenance", "--store-dir", s, "--offline-hold-ms", "1500"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(off.stdout.as_mut().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert!(line.contains("held"), "{line}");
    let t = Instant::now();
    let r = env.client_ok(&store, "after", &["list"]);
    assert!(
        t.elapsed() >= Duration::from_millis(900),
        "client must wait out maintenance"
    );
    assert_eq!(r["count"], json!(5));
    assert_eq!(parse_out(&off.wait_with_output().unwrap()).0, 0);
    env.stop(&store);
}

#[test]
fn memory_stores_are_owned_in_process_and_spawn_no_owner() {
    let env = Env::new();
    let store = LadybugStore::memory(&EngineConfig::default()).unwrap();
    let mut a = store.session(pim_core::ReplicaId::new("a")).unwrap();
    let b = store.session(pim_core::ReplicaId::new("b")).unwrap();
    let ns = Namespace::new("local");
    let id = a.apply(&ns, vec![create_mut("m")]).unwrap().created[0];
    assert!(
        b.node(&id).unwrap().is_some(),
        "sessions share the one Database"
    );
    assert!(!env.rt.exists(), "no owner runtime touched");
    // An explicit missing store is refused before anything is spawned.
    let (code, _) = env.err(&[
        "client",
        "--store-dir",
        env.root.join("nope").to_str().unwrap(),
        "list",
    ]);
    assert_eq!(code, "not_found");
    // An owner executable must be an absolute existing path (no PATH lookup).
    assert!(OwnerCommand::new("pim-owner", &["serve"]).is_err());
    assert!(OwnerCommand::new(env.root.join("missing"), &["serve"]).is_err());
}

/// A reachable socket is not ownership: an impostor answering on the
/// endpoint's socket while the lifetime lock is held is refused by the
/// client's own handshake checks (independently of the owner's checks).
#[test]
fn an_impostor_socket_behind_a_held_lock_is_refused_by_the_client() {
    let env = Env::new();
    let store = env.init("s");
    let (paths, _) = pim_owner::StorePaths::admit(&store, &env.runtime()).unwrap();
    paths.ensure_owner_dir().unwrap();
    // Simulate a live holder of the store (e.g. a foreign or wedged owner).
    let _held = pim_owner::lock::FileLock::try_exclusive(&paths.lifetime_lock)
        .unwrap()
        .unwrap();
    let native = pim_ladybug::verify_linked().unwrap();
    let fake_sock = env.rt.join("impostor.sock");
    let generation = "g-endpoint".to_string();
    let ep = pim_owner::endpoint::Endpoint {
        format: pim_owner::endpoint::ENDPOINT_FORMAT.into(),
        protocol: wire::PROTOCOL_VERSION,
        store_uuid: paths.store_uuid.clone(),
        canonical: paths.store.clone(),
        generation: generation.clone(),
        pid: std::process::id(),
        socket: fake_sock.clone(),
        native_library_source: native.library_source.clone(),
        native_storage_version: native.storage_version,
        started_at_ms: 0,
    };
    ep.write(&paths.endpoint).unwrap();
    let base = wire::Welcome {
        protocol: wire::PROTOCOL_VERSION,
        store_uuid: paths.store_uuid.clone(),
        canonical: paths.store.display().to_string(),
        generation: generation.clone(),
        pid: 1,
        native_library_source: native.library_source.clone(),
        native_storage_version: native.storage_version,
        max_message_bytes: 1 << 20,
        max_connections: 1,
        journal_authority: false,
    };
    let mut wrong_gen = base.clone();
    wrong_gen.generation = "g-other".into();
    let mut wrong_uuid = base.clone();
    wrong_uuid.store_uuid = "11111111-1111-1111-1111-111111111111".into();
    let mut wrong_engine = base.clone();
    wrong_engine.native_storage_version += 1;
    let mut wrong_place = base.clone();
    wrong_place.canonical = "/somewhere/else".into();
    for (what, welcome) in [
        ("generation", wrong_gen),
        ("uuid", wrong_uuid),
        ("engine", wrong_engine),
        ("location", wrong_place),
    ] {
        let _ = std::fs::remove_file(&fake_sock);
        let listener = std::os::unix::net::UnixListener::bind(&fake_sock).unwrap();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = wire::read_frame(&mut s, 1 << 20);
            let _ = wire::write_frame(&mut s, &Reply::ok(serde_json::to_value(welcome).unwrap()));
        });
        let mut o = env.opts("x");
        o.startup_timeout = Duration::from_secs(3);
        let e = Client::connect(&store, o).unwrap_err();
        assert_eq!(e.code(), "owner_mismatch", "impostor {what}: {e}");
        server.join().unwrap();
    }
    // Nothing was spawned while the lock was held.
    assert_eq!(
        pim_owner::endpoint::Endpoint::read(&paths.endpoint)
            .unwrap()
            .unwrap()
            .generation,
        generation
    );
}
