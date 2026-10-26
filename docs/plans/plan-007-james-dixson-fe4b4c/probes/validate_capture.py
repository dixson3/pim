#!/usr/bin/env -S uv run --no-project --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Mechanical consistency checks for the plan-007 capture package (Issue 3.1).

Sections: sources | contracts | baseline | requirements | docs | all. Exit 0 = no errors, 1 = errors.
Checks links, schemas, vocabularies, hashes of packaged evidence and measured/unknown status
consistency. It is deliberately NOT a semantic judgment: whether a requirement is right is the
independent reviewer's job (evidence/independent-review.md).

Reads only the bundle; never runs bd or touches the source checkout.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

DISPOSITIONS = {"current", "historical", "duplicate", "excluded", "unresolved"}
CLASSIFICATION = {"required", "optional", "excluded", "unresolved"}
BOUNDARY = {"adapter-syntax", "app-policy", "library-capability", "unresolved", "excluded"}
EVIDENCE = {"source", "mock", "source+mock"}
FAMILIES = {f"F{i}" for i in range(1, 11)}
REQ_STRENGTH = {"required", "optional", "convention", "excluded", "unresolved"}
REQ_EVIDENCE = {"measured-consistent", "measured-divergent", "measured-mixed", "source-only", "unknown"}
REQUIRED_DOCS = {
    "capture/source-scope.md": ["## Pinned inputs", "## Boundary", "## Installed operational surfaces"],
    "capture/requirements.md": ["## How to read", "## Requirements"],
    "capture/non-beads-scenarios.md": ["## NB-1", "## NB-2", "## NB-3"],
    "capture/handoff.md": ["## For #23", "## Version-specific", "## Unresolved", "## Deferred"],
    "evidence/isolation.md": ["## 1. Harness-enforced controls", "## 4. Residual limits"],
}


class Report:
    def __init__(self):
        self.errors: list[str] = []
        self.warnings: list[str] = []

    def err(self, section, msg):
        self.errors.append(f"[{section}] {msg}")

    def warn(self, section, msg):
        self.warnings.append(f"[{section}] {msg}")


def load(b: Path, rel: str, rep: Report, section: str):
    p = b / rel
    if not p.is_file() or p.stat().st_size == 0:
        rep.err(section, f"missing or empty: {rel}")
        return None
    try:
        return json.loads(p.read_text())
    except json.JSONDecodeError as e:
        rep.err(section, f"invalid JSON {rel}: {e}")
        return None


def check_sources(b: Path, rep: Report):
    S = "sources"
    man = load(b, "capture/source-manifest.json", rep, S)
    cs = load(b, "capture/call-sites.json", rep, S)
    if not man or not cs:
        return
    rev = man.get("source", {}).get("rev", "")
    if not re.fullmatch(r"[0-9a-f]{40}", rev):
        rep.err(S, "manifest rev is not a full commit hash")
    if not man["source"].get("unchanged_during_capture"):
        rep.err(S, "source changed during capture")
    if man["scope"].get("unclassified"):
        rep.err(S, f"{len(man['scope']['unclassified'])} unclassified source paths")
    if not any(i.get("present") for i in man.get("installed", [])):
        rep.err(S, "no installed surface recorded")
    if not any(t.get("name") == "bd" and t.get("sha256") for t in man.get("tools", [])):
        rep.err(S, "bd binary identity not pinned")
    included = {f["path"] for f in man["files"]}
    if cs.get("source_rev") != rev:
        rep.err(S, "call-sites rev differs from manifest rev")
    cands = cs.get("candidates", [])
    if len(cands) != cs.get("counts", {}).get("total"):
        rep.err(S, "candidate count != counts.total")
    ids = [c["id"] for c in cands]
    if len(set(ids)) != len(ids):
        rep.err(S, "duplicate call-site ids")
    by_disp = {}
    for c in cands:
        if c["disposition"] not in DISPOSITIONS:
            rep.err(S, f"{c['id']}: bad disposition {c['disposition']}")
        if c["path"] not in included:
            rep.err(S, f"{c['id']}: path outside the included scope: {c['path']}")
        if not re.fullmatch(r"[0-9a-f]{64}", c.get("excerpt_sha256", "")):
            rep.err(S, f"{c['id']}: missing excerpt hash")
        if not c.get("rule"):
            rep.err(S, f"{c['id']}: disposition without rule")
        by_disp[c["disposition"]] = by_disp.get(c["disposition"], 0) + 1
    if by_disp != cs["counts"]["by_disposition"]:
        rep.err(S, "by_disposition counts disagree with candidates")
    unres = {u["id"] for u in cs.get("unresolved", [])}
    if unres != {c["id"] for c in cands if c["disposition"] == "unresolved"}:
        rep.err(S, "unresolved list disagrees with candidate dispositions")
    adj = load(b, "capture/call-site-adjudications.json", rep, S)
    if adj:
        applied = {(c["path"], c["line"]) for c in cands if c["rule"] == "A-manual-adjudication"}
        for e in adj["entries"]:
            if (e["path"], e["line"]) not in applied:
                rep.err(S, f"adjudication not applied: {e['path']}:{e['line']}")
            if not e.get("reason"):
                rep.err(S, f"adjudication without reason: {e['path']}:{e['line']}")
    if not cs.get("known_gaps"):
        rep.err(S, "call-sites.json must state its known gaps")


