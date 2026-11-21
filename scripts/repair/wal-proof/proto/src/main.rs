//! PROTOTYPE witness/recovery harness (plan `ladybugdb-wal-recovery-amendment`,
//! node `prove-recovery-design`). Disposable; never shipping behaviour.
//!
//! Layout of a test root DIR (the PIM store itself is left byte-for-byte as
//! pim-ladybug writes it; the witness lives beside it in this prototype):
//!
//!   DIR/store/                 pim-ladybug store (pim-store.json, graph.lbug[.wal])
//!   DIR/witness/features.json  required-feature marker ({feature, store_uuid})
//!   DIR/witness/witness.json   durable commit witness (self-checksummed)
//!   DIR/intents.jsonl          client intent log (fsynced before each command)
//!   DIR/acks.jsonl             client acknowledgement ledger (fsynced after ack)
//!   DIR/recovery/              intent.json, source-gN/ (retained), candidate/
//!
//! Subcommands: create, run, retry, recover, audit, scan, chain.
//! Faults: WALPROOF_FAULT=<point>@<op>  (run)   or  <point>  (recover);
//! the process SIGKILLs itself at the point.
//!
//! Author: James Dixson. MIT.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use pim_core::model::Props;
use pim_core::{Mutation, Namespace, ReplicaId, Transactional};
use pim_ladybug::codec;
use pim_ladybug::repo::{CommitRow, Repo};
use pim_ladybug::{EngineConfig, Error, Fault, LadybugStore, RequestOutcome, RequestStatus};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const FEATURE: &str = "pim-commit-witness/1";
const WITNESS_SCHEMA: &str = "pim-commit-witness/1";
const MAX_RETAINED: usize = 2;

type R<T> = std::result::Result<T, String>;

fn e<E: std::fmt::Display>(x: E) -> String {
    x.to_string()
}

fn cfg() -> EngineConfig {
    EngineConfig::default()
}

fn sha_hex(b: &[u8]) -> String {
    hex::encode(Sha256::digest(b))
}

fn die(point: &str) {
    eprintln!("walproof: fault {point}: SIGKILL self");
    let _ = std::io::stderr().flush();
    let _ = std::io::stdout().flush();
    // SAFETY: signal our own process.
    unsafe {
        libc::kill(libc::getpid(), libc::SIGKILL);
    }
    std::thread::sleep(std::time::Duration::from_secs(60));
}

fn fault_env() -> Option<String> {
    std::env::var("WALPROOF_FAULT").ok().filter(|s| !s.is_empty())
}

/// `point@op` for run; `point` for recover.
fn fault_at(point: &str, op: Option<u64>) {
    if let Some(f) = fault_env() {
        let (p, o) = match f.split_once('@') {
            Some((p, o)) => (p.to_string(), o.parse::<u64>().ok()),
            None => (f.clone(), None),
        };
        if p == point && (o.is_none() || o == op) {
            die(point);
        }
    }
}

fn fsync_dir(d: &Path) -> R<()> {
    File::open(d).and_then(|f| f.sync_all()).map_err(e)
}

fn append_line(p: &Path, v: &Value) -> R<()> {
    let mut f = OpenOptions::new().create(true).append(true).open(p).map_err(e)?;
    f.write_all(format!("{v}\n").as_bytes()).map_err(e)?;
    f.sync_all().map_err(e)
}

fn read_lines(p: &Path) -> Vec<Value> {
    fs::read_to_string(p)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

fn peak_rss_kib() -> i64 {
    // SAFETY: getrusage on self.
    unsafe {
        let mut u: libc::rusage = std::mem::zeroed();
        libc::getrusage(libc::RUSAGE_SELF, &mut u);
        u.ru_maxrss / 1024 // macOS reports bytes
    }
}

fn dir_bytes(d: &Path) -> u64 {
    let mut t = 0;
    if let Ok(rd) = fs::read_dir(d) {
        for x in rd.flatten() {
            let p = x.path();
            if p.is_dir() {
                t += dir_bytes(&p);
            } else if let Ok(m) = p.metadata() {
                t += m.len();
            }
        }
    }
    t
}

fn hash_tree(d: &Path) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    fn walk(base: &Path, d: &Path, m: &mut BTreeMap<String, String>) {
        if let Ok(rd) = fs::read_dir(d) {
            for x in rd.flatten() {
                let p = x.path();
                if p.is_dir() {
                    walk(base, &p, m);
                } else if let Ok(b) = fs::read(&p) {
                    m.insert(p.strip_prefix(base).unwrap().display().to_string(), sha_hex(&b));
                }
            }
        }
    }
    walk(d, d, &mut m);
    m
}

fn copy_tree(src: &Path, dst: &Path) -> R<()> {
    fs::create_dir_all(dst).map_err(e)?;
    for x in fs::read_dir(src).map_err(e)?.flatten() {
        let p = x.path();
        let t = dst.join(x.file_name());
        if p.is_dir() {
            copy_tree(&p, &t)?;
        } else {
            fs::copy(&p, &t).map_err(e)?;
            File::open(&t).and_then(|f| f.sync_all()).map_err(e)?;
        }
    }
    fsync_dir(dst)
}

// ---- witness ------------------------------------------------------------------

fn witness_body(uuid: &str, generation: u64, seq: u64, chain: &str) -> Value {
    json!({"schema": WITNESS_SCHEMA, "feature": FEATURE, "store_uuid": uuid,
           "generation": generation, "seq": seq, "chain": chain})
}

fn witness_bytes(body: &Value) -> Vec<u8> {
    let check = sha_hex(body.to_string().as_bytes());
    let mut v = body.clone();
    v["check"] = json!(check);
    format!("{v}\n").into_bytes()
}

#[derive(Clone, Debug)]
struct Witness {
    generation: u64,
    seq: u64,
    chain: String,
}

