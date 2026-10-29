//! Exact-stream replay (identity mode `exact-stream`).
//!
//! A captured *valid* stream — produced once by valid writers loading the
//! P1, P2 and X1 fixtures into one SQLite store, then frozen and pinned —
//! is decoded strictly (lossless round-trip, every derived id recomputed)
//! and appended unchanged to fresh SQLite and Git journals. Replay must
//! return the identical iotas (stamps, actors, wall-clock `at`, content and
//! birth ids). This is **copied-journal replay**, never SQLite transport
//! sync, and it is confined to valid input: malformed injection lives only
//! in [`crate::defects`].

use std::collections::BTreeMap;
use std::path::Path;

use pim_app::store::{OpenMode, with_store};
use pim_core::ids::ReplicaId;
use pim_core::{Iota, Journal, Store};
use serde_json::{Value, json};

use crate::adapter::{self, Env, Labels, SetupError};
use crate::fixture::Step;
use crate::loader::{Corpus, sha256_hex, strict_json};
use crate::scratch::Scratch;

/// Families captured into the one stream, in load order.
pub const STREAM_FAMILIES: &[&str] = &["P1", "P2", "X1"];

/// Capture a valid stream from real writers (authoring aid; the output is
/// then pinned in the manifest). Writes only to `out_dir`.
pub fn capture(corpus: &Corpus, scratch: &Scratch, out_dir: &Path) -> Result<(), SetupError> {
    let dir = scratch.fresh_dir("capture")?;
    let cwd = scratch.fresh_dir("capture-cwd")?;
    let uri = format!("sqlite:{}", dir.join("capture.db").display());
    let first = &corpus.fixtures.get(STREAM_FAMILIES[0]).ok_or_else(|| SetupError("no P1".into()))?.0;
    let mut ctx = adapter::open_ctx(&uri, first, &cwd, OpenMode::Create)?;
    let env = Env { scratch, backend: "sqlite" };
    let mut all_labels = serde_json::Map::new();
    for fam in STREAM_FAMILIES {
        let (fx, _) = corpus.fixtures.get(*fam).ok_or_else(|| SetupError(format!("no fixture {fam}")))?;
        if fx.replica != first.replica || fx.actor != first.actor {
            return Err(SetupError("stream families must share replica and actor".into()));
        }
        adapter::bind_apps(&mut ctx, fx)?;
        let mut labels = Labels::default();
        for step in &fx.steps {
            if matches!(step, Step::Checkpoint { .. } | Step::SnapshotPoint { .. } | Step::Read { .. }) {
                continue;
            }
            let o = adapter::run_step(&mut ctx, fx, step, &mut labels, &env)?;
            if !o.met {
                return Err(SetupError(format!("capture: step {} did not behave as declared", step.id())));
            }
        }
        all_labels.insert((*fam).to_string(), serde_json::to_value(&labels)?);
    }
    let iotas = with_store!(&ctx.handle.opened, s => adapter::all_iotas(s))?;
    let mut text = String::new();
    for i in &iotas {
        text.push_str(&serde_json::to_string(i)?);
        text.push('\n');
    }
    std::fs::create_dir_all(out_dir)?;
    std::fs::write(out_dir.join("pxx-valid.jsonl"), text)?;
    std::fs::write(
        out_dir.join("pxx-valid.labels.json"),
        serde_json::to_string_pretty(&Value::Object(all_labels))? + "\n",
    )?;
    Ok(())
}

/// Strict lossless decode of one stream line.
pub fn decode_line(line: &str) -> Result<Iota, String> {
    let v: Value = strict_json("stream line", line.as_bytes()).map_err(|e| e.to_string())?;
    let iota: Iota = serde_json::from_value(v.clone()).map_err(|e| format!("decode: {e}"))?;
    let back = serde_json::to_value(&iota).map_err(|e| e.to_string())?;
    if back != v {
        return Err("lossy decode: re-encoding differs (unknown or dropped field)".into());
    }
    if !adapter::derived_ok(&iota) {
        return Err(format!("iota {}@{} does not hash to its own id", iota.lamport, iota.replica));
    }
    Ok(iota)
}

fn replay_into<J: Journal>(mut j: J, iotas: &[Iota]) -> Result<Store<J>, SetupError> {
    adapter::append_grouped(&mut j, iotas)?;
    Ok(Store::open(j, ReplicaId::new("replay"))?)
}

/// Replay the stream into a fresh journal of each backend and observe the
/// projection for `family` on `backend`.
pub fn run(corpus: &Corpus, family: &str, backend: &str, scratch: &Scratch) -> Result<(Value, Labels), SetupError> {
    let stream = corpus
        .streams
        .values()
        .find(|s| s.spec.families.iter().any(|f| f == family))
        .ok_or_else(|| SetupError(format!("no captured stream covers {family}")))?;
    let (fx, _) = corpus.fixtures.get(family).ok_or_else(|| SetupError(format!("no fixture {family}")))?;
    let labels = Labels::from_value(&stream.labels[family])?;

    let mut decode_errors = Vec::new();
    let mut iotas = Vec::new();
    for (n, line) in stream.lines.iter().enumerate() {
        match decode_line(line) {
            Ok(i) => iotas.push(i),
            Err(e) => decode_errors.push(format!("line {}: {e}", n + 1)),
        }
    }
    let dir = scratch.fresh_dir(&format!("replay-{family}-{backend}"))?;
    let sqlite = replay_into(pim_sqlite::SqliteJournal::open(dir.join("r.db"))?, &iotas)?;
    let git = replay_into(pim_git::GitJournal::init_bare(dir.join("r.git"))?, &iotas)?;
    let replayed_sqlite = adapter::all_iotas(&sqlite)?;
    let replayed_git = adapter::all_iotas(&git)?;
    let mut obs = match backend {
        "sqlite" => adapter::observe(&sqlite, fx, &labels)?,
        _ => adapter::observe(&git, fx, &labels)?,
    };
    let primary = if backend == "sqlite" { &replayed_sqlite } else { &replayed_git };
    let mut per_ns: BTreeMap<String, usize> = BTreeMap::new();
    for i in &iotas {
        *per_ns.entry(i.ns.to_string()).or_default() += 1;
    }
    obs["exact"] = json!({
        "stream_lines": stream.lines.len(),
        "decoded": iotas.len(),
        "decode_errors": decode_errors,
        "iotas_identical": primary == &iotas,
        "cross_backend_iotas_identical": replayed_sqlite == replayed_git,
        "cross_backend_projection_identical": sqlite.projection() == git.projection(),
        "stream_sha256": stream.spec.iotas.sha256,
        "replayed_sha256": sha256_hex(serde_json::to_string(primary)?.as_bytes()),
        "per_namespace": per_ns,
    });
    Ok((obs, labels))
}

/// Synthesized exact-identity assertions for a replay cell.
pub fn exact_checks(obs: &Value) -> Vec<(String, String, bool)> {
    let e = &obs["exact"];
    vec![
        (
            "lossless-decode".into(),
            "every captured line decodes losslessly and hashes to its own id".into(),
            e["decode_errors"].as_array().is_some_and(|a| a.is_empty()) && e["decoded"] == e["stream_lines"],
        ),
        (
            "iotas-identical".into(),
            "replay returns the identical iotas: stamps, actors, wall-clock at, content and birth ids".into(),
            e["iotas_identical"] == Value::Bool(true),
        ),
        (
            "cross-backend".into(),
            "SQLite and Git replays agree on iotas and projection".into(),
            e["cross_backend_iotas_identical"] == Value::Bool(true) && e["cross_backend_projection_identical"] == Value::Bool(true),
        ),
    ]
}
