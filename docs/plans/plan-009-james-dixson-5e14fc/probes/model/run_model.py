# /// script
# requires-python = ">=3.11"
# ///
"""Run the frozen scenarios against candidate models C and L (and negative controls).

    uv run --no-project probes/model/run_model.py --bundle <bundle> --out <dir> [--only S-..,S-..]

Writes cascade.json (C), liveness.json (L), preview.json, survivors.json and merge-history.json into
--out. Every assertion of every scenario is evaluated for each candidate with the SAME oracle
code; nothing here may read candidate identity to decide an expected value.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import pimmodel as M  # noqa: E402

ALLOWED_DEFAULT = ["completion", "named-edge-removal"]
PREVIEW_EXAMPLES = ["S-F05-01", "S-F05-03", "S-F05-04", "S-F06-02", "S-F04-02", "S-F08-03", "S-F14-01", "S-F02-02", "S-F10-02"]


def sha(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


# ------------------------------------------------------------------------- release analysis
def dangling_report(pol, s):
    """The candidate's own dangling query (proposed API, part of the candidate contract)."""
    return pol.dangling(s)


def _origin(after, before, e):
    """'deletion-op' if a newly active removal of e was emitted by a deletion operation
    (reason endpoint-deleted), else 'standalone'. Evidence-based; reads records only."""
    new = set(after.active_causes(e)) - set(before.active_causes(e) if e in before.edges else [])
    reasons = {r.get("reason") for r in after.records if r["kind"] == "edge_remove" and r["edge"] == e and r["cause"] in new}
    return "deletion-op" if "endpoint-deleted" in reasons else "standalone"


def _removed(before, after, e):
    if e not in after.edges or not before.stored_live(e) or after.stored_live(e):
        return None
    new = set(after.active_causes(e)) - set(before.active_causes(e) if e in before.edges else [])
    return ("named-edge-removal", _origin(after, before, e)) if new else ("other", None)


def _derived(pol, after, e):
    """Edge still stored-live, no longer effective, and an endpoint is tombstoned: the release is
    derived from the tombstone (no edge record). Decided from state, not candidate identity."""
    x = after.edges.get(e)
    return bool(x and after.stored_live(e) and not pol.effective(after, e)
                and (after.tombstoned(x["from"]) or after.tombstoned(x["to"])))


ALLOWED_ROOTS = ("completion", "named-edge-removal")


def mechanism(pol, before, after, n, blk, depth=0):
    """Classify one lost blocker. Returns (mechanism, removal_origin, via).

    PR-1 finding 2: there is NO silent 'propagated' allowance. A lost parent-role blocker (the child
    inherited its parent's blockage) is traced causally to the parent's own lost blockers; it takes
    their root mechanism with via='parent-propagation' (interpretation INT-02, proposed, unaccepted),
    and is 'propagated-unresolved' (never allowed) when no single allowed root explains it."""
    b, e, role = blk
    if role == "children" and e in after.edges:
        via = after.edges[e]["to"]
        for c, y in after.edges.items():
            if y["added"] and y["from"] == b and y["to"] == via and pol.roles.get(y["type"]) == "parent":
                rm = _removed(before, after, c)
                if rm:
                    return rm + (None,)
                if _derived(pol, after, c):
                    return ("derived-endpoint-tombstone", None, None)
    rm = _removed(before, after, e)
    if rm:
        return rm + (None,)
    if after.created(b) and not after.tombstoned(b) and after.status(b) in pol.app["done"]:
        return ("completion", None, None)
    if _derived(pol, after, e):
        return ("derived-endpoint-tombstone", None, None)
    if after.tombstoned(b) and pol.satisfied(after, b):
        return ("tombstone-satisfaction", None, None)
    if role == "parent" and depth < 8:
        lost = sorted(set(M.Readiness(pol, before).blockers(b)) - set(M.Readiness(pol, after).blockers(b)))
        roots = [mechanism(pol, before, after, b, x, depth + 1) for x in lost]
        if roots and all(r[0] in ALLOWED_ROOTS for r in roots):
            return (roots[0][0], roots[0][1], "parent-propagation")
        return ("propagated-unresolved", None, None)
    return ("other", None, None)


def releases(pol, before, after, nodes):
    rb = M.Readiness(pol, before).report(nodes)
    ra = M.Readiness(pol, after).report(nodes)
    out = []
    for n, v in rb.items():
        if n not in ra:
            continue  # deleted itself: not a release
        lost = set(map(tuple, v["blockers"])) - set(map(tuple, ra[n]["blockers"]))
        for blk in sorted(lost):
            mech, origin, via = mechanism(pol, before, after, n, blk)
            ev = {"node": n, "blocker": blk[0], "edge": blk[1], "role": blk[2], "mechanism": mech}
            if origin:
                ev["removal_origin"] = origin
            if via:
                ev["via"] = via
                ev["interpretation"] = "INT-02"
            out.append(ev)
    return out


