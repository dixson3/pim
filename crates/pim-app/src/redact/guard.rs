//! Prop values a redaction must not replace (#76): content a process
//! definition digest covers, strings PIM reads back as identifiers,
//! compares or executes, and numbers PIM reads back as numbers. Each rule
//! is decided from the records alone, the way the reading code recognises
//! the node:
//!
//! | Node, as the code recognises it | Refused |
//! |---|---|
//! | any node | props `app`, `app_hash`, `status`, `assignee`; a string leaf equal to the full hex id of a node, edge or ref of the store |
//! | any edge | prop `pim-alias` |
//! | live element of a live process (kind `start-event`, `end-event`, `task` or `exclusive-gateway` with an `element-of` edge to a live `process` node) | every prop; props `outcome` and `pim-alias` of its `sequence-flow` edges to an element of the same process |
//! | kind `process-run`, `occurrence`, `attempt` | every prop, except the replaceable places listed at [`run_leaf`] |
//! | node with a `gate` prop | the whole `gate` spec; every field of a `gate_result:ID` prop except `detail` |
//! | issue-app `task` or `epic` (prop `app` = `issue`) | `hook_seals`, `hook_generation`, `completion_guard` |
//!
//! A process node's own props are not read by the digest (only its key,
//! which is a label or its id) and stay replaceable.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use std::collections::{BTreeMap, BTreeSet};

use pim_core::gate::{GATE_PROP, GATE_RESULT_PREFIX};
use pim_core::merge::NodeRecord;
use pim_core::{Edge, Node, NodeId};
use pim_document::process::{
    self as profile, ElementKind, FLOW_EDGE, MEMBERSHIP_EDGE, OutputType, PROCESS_KIND,
};
use pim_document::profile::EDGE_ALIAS_PROP;
use serde_json::Value;

use crate::closeguard::{GUARD_PROP, GUARDED_KINDS, SEALS_PROP};
use crate::config::{STAMP_APP, STAMP_APP_HASH};
use crate::invoke::{GENERATION_PROP, INVOCATION_PROP};
use crate::process::{
    ATTEMPT_KIND, ATTEMPT_OF, IN_RUN, OCCURRENCE_KIND, OCCURRENCE_OF, OUTCOME_REASON_PROP,
    RUN_KIND, RUN_OUTPUTS_PROP, SNAPSHOT_PROP,
};
use crate::repeat::{ROUND_DECISION_PROP, VERDICT};

/// Why a value that contains a literal is not replaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// A process definition digest covers it.
    Digest,
    /// PIM reads it back as an identifier, compares it or executes it.
    ReadBack,
    /// PIM reads it back as a number.
    Number,
    /// It equals the id of a node, edge or ref of the store.
    Id,
}

impl Why {
    /// The mark a refusal shows beside the position.
    pub fn as_str(self) -> &'static str {
        match self {
            Why::Digest => "covered by a process definition digest",
            Why::ReadBack => "read back by PIM",
            Why::Number => "a number PIM reads back",
            Why::Id => "equals an id of the store",
        }
    }
}

/// Props every node carries that PIM reads back: the app stamps, the
/// lifecycle status (`AppSpec::effective_status`) and the assignee an app
/// command compares with the acting actor (`refuse_if.assignee_set_to_other`
/// in appcmd.rs). Which nodes an app command targets is decided by the app
/// definition and the caller, not by the record, so these names are
/// refused on every node.
const ANY_NODE_PROPS: &[&str] = &[
    STAMP_APP,
    STAMP_APP_HASH,
    pim_core::appspec::STATUS_PROP,
    "assignee",
];

/// Attempt outputs a gateway routes on (`proposed_route`, process.rs) or a
/// repeat series compares (`verdict`, repeat.rs).
const ROUTED_OUTPUTS: &[&str] = &["route", "candidates", VERDICT];

/// Element props in an occurrence's start-time snapshot that the code
/// interprets for a completed run whose definition was revised: the end
/// result and output contract, the gateway outcomes and default, and the
/// rework and repeat bounds.
const SNAPSHOT_READ_PROPS: &[&str] = &[
    "result", "outputs", "outcomes", "default", "rework", "repeat",
];

/// The numeric outputs of one run: `None` when the records do not decide
/// which outputs its definition declares as number or integer.
type NumericOutputs = Option<BTreeSet<String>>;