fn parse_witness(raw: &[u8], uuid: &str) -> R<Witness> {
    let mut v: Value = serde_json::from_slice(raw).map_err(|x| format!("malformed witness: {x}"))?;
    let check = v
        .as_object_mut()
        .and_then(|o| o.remove("check"))
        .and_then(|c| c.as_str().map(str::to_string))
        .ok_or("witness without check")?;
    if sha_hex(v.to_string().as_bytes()) != check {
        return Err("witness self-check mismatch".into());
    }
    if v["schema"] != WITNESS_SCHEMA || v["feature"] != FEATURE {
        return Err("witness schema/feature mismatch".into());
    }
    if v["store_uuid"] != uuid {
        return Err(format!("witness belongs to store {}", v["store_uuid"]));
    }
    let g = v["generation"].as_u64().ok_or("witness generation")?;
    let s = v["seq"].as_u64().ok_or("witness seq")?;
    let c = v["chain"].as_str().ok_or("witness chain")?.to_string();
    if c.len() != 64 {
        return Err("witness chain length".into());
    }
    Ok(Witness { generation: g, seq: s, chain: c })
}

struct Root {
    dir: PathBuf,
}

impl Root {
    fn store(&self) -> PathBuf {
        self.dir.join("store")
    }
    fn wdir(&self) -> PathBuf {
        self.dir.join("witness")
    }
    fn witness(&self) -> PathBuf {
        self.wdir().join("witness.json")
    }
    fn features(&self) -> PathBuf {
        self.wdir().join("features.json")
    }
    fn rec(&self) -> PathBuf {
        self.dir.join("recovery")
    }
    fn uuid(&self) -> R<String> {
        let v: Value = serde_json::from_slice(&fs::read(self.store().join("pim-store.json")).map_err(e)?)
            .map_err(e)?;
        v["store_uuid"].as_str().map(str::to_string).ok_or_else(|| "envelope without uuid".into())
    }
    /// Required-feature admission: Ok(None) = legacy (no feature), Ok(Some) = witness required.
    fn feature(&self, uuid: &str) -> R<Option<()>> {
        let p = self.features();
        if !p.exists() {
            return Ok(None);
        }
        let v: Value = serde_json::from_slice(&fs::read(&p).map_err(e)?)
            .map_err(|x| format!("malformed features: {x}"))?;
        if v["feature"] != FEATURE || v["store_uuid"] != uuid {
            return Err("features file does not match this store".into());
        }
        Ok(Some(()))
    }
    fn load_witness(&self, uuid: &str) -> R<Witness> {
        let raw = fs::read(self.witness()).map_err(|_| "witness missing".to_string())?;
        parse_witness(&raw, uuid)
    }
    /// file-write, fsync, atomic rename, directory fsync. `op` scopes faults.
    fn publish(&self, uuid: &str, w: &Witness, op: Option<u64>) -> R<f64> {
        let t = Instant::now();
        let tmp = self.wdir().join("witness.json.tmp");
        let bytes = witness_bytes(&witness_body(uuid, w.generation, w.seq, &w.chain));
        {
            let mut f = File::create(&tmp).map_err(e)?;
            f.write_all(&bytes).map_err(e)?;
            fault_at("witness-tmp-written", op);
            f.sync_all().map_err(e)?;
        }
        fault_at("witness-tmp-synced", op);
        fs::rename(&tmp, self.witness()).map_err(e)?;
        fault_at("witness-renamed", op);
        fsync_dir(&self.wdir())?;
        fault_at("witness-dirsynced", op);
        Ok(t.elapsed().as_secs_f64() * 1e3)
    }
}

// ---- chain --------------------------------------------------------------------

fn genesis(uuid: &str) -> String {
    sha_hex(format!("{WITNESS_SCHEMA}\0{uuid}").as_bytes())
}

/// One link: prev || canonical(commit row, ordered event payload hashes, receipt).
fn link(prev: &str, c: &CommitRow, payloads: &[String], receipt: Option<(&str, &str, u64, &Value)>) -> String {
    let body = json!({
        "seq": c.seq, "kind": c.kind, "request_id": c.request_id, "events": c.events,
        "lamport": c.lamport,
        "namespaces": c.namespaces.iter().map(|n| n.as_str().to_string()).collect::<Vec<_>>(),
        "committed_at": c.committed_at,
        "event_payload_sha256": payloads.iter().map(|p| sha_hex(p.as_bytes())).collect::<Vec<_>>(),
        "receipt": receipt.map(|(id, d, s, o)| json!({"id": id, "digest": d, "commit_seq": s, "outcome": o.to_string()})),
    });
    let mut h = Sha256::new();
    h.update(prev.as_bytes());
    h.update(b"\n");
    h.update(body.to_string().as_bytes());
    hex::encode(h.finalize())
}

