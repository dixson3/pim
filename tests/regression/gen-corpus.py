# /// script
# requires-python = ">=3.11"
# ///
"""Authoring aid for the H0 corpus (run: `uv run tests/regression/gen-corpus.py`).

The emitted JSON files are the authority; this script only keeps them
consistent. Oracle expectations are written from the cited source intent,
NOT from observing current code. Every emitted file is pinned by SHA-256 in
manifest.json, so a change to an expectation is a visible re-pin that needs
review — never a silent rebase.
"""
import hashlib, json, pathlib

ROOT = pathlib.Path(__file__).resolve().parent
PLAN = "docs/plans/plan-012-james-dixson-d1af33"

# blake2b-256 of the shipped spec documents, pinned independently of the
# store under test (P1/I1 effective-spec check). Since pim-68y the shipped
# document is the canonical AppSpec TOML compiled from the bundled
# apps/NAME.app.edn (`pim doc app-compile apps/NAME.app.edn`); the pre-EDN
# raw-TOML hashes (apps/compat/*.toml) were, for the record:
#   issue      6756aa8d567d2049980ecea6f36a0fbf49f063c389c4d65b9be31804c86664c5
#   guidance   5a9e4a8cca06ef59757657bbf8a3db49059788c283630a7ce0d36b9549764187
#   provenance 0ea5031f1a97a6b201417315bf880bb6fc8d52b513515c84808b4377734ebfa5
# Stored historical data (streams/pxx-valid.jsonl) keeps its own hashes.
SPEC = {
    "issue": "bc4ad21526ca8df47c28bde93bf5d0d48f04f1d654d5e2d0d69c344d40dab505",
    "guidance": "dadb6903c34dd1f903c1d43491ddedf07763b8526d716e763278a0905d784ae7",
    "provenance": "b8117069592ed0c3b7abe334b2893617627103ee6b8fee34e027a17ee979f334",
}
NORMALIZATION = [
    "wall-clock fields omitted from logical observations: node created_at/closed_at and comment at",
    "scratch paths/URIs are not compared",
    "ids, multiplicity, lineage edges, refs, comment actors, tombstones and journal counts are compared exactly",
]
LR = ["live", "reopen"]  # stages where queries and step scopes exist


def fx(family, desc, namespaces, steps, queries=(), probes=()):
    return {
        "schema": "pim-regression-fixture/v1",
        "family": family,
        "description": desc,
        "replica": "fixture",
        "actor": "alice",
        "namespaces": [{"name": n, "app": a} for n, a in namespaces],
        "steps": list(steps),
        "queries": list(queries),
        "reopen_probes": list(probes),
    }


def cmd(id, ns, name, args, **kw):
    return {"do": "command", "id": id, "ns": ns, "name": name, "args": args, **kw}


def verb(id, ns, name, args, **kw):
    return {"do": "verb", "id": id, "ns": ns, "verb": name, "args": args, **kw}


def cp(id):
    return {"do": "checkpoint", "id": id}


def A(id, desc, check, authority, source, expect="pass", set="main", at="final", stages=None, backends=None, owner=None, signature=None, surfaces=None):
    a = {"id": id, "set": set, "authority": authority, "source": source, "description": desc, "at": at, "check": check, "expect": expect}
    if stages:
        a["stages"] = stages
    if backends:
        a["backends"] = backends
    if owner:
        a["owner"] = owner
    if signature:
        a["signature"] = signature
    if surfaces:
        a["surfaces"] = surfaces
    return a


def CLI(id, desc, check, source):
    return A(id, desc, check, CAL, source + ["design/corpus-contract.md CLI cells"], stages=["reopen"], surfaces=["cli"])


PAYLOAD_TYPE = {"node": "object", "added": "object", "namespace": "string", "ready": "array", "nodes": "array", "edges": "array", "namespaces": "array"}


def env_ok(scope, key, app=None):
    """An expected-success envelope (review H4): exit 0, ok, supported schema,
    an object `data`, and the required payload member with its exact JSON
    type (null/absent is never an empty list). A `node` payload must also
    carry its identity fields."""
    c = [eq(f"{scope}.exit", 0), eq(f"{scope}.ok", True), eq(f"{scope}.schema_version", 1), eq(f"{scope}.error_code", None),
         eq(f"{scope}.data_type", "object"), has(f"{scope}.data_keys", key), eq(f"{scope}.data_types.{key}", PAYLOAD_TYPE[key])]
    if key == "node":
        c += [eq(f"{scope}.node_id_type", "string"), has(f"{scope}.node_keys", "kind"), has(f"{scope}.node_keys", "status")]
    if key in ("node", "ready", "nodes", "edges", "namespaces"):
        # Round 3 (H4): every element passed per-element schema validation
        # before normalization ([{}], [null], bad ids, mixed arrays fail).
        c.append(eq(f"{scope}.payload_valid.{key}", True))
    if app:
        c.append(eq(f"{scope}.data_app", app))
    return all_(*c)


def loaded(app, *ids, refs=()):
    """init plus every load command: success envelopes under the bound app.
    `ref add` envelopes carry `added`/`node` but no `app` key (generic ref
    verb; observed shape), so only their success and payload are required."""
    return all_(env_ok("load.init", "namespace", app), *[env_ok(f"load.{i}", "node", app) for i in ids],
                *[all_(env_ok(f"load.{i}", "added"), has(f"load.{i}.data_keys", "node")) for i in refs])


def refused(scope, code):
    return all_(eq(f"{scope}.exit", 2), eq(f"{scope}.ok", False), eq(f"{scope}.schema_version", 1), eq(f"{scope}.error_code", code))


def lm(p, path):
    return same(p, f"label_map.{path}")


def bound(ns, app):
    return all_(env_ok("reopen.app_list", "namespaces"), has("reopen.app_list.value.namespaces", {"namespace": ns, "app": app, "hash": SPEC[app], "ambiguous": False}), eq("load.init.hash", SPEC[app]))


def eq(p, v):
    return {"op": "eq", "path": p, "value": v}


def ln(p, n):
    return {"op": "len", "path": p, "value": n}


def has(p, v):
    return {"op": "contains", "path": p, "value": v}


def hasnt(p, v):
    return {"op": "excludes", "path": p, "value": v}


def same(p, o):
    return {"op": "same", "path": p, "other": o}


def all_(*c):
    return {"op": "all", "checks": list(c)}


def any_(*c):
    return {"op": "any", "checks": list(c)}


def rejected(code):
    return all_(eq("error", code), eq("journal_delta", 0))


def read_ok():
    return all_(eq("ok", True), eq("journal_delta", 0))


