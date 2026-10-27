# /// script
# requires-python = ">=3.11"
# ///
"""Build the frozen oracle files `capture/scenarios.json` and `capture/coverage.json`.

Run ONCE before any candidate code exists (Issue 1.1). Deterministic: same inputs, same bytes.
After the freeze commit, re-running must reproduce identical files; any intended change is an
amendment (see contracts.md section 0) and must not be made by editing this script silently.

    uv run --no-project capture/build_capture.py          # from the bundle root
"""
from __future__ import annotations

import hashlib
import json
import sys
from pathlib import Path

BUNDLE = Path(__file__).resolve().parent.parent
CAP = BUNDLE / "capture"
REF = BUNDLE / "references"

# --------------------------------------------------------------------------------------------
# Apps: readiness roles mirror shipped apps/*.toml at 30052b3 (issue, provenance, guidance).
# "ontology" is a modelled lineage-only app (NB-3); no shipped AppSpec defines it.
# --------------------------------------------------------------------------------------------
APPS = {
    "issue": {
        "source": "apps/issue.toml@30052b3",
        "roles": {"blocks": "dependency", "parent-child": "parent", "waits-for": "children"},
        "lineage": ["related", "discovered-from"],
        "actionable": ["open"], "done": ["closed"],
        "gate_kinds": ["gate"], "exclude_kinds": ["gate"], "default_status": "open",
        "statuses": ["open", "in_progress", "blocked", "deferred", "closed"],
    },
    "provenance": {
        "source": "apps/provenance.toml@30052b3",
        "roles": {"supports": "blocker", "refutes": "blocker", "derived-from": "dependency"},
        "lineage": ["cites"],
        "actionable": ["proposed", "contested"], "done": ["closed", "accepted", "retracted"],
        "gate_kinds": [], "exclude_kinds": ["source", "evidence"], "default_status": "proposed",
        "statuses": ["proposed", "contested", "accepted", "retracted", "closed", "open"],
    },
    "issue-cancel": {
        "source": "modelled extension of apps/issue.toml: adds a 'canceled' state that is NOT a done status (not shipped)",
        "roles": {"blocks": "dependency", "parent-child": "parent", "waits-for": "children"},
        "lineage": ["related", "discovered-from"],
        "actionable": ["open"], "done": ["closed"],
        "gate_kinds": ["gate"], "exclude_kinds": ["gate"], "default_status": "open",
        "statuses": ["open", "in_progress", "blocked", "deferred", "closed", "canceled"],
        "cancel_status": "canceled",
    },
    "issue-cascade": {
        "source": "modelled extension of issue-cancel: declares an app cascade 'cancel direct dependents of a deleted node' (not shipped)",
        "roles": {"blocks": "dependency", "parent-child": "parent", "waits-for": "children"},
        "lineage": ["related", "discovered-from"],
        "actionable": ["open"], "done": ["closed"],
        "gate_kinds": ["gate"], "exclude_kinds": ["gate"], "default_status": "open",
        "statuses": ["open", "in_progress", "blocked", "deferred", "closed", "canceled"],
        "cancel_status": "canceled",
        "cascade": {"on_delete": "cancel-direct-dependents", "edge_types": ["blocks"]},
    },
    "guidance": {
        "source": "apps/guidance.toml@30052b3 (no [readiness] table: nothing is actionable)",
        "roles": {}, "lineage": ["supersedes", "elaborates"],
        "actionable": [], "done": [], "gate_kinds": [], "exclude_kinds": [],
        "default_status": "active", "statuses": ["active", "superseded", "retired"],
    },
    "ontology": {
        "source": "modelled (NB-3); no shipped AppSpec",
        "roles": {}, "lineage": ["subClassOf", "equivalentTo", "partOf", "hasPart"],
        "actionable": [], "done": [], "gate_kinds": [], "exclude_kinds": [],
        "default_status": "defined", "statuses": ["defined"],
    },
}

ALL = {"id": "op", "write": ["a", "b"], "read": ["a", "b"]}


def c(node, kind="task", ns="a", status=None):
    d = {"create": node, "kind": kind, "ns": ns}
    if status:
        d["status"] = status
    return d


def e(eid, frm, to, ty="blocks", payload=None, merged=False):
    d = {"edge": eid, "from": frm, "to": to, "type": ty, "payload": payload or {}}
    if merged:
        d["merged"] = True  # arrived by merge: local cycle validation did not apply (ADR 0004)
    return d


SCEN: list[dict] = []


def S(sid, family, title, app, setup, steps, asserts, *, actor=None, replicas=None,
      baseline=None, binding_note=None):
    s = {"id": sid, "family": family, "title": title, "app": app, "actor": actor or ALL,
         "setup": setup, "steps": steps}
    if replicas:
        s["replicas"] = replicas
    s["assertions"] = []
    for i, (ob, chk) in enumerate(asserts, 1):
        s["assertions"].append({"id": f"A-{sid}-{i}", "obligation": ob,
                                "binding": ob.startswith("OB-"), "check": chk})
    if baseline:
        s["baseline"] = baseline
    if binding_note:
        s["note"] = binding_note
    SCEN.append(s)


REL = {"kind": "release_mechanisms", "allowed": ["completion", "named-edge-removal"]}
NOC = {"kind": "no_completion_fabricated"}
STR = {"kind": "stranded_reported"}

# ---------------- F01 target state ----------------
S("S-F01-01", "F01", "Delete an unfinished prerequisite with one dependent and one association", "issue",
  [c("A"), c("D"), c("C"), e("e1", "A", "D"), e("e2", "D", "C", "related")],
  [{"delete": "D", "op": "del1"}],
  [("OB-01", NOC), ("OB-02", REL), ("OB-01", {"kind": "status", "node": "D", "expect": "open"}),
   ("OB-04", {"kind": "tombstoned", "node": "D", "expect": True}),
   ("OB-06", {"kind": "edge_history", "edge": "e1"}), ("OB-06", {"kind": "edge_history", "edge": "e2"}),
   ("OB-10", STR), ("PM-07", {"kind": "ready", "node": "A", "expect": True})],
  baseline="B-01")
S("S-F01-02", "F01", "Delete a completed prerequisite", "issue",
  [c("A"), c("D", status="closed"), e("e1", "A", "D")],
  [{"delete": "D", "op": "del1"}],
  [("OB-01", NOC), ("OB-02", REL), ("OB-01", {"kind": "status", "node": "D", "expect": "closed"}),
   ("OB-11", {"kind": "newly_ready", "expect": []}), ("OB-11", {"kind": "frontier", "expect": ["A"]}),
   ("OB-06", {"kind": "edge_history", "edge": "e1"})],
  baseline="B-02")
S("S-F01-03", "F01", "Delete an excluded unfinished prerequisite", "issue",
  [c("A"), c("D"), e("e1", "A", "D"), {"exclude": "D"}],
  [{"checkpoint": "excluded"}, {"delete": "D", "op": "del1"}],
  [("OB-03", {"kind": "blocked_by", "node": "A", "by": "D", "expect": True, "at": "excluded"}),
   ("OB-03", {"kind": "participation", "node": "D", "expect": "excluded"}),
   ("OB-01", NOC), ("OB-02", REL), ("OB-01", {"kind": "status", "node": "D", "expect": "open"}), ("OB-10", STR)])
S("S-F01-04", "F01", "Exclusion alone never releases (no deletion)", "issue",
  [c("A"), c("D"), e("e1", "A", "D")],
  [{"exclude": "D"}],
  [("OB-03", {"kind": "blocked_by", "node": "A", "by": "D", "expect": True}),
   ("OB-03", {"kind": "tombstoned", "node": "D", "expect": False}),
   ("OB-02", REL), ("OB-01", NOC)])

