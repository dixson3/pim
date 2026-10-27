# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""plan-008 probe result collector (used by run.sh; stdlib only).

Subcommands:
  plan      --only S | --capture [S...] | (none)   -> lines "RUN <suite> <test>" / "PENDING <suite> <issue>"
  controls  --suite S                               -> declared negative-control ids, one per line
  check     --suite S --logdir D --mode check|capture --source-revision REV --command CMD
            Validates the suite run (RESULT schema, evidence_hash, frozen-oracle text and family,
            unique ids, zero-results, fail verdicts, mandatory measurements, coverage completeness,
            negative controls, supplemental-result markers - see SUPP_ID_RE) and then either compares the evidence_hash set with the committed
            evidence file (check: stale => fail) or writes it (capture).

Exit status: 0 ok, 1 check failure, 2 usage/manifest error.

MIT, James Dixson.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

PROBES = Path(__file__).resolve().parent
BUNDLE = PROBES.parent

CANDIDATES = {"baseline", "V-shipped", "V-rich", "P", "D", "C-derived", "C-register"}
LAYERS = {"current-library", "candidate-model", "proposed-contract"}
VERDICTS = ["pass", "fail", "unsupported", "not-run", "conflict", "proposed"]
SUITES = {"baseline", "views_only", "participation", "classes", "merge_history"}
FIELDS = [
    "result_id", "suite", "issue", "scenario", "family", "candidate", "layer", "command",
    "case", "expected", "observed", "verdict", "note", "evidence_hash",
]


# Supplemental results (parent review PR-1): an experiment whose setup the frozen scenario does
# not grant. Machine-identifiable by BOTH a `-supp-` result-id segment AND a note starting
# `supplemental:`. A supplemental result never counts toward a frozen assertion's coverage, a
# mandatory measurement or a tested cell, and its assertion must also carry a non-supplemental
# result for the same candidate.
SUPP_ID_RE = re.compile(r"-supp(-|$)")
SUPP_NOTE_PREFIX = "supplemental:"


def supp_id(r: dict) -> bool:
    return bool(SUPP_ID_RE.search(r.get("result_id") or ""))


def supp_note(r: dict) -> bool:
    return (r.get("note") or "").startswith(SUPP_NOTE_PREFIX)


def is_supplemental(r: dict) -> bool:
    """Either marker makes a result supplemental (fail-safe: it then never counts)."""
    return supp_id(r) or supp_note(r)


def supplemental_errors(results: list[dict]) -> list[str]:
    """Marker consistency and 'frozen assertion keeps its own non-supplemental result'."""
    errs = []
    frozen = {(r.get("candidate"), (r.get("expected") or {}).get("assertion"))
              for r in results if not is_supplemental(r)}
    for r in results:
        rid = r.get("result_id", "?")
        if supp_id(r) != supp_note(r):
            errs.append(f"{rid}: supplemental markers inconsistent (result id '-supp-' segment: {supp_id(r)}, "
                        f"note prefix '{SUPP_NOTE_PREFIX}': {supp_note(r)}); both or neither")
        if is_supplemental(r):
            key = (r.get("candidate"), (r.get("expected") or {}).get("assertion"))
            if key not in frozen:
                errs.append(f"{rid}: supplemental result for {key[0]}:{key[1]} has no non-supplemental result "
                            f"for the frozen assertion (supplemental evidence never discharges it)")
    return errs


