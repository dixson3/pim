//! Opening a core store from recorded state plus later events (ADR 0021,
//! plan `edn-file-journal`, task `base-state`).
//!
//! Stores are built from generated event sequences that cover every `Op`
//! variant and arrive out of stamp order. A store opened from the exported
//! records and clock of such a store must be indistinguishable from it:
//! equal records, incoming-edge index, clock (store-wide and per
//! namespace) and reported namespaces, and equal identifiers and records
//! for the same further writes. The sequences never reuse an edge id with
//! a changed destination (known issue #14).
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};

use pim_core::authority::ClockState;
use pim_core::{
    ActorId, BaseState, CommandStore, Edge, EdgeId, ExternalRef, Iota, Journal, MemoryJournal,
    Mutation, Namespace, NodeId, NodeRecord, Op, Props, RefId, RefKind, ReplicaId, Result, Store,
    Transactional,
};
use serde_json::json;

const WRITER: &str = "w1";
const SEQUENCES: u64 = 48;

// ---------------------------------------------------------------------------
// Test doubles and generators
// ---------------------------------------------------------------------------

/// A journal that replays in arrival order instead of stamp order, so a
/// store folded from it sees events out of order.
#[derive(Clone, Default)]
struct ArrivalJournal {
    logs: BTreeMap<Namespace, Vec<Iota>>,
}

impl ArrivalJournal {
    fn of(events: &[Iota]) -> Self {
        let mut j = ArrivalJournal::default();
        for e in events {
            j.logs.entry(e.ns.clone()).or_default().push(e.clone());
        }
        j
    }
}

impl Journal for ArrivalJournal {
    fn append(&mut self, ns: &Namespace, iotas: &[Iota]) -> Result<()> {
        if !iotas.is_empty() {
            self.logs
                .entry(ns.clone())
                .or_default()
                .extend_from_slice(iotas);
        }
        Ok(())
    }

    fn replay(&self, ns: &Namespace) -> Result<Vec<Iota>> {
        Ok(self.logs.get(ns).cloned().unwrap_or_default())
    }

    fn namespaces(&self) -> Result<Vec<Namespace>> {
        Ok(self.logs.keys().cloned().collect())
    }
}

/// Deterministic generator (LCG).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = self.below(i + 1);
            items.swap(i, j);
        }
    }
}

const NAMESPACES: [&str; 3] = ["work", "notes", "_config"];
const REPLICAS: [&str; 3] = ["r1", "r2", "r3"];
const LABELS: [&str; 3] = ["p1", "tmp", "blocked"];
const FIELDS: [&str; 3] = ["title", "assignee", "rank"];

/// Builds one event sequence, tracking what it has issued so later events
/// can remove and re-add the same labels, edges and references.
struct Gen {
    rng: Rng,
    lamport: u64,
    events: Vec<Iota>,
    /// Every node id targeted so far, with its namespace. Index 0 is never
    /// tombstoned.
    nodes: Vec<(NodeId, Namespace)>,
    /// Issued edges with their owner's namespace (id and destination fixed).
    edges: Vec<(Namespace, Edge)>,
    /// Issued references with their owner and its namespace.
    refs: Vec<(NodeId, Namespace, ExternalRef)>,
}