ACC, CAL, HIST = "accepted", "shipped-calibration", "historical-measurement"
FAMILIES = {}


def family(id, cls, title, sources, fixture=None, oracle=None, owner=None, historical=None):
    FAMILIES[id] = dict(cls=cls, title=title, sources=sources, fixture=fixture, oracle=oracle, owner=owner, historical=historical)


def oracle(fam, assertions):
    return {"schema": "pim-regression-oracle/v1", "family": fam, "normalization": NORMALIZATION, "assertions": assertions}


# ---- I1 retained completion ------------------------------------------------
I1_SRC = ["plan-007 NB-5", "plan-008 S-01"]
family("I1", "executable", "Completion/reopen retains record, close reason, actor/comment/ref evidence; reads append nothing", I1_SRC,
    fx("I1", "issue-app task claimed, commented, referenced, closed, reopened and closed again", [("work", "issue")], [
        cmd("create", "work", "create", {"title": "Ship record"}, label="t1"),
        cmd("claim", "work", "claim", {"id": "$t1"}),
        verb("comment", "work", "comment", {"id": "$t1", "text": "evidence: logs attached"}),
        verb("ref", "work", "ref_add", {"node": "$t1", "kind": "url", "target": "https://example.invalid/pr/1", "role": "evidence"}, ref_label="r1"),
        {"do": "read", "id": "lookup", "ns": "work", "query": {"q": "show", "name": "lookup", "ns": "work", "node": "$t1"}},
        {"do": "read", "id": "listing", "ns": "work", "query": {"q": "command", "name": "listing", "ns": "work", "command": "ready", "extract": ["ready"]}},
        cmd("close1", "work", "close", {"id": "$t1", "reason": "shipped"}),
        cp("closed"),
        cmd("reopen", "work", "reopen", {"id": "$t1"}, by="bob"),
        cp("reopened"),
        cmd("close2", "work", "close", {"id": "$t1", "reason": "shipped again"}, by="bob"),
    ], queries=[
        {"q": "show", "name": "show_t1", "ns": "work", "node": "$t1"},
        {"q": "command", "name": "ready", "ns": "work", "command": "ready", "args": {"explain": "true"}, "extract": ["ready", "blocked"]},
    ], probes=[
        verb("invalid_kind", "work", "node_create", {"kind": "bogus", "prop-str": ["title=x"]}, expect={"error": "appspec_violation"}),
        verb("invalid_status", "work", "node_update", {"id": "$t1", "status": "archived"}, expect={"error": "appspec_violation"}),
    ]),
    oracle("I1", [
        A("I1.closed", "final record is closed with the latest reason", all_(eq("nodes.t1.status", "closed"), eq("nodes.t1.close_reason", "shipped again")), CAL, I1_SRC),
        A("I1.claim", "claim recorded the acting actor", eq("nodes.t1.props.assignee", "alice"), CAL, ["apps/issue.toml claim"]),
        A("I1.comment", "comment and its actor retained through close/reopen", all_(ln("nodes.t1.comments", 1), eq("nodes.t1.comments.0.by", "alice"), eq("nodes.t1.comments.0.body", "evidence: logs attached")), ACC, I1_SRC),
        A("I1.ref", "external ref retained verbatim (inert pointer)", all_(ln("nodes.t1.refs", 1), eq("nodes.t1.refs.0.target", "https://example.invalid/pr/1"), eq("nodes.t1.refs.0.role", "evidence"), eq("nodes.t1.refs.0.label", "r1")), ACC, I1_SRC + ["ADR 0013"]),
        A("I1.first-close", "first completion carried its own reason", all_(eq("nodes.t1.status", "closed"), eq("nodes.t1.close_reason", "shipped")), CAL, I1_SRC, at="closed"),
        A("I1.reopen-retains", "reopen keeps the record, comment and ref", all_(eq("nodes.t1.status", "open"), ln("nodes.t1.comments", 1), ln("nodes.t1.refs", 1)), ACC, I1_SRC, at="reopened"),
        A("I1.lookup-readonly", "point lookup appends nothing", read_ok(), ACC, I1_SRC + ["ADR 0001"], at="lookup"),
        A("I1.listing-readonly", "listing appends nothing", read_ok(), ACC, I1_SRC + ["ADR 0001"], at="listing"),
        A("I1.queries-readonly", "stage queries append nothing", all_(eq("queries.show_t1.journal_delta", 0), eq("queries.ready.journal_delta", 0), eq("queries.show_t1.result.found", True)), ACC, I1_SRC, stages=LR),
        A("I1.effective-spec", "after reopen the namespace resolves to the shipped issue spec through Context::enter_user and the spec is attached",
          all_(eq("effective_binding.work.app", "issue"), eq("effective_binding.work.hash", SPEC["issue"]), eq("effective_binding.work.spec_attached", True)), ACC, ["design/corpus-contract.md mandatory floor", "ADR 0003"], stages=["reopen"]),
        A("I1.invalid-kind-rejected", "AppSpec-invalid create is still rejected after reopen with no journal change", rejected("appspec_violation"), ACC, ["ADR 0003", "ADR 0007"], at="invalid_kind", stages=["reopen"]),
        A("I1.invalid-status-rejected", "AppSpec-invalid status is still rejected after reopen with no journal change", rejected("appspec_violation"), ACC, ["ADR 0003", "ADR 0007"], at="invalid_status", stages=["reopen"]),
        CLI("I1.cli-load", "every load command returned a success envelope (exit 0, ok, schema 1, node payload) under the issue app", loaded("issue", "create", "claim", "comment", "close1", "reopen", "close2", refs=("ref",)), I1_SRC),
        CLI("I1.cli-envelopes", "every reopened success query returned exit 0, ok, schema 1 and its required payload", all_(
            env_ok("reopen.show_t1", "node", "issue"), env_ok("reopen.ready", "ready", "issue"), env_ok("reopen.show_t1_after", "node", "issue"), env_ok("reopen.list_after", "nodes")), I1_SRC),
        CLI("I1.cli-effective-spec", "a fresh process reports the namespace bound to the shipped issue spec digest; created nodes carry it", all_(
            bound("work", "issue"), eq("reopen.show_t1.value.props.app_hash", SPEC["issue"])), I1_SRC + ["ADR 0003"]),
        CLI("I1.cli-identity", "fresh processes return the exact node and ref ids the load processes created", all_(
            lm("reopen.show_t1.value.id", "nodes.t1"), lm("reopen.show_t1.value.refs.0.id", "refs.r1"), lm("reopen.show_t1_after.value.id", "nodes.t1"),
            eq("reopen.list_after.value", ["t1"])), I1_SRC + ["ADR 0002"]),
        CLI("I1.cli-retained", "a fresh process sees the closed record with latest reason, actor, comment and ref", all_(
            eq("reopen.show_t1.value.status", "closed"), eq("reopen.show_t1.value.close_reason", "shipped again"),
            eq("reopen.show_t1.value.props.assignee", "alice"), eq("reopen.show_t1.value.comments", [{"body": "evidence: logs attached", "by": "alice"}]),
            ln("reopen.show_t1.value.refs", 1), eq("reopen.show_t1.value.refs.0.kind", "url"),
            eq("reopen.show_t1.value.refs.0.target", "https://example.invalid/pr/1"), eq("reopen.show_t1.value.refs.0.role", "evidence"),
            eq("reopen.show_t1.schema_version", 1)), I1_SRC),
        CLI("I1.cli-not-ready", "closed work is not listed as ready", eq("reopen.ready.value", []), I1_SRC),
        CLI("I1.cli-invalid-refused", "an AppSpec-invalid create in a fresh process is refused (exit 2, ok false, schema 1, appspec_violation) and changes nothing",
            all_(refused("reopen.invalid", "appspec_violation"),
                 same("reopen.show_t1.value", "reopen.show_t1_after.value"), eq("reopen.list_after.value", ["t1"])), I1_SRC + ["ADR 0003"]),
        A("I1.probes-change-nothing", "probes leave journal and projection unchanged", all_(same("journal", "scopes.after_probes.journal"), same("nodes", "scopes.after_probes.nodes")), ACC, ["ADR 0001"], stages=["reopen"]),
    ]))