def canonical(v) -> str:
    return json.dumps(v, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def evidence_hash(r: dict) -> str:
    sub = {k: r[k] for k in ("result_id", "scenario", "candidate", "layer", "expected", "observed", "verdict")}
    return hashlib.sha256(canonical(sub).encode("utf-8")).hexdigest()


def load_json(p: Path):
    return json.loads(p.read_text(encoding="utf-8"))


def manifest() -> dict:
    m = load_json(PROBES / "suites.json")
    names = [s["suite"] for s in m["suites"]]
    if len(set(names)) != len(names):
        die(2, "suites.json: duplicate suite names")
    cov = load_json(BUNDLE / m["coverage_file"])
    mm = cov["mandatory_measurements"]
    for suite, ms in mm.items():
        entry = next((s for s in m["suites"] if s["suite"] == suite), None)
        if entry is None:
            die(2, f"suites.json: suite {suite!r} from coverage.json mandatory_measurements is missing")
        want = {x["id"]: sorted(x["scenarios"]) for x in ms}
        have = {x["id"]: sorted(x["scenarios"]) for x in entry["measurements"]}
        if want != have:
            die(2, f"suites.json: measurements of {suite!r} differ from coverage.json "
                   f"(missing {sorted(set(want) - set(have))}, extra {sorted(set(have) - set(want))}, "
                   f"or changed scenarios)")
        if entry["status"] not in ("active", "pending"):
            die(2, f"suites.json: {suite}: status must be active|pending")
    return m


def die(code: int, msg: str):
    print(f"collect: {msg}", file=sys.stderr)
    sys.exit(code)


def suite_entry(m: dict, name: str) -> dict:
    for s in m["suites"]:
        if s["suite"] == name:
            return s
    die(2, f"unknown suite {name!r} (known: {', '.join(s['suite'] for s in m['suites'])})")


def cmd_plan(a):
    m = manifest()
    if a.only:
        s = suite_entry(m, a.only)
        if s["status"] != "active":
            die(2, f"suite {a.only!r} is {s['status']} (Issue {s['issue']} has not built it)")
        print(f"RUN {s['suite']} {s['test']}")
        return
    if a.capture is not None and a.capture:
        for name in a.capture:
            s = suite_entry(m, name)
            if s["status"] != "active":
                die(2, f"suite {name!r} is {s['status']} (Issue {s['issue']} has not built it)")
            print(f"RUN {s['suite']} {s['test']}")
        return
    for s in m["suites"]:
        if s["status"] == "active":
            print(f"RUN {s['suite']} {s['test']}")
    for s in m["suites"]:
        if s["status"] == "pending":
            print(f"PENDING {s['suite']} {s['issue']}")


def cmd_controls(a):
    s = suite_entry(manifest(), a.suite)
    for c in s.get("negative_controls", []):
        print(c)


def parse_results(log: Path) -> list[dict]:
    out = []
    for line in log.read_text(encoding="utf-8", errors="replace").splitlines():
        if line.startswith("RESULT "):
            out.append(json.loads(line[len("RESULT "):]))
    return out


def scenario_index():
    sc = load_json(BUNDLE / "capture/scenarios.json")
    fam = {}
    expect = {}
    for s in sc["scenarios"]:
        fam[s["id"]] = s["family"]
        for o in s["oracle"]:
            expect[o["id"]] = o["expect"]
    controls = {c["id"]: c for c in sc["negative_controls"]}
    return sc, fam, expect, controls


def validate_result(r: dict, suite: dict, fam: dict, expect: dict, errs: list):
    rid = r.get("result_id", "?")
    if list(sorted(r)) != sorted(FIELDS):
        errs.append(f"{rid}: fields {sorted(r)} != schema fields")
        return
    if not re.fullmatch(r"R-[A-Za-z0-9]+(-[A-Za-z0-9]+)*", r["result_id"]):
        errs.append(f"{rid}: bad result_id")
    prefix = suite.get("result_prefix")
    if prefix and not r["result_id"].startswith(prefix):
        errs.append(f"{rid}: result_id lacks suite prefix {prefix}")
    if r["suite"] != suite["suite"]:
        errs.append(f"{rid}: suite {r['suite']} != {suite['suite']}")
    if r["issue"] != suite["issue"]:
        errs.append(f"{rid}: issue {r['issue']} != {suite['issue']}")
    if r["candidate"] not in CANDIDATES or r["candidate"] not in suite["candidates"]:
        errs.append(f"{rid}: candidate {r['candidate']} not declared for suite")
    if r["layer"] not in LAYERS:
        errs.append(f"{rid}: bad layer")
    if r["verdict"] not in VERDICTS:
        errs.append(f"{rid}: bad verdict")
    if r["layer"] == "proposed-contract" and r["verdict"] != "proposed":
        errs.append(f"{rid}: proposed-contract must carry verdict proposed")
    if r["verdict"] == "proposed" and r["layer"] != "proposed-contract":
        errs.append(f"{rid}: verdict proposed only for layer proposed-contract")
    if fam.get(r["scenario"]) != r["family"]:
        errs.append(f"{rid}: family {r['family']} != frozen {fam.get(r['scenario'])}")
    exp = r["expected"]
    a = exp.get("assertion") if isinstance(exp, dict) else None
    if a is None or not a.startswith(r["scenario"] + "."):
        errs.append(f"{rid}: expected.assertion missing or not in scenario")
    elif exp.get("oracle") != expect.get(a):
        errs.append(f"{rid}: expected.oracle differs from the frozen text of {a}")
    if evidence_hash(r) != r["evidence_hash"]:
        errs.append(f"{rid}: evidence_hash does not match canonical recomputation")
    if not r["command"] or not r["case"]:
        errs.append(f"{rid}: empty command/case")


def counts(results):
    by = {"by_verdict": {}, "by_layer": {}, "by_candidate": {}}
    for r in results:
        for key, field in (("by_verdict", "verdict"), ("by_layer", "layer"), ("by_candidate", "candidate")):
            by[key][r[field]] = by[key].get(r[field], 0) + 1
    return {k: dict(sorted(v.items())) for k, v in by.items()}


def measurement_missing(meas: dict, by_id: dict, results: list[dict]) -> list[str]:
    """Why a mandatory measurement is unsatisfied ([] = satisfied). Supplemental results never
    satisfy one: a listed supplemental id is an error, and `scenario_accept` only looks at
    non-supplemental results."""
    acc = set(meas.get("accept", ["pass"]))
    sacc = set(meas.get("scenario_accept", ["pass"]))
    frozen_results = [r for r in results if not is_supplemental(r)]
    missing = []
    for rid in meas.get("results", []):
        r = by_id.get(rid)
        if r is not None and is_supplemental(r):
            missing.append(f"{rid}=supplemental (never satisfies a mandatory measurement)")
        elif r is None or r["verdict"] not in acc:
            missing.append(f"{rid}={'absent' if r is None else r['verdict']}")
    for s in meas["scenarios"]:
        if not any(r["scenario"] == s and r["verdict"] in sacc for r in frozen_results):
            missing.append(f"{s}: no result with verdict in {sorted(sacc)}")
    if not meas.get("results"):
        missing.append("no required result ids declared")
    return missing


def cmd_check(a):
    m = manifest()
    suite = suite_entry(m, a.suite)
    if suite["status"] != "active":
        die(2, f"suite {a.suite} is pending")
    sc, fam, expect, nc_index = scenario_index()
    cov = load_json(BUNDLE / m["coverage_file"])
    logdir = Path(a.logdir)
    errs: list[str] = []

    main_log = logdir / f"{a.suite}.log"
    main_exit = int((logdir / f"{a.suite}.exit").read_text().strip())
    results = parse_results(main_log)
    if main_exit != 0:
        errs.append(f"cargo test exited {main_exit} (see log tail above)")
    if not results:
        errs.append("accidentally empty suite: zero RESULT lines")
    ids = [r.get("result_id") for r in results]
    dup = sorted({i for i in ids if ids.count(i) > 1})
    if dup:
        errs.append(f"duplicate result ids: {dup}")
    for r in results:
        validate_result(r, suite, fam, expect, errs)
    fails = [r["result_id"] for r in results if r.get("verdict") == "fail"]
    if fails:
        errs.append(f"unexpected fail verdicts: {fails}")
    by_id = {r["result_id"]: r for r in results if "result_id" in r}
    errs.extend(supplemental_errors(results))
    frozen_results = [r for r in results if not is_supplemental(r)]

    # Mandatory measurements (supplemental results never satisfy one).
    satisfied = []
    for meas in suite["measurements"]:
        missing = measurement_missing(meas, by_id, results)
        if missing:
            errs.append(f"mandatory measurement {meas['id']} missing: {missing}")
        else:
            satisfied.append(meas["id"])

    # Coverage completeness: every assertion of every family the coverage
    # matrix marks tested/unsupported for a covered candidate has a result.
    cov_missing = []
    for cand in suite.get("coverage_candidates", []):
        for fc in cov["family_candidate"]:
            disp = fc["candidates"][cand]["disposition"]
            if disp not in ("tested", "unsupported"):
                continue
            for s in fc["scenarios"]:
                for o in next(x for x in sc["scenarios"] if x["id"] == s)["oracle"]:
                    if not any(r["candidate"] == cand and r["expected"].get("assertion") == o["id"]
                               for r in frozen_results):
                        cov_missing.append(f"{cand}:{o['id']}")
    if cov_missing:
        errs.append(f"coverage cells without a result: {cov_missing}")

    # Negative controls.
    nc_records = []
    for cid in suite.get("negative_controls", []):
        c = nc_index.get(cid)
        if c is None:
            errs.append(f"unknown negative control {cid}")
            continue
        ex = logdir / f"{a.suite}.{cid}.exit"
        lg = logdir / f"{a.suite}.{cid}.log"
        if not ex.exists():
            errs.append(f"negative control {cid} was not run")
            continue
        code = int(ex.read_text().strip())
        nres = parse_results(lg)
        flipped = [r for r in nres if r.get("verdict") == "fail"
                   and r["expected"].get("assertion") == c["assertion"]
                   and r["expected"].get("negative_control") == cid]
        others = [r["result_id"] for r in nres if r.get("verdict") == "fail" and r not in flipped]
        ok = code != 0 and len(flipped) >= 1 and not others
        if not ok:
            errs.append(f"negative control {cid}: exit={code}, flipped-fails={len(flipped)}, other-fails={others}")
        nc_records.append({
            "control_id": cid,
            "scenario": c["scenario"],
            "family": c["family"],
            "assertion": c["assertion"],
            "suite": a.suite,
            "command": f"PIM_PROBE_NEGATIVE_CONTROL={cid} {a.command}",
            "env": f"PIM_PROBE_NEGATIVE_CONTROL={cid}",
            "expected_exit": "non-zero",
            "observed_exit": code,
            "verdict": "pass" if ok else "fail",
        })

    evidence = {
        "suite": a.suite,
        "issue": suite["issue"],
        "source_revision": a.source_revision,
        "command": a.command,
        "exit": 0,
        "results": sorted(results, key=lambda r: r.get("result_id", "")),
        "negative_controls": nc_records,
        "counts": counts(results),
    }
    c = evidence["counts"]
    print(f"[{a.suite}] results={len(results)} by_verdict={c['by_verdict']} by_layer={c['by_layer']} "
          f"by_candidate={c['by_candidate']}")
    print(f"[{a.suite}] mandatory measurements satisfied {len(satisfied)}/{len(suite['measurements'])}: {satisfied}")
    print(f"[{a.suite}] negative controls verified "
          f"{sum(1 for n in nc_records if n['verdict'] == 'pass')}/{len(suite.get('negative_controls', []))}")

    target = BUNDLE / suite["evidence"]
    if errs:
        for e in errs:
            print(f"[{a.suite}] FAIL: {e}")
        sys.exit(1)
    if a.mode == "capture":
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(json.dumps(evidence, indent=1, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")
        print(f"[{a.suite}] wrote {target.relative_to(BUNDLE)}")
        return
    if not target.exists():
        print(f"[{a.suite}] FAIL: committed evidence {target.relative_to(BUNDLE)} is missing (run --capture {a.suite})")
        sys.exit(1)
    committed = load_json(target)
    stale = []
    fresh_h = {r["evidence_hash"] for r in results}
    old_h = {r.get("evidence_hash") for r in committed.get("results", [])}
    for r in committed.get("results", []):
        if evidence_hash(r) != r.get("evidence_hash"):
            stale.append(f"committed {r.get('result_id')}: evidence_hash does not match its content")
    if fresh_h != old_h:
        stale.append(f"evidence_hash set differs: {len(fresh_h - old_h)} new, {len(old_h - fresh_h)} missing")
        for r in results:
            if r["evidence_hash"] not in old_h:
                stale.append(f"  changed/new {r['result_id']}")
    if committed.get("source_revision") != a.source_revision:
        stale.append(f"source_revision {committed.get('source_revision')} != current {a.source_revision}")
    if {n["control_id"]: n["verdict"] for n in committed.get("negative_controls", [])} != \
            {n["control_id"]: n["verdict"] for n in nc_records}:
        stale.append("negative_controls differ from the committed record")
    if stale:
        for s in stale[:40]:
            print(f"[{a.suite}] STALE: {s}")
        sys.exit(1)
    print(f"[{a.suite}] evidence up to date: {target.relative_to(BUNDLE)} ({len(fresh_h)} hashes match)")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    pp = sub.add_parser("plan")
    pp.add_argument("--only")
    pp.add_argument("--capture", nargs="*")
    pc = sub.add_parser("controls")
    pc.add_argument("--suite", required=True)
    pk = sub.add_parser("check")
    pk.add_argument("--suite", required=True)
    pk.add_argument("--logdir", required=True)
    pk.add_argument("--mode", choices=["check", "capture"], required=True)
    pk.add_argument("--source-revision", required=True)
    pk.add_argument("--command", required=True)
    a = p.parse_args()
    {"plan": cmd_plan, "controls": cmd_controls, "check": cmd_check}[a.cmd](a)


if __name__ == "__main__":
    main()
