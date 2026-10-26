#!/usr/bin/env -S uv run --no-project --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Roll retained baseline runs up into evidence/baseline/results.json (plan-007 Issue 2.2).

Mechanical: per-scenario statuses, check outcomes (expected/actual) and repeat stability are read
from raw/<id>/run-*.json; interpretation.json supplies the labelled main-session reading. Each raw
file is hashed so packaged evidence can be verified. Per-family dispositions are derived, never
asserted: a family is `measured` only if at least one of its scenarios actually ran.
"""
from __future__ import annotations

import hashlib
import json
import sys
from pathlib import Path

BUNDLE = Path(__file__).resolve().parent.parent


def main() -> int:
    scen = json.loads((BUNDLE / "capture/scenarios.json").read_text())
    summ = {s["id"]: s for s in json.loads((BUNDLE / "evidence/baseline/run-summary.json").read_text())}
    interp = json.loads((BUNDLE / "evidence/baseline/interpretation.json").read_text())["scenarios"]
    manifest = json.loads((BUNDLE / "capture/source-manifest.json").read_text())
    bd = next(t for t in manifest["tools"] if t["name"] == "bd")
    rows, fam = [], {}
    for sc in scen["scenarios"]:
        d = BUNDLE / "evidence/baseline/raw" / sc["id"]
        raw = sorted(d.glob("run-*.json")) if d.is_dir() else []
        r = {"id": sc["id"], "family": sc["family"], "polarity": sc["polarity"], "title": sc["title"],
             "consumer_basis": sc.get("consumer_basis", []), "disposition": sc["disposition"]}
        if sc["disposition"] != "run":
            r.update(status="not-run", reason=sc.get("not_run_reason"), evidence="unknown")
        else:
            runs = [json.loads(f.read_text()) for f in raw]
            s = summ.get(sc["id"], {})
            r.update(
                status="run" if runs and all(x["status"] == "run" for x in runs) else "incomplete",
                repeats=len(runs),
                raw_files=[{"path": str(f.relative_to(BUNDLE)), "sha256": hashlib.sha256(f.read_bytes()).hexdigest()} for f in raw],
                checks=[{"check": c["check"], "expected": c.get("expected"), "actual": c.get("actual"), "matched": c.get("matched")}
                        for c in (runs[0]["checks"] if runs else [])],
                checks_consistent_across_repeats=s.get("checks_consistent_across_repeats"),
                normalized_stable_exact=s.get("normalized_stable_exact"),
                normalized_stable_order_insensitive=s.get("normalized_stable_order_insensitive"),
                bd_calls_per_run=len(runs[0]["calls"]) if runs else 0,
                state_rows_after=len(runs[0].get("state_after") or []) if runs else None,
                evidence="measured",
            )
            r["all_checks_matched"] = all(c["matched"] for c in r["checks"]) if r["checks"] else None
        r["interpretation"] = interp.get(sc["id"])
        if sc["disposition"] == "run" and r["interpretation"] is None:
            print(f"missing interpretation for {sc['id']}", file=sys.stderr)
            return 2
        rows.append(r)
        f = fam.setdefault(sc["family"], {"scenarios": [], "run": 0, "not_run": 0, "diverging": 0})
        f["scenarios"].append(sc["id"])
        if r["status"] == "run":
            f["run"] += 1
            f["diverging"] += ("diverg" in ((r.get("interpretation") or {}).get("verdict") or ""))
        else:
            f["not_run"] += 1
    for k, f in fam.items():
        f["disposition"] = "measured" if f["run"] else "unknown"
        f["note"] = scen["families"][k]
    out = {
        "schema": "plan-007/baseline-results/v1",
        "pinned_inputs": {"bd_version": bd["version"], "bd_sha256": bd["sha256"], "bd_realpath": bd["realpath"],
                          "source_rev": manifest["source"]["rev"], "storage_mode": "embedded (bd init default)",
                          "harness": "probes/capture.py (sandbox-exec; evidence/isolation.md)", "repeats": 2},
        "normalization": "Raw transcripts keep the sandbox root as <SANDBOX>. normalized[] additionally maps generated ids to <IDn> by first appearance, timestamps to <TS> and the opaque `revision` counter to <REV>; ordering is preserved. normalized_stable_order_insensitive compares with JSON arrays canonically sorted, isolating ordering-only differences.",
        "families": dict(sorted(fam.items(), key=lambda kv: int(kv[0][1:]))),
        "counts": {"scenarios": len(rows), "run": sum(r["status"] == "run" for r in rows),
                   "not_run": sum(r["status"] == "not-run" for r in rows),
                   "all_checks_matched": sum(r.get("all_checks_matched") is True for r in rows),
                   "with_unmatched_checks": sum(r.get("all_checks_matched") is False for r in rows),
                   "diverging_by_verdict": sum("diverg" in ((r.get("interpretation") or {}).get("verdict") or "") for r in rows)},
        "scenarios": rows,
        "revisions": scen.get("revisions", []),
    }
    (BUNDLE / "evidence/baseline/results.json").write_text(json.dumps(out, indent=1, ensure_ascii=False) + "\n")
    print(json.dumps(out["counts"]))
    return 0


if __name__ == "__main__":
    sys.exit(main())