# ------------------------------------------------------------------------- execution
class Run:
    def __init__(self, scen, app, polname, budget):
        self.sc, self.app, self.polname, self.budget = scen, app, polname, budget
        self.pol = M.POLICIES[polname](app)
        self.presence = M.PRESENCE.get(polname, "cause-set")
        self.nodes = [o["create"] for o in scen["setup"] if "create" in o]
        self.responses, self.points, self.previews, self.transitions = [], {}, {}, []
        self.walks, self.deleted = {}, set()
        self.schedule_info = None
        self.explicit = set()
        self.step_map = None  # original step index -> executed index (supplemental transforms only)

    def setup(self):
        all_ns = sorted({o["ns"] for o in self.sc["setup"] if "create" in o} | {"a", "b"})
        r0 = M.Replica("r0", self.app, self.pol, {"id": "setup", "write": all_ns, "read": all_ns}, self.presence)
        recs = []
        for o in self.sc["setup"]:
            if "create" in o:
                recs += r0.create(o["create"], o["kind"], o["ns"], o.get("status"))
            elif "edge" in o:
                st, rr = r0.add_edge(o["edge"], o["from"], o["to"], o["type"], o["payload"], merged=o.get("merged", False))
                assert st == "applied", ("setup edge refused", self.sc["id"], o)
                recs += rr
            elif "exclude" in o:
                recs += r0.participation(o["exclude"], "excluded")[1]
            elif "ref" in o:
                recs += r0.ref(o["ref"], o["value"])[1]
            elif "remove_edge" in o:
                st, rr = r0.remove_edge(o["remove_edge"], o["name"])
                assert st == "applied"
                recs += rr
            elif "walk" in o:
                self.walks[o["walk"]] = o["root"]
            elif "status" in o:
                recs += r0.set_status(o["status"], o["value"])[1]
            else:
                raise ValueError(o)
        self.setup_recs = recs
        self.setup_state = r0.state.clone()
        self.points["setup"] = self.setup_state
        return r0

    def replica(self, rid, actor=None, setup_recs=None):
        rep = M.Replica(rid, self.app, self.pol, actor or self.sc["actor"], self.presence,
                        lamport=max(r["stamp"][0] for r in self.setup_recs))
        rep.observe(setup_recs if setup_recs is not None else self.setup_recs)
        return rep

    def step(self, rep, st, idx):
        before = rep.state.clone()
        resp, recs = {"outcome": "applied"}, []
        if "delete" in st:
            resp, recs = rep.delete(st["delete"], st["op"], st.get("mode", "strict"), st.get("interrupt_after_phase"))
            if resp["outcome"] in ("applied", "partial"):
                self.deleted.add(st["delete"])
        elif "restore" in st:
            resp, recs = rep.restore(st["restore"], st["op"])
        elif "remove_edge" in st:
            o, recs = rep.remove_edge(st["remove_edge"], st["name"])
            resp = {"outcome": o}
        elif "update_edge" in st:
            o, recs = rep.update_edge(st["update_edge"], st["key"], st["value"])
            resp = {"outcome": o}
        elif "add_edge" in st:
            o, recs = rep.add_edge(st["add_edge"], st["from"], st["to"], st["type"], st.get("payload", {}))
            resp = {"outcome": o}
        elif "exclude" in st:
            o, recs = rep.participation(st["exclude"], "excluded")
            resp = {"outcome": o}
        elif "status" in st:
            o, recs = rep.set_status(st["status"], st["value"])
            resp = {"outcome": o}
        elif "pre_remove_for" in st:
            node = st["pre_remove_for"]
            removed, refused = [], []
            for e in rep.incident(node):
                if rep.pol.roles.get(rep.state.edges[e]["type"]):
                    o, rr = rep.remove_edge(e, st["name"])
                    recs += rr
                    (removed if o == "applied" else refused).append(e)
            resp = {"outcome": "applied" if not refused else "partial", "removed_edges": rep.redact(removed),
                    "refused": bool(refused)}
        elif "checkpoint" in st:
            self.points[st["checkpoint"]] = rep.state.clone()
        elif "rebuild" in st:
            rb = M.rebuild(rep.state.records, self.presence)
            resp = {"outcome": "applied", "rebuild_equal": rb.digest() == rep.state.digest(),
                    "resolver_calls": rb.resolver.calls, "effects": rb.effects}
        elif "retry" in st:
            resp, recs = rep.retry(st["retry"])
        elif "preview" in st:
            p = rep.preview(st["preview"])
            self.previews[st["as"]] = p
            resp = {"outcome": "applied", "preview": st["as"], "token": p["token"]}
        elif "apply_preview" in st:
            resp, recs = rep.apply_preview(self.previews[st["apply_preview"]], st["op"])
            if resp["outcome"] in ("applied", "partial"):
                self.deleted.add(self.previews[st["apply_preview"]]["operation"]["node"])
        elif "revoke" in st:
            resp, recs = rep.revoke(st["revoke"], st["scope"])
        elif "survivor" in st:
            resp, recs = rep.survivor(st, self.deleted)
        else:
            raise ValueError(st)
        resp = dict(resp)
        resp.setdefault("records", len(recs))
        self.responses.append(resp)
        if "checkpoint" not in st and "preview" not in st and "revoke" not in st:
            self.transitions.append((idx, before, rep.state.clone()))
        self.points[idx] = rep.state.clone()
        return recs

    def execute(self):
        self.setup()
        sc = self.sc
        if "replicas" not in sc:
            rep = self.replica("r1")
            for i, st in enumerate(sc["steps"]):
                self.step(rep, st, i)
            self.final = rep
            self.explicit = rep.explicit_status
            return
        # concurrent replicas, then merge under bounded delivery schedules
        rest, locals_ = [], []
        for rd in sc["replicas"]:
            rep = self.replica(rd["id"])
            for i, st in enumerate(rd["steps"]):
                rest += self.step(rep, st, f"{rd['id']}:{i}")
            if rd.get("duplicate_delivery"):
                rest += [dict(r) for r in rest if r["stamp"][1] == rd["id"]]
            locals_.append(rep)
            self.explicit |= rep.explicit_status
        mode, orders = M.schedules(list(self.setup_recs), rest, self.budget)
        digests = []
        for order in orders:
            s = M.State(self.presence)
            for r in order:
                s.fold(r)
            digests.append(s.digest())
        merged = self.replica("merged", setup_recs=[])
        merged.state = M.State(self.presence)
        for r in sorted({r["id"]: r for r in list(self.setup_recs) + rest}.values(), key=lambda r: (tuple(r["stamp"]), r["id"])):
            merged.state.fold(r)
        self.schedule_info = {"mode": mode, "records": len(rest), "schedules": len(orders),
                              "distinct_digests": len(set(digests)), "converged": len(set(digests)) == 1}
        for rep in locals_:
            self.transitions.append(("local:" + rep.rid, self.setup_state, rep.state.clone()))
            self.transitions.append(("merge:" + rep.rid, rep.state.clone(), merged.state.clone()))
        self.final = merged

    # ------------------------------------------------------------------ oracle
    def state_at(self, at):
        if at is None:
            return self.final.state
        return self.points[self.mapped(at)]

    def mapped(self, i):
        return self.step_map[i] if (self.step_map and isinstance(i, int)) else i

    def check(self, chk):
        kind, at = chk["kind"], chk.get("at")
        s = self.state_at(at)
        pol = self.pol
        rep = M.Readiness(pol, s).report(self.nodes)
        if kind == "ready":
            got = rep.get(chk["node"], {}).get("ready", False)
            return got == chk["expect"], got
        if kind == "blocked_by":
            got = any(b[0] == chk["by"] for b in rep.get(chk["node"], {}).get("blockers", []))
            return got == chk["expect"], got
        if kind == "status":
            got = s.status(chk["node"])
            return got == chk["expect"], got
        if kind == "tombstoned":
            got = s.tombstoned(chk["node"])
            return got == chk["expect"], got
        if kind == "participation":
            got = s.part.get(chk["node"], (None, None))[1]
            return got == chk["expect"], got
        if kind == "no_completion_fabricated":
            done = set(self.app["done"])
            bad = [r["id"][:12] for r in s.records if r["kind"] == "status" and r["value"] in done and r.get("op") != "explicit"]
            changed = sorted(n for n in self.nodes if self.setup_state.status(n) != s.status(n)
                             and n not in self.explicit and (s.status(n) in done or not str(
                                 next((r.get("op") for r in reversed(s.records) if r["kind"] == "status" and r["node"] == n), "")).startswith("survivor:")))
            return (not bad and not changed), {"done_records": bad, "changed": changed}
        if kind == "release_mechanisms":
            allowed = set(chk.get("allowed", ALLOWED_DEFAULT))  # frozen vocabulary only (PR-1 finding 2)
            evs = []
            for idx, b, a in self.transitions:
                if at is not None and isinstance(idx, int) and isinstance(at, int) and idx > self.mapped(at):
                    continue
                evs += [dict(e, transition=idx) for e in releases(pol, b, a, self.nodes)]
            bad = [e for e in evs if e["mechanism"] not in allowed]
            return not bad, {"releases": evs}
        if kind == "edge_effective":
            got = chk["edge"] in s.edges and pol.effective(s, chk["edge"])
            return got == chk["expect"], got
        if kind == "edge_history":
            return self.edge_history(s, chk)
        if kind == "outcome":
            got = self.responses[self.mapped(chk["step"])]["outcome"]
            return got == chk["expect"], got
        if kind == "outcome_in":
            got = self.responses[self.mapped(chk["step"])]["outcome"]
            return got in chk["expect"], got
        if kind == "no_disclosure":
            text = M.canon(self.responses[self.mapped(chk["step"])])
            births = [s.edges[x]["birth"] for x in chk["hidden"] if x in s.edges]
            leaks = [x for x in chk["hidden"] if f'"{x}"' in text] + [b[:12] for b in births if b and b in text]
            return not leaks, {"leaked": leaks}
        if kind == "frontier":
            got = sorted(n for n, v in rep.items() if v["ready"])
            return got == chk["expect"], got
        if kind == "newly_ready":
            r0 = M.Readiness(pol, self.setup_state).report(self.nodes)
            got = sorted(n for n, v in rep.items() if v["ready"] and not r0.get(n, {}).get("ready"))
            return got == chk["expect"], got
        if kind == "components":
            got = M.components(pol, s, self.nodes)
            return got == chk["expect"], got
        if kind == "converges":
            info = self.schedule_info
            return bool(info and info["converged"]), info
        if kind == "rebuild_equal":
            got = M.rebuild(s.records, self.presence).digest() == s.digest()
            return got, got
        if kind == "effects":
            got = s.effects + M.rebuild(s.records, self.presence).effects
            return got == chk["expect"], got
        if kind == "resolver_calls":
            rb = M.rebuild(s.records, self.presence)
            got = s.resolver.calls + rb.resolver.calls
            return got == chk["expect"], got
        if kind == "ref_history":
            got = chk["value"] in s.nodes.get(chk["node"], {}).get("refs", set())
            return got, got
        if kind == "stranded_reported":
            stranded = sorted(n for n, v in rep.items() if v["blockers"] and all(s.tombstoned(b[0]) for b in v["blockers"]))
            reported = dangling_report(pol, s)
            return set(stranded) <= set(reported), {"stranded": stranded, "reported": reported}
        if kind == "report_edge_count":
            r = self.responses[self.mapped(chk["step"])]
            got = len(set(r.get("affected_edges", [])) | set(r.get("retained_lineage_edges", [])))
            return got == chk["expect"], got
        if kind == "removal_records":
            got = len({r["id"] for r in s.records if r["kind"] == "edge_remove" and r["edge"] == chk["edge"]})
            ok = got == chk["expect"] if "expect" in chk else got <= chk["expect_max"]
            return ok, got
        if kind == "preview":
            got = self.previews[chk["as"]][chk["field"]]
            return got == chk["expect"], got
        if kind == "preview_equal":
            a, b = self.previews[chk["a"]], self.previews[chk["b"]]
            return M.canon(a) == M.canon(b), {"a": a["token"][:12], "b": b["token"][:12]}
        if kind == "walk":
            root = self.walks[chk["walk"]]
            scope = walk_scope(s, root)
            got = scope[chk["field"]]
            return got == chk["expect"], got
        if kind == "survivor":
            got = self.responses[self.mapped(chk["step"])].get(chk["field"])
            return got == chk["expect"], got
        raise ValueError(kind)

    def edge_history(self, s, chk):
        lab = chk["edge"]
        recs = [r for r in s.records if r.get("edge") == lab]
        adds = [r for r in recs if r["kind"] == "edge_add"]
        births = {r["birth"] for r in recs if "birth" in r}
        ends = {(r["from"], r["to"], r["type"]) for r in adds}
        names = sorted({r["cause"] for r in recs if r["kind"] == "edge_remove"})
        payload = {k: v[1] for k, v in s.edges[lab]["payload"].items()} if lab in s.edges else {}
        obs = {"followable": bool(adds), "births": len(births), "immutable": len(ends) <= 1, "removed_by": names,
               "payload": payload, "birth": next(iter(births), None)}
        ok = bool(adds) and len(births) == 1 and len(ends) == 1
        if "removed_by" in chk:
            ok = ok and set(chk["removed_by"]) <= set(names)
        if "payload" in chk:
            ok = ok and all(payload.get(k) == v for k, v in chk["payload"].items())
        for other in chk.get("distinct_from", []):
            ob = {r["birth"] for r in s.records if r.get("edge") == other and "birth" in r}
            ok = ok and bool(ob) and not (ob & births)
        return ok, obs


