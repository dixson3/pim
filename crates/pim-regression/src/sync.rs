//! Finite Git sync schedules for P2/X1 (no general convergence claim).
//!
//! Replica A (replica id `a`) loads the P2 fixture; replica B (`b`) loads
//! the X1 fixture. Both also write one marker node into the shared
//! unbound namespace `sched`, so their WALs genuinely diverge. They then
//! exchange through a scratch bare remote via `GitJournal::sync` / `push`
//! in exactly the recorded order:
//!
//! * `a-then-b` — sync A, sync B, sync A;
//! * `b-then-a` — sync B, sync A, sync B;
//! * `duplicate-exchange` — `a-then-b`, then A, B, A, B again;
//! * `rejected-push-retry` — sync A; B pushes without pulling (must be
//!   rejected); sync B (pull, rebase, push); sync A.
//!
//! Afterwards every replica and the remote are reopened cold and compared.

use pim_app::store::OpenMode;
use pim_core::ids::{Namespace, ReplicaId};
use pim_core::{Journal, Store};
use serde_json::{Value, json};

use crate::adapter::{self, Env, Labels, SetupError};
use crate::fixture::{Fixture, Step};
use crate::loader::Corpus;
use crate::scratch::Scratch;

struct Replica {
    path: std::path::PathBuf,
    fx: Fixture,
    labels: Labels,
}

fn load(
    fx: &Fixture,
    replica: &str,
    path: &std::path::Path,
    scratch: &Scratch,
) -> Result<Replica, SetupError> {
    let mut fx = fx.clone();
    fx.replica = replica.to_string();
    let cwd = scratch.fresh_dir(&format!("sync-{replica}-cwd"))?;
    let uri = format!("git:{}", path.display());
    let mut ctx = adapter::open_ctx(&uri, &fx, &cwd, OpenMode::Create)?;
    adapter::bind_apps(&mut ctx, &fx)?;
    let env = Env {
        scratch,
        backend: "git",
    };
    let mut labels = Labels::default();
    for step in &fx.steps {
        if matches!(
            step,
            Step::Checkpoint { .. } | Step::SnapshotPoint { .. } | Step::Read { .. }
        ) {
            continue;
        }
        let o = adapter::run_step(&mut ctx, &fx, step, &mut labels, &env)?;
        if !o.met {
            return Err(SetupError(format!(
                "sync load: step {} did not behave as declared",
                step.id()
            )));
        }
    }
    ctx.locator.namespace = Some("sched".into());
    adapter::verb(
        &mut ctx,
        "node_create",
        json!({"kind": "marker", "prop-str": [format!("title=from-{replica}")]}),
    )?;
    Ok(Replica {
        path: path.to_path_buf(),
        fx,
        labels,
    })
}

fn outcome_json(r: &pim_git::SyncReport) -> Value {
    json!({
        "attempts": r.attempts,
        "namespaces": r.namespaces.iter().map(|n| json!({"ns": n.ns.as_str(), "pull": format!("{:?}", n.pull)})).collect::<Vec<_>>(),
    })
}