# ---------------- F02 incident direction ----------------
S("S-F02-01", "F02", "Outgoing dependency of the deleted node (D waits on Y)", "issue",
  [c("D"), c("Y"), e("e1", "D", "Y")],
  [{"delete": "D", "op": "del1"}],
  [("OB-04", {"kind": "ready", "node": "Y", "expect": True}),
   ("OB-01", {"kind": "status", "node": "Y", "expect": "open"}),
   ("OB-04", {"kind": "edge_effective", "edge": "e1", "expect": False}),
   ("OB-06", {"kind": "edge_history", "edge": "e1"}), ("OB-01", NOC), ("OB-02", REL)])
S("S-F02-02", "F02", "Blocker role: deleting the supporting evidence (outgoing edge) of a claim", "provenance",
  [c("E", "evidence"), c("C", "claim"), e("e1", "E", "C", "supports", {"confidence": 0.8})],
  [{"delete": "E", "op": "del1"}],
  [("OB-01", {"kind": "status", "node": "C", "expect": "proposed"}), ("OB-01", NOC), ("OB-02", REL),
   ("OB-06", {"kind": "edge_history", "edge": "e1"}), ("OB-10", STR),
   ("PM-07", {"kind": "ready", "node": "C", "expect": True})])
S("S-F02-03", "F02", "Parent role: deleting a blocked parent", "issue",
  [c("K"), c("P", "epic"), c("Z"), e("e1", "K", "P", "parent-child"), e("e2", "P", "Z")],
  [{"delete": "P", "op": "del1"}],
  [("OB-04", {"kind": "blocked_by", "node": "K", "by": "P", "expect": True, "at": "setup"}),
   ("OB-01", {"kind": "status", "node": "K", "expect": "open"}), ("OB-01", NOC), ("OB-02", REL),
   ("OB-06", {"kind": "edge_history", "edge": "e1"}), ("OB-10", STR),
   ("OB-18", {"kind": "status", "node": "Z", "expect": "open"}),
   ("PM-07", {"kind": "ready", "node": "K", "expect": True})])
S("S-F02-04", "F02", "Children role: deleting an unfinished child that a waiter waits on", "issue",
  [c("W"), c("P", "epic"), c("K"), e("e1", "W", "P", "waits-for"), e("e2", "K", "P", "parent-child")],
  [{"delete": "K", "op": "del1"}],
  [("OB-04", {"kind": "blocked_by", "node": "W", "by": "K", "expect": True, "at": "setup"}),
   ("OB-18", {"kind": "status", "node": "P", "expect": "open"}), ("OB-01", NOC), ("OB-02", REL),
   ("OB-06", {"kind": "edge_history", "edge": "e2"}), ("OB-10", STR),
   ("PM-07", {"kind": "ready", "node": "W", "expect": True})])

# ---------------- F03 edge types ----------------
S("S-F03-01", "F03", "Mixed incident types: blocking, association and lineage", "issue",
  [c("A"), c("D"), c("R"), c("Q"), e("e1", "A", "D"), e("e2", "R", "D", "related"),
   e("e3", "D", "Q", "discovered-from")],
  [{"delete": "D", "op": "del1"}],
  [("OB-04", {"kind": "edge_effective", "edge": "e1", "expect": False}),
   ("OB-06", {"kind": "edge_history", "edge": "e1"}), ("OB-06", {"kind": "edge_history", "edge": "e2"}),
   ("OB-06", {"kind": "edge_history", "edge": "e3"}),
   ("OB-04", {"kind": "ready", "node": "R", "expect": True}), ("OB-04", {"kind": "ready", "node": "Q", "expect": True}),
   ("OB-02", REL), ("OB-01", NOC)])
S("S-F03-02", "F03", "Provenance lineage: delete a cited source", "provenance",
  [c("C", "claim"), c("SRC", "source"), e("e1", "C", "SRC", "cites")],
  [{"delete": "SRC", "op": "del1"}],
  [("OB-17", {"kind": "edge_history", "edge": "e1"}),
   ("OB-17", {"kind": "status", "node": "C", "expect": "proposed"}),
   ("OB-04", {"kind": "ready", "node": "C", "expect": True}), ("OB-01", NOC), ("OB-02", REL)])

# ---------------- F04 parallel / self-loop / irrelevant ----------------
S("S-F04-01", "F04", "Parallel assertions; one independently removed before deletion", "issue",
  [c("A"), c("D"), e("e1", "A", "D", payload={"why": "first"}), e("e2", "A", "D", payload={"why": "second"}),
   {"remove_edge": "e1", "name": "manual-1"}],
  [{"delete": "D", "op": "del1"}],
  [("OB-06", {"kind": "edge_history", "edge": "e1", "removed_by": ["manual-1"], "distinct_from": ["e2"]}),
   ("OB-06", {"kind": "edge_history", "edge": "e2", "distinct_from": ["e1"]}),
   ("OB-02", REL), ("OB-01", NOC), ("OB-10", STR)])
S("S-F04-02", "F04", "Non-blocking self-loop counted once", "issue",
  [c("A"), c("D"), e("e1", "A", "D"), e("e2", "D", "D", "related")],
  [{"delete": "D", "op": "del1"}],
  [("OB-04", {"kind": "report_edge_count", "step": 0, "expect": 2}),
   ("OB-06", {"kind": "edge_history", "edge": "e2"}), ("OB-02", REL), ("OB-01", NOC)])
S("S-F04-03", "F04", "Irrelevant non-blocking edges elsewhere are untouched", "issue",
  [c("A"), c("B"), c("D"), e("e1", "A", "B", "related"), e("e2", "B", "D", "related")],
  [{"delete": "D", "op": "del1"}],
  [("OB-11", {"kind": "newly_ready", "expect": []}), ("OB-11", {"kind": "frontier", "expect": ["A", "B"]}),
   ("OB-04", {"kind": "edge_effective", "edge": "e1", "expect": True}), ("OB-01", NOC), ("OB-02", REL)])

# ---------------- F05 topology ----------------
DIAMOND = [c("A"), c("B"), c("C"), c("D"), e("e1", "A", "B"), e("e2", "A", "C"), e("e3", "B", "D"), e("e4", "C", "D")]
S("S-F05-01", "F05", "Diamond: delete the shared sink; multi-ready frontier", "issue", DIAMOND,
  [{"delete": "D", "op": "del1"}],
  [("OB-11", {"kind": "blocked_by", "node": "A", "by": "B", "expect": True}),
   ("OB-11", {"kind": "blocked_by", "node": "A", "by": "C", "expect": True}),
   ("OB-01", NOC), ("OB-02", REL), ("OB-10", STR),
   ("OB-11", {"kind": "components", "expect": [["A", "B", "C"]]}),
   ("PM-07", {"kind": "frontier", "expect": ["B", "C"]})],
  baseline="B-05")
S("S-F05-02", "F05", "Diamond: delete one branch; join stays blocked by the other", "issue", DIAMOND,
  [{"delete": "B", "op": "del1"}],
  [("OB-11", {"kind": "blocked_by", "node": "A", "by": "C", "expect": True}),
   ("OB-11", {"kind": "newly_ready", "expect": []}), ("OB-11", {"kind": "frontier", "expect": ["D"]}),
   ("OB-01", NOC), ("OB-02", REL)])
