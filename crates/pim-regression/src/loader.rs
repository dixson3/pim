//! Corpus admission: decode and validate the complete manifest, fixtures,
//! oracles and streams **before** any store side effect.
//!
//! Admission is pure. It reads files under the corpus root only, refuses
//! absolute paths, `..`, and symlinks (P1.6), verifies every pinned digest,
//! and checks every internal reference. Nothing here creates a store.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Component, Path, PathBuf};

use serde::de::DeserializeOwned;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::fixture::*;

/// Why a corpus was refused. Always raised before any store exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmissionError {
    pub kind: &'static str,
    pub message: String,
}

impl fmt::Display for AdmissionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.kind, self.message)
    }
}

impl std::error::Error for AdmissionError {}

fn refuse(kind: &'static str, message: impl Into<String>) -> AdmissionError {
    AdmissionError {
        kind,
        message: message.into(),
    }
}

/// Lowercase hex SHA-256.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Shipped app names a fixture may bind (bytes come from `pim_app::init`).
pub const SHIPPED_APPS: &[&str] = &["issue", "guidance", "provenance"];

/// Every stage name a cell may use (`sync:` schedules listed separately).
pub const STAGES: &[&str] = &[
    "live",
    "reopen",
    "rebuild",
    "full-wal",
    "replay-exact",
    "admission",
    "decode",
    "recovery",
    "record",
    "suite",
];
pub const SCHEDULES: &[&str] = &[
    "a-then-b",
    "b-then-a",
    "duplicate-exchange",
    "rejected-push-retry",
];
pub const BACKENDS: &[&str] = &["sqlite", "git", "none"];
pub const SURFACES: &[&str] = &[
    "library",
    "cli",
    "rust-facade",
    "node-runtime",
    "python-runtime",
];

/// Generic verbs the adapter maps (same mapping as the binding facade).
pub const SUPPORTED_VERBS: &[&str] = &[
    "node_create",
    "node_show",
    "node_update",
    "node_close",
    "node_reopen",
    "node_rm",
    "node_list",
    "edge_add",
    "edge_rm",
    "edge_list",
    "label_add",
    "comment",
    "ref_add",
];

/// A validated corpus.
#[derive(Clone, Debug)]
pub struct Corpus {
    pub root: PathBuf,
    pub manifest: Manifest,
    pub manifest_sha256: String,
    pub fixtures: BTreeMap<String, (Fixture, String)>,
    pub oracles: BTreeMap<String, (Oracle, String)>,
    pub streams: BTreeMap<String, LoadedStream>,
    /// Digest over the manifest and every pinned file (sorted by path).
    pub corpus_digest: String,
}

/// A captured stream, fully validated at admission (review H3): every line
/// decoded losslessly and hashed to its own ids, labels checked against the
/// ids the stream actually creates. Replay never sees a partial survivor.
#[derive(Clone, Debug)]
pub struct LoadedStream {
    pub spec: StreamRef,
    pub iotas: Vec<pim_core::Iota>,
    /// family -> label map, validated.
    pub labels: BTreeMap<String, crate::adapter::Labels>,
}

/// Strict lossless decode of one captured line: no duplicate keys, typed
/// decode, byte-for-byte-equivalent re-encoding (no unknown or dropped
/// field) and every derived id recomputed.
pub fn decode_stream_line(line: &str) -> Result<pim_core::Iota, String> {
    let v: Value = strict_json("stream line", line.as_bytes()).map_err(|e| e.message)?;
    let iota: pim_core::Iota =
        serde_json::from_value(v.clone()).map_err(|e| format!("decode: {e}"))?;
    let back = serde_json::to_value(&iota).map_err(|e| e.to_string())?;
    if back != v {
        return Err("lossy decode: re-encoding differs (unknown or dropped field)".into());
    }
    if !crate::adapter::derived_ok(&iota) {
        return Err(format!(
            "iota {}@{} does not hash to its own id",
            iota.lamport, iota.replica
        ));
    }
    Ok(iota)
}

