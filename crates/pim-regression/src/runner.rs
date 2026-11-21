//! Runner: executes every manifest cell on real backends and classifies it.
//!
//! Stages for a logical fixture on one backend:
//!
//! * `live` — load through `pim-app` and observe the open handle;
//! * `reopen` — drop every handle, `Context::open(Existing)`, check the
//!   effective binding restored through `Context::enter_user`, run the
//!   reopen probes (must be rejected without any journal change);
//! * `rebuild` — a bare `pim_core::Store` over a freshly opened journal,
//!   folded by `Store::rebuild` (on Git this uses a snapshot when the
//!   fixture wrote one: snapshot-plus-tail);
//! * `full-wal` (Git) — a fresh bare repository that fetched only the WAL
//!   refs (no snapshots), folded from the full WAL.

use std::collections::BTreeMap;

use pim_app::store::{OpenMode, with_journal_store};
use pim_core::ids::{Namespace, ReplicaId};
use pim_core::{Journal, Store};
use serde_json::{Value, json};

use crate::adapter::{self, Env, Labels, SetupError, StepOutcome};
use crate::fixture::{CellPlan, CellSpec, Fixture, Step};
use crate::loader::{Corpus, applies, sha256_hex};
use crate::oracle::{Verdict, judge, lookup};
use crate::result::*;
use crate::scratch::Scratch;

/// Observations of one fixture on one backend.
#[derive(Clone, Debug)]
pub struct LogicalRun {
    pub stages: BTreeMap<String, Value>,
    pub labels: Labels,
    pub appspec_digests: BTreeMap<String, String>,
    pub store_uri: String,
}

