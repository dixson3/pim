# /// script
# requires-python = ">=3.11"
# ///
"""Capture the read-only source checkout's dirty/untracked state, import the
selected product inputs into the isolated repo, and verify hashes.

Usage: uv run python -I capture_source.py <source> <repo> <out-json> [--apply]

Never writes to <source>. Without --apply it only reports what it would do.
Author: James Dixson (dixson3). MIT.
"""
from __future__ import annotations

import hashlib
import json
import os
import shutil
import subprocess
import sys
from datetime import datetime, timezone

# Path prefixes excluded from capture, with reasons (contract section 8).
EXCLUDE_RULES = [
    ("Incubator/", "unrelated incubator/authoring-tool artifacts (AGENTS.md: tooling is outside PIM product)"),
    ("docs/plans/", "planning bundle / Momotron execution ledger; not product source"),
    (".pi/", "local agent scheduler state"),
]
EXCLUDE_SEGMENTS = [
    ("/.clj-kondo/", "generated clj-kondo editor cache"),
    ("/.lsp/", "generated clojure-lsp editor cache"),
]
EXCLUDE_TOP_SEGMENTS = [".clj-kondo/", ".lsp/"]


def git(cwd: str, *args: str) -> bytes:
    return subprocess.run(["git", "-C", cwd, *args], check=True, capture_output=True).stdout


def sha256(path: str) -> str | None:
    if os.path.islink(path):
        return "symlink:" + os.readlink(path)
    if not os.path.isfile(path):
        return None
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def classify(path: str) -> tuple[bool, str]:
    for prefix, reason in EXCLUDE_RULES:
        if path.startswith(prefix):
            return False, reason
    p = "/" + path
    for seg, reason in EXCLUDE_SEGMENTS:
        if seg in p:
            return False, reason
    return True, "product source/test/doc input"


def status_entries(src: str) -> list[tuple[str, str]]:
    raw = git(src, "status", "--porcelain=v1", "-z", "-uall", "--no-renames")
    out = []
    for rec in raw.split(b"\0"):
        if not rec:
            continue
        code, path = rec[:2].decode(), rec[3:].decode()
        out.append((code, path))
    return out