MERGE_FAMILIES = ("F11", "F12")
MERGE_EXTRA = ("S-F08-04", "S-F09-01", "S-F07-01", "S-F07-03")


def ownership(s):
    """Which namespace owns (journals) each record kind: edge records -> the edge's owner (from's
    namespace); node records -> the node's home namespace. Counts per (kind, namespace)."""
    out = {}
    for r in s.records:
        k = f'{r["kind"]}@{r.get("ns", "-")}'
        out[k] = out.get(k, 0) + 1
    return dict(sorted(out.items()))


def as_of(pol, s, nodes):
    """Snapshot-history explanation: readiness after each record prefix in canonical (stamp) order.
    As-of is relative to merged stamp order, not wall-clock time."""
    recs = sorted(s.records, key=lambda r: (tuple(r["stamp"]), r["id"]))
    st = M.State(s.presence)
    out, prev = [], None
    for r in recs:
        st.fold(r)
        rep = M.Readiness(pol, st).report(nodes)
        blocked = {n: [[b[0], b[1]] for b in v["blockers"]] for n, v in sorted(rep.items()) if v["blockers"]}
        cur = {"ready": sorted(n for n, v in rep.items() if v["ready"]), "blocked": blocked,
               "tombstoned": sorted(n for n in nodes if st.tombstoned(n))}
        if cur != prev:
            out.append({"stamp": r["stamp"], "record": r["kind"], "subject": r.get("edge") or r.get("node"),
                        "cause": r.get("cause") or r.get("op"), **cur})
            prev = cur
    return out


