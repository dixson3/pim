//! Shared harness for the plan-008 probe suites. Harness ONLY: scratch
//! directories, the frozen-oracle reader, the RESULT emitter (with the
//! `evidence_hash` defined in `capture/evidence-schema.json`), a case runner,
//! negative-control selection, deterministic label normalisation, journal /
//! projection fingerprints and a counting effect sink.
//!
//! Binding rule (execution brief rule 5): NOTHING here selects, hides,
//! satisfies or classifies a record, and nothing presupposes participation.
//! Candidate models live in their own test files / clearly named modules.
//!
//! Provenance: `probe_tmp` / `scratch` / the catch_unwind case runner are
//! adapted (copied, not edited) from plan-006
//! `docs/plans/plan-006-james-dixson-f3ddb6/probes/src/lib.rs`
//! (sha256 5b8977051c3e29044c004214293a7fff47d0754763a3f99277d6f6b0ce3b7319).
//! Everything else is new for plan-008 Issue 1.2.
//!
//! MIT, James Dixson.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use pim_core::{Journal, Projection, Store};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

// ------------------------------------------------------------- scratch

/// Per-run scratch root: `PIM_PROBE_TMP` (a fresh `mktemp -d` made by
/// `run.sh`). Without it a leaked `tempfile` dir is used, so no store is
/// ever opened inside the checkout.
pub fn probe_tmp() -> PathBuf {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| match std::env::var_os("PIM_PROBE_TMP") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => {
            let d = tempfile::Builder::new()
                .prefix("pim-p8-probe-")
                .tempdir()
                .expect("tempdir");
            let p = d.path().to_path_buf();
            std::mem::forget(d);
            eprintln!("PIM_PROBE_TMP unset; using {}", p.display());
            p
        }
    })
    .clone()
}

/// A fresh, empty directory below [`probe_tmp`] named after `label`.
pub fn scratch(label: &str) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let safe: String = label
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let p = probe_tmp().join(format!("{n:03}-{safe}"));
    std::fs::create_dir_all(&p).expect("create scratch dir");
    p
}

// ------------------------------------------------------- frozen oracle

/// The frozen oracle (`capture/scenarios.json`), compiled in so a probe can
/// copy expectation text verbatim and look up scenario families.
pub const SCENARIOS_JSON: &str = include_str!("../../capture/scenarios.json");

/// Read-only view of the frozen oracle.
pub struct Oracle {
    family: BTreeMap<String, String>,
    expect: BTreeMap<String, String>,
    controls: BTreeMap<String, (String, String)>,
}

impl Oracle {
    /// Parse `capture/scenarios.json` (panics if it is not frozen).
    pub fn load() -> Oracle {
        let v: Value = serde_json::from_str(SCENARIOS_JSON).expect("scenarios.json");
        assert_eq!(v["frozen"], json!(true), "scenarios.json must be frozen");
        let mut family = BTreeMap::new();
        let mut expect = BTreeMap::new();
        for sc in v["scenarios"].as_array().expect("scenarios") {
            let id = sc["id"].as_str().unwrap().to_string();
            family.insert(id.clone(), sc["family"].as_str().unwrap().to_string());
            for o in sc["oracle"].as_array().unwrap() {
                expect.insert(
                    o["id"].as_str().unwrap().to_string(),
                    o["expect"].as_str().unwrap().to_string(),
                );
            }
        }
        let mut controls = BTreeMap::new();
        for nc in v["negative_controls"].as_array().unwrap() {
            controls.insert(
                nc["id"].as_str().unwrap().to_string(),
                (
                    nc["assertion"].as_str().unwrap().to_string(),
                    nc["flipped_expectation"].as_str().unwrap().to_string(),
                ),
            );
        }
        Oracle {
            family,
            expect,
            controls,
        }
    }

    /// Family of scenario `s` (e.g. `S-07` -> `F-03`).
    pub fn family(&self, s: &str) -> &str {
        self.family
            .get(s)
            .unwrap_or_else(|| panic!("unknown scenario {s}"))
    }

    /// Verbatim expectation text of assertion `a` (e.g. `S-07.c`).
    pub fn expect(&self, a: &str) -> &str {
        self.expect
            .get(a)
            .unwrap_or_else(|| panic!("unknown assertion {a}"))
    }

    /// Assertion ids of scenario `s`, sorted.
    pub fn assertions(&self, s: &str) -> Vec<String> {
        let p = format!("{s}.");
        self.expect
            .keys()
            .filter(|k| k.starts_with(&p))
            .cloned()
            .collect()
    }