/// What the rules need to know about the store, read from its records
/// before anything is replaced.
#[derive(Debug, Default)]
pub struct Guard {
    /// Full hex ids of every node, edge and ref.
    ids: BTreeSet<String>,
    /// Live elements of live processes, with their process.
    elements: BTreeMap<NodeId, NodeId>,
    /// For attempts and runs: the outputs their run's definition declares
    /// as number or integer.
    numeric: BTreeMap<NodeId, NumericOutputs>,
}

fn edge_to(node: &Node, ty: &str) -> Option<NodeId> {
    node.edges_out.iter().find(|e| e.ty == ty).map(|e| e.to)
}

/// The names an end event's `:outputs` contract declares as number or
/// integer; `None` when the contract does not parse.
fn numeric_names(kind: &str, props: &BTreeMap<String, Value>) -> NumericOutputs {
    if ElementKind::of(kind) != Some(ElementKind::End) {
        return Some(BTreeSet::new());
    }
    let element = profile::Element {
        key: String::new(),
        kind: ElementKind::End,
        props: props.clone(),
    };
    let contract = profile::output_contract(&element).ok()?;
    Some(
        contract
            .into_iter()
            .filter(|s| matches!(s.ty, OutputType::Number | OutputType::Integer))
            .map(|s| s.name)
            .collect(),
    )
}

impl Guard {
    /// Read `records` (the state before the replacement).
    pub fn new(records: &[NodeRecord]) -> Guard {
        let nodes: BTreeMap<NodeId, &Node> = records.iter().map(|r| (r.node.id, &r.node)).collect();
        let live = |id: &NodeId| nodes.get(id).copied().filter(|n| !n.tombstoned);
        let mut guard = Guard::default();
        for node in nodes.values() {
            guard.ids.insert(node.id.to_hex());
            guard
                .ids
                .extend(node.edges_out.iter().map(|e| e.id.to_hex()));
            guard.ids.extend(node.refs.iter().map(|r| r.id.to_hex()));
            // An element as `read_definition` finds it: live, of an
            // element kind, with a membership edge to a live process.
            if !node.tombstoned && ElementKind::of(&node.kind).is_some() {
                let process = node
                    .edges_out
                    .iter()
                    .filter(|e| e.ty == MEMBERSHIP_EDGE)
                    .find_map(|e| live(&e.to).filter(|p| p.kind == PROCESS_KIND));
                if let Some(p) = process {
                    guard.elements.insert(node.id, p.id);
                }
            }
        }
        // Per run: the declared numeric outputs, from the start-time
        // snapshot of each occurrence, else from the element it names.
        let mut per_run: BTreeMap<NodeId, NumericOutputs> = BTreeMap::new();
        for node in nodes.values().filter(|n| n.kind == OCCURRENCE_KIND) {
            let Some(run) = edge_to(node, IN_RUN) else {
                continue;
            };
            let snapshot = node.props.get(SNAPSHOT_PROP).and_then(|s| {
                let kind = s.get("kind")?.as_str()?;
                let props = s.get("props")?.as_object()?;
                Some((
                    kind.to_string(),
                    props.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
                ))
            });
            let declared = snapshot.or_else(|| {
                let element = nodes.get(&edge_to(node, OCCURRENCE_OF)?)?;
                Some((element.kind.clone(), element.props.clone()))
            });
            let names = declared.and_then(|(kind, props)| numeric_names(&kind, &props));
            let entry = per_run.entry(run).or_insert_with(|| Some(BTreeSet::new()));
            *entry = match (entry.take(), names) {
                (Some(mut all), Some(names)) => {
                    all.extend(names);
                    Some(all)
                }
                _ => None,
            };
        }
        for node in nodes.values() {
            let run = match node.kind.as_str() {
                RUN_KIND => Some(node.id),
                ATTEMPT_KIND => edge_to(node, ATTEMPT_OF)
                    .and_then(|o| nodes.get(&o).copied())
                    .and_then(|o| edge_to(o, IN_RUN)),
                _ => continue,
            };
            // A run without occurrences, or an attempt that does not
            // reach a run, is undecided.
            let names = run.and_then(|r| per_run.get(&r).cloned()).flatten();
            guard.numeric.insert(node.id, names);
        }
        guard
    }