impl Gen {
    fn new(seed: u64) -> Self {
        Gen {
            rng: Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03),
            lamport: 0,
            events: Vec::new(),
            nodes: Vec::new(),
            edges: Vec::new(),
            refs: Vec::new(),
        }
    }

    /// A fresh stamp. Lamport values sometimes repeat across replicas, but
    /// a `(lamport, replica)` pair is never issued twice.
    fn emit(&mut self, ns: &Namespace, target: NodeId, op: Op) -> Iota {
        let replica = if self.rng.below(3) == 0 && self.lamport > 0 {
            // Same lamport as the previous event, next replica.
            let prev = self.events.last().expect("lamport > 0");
            let i = REPLICAS
                .iter()
                .position(|r| *r == prev.replica.as_str())
                .unwrap();
            if i + 1 < REPLICAS.len() {
                REPLICAS[i + 1]
            } else {
                self.lamport += 1;
                REPLICAS[0]
            }
        } else {
            self.lamport += 1 + self.rng.below(2) as u64;
            REPLICAS[0]
        };
        let by = match self.rng.below(3) {
            0 => None,
            1 => Some(ActorId::new("alice")),
            _ => Some(ActorId::new("bob")),
        };
        let iota = Iota {
            lamport: self.lamport,
            replica: ReplicaId::new(replica),
            at: 1_000 + self.rng.below(5_000) as i64,
            ns: ns.clone(),
            target,
            by,
            op,
        };
        self.events.push(iota.clone());
        iota
    }

    fn create(&mut self, ns: &str) -> NodeId {
        let ns = Namespace::new(ns);
        let props = match self.rng.below(3) {
            0 => Props::new(),
            1 => Props::from([("title".into(), json!("t"))]),
            _ => Props::from([("title".into(), json!("u")), ("rank".into(), json!(3))]),
        };
        let kind = *self.rng.pick(&["issue", "rule", "note"]);
        let mut iota = self.emit(
            &ns,
            NodeId::ZERO,
            Op::Create {
                kind: kind.into(),
                props,
            },
        );
        iota.target = iota.derived_node_id();
        self.events.last_mut().unwrap().target = iota.target;
        self.nodes.push((iota.target, ns));
        iota.target
    }

    /// A node id that is written to but never created: its record stays a
    /// skeleton.
    fn orphan(&mut self, ns: &str) -> NodeId {
        let mut bytes = [0u8; 32];
        for b in &mut bytes {
            *b = self.rng.below(256) as u8;
        }
        let id = NodeId::from_bytes(bytes);
        self.nodes.push((id, Namespace::new(ns)));
        id
    }

    fn node(&mut self) -> (NodeId, Namespace) {
        let i = self.rng.below(self.nodes.len());
        self.nodes[i].clone()
    }

    fn edge_add(&mut self, from: NodeId, ns: &Namespace, to: NodeId) {
        let ty = *self.rng.pick(&["blocks", "parent", "related"]);
        let props = if self.rng.below(2) == 0 {
            Props::new()
        } else {
            Props::from([("w".into(), json!(self.rng.below(9)))])
        };
        let iota = self.emit(
            ns,
            from,
            Op::EdgeAdd(Edge {
                id: EdgeId::ZERO,
                from,
                to,
                ty: ty.into(),
                props,
            }),
        );
        let id = iota.derived_edge_id();
        let Some(Iota {
            op: Op::EdgeAdd(e), ..
        }) = self.events.last_mut()
        else {
            unreachable!()
        };
        e.id = id;
        let edge = e.clone();
        self.edges.push((ns.clone(), edge));
    }

    fn ref_add(&mut self, owner: NodeId, ns: &Namespace) {
        let (kind, target) = match self.rng.below(3) {
            0 => (RefKind::Url, "https://example.com/a"),
            1 => (RefKind::Path, "/tmp/x"),
            _ => (RefKind::Commit, "deadbeef"),
        };
        let role = (self.rng.below(2) == 0).then(|| "source".to_string());
        let iota = self.emit(
            ns,
            owner,
            Op::RefAdd(ExternalRef {
                id: RefId::ZERO,
                kind,
                target: target.into(),
                role,
            }),
        );
        let id = iota.derived_ref_id();
        let Some(Iota {
            op: Op::RefAdd(r), ..
        }) = self.events.last_mut()
        else {
            unreachable!()
        };
        r.id = id;
        let r = r.clone();
        self.refs.push((owner, ns.clone(), r));
    }

    /// Re-issue an earlier edge unchanged (same id, same destination) at a
    /// new stamp: the re-add after a removal.
    fn edge_readd(&mut self, i: usize) {
        let (ns, edge) = self.edges[i].clone();
        self.emit(&ns, edge.from, Op::EdgeAdd(edge));
    }

    fn edge_remove(&mut self, i: usize) {
        let (ns, edge) = self.edges[i].clone();
        self.emit(&ns, edge.from, Op::EdgeRemove { id: edge.id });
    }

    fn ref_readd(&mut self, i: usize) {
        let (owner, ns, r) = self.refs[i].clone();
        self.emit(&ns, owner, Op::RefAdd(r));
    }

    fn ref_remove(&mut self, i: usize) {
        let (owner, ns, r) = self.refs[i].clone();
        self.emit(&ns, owner, Op::RefRemove { id: r.id });
    }

    fn set(&mut self, id: NodeId, ns: &Namespace, field: &str, null: bool) {
        let value = if null {
            json!(null)
        } else {
            match self.rng.below(3) {
                0 => json!("x"),
                1 => json!(self.rng.below(100)),
                _ => json!({"k": [1, "two"]}),
            }
        };
        self.emit(
            ns,
            id,
            Op::Set {
                field: field.into(),
                value,
            },
        );
    }

    /// One random event on a random node.
    fn step(&mut self) {
        let (id, ns) = self.node();
        match self.rng.below(16) {
            0 => {
                let ns = *self.rng.pick(&NAMESPACES);
                self.create(ns);
            }
            1 | 2 => {
                let field = *self.rng.pick(&FIELDS);
                let null = self.rng.below(3) == 0;
                self.set(id, &ns, field, null);
            }
            3 => {
                let label = *self.rng.pick(&LABELS);
                self.emit(
                    &ns,
                    id,
                    Op::LabelAdd {
                        label: label.into(),
                    },
                );
            }
            4 => {
                let label = *self.rng.pick(&LABELS);
                self.emit(
                    &ns,
                    id,
                    Op::LabelRemove {
                        label: label.into(),
                    },
                );
            }
            5 => {
                let (to, _) = self.node();
                self.edge_add(id, &ns, to);
            }
            6 if !self.edges.is_empty() => {
                let i = self.rng.below(self.edges.len());
                self.edge_remove(i);
            }
            7 if !self.edges.is_empty() => {
                let i = self.rng.below(self.edges.len());
                self.edge_readd(i);
            }
            8 => self.ref_add(id, &ns),
            9 if !self.refs.is_empty() => {
                let i = self.rng.below(self.refs.len());
                self.ref_remove(i);
            }
            10 if !self.refs.is_empty() => {
                let i = self.rng.below(self.refs.len());
                self.ref_readd(i);
            }
            11 => {
                self.emit(
                    &ns,
                    id,
                    Op::Comment {
                        body: "note".into(),
                    },
                );
            }
            12 => {
                let reason = (self.rng.below(2) == 0).then(|| "done".to_string());
                self.emit(&ns, id, Op::Close { reason });
            }
            13 => {
                self.emit(&ns, id, Op::Reopen);
            }
            14 => {
                self.emit(
                    &ns,
                    id,
                    Op::GateResolve {
                        by: ActorId::new("carol"),
                    },
                );
            }
            _ => {
                // Tombstones are rare, and the first node is never one.
                if self.rng.below(4) == 0 && id != self.nodes[0].0 {
                    self.emit(&ns, id, Op::Tombstone);
                }
            }
        }
    }
}