# ---- I2 dependency and gate ---------------------------------------------------
I2_SRC = ["plan-008 S-04", "plan-008 S-08", "plan-008 S-52", "plan-008 S-54"]
family("I2", "executable", "Unfinished dependency blocks; completion or gate resolution releases; listing alone does not", I2_SRC,
    fx("I2", "blocks dependency and a human gate in the issue app", [("work", "issue")], [
        cmd("t2", "work", "create", {"title": "Design"}, label="t2"),
        cmd("t1", "work", "create", {"title": "Build", "needs": "$t2"}, label="t1"),
        {"do": "create_gate", "id": "g1", "ns": "work", "title": "sign-off", "approver": "alice", "label": "g1"},
        cmd("t3", "work", "create", {"title": "Release"}, label="t3"),
        verb("t3g", "work", "edge_add", {"from": "$t3", "to": "$g1", "type": "blocks"}, edge_label="t3g"),
        {"do": "read", "id": "list1", "ns": "work", "query": {"q": "command", "name": "list1", "ns": "work", "command": "ready", "extract": ["ready"]}},
        {"do": "read", "id": "list2", "ns": "work", "query": {"q": "command", "name": "list2", "ns": "work", "command": "ready", "extract": ["ready"]}},
        cmd("close_t2", "work", "close", {"id": "$t2", "reason": "designed"}),
        cp("after_close"),
        cmd("resolve", "work", "resolve", {"gate": "$g1", "reason": "looks good"}),
    ], queries=[
        {"q": "command", "name": "ready", "ns": "work", "command": "ready", "args": {"explain": "true"}, "extract": ["ready", "blocked"]},
    ]),
    oracle("I2", [
        A("I2.blocked-before", "dependency and gate hold their dependents", all_(eq("ok", True), has("result.ready", "t2"), hasnt("result.ready", "t1"), hasnt("result.ready", "t3")), CAL, I2_SRC, at="list1"),
        A("I2.listing-does-not-satisfy", "listing again changes nothing", all_(read_ok(), hasnt("result.ready", "t1"), hasnt("result.ready", "t3")), ACC, I2_SRC, at="list2"),
        A("I2.completion-releases", "closing the dependency releases t1 but not the gated t3", all_(has("readiness.work.ready", "t1"), has("readiness.work.blocked", "t3")), CAL, I2_SRC, at="after_close"),
        A("I2.gate-releases", "resolving the gate releases t3; gates are never listed", all_(has("readiness.work.ready", "t1"), has("readiness.work.ready", "t3"), hasnt("readiness.work.ready", "g1"), ln("readiness.work.blocked", 0)), CAL, I2_SRC),
        A("I2.gate-resolver", "resolution records its resolver", has("nodes.g1.gate_resolved_by", "alice"), CAL, I2_SRC),
        A("I2.app-ready-agrees", "app ready builtin agrees after reload", all_(has("queries.ready.result.ready", "t1"), has("queries.ready.result.ready", "t3"), eq("queries.ready.journal_delta", 0)), CAL, I2_SRC, stages=LR),
    ]))