fn validate_stream(
    s: &StreamRef,
    text: &str,
    labels: &Value,
) -> Result<LoadedStream, AdmissionError> {
    let mut iotas = Vec::new();
    let (mut nodes, mut edges, mut refs) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    let mut stamps = BTreeSet::new();
    for (n, line) in text.lines().enumerate() {
        let i = decode_stream_line(line)
            .map_err(|e| refuse("malformed", format!("stream {} line {}: {e}", s.id, n + 1)))?;
        if !stamps.insert((i.ns.to_string(), i.lamport, i.replica.to_string())) {
            return Err(refuse(
                "duplicate",
                format!(
                    "stream {} line {}: duplicate (ns, lamport, replica)",
                    s.id,
                    n + 1
                ),
            ));
        }
        match &i.op {
            pim_core::Op::Create { .. } => {
                nodes.insert(i.target.to_hex());
            }
            pim_core::Op::EdgeAdd(e) => {
                edges.insert(e.id.to_hex());
            }
            pim_core::Op::RefAdd(r) => {
                refs.insert(r.id.to_hex());
            }
            _ => {}
        }
        iotas.push(i);
    }
    if iotas.is_empty() {
        return Err(refuse("malformed", format!("stream {} is empty", s.id)));
    }
    let obj = labels.as_object().ok_or_else(|| {
        refuse(
            "malformed",
            format!("stream {} labels must be an object", s.id),
        )
    })?;
    let fams: BTreeSet<&String> = s.families.iter().collect();
    let keys: BTreeSet<&String> = obj.keys().collect();
    if fams != keys {
        return Err(refuse(
            "malformed",
            format!(
                "stream {} labels cover {keys:?}, families are {fams:?}",
                s.id
            ),
        ));
    }
    let mut out = BTreeMap::new();
    for (fam, v) in obj {
        let m = v
            .as_object()
            .ok_or_else(|| refuse("malformed", format!("stream {} labels.{fam}", s.id)))?;
        for k in m.keys() {
            if !["nodes", "edges", "refs"].contains(&k.as_str()) {
                return Err(refuse(
                    "malformed",
                    format!("stream {} labels.{fam}: unknown key {k:?}", s.id),
                ));
            }
        }
        let l = crate::adapter::Labels::from_value(v).map_err(|e| {
            refuse(
                "malformed",
                format!("stream {} labels.{fam}: {}", s.id, e.0),
            )
        })?;
        let mut seen = BTreeSet::new();
        for (kind, map, ids) in [
            ("node", &l.nodes, &nodes),
            ("edge", &l.edges, &edges),
            ("ref", &l.refs, &refs),
        ] {
            for (label, hex) in map {
                if !ids.contains(hex) {
                    return Err(refuse(
                        "dangling",
                        format!(
                            "stream {} {fam}: {kind} label {label} -> {hex} is not created by the stream",
                            s.id
                        ),
                    ));
                }
                if !seen.insert(label.clone()) {
                    return Err(refuse(
                        "duplicate",
                        format!("stream {} {fam}: label {label}", s.id),
                    ));
                }
            }
        }
        out.insert(fam.clone(), l);
    }
    Ok(LoadedStream {
        spec: s.clone(),
        iotas,
        labels: out,
    })
}

/// Resolve `rel` under `root`, refusing escapes and symlinks.
pub fn confined(root: &Path, rel: &str) -> Result<PathBuf, AdmissionError> {
    let p = Path::new(rel);
    if rel.is_empty() || p.is_absolute() {
        return Err(refuse(
            "unsafe_path",
            format!("path {rel:?} must be relative"),
        ));
    }
    let mut out = root.to_path_buf();
    for c in p.components() {
        match c {
            Component::Normal(seg) => {
                out.push(seg);
                let meta = std::fs::symlink_metadata(&out)
                    .map_err(|e| refuse("missing_file", format!("{}: {e}", out.display())))?;
                if meta.file_type().is_symlink() {
                    return Err(refuse(
                        "unsafe_path",
                        format!("path {rel:?} traverses a symlink at {}", out.display()),
                    ));
                }
            }
            Component::CurDir => {}
            _ => {
                return Err(refuse(
                    "unsafe_path",
                    format!("path {rel:?} escapes the corpus root"),
                ));
            }
        }
    }
    Ok(out)
}