/// One generated sequence, in arrival (shuffled) order. Every sequence
/// starts from a fixed prelude that covers every `Op` variant, removal and
/// re-add of a label, an edge and a reference, a null prop write, close and
/// reopen, a tombstone and a record without a create; random events follow.
fn sequence(seed: u64) -> Vec<Iota> {
    let mut g = Gen::new(seed);
    let a = g.create("work");
    let b = g.create("work");
    let c = g.create("notes");
    let d = g.create("_config");
    let work = Namespace::new("work");
    let notes = Namespace::new("notes");

    g.set(a, &work, "assignee", false);
    g.set(a, &work, "assignee", true);
    g.set(a, &work, "title", false);
    for label in ["tmp", "p1"] {
        g.emit(
            &work,
            a,
            Op::LabelAdd {
                label: label.into(),
            },
        );
    }
    g.emit(
        &work,
        a,
        Op::LabelRemove {
            label: "tmp".into(),
        },
    );
    g.emit(
        &work,
        a,
        Op::LabelAdd {
            label: "tmp".into(),
        },
    );
    g.edge_add(a, &work, b);
    g.edge_add(b, &work, c);
    g.edge_add(c, &notes, a);
    g.edge_remove(0);
    g.edge_readd(0);
    g.edge_remove(1);
    g.ref_add(a, &work);
    g.ref_add(c, &notes);
    g.ref_remove(0);
    g.ref_readd(0);
    g.ref_remove(1);
    g.emit(&work, b, Op::Comment { body: "one".into() });
    g.emit(
        &work,
        b,
        Op::Close {
            reason: Some("done".into()),
        },
    );
    g.emit(&work, b, Op::Reopen);
    g.emit(&notes, c, Op::Close { reason: None });
    g.emit(
        &notes,
        c,
        Op::GateResolve {
            by: ActorId::new("carol"),
        },
    );
    g.emit(&Namespace::new("_config"), d, Op::Tombstone);
    // A record that never gets a create.
    let ghost = g.orphan("notes");
    g.emit(
        &notes,
        ghost,
        Op::LabelAdd {
            label: "early".into(),
        },
    );
    g.set(ghost, &notes, "title", false);

    for _ in 0..40 + g.rng.below(60) {
        g.step();
    }

    let Gen {
        mut rng,
        mut events,
        ..
    } = g;
    rng.shuffle(&mut events);
    events
}

