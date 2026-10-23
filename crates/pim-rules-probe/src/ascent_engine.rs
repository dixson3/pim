//! provenance.toml's rules as an ascent (compile-time Datalog) program.
//!
//! Policy tables (declared kinds, required props, transitions, ...) are
//! generated inside the program with `for` clauses, so the whole rule set
//! lives between `// RULES BEGIN` and `// RULES END` (counted by the report).
//! Floats are not `Eq + Hash`, so confidence enters as integer thousandths
//! and the "is it a number at all" test happens in the fact loader.

use std::collections::BTreeSet;

use ascent::aggregators::max;
use ascent::ascent;

use crate::{Derived, Engine, Facts, Violation, confidence_millis};

type S = String;

// RULES BEGIN
ascent! {
    struct Prov;

    // ---- input facts
    relation node(S, S);                 // (name, kind)
    relation status(S, S);
    relation pre_status(S, S);
    relation has_prop(S, S);
    relation label(S, S, S);             // (node, set, value)
    relation has_ref(S);
    relation edge(S, S, S, S);           // (id, from, to, type)
    relation conf(S, i64);               // (edge id, thousandths)
    relation conf_non_numeric(S);

    // ---- policy (provenance.toml)
    relation declared_kind(S);
    declared_kind(k.to_string()) <-- for k in ["claim", "source", "evidence"];
    relation required(S, S);
    required(k.to_string(), p.to_string()) <--
        for (k, p) in [("claim", "statement"), ("source", "title"), ("evidence", "summary")];
    relation kind_status(S, S);
    kind_status(k.to_string(), s.to_string()) <-- for (k, s) in [
        ("claim", "proposed"), ("claim", "accepted"), ("claim", "contested"), ("claim", "retracted"),
        ("source", "open"), ("source", "closed"), ("evidence", "open"), ("evidence", "closed")];
    relation transition(S, S, S);
    transition("claim".to_string(), f.to_string(), t.to_string()) <-- for (f, t) in [
        ("proposed", "accepted"), ("proposed", "contested"), ("proposed", "retracted"),
        ("accepted", "contested"), ("accepted", "retracted"),
        ("contested", "accepted"), ("contested", "retracted"), ("retracted", "proposed")];
    relation has_transitions(S);
    has_transitions(k.clone()) <-- transition(k, _, _);
    relation declared_edge(S);
    declared_edge(t.to_string()) <-- for t in ["supports", "refutes", "cites", "derived-from"];
    relation needs_conf(S);
    needs_conf(t.to_string()) <-- for t in ["supports", "refutes"];
    relation edge_from(S, S);
    edge_from(t.to_string(), k.to_string()) <-- for (t, k) in [
        ("supports", "evidence"), ("supports", "claim"), ("refutes", "evidence"),
        ("refutes", "claim"), ("cites", "claim"), ("cites", "evidence"), ("derived-from", "claim")];
    relation edge_to(S, S);
    edge_to(t.to_string(), k.to_string()) <-- for (t, k) in [
        ("supports", "claim"), ("refutes", "claim"), ("cites", "source"), ("derived-from", "claim")];
    relation set_value(S, S);
    set_value("evidence".to_string(), v.to_string()) <-- for v in
        ["observation", "experiment", "measurement", "citation", "testimony", "inference"];
    set_value("source".to_string(), v.to_string()) <-- for v in
        ["paper", "web", "code", "dataset", "conversation"];
    relation declared_set(S);
    declared_set(s.clone()) <-- set_value(s, _);
    relation set_applies(S, S);
    set_applies(s.to_string(), k.to_string()) <--
        for (s, k) in [("evidence", "evidence"), ("source", "source")];

    // ---- rules
    relation violation(S, S);

    // P1 kind
    violation("P1".into(), n.clone()) <-- node(n, k), !declared_kind(k);
    // P2 required props
    violation("P2".into(), n.clone()) <-- node(n, k), required(k, p), !has_prop(n, p);
    // P3 confidence present
    relation has_conf(S);
    has_conf(e.clone()) <-- conf(e, _);
    has_conf(e.clone()) <-- conf_non_numeric(e);
    violation("P3".into(), e.clone()) <-- edge(e, _, _, t), needs_conf(t), !has_conf(e);
    // P3B endpoint kinds
    violation("P3B".into(), e.clone()) <-- edge(e, f, _, t), declared_edge(t), node(f, k), !edge_from(t, k);
    violation("P3B".into(), e.clone()) <-- edge(e, _, to, t), declared_edge(t), node(to, k), !edge_to(t, k);
    // P3C declared edge type
    violation("P3C".into(), e.clone()) <-- edge(e, _, _, t), !declared_edge(t);
    // P4 confidence is a number in [0, 1]
    violation("P4".into(), e.clone()) <-- conf_non_numeric(e), edge(e, _, _, t), needs_conf(t);
    violation("P4".into(), e.clone()) <-- conf(e, m), if *m < 0 || *m > 1000;
    // P5 statuses and transitions
    violation("P5".into(), n.clone()) <-- node(n, k), declared_kind(k), status(n, s), !kind_status(k, s);
    violation("P5".into(), n.clone()) <--
        node(n, k), has_transitions(k), pre_status(n, a), status(n, b), if a != b, !transition(k, a, b);
    // P6 a cited source carries an ExternalRef
    violation("P6".into(), e.clone()) <--
        edge(e, _, s, t), if t == "cites", node(s, k), if k == "source", !has_ref(s);
    // P7 no evidence both supports and refutes one claim
    violation("P7".into(), format!("{x}->{c}")) <--
        edge(_, x, c, t1), if t1 == "supports", edge(_, x, c, t2), if t2 == "refutes";
    // P9 derived: best support / refutation
    relation support_conf(S, i64);
    support_conf(c.clone(), *m) <-- edge(e, _, c, t), if t == "supports", conf(e, m);
    relation refute_conf(S, i64);
    refute_conf(c.clone(), *m) <-- edge(e, _, c, t), if t == "refutes", conf(e, m);
    relation best_support(S, i64);
    best_support(c.clone(), m) <-- node(c, k), if k == "claim", agg m = max(x) in support_conf(c, x);
    relation best_refute(S, i64);
    best_refute(c.clone(), m) <-- node(c, k), if k == "claim", agg m = max(x) in refute_conf(c, x);
    // P8 accepted needs support >= 0.7 and no stronger refutation
    relation refuted_above(S);
    refuted_above(c.clone()) <-- best_support(c, m), best_refute(c, r), if r > m;
    relation strong(S);
    strong(c.clone()) <-- best_support(c, m), if *m >= 700, !refuted_above(c);
    violation("P8".into(), c.clone()) <-- status(c, s), if s == "accepted", !strong(c);
    // P10 label sets
    violation("P10".into(), n.clone()) <-- label(n, s, v), declared_set(s), !set_value(s, v);
    violation("P10".into(), n.clone()) <-- label(n, s, _), declared_set(s), node(n, k), !set_applies(s, k);
    violation("P10".into(), n.clone()) <-- label(n, s, a), declared_set(s), label(n, s, b), if a != b;
    // P11 derived-from acyclic
    relation reach(S, S);
    reach(a.clone(), b.clone()) <-- edge(_, a, b, t), if t == "derived-from";
    reach(a.clone(), c.clone()) <-- reach(a, b), edge(_, b, c, t), if t == "derived-from";
    violation("P11".into(), a.clone()) <-- reach(a, b), if a == b;
}
// RULES END

