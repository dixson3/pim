# /// script
# requires-python = ">=3.11"
# ///
"""Bounded verification of RECORDED plan-009 evidence (run by `run.sh --verify-recorded`).

1. Frozen oracle integrity: capture/* hashes equal coverage.json -> freeze.
2. Every expected evidence file exists, is bound to the frozen oracle and to the current probe
   sources, and is internally complete (missing evidence is a FAIL, never a pass).
3. Smoke: re-run a small subset and compare with what was recorded:
   - model: a fixed scenario subset for C and L (pure Python, seconds);
   - shipped: one Rust probe in the warmed disposable export (no cold compile). A cold cache is an
     explicit NOT-RUN unless --require-shipped-smoke 1 makes it a FAIL.
Prints a summary and exits 0 only if every check passed.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

MODEL_FILES = ["cascade.json", "liveness.json", "preview.json", "survivors.json", "merge-history.json"]
SMOKE_SCENARIOS = ["S-F01-01", "S-F08-02", "S-F11-03", "S-F12-03", "S-F13-03"]
STAGES = ["shipped", "model"]


def sha(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def canon(o) -> str:
    return json.dumps(o, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


class V:
    def __init__(self):
        self.fails: list[str] = []
        self.notes: list[str] = []

    def check(self, ok: bool, msg: str):
        (self.notes if ok else self.fails).append(("ok   " if ok else "FAIL ") + msg)
        return ok


def frozen(v: V, b: Path) -> dict:
    cov = json.loads((b / "capture/coverage.json").read_text())
    fz = cov["freeze"]
    for rel, h in fz["files"].items():
        v.check((b / rel).exists() and sha(b / rel) == h, f"frozen file {rel} hash")
    body = {k: x for k, x in cov.items() if k != "freeze"}
    # amendments/supplemental may legitimately grow after the freeze; the body hash pins the rest
    pinned = {k: x for k, x in body.items() if k not in ("amendments", "supplemental")}
    pinned_ok = hashlib.sha256(canon({**pinned, "amendments": [], "supplemental": []}).encode()).hexdigest() == fz["coverage_body_sha256"]
    v.check(pinned_ok, "coverage.json frozen body hash (excluding later amendments/supplemental)")
    sc = json.loads((b / "capture/scenarios.json").read_text())
    for s in sc["scenarios"]:
        v.check(hashlib.sha256(canon(s).encode()).hexdigest() == fz["scenario_hashes"].get(s["id"]), f"scenario {s['id']} hash")
    return cov


def shipped(v: V, b: Path, cache: Path, base: str, require_smoke: bool):
    p = b / "evidence/baseline.json"
    if not v.check(p.exists(), "evidence/baseline.json exists"):
        return
    d = json.loads(p.read_text())
    v.check(d.get("layer") == "shipped" and d.get("base_commit", "").startswith(base), "baseline layer/base commit")
    v.check(d["frozen"]["scenarios_sha256"] == sha(b / "capture/scenarios.json"), "baseline bound to frozen scenarios")
    cur = {x.name: sha(x) for x in sorted((b / "probes/baseline").glob("*.rs"))} | {"exp-001-probe.rs": sha(b / "findings/exp-001-probe.rs")}
    v.check(d["probe_sources"] == cur, "baseline bound to current probe sources")
    v.check(len(d["commands"]) == 8 and all(c["status"] == "pass" for c in d["commands"]), "8 shipped commands recorded as pass")
    for c in d["commands"]:
        lp = b / c["log"]
        v.check(lp.exists() and sha(lp) == c["log_sha256"], f"log {c['log']} present and unchanged")
    v.check(len(d["observations"]) == 13, "13 shipped probe observations")
    v.check(all(x["detected"] for x in d["controls"]), "shipped controls detected")
    iso = d["isolation"]
    v.check(iso["repo_status_unchanged"] and iso["bd_pim_gh_invocations"] == 0 and iso["beads_files_modified_during_run"] == 0,
            "isolation invariants recorded")
    v.check(not d.get("problems"), "baseline recorded no problems")
    # smoke
    src, target = cache / f"src-{base}", cache / "target"
    probe_copy = src / "crates/pim-core/tests/plan009_core.rs"
    warm = src.exists() and target.exists() and probe_copy.exists() and sha(probe_copy) == cur["plan009_core.rs"]
    if not warm:
        msg = "shipped smoke NOT-RUN: warmed export/cache absent (run full mode first)"
        if require_smoke:
            v.check(False, msg)
        else:
            v.notes.append("note " + msg)
        return
    env = dict(os.environ, CARGO_TARGET_DIR=str(target))
    r = subprocess.run(["cargo", "test", "--offline", "--locked", "-p", "pim-core", "--test", "plan009_core",
                        "b01_", "--", "--nocapture"], cwd=src, env=env, capture_output=True, text=True, timeout=180)
    got = None
    for line in r.stdout.splitlines():
        if "PLAN009-OBS " in line:
            got = json.loads(line.split("PLAN009-OBS ", 1)[1])
    v.check(r.returncode == 0 and got is not None and got == d["observations"].get("B-01"),
            "shipped smoke: B-01 rerun equals recorded observation")


def model(v: V, b: Path):
    docs = {}
    for f in MODEL_FILES:
        p = b / "evidence" / f
        if not v.check(p.exists(), f"evidence/{f} exists"):
            continue
        d = json.loads(p.read_text())
        docs[f] = d
        v.check(d.get("layer") == "model", f"{f} layer model")
        v.check(d.get("frozen", {}).get("scenarios_sha256") == sha(b / "capture/scenarios.json"), f"{f} bound to frozen scenarios")
        cur = {x.name: sha(x) for x in sorted((b / "probes/model").glob("*.py"))}
        v.check(d.get("model_sources") == cur, f"{f} bound to current model sources")
        v.check(d.get("run", {}).get("status") == "complete", f"{f} run complete")
    rp = b / "evidence/pr1-regressions.json"
    if v.check(rp.exists(), "evidence/pr1-regressions.json exists"):
        rd = json.loads(rp.read_text())
        cur = {x.name: sha(x) for x in sorted((b / "probes/model").glob("*.py"))}
        v.check(rd.get("model_sources") == cur, "pr1-regressions bound to current model sources")
        v.check(rd.get("counts_toward_frozen") is False and all(c["pass"] and c["counts_toward_frozen"] is False for c in rd["cases"]),
                f"pr1-regressions: {rd['summary']['pass']}/{rd['summary']['cases']} supplemental cases hold, none frozen")
        with tempfile.TemporaryDirectory() as td:
            r = subprocess.run([sys.executable, str(b / "probes/model/pr1_regressions.py"), "--bundle", str(b), "--out", td],
                               capture_output=True, text=True, timeout=120)
            new = json.loads((Path(td) / "pr1-regressions.json").read_text()) if r.returncode in (0, 1) and (Path(td) / "pr1-regressions.json").exists() else {"cases": []}
            v.check(r.returncode == 0 and [(c["id"], c["pass"], canon(c["observed"])) for c in new["cases"]] ==
                    [(c["id"], c["pass"], canon(c["observed"])) for c in rd["cases"]], "pr1-regressions smoke rerun equals recorded")
    cp = b / "evidence/comparison.json"
    if v.check(cp.exists(), "evidence/comparison.json exists"):
        cmp = json.loads(cp.read_text())
        cur = {f: sha(b / "evidence" / f) for f in cmp.get("inputs", {}) if (b / "evidence" / f).exists()}
        v.check(cmp.get("inputs") == cur and len(cur) == 7, "comparison.json bound to current evidence files")
    if "cascade.json" not in docs or "liveness.json" not in docs:
        return
    rm = b / "probes/model/run_model.py"
    with tempfile.TemporaryDirectory() as td:
        r = subprocess.run([sys.executable, str(rm), "--bundle", str(b), "--out", td, "--only", ",".join(SMOKE_SCENARIOS)],
                           capture_output=True, text=True, timeout=120)
        if not v.check(r.returncode == 0, "model smoke run exit 0"):
            v.fails.append(r.stderr[-800:])
            return
        for f in ["cascade.json", "liveness.json"]:
            new = json.loads((Path(td) / f).read_text())
            key = lambda x: (x["scenario"], x["assertion"])
            rec = {key(x): (x["outcome"], canon(x.get("observed"))) for x in docs[f]["results"] if x["scenario"] in SMOKE_SCENARIOS}
            got = {key(x): (x["outcome"], canon(x.get("observed"))) for x in new["results"]}
            v.check(bool(rec) and rec == got, f"model smoke {f}: {len(got)} assertion results equal recorded")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--bundle", required=True)
    ap.add_argument("--cache", required=True)
    ap.add_argument("--base", default="30052b3")
    ap.add_argument("--require-shipped-smoke", default="0")
    ap.add_argument("--stages", default=",".join(STAGES), help="development aid; run.sh always checks all stages")
    a = ap.parse_args()
    b, v = Path(a.bundle), V()
    stages = a.stages.split(",")
    frozen(v, b)
    if "shipped" in stages:
        shipped(v, b, Path(a.cache), a.base, a.require_shipped_smoke == "1")
    if "model" in stages:
        model(v, b)
    if stages != STAGES:
        v.notes.append("note partial stages requested: " + ",".join(stages) + " (not a full verification)")
    for n in v.notes:
        if n.startswith("note"):
            print(n)
    for f in v.fails:
        print(f)
    print(f"verify-recorded: {len(v.notes)} ok/notes, {len(v.fails)} failures")
    return 1 if v.fails else 0


if __name__ == "__main__":
    sys.exit(main())