S("S-F05-03", "F05", "Chain split into disconnected components", "issue",
  [c("W"), c("X"), c("M"), c("Y"), e("e0", "W", "X"), e("e1", "X", "M"), e("e2", "M", "Y")],
  [{"delete": "M", "op": "del1"}],
  [("OB-11", {"kind": "components", "expect": [["W", "X"], ["Y"]]}), ("OB-01", NOC), ("OB-02", REL),
   ("OB-11", {"kind": "blocked_by", "node": "W", "by": "X", "expect": True}), ("OB-10", STR),
   ("PM-07", {"kind": "frontier", "expect": ["X", "Y"]})])
S("S-F05-04", "F05", "Empty frontier stays explicitly empty", "issue",
  [c("A"), c("D"), c("G", "gate"), e("e1", "A", "D"), e("e2", "A", "G")],
  [{"delete": "D", "op": "del1"}],
  [("OB-11", {"kind": "frontier", "expect": []}), ("OB-11", {"kind": "newly_ready", "expect": []}),
   ("OB-11", {"kind": "blocked_by", "node": "A", "by": "G", "expect": True}), ("OB-01", NOC), ("OB-02", REL)])

# ---------------- F06 cycles ----------------
S("S-F06-01", "F06", "Ontology data cycle: delete one member", "ontology",
  [c("Dog", "concept"), c("Canine", "concept"), c("Mammal", "concept"),
   e("e1", "Dog", "Canine", "equivalentTo"), e("e2", "Canine", "Dog", "equivalentTo"),
   e("e3", "Dog", "Mammal", "subClassOf")],
  [{"delete": "Canine", "op": "del1"}],
  [("OB-12", {"kind": "components", "expect": [["Dog", "Mammal"]]}),
   ("OB-17", {"kind": "edge_history", "edge": "e1"}), ("OB-17", {"kind": "edge_history", "edge": "e2"}),
   ("OB-17", {"kind": "status", "node": "Dog", "expect": "defined"}), ("OB-01", NOC),
   ("OB-11", {"kind": "frontier", "expect": []})])
S("S-F06-02", "F06", "Merged blocking cycle (#16 input): delete one member", "issue",
  [c("X"), c("Y"), c("Z"), e("e1", "X", "Y"), e("e2", "Y", "X", merged=True), e("e3", "Z", "Y")],
  [{"delete": "X", "op": "del1"}],
  [("OB-12", {"kind": "blocked_by", "node": "Y", "by": "X", "expect": True, "at": "setup"}),
   ("OB-12", {"kind": "blocked_by", "node": "X", "by": "Y", "expect": True, "at": "setup"}),
   ("OB-01", NOC), ("OB-02", REL), ("OB-10", STR),
   ("OB-12", {"kind": "blocked_by", "node": "Z", "by": "Y", "expect": True}),
   ("PM-07", {"kind": "ready", "node": "Y", "expect": True})],
  baseline="B-09")
S("S-F06-03", "F06", "Merged parent cycle (#15 input): delete one member", "issue",
  [c("P", "epic"), c("Q", "epic"), c("Z"), e("e1", "P", "Q", "parent-child"),
   e("e2", "Q", "P", "parent-child", merged=True), e("e3", "P", "Z")],
  [{"delete": "Q", "op": "del1"}],
  [("OB-01", NOC), ("OB-02", REL), ("OB-01", {"kind": "status", "node": "P", "expect": "open"}),
   ("OB-12", {"kind": "blocked_by", "node": "P", "by": "Z", "expect": True}),
   ("OB-06", {"kind": "edge_history", "edge": "e2"})],
  baseline="B-08")

# ---------------- F07 identity ----------------
S("S-F07-01", "F07", "Payload update then deletion: payload retained under birth identity", "issue",
  [c("A"), c("D"), e("e1", "A", "D", payload={"weight": 1})],
  [{"update_edge": "e1", "key": "weight", "value": 2}, {"delete": "D", "op": "del1"}],
  [("OB-06", {"kind": "edge_history", "edge": "e1", "payload": {"weight": 2}}),
   ("OB-02", REL), ("OB-01", NOC)])
S("S-F07-02", "F07", "Re-adding a removed relationship creates a new instance", "issue",
  [c("A"), c("D"), e("e1", "A", "D"), {"remove_edge": "e1", "name": "manual-1"}, e("e3", "A", "D")],
  [{"delete": "D", "op": "del1"}],
  [("OB-06", {"kind": "edge_history", "edge": "e1", "removed_by": ["manual-1"], "distinct_from": ["e3"]}),
   ("OB-06", {"kind": "edge_history", "edge": "e3", "distinct_from": ["e1"]}), ("OB-02", REL), ("OB-01", NOC)],
  baseline="B-06")
S("S-F07-03", "F07", "Payload update after removal does not restore", "issue",
  [c("A"), c("D"), e("e1", "A", "D")],
  [{"remove_edge": "e1", "name": "manual-1"}, {"update_edge": "e1", "key": "weight", "value": 5}],
  [("OB-07", {"kind": "edge_effective", "edge": "e1", "expect": False}),
   ("OB-07", {"kind": "outcome_in", "step": 1, "expect": ["applied", "refused"]}),
   ("OB-06", {"kind": "edge_history", "edge": "e1", "removed_by": ["manual-1"]}),
   ("OB-02", REL), ("OB-01", NOC)])

# ---------------- F08 cross-namespace / authority ----------------
X_IN = [c("X", ns="a"), c("D", ns="b"), e("e1", "X", "D")]
S("S-F08-01", "F08", "Foreign incoming edge, actor may read but not write its namespace", "issue", X_IN,
  [{"delete": "D", "op": "del1", "mode": "strict"}],
  [("OB-05", {"kind": "outcome_in", "step": 0, "expect": ["refused", "applied", "partial"]}),
   ("OB-02", REL), ("OB-01", NOC), ("OB-10", STR)],
  actor={"id": "op", "write": ["b"], "read": ["a", "b"]}, baseline="B-03")
S("S-F08-02", "F08", "Foreign incoming edge, actor can neither read nor write it", "issue", X_IN,
  [{"delete": "D", "op": "del1", "mode": "strict"}],
  [("OB-05", {"kind": "no_disclosure", "step": 0, "hidden": ["X", "e1"]}),
   ("OB-02", REL), ("OB-01", NOC), ("OB-10", STR)],
  actor={"id": "op", "write": ["b"], "read": ["b"]}, baseline="B-10")
S("S-F08-03", "F08", "Authorized cross-namespace deletion", "issue", X_IN,
  [{"delete": "D", "op": "del1", "mode": "strict"}],
  [("OB-05", {"kind": "outcome", "step": 0, "expect": "applied"}), ("OB-02", REL), ("OB-01", NOC),
   ("OB-06", {"kind": "edge_history", "edge": "e1"}), ("PM-07", {"kind": "ready", "node": "X", "expect": True})])
S("S-F08-04", "F08", "Partial mode without foreign authority", "issue", X_IN,
  [{"delete": "D", "op": "del1", "mode": "partial"}],
  [("OB-05", {"kind": "outcome_in", "step": 0, "expect": ["partial", "applied"]}),
   ("OB-05", {"kind": "no_disclosure", "step": 0, "hidden": ["X", "e1"]}),
   ("OB-02", REL), ("OB-01", NOC), ("OB-10", STR)],
  actor={"id": "op", "write": ["b"], "read": ["b"]})