/// Run `schedule` and return the observation for `family`.
pub fn run(
    corpus: &Corpus,
    family: &str,
    schedule: &str,
    scratch: &Scratch,
) -> Result<(Value, Labels), SetupError> {
    let p2 = &corpus
        .fixtures
        .get("P2")
        .ok_or_else(|| SetupError("no P2".into()))?
        .0;
    let x1 = &corpus
        .fixtures
        .get("X1")
        .ok_or_else(|| SetupError("no X1".into()))?
        .0;
    let dir = scratch.fresh_dir(&format!("sync-{schedule}"))?;
    let remote = dir.join("remote.git");
    pim_git::GitJournal::init_bare(&remote)?;
    let remote_s = remote.display().to_string();
    let a = load(p2, "a", &dir.join("a.git"), scratch)?;
    let b = load(x1, "b", &dir.join("b.git"), scratch)?;

    let mut ops: Vec<Value> = Vec::new();
    let sync = |who: &str, r: &Replica, ops: &mut Vec<Value>| -> Result<(), SetupError> {
        let mut j = pim_git::GitJournal::open(&r.path)?;
        let rep = j.sync(&remote_s)?;
        ops.push(json!({"op": "sync", "replica": who, "outcome": outcome_json(&rep)}));
        Ok(())
    };
    let mut rejected_push = Value::Null;
    match schedule {
        "a-then-b" => {
            sync("a", &a, &mut ops)?;
            sync("b", &b, &mut ops)?;
            sync("a", &a, &mut ops)?;
        }
        "b-then-a" => {
            sync("b", &b, &mut ops)?;
            sync("a", &a, &mut ops)?;
            sync("b", &b, &mut ops)?;
        }
        "duplicate-exchange" => {
            for who in ["a", "b", "a", "a", "b", "a", "b"] {
                sync(who, if who == "a" { &a } else { &b }, &mut ops)?;
            }
        }
        "rejected-push-retry" => {
            sync("a", &a, &mut ops)?;
            let j = pim_git::GitJournal::open(&b.path)?;
            let res = j.push(&remote_s);
            rejected_push = json!(res.is_err());
            ops.push(
                json!({"op": "push-without-pull", "replica": "b", "rejected": res.is_err(),
                "error": res.err().map(|e| e.code())}),
            );
            sync("b", &b, &mut ops)?;
            sync("a", &a, &mut ops)?;
        }
        other => return Err(SetupError(format!("unknown schedule {other}"))),
    }

    // Cold reopen of both replicas and the remote.
    let sa = Store::open(pim_git::GitJournal::open(&a.path)?, ReplicaId::new("a"))?;
    let sb = Store::open(pim_git::GitJournal::open(&b.path)?, ReplicaId::new("b"))?;
    let sr = Store::open(pim_git::GitJournal::open(&remote)?, ReplicaId::new("cold"))?;
    let mut ids = serde_json::Map::new();
    let mut unique = true;
    let mut same_wal = true;
    for ns in sr.journal().namespaces()? {
        let ra = sa.journal().event_ids(&ns)?;
        let rb = sb.journal().event_ids(&ns)?;
        let rr = sr.journal().event_ids(&ns)?;
        let set: std::collections::BTreeSet<_> = rr.iter().collect();
        unique &= set.len() == rr.len();
        same_wal &= ra == rr && rb == rr;
        ids.insert(ns.to_string(), json!(rr.len()));
    }
    let markers = sr.nodes(&Namespace::new("sched")).count();
    let (observer, fx, labels) = match family {
        "P2" => (&sb, &a.fx, &a.labels),
        _ => (&sa, &b.fx, &b.labels),
    };
    let mut obs = adapter::observe(observer, fx, labels)?;
    obs["sync"] = json!({
        "schedule": schedule,
        "operations": ops,
        "observed_on": if family == "P2" { "b (received P2 by sync)" } else { "a (received X1 by sync)" },
        "converged_projection": sa.projection() == sb.projection() && sb.projection() == sr.projection(),
        "same_wal_everywhere": same_wal,
        "event_ids_unique": unique,
        "event_ids_per_namespace": ids,
        "sched_markers": markers,
        "rejected_push": rejected_push,
        "hermetic_git_config": crate::isolation::hermetic_git_config(),
    });
    Ok((obs, labels.clone()))
}

/// Synthesized schedule assertions. Which checks are required comes from
/// the CELL's schedule, never from the recorded observation.
pub fn checks(schedule: &str, obs: &Value) -> Vec<(String, String, bool)> {
    let s = &obs["sync"];
    let mut v = vec![
        (
            "converged".into(),
            "after this schedule, both replicas and a cold remote fold the same projection and WAL"
                .into(),
            s["converged_projection"] == Value::Bool(true)
                && s["same_wal_everywhere"] == Value::Bool(true),
        ),
        (
            "no-duplicates".into(),
            "no event is duplicated (event ids unique; both markers present once)".into(),
            s["event_ids_unique"] == Value::Bool(true) && s["sched_markers"] == json!(2),
        ),
    ];
    if schedule == "rejected-push-retry" {
        v.push((
            "push-rejected-then-retried".into(),
            "a push without pulling is rejected; sync then pulls, rebases and pushes".into(),
            s["rejected_push"] == Value::Bool(true),
        ));
    }
    v
}

/// Keep `Journal` import used on all cfgs.
pub fn _j<J: Journal>(_: &J) {}