fn load(f: &Facts) -> Prov {
    let mut p = Prov::default();
    for n in &f.nodes {
        p.node.push((n.name.clone(), n.kind.clone()));
        p.status.push((n.name.clone(), n.status.clone()));
        p.pre_status.push((n.name.clone(), n.pre_status.clone()));
        p.has_prop
            .extend(n.props.iter().map(|k| (n.name.clone(), k.clone())));
        p.label.extend(
            n.labels
                .iter()
                .map(|(s, v)| (n.name.clone(), s.clone(), v.clone())),
        );
        if n.refs > 0 {
            p.has_ref.push((n.name.clone(),));
        }
    }
    for e in &f.edges {
        p.edge
            .push((e.id.clone(), e.from.clone(), e.to.clone(), e.ty.clone()));
        if !e.confidence.is_null() {
            match confidence_millis(&e.confidence) {
                Some(m) => p.conf.push((e.id.clone(), m)),
                None => p.conf_non_numeric.push((e.id.clone(),)),
            }
        }
    }
    p.run();
    p
}

/// The ascent engine.
pub struct AscentEngine;

impl Engine for AscentEngine {
    fn name(&self) -> &'static str {
        "ascent"
    }

    fn violations(&self, facts: &Facts) -> BTreeSet<Violation> {
        load(facts).violation.into_iter().collect()
    }

    fn derive(&self, facts: &Facts) -> Derived {
        let p = load(facts);
        let mut out = Derived::new();
        for (n, k) in &p.node {
            if k == "claim" {
                out.insert(n.clone(), (None, None));
            }
        }
        for (c, m) in &p.best_support {
            out.entry(c.clone()).or_default().0 = Some(*m);
        }
        for (c, m) in &p.best_refute {
            out.entry(c.clone()).or_default().1 = Some(*m);
        }
        out
    }
}
