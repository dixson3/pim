//! Required evidence, derived from TRUSTED corpus data only — the manifest
//! cell, its fixture, the admitted pinned stream and the CLI program —
//! never from the report being judged (review round 2, H1).
//!
//! [`check`] answers one question: is this observation complete and
//! internally consistent evidence for this cell? A missing field, a missing
//! fixture step, a contradictory step outcome, a relabelled schedule, an
//! altered trace, a wrong stream digest or a malformed label map makes it
//! **unusable** (certify exit 2). A complete, consistent observation that
//! violates its oracle is NOT an error here: the oracle judges it as
//! measured nonconformance (exit 1).
//!
//! The producer runs the same check, so a harness that records incomplete
//! evidence fails as a setup error instead of passing.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::fixture::{CellSpec, Fixture, Step};
use crate::loader::{Corpus, sha256_hex};

type R = Result<(), String>;

fn err<T>(spec: &CellSpec, m: impl std::fmt::Display) -> Result<T, String> {
    Err(format!("{}: unusable evidence: {m}", spec.id))
}

fn get<'a>(spec: &CellSpec, o: &'a Value, k: &str) -> Result<&'a Value, String> {
    match o.get(k) {
        Some(v) => Ok(v),
        None => err(spec, format!("missing {k}")),
    }
}

fn typed<'a>(spec: &CellSpec, o: &'a Value, k: &str, want: &str) -> Result<&'a Value, String> {
    let v = get(spec, o, k)?;
    let got = crate::surface::type_name(Some(v));
    if got == want {
        Ok(v)
    } else {
        err(spec, format!("{k} must be {want}, is {got}"))
    }
}