fn read_pinned(
    root: &Path,
    f: &FileRef,
    digests: &mut Vec<(String, String)>,
) -> Result<Vec<u8>, AdmissionError> {
    let path = confined(root, &f.path)?;
    let bytes =
        std::fs::read(&path).map_err(|e| refuse("missing_file", format!("{}: {e}", f.path)))?;
    let got = sha256_hex(&bytes);
    if got != f.sha256 {
        return Err(refuse(
            "digest_mismatch",
            format!(
                "{}: pinned {} but file is {got} (oracle/fixture changes need re-review and a re-pin)",
                f.path, f.sha256
            ),
        ));
    }
    digests.push((f.path.clone(), got));
    Ok(bytes)
}

/// Strict JSON decode: no duplicate keys, then typed decode with
/// `deny_unknown_fields` on every struct.
pub fn strict_json<T: DeserializeOwned>(what: &str, bytes: &[u8]) -> Result<T, AdmissionError> {
    let text =
        std::str::from_utf8(bytes).map_err(|e| refuse("malformed", format!("{what}: {e}")))?;
    reject_duplicate_keys(what, text)?;
    serde_json::from_str(text).map_err(|e| refuse("malformed", format!("{what}: {e}")))
}

/// serde_json keeps the last duplicate key silently; refuse instead.
fn reject_duplicate_keys(what: &str, text: &str) -> Result<(), AdmissionError> {
    struct Dedup;
    impl<'de> serde::de::Visitor<'de> for Dedup {
        type Value = ();
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("json")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(self, mut m: A) -> Result<(), A::Error> {
            let mut seen = BTreeSet::new();
            while let Some(k) = m.next_key::<String>()? {
                if !seen.insert(k.clone()) {
                    return Err(serde::de::Error::custom(format!("duplicate key {k:?}")));
                }
                m.next_value_seed(DedupSeed)?;
            }
            Ok(())
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut s: A) -> Result<(), A::Error> {
            while s.next_element_seed(DedupSeed)?.is_some() {}
            Ok(())
        }
        fn visit_bool<E>(self, _: bool) -> Result<(), E> {
            Ok(())
        }
        fn visit_i64<E>(self, _: i64) -> Result<(), E> {
            Ok(())
        }
        fn visit_u64<E>(self, _: u64) -> Result<(), E> {
            Ok(())
        }
        fn visit_f64<E>(self, _: f64) -> Result<(), E> {
            Ok(())
        }
        fn visit_str<E>(self, _: &str) -> Result<(), E> {
            Ok(())
        }
        fn visit_unit<E>(self) -> Result<(), E> {
            Ok(())
        }
    }
    struct DedupSeed;
    impl<'de> serde::de::DeserializeSeed<'de> for DedupSeed {
        type Value = ();
        fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
            d.deserialize_any(Dedup)
        }
    }
    let mut de = serde_json::Deserializer::from_str(text);
    serde::de::DeserializeSeed::deserialize(DedupSeed, &mut de)
        .and_then(|()| de.end())
        .map_err(|e| refuse("malformed", format!("{what}: {e}")))
}