/// Chain over a closed, checkpointed database, read independently (raw, read-only).
fn chain_from_db(db_file: &Path, uuid: &str) -> R<(Vec<(u64, String)>, Vec<String>)> {
    let sys = lbug::SystemConfig::default()
        .read_only(true)
        .throw_on_wal_replay_failure(true)
        .enable_checksums(true)
        .max_db_size(1 << 38)
        .buffer_pool_size(64 * 1024 * 1024);
    let db = lbug::Database::new(db_file, sys).map_err(|x| format!("raw open: {x}"))?;
    let conn = lbug::Connection::new(&db).map_err(e)?;
    let repo = Repo::new(&conn);
    let mut commits = repo.commits().map_err(e)?;
    commits.sort_by_key(|c| c.seq);
    let mut ev: BTreeMap<u64, Vec<(u64, String)>> = BTreeMap::new();
    let mut all_payloads = Vec::new();
    for row in repo
        .run("MATCH (e:PimEvent) RETURN e.commit_seq, e.ord, e.payload", vec![])
        .map_err(e)?
    {
        let s = codec::get_u(&row, 0, "seq").map_err(e)?;
        let o = codec::get_u(&row, 1, "ord").map_err(e)?;
        let p = codec::get_s(&row, 2, "payload").map_err(e)?;
        all_payloads.push(p.clone());
        ev.entry(s).or_default().push((o, p));
    }
    let mut rq: BTreeMap<u64, (String, String, Value)> = BTreeMap::new();
    for row in repo
        .run("MATCH (r:PimRequest) RETURN r.id, r.digest, r.commit_seq, r.outcome", vec![])
        .map_err(e)?
    {
        let id = codec::get_s(&row, 0, "id").map_err(e)?;
        let d = codec::get_s(&row, 1, "digest").map_err(e)?;
        let s = codec::get_u(&row, 2, "seq").map_err(e)?;
        let o = codec::parse_json(&codec::get_s(&row, 3, "outcome").map_err(e)?).map_err(e)?;
        rq.insert(s, (id, d, o));
    }
    let mut prev = genesis(uuid);
    let mut out = vec![(0, prev.clone())];
    for (i, c) in commits.iter().enumerate() {
        if c.seq != i as u64 + 1 {
            return Err(format!("commit sequence gap at {} (expected {})", c.seq, i + 1));
        }
        let mut evs = ev.remove(&c.seq).unwrap_or_default();
        evs.sort_by_key(|x| x.0);
        if evs.len() as u64 != c.events {
            return Err(format!("commit {} lists {} events, journal has {}", c.seq, c.events, evs.len()));
        }
        let payloads: Vec<String> = evs.into_iter().map(|x| x.1).collect();
        let r = rq.get(&c.seq);
        if r.map(|x| Some(x.0.clone())) .unwrap_or(None) != c.request_id {
            return Err(format!("commit {} receipt/request id disagree", c.seq));
        }
        prev = link(&prev, c, &payloads, r.map(|(i, d, o)| (i.as_str(), d.as_str(), c.seq, o)));
        out.push((c.seq, prev.clone()));
    }
    if !ev.is_empty() {
        return Err(format!("{} events belong to no commit", ev.values().map(Vec::len).sum::<usize>()));
    }
    Ok((out, all_payloads))
}

// ---- WAL classifier (framing only; mirrors walscan.py) -------------------------

const KNOWN: [u8; 17] = [1, 2, 13, 14, 15, 16, 17, 18, 19, 30, 31, 32, 33, 34, 35, 100, 254];
const MAX_RECORD: u64 = 1 << 30;

fn ck(b: &[u8]) -> u64 {
    let mut res: u64 = 5381;
    let n = b.len() / 8;
    for i in 0..n {
        let w = u64::from_le_bytes(b[i * 8..i * 8 + 8].try_into().unwrap());
        res ^= w.wrapping_mul(0xbf58476d1ce4e5b9);
    }
    let tail = &b[n * 8..];
    if !tail.is_empty() {
        let m: u64 = 0xc6a4a7935bd1e995;
        let mut h: u64 = 0xe17a1465 ^ (tail.len() as u64).wrapping_mul(m);
        for (j, x) in tail.iter().enumerate() {
            h ^= (*x as u64) << (8 * j);
        }
        h = h.wrapping_mul(m);
        h ^= h >> 47;
        h = h.wrapping_mul(m);
        h ^= h >> 47;
        res ^= h;
    }
    res
}

fn u64at(d: &[u8], p: usize) -> u64 {
    u64::from_le_bytes(d[p..p + 8].try_into().unwrap())
}

/// Returns (decision, last_boundary, reason, commits).
fn classify(d: &[u8]) -> (String, u64, String, u64) {
    let n = d.len();
    if n == 0 {
        return ("clean".into(), 0, "empty".into(), 0);
    }
    if n < 25 || ck(&d[..17]) != u64at(d, 17) {
        return ("refuse:header".into(), 0, "header missing or checksum mismatch".into(), 0);
    }
    if d[16] != 1 {
        return ("refuse:header".into(), 0, "checksums disabled".into(), 0);
    }
    let (mut pos, mut boundary, mut open, mut commits) = (25usize, 25u64, false, 0u64);
    while pos < n {
        let rem = n - pos;
        if rem < 8 {
            return torn(d, pos, boundary, commits, "length cut by EOF");
        }
        let len = u64at(d, pos);
        if len == 0 || len > MAX_RECORD {
            let z = d[pos..].iter().all(|x| *x == 0);
            return (if z { "refuse:zero-fill" } else { "refuse:length" }.into(), boundary,
                    format!("length {len} at {pos}"), commits);
        }
        let end = pos + 8 + len as usize + 8;
        if end > n {
            if pos + 9 <= n && !KNOWN.contains(&d[pos + 8]) {
                return ("refuse:type".into(), boundary, format!("unknown type in cut record at {pos}"), commits);
            }
            return torn(d, pos, boundary, commits, "record cut by EOF");
        }
        if ck(&d[pos..pos + 8 + len as usize]) != u64at(d, pos + 8 + len as usize) {
            return ("refuse:checksum".into(), boundary, format!("checksum mismatch on complete record at {pos}"), commits);
        }
        let t = d[pos + 8];
        if !KNOWN.contains(&t) {
            return ("refuse:type".into(), boundary, format!("unknown type {t} at {pos}"), commits);
        }
        match t {
            1 => {
                if open {
                    return ("refuse:structure".into(), boundary, format!("BEGIN in open txn at {pos}"), commits);
                }
                open = true;
            }
            2 => {
                open = false;
                commits += 1;
                boundary = end as u64;
            }
            254 => {
                if open {
                    return ("refuse:structure".into(), boundary, format!("CHECKPOINT in open txn at {pos}"), commits);
                }
                boundary = end as u64;
            }
            _ => {
                if !open {
                    return ("refuse:structure".into(), boundary, format!("record outside txn at {pos}"), commits);
                }
            }
        }
        pos = end;
    }
    if boundary as usize == n {
        ("clean".into(), boundary, "ends at boundary".into(), commits)
    } else {
        ("torn-tail".into(), boundary, "open transaction at EOF".into(), commits)
    }
}

