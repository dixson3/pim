//! Serialized reducer state: [`RecordForm`], the serde form of one complete
//! [`NodeRecord`], and [`BaseState`], every record of a store together with
//! its clock ([`ClockState`]).
//!
//! A [`BaseState`] is what a store is opened from when its history has been
//! folded away ([`crate::Store::open_with_base`], ADR 0021): the records are
//! the result of that history and the clock is the part of it that records
//! cannot carry.
//!
//! Both forms are closed and deterministic. Closed: [`NodeRecord::from_value`]
//! and [`BaseState::from_json`] refuse a field they do not know at any depth
//! and a field that is missing, by requiring the input to equal the
//! re-serialized value. The nested model types ([`crate::Node`],
//! [`crate::Comment`], [`crate::Stamp`]) keep their own serde attributes.
//! Deterministic: maps are ordered by key, lists by id or stamp, and the
//! JSON text is canonical (sorted keys, no whitespace), so equal states
//! have equal bytes.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::authority::ClockState;
use crate::ids::{ActorId, EdgeId, Namespace, RefId};
use crate::merge::{NodeMergeState, NodeRecord};
use crate::model::{Node, Stamp, canonical_json};
use crate::{Error, Result};

/// The serde form of a complete reducer record: the visible node and its
/// merge state, with maps keyed by non-string types written as lists in key
/// order. This is also the owner wire form of a record.
///
/// Plain serde decoding of this type is closed at its top level only; use
/// [`NodeRecord::from_value`] for a decode that is closed at every depth.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordForm {
    /// Visible node state.
    pub node: Node,
    /// Stamp of the winning create, if one has been folded.
    pub created: Option<Stamp>,
    /// Last-writer stamp per property.
    pub field_stamps: BTreeMap<String, Stamp>,
    /// Last-writer stamp for status.
    pub status_stamp: Option<Stamp>,
    /// Per-label stamp and liveness.
    pub labels: BTreeMap<String, (Stamp, bool)>,
    /// Per-edge stamp and liveness, in edge id order.
    pub edges: Vec<(EdgeId, Stamp, bool)>,
    /// Per-reference stamp and liveness, in reference id order.
    pub refs: Vec<(RefId, Stamp, bool)>,
    /// Stamps of folded comments, in stamp order.
    pub comments: Vec<Stamp>,
    /// Folded gate resolutions, in stamp order.
    pub gates: Vec<(Stamp, ActorId)>,
}

impl From<NodeRecord> for RecordForm {
    fn from(r: NodeRecord) -> Self {
        let s = r.state;
        RecordForm {
            node: r.node,
            created: s.created,
            field_stamps: s.field_stamps,
            status_stamp: s.status_stamp,
            labels: s.labels,
            edges: s.edges.into_iter().map(|(k, (st, l))| (k, st, l)).collect(),
            refs: s.refs.into_iter().map(|(k, (st, l))| (k, st, l)).collect(),
            comments: s.comments.into_iter().collect(),
            gates: s.gates.into_iter().collect(),
        }
    }
}

impl From<RecordForm> for NodeRecord {
    fn from(w: RecordForm) -> Self {
        NodeRecord {
            node: w.node,
            state: NodeMergeState {
                created: w.created,
                field_stamps: w.field_stamps,
                status_stamp: w.status_stamp,
                labels: w.labels,
                edges: w.edges.into_iter().map(|(k, st, l)| (k, (st, l))).collect(),
                refs: w.refs.into_iter().map(|(k, st, l)| (k, (st, l))).collect(),
                comments: w.comments.into_iter().collect(),
                gates: w.gates.into_iter().collect(),
            },
        }
    }
}

fn invalid(what: &str, e: impl std::fmt::Display) -> Error {
    Error::InvalidArgs(format!("{what}: {e}"))
}

fn encode<T: Serialize>(what: &str, v: &T) -> Result<Value> {
    serde_json::to_value(v).map_err(|e| Error::Internal(format!("{what}: {e}")))
}

/// Typed decode that is closed at every depth: the input must equal the
/// re-serialized value, so unknown fields, missing fields and any list that
/// is not in its canonical order are refused.
fn decode_closed<T>(what: &str, value: &Value) -> Result<T>
where
    T: Serialize + for<'de> Deserialize<'de>,
{
    let typed: T = T::deserialize(value).map_err(|e| invalid(what, e))?;
    if &encode(what, &typed)? != value {
        return Err(invalid(
            what,
            "unexpected, missing or misordered fields (the form is closed)",
        ));
    }
    Ok(typed)
}

impl NodeRecord {
    /// The record as a JSON value in its [`RecordForm`].
    pub fn to_value(&self) -> Result<Value> {
        encode("reducer record", &RecordForm::from(self.clone()))
    }

