//! Rule-layer probe (plan-001 Issue 3.4, risk R4).
//!
//! The provenance app's rules (`apps/compat/provenance.toml`, the pre-EDN
//! TOML kept as a compatibility fixture) are evaluated three ways against one set
//! of fixtures:
//!
//! * **toml** — the AppSpec validator in `pim-core`, enforced by
//!   `Store::apply` (plus core's blocking-cycle check);
//! * **ascent** — the same rules as a compile-time Datalog program
//!   (`src/ascent_engine.rs`, feature `ascent`);
//! * **rhai** — the same rules as a runtime-loaded script
//!   (`rules/provenance.rhai`, feature `rhai`).
//!
//! A fixture is a base graph plus one probe batch. The toml engine applies
//! the probe to a spec-attached store and reads the rejection. The rule
//! engines apply it to a plain store (no spec, no cycle check), extract
//! [`Facts`] before and after, and reject iff the post-state has a
//! violation the pre-state did not (an invariant check over the scratch
//! projection — exactly how a rule layer would sit inside `Store::apply`).
//! Status transitions are checked from `pre_status -> status`.

use std::collections::{BTreeMap, BTreeSet};

use pim_core::{
    AppSpec, MemoryJournal, Mutation, Namespace, NodeId, Op, Projection, Props, RefKind, ReplicaId,
    Store,
};
use serde_json::{Value, json};

#[cfg(feature = "ascent")]
pub mod ascent_engine;
#[cfg(feature = "rhai")]
pub mod rhai_engine;

/// `apps/compat/provenance.toml`: the pre-EDN provenance TOML, kept as a
/// compatibility fixture (the authoritative source is
/// `apps/provenance.app.edn`; it compiles to the same AppSpec, checked in
/// pim-document's `appdef` tests). This crate depends only on pim-core, so
/// it reads the TOML directly.
pub const PROVENANCE_TOML: &str = include_str!("../../../apps/compat/provenance.toml");

/// Rule catalogue: every provenance rule, by probe id.
pub const RULES: &[(&str, &str)] = &[
    ("P1", "node kind is claim / source / evidence"),
    (
        "P2",
        "required props: claim.statement, source.title, evidence.summary",
    ),
    ("P3", "supports / refutes carry a confidence"),
    (
        "P3B",
        "edge endpoint kinds (supports/refutes -> claim, cites -> source, derived-from claim -> claim)",
    ),
    ("P3C", "edge type is declared"),
    ("P4", "confidence is a number in [0, 1]"),
    ("P5", "claim status machine + declared statuses"),
    (
        "P6",
        "a cited source carries >= 1 ExternalRef (cross-object)",
    ),
    (
        "P7",
        "one evidence may not both support and refute one claim (cross-edge)",
    ),
    (
        "P8",
        "accepted claim needs a support >= 0.7 and no stronger refutation (guard over edges)",
    ),
    (
        "P9",
        "derived: best support / best refutation per claim (aggregation)",
    ),
    ("P10", "label sets: declared values, applies_to, exclusive"),
    ("P11", "derived-from is acyclic"),
];

/// Rules each engine is expected to express. P9 is a derivation, not a
/// rejection; it is compared through [`Engine::derive`].
pub fn expressible(engine: &str) -> BTreeSet<&'static str> {
    let all: BTreeSet<&str> = RULES.iter().map(|r| r.0).collect();
    match engine {
        "toml" => ["P1", "P2", "P3", "P3B", "P3C", "P5", "P10", "P11"]
            .into_iter()
            .collect(),
        _ => all,
    }
}

/// One rule violation: rule id and a human subject.
pub type Violation = (String, String);

/// Per-claim derived values: (best support, best refutation), in
/// thousandths, keyed by statement.
pub type Derived = BTreeMap<String, (Option<i64>, Option<i64>)>;

