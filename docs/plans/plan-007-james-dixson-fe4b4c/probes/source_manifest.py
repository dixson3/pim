#!/usr/bin/env -S uv run --no-project --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Pin the yoshiko-flow source boundary and installed-copy divergence (plan-007 Issue 1.1).

Read-only with respect to every input: the source checkout is read through `git ls-tree` /
`git cat-file` at a pinned commit (uncommitted changes can never leak in), installed skill
trees and tool binaries are hashed, never executed beyond `--version`. The only write is the
JSON output named by --out.

Paths under the operator home are recorded as `~/...` so the manifest is portable.
"""
from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

HOME = str(Path.home())
BD_TOKEN = re.compile(r"(?<![A-Za-z0-9_./-])bd(?![A-Za-z0-9_-])")

# Scope table. `stratum` classifies the kind of evidence a file in the root can provide.
INCLUDED = [
    ("skills/", "skill", "Deployed skill sources: SKILL.md/agents/protocol prose, scripts, formulas, tests."),
    ("_shared/", "shared-canonical", "Canonical helpers vendored into skills by _shared/sync.py; the engine of record for vendored copies."),
    ("yf/src/", "rust-kernel", "yf kernel: preflight, beads_init, doctor, harness/install; direct bd consumers."),
    ("yf/tests/", "rust-test", "Rust integration tests of the kernel."),
    ("yf/profiles/", "rust-config", "Harness permission profiles naming bd command patterns."),
    ("yf/build.rs", "rust-build", "Embedding build script (release-embedded vs debug-source behavior)."),
    ("scripts/", "repo-check", "Repository CI/check scripts and their fixtures/negative controls."),
    ("tests/", "repo-test-fixture", "Repository-level test fixtures."),
    (".github/", "ci", "CI workflow definitions."),
    ("AGENTS.md", "repo-instruction", "Root agent instructions."),
    ("CLAUDE.md", "repo-instruction", "Root agent instruction index."),
    ("SPEC.md", "repo-spec", "Root requirements spec."),
    ("TESTING.md", "repo-instruction", "Testing protocol."),
    ("GUARDRAILS.md", "repo-instruction", "Guardrails."),
    ("CHANGE-VALIDATION.md", "repo-instruction", "Validation recipe manifest."),
    ("DRIFT-CHECK.md", "repo-instruction", "Drift edges manifest."),
    ("README.md", "repo-doc", "Repository README."),
    ("CONTRIBUTING.md", "repo-doc", "Contribution guide."),
    ("VOICE.md", "repo-doc", "Writing voice guide."),
    ("docs/yf/", "repo-doc", "yf kernel contract docs (preflight contract)."),
    ("docs/MIGRATION.md", "repo-doc", "Migration guidance."),
    ("docs/recommended-settings.md", "repo-doc", "Recommended harness settings (tool denials)."),
    ("docs/validation-layers.md", "repo-doc", "Validation layer description."),
    ("docs/README.md", "repo-doc", "docs index."),
    ("Cargo.toml", "rust-build", "Workspace manifest."),
]
EXCLUDED = [
    ("docs/plans/", "historical", "Plan bundles are design history. Supporting evidence for provenance only; not counted as current consumer demand."),
    ("docs/research/", "historical", "Research bundles are historical evidence, not current demand."),
    ("docs/diagrams/", "rendered", "Rendered diagrams and their d2 sources; no executable consumer."),
    ("Incubator/", "exploratory", "Incubator topics (grite-migration) are exploratory notes, not shipped consumers."),
    ("web/", "published-docs", "Website content derived from skills/docs; duplicates source prose, not an independent consumer."),
    ("_ref/", "image", "Reference images."),
    ("CHANGELOG.md", "historical", "Release history; describes past behavior."),
    ("Cargo.lock", "lockfile", "Dependency lock; no bd usage."),
    ("LICENSE", "legal", "No bd usage."),
    (".gitignore", "config", "Ignore patterns."),
    (".markdown-lint-on-edit", "config", "Lint marker file."),
    (".claude/", "config", "Local harness scratch config (gitignore only)."),
    ("yf/.gitignore", "config", "Ignore patterns."),
    ("yf/Cargo.toml", "rust-build", "Crate manifest; no bd usage (recorded for completeness)."),
]
INSTALLED_ROOTS = ["~/.agents/skills", "~/.claude/skills", "~/.pi/agent/skills", "~/.config/opencode/skills"]
MARKER_PREFIX = "<!-- yf-skills:"
STAMP = re.compile(r'^SKILL_DIR_INSTALLED_AT=".*"$', re.M)


def portable(p: str | Path) -> str:
    s = str(p)
    return "~" + s[len(HOME):] if s.startswith(HOME) else s


def git(root: Path, *args: str, binary: bool = False):
    out = subprocess.run(["git", "-C", str(root), *args], check=True, capture_output=True)
    return out.stdout if binary else out.stdout.decode()


def classify(path: str):
    """(decision, root, stratum, rationale); longest matching prefix wins."""
    best = None
    for decision, table in (("included", INCLUDED), ("excluded", EXCLUDED)):
        for root, stratum, why in table:
            if path == root or (root.endswith("/") and path.startswith(root)):
                if best is None or len(root) > len(best[1]):
                    best = (decision, root, stratum, why)
    return best or ("unclassified", None, None, None)


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def normalize_skill_md(text: str) -> str:
    lines = [ln for ln in text.splitlines(keepends=True) if not ln.lstrip().startswith(MARKER_PREFIX)]
    return STAMP.sub('SKILL_DIR_INSTALLED_AT=""', "".join(lines))


def tool(name: str, version_args: list[str]):
    path = shutil.which(name)
    if not path:
        return {"name": name, "present": False}
    real = os.path.realpath(path)
    try:
        v = subprocess.run([path, *version_args], capture_output=True, text=True, timeout=20)
        ver = (v.stdout or v.stderr).strip().splitlines()[0] if (v.stdout or v.stderr).strip() else ""
    except Exception as e:  # pragma: no cover - recorded, not raised
        ver = f"<error {type(e).__name__}>"
    return {"name": name, "present": True, "path": portable(path), "realpath": portable(real),
            "version": ver, "sha256": sha256(Path(real).read_bytes())}


def installed_compare(src_files: dict[str, bytes]):
    out = []
    for root_s in INSTALLED_ROOTS:
        root = Path(root_s.replace("~", HOME, 1))
        entry = {"root": root_s, "present": root.is_dir(), "skills": []}
        if root.is_dir():
            entry["is_symlink"] = root.is_symlink()
            for sk in sorted(p for p in root.iterdir() if p.is_dir()):
                src_prefix = f"skills/{sk.name}/"
                src_rel = {k[len(src_prefix):]: v for k, v in src_files.items() if k.startswith(src_prefix)}
                if not src_rel:
                    # Not a yoshiko-flow skill: out of scope; record identity only.
                    entry["skills"].append({"skill": sk.name, "in_source": False,
                                            "file_count": sum(1 for f in sk.rglob("*") if f.is_file())})
                    continue
                rec = {"skill": sk.name, "in_source": bool(src_rel), "files": [], "ignored_cache_files": 0}
                seen = set()
                for f in sorted(sk.rglob("*")):
                    if not f.is_file():
                        continue
                    rel = f.relative_to(sk).as_posix()
                    if "__pycache__" in rel or ".pytest_cache/" in rel or rel.endswith(".pyc") or rel.endswith(".DS_Store"):
                        rec["ignored_cache_files"] += 1
                        continue
                    data = f.read_bytes()
                    status = "installed-only"
                    if rel in src_rel:
                        seen.add(rel)
                        if data == src_rel[rel]:
                            status = "identical"
                        elif rel == "SKILL.md" and normalize_skill_md(data.decode(errors="replace")) == normalize_skill_md(src_rel[rel].decode(errors="replace")):
                            status = "identical-after-normalization"
                        else:
                            status = "differs"
                    rec["files"].append({"rel": rel, "sha256": sha256(data), "status": status})
                for rel in sorted(set(src_rel) - seen):
                    rec["files"].append({"rel": rel, "sha256": sha256(src_rel[rel]), "status": "source-only"})
                counts: dict[str, int] = {}
                for fr in rec["files"]:
                    counts[fr["status"]] = counts.get(fr["status"], 0) + 1
                rec["counts"] = counts
                entry["skills"].append(rec)
        if root.is_dir():
            entry["routine_beads_skill_present"] = (root / "beads").is_dir()
        out.append(entry)
    return out


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--source-root", required=True)
    ap.add_argument("--rev", default="HEAD")
    ap.add_argument("--pim-root", required=True, help="primary pim checkout (for staged formulas)")
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    src = Path(a.source_root).resolve()

    head = git(src, "rev-parse", a.rev).strip()
    porcelain_before = git(src, "status", "--porcelain")
    listing = git(src, "ls-tree", "-r", "-z", "--full-tree", head).split("\0")
    files, src_bytes, unclassified = [], {}, []
    for rec in filter(None, listing):
        meta, path = rec.split("\t", 1)
        mode, kind, blob = meta.split()
        if kind != "blob":
            continue
        decision, root, stratum, _ = classify(path)
        data = git(src, "cat-file", "blob", blob, binary=True)
        src_bytes[path] = data
        if decision == "unclassified":
            unclassified.append(path)
        n_bd = len(BD_TOKEN.findall(data.decode(errors="replace"))) if b"\0" not in data[:4096] else 0
        files.append({"path": path, "decision": decision, "root": root, "stratum": stratum,
                      "git_blob": blob, "sha256": sha256(data), "bytes": len(data), "bd_tokens": n_bd})

    pim = Path(a.pim_root).resolve()
    staged = []
    fdir = pim / ".beads" / "formulas"
    if fdir.is_dir():
        src_formulas = {Path(k).name: v for k, v in src_bytes.items() if k.endswith(".formula.toml") and k.startswith("skills/")}
        for f in sorted(fdir.glob("*")):
            if f.is_file():
                d = f.read_bytes()
                staged.append({"file": f.name, "sha256": sha256(d),
                               "matches_source": src_formulas.get(f.name) == d if f.name in src_formulas else None})

    def summary(decision):
        c: dict[str, dict[str, int]] = {}
        for f in files:
            if f["decision"] == decision:
                s = c.setdefault(f["root"], {"files": 0, "files_with_bd_tokens": 0, "bd_tokens": 0})
                s["files"] += 1
                s["files_with_bd_tokens"] += f["bd_tokens"] > 0
                s["bd_tokens"] += f["bd_tokens"]
        return c

    porcelain_after = git(src, "status", "--porcelain")
    manifest = {
        "schema": "plan-007/source-manifest/v1",
        "captured_at": dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds"),
        "source": {
            "repo": "https://github.com/dixson3/yoshiko-flow",
            "local_root": portable(src),
            "rev": head,
            "branch": git(src, "branch", "--show-current").strip(),
            "read_method": "git ls-tree/cat-file at rev (committed blobs only)",
            "porcelain_before": porcelain_before.splitlines(),
            "porcelain_after": porcelain_after.splitlines(),
            "unchanged_during_capture": porcelain_before == porcelain_after and git(src, "rev-parse", "HEAD").strip() == head,
            "tracked_blobs": len(files),
        },
        "scope": {
            "included": [{"root": r, "stratum": s, "rationale": w} for r, s, w in INCLUDED],
            "excluded": [{"root": r, "stratum": s, "rationale": w} for r, s, w in EXCLUDED],
            "unclassified": unclassified,
            "summary_included": summary("included"),
            "summary_excluded": summary("excluded"),
        },
        "files": [f for f in files if f["decision"] == "included"],
        "excluded_files_note": "Excluded blobs are reproducible from source.rev; per-root aggregates are in scope.summary_excluded.",
        "installed": installed_compare(src_bytes),
        "staged_formulas_in_pim": {"dir": "<pim>/.beads/formulas", "files": staged},
        "pim": {"head": git(pim, "rev-parse", "HEAD").strip(), "branch": git(pim, "branch", "--show-current").strip()},
        "tools": [tool("bd", ["--version"]), tool("yf", ["--version"]), tool("uv", ["--version"]),
                  tool("git", ["--version"]), tool("python3", ["--version"]), tool("dolt", ["version"])],
        "host": {"platform": sys.platform, "machine": os.uname().machine, "os_release": os.uname().release},
    }
    Path(a.out).write_text(json.dumps(manifest, indent=1, sort_keys=False) + "\n")
    print(json.dumps({"rev": head, "included_files": len(manifest["files"]), "unclassified": len(unclassified),
                      "unchanged": manifest["source"]["unchanged_during_capture"]}))
    return 0 if not unclassified else 2


if __name__ == "__main__":
    sys.exit(main())