/// Git CLI with a cleared, hermetic environment ([`crate::isolation`]).
pub fn git(args: &[&str]) -> Result<String, SetupError> {
    let out = crate::isolation::git_command().args(args).output()?;
    if !out.status.success() {
        return Err(SetupError(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn scope_insert(obs: &mut Value, key: &str, v: Value) {
    if obs.get("scopes").is_none() {
        obs["scopes"] = json!({});
    }
    obs["scopes"][key] = v;
}

/// Load `fx` live, then reopen and rebuild.
pub fn run_logical(
    fx: &Fixture,
    backend: &str,
    scratch: &Scratch,
    full_wal: bool,
) -> Result<LogicalRun, SetupError> {
    let dir = scratch.fresh_dir(&format!("{}-{backend}", fx.family))?;
    let cwd = scratch.fresh_dir(&format!("{}-{backend}-cwd", fx.family))?;
    let store_path = match backend {
        "sqlite" => dir.join("store.db"),
        "git" => dir.join("store.git"),
        b => return Err(SetupError(format!("unknown backend {b}"))),
    };
    scratch.owned(&store_path)?;
    let uri = format!("{backend}:{}", store_path.display());
    let env = Env { scratch, backend };
    let mut labels = Labels::default();
    let mut stages = BTreeMap::new();

    // ---- live
    let mut ctx = adapter::open_ctx(&uri, fx, &cwd, OpenMode::Create)?;
    let digests = adapter::bind_apps(&mut ctx, fx)?;
    let mut scopes = serde_json::Map::new();
    for step in &fx.steps {
        match step {
            Step::Checkpoint { id } => {
                let o =
                    with_journal_store!(&ctx.handle.opened, s => adapter::observe(s, fx, &labels))?;
                scopes.insert(id.clone(), o);
            }
            Step::SnapshotPoint { id } => {
                if backend == "git" {
                    let j = pim_git::GitJournal::open(&store_path)?;
                    let mut n = 0;
                    for ns in j.namespaces()? {
                        if j.snapshot(&ns)?.is_some() {
                            n += 1;
                        }
                    }
                    scopes.insert(id.clone(), json!({"snapshots_written": n}));
                } else {
                    scopes.insert(
                        id.clone(),
                        json!({"snapshots_written": 0, "not_applicable": "sqlite"}),
                    );
                }
            }
            _ => {
                let StepOutcome { value, .. } =
                    adapter::run_step(&mut ctx, fx, step, &mut labels, &env)?;
                scopes.insert(step.id().to_string(), value);
            }
        }
    }
    let mut live = with_journal_store!(&ctx.handle.opened, s => adapter::observe(s, fx, &labels))?;
    live["queries"] = run_queries(&mut ctx, fx, &labels, &env)?;
    live["scopes"] = Value::Object(scopes);
    live["steps_unmet"] = json!(unmet(&live["scopes"]));
    stages.insert("live".to_string(), live);
    drop(ctx);

    // ---- reopen (all handles dropped)
    let mut ctx = adapter::open_ctx(&uri, fx, &cwd, OpenMode::Existing)?;
    let mut effective = serde_json::Map::new();
    for n in &fx.namespaces {
        ctx.locator.namespace = Some(n.name.clone());
        let r = ctx.enter_user()?;
        effective.insert(
            n.name.clone(),
            match &r.binding {
                Some(b) => json!({"app": b.app, "hash": b.hash, "spec_attached": r.spec.is_some()}),
                None => json!({"app": null, "spec_attached": false}),
            },
        );
    }
    let mut reopen =
        with_journal_store!(&ctx.handle.opened, s => adapter::observe(s, fx, &labels))?;
    reopen["effective_binding"] = Value::Object(effective);
    reopen["queries"] = run_queries(&mut ctx, fx, &labels, &env)?;
    for p in &fx.reopen_probes {
        let StepOutcome { value, .. } = adapter::run_step(&mut ctx, fx, p, &mut labels, &env)?;
        scope_insert(&mut reopen, p.id(), value);
    }
    let after = with_journal_store!(&ctx.handle.opened, s => adapter::observe(s, fx, &labels))?;
    scope_insert(&mut reopen, "after_probes", after);
    stages.insert("reopen".to_string(), reopen);
    drop(ctx);

    // ---- rebuild (bare core Store over a fresh journal handle)
    let rebuild = match backend {
        "sqlite" => {
            let mut s = Store::new(
                crate::legacy_sqlite::SqliteJournal::open(&store_path)?,
                ReplicaId::new(&fx.replica),
            );
            s.rebuild()?;
            adapter::observe(&s, fx, &labels)?
        }
        _ => {
            let j = pim_git::GitJournal::open(&store_path)?;
            let snaps = snapshot_counts(&j)?;
            let mut s = Store::new(j, ReplicaId::new(&fx.replica));
            s.rebuild()?;
            let mut o = adapter::observe(&s, fx, &labels)?;
            o["storage"] = json!({"snapshot_refs": snaps});
            o
        }
    };
    stages.insert("rebuild".to_string(), rebuild);

    if full_wal && backend == "git" {
        let fw = dir.join("fullwal.git");
        scratch.owned(&fw)?;
        pim_git::GitJournal::init_bare(&fw)?;
        let src = store_path.display().to_string();
        let dst = fw.display().to_string();
        git(&[
            "--git-dir",
            &dst,
            "fetch",
            "--no-tags",
            "--quiet",
            &src,
            "+refs/pim/*/wal:refs/pim/*/wal",
        ])?;
        let j = pim_git::GitJournal::open(&fw)?;
        let snaps = snapshot_counts(&j)?;
        let s = Store::open(j, ReplicaId::new(&fx.replica))?;
        let mut o = adapter::observe(&s, fx, &labels)?;
        o["storage"] = json!({"snapshot_refs": snaps});
        stages.insert("full-wal".to_string(), o);
    }

    let lm = serde_json::to_value(&labels)?;
    for o in stages.values_mut() {
        o["label_map"] = lm.clone();
    }
    Ok(LogicalRun {
        stages,
        labels,
        appspec_digests: digests,
        store_uri: uri,
    })
}

fn snapshot_counts(j: &pim_git::GitJournal) -> Result<Value, SetupError> {
    let mut m = serde_json::Map::new();
    for ns in j.namespaces()? {
        m.insert(ns.to_string(), json!(j.snapshots(&ns)?.len()));
    }
    Ok(Value::Object(m))
}

/// Step ids whose recorded expectation was not met (`steps_unmet`).
pub fn unmet_steps(scopes: &Value) -> Vec<String> {
    unmet(scopes)
}

fn unmet(scopes: &Value) -> Vec<String> {
    scopes
        .as_object()
        .map(|m| {
            m.iter()
                .filter(|(_, v)| v.get("expectation_met") == Some(&Value::Bool(false)))
                .map(|(k, _)| k.clone())
                .collect()
        })
        .unwrap_or_default()
}

fn run_queries(
    ctx: &mut pim_app::Context,
    fx: &Fixture,
    labels: &Labels,
    env: &Env<'_>,
) -> Result<Value, SetupError> {
    let mut m = serde_json::Map::new();
    for q in &fx.queries {
        let before = with_journal_store!(&ctx.handle.opened, s => adapter::all_iotas(s))?.len();
        let v = adapter::run_query(ctx, q, labels, env)?;
        let after = with_journal_store!(&ctx.handle.opened, s => adapter::all_iotas(s))?.len();
        m.insert(
            q.name().to_string(),
            json!({"result": v, "journal_delta": after - before}),
        );
    }
    Ok(Value::Object(m))
}

/// The stable parts compared across stages (P2).
pub const STAGE_KEYS: &[&str] = &[
    "nodes",
    "unlabeled_nodes",
    "journal",
    "readiness",
    "bindings",
];

/// Stage equivalence: the stable parts of `obs` equal those of `live`.
pub fn stage_equivalent(live: &Value, obs: &Value) -> Vec<String> {
    STAGE_KEYS
        .iter()
        .filter(|k| live.get(**k) != obs.get(**k))
        .map(|k| k.to_string())
        .collect()
}

/// The value an assertion scoped `at` is judged against: the whole
/// observation for `final`, else its scope plus the whole observation as
/// `@root` (so "unchanged since checkpoint X" is expressible).
pub fn scoped(obs: &Value, at: &str) -> Value {
    if at == "final" {
        return obs.clone();
    }
    let mut v = lookup(obs, &format!("scopes.{at}"))
        .cloned()
        .unwrap_or(Value::Null);
    if let Value::Object(m) = &mut v {
        m.insert("@root".into(), obs.clone());
    }
    v
}

/// Evaluate the ORACLE-FILE assertions of `spec` against a stage
/// observation (derived checks live in [`crate::derived`]).
pub fn evaluate(corpus: &Corpus, spec: &CellSpec, obs: &Value) -> Vec<AssertionResult> {
    let mut out = Vec::new();
    let Some((oracle, _)) = corpus.oracles.get(&spec.family) else {
        return out;
    };
    for a in oracle
        .assertions
        .iter()
        .filter(|a| a.set == spec.set && applies(a, &spec.stage, &spec.backend, &spec.surface))
    {
        let scoped = scoped(obs, &a.at);
        out.push(AssertionResult {
            id: a.id.clone(),
            authority: a.authority,
            source: a.source.clone(),
            description: a.description.clone(),
            expect: a.expect,
            verdict: judge(a, &scoped),
            owner: a.owner.clone(),
        });
    }
    out
}

/// Effective app -> spec hash, as resolved from the store's `_config`
/// (logical observations) or `pim app list` (CLI observations).
pub fn effective_digests(obs: &Value) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    if let Some(b) = obs.get("bindings").and_then(Value::as_object) {
        for v in b.values() {
            if let (Some(a), Some(h)) = (v["app"].as_str(), v["hash"].as_str()) {
                m.insert(a.to_string(), h.to_string());
            }
        }
    }
    if let Some(ns) = obs
        .pointer("/reopen/app_list/value/namespaces")
        .and_then(Value::as_array)
    {
        for v in ns {
            if let (Some(a), Some(h)) = (v["app"].as_str(), v["hash"].as_str()) {
                m.insert(a.to_string(), h.to_string());
            }
        }
    }
    m
}

/// A base record for `spec` (no observation yet).
pub fn base_record(corpus: &Corpus, spec: &CellSpec) -> CellRecord {
    let fam = corpus.family(&spec.family);
    CellRecord {
        cell_id: spec.id.clone(),
        family: spec.family.clone(),
        set: spec.set.clone(),
        backend: spec.backend.clone(),
        surface: spec.surface.clone(),
        stage: spec.stage.clone(),
        mandatory: spec.mandatory,
        sources: fam.map(|f| f.sources.clone()).unwrap_or_default(),
        fixture_sha256: fam
            .and_then(|f| f.fixture.as_ref())
            .map(|f| f.sha256.clone()),
        oracle_sha256: fam
            .and_then(|f| f.oracle.as_ref())
            .map(|f| f.sha256.clone()),
        appspec_digests: BTreeMap::new(),
        identity_mode: "none".into(),
        label_map: None,
        execution_outcome: ExecutionOutcome::NotRun,
        semantic_status: SemanticStatus::NotRun,
        expectation_match: true,
        owners: fam.and_then(|f| f.owner.clone()).into_iter().collect(),
        assertions: Vec::new(),
        observation_sha256: None,
        evidence: Value::Null,
        historical: fam.and_then(|f| f.historical.clone()),
        reason: spec.reason.clone(),
        synthetic: false,
    }
}

/// Fill a record from assertion results and an observation.
pub fn finish(mut r: CellRecord, assertions: Vec<AssertionResult>, obs: &Value) -> CellRecord {
    let verdicts: Vec<Verdict> = assertions.iter().map(|a| a.verdict).collect();
    let (status, matched) = classify(&verdicts);
    for a in &assertions {
        if let Some(o) = &a.owner
            && !r.owners.contains(o)
        {
            r.owners.push(o.clone());
        }
    }
    if assertions
        .iter()
        .any(|a| a.verdict == Verdict::UnexpectedFailure)
    {
        r.owners.push("unowned-unexpected".into());
    }
    r.assertions = assertions;
    r.execution_outcome = ExecutionOutcome::Evaluated;
    r.semantic_status = status;
    r.expectation_match = matched;
    r.observation_sha256 = Some(observation_sha256(obs));
    r.evidence = json!({"observation": obs});
    r.label_map = obs.get("label_map").cloned();
    r.appspec_digests = effective_digests(obs);
    r
}

/// The digest binding a record to its observation.
pub fn observation_sha256(obs: &Value) -> String {
    sha256_hex(serde_json::to_string(obs).unwrap_or_default().as_bytes())
}

pub fn setup_failed(mut r: CellRecord, e: &SetupError) -> CellRecord {
    r.execution_outcome = ExecutionOutcome::SetupError;
    r.semantic_status = SemanticStatus::NotRun;
    r.expectation_match = false;
    r.reason = Some(e.0.clone());
    r
}

/// Records for cells the profile does not run.
pub fn not_run_record(corpus: &Corpus, spec: &CellSpec) -> CellRecord {
    let mut r = base_record(corpus, spec);
    r.semantic_status = match spec.plan {
        CellPlan::Unsupported => SemanticStatus::Unsupported,
        CellPlan::AcceptedUnimplemented => SemanticStatus::AcceptedUnimplemented,
        _ => SemanticStatus::NotRun,
    };
    r.evidence = json!({"historical_status": spec.historical_status, "current_observation": null});
    r
}

/// Records for the library logical-stage cells of one (family, backend).
pub fn logical_records(
    corpus: &Corpus,
    run: &Result<LogicalRun, SetupError>,
    specs: &[&CellSpec],
) -> Vec<CellRecord> {
    specs
        .iter()
        .map(|spec| {
            let r = base_record(corpus, spec);
            match run {
                Err(e) => setup_failed(r, e),
                Ok(run) => {
                    let Some(obs) = run.stages.get(&spec.stage) else {
                        return setup_failed(
                            r,
                            &SetupError(format!("stage {} was not produced", spec.stage)),
                        );
                    };
                    let live = run.stages.get("live");
                    let mut a = evaluate(corpus, spec, obs);
                    match crate::derived::assertions(spec, obs, live) {
                        Ok(d) => a.extend(d),
                        Err(e) => return setup_failed(r, &SetupError(e)),
                    }
                    let mut r = finish(r, a, obs);
                    r.identity_mode = "logical-labels".into();
                    r.evidence["store"] = json!(run.store_uri.split(':').next());
                    r.evidence["api"] =
                        json!("pim-app Context + generic verbs/app commands; core Store::rebuild");
                    r
                }
            }
        })
        .collect()
}

/// Namespace helper kept for adapters.
pub fn ns(s: &str) -> Namespace {
    Namespace::new(s)
}