def check_contracts(b: Path, rep: Report):
    S = "contracts"
    cc = load(b, "capture/consumer-contracts.json", rep, S)
    cs = load(b, "capture/call-sites.json", rep, S)
    sc = load(b, "capture/scenarios.json", rep, S)
    if not cc or not cs or not sc:
        return
    csids = {c["id"] for c in cs["candidates"]}
    ids = [c["id"] for c in cc["contracts"]]
    if len(set(ids)) != len(ids):
        rep.err(S, "duplicate contract ids")
    for c in cc["contracts"]:
        cid = c["id"]
        if c.get("rev") != cs["source_rev"]:
            rep.err(S, f"{cid}: rev mismatch")
        if c.get("classification") not in CLASSIFICATION:
            rep.err(S, f"{cid}: bad classification {c.get('classification')}")
        if c.get("boundary") not in BOUNDARY:
            rep.err(S, f"{cid}: bad boundary {c.get('boundary')}")
        if c.get("evidence") not in EVIDENCE:
            rep.err(S, f"{cid}: bad evidence {c.get('evidence')}")
        if not set(c.get("families", [])) <= FAMILIES:
            rep.err(S, f"{cid}: bad family")
        for i in c.get("call_site_ids", []):
            if i not in csids:
                rep.err(S, f"{cid}: unknown call-site id {i}")
        if (c.get("verification") or {}).get("status") != "ok":
            rep.err(S, f"{cid}: source verification not ok: {(c.get('verification') or {}).get('issues')}")
        for k in ("caller", "command", "requirement_basis", "excerpt"):
            if not c.get(k):
                rep.err(S, f"{cid}: empty {k}")
    contract_ids = set(ids)
    sids = [s["id"] for s in sc["scenarios"]]
    if len(set(sids)) != len(sids):
        rep.err(S, "duplicate scenario ids")
    fam_cover = {f: 0 for f in FAMILIES}
    for s in sc["scenarios"]:
        if s.get("family") not in FAMILIES:
            rep.err(S, f"{s['id']}: bad family")
            continue
        fam_cover[s["family"]] += 1
        if not s.get("consumer_basis"):
            rep.err(S, f"{s['id']}: scenario without consumer basis")
        for i in s.get("consumer_basis", []):
            if i not in contract_ids:
                rep.err(S, f"{s['id']}: unknown contract {i}")
        if s.get("disposition") == "run":
            if not s.get("steps") or not s.get("checks"):
                rep.err(S, f"{s['id']}: run scenario without steps/checks")
        elif not s.get("not_run_reason"):
            rep.err(S, f"{s['id']}: not-run scenario without reason")
    for f, n in fam_cover.items():
        if n == 0:
            rep.err(S, f"family {f} has no scenario or explicit disposition")


