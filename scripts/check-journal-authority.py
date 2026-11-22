#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# ///
"""Fail-closed verifier for plan `ladybugdb-journal-authority`.

Verbs (run from the repo root). Every verb writes only under
`.authority-evidence/` into a NEW run directory (never overwriting an
existing one) and never touches `.repair-evidence/` or earlier reports.

    workspace   Run the named journal-authority test targets directly
                (`cargo test --locked -p <crate> --test <target>`), plus
                fmt and clippy. A target that is absent, runs zero tests,
                reports only ignored tests, fails or times out is a FAIL.
    packages    Build and install the local Node package, Python wheel and
                CLI and run real installed clients against real owners
                (scripts/check-ladybug-packages.sh). Requires every recorded
                check to pass; the host target is recorded. Linux x86_64 is
                run on a Linux host or via
                scripts/ladybug-packages/linux-container.sh; a target not run
                is reported as missing, never as passed.
    audit       Predecessor evidence manifest hashes unchanged; the fault
                ledger (if any) within the frozen campaign limits; the named
                test targets exist; package evidence present for each
                required target (macOS arm64, Linux x86_64).

Exit 0 only when every check of the verb passed; 1 on any failed check;
2 on unusable input.

Author: James Dixson. MIT.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import platform
import re
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EVIDENCE = ROOT / ".authority-evidence"
REQUIRED_TARGETS = [
    ("pim-core", "command_outcome_contract"),
    ("pim-ladybug", "command_authority_contract"),
    ("pim-ladybug", "journal_materialization_contract"),
    ("pim-owner", "command_outcome_contract"),
    ("pim-app", "journal_documents"),
    ("pim-cli", "journal_authority_cli"),
]
REQUIRED_PACKAGE_TARGETS = ["aarch64-apple-darwin", "x86_64-unknown-linux-gnu"]
# Frozen per-plan fault-campaign limits (journal-authority contract section 7).
LIMITS = {"scenarios": 12, "scenario_s": 120, "campaign_s": 1800, "aggregate_s": 3600}
TIMEOUT_S = 1800
RESULT_RE = re.compile(
    r"^test result: (\w+)\. (\d+) passed; (\d+) failed; (\d+) ignored", re.M
)


def new_run_dir(verb: str) -> Path:
    stamp = dt.datetime.now(dt.UTC).strftime("%Y%m%dT%H%M%SZ")
    d = EVIDENCE / "runs" / f"{verb}-{stamp}"
    d.mkdir(parents=True, exist_ok=False)  # never overwrite
    return d


def sha_file(p: Path) -> str:
    h = hashlib.sha256()
    with p.open("rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return h.hexdigest()


def run(cmd: list[str], log: Path, timeout: int = TIMEOUT_S) -> tuple[int, float]:
    t = time.monotonic()
    with log.open("wb") as f:
        try:
            rc = subprocess.run(cmd, cwd=ROOT, stdout=f, stderr=subprocess.STDOUT, timeout=timeout).returncode
        except subprocess.TimeoutExpired:
            rc = 124
    return rc, round(time.monotonic() - t, 2)


def test_counts(text: str) -> tuple[int, int, int]:
    p = f = i = 0
    for m in RESULT_RE.finditer(text):
        p += int(m.group(2))
        f += int(m.group(3))
        i += int(m.group(4))
    return p, f, i


def verb_workspace(out: Path) -> list[str]:
    fails: list[str] = []
    rows = []
    for crate, target in REQUIRED_TARGETS:
        name = f"{crate}.{target}"
        if not (ROOT / "crates" / crate / "tests" / f"{target}.rs").is_file():
            fails.append(f"{name}: target file absent")
            rows.append({"name": name, "status": "absent"})
            continue
        log = out / f"{name}.log"
        rc, secs = run(["cargo", "test", "--locked", "-p", crate, "--test", target], log)
        p, f, i = test_counts(log.read_text(errors="replace"))
        ok = rc == 0 and p > 0 and f == 0
        if rc == 124:
            fails.append(f"{name}: timed out")
        elif not ok:
            fails.append(f"{name}: rc={rc} passed={p} failed={f} ignored={i}")
        rows.append({"name": name, "rc": rc, "passed": p, "failed": f, "ignored": i,
                     "seconds": secs, "log_sha256": sha_file(log)})
    for name, cmd in [
        ("fmt", ["cargo", "fmt", "--all", "--check"]),
        ("clippy", ["cargo", "clippy", "--locked", "--workspace", "--all-targets", "--", "-D", "warnings"]),
    ]:
        log = out / f"{name}.log"
        rc, secs = run(cmd, log)
        if rc != 0:
            fails.append(f"{name}: rc={rc}")
        rows.append({"name": name, "rc": rc, "seconds": secs, "log_sha256": sha_file(log)})
    (out / "workspace.json").write_text(json.dumps(
        {"platform": platform.platform(), "machine": platform.machine(), "checks": rows,
         "failures": fails}, indent=2))
    return fails


def host_target() -> str:
    m, s = platform.machine(), platform.system()
    if s == "Darwin" and m == "arm64":
        return "aarch64-apple-darwin"
    if s == "Linux" and m in ("x86_64", "AMD64"):
        return "x86_64-unknown-linux-gnu"
    return f"{m}-{s}".lower()


def package_evidence_ok(ev: Path) -> list[str]:
    f = ev / "installed-package-evidence.json"
    if not f.is_file():
        return [f"{ev}: installed-package-evidence.json missing"]
    d = json.loads(f.read_text())
    checks = d.get("checks") or []
    if not checks:
        return [f"{ev}: no recorded checks"]
    bad = [c.get("check", "?") for c in checks if c.get("pass") is not True]
    if d.get("failed"):
        bad = bad or list(d["failed"])
    return [f"{ev}: failed checks {bad}"] if bad else []


def verb_packages(out: Path) -> list[str]:
    target = host_target()
    ev = out / f"{target}-evidence"
    log = out / "packages.log"
    rc, secs = run(["bash", "scripts/check-ladybug-packages.sh", "--evidence", str(ev)], log, timeout=3600)
    fails = [] if rc == 0 else [f"packages {target}: rc={rc}"]
    fails += package_evidence_ok(ev)
    (out / "packages.json").write_text(json.dumps(
        {"target": target, "rc": rc, "seconds": secs, "failures": fails}, indent=2))
    return fails


def verb_audit(out: Path, package_dirs: list[Path]) -> list[str]:
    fails: list[str] = []
    man = EVIDENCE / "predecessor-evidence-manifest.json"
    if not man.is_file():
        fails.append("predecessor-evidence-manifest.json missing")
    else:
        files = json.loads(man.read_text()).get("files", {})
        for rel, want in files.items():
            p = ROOT / rel
            if not p.is_file() or sha_file(p) != want:
                fails.append(f"predecessor evidence changed or missing: {rel}")
    ledger = EVIDENCE / "fault-ledger.jsonl"
    if ledger.exists():
        try:
            rows = [json.loads(line) for line in ledger.read_text().splitlines() if line.strip()]
        except (OSError, ValueError) as e:
            rows = []
            fails.append(f"fault ledger unreadable or malformed: {e}")
        starts = [r for r in rows if r.get("event") == "start"]
        ends = [r for r in rows if r.get("event") == "end"]
        total = sum(float(r.get("elapsed_s", 0)) for r in ends)
        if total > LIMITS["aggregate_s"]:
            fails.append(f"fault ledger exceeds the aggregate limit ({total}s)")
        if len(ends) < len(starts):
            fails.append(f"fault ledger has {len(starts) - len(ends)} incomplete run(s); "
                         "incomplete runs count against the budget and need review")
    for crate, target in REQUIRED_TARGETS:
        if not (ROOT / "crates" / crate / "tests" / f"{target}.rs").is_file():
            fails.append(f"test target absent: {crate}/{target}")
    seen = {}
    for d in package_dirs:
        for f in d.rglob("installed-package-evidence.json"):
            t = json.loads(f.read_text()).get("target")
            if t:
                seen[t] = f.parent
    for t in REQUIRED_PACKAGE_TARGETS:
        if t not in seen:
            fails.append(f"package evidence missing for {t}")
        else:
            fails += package_evidence_ok(seen[t])
    (out / "audit.json").write_text(json.dumps({"failures": fails,
        "package_evidence": {k: str(v) for k, v in seen.items()}}, indent=2))
    return fails


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("verb", choices=["workspace", "packages", "audit"])
    ap.add_argument("--package-evidence", action="append", type=Path, default=[],
                    help="audit: directory searched for installed-package-evidence.json (repeatable)")
    a = ap.parse_args()
    out = new_run_dir(a.verb)
    if a.verb == "workspace":
        fails = verb_workspace(out)
    elif a.verb == "packages":
        fails = verb_packages(out)
    else:
        dirs = a.package_evidence or [EVIDENCE]
        fails = verb_audit(out, [d.resolve() for d in dirs])
    for f in fails:
        print(f"FAIL {f}", file=sys.stderr)
    print(json.dumps({"verb": a.verb, "evidence": str(out.relative_to(ROOT)), "ok": not fails}))
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
