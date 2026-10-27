# /// script
# requires-python = ">=3.11"
# ///
"""Derive evidence/comparison.json from the recorded evidence files (no new measurement).

Every number here is recomputed by validate_package.py --section report; a hand-edited total is
rejected. Recommendations carry evidence references that the validator resolves.
"""
from __future__ import annotations

import hashlib
import json
import sys
from pathlib import Path

B = Path(__file__).resolve().parent.parent
EV = B / "evidence"
FILES = ["baseline.json", "cascade.json", "liveness.json", "preview.json", "survivors.json", "merge-history.json", "pr1-regressions.json"]


def sha(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def tally(results):
    out = {}
    for x in results:
        k = "binding" if x["binding"] else "measurement"
        d = out.setdefault(k, {"pass": 0, "fail": 0, "unsupported": 0, "not-run": 0, "inconclusive": 0})
        d[x["outcome"]] += 1
    return out


def by_family(results, families):
    out = {}
    for f in families:
        rs = [x for x in results if x["family"] == f]
        exe = sorted({x["scenario"] for x in rs if x["outcome"] in ("pass", "fail")})
        out[f] = {"scenarios_executed": len(exe), "binding_pass": sum(1 for x in rs if x["binding"] and x["outcome"] == "pass"),
                  "binding_fail": sum(1 for x in rs if x["binding"] and x["outcome"] == "fail"),
                  "failed_obligations": sorted({x["obligation"] for x in rs if x["binding"] and x["outcome"] == "fail"})}
    return out


def mean(xs):
    return round(sum(xs) / len(xs), 2) if xs else None


def costs(runs):
    recs = [n for r in runs for n in r["costs"]["delete_records"]]
    nsw = [len(n) for r in runs for n in r["costs"]["namespaces_written"]]
    look = [r["costs"]["readiness_edges_examined"] for r in runs]
    return {"delete_operations": len(recs), "records_per_delete_mean": mean(recs), "records_per_delete_max": max(recs) if recs else None,
            "namespaces_written_per_delete_max": max(nsw) if nsw else None,
            "readiness_lookups_total": sum(look)}


def main() -> int:
    global EV
    import argparse
    ap = argparse.ArgumentParser()
    ap.add_argument("--evidence", default=str(EV), help="directory holding the six evidence files (run.sh stages them)")
    EV = Path(ap.parse_args().evidence)
    docs = {f: json.loads((EV / f).read_text()) for f in FILES}
    cov = json.loads((B / "capture/coverage.json").read_text())
    fams = [f for f in cov["minimum_coverage"]["families"]]
    c, l, s = docs["cascade.json"], docs["liveness.json"], docs["baseline.json"]
    shipped_cells = s["cells"]
    rec = [
        {"id": "REC-01", "text": "Adopt C semantics for deletion: a named deletion operation journals one named removal per incident blocking edge (birth identity) and then the node tombstone.",
         "basis": ["evidence:cascade.json#binding-all-pass", "evidence:cascade.json#supplemental_contract", "constraint:AD-8", "constraint:ID-1"], "interpretation": "INT-01"},
        {"id": "REC-02", "text": "Do not adopt L unless the operator separately accepts amendment AD-8a; L's releases are derived from tombstones and fail OB-02.",
         "basis": ["evidence:liveness.json#ad8_compatibility", "amendment:AD-8a"]},
        {"id": "REC-03", "text": "A tombstoned prerequisite must not count as satisfied; shipped readiness (tombstone-satisfaction) differs from accepted AD-8 and needs implementation work (handoff #28/#27).",
         "basis": ["evidence:baseline.json#A-S-F01-01-2", "evidence:baseline.json#A-S-F11-01-2", "constraint:AD-8"]},
        {"id": "REC-04", "text": "Dependency-, blocker- and children-role edges a deletion cannot remove (late, unauthorized, invisible) stay blocking, are reported as dangling, and are released only by a later explicit named removal; for an edge owned by the deleted node itself this needs the narrowly scoped authorized dangling-edge repair (supplemental PR1-3a/3b). Exception: a dangling PARENT-role edge does not block, because parent semantics propagate only the parent's own blockage (PR1-2b).",
         "basis": ["evidence:cascade.json#A-S-F11-01-4", "evidence:cascade.json#A-S-F08-04-5", "evidence:liveness.json#A-S-F11-01-2", "evidence:pr1-regressions.json#PR1-3a", "evidence:pr1-regressions.json#PR1-2b"]},
        {"id": "REC-05", "text": "Atomicity is per namespace; cross-namespace deletion is phased under one operation name. Retry re-derives the remaining phases from the journal (manifest recorded in the tombstone record, so late edges are never swept), re-checks write authority for every phase at mutation time, and reports unauthorized work as unresolved ('partial'), never as applied. Restart recovery from replayed records is modelled. Only the node's currently active deletion can be resumed, as seen by the retrying replica (PR1-1g/1h); a retry concurrent with a restore on another replica still removes under the old name (documented limitation PR1-1j). No multi-namespace atomic claim.",
         "basis": ["evidence:baseline.json#A-S-F08-03-1", "evidence:cascade.json#A-S-F11-05-2", "evidence:cascade.json#A-S-F11-05-4", "evidence:pr1-regressions.json#PR1-1a", "evidence:pr1-regressions.json#PR1-1b", "evidence:pr1-regressions.json#PR1-1d", "evidence:pr1-regressions.json#PR1-1e", "evidence:pr1-regressions.json#PR1-1f", "evidence:pr1-regressions.json#PR1-1g", "evidence:pr1-regressions.json#PR1-1j"]},
        {"id": "REC-06", "text": "Strict mode is the default (refuse before writing when any removal is outside write authority); partial is explicit; responses never disclose unreadable identities.",
         "basis": ["evidence:cascade.json#A-S-F08-02-1", "evidence:cascade.json#A-S-F08-04-2", "evidence:cascade.json#A-S-F13-04-2"]},
        {"id": "REC-07", "text": "Lineage/association edges are retained (non-blocking) and every removed edge stays followable by birth identity with its removal names.",
         "basis": ["evidence:cascade.json#A-S-F03-01-2", "evidence:cascade.json#A-S-F03-02-1", "evidence:cascade.json#A-S-F04-01-1", "constraint:ID-1"]},
        {"id": "REC-08", "text": "Restore is optional; if offered it is cause-scoped and never resurrects an independent removal. Irreversible deletion is an acceptable first version.",
         "basis": ["evidence:cascade.json#A-S-F12-02-1", "evidence:cascade.json#A-S-F12-03-2", "evidence:merge-history.json#NC-02"]},
        {"id": "REC-09", "text": "Adopt the impact-preview contract (design/impact-preview.md): snapshot + authority-bound token; apply accepts only an issued, unmodified preview and acts on its bound node and mode; stale-snapshot/stale-authority refusal; deterministic sets. The registry-based token binding and partial-mode preview are supplemental model evidence, not frozen coverage.",
         "basis": ["evidence:preview.json#consistency", "evidence:cascade.json#A-S-F13-03-1", "evidence:cascade.json#A-S-F13-02-1", "evidence:pr1-regressions.json#PR1-4a", "evidence:pr1-regressions.json#PR1-4d"]},
        {"id": "REC-10", "text": "Retain-all is the only automatic survivor outcome; cancellation, app cascade and replacement synchronization are explicit, authorized and never completion.",
         "basis": ["evidence:survivors.json#comparison", "evidence:cascade.json#A-S-F14-03-2", "evidence:cascade.json#A-S-F14-05-1"]},
        {"id": "REC-11", "text": "A walk whose root is deleted reports root-deleted with explicit options; no automatic re-rooting (interface for #25).",
         "basis": ["evidence:cascade.json#A-S-F14-01-1", "evidence:cascade.json#A-S-F14-01-2"]},
        {"id": "REC-12", "text": "Edge-removal records need an operation name/cause (format change for #27/#28). Shipped EdgeRemove{id} already identifies the edge by its birth-derived EdgeId; what it lacks is any operation name, cause or reason.",
         "basis": ["evidence:baseline.json#A-S-F07-02-1", "constraint:ID-1"]},
    ]
    amendments = [{"id": "AD-8a", "status": "proposed-unaccepted",
                   "text": "A node tombstone counts as an explicit, named, journaled removal of every incident edge for readiness purposes.",
                   "needed_by": "L", "counts_toward_frozen_oracle": False}]
    interpretations = [{"id": "INT-01", "status": "needs-operator-confirmation",
                        "text": "Edge removals emitted by a deletion operation, enumerated by birth identity in a previewed manifest and journaled per edge under the operation name, are 'explicit, named, journaled edge removal' in AD-8's sense."},
                       {"id": "INT-02", "status": "proposed-unaccepted",
                        "text": "A child whose only blockage was inherited from a parent (parent role) is released by the root mechanism of the parent's lost blocker (completion or explicit named removal), even across namespaces and without any write in the child's namespace. Evaluated causally, never as a silent 'propagated' allowance."}]
    survivors = sorted({x["policy"] for x in docs["survivors.json"]["comparison"]})
    int02 = {k: sum(1 for x in docs[k]["results"] if isinstance(x.get("observed"), dict)
                    and any(e.get("interpretation") == "INT-02" for e in x["observed"].get("releases", [])))
             for k in ("cascade.json", "liveness.json")}
    pr1 = docs["pr1-regressions.json"]
    rel = [x for x in c["results"] if isinstance(x.get("observed"), dict) and "releases" in x["observed"]]
    dep = [x for x in rel if any(e.get("removal_origin") == "deletion-op" for e in x["observed"]["releases"])]
    int01 = {"release_assertions": len(rel), "passes_depending_on_INT_01": len(dep),
             "scenarios": sorted({x["scenario"] for x in dep}),
             "definition": "an OB-02/OB-09 release_mechanisms assertion counts when any release it observed was a named removal emitted by a deletion operation (including scenarios that also contain standalone removals, e.g. S-F11-03, S-F12-03)",
             "obligations": sorted({x["obligation"] for x in dep}),
             "if_INT_01_rejected": f"C would fail OB-02 in {len({x['scenario'] for x in dep})} scenarios; no modelled candidate would then satisfy the full frozen oracle (C0 is supplemental and itself has binding failures and not-run cells)."}
    sup = c.get("supplemental", [])
    c0 = {"layer": "model", "supplemental": True, "counts_toward_frozen": False, "tally": tally(sup),
          "failed": sorted({x["assertion"] for x in sup if x["outcome"] == "fail"}),
          "not_run_scenarios": sorted({x["scenario"] for x in sup if x["outcome"] == "not-run"}),
          "transform": c.get("supplemental_contract", {}).get("setup_transform")}
    doc = {
        "schema": "plan009-comparison/1", "layer": "derived",
        "inputs": {f: sha(EV / f) for f in FILES},
        "frozen_scenarios_sha256": sha(B / "capture/scenarios.json"),
        "candidates": {
            "C": {"tally": tally(c["results"]), "by_family": by_family(c["results"], fams), "costs": costs(c["runs"]),
                  "ad8": "compatible (under INT-01)", "int01_dependency": int01},
            "C0": c0,
            "L": {"tally": tally(l["results"]), "by_family": by_family(l["results"], fams), "costs": costs(l["runs"]),
                  "ad8": l["ad8_compatibility"]["classification"], "ad8_failed_scenarios": len(l["ad8_compatibility"]["failed"])},
            "S": {"layer": "shipped", "cells": len(shipped_cells),
                  "outcomes": {o: sum(1 for x in shipped_cells if x["outcome"] == o) for o in ("pass", "fail", "unsupported", "not-run")},
                  "note": "calibration subset only; shipped is the status quo, not a candidate"},
            "hybrid": {"status": "none", "reason": "no gap in C required a hybrid; L's AD-8 failures are not remediable without the amendment"},
        },
        "read_cost_unit": "record lookups per edge-effectiveness test: C 1 (presence), L 3 (presence + two endpoint tombstone registers)",
        "measurement_limits": "Model record counts and lookup counts, not wall time or storage size; no performance claim at scale. Preview cost was NOT measured (a preview re-folds the actor-visible journal and evaluates readiness twice; no count recorded).",
        "controls": {"model": [{k: x[k] for k in ("id", "detected")} for x in c["controls"]],
                     "shipped": [{k: x[k] for k in ("id", "detected")} for x in s["controls"]]},
        "unsupported_shipped": [u["capability"] for u in s["unsupported"]],
        "int02_dependent_frozen_passes": int02,
        "int02_releases_all_transitions": {"C": sum(r.get("int02_releases_all_transitions", 0) for r in c["runs"]),
                                           "L": sum(r.get("int02_releases_all_transitions", 0) for r in l["runs"]),
                                           "method": "every transition of every frozen scenario run (not only release_mechanisms assertions)"},
        "supplemental_pr1": {"cases": pr1["summary"]["cases"], "pass": pr1["summary"]["pass"], "counts_toward_frozen": False,
                             "source": pr1["source_report"]},
        "survivor_policies": survivors,
        "recommendations": rec, "amendments": amendments, "interpretations": interpretations,
        "distinctions": {"no_constraint_is_not_completion": "OB-01 checked in every scenario; 0 completions fabricated by any C/L deletion, restore or survivor step",
                         "exclusion_is_not_deletion": "S-F01-03/S-F01-04"},
        "handoffs": {"#25": "walk scope: root-deleted state and explicit options (REC-11)",
                     "#8": "replacement synchronization authority/placement/order (design/impact-preview.md section 5)",
                     "#26": "tombstone is logical; history retained; no purge",
                     "#27": "named edge-removal record and deletion-operation record formats (REC-12); no active stores",
                     "#28": "removal/restore by birth identity; cause-scoped restore; #14 index repair still required",
                     "#29": "trace rows for R-15/R-20/R-26/R-27/R-33/R-35; conformance not completed"},
    }
    (EV / "comparison.json").write_text(json.dumps(doc, indent=1) + "\n")
    print(json.dumps({"C": doc["candidates"]["C"]["tally"], "L": doc["candidates"]["L"]["tally"], "S": doc["candidates"]["S"]["outcomes"],
                      "C_costs": doc["candidates"]["C"]["costs"], "L_costs": doc["candidates"]["L"]["costs"]}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
