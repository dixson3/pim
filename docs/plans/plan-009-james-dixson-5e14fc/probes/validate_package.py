# /// script
# requires-python = ">=3.11"
# ///
"""Validate the plan-009 decision package.

    uv run --no-project probes/validate_package.py --section coverage|evidence|report|all [--bundle DIR]

coverage  frozen oracle integrity, pinned sources, complete traceability, unique IDs
evidence  every frozen assertion has exactly one result per candidate, bound to the frozen setup;
          minimum executed coverage per family; controls detected; layers honest; no supplemental
          result counted as frozen coverage; AD-8 classification consistent with the results
report    comparison.json recomputed from evidence; recommendations resolve to evidence, accepted
          constraints or a named amendment; ADR proposed; all alternatives present
Exit 0 only when every check in the requested section(s) passes. Missing files fail.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

DISPOSITIONS = {"included", "not-applicable", "deferred", "partial"}
OUTCOMES = {"pass", "fail", "unsupported", "not-run", "inconclusive"}
EXECUTED = {"pass", "fail"}
ACCEPTED = {"RQ-1", "AD-1", "AD-2", "AD-3", "AD-4", "AD-5", "AD-6", "AD-7", "AD-8", "ID-1"}
MODEL_FILES = ["cascade.json", "liveness.json", "preview.json", "survivors.json", "merge-history.json"]
SURVIVOR_POLICIES = {"retain-all", "cancel-component", "app-cascade", "replace-sync"}
SURVIVOR_WORDS = ["retain", "cancel", "cascade", "synchroni"]


def sha(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def canon(o) -> str:
    return json.dumps(o, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


class Check:
    def __init__(self):
        self.errors: list[str] = []
        self.n = 0

    def __call__(self, ok, msg):
        self.n += 1
        if not ok:
            self.errors.append(msg)
        return ok


def load(p: Path, c: Check):
    if not c(p.exists(), f"missing file {p.name}"):
        return None
    try:
        return json.loads(p.read_text())
    except json.JSONDecodeError as e:
        c(False, f"unparseable {p.name}: {e}")
        return None


def contract_ids(b: Path):
    text = (b / "capture/contracts.md").read_text()
    return set(re.findall(r"^\| (OB-\d\d|PM-\d\d) \|", text, re.M))


# ----------------------------------------------------------------------------------- coverage
def coverage(b: Path, c: Check):
    cov = load(b / "capture/coverage.json", c)
    sc = load(b / "capture/scenarios.json", c)
    if not cov or not sc:
        return
    fz = cov.get("freeze", {})
    for rel, h in fz.get("files", {}).items():
        c((b / rel).exists() and sha(b / rel) == h, f"frozen file changed or missing: {rel}")
    pinned = {k: v for k, v in cov.items() if k not in ("freeze", "amendments", "supplemental")}
    c(hashlib.sha256(canon({**pinned, "amendments": [], "supplemental": []}).encode()).hexdigest() == fz.get("coverage_body_sha256"),
      "coverage.json frozen body changed")
    for s in cov.get("sources", []):
        p = b / s["snapshot"]
        c(p.exists() and sha(p) == s["sha256"], f"pinned source hash mismatch: {s['snapshot']}")
    c(len(cov.get("sources", [])) >= 19, "fewer than 19 pinned sources")
    c(sum(1 for s in cov.get("sources", []) if s["snapshot"].startswith("references/upstream-")) == 12, "not all 12 upstream snapshots pinned")
    obs = contract_ids(b)
    ids, aids = set(), set()
    for s in sc["scenarios"]:
        c(s["id"] not in ids, f"duplicate scenario id {s['id']}")
        ids.add(s["id"])
        c(hashlib.sha256(canon(s).encode()).hexdigest() == fz.get("scenario_hashes", {}).get(s["id"]), f"scenario setup/oracle changed: {s['id']}")
        for a in s["assertions"]:
            c(a["id"] not in aids, f"duplicate assertion id {a['id']}")
            aids.add(a["id"])
            c(a["obligation"] in obs, f"assertion {a['id']} cites undefined obligation {a['obligation']}")
            c(a["binding"] == a["obligation"].startswith("OB-"), f"assertion {a['id']} binding flag inconsistent")
    c(set(fz.get("scenario_hashes", {})) == ids, "frozen scenario set differs from scenarios.json")
    trace = cov.get("trace", [])
    tids = [t["id"] for t in trace]
    c(len(tids) == len(set(tids)), "duplicate trace ids")
    tset = set(tids)
    for t in trace:
        c(t.get("disposition") in DISPOSITIONS, f"trace {t['id']} bad disposition")
        if t.get("disposition") != "included" and t["id"].startswith(("R-", "NB-", "HO-", "AD-", "RQ-", "UP")):
            c(bool(t.get("rationale")), f"trace {t['id']} lacks rationale")
        for o in t.get("obligations", []):
            c(o in obs, f"trace {t['id']} cites undefined obligation {o}")
    need = {f"Q24-{i}" for i in range(1, 9)} | ACCEPTED | {f"R-{i:02d}" for i in range(1, 37)} | {f"NB-{i}" for i in range(1, 7)}
    reqs = json.loads((b / "references/plan007-requirements.json").read_text())["requirements"]
    ccs = json.loads((b / "references/plan007-consumer-contracts.json").read_text())["contracts"]
    need |= {r["id"] for r in reqs} | {k["id"] for k in ccs}
    missing = sorted(need - tset)
    c(not missing, f"untraced inputs: {missing[:8]}")
    c(all(t["disposition"] == "included" for t in trace if t["id"].startswith("Q24-")), "a #24 question is not included")
    used = {a["obligation"] for s in sc["scenarios"] for a in s["assertions"]}
    c(not sorted(o for o in obs if o.startswith("OB-") and o not in used), "binding obligation without any assertion")
    fams = cov.get("families", {})
    for f in cov["minimum_coverage"]["families"]:
        c(fams.get(f, {}).get("mandatory") and fams[f]["scenarios"], f"mandatory family {f} has no scenarios")
    for a in cov.get("amendments", []):
        c(a.get("counts_toward_frozen_oracle") is False, f"amendment {a.get('id')} counted toward frozen oracle")


# ----------------------------------------------------------------------------------- evidence
def evidence(b: Path, c: Check):
    sc = load(b / "capture/scenarios.json", c)
    cov = load(b / "capture/coverage.json", c)
    base = load(b / "evidence/baseline.json", c)
    if not sc or not cov:
        return
    frozen_sha = sha(b / "capture/scenarios.json")
    fz = cov["freeze"]
    expected = {(s["id"], a["id"]): (s["family"], a["obligation"]) for s in sc["scenarios"] for a in s["assertions"]}
    if base:
        c(base.get("layer") == "shipped", "baseline layer is not shipped")
        c(base["frozen"]["scenarios_sha256"] == frozen_sha, "baseline not bound to frozen scenarios")
        c(not base.get("problems"), "baseline recorded problems")
        c(all(x["status"] == "pass" for x in base["commands"]), "a shipped command did not pass")
        c(all(x["detected"] for x in base["controls"]), "a shipped control was not detected")
        for x in base["cells"]:
            c(x["candidate"] == "S" and x["layer"] == "shipped", f"baseline cell {x['assertion']} wrong layer/candidate")
            c(x["outcome"] in OUTCOMES, f"baseline cell {x['assertion']} bad outcome")
            c((x["scenario"], x["assertion"]) in expected, f"baseline cell {x['assertion']} not a frozen assertion")
        bc = [x["assertion"] for x in base["cells"]]
        c(len(bc) == len(set(bc)), "duplicate baseline cell")
        iso = base["isolation"]
        c(iso["repo_status_unchanged"] and iso["bd_pim_gh_invocations"] == 0 and iso["beads_files_modified_during_run"] == 0,
          "baseline isolation invariant violated")
    mc = cov["minimum_coverage"]
    docs = {}
    for f in MODEL_FILES:
        d = load(b / "evidence" / f, c)
        if not d:
            continue
        docs[f] = d
        c(d.get("layer") == "model", f"{f}: layer must be model")
        c(d.get("frozen", {}).get("scenarios_sha256") == frozen_sha, f"{f}: not bound to frozen scenarios")
        c(d.get("run", {}).get("status") == "complete" and not d["run"].get("partial"), f"{f}: run incomplete/partial")
        cur = {p.name: sha(p) for p in sorted((b / "probes/model").glob("*.py"))}
        c(d.get("model_sources") == cur, f"{f}: not bound to current model sources")
        for sid, hsh in d.get("frozen", {}).get("scenario_hashes", {}).items():
            c(fz["scenario_hashes"].get(sid) == hsh, f"{f}: scenario {sid} hash differs from frozen")
        for x in d.get("supplemental", []):
            c(x.get("counts_toward_frozen") is False and x.get("supplemental") is True,
              f"{f}: supplemental result counted toward frozen coverage")
            c(x.get("candidate") not in ("C", "L") and x.get("layer") == "model",
              f"{f}: supplemental result masquerades as frozen candidate {x.get('candidate')}")
    for f, cand in (("cascade.json", "C"), ("liveness.json", "L")):
        d = docs.get(f)
        if not d:
            continue
        c(d.get("candidate") == cand, f"{f}: candidate must be {cand}")
        seen = {}
        for x in d["results"]:
            k = (x["scenario"], x["assertion"])
            c(k in expected, f"{f}: result {x['assertion']} not a frozen assertion")
            c(k not in seen, f"{f}: duplicate result {x['assertion']}")
            seen[k] = x
            c(x["candidate"] == cand and x["layer"] == "model", f"{f}: result {x['assertion']} wrong candidate/layer")
            c(x["outcome"] in OUTCOMES, f"{f}: result {x['assertion']} bad outcome")
            c(not x.get("tampered") and not x.get("supplemental") and not x.get("amendment"),
              f"{f}: tampered/supplemental/amendment result in frozen results: {x['assertion']}")
            if k in expected:
                c(expected[k] == (x["family"], x["obligation"]), f"{f}: result {x['assertion']} family/obligation mismatch")
        miss = sorted(set(expected) - set(seen))
        c(not miss, f"{f}: missing results {[m[1] for m in miss[:5]]}")
        for fam in mc["families"]:
            exe = {x["scenario"] for x in d["results"] if x["family"] == fam and x["outcome"] in EXECUTED}
            c(len(exe) >= mc["per_family_per_candidate_executed"], f"{f}: family {fam} has no executed case")
        f11 = {x["scenario"] for x in d["results"] if x["family"] == "F11" and x["outcome"] in EXECUTED}
        c(len(f11) >= mc["F11_min_executed_scenarios_per_candidate"], f"{f}: fewer than 6 executed F11 scenarios")
    cd = docs.get("cascade.json")
    if cd:
        got = {x["id"]: x for x in cd.get("controls", [])}
        for cid in mc["F15_controls_must_detect"]:
            c(cid in got and got[cid]["detected"] and got[cid]["layer"] == "control", f"control {cid} missing or not detected")
    ld = docs.get("liveness.json")
    if ld:
        fails = sorted({x["scenario"] for x in ld["results"] if x["obligation"] == "OB-02" and x["outcome"] == "fail"})
        cls = ld.get("ad8_compatibility", {})
        c(cls.get("classification") == ("incompatible" if fails else "compatible"), "L AD-8 classification inconsistent with results")
        c(sorted(cls.get("failed", [])) == fails, "L AD-8 failed-scenario list inconsistent")
        c("UNACCEPTED" in cls.get("amendment_needed", "") or not fails, "L amendment not marked unaccepted")
    rp = load(b / "evidence/pr1-regressions.json", c)
    if rp:
        c(rp.get("layer") == "model" and rp.get("supplemental") is True and rp.get("counts_toward_frozen") is False,
          "pr1-regressions not labelled supplemental/model/non-frozen")
        cur = {p.name: sha(p) for p in sorted((b / "probes/model").glob("*.py"))}
        c(rp.get("model_sources") == cur, "pr1-regressions: not bound to current model sources")
        ids = [x["id"] for x in rp.get("cases", [])]
        c(len(ids) == len(set(ids)) and len(ids) >= 15, "pr1-regressions: missing or duplicate cases")
        for x in rp.get("cases", []):
            c(x.get("counts_toward_frozen") is False and x.get("supplemental") is True, f"pr1 case {x['id']} counted toward frozen coverage")
            c(x.get("pass") is True and all(x["observed"].get(k) == val for k, val in x["expected"].items()),
              f"pr1 case {x['id']} expectation does not hold")
        c({1, 2, 3, 4} <= {x["finding"] for x in rp.get("cases", [])}, "pr1-regressions: a finding has no regression case")
    for f in ("preview.json", "survivors.json", "merge-history.json"):
        d = docs.get(f)
        if not d:
            continue
        if f == "preview.json":
            c(d["consistency"] and all(x["deterministic"] and x["consistent"] for x in d["consistency"]), "preview inconsistency")
        if f == "survivors.json":
            c({x["policy"] for x in d.get("comparison", [])} == SURVIVOR_POLICIES, "survivor comparison omits an alternative")
            c(all(not x["completed_by_policy"] and x["automatic"] is False for x in d.get("comparison", [])),
              "a survivor policy completed work or ran automatically")
        if f == "merge-history.json":
            c(all(r["cold_rebuild_equal"] and r["replay_effects"] == 0 and r["replay_resolver_calls"] == 0 for r in d["runs"]),
              "merge-history: rebuild/effects invariant violated")
            c(all(r["schedules"]["converged"] for r in d["runs"] if r["schedules"]), "merge-history: non-convergent run")
            c(bool(d.get("coverage", {}).get("not_covered")), "merge-history: uncovered combinations not reported")


# ----------------------------------------------------------------------------------- report
def report(b: Path, c: Check):
    cmp = load(b / "evidence/comparison.json", c)
    if not cmp:
        return
    for f, h in cmp.get("inputs", {}).items():
        c((b / "evidence" / f).exists() and sha(b / "evidence" / f) == h, f"comparison input changed: {f}")
    c(len(cmp.get("inputs", {})) == 7, "comparison must bind all seven evidence files")
    docs = {f: json.loads((b / "evidence" / f).read_text()) for f in cmp.get("inputs", {}) if (b / "evidence" / f).exists()}
    for f, cand in (("cascade.json", "C"), ("liveness.json", "L")):
        if f not in docs:
            continue
        rs = docs[f]["results"]
        for kind in ("binding", "measurement"):
            want = {o: sum(1 for x in rs if x["binding"] == (kind == "binding") and x["outcome"] == o) for o in sorted(OUTCOMES)}
            got = cmp["candidates"][cand]["tally"].get(kind, {})
            c(all(got.get(o, 0) == want[o] for o in OUTCOMES), f"comparison {cand} {kind} totals do not match evidence")
    if "baseline.json" in docs:
        cells = docs["baseline.json"]["cells"]
        want = {o: sum(1 for x in cells if x["outcome"] == o) for o in ("pass", "fail", "unsupported", "not-run")}
        c(cmp["candidates"]["S"]["outcomes"] == want, "comparison shipped totals do not match baseline")
        c(cmp["candidates"]["S"].get("layer") == "shipped", "shipped totals not labelled shipped")
    for cand in ("C", "L"):
        c(cmp["candidates"][cand].get("layer", "model") != "shipped", f"model candidate {cand} labelled shipped")
    l_cls = docs.get("liveness.json", {}).get("ad8_compatibility", {}).get("classification")
    c(cmp["candidates"]["L"].get("ad8") == l_cls, "comparison misstates L AD-8 classification")
    c(set(cmp.get("survivor_policies", [])) == SURVIVOR_POLICIES, "comparison omits a survivor policy")
    c(cmp["candidates"].get("hybrid", {}).get("status") in ("none", "run"), "hybrid disposition missing")
    amend = {a["id"]: a for a in cmp.get("amendments", [])}
    for a in amend.values():
        c(a.get("counts_toward_frozen_oracle") is False and "unaccepted" in a.get("status", ""), f"amendment {a['id']} not separated/unaccepted")
    interp = {i["id"] for i in cmp.get("interpretations", [])}
    anchors = {}
    for f, d in docs.items():
        a = set()
        for x in d.get("results", []) + d.get("cells", []):
            a.add(x["assertion"])
        for x in d.get("controls", []) + d.get("cases", []):
            a.add(x["id"])
        a |= {k for k in d.keys()}
        anchors[f] = a
    anchors.setdefault("cascade.json", set()).add("binding-all-pass")
    for r in cmp.get("recommendations", []):
        c(bool(r.get("basis")), f"{r['id']} has no basis")
        for ref in r.get("basis", []):
            kind, _, val = ref.partition(":")
            if kind == "evidence":
                f, _, anc = val.partition("#")
                ok = f in anchors and anc in anchors[f]
                if ok and f in docs:
                    hit = [x for x in docs[f].get("results", []) + docs[f].get("cells", []) if x.get("assertion") == anc]
                    if hit and f == "cascade.json":
                        ok = all(x["outcome"] == "pass" for x in hit)
                if anc == "binding-all-pass":
                    ok = cmp["candidates"]["C"]["tally"]["binding"]["fail"] == 0 and cmp["candidates"]["C"]["tally"]["binding"]["pass"] > 0
                c(ok, f"{r['id']}: unresolved or contradicted evidence ref {ref}")
            elif kind == "constraint":
                c(val in ACCEPTED, f"{r['id']}: unknown accepted constraint {val}")
            elif kind == "amendment":
                c(val in amend, f"{r['id']}: unknown amendment {val}")
            else:
                c(False, f"{r['id']}: bad basis kind {ref}")
        if r.get("interpretation"):
            c(r["interpretation"] in interp, f"{r['id']}: unknown interpretation")
    adr = b / "design/deletion-adr.md"
    pkg = b / "design/decision-package.md"
    prev = b / "design/impact-preview.md"
    for p in (adr, pkg, prev):
        c(p.exists(), f"missing {p.name}")
    if adr.exists():
        t = adr.read_text()
        fm = t.split("---")[1] if t.startswith("---") else ""
        c(re.search(r"^status: proposed\s*$", fm, re.M) is not None, "ADR frontmatter status is not proposed")
        c(re.search(r"^\*\*Status:\*\* proposed", t, re.M) is not None, "ADR body status is not proposed")
        c(re.search(r"status:\s*accepted", t, re.I) is None, "ADR claims accepted status")
        for rid in [r["id"] for r in cmp.get("recommendations", [])]:
            c(rid in t, f"ADR does not carry {rid}")
        c("AD-8a" in t and "INT-01" in t, "ADR omits the amendment or interpretation")
    # numbers quoted in the prose must equal the derived comparison (review R5)
    cc, lc = cmp["candidates"]["C"], cmp["candidates"]["L"]
    tot = lambda t: t["binding"]["pass"] + t["binding"]["fail"] + t["binding"]["unsupported"] + t["binding"]["not-run"] + t["binding"]["inconclusive"]
    head = [f'{cc["tally"]["binding"]["pass"]}/{tot(cc["tally"])}', f'{lc["tally"]["binding"]["pass"]}/{tot(lc["tally"])}',
            f'INT-01-dependent passes: {cc["int01_dependency"]["passes_depending_on_INT_01"]}']
    mh = docs.get("merge-history.json", {}).get("coverage", {}).get("per_candidate", {})
    head += [str(mh.get("C", {}).get("schedules", "?")), str(mh.get("L", {}).get("schedules", "?"))]
    for p in (adr, pkg):
        if p.exists():
            t = p.read_text()
            for h in head:
                c(h in t, f"{p.name} does not state derived figure '{h}'")
    c0 = cmp["candidates"].get("C0", {}).get("tally", {})
    if c0:
        fig = f'{c0["binding"]["pass"]} binding pass, {c0["binding"]["fail"]} fail'
        for p in (adr, pkg):
            if p.exists():
                c(fig in p.read_text(), f"{p.name} does not state supplemental C0 figure '{fig}'")
    for d in sorted((b / "assets/upstream-drafts").glob("*.md")) if (b / "assets/upstream-drafts").exists() else []:
        t = d.read_text()
        c("DRAFT ONLY" in t and "Not published" in t, f"upstream draft {d.name} not marked as an unpublished draft")
        c(re.search(r"\b(has been|was|is now|now) (accepted|implemented)\b", t, re.I) is None,
          f"upstream draft {d.name} claims acceptance or implementation")
        if d.name == "24.md":
            for h in head[:3]:
                c(h.split(": ")[-1] in t, f"upstream draft 24.md does not state derived figure '{h}'")
    if pkg.exists():
        t = pkg.read_text()
        S = cmp["candidates"]["S"]["outcomes"]
        c(f'{S["pass"]} pass, {S["fail"]} fail, {S["unsupported"]} unsupported, {S["not-run"]} not-run' in t,
          "decision package shipped cell totals differ from comparison")
        rows = re.findall(r"^\| (F\d\d) [^|]*\| (\d+) \| (\d+)/(\d+) \| (\d+)/(\d+) \|", t, re.M)
        c(len(rows) == len(cc["by_family"]), "decision package family table incomplete")
        for f, n, cp, ct, lp, lt in rows:
            a, b2 = cc["by_family"].get(f), lc["by_family"].get(f)
            ok = a and b2 and int(n) == a["scenarios_executed"] == b2["scenarios_executed"] and \
                int(cp) == a["binding_pass"] and int(ct) == a["binding_pass"] + a["binding_fail"] and \
                int(lp) == b2["binding_pass"] and int(lt) == b2["binding_pass"] + b2["binding_fail"]
            c(bool(ok), f"decision package family table {f} mismatch")
    if pkg.exists():
        t = pkg.read_text().lower()
        for w in SURVIVOR_WORDS:
            c(w in t, f"decision package omits survivor alternative '{w}'")
        for w in ("candidate c", "candidate l", "hybrid", "shipped"):
            c(w in t, f"decision package omits '{w}'")
        c("model" in t and "not shipped" in t, "decision package does not separate model from shipped")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--section", choices=["coverage", "evidence", "report", "all"], required=True)
    ap.add_argument("--bundle", default=str(Path(__file__).resolve().parent.parent))
    a = ap.parse_args()
    b = Path(a.bundle)
    c = Check()
    secs = ["coverage", "evidence", "report"] if a.section == "all" else [a.section]
    for s in secs:
        try:
            {"coverage": coverage, "evidence": evidence, "report": report}[s](b, c)
        except (KeyError, TypeError, ValueError) as e:
            c(False, f"{s}: malformed input ({type(e).__name__}: {e})")
    for e in c.errors[:40]:
        print("FAIL", e)
    print(f"validate_package --section {a.section}: {c.n} checks, {len(c.errors)} failures")
    return 1 if c.errors else 0


if __name__ == "__main__":
    sys.exit(main())
