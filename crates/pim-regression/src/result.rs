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

use crate::fixture::{Authority, CellPlan, Expectation};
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
    let mut semantic: BTreeMap<String, usize> = SemanticStatus::ALL.iter().map(|s| (s.key().to_string(), 0)).collect();
    let mut execution: BTreeMap<String, usize> =
        ["evaluated", "setup-error", "not-run"].iter().map(|s| (s.to_string(), 0)).collect();
    for c in cells {
        *semantic.entry(c.semantic_status.key().into()).or_default() += 1;
        let e = match c.execution_outcome {
            ExecutionOutcome::Evaluated => "evaluated",
            ExecutionOutcome::SetupError => "setup-error",
            ExecutionOutcome::NotRun => "not-run",
        };
        *execution.entry(e.into()).or_default() += 1;
    }
    let mandatory: BTreeSet<&str> = corpus.manifest.cells.iter().filter(|c| c.mandatory).map(|c| c.id.as_str()).collect();
    Totals {
        semantic,
        execution,
        cells: cells.len(),
        mandatory: mandatory.len(),
        mandatory_evaluated: cells
            .iter()
            .filter(|c| mandatory.contains(c.cell_id.as_str()) && c.execution_outcome == ExecutionOutcome::Evaluated)
            .count(),
        expectation_mismatches: cells.iter().filter(|c| !c.expectation_match).count(),
    }
}

/// The bootstrap verdict (exit 0 / 1 measured mismatch / 2 inconclusive).
pub fn bootstrap_verdict(corpus: &Corpus, cells: &[CellRecord], controls: &[ControlResult]) -> Verdicts {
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
    let known: BTreeSet<&str> = corpus.manifest.cells.iter().map(|c| c.id.as_str()).collect();
    for c in cells {
        if !known.contains(c.cell_id.as_str()) {
            two.push(format!("result for unknown cell {}", c.cell_id));
        }
        if c.synthetic {
            two.push(format!("synthetic record {} in a real bootstrap", c.cell_id));
        }
        let spec = corpus.manifest.cells.iter().find(|s| s.id == c.cell_id);
        match c.execution_outcome {
            ExecutionOutcome::SetupError => two.push(format!(
                "setup error in {}: {}",
                c.cell_id,
                c.reason.as_deref().unwrap_or("?")
            )),
            ExecutionOutcome::NotRun => {
                if c.mandatory || spec.is_some_and(|s| s.plan == CellPlan::Evaluate) {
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
        one.push(format!("negative control {} not detected (expected {}, got {})", k.id, k.expected, k.observed));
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

/// Fail-closed certification of `profile` against `report`.
pub fn certify(
    corpus: &Corpus,
    report: &Report,
    profile: &str,
    code_revision: &str,
    allow_synthetic: bool,
) -> Verdicts {
    let refuse2 = |r: String| Verdicts { exit: 2, reasons: vec![r] };
    if report.schema != REPORT_SCHEMA {
        return refuse2(format!("unknown report schema {:?}", report.schema));
    }
    let Some(p) = corpus.manifest.profiles.iter().find(|p| p.name == profile) else {
        return refuse2(format!("unknown profile {profile:?}"));
    };
    if p.cells.is_empty() {
        return refuse2(format!("profile {profile:?} selects no cells"));
    }
    if report.run.corpus_digest != corpus.corpus_digest {
        return refuse2(format!(
            "stale report: corpus digest {} != current {}",
            report.run.corpus_digest, corpus.corpus_digest
        ));
    }
    if code_revision.is_empty() || report.run.code_revision != code_revision {
        return refuse2(format!(
            "report code revision {:?} does not match {code_revision:?}",
            report.run.code_revision
        ));
    }
    if report.run.synthetic && !allow_synthetic {
        return refuse2("synthetic records never certify a real capability".into());
    }
    if report.bootstrap.exit != 0 {
        return refuse2(format!("bootstrap did not succeed (exit {})", report.bootstrap.exit));
    }
    let mut two = Vec::new();
    let mut one = Vec::new();
    for id in &p.cells {
        let hits: Vec<&CellRecord> = report.cells.iter().filter(|c| &c.cell_id == id).collect();
        let c = match hits.as_slice() {
            [] => {
                two.push(format!("missing {id}"));
                continue;
            }
            [c] => *c,
            _ => {
                two.push(format!("duplicate {id}"));
                continue;
            }
        };
        if c.synthetic && !allow_synthetic {
            two.push(format!("{id} is synthetic"));
            continue;
        }
        let fam = corpus.family(&c.family);
        let current_oracle = fam.and_then(|f| f.oracle.as_ref()).map(|o| o.sha256.clone());
        let current_fixture = fam.and_then(|f| f.fixture.as_ref()).map(|o| o.sha256.clone());
        if !c.synthetic && (c.oracle_sha256 != current_oracle || c.fixture_sha256 != current_fixture) {
            two.push(format!("{id}: stale fixture/oracle digest"));
            continue;
        }
        // The recorded status must follow from the recorded verdicts, and
        // every oracle verdict must follow from the recorded observation
        // under the CURRENT oracle (a hand-edited or stale report fails).
        if c.execution_outcome == ExecutionOutcome::Evaluated {
            let verdicts: Vec<Verdict> = c.assertions.iter().map(|a| a.verdict).collect();
            if classify(&verdicts) != (c.semantic_status, c.expectation_match) {
                two.push(format!("{id}: recorded status does not follow from its verdicts"));
                continue;
            }
            if let Some(err) = rejudge(corpus, c) {
                two.push(format!("{id}: {err}"));
                continue;
            }
        }
        match (c.execution_outcome, c.semantic_status) {
            (ExecutionOutcome::Evaluated, SemanticStatus::ShippedPass) if c.expectation_match => {}
            (ExecutionOutcome::Evaluated, s) => one.push(format!("{id}: {} (match={})", s.key(), c.expectation_match)),
            (e, s) => two.push(format!("{id}: {e:?}/{}", s.key())),
        }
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

/// Re-judge every recorded oracle assertion from the recorded observation.
fn rejudge(corpus: &Corpus, c: &CellRecord) -> Option<String> {
    let Some((oracle, _)) = corpus.oracles.get(&c.family) else {
        return None;
    };
    let obs = c.evidence.get("observation")?;
    for rec in &c.assertions {
        let Some(a) = oracle.assertions.iter().find(|a| a.id == rec.id) else {
            continue; // synthesized (stage-equivalence, exact, sync) checks
        };
        let v = crate::oracle::judge(a, &crate::runner::scoped(obs, &a.at));
        if v != rec.verdict {
            return Some(format!("evidence does not support recorded verdict for {} ({:?} != {:?})", rec.id, rec.verdict, v));
        }
    }
    None
}
