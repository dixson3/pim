//! Plan `ladybugdb-option-b`, step `defaults-retirement` (check target
//! `defaults_retirement`): LadybugDB is the default store and SQLite is
//! retired.
//!
//! * **Dependency inspection** (`cargo metadata --locked`): the `pim-sqlite`
//!   crate is gone, and no shipped crate (CLI, app, core, owner, LadybugDB
//!   store, Git journal, documents, formulas, Node/Python bindings) reaches
//!   `rusqlite` / `libsqlite3-sys` through a normal or build dependency, nor
//!   depends on this harness at all. SQLite survives only as this
//!   non-published harness's historical reference (`legacy_sqlite`).
//! * **Default routing** through the real, freshly built `pim` executable
//!   (one process per command, private owner runtime/state directories):
//!   outside Git an implicit store is `ladybug:<cwd>/.pim/store`; inside a
//!   Git repository it is the LadybugDB store in the Git common directory,
//!   shared by linked worktrees; explicitly configured Git stays Git.
//! * **Refusals, unchanged bytes**: explicit, configured and implicit
//!   SQLite stores (absent, zero-byte and legacy), a legacy SQLite frozen
//!   document store, and an implicit Git journal that already holds history
//!   are refused with actionable guidance; nothing is created, converted or
//!   replaced (no new empty LadybugDB store appears in their place).

use std::collections::{BTreeMap, BTreeSet};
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

// ------------------------------------------------ dependency inspection

/// Crates whose artifacts ship (binaries, libraries, Node/Python packages).
const SHIPPED: &[&str] = &[
    "pim-cli",
    "pim-app",
    "pim-core",
    "pim-owner",
    "pim-ladybug",
    "pim-git",
    "pim-document",
    "pim-formula",
    "pim-node",
    "pim-py",
];

const SQLITE_CRATES: &[&str] = &["rusqlite", "libsqlite3-sys", "pim-sqlite"];

