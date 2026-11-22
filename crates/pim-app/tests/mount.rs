//! `graph mount` (ADR 0015) at the application layer, on a private
//! in-memory store whose journal the test can read directly.
//!
//! Author: James Dixson (`dixson3`). License: MIT.
//!
//! * A, B, A into a nonempty store: A is present once, the repeat writes
//!   nothing and returns the same node ids.
//! * Every conflicting binding is refused with `conflict` /
//!   `mount_conflict`, and the journal (every iota) and the graph are
//!   unchanged.
//! * A run started from revision A survives mounting revision B and still
//!   references A.
//! * The digest is a content identity: layout, comments, header `:id`,
//!   declaration order and an explicit app pin do not change it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pim_app::mount::{MountArgs, MountsArgs};
use pim_app::node::{CreateArgs, NodeCommand};
use pim_app::store::Opened;
use pim_app::{Context, StoreLocator};
use pim_core::{GraphRead, Iota, Journal, MemoryJournal, Namespace, Node, ReplicaId, Store};
use serde_json::Value;

const PUBLICATION: &str = include_str!("../../../docs/tutorial/publication.edn");

fn rev_b() -> String {
    PUBLICATION.replace(
        "{:title \"Review the draft\"",
        "{:title \"Review the draft twice\"",
    )
}

fn rev_c() -> String {
    PUBLICATION.replace(
        "{:title \"Publish the accepted draft\"",
        "{:title \"Publish the approved draft\"",
    )
}

/// Revision A with another header id, comments, other layout and the
/// flows declared first: the same content.
const REV_A_REFORMATTED: &str = r#"; a copy of the publication process
(pim {:format :pim/document :version 1 :role :definition :id "publication-copy"}
  (namespace reviews {:app process}
    (process publish {:title "Review a draft"}
      (sequence-flow f6 revise done)
      (sequence-flow f5 distribute done)
      (sequence-flow f4 decision revise {:outcome :revise})
      (sequence-flow f3 decision distribute {:outcome :accept})
      (sequence-flow f2 inspect decision)
      (sequence-flow f1 begin inspect)
      (end   done)
      (task revise {:executor {:role "editor" :kind :agent} :title "Request revisions"})
      (task distribute {:title "Publish the accepted draft" :executor {:kind :agent :role "editor"}})
      (exclusive-gateway decision {:title "Publish?" :outcomes [:accept :revise] :default :revise})
      (task inspect {:title "Review the draft" :executor {:kind :agent :role "reviewer"}})
      (start begin))))
"#;

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    cx: Context,
}