def check_baseline(b: Path, rep: Report):
    S = "baseline"
    res = load(b, "evidence/baseline/results.json", rep, S)
    sc = load(b, "capture/scenarios.json", rep, S)
    if not res or not sc:
        return
    if "bd version" not in res.get("pinned_inputs", {}).get("bd_version", ""):
        rep.err(S, "bd version not pinned in results")
    scen = {s["id"]: s for s in sc["scenarios"]}
    seen = set()
    for r in res["scenarios"]:
        sid = r["id"]
        seen.add(sid)
        if sid not in scen:
            rep.err(S, f"{sid}: not in scenarios.json")
            continue
        if scen[sid]["disposition"] == "run":
            if r.get("status") != "run":
                rep.err(S, f"{sid}: declared run but status {r.get('status')}")
            if r.get("evidence") != "measured":
                rep.err(S, f"{sid}: run scenario not labelled measured")
            if not r.get("raw_files") or r.get("repeats", 0) < 2:
                rep.err(S, f"{sid}: needs >= 2 retained raw runs")
            for f in r.get("raw_files", []):
                p = b / f["path"]
                if not p.is_file():
                    rep.err(S, f"{sid}: missing raw file {f['path']}")
                    continue
                if hashlib.sha256(p.read_bytes()).hexdigest() != f["sha256"]:
                    rep.err(S, f"{sid}: hash mismatch {f['path']}")
                    continue
                text = p.read_text()
                if re.search(r"/Users/|/var/folders/|/private/tmp/plan007-|/tmp/plan007-", text):
                    rep.err(S, f"{sid}: raw file contains a host path: {f['path']}")
                raw = json.loads(text)
                if raw.get("state_before") is None or raw.get("state_after") is None:
                    rep.err(S, f"{sid}: raw run lacks before/after state")
                for c in raw.get("calls", []):
                    if not all(k in c for k in ("argv", "exit", "stdout", "stderr")):
                        rep.err(S, f"{sid}: raw call lacks argv/exit/stdout/stderr")
                        break
                    if "/Users/" in json.dumps(c):
                        rep.err(S, f"{sid}: raw call leaks a host home path")
                        break
            if r.get("checks") is None or any(c.get("matched") is None for c in r.get("checks", [])):
                rep.err(S, f"{sid}: check without a matched/unmatched outcome")
            if not r.get("interpretation"):
                rep.err(S, f"{sid}: run scenario without interpretation")
            verdict = (r.get("interpretation") or {}).get("verdict", "")
            if r.get("all_checks_matched") is False and "diverg" not in verdict:
                excused = {v.get("scenario") for v in sc.get("revisions", []) if v.get("kind") == "check-misspecified"}
                if sid not in excused:
                    rep.err(S, f"{sid}: failed checks but a non-diverging verdict without a recorded revision")
        else:
            if r.get("status") != "not-run" or r.get("evidence") != "unknown":
                rep.err(S, f"{sid}: not-run scenario must be status not-run / evidence unknown")
            if r.get("all_checks_matched"):
                rep.err(S, f"{sid}: not-run scenario reports a pass")
    for sid in set(scen) - seen:
        rep.err(S, f"{sid}: scenario missing from results")
    for f, d in res.get("families", {}).items():
        derived = "measured" if d.get("run", 0) > 0 else "unknown"
        if d.get("disposition") != derived:
            rep.err(S, f"{f}: disposition {d.get('disposition')} inconsistent with {d.get('run')} run scenarios")
    if set(res.get("families", {})) != FAMILIES:
        rep.err(S, "results must disposition all ten families")


