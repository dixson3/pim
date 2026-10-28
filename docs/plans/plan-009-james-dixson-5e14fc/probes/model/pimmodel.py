"""plan-009 bundle-local candidate model (layer: model). NOT pim production code.

A journal of immutable records folded into a projection, with two candidate deletion policies:

* **C** — explicit incident-edge tombstones. A named deletion operation writes, per incident
  *blocking* edge, an edge-removal record carrying the operation name (cause) and the edge's
  birth identity, then tombstones the node. Lineage/association edges are retained live (they
  never affect readiness) and stay followable. A tombstoned prerequisite is never "satisfied":
  an edge still pointing at one (a late edge, an unauthorized foreign edge) keeps blocking and is
  reported as *dangling* (dependency/blocker/children roles; a dangling parent-role edge propagates
  only the parent's own blockage, so it does not block once the deleted parent has none). Atomic boundary: one namespace per phase; foreign-owned edges are
  removed in later phases under the same operation name. Restore is cause-scoped.
* **L** — endpoint-derived effective liveness. Deletion writes only the node tombstone. An edge is
  effective iff it is stored-live and neither endpoint is tombstoned. Restore flips the node back.

Controls (negative) are deliberately wrong variants used only to prove the oracle detects
violations. Everything is deterministic; no randomness except a seeded schedule sampler.
"""
from __future__ import annotations

import copy
import hashlib
import itertools
import json
import random

DONE_CHECK_KINDS = ("status",)