/// A node, flattened for rule engines.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeFact {
    /// Stable display name: the first of `statement` / `title` / `summary`,
    /// else the short id. Fixtures make it unique.
    pub name: String,
    /// Kind.
    pub kind: String,
    /// Effective status after the probe.
    pub status: String,
    /// Effective status before the probe (== `status` for pre-state facts
    /// and new nodes).
    pub pre_status: String,
    /// Names of non-null props.
    pub props: BTreeSet<String>,
    /// `(set, value)` for every `set:value` label.
    pub labels: Vec<(String, String)>,
    /// Number of ExternalRefs.
    pub refs: usize,
}

/// An edge, flattened for rule engines.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeFact {
    /// Display id `ty:from->to`.
    pub id: String,
    /// Source node name.
    pub from: String,
    /// Target node name.
    pub to: String,
    /// Edge type.
    pub ty: String,
    /// Raw `confidence` prop (`Null` when absent).
    pub confidence: Value,
}

/// The graph handed to a rule engine.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// Nodes.
    pub nodes: Vec<NodeFact>,
    /// Edges.
    pub edges: Vec<EdgeFact>,
}

fn node_name(proj: &Projection, id: &NodeId) -> String {
    proj.get(id)
        .and_then(|n| {
            ["statement", "title", "summary"]
                .iter()
                .find_map(|p| n.props.get(*p).and_then(Value::as_str))
        })
        .map(str::to_string)
        .unwrap_or_else(|| id.short())
}

impl Facts {
    /// Facts of `post`; `pre` supplies `pre_status` (pass `post` itself for
    /// a state with no transition).
    pub fn extract(pre: &Projection, post: &Projection, ns: &Namespace) -> Facts {
        let mut facts = Facts::default();
        for n in post.nodes().filter(|n| &n.ns == ns && !n.tombstoned) {
            let status = AppSpec::effective_status(n).to_string();
            let pre_status = pre
                .get(&n.id)
                .map(|p| AppSpec::effective_status(p).to_string())
                .unwrap_or_else(|| status.clone());
            facts.nodes.push(NodeFact {
                name: node_name(post, &n.id),
                kind: n.kind.clone(),
                status,
                pre_status,
                props: n
                    .props
                    .iter()
                    .filter(|(_, v)| !v.is_null())
                    .map(|(k, _)| k.clone())
                    .collect(),
                labels: n
                    .labels
                    .iter()
                    .filter_map(|l| l.split_once(':'))
                    .map(|(s, v)| (s.to_string(), v.to_string()))
                    .collect(),
                refs: n.refs.len(),
            });
            for e in &n.edges_out {
                let (from, to) = (node_name(post, &e.from), node_name(post, &e.to));
                facts.edges.push(EdgeFact {
                    id: format!("{}:{from}->{to}", e.ty),
                    from,
                    to,
                    ty: e.ty.clone(),
                    confidence: e.props.get("confidence").cloned().unwrap_or(Value::Null),
                });
            }
        }
        facts
    }
}

/// A rule engine over [`Facts`].
pub trait Engine {
    /// Engine name.
    fn name(&self) -> &'static str;
    /// Every violation in `facts`.
    fn violations(&self, facts: &Facts) -> BTreeSet<Violation>;
    /// Per-claim derived values (P9).
    fn derive(&self, facts: &Facts) -> Derived;
}

// ------------------------------------------------------------- fixtures --

/// Names of base-graph nodes.
pub type Fx = BTreeMap<&'static str, NodeId>;

/// One probe: name, batch builder, expected rule (or `None` = allowed).
pub struct Probe {
    /// Case name.
    pub name: &'static str,
    /// Builds the probe batch against the base graph.
    pub build: fn(&Fx) -> Vec<Mutation>,
    /// Rule the batch must violate, or `None`.
    pub expect: Option<&'static str>,
}

fn props(pairs: &[(&str, Value)]) -> Props {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect()
}

fn conf(c: Value) -> Props {
    props(&[("confidence", c)])
}

fn edge(from: NodeId, to: NodeId, ty: &str, p: Props) -> Mutation {
    Mutation::edge_add(from, to, ty, p)
}

fn set_status(n: NodeId, s: &str) -> Mutation {
    Mutation::on(
        n,
        Op::Set {
            field: "status".into(),
            value: json!(s),
        },
    )
}

