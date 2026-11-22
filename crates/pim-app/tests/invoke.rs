//! Invocation bindings (ADR 0016) at the application layer, on a private
//! in-memory store whose journal the test reads directly.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use std::collections::BTreeMap;
use std::path::PathBuf;

use pim_app::mount::MountArgs;
use pim_app::store::Opened;
use pim_app::{Context, StoreLocator};
use pim_core::{GraphRead, Iota, Journal, MemoryJournal, Op, ReplicaId, Store};
use serde_json::{Value, json};

const PUBLICATION: &str = include_str!("../../../docs/tutorial/publication.edn");
const PLAN: &str = r#"(pim {:format :pim/document :version 1 :role :definition :id "plan"}
  (namespace work {:app issue}
    (epic e1 {:title "First epic"})
    (epic e2 {:title "Second epic"})
    (gate g1 {:title "A gate"})))
"#;

fn rev_b() -> String {
    PUBLICATION.replace(
        "{:title \"Review the draft\"",
        "{:title \"Review the draft twice\"",
    )
}

struct Fx {
    _dir: tempfile::TempDir,
    root: PathBuf,
    cx: Context,
}

impl Fx {
    /// A nonempty store: the issue plan mounted as `plan1` in `work`, the
    /// publication process as `pub` and a revision as `pub-b` in `reviews`.
    fn new() -> Fx {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let locator = StoreLocator {
            namespace: Some("work".into()),
            actor: Some("controller".into()),
            ..StoreLocator::default()
        };
        let store = Store::new(MemoryJournal::new(), ReplicaId::new("r-invoke"));
        let mut cx = Context::in_memory(store, &locator, &root).unwrap();
        pim_app::init::run_in(&mut cx, &root, Some("issue"), &Default::default()).unwrap();
        let mut fx = Fx {
            _dir: dir,
            root,
            cx,
        };
        fx.mount("plan.edn", PLAN, "plan1");
        fx.mount("a.edn", PUBLICATION, "pub");
        fx.mount("b.edn", &rev_b(), "pub-b");
        fx
    }

    fn mount(&mut self, file: &str, text: &str, name: &str) -> Value {
        let p = self.root.join(file);
        std::fs::write(&p, text).unwrap();
        let args = MountArgs {
            file: p,
            name: Some(name.into()),
            by: None,
        };
        pim_app::mount::run_in(&args, &mut self.cx).unwrap().0
    }

    fn run(&mut self, args: &[(&str, &str)]) -> pim_core::Result<Value> {
        let args: BTreeMap<String, String> = args
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let saved = self.cx.locator.namespace.replace("reviews".into());
        let out = pim_app::appcmd::run_command(&mut self.cx, "run", &args, None);
        self.cx.locator.namespace = saved;
        out.map(|(v, _)| v)
    }

    fn invoke(
        &mut self,
        process: &str,
        owner: &str,
        extra: &[(&str, &str)],
    ) -> pim_core::Result<Value> {
        let mut a = vec![
            ("op", "invoke"),
            ("target", process),
            ("owner", owner),
            ("hook", "review"),
        ];
        if !owner.contains(':') && owner.starts_with("plan1#") {
            a.push(("owner-namespace", "work"));
        }
        for (k, v) in extra {
            a.retain(|(x, _)| x != k);
            a.push((k, v));
        }
        self.run(&a)
    }

    fn iotas(&self) -> Vec<Iota> {
        let Opened::Memory(s) = &self.cx.handle.opened else {
            panic!("memory store")
        };
        let j = s.journal();
        j.namespaces()
            .unwrap()
            .iter()
            .flat_map(|ns| j.replay(ns).unwrap())
            .collect()
    }
}

fn code_and(e: pim_core::Error, code: &str, prefix: &str) {
    assert_eq!(e.code(), code, "{e}");
    assert!(e.to_string().contains(prefix), "{e}");
}

fn occ(run: &str, el: &str) -> String {
    format!("{run}:pub#publish/{el}")
}