# ---------------- F09 refs / effects ----------------
S("S-F09-01", "F09", "External ref on deleted node: inert through deletion and cold rebuild", "issue",
  [c("A"), c("D"), e("e1", "A", "D"), {"ref": "D", "value": "gh:dixson3/pim#24"}],
  [{"delete": "D", "op": "del1"}, {"rebuild": True}],
  [("OB-16", {"kind": "effects", "expect": 0}), ("OB-16", {"kind": "resolver_calls", "expect": 0}),
   ("OB-16", {"kind": "ref_history", "node": "D", "value": "gh:dixson3/pim#24"}),
   ("OB-08", {"kind": "rebuild_equal"}), ("OB-02", REL), ("OB-01", NOC)],
  baseline="B-11")

# ---------------- F10 non-task memory ----------------
S("S-F10-01", "F10", "Guidance: delete a mistaken superseding rule", "guidance",
  [c("R1", "rule", status="superseded"), c("R2", "rule"), e("e1", "R2", "R1", "supersedes")],
  [{"delete": "R2", "op": "del1"}],
  [("OB-17", {"kind": "status", "node": "R1", "expect": "superseded"}),
   ("OB-17", {"kind": "edge_history", "edge": "e1"}), ("OB-01", NOC), ("OB-11", {"kind": "frontier", "expect": []})])
S("S-F10-02", "F10", "Provenance: delete refuting evidence; no acceptance is fabricated", "provenance",
  [c("E1", "evidence"), c("E2", "evidence"), c("C", "claim"),
   e("e1", "E1", "C", "supports", {"confidence": 0.8}), e("e2", "E2", "C", "refutes", {"confidence": 0.6})],
  [{"delete": "E2", "op": "del1"}],
  [("OB-17", {"kind": "status", "node": "C", "expect": "proposed"}),
   ("OB-17", {"kind": "edge_history", "edge": "e2", "payload": {"confidence": 0.6}}),
   ("OB-17", {"kind": "blocked_by", "node": "C", "by": "E1", "expect": True}), ("OB-01", NOC), ("OB-02", REL)])
S("S-F10-03", "F10", "Provenance: delete the claim another claim is derived from", "provenance",
  [c("C1", "claim"), c("C2", "claim"), e("e1", "C2", "C1", "derived-from")],
  [{"delete": "C1", "op": "del1"}],
  [("OB-17", {"kind": "status", "node": "C2", "expect": "proposed"}), ("OB-01", NOC), ("OB-02", REL),
   ("OB-17", {"kind": "edge_history", "edge": "e1"}), ("OB-10", STR)])

# ---------------- F11 concurrency ----------------
S("S-F11-01", "F11", "Late incoming dependency from a replica that did not see the deletion", "issue",
  [c("A"), c("D")], [],
  [("OB-08", {"kind": "converges"}), ("OB-02", REL), ("OB-01", NOC), ("OB-10", STR),
   ("OB-06", {"kind": "edge_history", "edge": "late1"})],
  replicas=[{"id": "r1", "steps": [{"delete": "D", "op": "del1"}]},
            {"id": "r2", "steps": [{"add_edge": "late1", "from": "A", "to": "D", "type": "blocks"}]}],
  baseline="B-04")
S("S-F11-02", "F11", "Late outgoing blocker-role edge from a deleted evidence node", "provenance",
  [c("E", "evidence"), c("C", "claim")], [],
  [("OB-08", {"kind": "converges"}), ("OB-02", REL), ("OB-01", NOC), ("OB-10", STR),
   ("OB-01", {"kind": "status", "node": "C", "expect": "proposed"})],
  replicas=[{"id": "r1", "steps": [{"delete": "E", "op": "del1"}]},
            {"id": "r2", "steps": [{"add_edge": "late1", "from": "E", "to": "C", "type": "supports",
                                    "payload": {"confidence": 0.9}}]}])
S("S-F11-03", "F11", "Concurrent deletion and independent removal of the same edge", "issue",
  [c("A"), c("D"), e("e1", "A", "D")], [],
  [("OB-08", {"kind": "converges"}), ("OB-02", REL), ("OB-01", NOC),
   ("OB-06", {"kind": "edge_history", "edge": "e1", "removed_by": ["manual-1"]})],
  replicas=[{"id": "r1", "steps": [{"delete": "D", "op": "del1"}]},
            {"id": "r2", "steps": [{"remove_edge": "e1", "name": "manual-1"}]}])
S("S-F11-04", "F11", "Duplicate delivery and retry of one deletion operation", "issue",
  [c("A"), c("D"), e("e1", "A", "D"), c("B"), e("e2", "D", "B", "related")], [],
  [("OB-08", {"kind": "converges"}), ("OB-08", {"kind": "removal_records", "edge": "e1", "expect_max": 1}),
   ("OB-02", REL), ("OB-01", NOC)],
  replicas=[{"id": "r1", "steps": [{"delete": "D", "op": "del1"}, {"retry": "del1"}],
             "duplicate_delivery": True}])
S("S-F11-05", "F11", "Interrupted multi-namespace deletion, then retry", "issue", X_IN,
  [{"delete": "D", "op": "del1", "mode": "strict", "interrupt_after_phase": 1}, {"retry": "del1"}],
  [("OB-09", {"kind": "release_mechanisms", "allowed": ["completion", "named-edge-removal"], "at": 0}),
   ("OB-09", {"kind": "stranded_reported", "at": 0}), ("OB-09", {"kind": "no_completion_fabricated", "at": 0}),
   ("OB-09", {"kind": "removal_records", "edge": "e1", "expect_max": 1}),
   ("OB-02", REL), ("OB-01", NOC), ("OB-10", STR)])
S("S-F11-06", "F11", "Concurrent deletion and edge payload update", "issue",
  [c("A"), c("D"), e("e1", "A", "D", payload={"weight": 1})], [],
  [("OB-08", {"kind": "converges"}), ("OB-07", {"kind": "edge_effective", "edge": "e1", "expect": False}),
   ("OB-06", {"kind": "edge_history", "edge": "e1", "payload": {"weight": 9}}), ("OB-02", REL), ("OB-01", NOC)],
  replicas=[{"id": "r1", "steps": [{"delete": "D", "op": "del1"}]},
            {"id": "r2", "steps": [{"update_edge": "e1", "key": "weight", "value": 9}]}])
S("S-F11-07", "F11", "Diamond: concurrent deletion and completion, then cold rebuild", "issue", DIAMOND, [],
  [("OB-08", {"kind": "converges"}), ("OB-08", {"kind": "rebuild_equal"}), ("OB-02", REL),
   ("OB-01", {"kind": "status", "node": "C", "expect": "closed"}),
   ("OB-01", {"kind": "status", "node": "B", "expect": "open"}),
   ("OB-11", {"kind": "blocked_by", "node": "A", "by": "B", "expect": True})],
  replicas=[{"id": "r1", "steps": [{"delete": "D", "op": "del1"}]},
            {"id": "r2", "steps": [{"status": "C", "value": "closed"}]}])

# ---------------- F12 restore ----------------
RS = [c("A"), c("D"), c("Q"), e("e1", "A", "D"), e("e2", "D", "Q", "related")]
S("S-F12-01", "F12", "Delete then restore", "issue", RS,
  [{"delete": "D", "op": "del1"}, {"restore": "D", "op": "del1"}],
  [("OB-07", {"kind": "outcome_in", "step": 1, "expect": ["applied", "unsupported"]}),
   ("OB-01", NOC), ("OB-01", {"kind": "status", "node": "D", "expect": "open"}), ("OB-02", REL),
   ("PM-06", {"kind": "edge_effective", "edge": "e1", "expect": True}),
   ("PM-06", {"kind": "tombstoned", "node": "D", "expect": False})],
  baseline="B-07")