# ---- G1 guidance supersession -----------------------------------------------
G1_SRC = ["plan-007 NB-1", "plan-008 S-02", "plan-008 S-49"]
family("G1", "executable", "Supersession: active scoped recall, old-rule point lookup and lineage", G1_SRC,
    fx("G1", "guidance remember/supersede/recall", [("rules", "guidance")], [
        cmd("old", "rules", "remember", {"text": "Use tabs", "scope": "repo", "strength": "should"}, label="old"),
        cmd("g", "rules", "remember", {"text": "Prefer small PRs", "scope": "global", "kind": "guidance"}, label="g"),
        cmd("new", "rules", "remember", {"text": "Use spaces", "scope": "repo", "supersedes": "$old"}, label="new", edge_label="sup"),
    ], queries=[
        {"q": "command", "name": "recall_repo", "ns": "rules", "command": "recall", "args": {"scope": "repo"}, "extract": ["nodes"]},
        {"q": "command", "name": "recall_all", "ns": "rules", "command": "recall", "extract": ["nodes"]},
        {"q": "show", "name": "show_old", "ns": "rules", "node": "$old"},
    ]),
    oracle("G1", [
        A("G1.scoped-recall", "active scoped recall returns only the replacement", eq("queries.recall_repo.result.nodes", ["new"]), CAL, G1_SRC, stages=LR),
        A("G1.active-recall", "superseded rule is not recalled", eq("queries.recall_all.result.nodes", ["g", "new"]), CAL, G1_SRC, stages=LR),
        A("G1.point-lookup", "old rule remains point-addressable with its text and superseded status", all_(eq("queries.show_old.result.found", True), eq("queries.show_old.result.text", "Use tabs"), eq("queries.show_old.result.effective_status", "superseded")), ACC, G1_SRC, stages=LR),
        A("G1.lineage", "lineage edge new -> old (supersedes) retained on both ends", all_(ln("nodes.new.edges_out", 1), eq("nodes.new.edges_out.0.type", "supersedes"), eq("nodes.new.edges_out.0.to", "old"), eq("nodes.new.edges_out.0.label", "sup"), ln("nodes.old.edges_in", 1), eq("nodes.old.edges_in.0.from", "new")), ACC, G1_SRC),
        CLI("G1.cli-load", "remember commands returned success envelopes under the guidance app", loaded("guidance", "old", "new"), G1_SRC),
        CLI("G1.cli-envelopes", "every reopened query returned exit 0, ok, schema 1 and its required payload under the guidance app", all_(
            env_ok("reopen.recall_repo", "nodes", "guidance"), env_ok("reopen.show_old", "node", "guidance"), env_ok("reopen.show_new", "node", "guidance")), G1_SRC),
        CLI("G1.cli-effective-spec", "a fresh process reports the namespace bound to the shipped guidance spec digest", bound("rules", "guidance"), G1_SRC + ["ADR 0003"]),
        CLI("G1.cli-recall", "a fresh process recalls only the replacement for the scope", eq("reopen.recall_repo.value", ["new"]), G1_SRC),
        CLI("G1.cli-lineage", "the old rule stays point-addressable, superseded, with lineage from the new one", all_(
            eq("reopen.show_old.value.effective_status", "superseded"), eq("reopen.show_old.value.props.text", "Use tabs"),
            ln("reopen.show_new.value.edges_out", 1), eq("reopen.show_new.value.edges_out.0.type", "supersedes"), eq("reopen.show_new.value.edges_out.0.to", "old"),
            eq("reopen.show_new.value.edges_out.0.props", None)), G1_SRC),
        CLI("G1.cli-identity", "fresh processes return the exact node and lineage-edge ids the load processes created", all_(
            lm("reopen.show_old.value.id", "nodes.old"), lm("reopen.show_new.value.id", "nodes.new"),
            lm("reopen.show_new.value.edges_out.0.id", "edges.sup"), lm("reopen.show_new.value.edges_out.0.to_id", "nodes.old")), G1_SRC + ["ADR 0002"]),
        A("G1.statuses", "old superseded, others active", all_(eq("nodes.old.effective_status", "superseded"), eq("nodes.new.effective_status", "active"), eq("nodes.g.effective_status", "active")), CAL, G1_SRC),
    ]))

# ---- P1 evidence and assessment ------------------------------------------------
P1_SRC = ["plan-007 NB-2", "plan-008 S-03", "plan-008 S-06", "plan-008 S-35", "plan-008 S-50"]
family("P1", "executable", "Distinct support/refute/citation, confidence payload, explicit claim-state transitions, evidence retained", P1_SRC,
    fx("P1", "provenance claim with citation, support, refutation and explicit transitions", [("prov", "provenance")], [
        verb("src", "prov", "node_create", {"kind": "source", "prop-str": ["title=Paper"], "label": ["source:paper"]}, label="src"),
        cmd("c1", "prov", "claim-fact", {"statement": "Water boils at 100C", "source": "$src"}, label="c1", edge_label="cite"),
        cmd("e1", "prov", "support", {"claim": "$c1", "summary": "measured at sea level", "evidence": "measurement"}, label="e1", edge_label="sup"),
        cmd("e2", "prov", "refute", {"claim": "$c1", "summary": "differs at altitude", "confidence": "0.6"}, label="e2", edge_label="ref"),
        cp("pending"),
        verb("close_e1", "prov", "node_close", {"id": "$e1"}),
        verb("close_e2", "prov", "node_close", {"id": "$e2"}),
        verb("contest", "prov", "node_update", {"id": "$c1", "status": "contested"}),
        verb("accept", "prov", "node_update", {"id": "$c1", "status": "accepted"}),
        verb("bad_transition", "prov", "node_update", {"id": "$c1", "status": "proposed"}, expect={"error": "appspec_violation"}),
    ]),
    oracle("P1", [
        A("P1.citation", "claim cites its source", all_(eq("nodes.c1.edges_out.0.type", "cites"), eq("nodes.c1.edges_out.0.to", "src")), CAL, P1_SRC),
        A("P1.support-refute-distinct", "support and refutation are distinct edges with their own confidence payloads", all_(
            eq("nodes.e1.edges_out.0.type", "supports"), eq("nodes.e1.edges_out.0.props.confidence", "0.8"),
            eq("nodes.e2.edges_out.0.type", "refutes"), eq("nodes.e2.edges_out.0.props.confidence", "0.6"),
            ln("nodes.c1.edges_in", 2), {"op": "distinct", "path": "nodes.e1.edges_out.0.id", "other": "nodes.e2.edges_out.0.id"}), ACC, P1_SRC),
        A("P1.pending", "open evidence holds the claim for review", has("readiness.prov.blocked", "c1"), CAL, P1_SRC, at="pending"),
        A("P1.explicit-transitions", "status changes only by explicit writes; final accepted", eq("nodes.c1.effective_status", "accepted"), ACC, P1_SRC),
        A("P1.disallowed-transition", "accepted -> proposed is refused with no journal change", rejected("appspec_violation"), CAL, P1_SRC + ["apps/provenance.toml transitions"], at="bad_transition"),
        CLI("P1.cli-load", "provenance commands returned success envelopes under the provenance app", loaded("provenance", "src", "c1", "e1", "e2"), P1_SRC),
        CLI("P1.cli-envelopes", "every reopened query returned exit 0, ok, schema 1 and its required payload", all_(
            env_ok("reopen.incoming", "edges"), env_ok("reopen.show_c1", "node", "provenance")), P1_SRC),
        CLI("P1.cli-effective-spec", "a fresh process reports the namespace bound to the shipped provenance spec digest", bound("prov", "provenance"), P1_SRC + ["ADR 0003"]),
        CLI("P1.cli-identity", "fresh processes return the exact claim, evidence, citation and evidence-edge ids the load processes created", all_(
            lm("reopen.show_c1.value.id", "nodes.c1"), lm("reopen.show_c1.value.edges_out.0.id", "edges.cite"), lm("reopen.show_c1.value.edges_out.0.to_id", "nodes.src"),
            lm("reopen.incoming.value.0.id", "edges.ref"), lm("reopen.incoming.value.0.from_id", "nodes.e2"), lm("reopen.incoming.value.0.to_id", "nodes.c1"),
            lm("reopen.incoming.value.1.id", "edges.sup"), lm("reopen.incoming.value.1.from_id", "nodes.e1"), lm("reopen.incoming.value.1.to_id", "nodes.c1")), P1_SRC + ["ADR 0002"]),
        CLI("P1.cli-evidence", "a fresh process lists distinct support and refutation with their confidences",
            all_(ln("reopen.incoming.value", 2),
                 eq("reopen.incoming.value.0.type", "refutes"), eq("reopen.incoming.value.0.from", "e2"), eq("reopen.incoming.value.0.confidence", "0.6"),
                 eq("reopen.incoming.value.1.type", "supports"), eq("reopen.incoming.value.1.from", "e1"), eq("reopen.incoming.value.1.confidence", "0.8")), P1_SRC),
        CLI("P1.cli-claim", "the claim is proposed and cites its source", all_(eq("reopen.show_c1.value.effective_status", "proposed"),
            eq("reopen.show_c1.value.edges_out.0.type", "cites"), eq("reopen.show_c1.value.edges_out.0.to", "src")), P1_SRC),
        A("P1.evidence-retained", "closed evidence and its edges are retained", all_(eq("nodes.e1.status", "closed"), eq("nodes.e2.status", "closed"), ln("nodes.e1.edges_out", 1), ln("nodes.e2.edges_out", 1), eq("nodes.e1.labels", ["evidence:measurement"])), ACC, P1_SRC),
    ]))

