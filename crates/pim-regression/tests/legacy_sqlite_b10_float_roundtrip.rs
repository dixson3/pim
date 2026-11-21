//! B-10 (contracts.md K-15, C11.6; plan edn-native-pim P4): hard-to-parse
//! floats stored in an iota survive a SQLite append → reopen → replay with
//! **identical** canonical bytes, digests and derived ids.
//!
//! `SqliteJournal` stores `op` as JSON text and decodes it with
//! `serde_json::from_str`. Without serde_json's `float_roundtrip` feature
//! that parser is not correctly rounded and moves some values by one ULP
//! (measured: 593,418 of 2,000,000 random finite f64; first
//! `1.0715660391465826e-75`). This test is the regression guard for the
//! workspace fix; it fails on the default parser.

//! (Historical: moved from the retired `pim-sqlite` crate; runs against
//! the harness-only `pim_regression::legacy_sqlite` reference journal.)

use pim_regression::legacy_sqlite as pim_sqlite;

use std::collections::BTreeMap;

use pim_core::ids::{ActorId, Namespace, NodeId, ReplicaId};
use pim_core::{Iota, Journal, Op};
use pim_sqlite::SqliteJournal;
use serde_json::{Value, json};

/// Deterministic xorshift64* PRNG (the G-18 generator).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545F4914F6CDD1D)
    }
}

/// K-15 examples plus `n` seeded random finite f64 (G-18 seed).
fn hard_floats(n: usize) -> Vec<f64> {
    let mut out = vec![
        1.0715660391465826e-75,
        1.0,
        -0.0,
        0.1,
        1e15,
        1e16,
        1e300,
        5e-324,
        1.5e-7,
        f64::MAX,
        f64::MIN_POSITIVE,
    ];
    let mut rng = Rng(0x9E3779B97F4A7C15);
    while out.len() < n {
        let f = f64::from_bits(rng.next());
        if f.is_finite() {
            out.push(f);
        }
    }
    out
}

fn canon(i: &Iota) -> String {
    let mut s = String::new();
    pim_core::model::canonical_json(&serde_json::to_value(i).unwrap(), &mut s);
    s
}

/// One create per chunk of floats (props `f0..`), then one `set` per
/// float, so values sit both in create props (id-bearing) and in plain
/// `set` payloads.
fn iotas(ns: &Namespace, floats: &[f64]) -> Vec<Iota> {
    let mut out = Vec::new();
    let mut lamport = 0;
    for chunk in floats.chunks(500) {
        lamport += 1;
        let props: BTreeMap<String, Value> = chunk
            .iter()
            .enumerate()
            .map(|(k, f)| (format!("f{k}"), json!(f)))
            .collect();
        let mut create = Iota {
            lamport,
            replica: ReplicaId::new("r-b10"),
            at: 1_700_000_000_000 + lamport as i64,
            ns: ns.clone(),
            target: NodeId::ZERO,
            by: Some(ActorId::new("b10")),
            op: Op::Create {
                kind: "task".into(),
                props,
            },
        };
        create.target = create.derived_node_id();
        let target = create.target;
        out.push(create);
        for f in chunk.iter().take(50) {
            lamport += 1;
            out.push(Iota {
                lamport,
                replica: ReplicaId::new("r-b10"),
                at: 1_700_000_000_000 + lamport as i64,
                ns: ns.clone(),
                target,
                by: None,
                op: Op::Set {
                    field: "x".into(),
                    value: json!([f, {"nested": f}]),
                },
            });
        }
    }
    out
}

/// Count of iotas whose replayed canonical bytes, per-event digest input
/// (`canonical_bytes`) or derived id differ from what was appended.
fn drift(stored: &[Iota], replayed: &[Iota]) -> (usize, usize, usize) {
    assert_eq!(stored.len(), replayed.len());
    let mut full = 0;
    let mut digest = 0;
    let mut ids = 0;
    for (a, b) in stored.iter().zip(replayed) {
        if canon(a) != canon(b) {
            full += 1;
        }
        if a.canonical_bytes() != b.canonical_bytes() {
            digest += 1;
        }
        if a.op.is_create() && b.derived_node_id() != a.target {
            ids += 1;
        }
    }
    (full, digest, ids)
}

#[test]
fn b10_hard_floats_survive_sqlite_reopen_exactly() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("b10.db");
    let ns = Namespace::new("floats");
    let floats = hard_floats(100_000);
    let stored = iotas(&ns, &floats);
    {
        let mut j = SqliteJournal::create_new(&path).unwrap();
        j.append(&ns, &stored).unwrap();
    }
    let j = SqliteJournal::open_existing(&path).unwrap();
    let replayed = j.replay(&ns).unwrap();
    let (full, digest, ids) = drift(&stored, &replayed);
    eprintln!(
        "B-10: {} iotas ({} floats in create props): canonical drift {full}, \
         digest drift {digest}, id drift {ids}",
        stored.len(),
        floats.len()
    );
    assert_eq!((full, digest, ids), (0, 0, 0), "float decode drift (B-10)");
    assert_eq!(replayed, stored);
    // Bit-exact on the K-15 example, explicitly.
    let Op::Create { props, .. } = &replayed[0].op else {
        panic!("first iota is the create")
    };
    assert_eq!(
        props["f0"].as_f64().unwrap().to_bits(),
        1.0715660391465826e-75f64.to_bits()
    );
}