    /// `(assertion, flipped_expectation)` of negative control `id`.
    pub fn control(&self, id: &str) -> &(String, String) {
        self.controls
            .get(id)
            .unwrap_or_else(|| panic!("unknown negative control {id}"))
    }
}

// --------------------------------------------------- canonical / hashes

/// Canonical JSON: keys sorted at every level, no insignificant whitespace,
/// non-ASCII unescaped. Matches Python
/// `json.dumps(v, sort_keys=True, separators=(',', ':'), ensure_ascii=False)`
/// for the value shapes the probes emit (strings, integers, bools, null,
/// arrays, objects; floats only with short exact decimal forms).
pub fn canonical(v: &Value) -> String {
    fn sort(v: &Value) -> Value {
        match v {
            Value::Object(m) => {
                let sorted: BTreeMap<&String, Value> =
                    m.iter().map(|(k, x)| (k, sort(x))).collect();
                let mut out = Map::new();
                for (k, x) in sorted {
                    out.insert(k.clone(), x);
                }
                Value::Object(out)
            }
            Value::Array(a) => Value::Array(a.iter().map(sort).collect()),
            x => x.clone(),
        }
    }
    // serde_json writes compact output; with `preserve_order` off its Map
    // is a BTreeMap and already sorted, but sorting explicitly keeps this
    // correct if a dependency ever enables `preserve_order`.
    serde_json::to_string(&sort(v)).expect("serialize")
}

/// sha256 hex of `s`.
pub fn sha256_hex(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}

/// `evidence_hash` per `capture/evidence-schema.json`.
pub fn evidence_hash(
    result_id: &str,
    scenario: &str,
    candidate: &str,
    layer: &str,
    expected: &Value,
    observed: &Value,
    verdict: &str,
) -> String {
    sha256_hex(&canonical(&json!({
        "result_id": result_id,
        "scenario": scenario,
        "candidate": candidate,
        "layer": layer,
        "expected": expected,
        "observed": observed,
        "verdict": verdict,
    })))
}

// ------------------------------------------------- negative controls

/// The negative-control id requested for this run
/// (`PIM_PROBE_NEGATIVE_CONTROL=<NC-..>`), if any.
pub fn negative_control() -> Option<String> {
    std::env::var("PIM_PROBE_NEGATIVE_CONTROL")
        .ok()
        .filter(|s| !s.is_empty())
}

// ------------------------------------------------------------ results