S("S-F12-02", "F12", "Restore must not resurrect an earlier independent removal", "issue", RS,
  [{"remove_edge": "e1", "name": "manual-1"}, {"delete": "D", "op": "del1"}, {"restore": "D", "op": "del1"}],
  [("OB-07", {"kind": "edge_effective", "edge": "e1", "expect": False}),
   ("OB-06", {"kind": "edge_history", "edge": "e1", "removed_by": ["manual-1"]}), ("OB-02", REL), ("OB-01", NOC)])
S("S-F12-03", "F12", "Concurrent restore and independent removal", "issue", RS, [],
  [("OB-08", {"kind": "converges"}), ("OB-07", {"kind": "edge_effective", "edge": "e1", "expect": False}),
   ("OB-02", REL), ("OB-01", NOC)],
  replicas=[{"id": "r1", "steps": [{"delete": "D", "op": "del1"}, {"restore": "D", "op": "del1"}]},
            {"id": "r2", "steps": [{"remove_edge": "e1", "name": "manual-1"}]}])
S("S-F12-04", "F12", "Concurrent restore and payload update", "issue",
  [c("A"), c("D"), e("e1", "A", "D", payload={"weight": 1})], [],
  [("OB-08", {"kind": "converges"}), ("OB-06", {"kind": "edge_history", "edge": "e1", "payload": {"weight": 7}}),
   ("OB-02", REL), ("OB-01", NOC)],
  replicas=[{"id": "r1", "steps": [{"delete": "D", "op": "del1"}, {"restore": "D", "op": "del1"}]},
            {"id": "r2", "steps": [{"update_edge": "e1", "key": "weight", "value": 7}]}])
S("S-F12-05", "F12", "Concurrent restore and late edge", "issue", [c("A"), c("A2"), c("D"), e("e1", "A", "D")], [],
  [("OB-08", {"kind": "converges"}), ("OB-02", REL), ("OB-01", NOC), ("OB-10", STR),
   ("OB-06", {"kind": "edge_history", "edge": "late1"})],
  replicas=[{"id": "r1", "steps": [{"delete": "D", "op": "del1"}, {"restore": "D", "op": "del1"}]},
            {"id": "r2", "steps": [{"add_edge": "late1", "from": "A2", "to": "D", "type": "blocks"}]}])

# ---------------- F13 preview ----------------
S("S-F13-01", "F13", "Deterministic preview then token apply (chain split)", "issue",
  [c("W"), c("X"), c("M"), c("Y"), e("e0", "W", "X"), e("e1", "X", "M"), e("e2", "M", "Y")],
  [{"preview": "M", "as": "p1"}, {"preview": "M", "as": "p2"}, {"apply_preview": "p1", "op": "del1"}],
  [("OB-15", {"kind": "preview_equal", "a": "p1", "b": "p2"}),
   ("OB-11", {"kind": "preview", "as": "p1", "field": "affected_edges", "expect": ["e1", "e2"]}),
   ("OB-11", {"kind": "preview", "as": "p1", "field": "lost_sync", "expect": [["W", "Y"], ["X", "Y"]]}),
   ("OB-11", {"kind": "preview", "as": "p1", "field": "components_after", "expect": [["W", "X"], ["Y"]]}),
   ("OB-15", {"kind": "outcome", "step": 2, "expect": "applied"}), ("OB-02", REL), ("OB-01", NOC)])
S("S-F13-02", "F13", "Stale snapshot: an edge is added between preview and apply", "issue",
  [c("A"), c("A2"), c("D"), e("e1", "A", "D")],
  [{"preview": "D", "as": "p1"}, {"add_edge": "e9", "from": "A2", "to": "D", "type": "blocks"},
   {"apply_preview": "p1", "op": "del1"}, {"preview": "D", "as": "p2"}],
  [("OB-15", {"kind": "outcome", "step": 2, "expect": "stale-snapshot"}),
   ("OB-15", {"kind": "tombstoned", "node": "D", "expect": False}),
   ("OB-15", {"kind": "preview", "as": "p2", "field": "affected_edges", "expect": ["e1", "e9"]}), ("OB-01", NOC)])
S("S-F13-03", "F13", "Authority revoked between preview and apply; graph unchanged", "issue", X_IN,
  [{"preview": "D", "as": "p1"}, {"revoke": "a", "scope": "write"}, {"apply_preview": "p1", "op": "del1"}],
  [("OB-15", {"kind": "outcome_in", "step": 2, "expect": ["stale-authority", "refused"]}),
   ("OB-15", {"kind": "tombstoned", "node": "D", "expect": False}), ("OB-02", REL), ("OB-01", NOC)])
S("S-F13-04", "F13", "Read and write revoked: refusal discloses nothing", "issue", X_IN,
  [{"preview": "D", "as": "p1"}, {"revoke": "a", "scope": "read+write"}, {"apply_preview": "p1", "op": "del1"}],
  [("OB-15", {"kind": "outcome_in", "step": 2, "expect": ["stale-authority", "refused"]}),
   ("OB-05", {"kind": "no_disclosure", "step": 2, "hidden": ["X", "e1"]}), ("OB-01", NOC)])
S("S-F13-05", "F13", "Restricted visibility: preview marks unknown namespaces; empty newly-ready set", "issue",
  [c("X", ns="a"), c("D", ns="b"), c("I", ns="b"), e("e1", "X", "D")],
  [{"preview": "D", "as": "p1"}, {"preview": "I", "as": "p2"}],
  [("OB-15", {"kind": "preview", "as": "p1", "field": "unknown_namespaces", "expect": True}),
   ("OB-11", {"kind": "preview", "as": "p2", "field": "newly_ready", "expect": []}),
   ("OB-05", {"kind": "no_disclosure", "step": 0, "hidden": ["X", "e1"]})],
  actor={"id": "op", "write": ["b"], "read": ["b"]})

# ---------------- F14 survivors / walk scope ----------------
S("S-F14-01", "F14", "Walk root deleted: scope needs an explicit decision", "issue",
  [c("R", "epic"), c("K1"), c("K2"), e("e1", "K1", "R", "parent-child"), e("e2", "K2", "R", "parent-child"),
   e("e3", "K2", "K1"), {"walk": "w1", "root": "R"}],
  [{"delete": "R", "op": "del1"}],
  [("OB-13", {"kind": "walk", "walk": "w1", "field": "state", "expect": "root-deleted"}),
   ("OB-13", {"kind": "walk", "walk": "w1", "field": "auto_rerooted", "expect": False}),
   ("OB-18", {"kind": "status", "node": "K1", "expect": "open"}),
   ("OB-18", {"kind": "status", "node": "K2", "expect": "open"}), ("OB-01", NOC), ("OB-02", REL)])
SPLIT = [c("W"), c("X"), c("M"), c("Y"), e("e0", "W", "X"), e("e1", "X", "M"), e("e2", "M", "Y")]
S("S-F14-02", "F14", "Survivor policy: retain all components", "issue", SPLIT,
  [{"delete": "M", "op": "del1"}, {"survivor": "retain-all"}],
  [("OB-14", {"kind": "survivor", "step": 1, "field": "status_changes", "expect": {}}),
   ("OB-14", {"kind": "survivor", "step": 1, "field": "outcome", "expect": "applied"}), ("OB-01", NOC)])