    /// Why the leaf at `path` (prop name, then nested keys and `[INDEX]`
    /// segments) of a prop of `node` is not replaceable, if it is not.
    pub fn node_leaf(&self, node: &Node, path: &[String], leaf: &Value) -> Option<Why> {
        let prop = path.first()?.as_str();
        let rest: Vec<&str> = path[1..].iter().map(String::as_str).collect();
        if ANY_NODE_PROPS.contains(&prop) {
            return Some(Why::ReadBack);
        }
        if self.elements.contains_key(&node.id) {
            return Some(Why::Digest);
        }
        if profile::RUN_KINDS.contains(&node.kind.as_str()) {
            return self.run_leaf(node, prop, &rest, leaf);
        }
        let read = if leaf.is_number() {
            Why::Number
        } else {
            Why::ReadBack
        };
        if node.props.get(GATE_PROP).is_some_and(|g| !g.is_null()) {
            if prop == GATE_PROP {
                return Some(read);
            }
            if prop.starts_with(GATE_RESULT_PREFIX) && rest != ["detail"] {
                return Some(read);
            }
        }
        let issue_owner = node.props.get(STAMP_APP).and_then(Value::as_str) == Some("issue")
            && GUARDED_KINDS.contains(&node.kind.as_str());
        if issue_owner && [SEALS_PROP, GENERATION_PROP, GUARD_PROP].contains(&prop) {
            return Some(read);
        }
        self.id_leaf(leaf)
    }

    /// A run node's leaf. Run state is written only by the `process`
    /// builtin and read back field by field, so every prop is refused
    /// except:
    ///
    /// * attempt `outputs.NAME` and below, unless NAME is `route`,
    ///   `candidates` or `verdict`, or the leaf is the output's own number
    ///   and the run's definition declares NAME as number or integer;
    /// * attempt `result` and `reason`;
    /// * run `outputs.NAME.value` and below, under the same two exceptions;
    /// * run `outcome_reason`, `invocation.params` and
    ///   `round_decision.reason`;
    /// * occurrence `definition.props.NAME` and below, unless NAME is one
    ///   the code interprets ([`SNAPSHOT_READ_PROPS`]).
    ///
    /// When the records do not decide the declared types, every number in
    /// an attempt's `outputs` and `result` and in a run's `outputs` is
    /// refused.
    fn run_leaf(&self, node: &Node, prop: &str, rest: &[&str], leaf: &Value) -> Option<Why> {
        let refused = if leaf.is_number() {
            Why::Number
        } else {
            Why::ReadBack
        };
        let numeric = self.numeric.get(&node.id).and_then(Option::as_ref);
        let undecided = leaf.is_number() && numeric.is_none();
        // An output value: `name` and whether the leaf is the value itself.
        let output = |name: &str, top: bool| {
            if ROUTED_OUTPUTS.contains(&name) {
                return Some(Why::ReadBack);
            }
            let declared = top && numeric.is_some_and(|n| n.contains(name));
            if leaf.is_number() && (undecided || declared) {
                return Some(Why::Number);
            }
            self.id_leaf(leaf)
        };
        match (node.kind.as_str(), prop, rest) {
            (ATTEMPT_KIND, "outputs", [name, below @ ..]) => output(name, below.is_empty()),
            (ATTEMPT_KIND, "result", _) if undecided => Some(Why::Number),
            (ATTEMPT_KIND, "result" | "reason", _) => self.id_leaf(leaf),
            (RUN_KIND, RUN_OUTPUTS_PROP, [name, "value", below @ ..]) => {
                output(name, below.is_empty())
            }
            (RUN_KIND, OUTCOME_REASON_PROP, []) => self.id_leaf(leaf),
            (RUN_KIND, INVOCATION_PROP, ["params", ..]) => self.id_leaf(leaf),
            (RUN_KIND, ROUND_DECISION_PROP, ["reason"]) => self.id_leaf(leaf),
            (OCCURRENCE_KIND, SNAPSHOT_PROP, ["props", name, ..])
                if !SNAPSHOT_READ_PROPS.contains(name) =>
            {
                self.id_leaf(leaf)
            }
            _ => Some(refused),
        }
    }

