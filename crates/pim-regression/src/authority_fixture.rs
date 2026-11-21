//! The frozen performance fixture of plan `ladybugdb-journal-authority`
//! (`performance-budget.json` `fixture_sha256`): the original
//! `pim-ladybug-bench` 10k/20k command history, generated exactly as
//! `pim-repair-repro plan 10000 500` generates it (same seed, constants,
//! command order and canonical digest). The generator is copied, not
//! re-derived; `tests/journal_authority_parity.rs` asserts that the plan
//! digest equals the frozen `fixture_sha256`, so any drift fails.
//!
//! Author: James Dixson. MIT.

use pim_core::{Mutation, NodeId, Op, Props};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// Generator seed (identical to `pim-ladybug-bench`).
pub const SEED: u64 = 0x005E_ED0B_2026;
/// Create and edge batch size.
pub const BATCH: usize = 100;
/// Close batch size (every fifth id is closed).
pub const CLOSE_BATCH: usize = 200;
/// Fixture namespace.
pub const NS: &str = "bench";
/// The frozen plan digest of `Shape::new(10_000, 500)`.
pub const FROZEN_PLAN_SHA256: &str =
    "901dc6b5500b467978a167fb8c08b2efe179285ec3e7e5bc22ca4a6c6fc450ca";

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Node kind by creation index.
pub fn kind_of(i: usize) -> &'static str {
    match i % 100 {
        0 => "gate",
        1..=9 => "epic",
        _ => "task",
    }
}

/// Fixture shape for `nodes` (edges = 2 x nodes) and label batch `L`.
pub struct Shape {
    pub nodes: usize,
    pub blocks: usize,
    pub parent_child: usize,
    pub waits_for: usize,
    pub soft: usize,
    pub label_batch: usize,
}

impl Shape {
    /// Shape for `nodes` (a multiple of 1000) and label batch `label_batch`.
    pub fn new(nodes: usize, label_batch: usize) -> Shape {
        assert!(
            nodes >= 1_000 && nodes.is_multiple_of(1_000),
            "N must be a positive multiple of 1000"
        );
        assert!(
            label_batch >= 1 && nodes.is_multiple_of(label_batch),
            "L must divide N"
        );
        Shape {
            nodes,
            blocks: nodes * 8 / 10,
            parent_child: nodes * 2 / 10,
            waits_for: nodes / 10,
            soft: nodes * 9 / 10,
            label_batch,
        }
    }
    /// JSON description.
    pub fn json(&self) -> Value {
        json!({"seed": format!("{SEED:#x}"), "nodes": self.nodes, "blocks": self.blocks,
               "parent_child": self.parent_child, "waits_for": self.waits_for, "soft": self.soft,
               "edges_planned": self.blocks + self.parent_child + self.waits_for + self.soft,
               "create_batch": BATCH, "edge_batch": BATCH, "label_batch": self.label_batch,
               "close_batch": CLOSE_BATCH, "namespace": NS})
    }
}

/// `pim-ladybug-bench::plan_edges` with its constants taken from `Shape`.
fn plan_edges(sh: &Shape, rng: &mut Rng) -> Vec<(usize, usize, &'static str)> {
    let n = sh.nodes;
    let mut edges: Vec<(usize, usize, &str)> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut push = |edges: &mut Vec<_>, a: usize, b: usize, ty: &'static str| {
        if a != b && seen.insert((a, b, ty)) {
            edges.push((a, b, ty));
            true
        } else {
            false
        }
    };
    let epics: Vec<usize> = (0..n).filter(|i| kind_of(*i) == "epic").collect();
    let tasks: Vec<usize> = (0..n).filter(|i| kind_of(*i) == "task").collect();
    while edges.len() < sh.blocks {
        let a = 1 + rng.below(n - 1);
        let b = a - 1 - rng.below(a.min(50));
        push(&mut edges, a, b, "blocks");
    }
    let mut pc = 0;
    while pc < sh.parent_child {
        let a = tasks[rng.below(tasks.len())];
        let b = epics[rng.below(epics.len())];
        if push(&mut edges, a, b, "parent-child") {
            pc += 1;
        }
    }
    let mut wf = 0;
    while wf < sh.waits_for {
        let ai = 1 + rng.below(tasks.len() - 1);
        let bi = ai - 1 - rng.below(ai.min(50));
        if push(&mut edges, tasks[ai], tasks[bi], "waits-for") {
            wf += 1;
        }
    }
    let mut soft = 0;
    while soft < sh.soft {
        let a = rng.below(n);
        let b = rng.below(n);
        let ty = if rng.below(2) == 0 {
            "related"
        } else {
            "discovered-from"
        };
        if push(&mut edges, a, b, ty) {
            soft += 1;
        }
    }
    edges
}