C0_TRANSFORM = "before every delete step, insert one explicit standalone named-removal step (name 'pre-<op>') for each live blocking incident edge of the node; scenarios with apply_preview are not transformed (a deletion-only preview token is stale after separate removals by construction)"


def transform_c0(sc):
    """Altered setup for the SUPPLEMENTAL C0 variant. Returns (scenario, step_map) or (None, reason)."""
    def tx(steps):
        out, mp = [], []
        for st in steps:
            if "apply_preview" in st:
                return None, None
            if "delete" in st:
                out.append({"pre_remove_for": st["delete"], "name": "pre-" + st["op"]})
            mp.append(len(out))
            out.append(st)
        return out, mp
    new = json.loads(json.dumps(sc))
    steps, mp = tx(sc["steps"])
    if steps is None:
        return None, "apply_preview: transform undefined"
    new["steps"] = steps
    for rd in new.get("replicas", []):
        rs, _ = tx(rd["steps"])
        if rs is None:
            return None, "apply_preview in replica"
        rd["steps"] = rs
    return new, mp


def walk_scope(s, root):
    if s.created(root) and not s.tombstoned(root):
        return {"state": "active", "root": root, "auto_rerooted": False, "options": []}
    return {"state": "root-deleted", "root": root, "auto_rerooted": False,
            "options": ["explicit-reroot", "global-scope", "close-walk"],
            "note": "scope requires an explicit decision; survivors keep their state"}