    /// Why the leaf at `path` of a prop of `edge` (out of `node`) is not
    /// replaceable, if it is not.
    pub fn edge_leaf(
        &self,
        node: &Node,
        edge: &Edge,
        path: &[String],
        leaf: &Value,
    ) -> Option<Why> {
        let prop = path.first()?.as_str();
        // A flow of a definition, as `read_definition` collects it.
        let flow = edge.ty == FLOW_EDGE
            && self
                .elements
                .get(&node.id)
                .is_some_and(|p| self.elements.get(&edge.to) == Some(p));
        if flow && (prop == "outcome" || prop == EDGE_ALIAS_PROP) {
            return Some(Why::Digest);
        }
        if prop == EDGE_ALIAS_PROP {
            return Some(Why::ReadBack);
        }
        self.id_leaf(leaf)
    }

    /// True if `text` is the full hex id of a node, edge or ref.
    pub fn is_id(&self, text: &str) -> bool {
        self.ids.contains(text)
    }

    /// A string leaf that is the full hex id of a node, edge or ref.
    fn id_leaf(&self, leaf: &Value) -> Option<Why> {
        leaf.as_str()
            .is_some_and(|s| self.is_id(s))
            .then_some(Why::Id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pim_core::Namespace;
    use serde_json::json;

    fn id(n: u8) -> NodeId {
        NodeId::from_bytes([n; 32])
    }

    fn node(n: u8, kind: &str, props: Value, edges: &[(&str, u8)]) -> NodeRecord {
        let mut record = NodeRecord::skeleton(id(n), Namespace::new("work"));
        record.node.kind = kind.into();
        record.node.props = props
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        record.node.edges_out = edges
            .iter()
            .enumerate()
            .map(|(i, (ty, to))| Edge {
                id: pim_core::EdgeId::from_bytes([n.wrapping_mul(16).wrapping_add(i as u8); 32]),
                from: id(n),
                to: id(*to),
                ty: ty.to_string(),
                props: Default::default(),
            })
            .collect();
        record
    }

    fn why(guard: &Guard, record: &NodeRecord, path: &[&str], leaf: Value) -> Option<Why> {
        let path: Vec<String> = path.iter().map(|p| p.to_string()).collect();
        guard.node_leaf(&record.node, &path, &leaf)
    }

    /// A run (1) with one occurrence (2) of an end event and one attempt
    /// (3); `snapshot` is the occurrence's start-time definition.
    fn run_records(snapshot: Value) -> Vec<NodeRecord> {
        vec![
            node(1, RUN_KIND, json!({}), &[]),
            node(
                2,
                OCCURRENCE_KIND,
                json!({ "definition": snapshot }),
                &[(IN_RUN, 1)],
            ),
            node(3, ATTEMPT_KIND, json!({}), &[(ATTEMPT_OF, 2)]),
            node(4, "note", json!({}), &[]),
        ]
    }

    #[test]
    fn run_numbers_and_identifiers_are_refused_and_values_are_not() {
        let records = run_records(json!({
            "kind": "end-event",
            "props": {"outputs": {"total": "integer", "note": "string"}},
        }));
        let g = Guard::new(&records);
        let (run, occurrence, attempt, user) = (&records[0], &records[1], &records[2], &records[3]);
        let n = || json!(7);
        let s = || json!("text");
        // Numbers the run load reads: a marker there is `malformed_run`
        // (`n`) or a silently reset rework count (`cycles`).
        assert_eq!(why(&g, attempt, &["n"], n()), Some(Why::Number));
        assert_eq!(why(&g, occurrence, &["cycles"], n()), Some(Why::Number));
        assert_eq!(
            why(&g, run, &["invocation", "generation"], n()),
            Some(Why::Number)
        );
        assert_eq!(
            why(&g, run, &["invocation", "round", "iteration"], n()),
            Some(Why::Number)
        );
        // Declared and undeclared outputs.
        assert_eq!(
            why(&g, attempt, &["outputs", "total"], n()),
            Some(Why::Number)
        );
        assert_eq!(why(&g, attempt, &["outputs", "total", "[0]"], n()), None);
        assert_eq!(why(&g, attempt, &["outputs", "other"], n()), None);
        assert_eq!(why(&g, attempt, &["outputs", "note"], s()), None);
        assert_eq!(why(&g, attempt, &["result", "x"], n()), None);
        assert_eq!(why(&g, attempt, &["reason"], s()), None);
        assert_eq!(
            why(&g, run, &["outputs", "total", "value"], n()),
            Some(Why::Number)
        );
        assert_eq!(why(&g, run, &["outputs", "note", "value"], s()), None);
        assert_eq!(
            why(&g, run, &["outputs", "note", "element"], s()),
            Some(Why::ReadBack)
        );
        // Routed and compared outputs.
        for name in ["route", "candidates", "verdict"] {
            assert_eq!(
                why(&g, attempt, &["outputs", name], s()),
                Some(Why::ReadBack)
            );
        }
        assert_eq!(
            why(&g, run, &["outputs", "verdict", "value"], s()),
            Some(Why::ReadBack)
        );
        // The invocation: params are values, the rest identifies.
        assert_eq!(why(&g, run, &["invocation", "params", "k"], s()), None);
        assert_eq!(why(&g, run, &["invocation", "params", "k"], n()), None);
        for field in ["plan", "owner", "hook", "params_sha256", "key_sha256"] {
            assert_eq!(
                why(&g, run, &["invocation", field], s()),
                Some(Why::ReadBack)
            );
        }
        for prop in [
            "definition_sha256",
            "process",
            "outcome",
            "end",
            "cancelled_by",
        ] {
            assert_eq!(why(&g, run, &[prop], s()), Some(Why::ReadBack));
        }
        assert_eq!(why(&g, run, &["outcome_reason"], s()), None);
        assert_eq!(why(&g, run, &["round_decision", "reason"], s()), None);
        assert_eq!(
            why(&g, run, &["round_decision", "decision"], s()),
            Some(Why::ReadBack)
        );
        assert_eq!(
            why(&g, run, &["round_decision", "subject"], s()),
            Some(Why::ReadBack)
        );
        // The occurrence: its links to the definition, and the snapshot.
        for prop in ["element", "selection"] {
            assert_eq!(why(&g, occurrence, &[prop], s()), Some(Why::ReadBack));
        }
        assert_eq!(
            why(&g, occurrence, &["definition", "kind"], s()),
            Some(Why::ReadBack)
        );
        assert_eq!(
            why(&g, occurrence, &["definition", "props", "title"], s()),
            None
        );
        assert_eq!(
            why(
                &g,
                occurrence,
                &["definition", "props", "repeat", "max_rounds"],
                n()
            ),
            Some(Why::Number)
        );
        assert_eq!(
            why(&g, attempt, &["result_sha256"], s()),
            Some(Why::ReadBack)
        );
        assert_eq!(why(&g, attempt, &["actor"], s()), Some(Why::ReadBack));
        // The same names on a node of another kind are user props.
        for prop in [
            "n",
            "cycles",
            "outputs",
            "invocation",
            "hook_seals",
            "gate_result:x",
        ] {
            assert_eq!(why(&g, user, &[prop], n()), None, "{prop}");
        }
        // Except the names read on every node, and a stored id.
        for prop in ["app", "app_hash", "status", "assignee"] {
            assert_eq!(why(&g, user, &[prop], s()), Some(Why::ReadBack));
        }
        assert_eq!(
            why(&g, user, &["link"], json!(id(3).to_hex())),
            Some(Why::Id)
        );
        assert_eq!(why(&g, user, &["key"], json!("ab".repeat(32))), None);
    }

    #[test]
    fn undecided_output_types_refuse_every_number_in_outputs_and_result() {
        // The contract does not parse; an attempt that reaches no run.
        let bad = run_records(json!({"kind": "end-event", "props": {"outputs": "broken"}}));
        let mut loose = run_records(json!({"kind": "end-event", "props": {}}));
        loose[2].node.edges_out.clear();
        for records in [&bad, &loose] {
            let g = Guard::new(records);
            let attempt = &records[2];
            assert_eq!(
                why(&g, attempt, &["outputs", "any"], json!(7)),
                Some(Why::Number)
            );
            assert_eq!(
                why(&g, attempt, &["outputs", "any", "deep"], json!(7)),
                Some(Why::Number)
            );
            assert_eq!(
                why(&g, attempt, &["result", "x"], json!(7)),
                Some(Why::Number)
            );
            assert_eq!(why(&g, attempt, &["outputs", "any"], json!("text")), None);
        }
    }

    #[test]
    fn guard_state_is_read_on_issue_tasks_and_epics_only() {
        let records = vec![
            node(1, "epic", json!({"app": "issue"}), &[]),
            node(2, "epic", json!({"app": "other"}), &[]),
            node(3, "note", json!({"app": "issue"}), &[]),
            node(4, "thing", json!({"gate": {"conditions": []}}), &[]),
            node(5, "thing", json!({"gate": null}), &[]),
        ];
        let g = Guard::new(&records);
        let s = || json!("text");
        assert_eq!(
            why(&g, &records[0], &["hook_seals", "[0]", "plan"], s()),
            Some(Why::ReadBack)
        );
        assert_eq!(
            why(&g, &records[0], &["hook_generation"], json!(2)),
            Some(Why::Number)
        );
        for other in [&records[1], &records[2]] {
            assert_eq!(why(&g, other, &["hook_seals", "[0]", "plan"], s()), None);
            assert_eq!(why(&g, other, &["hook_generation"], json!(2)), None);
        }
        // A gate is any node with a `gate` prop.
        let gate = &records[3];
        assert_eq!(
            why(&g, gate, &["gate", "conditions", "[c]", "command"], s()),
            Some(Why::ReadBack)
        );
        assert_eq!(
            why(&g, gate, &["gate_result:c", "outcome"], s()),
            Some(Why::ReadBack)
        );
        assert_eq!(
            why(&g, gate, &["gate_result:c", "exit_code"], json!(3)),
            Some(Why::Number)
        );
        assert_eq!(why(&g, gate, &["gate_result:c", "detail"], s()), None);
        assert_eq!(why(&g, gate, &["title"], s()), None);
        assert_eq!(
            why(&g, &records[4], &["gate_result:c", "outcome"], s()),
            None
        );
    }

    #[test]
    fn a_definition_is_a_live_process_and_its_live_elements() {
        let mut records = vec![
            node(1, PROCESS_KIND, json!({}), &[]),
            node(
                2,
                "task",
                json!({}),
                &[(MEMBERSHIP_EDGE, 1), (FLOW_EDGE, 3), (FLOW_EDGE, 5)],
            ),
            node(3, "end-event", json!({}), &[(MEMBERSHIP_EDGE, 1)]),
            // Not an element kind; a task of no process.
            node(4, "note", json!({}), &[(MEMBERSHIP_EDGE, 1)]),
            node(5, "task", json!({}), &[(FLOW_EDGE, 3)]),
        ];
        let s = || json!("text");
        let path = |p: &str| vec![p.to_string()];
        let g = Guard::new(&records);
        assert_eq!(why(&g, &records[0], &["title"], s()), None);
        assert_eq!(why(&g, &records[1], &["title"], s()), Some(Why::Digest));
        assert_eq!(
            why(&g, &records[1], &["executor", "role"], s()),
            Some(Why::Digest)
        );
        assert_eq!(why(&g, &records[1], &["status"], s()), Some(Why::ReadBack));
        assert_eq!(why(&g, &records[3], &["title"], s()), None);
        assert_eq!(why(&g, &records[4], &["title"], s()), None);
        let task = &records[1].node;
        let (member, flow, outside) = (&task.edges_out[0], &task.edges_out[1], &task.edges_out[2]);
        for prop in ["outcome", "pim-alias"] {
            assert_eq!(
                g.edge_leaf(task, flow, &path(prop), &s()),
                Some(Why::Digest)
            );
        }
        assert_eq!(g.edge_leaf(task, flow, &path("note"), &s()), None);
        assert_eq!(
            g.edge_leaf(task, member, &path("pim-alias"), &s()),
            Some(Why::ReadBack)
        );
        assert_eq!(g.edge_leaf(task, member, &path("outcome"), &s()), None);
        // A flow to a node outside the process is not part of its graph.
        assert_eq!(g.edge_leaf(task, outside, &path("outcome"), &s()), None);
        assert_eq!(
            g.edge_leaf(task, outside, &path("pim-alias"), &s()),
            Some(Why::ReadBack)
        );

        // A tombstoned element, or the element of a tombstoned process,
        // is not read by the digest.
        records[2].node.tombstoned = true;
        let g = Guard::new(&records);
        assert_eq!(why(&g, &records[2], &["title"], s()), None);
        assert_eq!(why(&g, &records[1], &["title"], s()), Some(Why::Digest));
        records[0].node.tombstoned = true;
        let g = Guard::new(&records);
        assert_eq!(why(&g, &records[1], &["title"], s()), None);
    }
}