fn torn(d: &[u8], pos: usize, b: u64, c: u64, why: &str) -> (String, u64, String, u64) {
    let cut = &d[pos..];
    if cut.len() >= 8 && cut.iter().all(|x| *x == 0) {
        return ("refuse:zero-fill".into(), b, format!("zero fill at {pos}"), c);
    }
    ("torn-tail".into(), b, why.into(), c)
}

// ---- writer ---------------------------------------------------------------------

fn ns() -> Namespace {
    Namespace::new("local")
}

fn props(title: &str) -> Props {
    serde_json::from_value(json!({"title": title})).unwrap()
}

struct WState {
    uuid: String,
    witness: Witness,
    blocked: Option<String>,
    times: Vec<(f64, f64, f64)>, // native ms, witness ms, ack ms
}

#[derive(Clone)]
struct OpSpec {
    run: String,
    nodes: Option<usize>,
    no_witness: bool,
}

fn digest_for(id: &str, n: usize) -> String {
    format!("digest-{id}-{n}")
}

/// One command under the outer serialisation (caller holds the mutex).
fn do_op(root: &Root, store: &LadybugStore, st: &mut WState, spec: &OpSpec, i: u64, id_override: Option<(&str, usize)>) -> R<Value> {
    if let Some(b) = &st.blocked {
        return Err(format!("writes blocked until reconciliation: {b}"));
    }
    let marker = format!("{}-op{}", spec.run, i);
    let class = if id_override.is_some() { 0 } else { i % 10 };
    let n = spec.nodes.unwrap_or(1 + (i as usize % 4));
    let (kind, id, nn): (&str, Option<String>, usize) = match (class, id_override) {
        (_, Some((id, k))) => ("keyed", Some(id.to_string()), k),
        (0..=5, _) => ("keyed", Some(format!("req-{marker}")), n),
        (6 | 7, _) => ("unkeyed", None, n),
        (8, _) => ("keyed-noevent", Some(format!("req-{marker}")), 0),
        _ if i % 20 == 9 => ("empty", None, 0),
        _ => ("rebuild", None, 0),
    };
    append_line(&root.dir.join("intents.jsonl"), &json!({"op": i, "kind": kind, "marker": marker, "id": id}))?;
    let t0 = Instant::now();
    let mut events: Vec<String> = Vec::new();
    let mut s = store.session(ReplicaId::new(&spec.run)).map_err(e)?;
    let res: std::result::Result<Option<(String, String)>, Error> = match kind {
        "keyed" | "keyed-noevent" => {
            let rid = id.clone().unwrap();
            let dg = digest_for(&rid, nn);
            let ev = &mut events;
            let mk = marker.clone();
            match s.run_request(&rid, &dg, move |s| {
                let mut created = vec![];
                if nn > 0 {
                    let muts = (0..nn).map(|j| Mutation::create("task", props(&format!("{mk}/{j}")))).collect();
                    created = s.apply(&ns(), muts)?.created;
                }
                ev.extend(s.pending().iter().map(codec::event_payload));
                fault_at("before-native", Some(i));
                Ok(json!({"created": created.len()}))
            }) {
                Ok(RequestOutcome::Committed { .. }) => Ok(Some((rid, dg))),
                Ok(RequestOutcome::Replayed(r)) => Err(Error::Conflict(format!("unexpected replay of {}", r.id))),
                Err(x) => Err(x),
            }
        }
        "unkeyed" | "empty" => {
            s.begin().map_err(e)?;
            if kind == "unkeyed" {
                let muts = (0..nn).map(|j| Mutation::create("task", props(&format!("{marker}/{j}")))).collect();
                s.apply(&ns(), muts).map_err(e)?;
            }
            events.extend(s.pending().iter().map(codec::event_payload));
            fault_at("before-native", Some(i));
            s.commit_with(None).map(|_| None)
        }
        _ => {
            fault_at("before-native", Some(i));
            store.rebuild().map(|_| None)
        }
    };
    let native_ms = t0.elapsed().as_secs_f64() * 1e3;
    let req = match res {
        Ok(r) => r,
        Err(Error::CommitOutcomeUnknown { cause, .. }) => {
            st.blocked = Some(format!("op {i} commit outcome unknown: {cause}"));
            return Ok(json!({"op": i, "kind": kind, "outcome": "unknown", "cause": cause}));
        }
        Err(x) => return Err(format!("op {i} ({kind}) failed: {x}")),
    };
    fault_at("after-native", Some(i));
    if spec.no_witness {
        append_line(&root.dir.join("acks.jsonl"), &json!({"op": i, "kind": kind, "seq": null}))?;
        st.times.push((native_ms, 0.0, t0.elapsed().as_secs_f64() * 1e3));
        return Ok(json!({"op": i, "kind": kind, "outcome": "ok"}));
    }
    let commits: Vec<CommitRow> = store.commits().map_err(e)?.into_iter().filter(|c| c.seq > st.witness.seq).collect();
    let mut w = st.witness.clone();
    let mut wms = 0.0;
    if commits.len() > 1 {
        st.blocked = Some(format!("{} commits beyond witness", commits.len()));
        return Err(st.blocked.clone().unwrap());
    }
    if let Some(c) = commits.first() {
        let receipt = match &req {
            Some((rid, _)) => match s.request_status(rid).map_err(e)? {
                RequestStatus::Committed(r) => Some(r),
                RequestStatus::Unknown => return Err("receipt missing after commit".into()),
            },
            None => None,
        };
        let chain = link(&w.chain, c, &events, receipt.as_ref().map(|r| (r.id.as_str(), r.digest.as_str(), r.commit_seq, &r.outcome)));
        w = Witness { generation: w.generation + 1, seq: c.seq, chain };
        match root.publish(&st.uuid, &w, Some(i)) {
            Ok(ms) => wms = ms,
            Err(x) => {
                st.blocked = Some(format!("witness publication failed after native commit: {x}"));
                return Ok(json!({"op": i, "kind": kind, "outcome": "unknown", "cause": st.blocked}));
            }
        }
        st.witness = w.clone();
    }
    fault_at("before-ack", Some(i));
    append_line(&root.dir.join("acks.jsonl"), &json!({"op": i, "kind": kind, "seq": w.seq, "chain": w.chain,
        "generation": w.generation, "id": req.as_ref().map(|r| r.0.clone()), "new_commit": !commits.is_empty()}))?;
    fault_at("after-ack", Some(i));
    st.times.push((native_ms, wms, t0.elapsed().as_secs_f64() * 1e3));
    Ok(json!({"op": i, "kind": kind, "outcome": "ok", "seq": w.seq}))
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() as f64 - 1.0) * p).round() as usize]
}