/// One planned command, expressed by creation index (engine independent).
#[derive(Clone)]
pub enum Cmd {
    /// Create nodes by index.
    Create(Vec<usize>),
    /// Add edges (from, to, type).
    Edges(Vec<(usize, usize, &'static str)>),
    /// Add labels.
    Labels(Vec<usize>),
    /// Close nodes.
    Closes(Vec<usize>),
}

impl Cmd {
    /// Phase name.
    pub fn phase(&self) -> &'static str {
        match self {
            Cmd::Create(_) => "create_nodes",
            Cmd::Edges(_) => "add_edges",
            Cmd::Labels(_) => "labels",
            Cmd::Closes(_) => "closes",
        }
    }
    /// Canonical text (digest input).
    pub fn canonical(&self) -> String {
        match self {
            Cmd::Create(v) => format!(
                "create:{}",
                v.iter()
                    .map(|i| format!("{}/{}", i, kind_of(*i)))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Cmd::Edges(v) => format!(
                "edges:{}",
                v.iter()
                    .map(|(a, b, t)| format!("{a}>{b}:{t}"))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Cmd::Labels(v) => format!(
                "labels:{}",
                v.iter()
                    .map(|i| format!("{}+p{}", i, i % 5))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Cmd::Closes(v) => format!(
                "closes:{}",
                v.iter()
                    .map(|i| i.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        }
    }
}

/// The canonical command plan.
pub fn plan(sh: &Shape) -> Vec<Cmd> {
    let mut rng = Rng(SEED);
    let mut cmds = Vec::new();
    for start in (0..sh.nodes).step_by(BATCH) {
        cmds.push(Cmd::Create((start..start + BATCH).collect()));
    }
    for chunk in plan_edges(sh, &mut rng).chunks(BATCH) {
        cmds.push(Cmd::Edges(chunk.to_vec()));
    }
    for start in (0..sh.nodes).step_by(sh.label_batch) {
        cmds.push(Cmd::Labels((start..start + sh.label_batch).collect()));
    }
    for start in (0..sh.nodes).step_by(CLOSE_BATCH) {
        cmds.push(Cmd::Closes(
            (start..start + CLOSE_BATCH)
                .filter(|i| i % 5 == 0)
                .collect(),
        ));
    }
    cmds
}

/// sha256 of the canonical plan and per-phase counts.
pub fn plan_digest(cmds: &[Cmd]) -> (String, Value) {
    let mut h = Sha256::new();
    let mut counts = std::collections::BTreeMap::<&str, (usize, usize)>::new();
    for c in cmds {
        h.update(c.canonical().as_bytes());
        h.update(b"\n");
        let n = match c {
            Cmd::Create(v) | Cmd::Labels(v) | Cmd::Closes(v) => v.len(),
            Cmd::Edges(v) => v.len(),
        };
        let e = counts.entry(c.phase()).or_default();
        e.0 += 1;
        e.1 += n;
    }
    let counts: Value = counts
        .into_iter()
        .map(|(k, (c, m))| (k.to_string(), json!({"commands": c, "mutations": m})))
        .collect::<serde_json::Map<_, _>>()
        .into();
    (hex::encode(h.finalize()), counts)
}

/// The mutations of `c`, with creation indexes resolved through `ids`.
pub fn mutations(c: &Cmd, ids: &[NodeId]) -> Vec<Mutation> {
    match c {
        Cmd::Create(v) => v
            .iter()
            .map(|&i| {
                let mut p = Props::new();
                p.insert("title".into(), json!(format!("item {i} \"quoted\" λ")));
                p.insert("idx".into(), json!(i));
                p.insert("weight".into(), json!((i as f64) * 0.5));
                Mutation::create(kind_of(i), p).by("bench")
            })
            .collect(),
        Cmd::Edges(v) => v
            .iter()
            .map(|(a, b, t)| Mutation::edge_add(ids[*a], ids[*b], *t, Props::new()))
            .collect(),
        Cmd::Labels(v) => v
            .iter()
            .map(|&i| {
                Mutation::on(
                    ids[i],
                    Op::LabelAdd {
                        label: format!("p{}", i % 5),
                    },
                )
            })
            .collect(),
        Cmd::Closes(v) => v
            .iter()
            .map(|&i| {
                Mutation::on(
                    ids[i],
                    Op::Close {
                        reason: Some("bench".into()),
                    },
                )
            })
            .collect(),
    }
}
