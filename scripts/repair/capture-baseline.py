#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# ///
"""Capture the failed Option B implementation before any repair change.

Plan `ladybugdb-query-memory-repair`, node `capture-reproduce`. Diagnostic
tooling only; it never modifies inherited files, the source checkout or the
predecessor bundle.

    capture  --repo R --source S --predecessor P --snapshot REF.json
             [--out .repair-evidence]
        Hash/inventory every dirty and untracked path plus required configs,
        compare with the bundled implementation snapshot, verify
        source/repo distinctness and predecessor pause state, write a local
        rollback snapshot (binary tracked diff + untracked tar, nothing
        committed) and `baseline.json`. Refuses to overwrite an existing
        baseline (the pre-change capture is taken once).

    attach   --out .repair-evidence --section NAME --file F.json
        Add a later evidence section (fixture, reproduction) to
        baseline.json by reference with its sha256. The pre-change section
        and its recorded digest stay byte-identical.

    verify   --out .repair-evidence
        Re-check the rollback files and attached sections against their
        recorded sha256; exit 1 on any mismatch.

Author: James Dixson. MIT.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import os
import platform
import subprocess
import sys
import tarfile
from pathlib import Path

REQUIRED_CONFIGS = [
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    ".cargo/config.toml",
    ".gitignore",
    "crates/pim-ladybug/native/ladybug-native.lock.json",
    "crates/pim-ladybug/Cargo.toml",
    "crates/pim-regression/Cargo.toml",
    "apps/compat/issue.toml",
    "scripts/bench-ladybug.sh",
    "scripts/bench-ladybug/baseline-sqlite.json",
    "scripts/bench-ladybug/compare.py",
    "crates/pim-regression/src/bin/pim-ladybug-bench.rs",
    "crates/pim-ladybug/src/engine.rs",
]
# Paths this repair node itself adds; excluded from the inherited inventory.
REPAIR_PREFIXES = (".repair-evidence/", "scripts/repair/")


def sha256_file(p: Path) -> str:
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def sha256_bytes(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def git_bytes(repo: Path, *args: str) -> bytes:
    r = subprocess.run(["git", "-C", str(repo), *args], capture_output=True, check=True)
    return r.stdout


def git(repo: Path, *args: str) -> str:
    return git_bytes(repo, *args).decode().strip()


def tool_version(*argv: str) -> str:
    try:
        return subprocess.run(argv, capture_output=True, text=True, check=True).stdout.strip()
    except (OSError, subprocess.CalledProcessError) as e:
        return f"unavailable: {e}"


def status_entries(repo: Path) -> list[dict]:
    raw = git_bytes(repo, "status", "--porcelain=v1", "-z", "-uall").decode()
    parts = raw.split("\0")
    out, i = [], 0
    while i < len(parts):
        e = parts[i]
        i += 1
        if not e:
            continue
        code, path = e[:2], e[3:]
        orig = None
        if code[0] in "RC":
            orig = parts[i]
            i += 1
        if path.startswith(REPAIR_PREFIXES):
            continue
        p = repo / path
        entry: dict[str, object] = {"path": path, "status": code}
        if orig:
            entry["renamed_from"] = orig
        if p.is_file() and not p.is_symlink():
            entry["sha256"] = sha256_file(p)
            entry["bytes"] = p.stat().st_size
        elif p.is_symlink():
            entry["symlink_target"] = os.readlink(p)
        else:
            entry["sha256"] = None
            entry["deleted"] = True
        out.append(entry)
    return out


def tree_digest(root: Path) -> dict:
    files = sorted(p for p in root.rglob("*") if p.is_file())
    h = hashlib.sha256()
    for p in files:
        rel = p.relative_to(root).as_posix()
        h.update(rel.encode() + b"\0" + sha256_file(p).encode() + b"\n")
    return {"files": len(files), "sha256": h.hexdigest()}


def predecessor_state(pred: Path) -> dict:
    sp = pred / "execution" / "state.json"
    st = json.loads(sp.read_text())
    prod = st["runs"]["product"]
    # momotron state.json records node state under "state" (not "status").
    nodes = {k: v.get("state") for k, v in prod.get("nodes", {}).items()}
    open_claims = sorted(
        k for k, v in st.get("attempts", {}).items()
        if k.startswith("product:") and not v.get("decision") and not v.get("interrupted")
    )
    locks = [p.name for p in (pred / "execution").iterdir() if p.name.endswith(".lock")]
    accepted = sorted(k for k, s in nodes.items() if s == "succeeded")
    attempts_dir = pred / "execution" / "attempts"
    stage_evidence = {}
    for d in sorted(attempts_dir.iterdir()):
        if not d.name.startswith("product@"):
            continue
        node = d.name.split("@", 1)[1].split("#", 1)[0]
        rec: dict[str, object] = {"tree": tree_digest(d)}
        rj = d / "result.json"
        if rj.is_file():
            rec["result_sha256"] = sha256_file(rj)
            try:
                rec["result_status"] = json.loads(rj.read_text()).get("status")
            except json.JSONDecodeError:
                rec["result_status"] = "unparseable"
        rec["node_status"] = nodes.get(node)
        stage_evidence[d.name] = rec
    last = st.get("events", [])[-1] if st.get("events") else None
    paused = (
        not locks
        and nodes.get("defaults-retirement") == "blocked"
        and not any(s in ("running", "dispatched", "in_progress", "claimed") for s in nodes.values())
        and not open_claims
    )
    return {
        "path": str(pred),
        "state_sha256": sha256_file(sp),
        "revision": st.get("revision"),
        "product_run_status": prod.get("status"),
        "product_run_digest": prod.get("digest"),
        "node_status": nodes,
        "accepted_stages": accepted,
        "accepted_stage_count": len(accepted),
        "execution_lock_files": locks,
        "open_product_claims": open_claims,
        "last_event": last,
        "paused": paused,
        "paused_basis": "no execution lock file, defaults-retirement blocked, no node running/dispatched, "
                         "every product attempt decided or interrupted",
        "stage_evidence": stage_evidence,
    }


def capture(a) -> int:
    repo, source, pred = Path(a.repo).resolve(), Path(a.source).resolve(), Path(a.predecessor).resolve()
    out = (repo / a.out).resolve() if not Path(a.out).is_absolute() else Path(a.out)
    base = out / "baseline.json"
    if base.exists():
        print(f"refusing: {base} exists (pre-change capture is taken once)", file=sys.stderr)
        return 2
    out.mkdir(parents=True, exist_ok=True)
    captured = dt.datetime.now(dt.timezone.utc).isoformat()

    snap_path = Path(a.snapshot)
    snap = json.loads(snap_path.read_text())
    entries = status_entries(repo)
    by_path = {e["path"]: e for e in entries}

    matched, mismatched, missing = [], [], []
    for rel, want in sorted(snap["files"].items()):
        p = repo / rel
        have = sha256_file(p) if p.is_file() else None
        if have is None:
            missing.append(rel)
        elif have == want:
            matched.append(rel)
        else:
            mismatched.append({"path": rel, "expected": want, "actual": have})
    outside = []
    for e in entries:
        if e["path"] in snap["files"]:
            continue
        kind = "deleted" if e.get("deleted") else ("untracked" if e["status"] == "??" else "modified")
        outside.append({"path": e["path"], "status": e["status"], "kind": kind})
    in_snap_clean = [p for p in snap["files"] if p not in by_path]

    configs = {}
    for rel in REQUIRED_CONFIGS:
        p = repo / rel
        configs[rel] = sha256_file(p) if p.is_file() else None

    # Source/repo distinctness.
    def ident(r: Path) -> dict:
        return {
            "toplevel": git(r, "rev-parse", "--show-toplevel"),
            "git_dir": str((r / git(r, "rev-parse", "--git-dir")).resolve()),
            "git_common_dir": str((r / git(r, "rev-parse", "--git-common-dir")).resolve()),
            "head": git(r, "rev-parse", "HEAD"),
            "branch": git(r, "branch", "--show-current"),
        }

    ri, si = ident(repo), ident(source)
    distinct = ri["toplevel"] != si["toplevel"] and ri["git_dir"] != si["git_dir"]

    # Rollback snapshot: nothing is committed, no ref or index is touched.
    rb = out / "rollback"
    rb.mkdir(exist_ok=True)
    patch = git_bytes(repo, "diff", "--binary", "--full-index", "HEAD", "--", ".",
                      *[f":(exclude){p}" for p in REPAIR_PREFIXES])
    (rb / "tracked.patch").write_bytes(patch)
    untracked = [e["path"] for e in entries if e["status"] == "??"]
    tar_path = rb / "untracked.tar"
    with tarfile.open(tar_path, "w", format=tarfile.PAX_FORMAT) as t:
        for rel in sorted(untracked):
            ti = t.gettarinfo(str(repo / rel), arcname=rel)
            ti.mtime, ti.uid, ti.gid, ti.uname, ti.gname = 0, 0, 0, "", ""
            with open(repo / rel, "rb") as f:
                t.addfile(ti, f)
    (rb / "RESTORE.md").write_text(
        "# Rollback snapshot of the failed Option B implementation\n\n"
        f"Captured {captured} before any repair change. Base commit `{ri['head']}` "
        f"(branch `{ri['branch']}`). Nothing was committed or staged.\n\n"
        "Restore into a fresh worktree at that commit:\n\n"
        "```sh\n"
        f"git worktree add --detach <dir> {ri['head']}\n"
        "cd <dir>\n"
        "git apply --binary <this-dir>/tracked.patch   # modified + deleted tracked files\n"
        "tar -xf <this-dir>/untracked.tar              # untracked inputs\n"
        "```\n\n"
        "Verify every restored path against `baseline.json` `repo.inventory` sha256 values.\n"
        "Ignored build outputs (target/, node_modules/, built .node, __pycache__) are not\n"
        "included; they are regenerated by the build.\n"
    )
    rollback = {
        "dir": str(rb.relative_to(repo)),
        "base_head": ri["head"],
        "tracked_patch_sha256": sha256_file(rb / "tracked.patch"),
        "tracked_patch_bytes": (rb / "tracked.patch").stat().st_size,
        "untracked_tar_sha256": sha256_file(tar_path),
        "untracked_files": len(untracked),
        "excluded": "gitignored build outputs (target/, crates/pim-node/node_modules/, built .node, index.js, __pycache__, .pytest_cache)",
        "committed": False,
    }

    pre = {
        "captured_at": captured,
        "host": {
            "hostname": platform.node(),
            "platform": platform.platform(),
            "machine": platform.machine(),
            "rustc": tool_version("rustc", "--version"),
            "cargo": tool_version("cargo", "--version"),
            "uv": tool_version("uv", "--version"),
            "python": platform.python_version(),
            "hw_memsize": tool_version("sysctl", "-n", "hw.memsize"),
            "cpu": tool_version("sysctl", "-n", "machdep.cpu.brand_string"),
        },
        "bindings": {
            "repo": ri,
            "source": si,
            "distinct": distinct,
            "relationship": "repo is a linked worktree sharing source's object database"
            if ri["git_common_dir"] == si["git_common_dir"]
            else "independent repositories",
            "predecessor": str(pred),
        },
        "repo": {
            "head": ri["head"],
            "branch": ri["branch"],
            "status_counts": {
                s: sum(1 for e in entries if e["status"] == s) for s in sorted({e["status"] for e in entries})
            },
            "inventory": entries,
            "inventory_sha256": sha256_bytes(json.dumps(entries, sort_keys=True).encode()),
        },
        "required_configs": configs,
        "snapshot_comparison": {
            "reference": str(snap_path),
            "reference_sha256": sha256_file(snap_path),
            "reference_head": snap.get("head"),
            "reference_branch": snap.get("branch"),
            "entries": len(snap["files"]),
            "matched": len(matched),
            "mismatched": mismatched,
            "missing": missing,
            "drift": bool(mismatched or missing or snap.get("head") != ri["head"]),
            "snapshot_entries_clean_vs_head": len(in_snap_clean),
            "dirty_paths_outside_snapshot": outside,
        },
        "predecessor": predecessor_state(pred),
        "rollback": rollback,
    }
    pre_bytes = json.dumps(pre, sort_keys=True).encode()
    doc = {
        "schema": "pim-repair-baseline/1",
        "plan": "ladybugdb-query-memory-repair",
        "node": "capture-reproduce",
        "pre_change_capture": pre,
        "pre_change_capture_sha256": sha256_bytes(pre_bytes),
        "sections": {},
    }
    base.write_text(json.dumps(doc, indent=2, sort_keys=True) + "\n")
    sc = pre["snapshot_comparison"]
    print(json.dumps({
        "baseline": str(base),
        "inventory": len(entries),
        "snapshot_matched": sc["matched"],
        "snapshot_entries": sc["entries"],
        "mismatched": len(mismatched),
        "missing": len(missing),
        "outside_snapshot": len(outside),
        "distinct": distinct,
        "predecessor_paused": pre["predecessor"]["paused"],
        "rollback_untracked": len(untracked),
    }))
    return 0 if distinct else 1


def attach(a) -> int:
    out = Path(a.out)
    base = out / "baseline.json"
    doc = json.loads(base.read_text())
    pre_bytes = json.dumps(doc["pre_change_capture"], sort_keys=True).encode()
    if sha256_bytes(pre_bytes) != doc["pre_change_capture_sha256"]:
        print("refusing: pre-change capture digest mismatch", file=sys.stderr)
        return 1
    f = Path(a.file)
    json.loads(f.read_text())  # must be valid JSON
    doc["sections"][a.section] = {
        "file": os.path.relpath(f.resolve(), base.parent.resolve()),
        "sha256": sha256_file(f),
        "attached_at": dt.datetime.now(dt.timezone.utc).isoformat(),
    }
    base.write_text(json.dumps(doc, indent=2, sort_keys=True) + "\n")
    print(json.dumps({"attached": a.section, "sha256": doc["sections"][a.section]["sha256"]}))
    return 0


def verify(a) -> int:
    out = Path(a.out)
    doc = json.loads((out / "baseline.json").read_text())
    bad = []
    pre = doc["pre_change_capture"]
    if sha256_bytes(json.dumps(pre, sort_keys=True).encode()) != doc["pre_change_capture_sha256"]:
        bad.append("pre_change_capture digest")
    rb = out / "rollback"
    if sha256_file(rb / "tracked.patch") != pre["rollback"]["tracked_patch_sha256"]:
        bad.append("rollback/tracked.patch")
    if sha256_file(rb / "untracked.tar") != pre["rollback"]["untracked_tar_sha256"]:
        bad.append("rollback/untracked.tar")
    for name, s in doc["sections"].items():
        p = (out / s["file"]).resolve()
        if not p.is_file() or sha256_file(p) != s["sha256"]:
            bad.append(f"section {name}")
    print(json.dumps({"ok": not bad, "mismatches": bad}))
    return 1 if bad else 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    c = sub.add_parser("capture")
    c.add_argument("--repo", required=True)
    c.add_argument("--source", required=True)
    c.add_argument("--predecessor", required=True)
    c.add_argument("--snapshot", required=True)
    c.add_argument("--out", default=".repair-evidence")
    t = sub.add_parser("attach")
    t.add_argument("--out", default=".repair-evidence")
    t.add_argument("--section", required=True)
    t.add_argument("--file", required=True)
    v = sub.add_parser("verify")
    v.add_argument("--out", default=".repair-evidence")
    a = ap.parse_args()
    try:
        return {"capture": capture, "attach": attach, "verify": verify}[a.cmd](a)
    except (OSError, json.JSONDecodeError, KeyError, subprocess.CalledProcessError) as e:
        # Fail closed: any missing/unreadable input is an error, never a partial pass.
        print(f"error: {type(e).__name__}: {e}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