fn open_writer(root: &Root, no_witness: bool) -> R<(LadybugStore, WState)> {
    let uuid = root.uuid()?;
    let store = LadybugStore::open(root.store(), &cfg()).map_err(|x| format!("open: {x}"))?;
    let witness = if no_witness {
        Witness { generation: 0, seq: 0, chain: genesis(&uuid) }
    } else {
        root.feature(&uuid)?.ok_or("legacy store: no witness feature")?;
        let w = root.load_witness(&uuid)?;
        let max = store.commits().map_err(e)?.iter().map(|c| c.seq).max().unwrap_or(0);
        if max != w.seq {
            return Err(format!("reconciliation required: native max seq {max} != witness seq {}", w.seq));
        }
        w
    };
    Ok((store, WState { uuid, witness, blocked: None, times: vec![] }))
}

fn cmd_create(root: &Root, legacy: bool) -> R<Value> {
    fs::create_dir_all(&root.dir).map_err(e)?;
    drop(LadybugStore::create(root.store(), &cfg()).map_err(e)?);
    let uuid = root.uuid()?;
    if !legacy {
        fs::create_dir_all(root.wdir()).map_err(e)?;
        fs::write(root.features(), json!({"feature": FEATURE, "store_uuid": uuid}).to_string()).map_err(e)?;
        File::open(root.features()).and_then(|f| f.sync_all()).map_err(e)?;
        root.publish(&uuid, &Witness { generation: 1, seq: 0, chain: genesis(&uuid) }, None)?;
    }
    Ok(json!({"created": root.store(), "store_uuid": uuid, "legacy": legacy}))
}

fn cmd_run(root: &Root, args: &[String]) -> R<Value> {
    let mut n = 10u64;
    let mut spec = OpSpec { run: "r1".into(), nodes: None, no_witness: false };
    let (mut end_kill, mut threads, mut start, mut unknown_at) = (false, 1usize, 0u64, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--ops" => n = it.next().unwrap().parse().unwrap(),
            "--run" => spec.run = it.next().unwrap().clone(),
            "--nodes" => spec.nodes = Some(it.next().unwrap().parse().unwrap()),
            "--start" => start = it.next().unwrap().parse().unwrap(),
            "--threads" => threads = it.next().unwrap().parse().unwrap(),
            "--end-kill" => end_kill = true,
            "--no-witness" => spec.no_witness = true,
            "--native-unknown-at" => unknown_at = Some(it.next().unwrap().parse::<u64>().unwrap()),
            x => return Err(format!("unknown run arg {x}")),
        }
    }
    let (store, st) = open_writer(root, spec.no_witness)?;
    let state = Mutex::new(st);
    let results = Mutex::new(Vec::new());
    let t0 = Instant::now();
    let work = |tid: usize| -> R<()> {
        let mut i = start + tid as u64;
        while i < start + n {
            let mut g = state.lock().unwrap();
            if unknown_at == Some(i) {
                store.inject_fault(Some(Fault::LostCommitAck));
            }
            let r = do_op(root, &store, &mut g, &spec, i, None);
            store.inject_fault(None);
            drop(g);
            match r {
                Ok(v) => results.lock().unwrap().push(v),
                Err(x) => {
                    results.lock().unwrap().push(json!({"op": i, "outcome": "refused", "error": x}));
                }
            }
            i += threads as u64;
        }
        Ok(())
    };
    if threads == 1 {
        work(0)?;
    } else {
        std::thread::scope(|sc| {
            let hs: Vec<_> = (0..threads).map(|t| { let w = &work; sc.spawn(move || w(t)) }).collect();
            for h in hs {
                h.join().unwrap().unwrap();
            }
        });
    }
    let st = state.into_inner().unwrap();
    let mut nat: Vec<f64> = st.times.iter().map(|t| t.0).collect();
    let mut wit: Vec<f64> = st.times.iter().map(|t| t.1).collect();
    let mut ack: Vec<f64> = st.times.iter().map(|t| t.2).collect();
    let results = results.into_inner().unwrap();
    let summary = json!({
        "ops": n, "threads": threads, "wall_ms": t0.elapsed().as_secs_f64() * 1e3,
        "witness": {"seq": st.witness.seq, "generation": st.witness.generation},
        "blocked": st.blocked,
        "outcomes": results.iter().fold(BTreeMap::<String, u64>::new(), |mut m, r| {
            *m.entry(r["outcome"].as_str().unwrap_or("?").to_string()).or_default() += 1; m }),
        "refusals": results.iter().filter(|r| r["outcome"] == "refused").take(3).cloned().collect::<Vec<_>>(),
        "native_ms": {"p50": pct(&mut nat, 0.5), "p95": pct(&mut nat, 0.95)},
        "witness_ms": {"p50": pct(&mut wit, 0.5), "p95": pct(&mut wit, 0.95)},
        "ack_ms": {"p50": pct(&mut ack, 0.5), "p95": pct(&mut ack, 0.95), "n": ack.len()},
        "peak_rss_kib": peak_rss_kib(),
    });
    println!("{summary}");
    if end_kill {
        die("end-kill");
    }
    store.checkpoint().map_err(e)?;
    drop(store);
    Ok(json!({"closed": true}))
}