# ---- P2 parallel assertion identity ---------------------------------------------
P2_SRC = ["plan-009 B-06", "plan-009 S-F04-01", "plan-009 S-F07-02", "ADR 0004"]
family("P2", "executable", "Same-endpoint parallel edges have distinct birth ids; removing one keeps the other", P2_SRC,
    fx("P2", "two identical supports edges between the same nodes in an unbound namespace; one removed after a snapshot", [("p2", None)], [
        verb("c", "p2", "node_create", {"kind": "claim", "prop-str": ["title=c"]}, label="c"),
        verb("e", "p2", "node_create", {"kind": "evidence", "prop-str": ["title=e"]}, label="e"),
        verb("pe1", "p2", "edge_add", {"from": "$e", "to": "$c", "type": "supports", "prop": ["weight=1"]}, edge_label="pe1"),
        verb("pe2", "p2", "edge_add", {"from": "$e", "to": "$c", "type": "supports", "prop": ["weight=1"]}, edge_label="pe2"),
        cp("two"),
        {"do": "snapshot_point", "id": "snap"},
        verb("rm1", "p2", "edge_rm", {"from": "$e", "edge": "$pe1"}),
    ]),
    oracle("P2", [
        A("P2.two-distinct", "two parallel edges coexist with distinct ids", all_(ln("nodes.e.edges_out", 2), {"op": "unique", "path": "nodes.e.edges_out_ids"}, ln("nodes.c.edges_in", 2)), ACC, P2_SRC, at="two"),
        A("P2.remove-one", "removing one leaves exactly the other", all_(ln("nodes.e.edges_out", 1), eq("nodes.e.edges_out.0.label", "pe2"), ln("nodes.c.edges_in", 1)), ACC, P2_SRC),
        A("P2.remove-one-record", "removal appended exactly one record", eq("journal_delta", 1), CAL, P2_SRC, at="rm1"),
        A("P2.snapshot-plus-tail", "git rebuild used a snapshot (snapshot-plus-tail)", eq("storage.snapshot_refs.p2", 1), CAL, ["design/corpus-contract.md Git P2"], stages=["rebuild"], backends=["git"]),
        A("P2.full-wal", "full-WAL reconstruction had no snapshot", eq("storage.snapshot_refs.p2", 0), CAL, ["design/corpus-contract.md Git P2"], stages=["full-wal"], backends=["git"]),
    ]))

# ---- X1 foreign edge and opaque ref -------------------------------------------
X1_SRC = ["plan-008 S-19", "plan-008 S-20", "plan-009 B-10", "plan-009 B-11", "ADR 0013"]
family("X1", "executable", "Real foreign prerequisite, missing endpoint and inert ExternalRef stay distinguishable", X1_SRC,
    fx("X1", "cross-namespace blocks prerequisite, a missing endpoint via an exact namespace-subset copy, and an inert URL ref", [("xa", "issue"), ("xb", "issue")], [
        cmd("d", "xb", "create", {"title": "Foreign prerequisite"}, label="d"),
        cmd("x", "xa", "create", {"title": "Dependent"}, label="x"),
        verb("fe", "xa", "edge_add", {"from": "$x", "to": "$d", "type": "blocks", "to-namespace": "xb"}, edge_label="fe"),
        verb("xr", "xa", "ref_add", {"node": "$x", "kind": "url", "target": "https://tracker.invalid/ISSUE-7", "role": "tracks"}, ref_label="xr"),
        cp("open"),
        cmd("close_d", "xb", "close", {"id": "$d", "reason": "done"}),
    ], queries=[
        {"q": "subset_readiness", "name": "subset_xa", "ns": "xa", "copy": ["xa"]},
    ]),
    oracle("X1", [
        A("X1.foreign-blocks", "an open foreign prerequisite blocks", has("readiness.xa.blocked", "x"), CAL, X1_SRC, at="open"),
        A("X1.foreign-releases", "the real foreign prerequisite releases by its own completion", all_(has("readiness.xa.ready", "x"), eq("nodes.x.edges_out.0.to", "d"), eq("nodes.x.edges_out.0.to_present", True), eq("nodes.d.ns", "xb")), CAL, X1_SRC),
        A("X1.missing-endpoint", "with the endpoint absent (exact copy of xa only) the dependent stays blocked — distinguishable from a satisfied foreign prerequisite", has("queries.subset_xa.result.blocked", "x"), CAL, X1_SRC, stages=LR),
        A("X1.inert-ref", "the ExternalRef is retained verbatim and resolves to nothing", all_(ln("nodes.x.refs", 1), eq("nodes.x.refs.0.target", "https://tracker.invalid/ISSUE-7"), eq("nodes.x.refs.0.role", "tracks"), eq("nodes.x.refs.0.kind", "url"), eq("unlabeled_nodes", 0)), ACC, X1_SRC),
    ]))