fn variant(op: &Op) -> &'static str {
    match op {
        Op::Create { .. } => "create",
        Op::Set { .. } => "set",
        Op::Close { .. } => "close",
        Op::Reopen => "reopen",
        Op::Tombstone => "tombstone",
        Op::EdgeAdd(_) => "edge_add",
        Op::EdgeRemove { .. } => "edge_remove",
        Op::LabelAdd { .. } => "label_add",
        Op::LabelRemove { .. } => "label_remove",
        Op::RefAdd(_) => "ref_add",
        Op::RefRemove { .. } => "ref_remove",
        Op::Comment { .. } => "comment",
        Op::GateResolve { .. } => "gate_resolve",
    }
}

// ---------------------------------------------------------------------------
// Observations
// ---------------------------------------------------------------------------

fn writer() -> ReplicaId {
    ReplicaId::new(WRITER)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

/// The incoming-edge index, read through the projection.
fn incoming<J: Journal>(s: &Store<J>) -> BTreeMap<NodeId, Vec<Edge>> {
    s.projection()
        .records()
        .map(|r| {
            (
                r.node.id,
                s.projection().edges_in(&r.node.id).cloned().collect(),
            )
        })
        .filter(|(_, v): &(_, Vec<Edge>)| !v.is_empty())
        .collect()
}

/// Everything the task compares between two stores.
#[derive(Debug, PartialEq)]
struct Observed {
    records: Vec<NodeRecord>,
    incoming: BTreeMap<NodeId, Vec<Edge>>,
    clock: ClockState,
    namespaces: Vec<Namespace>,
}

fn observe<J: Journal>(s: &Store<J>) -> Observed {
    Observed {
        records: s.projection().records().cloned().collect(),
        incoming: incoming(s),
        clock: s.clock().state(),
        namespaces: s.journal_namespaces().unwrap(),
    }
}

/// Replace every wall-clock field set at or after `since` (that is, by the
/// batch under test) with a marker, leaving earlier ones alone.
fn without_wall_clock(mut o: Observed, since: i64) -> Observed {
    let mark = |t: &mut i64| {
        if *t >= since {
            *t = -1;
        }
    };
    for r in &mut o.records {
        mark(&mut r.node.created_at);
        mark(&mut r.node.updated_at);
        if let Some(t) = &mut r.node.closed_at {
            mark(t);
        }
        for c in &mut r.node.comments {
            mark(&mut c.at);
        }
    }
    o
}

fn assert_same<J: Journal, K: Journal>(a: &Store<J>, b: &Store<K>, what: &str) {
    // The projection compares records and the incoming-edge index.
    assert_eq!(a.projection(), b.projection(), "{what}: projection");
    assert_eq!(observe(a), observe(b), "{what}");
}

/// Identifiers a batch produced: created node ids, and the edge and
/// reference ids found on those nodes and on the nodes the batch touched.
#[derive(Debug, PartialEq)]
struct Issued {
    nodes: Vec<NodeId>,
    edges: Vec<EdgeId>,
    refs: Vec<RefId>,
}

/// The same further writes for any store: implicit applies in two
/// namespaces, a multi-namespace transaction, and writes to nodes that
/// already existed. Covers every op the store admits.
fn further_batch<J: Journal>(s: &mut Store<J>) -> Issued {
    let work = Namespace::new("work");
    let notes = Namespace::new("notes");
    let fresh = Namespace::new("fresh");
    // Nodes that already exist and can still be written: the same in both
    // stores under comparison.
    let live: Vec<(NodeId, Namespace)> = s
        .projection()
        .nodes()
        .filter(|n| !n.tombstoned)
        .map(|n| (n.id, n.ns.clone()))
        .collect();
    let removable: Option<(NodeId, Namespace, EdgeId)> = s
        .projection()
        .nodes()
        .filter(|n| !n.tombstoned)
        .find_map(|n| n.edges_out.first().map(|e| (n.id, n.ns.clone(), e.id)));
    assert!(!live.is_empty());

    let mut nodes = Vec::new();
    let created = s
        .apply(
            &work,
            vec![
                Mutation::create("issue", Props::from([("title".into(), json!("n1"))])).by("dana"),
                Mutation::create("issue", Props::new()),
                Mutation::create("rule", Props::new()),
            ],
        )
        .unwrap()
        .created;
    let [x, y, z] = created[..] else {
        panic!("expected three creates")
    };
    nodes.extend(&created);

    let (old, old_ns) = live[0].clone();
    s.apply(
        &work,
        vec![
            Mutation::on(
                x,
                Op::Set {
                    field: "assignee".into(),
                    value: json!("dana"),
                },
            ),
            Mutation::on(
                x,
                Op::Set {
                    field: "assignee".into(),
                    value: json!(null),
                },
            ),
            Mutation::on(x, Op::LabelAdd { label: "p1".into() }),
            Mutation::on(x, Op::LabelAdd { label: "p2".into() }),
            Mutation::on(x, Op::LabelRemove { label: "p1".into() }),
            Mutation::edge_add(x, y, "blocks", Props::new()),
            Mutation::edge_add(y, old, "related", Props::from([("w".into(), json!(2))])),
            Mutation::ref_add(x, RefKind::Url, "https://example.com/n", None),
            Mutation::ref_add(y, RefKind::Path, "/tmp/n", Some("source".into())),
            Mutation::on(
                y,
                Op::Comment {
                    body: "later".into(),
                },
            )
            .by("erin"),
            Mutation::on(
                y,
                Op::Close {
                    reason: Some("done".into()),
                },
            ),
            Mutation::on(y, Op::Reopen),
            Mutation::on(
                x,
                Op::Close {
                    reason: Some("wontfix".into()),
                },
            ),
            Mutation::on(
                z,
                Op::GateResolve {
                    by: ActorId::new("carol"),
                },
            ),
            Mutation::on(z, Op::Tombstone),
        ],
    )
    .unwrap();

    // Remove what was just added, then add it again.
    let eid = s.get(&x).unwrap().edges_out[0].id;
    let rid = s.get(&x).unwrap().refs[0].id;
    s.apply(
        &work,
        vec![
            Mutation::on(x, Op::EdgeRemove { id: eid }),
            Mutation::on(x, Op::RefRemove { id: rid }),
            Mutation::edge_add(x, y, "blocks", Props::new()),
            Mutation::ref_add(x, RefKind::Url, "https://example.com/n", None),
        ],
    )
    .unwrap();

    // Writes to state that came from before the batch.
    let mut on_old = vec![
        Mutation::on(
            old,
            Op::Set {
                field: "title".into(),
                value: json!("renamed"),
            },
        ),
        Mutation::on(
            old,
            Op::LabelAdd {
                label: "seen".into(),
            },
        ),
        Mutation::on(
            old,
            Op::Comment {
                body: "after".into(),
            },
        ),
        Mutation::ref_add(old, RefKind::Commit, "cafe", None),
    ];
    if let Some((from, ns, id)) = &removable
        && ns == &old_ns
    {
        on_old.push(Mutation::on(*from, Op::EdgeRemove { id: *id }));
    }
    s.apply(&old_ns, on_old).unwrap();

    // One command across namespaces, one of them new to the store.
    s.begin().unwrap();
    let a = s
        .apply(&notes, vec![Mutation::create("note", Props::new())])
        .unwrap()
        .created[0];
    let b = s
        .apply(&fresh, vec![Mutation::create("note", Props::new())])
        .unwrap()
        .created[0];
    s.apply(
        &notes,
        vec![Mutation::edge_add(a, b, "related", Props::new())],
    )
    .unwrap();
    s.commit().unwrap();
    nodes.extend([a, b]);

    let mut edges = Vec::new();
    let mut refs = Vec::new();
    for id in nodes.iter().chain([&old]) {
        let n = s.get(id).unwrap();
        edges.extend(n.edges_out.iter().map(|e| e.id));
        refs.extend(n.refs.iter().map(|r| r.id));
    }
    Issued { nodes, edges, refs }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[test]
fn generated_sequences_cover_every_op_out_of_order() {
    let all: BTreeSet<&str> = [
        "create",
        "set",
        "close",
        "reopen",
        "tombstone",
        "edge_add",
        "edge_remove",
        "label_add",
        "label_remove",
        "ref_add",
        "ref_remove",
        "comment",
        "gate_resolve",
    ]
    .into();
    for seed in 0..SEQUENCES {
        let events = sequence(seed);
        let seen: BTreeSet<&str> = events.iter().map(|e| variant(&e.op)).collect();
        assert_eq!(seen, all, "seed {seed}");
        assert!(
            events.iter().any(|e| matches!(
                &e.op,
                Op::Set { value, .. } if value.is_null()
            )),
            "seed {seed}: null prop write"
        );
        // Arrival order is not stamp order.
        assert!(
            events.windows(2).any(|w| w[0].stamp() > w[1].stamp()),
            "seed {seed}: out of order"
        );
        // No stamp is issued twice.
        let stamps: BTreeSet<_> = events.iter().map(Iota::stamp).collect();
        assert_eq!(stamps.len(), events.len(), "seed {seed}");
        // An edge id always names the same destination (issue #14).
        let mut to: BTreeMap<EdgeId, NodeId> = BTreeMap::new();
        for e in &events {
            if let Op::EdgeAdd(edge) = &e.op {
                assert_eq!(*to.entry(edge.id).or_insert(edge.to), edge.to);
            }
        }

        let s = Store::open(ArrivalJournal::of(&events), writer()).unwrap();
        let records: Vec<&NodeRecord> = s.projection().records().collect();
        assert!(records.iter().any(|r| r.node.tombstoned), "seed {seed}");
        assert!(records.iter().any(|r| !r.is_created()), "seed {seed}");
        // The same events in stamp order give the same state.
        let mut sorted = MemoryJournal::new();
        for e in &events {
            sorted.append(&e.ns, std::slice::from_ref(e)).unwrap();
        }
        let in_order = Store::open(sorted, writer()).unwrap();
        assert_same(&s, &in_order, &format!("seed {seed}: stamp order"));
    }
}

#[test]
fn clock_tracks_each_namespace_on_replay_and_on_commit() {
    for seed in 0..SEQUENCES {
        let events = sequence(seed);
        let s = Store::open(ArrivalJournal::of(&events), writer()).unwrap();
        let mut expected = ClockState::default();
        for e in &events {
            expected.lamport = expected.lamport.max(e.lamport);
            let cur = expected.namespaces.entry(e.ns.clone()).or_default();
            *cur = (*cur).max(e.lamport);
        }
        assert_eq!(s.clock().state(), expected, "seed {seed}");
    }

    // A store built by commits, and a store opened over its journal.
    let mut s = Store::new(MemoryJournal::new(), writer());
    assert_eq!(s.clock().state(), ClockState::default());
    let work = Namespace::new("work");
    let cfg = Namespace::new("_config");
    let a = s
        .apply(&work, vec![Mutation::create("issue", Props::new())])
        .unwrap()
        .created[0];
    s.apply(&cfg, vec![Mutation::create("binding", Props::new())])
        .unwrap();
    s.apply(&work, vec![Mutation::on(a, Op::Reopen)]).unwrap();
    assert_eq!(s.clock().namespace_lamport(&work), Some(3));
    assert_eq!(s.clock().namespace_lamport(&cfg), Some(2));
    assert_eq!(s.clock().namespace_lamport(&Namespace::new("other")), None);

    // A rejected batch and a rolled-back transaction advance nothing.
    let before = s.clock().state();
    s.apply(
        &Namespace::new("other"),
        vec![
            Mutation::create("issue", Props::new()),
            Mutation::on(NodeId::from_bytes([9; 32]), Op::Reopen),
        ],
    )
    .unwrap_err();
    assert_eq!(s.clock().state(), before);
    s.begin().unwrap();
    s.apply(
        &Namespace::new("other"),
        vec![Mutation::create("issue", Props::new())],
    )
    .unwrap();
    assert_eq!(
        s.clock().namespace_lamport(&Namespace::new("other")),
        Some(4)
    );
    // The export is the committed state.
    assert_eq!(s.base_state().clock, before);
    assert_eq!(s.base_state().records.len(), 2);
    s.rollback().unwrap();
    assert_eq!(s.clock().state(), before);

    // A committed transaction advances every namespace it wrote.
    s.begin().unwrap();
    s.apply(&cfg, vec![Mutation::create("binding", Props::new())])
        .unwrap();
    s.apply(
        &Namespace::new("other"),
        vec![Mutation::create("issue", Props::new())],
    )
    .unwrap();
    s.commit().unwrap();
    let state = s.clock().state();
    assert_eq!(state.lamport, 5);
    assert_eq!(
        state.namespaces,
        BTreeMap::from([(cfg, 4), (Namespace::new("other"), 5), (work, 3),])
    );

    let reopened = Store::open(s.journal().clone(), writer()).unwrap();
    assert_eq!(reopened.clock().state(), state);
    assert_same(&s, &reopened, "store opened over the journal");
}

#[test]
fn store_opened_from_exported_state_equals_the_original() {
    for seed in 0..SEQUENCES {
        let events = sequence(seed);
        let mut original = Store::open(ArrivalJournal::of(&events), writer()).unwrap();

        // Export, import, export is byte-identical.
        let base = original.base_state();
        let text = base.to_json().unwrap();
        let imported = BaseState::from_json(&text).unwrap();
        assert_eq!(imported, base, "seed {seed}");
        assert_eq!(imported.to_json().unwrap(), text, "seed {seed}");
        assert_eq!(base.records.len(), original.projection().records().count());

        let mut opened =
            Store::open_with_base(ArrivalJournal::default(), writer(), imported).unwrap();
        assert_same(&original, &opened, &format!("seed {seed}: opened"));
        assert_eq!(opened.base_state().to_json().unwrap(), text, "seed {seed}");

        // Rebuild keeps the base records, clock and namespaces.
        opened.rebuild().unwrap();
        assert_same(&original, &opened, &format!("seed {seed}: rebuilt"));
        assert_eq!(opened.base_state().to_json().unwrap(), text, "seed {seed}");

        // The same further writes give the same identifiers and records.
        let since = now_ms();
        let issued = further_batch(&mut original);
        assert_eq!(
            further_batch(&mut opened),
            issued,
            "seed {seed}: identifiers"
        );
        assert!(!issued.edges.is_empty() && !issued.refs.is_empty());
        assert_eq!(
            without_wall_clock(observe(&original), since),
            without_wall_clock(observe(&opened), since),
            "seed {seed}: after further writes"
        );

        // Rebuild after writing: base plus the journal's later events.
        let before = observe(&opened);
        opened.rebuild().unwrap();
        assert_eq!(
            observe(&opened),
            before,
            "seed {seed}: rebuilt after writes"
        );
        original.rebuild().unwrap();
        assert_eq!(
            without_wall_clock(observe(&original), since),
            without_wall_clock(observe(&opened), since),
            "seed {seed}: both rebuilt"
        );
    }
}

#[test]
fn base_plus_later_events_equals_the_whole_history() {
    for seed in 0..SEQUENCES {
        let events = sequence(seed);
        let whole = Store::open(ArrivalJournal::of(&events), writer()).unwrap();
        for cut in [0, 1, events.len() / 3, events.len() / 2, events.len()] {
            let (early, late) = events.split_at(cut);
            let base = Store::open(ArrivalJournal::of(early), writer())
                .unwrap()
                .base_state();
            let base = BaseState::from_json(&base.to_json().unwrap()).unwrap();
            let mut split =
                Store::open_with_base(ArrivalJournal::of(late), writer(), base).unwrap();
            assert_same(&whole, &split, &format!("seed {seed} cut {cut}"));
            split.rebuild().unwrap();
            assert_same(&whole, &split, &format!("seed {seed} cut {cut}: rebuilt"));

            // Compressing again (base of a base-opened store) changes nothing.
            let again =
                Store::open_with_base(ArrivalJournal::default(), writer(), split.base_state())
                    .unwrap();
            assert_same(&whole, &again, &format!("seed {seed} cut {cut}: again"));
        }
    }
}

#[test]
fn base_namespaces_are_reported_without_journal_events() {
    let events = sequence(7);
    let original = Store::open(ArrivalJournal::of(&events), writer()).unwrap();
    let expected: Vec<Namespace> = NAMESPACES
        .iter()
        .map(|n| Namespace::new(*n))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    assert_eq!(original.journal_namespaces().unwrap(), expected);

    let opened =
        Store::open_with_base(MemoryJournal::new(), writer(), original.base_state()).unwrap();
    assert!(opened.journal().namespaces().unwrap().is_empty());
    assert_eq!(opened.journal_namespaces().unwrap(), expected);
    assert_eq!(opened.namespaces().unwrap(), expected);
}

#[test]
fn a_base_is_refused_when_it_is_malformed_or_late() {
    let events = sequence(3);
    let original = Store::open(ArrivalJournal::of(&events), writer()).unwrap();
    let base = original.base_state();

    let mut repeated = base.clone();
    repeated.records.push(base.records[0].clone());
    let err = Store::open_with_base(MemoryJournal::new(), writer(), repeated)
        .err()
        .unwrap();
    assert_eq!(err.code(), "invalid_args");

    // A store that already has state cannot take a base.
    let err = Store::open(ArrivalJournal::of(&events), writer())
        .unwrap()
        .with_base(base.clone())
        .err()
        .unwrap();
    assert_eq!(err.code(), "conflict");
    let err = Store::new(MemoryJournal::new(), writer())
        .with_base(base.clone())
        .unwrap()
        .with_base(base.clone())
        .err()
        .unwrap();
    assert_eq!(err.code(), "conflict");

    // An unknown field anywhere in the exported text is refused.
    let mut v = base.to_value().unwrap();
    v["records"][0]["node"]["extra"] = json!(true);
    assert_eq!(
        BaseState::from_value(&v).unwrap_err().code(),
        "invalid_args"
    );
    let mut v = base.to_value().unwrap();
    v["records"][0]["extra"] = json!(true);
    assert_eq!(
        BaseState::from_value(&v).unwrap_err().code(),
        "invalid_args"
    );
}

/// Opening an existing store is unchanged: no base, the journal alone.
#[test]
fn existing_open_paths_are_unchanged() {
    let events = sequence(11);
    let journal = ArrivalJournal::of(&events);
    let mut s = Store::new(journal.clone(), writer());
    assert!(s.projection().records().next().is_none());
    assert_eq!(s.clock().state(), ClockState::default());
    s.rebuild().unwrap();
    let opened = Store::open(journal, writer()).unwrap();
    assert_same(&s, &opened, "new + rebuild vs open");
    assert_eq!(
        opened.journal_namespaces().unwrap(),
        opened.journal().namespaces().unwrap()
    );
}