#[test]
fn two_epics_get_distinct_runs_and_a_retry_returns_the_same_run() {
    let mut f = Fx::new();
    let r1 = f.invoke("pub#publish", "plan1#e1", &[]).unwrap();
    let r2 = f.invoke("pub#publish", "plan1#e2", &[]).unwrap();
    assert_eq!(r1["status"], "created");
    assert_eq!(r2["status"], "created");
    assert_ne!(r1["run"], r2["run"]);
    let b1 = &r1["binding"];
    assert_eq!(b1["plan"], "plan1", "plan defaults to the owner's mount");
    assert_eq!(b1["hook"], "review");
    assert_eq!(b1["generation"], 1);
    assert_eq!(b1["owner_kind"], "epic");
    assert_eq!(
        b1["definition"]["mount_sha256"],
        r2["binding"]["definition"]["mount_sha256"]
    );
    assert_eq!(
        r1["run_view"]["actionable"][0]["element"],
        "pub#publish/inspect"
    );

    // Run and binding are one create: the binding is in the run's own
    // `Create` iota, so neither can commit without the other.
    let run_id = r1["run"].as_str().unwrap();
    let create = f
        .iotas()
        .into_iter()
        .find(|i| i.target.to_hex() == run_id && matches!(i.op, Op::Create { .. }))
        .expect("the run's create iota");
    let Op::Create { props, .. } = &create.op else {
        unreachable!()
    };
    assert_eq!(props["invocation"], *b1);

    // Journal replay: a store rebuilt from the journal alone has the binding.
    let Opened::Memory(s) = &f.cx.handle.opened else {
        panic!("memory store")
    };
    let replayed = Store::open(s.journal().clone(), ReplicaId::new("r-replay")).unwrap();
    let node = replayed
        .node(&pim_core::NodeId::parse(run_id).unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(node.props["invocation"], *b1);

    // Lost acknowledgement: the same request returns the same run and
    // writes nothing, also after the run advanced.
    let claimed = f
        .run(&[("op", "claim"), ("target", &occ(run_id, "inspect"))])
        .unwrap();
    assert!(claimed["attempt"].is_string());
    let before = f.iotas();
    for _ in 0..2 {
        let again = f
            .invoke(
                "pub#publish",
                "plan1#e1",
                &[("generation", "1"), ("params", "{}")],
            )
            .unwrap();
        assert_eq!(again["status"], "existing");
        assert_eq!(again["run"], r1["run"]);
        assert_eq!(again["binding"], *b1);
        let inspect = again["run_view"]["occurrences"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["element"] == "pub#publish/inspect")
            .unwrap();
        assert_eq!(inspect["status"], "running", "resume shows current state");
    }
    assert_eq!(f.iotas(), before);
}

#[test]
fn drift_and_stale_generation_are_refused_without_writes() {
    let mut f = Fx::new();
    let r1 = f
        .invoke(
            "pub#publish",
            "plan1#e1",
            &[("params", r#"{"draft":"a.md"}"#)],
        )
        .unwrap();
    // Parameter order does not matter: canonical JSON.
    let p = f
        .invoke(
            "pub#publish",
            "plan1#e1",
            &[("params", r#"{ "draft" : "a.md" }"#)],
        )
        .unwrap();
    assert_eq!(p["status"], "existing");
    let before = f.iotas();
    for (process, params) in [
        ("pub#publish", r#"{"draft":"b.md"}"#),
        ("pub#publish", "{}"),
        ("pub-b#publish", r#"{"draft":"a.md"}"#),
    ] {
        let e = f
            .invoke(process, "plan1#e1", &[("params", params)])
            .unwrap_err();
        code_and(e, "conflict", "invocation_drift");
    }
    let e = f
        .invoke("pub#publish", "plan1#e1", &[("generation", "2")])
        .unwrap_err();
    code_and(e, "conflict", "stale_generation");
    let digest = r1["binding"]["definition"]["mount_sha256"]
        .as_str()
        .unwrap();
    let e = f
        .invoke("pub-b#publish", "plan1#e2", &[("digest", digest)])
        .unwrap_err();
    code_and(e, "conflict", "definition_mismatch");
    let e = f
        .invoke("pub#publish", "plan1#e1", &[("params", "[1]")])
        .unwrap_err();
    assert_eq!(e.code(), "invalid_args");
    let e = f.invoke("pub#publish", "plan1#g1", &[]).unwrap_err();
    code_and(e, "invalid_args", "invalid_owner");
    let e = f
        .invoke("pub#publish", "plan1#e1", &[("hook", "bad#hook")])
        .unwrap_err();
    assert_eq!(e.code(), "invalid_args");
    assert_eq!(f.iotas(), before);

    // A pinned digest that matches is accepted.
    let ok = f
        .invoke(
            "pub#publish",
            "plan1#e1",
            &[("digest", digest), ("params", r#"{"draft":"a.md"}"#)],
        )
        .unwrap();
    assert_eq!(ok["run"], r1["run"]);
}

/// One mount (one digest) can hold several processes: the drift check
/// compares the mount digest plus the local process key, so invoking a
/// different process of the same mount under an existing key is
/// `invocation_drift`, not the existing run.
#[test]
fn another_process_of_the_same_mount_is_drift() {
    let mut f = Fx::new();
    let saved = f.cx.locator.namespace.replace("reviews".into());
    f.mount(
        "rounds.edn",
        include_str!("../../../docs/tutorial/review-rounds.edn"),
        "rv",
    );
    f.cx.locator.namespace = saved;
    let r = f.invoke("rv#round", "plan1#e1", &[]).unwrap();
    assert_eq!(r["status"], "created");
    let before = f.iotas();
    let e = f.invoke("rv#article", "plan1#e1", &[]).unwrap_err();
    code_and(e, "conflict", "invocation_drift");
    assert_eq!(f.iotas(), before);
    let again = f.invoke("rv#round", "plan1#e1", &[]).unwrap();
    assert_eq!(again["status"], "existing");
    assert_eq!(again["run"], r["run"]);
}

#[test]
fn a_new_generation_is_a_new_key_and_reverse_lookup_finds_both() {
    let mut f = Fx::new();
    let g1 = f.invoke("pub#publish", "plan1#e1", &[]).unwrap();
    let owner = g1["binding"]["owner"].as_str().unwrap().to_string();
    // The generation is an explicit owner prop advanced only by the
    // completion guard; validated writes refuse it, so the test sets it
    // with a raw write.
    f.cx.raw = true;
    pim_app::node::run_in(
        &pim_app::node::NodeCommand::Update(pim_app::node::UpdateArgs {
            id: owner.clone(),
            sets: vec!["hook_generation=2".into()],
            set_strs: vec![],
            status: None,
            add_labels: vec![],
            rm_labels: vec![],
            by: None,
        }),
        &mut f.cx,
    )
    .unwrap();
    f.cx.raw = false;
    let e = f
        .invoke("pub#publish", "plan1#e1", &[("generation", "1")])
        .unwrap_err();
    code_and(e, "conflict", "stale_generation");
    let g2 = f.invoke("pub#publish", "plan1#e1", &[]).unwrap();
    assert_eq!(g2["status"], "created");
    assert_eq!(g2["binding"]["generation"], 2);
    assert_ne!(g2["run"], g1["run"]);

    let list = f
        .run(&[
            ("op", "invocations"),
            ("target", "plan1#e1"),
            ("owner-namespace", "work"),
        ])
        .unwrap();
    assert_eq!(list["owner"], owner);
    assert_eq!(list["generation"], 2);
    let runs: Vec<(&Value, &Value)> = list["invocations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| (&i["run"], &i["binding"]["generation"]))
        .collect();
    assert_eq!(runs, [(&g1["run"], &json!(1)), (&g2["run"], &json!(2))]);
    assert_eq!(list["invocations"][0]["run_state"]["status"], "running");

    let caller = f
        .run(&[("op", "caller"), ("target", g1["run"].as_str().unwrap())])
        .unwrap();
    assert_eq!(caller["binding"], g1["binding"]);
    let plain = f
        .run(&[("op", "start"), ("target", "pub#publish")])
        .unwrap();
    let none = f
        .run(&[("op", "caller"), ("target", plain["run"].as_str().unwrap())])
        .unwrap();
    assert_eq!(none["binding"], Value::Null);
}

#[test]
fn occurrence_owners_inherit_the_plan_and_recursion_is_refused() {
    let mut f = Fx::new();
    let r1 = f.invoke("pub#publish", "plan1#e1", &[]).unwrap();
    let run1 = r1["run"].as_str().unwrap().to_string();
    let inspect1 = occ(&run1, "inspect");

    // Direct: an occurrence of a `pub` run invoking `pub`.
    let before = f.iotas();
    let e = f.invoke("pub#publish", &inspect1, &[]).unwrap_err();
    code_and(e, "conflict", "recursive_invocation");
    assert_eq!(f.iotas(), before);

    // A child invocation of another definition is allowed and inherits the
    // plan; its occurrences may not invoke `pub` (transitive) or `pub-b`
    // (direct).
    let child = f.invoke("pub-b#publish", &inspect1, &[]).unwrap();
    assert_eq!(child["status"], "created");
    assert_eq!(child["binding"]["plan"], "plan1");
    assert_eq!(child["binding"]["owner_kind"], "occurrence");
    assert_eq!(child["binding"]["parent_run"], r1["run"]);
    let run2 = child["run"].as_str().unwrap();
    let inspect2 = format!("{run2}:pub-b#publish/inspect");
    let before = f.iotas();
    for target in ["pub#publish", "pub-b#publish"] {
        let e = f.invoke(target, &inspect2, &[]).unwrap_err();
        code_and(e, "conflict", "recursive_invocation");
    }
    assert_eq!(f.iotas(), before);
    // The child is idempotent too.
    let again = f.invoke("pub-b#publish", &inspect1, &[]).unwrap();
    assert_eq!(again["status"], "existing");
    assert_eq!(again["run"], child["run"]);
}

#[test]
fn an_unmounted_owner_needs_a_plan() {
    let mut f = Fx::new();
    let (v, _) = pim_app::node::run_in(
        &pim_app::node::NodeCommand::Create(pim_app::node::CreateArgs {
            kind: "task".into(),
            props: vec![],
            prop_strs: vec!["title=loose".into()],
            labels: vec![],
            by: None,
        }),
        &mut f.cx,
    )
    .unwrap();
    let id = v["node"]["id"].as_str().unwrap().to_string();
    let e = f
        .invoke("pub#publish", &id, &[("owner-namespace", "work")])
        .unwrap_err();
    assert!(e.to_string().contains("--plan"), "{e}");
    let ok = f
        .invoke(
            "pub#publish",
            &id,
            &[("owner-namespace", "work"), ("plan", "adhoc")],
        )
        .unwrap();
    assert_eq!(ok["binding"]["plan"], "adhoc");
    assert_eq!(ok["binding"]["owner_kind"], "task");
}