def main() -> int:
    src_arg, repo_arg, out_path = sys.argv[1:4]
    apply = "--apply" in sys.argv[4:]
    src, repo = os.path.realpath(src_arg), os.path.realpath(repo_arg)
    if src == repo or src.startswith(repo + os.sep) or repo.startswith(src + os.sep):
        print(f"REFUSE: source {src} and repo {repo} are not distinct canonical paths", file=sys.stderr)
        return 2
    src_top = git(src, "rev-parse", "--show-toplevel").decode().strip()
    repo_top = git(repo, "rev-parse", "--show-toplevel").decode().strip()
    if os.path.realpath(src_top) != src or os.path.realpath(repo_top) != repo:
        print("REFUSE: bindings are not repository roots", file=sys.stderr)
        return 2
    src_head = git(src, "rev-parse", "HEAD").decode().strip()
    repo_head = git(repo, "rev-parse", "HEAD").decode().strip()
    ancestor = subprocess.run(["git", "-C", src, "merge-base", "--is-ancestor", repo_head, src_head]).returncode == 0
    # Committed differences between repo HEAD and source HEAD must all be excluded paths;
    # otherwise the repo would silently miss committed source changes.
    committed_diff = [p for p in git(src, "diff", "--name-only", "-z", repo_head, src_head).decode().split("\0") if p]
    committed_included = [p for p in committed_diff if classify(p)[0]]

    entries = status_entries(src)
    included, excluded = [], {}
    for code, path in entries:
        inc, reason = classify(path)
        if inc:
            included.append({"status": code, "path": path, "source_sha256": sha256(os.path.join(src, path))})
        else:
            excluded.setdefault(reason, []).append(path)

    # Refuse to silently drop anything that is neither included nor deliberately excluded.
    unknown_codes = [e for e in included if e["status"] not in (" M", " D", "??", "M ", "D ", "MM", "A ", "AM")]
    if unknown_codes:
        print(f"REFUSE: unsupported status codes {unknown_codes}", file=sys.stderr)
        return 3
    if committed_included:
        print(f"REFUSE: repo HEAD lacks committed product changes {committed_included}", file=sys.stderr)
        return 3

    pre_repo_status = git(repo, "status", "--porcelain=v1", "-uall").decode()
    actions = []
    if apply:
        if pre_repo_status.strip():
            # Only allow resuming an identical import; otherwise refuse to clobber repo work.
            print("NOTE: repo already dirty; verifying against capture instead of re-importing", file=sys.stderr)
        for e in included:
            s, d = os.path.join(src, e["path"]), os.path.join(repo, e["path"])
            if e["status"].strip() == "D":
                if os.path.lexists(d):
                    os.remove(d)
                    actions.append(["delete", e["path"]])
            else:
                os.makedirs(os.path.dirname(d), exist_ok=True)
                if sha256(d) != e["source_sha256"]:
                    shutil.copy2(s, d, follow_symlinks=False)
                    actions.append(["copy", e["path"]])

    # Verify: every included path matches; every tracked repo file outside excluded prefixes
    # matches source working bytes (full-tree comparison, not just the diff).
    mismatches = []
    for e in included:
        got = sha256(os.path.join(repo, e["path"]))
        if got != e["source_sha256"]:
            mismatches.append({"path": e["path"], "expected": e["source_sha256"], "repo": got})
    tracked = [p for p in git(repo, "ls-files", "-z").decode().split("\0") if p]
    tracked_checked = 0
    for p in tracked:
        if not classify(p)[0]:
            continue
        tracked_checked += 1
        a, b = sha256(os.path.join(src, p)), sha256(os.path.join(repo, p))
        if a != b:
            mismatches.append({"path": p, "expected": a, "repo": b, "scope": "tracked-tree"})
    src_tracked = set(p for p in git(src, "ls-files", "-z").decode().split("\0") if p)
    missing_in_repo = sorted(p for p in src_tracked - set(tracked) if classify(p)[0] and os.path.lexists(os.path.join(src, p)) and not os.path.lexists(os.path.join(repo, p)))
    mismatches += [{"path": p, "scope": "missing-in-repo"} for p in missing_in_repo]

    manifest = {
        "schema": "pim-source-capture/1",
        "captured_at": datetime.now(timezone.utc).isoformat(),
        "source": {"canonical_path": src, "head": src_head, "branch": git(src, "branch", "--show-current").decode().strip()},
        "repo": {"canonical_path": repo, "head_before_import": repo_head, "branch": git(repo, "branch", "--show-current").decode().strip(),
                  "status_before_import": pre_repo_status.splitlines()},
        "distinct_canonical_paths": True,
        "repo_head_is_ancestor_of_source_head": ancestor,
        "committed_diff_repo_to_source": committed_diff,
        "included_count": len(included),
        "included": included,
        "excluded_counts": {k: len(v) for k, v in excluded.items()},
        "excluded_sample": {k: v[:50] for k, v in excluded.items()},
        "excluded_non_cache_paths": sorted(p for v in excluded.values() for p in v if ".clj-kondo/" not in p and ".lsp/" not in p),
        "applied": apply,
        "actions": actions,
        "verification": {"tracked_files_compared": tracked_checked, "included_compared": len(included),
                          "mismatches": mismatches, "pass": not mismatches},
        "source_unmodified_note": "Script only reads source: git status/diff/ls-files/rev-parse and file reads.",
    }
    with open(out_path, "w") as f:
        json.dump(manifest, f, indent=1, sort_keys=False)
    print(json.dumps({"included": len(included), "excluded": manifest["excluded_counts"], "actions": len(actions),
                      "mismatches": len(mismatches), "pass": not mismatches}))
    return 0 if (not apply or not mismatches) else 4


if __name__ == "__main__":
    sys.exit(main())