# ---- N1 legitimate nonblocking cycle ------------------------------------------
N1_SRC = ["plan-007 NB-3", "plan-008 S-09"]
family("N1", "executable", "Nonblocking two-way relation cycle reloads unchanged; no global DAG rule", N1_SRC,
    fx("N1", "a related b, b related a, in a deliberately unbound namespace", [("rel", None)], [
        verb("a", "rel", "node_create", {"kind": "concept", "prop-str": ["title=a"]}, label="a"),
        verb("b", "rel", "node_create", {"kind": "concept", "prop-str": ["title=b"]}, label="b"),
        verb("ab", "rel", "edge_add", {"from": "$a", "to": "$b", "type": "related"}, edge_label="ab"),
        verb("ba", "rel", "edge_add", {"from": "$b", "to": "$a", "type": "related"}, edge_label="ba"),
    ]),
    oracle("N1", [
        A("N1.cycle-accepted", "the closing edge of the cycle is accepted", all_(eq("ok", True), eq("journal_delta", 1)), ACC, N1_SRC, at="ba"),
        A("N1.cycle-retained", "both directions are present", all_(eq("nodes.a.edges_out.0.to", "b"), eq("nodes.b.edges_out.0.to", "a"), eq("nodes.a.edges_out.0.type", "related")), ACC, N1_SRC),
        A("N1.unbound", "the namespace is deliberately unbound", eq("bindings.rel", None), CAL, ["design/corpus-contract.md N1 distinct from I1"]),
    ]))

# ---- F1 rejected batch -----------------------------------------------------------
F1_SRC = ["plan-008 S-11", "plan-008 S-56", "pim-sqlite/tests/journal.rs transactional rejection"]
family("F1", "executable", "A rejected multi-mutation batch appends nothing and leaves the projection unchanged after reopen", F1_SRC,
    fx("F1", "issue create whose parent edge violates the spec, so create+label+edge are rejected together", [("work", "issue")], [
        cmd("keep", "work", "create", {"title": "Keep"}, label="keep"),
        {"do": "create_gate", "id": "g", "ns": "work", "title": "gate", "approver": "alice", "label": "g"},
        cp("before"),
        cmd("doomed", "work", "create", {"title": "Doomed", "priority": "p1", "parent": "$g"}, expect={"error": "appspec_violation"}),
        cp("after"),
    ]),
    oracle("F1", [
        A("F1.batch-rejected", "the whole batch is rejected with zero appended effects", rejected("appspec_violation"), ACC, F1_SRC + ["ADR 0001"], at="doomed"),
        A("F1.no-partial-node", "no node from the rejected batch exists", eq("unlabeled_nodes", 0), ACC, F1_SRC),
        A("F1.unchanged", "journal and projection after the rejection equal those before it", all_(same("journal", "@root.scopes.before.journal"), same("nodes", "@root.scopes.before.nodes")), ACC, F1_SRC, at="after"),
    ]))

# ---- G2 generic-write policy limits ------------------------------------------------
G2_SRC = ["ADR 0007 R4 (G3)", "pim-core/tests/appspec_apps.rs::appspec_guidance_app_inexpressible_rules_are_accepted"]
family("G2", "calibration", "Generic-write policy limits recorded separately from guidance command enforcement", G2_SRC,
    fx("G2", "the command refuses guidance-supersedes-rule (same_kind); a generic edge write is accepted", [("rules", "guidance")], [
        cmd("r1", "rules", "remember", {"text": "Rule", "scope": "repo"}, label="r1"),
        cmd("gd", "rules", "remember", {"text": "Guide", "scope": "repo", "kind": "guidance"}, label="gd"),
        cmd("cmd_refused", "rules", "remember", {"text": "x", "scope": "repo", "kind": "guidance", "supersedes": "$r1"}, expect={"error": "appspec_violation"}),
        verb("generic", "rules", "edge_add", {"from": "$gd", "to": "$r1", "type": "supersedes"}, edge_label="gen"),
    ]),
    oracle("G2", [
        A("G2.command-enforces", "the remember command enforces same_kind with no journal change", rejected("appspec_violation"), CAL, G2_SRC, set="calibration", at="cmd_refused"),
        A("G2.generic-permissive", "generic edge writes do not inherit command policy (current, by design)", all_(eq("nodes.gd.edges_out.0.type", "supersedes"), eq("nodes.gd.edges_out.0.to", "r1")), CAL, G2_SRC, set="calibration"),
    ]))

# ---- X2 cross-app refusal ------------------------------------------------------------
X2_SRC = ["plan-007 NB-4", "plan-008 S-18"]
family("X2", "calibration", "Shipped provenance spec refuses a hypothetical claim-to-issue link", X2_SRC,
    fx("X2", "claim in a provenance namespace, task in an issue namespace; links from the claim are refused", [("prov", "provenance"), ("work", "issue")], [
        cmd("c", "prov", "claim-fact", {"statement": "A claim"}, label="c"),
        cmd("t", "work", "create", {"title": "A task"}, label="t"),
        verb("tracks", "prov", "edge_add", {"from": "$c", "to": "$t", "type": "tracks", "to-namespace": "work"}, expect={"error": "appspec_violation"}),
        verb("cites_task", "prov", "edge_add", {"from": "$c", "to": "$t", "type": "cites", "to-namespace": "work"}, expect={"error": "appspec_violation"}),
    ]),
    oracle("X2", [
        A("X2.unknown-type-refused", "an edge type the spec does not declare is refused, no journal change", rejected("appspec_violation"), CAL, X2_SRC, set="calibration", at="tracks"),
        A("X2.endpoint-kind-refused", "cites to a non-source is refused, no journal change", rejected("appspec_violation"), CAL, X2_SRC, set="calibration", at="cites_task"),
        A("X2.no-link", "the claim has no outgoing edge", ln("nodes.c.edges_out", 0), CAL, X2_SRC, set="calibration"),
    ]))

# ---- A8 / A9 guards ------------------------------------------------------------------
A8_SRC = ["plan-008 AD-1", "plan-008 AD-3", "plan-008 AD-8 (accepted, unimplemented)"]
family("A8", "guard", "Visibility/participation must not satisfy unfinished prerequisites (accepted target)", A8_SRC,
    fx("A8", "viewing and listing an unfinished prerequisite does not release its dependent", [("work", "issue")], [
        cmd("t2", "work", "create", {"title": "Prerequisite"}, label="t2"),
        cmd("t1", "work", "create", {"title": "Dependent", "needs": "$t2"}, label="t1"),
        {"do": "read", "id": "view", "ns": "work", "query": {"q": "show", "name": "view", "ns": "work", "node": "$t2"}},
        {"do": "read", "id": "list", "ns": "work", "query": {"q": "command", "name": "list", "ns": "work", "command": "ready", "extract": ["ready"]}},
    ]),
    oracle("A8", [
        A("A8.visibility-does-not-satisfy", "read-only visibility leaves the dependent blocked", all_(has("readiness.work.blocked", "t1"), hasnt("readiness.work.ready", "t1")), CAL, A8_SRC, set="calibration"),
        A("A8.reads-append-nothing", "the view appended nothing", read_ok(), CAL, A8_SRC, set="calibration", at="view"),
    ]))