fn cmd_retry(root: &Root, id: &str, nodes: usize) -> R<Value> {
    let (store, mut st) = match open_writer(root, false) {
        Ok(x) => x,
        Err(x) if x.starts_with("reconciliation required") => {
            return Ok(json!({"retry": id, "outcome": "reconcile-required", "detail": x}));
        }
        Err(x) => return Err(x),
    };
    let s = store.session(ReplicaId::new("retry")).map_err(e)?;
    let out = match s.request_status(id).map_err(e)? {
        RequestStatus::Committed(r) if r.digest == digest_for(id, nodes) => {
            if r.commit_seq <= st.witness.seq {
                append_line(&root.dir.join("acks.jsonl"), &json!({"op": null, "kind": "retry-replayed", "id": id,
                    "seq": st.witness.seq, "chain": st.witness.chain, "generation": st.witness.generation,
                    "new_commit": false}))?;
                json!({"retry": id, "outcome": "replayed", "commit_seq": r.commit_seq})
            } else {
                json!({"retry": id, "outcome": "reconcile-required", "commit_seq": r.commit_seq})
            }
        }
        RequestStatus::Committed(r) => json!({"retry": id, "outcome": "conflict", "stored_digest": r.digest}),
        RequestStatus::Unknown => {
            drop(s);
            let spec = OpSpec { run: "retry".into(), nodes: None, no_witness: false };
            let v = do_op(root, &store, &mut st, &spec, 1_000_000, Some((id, nodes)))?;
            json!({"retry": id, "outcome": "executed", "result": v})
        }
    };
    store.checkpoint().map_err(e)?;
    Ok(out)
}

// ---- recovery -------------------------------------------------------------------

fn wal_paths(store: &Path) -> (PathBuf, PathBuf, PathBuf) {
    (store.join("graph.lbug.wal"), store.join("graph.lbug.wal.checkpoint"), store.join("graph.lbug.shadow"))
}

fn write_atomic(p: &Path, b: &[u8]) -> R<()> {
    let tmp = p.with_extension("tmp");
    {
        let mut f = File::create(&tmp).map_err(e)?;
        f.write_all(b).map_err(e)?;
        f.sync_all().map_err(e)?;
    }
    fs::rename(&tmp, p).map_err(e)?;
    fsync_dir(p.parent().unwrap())
}

fn roll_forward(root: &Root, intent: &Value) -> R<Value> {
    let store = root.store();
    let cand = PathBuf::from(intent["candidate_dir"].as_str().ok_or("intent candidate")?);
    let want = intent["candidate_db_sha256"].as_str().ok_or("intent sha")?.to_string();
    let uuid = intent["store_uuid"].as_str().ok_or("intent uuid")?.to_string();
    let db = store.join("graph.lbug");
    let newp = store.join("graph.lbug.recovery-new");
    let mut steps = vec![];
    let db_is_new = fs::read(&db).map(|b| sha_hex(&b) == want).unwrap_or(false);
    if !db_is_new {
        let new_ok = fs::read(&newp).map(|b| sha_hex(&b) == want).unwrap_or(false);
        if !new_ok {
            let b = fs::read(cand.join("graph.lbug")).map_err(|x| format!("retained candidate unreadable: {x}"))?;
            if sha_hex(&b) != want {
                return Err("retained candidate hash mismatch; refusing roll-forward".into());
            }
            write_atomic(&newp, &b)?;
            steps.push("new-written");
        }
        fault_at("pub-new-written", None);
        let (w, f, sh) = wal_paths(&store);
        for p in [&w, &f, &sh] {
            if p.exists() {
                fs::remove_file(p).map_err(e)?;
            }
        }
        fsync_dir(&store)?;
        steps.push("wal-removed");
        fault_at("pub-wal-removed", None);
        fs::rename(&newp, &db).map_err(e)?;
        fsync_dir(&store)?;
        steps.push("renamed");
        fault_at("pub-renamed", None);
    }
    let w = &intent["witness"];
    let nw = Witness {
        generation: w["generation"].as_u64().unwrap(),
        seq: w["seq"].as_u64().unwrap(),
        chain: w["chain"].as_str().unwrap().to_string(),
    };
    let cur = root.load_witness(&uuid).ok();
    if cur.as_ref().map(|c| c.generation < nw.generation).unwrap_or(true) {
        root.publish(&uuid, &nw, None)?;
        steps.push("witness-published");
    }
    fault_at("pub-witness-published", None);
    fs::remove_file(root.rec().join("intent.json")).map_err(e)?;
    fsync_dir(&root.rec())?;
    steps.push("intent-cleared");
    fault_at("pub-intent-cleared", None);
    let _ = fs::remove_dir_all(&cand);
    Ok(json!(steps))
}

fn refuse(stage: &str, why: String, before: &BTreeMap<String, String>, root: &Root) -> R<Value> {
    let after = hash_tree(&root.store());
    Ok(json!({"decision": "refused", "stage": stage, "reason": why, "store_unchanged": &after == before}))
}