impl Corpus {
    /// Admit the corpus at `root` (the directory holding `manifest.json`).
    pub fn load(root: &Path) -> Result<Corpus, AdmissionError> {
        let root = root
            .canonicalize()
            .map_err(|e| refuse("missing_file", format!("{}: {e}", root.display())))?;
        let mpath = confined(&root, "manifest.json")?;
        let mbytes = std::fs::read(&mpath).map_err(|e| refuse("missing_file", e.to_string()))?;
        let manifest: Manifest = strict_json("manifest.json", &mbytes)?;
        if manifest.schema != MANIFEST_SCHEMA {
            return Err(refuse(
                "unknown_version",
                format!("manifest schema {:?}", manifest.schema),
            ));
        }
        let mut digests = Vec::new();
        read_pinned(&root, &manifest.source_index, &mut digests)?;

        let mut fixtures = BTreeMap::new();
        let mut oracles = BTreeMap::new();
        let mut family_ids = BTreeSet::new();
        for fam in &manifest.families {
            if !family_ids.insert(fam.id.clone()) {
                return Err(refuse("duplicate", format!("family {}", fam.id)));
            }
            if fam.class == FamilyClass::Defect && fam.owner.is_none() {
                return Err(refuse(
                    "malformed",
                    format!("defect family {} has no owner", fam.id),
                ));
            }
            if let Some(f) = &fam.fixture {
                let bytes = read_pinned(&root, f, &mut digests)?;
                let fx: Fixture = strict_json(&f.path, &bytes)?;
                if fx.schema != FIXTURE_SCHEMA {
                    return Err(refuse(
                        "unknown_version",
                        format!("{}: schema {:?}", f.path, fx.schema),
                    ));
                }
                if fx.family != fam.id {
                    return Err(refuse(
                        "malformed",
                        format!("{}: family {} != {}", f.path, fx.family, fam.id),
                    ));
                }
                validate_fixture(&fx)?;
                fixtures.insert(fam.id.clone(), (fx, f.sha256.clone()));
            }
            if let Some(f) = &fam.oracle {
                let bytes = read_pinned(&root, f, &mut digests)?;
                let or: Oracle = strict_json(&f.path, &bytes)?;
                if or.schema != ORACLE_SCHEMA {
                    return Err(refuse(
                        "unknown_version",
                        format!("{}: schema {:?}", f.path, or.schema),
                    ));
                }
                if or.family != fam.id {
                    return Err(refuse(
                        "malformed",
                        format!("{}: family {} != {}", f.path, or.family, fam.id),
                    ));
                }
                let mut ids = BTreeSet::new();
                for a in &or.assertions {
                    if !ids.insert(a.id.clone()) {
                        return Err(refuse(
                            "duplicate",
                            format!("{}: assertion {}", f.path, a.id),
                        ));
                    }
                    if a.expect == Expectation::Defect
                        && (a.owner.is_none() || a.signature.is_none())
                    {
                        return Err(refuse(
                            "malformed",
                            format!(
                                "{}: defect assertion {} needs owner and signature",
                                f.path, a.id
                            ),
                        ));
                    }
                }
                oracles.insert(fam.id.clone(), (or, f.sha256.clone()));
            }
        }

        let mut streams = BTreeMap::new();
        for s in &manifest.streams {
            let raw = read_pinned(&root, &s.iotas, &mut digests)?;
            let text = String::from_utf8(raw)
                .map_err(|e| refuse("malformed", format!("{}: {e}", s.iotas.path)))?;
            let lbytes = read_pinned(&root, &s.labels, &mut digests)?;
            let labels: Value = strict_json(&s.labels.path, &lbytes)?;
            for f in &s.families {
                if !family_ids.contains(f) || !fixtures.contains_key(f) {
                    return Err(refuse(
                        "dangling",
                        format!("stream {} names unknown family {f}", s.id),
                    ));
                }
            }
            let loaded = validate_stream(s, &text, &labels)?;
            if streams.insert(s.id.clone(), loaded).is_some() {
                return Err(refuse("duplicate", format!("stream {}", s.id)));
            }
        }

        // Cells: explicit, unique, well-formed and resolvable.
        let mut cell_ids = BTreeSet::new();
        for c in &manifest.cells {
            if !cell_ids.insert(c.id.clone()) {
                return Err(refuse("duplicate", format!("cell {}", c.id)));
            }
            if !family_ids.contains(&c.family) {
                return Err(refuse(
                    "dangling",
                    format!("cell {} names unknown family {}", c.id, c.family),
                ));
            }
            let canonical = format!(
                "{}.{}/{}/{}/{}",
                c.family, c.set, c.backend, c.surface, c.stage
            );
            if c.id != canonical {
                return Err(refuse(
                    "malformed",
                    format!(
                        "cell id {} must be its canonical identity {canonical}",
                        c.id
                    ),
                ));
            }
            if !BACKENDS.contains(&c.backend.as_str()) || !SURFACES.contains(&c.surface.as_str()) {
                return Err(refuse(
                    "malformed",
                    format!("cell {}: backend/surface", c.id),
                ));
            }
            let stage_ok = STAGES.contains(&c.stage.as_str())
                || c.stage
                    .strip_prefix("sync:")
                    .is_some_and(|s| SCHEDULES.contains(&s));
            if !stage_ok {
                return Err(refuse(
                    "malformed",
                    format!("cell {}: stage {}", c.id, c.stage),
                ));
            }
            match c.plan {
                CellPlan::Evaluate => {
                    if c.reason.is_some() {
                        return Err(refuse(
                            "malformed",
                            format!("cell {}: evaluated cells carry no skip reason", c.id),
                        ));
                    }
                }
                CellPlan::NotRun | CellPlan::Unsupported | CellPlan::AcceptedUnimplemented => {
                    if c.reason.as_deref().is_none_or(str::is_empty) {
                        return Err(refuse(
                            "malformed",
                            format!("cell {}: needs a reason", c.id),
                        ));
                    }
                    if c.mandatory {
                        return Err(refuse(
                            "malformed",
                            format!(
                                "cell {}: a mandatory cell cannot be downgraded to {:?}",
                                c.id, c.plan
                            ),
                        ));
                    }
                }
            }
            if c.plan == CellPlan::Evaluate
                && matches!(c.surface.as_str(), "library" | "cli" | "rust-facade")
            {
                let Some((or, _)) = oracles.get(&c.family) else {
                    return Err(refuse(
                        "dangling",
                        format!("cell {}: family has no oracle", c.id),
                    ));
                };
                let any = or
                    .assertions
                    .iter()
                    .any(|a| a.set == c.set && applies(a, &c.stage, &c.backend, &c.surface));
                if !any {
                    return Err(refuse(
                        "malformed",
                        format!("cell {}: no assertion applies", c.id),
                    ));
                }
            }
        }
        // A reopen/rebuild/full-wal cell is judged against its live cell
        // (stage equivalence), so that live cell must be enumerated.
        for c in &manifest.cells {
            if c.plan == CellPlan::Evaluate
                && let Some(live) = crate::derived::live_cell_id(c)
                && !manifest
                    .cells
                    .iter()
                    .any(|x| x.id == live && x.plan == CellPlan::Evaluate)
            {
                return Err(refuse(
                    "dangling",
                    format!("cell {} needs its live cell {live}", c.id),
                ));
            }
        }
        let mut names = BTreeSet::new();
        for p in &manifest.profiles {
            if !names.insert(p.name.clone()) {
                return Err(refuse("duplicate", format!("profile {}", p.name)));
            }
            let mut seen = BTreeSet::new();
            for id in &p.cells {
                if !cell_ids.contains(id) {
                    return Err(refuse(
                        "dangling",
                        format!("profile {} names unknown cell {id}", p.name),
                    ));
                }
                if !seen.insert(id) {
                    return Err(refuse(
                        "duplicate",
                        format!("profile {} lists {id} twice", p.name),
                    ));
                }
            }
        }

        digests.sort();
        let mut h = Sha256::new();
        h.update(b"manifest.json\0");
        h.update(sha256_hex(&mbytes).as_bytes());
        for (p, d) in &digests {
            h.update(b"\n");
            h.update(p.as_bytes());
            h.update(b"\0");
            h.update(d.as_bytes());
        }
        Ok(Corpus {
            root,
            manifest_sha256: sha256_hex(&mbytes),
            manifest,
            fixtures,
            oracles,
            streams,
            corpus_digest: hex::encode(h.finalize()),
        })
    }