/// How a case's verdict is decided.
#[derive(Clone, Debug)]
pub enum Mode {
    /// `pass` iff `observed.value == expected.value`, else `fail`.
    Measure,
    /// A declared capability gap: verdict `unsupported`; the note must name
    /// the limitation kind. If the observation nevertheless equals the
    /// oracle value the declaration is wrong and the verdict is `fail`.
    Unsupported(&'static str),
    /// Not executed here; the string is the reason / citation.
    NotRun(&'static str),
}

/// One check: an oracle assertion, its expectation value and what was
/// observed.
pub struct Check {
    /// Assertion id, e.g. `S-07.c`.
    pub assertion: String,
    /// Case name inside the suite.
    pub case: String,
    /// Suffix distinguishing repeated measurements of one assertion
    /// (e.g. `git`); empty for the primary one.
    pub variant: String,
    /// Declared expectation value (compared with `observed`).
    pub expected: Value,
    /// Observed value (deterministic, logical labels only).
    pub observed: Value,
    /// Extra deterministic observation detail (not compared).
    pub detail: Value,
    /// Verdict rule.
    pub mode: Mode,
    /// Negative controls that target this check: `(control id, flipped
    /// expectation value)`.
    pub controls: Vec<(&'static str, Value)>,
    /// Free-text note.
    pub note: String,
}

impl Check {
    /// A `Measure` check.
    pub fn measure(assertion: &str, case: &str, expected: Value, observed: Value) -> Check {
        Check {
            assertion: assertion.into(),
            case: case.into(),
            variant: String::new(),
            expected,
            observed,
            detail: Value::Null,
            mode: Mode::Measure,
            controls: vec![],
            note: String::new(),
        }
    }
    /// An `Unsupported` check (`kind` e.g. "library-limitation").
    pub fn unsupported(
        assertion: &str,
        case: &str,
        kind: &'static str,
        expected: Value,
        observed: Value,
    ) -> Check {
        Check {
            mode: Mode::Unsupported(kind),
            ..Check::measure(assertion, case, expected, observed)
        }
    }
    /// A `NotRun` check.
    pub fn not_run(assertion: &str, case: &str, reason: &'static str) -> Check {
        Check {
            mode: Mode::NotRun(reason),
            ..Check::measure(assertion, case, Value::Null, Value::Null)
        }
    }
    /// Attach observation detail.
    pub fn detail(mut self, d: Value) -> Check {
        self.detail = d;
        self
    }
    /// Attach a note.
    pub fn note(mut self, n: impl Into<String>) -> Check {
        self.note = n.into();
        self
    }
    /// Set the variant suffix.
    pub fn variant(mut self, v: &str) -> Check {
        self.variant = v.into();
        self
    }
    /// Declare a negative control flipping this check's expectation.
    pub fn control(mut self, id: &'static str, flipped: Value) -> Check {
        self.controls.push((id, flipped));
        self
    }
}

/// A suite: emits `RESULT <json>` lines and tracks unexpected failures.
pub struct Suite {
    name: &'static str,
    prefix: &'static str,
    issue: &'static str,
    candidate: &'static str,
    layer: &'static str,
    command: &'static str,
    oracle: Oracle,
    ids: BTreeSet<String>,
    emitted: usize,
    fails: Vec<String>,
    case_errors: Vec<String>,
    controls_seen: BTreeSet<&'static str>,
}

impl Suite {
    /// A suite. `prefix` builds result ids `R-<prefix>-<S..>-<a>[-variant]`.
    pub fn new(
        name: &'static str,
        prefix: &'static str,
        issue: &'static str,
        candidate: &'static str,
        layer: &'static str,
        command: &'static str,
    ) -> Suite {
        println!("PROBE suite={name} tmp={}", probe_tmp().display());
        if let Some(nc) = negative_control() {
            println!("NEGATIVE-CONTROL {nc}");
        }
        Suite {
            name,
            prefix,
            issue,
            candidate,
            layer,
            command,
            oracle: Oracle::load(),
            ids: BTreeSet::new(),
            emitted: 0,
            fails: vec![],
            case_errors: vec![],
            controls_seen: BTreeSet::new(),
        }
    }

    /// The frozen oracle.
    pub fn oracle(&self) -> &Oracle {
        &self.oracle
    }

    /// Decide the verdict of `c` and print its RESULT line.
    pub fn emit(&mut self, c: Check) {
        let (scenario, letter) = c
            .assertion
            .split_once('.')
            .unwrap_or_else(|| panic!("bad assertion id {}", c.assertion));
        let scenario = scenario.to_string();
        let family = self.oracle.family(&scenario).to_string();
        let oracle_text = self.oracle.expect(&c.assertion).to_string();
        let mut rid = format!("R-{}-{}-{}", self.prefix, scenario.replace('-', ""), letter);
        if !c.variant.is_empty() {
            rid.push('-');
            rid.push_str(&c.variant);
        }
        assert!(self.ids.insert(rid.clone()), "duplicate result id {rid}");

        let mut expected_value = c.expected.clone();
        let mut flipped_by = None;
        let active = negative_control();
        for (id, flipped) in &c.controls {
            let (target, _) = self.oracle.control(id);
            assert_eq!(target, &c.assertion, "{id} does not target {}", c.assertion);
            assert!(
                matches!(c.mode, Mode::Measure),
                "{id}: negative controls may only flip measured checks"
            );
            self.controls_seen.insert(id);
            if active.as_deref() == Some(*id) {
                expected_value = flipped.clone();
                flipped_by = Some(*id);
            }
        }
        let mut note = c.note.clone();
        let verdict = match &c.mode {
            Mode::Measure => {
                if c.observed == expected_value {
                    "pass"
                } else {
                    "fail"
                }
            }
            Mode::Unsupported(kind) => {
                if !note.contains(kind) {
                    note = if note.is_empty() {
                        kind.to_string()
                    } else {
                        format!("{kind}; {note}")
                    };
                }
                if c.observed == expected_value {
                    note.push_str("; DECLARED-UNSUPPORTED-BUT-MATCHES-ORACLE");
                    "fail"
                } else {
                    "unsupported"
                }
            }
            Mode::NotRun(reason) => {
                if note.is_empty() {
                    note = reason.to_string();
                }
                "not-run"
            }
        };
        let mut expected = json!({
            "assertion": c.assertion,
            "oracle": oracle_text,
        });
        let mut observed = json!({});
        if !matches!(c.mode, Mode::NotRun(_)) {
            expected["value"] = expected_value;
            observed["value"] = c.observed.clone();
            if !c.detail.is_null() {
                observed["detail"] = c.detail.clone();
            }
        }
        if let Some(id) = flipped_by {
            expected["negative_control"] = json!(id);
        }
        let hash = evidence_hash(
            &rid,
            &scenario,
            self.candidate,
            self.layer,
            &expected,
            &observed,
            verdict,
        );
        let rec = json!({
            "result_id": rid,
            "suite": self.name,
            "issue": self.issue,
            "scenario": scenario,
            "family": family,
            "candidate": self.candidate,
            "layer": self.layer,
            "command": self.command,
            "case": c.case,
            "expected": expected,
            "observed": observed,
            "verdict": verdict,
            "note": note,
            "evidence_hash": hash,
        });
        println!("RESULT {}", canonical(&rec));
        self.emitted += 1;
        if verdict == "fail" {
            self.fails.push(rid);
        }
    }

    /// Run one case body under `catch_unwind`. A panic is a harness error
    /// (the suite fails); the body emits its own checks.
    ///
    /// Under a negative control only the case(s) of the control's scenario
    /// run (`name == scenario` or `name` starts with `scenario/`); the
    /// runner then requires a `fail` RESULT for that scenario.
    pub fn case(&mut self, name: &str, f: impl FnOnce(&mut Suite)) {
        if let Some(nc) = negative_control() {
            let (assertion, _) = self.oracle.control(&nc).clone();
            let scen = assertion.split_once('.').map(|x| x.0).unwrap_or("");
            if name != scen && !name.starts_with(&format!("{scen}/")) {
                println!("CASE {name} skipped (negative control {nc})");
                return;
            }
        }
        let before = self.emitted;
        let r = catch_unwind(AssertUnwindSafe(|| f(self)));
        match r {
            Ok(()) => println!("CASE {name} ok results={}", self.emitted - before),
            Err(e) => {
                let msg = e
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_else(|| "panic".into());
                println!("CASE {name} ERROR | {msg}");
                self.case_errors.push(name.to_string());
            }
        }
    }

    /// Print totals; panic (test failure) on zero results, harness errors,
    /// any `fail` verdict, or a declared control that no check carried.
    pub fn finish(self, declared_controls: &[&str]) {
        println!(
            "SUITE-SUMMARY suite={} results={} fails={} case_errors={}",
            self.name,
            self.emitted,
            self.fails.len(),
            self.case_errors.len()
        );
        let missing: Vec<&&str> = if negative_control().is_some() {
            vec![]
        } else {
            declared_controls
                .iter()
                .filter(|c| !self.controls_seen.contains(**c))
                .collect()
        };
        assert!(self.emitted > 0, "accidentally empty suite {}", self.name);
        assert!(
            self.case_errors.is_empty(),
            "case errors: {}",
            self.case_errors.join(", ")
        );
        assert!(
            missing.is_empty(),
            "declared controls never attached: {missing:?}"
        );
        assert!(
            self.fails.is_empty(),
            "fail verdicts: {}",
            self.fails.join(", ")
        );
    }
}

// --------------------------------------------------- label normalisation

/// Deterministic logical labels for content-hash ids (nodes, edges, refs,
/// spec hashes). Unknown ids render as `?<first 8 hex>`.
#[derive(Clone, Debug, Default)]
pub struct Labels {
    by_hex: BTreeMap<String, String>,
    by_label: BTreeMap<String, String>,
}

impl Labels {
    /// Empty.
    pub fn new() -> Labels {
        Labels::default()
    }
    /// Record `label` for `hex` (lower-case hex id or hash).
    pub fn add(&mut self, label: &str, hex: &str) {
        let hex = hex.to_ascii_lowercase();
        if let Some(prev) = self.by_label.get(label) {
            assert_eq!(prev, &hex, "label {label} rebound");
        }
        self.by_hex.insert(hex.clone(), label.to_string());
        self.by_label.insert(label.to_string(), hex);
    }
    /// Hex of `label` (panics if unknown).
    pub fn hex(&self, label: &str) -> String {
        self.by_label
            .get(label)
            .unwrap_or_else(|| panic!("unknown label {label}"))
            .clone()
    }
    /// True if `label` is known.
    pub fn has(&self, label: &str) -> bool {
        self.by_label.contains_key(label)
    }
    /// Label of `hex`.
    pub fn name(&self, hex: &str) -> String {
        let h = hex.to_ascii_lowercase();
        self.by_hex
            .get(&h)
            .cloned()
            .unwrap_or_else(|| format!("?{}", &h[..h.len().min(8)]))
    }
    /// Sorted labels of `hexes`.
    pub fn names<I, S>(&self, hexes: I) -> Vec<String>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let set: BTreeSet<String> = hexes.into_iter().map(|h| self.name(h.as_ref())).collect();
        set.into_iter().collect()
    }
}

// ------------------------------------------------------- fingerprints

/// Remove wall-clock keys (`at`, `created_at`, `closed_at`) at any depth.
pub fn strip_time(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut out = Map::new();
            for (k, x) in m {
                if matches!(k.as_str(), "at" | "created_at" | "closed_at") {
                    continue;
                }
                out.insert(k.clone(), strip_time(x));
            }
            Value::Object(out)
        }
        Value::Array(a) => Value::Array(a.iter().map(strip_time).collect()),
        x => x.clone(),
    }
}