def check_requirements(b: Path, rep: Report):
    S = "requirements"
    rq = load(b, "capture/requirements.json", rep, S)
    cc = load(b, "capture/consumer-contracts.json", rep, S)
    res = load(b, "evidence/baseline/results.json", rep, S)
    if not rq or not cc or not res:
        return
    contracts = {c["id"] for c in cc["contracts"]}
    runs = {r["id"]: r for r in res["scenarios"]}
    nb_doc = (b / "capture/non-beads-scenarios.md").read_text() if (b / "capture/non-beads-scenarios.md").is_file() else ""
    nb_ids = set(re.findall(r"^## (NB-\d+)", nb_doc, re.M))
    ids = [r["id"] for r in rq["requirements"]]
    if len(set(ids)) != len(ids):
        rep.err(S, "duplicate requirement ids")
    used = set()
    for r in rq["requirements"]:
        rid = r["id"]
        if r.get("strength") not in REQ_STRENGTH:
            rep.err(S, f"{rid}: bad strength {r.get('strength')}")
        if r.get("evidence_status") not in REQ_EVIDENCE:
            rep.err(S, f"{rid}: bad evidence_status {r.get('evidence_status')}")
        if r.get("boundary") not in BOUNDARY:
            rep.err(S, f"{rid}: bad boundary {r.get('boundary')}")
        if not set(r.get("families", [])) <= FAMILIES or not r.get("families"):
            rep.err(S, f"{rid}: bad or empty families")
        if not r.get("contracts"):
            rep.err(S, f"{rid}: no contract basis")
        for c in r.get("contracts", []):
            if c not in contracts:
                rep.err(S, f"{rid}: unknown contract {c}")
            used.add(c)
        for n in r.get("non_beads", []):
            if n not in nb_ids:
                rep.err(S, f"{rid}: unknown non-beads scenario {n}")
        ran = []
        for s in r.get("scenarios", []):
            if s not in runs:
                rep.err(S, f"{rid}: unknown scenario {s}")
            elif runs[s]["status"] == "run":
                ran.append(runs[s])
        es = r.get("evidence_status", "")
        if es.startswith("measured") and not ran:
            rep.err(S, f"{rid}: {es} but cites no scenario that ran")
        if es in ("unknown", "source-only") and ran:
            rep.err(S, f"{rid}: {es} but cites a measured scenario")
        # Divergence is read from the recorded interpretation verdict, not raw check matching:
        # a check can be mis-specified, and that judgment is recorded (scenarios.json revisions).
        def diverges(x):
            return "diverg" in ((x.get("interpretation") or {}).get("verdict") or "")
        if es == "measured-divergent" and not any(diverges(x) for x in ran):
            rep.err(S, f"{rid}: measured-divergent but no cited scenario diverged")
        if es == "measured-consistent" and any(diverges(x) for x in ran):
            rep.err(S, f"{rid}: measured-consistent while citing a diverging scenario")
        for x in ran:
            if x.get("all_checks_matched") is False and not (x.get("interpretation") or {}).get("verdict"):
                rep.err(S, f"{rid}: cites {x['id']} with unmatched checks and no recorded verdict")
    missing = contracts - used
    if missing:
        rep.err(S, f"{len(missing)} contracts not mapped to any requirement: {sorted(missing)[:5]}")


def check_docs(b: Path, rep: Report):
    S = "docs"
    for rel, heads in REQUIRED_DOCS.items():
        p = b / rel
        if not p.is_file() or p.stat().st_size < 200:
            rep.err(S, f"missing or trivially short: {rel}")
            continue
        t = p.read_text()
        for h in heads:
            if h not in t:
                rep.err(S, f"{rel}: missing section '{h}'")
        if "/Users/" in t:
            rep.err(S, f"{rel}: contains a host home path")
        for m in re.finditer(r"\]\(([^)#\s]+)(?:#[^)]*)?\)", t):
            tgt = m.group(1)
            if re.match(r"[a-z]+:", tgt):
                continue
            if not (p.parent / tgt).exists():
                rep.err(S, f"{rel}: broken link {tgt}")
    rq = b / "capture/requirements.json"
    md = b / "capture/requirements.md"
    if rq.is_file() and md.is_file():
        text = md.read_text()
        for r in json.loads(rq.read_text())["requirements"]:
            if r["id"] not in text:
                rep.err(S, f"requirements.md does not mention {r['id']}")


SECTIONS = {"sources": check_sources, "contracts": check_contracts, "baseline": check_baseline,
            "requirements": check_requirements, "docs": check_docs}


def run(bundle: Path, section: str) -> Report:
    rep = Report()
    for name, fn in SECTIONS.items():
        if section in ("all", name):
            fn(bundle, rep)
    return rep


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--section", choices=[*SECTIONS, "all"], default="all")
    ap.add_argument("--bundle", default=str(Path(__file__).resolve().parent.parent))
    a = ap.parse_args()
    rep = run(Path(a.bundle), a.section)
    for w in rep.warnings:
        print("WARN", w)
    for e in rep.errors:
        print("ERROR", e)
    print(json.dumps({"section": a.section, "errors": len(rep.errors), "warnings": len(rep.warnings)}))
    return 1 if rep.errors else 0


if __name__ == "__main__":
    sys.exit(main())
