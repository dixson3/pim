# /// script
# requires-python = ">=3.11"
# ///
"""SUPPLEMENTAL regression cases for parent review PR-1 (never frozen coverage).

    uv run --no-project probes/model/pr1_regressions.py --bundle <bundle> --out <dir>

Each case replays a PR-1 counterexample (evidence/parent-review-reproductions.json at primary
commit b2abc95, or the altered setup it describes) against the CURRENT model and records the
expected corrected behaviour next to what is observed. Altered setups are labelled with their
provenance. Writes <out>/pr1-regressions.json; exit 1 if any case's expectation fails.
"""
from __future__ import annotations

import argparse
import copy
import hashlib
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import pimmodel as M  # noqa: E402
import run_model as R  # noqa: E402


def sha(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--bundle", required=True)
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    b = Path(a.bundle)
    data = json.loads((b / "capture/scenarios.json").read_text())
    budget = json.loads((b / "capture/coverage.json").read_text())["budgets"]
    cases = []

    def scen(sid):
        return copy.deepcopy(next(x for x in data["scenarios"] if x["id"] == sid))

    def setup(sid, cand="C", sc=None):
        sc = sc or scen(sid)
        r = R.Run(sc, data["apps"][sc["app"]], cand, budget)
        r.setup()
        return r, r.replica("r1")

    def case(cid, finding, provenance, what, expected, observed):
        ok = all(observed.get(k) == v for k, v in expected.items())
        cases.append({"id": cid, "finding": finding, "provenance": provenance, "what": what, "expected": expected,
                      "observed": observed, "pass": ok, "layer": "model", "supplemental": True,
                      "counts_toward_frozen": False})

    # ---- finding 1: retry authority, unresolved vs complete, restart recovery
    r, p = setup("S-F11-05")
    first, _ = p.delete("D", "del1", interrupt_after_phase=1)
    p.revoke("a", ["write"])
    rt, recs = p.retry("del1")
    case("PR1-1a", 1, "PR-1 reproduction on frozen S-F11-05 setup (revocation added)",
         "interrupt after phase 1, revoke write on a, retry",
         {"retry_outcome": "partial", "unresolved": True, "wrote_a": False, "e1_live": True, "X_blocked": True},
         {"first_outcome": first["outcome"], "retry_outcome": rt["outcome"], "unresolved": rt.get("unresolved_effects"),
          "wrote_a": "a" in rt.get("namespaces_written", []), "e1_live": p.state.stored_live("e1"),
          "X_blocked": bool(M.Readiness(p.pol, p.state).report(["X"])["X"]["blockers"]), "records": len(recs)})

    r, p = setup("S-F08-04")
    first, _ = p.delete("D", "del1", mode="partial")
    rt, recs = p.retry("del1")
    case("PR1-1b", 1, "PR-1 reproduction on frozen S-F08-04 setup",
         "partial deletion without authority over a, then retry",
         {"retry_outcome": "partial", "unresolved": True, "e1_live": True},
         {"first_outcome": first["outcome"], "retry_outcome": rt["outcome"], "unresolved": rt.get("unresolved_effects"),
          "e1_live": p.state.stored_live("e1"), "records": len(recs)})
    p.actor["write"] = sorted(set(p.actor["write"]) | {"a"})
    p.authority_epoch += 1
    rt2, _ = p.retry("del1")
    rel = R.releases(p.pol, r.setup_state, p.state, r.nodes)
    case("PR1-1c", 1, "constructed: continuation of PR1-1b after authority over a is granted",
         "retry after the grant completes the manifest by named removal",
         {"retry_outcome": "applied", "e1_live": False, "mechanisms": ["named-edge-removal"]},
         {"retry_outcome": rt2["outcome"], "e1_live": p.state.stored_live("e1"),
          "mechanisms": sorted({x["mechanism"] for x in rel})})

    r, p = setup("S-F11-05")
    p.delete("D", "del1", interrupt_after_phase=1)
    cold = M.Replica("cold", p.app, p.pol, p.actor, p.state.presence)
    cold.observe(p.state.records)
    rt, _ = cold.retry("del1")
    case("PR1-1d", 1, "PR-1 reproduction on frozen S-F11-05 setup (fresh replica)",
         "restart recovery: a replica that only replayed the journal resumes the interrupted deletion",
         {"retry_outcome": "applied", "e1_live": False, "e1_cause": ["del1"]},
         {"retry_outcome": rt["outcome"], "e1_live": cold.state.stored_live("e1"),
          "e1_cause": cold.state.active_causes("e1")})

    r, p = setup("S-F11-05")
    p.delete("D", "del1", interrupt_after_phase=1)
    cold = M.Replica("cold", p.app, p.pol, dict(p.actor, write=["b"]), p.state.presence)
    cold.observe(p.state.records)
    rt, _ = cold.retry("del1")
    case("PR1-1e", 1, "constructed: restart recovery by a replica WITHOUT authority over a",
         "replayed retry re-checks authority; unresolved stays distinct",
         {"retry_outcome": "partial", "unresolved": True, "e1_live": True},
         {"retry_outcome": rt["outcome"], "unresolved": rt.get("unresolved_effects"), "e1_live": cold.state.stored_live("e1")})

    # retry never sweeps late edges outside the recorded manifest
    r, p = setup("S-F11-05")
    p.delete("D", "del1", interrupt_after_phase=1)
    p.create("X2", "task", "a")
    p.add_edge("late1", "X2", "D", "blocks", {}, merged=True)
    rt, _ = p.retry("del1")
    case("PR1-1f", 1, "constructed: late edge arriving between interruption and retry",
         "retry completes only the recorded manifest; the late edge stays dangling for explicit repair",
         {"retry_outcome": "applied", "e1_live": False, "late1_live": True},
         {"retry_outcome": rt["outcome"], "e1_live": p.state.stored_live("e1"), "late1_live": p.state.stored_live("late1"),
          "dangling": p.pol.dangling(p.state)})

    # ---- review N1/N2/N5 (fresh PR-1 verification): retry must not resume a superseded operation
    r, p = setup("S-F11-05")
    p.delete("D", "del1")
    p.restore("D", "del1")
    rt, recs = p.retry("del1")
    case("PR1-1g", 1, "fresh-review N1 on frozen S-F11-05 setup: delete (complete) -> restore -> retry",
         "retry of a restored deletion is refused; the node and its restored edge stay live",
         {"retry_outcome": "refused", "D_tomb": False, "e1_live": True, "records": 0},
         {"retry_outcome": rt["outcome"], "D_tomb": p.state.tombstoned("D"), "e1_live": p.state.stored_live("e1"), "records": len(recs)})
    r, p = setup("S-F11-05")
    p.delete("D", "del1", interrupt_after_phase=1)
    p.restore("D", "del1")
    p.delete("D", "del2", interrupt_after_phase=1)
    rt1, _ = p.retry("del1")
    rt2, _ = p.retry("del2")
    case("PR1-1h", 1, "fresh-review N2 on frozen S-F11-05 setup: del1 interrupted -> restore -> del2 interrupted -> retry del1, retry del2",
         "the superseded operation cannot resume; the active one completes under its own name",
         {"retry_del1": "refused", "retry_del2": "applied", "e1_causes": ["del2"]},
         {"retry_del1": rt1["outcome"], "retry_del2": rt2["outcome"], "e1_causes": p.state.active_causes("e1")})
    r, p = setup("S-F11-05")
    d0, recs = p.delete("D", "del1", interrupt_after_phase=0)
    rt, _ = p.retry("del1")
    case("PR1-1i", 1, "fresh-review N5 on frozen S-F11-05 setup: interrupt before the first phase",
         "reported as not-started with nothing journaled (not 'partial'); retry has nothing to resume",
         {"outcome": "not-started", "records": 0, "D_tomb": False, "retry_outcome": "refused"},
         {"outcome": d0["outcome"], "records": len(recs), "D_tomb": p.state.tombstoned("D"), "retry_outcome": rt["outcome"]})

    # review B C1: documented LIMITATION (recorded as observed, not as a guarantee)
    r, p = setup("S-F11-05")
    p.delete("D", "del1", interrupt_after_phase=1)
    r2 = M.Replica("r2", p.app, p.pol, p.actor, p.state.presence, p.lamport)
    r2.observe(p.state.records)
    r2.restore("D", "del1")                 # r1 has not seen this restore
    p.retry("del1")                         # r1 view: del1 still active -> removes e1 under del1
    merged = M.Replica("m", p.app, p.pol, p.actor, p.state.presence)
    merged.observe(sorted({x["id"]: x for x in p.state.records + r2.state.records}.values(), key=lambda x: (tuple(x["stamp"]), x["id"])))
    rest, _ = merged.restore("D", "del1")
    rt, _ = merged.retry("del1")
    case("PR1-1j", 1, "fresh-review B C1 (constructed on frozen S-F11-05 setup): retry on r1 concurrent with restore on r2",
         "LIMITATION, not a guarantee: the superseded-operation guard is evaluated on the retrying replica's view; after merge D is live, e1 stays removed under del1 and X is released; neither restore nor retry of del1 can undo it, only an explicit re-add (new identity). AD-8 is formally met (named, journaled removal).",
         {"D_tomb": False, "e1_causes": ["del1"], "X_ready": True, "restore_after_merge": "refused", "retry_after_merge": "refused"},
         {"D_tomb": merged.state.tombstoned("D"), "e1_causes": merged.state.active_causes("e1"),
          "X_ready": M.Readiness(merged.pol, merged.state).report(["X"])["X"]["ready"],
          "restore_after_merge": rest["outcome"], "retry_after_merge": rt["outcome"]})
    r, p = setup("S-F05-01")
    p.delete("D", "x")
    second, _ = p.delete("B", "x")
    case("PR1-1k", 1, "fresh-review B C2 on frozen S-F05-01 setup: reuse of an operation name",
         "operation names are unique per store; a second deletion under a used name is refused",
         {"outcome": "refused", "B_tomb": False}, {"outcome": second["outcome"], "B_tomb": p.state.tombstoned("B")})

    # ---- finding 2: cross-namespace parent propagation (altered S-F02-03), evaluator vocabulary
    sc = scen("S-F02-03")
    sc["actor"] = {"id": "op", "write": ["b"], "read": ["a", "b"]}
    sc["steps"][0]["mode"] = "partial"
    for x in sc["setup"]:
        if x.get("create") in ("P", "Z"):
            x["ns"] = "b"
    run = R.Run(sc, data["apps"][sc["app"]], "C", budget)
    run.execute()
    ok_rel, obs_rel = run.check(sc["assertions"][3]["check"])
    ev = obs_rel["releases"]
    case("PR1-2a", 2, "PR-1 altered setup of frozen S-F02-03 (P,Z in b; K in a; actor writes b; partial)",
         "C writes only b and leaves K->P live in a, yet K becomes ready: a foreign readiness change without a foreign write, via parent propagation of an authorized named removal (P->Z)",
         {"K_ready": True, "e1_live": True, "namespaces_written": ["b"], "mechanism": "named-edge-removal",
          "via": "parent-propagation", "frozen_vocabulary_check_passes_only_under_INT_02": True},
         {"K_ready": M.Readiness(run.pol, run.final.state).report(["K"])["K"]["ready"],
          "e1_live": run.final.state.stored_live("e1"), "namespaces_written": run.responses[0]["namespaces_written"],
          "mechanism": ev[0]["mechanism"] if ev else None, "via": ev[0].get("via") if ev else None,
          "frozen_vocabulary_check_passes_only_under_INT_02": ok_rel and all(e.get("interpretation") == "INT-02" for e in ev),
          "releases": ev})

    r, p = setup("S-F02-03")
    p.delete("P", "del1")
    p.add_edge("late", "K", "P", "parent-child", {}, merged=True)
    rep = M.Readiness(p.pol, p.state).report(["K"])["K"]
    case("PR1-2b", 2, "PR-1 reproduction on frozen S-F02-03 setup (late parent edge)",
         "a dangling PARENT-role edge does not block: parent semantics propagate only the parent's own blockage",
         {"K_ready": True, "K_in_dangling_report": False},
         {"K_ready": rep["ready"], "K_in_dangling_report": "K" in p.pol.dangling(p.state)})

    # ---- finding 3: dangling repair for a late OUTGOING blocker-role edge
    app = data["apps"]["provenance"]
    for authorized in (True, False):
        q = M.Replica("r", app, M.C(app), {"id": "op", "read": ["a"], "write": ["a"] if authorized else []})
        setup_q = M.Replica("r0", app, M.C(app), {"id": "setup", "read": ["a"], "write": ["a"]})
        recs = setup_q.create("D", "evidence", "a") + setup_q.create("X", "claim", "a")
        q.observe(recs)
        q.actor["write"] = ["a"]
        q.delete("D", "del1")
        q.add_edge("late", "D", "X", "supports", {}, merged=True)
        before = q.state.clone()
        q.actor["write"] = ["a"] if authorized else []
        generic = q.remove_edge("late", "repair")[0]
        out, _ = q.repair_dangling("late", "repair")
        rel = R.releases(q.pol, before, q.state, ["X"])
        case("PR1-3a" if authorized else "PR1-3b", 3, "PR-1 reproduction (provenance app, late outgoing supports edge from deleted D)",
             "authorized explicit dangling-edge repair releases X by named removal" if authorized else
             "without authority over the edge owner namespace the repair is refused and X stays blocked",
             ({"generic_remove": "refused", "repair": "applied", "X_ready": True, "mechanisms": ["named-edge-removal"]} if authorized else
              {"repair": "refused", "X_ready": False}),
             {"generic_remove": generic, "repair": out, "X_ready": M.Readiness(q.pol, q.state).report(["X"])["X"]["ready"],
              "mechanisms": sorted({x["mechanism"] for x in rel})})

    r, p = setup("S-F03-01")
    p.delete("D", "del1")
    out, _ = p.repair_dangling("e3", "repair")
    case("PR1-3c", 3, "fresh-review N3 on frozen S-F03-01 setup: lineage edge D->Q (discovered-from) owned by deleted D",
         "dangling repair is scoped to blocking roles; a retained lineage edge is refused and stays live",
         {"repair": "refused", "e3_live": True}, {"repair": out, "e3_live": p.state.stored_live("e3")})

    # ---- finding 4: token-bound operation and preview mode
    app = data["apps"]["issue"]
    def two():
        q = M.Replica("r", app, M.C(app), {"id": "op", "read": ["a"], "write": ["a"]})
        q.create("A", "task", "a")
        q.create("B", "task", "a")
        return q
    q = two()
    v = q.preview("A")
    v["operation"]["node"] = "B"
    out, _ = q.apply_preview(v, "del1")
    case("PR1-4a", 4, "PR-1 reproduction (tasks A, B; preview A; edit operation.node to B)",
         "an edited preview is refused; nothing is deleted",
         {"outcome": "refused", "A_tomb": False, "B_tomb": False},
         {"outcome": out["outcome"], "reason": out.get("reason"), "A_tomb": q.state.tombstoned("A"), "B_tomb": q.state.tombstoned("B")})
    q = two()
    v = q.preview("A")
    v["operation"]["mode"] = "partial"
    out, _ = q.apply_preview(v, "del1")
    case("PR1-4b", 4, "constructed: edit operation.mode on an issued preview", "mode edit refused",
         {"outcome": "refused", "A_tomb": False}, {"outcome": out["outcome"], "A_tomb": q.state.tombstoned("A")})
    q = two()
    v = q.preview("A")
    v = dict(v, token="0" * 64)
    out, _ = q.apply_preview(v, "del1")
    case("PR1-4c", 4, "constructed: unknown/forged token", "unknown token refused",
         {"outcome": "refused", "A_tomb": False}, {"outcome": out["outcome"], "A_tomb": q.state.tombstoned("A")})
    r, p = setup("S-F08-01")
    v = p.preview("D", mode="partial")
    out, _ = p.apply_preview(v, "del1")
    case("PR1-4d", 4, "constructed on frozen S-F08-01 setup (actor reads a,b; writes b): partial-mode preview then token apply",
         "partial preview predicts 'partial' and apply honours the bound mode",
         {"would_outcome": "partial", "apply_outcome": "partial", "D_tomb": True, "e1_live": True},
         {"would_outcome": v["would_outcome"], "apply_outcome": out["outcome"], "D_tomb": p.state.tombstoned("D"),
          "e1_live": p.state.stored_live("e1")})
    r, p = setup("S-F08-01")
    v = p.preview("D")
    out, _ = p.apply_preview(v, "del1")
    case("PR1-4e", 4, "constructed on frozen S-F08-01 setup: strict preview then token apply", "strict refuses, nothing written",
         {"would_outcome": "refused", "apply_outcome": "refused", "D_tomb": False},
         {"would_outcome": v["would_outcome"], "apply_outcome": out["outcome"], "D_tomb": p.state.tombstoned("D")})
    r, p = setup("S-F08-04")
    v = p.preview("D", mode="partial")
    out, _ = p.apply_preview(v, "del1")
    case("PR1-4f", 4, "constructed on frozen S-F08-04 setup (actor reads/writes b only): partial preview then apply",
         "documented limitation: the preview cannot see the foreign edge, predicts 'applied' and flags unknown namespaces; store-scope apply returns 'partial' without disclosing X/e1",
         {"would_outcome": "applied", "unknown_namespaces": True, "apply_outcome": "partial", "leak": False},
         {"would_outcome": v["would_outcome"], "unknown_namespaces": v["unknown_namespaces"], "apply_outcome": out["outcome"],
          "leak": any(f'"{t}"' in M.canon(out) for t in ("X", "e1"))})

    # 'limitation' / 'counterexample' cases record observed behaviour that bounds a claim; their
    # 'pass' means the documented behaviour was reproduced, never that a guarantee holds.
    kinds = {"PR1-1j": "limitation", "PR1-4f": "limitation", "PR1-2a": "counterexample", "PR1-2b": "counterexample"}
    for c in cases:
        c["kind"] = kinds.get(c["id"], "regression")
    srcs = {x.name: sha(x) for x in sorted((b / "probes/model").glob("*.py"))}
    doc = {"schema": "plan009-evidence/1", "layer": "model", "file": "pr1-regressions", "supplemental": True,
           "counts_toward_frozen": False, "source_report": "evidence/parent-review.md + evidence/parent-review-reproductions.json at primary commit b2abc95",
           "frozen": {"scenarios_sha256": sha(b / "capture/scenarios.json")}, "model_sources": srcs,
           "cases": cases, "summary": {"cases": len(cases), "pass": sum(c["pass"] for c in cases)}}
    Path(a.out).mkdir(parents=True, exist_ok=True)
    (Path(a.out) / "pr1-regressions.json").write_text(json.dumps(doc, indent=1) + "\n")
    for c in cases:
        print(("ok   " if c["pass"] else "FAIL ") + c["id"], json.dumps({k: c["observed"].get(k) for k in c["expected"]}))
    return 0 if all(c["pass"] for c in cases) else 1


if __name__ == "__main__":
    sys.exit(main())