/// Journal fingerprint: entry count and sha256 of the canonical normalised
/// entry list (every namespace in sorted order, iotas in replay order, `at`
/// removed).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JournalFp {
    /// Total iotas.
    pub len: usize,
    /// sha256 of the canonical normalised list.
    pub hash: String,
}

/// Fingerprint a journal.
pub fn journal_fp<J: Journal>(j: &J) -> JournalFp {
    let mut all = Vec::new();
    for ns in j.namespaces().expect("namespaces") {
        for i in j.replay(&ns).expect("replay") {
            all.push(strip_time(&serde_json::to_value(&i).expect("iota json")));
        }
    }
    JournalFp {
        len: all.len(),
        hash: sha256_hex(&canonical(&Value::Array(all))),
    }
}

/// sha256 of the canonical projection (every node, id order, wall-clock
/// keys removed).
pub fn projection_fp(p: &Projection) -> String {
    let nodes: Vec<Value> = p
        .nodes()
        .map(|n| strip_time(&serde_json::to_value(n).expect("node json")))
        .collect();
    sha256_hex(&canonical(&Value::Array(nodes)))
}

/// Journal + projection fingerprint of a store.
pub fn store_fp<J: Journal>(s: &Store<J>) -> (JournalFp, String) {
    (journal_fp(s.journal()), projection_fp(s.projection()))
}