    /// Decode a record from its [`RecordForm`] value, closed at every
    /// depth. `invalid_args` for anything [`NodeRecord::to_value`] would
    /// not have written.
    pub fn from_value(value: &Value) -> Result<Self> {
        // The round trip through `NodeRecord` puts every list into key
        // order, so a list that arrives in another order (or with a
        // duplicate key) does not compare equal and is refused.
        let form: RecordForm = RecordForm::deserialize(value).map_err(|e| invalid(RECORD, e))?;
        let record = NodeRecord::from(form);
        if &record.to_value()? != value {
            return Err(invalid(
                RECORD,
                "unexpected, missing or misordered fields (the form is closed)",
            ));
        }
        Ok(record)
    }
}

const RECORD: &str = "reducer record";
const BASE: &str = "base state";

/// Everything a store's reducer holds: every record (tombstoned nodes and
/// records without a create included) in node id order, and the clock.
///
/// The clock is not derivable from the records: a record keeps the stamps
/// that won, not every stamp that was issued.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BaseState {
    /// Every reducer record, in node id order.
    pub records: Vec<NodeRecord>,
    /// Lamport high-water marks, store-wide and per namespace.
    pub clock: ClockState,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BaseForm {
    clock: ClockState,
    records: Vec<Value>,
}

impl BaseState {
    /// Check the invariants [`crate::Store::base_state`] guarantees:
    /// records strictly ascending by node id (so none repeats) and no
    /// per-namespace clock value above the store-wide one.
    pub fn check(&self) -> Result<()> {
        for pair in self.records.windows(2) {
            if pair[0].node.id >= pair[1].node.id {
                return Err(invalid(
                    BASE,
                    format!(
                        "records are not in ascending node id order at {}",
                        pair[1].node.id.short()
                    ),
                ));
            }
        }
        for (ns, lamport) in &self.clock.namespaces {
            if *lamport > self.clock.lamport {
                return Err(invalid(
                    BASE,
                    format!(
                        "namespace {ns} is at lamport {lamport}, above the store-wide {}",
                        self.clock.lamport
                    ),
                ));
            }
        }
        Ok(())
    }

    /// Every namespace the base knows: those in the clock and those of its
    /// records.
    pub fn namespaces(&self) -> BTreeSet<Namespace> {
        self.clock
            .namespaces
            .keys()
            .chain(self.records.iter().map(|r| &r.node.ns))
            .cloned()
            .collect()
    }

    /// The state as a JSON value: `{"clock": .., "records": [..]}`.
    pub fn to_value(&self) -> Result<Value> {
        let records = self
            .records
            .iter()
            .map(NodeRecord::to_value)
            .collect::<Result<Vec<_>>>()?;
        encode(
            BASE,
            &BaseForm {
                clock: self.clock.clone(),
                records,
            },
        )
    }

    /// Decode a state from its value, closed at every depth, and
    /// [`check`](BaseState::check) it.
    pub fn from_value(value: &Value) -> Result<Self> {
        let form: BaseForm = decode_closed(BASE, value)?;
        let records = form
            .records
            .iter()
            .map(NodeRecord::from_value)
            .collect::<Result<Vec<_>>>()?;
        let state = BaseState {
            records,
            clock: form.clock,
        };
        state.check()?;
        Ok(state)
    }

    /// The state as canonical JSON text (sorted keys, no whitespace). Equal
    /// states have equal text.
    pub fn to_json(&self) -> Result<String> {
        let mut out = String::new();
        canonical_json(&self.to_value()?, &mut out);
        Ok(out)
    }

