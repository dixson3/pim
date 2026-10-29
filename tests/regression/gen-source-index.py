# One-off generator for tests/regression/source-index.json (run via `uv run`).
# Reads committed bytes at the pinned base via `git show`, never the working tree.
import hashlib, json, subprocess

BASE = "5145a63ea3999f41e9c441c55b6227aa1d24d8ec"
PLAN = "docs/plans/plan-012-james-dixson-d1af33"
PRIMARY = "/Users/james/workspace/dixson3/pim"


def blob(path):
    return subprocess.run(["git", "show", f"{BASE}:{path}"], capture_output=True, check=True).stdout


def sha(path):
    return hashlib.sha256(blob(path)).hexdigest()


def entry(path, role):
    return {"path": path, "sha256": sha(path), "role": role}


sources = [
    ("crates/pim-core/src/model.rs", "Iota/Op/Node shapes; canonical_bytes, content_id and derived node/edge/ref ids"),
    ("crates/pim-core/src/ids.rs", "NodeId/EdgeId/RefId hex encoding; Namespace/ReplicaId/ActorId"),
    ("crates/pim-core/src/journal.rs", "Journal trait; replay order (lamport, replica)"),
    ("crates/pim-core/src/store.rs", "Store::open/rebuild/apply transactional validation; Mutation"),
    ("crates/pim-core/src/merge.rs", "Projection fold and edge indexes"),
    ("crates/pim-core/src/lib.rs", "SCHEMA_VERSION = 1 (envelope/on-disk)"),
    ("crates/pim-core/src/appspec.rs", "AppSpec TOML shape, validation and check_create/check_op"),
    ("crates/pim-core/src/appspec/readiness.rs", "Readiness semantics (tombstone counts as satisfied — A9 gap)"),
    ("crates/pim-core/src/gate.rs", "Gate spec and resolution"),
    ("crates/pim-sqlite/src/lib.rs", "SQLite schema, meta.schema_version recognition, op JSON decode"),
    ("crates/pim-git/src/lib.rs", "Git WAL/snapshot refs, chunk magic/version/codec, meta.json formats"),
    ("crates/pim-git/src/sync.rs", "Git fetch/integrate/push-rebase sync"),
    ("crates/pim-app/src/store.rs", "Store URI parsing, ambient discovery, open_uri create/existing"),
    ("crates/pim-app/src/context.rs", "Context::enter_user effective binding/spec resolution"),
    ("crates/pim-app/src/config.rs", "_config namespace: appspec/binding/settings nodes, spec_hash, codec"),
    ("crates/pim-app/src/envelope.rs", "JSON envelope shape and exit codes"),
    ("crates/pim-app/src/init.rs", "Shipped AppSpecs embedded byte-equal to apps/*.toml"),
    ("crates/pim-app/src/appcmd.rs", "[[commands]] runner (app command entry point)"),
    ("crates/pim-cli/src/main.rs", "CLI entry point"),
    ("crates/pim-node/src/facade.rs", "Older SQLite-only Facade"),
    ("crates/pim-node/src/facade/verbs.rs", "Binding-neutral Pim facade (both backends)"),
    ("crates/pim-node/src/binding.rs", "Node addon binding (runtime not exercised here)"),
    ("crates/pim-py/src/lib.rs", "Python binding (runtime not exercised here)"),
    ("apps/issue.toml", "Shipped issue AppSpec"),
    ("apps/guidance.toml", "Shipped guidance AppSpec"),
    ("apps/provenance.toml", "Shipped provenance AppSpec"),
]
authority = [
    ("docs/adr/0001-journal-is-truth.md", "accepted"),
    ("docs/adr/0002-content-hash-ids-and-namespaces.md", "accepted"),
    ("docs/adr/0004-first-class-edges.md", "accepted"),
    ("docs/adr/0006-storage-backends.md", "accepted"),
    ("docs/adr/0007-appspec-rule-layer.md", "accepted"),
    ("docs/adr/0013-external-references-and-resolution-boundary.md", "accepted"),
    ("docs/plans/plan-008-james-dixson-c340b7/design/operator-decisions.md", "accepted"),
    ("docs/plans/plan-009-james-dixson-5e14fc/design/operator-decisions.md", "accepted"),
]
P006 = "docs/plans/plan-006-james-dixson-f3ddb6/probes/tests/"
defects = {
    14: (["baseline.rs::ei004"], "valid-writer replay of a hand-built same-ID EdgeAdd with changed destination", "H1 stable-edge plan (#28) admissibility/index disposition"),
    15: (["baseline.rs::lc045"], "merge of two valid replicas producing a parent-child cycle", "deterministic dependency readiness lane (#15/#16)"),
    16: (["baseline.rs::ei017"], "merge of two valid replicas producing a blocks cycle", "deterministic dependency readiness lane (#15/#16)"),
    17: (["compatibility.rs::cm002_sqlite_version"], "hand-injected meta.schema_version row (not produced by a valid writer)", "safe opening and decoding lane (#17/#18/#21)"),
    18: (["compatibility.rs::cm002_sqlite_version"], "hand-built SQLite file with no version row", "safe opening and decoding lane (#17/#18/#21)"),
    19: (["compatibility.rs::cm003_sqlite_unknown_op", "compatibility.rs::cm003_git_unknown", "compatibility.rs::cm005_git_sync"], "hand-injected undecodable iota rows / chunks", "journal admission, sync and cold recovery lane (#19/#20/#22)"),
    20: (["compatibility.rs::cm005_git_sync"], "hand-injected newer WAL meta.json version", "journal admission, sync and cold recovery lane (#19/#20/#22)"),
    21: (["compatibility.rs::cm003_sqlite_unknown_field"], "hand-injected unknown field in a stored op", "safe opening and decoding lane (#17/#18/#21)"),
    22: (["compatibility.rs::cm004_git_versions"], "hand-injected corrupt current-version snapshot payload with an intact WAL", "journal admission, sync and cold recovery lane (#19/#20/#22)"),
}
fresh = {17, 21, 22}
defect_rows = []
for n, (probes, prov, lane) in defects.items():
    with open(f"{PRIMARY}/{PLAN}/references/defect-{n}.json") as f:
        d = json.load(f)
    defect_rows.append({
        "family": f"D{n}", "issue": n, "url": d["url"], "title": d["title"],
        "upstream_state_at_planning": d["state"],
        "record": entry(f"{PLAN}/references/defect-{n}.json", "full issue body snapshot"),
        "historical_probes": [{"path": P006 + p.split("::")[0], "fn": p.split("::")[1], "sha256": sha(P006 + p.split("::")[0])} for p in probes],
        "input_provenance": prov,
        "current_status": "fresh-companion-required" if n in fresh else "historical-measured/current-not-run",
        "repair_lane": lane,
    })
frozen = f"{PLAN}/references/frozen-source-hashes.json"
out = {
    "schema": "pim-regression-source-index/v1",
    "pinned_commit": BASE,
    "hash": "sha256 of the committed blob at pinned_commit",
    "production_sources": [entry(p, r) for p, r in sources],
    "authority_sources": [entry(p, a) | {"authority": a} for p, a in authority],
    "frozen_evidence_inventory": entry(frozen, "363 frozen plan-007/008/009 file hashes at baseline 098ee943; preserved byte-for-byte"),
    "frozen_evidence_file_count": len(json.loads(blob(frozen))["files"]),
    "defects": defect_rows,
}
print(json.dumps(out, indent=2, ensure_ascii=False))