// -------------------------------------------------------- effect sink

/// Counting effect sink on the shipped trigger surface (`on_close`,
/// `on_gate_resolved`). Clones share counters. `fail` makes every call
/// return an error AFTER counting (post-commit failure).
#[derive(Clone, Debug, Default)]
pub struct Sink {
    close: Arc<AtomicU64>,
    gate: Arc<AtomicU64>,
    log: Arc<Mutex<Vec<(String, String)>>>,
}

impl Sink {
    /// Register a counting sink on `store`.
    pub fn attach<J: Journal + 'static>(store: &mut Store<J>, fail: bool) -> Sink {
        let s = Sink::default();
        let c = s.close.clone();
        let lc = s.log.clone();
        store.on_close(move |_, ev| {
            c.fetch_add(1, Ordering::SeqCst);
            lc.lock()
                .unwrap()
                .push(("close".into(), ev.ns.as_str().to_string()));
            if fail {
                Err(pim_core::Error::Internal("probe sink failure".into()))
            } else {
                Ok(())
            }
        });
        let g = s.gate.clone();
        let lg = s.log.clone();
        store.on_gate_resolved(move |_, ev| {
            g.fetch_add(1, Ordering::SeqCst);
            lg.lock()
                .unwrap()
                .push(("gate_resolved".into(), ev.ns.as_str().to_string()));
            if fail {
                Err(pim_core::Error::Internal("probe sink failure".into()))
            } else {
                Ok(())
            }
        });
        s
    }
    /// Close calls so far.
    pub fn close(&self) -> u64 {
        self.close.load(Ordering::SeqCst)
    }
    /// GateResolved calls so far.
    pub fn gate(&self) -> u64 {
        self.gate.load(Ordering::SeqCst)
    }
    /// All calls so far.
    pub fn total(&self) -> u64 {
        self.close() + self.gate()
    }
    /// Calls in order as `[{"kind", "ns"}]` (namespace of the event node).
    pub fn events(&self) -> Value {
        Value::Array(
            self.log
                .lock()
                .unwrap()
                .iter()
                .map(|(k, n)| json!({"kind": k, "ns": n}))
                .collect(),
        )
    }
    /// `{"close": n, "gate_resolved": m}`.
    pub fn json(&self) -> Value {
        json!({"close": self.close(), "gate_resolved": self.gate()})
    }
}
