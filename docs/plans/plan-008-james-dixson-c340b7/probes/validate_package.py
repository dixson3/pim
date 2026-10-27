# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""plan-008 decision-package validator (Issue 3.2; stdlib only).

Usage (from anywhere; the bundle is resolved from this file's location unless --bundle is given):

  uv run --no-project probes/validate_package.py --section coverage|evidence|comparison|report|all
  uv run --no-project probes/validate_package.py --write-comparison     (regenerate the computed
        parts of evidence/comparison.json, keeping its curated parts, then validate everything)

Sections
  coverage    #23 question groups, NB-1..NB-6, plan-007 handoff questions and every mapped
              requirement id carry a disposition and resolve to scenarios with results or to an
              explicit proposed-contract / deferred resolution; every family x candidate cell has a
              disposition; every `tested` cell has a result for every frozen assertion of its
              family; every `unsupported` cell is explained in comparison.json.
  evidence    evidence/<suite>.json conform to capture/evidence-schema.json (checked in stdlib);
              result ids unique across suites and carry their suite prefix; evidence_hash
              recomputed; layer/verdict rules (proposed-contract <=> proposed, never pass;
              shipped candidates are current-library, model candidates candidate-model); frozen
              oracle text and family; counts; negative controls rejected their flipped
              expectation; mandatory measurements; F-00 controls never candidate evidence; frozen
              oracle unchanged unless amended.
  comparison  evidence/comparison.json records the sha256 of every evidence and frozen input file,
              the source revision, and a cell accounting identical to the evidence; every
              unsupported / not-run / conflict / fail result is explained exactly once with a
              valid kind; costs cite existing results.
  report      design/lifecycle-adr.md and design/decision-package.md: OKF frontmatter, ADR status
              proposed, machine-checkable citations (see CITATION CONVENTION), no untagged result
              ids, matrix/kind tables equal comparison.json, handoff obligations present;
              capture/contracts.md citations resolve and its clause accounting is consistent.

CITATION CONVENTION (design/*.md)
  [measured: R-...]        current-library result with verdict pass (shipped behaviour)
  [model: R-...]           candidate-model result with verdict pass (bundle model, NOT shipped)
  [gap: R-...]             any result whose verdict is unsupported / not-run / conflict / fail
  [control: R-...]         an F-00 known-defect control (never evidence for/against a candidate)
  [implemented: ID]        a contract clause tagged [implemented]
  [candidate-model: ID]    a contract clause tagged [candidate-model]
  [proposed: ID]           a contract clause tagged [proposed] (never a pass)
  [contract: ID]           any defined contract clause
  [supplemental: R-...]    a SUPPLEMENTAL result (see below); the only tag that may cite one
  Several ids may be listed, comma separated.

SUPPLEMENTAL RESULTS (parent review PR-1)
  A result whose setup the frozen scenario does not grant is supplemental: its result id has a
  `-supp-` segment AND its note starts with `supplemental:` (both or neither - a mismatch is an
  error, so a relabelled supplemental is detectable). A supplemental result never counts toward a
  frozen assertion's coverage, a `tested` cell, a mandatory measurement or the matrix/oracle
  outcome accounting (comparison.json lists it under `supplemental_result_ids`); its assertion
  must also carry a non-supplemental result for the same candidate; it may be cited only as
  [supplemental: ...] (never measured/model/gap/control); a declared_costs row citing one must set
  `"supplemental": true`. Clause ids are defined in capture/contracts.md or
  in the ADR as `**ID [tag]**`. A result id outside a citation tag is an error.

Exit status: 0 ok, 1 validation failure, 2 usage error. MIT, James Dixson.
"""

from __future__ import annotations

import argparse
import fnmatch
import hashlib
import json
import re
import subprocess
import sys
from collections import Counter, defaultdict
from pathlib import Path

DEFAULT_BUNDLE = Path(__file__).resolve().parent.parent

CANDIDATES = ["baseline", "V-shipped", "V-rich", "P", "D", "C-derived", "C-register"]
SHIPPED = {"baseline", "V-shipped"}
LAYERS = ["current-library", "candidate-model", "proposed-contract"]
VERDICTS = ["pass", "fail", "unsupported", "not-run", "conflict", "proposed"]
NON_PASS = {"fail", "unsupported", "not-run", "conflict"}
DISPOSITIONS = {"tested", "proposed-contract", "unsupported", "not-applicable", "deferred"}
EXPLANATION_KINDS = {"library-limitation", "unmet-adoption-requirement", "by-design", "not-a-capability"}
SECTIONS = ["coverage", "evidence", "comparison", "report"]
HASH_FIELDS = ("result_id", "scenario", "candidate", "layer", "expected", "observed", "verdict")
FROZEN_INPUTS = [
    "capture/scenarios.json",
    "capture/coverage.json",
    "capture/evidence-schema.json",
    "capture/oracle-amendments.md",
    "capture/contracts.md",
    "probes/suites.json",
]
ADR = "design/lifecycle-adr.md"
PACKAGE = "design/decision-package.md"
COMPARISON = "evidence/comparison.json"
RESULT_ID_RE = re.compile(r"\bR-(?:B|V|PD|C|H)-[A-Za-z0-9]+(?:-[A-Za-z0-9]+)*")
CITE_RE = re.compile(
    r"\[(measured|model|gap|control|supplemental|implemented|candidate-model|proposed|contract):\s*([^\]]+)\](?!\()"
)
CLAUSE_DEF_RE = re.compile(r"\*\*([A-Z]{2,}-[0-9]+[a-z]?) \[(implemented|candidate-model|proposed)\]\*\*")
CLAUSE_ID_RE = re.compile(r"^[A-Z]{2,}-[0-9]+[a-z]?$")
HANDOFF_ISSUES = ["#24", "#25", "#8", "#26", "#27", "#28", "#29", "#30"]
SUPP_ID_RE = re.compile(r"-supp(-|$)")
SUPP_NOTE_PREFIX = "supplemental:"


# --------------------------------------------------------------------------- helpers

def canonical(v) -> str:
    return json.dumps(v, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def evidence_hash(r: dict) -> str:
    return hashlib.sha256(canonical({k: r.get(k) for k in HASH_FIELDS}).encode("utf-8")).hexdigest()


def sha256_file(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def supp_id(r: dict) -> bool:
    return bool(SUPP_ID_RE.search(r.get("result_id") or ""))


def supp_note(r: dict) -> bool:
    return (r.get("note") or "").startswith(SUPP_NOTE_PREFIX)


def is_supplemental(r: dict) -> bool:
    """Either marker makes a result supplemental (fail-safe: it then never counts)."""
    return supp_id(r) or supp_note(r)


class Ctx:
    """Loaded bundle plus an error sink per section."""

    def __init__(self, bundle: Path, use_git: bool | None = None):
        self.bundle = bundle.resolve()
        self.errors: dict[str, list[str]] = defaultdict(list)
        self.use_git = self._git_available() if use_git is None else use_git
        self._cache: dict[str, object] = {}

    # -- loading
    def path(self, rel: str) -> Path:
        return self.bundle / rel

    def json(self, rel: str):
        if rel not in self._cache:
            p = self.path(rel)
            try:
                self._cache[rel] = json.loads(p.read_text(encoding="utf-8"))
            except FileNotFoundError:
                self._cache[rel] = None
            except json.JSONDecodeError as e:
                self._cache[rel] = None
                self.err("evidence", f"{rel}: invalid JSON ({e})")
        return self._cache[rel]

    def text(self, rel: str) -> str | None:
        p = self.path(rel)
        return p.read_text(encoding="utf-8") if p.exists() else None

    def err(self, section: str, msg: str):
        self.errors[section].append(msg)

    def _git_available(self) -> bool:
        try:
            out = subprocess.run(["git", "-C", str(self.bundle), "rev-parse", "--is-inside-work-tree"],
                                 capture_output=True, text=True, timeout=20)
            return out.returncode == 0 and out.stdout.strip() == "true"
        except (OSError, subprocess.SubprocessError):
            return False

    def git(self, *args: str) -> str | None:
        try:
            out = subprocess.run(["git", "-C", str(self.bundle), *args], capture_output=True, timeout=60)
        except (OSError, subprocess.SubprocessError):
            return None
        return out.stdout.decode("utf-8", "replace") if out.returncode == 0 else None

    def git_bytes(self, *args: str) -> bytes | None:
        try:
            out = subprocess.run(["git", "-C", str(self.bundle), *args], capture_output=True, timeout=60)
        except (OSError, subprocess.SubprocessError):
            return None
        return out.stdout if out.returncode == 0 else None

    # -- derived views
    @property
    def scenarios(self) -> dict:
        return self.json("capture/scenarios.json") or {}

    @property
    def coverage(self) -> dict:
        return self.json("capture/coverage.json") or {}

    @property
    def suites(self) -> dict:
        return self.json("probes/suites.json") or {"suites": []}

    def evidence_files(self) -> list[tuple[str, dict]]:
        out = []
        for s in self.suites.get("suites", []):
            rel = s.get("evidence")
            data = self.json(rel) if rel else None
            out.append((rel, data))
        return out

    def results(self) -> list[dict]:
        if "_results" not in self._cache:
            rs = []
            for _rel, data in self.evidence_files():
                if isinstance(data, dict):
                    rs.extend(r for r in data.get("results", []) if isinstance(r, dict))
            self._cache["_results"] = rs
        return self._cache["_results"]

    def frozen_results(self) -> list[dict]:
        """Results that may count toward the frozen oracle (supplemental ones excluded)."""
        return [r for r in self.results() if not is_supplemental(r)]

    def by_id(self) -> dict[str, dict]:
        if "_by_id" not in self._cache:
            self._cache["_by_id"] = {r.get("result_id"): r for r in self.results()}
        return self._cache["_by_id"]

    def scenario_map(self) -> dict[str, dict]:
        return {s["id"]: s for s in self.scenarios.get("scenarios", []) if isinstance(s, dict) and "id" in s}

    def families(self) -> list[dict]:
        return [f for f in self.scenarios.get("families", []) if isinstance(f, dict)]

    def comparison(self) -> dict | None:
        return self.json(COMPARISON)


# --------------------------------------------------------------------------- JSON schema (subset)

def schema_errors(inst, schema: dict, root: dict, where: str) -> list[str]:
    """Validate the JSON-Schema subset used by capture/evidence-schema.json."""
    errs: list[str] = []
    if "$ref" in schema:
        ref = schema["$ref"]
        if not ref.startswith("#/"):
            return [f"{where}: unsupported $ref {ref}"]
        node = root
        for part in ref[2:].split("/"):
            node = node[part]
        errs += schema_errors(inst, node, root, where)
    if "type" in schema:
        t = schema["type"]
        ok = {
            "object": isinstance(inst, dict),
            "array": isinstance(inst, list),
            "string": isinstance(inst, str),
            "integer": isinstance(inst, int) and not isinstance(inst, bool),
            "boolean": isinstance(inst, bool),
            "number": isinstance(inst, (int, float)) and not isinstance(inst, bool),
        }.get(t, True)
        if not ok:
            return errs + [f"{where}: expected {t}"]
    if "enum" in schema and inst not in schema["enum"]:
        errs.append(f"{where}: {inst!r} not in {schema['enum']}")
    if "const" in schema and inst != schema["const"]:
        errs.append(f"{where}: {inst!r} != const {schema['const']!r}")
    if isinstance(inst, str):
        if "pattern" in schema and not re.search(schema["pattern"], inst):
            errs.append(f"{where}: {inst!r} does not match {schema['pattern']}")
        if "minLength" in schema and len(inst) < schema["minLength"]:
            errs.append(f"{where}: shorter than {schema['minLength']}")
    if isinstance(inst, (int, float)) and not isinstance(inst, bool) and "minimum" in schema:
        if inst < schema["minimum"]:
            errs.append(f"{where}: {inst} < minimum {schema['minimum']}")
    if isinstance(inst, list):
        if "minItems" in schema and len(inst) < schema["minItems"]:
            errs.append(f"{where}: fewer than {schema['minItems']} items")
        if "items" in schema:
            for i, item in enumerate(inst):
                errs += schema_errors(item, schema["items"], root, f"{where}[{i}]")
    if isinstance(inst, dict):
        for req in schema.get("required", []):
            if req not in inst:
                errs.append(f"{where}: missing required {req!r}")
        props = schema.get("properties", {})
        for k, v in inst.items():
            if k in props:
                errs += schema_errors(v, props[k], root, f"{where}.{k}")
            else:
                ap = schema.get("additionalProperties", True)
                if ap is False:
                    errs.append(f"{where}: unexpected property {k!r}")
                elif isinstance(ap, dict):
                    errs += schema_errors(v, ap, root, f"{where}.{k}")
            if "propertyNames" in schema:
                errs += schema_errors(k, schema["propertyNames"], root, f"{where}<key {k}>")
    for sub in schema.get("allOf", []):
        errs += schema_errors(inst, sub, root, where)
    if "if" in schema:
        if not schema_errors(inst, schema["if"], root, where):
            if "then" in schema:
                errs += schema_errors(inst, schema["then"], root, where)
        elif "else" in schema:
            errs += schema_errors(inst, schema["else"], root, where)
    if "not" in schema and not schema_errors(inst, schema["not"], root, where):
        errs.append(f"{where}: matches a forbidden schema ({schema['not'].get('description', 'not')})"
                    if isinstance(schema["not"], dict) else f"{where}: matches forbidden schema")
    if "oneOf" in schema:
        n = sum(1 for sub in schema["oneOf"] if not schema_errors(inst, sub, root, where))
        if n != 1:
            errs.append(f"{where}: matches {n} oneOf branches (need exactly 1)")
    return errs


# --------------------------------------------------------------------------- classification

KIND_TOKEN_RE = re.compile(
    r"(library-limitation|unmet-adoption-requirement|by-design|torn-state-exposure|not-a-[a-z]+-capability)"
)


def note_subkind(r: dict) -> str:
    """The limitation label a suite wrote into a non-pass result's note (first occurrence)."""
    note = r.get("note", "") or ""
    m = KIND_TOKEN_RE.search(note)
    if m:
        return m.group(1)
    if r.get("family") == "F-00":
        if note.startswith("meta-assertion"):
            return "control-meta-assertion"
        if note.startswith("not re-run"):
            return "known-defect-control-not-rerun"
    if "measured in the" in note and "suite" in note:
        return "assertion-measured-in-other-suite"
    return "unlabelled"


def kind_of(subkind: str) -> str | None:
    if subkind in ("library-limitation", "known-defect-control-not-rerun"):
        return "library-limitation"
    if subkind == "unmet-adoption-requirement":
        return "unmet-adoption-requirement"
    if subkind in ("by-design", "torn-state-exposure", "control-meta-assertion"):
        return "by-design"
    if subkind.startswith("not-a-") or subkind == "assertion-measured-in-other-suite":
        return "not-a-capability"
    return None


# --------------------------------------------------------------------------- comparison builder

def oracle_assertions(ctx: Ctx, family: str) -> list[str]:
    out = []
    for s in ctx.scenarios.get("scenarios", []):
        if s.get("family") == family:
            out += [o["id"] for o in s.get("oracle", [])]
    return out


def cell_record(ctx: Ctx, family: str, cand: str, disp: dict, rs_all: list[dict]) -> dict:
    asserts = oracle_assertions(ctx, family)
    rs = [r for r in rs_all if not is_supplemental(r)]
    supp = sorted(r["result_id"] for r in rs_all if is_supplemental(r))
    per_a: dict[str, list[str]] = defaultdict(list)
    for r in rs:
        a = (r.get("expected") or {}).get("assertion")
        per_a[a].append(r["verdict"])
    with_result = [a for a in asserts if a in per_a]
    return {
        "family": family,
        "candidate": cand,
        "disposition": disp.get("disposition"),
        "results": len(rs),
        "by_verdict": dict(sorted(Counter(r["verdict"] for r in rs).items())),
        "by_layer": dict(sorted(Counter(r["layer"] for r in rs).items())),
        "result_ids": sorted(r["result_id"] for r in rs),
        "supplemental_result_ids": supp,
        "oracle_outcome": {
            "frozen_assertions": len(asserts),
            "assertions_with_result": len(with_result),
            "assertions_all_pass": sum(1 for a in with_result if all(v == "pass" for v in per_a[a])),
            "assertions_with_unsupported": sum(1 for a in with_result if "unsupported" in per_a[a]),
            "assertions_with_not_run": sum(1 for a in with_result if "not-run" in per_a[a]),
            "assertions_with_conflict_or_fail": sum(
                1 for a in with_result if {"conflict", "fail"} & set(per_a[a])),
        },
    }


def explanation_text(texts: dict, fam: str, cand: str, sk: str) -> str:
    """Curated text: family-specific key first, then candidate-level key."""
    return texts.get(f"{fam}|{cand}|{sk}") or texts.get(f"{cand}|{sk}") or ""


def find_costs(o):
    if isinstance(o, dict):
        c = o.get("cost")
        if isinstance(c, dict) and "journal_writes" in c:
            yield c
        for v in o.values():
            yield from find_costs(v)
    elif isinstance(o, list):
        for v in o:
            yield from find_costs(v)


def computed_parts(ctx: Ctx) -> dict:
    cov = ctx.coverage
    results = ctx.results()
    by_cell: dict[tuple[str, str], list[dict]] = defaultdict(list)
    for r in results:
        by_cell[(r["family"], r["candidate"])].append(r)

    evidence_files = {}
    revs = set()
    for rel, data in ctx.evidence_files():
        if not isinstance(data, dict):
            continue
        revs.add(data.get("source_revision"))
        evidence_files[rel] = {
            "sha256": sha256_file(ctx.path(rel)),
            "suite": data.get("suite"),
            "issue": data.get("issue"),
            "results": len(data.get("results", [])),
            "negative_controls": len(data.get("negative_controls", [])),
            "evidence_hash_set_sha256": hashlib.sha256(
                "\n".join(sorted(r["evidence_hash"] for r in data.get("results", []))).encode()).hexdigest(),
        }
    inputs = {rel: sha256_file(ctx.path(rel)) for rel in FROZEN_INPUTS if ctx.path(rel).exists()}

    matrix, controls = [], []
    for fc in cov.get("family_candidate", []):
        for cand in CANDIDATES:
            disp = fc.get("candidates", {}).get(cand, {})
            rec = cell_record(ctx, fc["family"], cand, disp, by_cell.get((fc["family"], cand), []))
            (controls if fc["family"] == "F-00" else matrix).append(rec)

    groups: dict[tuple, list[str]] = defaultdict(list)
    for r in results:
        if r["verdict"] in NON_PASS:
            sk = note_subkind(r)
            groups[(r["family"], r["candidate"], kind_of(sk) or "unclassified", sk, r["verdict"])].append(
                r["result_id"])
    texts = (ctx.comparison() or {}).get("explanation_texts") or {}
    explanations = []
    for i, (key, ids) in enumerate(sorted(groups.items()), start=1):
        fam, cand, kind, sk, verdict = key
        explanations.append({
            "id": f"X-{i:03d}", "family": fam, "candidate": cand, "verdict": verdict, "kind": kind,
            "subkind": sk, "explanation": explanation_text(texts, fam, cand, sk), "result_ids": sorted(ids),
        })

    totals = {}
    for cand in CANDIDATES:
        rs = [r for r in results if r["candidate"] == cand]
        sem = [r for r in rs if r["family"] != "F-00" and not is_supplemental(r)]
        totals[cand] = {
            "results": len(rs),
            "semantic_results": len(sem),
            "supplemental_results": sum(1 for r in rs if is_supplemental(r)),
            "by_verdict_semantic": dict(sorted(Counter(r["verdict"] for r in sem).items())),
            "by_layer": dict(sorted(Counter(r["layer"] for r in rs).items())),
        }

    observed_costs = []
    for r in sorted(results, key=lambda x: x["result_id"]):
        for c in find_costs(r.get("observed")):
            observed_costs.append({
                "candidate": r["candidate"], "layer": r["layer"], "verdict": r["verdict"],
                "result_id": r["result_id"], "user_intent": c.get("user_intent"),
                "journal_writes": c.get("journal_writes"),
            })

    return {
        "source_revision": sorted(x for x in revs if x)[0] if len(revs) == 1 else sorted(str(x) for x in revs),
        "inputs_sha256": inputs,
        "evidence_files": evidence_files,
        "totals": totals,
        "matrix": matrix,
        "controls": controls,
        "explanations": explanations,
        "observed_costs": observed_costs,
    }


COMPUTED_KEYS = ["source_revision", "inputs_sha256", "evidence_files", "totals", "matrix", "controls",
                 "explanations", "observed_costs"]


def write_comparison(ctx: Ctx) -> None:
    existing = ctx.comparison()
    if not isinstance(existing, dict):
        raise SystemExit("write-comparison: evidence/comparison.json with its curated parts must exist")
    comp = computed_parts(ctx)
    out = {k: v for k, v in existing.items() if k not in COMPUTED_KEYS}
    for k in COMPUTED_KEYS:
        out[k] = comp[k]
    ctx.path(COMPARISON).write_text(json.dumps(out, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    ctx._cache.pop(COMPARISON, None)


# --------------------------------------------------------------------------- coverage section

def check_coverage(ctx: Ctx):
    E = lambda m: ctx.err("coverage", m)  # noqa: E731
    cov, sc = ctx.coverage, ctx.scenarios
    if not cov:
        E("capture/coverage.json missing or empty")
        return
    smap = ctx.scenario_map()
    if not smap:
        E("capture/scenarios.json has no scenarios")
    results = ctx.frozen_results()  # supplemental results never count toward coverage
    scen_with_results = {r["scenario"] for r in results}
    vocab = set(cov.get("disposition_vocabulary", {})) or DISPOSITIONS
    frozen_keys = {(r["candidate"], (r.get("expected") or {}).get("assertion")) for r in results}
    for r in ctx.results():
        if is_supplemental(r):
            key = (r.get("candidate"), (r.get("expected") or {}).get("assertion"))
            if key not in frozen_keys:
                E(f"{r.get('result_id')}: supplemental result for {key[0]}:{key[1]} has no non-supplemental "
                  f"result for the frozen assertion (supplemental evidence never discharges it)")
    comp = ctx.comparison() or {}
    resolutions = {x.get("id"): x for x in comp.get("coverage_resolution", []) if isinstance(x, dict)}
    clauses = clause_defs(ctx)
    pkg = ctx.text(PACKAGE) or ""
    headings = {h.strip().lower() for h in re.findall(r"^#+\s+(.+)$", pkg, re.M)}

    for key, minimum in (("question_groups", 1), ("nb", 6), ("handoff_questions", 1), ("requirements", 1),
                         ("family_candidate", 1)):
        if len(cov.get(key) or []) < minimum:
            E(f"coverage.{key}: empty or fewer than {minimum} entries (empty coverage)")

    nb_ids = sorted(n.get("id") for n in cov.get("nb", []))
    if nb_ids != [f"NB-{i}" for i in range(1, 7)]:
        E(f"coverage.nb must be exactly NB-1..NB-6, found {nb_ids}")
    for n in cov.get("nb", []):
        if not n.get("scenarios"):
            E(f"{n.get('id')}: no scenarios")
        for s in n.get("scenarios", []):
            if s not in smap:
                E(f"{n.get('id')}: unknown scenario {s}")
            elif s not in scen_with_results:
                E(f"{n.get('id')}: scenario {s} has no result in evidence")
            elif n.get("id") not in smap[s].get("nb", []):
                E(f"{n.get('id')}: scenario {s} does not list it in its nb field")

    req_index = {r.get("id"): r for r in cov.get("requirements", [])}

    def check_item(kind: str, item: dict):
        iid = item.get("id", "?")
        disp = item.get("disposition")
        if disp not in vocab:
            E(f"{kind} {iid}: missing/invalid disposition {disp!r}")
            return
        if not (item.get("rationale") or "").strip():
            E(f"{kind} {iid}: empty rationale")
        for s in item.get("scenarios", []) or []:
            if s not in smap:
                E(f"{kind} {iid}: unknown scenario {s}")
        if disp == "tested":
            ss = item.get("scenarios") or []
            if not ss:
                E(f"{kind} {iid}: tested but maps to no scenario")
            for s in ss:
                if s in smap and s not in scen_with_results:
                    E(f"{kind} {iid}: tested scenario {s} has no result in evidence")
        else:
            res = resolutions.get(iid)
            if res is None:
                E(f"{kind} {iid}: disposition {disp} has no coverage_resolution entry in {COMPARISON}")
                return
            if res.get("disposition") != disp:
                E(f"{kind} {iid}: coverage_resolution disposition {res.get('disposition')} != {disp}")
            if not (res.get("rationale") or "").strip():
                E(f"{kind} {iid}: coverage_resolution has no rationale")
            sec = (res.get("decision_package_section") or "").strip().lower()
            if sec and sec not in headings:
                E(f"{kind} {iid}: decision-package section {res.get('decision_package_section')!r} not found")
            for cid in res.get("clauses", []):
                if cid not in clauses:
                    E(f"{kind} {iid}: clause {cid} not defined in contracts.md or the ADR")
            if disp == "proposed-contract" and not (res.get("clauses") or sec):
                E(f"{kind} {iid}: proposed-contract resolves to no clause and no decision-package section")
            if disp == "deferred":
                want = item.get("deferred_to")
                if not want or res.get("deferred_to") != want:
                    E(f"{kind} {iid}: deferred_to {res.get('deferred_to')!r} != coverage {want!r}")
                if not sec:
                    E(f"{kind} {iid}: deferred item not summarised in a decision-package section")

    # Requirement ids cited by a frozen scenario but missing from coverage.requirements may be
    # accounted (never silently) in comparison.json `requirement_supplements`.
    p7 = ctx.json("capture/fixtures/plan-007-requirements.json") or {}
    p7_ids = {r.get("id") for r in (p7.get("requirements", []) if isinstance(p7, dict) else p7)
              if isinstance(r, dict)}
    for sup in comp.get("requirement_supplements", []) or []:
        sid = sup.get("id")
        if sid in req_index:
            E(f"requirement_supplements {sid}: already has a coverage.json disposition")
            continue
        if sid not in p7_ids:
            E(f"requirement_supplements {sid}: not a pinned plan-007 requirement")
        cited_by = sorted(s["id"] for s in smap.values() if sid in s.get("requirements", []))
        if sorted(sup.get("scenarios", [])) != cited_by:
            E(f"requirement_supplements {sid}: scenarios {sup.get('scenarios')} != citing scenarios {cited_by}")
        check_item("requirement supplement", sup)
        req_index[sid] = sup
    for q in cov.get("question_groups", []):
        check_item("question group", q)
    for h in cov.get("handoff_questions", []):
        check_item("handoff question", h)
        for rid in h.get("requirements", []):
            if rid not in req_index:
                E(f"handoff question {h.get('id')}: requirement {rid} has no disposition in coverage.requirements")
    for r in cov.get("requirements", []):
        check_item("requirement", r)
    for b in cov.get("bd_divergences", []):
        check_item("bd divergence", b)
    for g in cov.get("named_requirement_groups", []):
        for rid in g.get("requirements", []):
            if rid not in req_index:
                E(f"named group {g.get('group')}: requirement {rid} has no disposition")
    for s in smap.values():
        for rid in s.get("requirements", []):
            if rid not in req_index:
                E(f"{s['id']}: requirement {rid} has no disposition in coverage.requirements")
        for q in s.get("question_groups", []):
            if q not in {x.get("id") for x in cov.get("question_groups", [])}:
                E(f"{s['id']}: unknown question group {q}")

    # family x candidate matrix
    fams = [f["id"] for f in ctx.families()]
    fc_index = {fc.get("family"): fc for fc in cov.get("family_candidate", [])}
    if sorted(fc_index) != sorted(fams):
        E(f"family_candidate families {sorted(fc_index)} != scenario families {sorted(fams)}")
    have = defaultdict(set)
    for r in results:
        have[(r["family"], r["candidate"])].add((r.get("expected") or {}).get("assertion"))
    unsupported_expl = {(u.get("family"), u.get("candidate")): u for u in comp.get("unsupported_cells", [])}
    for fam in fams:
        fc = fc_index.get(fam)
        if fc is None:
            continue
        for cand in CANDIDATES:
            d = (fc.get("candidates") or {}).get(cand)
            if not isinstance(d, dict) or d.get("disposition") not in vocab:
                E(f"cell {fam} x {cand}: omitted or invalid disposition")
                continue
            if not (d.get("rationale") or "").strip():
                E(f"cell {fam} x {cand}: empty rationale")
            if d["disposition"] == "tested":
                if not have.get((fam, cand)):
                    E(f"cell {fam} x {cand}: tested but has no result in evidence")
                else:
                    missing = [a for a in oracle_assertions(ctx, fam) if a not in have[(fam, cand)]]
                    if missing:
                        E(f"cell {fam} x {cand}: tested but frozen assertions without a result: {missing}")
            if d["disposition"] == "unsupported":
                u = unsupported_expl.get((fam, cand))
                if u is None:
                    E(f"cell {fam} x {cand}: unsupported but not explained in {COMPARISON} unsupported_cells")
                else:
                    if u.get("kind") not in EXPLANATION_KINDS:
                        E(f"cell {fam} x {cand}: unsupported explanation kind {u.get('kind')!r} invalid")
                    if not (u.get("explanation") or "").strip():
                        E(f"cell {fam} x {cand}: unsupported explanation empty")
    for (fam, cand) in unsupported_expl:
        d = ((fc_index.get(fam) or {}).get("candidates") or {}).get(cand) or {}
        if d.get("disposition") != "unsupported":
            E(f"unsupported_cells lists {fam} x {cand} whose coverage disposition is {d.get('disposition')}")


# --------------------------------------------------------------------------- evidence section

def check_evidence(ctx: Ctx):
    E = lambda m: ctx.err("evidence", m)  # noqa: E731
    schema = ctx.json("capture/evidence-schema.json")
    if not schema:
        E("capture/evidence-schema.json missing")
        return
    file_schema = schema["$defs"]["evidence_file"]
    smap = ctx.scenario_map()
    expect = {o["id"]: o["expect"] for s in smap.values() for o in s.get("oracle", [])}
    ncs = {c["id"]: c for c in ctx.scenarios.get("negative_controls", [])}
    seen: dict[str, str] = {}
    revs = set()
    all_nc_pass: dict[str, set] = defaultdict(set)
    suites = ctx.suites.get("suites", [])
    if not suites:
        E("probes/suites.json lists no suites")
    for s in suites:
        rel = s.get("evidence")
        data = ctx.json(rel) if rel else None
        if not isinstance(data, dict):
            E(f"{rel}: missing evidence file for suite {s.get('suite')}")
            continue
        for m in schema_errors(data, file_schema, schema, rel):
            E(f"schema: {m}")
        rs = data.get("results", [])
        if not rs:
            E(f"{rel}: accidentally empty suite (zero results)")
        if data.get("suite") != s.get("suite"):
            E(f"{rel}: suite {data.get('suite')} != suites.json {s.get('suite')}")
        if data.get("exit") != 0:
            E(f"{rel}: recorded exit {data.get('exit')} != 0")
        revs.add(data.get("source_revision"))
        recount = {"by_verdict": Counter(), "by_layer": Counter(), "by_candidate": Counter()}
        for r in rs:
            if not isinstance(r, dict):
                continue
            rid = r.get("result_id", "?")
            if rid in seen:
                E(f"{rid}: duplicate result id ({seen[rid]} and {rel})")
            seen[rid] = rel
            if s.get("result_prefix") and not rid.startswith(s["result_prefix"]):
                E(f"{rid}: lacks suite prefix {s['result_prefix']}")
            if r.get("candidate") not in s.get("candidates", []):
                E(f"{rid}: candidate {r.get('candidate')} not declared for suite {s.get('suite')}")
            if r.get("issue") != s.get("issue"):
                E(f"{rid}: issue {r.get('issue')} != {s.get('issue')}")
            if evidence_hash(r) != r.get("evidence_hash"):
                E(f"{rid}: evidence_hash does not match its content (tampered or stale result)")
            if supp_id(r) != supp_note(r):
                E(f"{rid}: supplemental markers inconsistent (result id '-supp-' segment: {supp_id(r)}, note "
                  f"prefix '{SUPP_NOTE_PREFIX}': {supp_note(r)}); both or neither")
            layer, verdict, cand = r.get("layer"), r.get("verdict"), r.get("candidate")
            if layer == "proposed-contract" and verdict != "proposed":
                E(f"{rid}: fake pass - layer proposed-contract carries verdict {verdict} (only 'proposed' allowed)")
            if verdict == "proposed" and layer != "proposed-contract":
                E(f"{rid}: verdict proposed outside layer proposed-contract")
            if layer != "proposed-contract":
                want = "current-library" if cand in SHIPPED else "candidate-model"
                if layer != want:
                    E(f"{rid}: candidate {cand} labelled {layer}; it must be {want} "
                      f"(a candidate-model result can never be a library measurement)")
            if verdict == "fail":
                E(f"{rid}: fail verdict in committed evidence")
            sc = smap.get(r.get("scenario"))
            if sc is None:
                E(f"{rid}: unknown scenario {r.get('scenario')}")
            elif sc.get("family") != r.get("family"):
                E(f"{rid}: family {r.get('family')} != frozen {sc.get('family')}")
            exp = r.get("expected") if isinstance(r.get("expected"), dict) else {}
            a = exp.get("assertion")
            if not a or not a.startswith(f"{r.get('scenario')}."):
                E(f"{rid}: expected.assertion missing or outside its scenario")
            elif exp.get("oracle") != expect.get(a):
                E(f"{rid}: expected.oracle differs from the frozen oracle text of {a}")
            if r.get("family") == "F-00":
                if cand != "baseline":
                    E(f"{rid}: F-00 control attached to candidate {cand} (controls are never candidate evidence)")
                if verdict == "pass" and "not candidate evidence" not in (r.get("note") or ""):
                    E(f"{rid}: F-00 control pass lacks the 'not candidate evidence' label")
            if verdict in NON_PASS and kind_of(note_subkind(r)) is None:
                E(f"{rid}: {verdict} result carries no limitation kind in its note")
            for key, field in (("by_verdict", "verdict"), ("by_layer", "layer"), ("by_candidate", "candidate")):
                recount[key][r.get(field)] += 1
        counts = data.get("counts", {})
        for key, c in recount.items():
            if dict(c) != (counts.get(key) or {}):
                E(f"{rel}: counts.{key} {counts.get(key)} != recomputed {dict(c)}")
        for nc in data.get("negative_controls", []):
            cid = nc.get("control_id")
            decl = ncs.get(cid)
            if decl is None:
                E(f"{rel}: unknown negative control {cid}")
                continue
            if decl.get("assertion") != nc.get("assertion") or decl.get("family") != nc.get("family"):
                E(f"{rel}: negative control {cid} assertion/family differ from scenarios.json")
            ok = isinstance(nc.get("observed_exit"), int) and nc["observed_exit"] != 0
            if nc.get("verdict") != ("pass" if ok else "fail") or not ok:
                E(f"{rel}: negative control {cid} did not reject its flipped expectation "
                  f"(observed_exit {nc.get('observed_exit')}, verdict {nc.get('verdict')})")
            else:
                all_nc_pass[nc.get("family")].add(cid)
        if sorted(nc.get("control_id") for nc in data.get("negative_controls", [])) != sorted(
                s.get("negative_controls", [])):
            E(f"{rel}: recorded negative controls differ from suites.json declaration")
        by_id = {r.get("result_id"): r for r in rs if isinstance(r, dict)}
        for meas in s.get("measurements", []):
            acc = set(meas.get("accept", ["pass"]))
            for rid in meas.get("results", []):
                r = by_id.get(rid)
                if r is not None and is_supplemental(r):
                    E(f"mandatory measurement {meas.get('id')}: {rid} is supplemental "
                      f"(never satisfies a mandatory measurement)")
                elif r is None or r.get("verdict") not in acc:
                    E(f"mandatory measurement {meas.get('id')}: {rid} "
                      f"{'absent' if r is None else r.get('verdict')}")
    for f in ctx.families():
        if f.get("semantic") and not all_nc_pass.get(f["id"]):
            E(f"family {f['id']}: no passing expectation-flip negative control")
    if len(revs) != 1:
        E(f"evidence files disagree on source_revision: {sorted(map(str, revs))}")
    elif ctx.use_git:
        cur = (ctx.git("rev-parse", "HEAD:crates") or "").strip()
        if cur and cur not in revs:
            E(f"evidence source_revision {revs} != current HEAD:crates {cur} (stale evidence)")

    # frozen oracle: unchanged unless amended
    sc = ctx.scenarios
    if not sc.get("frozen"):
        E("capture/scenarios.json is not marked frozen")
    amend = amendment_rows(ctx)
    comp = ctx.comparison() or {}
    fo = comp.get("frozen_oracle") or {}
    cur = sha256_file(ctx.path("capture/scenarios.json")) if ctx.path("capture/scenarios.json").exists() else None
    if amend == 0:
        if fo.get("sha256") and cur != fo.get("sha256"):
            E("capture/scenarios.json differs from the frozen oracle and capture/oracle-amendments.md "
              "records no amendment")
        if ctx.use_git and fo.get("frozen_at_commit") and fo.get("path"):
            blob = ctx.git_bytes("show", f"{fo['frozen_at_commit']}:{fo['path']}")
            if blob is not None and hashlib.sha256(blob).hexdigest() != fo.get("sha256"):
                E("frozen_oracle.sha256 does not match the file at its frozen commit")
    if fo.get("amendments") is not None and fo.get("amendments") != amend:
        E(f"frozen_oracle.amendments {fo.get('amendments')} != rows in oracle-amendments.md ({amend})")


def amendment_rows(ctx: Ctx) -> int:
    txt = ctx.text("capture/oracle-amendments.md") or ""
    part = txt.split("## Amendments", 1)[-1]
    rows = [ln for ln in part.splitlines() if ln.startswith("|")]
    return max(0, len(rows) - 2)


# --------------------------------------------------------------------------- comparison section

def check_comparison(ctx: Ctx):
    E = lambda m: ctx.err("comparison", m)  # noqa: E731
    comp = ctx.comparison()
    if not isinstance(comp, dict):
        E(f"{COMPARISON} missing or invalid")
        return
    fresh = computed_parts(ctx)
    for rel, rec in (comp.get("evidence_files") or {}).items():
        p = ctx.path(rel)
        if not p.exists():
            E(f"{rel}: recorded in comparison but missing")
        elif sha256_file(p) != rec.get("sha256"):
            E(f"{rel}: sha256 differs from the one recorded in {COMPARISON} (stale evidence or comparison)")
    for rel in fresh["evidence_files"]:
        if rel not in (comp.get("evidence_files") or {}):
            E(f"{rel}: evidence file not recorded in {COMPARISON}")
    for rel, h in fresh["inputs_sha256"].items():
        if (comp.get("inputs_sha256") or {}).get(rel) != h:
            E(f"{rel}: sha256 differs from the one recorded in {COMPARISON}")
    for key in ("source_revision", "totals", "matrix", "controls", "explanations", "observed_costs"):
        if comp.get(key) != fresh[key]:
            detail = ""
            if key in ("matrix", "controls"):
                a = {(c["family"], c["candidate"]): c for c in comp.get(key) or [] if isinstance(c, dict)}
                b = {(c["family"], c["candidate"]): c for c in fresh[key]}
                diff = sorted(k for k in set(a) | set(b) if a.get(k) != b.get(k))
                detail = f" (cells differ: {diff[:6]})"
            E(f"{COMPARISON}: {key} does not equal the evidence accounting{detail}")
    if comp.get("status") != "proposed":
        E(f"{COMPARISON}: status must be 'proposed'")
    # every non-pass result explained exactly once, with a valid kind
    expl_ids = Counter()
    texts = comp.get("explanation_texts") or {}
    for x in comp.get("explanations") or []:
        if x.get("kind") not in EXPLANATION_KINDS:
            E(f"{x.get('id')}: kind {x.get('kind')!r} not in {sorted(EXPLANATION_KINDS)}")
        if not explanation_text(texts, x.get("family"), x.get("candidate"), x.get("subkind")).strip():
            E(f"{x.get('id')}: no explanation text for {x.get('candidate')}|{x.get('subkind')} in explanation_texts")
        for rid in x.get("result_ids", []):
            expl_ids[rid] += 1
            r = ctx.by_id().get(rid)
            if r is None:
                E(f"{x.get('id')}: unknown result {rid}")
            elif (r["family"], r["candidate"], r["verdict"]) != (x.get("family"), x.get("candidate"),
                                                                  x.get("verdict")):
                E(f"{x.get('id')}: {rid} family/candidate/verdict mismatch")
    for r in ctx.results():
        if r["verdict"] in NON_PASS and expl_ids.get(r["result_id"]) != 1:
            E(f"{r['result_id']}: {r['verdict']} result explained {expl_ids.get(r['result_id'], 0)} times "
              f"(must be exactly once)")
    for rid, n in expl_ids.items():
        r = ctx.by_id().get(rid)
        if r is not None and r["verdict"] not in NON_PASS:
            E(f"{rid}: verdict {r['verdict']} listed as an unmatched cell")
    # curated parts
    for u in comp.get("unsupported_cells") or []:
        for rid in u.get("result_ids", []):
            r = ctx.by_id().get(rid)
            if r is None or (r["family"], r["candidate"]) != (u.get("family"), u.get("candidate")):
                E(f"unsupported_cells {u.get('family')} x {u.get('candidate')}: bad result id {rid}")
    for cand, c in (comp.get("declared_costs") or {}).items():
        if cand not in CANDIDATES:
            E(f"declared_costs: unknown candidate {cand}")
        for row in c.get("writes_per_intent", []) + c.get("torn_state_exposure", {}).get("evidence", []):
            for rid in row.get("result_ids", []) if isinstance(row, dict) else []:
                r = ctx.by_id().get(rid)
                if r is None:
                    E(f"declared_costs {cand}: unknown result {rid}")
                elif is_supplemental(r) != bool(row.get("supplemental")):
                    E(f"declared_costs {cand}: {rid} is {'' if is_supplemental(r) else 'not '}supplemental but "
                      f"the row's 'supplemental' flag is {bool(row.get('supplemental'))}")
                elif r["candidate"] != cand and not row.get("cross_candidate"):
                    E(f"declared_costs {cand}: {rid} belongs to {r['candidate']}")
                elif row.get("basis") == "observed":
                    oc = [x for x in find_costs(r.get("observed"))]
                    if row.get("writes") is not None and not any(
                            x.get("journal_writes") == row.get("writes") for x in oc) and not any(
                            row.get("writes") == v for v in _value_writes(r)):
                        E(f"declared_costs {cand}: {rid} does not observe {row.get('writes')} writes")
    rec = comp.get("recommendation") or {}
    if not rec.get("summary") or not rec.get("uncertainty") or not rec.get("would_change_if"):
        E(f"{COMPARISON}: recommendation needs summary, uncertainty and would_change_if")


def _value_writes(r: dict) -> list:
    v = (r.get("observed") or {}).get("value")
    if not isinstance(v, dict):
        return []
    return [v[k] for k in ("writes", "config_writes", "entries_written", "node_writes", "new_w_journal_entries",
                           "entries") if k in v]


# --------------------------------------------------------------------------- report section

def frontmatter(text: str) -> dict:
    if not text.startswith("---\n"):
        return {}
    end = text.find("\n---", 4)
    if end < 0:
        return {}
    out = {}
    for ln in text[4:end].splitlines():
        m = re.match(r"^([A-Za-z_]+):\s*(.*)$", ln)
        if m:
            out[m.group(1)] = m.group(2).strip().strip("'\"")
    return out


def clause_defs(ctx: Ctx) -> dict[str, str]:
    out = {}
    for rel in ("capture/contracts.md", ADR):
        for cid, tag in CLAUSE_DEF_RE.findall(ctx.text(rel) or ""):
            out[cid] = tag
    return out


def expand_contract_ref(tok: str, ids: set[str]) -> tuple[list[str], bool]:
    """Expand the shorthand used in contracts.md; returns (expansions, is_glob)."""
    out = [tok]
    m = re.search(r"\{([^}]*)\}", tok)
    if m:
        out = [tok[:m.start()] + x.strip() + tok[m.end():] for x in m.group(1).split(",")]
    res = []
    for s in out:
        m1 = re.search(r"-([a-z])\.\.([a-z])$", s)
        m2 = re.search(r"-([a-z])/([a-z])$", s)
        if m1:
            res += [s[:m1.start()] + "-" + chr(c) for c in range(ord(m1.group(1)), ord(m1.group(2)) + 1)]
        elif m2:
            res += [s[:m2.start()] + "-" + m2.group(1), s[:m2.start()] + "-" + m2.group(2)]
        else:
            res.append(s)
    return res, any("*" in s for s in res)


def check_report(ctx: Ctx):
    E = lambda m: ctx.err("report", m)  # noqa: E731
    by_id = ctx.by_id()
    ids = set(by_id)
    clauses = clause_defs(ctx)

    # contracts.md: every cited result reference resolves; clause accounting consistent
    contracts = ctx.text("capture/contracts.md")
    if contracts is None:
        E("capture/contracts.md missing")
    else:
        for tok in re.findall(r"`(R-[^`]+)`", contracts):
            exp, glob = expand_contract_ref(tok, ids)
            for e in exp:
                if glob:
                    if not any(fnmatch.fnmatchcase(i, e) for i in ids):
                        E(f"contracts.md: {tok} matches no result id")
                elif e not in ids:
                    E(f"contracts.md: cited result {e} (from {tok}) does not exist")
        defs = CLAUSE_DEF_RE.findall(contracts)
        tags = Counter(t for _c, t in defs)
        m = re.search(r"\*\*Total \((\d+)\)\*\* \| \*\*(\d+)\*\* \| \*\*(\d+)\*\* \| \*\*(\d+)\*\*", contracts)
        if m:
            tot, imp, cm, pr = map(int, m.groups())
            if (tot, imp, cm, pr) != (len(defs), tags["implemented"], tags["candidate-model"], tags["proposed"]):
                E(f"contracts.md: clause accounting {(tot, imp, cm, pr)} != defined clauses "
                  f"{(len(defs), tags['implemented'], tags['candidate-model'], tags['proposed'])}")
        if len({c for c, _ in defs}) != len(defs):
            E("contracts.md: duplicate clause ids")

    comp = ctx.comparison() or {}
    for rel in (ADR, PACKAGE):
        txt = ctx.text(rel)
        if txt is None:
            E(f"{rel} missing")
            continue
        fm = frontmatter(txt)
        if fm.get("okf_spec") != "OKF-PLAN" or not fm.get("type") or not fm.get("description"):
            E(f"{rel}: OKF frontmatter needs type, okf_spec: OKF-PLAN and description")
        check_citations(ctx, rel, txt, by_id, clauses)
    adr = ctx.text(ADR) or ""
    fm = frontmatter(adr)
    if fm.get("type") not in ("ADR", "Decision"):
        E(f"{ADR}: frontmatter type must be ADR or Decision")
    if fm.get("status") != "proposed":
        E(f"{ADR}: frontmatter status must be 'proposed' until operator acceptance (found {fm.get('status')!r})")
    if not re.search(r"Status:\**\s*proposed", adr) or "not accepted until operator acceptance" not in adr:
        E(f"{ADR}: must state 'Status: proposed' and 'not accepted until operator acceptance'")
    if re.search(r"(?im)^\**status:?\**\s*accepted", adr):
        E(f"{ADR}: claims accepted status")
    adr_ids = [c for c, _ in CLAUSE_DEF_RE.findall(adr)]
    con_ids = {c for c, _ in CLAUSE_DEF_RE.findall(contracts or "")}
    for c in adr_ids:
        if c in con_ids:
            E(f"{ADR}: clause {c} redefines a contracts.md clause")

    pkg = ctx.text(PACKAGE) or ""
    for iss in HANDOFF_ISSUES:
        if not re.search(re.escape(iss) + r"\b", pkg):
            E(f"{PACKAGE}: no handoff obligation for {iss}")
    if not re.search(r"#7\b[^\n]*OPEN|OPEN[^\n]*#7\b", pkg) or not re.search(r"#29\b[^\n]*OPEN|OPEN[^\n]*#29\b", pkg):
        E(f"{PACKAGE}: must state that #7 and #29 remain OPEN")
    if COMPARISON.split("/")[-1] not in pkg:
        E(f"{PACKAGE}: must point to {COMPARISON} for the full explanation table")
    check_matrix_table(ctx, pkg, comp)
    check_kind_table(ctx, pkg, comp)


def check_citations(ctx: Ctx, rel: str, txt: str, by_id: dict, clauses: dict):
    """Citations inside inline code are documentation examples and are not parsed; result ids
    are forbidden everywhere outside a citation tag (code spans included)."""
    E = lambda m: ctx.err("report", m)  # noqa: E731
    prose = re.sub(r"`[^`\n]*`", "", txt)
    for tag, body in CITE_RE.findall(prose):
        items = [x.strip() for x in body.split(",") if x.strip()]
        if not items:
            E(f"{rel}: empty citation [{tag}: ]")
        for it in items:
            if tag == "supplemental":
                r = by_id.get(it)
                if r is None:
                    E(f"{rel}: [supplemental: {it}] cites a nonexistent result")
                elif not is_supplemental(r):
                    E(f"{rel}: [supplemental: {it}] is not a supplemental result")
                continue
            if tag in ("measured", "model", "gap", "control"):
                r = by_id.get(it)
                if not RESULT_ID_RE.fullmatch(it):
                    E(f"{rel}: [{tag}: {it}] cites a non-result id as evidence "
                      f"(contract clauses are never measurements or model passes)")
                    continue
                if r is None:
                    E(f"{rel}: [{tag}: {it}] cites a nonexistent result")
                    continue
                if is_supplemental(r):
                    E(f"{rel}: [{tag}: {it}] is a supplemental result - it is never support for a frozen "
                      f"outcome; cite it only as [supplemental: {it}]")
                    continue
                if tag != "control" and r["family"] == "F-00":
                    E(f"{rel}: [{tag}: {it}] uses a known-defect control as candidate evidence")
                if tag == "measured" and not (r["layer"] == "current-library" and r["verdict"] == "pass"):
                    E(f"{rel}: [measured: {it}] is {r['layer']}/{r['verdict']} - only a current-library pass "
                      f"is a measurement of shipped behaviour (unsupported claim presented as a measurement)")
                if tag == "model" and not (r["layer"] == "candidate-model" and r["verdict"] == "pass"):
                    E(f"{rel}: [model: {it}] is {r['layer']}/{r['verdict']} - only a candidate-model pass may be "
                      f"cited as model evidence")
                if tag == "gap" and r["verdict"] not in NON_PASS:
                    E(f"{rel}: [gap: {it}] has verdict {r['verdict']} (not a gap)")
                if tag == "control" and r["family"] != "F-00":
                    E(f"{rel}: [control: {it}] is not an F-00 known-defect control")
            else:
                if not CLAUSE_ID_RE.fullmatch(it):
                    E(f"{rel}: [{tag}: {it}] is not a contract clause id")
                    continue
                have = clauses.get(it)
                if have is None:
                    E(f"{rel}: [{tag}: {it}] cites an undefined clause")
                elif tag != "contract" and have != tag:
                    E(f"{rel}: [{tag}: {it}] but the clause is tagged [{have}] "
                      f"(a proposed clause is never implemented/model evidence)")
    stripped = CITE_RE.sub("", prose) + "\n" + "\n".join(re.findall(r"`([^`\n]*)`", txt))
    for m in RESULT_ID_RE.finditer(stripped):
        line = stripped.count("\n", 0, m.start()) + 1
        E(f"{rel}:{line}: result id {m.group(0)} outside a citation tag (label it measured/model/gap/control)")


def _between(txt: str, name: str) -> list[str] | None:
    m = re.search(rf"<!-- {name}:begin -->\n(.*?)<!-- {name}:end -->", txt, re.S)
    if not m:
        return None
    rows = [ln for ln in m.group(1).splitlines() if ln.startswith("|")]
    return rows[2:]


def _cells(row: str) -> list[str]:
    return [c.strip() for c in row.strip().strip("|").split("|")]


def cell_label(c: dict) -> str:
    if c.get("results", 0) == 0:
        return {"not-applicable": "n/a", "unsupported": "unsup", "deferred": "deferred",
                "proposed-contract": "proposed"}.get(c.get("disposition"), "MISSING")
    v = c.get("by_verdict", {})
    lab = f"{v.get('pass', 0)}/{v.get('unsupported', 0)}/{v.get('not-run', 0)}"
    if v.get("conflict") or v.get("fail"):
        lab += f"/{v.get('conflict', 0) + v.get('fail', 0)}!"
    if c.get("disposition") == "unsupported":
        lab += " U"
    if c.get("supplemental_result_ids"):
        lab += f" +{len(c['supplemental_result_ids'])}s"
    return lab


def check_matrix_table(ctx: Ctx, pkg: str, comp: dict):
    E = lambda m: ctx.err("report", m)  # noqa: E731
    rows = _between(pkg, "matrix")
    if rows is None:
        E(f"{PACKAGE}: matrix table markers <!-- matrix:begin/end --> missing")
        return
    cells = {(c["family"], c["candidate"]): c for c in comp.get("matrix", []) + comp.get("controls", [])}
    fams = sorted({f for f, _ in cells})
    seen = set()
    for row in rows:
        cs = _cells(row)
        if len(cs) != 2 + len(CANDIDATES):
            E(f"{PACKAGE}: matrix row has {len(cs)} cells: {row}")
            continue
        fam = cs[0]
        seen.add(fam)
        for cand, got in zip(CANDIDATES, cs[2:]):
            c = cells.get((fam, cand))
            want = cell_label(c) if c else "MISSING"
            if got != want:
                E(f"{PACKAGE}: matrix {fam} x {cand} shows {got!r}, comparison.json says {want!r}")
    if sorted(seen) != fams:
        E(f"{PACKAGE}: matrix table families {sorted(seen)} != {fams}")


def check_kind_table(ctx: Ctx, pkg: str, comp: dict):
    E = lambda m: ctx.err("report", m)  # noqa: E731
    rows = _between(pkg, "kinds")
    if rows is None:
        E(f"{PACKAGE}: kind table markers <!-- kinds:begin/end --> missing")
        return
    kinds = sorted(EXPLANATION_KINDS)
    want = defaultdict(Counter)
    for x in comp.get("explanations", []):
        want[x["candidate"]][x["kind"]] += len(x["result_ids"])
    seen = set()
    for row in rows:
        cs = _cells(row)
        if len(cs) != 1 + len(kinds) + 1:
            E(f"{PACKAGE}: kind row malformed: {row}")
            continue
        cand = cs[0]
        seen.add(cand)
        vals = [int(v) if v.isdigit() else -1 for v in cs[1:]]
        exp = [want[cand][k] for k in kinds] + [sum(want[cand].values())]
        if vals != exp:
            E(f"{PACKAGE}: kind table row {cand} {vals} != comparison.json {exp}")
    if seen != set(CANDIDATES):
        E(f"{PACKAGE}: kind table candidates {sorted(seen)} != {CANDIDATES}")


# --------------------------------------------------------------------------- driver

CHECKS = {"coverage": check_coverage, "evidence": check_evidence, "comparison": check_comparison,
          "report": check_report}


def run(bundle: Path, section: str = "all", use_git: bool | None = None) -> dict[str, list[str]]:
    ctx = Ctx(bundle, use_git)
    for s in (SECTIONS if section == "all" else [section]):
        try:
            CHECKS[s](ctx)
        except Exception as e:  # a malformed input must fail validation, not crash silently
            ctx.err(s, f"validator error: {type(e).__name__}: {e}")
    return {s: ctx.errors.get(s, []) for s in (SECTIONS if section == "all" else [section])}


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--section", choices=SECTIONS + ["all"], default="all")
    ap.add_argument("--bundle", type=Path, default=DEFAULT_BUNDLE)
    ap.add_argument("--write-comparison", action="store_true")
    ap.add_argument("--no-git", action="store_true", help="skip checks that read git history")
    a = ap.parse_args(argv)
    if not (a.bundle / "capture").is_dir():
        print(f"validate_package: {a.bundle} is not a plan-008 bundle", file=sys.stderr)
        return 2
    if a.write_comparison:
        write_comparison(Ctx(a.bundle, False if a.no_git else None))
        print(f"wrote {COMPARISON}")
    out = run(a.bundle, a.section, False if a.no_git else None)
    bad = 0
    for s, errs in out.items():
        print(f"[{s}] {'ok' if not errs else f'{len(errs)} error(s)'}")
        for e in errs[:200]:
            print(f"  - {e}")
        if len(errs) > 200:
            print(f"  ... {len(errs) - 200} more")
        bad += len(errs)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