    /// Decode a state from JSON text (see [`BaseState::from_value`]).
    pub fn from_json(text: &str) -> Result<Self> {
        let value: Value = serde_json::from_str(text).map_err(|e| invalid(BASE, e))?;
        Self::from_value(&value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{NodeId, ReplicaId};
    use crate::merge::{Materializer, MergeTable, Projection};
    use crate::model::{Edge, ExternalRef, Iota, Op, Props, RefKind};
    use serde_json::json;

    fn iota(lamport: u64, target: NodeId, by: Option<&str>, op: Op) -> Iota {
        Iota {
            lamport,
            replica: ReplicaId::new("r1"),
            at: 1000 + lamport as i64,
            ns: Namespace::new("work"),
            target,
            by: by.map(ActorId::new),
            op,
        }
    }

    /// One record with every part of the merge state populated.
    fn full_record() -> NodeRecord {
        let policy = MergeTable::new();
        let mut p = Projection::new();
        let mut create = iota(
            1,
            NodeId::ZERO,
            None,
            Op::Create {
                kind: "issue".into(),
                props: Props::from([("title".into(), json!("a"))]),
            },
        );
        create.target = create.derived_node_id();
        let id = create.target;
        p.fold(&create, &policy);
        let mut edge = iota(
            2,
            id,
            None,
            Op::EdgeAdd(Edge {
                id: EdgeId::ZERO,
                from: id,
                to: id,
                ty: "related".into(),
                props: Props::new(),
            }),
        );
        let eid = edge.derived_edge_id();
        if let Op::EdgeAdd(e) = &mut edge.op {
            e.id = eid;
        }
        let mut r = iota(
            3,
            id,
            None,
            Op::RefAdd(ExternalRef {
                id: RefId::ZERO,
                kind: RefKind::Url,
                target: "https://example.com".into(),
                role: None,
            }),
        );
        let rid = r.derived_ref_id();
        if let Op::RefAdd(x) = &mut r.op {
            x.id = rid;
        }
        for i in [
            edge,
            r,
            iota(4, id, None, Op::LabelAdd { label: "p1".into() }),
            iota(5, id, Some("bob"), Op::Comment { body: "hi".into() }),
            iota(
                6,
                id,
                None,
                Op::GateResolve {
                    by: ActorId::new("carol"),
                },
            ),
            iota(7, id, None, Op::Close { reason: None }),
        ] {
            p.fold(&i, &policy);
        }
        p.record(&id).unwrap().clone()
    }

    #[test]
    fn record_form_has_the_owner_wire_shape() {
        let rec = full_record();
        let v = rec.to_value().unwrap();
        let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        let mut expected = vec![
            "node",
            "created",
            "field_stamps",
            "status_stamp",
            "labels",
            "edges",
            "refs",
            "comments",
            "gates",
        ];
        expected.sort_unstable();
        let mut got = keys.clone();
        got.sort_unstable();
        assert_eq!(got, expected);
        assert_eq!(v["created"], json!({"lamport": 1, "replica": "r1"}));
        assert_eq!(
            v["labels"]["p1"],
            json!([{"lamport": 4, "replica": "r1"}, true])
        );
        assert_eq!(v["edges"][0][1], json!({"lamport": 2, "replica": "r1"}));
        assert_eq!(v["edges"][0][2], json!(true));
        assert_eq!(v["comments"], json!([{"lamport": 5, "replica": "r1"}]));
        assert_eq!(
            v["gates"],
            json!([[{"lamport": 6, "replica": "r1"}, "carol"]])
        );
        assert_eq!(NodeRecord::from_value(&v).unwrap(), rec);
        // The derived serde form and the strict one agree.
        let form: RecordForm = serde_json::from_value(v).unwrap();
        assert_eq!(NodeRecord::from(form), rec);
    }

    #[test]
    fn record_decode_is_closed_at_every_depth() {
        let good = full_record().to_value().unwrap();
        let refused = |v: &Value| {
            let err = NodeRecord::from_value(v).unwrap_err();
            assert_eq!(err.code(), "invalid_args", "{err}");
        };

        let mut v = good.clone();
        v["extra"] = json!(1);
        refused(&v);
        // Inside `node`, where plain serde accepts an unknown field.
        let mut v = good.clone();
        v["node"]["extra"] = json!(1);
        assert!(serde_json::from_value::<RecordForm>(v.clone()).is_ok());
        refused(&v);
        let mut v = good.clone();
        v["node"]["comments"][0]["extra"] = json!(1);
        refused(&v);
        let mut v = good.clone();
        v["created"]["extra"] = json!(1);
        refused(&v);
        let mut v = good.clone();
        v["node"]["edges_out"][0]["extra"] = json!(1);
        refused(&v);
        // A defaulted field may not be left out.
        let mut v = good.clone();
        v["node"].as_object_mut().unwrap().remove("updated_at");
        refused(&v);
        let mut v = good.clone();
        v.as_object_mut().unwrap().remove("gates");
        refused(&v);
        // A repeated key in a list form.
        let mut v = good.clone();
        let first = v["comments"][0].clone();
        v["comments"].as_array_mut().unwrap().push(first);
        refused(&v);
    }

    #[test]
    fn base_state_is_checked_and_closed() {
        let rec = full_record();
        let base = BaseState {
            records: vec![rec.clone()],
            clock: ClockState {
                lamport: 9,
                namespaces: BTreeMap::from([(Namespace::new("work"), 7)]),
            },
        };
        let text = base.to_json().unwrap();
        assert!(text.starts_with(r#"{"clock":{"lamport":9,"namespaces":{"work":7}},"records":[{"#));
        assert_eq!(BaseState::from_json(&text).unwrap(), base);
        assert_eq!(base.namespaces(), BTreeSet::from([Namespace::new("work")]));

        let refused = |b: &BaseState| assert_eq!(b.check().unwrap_err().code(), "invalid_args");
        let mut dup = base.clone();
        dup.records.push(rec);
        refused(&dup);
        assert_eq!(
            BaseState::from_value(&dup.to_value().unwrap())
                .unwrap_err()
                .code(),
            "invalid_args"
        );
        let mut ahead = base.clone();
        ahead.clock.namespaces.insert(Namespace::new("work"), 10);
        refused(&ahead);

        let mut v = base.to_value().unwrap();
        v["clock"]["extra"] = json!(1);
        assert!(BaseState::from_value(&v).is_err());
        let mut v = base.to_value().unwrap();
        v["extra"] = json!(1);
        assert!(BaseState::from_value(&v).is_err());
        let mut v = base.to_value().unwrap();
        v["records"][0]["node"]["extra"] = json!(1);
        assert!(BaseState::from_value(&v).is_err());
    }
}
