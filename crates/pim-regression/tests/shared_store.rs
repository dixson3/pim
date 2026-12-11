//! Verify project-local and linked-worktree store discovery with real CLI processes.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use serde_json::Value;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn pim_bin() -> &'static Path {
    static BIN: OnceLock<PathBuf> = OnceLock::new();
    BIN.get_or_init(|| {
        let out = Command::new(env!("CARGO"))
            .current_dir(root())
            .args([
                "build",
                "--locked",
                "-q",
                "-p",
                "pim-cli",
                "--bin",
                "pim",
                "--message-format",
                "json",
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "cargo build pim: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter(|v| v["target"]["name"] == "pim")
            .find_map(|v| v["executable"].as_str().map(PathBuf::from))
            .expect("the pim executable")
    })
}

/// A private sandbox: short owner runtime/state directories (socket paths),
/// a hermetic Git environment, and every owner stopped at the end.
struct Sandbox {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    stores: std::cell::RefCell<Vec<PathBuf>>,
}

impl Sandbox {
    fn new() -> Sandbox {
        let tmp = tempfile::Builder::new()
            .prefix("dr")
            .tempdir_in("/tmp")
            .unwrap();
        let root = tmp.path().canonicalize().unwrap();
        Sandbox {
            _tmp: tmp,
            root,
            stores: Default::default(),
        }
    }

    fn dir(&self, name: &str) -> PathBuf {
        let d = self.root.join(name);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn cmd(&self, cwd: &Path) -> Command {
        let mut c = Command::new(pim_bin());
        c.env_clear()
            .current_dir(cwd)
            .env("HOME", self.root.join("home"))
            .env("PATH", "/usr/bin:/bin")
            .env("PIM_ACTOR", "tester")
            .env("PIM_OWNER_RUNTIME_DIR", self.root.join("rt"))
            .env("PIM_OWNER_STATE_DIR", self.root.join("st"))
            .env("PIM_OWNER_IDLE_TIMEOUT_MS", "5000")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null");
        c
    }

    /// `(exit code, envelope)` of `pim --json ARGS` in `cwd`.
    fn run(&self, cwd: &Path, args: &[&str]) -> (i32, Value) {
        let out = self.cmd(cwd).arg("--json").args(args).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        let v = serde_json::from_str(text.lines().last().unwrap_or("")).unwrap_or_else(|e| {
            panic!(
                "pim {args:?}: {e}: {text} {}",
                String::from_utf8_lossy(&out.stderr)
            )
        });
        (out.status.code().unwrap_or(-1), v)
    }

    fn ok(&self, cwd: &Path, args: &[&str]) -> Value {
        let (code, v) = self.run(cwd, args);
        assert_eq!(
            (code, &v["ok"]),
            (0, &Value::Bool(true)),
            "pim {args:?}: {v}"
        );
        v["data"].clone()
    }

    /// Stop the owner before removing its temporary store.
    fn track(&self, store: PathBuf) {
        self.stores.borrow_mut().push(store);
    }

    fn git(&self, cwd: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .env_clear()
            .current_dir(cwd)
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", self.root.join("home"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        for st in self.stores.borrow().iter() {
            if st.exists() {
                let _ = self
                    .cmd(&self.root)
                    .args(["--json", "owner", "stop", "--store-dir"])
                    .arg(st)
                    .output();
            }
        }
    }
}

fn node_ids(data: &Value) -> BTreeSet<String> {
    data["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn implicit_store_outside_git_is_project_local_edn() {
    let sb = Sandbox::new();
    let p = sb.dir("proj");
    let store = p.join(".pim/store.edn");
    let d = sb.ok(&p, &["init", "--app", "issue"]);
    assert_eq!(d["store"], format!("edn:{}", store.display()), "{d}");
    assert!(
        std::fs::read_to_string(&store)
            .unwrap()
            .contains(":log :inline")
    );
    assert!(!p.join(".pim/store-log.edn").exists());
    let cfg = std::fs::read_to_string(p.join(".pim/pim.json")).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&cfg).unwrap()["store"],
        "edn:.pim/store.edn"
    );
    let id = sb.ok(&p, &["create", "default store"])["node"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    // A fresh process resolves the project config from a subdirectory.
    let sub = p.join("a/b");
    std::fs::create_dir_all(&sub).unwrap();
    assert!(node_ids(&sb.ok(&sub, &["node", "list"])).contains(&id));
    assert!(!p.join(".pim/store").exists());
}

#[test]
fn existing_local_ladybug_wins_with_or_without_a_sibling_edn_store() {
    let sb = Sandbox::new();
    let project = sb.dir("project");
    let seed = sb.dir("seed");
    let legacy = project.join(".pim/store");
    let uri = format!("ladybug:{}", legacy.display());
    sb.track(legacy);
    // Initialize from elsewhere so the project itself has no config override.
    sb.ok(&seed, &["--store", &uri, "init", "--app", "issue"]);
    let id = sb.ok(&project, &["create", "existing project"])["node"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let edn = project.join(".pim/store.edn");
    assert!(!edn.exists());
    let edn_uri = format!("edn:{}", edn.display());
    sb.ok(&seed, &["--store", &edn_uri, "init", "--app", "issue"]);
    let before = std::fs::read(&edn).unwrap();
    let init = sb.ok(&project, &["init"]);
    assert_eq!(init["store"], uri);
    assert!(node_ids(&sb.ok(&project, &["node", "list"])).contains(&id));
    let cfg: Value =
        serde_json::from_slice(&std::fs::read(project.join(".pim/pim.json")).unwrap()).unwrap();
    assert_eq!(cfg["store"], "ladybug:.pim/store");
    assert_eq!(std::fs::read(edn).unwrap(), before);
}

#[test]
fn implicit_store_in_git_is_shared_by_linked_worktrees() {
    let sb = Sandbox::new();
    let main = sb.dir("main");
    sb.git(&main, &["init", "-q"]);
    sb.git(&main, &["commit", "-q", "--allow-empty", "-m", "root"]);
    sb.git(&main, &["worktree", "add", "-q", "../wt", "-b", "side"]);
    let wt = sb.root.join("wt");
    let shared = main.join(".git/pim/store.edn");

    let d = sb.ok(&main, &["init", "--app", "issue"]);
    assert_eq!(d["store"], format!("edn:{}", shared.display()), "{d}");
    let id = sb.ok(&wt, &["create", "from the worktree"])["node"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        node_ids(&sb.ok(&main, &["node", "list"])).contains(&id),
        "one store for every linked worktree"
    );
    // Neither worktree has a separate store.
    for w in [&main, &wt] {
        assert!(!w.join(".pim").exists());
    }
}