def canon(o) -> str:
    return json.dumps(o, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def h(o) -> str:
    return hashlib.sha256(canon(o).encode()).hexdigest()


class Resolver:
    """Stub external-reference resolver. Replay/fold never calls it; any call is counted."""

    def __init__(self):
        self.calls = 0

    def resolve(self, ref):  # pragma: no cover - must never run
        self.calls += 1
        raise RuntimeError("resolver called during replay")


# ------------------------------------------------------------------------------------- state
class State:
    """Projection. fold() is commutative and idempotent for C/L (CRDT-style registers/sets)."""

    def __init__(self, presence="cause-set", resolver=None):
        self.presence = presence  # "cause-set" | "lww" (control) | "last-delivered" (control)
        self.seen: set[str] = set()
        self.nodes: dict[str, dict] = {}
        self.edges: dict[str, dict] = {}
        self.part: dict[str, tuple] = {}
        self.records: list[dict] = []  # delivery order (journal as received)
        self.effects = 0
        self.resolver = resolver or Resolver()

    # -- helpers
    def node(self, n):
        return self.nodes.setdefault(n, {"created": False, "kind": None, "ns": None,
                                         "status": None, "tomb": None, "refs": set()})

    def edge(self, e):
        return self.edges.setdefault(e, {"added": False, "from": None, "to": None, "type": None, "ns": None,
                                         "birth": None, "add_stamp": None, "payload": {},
                                         "removals": {}, "restores": {}, "reg": None, "last": None})

    @staticmethod
    def win(cur, stamp):
        return cur is None or tuple(stamp) > tuple(cur[0])

    def fold(self, r: dict):
        if r["id"] in self.seen:
            return
        self.seen.add(r["id"])
        self.records.append(r)
        k, st = r["kind"], r["stamp"]
        if k == "create":
            n = self.node(r["node"])
            n.update(created=True, kind=r["node_kind"], ns=r["ns"])
            if self.win(n["status"], st):
                n["status"] = (st, r["status"])
        elif k == "status":
            n = self.node(r["node"])
            if self.win(n["status"], st):
                n["status"] = (st, r["value"])
        elif k == "tombstone":
            n = self.node(r["node"])
            if self.win(n["tomb"], st):
                n["tomb"] = (st, True)
        elif k == "node_restore":
            n = self.node(r["node"])
            if self.win(n["tomb"], st):
                n["tomb"] = (st, False)
        elif k == "edge_add":
            e = self.edge(r["edge"])
            e.update(added=True, birth=r["birth"], ns=r["ns"], add_stamp=st,
                     **{"from": r["from"], "to": r["to"], "type": r["type"]})
            for key, val in r["payload"].items():
                cur = e["payload"].get(key)
                if cur is None or tuple(st) > tuple(cur[0]):
                    e["payload"][key] = (st, val)
            self._presence(e, st, True)
        elif k == "edge_remove":
            e = self.edge(r["edge"])
            prev = e["removals"].get(r["cause"])
            if prev is None or tuple(st) < tuple(prev):
                e["removals"][r["cause"]] = st
            self._presence(e, st, False)
        elif k == "edge_restore":
            e = self.edge(r["edge"])
            prev = e["restores"].get(r["cause"])
            if prev is None or tuple(st) < tuple(prev):
                e["restores"][r["cause"]] = st
            self._presence(e, st, True)
        elif k == "edge_payload":
            e = self.edge(r["edge"])
            cur = e["payload"].get(r["key"])
            if cur is None or tuple(st) > tuple(cur[0]):
                e["payload"][r["key"]] = (st, r["value"])
        elif k == "participation":
            cur = self.part.get(r["obj"])
            if cur is None or tuple(st) > tuple(cur[0]):
                self.part[r["obj"]] = (st, r["value"])
        elif k == "ref_add":
            self.node(r["node"])["refs"].add(r["value"])  # inert string; never resolved
        elif k == "marker":
            pass
        else:
            raise ValueError(k)

    def _presence(self, e, st, val):
        if self.presence == "lww":
            if e["reg"] is None or tuple(st) > tuple(e["reg"][0]):
                e["reg"] = (st, val)
        elif self.presence == "last-delivered":
            e["last"] = val

    # -- queries
    def created(self, n):
        return n in self.nodes and self.nodes[n]["created"]

    def tombstoned(self, n):
        x = self.nodes.get(n)
        return bool(x and x["tomb"] and x["tomb"][1])

    def live(self, n):
        return self.created(n) and not self.tombstoned(n)

    def status(self, n):
        x = self.nodes.get(n)
        return x["status"][1] if x and x["status"] else None

    def stored_live(self, e):
        x = self.edges.get(e)
        if not x or not x["added"]:
            return False
        if self.presence == "lww":
            return bool(x["reg"] and x["reg"][1])
        if self.presence == "last-delivered":
            return bool(x["last"])
        return all(c in x["restores"] for c in x["removals"])

    def active_causes(self, e):
        x = self.edges[e]
        return sorted(c for c in x["removals"] if c not in x["restores"])

    def digest(self):
        nodes = {n: {"created": v["created"], "kind": v["kind"], "ns": v["ns"], "status": self.status(n),
                     "tomb": self.tombstoned(n), "refs": sorted(v["refs"])} for n, v in self.nodes.items()}
        edges = {e: {"live": self.stored_live(e), "from": v["from"], "to": v["to"], "type": v["type"],
                     "payload": {k: p[1] for k, p in v["payload"].items()},
                     "causes": sorted(v["removals"]), "restores": sorted(v["restores"])} for e, v in self.edges.items()}
        part = {o: v[1] for o, v in self.part.items()}
        return h({"nodes": nodes, "edges": edges, "part": part})

    def clone(self):
        c = State(self.presence, self.resolver)
        c.seen, c.nodes, c.edges = set(self.seen), copy.deepcopy(self.nodes), copy.deepcopy(self.edges)
        c.part, c.records = dict(self.part), list(self.records)
        return c


def rebuild(records, presence="cause-set"):
    s = State(presence)
    for r in sorted(records, key=lambda r: (tuple(r["stamp"]), r["id"])):
        s.fold(r)
    return s


# ------------------------------------------------------------------------------------- policy
class Policy:
    """Candidate semantics: effective edges, satisfaction, deletion/restore writers."""

    name = "?"
    tombstone_satisfies = False
    derived_liveness = False  # True when edges die implicitly with a tombstoned endpoint (L)
    lookup_cost = 1  # record lookups per edge-effectiveness test (PM-04 read-cost proxy)

    def __init__(self, app: dict):
        self.app = app
        self.roles = app["roles"]

    def effective(self, s: State, e: str) -> bool:
        # A missing endpoint is not "absent constraint": the edge still counts and the missing
        # prerequisite is unsatisfied (shipped: conservative, like unresolved external deps).
        return s.stored_live(e)

    def satisfied(self, s: State, n: str) -> bool:
        if not s.created(n):
            return False
        if s.tombstoned(n):
            return self.tombstone_satisfies
        return s.status(n) in self.app["done"]

    def dangling(self, s: State) -> list:
        """Candidate query (proposed API): survivors held by an EFFECTIVE blocking edge whose other
        endpoint is tombstoned. Scans stored edges directly; independent of Readiness."""
        out = set()
        for e, x in s.edges.items():
            if not (x["added"] and self.effective(s, e)):
                continue
            role = self.roles.get(x["type"])
            f, t = x["from"], x["to"]
            # review C3: a dangling PARENT-role edge does not block (only the parent's own blockage
            # propagates), so it is not reported as dangling.
            if role == "dependency" and s.live(f) and s.tombstoned(t):
                out.add(f)
            elif role == "blocker" and s.live(t) and s.tombstoned(f):
                out.add(t)
            elif role == "parent" and s.tombstoned(f) and not s.tombstoned(t):
                for w, y in s.edges.items():
                    if y["added"] and self.effective(s, w) and self.roles.get(y["type"]) == "children" and y["to"] == t and s.live(y["from"]):
                        out.add(y["from"])
        return sorted(out)


class C(Policy):
    name = "C"


class C0(Policy):
    """SUPPLEMENTAL variant (review R4), never frozen coverage: deletion REFUSES while any live
    blocking incident edge remains; the caller first removes those edges as separate, standalone,
    explicit named removals (no reliance on INT-01), then tombstones. No partial mode."""
    name = "C0"


class L(Policy):
    name = "L"
    derived_liveness = True
    lookup_cost = 3  # edge presence + both endpoint tombstone registers

    def effective(self, s, e):
        x = s.edges[e]
        return super().effective(s, e) and not s.tombstoned(x["from"]) and not s.tombstoned(x["to"])


class CtlTombSat(Policy):
    name = "ctl-tombstone-satisfies"
    tombstone_satisfies = True


class CtlDeleteCompletes(C):
    name = "ctl-delete-completes"


class CtlLwwRestore(C):
    name = "ctl-lww-restore"


class CtlOrderDependent(C):
    name = "ctl-order-dependent"


class CtlLeakyRefusal(C):
    name = "ctl-leaky-refusal"


POLICIES = {p.name: p for p in [C, C0, L, CtlTombSat, CtlDeleteCompletes, CtlLwwRestore, CtlOrderDependent, CtlLeakyRefusal]}
PRESENCE = {"ctl-lww-restore": "lww", "ctl-order-dependent": "last-delivered"}


# ------------------------------------------------------------------------------------- readiness
class Readiness:
    def __init__(self, pol: Policy, s: State):
        self.p, self.s = pol, s
        self.examined = 0
        self.out: dict[str, list] = {}
        self.inn: dict[str, list] = {}
        for e, x in s.edges.items():
            if x["added"]:
                self.out.setdefault(x["from"], []).append(e)
                self.inn.setdefault(x["to"], []).append(e)
        self.memo: dict[str, list] = {}
        self.visiting: set[str] = set()

    def eff(self, e):
        self.examined += self.p.lookup_cost
        return self.p.effective(self.s, e)

    def blockers(self, n):
        if n in self.memo:
            return self.memo[n]
        if n in self.visiting:
            return []
        self.visiting.add(n)
        out, parents = set(), []
        s, p, roles = self.s, self.p, self.p.roles
        for e in sorted(self.out.get(n, [])):
            if not self.eff(e):
                continue
            x = s.edges[e]
            role = roles.get(x["type"])
            if role == "dependency" and not p.satisfied(s, x["to"]):
                out.add((x["to"], e, "dependency"))
            elif role == "children":
                for c in sorted(self.inn.get(x["to"], [])):
                    if self.eff(c) and roles.get(s.edges[c]["type"]) == "parent" and not p.satisfied(s, s.edges[c]["from"]):
                        out.add((s.edges[c]["from"], e, "children"))
            elif role == "parent":
                parents.append((x["to"], e))
        for e in sorted(self.inn.get(n, [])):
            if not self.eff(e):
                continue
            x = s.edges[e]
            if roles.get(x["type"]) == "blocker" and not p.satisfied(s, x["from"]):
                out.add((x["from"], e, "blocker"))
        for par, e in parents:
            if p.satisfied(s, par):
                continue
            if self.blockers(par):
                out.add((par, e, "parent"))
        self.visiting.discard(n)
        res = sorted(out)
        self.memo[n] = res
        return res

    def report(self, nodes=None):
        app = self.p.app
        rep = {}
        for n in sorted(nodes if nodes is not None else self.s.nodes):
            if not self.s.live(n):
                continue
            b = self.blockers(n)
            st = self.s.status(n)
            ready = not b and st in app["actionable"] and self.s.nodes[n]["kind"] not in app["exclude_kinds"]
            rep[n] = {"ready": ready, "blockers": b, "status": st}
        return rep


def components(pol: Policy, s: State, nodes=None):
    live = sorted(n for n in (nodes if nodes is not None else s.nodes) if s.live(n))
    parent = {n: n for n in live}

    def f(a):
        while parent[a] != a:
            parent[a] = parent[parent[a]]
            a = parent[a]
        return a
    for e, x in s.edges.items():
        if x["added"] and pol.effective(s, e) and x["from"] in parent and x["to"] in parent and x["from"] != x["to"]:
            parent[f(x["from"])] = f(x["to"])
    groups = {}
    for n in live:
        groups.setdefault(f(n), []).append(n)
    return sorted(sorted(g) for g in groups.values())


def waits_closure(pol: Policy, s: State, nodes=None):
    """u waits on v (transitively) via dependency/blocker/children roles and parent inheritance."""
    live = [n for n in (nodes if nodes is not None else s.nodes) if s.live(n)]
    direct = {n: set() for n in live}
    inherit = {n: set() for n in live}
    for e, x in s.edges.items():
        if not (x["added"] and pol.effective(s, e)):
            continue
        role = pol.roles.get(x["type"])
        f, t = x["from"], x["to"]
        if f not in direct or t not in direct:
            continue
        if role == "dependency":
            direct[f].add(t)
        elif role == "blocker":
            direct[t].add(f)
        elif role == "parent":
            inherit[f].add(t)
        elif role == "children":
            for c, y in s.edges.items():
                if y["added"] and pol.effective(s, c) and y["to"] == t and pol.roles.get(y["type"]) == "parent" and y["from"] in direct:
                    direct[f].add(y["from"])
    closure = {}
    for n in live:
        seen, stack = set(), [n]
        while stack:
            cur = stack.pop()
            nxt = set(direct.get(cur, set()))
            for par in inherit.get(cur, set()):
                nxt |= direct.get(par, set()) | {q for q in inherit.get(par, set())}
            for m in nxt:
                if m not in seen:
                    seen.add(m)
                    stack.append(m)
        seen.discard(n)
        closure[n] = seen
    return closure


# ------------------------------------------------------------------------------------- replica
class Replica:
    def __init__(self, rid, app, pol: Policy, actor, presence="cause-set", lamport=0):
        self.rid, self.app, self.pol, self.actor = rid, app, pol, dict(actor)
        self.state = State(presence)
        self.lamport = lamport
        self.labels: dict[str, str] = {}  # edge label -> birth id
        self.explicit_status: set[str] = set()
        self.walks: dict[str, str] = {}
        self.authority_epoch = 0
        self.issued: dict[str, str] = {}  # preview token -> canonical issued preview

    def emit(self, rec):
        self.lamport += 1
        rec = dict(rec)
        rec["stamp"] = [self.lamport, self.rid]
        rec["actor"] = self.actor["id"]
        rec["id"] = h({k: v for k, v in rec.items() if k != "id"})
        self.state.fold(rec)
        return rec

    def observe(self, recs):
        for r in recs:
            self.lamport = max(self.lamport, r["stamp"][0])
            self.state.fold(r)
            if r["kind"] == "edge_add":
                self.labels[r["edge"]] = r["birth"]

    # visibility / authority
    def can_read(self, ns):
        return ns in self.actor["read"]

    def can_write(self, ns):
        return ns in self.actor["write"]

    def redact(self, ids):
        out = []
        for i in ids:
            ns = self.state.nodes[i]["ns"] if i in self.state.nodes else (self.state.edges[i]["ns"] if i in self.state.edges else None)
            if ns is None or self.can_read(ns):
                out.append(i)
        return sorted(out)

    # ---- generic writers (setup and steps)
    def create(self, node, kind, ns, status=None):
        return [self.emit({"kind": "create", "node": node, "node_kind": kind, "ns": ns,
                           "status": status or self.app["default_status"]})]

    def add_edge(self, label, frm, to, ty, payload, merged=False):
        s = self.state
        if not merged:
            for n in (frm, to):
                if not s.live(n):
                    return "refused", []
            if self.pol.roles.get(ty) and self._would_cycle(frm, to):
                return "refused", []
        ns = s.nodes[frm]["ns"]
        birth = h({"add": [frm, to, ty, payload, ns, self.lamport + 1, self.rid]})
        self.labels[label] = birth
        return "applied", [self.emit({"kind": "edge_add", "edge": label, "birth": birth, "from": frm, "to": to,
                                      "type": ty, "payload": dict(payload), "ns": ns})]

    def _would_cycle(self, frm, to):
        if frm == to:
            return True
        s, stack, seen = self.state, [to], set()
        while stack:
            cur = stack.pop()
            if cur == frm:
                return True
            if cur in seen:
                continue
            seen.add(cur)
            for e, x in s.edges.items():
                if x["added"] and s.stored_live(e) and x["from"] == cur and self.pol.roles.get(x["type"]):
                    stack.append(x["to"])
        return False

    def remove_edge(self, label, name):
        s = self.state
        x = s.edges.get(label)
        if not x or not s.stored_live(label) or not s.live(x["from"]):
            return "refused", []
        if not self.can_write(x["ns"]):
            return "refused", []
        return "applied", [self.emit({"kind": "edge_remove", "edge": label, "birth": x["birth"], "cause": name,
                                      "reason": "explicit", "ns": x["ns"]})]

    def repair_dangling(self, label, name):
        """PR-1 finding 3: narrowly scoped explicit named removal of a DANGLING edge (stored-live, an
        endpoint tombstoned), allowed even when the owning `from` node is the tombstoned one. Needs
        write authority over the edge's owner namespace. No other mutation of a tombstoned node."""
        s = self.state
        x = s.edges.get(label)
        if not x or not s.stored_live(label) or not (s.tombstoned(x["from"]) or s.tombstoned(x["to"])):
            return "refused", []
        if not self.pol.roles.get(x["type"]):   # review N3: blocking roles only; lineage stays retained
            return "refused", []
        if not self.can_write(x["ns"]):
            return "refused", []
        return "applied", [self.emit({"kind": "edge_remove", "edge": label, "birth": x["birth"], "cause": name,
                                      "reason": "dangling-repair", "ns": x["ns"]})]

    def update_edge(self, label, key, value):
        s = self.state
        x = s.edges.get(label)
        if not x or not x["added"] or not s.live(x["from"]) or not self.can_write(x["ns"]):
            return "refused", []
        return "applied", [self.emit({"kind": "edge_payload", "edge": label, "birth": x["birth"], "key": key,
                                      "value": value, "ns": x["ns"]})]

    def set_status(self, node, value):
        if not self.state.live(node):
            return "refused", []
        self.explicit_status.add(node)
        return "applied", [self.emit({"kind": "status", "node": node, "value": value, "ns": self.state.nodes[node]["ns"],
                                      "op": "explicit"})]

    def participation(self, obj, value):
        return "applied", [self.emit({"kind": "participation", "obj": obj, "value": value})]

    def ref(self, node, value):
        return "applied", [self.emit({"kind": "ref_add", "node": node, "value": value, "ns": self.state.nodes[node]["ns"]})]

    # ---- candidate deletion
    def incident(self, node):
        s = self.state
        return sorted(e for e, x in s.edges.items() if x["added"] and s.stored_live(e) and node in (x["from"], x["to"]))

    def delete(self, node, op, mode="strict", interrupt_after_phase=None):
        s, pol = self.state, self.pol
        resp = {"op": op, "node": node, "candidate": pol.name}
        if not s.live(node):
            resp.update(outcome="refused", reason="node absent or already deleted")
            return resp, []
        home = s.nodes[node]["ns"]
        if not self.can_write(home):
            resp.update(outcome="refused", reason="no write authority over the node's namespace")
            return resp, []
        if self.find_op(op)[0] is not None:   # review C2: operation names are unique per store
            resp.update(outcome="refused", reason="operation name already used")
            return resp, []
        inc = self.incident(node)
        if isinstance(pol, C0):
            live_blocking = [e for e in inc if pol.roles.get(s.edges[e]["type"])]
            if live_blocking:
                resp.update(outcome="refused", reason="remove live blocking incident edges first (explicit named removals)")
                return resp, []
            recs = [self.emit({"kind": "tombstone", "node": node, "op": op, "ns": home})]
            resp.update(outcome="applied", affected_edges=[], retained_lineage_edges=self.redact(inc),
                        removed_edges=[], namespaces_written=[home], records=len(recs))
            return resp, recs
        if isinstance(pol, L) or isinstance(pol, CtlTombSat):
            recs = [self.emit({"kind": "tombstone", "node": node, "op": op, "ns": home})]
            vis = self.redact(inc)
            resp.update(outcome="applied", affected_edges=vis, removed_edges=[], namespaces_written=[home],
                        records=len(recs), cross_namespace_effects=any(s.edges[e]["ns"] != home for e in inc))
            return resp, recs
        # --- C family: explicit named removals of blocking incident edges
        blocking = [e for e in inc if pol.roles.get(s.edges[e]["type"])]
        lineage = [e for e in inc if e not in blocking]
        owners = sorted({s.edges[e]["ns"] for e in blocking})
        unauthorized = [n for n in owners if not self.can_write(n)]
        if unauthorized and mode == "strict":
            reason = "incident edges owned by namespaces outside your write authority"
            resp.update(outcome="refused", reason=reason)
            if isinstance(pol, CtlLeakyRefusal):
                resp["detail"] = [e for e in blocking if s.edges[e]["ns"] in unauthorized] + \
                                 sorted({s.edges[e]["from"] for e in blocking if s.edges[e]["ns"] in unauthorized})
            return resp, []
        if interrupt_after_phase == 0:   # review N5: nothing written -> not started, not 'partial'
            resp.update(outcome="not-started", records=0, reason="interrupted before the first phase; nothing journaled")
            return resp, []
        recs, prog = self._run_phases(op, node, interrupt_after_phase)
        resp.update(outcome=prog["outcome"], affected_edges=self.redact(blocking), retained_lineage_edges=self.redact(lineage),
                    removed_edges=self.redact([r["edge"] for r in recs if r["kind"] == "edge_remove"]),
                    namespaces_written=prog["written"], records=len(recs),
                    pending_phases=prog["pending"], unauthorized_effects=prog["unresolved"])
        return resp, recs

    # PR-1 finding 1: phases are DERIVED FROM THE JOURNAL STATE on every call (initial apply and every
    # retry), and authority is re-checked for EACH phase at mutation time. Unauthorized work is kept
    # distinct ("unresolved") from completed work; nothing depends on in-memory bookkeeping, so a
    # replica that only replayed the records can resume (restart recovery, modelled).
    def _manifest(self, op, node):
        """The operation's edge manifest: recorded in its tombstone record once written (so retry
        never sweeps late edges the operation did not enumerate); before that, the current live
        blocking incident edges."""
        for r in self.state.records:
            if r["kind"] == "tombstone" and r.get("op") == op and "manifest" in r:
                return list(r["manifest"])
        s = self.state
        return sorted(e for e, x in s.edges.items() if x["added"] and node in (x["from"], x["to"])
                      and self.pol.roles.get(x["type"]) and s.stored_live(e))

    def _remaining(self, op, node):
        s = self.state
        home = s.nodes[node]["ns"]
        live = [e for e in self._manifest(op, node) if s.stored_live(e)]
        owners = sorted({s.edges[e]["ns"] for e in live})
        phases = ([home] if (home in owners or not s.tombstoned(node)) else []) + [n for n in owners if n != home]
        return home, live, phases

    def _run_phases(self, op, node, interrupt_after_phase=None):
        s, recs = self.state, []
        manifest = self._manifest(op, node)
        home, live, phases = self._remaining(op, node)
        written, unresolved, pending, ran = [], [], 0, 0
        for ns in phases:
            if not self.can_write(ns):          # mutation-time authority, every phase, every call
                unresolved.append(ns)
                continue
            if interrupt_after_phase is not None and ran >= interrupt_after_phase:
                pending += 1
                continue
            for e in live:
                if s.edges[e]["ns"] == ns and s.stored_live(e):
                    recs.append(self.emit({"kind": "edge_remove", "edge": e, "birth": s.edges[e]["birth"], "cause": op,
                                           "reason": "endpoint-deleted", "ns": ns}))
            if ns == home and not s.tombstoned(node):
                recs.append(self.emit({"kind": "tombstone", "node": node, "op": op, "ns": home, "manifest": manifest}))
                if isinstance(self.pol, CtlDeleteCompletes):
                    recs.append(self.emit({"kind": "status", "node": node, "value": self.app["done"][0] if self.app["done"] else "closed",
                                           "ns": home, "op": op}))
            recs.append(self.emit({"kind": "marker", "op": op, "phase": ns, "ns": ns}))
            written.append(ns)
            ran += 1
        _, still, _ = self._remaining(op, node)
        complete = s.tombstoned(node) and not still
        return recs, {"outcome": "applied" if complete else "partial", "written": written,
                      "pending": pending, "unresolved": bool(unresolved), "complete": complete}

    def find_op(self, op):
        """Reconstruct a deletion operation from replayed records (its tombstone carries op + node).
        Returns (node, active). On the retrying replica's current view, only the operation whose
        tombstone is the node's CURRENT winning tombstone/restore record is active (review N1/N2).
        A locally observed restore or later deletion prevents the older operation resuming. This
        does not prevent retry concurrent with an unseen restore (documented limitation PR1-1j)."""
        node = next((r["node"] for r in self.state.records if r["kind"] == "tombstone" and r.get("op") == op), None)
        if node is None:
            return None, False
        regs = [r for r in self.state.records if r["kind"] in ("tombstone", "node_restore") and r.get("node") == node]
        win = max(regs, key=lambda r: (tuple(r["stamp"]), r["id"]))
        return node, (win["kind"] == "tombstone" and win.get("op") == op)

    def retry(self, op):
        node, active = self.find_op(op)
        if node is None:
            return {"op": op, "outcome": "refused", "reason": "unknown operation (no tombstone record for it)"}, []
        if not active:
            return {"op": op, "outcome": "refused", "reason": "operation superseded (node restored or deleted again)"}, []
        if isinstance(self.pol, (L, CtlTombSat, C0)):
            return {"op": op, "outcome": "applied", "records": 0, "noop": True}, []
        recs, prog = self._run_phases(op, node, None)
        return {"op": op, "outcome": prog["outcome"], "records": len(recs), "noop": not recs,
                "namespaces_written": prog["written"], "unresolved_effects": prog["unresolved"]}, recs

    def restore(self, node, op):
        s, pol = self.state, self.pol
        if not s.created(node) or not s.tombstoned(node):
            return {"op": op, "outcome": "refused", "reason": "node not deleted"}, []
        home = s.nodes[node]["ns"]
        if not self.can_write(home):
            return {"op": op, "outcome": "refused", "reason": "no write authority"}, []
        recs = [self.emit({"kind": "node_restore", "node": node, "op": op, "ns": home})]
        restored, skipped = [], []
        if isinstance(pol, CtlLwwRestore):
            for e, x in sorted(s.edges.items()):
                if x["added"] and node in (x["from"], x["to"]) and not s.stored_live(e):
                    recs.append(self.emit({"kind": "edge_restore", "edge": e, "birth": x["birth"], "cause": op, "ns": x["ns"]}))
                    restored.append(e)
        elif isinstance(pol, C):
            for e, x in sorted(s.edges.items()):
                if x["added"] and op in s.active_causes(e):
                    other = x["to"] if x["from"] == node else x["from"]
                    if s.tombstoned(other) or not self.can_write(x["ns"]):
                        skipped.append(e)
                        continue
                    recs.append(self.emit({"kind": "edge_restore", "edge": e, "birth": x["birth"], "cause": op, "ns": x["ns"]}))
                    restored.append(e)
        recs.append(self.emit({"kind": "marker", "op": op + ":restore", "phase": 1, "ns": home}))
        return {"op": op, "outcome": "applied", "restored_edges": self.redact(restored),
                "not_restored_edges": self.redact(skipped), "records": len(recs)}, recs

    # ---- preview
    def snapshot(self):
        s = self.state
        vis = sorted({x["ns"] for x in s.nodes.values() if x["ns"] and self.can_read(x["ns"])})
        heads = {}
        visible_records = []
        for r in s.records:
            ns = r.get("ns")
            if ns is not None and not self.can_read(ns):
                continue
            visible_records.append(r["id"])
            if ns:
                c, m = heads.get(ns, (0, [0, ""]))
                heads[ns] = (c + 1, max(m, r["stamp"]))
        return {"namespaces": vis, "heads": {k: [v[0], v[1]] for k, v in sorted(heads.items())},
                "digest": h(sorted(visible_records)), "bound_digest": self.snapshot_of(vis)}

    def authority(self):
        return {"actor": self.actor["id"], "write": sorted(self.actor["write"]), "read": sorted(self.actor["read"]),
                "epoch": h([sorted(self.actor["write"]), sorted(self.actor["read"]), self.authority_epoch])}

    def preview(self, node, mode="strict"):
        """Simulate the deletion on an actor-visible copy; report impact. Read-only apart from the
        replica-side token registry (PR-1 finding 4): apply accepts only an issued, unmodified preview."""
        vis_nodes = [n for n, x in self.state.nodes.items() if x["ns"] and self.can_read(x["ns"])]
        sim = Replica(self.rid + "~preview", self.app, self.pol, self.actor, self.state.presence, self.lamport)
        sim.labels = dict(self.labels)
        for r in self.state.records:
            ns = r.get("ns")
            if ns is None or self.can_read(ns):
                sim.state.fold(r)
        before_r = Readiness(self.pol, sim.state).report(vis_nodes)
        before_c = components(self.pol, sim.state, vis_nodes)
        before_w = waits_closure(self.pol, sim.state, vis_nodes)
        snap, auth = self.snapshot(), self.authority()
        resp, _ = sim.delete(node, "preview", mode=mode)
        after_r = Readiness(self.pol, sim.state).report(vis_nodes)
        after_w = waits_closure(self.pol, sim.state, vis_nodes)
        survivors = sorted(n for n in vis_nodes if sim.state.live(n))
        lost = sorted([u, v] for u in survivors for v in before_w.get(u, set())
                      if v in survivors and v not in after_w.get(u, set()))
        incident = sorted(e for e, x in sim.state.edges.items() if x["added"] and node in (x["from"], x["to"]))
        if self.pol.derived_liveness:
            affected = incident
        else:
            affected = sorted(set(resp.get("affected_edges", [])))
        excluded = sorted(n for n in vis_nodes if self.state.part.get(n, (None, None))[1] == "excluded"
                          and self.state.status(n) not in self.app["done"] and (n == node or any(
                              b[0] == n for v in before_r.values() for b in v["blockers"])))
        dangling = sorted(n for n, v in after_r.items() if v["blockers"] and all(sim.state.tombstoned(b[0]) for b in v["blockers"]))
        p = {
            "candidate": self.pol.name, "operation": {"kind": "delete", "node": node, "mode": mode},
            "snapshot": snap, "authority": auth,
            "unknown_namespaces": not self.actor.get("read_complete", False),
            "would_outcome": resp["outcome"],
            "affected_edges": affected,
            "edge_details": [{"edge": e, "birth": sim.state.edges[e]["birth"], "from": sim.state.edges[e]["from"],
                              "to": sim.state.edges[e]["to"], "type": sim.state.edges[e]["type"],
                              "direction": "self" if sim.state.edges[e]["from"] == sim.state.edges[e]["to"] else ("outgoing" if sim.state.edges[e]["from"] == node else "incoming"),
                              "owner_ns": sim.state.edges[e]["ns"],
                              "disposition": ("derived-dead" if self.pol.derived_liveness else ("remove" if e in affected else "retain-lineage")),
                              "write_authorized": self.can_write(sim.state.edges[e]["ns"])} for e in incident],
            "newly_ready": sorted(n for n in after_r if after_r[n]["ready"] and not before_r.get(n, {}).get("ready")),
            "newly_blocked": sorted(n for n in after_r if after_r[n]["blockers"] and not before_r.get(n, {}).get("blockers")),
            "still_blocked": [{"node": n, "blockers": [{"node": b[0], "edge": b[1], "role": b[2]} for b in after_r[n]["blockers"]]}
                              for n in sorted(after_r) if after_r[n]["blockers"]],
            "frontier_after": sorted(n for n in after_r if after_r[n]["ready"]),
            "components_before": before_c, "components_after": components(self.pol, sim.state, vis_nodes),
            "lost_sync": lost,
            "dangling_after": dangling,
            "excluded_unfinished_prerequisites": excluded,
            "unauthorized_effects": bool(resp.get("outcome") == "refused" and "authority" in resp.get("reason", ""))
                                    or any(not self.can_write(sim.state.edges[e]["ns"]) for e in affected),
            "cross_namespace_readiness_effects": sorted({sim.state.nodes[n]["ns"] for n in after_r if after_r[n]["ready"] != before_r.get(n, {}).get("ready")} - {self.state.nodes[node]["ns"]}) if node in self.state.nodes else [],
            "guarantees": ["read-only", "deterministic ordering", "no promise about namespaces outside the snapshot",
                           "no promise about unseen remote/late edges", "authority revalidated at apply"],
        }
        p["token"] = h([snap["digest"], auth["epoch"], p["operation"], self.pol.name])
        self.issued[p["token"]] = canon(p)
        return p

    def snapshot_of(self, namespaces):
        """Store-scope digest of the namespaces a preview was bound to (independent of the
        actor's current visibility, so a revocation is not mistaken for a graph change)."""
        ids = sorted(r["id"] for r in self.state.records if r.get("ns") is None or r.get("ns") in namespaces)
        return h(ids)

    def apply_preview(self, p, op):
        """Authority is revalidated first (the token binds the authority epoch), then the bound
        snapshot; only then does the normal apply run, which re-checks authority again."""
        issued = self.issued.get(p.get("token"))
        if issued is None:
            return {"op": op, "outcome": "refused", "reason": "unknown preview token"}, []
        if issued != canon(p):
            return {"op": op, "outcome": "refused", "reason": "preview does not match the issued token"}, []
        p = json.loads(issued)  # act only on the issued operation (node + mode), never on caller edits
        auth = self.authority()
        if auth["epoch"] != p["authority"]["epoch"]:
            return {"op": op, "outcome": "stale-authority", "reason": "authority changed since preview; recompute"}, []
        if self.snapshot_of(p["snapshot"]["namespaces"]) != p["snapshot"]["bound_digest"]:
            return {"op": op, "outcome": "stale-snapshot", "reason": "graph changed since preview; recompute"}, []
        return self.delete(p["operation"]["node"], op, mode=p["operation"]["mode"])

    def revoke(self, ns, scope):
        if "write" in scope and ns in self.actor["write"]:
            self.actor["write"] = [x for x in self.actor["write"] if x != ns]
        if "read" in scope and ns in self.actor["read"]:
            self.actor["read"] = [x for x in self.actor["read"] if x != ns]
        self.authority_epoch += 1
        return {"outcome": "applied"}, []

    # ---- survivor policies (never automatic; explicit step with authorization)
    def survivor(self, step, deleted):
        s, app = self.state, self.app
        pol = step["survivor"]
        resp = {"policy": pol, "status_changes": {}, "records": 0}
        if pol == "retain-all":
            resp["outcome"] = "applied"
            return resp, []
        if not step.get("authorized"):
            resp.update(outcome="refused", reason="explicit operator/app authorization required")
            return resp, []
        if pol == "app-cascade" and not app.get("cascade"):
            resp.update(outcome="refused", reason="app declares no cascade rule")
            return resp, []
        if pol in ("cancel-component", "app-cascade") and not app.get("cancel_status"):
            resp.update(outcome="refused", reason="app declares no cancellation state")
            return resp, []
        targets = []
        if pol == "cancel-component":
            comp = next((c for c in components(self.pol, s) if step["component_of"] in c), [])
            targets = comp
        elif pol == "app-cascade":
            rule = app.get("cascade")
            if not rule:
                resp.update(outcome="refused", reason="app declares no cascade rule")
                return resp, []
            types = set(rule["edge_types"])
            targets = sorted({x["from"] for e, x in s.edges.items() if x["added"] and x["to"] in deleted
                              and x["type"] in types and s.live(x["from"])})
        elif pol == "replace-sync":
            order = step.get("order")
            if not order or not step.get("sync_node"):
                resp.update(outcome="refused", reason="replacement synchronization needs an explicit node and order; none is inferred")
                return resp, []
            S = step["sync_node"]
            ns = s.nodes[order[0][0]]["ns"]
            recs = self.create(S, "task", ns)
            for u, v in order:
                recs += self.add_edge(f"sync-{u}-{S}", u, S, "blocks", {"authorized_by": self.actor["id"]})[1]
                recs += self.add_edge(f"sync-{S}-{v}", S, v, "blocks", {"authorized_by": self.actor["id"]})[1]
            resp.update(outcome="applied", records=len(recs), created=[S])
            return resp, recs
        recs = []
        for n in targets:
            if s.live(n):
                recs.append(self.emit({"kind": "status", "node": n, "value": app["cancel_status"], "ns": s.nodes[n]["ns"],
                                       "op": "survivor:" + pol}))
                resp["status_changes"][n] = app["cancel_status"]
        resp.update(outcome="applied", records=len(recs))
        return resp, recs


# ------------------------------------------------------------------------------------- schedules
def schedules(setup_recs, rest, budget):
    """Delivery orders: setup first, then every permutation of `rest` (<= enumerate_max) or a sample."""
    n = len(rest)
    if n <= budget["enumerate_max_records"]:
        perms = list(itertools.permutations(range(n)))
        mode = "enumerated"
    else:
        rng = random.Random(budget["sample_seed"])
        seen, perms = set(), [tuple(range(n)), tuple(reversed(range(n)))]
        seen.update(perms)
        while len(perms) < budget["sample_size"]:
            p = list(range(n))
            rng.shuffle(p)
            t = tuple(p)
            if t not in seen:
                seen.add(t)
                perms.append(t)
        mode = "sampled"
    return mode, [setup_recs + [rest[i] for i in p] for p in perms]