fn cmd_recover(root: &Root, diagnostic: bool) -> R<Value> {
    let t_all = Instant::now();
    let mut out = json!({});
    let ip = root.rec().join("intent.json");
    if ip.exists() {
        let intent: Value = serde_json::from_slice(&fs::read(&ip).map_err(e)?).map_err(e)?;
        out["roll_forward"] = roll_forward(root, &intent)?;
    }
    let before = hash_tree(&root.store());
    let uuid = root.uuid()?;
    match root.feature(&uuid) {
        Err(x) => return refuse("admission", x, &before, root).map(|v| merge(out, v)),
        Ok(None) => {
            // Legacy: strict policy, never a manufactured witness.
            let r = LadybugStore::open(root.store(), &cfg());
            let v = match r {
                Ok(s) => {
                    let rep = s.verify().map_err(e)?;
                    drop(s);
                    json!({"decision": "admitted-legacy", "verify_mismatched": rep.mismatched.len()})
                }
                Err(x) => refuse("legacy-strict-open", x.to_string(), &before, root)?,
            };
            let mut v = merge(out, v);
            v["witness_created"] = json!(root.witness().exists());
            return Ok(v);
        }
        Ok(Some(())) => {}
    }
    let w = match root.load_witness(&uuid) {
        Ok(w) => w,
        Err(x) => return refuse("witness", x, &before, root).map(|v| merge(out, v)),
    };
    out["witness_before"] = json!({"generation": w.generation, "seq": w.seq});
    out["stale_tmp_witness"] = json!(root.wdir().join("witness.json.tmp").exists());
    let store = root.store();
    let (wal, frozen, shadow) = wal_paths(&store);
    let artifacts = frozen.exists() || shadow.exists();
    let needs = wal.exists() || artifacts;
    fs::create_dir_all(root.rec()).map_err(e)?;
    let retained: Vec<PathBuf> = fs::read_dir(root.rec()).map_err(e)?.flatten().map(|x| x.path())
        .filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("source-g")).collect();
    let gen_new = w.generation + 1;
    let src_img = root.rec().join(format!("source-g{gen_new}"));
    let cand = root.rec().join("candidate");
    let _ = fs::remove_dir_all(&cand);
    let t_copy = Instant::now();
    if needs {
        if retained.len() >= MAX_RETAINED {
            return refuse("retention", format!("{} retained source images: explicit disposition required", retained.len()), &before, root).map(|v| merge(out, v));
        }
        let _ = fs::remove_dir_all(&src_img);
        copy_tree(&store, &src_img)?;
        if hash_tree(&src_img) != before {
            return Err("source image differs from source".into());
        }
    }
    copy_tree(&store, &cand)?;
    let copy_ms = t_copy.elapsed().as_secs_f64() * 1e3;
    let cleanup = |src: bool| {
        let _ = fs::remove_dir_all(&cand);
        if src {
            let _ = fs::remove_dir_all(&src_img);
        }
    };
    // classify
    let (cw, cf, csh) = wal_paths(&cand);
    let mut truncated = None;
    let fz = if cf.exists() { Some(classify(&fs::read(&cf).map_err(e)?)) } else { None };
    if let Some((d, _, r, _)) = &fz && d != "clean" {
        cleanup(true);
        return refuse("frozen-wal", format!("frozen WAL {d}: {r}"), &before, root).map(|v| merge(out, v));
    }
    if cw.exists() {
        let data = fs::read(&cw).map_err(e)?;
        let (d, b, r, c) = classify(&data);
        out["active_wal"] = json!({"bytes": data.len(), "decision": d, "boundary": b, "reason": r, "complete_commits": c});
        if d.starts_with("refuse") {
            cleanup(true);
            return refuse("active-wal", format!("{d}: {r}"), &before, root).map(|v| merge(out, v));
        }
        if d == "torn-tail" {
            if artifacts {
                cleanup(true);
                return refuse("active-wal", "torn active WAL with checkpoint/shadow artifacts: unsupported combination".into(), &before, root).map(|v| merge(out, v));
            }
            let disc = &data[b as usize..];
            truncated = Some(json!({"offset": b, "bytes": disc.len(), "sha256": sha_hex(disc)}));
            let f = OpenOptions::new().write(true).open(&cw).map_err(e)?;
            f.set_len(b).map_err(e)?;
            f.sync_all().map_err(e)?;
        }
    }
    let _ = csh;
    out["discarded"] = truncated.clone().unwrap_or(Value::Null);
    // strict open + verify on the candidate
    let t_open = Instant::now();
    let s = match LadybugStore::open(&cand, &cfg()) {
        Ok(s) => s,
        Err(x) => {
            cleanup(true);
            return refuse("candidate-open", x.to_string(), &before, root).map(|v| merge(out, v));
        }
    };
    let rep = s.verify().map_err(e)?;
    s.checkpoint().map_err(e)?;
    drop(s);
    let open_ms = t_open.elapsed().as_secs_f64() * 1e3;
    out["candidate_verify"] = json!({"events": rep.events, "records": rep.records, "mismatched": rep.mismatched.len()});
    if !rep.mismatched.is_empty() {
        cleanup(true);
        return refuse("candidate-verify", "graph differs from journal fold".into(), &before, root).map(|v| merge(out, v));
    }
    if cw.exists() || cf.exists() {
        cleanup(true);
        return refuse("candidate-checkpoint", "candidate still has WAL after checkpoint".into(), &before, root).map(|v| merge(out, v));
    }
    let (chain, _) = match chain_from_db(&cand.join("graph.lbug"), &uuid) {
        Ok(c) => c,
        Err(x) => {
            cleanup(true);
            return refuse("candidate-chain", x, &before, root).map(|v| merge(out, v));
        }
    };
    let max = chain.last().unwrap().0;
    out["candidate_max_seq"] = json!(max);
    let at = chain.iter().find(|x| x.0 == w.seq).map(|x| x.1.clone());
    let witness_ok = at.as_deref() == Some(w.chain.as_str());
    out["witness_check"] = json!(if max < w.seq { "witnessed-history-missing" } else if !witness_ok { "witnessed-history-changed" } else { "covered" });
    if diagnostic {
        cleanup(true);
        out["decision"] = json!("diagnostic-only");
        out["store_unchanged"] = json!(hash_tree(&root.store()) == before);
        return Ok(out);
    }
    if !witness_ok {
        cleanup(true);
        let why = out["witness_check"].as_str().unwrap().to_string();
        return refuse("witness-validation", why, &before, root).map(|v| merge(out, v));
    }
    let newest = chain.last().unwrap().1.clone();
    let changed = truncated.is_some() || artifacts;
    let t_pub = Instant::now();
    if !changed {
        cleanup(true);
        if max == w.seq {
            out["decision"] = json!("admitted-unchanged");
        } else {
            root.publish(&uuid, &Witness { generation: gen_new, seq: max, chain: newest }, None)?;
            out["decision"] = json!("admitted-reconciled");
            out["unwitnessed_commits_retained"] = json!(max - w.seq);
        }
    } else {
        let cand_sha = sha_hex(&fs::read(cand.join("graph.lbug")).map_err(e)?);
        let intent = json!({"store_uuid": uuid, "generation": gen_new, "candidate_dir": cand,
            "candidate_db_sha256": cand_sha, "source_image": src_img, "source_hashes": before,
            "discarded": truncated, "witness": {"generation": gen_new, "seq": max, "chain": newest}});
        write_atomic(&ip, format!("{intent}\n").as_bytes())?;
        fault_at("pub-intent-written", None);
        out["publication"] = roll_forward(root, &intent)?;
        out["decision"] = json!("recovered-published");
        out["unwitnessed_commits_retained"] = json!(max - w.seq);
    }
    let publish_ms = t_pub.elapsed().as_secs_f64() * 1e3;
    // reopen the published store (normal admission) and verify
    let s = LadybugStore::open(root.store(), &cfg()).map_err(|x| format!("post-publication open failed: {x}"))?;
    let rep2 = s.verify().map_err(e)?;
    drop(s);
    out["post_verify_mismatched"] = json!(rep2.mismatched.len());
    let temp = dir_bytes(&root.rec().join("candidate"));
    out["metrics"] = json!({
        "recovery_completion_ms": t_all.elapsed().as_secs_f64() * 1e3,
        "copy_ms": copy_ms, "open_verify_ms": open_ms, "publish_ms": publish_ms,
        "recovery_peak_rss_mib": peak_rss_kib() as f64 / 1024.0,
        "store_bytes": dir_bytes(&root.store()),
        "candidate_bytes_left": temp,
        "retained_backup_bytes": dir_bytes(&root.rec()) - temp,
    });
    Ok(out)
}