fn label(n: NodeId, l: &str) -> Mutation {
    Mutation::on(n, Op::LabelAdd { label: l.into() })
}

fn ns() -> Namespace {
    Namespace::default()
}

/// The parsed provenance spec.
pub fn spec() -> &'static AppSpec {
    static SPEC: std::sync::OnceLock<AppSpec> = std::sync::OnceLock::new();
    SPEC.get_or_init(|| AppSpec::from_toml(PROVENANCE_TOML).expect("provenance.toml loads"))
}

/// Apply `muts` in the default namespace. On a store without a spec the
/// spec's *defaulting* (initial status on create) is still applied, so both
/// paths build identical graphs (and identical content ids); no rule is
/// checked.
pub fn apply(
    s: &mut Store<MemoryJournal>,
    mut muts: Vec<Mutation>,
) -> pim_core::Result<pim_core::ApplyReport> {
    if s.appspec().is_none() {
        for m in &mut muts {
            spec().prepare_op(&mut m.op);
        }
    }
    s.apply(&ns(), muts)
}

/// Build the base graph in `s` (valid under `provenance.toml` and under
/// every rule in [`RULES`]).
///
/// * claims c1 (supported 0.8 by e1), c2 (derived from c1, refuted 0.4 by
///   e2), c3 (retracted), c4 (supported 0.75 by e3, refuted 0.9 by e2);
/// * sources s1 (has an ExternalRef) and s0 (none); e1 cites s1.
pub fn base(s: &mut Store<MemoryJournal>) -> Fx {
    let mut fx = Fx::new();
    let mut mk = |s: &mut Store<MemoryJournal>, key: &'static str, kind: &str, prop: &str| {
        let id = apply(
            s,
            vec![Mutation::create(kind, props(&[(prop, json!(key))]))],
        )
        .unwrap()
        .created[0];
        fx.insert(key, id);
        id
    };
    let c1 = mk(s, "c1", "claim", "statement");
    let c2 = mk(s, "c2", "claim", "statement");
    let c3 = mk(s, "c3", "claim", "statement");
    let c4 = mk(s, "c4", "claim", "statement");
    let s1 = mk(s, "s1", "source", "title");
    mk(s, "s0", "source", "title");
    let e1 = mk(s, "e1", "evidence", "summary");
    let e2 = mk(s, "e2", "evidence", "summary");
    let e3 = mk(s, "e3", "evidence", "summary");
    apply(
        s,
        vec![
            Mutation::ref_add(s1, RefKind::Url, "https://example.com/paper", None),
            label(e1, "evidence:observation"),
            label(s1, "source:paper"),
            edge(e1, c1, "supports", conf(json!(0.8))),
            edge(c2, c1, "derived-from", Props::new()),
            edge(e2, c2, "refutes", conf(json!(0.4))),
            edge(e3, c4, "supports", conf(json!(0.75))),
            edge(e2, c4, "refutes", conf(json!(0.9))),
            edge(e1, s1, "cites", Props::new()),
            set_status(c3, "retracted"),
        ],
    )
    .unwrap();
    fx
}

/// Expected P9 values on the base graph.
pub fn expected_derived() -> Derived {
    BTreeMap::from([
        ("c1".to_string(), (Some(800), None)),
        ("c2".to_string(), (None, Some(400))),
        ("c3".to_string(), (None, None)),
        ("c4".to_string(), (Some(750), Some(900))),
    ])
}