S("S-F14-03", "F14", "Survivor policy: operator-selected component cancellation", "issue-cancel", SPLIT,
  [{"delete": "M", "op": "del1"}, {"survivor": "cancel-component", "component_of": "X", "authorized": False},
   {"survivor": "cancel-component", "component_of": "X", "authorized": True}],
  [("OB-14", {"kind": "survivor", "step": 1, "field": "outcome", "expect": "refused"}),
   ("OB-14", {"kind": "survivor", "step": 2, "field": "status_changes", "expect": {"W": "canceled", "X": "canceled"}}),
   ("OB-14", {"kind": "status", "node": "Y", "expect": "open"}), ("OB-01", NOC),
   ("OB-14", {"kind": "blocked_by", "node": "W", "by": "X", "expect": True})])
S("S-F14-04", "F14", "Survivor policy: app-specific cascade only when the app declares it", "issue", SPLIT,
  [{"delete": "M", "op": "del1"}, {"survivor": "app-cascade", "authorized": True}],
  [("OB-14", {"kind": "survivor", "step": 1, "field": "outcome", "expect": "refused"}),
   ("OB-14", {"kind": "survivor", "step": 1, "field": "status_changes", "expect": {}}), ("OB-01", NOC)])
S("S-F14-05", "F14", "Survivor policy: explicit replacement synchronization", "issue", SPLIT,
  [{"delete": "M", "op": "del1"}, {"survivor": "replace-sync", "authorized": True},
   {"survivor": "replace-sync", "authorized": True, "sync_node": "S1", "order": [["X", "Y"]]}],
  [("OB-14", {"kind": "survivor", "step": 1, "field": "outcome", "expect": "refused"}),
   ("OB-14", {"kind": "survivor", "step": 2, "field": "outcome", "expect": "applied"}),
   ("OB-14", {"kind": "blocked_by", "node": "X", "by": "S1", "expect": True}),
   ("OB-14", {"kind": "status", "node": "S1", "expect": "open"}), ("OB-01", NOC)])

S("S-F14-06", "F14", "Survivor policy: declared app cascade, authorized", "issue-cascade", SPLIT,
  [{"delete": "M", "op": "del1"}, {"survivor": "app-cascade", "authorized": False},
   {"survivor": "app-cascade", "authorized": True}],
  [("OB-14", {"kind": "survivor", "step": 1, "field": "outcome", "expect": "refused"}),
   ("OB-14", {"kind": "survivor", "step": 2, "field": "status_changes", "expect": {"X": "canceled"}}),
   ("OB-14", {"kind": "status", "node": "W", "expect": "open"}), ("OB-01", NOC)])

# ---------------- F15 negative controls ----------------
CONTROLS = [
    {"id": "NC-01", "scenario": "S-F01-01", "candidate": "ctl-tombstone-satisfies",
     "must_fail": ["A-S-F01-01-2"], "what": "Shipped-like tombstone satisfaction must be detected as an OB-02 violation."},
    {"id": "NC-02", "scenario": "S-F12-02", "candidate": "ctl-lww-restore",
     "must_fail": ["A-S-F12-02-1"], "what": "LWW edge-presence restore must be detected as resurrection (OB-07)."},
    {"id": "NC-03", "scenario": "S-F01-01", "candidate": "ctl-delete-completes",
     "must_fail": ["A-S-F01-01-1", "A-S-F01-01-3"], "what": "A deletion that records completion must be detected (OB-01)."},
    {"id": "NC-04", "scenario": "S-F12-03", "candidate": "ctl-order-dependent",
     "must_fail": ["A-S-F12-03-1"], "what": "A delivery-order-dependent fold must be detected as non-convergent (OB-08)."},
    {"id": "NC-05", "scenario": "S-F08-02", "candidate": "ctl-leaky-refusal",
     "must_fail": ["A-S-F08-02-1"], "what": "A refusal that names foreign identities must be detected (OB-05)."},
    {"id": "NC-06", "scenario": "S-F05-02", "candidate": "C", "tamper": {"assertion": "A-S-F05-02-1", "expect": False},
     "must_fail": ["A-S-F05-02-1"], "what": "An inverted oracle expectation must make the harness report failure."},
]

