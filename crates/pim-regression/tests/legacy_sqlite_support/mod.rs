//! Shared fixture: a deterministic mutation stream that exercises every op
//! kind, plus projection helpers. Designed to be copied verbatim into other
//! journal backends' test suites (e.g. the git backend).
//!
//! Each test file declares `mod common;` and uses only what it needs, so
//! allow dead code here.
#![allow(dead_code)]

use std::collections::BTreeMap;

use pim_core::ids::{Namespace, NodeId, ReplicaId};
use pim_core::{Iota, Journal, Mutation, Node, Op, Projection, RefKind, Store};

/// Replica id used by every store in the fixture.
pub fn replica() -> ReplicaId {
    ReplicaId::new("test-replica")
}

/// Namespace used by the fixture.
pub fn ns() -> Namespace {
    Namespace::new("local")
}

fn props(pairs: &[(&str, serde_json::Value)]) -> BTreeMap<String, serde_json::Value> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect()
}

/// Node ids created by [`drive`], in creation order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Created {
    pub epic: NodeId,
    pub issue_a: NodeId,
    pub issue_b: NodeId,
    pub rule: NodeId,
}

/// Drive `store` through the canonical mutation stream in [`ns`]:
/// creates, sets, labels, edges (including a `blocks` edge), refs, close,
/// reopen, comment, gate resolve, edge/label/ref removal.
///
/// Every batch is applied via [`Store::apply`]; the same sequence applied to
/// any journal backend yields the same lamport/replica stamps and therefore
/// the same derived ids.
pub fn drive<J: Journal>(store: &mut Store<J>) -> Created {
    let ns = ns();

    // Batch 1: three creates with initial props.
    let r = store
        .apply(
            &ns,
            vec![
                Mutation::create(
                    "epic",
                    props(&[("title", serde_json::json!("Storage backends"))]),
                )
                .by("alice"),
                Mutation::create(
                    "issue",
                    props(&[
                        ("title", serde_json::json!("sqlite journal")),
                        ("priority", serde_json::json!(1)),
                    ]),
                )
                .by("alice"),
                Mutation::create(
                    "issue",
                    props(&[("title", serde_json::json!("git journal"))]),
                )
                .by("bob"),
            ],
        )
        .expect("creates");
    let epic = r.created[0];
    let issue_a = r.created[1];
    let issue_b = r.created[2];

    // Batch 2: sets and labels.
    store
        .apply(
            &ns,
            vec![
                Mutation::on(
                    issue_a,
                    Op::Set {
                        field: "priority".into(),
                        value: serde_json::json!(2),
                    },
                )
                .by("alice"),
                Mutation::on(
                    issue_b,
                    Op::Set {
                        field: "assignee".into(),
                        value: serde_json::json!("bob"),
                    },
                ),
                Mutation::on(
                    issue_a,
                    Op::LabelAdd {
                        label: "backend".into(),
                    },
                ),
                Mutation::on(
                    issue_a,
                    Op::LabelAdd {
                        label: "wip".into(),
                    },
                ),
                Mutation::on(
                    issue_b,
                    Op::LabelAdd {
                        label: "backend".into(),
                    },
                ),
            ],
        )
        .expect("sets and labels");

    // Batch 3: edges, including a blocking edge; a rule node; refs.
    let r = store
        .apply(
            &ns,
            vec![
                Mutation::edge_add(epic, issue_a, "contains", props(&[])),
                Mutation::edge_add(epic, issue_b, "contains", props(&[])),
                Mutation::edge_add(
                    issue_a,
                    issue_b,
                    "blocks",
                    props(&[("reason", serde_json::json!("shared fixture"))]),
                ),
                Mutation::create(
                    "rule",
                    props(&[("text", serde_json::json!("journal is truth"))]),
                ),
                Mutation::ref_add(
                    issue_a,
                    RefKind::Url,
                    "https://example.invalid/issue/1",
                    Some("source".into()),
                ),
                Mutation::ref_add(issue_a, RefKind::Path, "crates/pim-sqlite", None),
                Mutation::ref_add(
                    issue_b,
                    RefKind::Custom("ticket".into()),
                    "T-42",
                    Some("tracker".into()),
                ),
            ],
        )
        .expect("edges, rule, refs");
    let rule = r.created[0];

    // Batch 4: comments, close, reopen, gate, label removal.
    store
        .apply(
            &ns,
            vec![
                Mutation::on(
                    issue_a,
                    Op::Comment {
                        body: "first pass done".into(),
                    },
                )
                .by("alice"),
                Mutation::on(
                    issue_a,
                    Op::LabelRemove {
                        label: "wip".into(),
                    },
                ),
                Mutation::on(
                    issue_a,
                    Op::Close {
                        reason: Some("done".into()),
                    },
                )
                .by("alice"),
                Mutation::on(issue_b, Op::GateResolve { by: "carol".into() }),
                Mutation::on(
                    rule,
                    Op::Comment {
                        body: "see lib docs".into(),
                    },
                ),
            ],
        )
        .expect("comments, close, gate");

    // Batch 5: reopen, then close again without reason; remove one edge and
    // one ref.
    let edge_to_remove = store
        .get(&epic)
        .expect("epic")
        .edges_out
        .iter()
        .find(|e| e.to == issue_b)
        .expect("contains edge")
        .id;
    let ref_to_remove = store
        .get(&issue_a)
        .expect("issue_a")
        .refs
        .iter()
        .find(|r| r.kind == RefKind::Path)
        .expect("path ref")
        .id;
    store
        .apply(
            &ns,
            vec![
                Mutation::on(issue_a, Op::Reopen),
                Mutation::on(issue_a, Op::Close { reason: None }),
                Mutation::on(epic, Op::EdgeRemove { id: edge_to_remove }),
                Mutation::on(issue_a, Op::RefRemove { id: ref_to_remove }),
            ],
        )
        .expect("reopen, close, removals");

    Created {
        epic,
        issue_a,
        issue_b,
        rule,
    }
}

/// Wall-clock fields (`Iota::at` and everything derived from it) differ
/// between two stores driven independently. Zero them so projections built
/// from separately-stamped streams can be compared.
pub fn normalize_node(mut n: Node) -> Node {
    n.created_at = 0;
    n.closed_at = n.closed_at.map(|_| 0);
    for c in &mut n.comments {
        c.at = 0;
    }
    n
}

/// Every node in `p`, in id order, with wall-clock fields zeroed.
pub fn normalized_nodes(p: &Projection) -> Vec<Node> {
    p.nodes().cloned().map(normalize_node).collect()
}

/// Copy of `iota` with `at` zeroed.
pub fn normalize_iota(mut i: Iota) -> Iota {
    i.at = 0;
    i
}