/// The probe table.
pub fn probes() -> Vec<Probe> {
    vec![
        // allowed
        Probe {
            name: "create claim with statement",
            build: |_| {
                vec![Mutation::create(
                    "claim",
                    props(&[("statement", json!("new"))]),
                )]
            },
            expect: None,
        },
        Probe {
            name: "evidence supports c2 at 0.5",
            build: |f| vec![edge(f["e1"], f["c2"], "supports", conf(json!(0.5)))],
            expect: None,
        },
        Probe {
            name: "accept c1 (support 0.8)",
            build: |f| vec![set_status(f["c1"], "accepted")],
            expect: None,
        },
        Probe {
            name: "c1 cites s1 (has ref)",
            build: |f| vec![edge(f["c1"], f["s1"], "cites", Props::new())],
            expect: None,
        },
        Probe {
            name: "s0 gains a ref, then is cited",
            build: |f| {
                vec![
                    Mutation::ref_add(f["s0"], RefKind::Commit, "abc123", None),
                    edge(f["c1"], f["s0"], "cites", Props::new()),
                ]
            },
            expect: None,
        },
        Probe {
            name: "confidence bounds inclusive (0 and 1)",
            build: |f| {
                vec![
                    edge(f["e3"], f["c1"], "supports", conf(json!(1))),
                    edge(f["e3"], f["c2"], "refutes", conf(json!(0))),
                ]
            },
            expect: None,
        },
        // P1-P3C, P5, P10, P11: expressible in TOML
        Probe {
            name: "unknown kind",
            build: |_| {
                vec![Mutation::create(
                    "fact",
                    props(&[("statement", json!("x"))]),
                )]
            },
            expect: Some("P1"),
        },
        Probe {
            name: "claim without statement",
            build: |_| vec![Mutation::create("claim", props(&[("note", json!("x"))]))],
            expect: Some("P2"),
        },
        Probe {
            name: "supports without confidence",
            build: |f| vec![edge(f["e1"], f["c2"], "supports", Props::new())],
            expect: Some("P3"),
        },
        Probe {
            name: "supports pointing at evidence",
            build: |f| vec![edge(f["c1"], f["e2"], "supports", conf(json!(0.5)))],
            expect: Some("P3B"),
        },
        Probe {
            name: "cites pointing at a claim",
            build: |f| vec![edge(f["e1"], f["c2"], "cites", Props::new())],
            expect: Some("P3B"),
        },
        Probe {
            name: "unknown edge type",
            build: |f| vec![edge(f["e1"], f["c1"], "qualifies", Props::new())],
            expect: Some("P3C"),
        },
        Probe {
            name: "retracted -> contested",
            build: |f| vec![set_status(f["c3"], "contested")],
            expect: Some("P5"),
        },
        Probe {
            name: "undeclared claim status",
            build: |f| vec![set_status(f["c1"], "maybe")],
            expect: Some("P5"),
        },
        Probe {
            name: "close a claim (no closed status)",
            build: |f| vec![Mutation::on(f["c2"], Op::Close { reason: None })],
            expect: Some("P5"),
        },
        Probe {
            name: "second evidence type",
            build: |f| vec![label(f["e1"], "evidence:experiment")],
            expect: Some("P10"),
        },
        Probe {
            name: "evidence label on a claim",
            build: |f| vec![label(f["c1"], "evidence:observation")],
            expect: Some("P10"),
        },
        Probe {
            name: "undeclared source type",
            build: |f| vec![label(f["s0"], "source:rumour")],
            expect: Some("P10"),
        },
        Probe {
            name: "derived-from cycle",
            build: |f| vec![edge(f["c1"], f["c2"], "derived-from", Props::new())],
            expect: Some("P11"),
        },
        // R4: not expressible in TOML
        Probe {
            name: "confidence is a string",
            build: |f| vec![edge(f["e1"], f["c2"], "supports", conf(json!("high")))],
            expect: Some("P4"),
        },
        Probe {
            name: "confidence above 1",
            build: |f| vec![edge(f["e1"], f["c2"], "supports", conf(json!(1.7)))],
            expect: Some("P4"),
        },
        Probe {
            name: "confidence below 0",
            build: |f| vec![edge(f["e3"], f["c2"], "refutes", conf(json!(-0.1)))],
            expect: Some("P4"),
        },
        Probe {
            name: "cite a source with no ExternalRef",
            build: |f| vec![edge(f["c1"], f["s0"], "cites", Props::new())],
            expect: Some("P6"),
        },
        Probe {
            name: "e1 refutes the claim it supports",
            build: |f| vec![edge(f["e1"], f["c1"], "refutes", conf(json!(0.3)))],
            expect: Some("P7"),
        },
        Probe {
            name: "accept c2 (no support)",
            build: |f| vec![set_status(f["c2"], "accepted")],
            expect: Some("P8"),
        },
        Probe {
            name: "accept c4 (refuted 0.9 > support 0.75)",
            build: |f| vec![set_status(f["c4"], "accepted")],
            expect: Some("P8"),
        },
        Probe {
            name: "weak support then accept (0.5 < 0.7)",
            build: |f| {
                vec![
                    edge(f["e3"], f["c2"], "supports", conf(json!(0.5))),
                    set_status(f["c2"], "accepted"),
                ]
            },
            expect: Some("P8"),
        },
    ]
}