fn metadata() -> Value {
    let out = Command::new(env!("CARGO"))
        .current_dir(root())
        .args(["metadata", "--locked", "--format-version", "1"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "cargo metadata: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn no_shipped_crate_depends_on_sqlite() {
    let m = metadata();
    let name_of: BTreeMap<String, String> = m["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["id"].as_str().unwrap().to_string(),
                p["name"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    let members: BTreeSet<String> = m["workspace_members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| name_of[id.as_str().unwrap()].clone())
        .collect();
    assert!(!members.contains("pim-sqlite"), "pim-sqlite is retired");
    assert!(!root().join("crates/pim-sqlite").exists());
    for s in SHIPPED {
        assert!(members.contains(*s), "{s} is a workspace member");
    }
    assert!(
        !name_of.values().any(|n| n == "pim-sqlite"),
        "no pim-sqlite package anywhere in the resolve"
    );

    // Resolve graph: (package name) -> [(dep name, kinds)].
    let mut graph: BTreeMap<String, Vec<(String, BTreeSet<String>)>> = BTreeMap::new();
    for node in m["resolve"]["nodes"].as_array().unwrap() {
        let from = name_of[node["id"].as_str().unwrap()].clone();
        let deps = node["deps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| {
                let kinds = d["dep_kinds"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|k| k["kind"].as_str().unwrap_or("normal").to_string())
                    .collect();
                (name_of[d["pkg"].as_str().unwrap()].clone(), kinds)
            })
            .collect();
        graph.entry(from).or_default().extend::<Vec<_>>(deps);
    }
    // What a shipped crate links: its normal + build closure.
    let linked = |start: &str| -> BTreeSet<String> {
        let mut seen = BTreeSet::new();
        let mut stack = vec![start.to_string()];
        while let Some(p) = stack.pop() {
            if !seen.insert(p.clone()) {
                continue;
            }
            for (d, kinds) in graph.get(&p).into_iter().flatten() {
                if kinds.iter().any(|k| k == "normal" || k == "build") {
                    stack.push(d.clone());
                }
            }
        }
        seen
    };
    for s in SHIPPED {
        let closure = linked(s);
        for bad in SQLITE_CRATES {
            assert!(
                !closure.contains(*bad),
                "{s} links {bad} through a normal/build dependency"
            );
        }
        // Test-only reference code never reaches a shipped crate, not even
        // as a dev-dependency.
        for (d, _) in graph.get(*s).into_iter().flatten() {
            assert_ne!(d, "pim-regression", "{s} depends on the regression harness");
        }
    }
    // Direct rusqlite users (any kind): this harness only.
    let users: BTreeSet<&String> = graph
        .iter()
        .filter(|(_, deps)| deps.iter().any(|(d, _)| d == "rusqlite"))
        .map(|(p, _)| p)
        .collect();
    assert_eq!(
        users.into_iter().cloned().collect::<Vec<_>>(),
        ["pim-regression"],
        "only the non-published regression harness keeps the historical SQLite reference"
    );
    let reg = m["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "pim-regression")
        .unwrap();
    assert_eq!(
        reg["publish"],
        serde_json::json!([]),
        "pim-regression is never published"
    );
}

#[test]
fn shipped_sources_name_no_sqlite_crate() {
    for s in SHIPPED {
        let dir = root().join("crates").join(s);
        let mut stack = vec![dir.join("src"), dir.join("Cargo.toml")];
        while let Some(p) = stack.pop() {
            if p.is_dir() {
                for e in std::fs::read_dir(&p).unwrap() {
                    stack.push(e.unwrap().path());
                }
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&p) else {
                continue;
            };
            for needle in ["rusqlite", "pim_sqlite", "pim-sqlite", "SqliteJournal"] {
                assert!(!text.contains(needle), "{} names {needle}", p.display());
            }
        }
    }
}

// ------------------------------------------------------- real `pim` CLI

/// The real `pim` executable, freshly built from this workspace (never a
/// stale or PATH binary).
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

    /// Refused `unsupported` with guidance naming SQLite/LadybugDB, and
    /// every byte under `watch` unchanged (nothing created or removed).
    #[track_caller]
    fn refused(&self, cwd: &Path, watch: &Path, args: &[&str], must: &[&str]) -> String {
        let before = tree(watch);
        let (code, v) = self.run(cwd, args);
        assert_ne!(code, 0, "pim {args:?} must be refused: {v}");
        assert_eq!(v["ok"], false, "{v}");
        assert_eq!(v["error"]["code"], "unsupported", "pim {args:?}: {v}");
        let msg = v["error"]["message"].as_str().unwrap().to_string();
        for m in must {
            assert!(msg.contains(m), "pim {args:?}: message lacks {m:?}: {msg}");
        }
        assert!(
            tree(watch) == before,
            "pim {args:?}: refused but files changed"
        );
        msg
    }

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

/// Every file (bytes) and directory under `dir`.
fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    if !dir.exists() {
        return out;
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            let p = e.path();
            let rel = p.strip_prefix(dir).unwrap().display().to_string();
            if e.file_type().unwrap().is_dir() {
                out.insert(format!("{rel}/"), Vec::new());
                stack.push(p);
            } else {
                out.insert(rel, std::fs::read(&p).unwrap());
            }
        }
    }
    out
}

fn legacy_sqlite_bytes() -> Vec<u8> {
    let mut b = b"SQLite format 3\0".to_vec();
    b.extend(std::iter::repeat_n(0x5a, 4080));
    b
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
fn implicit_store_outside_git_is_project_local_ladybug() {
    let sb = Sandbox::new();
    let p = sb.dir("proj");
    let store = p.join(".pim/store");
    sb.track(store.clone());
    let d = sb.ok(&p, &["init", "--app", "issue"]);
    assert_eq!(d["store"], format!("ladybug:{}", store.display()), "{d}");
    assert!(store.is_dir(), "a LadybugDB store directory");
    assert!(!p.join(".pim/pim.db").exists(), "no SQLite file");
    let cfg = std::fs::read_to_string(p.join(".pim/pim.toml")).unwrap();
    assert!(cfg.contains("store = \"ladybug:.pim/store\""), "{cfg}");
    let id = sb.ok(&p, &["create", "default store"])["node"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    // A fresh process (reopen through the owner) from a subdirectory.
    let sub = p.join("a/b");
    std::fs::create_dir_all(&sub).unwrap();
    assert!(node_ids(&sb.ok(&sub, &["node", "list"])).contains(&id));
    let st = sb.ok(
        &p,
        &["owner", "status", "--store-dir", store.to_str().unwrap()],
    );
    assert!(
        st["owner"]["pid"].as_u64().is_some(),
        "served by its owner: {st}"
    );
}

#[test]
fn implicit_store_in_git_is_shared_by_linked_worktrees_and_explicit_git_stays_git() {
    let sb = Sandbox::new();
    let main = sb.dir("main");
    sb.git(&main, &["init", "-q"]);
    sb.git(&main, &["commit", "-q", "--allow-empty", "-m", "root"]);
    sb.git(&main, &["worktree", "add", "-q", "../wt", "-b", "side"]);
    let wt = sb.root.join("wt");
    let shared = main.join(".git/pim/store");
    sb.track(shared.clone());

    let d = sb.ok(&main, &["init", "--app", "issue"]);
    assert_eq!(d["store"], format!("ladybug:{}", shared.display()), "{d}");
    let id = sb.ok(&wt, &["create", "from the worktree"])["node"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        node_ids(&sb.ok(&main, &["node", "list"])).contains(&id),
        "one store for every linked worktree"
    );
    // No per-worktree store, no SQLite file, nothing in the Git journal.
    for w in [&main, &wt] {
        assert!(!w.join(".pim/store").exists());
        assert!(!w.join(".pim/pim.db").exists());
    }
    assert_eq!(sb.git(&main, &["for-each-ref", "refs/pim"]), "");

    // Explicitly configured Git stays Git (and creates no LadybugDB store).
    let g = sb.dir("g");
    let d = sb.ok(
        &g,
        &["--store", "git:central.git", "init", "--app", "issue"],
    );
    assert!(d["store"].as_str().unwrap().starts_with("git:"), "{d}");
    sb.ok(&g, &["create", "in git"]);
    assert!(g.join("central.git/HEAD").exists());
    assert!(!g.join(".pim/store").exists());
    let cfg = std::fs::read_to_string(g.join(".pim/pim.toml")).unwrap();
    assert!(cfg.contains("git:"), "{cfg}");
    assert_eq!(
        sb.ok(&g, &["node", "list"])["nodes"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_ne!(
        sb.git(&g.join("central.git"), &["for-each-ref", "refs/pim"]),
        ""
    );
}

#[test]
fn sqlite_stores_are_refused_unchanged_with_guidance() {
    let sb = Sandbox::new();
    let guidance: &[&str] = &["SQLite", "unchanged", "ladybug:"];

    // Explicit: absent, zero-byte and legacy SQLite files, every verb form.
    let e = sb.dir("explicit");
    std::fs::write(e.join("zero.db"), b"").unwrap();
    std::fs::write(e.join("legacy.db"), legacy_sqlite_bytes()).unwrap();
    for f in ["absent.db", "zero.db", "legacy.db"] {
        let loc = format!("sqlite:{}", e.join(f).display());
        for args in [
            vec!["--store", loc.as_str(), "node", "list"],
            vec!["--store", loc.as_str(), "init", "--app", "issue"],
            vec!["--store", loc.as_str(), "node", "create", "--kind", "t"],
            vec!["--store", loc.as_str(), "ready"],
        ] {
            sb.refused(&e, &e, &args, guidance);
        }
    }
    assert!(!e.join("absent.db").exists() && !e.join(".pim").exists());

    // Configured in .pim/pim.toml (relative to the project root).
    let c = sb.dir("configured");
    std::fs::create_dir_all(c.join(".pim")).unwrap();
    std::fs::write(c.join(".pim/pim.db"), legacy_sqlite_bytes()).unwrap();
    std::fs::write(c.join(".pim/pim.toml"), "store = \"sqlite:.pim/pim.db\"\n").unwrap();
    let sub = c.join("deep");
    std::fs::create_dir_all(&sub).unwrap();
    for args in [vec!["node", "list"], vec!["init", "--app", "issue"]] {
        let msg = sb.refused(&sub, &c, &args, guidance);
        assert!(msg.contains("pim.toml"), "names where it came from: {msg}");
    }

    // Implicit .pim/pim.db (no config), outside and inside Git: never
    // silently replaced by a new empty LadybugDB store.
    let i = sb.dir("implicit");
    std::fs::create_dir_all(i.join(".pim")).unwrap();
    std::fs::write(i.join(".pim/pim.db"), legacy_sqlite_bytes()).unwrap();
    for args in [vec!["node", "list"], vec!["init"], vec!["create", "x"]] {
        sb.refused(&i, &i, &args, guidance);
    }
    assert!(!i.join(".pim/store").exists());
    let ig = sb.dir("implicit-git");
    sb.git(&ig, &["init", "-q"]);
    std::fs::create_dir_all(ig.join(".pim")).unwrap();
    std::fs::write(ig.join(".pim/pim.db"), legacy_sqlite_bytes()).unwrap();
    sb.refused(&ig, &ig, &["init", "--app", "issue"], guidance);
    assert!(!ig.join(".git/pim").exists(), "no shared store created");

    // A legacy SQLite frozen document store.
    let f = sb.dir("frozen");
    std::fs::write(f.join("plan.db"), legacy_sqlite_bytes()).unwrap();
    for args in [
        vec!["doc", "ready", "plan.db", "--frozen"],
        vec!["doc", "export", "plan.db", "--frozen"],
    ] {
        sb.refused(&f, &f, &args, &["SQLite", "unchanged"]);
    }
}

#[test]
fn implicit_git_history_is_not_abandoned_for_an_empty_store() {
    let sb = Sandbox::new();
    let r = sb.dir("repo");
    sb.git(&r, &["init", "-q"]);
    // History written to the project-local Git journal through the explicit
    // Git locator (refs/pim/*), then the config removed.
    sb.ok(&r, &["--store", "git:.", "init", "--app", "issue"]);
    sb.ok(&r, &["--store", "git:.", "create", "kept in git"]);
    std::fs::remove_dir_all(r.join(".pim")).unwrap();
    let refs = sb.git(&r, &["for-each-ref", "refs/pim"]);
    assert_ne!(refs, "");
    let msg = sb.refused(
        &r,
        &r,
        &["node", "list"],
        &["--store git:", "nothing was changed"],
    );
    assert!(msg.contains("refs/pim"), "{msg}");
    sb.refused(&r, &r, &["init", "--app", "issue"], &["--store git:"]);
    assert!(
        !r.join(".git/pim/store").exists(),
        "no new empty LadybugDB store"
    );
    assert_eq!(
        sb.git(&r, &["for-each-ref", "refs/pim"]),
        refs,
        "history untouched"
    );
    // The explicit locator still reaches it.
    assert_eq!(
        sb.ok(&r, &["--store", "git:.", "node", "list"])["nodes"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}
