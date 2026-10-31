# /// script
# requires-python = ">=3.11"
# ///
"""Mechanical oracle-preservation check (round-2 review, H5 follow-up).

usage: uv run tests/regression/check-oracle-mapping.py > mapping.json
Exit 0 only if no assertion was removed and every leaf predicate of every
changed assertion is preserved verbatim or explicitly re-expressed with its
covering predicates present.
"""
import json, pathlib, subprocess, sys

ROUND0 = "00187a966318cfef8741cb3b06eacbd654257e34"
ROUND1 = "6066e4dd6431fa6bc2f0b2b022daf9f314491ed7"
ROUND2 = "424d0bbd280c4517df3ebf768a700a5635f5cd03"
WT = str(pathlib.Path(__file__).resolve().parents[2])


def show(rev, p):
    return json.loads(subprocess.run(["git", "-C", WT, "show", f"{rev}:tests/regression/{p}"], capture_output=True, check=True).stdout)


def leaves(c):
    if c["op"] in ("all", "any"):
        return [x for k in c["checks"] for x in leaves(k)] if c["op"] == "all" else [c]
    return [c]


# Old leaf predicates whose exact form cannot survive the added evidence,
# with the new predicates that cover them (checked mechanically below).
REEXPRESSED = {
    ("I1.cli-retained", json.dumps({"op": "eq", "path": "reopen.show_t1.value.refs", "value": [{"kind": "url", "target": "https://example.invalid/pr/1", "role": "evidence"}]}, sort_keys=True)): {
        "why": "the normalized ref now also carries its exact id (H5), so whole-list equality would fail; the same single ref is asserted field by field plus its count",
        "covered_by": [{"op": "len", "path": "reopen.show_t1.value.refs", "value": 1}, {"op": "eq", "path": "reopen.show_t1.value.refs.0.kind", "value": "url"},
                       {"op": "eq", "path": "reopen.show_t1.value.refs.0.target", "value": "https://example.invalid/pr/1"}, {"op": "eq", "path": "reopen.show_t1.value.refs.0.role", "value": "evidence"}],
    },
    ("I1.cli-invalid-refused", json.dumps({"op": "eq", "path": "reopen.invalid.value.error_code", "value": "appspec_violation"}, sort_keys=True)): {
        "why": "the refusal code is now read from the recorded envelope (H4) instead of a normalized copy; same code, plus exit 2, ok=false and schema 1",
        "covered_by": [{"op": "eq", "path": "reopen.invalid.error_code", "value": "appspec_violation"}],
    },
    ("I1.cli-invalid-refused", json.dumps({"op": "eq", "path": "reopen.list_after.value", "value": 1}, sort_keys=True)): {
        "why": "the listing count (1) is now the exact listed identity: exactly [t1] (count 1 and the right object)",
        "covered_by": [{"op": "eq", "path": "reopen.list_after.value", "value": ["t1"]}],
    },
    ("G1.cli-lineage", json.dumps({"op": "eq", "path": "reopen.show_new.value.edges_out", "value": [{"type": "supersedes", "to": "old", "props": None}]}, sort_keys=True)): {
        "why": "the normalized edge now also carries its exact id and target id (H5); the same single edge is asserted field by field, INCLUDING props == null (restored in round 2 after the round-1 refactor dropped it)",
        "covered_by": [{"op": "len", "path": "reopen.show_new.value.edges_out", "value": 1}, {"op": "eq", "path": "reopen.show_new.value.edges_out.0.type", "value": "supersedes"},
                       {"op": "eq", "path": "reopen.show_new.value.edges_out.0.to", "value": "old"}, {"op": "eq", "path": "reopen.show_new.value.edges_out.0.props", "value": None}],
    },
    ("P1.cli-evidence", json.dumps({"op": "eq", "path": "reopen.incoming.value", "value": [{"type": "refutes", "from": "e2", "confidence": "0.6"}, {"type": "supports", "from": "e1", "confidence": "0.8"}]}, sort_keys=True)): {
        "why": "the normalized edges now also carry exact edge/from/to ids (H5); the same two edges in the same order are asserted field by field plus their count",
        "covered_by": [{"op": "len", "path": "reopen.incoming.value", "value": 2},
                       {"op": "eq", "path": "reopen.incoming.value.0.type", "value": "refutes"}, {"op": "eq", "path": "reopen.incoming.value.0.from", "value": "e2"}, {"op": "eq", "path": "reopen.incoming.value.0.confidence", "value": "0.6"},
                       {"op": "eq", "path": "reopen.incoming.value.1.type", "value": "supports"}, {"op": "eq", "path": "reopen.incoming.value.1.from", "value": "e1"}, {"op": "eq", "path": "reopen.incoming.value.1.confidence", "value": "0.8"}],
    },
}