impl Fixture {
    /// A memory store with the issue app on `work` and one task in it.
    fn new() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let locator = StoreLocator {
            namespace: Some("work".into()),
            actor: Some("planner".into()),
            ..StoreLocator::default()
        };
        let store = Store::new(MemoryJournal::new(), ReplicaId::new("r-mount"));
        let mut cx = Context::in_memory(store, &locator, &root).unwrap();
        pim_app::init::run_in(&mut cx, &root, Some("issue"), &Default::default()).unwrap();
        pim_app::node::run_in(
            &NodeCommand::Create(CreateArgs {
                kind: "task".into(),
                props: vec![],
                prop_strs: vec!["title=existing work".into()],
                labels: vec![],
                by: None,
            }),
            &mut cx,
        )
        .unwrap();
        Fixture {
            _dir: dir,
            root,
            cx,
        }
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let p = self.root.join(name);
        std::fs::write(&p, text).unwrap();
        p
    }

    fn mount(&mut self, file: &Path, name: Option<&str>) -> pim_core::Result<Value> {
        let args = MountArgs {
            file: file.to_path_buf(),
            name: name.map(str::to_string),
            by: None,
        };
        pim_app::mount::run_in(&args, &mut self.cx).map(|(v, _)| v)
    }

    fn mounts(&mut self) -> Vec<Value> {
        let (v, _) = pim_app::mount::run_list_in(&MountsArgs::default(), &mut self.cx).unwrap();
        v["mounts"].as_array().unwrap().clone()
    }

    fn store(&self) -> &Store<MemoryJournal> {
        match &self.cx.handle.opened {
            Opened::Memory(s) => s,
            _ => panic!("expected the memory store"),
        }
    }

    /// Every iota, every namespace.
    fn iotas(&self) -> Vec<Iota> {
        let j = self.store().journal();
        let mut out = Vec::new();
        for ns in j.namespaces().unwrap() {
            out.extend(j.replay(&ns).unwrap());
        }
        out
    }

    fn nodes(&self, ns: &str) -> Vec<Node> {
        let mut n = self.store().nodes_in(&Namespace::new(ns)).unwrap();
        n.sort_by_key(|n| n.id);
        n
    }

    /// Journal and graph state, for "nothing was written".
    fn snapshot(&self) -> (Vec<Iota>, Vec<Node>, Vec<Node>, Vec<Node>) {
        (
            self.iotas(),
            self.nodes("_config"),
            self.nodes("work"),
            self.nodes("reviews"),
        )
    }

    fn run(&mut self, op: &str, target: &str, extra: &[(&str, &str)]) -> Value {
        let mut args: BTreeMap<String, String> = [("op", op), ("target", target)]
            .into_iter()
            .chain(extra.iter().copied())
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        args.retain(|_, v| !v.is_empty());
        let saved = self.cx.locator.namespace.replace("reviews".into());
        let out = pim_app::appcmd::run_command(&mut self.cx, "run", &args, None);
        self.cx.locator.namespace = saved;
        out.unwrap().0
    }
}