A9_SRC = ["plan-009 INT-01", "plan-009 INT-02", "plan-009 REC-03", "plan-009 REC-07", "plan-009 B-01 (historical)"]
family("A9", "guard", "Tombstone alone is not completion; named removal and lineage remain distinct (accepted target)", A9_SRC,
    fx("A9", "tombstoning an unfinished prerequisite", [("work", "issue")], [
        cmd("t2", "work", "create", {"title": "Prerequisite"}, label="t2"),
        cmd("t1", "work", "create", {"title": "Dependent", "needs": "$t2"}, label="t1"),
        verb("rm", "work", "node_rm", {"id": "$t2", "yes": True}),
    ]),
    oracle("A9", [
        A("A9.tombstone-recorded", "tombstone recorded as one record; the blocking edge is still live (no named edge removal)", all_(eq("nodes.t2.tombstoned", True), ln("nodes.t1.edges_out", 1), eq("nodes.t1.edges_out.0.type", "blocks")), CAL, A9_SRC, set="calibration"),
        A("A9.rm-one-record", "tombstone appended exactly one record", eq("journal_delta", 1), CAL, A9_SRC, set="calibration", at="rm"),
        A("A9.tombstone-not-completion", "ACCEPTED TARGET: tombstone alone must not release the dependent", has("readiness.work.blocked", "t1"), ACC, A9_SRC, set="target", expect="gap"),
    ]))

# ---- defects -----------------------------------------------------------------------------
DEFECT_TITLES = {
    14: "Same-ID EdgeAdd replay with changed destination leaves stale incoming index",
    15: "Merged parent-child cycle: readiness order-dependent",
    16: "Merged blocks cycle not reported in ReadinessReport::cycles",
    17: "SQLite open mutates a newer-version DB before refusal",
    18: "Unversioned SQLite DB silently stamped version 1",
    19: "Stale writer / undecodable admission and promotion",
    20: "Newer WAL metadata passes fast-forward sync, diverged sync refuses",
    21: "Unknown fields dropped on decode; re-encoded create no longer hashes to its id",
    22: "Corrupt current-version Git snapshot fatal despite intact WAL",
}
src_index = json.loads((ROOT / "source-index.json").read_text())
DEF = {d["issue"]: d for d in src_index["defects"]}
for n, t in DEFECT_TITLES.items():
    d = DEF[n]
    hist = {
        "issue": d["url"],
        "issue_record": d["record"],
        "historical_probes": d["historical_probes"],
        "input_provenance": d["input_provenance"],
        "repair_lane": d["repair_lane"],
        "historical_status": "measured-defect (plan-006 probes; not rerun here)" if n not in (17, 18, 21, 22) else "measured-defect (plan-006); fresh companion in this corpus",
    }
    family(f"D{n}", "defect", t, [f"#{n}"] + [f"plan-006 {p['fn']}" for p in d["historical_probes"]], owner=f"#{n}", historical=hist)

# plan-013 (#17/#18/#21 repaired): the semantic predicates are UNCHANGED; only
# the current expectation moves from defect to pass, after the real repair was
# measured as UnexpectedDefectPass under the old expectation (plan-013
# evidence/h0-transition). Historical plan-006/012 records stay frozen.
FAMILIES["D17"]["oracle"] = oracle("D17", [
    A("D17.refuse-without-mutation", "CORRECT: an unsupported schema_version is refused before the file is modified", all_(eq("refused", True), eq("target_unchanged", True)), ACC,
      ["accepted P1.5", "#17"], owner="#17"),
])
FAMILIES["D18"]["oracle"] = oracle("D18", [
    A("D18.refuse-unversioned-without-stamp", "CORRECT: a valid-writer store whose schema_version was removed is refused unchanged, never stamped or adopted, and keeps its rows",
      all_(eq("refused", True), eq("target_unchanged", True), eq("version_row_absent_after", True), eq("rows_preserved", True)), ACC,
      ["accepted P1.1", "accepted P1.2", "#18"], owner="#18"),
])
FAMILIES["D21"]["oracle"] = oracle("D21", [
    A("D21.identity-preserved-or-refused", "CORRECT: an iota carrying an unknown field is refused or keeps its identity", any_(eq("refused", True), eq("identity_preserved", True)), ACC,
      ["accepted P1.4", "#21"], owner="#21"),
    A("D21.refused-without-mutation", "CORRECT (plan-013 selected repair): the unknown typed field is refused, and the injected store's bytes are unchanged by the refusal",
      all_(eq("refused", True), eq("protected_unchanged", True)), ACC,
      ["accepted P1.4", "accepted P1.5", "#21"], owner="#21"),
])
FAMILIES["D22"]["oracle"] = oracle("D22", [
    A("D22.recover-from-wal", "CORRECT: a corrupt current-version snapshot falls back to the intact WAL", all_(eq("replay_ok", True), eq("replay_equals_full_wal", True)), ACC,
      ["accepted P2 cold recovery", "#22"], expect="defect", owner="#22", signature=all_(eq("wal_intact", True), eq("replay_ok", False))),
])


# ---- write -------------------------------------------------------------------------------
def write(rel, obj):
    p = ROOT / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(obj, indent=2, ensure_ascii=False) + "\n"
    p.write_text(text)
    return {"path": rel, "sha256": hashlib.sha256(text.encode()).hexdigest()}


def pin(rel):
    return {"path": rel, "sha256": hashlib.sha256((ROOT / rel).read_bytes()).hexdigest()}


families = []
for fid, f in FAMILIES.items():
    e = {"id": fid, "class": f["cls"], "title": f["title"], "sources": f["sources"]}
    if f["fixture"]:
        e["fixture"] = write(f"fixtures/{fid}.json", f["fixture"])
    if f["oracle"]:
        e["oracle"] = write(f"oracles/{fid}.json", f["oracle"])
    if f["owner"]:
        e["owner"] = f["owner"]
    if f["historical"]:
        e["historical"] = f["historical"]
    families.append(e)

# ---- cells (explicit enumeration) --------------------------------------------------------
cells = []


def cell(fam, backend, surface, stage, set="main", mandatory=True, plan="evaluate", reason=None, historical_status=None):
    c = {"id": f"{fam}.{set}/{backend}/{surface}/{stage}", "family": fam, "set": set, "backend": backend, "surface": surface, "stage": stage, "mandatory": mandatory, "plan": plan}
    if reason:
        c["reason"] = reason
    if historical_status:
        c["historical_status"] = historical_status
    cells.append(c)
    return c["id"]