    pub fn family(&self, id: &str) -> Option<&Family> {
        self.manifest.families.iter().find(|f| f.id == id)
    }
}

/// Whether an assertion applies to a stage/backend.
pub fn applies(a: &Assertion, stage: &str, backend: &str, surface: &str) -> bool {
    let surface_ok = match &a.surfaces {
        Some(s) => s.iter().any(|x| x == surface),
        None => surface == "library",
    };
    // Load-step and checkpoint scopes exist only in the live stage; a
    // non-final assertion reaches another stage (reopen probes) only by
    // listing it explicitly.
    let stage_ok = match (&a.stages, a.at.as_str()) {
        (Some(s), _) => s.iter().any(|x| x == stage),
        (None, "final") => true,
        (None, _) => stage == "live",
    };
    let backend_ok = match &a.backends {
        Some(b) => b.iter().any(|x| x == backend),
        None => true,
    };
    surface_ok && stage_ok && backend_ok
}

/// Validate a fixture's internal references.
pub fn validate_fixture(fx: &Fixture) -> Result<(), AdmissionError> {
    let fam = &fx.family;
    if fx.replica.is_empty() || fx.actor.is_empty() {
        return Err(refuse(
            "malformed",
            format!("{fam}: replica/actor required"),
        ));
    }
    let mut nss = BTreeSet::new();
    for n in &fx.namespaces {
        if n.name.is_empty() || n.name == "_config" || n.name.contains(['/', '.', ' ']) {
            return Err(refuse(
                "malformed",
                format!("{fam}: namespace {:?}", n.name),
            ));
        }
        if !nss.insert(n.name.clone()) {
            return Err(refuse("duplicate", format!("{fam}: namespace {}", n.name)));
        }
        if let Some(app) = &n.app
            && !SHIPPED_APPS.contains(&app.as_str())
        {
            return Err(refuse("malformed", format!("{fam}: unknown app {app:?}")));
        }
    }
    let mut ids = BTreeSet::new();
    let mut labels = BTreeSet::new();
    let check_ns = |ns: &str| -> Result<(), AdmissionError> {
        if nss.contains(ns) {
            Ok(())
        } else {
            Err(refuse(
                "dangling",
                format!("{fam}: namespace {ns} not declared"),
            ))
        }
    };
    let mut check_steps = |steps: &[Step],
                           probes: bool,
                           labels: &mut BTreeSet<String>|
     -> Result<(), AdmissionError> {
        for s in steps {
            if !ids.insert(s.id().to_string()) {
                return Err(refuse("duplicate", format!("{fam}: step id {}", s.id())));
            }
            let mut refs = Vec::new();
            match s {
                Step::Verb { verb, args, .. } => {
                    if !SUPPORTED_VERBS.contains(&verb.as_str()) {
                        return Err(refuse(
                            "malformed",
                            format!("{fam}: step {} uses unsupported verb {verb:?}", s.id()),
                        ));
                    }
                    collect_refs(args, &mut refs)
                }
                Step::Command { args, .. } => {
                    for v in args.values() {
                        collect_refs(&Value::String(v.clone()), &mut refs)
                    }
                }
                Step::Read { query, .. } => query_refs(query, &mut refs),
                _ => {}
            }
            for r in refs {
                if !labels.contains(&r) {
                    return Err(refuse(
                        "dangling",
                        format!("{fam}: step {} references ${r} before it exists", s.id()),
                    ));
                }
            }
            if let Some(c) = s.common() {
                check_ns(&c.ns)?;
                if probes && c.expect.error.is_none() {
                    return Err(refuse(
                        "malformed",
                        format!("{fam}: reopen probe {} must expect an error", c.id),
                    ));
                }
                for l in [&c.label, &c.edge_label, &c.ref_label]
                    .into_iter()
                    .flatten()
                {
                    if l.is_empty() || l.contains('.') || !labels.insert(l.clone()) {
                        return Err(refuse("duplicate", format!("{fam}: label {l:?}")));
                    }
                }
            } else if probes {
                return Err(refuse(
                    "malformed",
                    format!("{fam}: probe {} must be a write", s.id()),
                ));
            }
        }
        Ok(())
    };
    check_steps(&fx.steps, false, &mut labels)?;
    let mut qnames = BTreeSet::new();
    for q in &fx.queries {
        let mut refs = Vec::new();
        query_refs(q, &mut refs);
        for r in refs {
            if !labels.contains(&r) {
                return Err(refuse(
                    "dangling",
                    format!("{fam}: query {} references ${r}", q.name()),
                ));
            }
        }
        if !qnames.insert(q.name().to_string()) {
            return Err(refuse("duplicate", format!("{fam}: query {}", q.name())));
        }
    }
    check_steps(&fx.reopen_probes, true, &mut labels)?;
    Ok(())
}

fn query_refs(q: &Query, refs: &mut Vec<String>) {
    match q {
        Query::Command { args, .. } => {
            for v in args.values() {
                collect_refs(&Value::String(v.clone()), refs)
            }
        }
        Query::Show { node, .. } => collect_refs(&Value::String(node.clone()), refs),
        Query::SubsetReadiness { .. } => {}
    }
}

/// Every whole-string `$label` reference in `v`.
pub fn collect_refs(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => {
            if let Some(l) = s.strip_prefix('$') {
                out.push(l.to_string());
            }
        }
        Value::Array(a) => a.iter().for_each(|x| collect_refs(x, out)),
        Value::Object(m) => m.values().for_each(|x| collect_refs(x, out)),
        _ => {}
    }
}