fn ids(v: &Value) -> Vec<(String, String)> {
    v["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| {
            (
                n["mounted_alias"].as_str().unwrap().to_string(),
                n["id"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

fn assert_conflict(r: pim_core::Result<Value>, needle: &str) {
    let e = r.unwrap_err();
    assert_eq!(e.code(), "conflict", "{e}");
    let msg = e.to_string();
    assert!(
        msg.contains("mount_conflict") && msg.contains(needle),
        "{msg}"
    );
}

#[test]
fn load_a_b_a_into_a_nonempty_store_keeps_a_once() {
    let mut f = Fixture::new();
    let a = f.write("a.edn", PUBLICATION);
    let b = f.write("b.edn", &rev_b());
    let work_before = f.nodes("work");
    assert_eq!(work_before.len(), 1, "the store is not empty");

    let ma = f.mount(&a, Some("pub-a")).unwrap();
    assert_eq!(ma["status"], "mounted");
    assert_eq!(ma["bound"], true, "reviews was bound to the process app");
    assert_eq!(ma["namespace"], "reviews");
    assert_eq!(ma["prefix"], "pub-a#");
    let mb = f.mount(&b, Some("pub-b")).unwrap();
    assert_eq!(mb["status"], "mounted");
    assert_eq!(mb["bound"], false);
    assert_ne!(ma["sha256"], mb["sha256"]);

    let before = f.snapshot();
    for name in [None, Some("pub-a")] {
        let again = f.mount(&a, name).unwrap();
        assert_eq!(again["status"], "existing");
        assert_eq!(again["name"], "pub-a");
        assert_eq!(again["sha256"], ma["sha256"]);
        assert_eq!(ids(&again), ids(&ma));
        assert_eq!(f.snapshot(), before, "a repeated load writes nothing");
    }

    // A is present once: 7 nodes carry its mount label, 14 nodes in all.
    let label = format!("pim-mount:pub-a@{}", ma["sha256"].as_str().unwrap());
    let reviews = f.nodes("reviews");
    assert_eq!(reviews.len(), 14);
    assert_eq!(
        reviews.iter().filter(|n| n.labels.contains(&label)).count(),
        7
    );
    assert!(reviews.iter().any(|n| {
        n.labels
            .iter()
            .any(|l| l == "pim-alias:pub-a#publish/inspect")
    }));
    assert_eq!(
        f.nodes("work"),
        work_before,
        "other namespaces are untouched"
    );

    let mounts = f.mounts();
    let listed: Vec<(&str, &str, u64)> = mounts
        .iter()
        .map(|m| {
            (
                m["name"].as_str().unwrap(),
                m["sha256"].as_str().unwrap(),
                m["node_count"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            ("pub-a", ma["sha256"].as_str().unwrap(), 7),
            ("pub-b", mb["sha256"].as_str().unwrap(), 7)
        ]
    );
}

#[test]
fn conflicting_bindings_are_refused_without_partial_writes() {
    let mut f = Fixture::new();
    let a = f.write("a.edn", PUBLICATION);
    let b = f.write("b.edn", &rev_b());
    let c = f.write("c.edn", &rev_c());
    f.mount(&a, Some("pub-a")).unwrap();
    f.mount(&b, Some("pub-b")).unwrap();
    let before = f.snapshot();

    // A name already bound to another digest.
    assert_conflict(f.mount(&c, Some("pub-a")), "is bound to");
    assert_eq!(f.snapshot(), before);
    // A digest already mounted under another name.
    assert_conflict(f.mount(&a, Some("other")), "already mounted");
    assert_eq!(f.snapshot(), before);
    // The namespace is bound to another app.
    let issue_doc = f.write(
        "issue.edn",
        "(pim {:format :pim/document :version 1 :role :definition :id \"plan\"}\n  \
         (namespace reviews {:app issue}\n    (task t1 {:title \"t\"})))\n",
    );
    assert_conflict(f.mount(&issue_doc, Some("plan")), "is bound to app process");
    assert_eq!(f.snapshot(), before);
    // An unbound namespace holding nodes of another app.
    let saved = f.cx.locator.namespace.replace("loose".into());
    pim_app::app::run_in(
        &pim_app::app::AppCommand::Bind(pim_app::app::BindArgs {
            ns: "loose".into(),
            app: "issue".into(),
            force: false,
            by: None,
        }),
        &mut f.cx,
    )
    .unwrap();
    pim_app::node::run_in(
        &NodeCommand::Create(CreateArgs {
            kind: "task".into(),
            props: vec![],
            prop_strs: vec!["title=t".into()],
            labels: vec![],
            by: None,
        }),
        &mut f.cx,
    )
    .unwrap();
    pim_app::app::run_in(
        &pim_app::app::AppCommand::Unbind(pim_app::app::UnbindArgs {
            ns: "loose".into(),
            by: None,
        }),
        &mut f.cx,
    )
    .unwrap();
    f.cx.locator.namespace = saved;
    let loose = f.write(
        "loose.edn",
        &PUBLICATION.replace("namespace reviews", "namespace loose"),
    );
    let before = f.snapshot();
    assert_conflict(f.mount(&loose, Some("p")), "created under another app");
    assert_eq!(f.snapshot(), before);

    // An alias with the mount prefix already exists (written raw).
    f.cx.raw = true;
    f.cx.locator.namespace = Some("reviews".into());
    pim_app::node::run_in(
        &NodeCommand::Create(CreateArgs {
            kind: "task".into(),
            props: vec![],
            prop_strs: vec!["executor=x".into()],
            labels: vec!["pim-alias:pub-c#stray".into()],
            by: None,
        }),
        &mut f.cx,
    )
    .unwrap();
    f.cx.raw = false;
    f.cx.locator.namespace = Some("work".into());
    let before = f.snapshot();
    assert_conflict(f.mount(&c, Some("pub-c")), "already uses the mount prefix");
    assert_eq!(f.snapshot(), before);
    // Without a name, C gets its own default name and mounts.
    let mc = f.mount(&c, None).unwrap();
    assert_eq!(mc["status"], "mounted");
    let sha = mc["sha256"].as_str().unwrap();
    assert_eq!(mc["name"], format!("publication.{}", &sha[..12]));
}

#[test]
fn a_damaged_mount_is_reported_not_repaired() {
    let mut f = Fixture::new();
    let a = f.write("a.edn", PUBLICATION);
    let ma = f.mount(&a, Some("pub-a")).unwrap();
    let label = format!("pim-mount:pub-a@{}", ma["sha256"].as_str().unwrap());
    let victim = ma["nodes"][0]["id"].as_str().unwrap().to_string();
    // Mount labels are reserved for validated writes; damage needs --raw.
    f.cx.raw = true;
    f.cx.locator.namespace = Some("reviews".into());
    pim_app::dag::run_label_in(
        &pim_app::dag::LabelCommand::Rm(pim_app::dag::LabelRmArgs {
            id: victim,
            label,
            by: None,
        }),
        &mut f.cx,
    )
    .unwrap();
    f.cx.raw = false;
    f.cx.locator.namespace = Some("work".into());
    let before = f.snapshot();
    assert_conflict(f.mount(&a, Some("pub-a")), "is damaged");
    assert_eq!(f.snapshot(), before);
}

/// Mount records are written only by `graph mount`: validated verbs refuse
/// to forge or remove a `pim-mount:` label or a `pim-alias:NAME#A` alias
/// (`reserved_label`, `invalid_args`), so a mount cannot be erased and
/// remounted under a second name without --raw.
#[test]
fn mount_records_are_reserved_for_graph_mount() {
    let mut f = Fixture::new();
    let a = f.write("a.edn", PUBLICATION);
    let ma = f.mount(&a, Some("pub-a")).unwrap();
    let sha = ma["sha256"].as_str().unwrap().to_string();
    let task = f.nodes("work")[0].id.to_hex();
    let before = f.snapshot();
    let add = |f: &mut Fixture, id: &str, label: &str| {
        pim_app::dag::run_label_in(
            &pim_app::dag::LabelCommand::Add(pim_app::dag::LabelAddArgs {
                id: id.into(),
                label: label.into(),
                by: None,
            }),
            &mut f.cx,
        )
    };
    let rm = |f: &mut Fixture, id: &str, label: &str| {
        pim_app::dag::run_label_in(
            &pim_app::dag::LabelCommand::Rm(pim_app::dag::LabelRmArgs {
                id: id.into(),
                label: label.into(),
                by: None,
            }),
            &mut f.cx,
        )
    };
    for label in ["pim-mount:x@deadbeef", "pim-alias:zed#stray"] {
        let e = add(&mut f, &task, label).unwrap_err();
        assert_eq!(e.code(), "invalid_args", "{e}");
        assert!(e.to_string().contains("reserved_label"), "{e}");
    }
    // A creating verb cannot carry one either.
    let e = pim_app::node::run_in(
        &NodeCommand::Create(CreateArgs {
            kind: "task".into(),
            props: vec![],
            prop_strs: vec!["title=forged".into()],
            labels: vec![format!("pim-mount:forged@{sha}")],
            by: None,
        }),
        &mut f.cx,
    )
    .unwrap_err();
    assert!(e.to_string().contains("reserved_label"), "{e}");
    // Removing a mount label or a mounted alias is refused.
    f.cx.locator.namespace = Some("reviews".into());
    for n in ma["nodes"].as_array().unwrap() {
        let id = n["id"].as_str().unwrap();
        for label in [
            format!("pim-mount:pub-a@{sha}"),
            format!("pim-alias:{}", n["mounted_alias"].as_str().unwrap()),
        ] {
            let e = rm(&mut f, id, &label).unwrap_err();
            assert!(e.to_string().contains("reserved_label"), "{e}");
        }
    }
    f.cx.locator.namespace = Some("work".into());
    assert_eq!(f.snapshot(), before);
    // So the digest is still held by `pub-a`: no second live copy.
    let again = f.mount(&a, None).unwrap();
    assert_eq!(again["status"], "existing");
    assert_eq!(again["name"], "pub-a");
    assert_conflict(f.mount(&a, Some("pub-z")), "already mounted");
    // An ordinary alias label is still a validated write.
    add(&mut f, &task, "pim-alias:plain").unwrap();
}

#[test]
fn a_run_of_revision_a_survives_mounting_revision_b() {
    let mut f = Fixture::new();
    let a = f.write("a.edn", PUBLICATION);
    let b = f.write("b.edn", &rev_b());
    let ma = f.mount(&a, Some("pub-a")).unwrap();
    let a_process = ma["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["alias"] == "publish")
        .unwrap()["id"]
        .clone();

    let started = f.run("start", "pub-a#publish", &[]);
    let run = started["run"].as_str().unwrap().to_string();
    let pinned = started["definition_sha256"].clone();
    let inspect = format!("{run}:pub-a#publish/inspect");
    let claimed = f.run("claim", &inspect, &[]);

    let mb = f.mount(&b, Some("pub-b")).unwrap();
    assert_eq!(mb["status"], "mounted");

    let shown = f.run("show", &run, &[]);
    assert_eq!(shown["status"], "running");
    assert_eq!(shown["process"], a_process, "the run still references A");
    assert_eq!(shown["process_key"], "pub-a#publish");
    assert_eq!(shown["definition_current"], true);
    assert_eq!(shown["definition_sha256"], pinned);

    // The run of A still advances, and B runs independently.
    let attempt = claimed["attempt"].as_str().unwrap();
    let done = f.run(
        "complete",
        &inspect,
        &[("attempt", attempt), ("outputs", "{\"route\":\"accept\"}")],
    );
    assert_eq!(done["actionable"][0]["element"], "pub-a#publish/decision");
    let other = f.run("start", "pub-b#publish", &[]);
    assert_ne!(other["process"], a_process);
    assert_ne!(other["definition_sha256"], pinned);
}

#[test]
fn the_digest_is_a_content_identity() {
    let mut f = Fixture::new();
    let a = f.write("a.edn", PUBLICATION);
    let ma = f.mount(&a, Some("pub-a")).unwrap();
    let before = f.snapshot();

    let reformatted = f.write("a2.edn", REV_A_REFORMATTED);
    assert_ne!(
        std::fs::read(&a).unwrap(),
        std::fs::read(&reformatted).unwrap()
    );
    let again = f.mount(&reformatted, None).unwrap();
    assert_eq!(again["status"], "existing");
    assert_eq!(again["sha256"], ma["sha256"]);
    assert_ne!(again["source_sha256"], ma["source_sha256"]);

    // Pinning the app that an unpinned document resolves to is the same
    // content.
    let pinned = f.write(
        "a3.edn",
        &PUBLICATION.replace(
            "{:app process}",
            &format!(
                "{{:app process :app_hash \"{}\"}}",
                ma["app_hash"].as_str().unwrap()
            ),
        ),
    );
    let again = f.mount(&pinned, Some("pub-a")).unwrap();
    assert_eq!(again["status"], "existing");
    assert_eq!(again["sha256"], ma["sha256"]);
    assert_eq!(again["semantic_sha256"], ma["sha256"]);
    assert_eq!(f.snapshot(), before);
}

#[test]
fn invalid_requests_write_nothing() {
    let mut f = Fixture::new();
    let a = f.write("a.edn", PUBLICATION);
    let before = f.snapshot();
    for bad in ["has#hash", "9starts-with-digit", "has/slash", ""] {
        let e = f.mount(&a, Some(bad)).unwrap_err();
        assert_eq!(e.code(), "invalid_args", "{bad}: {e}");
    }
    let forged = f.write(
        "forged.edn",
        &PUBLICATION.replace(
            "      (end done)\n",
            "      (end done)\n      (label done \"pim-mount:x@y\")\n",
        ),
    );
    let e = f.mount(&forged, None).unwrap_err();
    assert!(e.to_string().contains("reserved_property"), "{e}");
    let broken = f.write("broken.edn", "(pim {:format :pim/document");
    assert_eq!(f.mount(&broken, None).unwrap_err().code(), "invalid_args");
    f.cx.raw = true;
    assert_eq!(f.mount(&a, None).unwrap_err().code(), "invalid_args");
    f.cx.raw = false;
    assert_eq!(f.snapshot(), before);
}