SEED = ["I1", "I2", "G1", "P1", "P2", "X1", "N1", "F1"]
for fam in SEED:
    for b in ["sqlite", "git"]:
        for st in ["live", "reopen", "rebuild"]:
            cell(fam, b, "library", st)
cell("P2", "git", "library", "full-wal")
for fam in ["G2", "X2"]:
    for b in ["sqlite", "git"]:
        for st in ["live", "reopen"]:
            cell(fam, b, "library", st, set="calibration")
    reason = {
        "G2": "ADR 0007 R4: cross-object rules such as G3 same_kind are deliberately not enforced on generic writes; there is no accepted target to evaluate",
        "X2": "no cross-app link capability exists or is accepted; the refusal oracle is calibration only",
    }[fam]
    cell(fam, "none", "library", "record", set="target", mandatory=False, plan="unsupported", reason=reason)
for fam in ["A8", "A9"]:
    for b in ["sqlite", "git"]:
        for st in ["live", "reopen"]:
            cell(fam, b, "library", st, set="calibration")
cell("A8", "none", "library", "record", set="target", mandatory=False, plan="accepted-unimplemented",
     reason="accepted plan-008 AD-1/AD-3/AD-8 participation is unimplemented: pim-core model.rs::Op has no participation operation, so there is nothing to run")
for b in ["sqlite", "git"]:
    cell("A9", b, "library", "live", set="target")
for fam in ["P1", "P2", "X1"]:
    for b in ["sqlite", "git"]:
        cell(fam, b, "library", "replay-exact")
for fam in ["P2", "X1"]:
    for s in ["a-then-b", "b-then-a", "duplicate-exchange", "rejected-push-retry"]:
        cell(fam, "git", "library", f"sync:{s}")
cell("D17", "sqlite", "library", "admission")
cell("D18", "sqlite", "library", "admission")
cell("D21", "sqlite", "library", "decode")
cell("D22", "git", "library", "recovery")
for n in [14, 15, 16, 19, 20]:
    cell(f"D{n}", "none", "library", "record", mandatory=False, plan="not-run",
         reason=f"bounded H0 profile: only D17/D18/D21/D22 companions are freshly measured; #{n} keeps its plan-006 measurement and owner ({DEF[n]['repair_lane']})",
         historical_status="historical-measured/current-not-run")
# Surfaces (Issue 4.1).
for fam in ["I1", "G1", "P1"]:
    for b in ["sqlite", "git"]:
        cell(fam, b, "cli", "reopen")
cell("RF", "sqlite", "rust-facade", "suite")
cell("RF", "git", "rust-facade", "suite")
cell("RF", "none", "node-runtime", "record", mandatory=False, plan="not-run", reason="bounded profile: no Node toolchain/addon build is installed or required; Rust facade tests are not Node runtime evidence")
cell("RF", "none", "python-runtime", "record", mandatory=False, plan="not-run", reason="bounded profile: no Python extension build/install is required; Rust facade tests are not Python runtime evidence")

RF_SRC = ["crates/pim-node/tests/{roundtrip,verbs_roundtrip,app_verbs}.rs"]
RF = lambda id, d, c, b: A(id, d, c, CAL, RF_SRC, backends=[b], surfaces=["rust-facade"])
rf_oracle = oracle("RF", [
    RF("RF.sqlite-suite", "the retained facade selector exited 0 with no failures; SQLite-scoped facade tests passed (older Facade is SQLite-only)", all_(
        eq("exit", 0), eq("failed_total", 0), eq("tests.roundtrip", "ok"), eq("tests.roundtrip_edge_and_bad_input", "ok"),
        eq("tests.verbs_roundtrip_sqlite", "ok"), eq("tests.verbs_roundtrip_init_and_app", "ok"), eq("tests.verbs_roundtrip_error_codes", "ok"),
        eq("tests.app_verbs_create_claim_ready_close", "ok"), eq("targets.app_verbs.passed", 5), eq("targets.roundtrip.passed", 2)), "sqlite"),
    RF("RF.git-suite", "the binding-neutral Pim facade passed its Git roundtrip (the only Git-scoped facade test)", all_(
        eq("exit", 0), eq("failed_total", 0), eq("tests.verbs_roundtrip_git", "ok"), eq("targets.verbs_roundtrip.passed", 4)), "git"),
])
family_rf = {"oracle": write("oracles/RF.json", rf_oracle), "id": "RF", "class": "calibration", "title": "Surface inventory only (not an app or semantic capability): existing Rust binding-facade tests labelled rust-facade, plus native Node/Python runtime cells", "sources": ["crates/pim-node/tests/{roundtrip,verbs_roundtrip,app_verbs}.rs"]}
families.append(family_rf)

STREAMS = []
if (ROOT / "streams/pxx-valid.jsonl").exists():
    STREAMS.append({"id": "PXX", "iotas": pin("streams/pxx-valid.jsonl"), "labels": pin("streams/pxx-valid.labels.json"), "families": ["P1", "P2", "X1"]})

ids = [c["id"] for c in cells]
profiles = [
    {"name": "h0-bootstrap", "description": "every enumerated cell (bootstrap completeness profile)", "cells": ids},
    {"name": "current-format-safety", "description": "trusted admission/decode/recovery: certification must REFUSE while #22 remains (#17/#18/#21 repaired by plan-013)",
     "cells": ["D17.main/sqlite/library/admission", "D18.main/sqlite/library/admission", "D21.main/sqlite/library/decode", "D22.main/git/library/recovery"]},
    {"name": "safe-opening-identity", "description": "narrow repaired profile (plan-013): SQLite safe admission (#17/#18) and unknown-typed-field refusal (#21) only; NOT whole current-format safety",
     "cells": ["D17.main/sqlite/library/admission", "D18.main/sqlite/library/admission", "D21.main/sqlite/library/decode"]},
    {"name": "accepted-deletion-semantics", "description": "accepted tombstone-is-not-completion target: certification must REFUSE (accepted-unimplemented)",
     "cells": ["A9.target/sqlite/library/live", "A9.target/git/library/live"]},
]
manifest = {
    "schema": "pim-regression-manifest/v1",
    "corpus": "h0-bootstrap",
    "source_index": pin("source-index.json"),
    "families": families,
    "streams": STREAMS,
    "cells": cells,
    "profiles": profiles,
}
(ROOT / "manifest.json").write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n")
print(f"families={len(families)} cells={len(cells)} mandatory={sum(c['mandatory'] for c in cells)} streams={len(STREAMS)}")