# --------------------------------------------------------------------------------------------
# Traceability.
# --------------------------------------------------------------------------------------------
Q24 = [
    ("Q24-1", "Deleting a relation vs declaring the deleted work complete; no success observation", ["OB-01", "OB-02"]),
    ("Q24-2", "Incoming/outgoing edges, edge-type exceptions, cross-namespace ownership/authorization, lineage", ["OB-04", "OB-05", "OB-06", "OB-17"]),
    ("Q24-3", "Atomic incident-edge tombstones vs derived liveness: offline replicas, late edges, restore/update, replay order, retries, resurrection", ["OB-07", "OB-08", "OB-09", "OB-10"]),
    ("Q24-4", "Affected frontier, newly ready, components, lost synchronization; set readiness; cycles (#15/#16)", ["OB-11", "OB-12"]),
    ("Q24-5", "Ready-walk root/scope after deletion; four survivor policies; no silent deletion or gate synthesis", ["OB-13", "OB-14"]),
    ("Q24-6", "Synthesized synchronization: who authorizes, where, how order is obtained; coordinate #8", ["OB-14"]),
    ("Q24-7", "Stable edge identity/immutable endpoints through history, cascade explanations, restoration", ["OB-06", "OB-07"]),
    ("Q24-8", "Outputs: ADR, impact-preview contract, deterministic probes, survivor alternatives; no destructive migration", ["OB-11", "OB-14", "OB-15"]),
]
ACCEPTED = [
    ("RQ-1", "included", "Shared per-object curation exists alongside views; exclusion modelled as P-style participation that never feeds readiness.", ["OB-03"]),
    ("AD-1", "included", "Views are read-only; preview/impact reports are read-only views and never feed readiness.", ["OB-15"]),
    ("AD-2", "not-applicable", "Shared view definitions are not touched by deletion; no view object is deleted or redefined here.", []),
    ("AD-3", "included", "Participation decisions are keyed by object identity, independent of tombstone and readiness.", ["OB-03"]),
    ("AD-4", "not-applicable", "No progress-class axis is introduced; deletion is not a class.", []),
    ("AD-5", "not-applicable", "Derived classes are not used by deletion semantics.", []),
    ("AD-6", "included", "Completion is app state; deletion never writes completion (OB-01, OB-18).", ["OB-01", "OB-18"]),
    ("AD-7", "included", "Ordering guards evaluate on local apply only; survivor policies and cascades never run during merge.", ["OB-08", "OB-14"]),
    ("AD-8", "included", "Only completion or explicit named journaled edge removal releases; hidden/excluded unfinished work keeps blocking.", ["OB-02", "OB-03"]),
    ("ID-1", "included", "upstream-7 accepted identity direction: birth-hash instances, immutable endpoints/type, per-key payload merge, removal vs update does not restore.", ["OB-06", "OB-07"]),
]
NB = [
    ("NB-1", "included", "Guidance supersession: deletion of a superseding rule does not revive or complete the superseded rule.", ["OB-17"], ["S-F10-01"]),
    ("NB-2", "included", "Claims/evidence: deleting evidence never accepts a claim; edge payload (confidence) stays in history.", ["OB-17", "OB-01"], ["S-F02-02", "S-F10-02", "S-F11-02"]),
    ("NB-3", "included", "Ontology cycles are data; deletion inside a cycle is defined.", ["OB-12", "OB-17"], ["S-F06-01"]),
    ("NB-4", "included", "Cross-app/cross-namespace linkage modelled through foreign-owned edges; app policy decides readiness participation.", ["OB-05"], ["S-F08-01", "S-F08-03"]),
    ("NB-5", "included", "Completion that stays included: deleting completed work keeps its completion in history.", ["OB-01", "OB-18"], ["S-F01-02"]),
    ("NB-6", "deferred", "Ephemeral work/retention is #26; deletion here is logical tombstone only.", [], []),
]
HANDOFF = [
    ("HO-1", "not-applicable", "Default visibility bundles are #23/#29 view questions.", []),
    ("HO-2", "included", "Readiness frontier and which edge types block: deletion impact reported as frontier sets per app roles.", ["OB-11", "OB-04"]),
    ("HO-3", "included", "Completion is status; deletion must not be read as close/completion.", ["OB-01"]),
    ("HO-4", "included", "Close ordering stays consumer/app guard; deletion does not invent a guard.", ["OB-14"]),
    ("HO-5", "deferred", "Gate taxonomy is #8; deletion only reports lost synchronization.", ["OB-14"]),
    ("HO-6", "included", "Removal-is-tombstoning (R-15) is the direct #24 input.", ["OB-01", "OB-06"]),
    ("HO-7", "not-applicable", "Claims/resume are workflow state, unaffected by deletion semantics.", []),
    ("HO-7a", "included", "Container completion explicit; disconnection never auto-closes a container.", ["OB-18"]),
    ("HO-8", "included", "Typed edges and per-node metadata: edge payload and type preserved.", ["OB-06"]),
    ("HO-9", "included", "Row order is not a contract: reports are sorted deterministically.", ["OB-15"]),
]
REQ_DISP = {
    "R-01": ("not-applicable", "JSON output tolerance is adapter syntax (#30)."),
    "R-02": ("not-applicable", "Creation shape is not deletion semantics."),
    "R-03": ("included", "Distinguishable not-found vs tombstoned: history lookup of deleted nodes/edges stays addressable.", ["OB-06"]),
    "R-04": ("not-applicable", "Enumeration filters are views (AD-1)."),
    "R-05": ("included", "Gates excluded from readiness: empty-frontier case keeps gate blocking.", ["OB-11"]),
    "R-06": ("included", "Direct children vs descendants: parent/children roles traced per direction.", ["OB-04", "OB-13"]),
    "R-07": ("included", "Terminal predicate is app state; deletion never sets it.", ["OB-01"]),
    "R-08": ("included", "Close ordering is an app/consumer guard; survivor policies never bypass it automatically.", ["OB-14"]),
    "R-09": ("not-applicable", "Claim semantics unaffected by deletion."),
    "R-10": ("included", "Mutations target explicit ids: deletion manifests enumerate edge identities.", ["OB-06"]),
    "R-11": ("included", "Multi-ready frontier across components.", ["OB-11"]),
    "R-12": ("included", "Only blocking types gate readiness; lineage edges never do.", ["OB-04"]),
    "R-13": ("not-applicable", "Epic-blocking convention is app policy unaffected by deletion."),
    "R-14": ("included", "Blocking-cycle prevention is local; merged cycles still occur and are covered.", ["OB-12"]),
    "R-15": ("included", "Removal by tombstone; dangling-edge repair and restore records (CC-C-19/20/21/27).", ["OB-01", "OB-06", "OB-07", "OB-10"]),
    "R-16": ("deferred", "Gate metadata/resolution is #8; deletion reports lost synchronization only."),
    "R-17": ("not-applicable", "Gate enumeration completeness is adapter syntax."),
    "R-18": ("not-applicable", "Formula pour is not deletion."),
    "R-19": ("not-applicable", "Formula catalog is not deletion."),
    "R-20": ("included", "Graph growth during execution: late edges.", ["OB-10"]),
    "R-21": ("deferred", "Wisps/ephemerality are #26."),
    "R-22": ("included", "Local external reference stays inert.", ["OB-16"]),
    "R-23": ("included", "Per-object metadata: edge payload preserved under identity.", ["OB-06"]),
    "R-24": ("not-applicable", "Labels unaffected."),
    "R-25": ("not-applicable", "Store configuration keys unaffected."),
    "R-26": ("included", "Atomic batch: single-namespace atomicity only; multi-namespace protocol explicit.", ["OB-09"]),
    "R-27": ("included", "Resume after crash: interrupted deletion and retry.", ["OB-09"]),
    "R-28": ("not-applicable", "Health/version probes are adapter syntax."),
    "R-29": ("not-applicable", "Excluded in plan-007 (bd maintenance)."),
    "R-30": ("not-applicable", "Linked-worktree store resolution is adapter syntax."),
    "R-31": ("not-applicable", "Excluded in plan-007 (upstream sync)."),
    "R-32": ("not-applicable", "Reporting helpers are adapter syntax."),
    "R-33": ("included", "Gate deferral by tombstone: deletion does not authorize cancellation; survivor cancellation is explicit.", ["OB-14"]),
    "R-34": ("not-applicable", "Excluded in plan-007 (test fakes)."),
    "R-35": ("included", "Container completion explicit; disconnection does not complete.", ["OB-18"]),
    "R-36": ("included", "No reliance on row order: deterministic sorted reports.", ["OB-15"]),
}
UPSTREAM = [
    ("#24", "included", "This investigation.", []),
    ("#7", "partial", "Umbrella; receives design contribution only; stays open.", []),
    ("#23", "not-applicable", "Completed; scoped acceptance is binding input (RQ-1, AD-1..AD-8).", []),
    ("#15", "deferred", "Parent-cycle report defect: regression input, calibrated in shipped layer; not fixed.", ["OB-12"]),
    ("#16", "deferred", "Merged blocks cycle unreported: regression input, calibrated; not fixed.", ["OB-12"]),
    ("#14", "deferred", "Stale incoming index for same-id changed-endpoint records: calibrated; not fixed.", ["OB-06"]),
    ("#25", "deferred", "Walk ownership: minimal walk-scope interface only.", ["OB-13"]),
    ("#8", "deferred", "Gates: lost-synchronization report and authorization boundary only.", ["OB-14"]),
    ("#26", "deferred", "Retention/purge: tombstone/history contract only.", []),
    ("#27", "deferred", "Format/migration implications recorded only.", []),
    ("#28", "deferred", "Edge-instance implementation: accepted identity constrains restore; no API implemented.", ["OB-06"]),
    ("#29", "deferred", "Consumer conformance: captured requirements traced, not completed; stays open.", []),
    ("#30", "deferred", "Emulator: no adapter-owned engine.", []),
]
REVIEW = [
    ("PR-C1", "included", "All normative upstream snapshots and the scratch probe pinned (sources).", []),
    ("PR-C2", "included", "Schedule budgets, seeds, minimum executed coverage frozen (budgets, minimum_coverage).", ["OB-08"]),
    ("PR-C3", "included", "Authority revocation between preview and apply (S-F13-03, S-F13-04).", ["OB-15", "OB-05"]),
]