fn is_hex64(v: &Value) -> bool {
    v.as_str()
        .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn keyset(o: &Value) -> BTreeSet<String> {
    o.as_object()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default()
}

/// Labels a fixture's load steps declare (only steps expected to succeed
/// can create anything).
pub fn declared_labels(fx: &Fixture) -> [BTreeSet<String>; 3] {
    let mut out = [BTreeSet::new(), BTreeSet::new(), BTreeSet::new()];
    for s in &fx.steps {
        if let Some(c) = s.common()
            && c.expect.error.is_none()
        {
            for (i, l) in [&c.label, &c.edge_label, &c.ref_label]
                .into_iter()
                .enumerate()
            {
                if let Some(l) = l {
                    out[i].insert(l.clone());
                }
            }
        }
    }
    out
}

/// The label map must exist with exactly the declared labels, each a
/// 64-hex id.
fn label_map(spec: &CellSpec, obs: &Value, want: &[BTreeSet<String>; 3]) -> R {
    let lm = typed(spec, obs, "label_map", "object")?;
    if keyset(lm)
        != ["edges", "nodes", "refs"]
            .iter()
            .map(|s| s.to_string())
            .collect()
    {
        return err(spec, "label_map must have exactly nodes/edges/refs");
    }
    for (i, k) in ["nodes", "edges", "refs"].iter().enumerate() {
        let m = typed(spec, lm, k, "object")?;
        if keyset(m) != want[i] {
            return err(
                spec,
                format!("label_map.{k} {:?} != declared {:?}", keyset(m), want[i]),
            );
        }
        if !m.as_object().unwrap().values().all(is_hex64) {
            return err(spec, format!("label_map.{k} holds a non-id value"));
        }
    }
    Ok(())
}

/// One recorded step outcome must be type-correct, consistent with itself,
/// and its `expectation_met` must equal the recomputation from the
/// declared expectation.
fn step_outcome(spec: &CellSpec, id: &str, v: &Value, declared: &Option<String>) -> R {
    let ok = typed(spec, v, "ok", "boolean")
        .map_err(|e| format!("{e} (step {id})"))?
        .as_bool()
        .unwrap();
    let error = get(spec, v, "error")?;
    let delta =
        typed(spec, v, "journal_delta", "number").map_err(|e| format!("{e} (step {id})"))?;
    let met = typed(spec, v, "expectation_met", "boolean")?
        .as_bool()
        .unwrap();
    let error = match error {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        _ => return err(spec, format!("step {id}: error must be a code or null")),
    };
    if ok != error.is_none() {
        return err(
            spec,
            format!("step {id}: ok={ok} contradicts error={error:?}"),
        );
    }
    if v.get("expected_error") != Some(&declared.clone().map_or(Value::Null, Value::String)) {
        return err(
            spec,
            format!("step {id}: recorded expectation differs from the fixture"),
        );
    }
    let recomputed = &error == declared && (error.is_none() || delta.as_u64() == Some(0));
    if met != recomputed {
        return err(
            spec,
            format!(
                "step {id}: expectation_met={met} contradicts its outcome (recomputed {recomputed})"
            ),
        );
    }
    Ok(())
}

fn logical_common(spec: &CellSpec, fx: &Fixture, obs: &Value) -> R {
    let nodes = typed(spec, obs, "nodes", "object")?;
    let want = declared_labels(fx);
    if keyset(nodes) != want[0] {
        return err(
            spec,
            "observed node set differs from the fixture's declared labels",
        );
    }
    typed(spec, obs, "unlabeled_nodes", "number")?;
    typed(spec, obs, "journal", "object")?;
    typed(spec, obs, "readiness", "object")?;
    let b = typed(spec, obs, "bindings", "object")?;
    let ns: BTreeSet<String> = fx.namespaces.iter().map(|n| n.name.clone()).collect();
    if keyset(b) != ns {
        return err(spec, "bindings do not cover exactly the fixture namespaces");
    }
    label_map(spec, obs, &want)?;
    let lm = &obs["label_map"]["nodes"];
    for (l, n) in nodes.as_object().unwrap() {
        if !n.is_null() && n.get("id") != lm.get(l) {
            return err(
                spec,
                format!("node {l} id differs from its label map entry"),
            );
        }
    }
    Ok(())
}

fn queries(spec: &CellSpec, fx: &Fixture, obs: &Value) -> R {
    let q = typed(spec, obs, "queries", "object")?;
    let want: BTreeSet<String> = fx.queries.iter().map(|q| q.name().to_string()).collect();
    if keyset(q) != want {
        return err(
            spec,
            "query results do not cover exactly the fixture queries",
        );
    }
    for (k, v) in q.as_object().unwrap() {
        get(spec, v, "result").map_err(|e| format!("{e} (query {k})"))?;
        typed(spec, v, "journal_delta", "number")?;
    }
    Ok(())
}

fn live(spec: &CellSpec, fx: &Fixture, obs: &Value) -> R {
    let scopes = typed(spec, obs, "scopes", "object")?;
    let want: BTreeSet<String> = fx.steps.iter().map(|s| s.id().to_string()).collect();
    if keyset(scopes) != want {
        return err(
            spec,
            format!("step scopes {:?} != fixture steps {want:?}", keyset(scopes)),
        );
    }
    for s in &fx.steps {
        let v = &scopes[s.id()];
        match s {
            Step::Checkpoint { .. } => {
                typed(spec, v, "nodes", "object")?;
            }
            Step::SnapshotPoint { .. } => {
                typed(spec, v, "snapshots_written", "number")?;
            }
            _ => step_outcome(spec, s.id(), v, &s.common().unwrap().expect.error)?,
        }
    }
    queries(spec, fx, obs)
}

fn reopen(spec: &CellSpec, fx: &Fixture, obs: &Value) -> R {
    let e = typed(spec, obs, "effective_binding", "object")?;
    let ns: BTreeSet<String> = fx.namespaces.iter().map(|n| n.name.clone()).collect();
    if keyset(e) != ns {
        return err(
            spec,
            "effective bindings do not cover exactly the fixture namespaces",
        );
    }
    queries(spec, fx, obs)?;
    let mut want: BTreeSet<String> = fx
        .reopen_probes
        .iter()
        .map(|p| p.id().to_string())
        .collect();
    want.insert("after_probes".into());
    let scopes = if fx.reopen_probes.is_empty() {
        obs.get("scopes")
            .cloned()
            .unwrap_or(Value::Object(Default::default()))
    } else {
        typed(spec, obs, "scopes", "object")?.clone()
    };
    if keyset(&scopes) != want {
        return err(
            spec,
            format!(
                "reopen scopes {:?} != probes + after_probes",
                keyset(&scopes)
            ),
        );
    }
    for p in &fx.reopen_probes {
        step_outcome(
            spec,
            p.id(),
            &scopes[p.id()],
            &p.common().unwrap().expect.error,
        )?;
    }
    typed(spec, &scopes["after_probes"], "journal", "object")?;
    Ok(())
}

fn storage(spec: &CellSpec, obs: &Value) -> R {
    let st = typed(spec, obs, "storage", "object")?;
    typed(spec, st, "snapshot_refs", "object")?;
    Ok(())
}

/// Canonical operation trace of each finite schedule.
pub fn schedule_trace(s: &str) -> Option<Vec<(&'static str, &'static str)>> {
    Some(match s {
        "a-then-b" => vec![("sync", "a"), ("sync", "b"), ("sync", "a")],
        "b-then-a" => vec![("sync", "b"), ("sync", "a"), ("sync", "b")],
        "duplicate-exchange" => vec![
            ("sync", "a"),
            ("sync", "b"),
            ("sync", "a"),
            ("sync", "a"),
            ("sync", "b"),
            ("sync", "a"),
            ("sync", "b"),
        ],
        "rejected-push-retry" => vec![
            ("sync", "a"),
            ("push-without-pull", "b"),
            ("sync", "b"),
            ("sync", "a"),
        ],
        _ => return None,
    })
}

fn sync(spec: &CellSpec, sched: &str, obs: &Value) -> R {
    let s = typed(spec, obs, "sync", "object")?;
    if s.get("schedule").and_then(Value::as_str) != Some(sched) {
        return err(
            spec,
            format!(
                "recorded schedule {:?} is not the cell's schedule {sched}",
                s.get("schedule")
            ),
        );
    }
    let trace = schedule_trace(sched).ok_or_else(|| format!("{}: unknown schedule", spec.id))?;
    let ops = typed(spec, s, "operations", "array")?.as_array().unwrap();
    let got: Vec<(Option<&str>, Option<&str>)> = ops
        .iter()
        .map(|o| (o["op"].as_str(), o["replica"].as_str()))
        .collect();
    let want: Vec<(Option<&str>, Option<&str>)> =
        trace.iter().map(|(o, r)| (Some(*o), Some(*r))).collect();
    if got != want {
        return err(
            spec,
            format!("operation trace {got:?} != canonical {sched} trace"),
        );
    }
    for o in ops {
        match o["op"].as_str() {
            Some("sync") => {
                let out = typed(spec, o, "outcome", "object")?;
                typed(spec, out, "attempts", "number")?;
                typed(spec, out, "namespaces", "array")?;
            }
            _ => {
                let rj = typed(spec, o, "rejected", "boolean")?;
                if s.get("rejected_push") != Some(rj) {
                    return err(
                        spec,
                        "rejected_push contradicts the recorded push operation",
                    );
                }
            }
        }
    }
    if sched != "rejected-push-retry" && s.get("rejected_push") != Some(&Value::Null) {
        return err(
            spec,
            "rejected_push recorded for a schedule without a push-without-pull",
        );
    }
    for k in [
        "converged_projection",
        "same_wal_everywhere",
        "event_ids_unique",
    ] {
        typed(spec, s, k, "boolean")?;
    }
    typed(spec, s, "sched_markers", "number")?;
    typed(spec, s, "event_ids_per_namespace", "object")?;
    if s.get("hermetic_git_config") != Some(&Value::Bool(true)) {
        return err(spec, "sync ran without hermetic Git config (review H2)");
    }
    Ok(())
}

fn exact(spec: &CellSpec, corpus: &Corpus, obs: &Value) -> R {
    let stream = corpus
        .streams
        .values()
        .find(|s| s.spec.families.iter().any(|f| f == &spec.family))
        .ok_or_else(|| format!("{}: no admitted stream covers this family", spec.id))?;
    let e = typed(spec, obs, "exact", "object")?;
    if e.get("stream_sha256").and_then(Value::as_str) != Some(stream.spec.iotas.sha256.as_str()) {
        return err(spec, "stream digest is not the pinned stream");
    }
    if e.get("admitted_iotas").and_then(Value::as_u64) != Some(stream.iotas.len() as u64) {
        return err(spec, "admitted count is not the pinned stream's");
    }
    let canonical = sha256_hex(
        serde_json::to_string(&stream.iotas)
            .map_err(|x| x.to_string())?
            .as_bytes(),
    );
    let identical = typed(spec, e, "iotas_identical", "boolean")?
        .as_bool()
        .unwrap();
    let rs = get(spec, e, "replayed_sha256")?;
    if !is_hex64(rs) || (rs.as_str() == Some(canonical.as_str())) != identical {
        return err(spec, "replayed digest contradicts iotas_identical");
    }
    let mut per: BTreeMap<String, u64> = BTreeMap::new();
    for i in &stream.iotas {
        *per.entry(i.ns.to_string()).or_default() += 1;
    }
    if e.get("per_namespace") != Some(&serde_json::to_value(&per).map_err(|x| x.to_string())?) {
        return err(spec, "per-namespace counts are not the pinned stream's");
    }
    for k in [
        "cross_backend_iotas_identical",
        "cross_backend_projection_identical",
    ] {
        typed(spec, e, k, "boolean")?;
    }
    let want = stream
        .labels
        .get(&spec.family)
        .ok_or_else(|| format!("{}: stream has no labels", spec.id))?;
    if obs.get("label_map") != Some(&serde_json::to_value(want).map_err(|x| x.to_string())?) {
        return err(spec, "label map is not the pinned stream's labels");
    }
    Ok(())
}

fn defect(spec: &CellSpec, obs: &Value) -> R {
    let owner = format!("#{}", spec.family.trim_start_matches('D'));
    if obs.get("owner").and_then(Value::as_str) != Some(owner.as_str()) {
        return err(spec, "owner differs from the defect family");
    }
    if !obs
        .get("provenance")
        .and_then(Value::as_str)
        .is_some_and(|p| p.starts_with("hand-injected"))
    {
        return err(spec, "injected-input provenance missing");
    }
    match spec.family.as_str() {
        "D17" => {
            typed(spec, obs, "refused", "boolean")?;
            let pre = typed(spec, get(spec, obs, "pre")?, "files", "object")?;
            let post = typed(spec, get(spec, obs, "post")?, "files", "object")?;
            if typed(spec, obs, "target_unchanged", "boolean")? != &Value::Bool(pre == post) {
                return err(
                    spec,
                    "target_unchanged contradicts the pre/post file digests",
                );
            }
        }
        "D18" => {
            let refused = typed(spec, obs, "refused", "boolean")?.as_bool().unwrap();
            let pre = typed(spec, get(spec, obs, "pre")?, "files", "object")?;
            let post = typed(spec, get(spec, obs, "post")?, "files", "object")?;
            if typed(spec, obs, "target_unchanged", "boolean")? != &Value::Bool(pre == post) {
                return err(
                    spec,
                    "target_unchanged contradicts the pre/post file digests",
                );
            }
            let rb = typed(spec, obs, "rows_before", "number")?;
            let ra = typed(spec, obs, "rows_after", "number")?;
            if typed(spec, obs, "rows_preserved", "boolean")? != &Value::Bool(rb == ra) {
                return err(spec, "rows_preserved contradicts the row counts");
            }
            let va = typed(spec, obs, "version_rows_after", "number")?;
            if typed(spec, obs, "version_row_absent_after", "boolean")?
                != &Value::Bool(va.as_i64() == Some(0))
            {
                return err(
                    spec,
                    "version_row_absent_after contradicts the version row count",
                );
            }
            // An unchanged file cannot have gained a version row.
            if pre == post && va.as_i64() != Some(0) {
                return err(spec, "version row present although the file is unchanged");
            }
            if refused != !get(spec, obs, "error_code")?.is_null() {
                return err(spec, "refusal contradicts the error code");
            }
        }
        "D21" => {
            let refused = typed(spec, obs, "refused", "boolean")?.as_bool().unwrap();
            let st = get(spec, obs, "stored_target")?;
            if !is_hex64(st) {
                return err(spec, "stored_target is not an id");
            }
            let derived = get(spec, obs, "derived_after_decode")?;
            if refused != derived.is_null() {
                return err(spec, "refusal contradicts the decoded identity");
            }
            if typed(spec, obs, "identity_preserved", "boolean")? != &Value::Bool(derived == st) {
                return err(spec, "identity_preserved contradicts the ids");
            }
            // plan-013: refusal phase and protected bytes.
            match get(spec, obs, "refusal_phase")? {
                Value::Null if !refused => {}
                Value::String(p) if refused && matches!(p.as_str(), "open" | "replay") => {}
                _ => return err(spec, "refusal_phase contradicts the refusal"),
            }
            if refused != !get(spec, obs, "error_code")?.is_null() {
                return err(spec, "refusal contradicts the error code");
            }
            let pre = typed(spec, get(spec, obs, "pre")?, "files", "object")?;
            let post = typed(spec, get(spec, obs, "post")?, "files", "object")?;
            if typed(spec, obs, "protected_unchanged", "boolean")? != &Value::Bool(pre == post) {
                return err(
                    spec,
                    "protected_unchanged contradicts the pre/post file digests",
                );
            }
        }
        "D22" => {
            typed(spec, obs, "wal_intact", "boolean")?;
            let ok = typed(spec, obs, "replay_ok", "boolean")?.as_bool().unwrap();
            let eq = typed(spec, obs, "replay_equals_full_wal", "boolean")?
                .as_bool()
                .unwrap();
            if eq && !ok {
                return err(spec, "replay_equals_full_wal claimed for a failed replay");
            }
        }
        f => return err(spec, format!("no evidence rules for {f}")),
    }
    Ok(())
}

fn cli(spec: &CellSpec, obs: &Value) -> R {
    let shape = crate::surface::cli_shape(&spec.family)
        .ok_or_else(|| format!("{}: no CLI program", spec.id))?;
    if obs.get("app").and_then(Value::as_str) != Some(shape.app)
        || obs.get("store_backend").and_then(Value::as_str) != Some(spec.backend.as_str())
    {
        return err(spec, "app/backend differ from the cell's program");
    }
    let check_env = |scope: &str, names: &[&str]| -> R {
        let m = typed(spec, obs, scope, "object")?;
        let want: BTreeSet<String> = names.iter().map(|s| s.to_string()).collect();
        if keyset(m) != want {
            return err(
                spec,
                format!("{scope} invocations {:?} != program {want:?}", keyset(m)),
            );
        }
        for (k, e) in m.as_object().unwrap() {
            for (f, t) in [
                ("exit", "number"),
                ("data_keys", "array"),
                ("data_types", "object"),
                ("data_type", "string"),
                ("node_id_type", "string"),
            ] {
                typed(spec, e, f, t).map_err(|x| format!("{x} ({scope}.{k})"))?;
            }
            for f in [
                "ok",
                "schema_version",
                "error_code",
                "data_app",
                "node_keys",
            ] {
                get(spec, e, f).map_err(|x| format!("{x} ({scope}.{k})"))?;
            }
            // Per-element payload verdicts (round 3, H4) must exist for every
            // schema'd member present, and a normalized (non-null) reopen
            // value implies its payload was valid.
            typed(spec, e, "payload_valid", "object").map_err(|x| format!("{x} ({scope}.{k})"))?;
            typed(spec, e, "payload_errors", "object").map_err(|x| format!("{x} ({scope}.{k})"))?;
            let present: BTreeSet<String> = e["data_keys"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .filter(|k| matches!(*k, "node" | "ready" | "nodes" | "edges" | "namespaces"))
                .map(str::to_string)
                .collect();
            if keyset(&e["payload_valid"]) != present {
                return err(
                    spec,
                    format!("{scope}.{k}: payload verdicts do not cover the schema'd members"),
                );
            }
            for (pk, pv) in e["payload_valid"].as_object().unwrap() {
                if pv.as_bool() != Some(e["payload_errors"].get(pk).is_none()) {
                    return err(
                        spec,
                        format!("{scope}.{k}: payload verdict for {pk} contradicts its errors"),
                    );
                }
            }
            if scope == "reopen"
                && !e.get("value").is_none_or(Value::is_null)
                && e["payload_valid"]
                    .as_object()
                    .unwrap()
                    .values()
                    .any(|v| v == &Value::Bool(false))
            {
                return err(
                    spec,
                    format!("{scope}.{k}: a normalized value was derived from an invalid payload"),
                );
            }
            // Recorded types must be consistent with the recorded keys.
            if keyset(&e["data_types"])
                != e["data_keys"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            {
                return err(
                    spec,
                    format!("{scope}.{k}: data_types contradict data_keys"),
                );
            }
        }
        Ok(())
    };
    check_env("load", &shape.load)?;
    check_env("reopen", &shape.reopen)?;
    let want = [
        shape.nodes.iter().map(|s| s.to_string()).collect(),
        shape.edges.iter().map(|s| s.to_string()).collect(),
        shape.refs.iter().map(|s| s.to_string()).collect(),
    ];
    label_map(spec, obs, &want)?;
    typed(spec, obs, "processes", "number")?;
    Ok(())
}

fn facade(spec: &CellSpec, obs: &Value) -> R {
    typed(spec, obs, "exit", "number")?;
    typed(spec, obs, "failed_total", "number")?;
    typed(spec, obs, "tests", "object")?;
    typed(spec, obs, "targets", "object")?;
    if !is_hex64(get(spec, obs, "receipt_sha256")?) {
        return err(spec, "receipt digest missing");
    }
    Ok(())
}

/// Is `obs` complete, consistent evidence for `spec`?
pub fn check(corpus: &Corpus, spec: &CellSpec, obs: &Value) -> R {
    if !obs.is_object() {
        return err(spec, "observation is not an object");
    }
    let fx = corpus.fixtures.get(&spec.family).map(|(f, _)| f);
    match (spec.surface.as_str(), spec.stage.as_str()) {
        ("cli", _) => cli(spec, obs),
        ("rust-facade", _) => facade(spec, obs),
        ("library", "admission" | "decode" | "recovery") => defect(spec, obs),
        ("library", "replay-exact") => {
            let fx = fx.ok_or_else(|| format!("{}: no fixture", spec.id))?;
            let nodes = typed(spec, obs, "nodes", "object")?;
            if keyset(nodes) != declared_labels(fx)[0] {
                return err(spec, "observed node set differs from the declared labels");
            }
            typed(spec, obs, "journal", "object")?;
            typed(spec, obs, "readiness", "object")?;
            typed(spec, obs, "bindings", "object")?;
            exact(spec, corpus, obs)
        }
        ("library", st) if st.starts_with("sync:") => {
            let fx = fx.ok_or_else(|| format!("{}: no fixture", spec.id))?;
            logical_common(spec, fx, obs)?;
            sync(spec, st.trim_start_matches("sync:"), obs)
        }
        ("library", st) => {
            let fx = fx.ok_or_else(|| format!("{}: no fixture", spec.id))?;
            logical_common(spec, fx, obs)?;
            match st {
                "live" => live(spec, fx, obs),
                "reopen" => reopen(spec, fx, obs),
                "rebuild" if spec.backend == "git" => storage(spec, obs),
                "full-wal" => storage(spec, obs),
                _ => Ok(()),
            }
        }
        (s, _) => err(spec, format!("no evidence rules for surface {s}")),
    }
}