def evaluate(run, tamper=None):
    out = []
    for a in run.sc["assertions"]:
        chk = dict(a["check"])
        tampered = False
        if tamper and tamper.get("assertion") == a["id"]:
            chk["expect"], tampered = tamper["expect"], True
        try:
            ok, obs = run.check(chk)
            outcome = "pass" if ok else "fail"
        except Exception as ex:  # noqa: BLE001
            ok, obs, outcome = False, {"error": repr(ex)}, "inconclusive"
        out.append({"scenario": run.sc["id"], "family": run.sc["family"], "assertion": a["id"], "obligation": a["obligation"],
                    "binding": a["binding"], "candidate": run.polname, "layer": "model", "outcome": outcome,
                    "expected": chk.get("expect", chk.get("expect_max", chk.get("allowed", True))), "observed": obs,
                    **({"tampered": True} if tampered else {})})
    return out


def costs(run):
    rs = run.responses
    dels = [r for r in rs if r.get("op") and "node" in r and r.get("candidate") and r.get("outcome") in ("applied", "partial")]
    s = run.final.state
    rd = M.Readiness(run.pol, s)
    rd.report(run.nodes)
    return {"delete_records": [r.get("records", 0) for r in dels],
            "namespaces_written": [r.get("namespaces_written", []) for r in dels],
            "readiness_edges_examined": rd.examined,
            "journal_records_total": len(s.records)}


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--bundle", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--only", default="")
    a = ap.parse_args()
    t0 = time.time()
    b = Path(a.bundle)
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    doc = json.loads((b / "capture/scenarios.json").read_text())
    cov = json.loads((b / "capture/coverage.json").read_text())
    budget = cov["budgets"]
    only = set(filter(None, a.only.split(",")))
    scen = [s for s in doc["scenarios"] if not only or s["id"] in only]
    frozen = {"scenarios_sha256": sha(b / "capture/scenarios.json"), "contracts_sha256": sha(b / "capture/contracts.md"),
              "coverage_freeze": cov["freeze"]["coverage_body_sha256"],
              "scenario_hashes": {s["id"]: cov["freeze"]["scenario_hashes"][s["id"]] for s in scen}}
    srcs = {p.name: sha(p) for p in sorted((b / "probes/model").glob("*.py"))}
    total_sched = 0
    per = {"C": {"results": [], "runs": []}, "L": {"results": [], "runs": []}}
    previews, survivors, merges = [], [], []
    for sc in scen:
        app = doc["apps"][sc["app"]]
        for cand in ("C", "L"):
            r = Run(sc, app, cand, budget)
            r.execute()
            res = evaluate(r)
            per[cand]["results"] += res
            int02 = sum(1 for _i, bb, aa in r.transitions for e in releases(r.pol, bb, aa, r.nodes) if e.get("interpretation") == "INT-02")
            run_rec = {"scenario": sc["id"], "family": sc["family"], "candidate": cand, "responses": r.responses,
                       "int02_releases_all_transitions": int02,
                       "schedules": r.schedule_info, "costs": costs(r), "final_digest": r.final.state.digest()}
            per[cand]["runs"].append(run_rec)
            if r.schedule_info:
                total_sched += r.schedule_info["schedules"]
            if r.schedule_info or sc["family"] in MERGE_FAMILIES or sc["id"] in MERGE_EXTRA:
                fs = r.final.state
                rb = M.rebuild(fs.records, r.presence)
                hist = {}
                for lab, x in sorted(r.final.state.edges.items()):
                    hist[lab] = {"birth": x["birth"], "from": x["from"], "to": x["to"], "type": x["type"],
                                 "stored_live": r.final.state.stored_live(lab), "effective": r.pol.effective(r.final.state, lab),
                                 "removal_causes": sorted(x["removals"]), "restored_causes": sorted(x["restores"]),
                                 "payload": {k: v[1] for k, v in x["payload"].items()}}
                merges.append({"scenario": sc["id"], "family": sc["family"], "candidate": cand,
                               "mode": "replicas" if r.schedule_info else "sequential", "schedules": r.schedule_info,
                               "edge_history": hist, "dangling": dangling_report(r.pol, fs),
                               "final_digest": fs.digest(), "cold_rebuild_equal": rb.digest() == fs.digest(),
                               "replay_effects": fs.effects + rb.effects, "replay_resolver_calls": fs.resolver.calls + rb.resolver.calls,
                               "record_ownership": ownership(fs), "as_of": as_of(r.pol, fs, r.nodes),
                               "responses": r.responses,
                               "assertions": [{k: x[k] for k in ("assertion", "obligation", "outcome")} for x in res]})
            if r.previews:
                previews.append({"scenario": sc["id"], "candidate": cand, "kind": "frozen-scenario", "previews": r.previews,
                                 "responses": r.responses,
                                 "assertions": [{k: x[k] for k in ("assertion", "obligation", "outcome")} for x in res]})
            if sc["family"] == "F14":
                fs = r.final.state
                rr = M.Readiness(r.pol, fs).report(r.nodes)
                done = set(app["done"])
                survivors.append({"scenario": sc["id"], "candidate": cand, "app": sc["app"], "responses": r.responses,
                                  "walks": {w: walk_scope(fs, root) for w, root in r.walks.items()},
                                  "final_status": {n: fs.status(n) for n in r.nodes},
                                  "frontier_after": sorted(n for n, v in rr.items() if v["ready"]),
                                  "blocked_after": {n: [b[0] for b in v["blockers"]] for n, v in sorted(rr.items()) if v["blockers"]},
                                  "components_after": M.components(r.pol, fs, r.nodes),
                                  "completed_by_policy": sorted(n for n in r.nodes if fs.status(n) in done and r.setup_state.status(n) not in done),
                                  "canceled_by_policy": sorted(n for n in r.nodes if fs.status(n) == app.get("cancel_status") and app.get("cancel_status")),
                                  "assertions": [{k: x[k] for k in ("assertion", "obligation", "outcome")} for x in res]})
            if total_sched > budget["max_total_schedules"]:
                print("INCONCLUSIVE: schedule budget exceeded", file=sys.stderr)
                return 3
    # preview-vs-apply consistency on frozen setups (read-only preview, then the real deletion)
    consistency = []
    for sid in PREVIEW_EXAMPLES:
        sc = next((s for s in scen if s["id"] == sid), None)
        if sc is None:
            continue
        node = next(st["delete"] for st in sc["steps"] if "delete" in st)
        for cand in ("C", "L"):
            r = Run(sc, doc["apps"][sc["app"]], cand, budget)
            r.setup()
            rep = r.replica("r1")
            p1, p2 = rep.preview(node), rep.preview(node)
            before = M.Readiness(r.pol, rep.state).report(r.nodes)
            resp, _ = rep.delete(node, "del1", mode="strict")
            after = M.Readiness(r.pol, rep.state).report(r.nodes)
            actual_new = sorted(n for n, v in after.items() if v["ready"] and not before.get(n, {}).get("ready"))
            actual_front = sorted(n for n, v in after.items() if v["ready"])
            consistency.append({"scenario": sid, "candidate": cand, "node": node, "preview": p1,
                                "deterministic": M.canon(p1) == M.canon(p2), "apply_outcome": resp["outcome"],
                                "predicted_newly_ready": p1["newly_ready"], "actual_newly_ready": actual_new,
                                "predicted_frontier": p1["frontier_after"], "actual_frontier": actual_front,
                                "consistent": (resp["outcome"] != "applied") or (p1["newly_ready"] == actual_new and p1["frontier_after"] == actual_front)})
    # SUPPLEMENTAL (review R4): C0 on altered setups. Never frozen coverage.
    supplemental = []
    for sc in scen:
        tsc, mp = transform_c0(sc)
        if tsc is None:
            for a2 in sc["assertions"]:
                supplemental.append({"scenario": sc["id"], "family": sc["family"], "assertion": a2["id"], "obligation": a2["obligation"],
                                     "binding": a2["binding"], "candidate": "C0", "variant": "C0", "layer": "model", "outcome": "not-run",
                                     "observed": {"reason": mp}, "supplemental": True, "counts_toward_frozen": False,
                                     "setup_transform": C0_TRANSFORM})
            continue
        r = Run(tsc, doc["apps"][sc["app"]], "C0", budget)
        r.step_map = mp
        r.execute()
        for x in evaluate(r):
            supplemental.append(dict(x, variant="C0", supplemental=True, counts_toward_frozen=False,
                                     setup_transform=C0_TRANSFORM))
    # controls
    controls = []
    for ctl in doc["controls"]:
        sc = next((s for s in doc["scenarios"] if s["id"] == ctl["scenario"]), None)
        if sc is None or (only and sc["id"] not in only):
            continue
        r = Run(sc, doc["apps"][sc["app"]], ctl["candidate"], budget)
        r.execute()
        res = evaluate(r, ctl.get("tamper"))
        failed = {x["assertion"] for x in res if x["outcome"] == "fail"}
        controls.append({"id": ctl["id"], "scenario": sc["id"], "candidate": ctl["candidate"], "layer": "control",
                         "what": ctl["what"], "must_fail": ctl["must_fail"], "failed": sorted(failed),
                         "detected": set(ctl["must_fail"]) <= failed})
    elapsed = round(time.time() - t0, 2)
    run_info = {"status": "complete", "scenarios": len(scen), "schedules": total_sched, "elapsed_s": elapsed,
                "budget": budget, "partial": bool(only)}
    common = {"schema": "plan009-evidence/1", "layer": "model", "frozen": frozen, "model_sources": srcs, "run": run_info,
              "supplemental": []}
    contract_c = {
        "name": "C - explicit incident-edge tombstones",
        "operation": "delete(node, op-name, mode=strict|partial): per phase, one edge_remove record per live incident BLOCKING edge (cause=op-name, birth identity), then the node tombstone in its home namespace; lineage/association edges retained live and followable",
        "atomicity_boundary": "one namespace per phase (single journal append); phase 1 = node's home namespace (owned removals + tombstone), later phases = each foreign owner namespace; NOT atomic across namespaces; the edge manifest is recorded in the tombstone record; retry re-derives remaining phases from the journal, re-checks write authority per phase at mutation time and reports unauthorized work as unresolved (partial); a replica that only replayed the records can resume",
        "authority": "write authority over the home namespace and every owner namespace of a removed edge, checked at apply in store scope; strict refuses before writing; partial applies authorized phases and reports unresolved effects without identities",
        "readiness": "a tombstoned prerequisite is never satisfied; an edge still pointing at one keeps blocking and is reported as dangling",
        "restore": "cause-scoped: node_restore plus edge_restore only for edges whose active removal cause is this op; independently removed edges stay removed; edges to another deleted endpoint are not restored",
        "unsupported_in_shipped": ["operation-named/cause-bearing edge removal (EdgeRemove{id} has the birth-derived id but no cause)", "deletion op", "restore", "edge payload update", "multi-namespace apply"],
        "dangling_repair": "repair_dangling(edge, name): named removal of a stored-live edge with a tombstoned endpoint, allowed even when the owner node is tombstoned; requires write authority over the owner namespace (supplemental PR1-3a/3b)",
    }
    contract_l = {
        "name": "L - endpoint-derived effective liveness",
        "operation": "delete(node): one tombstone record in the home namespace; no edge records",
        "effective_edge": "stored-live AND neither endpoint tombstoned",
        "atomicity_boundary": "single record in one namespace (trivially atomic)",
        "authority": "write authority over the home namespace only; foreign-namespace readiness changes without a write there",
        "restore": "node_restore flips the tombstone register; every stored-live incident edge becomes effective again (including late edges added while deleted); independently removed edges stay removed",
        "journal_explanation": "a release is explained by the endpoint tombstone record, not by any edge record",
        "unsupported_in_shipped": ["restore", "edge payload update"],
    }
    c_doc = dict(common, candidate="C", contract=contract_c, results=per["C"]["results"], runs=per["C"]["runs"], controls=controls)
    c_doc["supplemental"] = supplemental
    c_doc["supplemental_contract"] = {
        "name": "C0 - explicit removals first; deletion refuses while live blocking incident edges remain",
        "why": "AD-8-strict packaging that does not rely on INT-01 (independent review R4)",
        "setup_transform": C0_TRANSFORM,
        "counts_toward_frozen": False,
        "restore": "node only; standalone removals are independent and are never restored by a node restore",
        "partial_mode": "none: deletion refuses while any required removal is unauthorized",
    }
    l_doc = dict(common, candidate="L", contract=contract_l, results=per["L"]["results"], runs=per["L"]["runs"])
    ad8 = [x for x in per["L"]["results"] if x["obligation"] == "OB-02"]
    l_doc["ad8_compatibility"] = {
        "obligation": "OB-02 (AD-8)", "evaluated": len(ad8),
        "failed": sorted({x["scenario"] for x in ad8 if x["outcome"] == "fail"}),
        "classification": "incompatible" if any(x["outcome"] == "fail" for x in ad8) else "compatible",
        "amendment_needed": "AD-8a (UNACCEPTED, proposed only): 'a node tombstone counts as an explicit, named, journaled removal of every incident edge for readiness purposes'. Without operator acceptance of such an amendment, L cannot be adopted; these failures stand.",
    }
    (out / "cascade.json").write_text(json.dumps(c_doc, indent=1) + "\n")
    (out / "liveness.json").write_text(json.dumps(l_doc, indent=1) + "\n")
    (out / "preview.json").write_text(json.dumps(dict(common, file="preview", scenario_previews=previews, consistency=consistency), indent=1) + "\n")
    comparison = []
    meta = {"retain-all": ("S-F14-02", "none", "never: default outcome of any deletion"),
            "cancel-component": ("S-F14-03", "operator", "only on explicit operator selection of a component"),
            "app-cascade": ("S-F14-06", "app declaration + operator", "only where the app declares a cascade rule (S-F14-04: undeclared -> refused)"),
            "replace-sync": ("S-F14-05", "operator (explicit node and order)", "only with an explicit synchronization node and order; never inferred")}
    for pol, (sid, who, when) in meta.items():
        for cand in ("C", "L"):
            run = next((x for x in survivors if x["scenario"] == sid and x["candidate"] == cand), None)
            if run is None:
                continue
            steps = [x for x in run["responses"] if x.get("policy") == pol]
            comparison.append({"policy": pol, "candidate": cand, "scenario": sid, "authorized_by": who, "runs_when": when,
                               "automatic": False,
                               "unauthorized_or_underspecified_outcome": steps[0]["outcome"] if len(steps) > 1 else None,
                               "authorized_outcome": steps[-1]["outcome"] if steps else None,
                               "status_changes": steps[-1].get("status_changes") if steps else None,
                               "completed_by_policy": run["completed_by_policy"], "canceled_by_policy": run["canceled_by_policy"],
                               "frontier_after": run["frontier_after"], "blocked_after": run["blocked_after"],
                               "components_after": run["components_after"]})
    (out / "survivors.json").write_text(json.dumps(dict(common, file="survivors", runs=survivors, comparison=comparison), indent=1) + "\n")
    sched = {}
    for m in merges:
        if m["schedules"]:
            d = sched.setdefault(m["candidate"], {"scenarios": 0, "schedules": 0, "enumerated": 0, "sampled": 0, "converged": 0})
            d["scenarios"] += 1
            d["schedules"] += m["schedules"]["schedules"]
            d[m["schedules"]["mode"]] += 1
            d["converged"] += int(m["schedules"]["converged"])
    mcov = {
        "schedule_basis": "two concurrent writer replicas (plus duplicate delivery) over a shared setup; every delivery order of non-setup records when <= 6, else 240 seeded orders (seed 9009); setup delivered first",
        "per_candidate": sched,
        "covered": ["late incoming edge (S-F11-01)", "late outgoing blocker-role edge (S-F11-02)",
                    "delete vs independent removal (S-F11-03)", "duplicate delivery + retry (S-F11-04)",
                    "interrupted multi-namespace delete + retry (S-F11-05, sequential)", "delete vs payload update (S-F11-06)",
                    "delete vs completion + cold rebuild (S-F11-07)", "restore vs independent removal (S-F12-02 sequential, S-F12-03 concurrent)",
                    "restore vs payload update (S-F12-04)", "restore vs late edge (S-F12-05)", "partial authority (S-F08-04)",
                    "inert ref through rebuild (S-F09-01)"],
        "not_covered": [
            "three or more concurrent writers",
            "concurrent deletion of both endpoints of one edge",
            "concurrent deletion of the same node by two replicas with different operation names",
            "restore racing a partially-applied (interrupted) cross-namespace deletion",
            "preview/apply racing a concurrent replica merge (only a local add between preview and apply is covered)",
            "late edges into a node deleted and then purged (#26; no purge exists)",
            "concurrent AppSpec change of which edge types block",
        ],
        "limits": "Bounded representative pairs, not a convergence proof. Sampled scenarios cover 240 of up to 5040 orders. As-of explanations follow merged (lamport, replica) order, not wall-clock; a replica's local as-of before merge can differ. Restore is a candidate (model) operation only; shipped pim has none.",
    }
    (out / "merge-history.json").write_text(json.dumps(dict(common, file="merge-history", runs=merges, coverage=mcov,
                                                            controls=[c for c in controls if c["id"] in ("NC-02", "NC-04")],
                                                            hybrid="none: no hybrid candidate was frozen or run"), indent=1) + "\n")
    bad_ctl = [c["id"] for c in controls if not c["detected"]]
    inconc = [x["assertion"] + "/" + x["candidate"] for k in per for x in per[k]["results"] if x["outcome"] == "inconclusive"]
    summ = {k: {o: sum(1 for x in per[k]["results"] if x["outcome"] == o) for o in ("pass", "fail", "inconclusive")} for k in per}
    print(json.dumps({"summary": summ, "controls_undetected": bad_ctl, "inconclusive": inconc[:20], "schedules": total_sched,
                      "elapsed_s": elapsed}))
    return 1 if bad_ctl or inconc else 0


if __name__ == "__main__":
    sys.exit(main())
