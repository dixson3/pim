#!/usr/bin/env python3
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""plan-006 Issue 5.2: generate and verify design/traceability.md.

Bidirectional map  requirement (LC/EI/CM) -> ADR clause(s) -> scenarios -> probe cases ->
result -> SC, and scenario -> requirements, SC -> issues/evidence.

Sources (read-only): design/grounding.md (requirements), design/scenario-matrix.md (scenarios),
design/lifecycle-adr.md, design/edge-identity-adr.md, design/compatibility.md,
design/policy-matrix.md (clauses, dispositions, decision IDs), evidence/edge-identity.md
(S-EI dispositions), design/decision-package.md (PD-n decision IDs) and the saved stdout of the
four probe targets (`run.sh <t> > LOGS/<t>.log`).

The LC clause mapping below (LC_MAP) is the hand-authored part (R5.1-C4). EI and CM rows are
taken from the ADRs' own traceability tables. Everything else is derived.

Usage (from the plan bundle directory):
  uv run --no-project python design/traceability_check.py generate --logs DIR  > /tmp/gen.md
  uv run --no-project python design/traceability_check.py check    --logs DIR
`check` regenerates every table, compares it with the text between the GENERATED markers in
design/traceability.md and runs the completeness assertions; exit 0 iff all hold.
MIT, James Dixson.
"""

from __future__ import annotations

import argparse
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent  # plan bundle
DOCS = {
    "lifecycle": "design/lifecycle-adr.md",
    "policy": "design/policy-matrix.md",
    "edge": "design/edge-identity-adr.md",
    "compat": "design/compatibility.md",
    "package": "design/decision-package.md",
}
TARGETS = ["baseline", "lifecycle_models", "edge_models", "compatibility"]
TARGET_SC = {"baseline": "SC2", "lifecycle_models": "SC3", "edge_models": "SC4", "compatibility": "SC5"}
DOC_SC = {"lifecycle": "SC3", "policy": "SC3", "edge": "SC4", "compat": "SC5"}
# Scenarios whose evidence is the Issue 5.2 validation run, not a probe case.
VALIDATION_SCEN = {"S-CM-012": "binding-parity recipe (evidence/validation.md §3)"}
# Disposition addendum for scenarios the compatibility contract deferred to Issue 5.2.
VALIDATION_DISP = {"S-CM-012": "deferred to Issue 5.2 by compatibility.md; recipe run in 5.2: PASS (15 steps identical; covers the `Pim` facade/bindings, not legacy `PimStore`/`pim.Store` or the facade `query` default)"}
VALIDATION_REQ = {"CM-06", "CM-13"}

# ---------------------------------------------------------------------------------------------
# Hand-authored LC mapping (resolves R5.1-C4). clauses: "doc token" pairs; every token is
# checked to occur in that document. result: what the evidence shows (layer-labelled).
# decision: "evidence" (+ notes) or the explicit unresolved decision IDs.
LC_MAP: dict[str, tuple[list[str], str, str]] = {
    "LC-01": (["lifecycle C2", "lifecycle OD-5"], "measured: core `closed` wins; Set status=open after Close leaves effective closed", "evidence; any change is OD-5"),
    "LC-02": (["lifecycle C12", "lifecycle P-LIST", "compat C11", "compat CD-9"], "measured: `--status` = effective, `--open/--closed` and facade `query` = core, tombstones omitted", "evidence; facade default is CD-9"),
    "LC-03": (["lifecycle C2", "lifecycle S-LC-021", "lifecycle OD-5"], "measured: closed->Close, from core-closed->Set+Reopen, else Set; reopen sets initial status; direct Set status=closed fires no Close", "evidence; unchanged by the proposal"),
    "LC-04": (["lifecycle C3", "lifecycle P-CAND"], "measured S-LC-001/002/043; model: unchanged in every candidate", "evidence"),
    "LC-05": (["lifecycle C4", "lifecycle C5", "lifecycle P-SAT", "lifecycle D5"], "measured: tombstoned satisfies, missing unsatisfied; model both tombstone settings", "evidence; tombstone part is OD-3"),
    "LC-06": (["lifecycle C11", "lifecycle D6", "lifecycle P-EXPLAIN"], "measured S-LC-018 blocked=true, not a candidate; model S in all 6 candidates", "evidence; presentation is OD-6"),
    "LC-07": (["lifecycle D1", "lifecycle G-P2", "lifecycle G-P4", "lifecycle P-MUT", "policy PG-2"], "measured: 12 local ops + incoming edge rejected (`conflict`); replay materializes; no untombstone op", "evidence; erasure is OD-10"),
    "LC-08": (["lifecycle C6", "lifecycle P-INSPECT", "edge D12"], "measured: full-id inspection of tombstoned nodes; edges and index entries kept", "evidence"),
    "LC-09": (["lifecycle C7", "lifecycle P-HIST", "edge D6"], "measured: removed edge leaves both indexes; journal keeps it; model history follows it", "evidence"),
    "LC-10": (["lifecycle C10", "lifecycle OD-4", "policy C2"], "measured S-LC-025: issue spec interprets the prov target (blocked)", "evidence; destination-spec alternative is OD-4"),
    "LC-11": (["lifecycle C1", "lifecycle S-LC-022", "lifecycle D4"], "measured S-LC-022: bound rule close -> `unknown_status`; `--raw` close ok", "evidence; unchanged by the proposal"),
    "LC-12": (["lifecycle C13", "lifecycle G-P3", "compat C10"], "measured: local Close 1 trigger, sync+rebuild 0; model: participation fires none", "evidence; new event kind is OD-7"),
    "LC-13": (["lifecycle P-SAT", "policy PG-1", "lifecycle ORACLE-001"], "model: A2/A3 S in every configuration (definitional under P-SAT, R5.1-C2); A1-shared V (S-LC-010@i1g1), A1d V, ORACLE-001 V; production probe owed (lifecycle Implementation status item 9)", "evidence (model); acceptance PD-1"),
    "LC-14": (["lifecycle P-INSPECT", "lifecycle P-HIST"], "measured (X2) + model S in all 6 candidates", "evidence"),
    "LC-15": (["lifecycle D5", "lifecycle C8", "lifecycle C9"], "measured S-LC-023 accepted and retracted both done; model A1-shared V (hide overwrites domain state)", "evidence"),
    "LC-16": (["lifecycle G-P1", "lifecycle D5", "compat C2", "policy PG-6"], "model S-LC-033 A2/A3 S, A1 V; S-CM-008 M1 Close->Excluded V", "evidence"),
    "LC-17": (["lifecycle G-P1", "lifecycle G-P2", "lifecycle OD-14"], "model: A2 S in all 4 configurations; A3 V under issue v2 (S-LC-039, restore reverts to derived)", "evidence; reading of LC-17 is OD-14"),
    "LC-18": (["lifecycle D1"], "model: 720 orderings converge (S-LC-032); measured Close/Reopen equal-lamport LWW (S-LC-035)", "evidence"),
    "LC-19": (["lifecycle P-AUDIT", "compat C10", "compat K7"], "measured: 7 cold-rebuild projections equal, 0 triggers; URL non-access inferred", "evidence"),
    "LC-20": (["lifecycle P-TENANT"], "measured S-LC-026/027 (R1; R5/R6 inferred) + model S", "evidence"),
    "LC-21": (["policy C3", "edge D10"], "measured S-LC-025, S-EI-015 (same id in both views)", "evidence"),
    "LC-22": (["lifecycle G-P5", "lifecycle D3"], "model S-LC-037 all candidates + `S-LC-037[A2-layered]`", "evidence; storage location is OD-9"),
    "LC-23": (["lifecycle P-CAND"], "model reports `ready_all` vs `ready_default`", "decision OD-2, OD-13"),
    "LC-24": (["lifecycle Decision (proposed)", "lifecycle OD-1", "lifecycle OD-13", "lifecycle A1-views-only"], "model: 1070 cases, 4 configurations (A2 0 V everywhere, A3 2/1 V under issue v2, A1-shared 8-11 V)", "decision OD-1, OD-13, PD-1"),
    "LC-25": (["lifecycle D5", "lifecycle OD-3"], "measured: tombstoned unfinished blocker releases dependents; model both settings", "decision OD-3"),
    "LC-26": (["lifecycle D6", "lifecycle P-EXPLAIN"], "measured + model S-LC-018", "decision OD-6"),
    "LC-27": (["lifecycle OD-5"], "measured S-LC-019/020; not modelled", "decision OD-5"),
    "LC-28": (["lifecycle OD-4", "policy C2"], "measured source-spec; model both interpretations, participation neutral", "decision OD-4"),
    "LC-29": (["lifecycle D4", "compat C12", "lifecycle OD-14"], "model: A2 0 nodes change, A3 1 node, A3lw V; reverse rebind v2->v1 not modelled (U10); measured S-CM-013 replay total", "proposed answer lifecycle D4 under A2; decision OD-1, OD-14, PD-1"),
    "LC-30": (["lifecycle D4", "policy C5"], "measured S-LC-022/028 (no `ready`, raw writes unvalidated); model A2/A3 S, A1 N", "proposed answer lifecycle D4 (participation available, default Included, still no `ready`); no dedicated OD: decided by PD-1"),
    "LC-31": (["lifecycle D4", "policy PG-8", "policy PG-10"], "model S-LC-038: A3 static S; A3lw V on S-LC-033/036/039", "n/a under A2; decision OD-1, OD-14, PD-1"),
    "LC-32": (["lifecycle D3", "lifecycle P-NORMAL", "edge D7", "edge D12"], "model S-LC-015/016 A2/A3 S, A1 V; measured S-LC-017; edge model S-EI-014 I2 S", "decision OD-11 (proposed answer edge D7), ED-9, ED-11, PD-1, PD-2"),
    "LC-33": (["lifecycle D5", "lifecycle G-P2", "lifecycle OD-10"], "measured S-LC-041 (no untombstone); model S-LC-034", "decision OD-10"),
    "LC-34": (["lifecycle P-MUT", "lifecycle OD-7"], "model S-LC-039 A2 S, A1 V; S-LC-009 exclusion is not a gate predicate", "decision OD-7 (gate interface to #8)"),
    "LC-35": (["lifecycle P-AUDIT"], "measured S-LC-040 + model S", "evidence"),
}

# SC -> issues, evidence, status (status of SC6 is fixed: it needs the final handoff review).
SC_ROWS = [
    ("SC1", "1.1, 2.2, 3.2, 5.2", "design/grounding.md, lifecycle-adr.md, edge-identity-adr.md, compatibility.md, traceability.md (this map)", "evidence complete; pending operator decision (proposals only)"),
    ("SC2", "1.2", "evidence/baseline.md; `run.sh baseline` (evidence/validation.md §1)", "PASS"),
    ("SC3", "2.1, 2.2", "evidence/lifecycle.md; `run.sh lifecycle_models`", "PASS"),
    ("SC4", "3.1, 3.2", "evidence/edge-identity.md; `run.sh edge_models`", "PASS"),
    ("SC5", "4.1, 4.2", "evidence/compatibility-baseline.md, evidence/compatibility.md; `run.sh compatibility`", "PASS"),
    ("SC6", "5.1, 5.2", "evidence/independent-review.md, evidence/validation.md, design/decision-package.md, evidence/final-handoff-review.md (not yet written)", "pending final handoff review"),
]

BEGIN, END = "<!-- GENERATED:BEGIN -->", "<!-- GENERATED:END -->"


def read(rel: str) -> str:
    return (ROOT / rel).read_text()


def table_rows(text: str, first: str) -> list[list[str]]:
    rows = []
    for line in text.splitlines():
        if re.match(rf"^\| {first} \|", line):
            rows.append([c.strip() for c in line.strip().strip("|").split("|")])
    return rows


def requirements() -> dict[str, dict]:
    g = read("design/grounding.md")
    out = {}
    for r in table_rows(g, r"(?:LC|EI|CM)-\d{2}"):
        out[r[0]] = {"class": r[2], "scen": re.findall(r"S-(?:LC|EI|CM)-\d{3}", r[4])}
    return out


def scenarios() -> dict[str, dict]:
    s = read("design/scenario-matrix.md").split("## 5. Scenarios")[1].split("## 6.")[0]
    out = {}
    for r in table_rows(s, r"S-(?:LC|EI|CM)-\d{3}"):
        out[r[0]] = {"reqs": re.findall(r"(?:LC|EI|CM)-\d{2}", r[3]), "layer": r[4], "target": r[5]}
    return out


def cases(logs: Path | None) -> dict[str, Counter]:
    per = defaultdict(Counter)
    if logs is None:
        return per
    for t in TARGETS:
        p = logs / f"{t}.log"
        assert p.exists(), f"missing probe log {p}"
        txt = p.read_text()
        n = int(re.search(rf"^CASES {t}=(\d+)$", txt, re.M).group(1))
        assert n > 0 and re.search(r"^probe-exit: 0$", txt, re.M), f"{t}: not a passing run"
        for line in txt.splitlines():
            m = re.match(r"^CASE (\S+) ", line)
            if m:
                for sid in set(re.findall(r"S-(?:LC|EI|CM)-\d{3}", m.group(1))):
                    per[sid][t] += 1
    return per


def dispositions() -> dict[str, str]:
    d = {}
    lc = read(DOCS["lifecycle"]).split("## Scenario dispositions")[1].split("**Count")[0]
    for r in table_rows(lc, r"S-LC-\d{3}"):
        d[r[0]] = r[1]
    cm = read(DOCS["compat"]).split("\n## Scenario dispositions")[1]
    for r in table_rows(cm, r"S-CM-\d{3}"):
        d[r[0]] = r[1]
    ei = read("evidence/edge-identity.md").split("## 5.")[1].split("**Coverage count.**")[0]
    for r in table_rows(ei, r"S-EI-\d{3}"):
        cells = [c.replace("*", "") for c in r[2:8]]
        d[r[0]] = "real-only (model analogue in evidence §5)" if "—" in cells else "model I1/I2ik/I2im/I2mk/I3k/I3m = " + "/".join(cells)
    return d


def decision_ids() -> set[str]:
    ids = set()
    for k, pat in (("lifecycle", r"OD-\d+"), ("edge", r"ED-\d+"), ("compat", r"CD-\d+")):
        ids |= set(re.findall(rf"^\| ({pat}) \|", read(DOCS[k]), re.M))
    pkg = ROOT / DOCS["package"]
    if pkg.exists():
        ids |= set(re.findall(r"^\| (PD-\d+) \|", pkg.read_text(), re.M))
    return ids


def clause_ok(ref: str) -> bool:
    doc, tok = ref.split(" ", 1)
    text = read(DOCS[doc])
    return re.search(rf"(?<![\w-]){re.escape(tok)}(?![\w-])", text) is not None


def fmt_cases(sids: list[str], per: dict[str, Counter]) -> str:
    tot = Counter()
    for s in sids:
        tot.update(per.get(s, Counter()))
    return ", ".join(f"{t} {tot[t]}" for t in TARGETS if tot[t]) or "none"


def sc_for(req: str, sids: list[str], per, clause_docs: set[str]) -> str:
    sc = {"SC1"}
    for s in sids:
        for t, n in per.get(s, Counter()).items():
            if n:
                sc.add(TARGET_SC[t])
        if s in VALIDATION_SCEN:
            sc.add("SC6")
    sc |= {DOC_SC[d] for d in clause_docs if d in DOC_SC}
    if req in VALIDATION_REQ:
        sc.add("SC6")
    return ", ".join(sorted(sc))


def generate(per) -> tuple[str, list[str], dict]:
    reqs, scen, disp, dec = requirements(), scenarios(), dispositions(), decision_ids()
    errors: list[str] = []
    out: list[str] = []
    stats = Counter()

    # --- forward: LC ---
    out += ["### F1. Lifecycle requirements (LC-01…LC-35)", "",
            "| Req | Class | ADR clause(s) | Scenarios | Probe cases (target count) | Result | Disposition / decision | SC |",
            "| :-- | :-- | :-- | :-- | :-- | :-- | :-- | :-- |"]
    for rid in sorted(r for r in reqs if r.startswith("LC")):
        if rid not in LC_MAP:
            errors.append(f"{rid}: no LC_MAP entry")
            continue
        clauses, result, disposition = LC_MAP[rid]
        for c in clauses:
            if not clause_ok(c):
                errors.append(f"{rid}: clause '{c}' not found in {DOCS[c.split()[0]]}")
        sids = reqs[rid]["scen"]
        docs = {c.split()[0] for c in clauses}
        out.append(f"| {rid} | {reqs[rid]['class']} | {'; '.join(clauses)} | {', '.join(sids)} | {fmt_cases(sids, per)} | {result} | {disposition} | {sc_for(rid, sids, per, docs)} |")
        stats["LC"] += 1
        _check_req(rid, reqs[rid], disposition, sids, per, dec, errors)

    # --- forward: EI and CM, taken from the ADRs' own traceability tables ---
    for prefix, doc, title, split in (
        ("EI", "edge", "### F2. Edge-identity requirements (EI-01…EI-20)", "## Requirement traceability"),
        ("CM", "compat", "### F3. Compatibility requirements (CM-01…CM-14)", "\n## Requirement traceability"),
    ):
        t = read(DOCS[doc]).split(split)[1].split("**Coverage")[0]
        rows = {r[0]: r for r in table_rows(t, rf"{prefix}-\d{{2}}")}
        out += ["", title, "",
                f"Clause and evidence/decision cells are copied from the {DOCS[doc].split('/')[1]} traceability table (prefix `{doc}`).", "",
                "| Req | Class | ADR clause(s) | Scenarios | Probe cases (target count) | Evidence or decision (from the ADR) | SC |",
                "| :-- | :-- | :-- | :-- | :-- | :-- | :-- |"]
        for rid in sorted(r for r in reqs if r.startswith(prefix)):
            if rid not in rows:
                errors.append(f"{rid}: missing from {DOCS[doc]} traceability table")
                continue
            r = rows[rid]
            sids = reqs[rid]["scen"]
            out.append(f"| {rid} | {reqs[rid]['class']} | {doc} {r[2]} | {', '.join(sids)} | {fmt_cases(sids, per)} | {r[3]} | {sc_for(rid, sids, per, {doc})} |")
            stats[prefix] += 1
            _check_req(rid, reqs[rid], r[3], sids, per, dec, errors)

    # --- reverse: scenarios ---
    out += ["", "### R1. Scenarios → requirements, cases, disposition", "",
            "| Scenario | Requirements | Layer | Matrix target(s) | Probe cases (target count) | Disposition | SC |",
            "| :-- | :-- | :-- | :-- | :-- | :-- | :-- |"]
    for sid in sorted(scen):
        s = scen[sid]
        for r in s["reqs"]:
            if r not in reqs:
                errors.append(f"{sid}: cites undefined requirement {r}")
        c = fmt_cases([sid], per)
        if c == "none":
            if sid in VALIDATION_SCEN:
                c = "none; " + VALIDATION_SCEN[sid]
                stats["scen-validation-only"] += 1
            elif per:
                errors.append(f"{sid}: no probe case and no validation evidence")
        else:
            stats["scen-with-cases"] += 1
        if sid not in disp:
            errors.append(f"{sid}: no disposition in the ADR/evidence tables")
        sc = {"SC1"} | {TARGET_SC[t] for t in per.get(sid, {}) if per[sid][t]}
        if sid in VALIDATION_SCEN:
            sc.add("SC6")
        d = VALIDATION_DISP.get(sid, disp.get(sid, "**MISSING**"))
        out.append(f"| {sid} | {', '.join(s['reqs'])} | {s['layer']} | {s['target']} | {c} | {d} | {', '.join(sorted(sc))} |")
        stats["S-" + sid[2:4]] += 1
    # requirement <-> scenario consistency in both directions
    for rid, r in reqs.items():
        for sid in r["scen"]:
            if sid not in scen:
                errors.append(f"{rid}: cites undefined scenario {sid}")
    # --- reverse: SC ---
    out += ["", "### R2. Success criteria → issues and evidence", "",
            "| SC | Discharged by (plan) | Evidence | Status |", "| :-- | :-- | :-- | :-- |"]
    out += [f"| {a} | {b} | {c} | {d} |" for a, b, c, d in SC_ROWS]
    return "\n".join(out) + "\n", errors, stats


def _check_req(rid, req, disposition, sids, per, dec, errors):
    cited = set(re.findall(r"\b(?:OD|ED|CD|PD)-\d+\b", disposition))
    for d in cited:
        if d not in dec:
            errors.append(f"{rid}: decision {d} is not defined in any decision table")
    has_cases = any(sum(per.get(s, Counter()).values()) for s in sids) or any(s in VALIDATION_SCEN for s in sids)
    if req["class"].startswith("decision-question"):
        if not cited:
            errors.append(f"{rid}: decision-question without an explicit decision ID")
    elif per and not has_cases:
        errors.append(f"{rid}: {req['class']} requirement without probe evidence")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("mode", choices=["generate", "check"])
    ap.add_argument("--logs", type=Path, help="dir with <target>.log stdout of the four run.sh targets")
    a = ap.parse_args()
    per = cases(a.logs)
    gen, errors, stats = generate(per)
    if a.mode == "generate":
        sys.stdout.write(gen)
    else:
        doc = read("design/traceability.md")
        embedded = doc.split(BEGIN)[1].split(END)[0].strip("\n") + "\n"
        if embedded != gen:
            errors.append("design/traceability.md generated section differs from regenerated output")
    reqs = requirements()
    print(f"requirements: LC {stats['LC']}/{sum(r.startswith('LC') for r in reqs)}, "
          f"EI {stats['EI']}/{sum(r.startswith('EI') for r in reqs)}, "
          f"CM {stats['CM']}/{sum(r.startswith('CM') for r in reqs)}; "
          f"scenarios: S-LC {stats['S-LC']}, S-EI {stats['S-EI']}, S-CM {stats['S-CM']} "
          f"(with probe cases {stats['scen-with-cases']}, validation-only {stats['scen-validation-only']}); "
          f"decision IDs known {len(decision_ids())}; errors {len(errors)}", file=sys.stderr)
    for e in errors:
        print("ERROR " + e, file=sys.stderr)
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