// --------------------------------------------------------------- harness --

fn plain_store() -> Store<MemoryJournal> {
    Store::new(MemoryJournal::new(), ReplicaId::new("probe"))
        .with_blocking_edge_types(BTreeSet::new())
}

/// Rules a TOML rejection maps to.
pub fn toml_rule(err: &pim_core::Error) -> Option<&'static str> {
    use pim_core::appspec::*;
    if err.code() == "conflict" {
        return Some("P11");
    }
    Some(match err.appspec_rule()? {
        RULE_UNKNOWN_KIND => "P1",
        RULE_MISSING_REQUIRED_PROP => "P2",
        RULE_MISSING_EDGE_PROP => "P3",
        RULE_EDGE_KIND_NOT_ALLOWED => "P3B",
        RULE_UNKNOWN_EDGE_TYPE => "P3C",
        RULE_UNKNOWN_STATUS | RULE_ILLEGAL_TRANSITION => "P5",
        RULE_UNKNOWN_LABEL_VALUE | RULE_EXCLUSIVE_LABEL_SET | RULE_LABEL_SET_NOT_APPLICABLE => {
            "P10"
        }
        _ => return None,
    })
}

/// Run one probe through the TOML validator: the set of rules it was
/// rejected for (empty = accepted).
pub fn run_toml(p: &Probe) -> BTreeSet<String> {
    let mut s =
        Store::new(MemoryJournal::new(), ReplicaId::new("probe")).with_appspec(spec().clone());
    let fx = base(&mut s);
    match apply(&mut s, (p.build)(&fx)) {
        Ok(_) => BTreeSet::new(),
        Err(e) => BTreeSet::from([toml_rule(&e).unwrap_or("?").to_string()]),
    }
}

/// Pre / post facts for a probe applied to a plain store.
pub fn probe_facts(p: &Probe) -> (Facts, Facts) {
    let mut s = plain_store();
    let fx = base(&mut s);
    let pre = s.projection().clone();
    apply(&mut s, (p.build)(&fx)).expect("probe is structurally valid");
    let post = s.projection().clone();
    (
        Facts::extract(&pre, &pre, &ns()),
        Facts::extract(&pre, &post, &ns()),
    )
}

/// Run one probe through a rule engine: the rules newly violated.
pub fn run_engine(engine: &dyn Engine, p: &Probe) -> BTreeSet<String> {
    let (pre, post) = probe_facts(p);
    let before = engine.violations(&pre);
    engine
        .violations(&post)
        .difference(&before)
        .map(|v| v.0.clone())
        .collect()
}

/// Facts of the base graph alone.
pub fn base_facts() -> Facts {
    let mut s = plain_store();
    base(&mut s);
    let p = s.projection().clone();
    Facts::extract(&p, &p, &ns())
}

/// The engines compiled into this build.
#[allow(clippy::vec_init_then_push)]
pub fn engines() -> Vec<Box<dyn Engine>> {
    #[allow(unused_mut)]
    let mut v: Vec<Box<dyn Engine>> = Vec::new();
    #[cfg(feature = "ascent")]
    v.push(Box::new(ascent_engine::AscentEngine));
    #[cfg(feature = "rhai")]
    v.push(Box::new(rhai_engine::RhaiEngine::new()));
    v
}

/// Confidence as thousandths if it is a JSON number (shared by the ascent
/// fact loader; rhai inspects the raw value itself).
pub fn confidence_millis(v: &Value) -> Option<i64> {
    v.as_f64().map(|f| (f * 1000.0).round() as i64)
}