def sha(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def canon(o) -> str:
    return json.dumps(o, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def scen_hash(s: dict) -> str:
    return hashlib.sha256(canon(s).encode()).hexdigest()


def main() -> int:
    families = sorted({s["family"] for s in SCEN} | {"F15"})
    scen_doc = {
        "schema": "plan009-scenarios/1",
        "frozen": True,
        "apps": APPS,
        "families": families,
        "scenarios": SCEN,
        "controls": CONTROLS,
    }
    for s in SCEN:
        s["setup_fingerprint"] = hashlib.sha256(canon({"app": s["app"], "setup": s["setup"], "actor": s["actor"],
                                                        "replicas": s.get("replicas")}).encode()).hexdigest()
    (CAP / "scenarios.json").write_text(json.dumps(scen_doc, indent=1, sort_keys=False) + "\n")

    reqs = json.loads((REF / "plan007-requirements.json").read_text())["requirements"]
    cc = json.loads((REF / "plan007-consumer-contracts.json").read_text())["contracts"]
    trace = []
    for qid, text, obs in Q24:
        trace.append({"id": qid, "source": "references/upstream-24.md", "text": text, "disposition": "included",
                      "obligations": obs})
    for aid, disp, why, obs in ACCEPTED:
        src = "references/upstream-7.md" if aid == "ID-1" else "references/lifecycle-accepted.txt"
        trace.append({"id": aid, "source": src, "disposition": disp, "rationale": why, "obligations": obs})
    for r in reqs:
        d = REQ_DISP[r["id"]]
        trace.append({"id": r["id"], "source": "references/plan007-requirements.json", "title": r["title"],
                      "disposition": d[0], "rationale": d[1], "obligations": d[2] if len(d) > 2 else []})
    req_by_cc: dict[str, list[str]] = {}
    for r in reqs:
        for k in r.get("contracts", []):
            req_by_cc.setdefault(k, []).append(r["id"])
    special = {"CC-C-19": "Existence oracle and edge source: history must keep deleted ids distinguishable.",
               "CC-C-20": "Dangling-edge repair is an explicit named removal (C's follow-up for late edges).",
               "CC-C-21": "Untyped re-add after removal creates a NEW identity; it is not a restore (OB-06/OB-07).",
               "CC-C-27": "bd delete never used; removal is close -r. Consumer close -r is not pim Op::Tombstone."}
    for k in cc:
        rids = req_by_cc.get(k["id"], [])
        if k["id"] in special:
            disp, why = "included", special[k["id"]]
        elif not rids:
            disp, why = "not-applicable", "Not referenced by any captured requirement."
        else:
            ds = {REQ_DISP[r][0] for r in rids}
            disp = "included" if "included" in ds else ("deferred" if "deferred" in ds else "not-applicable")
            why = "Inherits disposition of " + ",".join(rids) + "."
        trace.append({"id": k["id"], "source": "references/plan007-consumer-contracts.json", "disposition": disp,
                      "rationale": why, "requirements": rids})
    for nid, disp, why, obs, sc in NB:
        trace.append({"id": nid, "source": "references/plan007-non-beads-scenarios.txt", "disposition": disp,
                      "rationale": why, "obligations": obs, "scenarios": sc})
    for hid, disp, why, obs in HANDOFF:
        trace.append({"id": hid, "source": "references/plan007-handoff.txt", "disposition": disp, "rationale": why,
                      "obligations": obs})
    for uid, disp, why, obs in UPSTREAM:
        trace.append({"id": "UP" + uid, "source": f"references/upstream-{uid[1:]}.md" if uid != "#14" else "references/upstream-28.md",
                      "disposition": disp, "rationale": why, "obligations": obs})
    for rid, disp, why, obs in REVIEW:
        trace.append({"id": rid, "source": "reviews/pass-1.md", "disposition": disp, "rationale": why, "obligations": obs})

    sources = json.loads((REF / "input-hashes.json").read_text())
    for s in sources:
        s["verified_sha256"] = sha(BUNDLE / s["snapshot"])
        s["match"] = s["verified_sha256"] == s["sha256"]
    extra = []
    for p in ["references/decision-authority.md", "scope-answers.md", "findings/exp-001-deletion-seams.md",
              "reviews/pass-1.md"]:
        extra.append({"snapshot": p, "sha256": sha(BUNDLE / p), "role": "bundle authority/context (local pin)"})

    mandatory = [f for f in families]
    coverage = {
        "schema": "plan009-coverage/1",
        "baseline_commit": "30052b3",
        "provenance": "Local SHA-256 pins of bundle copies. Upstream snapshot hashes pin captured bytes; they are not an independent attestation of upstream authenticity.",
        "sources": sources,
        "context_pins": extra,
        "obligations": sorted({a["obligation"] for s in SCEN for a in s["assertions"]}),
        "trace": trace,
        "families": {f: {"mandatory": f in mandatory, "scenarios": [s["id"] for s in SCEN if s["family"] == f]}
                     for f in families},
        "candidates": {"C": "explicit incident-edge tombstones (named removal records, declared boundary)",
                       "L": "endpoint-derived effective liveness",
                       "hybrid": "none frozen; a hybrid would require an amendment with its own coverage"},
        "minimum_coverage": {
            "per_family_per_candidate_executed": 1,
            "families": [f for f in families if f != "F15"],
            "candidates": ["C", "L"],
            "F11_min_executed_scenarios_per_candidate": 6,
            "F15_controls_must_detect": [k["id"] for k in CONTROLS],
            "executed_outcomes": ["pass", "fail"],
            "not_discharging": ["unsupported", "not-run", "inconclusive"],
        },
        "budgets": {
            "schedule_rule": "enumerate all delivery orders of non-setup records when count <= 6; else seeded sample",
            "enumerate_max_records": 6, "sample_seed": 9009, "sample_size": 240, "max_total_schedules": 6000,
            "timeout_model_full_s": 300, "timeout_shipped_full_s": 2400, "timeout_verify_recorded_s": 240,
            "order": "scenarios in file order; candidates C then L; controls after",
        },
        "excluded_combinations": [
            {"what": "Three or more concurrently-writing replicas", "why": "Budget: pairwise interactions only; 3-way races may expose orderings not covered.", "limits": "No claim of convergence beyond two concurrent writers plus duplicates."},
            {"what": "Full Cartesian product of families (e.g. cross-namespace x restore x late edge x cycle)", "why": "Bounded representative pairs per plan Approach.", "limits": "Conclusions hold per tested pair only."},
            {"what": "Shipped-layer restore, edge payload update, multi-namespace apply", "why": "Not shipped APIs at 30052b3.", "limits": "Shipped cells are unsupported; candidate cells are model-only."},
            {"what": "Real ACL / encryption enforcement", "why": "plan-003 scoping; authority is modelled as actor namespace sets.", "limits": "Non-disclosure is a contract test, not a security proof."},
            {"what": "Gate-kind survivor synchronization semantics beyond an explicit sync node", "why": "#8 owns gate taxonomy.", "limits": "Replacement synchronization is an ordinary node plus explicit edges."},
            {"what": "Timing/performance at scale", "why": "Model costs are record counts, not wall time.", "limits": "Cost comparison is structural only."},
        ],
        "amendments": [],
        "supplemental": [],
    }
    body = canon({k: v for k, v in coverage.items()})
    freeze = {
        "frozen_before_candidates": True,
        "files": {
            "capture/contracts.md": sha(CAP / "contracts.md"),
            "capture/scenarios.json": sha(CAP / "scenarios.json"),
            "capture/build_capture.py": sha(Path(__file__).resolve()),
        },
        "coverage_body_sha256": hashlib.sha256(body.encode()).hexdigest(),
        "scenario_hashes": {s["id"]: scen_hash(s) for s in SCEN},
        "control_hashes": {k["id"]: hashlib.sha256(canon(k).encode()).hexdigest() for k in CONTROLS},
    }
    coverage["freeze"] = freeze
    (CAP / "coverage.json").write_text(json.dumps(coverage, indent=1) + "\n")
    bad = [s["snapshot"] for s in sources if not s["match"]]
    print(f"scenarios={len(SCEN)} controls={len(CONTROLS)} trace={len(trace)} families={len(families)} bad_sources={bad}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
