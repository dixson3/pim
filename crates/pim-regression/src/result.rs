//! Machine-readable per-cell results, the bootstrap verdict and the
//! separate fail-closed certifier (P3).
//!
//! Execution outcome and semantic status are independent dimensions. A
//! bootstrap can succeed while reporting defects and accepted-unimplemented
//! cells; certification succeeds only when every selected cell is a current,
//! evaluated, expectation-matching `shipped-pass`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::fixture::{Authority, CellPlan, CellSpec, Expectation};
use crate::loader::Corpus;
use crate::oracle::Verdict;

pub const REPORT_SCHEMA: &str = "pim-regression-report/v1";

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum ExecutionOutcome {
    Evaluated,
    SetupError,
    NotRun,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum SemanticStatus {
    ShippedPass,
    MeasuredDefect,
    AcceptedUnimplemented,
    Unsupported,
    NotRun,
}

impl SemanticStatus {
    pub const ALL: [SemanticStatus; 5] = [
        SemanticStatus::ShippedPass,
        SemanticStatus::MeasuredDefect,
        SemanticStatus::AcceptedUnimplemented,
        SemanticStatus::Unsupported,
        SemanticStatus::NotRun,
    ];
    pub fn key(self) -> &'static str {
        match self {
            SemanticStatus::ShippedPass => "shipped-pass",
            SemanticStatus::MeasuredDefect => "measured-defect",
            SemanticStatus::AcceptedUnimplemented => "accepted-unimplemented",
            SemanticStatus::Unsupported => "unsupported",
            SemanticStatus::NotRun => "not-run",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AssertionResult {
    pub id: String,
    pub authority: Authority,
    pub source: Vec<String>,
    pub description: String,
    pub expect: Expectation,
    pub verdict: Verdict,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CellRecord {
    pub cell_id: String,
    pub family: String,
    pub set: String,
    pub backend: String,
    pub surface: String,
    pub stage: String,
    pub mandatory: bool,
    pub sources: Vec<String>,
    pub fixture_sha256: Option<String>,
    pub oracle_sha256: Option<String>,
    /// app name → blake2b-256 spec digest actually bound.
    pub appspec_digests: BTreeMap<String, String>,
    /// `logical-labels`, `exact-stream`, `injected-raw`, `subprocess` or `none`.
    pub identity_mode: String,
    pub label_map: Option<Value>,
    pub execution_outcome: ExecutionOutcome,
    pub semantic_status: SemanticStatus,
    /// Every assertion verdict matched its recorded expectation.
    pub expectation_match: bool,
    pub owners: Vec<String>,
    pub assertions: Vec<AssertionResult>,
    pub observation_sha256: Option<String>,
    /// Current observation (or its relevant excerpt) and command provenance.
    pub evidence: Value,
    /// Historical measurement, kept separate from the current observation.
    pub historical: Option<Value>,
    pub reason: Option<String>,
    /// Classifier-test record; never certifies a real capability.
    #[serde(default)]
    pub synthetic: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RunMeta {
    pub code_revision: String,
    pub corpus_digest: String,
    pub manifest_sha256: String,
    pub harness: String,
    pub synthetic: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ControlResult {
    pub id: String,
    pub description: String,
    /// The classifier produced the exact expected non-success verdict.
    pub detected: bool,
    pub expected: String,
    pub observed: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Totals {
    pub semantic: BTreeMap<String, usize>,
    pub execution: BTreeMap<String, usize>,
    pub cells: usize,
    pub mandatory: usize,
    pub mandatory_evaluated: usize,
    pub expectation_mismatches: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Verdicts {
    pub exit: i32,
    pub reasons: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Report {
    pub schema: String,
    pub run: RunMeta,
    pub cells: Vec<CellRecord>,
    pub negative_controls: Vec<ControlResult>,
    pub totals: Totals,
    pub bootstrap: Verdicts,
}

/// Semantic status and expectation match from assertion verdicts.
pub fn classify(verdicts: &[Verdict]) -> (SemanticStatus, bool) {
    let matched = verdicts.iter().all(|v| v.is_match());
    let any = |f: &dyn Fn(&Verdict) -> bool| verdicts.iter().any(f);
    let status = if any(&|v| {
        matches!(
            v,
            Verdict::UnexpectedFailure | Verdict::DefectSignatureChanged | Verdict::MeasuredDefect
        )
    }) {
        SemanticStatus::MeasuredDefect
    } else if any(&|v| matches!(v, Verdict::AcceptedUnimplemented)) {
        SemanticStatus::AcceptedUnimplemented
    } else {
        // Includes an unexpected pass, whose mismatch is flagged separately.
        SemanticStatus::ShippedPass
    };
    (status, matched)
}

pub fn totals(corpus: &Corpus, cells: &[CellRecord]) -> Totals {
    let mut semantic: BTreeMap<String, usize> = SemanticStatus::ALL
        .iter()
        .map(|s| (s.key().to_string(), 0))
        .collect();
    let mut execution: BTreeMap<String, usize> = ["evaluated", "setup-error", "not-run"]
        .iter()
        .map(|s| (s.to_string(), 0))
        .collect();
    for c in cells {
        *semantic.entry(c.semantic_status.key().into()).or_default() += 1;
        let e = match c.execution_outcome {
            ExecutionOutcome::Evaluated => "evaluated",
            ExecutionOutcome::SetupError => "setup-error",
            ExecutionOutcome::NotRun => "not-run",
        };
        *execution.entry(e.into()).or_default() += 1;
    }
    let mandatory: BTreeSet<&str> = corpus
        .manifest
        .cells
        .iter()
        .filter(|c| c.mandatory)
        .map(|c| c.id.as_str())
        .collect();
    Totals {
        semantic,
        execution,
        cells: cells.len(),
        mandatory: mandatory.len(),
        mandatory_evaluated: cells
            .iter()
            .filter(|c| {
                mandatory.contains(c.cell_id.as_str())
                    && c.execution_outcome == ExecutionOutcome::Evaluated
            })
            .count(),
        expectation_mismatches: cells.iter().filter(|c| !c.expectation_match).count(),
    }
}

/// The bootstrap verdict (exit 0 / 1 measured mismatch / 2 inconclusive).
pub fn bootstrap_verdict(
    corpus: &Corpus,
    cells: &[CellRecord],
    controls: &[ControlResult],
) -> Verdicts {
    let mut two = Vec::new();
    let mut one = Vec::new();
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for c in cells {
        *seen.entry(c.cell_id.as_str()).or_default() += 1;
    }
    for spec in &corpus.manifest.cells {
        match seen.get(spec.id.as_str()) {
            None => two.push(format!("missing result for required cell {}", spec.id)),
            Some(1) => {}
            Some(n) => two.push(format!("{n} results for cell {}", spec.id)),
        }
    }
    let known: BTreeSet<&str> = corpus
        .manifest
        .cells
        .iter()
        .map(|c| c.id.as_str())
        .collect();
    for c in cells {
        if !known.contains(c.cell_id.as_str()) {
            two.push(format!("result for unknown cell {}", c.cell_id));
        }
        if c.synthetic {
            two.push(format!(
                "synthetic record {} in a real bootstrap",
                c.cell_id
            ));
        }
        let spec = corpus.manifest.cells.iter().find(|s| s.id == c.cell_id);
        match c.execution_outcome {
            ExecutionOutcome::SetupError => two.push(format!(
                "setup error in {}: {}",
                c.cell_id,
                c.reason.as_deref().unwrap_or("?")
            )),
            ExecutionOutcome::NotRun => {
                if (c.mandatory || spec.is_some_and(|s| s.plan == CellPlan::Evaluate))
                    && !crate::retired::is_retired_record(c)
                {
                    two.push(format!("mandatory/evaluate cell {} was not run", c.cell_id));
                }
                if c.reason.as_deref().is_none_or(str::is_empty) {
                    two.push(format!("not-run cell {} has no reason", c.cell_id));
                }
            }
            ExecutionOutcome::Evaluated => {
                if c.assertions.is_empty() {
                    two.push(format!("evaluated cell {} has no assertions", c.cell_id));
                }
                if !c.expectation_match {
                    let bad: Vec<String> = c
                        .assertions
                        .iter()
                        .filter(|a| !a.verdict.is_match())
                        .map(|a| format!("{}={:?}", a.id, a.verdict))
                        .collect();
                    one.push(format!("{}: {}", c.cell_id, bad.join(", ")));
                }
            }
        }
    }
    if controls.is_empty() {
        two.push("no harness negative controls ran".into());
    }
    for k in controls.iter().filter(|k| !k.detected) {
        one.push(format!(
            "negative control {} not detected (expected {}, got {})",
            k.id, k.expected, k.observed
        ));
    }
    let exit = if !two.is_empty() {
        2
    } else if !one.is_empty() {
        1
    } else {
        0
    };
    two.extend(one);
    Verdicts { exit, reasons: two }
}

/// Identity mode a cell's record must carry.
pub fn expected_identity_mode(spec: &CellSpec) -> &'static str {
    match (spec.plan, spec.surface.as_str(), spec.stage.as_str()) {
        (p, _, _) if p != CellPlan::Evaluate => "none",
        (_, "cli", _) => "subprocess",
        (_, "rust-facade", _) => "none",
        (_, _, "replay-exact") => "exact-stream",
        (_, _, "admission" | "decode" | "recovery") => "injected-raw",
        _ => "logical-labels",
    }
}

/// Shipped spec digests a cell's effective bindings must equal.
///
/// Exception (pim-68y): a library `replay-exact` cell does not bind anything;
/// it replays a captured stream whose `_config` carries its own stored
/// AppSpec bytes, which stay authoritative on reopen (ADR 0012). Its expected
/// digests are recomputed from those stored bytes ([`stream_appspec_digests`]),
/// not taken from the current shipped defaults.
pub fn expected_appspec_digests(corpus: &Corpus, spec: &CellSpec) -> BTreeMap<String, String> {
    if spec.surface == "library" && spec.stage == "replay-exact" {
        return stream_appspec_digests(corpus, &spec.family);
    }
    let apps: Vec<String> = match spec.surface.as_str() {
        "cli" => vec![
            match spec.family.as_str() {
                "I1" => "issue",
                "G1" => "guidance",
                _ => "provenance",
            }
            .to_string(),
        ],
        "library"
            if !matches!(
                spec.stage.as_str(),
                "admission" | "decode" | "recovery" | "record"
            ) =>
        {
            corpus
                .fixtures
                .get(&spec.family)
                .map(|(f, _)| f.namespaces.iter().filter_map(|n| n.app.clone()).collect())
                .unwrap_or_default()
        }
        _ => Vec::new(),
    };
    apps.into_iter()
        .filter_map(|a| {
            pim_app::init::shipped(&a).map(|t| (a.clone(), pim_app::config::spec_hash(t)))
        })
        .collect()
}

/// The ADR 0012 digest of each fixture-declared app's AppSpec document as
/// STORED in the pinned stream covering `family`: blake2b-256 recomputed from
/// the `toml` bytes of the stream's `_config` `appspec` creates (never the
/// stored `hash` prop, never the shipped defaults). An app with no stored
/// document, or with two different ones, gets no entry, so the comparison
/// fails closed.
pub fn stream_appspec_digests(corpus: &Corpus, family: &str) -> BTreeMap<String, String> {
    let Some(stream) = corpus
        .streams
        .values()
        .find(|s| s.spec.families.iter().any(|f| f == family))
    else {
        return BTreeMap::new();
    };
    let mut stored: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for i in &stream.iotas {
        if i.ns.as_str() != pim_app::config::CONFIG_NS {
            continue;
        }
        if let pim_core::Op::Create { kind, props, .. } = &i.op
            && kind == pim_app::config::KIND_APPSPEC
            && let (Some(name), Some(toml)) = (
                props.get("name").and_then(Value::as_str),
                props.get("toml").and_then(Value::as_str),
            )
        {
            stored
                .entry(name.to_string())
                .or_default()
                .insert(pim_app::config::spec_hash(toml));
        }
    }
    let apps: Vec<String> = corpus
        .fixtures
        .get(family)
        .map(|(f, _)| f.namespaces.iter().filter_map(|n| n.app.clone()).collect())
        .unwrap_or_default();
    apps.into_iter()
        .filter_map(|a| {
            match stored
                .get(&a)
                .map(|h| h.iter().collect::<Vec<_>>())
                .as_deref()
            {
                Some([h]) => Some((a, (*h).clone())),
                _ => None,
            }
        })
        .collect()
}

/// Validate one record against the manifest, the CURRENT oracle and its own
/// recorded observation (review H1). Nothing summarized is trusted: the
/// assertion set is derived, every verdict is re-judged or recomputed, and
/// status, owners, identity metadata and digests are recomputed.
pub fn validate_record(
    corpus: &Corpus,
    spec: &CellSpec,
    rec: &CellRecord,
    cells: &[CellRecord],
    allow_synthetic: bool,
) -> Result<(), String> {
    let id = &spec.id;
    let meta = (
        &rec.family,
        &rec.set,
        &rec.backend,
        &rec.surface,
        &rec.stage,
        rec.mandatory,
    );
    if meta
        != (
            &spec.family,
            &spec.set,
            &spec.backend,
            &spec.surface,
            &spec.stage,
            spec.mandatory,
        )
    {
        return Err(format!(
            "{id}: record metadata differs from the manifest cell"
        ));
    }
    if rec.synthetic && !allow_synthetic {
        return Err(format!("{id}: synthetic record"));
    }
    let base = crate::runner::base_record(corpus, spec);
    if (
        &rec.sources,
        &rec.fixture_sha256,
        &rec.oracle_sha256,
        &rec.historical,
    ) != (
        &base.sources,
        &base.fixture_sha256,
        &base.oracle_sha256,
        &base.historical,
    ) {
        return Err(format!(
            "{id}: stale or altered sources/fixture/oracle digests/historical record"
        ));
    }
    if crate::retired::is_retired(id) {
        // A retired product-surface SQLite cell (closed registry): only its
        // exact not-run record is a valid record. It is never evidence, so
        // a profile that selects it still cannot certify (see `certify`).
        let mut want = crate::retired::record(corpus, spec);
        want.synthetic = rec.synthetic;
        return if &want == rec {
            Ok(())
        } else {
            Err(format!(
                "{id}: retired cell record differs from the retirement registry record"
            ))
        };
    }
    if spec.plan != CellPlan::Evaluate {
        let mut want = crate::runner::not_run_record(corpus, spec);
        want.synthetic = rec.synthetic;
        return if &want == rec {
            Ok(())
        } else {
            Err(format!(
                "{id}: not-run record differs from what the manifest prescribes"
            ))
        };
    }
    if rec.execution_outcome != ExecutionOutcome::Evaluated {
        return Err(format!(
            "{id}: required cell was not evaluated ({:?}: {})",
            rec.execution_outcome,
            rec.reason.as_deref().unwrap_or("?")
        ));
    }
    if rec.reason.is_some() {
        return Err(format!("{id}: evaluated record carries a skip reason"));
    }
    let obs = rec
        .evidence
        .get("observation")
        .filter(|o| o.is_object())
        .ok_or_else(|| format!("{id}: evaluated record has no observation"))?;
    if rec.observation_sha256.as_deref() != Some(crate::runner::observation_sha256(obs).as_str()) {
        return Err(format!(
            "{id}: observation does not match its recorded digest"
        ));
    }
    // Required evidence derived from trusted corpus data (round 2, H1).
    crate::evidence::check(corpus, spec, obs)?;
    if rec.identity_mode != expected_identity_mode(spec) {
        return Err(format!(
            "{id}: identity mode {:?} != {:?}",
            rec.identity_mode,
            expected_identity_mode(spec)
        ));
    }
    if rec.label_map != obs.get("label_map").cloned() {
        return Err(format!("{id}: label map differs from the observation"));
    }
    let effective = crate::runner::effective_digests(obs);
    if rec.appspec_digests != effective {
        return Err(format!(
            "{id}: recorded AppSpec digests differ from the observation's {effective:?}"
        ));
    }
    // Library bindings are resolved by the harness itself (provenance): they
    // must be the shipped specs. A CLI's reported binding is OBSERVED output,
    // judged by the `cli-effective-spec` oracle (nonconformance = exit 1),
    // so a CLI returning bad binding data is not "unusable" evidence.
    if spec.surface != "cli" && effective != expected_appspec_digests(corpus, spec) {
        return Err(format!(
            "{id}: harness-resolved AppSpec digests {effective:?} are not the shipped ones"
        ));
    }
    // Derived assertion set: oracle-applicable + derived checks.
    let oracle = corpus.oracles.get(&spec.family).map(|(o, _)| o);
    let applicable: Vec<&crate::fixture::Assertion> = oracle
        .map(|o| {
            o.assertions
                .iter()
                .filter(|a| {
                    a.set == spec.set
                        && crate::loader::applies(a, &spec.stage, &spec.backend, &spec.surface)
                })
                .collect()
        })
        .unwrap_or_default();
    let live = match crate::derived::live_cell_id(spec) {
        None => None,
        Some(lid) => {
            let hits: Vec<&CellRecord> = cells.iter().filter(|c| c.cell_id == lid).collect();
            let [l] = hits.as_slice() else {
                return Err(format!(
                    "{id}: stage equivalence needs exactly one live record {lid}"
                ));
            };
            let lo = l
                .evidence
                .get("observation")
                .ok_or_else(|| format!("{id}: live record {lid} has no observation"))?;
            if l.observation_sha256.as_deref()
                != Some(crate::runner::observation_sha256(lo).as_str())
            {
                return Err(format!(
                    "{id}: live record {lid} observation does not match its digest"
                ));
            }
            Some(lo)
        }
    };
    let derived = crate::derived::assertions(spec, obs, live).map_err(|e| format!("{id}: {e}"))?;
    let want_ids: Vec<&str> = applicable
        .iter()
        .map(|a| a.id.as_str())
        .chain(derived.iter().map(|a| a.id.as_str()))
        .collect();
    let got_ids: Vec<&str> = rec.assertions.iter().map(|a| a.id.as_str()).collect();
    if want_ids != got_ids {
        return Err(format!(
            "{id}: assertion set {got_ids:?} != required {want_ids:?}"
        ));
    }
    if want_ids.is_empty() {
        return Err(format!("{id}: no applicable assertions"));
    }
    for (a, r) in applicable.iter().zip(&rec.assertions) {
        let v = crate::oracle::judge(a, &crate::runner::scoped(obs, &a.at));
        if (r.authority, &r.source, &r.description, r.expect, &r.owner)
            != (a.authority, &a.source, &a.description, a.expect, &a.owner)
        {
            return Err(format!(
                "{id}: assertion {} metadata differs from the current oracle",
                a.id
            ));
        }
        if r.verdict != v {
            return Err(format!(
                "{id}: evidence does not support recorded verdict for {} ({:?} != {v:?})",
                a.id, r.verdict
            ));
        }
    }
    for (d, r) in derived.iter().zip(&rec.assertions[applicable.len()..]) {
        if d != r {
            return Err(format!(
                "{id}: derived check {} does not match its evidence ({:?} != {:?})",
                d.id, r.verdict, d.verdict
            ));
        }
    }
    let want = crate::runner::finish(base, rec.assertions.clone(), obs);
    if (want.semantic_status, want.expectation_match, &want.owners)
        != (rec.semantic_status, rec.expectation_match, &rec.owners)
    {
        return Err(format!(
            "{id}: recorded status/owners do not follow from its verdicts"
        ));
    }
    Ok(())
}

/// Validate a whole report: exactly one valid record per manifest cell, and
/// controls, totals and bootstrap verdict recomputed from the records.
pub fn validate_report(corpus: &Corpus, report: &Report, allow_synthetic: bool) -> Vec<String> {
    let mut errs = Vec::new();
    if report.schema != REPORT_SCHEMA {
        errs.push(format!("unknown report schema {:?}", report.schema));
        return errs;
    }
    let known: BTreeSet<&str> = corpus
        .manifest
        .cells
        .iter()
        .map(|c| c.id.as_str())
        .collect();
    for c in &report.cells {
        if !known.contains(c.cell_id.as_str()) {
            errs.push(format!("record for unknown cell {}", c.cell_id));
        }
    }
    for spec in &corpus.manifest.cells {
        let hits: Vec<&CellRecord> = report
            .cells
            .iter()
            .filter(|c| c.cell_id == spec.id)
            .collect();
        match hits.as_slice() {
            [] => errs.push(format!("missing {}", spec.id)),
            [r] => {
                if let Err(e) = validate_record(corpus, spec, r, &report.cells, allow_synthetic) {
                    errs.push(e);
                }
            }
            _ => errs.push(format!("duplicate {}", spec.id)),
        }
    }
    if !errs.is_empty() {
        return errs;
    }
    // On the explicit test-only synthetic path, judge the bootstrap on
    // de-marked copies (the real path has already refused synthetic input).
    let cells: Vec<CellRecord> = if allow_synthetic {
        report
            .cells
            .iter()
            .cloned()
            .map(|mut c| {
                c.synthetic = false;
                c
            })
            .collect()
    } else {
        report.cells.clone()
    };
    let controls = crate::controls::run(corpus, &cells);
    if controls != report.negative_controls {
        errs.push(
            "recorded negative controls differ from a recomputation over the recorded evidence"
                .into(),
        );
    }
    if totals(corpus, &cells) != report.totals {
        errs.push("recorded totals differ from the records".into());
    }
    let b = bootstrap_verdict(corpus, &cells, &controls);
    if b != report.bootstrap {
        errs.push(format!(
            "recorded bootstrap verdict differs from a recomputation (recomputed exit {})",
            b.exit
        ));
    }
    if b.exit == 2 {
        errs.push(format!(
            "bootstrap is inconclusive (recomputed exit 2): {:?}",
            b.reasons
        ));
    }
    errs
}

/// Fail-closed certification of `profile` against `report`.
pub fn certify(
    corpus: &Corpus,
    report: &Report,
    profile: &str,
    code_revision: &str,
    allow_synthetic: bool,
) -> Verdicts {
    let refuse2 = |r: Vec<String>| Verdicts {
        exit: 2,
        reasons: r,
    };
    let Some(p) = corpus.manifest.profiles.iter().find(|p| p.name == profile) else {
        return refuse2(vec![format!("unknown profile {profile:?}")]);
    };
    if p.cells.is_empty() {
        return refuse2(vec![format!("profile {profile:?} selects no cells")]);
    }
    if report.run.corpus_digest != corpus.corpus_digest
        || report.run.manifest_sha256 != corpus.manifest_sha256
    {
        return refuse2(vec![format!(
            "stale report: corpus digest {} != current {}",
            report.run.corpus_digest, corpus.corpus_digest
        )]);
    }
    if code_revision.is_empty() || report.run.code_revision != code_revision {
        return refuse2(vec![format!(
            "report code revision {:?} does not match {code_revision:?}",
            report.run.code_revision
        )]);
    }
    if report.run.synthetic && !allow_synthetic {
        return refuse2(vec![
            "synthetic records never certify a real capability".into(),
        ]);
    }
    let errs = validate_report(corpus, report, allow_synthetic);
    if !errs.is_empty() {
        return refuse2(errs);
    }
    let mut one = Vec::new();
    // Usable evidence whose bootstrap measured a mismatch is observed
    // nonconformance (1), never certification and never "unusable" (2).
    let b = bootstrap_verdict(corpus, &report.cells, &report.negative_controls);
    if b.exit == 1 {
        one.push(format!("bootstrap measured a mismatch: {:?}", b.reasons));
    }
    for id in &p.cells {
        let c = report
            .cells
            .iter()
            .find(|c| &c.cell_id == id)
            .expect("validated: exactly one record");
        if (c.execution_outcome, c.semantic_status, c.expectation_match)
            != (
                ExecutionOutcome::Evaluated,
                SemanticStatus::ShippedPass,
                true,
            )
        {
            one.push(format!(
                "{id}: {} (match={})",
                c.semantic_status.key(),
                c.expectation_match
            ));
        }
    }
    Verdicts {
        exit: if one.is_empty() { 0 } else { 1 },
        reasons: one,
    }
}