fn merge(mut a: Value, b: Value) -> Value {
    if let (Some(ao), Some(bo)) = (a.as_object_mut(), b.as_object()) {
        for (k, v) in bo {
            ao.insert(k.clone(), v.clone());
        }
    }
    a
}

fn cmd_audit(root: &Root) -> R<Value> {
    let uuid = root.uuid()?;
    let s = LadybugStore::open(root.store(), &cfg()).map_err(|x| format!("audit open: {x}"))?;
    let rep = s.verify().map_err(e)?;
    s.checkpoint().map_err(e)?;
    drop(s);
    let (chain, payloads) = chain_from_db(&root.store().join("graph.lbug"), &uuid)?;
    let map: BTreeMap<u64, String> = chain.iter().cloned().collect();
    let max = chain.last().unwrap().0;
    let w = root.load_witness(&uuid).ok();
    let acks = read_lines(&root.dir.join("acks.jsonl"));
    let mut lost = vec![];
    for a in &acks {
        if let (Some(sq), Some(c)) = (a["seq"].as_u64(), a["chain"].as_str())
            && map.get(&sq).map(String::as_str) != Some(c)
        {
            lost.push(a.clone());
        }
        if let (Some(sq), Some(w)) = (a["seq"].as_u64(), &w)
            && sq > w.seq
        {
            lost.push(json!({"ack_beyond_witness": a}));
        }
    }
    let acked_ops: std::collections::BTreeSet<u64> = acks.iter().filter_map(|a| a["op"].as_u64()).collect();
    let mut unacked = BTreeMap::<String, Vec<u64>>::new();
    for it in read_lines(&root.dir.join("intents.jsonl")) {
        let op = it["op"].as_u64().unwrap_or(u64::MAX);
        if acked_ops.contains(&op) {
            continue;
        }
        let marker = format!("\"{}/", it["marker"].as_str().unwrap_or(""));
        let kind = it["kind"].as_str().unwrap_or("");
        let present = if kind == "keyed" || kind == "unkeyed" {
            if payloads.iter().any(|p| p.contains(&marker)) { "committed-unacknowledged" } else { "absent" }
        } else {
            "no-event-or-maintenance"
        };
        unacked.entry(present.into()).or_default().push(op);
    }
    let wok = w.as_ref().map(|w| map.get(&w.seq) == Some(&w.chain)).unwrap_or(false);
    Ok(json!({
        "verify_mismatched": rep.mismatched.len(), "events": rep.events, "max_seq": max,
        "witness": w.as_ref().map(|w| json!({"seq": w.seq, "generation": w.generation})),
        "witness_consistent": wok, "unwitnessed_commits": w.as_ref().map(|w| max.saturating_sub(w.seq)),
        "acks": acks.len(), "acked_history_lost": lost, "unacked_intents": unacked,
        "ok": rep.mismatched.is_empty() && lost.is_empty() && wok,
    }))
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 3 {
        eprintln!("usage: walproof <create|create-legacy|run|retry|recover|recover-diagnostic|audit|scan|chain> DIR ...");
        std::process::exit(2);
    }
    let root = Root { dir: PathBuf::from(&a[2]) };
    let r = match a[1].as_str() {
        "create" => cmd_create(&root, false),
        "create-legacy" => cmd_create(&root, true),
        "run" => cmd_run(&root, &a[3..]),
        "retry" => cmd_retry(&root, &a[3], a[4].parse().unwrap()),
        "recover" => cmd_recover(&root, false),
        "recover-diagnostic" => cmd_recover(&root, true),
        "audit" => cmd_audit(&root),
        "scan" => fs::read(&a[2]).map_err(e).map(|d| {
            let (dd, b, r, c) = classify(&d);
            json!({"bytes": d.len(), "decision": dd, "boundary": b, "reason": r, "commits": c})
        }),
        "chain" => root.uuid().and_then(|u| chain_from_db(&PathBuf::from(&a[3]), &u))
            .map(|(c, _)| json!(c.iter().map(|x| json!([x.0, x.1])).collect::<Vec<_>>())),
        x => Err(format!("unknown command {x}")),
    };
    match r {
        Ok(v) => {
            println!("{v}");
            let code = match v["decision"].as_str() {
                Some("refused") => 3,
                _ if v["ok"] == false => 9,
                _ => 0,
            };
            std::process::exit(code);
        }
        Err(x) => {
            println!("{}", json!({"error": x}));
            std::process::exit(1);
        }
    }
}