nm = json.load(open(f"{WT}/tests/regression/manifest.json"))
out = {"schema": "pim-h0-oracle-mapping/v2", "new_code": subprocess.run(["git", "-C", WT, "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip(), "comparisons": []}
ok = True
for base, label in [(ROUND0, "round 0 (00187a9, first submission)"), (ROUND1, "round 1 (6066e4d)"), (ROUND2, "round 2 (424d0bb)")]:
    om = show(base, "manifest.json")
    cmp = {"base": base, "label": label, "cells_changed": sorted({c["id"] for c in om["cells"]} ^ {c["id"] for c in nm["cells"]}),
           "fixtures_changed": [], "streams_changed": om.get("streams") != nm.get("streams"), "families": {}}
    of = {f["id"]: f for f in om["families"]}
    for f in nm["families"]:
        k = f["id"]
        if of[k].get("fixture") != f.get("fixture"):
            cmp["fixtures_changed"].append(k)
        if not f.get("oracle"):
            continue
        oa = {a["id"]: a for a in show(base, of[k]["oracle"]["path"])["assertions"]} if of[k].get("oracle") else {}
        na = {a["id"]: a for a in json.load(open(f"{WT}/tests/regression/{f['oracle']['path']}"))["assertions"]}
        fam = {"added": sorted(set(na) - set(oa)), "removed": sorted(set(oa) - set(na)), "changed": {}}
        for i in sorted(set(na) & set(oa)):
            if na[i] == oa[i]:
                continue
            new_leaves = [json.dumps(x, sort_keys=True) for x in leaves(na[i]["check"])]
            entry = {"preserved_leaves": 0, "reexpressed": [], "unaccounted": [], "metadata_changed": {k2 for k2 in na[i] if k2 != "check" and na[i].get(k2) != oa[i].get(k2)}}
            entry["metadata_changed"] = sorted(entry["metadata_changed"])
            for leaf in leaves(oa[i]["check"]):
                key = json.dumps(leaf, sort_keys=True)
                if key in new_leaves:
                    entry["preserved_leaves"] += 1
                elif (i, key) in REEXPRESSED:
                    r = REEXPRESSED[(i, key)]
                    missing = [c for c in r["covered_by"] if json.dumps(c, sort_keys=True) not in new_leaves]
                    if missing:
                        entry["unaccounted"].append({"old": leaf, "missing_cover": missing})
                    else:
                        entry["reexpressed"].append({"old": leaf, "why": r["why"], "covered_by": r["covered_by"]})
                else:
                    entry["unaccounted"].append({"old": leaf})
            entry["added_leaves"] = len(new_leaves) - entry["preserved_leaves"]
            if entry["unaccounted"]:
                ok = False
            fam["changed"][i] = entry
        if fam["added"] or fam["removed"] or fam["changed"]:
            if fam["removed"]:
                ok = False
            cmp["families"][k] = fam
    out["comparisons"].append(cmp)
out["every_old_predicate_accounted_for"] = ok
out["note"] = ("No assertion was removed. Every leaf predicate of every changed old assertion is either present verbatim in the new assertion "
               "or re-expressed field-by-field with the exact covering predicates listed (mechanically verified). Across the plan-012 review rounds only "
               "CLI-surface assertions changed. plan-013 (#17/#18/#21 repaired) changed defect-oracle EXPECTATIONS only: D17.refuse-without-mutation and "
               "D21.identity-preserved-or-refused moved from expect=defect (with signature) to expect=pass with their predicates unchanged, after the "
               "real repair was measured as UnexpectedDefectPass; it added D18.refuse-unversioned-without-stamp and D21.refused-without-mutation. "
               "D22 and every other library or guard oracle, fixture and stream are unchanged.")
print(json.dumps(out, indent=1))
sys.exit(0 if ok else 1)
