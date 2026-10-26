#!/usr/bin/env -S uv run --no-project --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Merge per-group contract extractions into capture/consumer-contracts.json (plan-007 Issue 1.3).

Verifies each row against the pinned source before accepting it: the caller path exists at the
rev, the line range is inside the file, the excerpt occurs (whitespace-normalized) within the
range +-3 lines, and every call_site_id exists in call-sites.json. Rows failing a check are kept
but flagged in `verification`, never silently dropped. Adds the excerpt's sha256 and the rev.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

ENUMS = {
    "classification": {"required", "optional", "excluded", "unresolved"},
    "boundary": {"adapter-syntax", "app-policy", "library-capability", "unresolved", "excluded"},
    "evidence": {"source", "mock", "source+mock"},
}
FAMILIES = {f"F{i}" for i in range(1, 11)}


def norm(s: str) -> str:
    return re.sub(r"\s+", " ", s).strip()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--inputs", nargs="+", required=True)
    ap.add_argument("--call-sites", required=True)
    ap.add_argument("--source-root", required=True)
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    cs = json.loads(Path(a.call_sites).read_text())
    rev = cs["source_rev"]
    cs_ids = {c["id"]: c for c in cs["candidates"]}
    cache: dict[str, list[str] | None] = {}

    def lines_of(path):
        if path not in cache:
            r = subprocess.run(["git", "-C", a.source_root, "show", f"{rev}:{path}"], capture_output=True)
            cache[path] = r.stdout.decode(errors="replace").splitlines() if r.returncode == 0 else None
        return cache[path]

    contracts, scen, gaps, questions, groups = [], [], [], [], []
    for inp in a.inputs:
        g = json.loads(Path(inp).read_text())
        groups.append({"group": g["group"], "files_read": g.get("files_read", [])})
        for c in g["contracts"]:
            v = []
            caller = c.get("caller", {})
            src = lines_of(caller.get("path", ""))
            ranges = [re.fullmatch(r"(\d+)(?:-(\d+))?", r.strip()) for r in str(caller.get("lines", "")).split(",")]
            if src is None:
                v.append("caller-path-missing-at-rev")
            elif not ranges or not all(ranges):
                v.append("line-range-unparseable")
            else:
                spans = [(int(r.group(1)), int(r.group(2) or r.group(1))) for r in ranges]
                if not all(1 <= lo <= hi <= len(src) for lo, hi in spans):
                    v.append("line-range-outside-file")
                window = " ".join(norm(" ".join(src[max(0, lo - 4):hi + 3])) for lo, hi in spans)
                for part in re.split(r"\n|…|\.\.\.(?![\"'])", c.get("excerpt", "")):
                    frag = norm(part).strip(" `*>")[:50]
                    if len(frag) >= 8 and frag not in window and norm(frag.replace("``", "`")) not in window:
                        v.append("excerpt-not-found-in-range")
                        break
            bad = [i for i in c.get("call_site_ids", []) if i not in cs_ids]
            if bad:
                v.append(f"unknown-call-site-ids:{len(bad)}")
            for k, allowed in ENUMS.items():
                if c.get(k) not in allowed:
                    v.append(f"bad-{k}:{c.get(k)}")
            if not set(c.get("families", [])) <= FAMILIES:
                v.append("bad-family")
            path_mismatch = [i for i in c.get("call_site_ids", []) if i in cs_ids and cs_ids[i]["path"] != caller.get("path")]
            c["rev"] = rev
            c["excerpt_sha256"] = hashlib.sha256(c.get("excerpt", "").encode()).hexdigest()
            c["verification"] = {"status": "ok" if not v else "flagged", "issues": v,
                                 "call_sites_in_other_files": len(path_mismatch)}
            c["call_site_ids"] = [i for i in c.get("call_site_ids", []) if i in cs_ids]
            contracts.append(c)
        for s in g.get("scenario_candidates", []):
            s["group"] = g["group"]
            scen.append(s)
        for x in g.get("family_gaps", []):
            x["group"] = g["group"]
            gaps.append(x)
        questions += [{"group": g["group"], "question": q} for q in g.get("open_questions", [])]

    fam_count = {f: sum(f in c.get("families", []) for c in contracts) for f in sorted(FAMILIES, key=lambda x: int(x[1:]))}
    out = {
        "schema": "plan-007/consumer-contracts/v1",
        "source_rev": rev,
        "method": "Four read-only extraction agents (groups A-D) deep-read consumers, parsers and tests at the pinned rev; rows merged and mechanically verified by probes/build_contracts.py. Boundary labels are hypotheses.",
        "groups": groups,
        "counts": {
            "contracts": len(contracts),
            "by_classification": {k: sum(c["classification"] == k for c in contracts) for k in ENUMS["classification"]},
            "by_boundary": {k: sum(c["boundary"] == k for c in contracts) for k in ENUMS["boundary"]},
            "by_evidence": {k: sum(c["evidence"] == k for c in contracts) for k in ENUMS["evidence"]},
            "by_family": fam_count,
            "verification_flagged": sum(c["verification"]["status"] != "ok" for c in contracts),
        },
        "contracts": contracts,
        "family_gaps": gaps,
        "open_questions": questions,
        "scenario_candidates": scen,
    }
    Path(a.out).write_text(json.dumps(out, indent=1, ensure_ascii=False) + "\n")
    print(json.dumps(out["counts"]))
    for c in contracts:
        if c["verification"]["status"] != "ok":
            print(c["id"], c["caller"].get("path"), c["caller"].get("lines"), c["verification"]["issues"])
    return 0


if __name__ == "__main__":
    sys.exit(main())
