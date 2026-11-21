#!/usr/bin/env -S uv run --no-project --script
# Copyright (c) 2026 James Dixson. MIT.
"""Capture the dirty source baseline for plan ladybugdb-journal-authority (node capture-baseline).

Read-only with respect to source, predecessor evidence and plan bundles. Writes only
<repo>/.authority-evidence/ and the attempt artifact directory. Fails closed (exit 1,
no baseline.json) when any check fails.
"""

import gzip
import hashlib
import io
import json
import os
import subprocess
import sys
import tarfile
import time
from pathlib import Path

REPO = Path("/Users/james/workspace/dixson3/pim-ladybugdb-option-b")
PLANS = Path("/Users/james/workspace/dixson3/pim/docs/plans")
BUNDLE = PLANS / "ladybugdb-journal-authority"
PREDECESSOR_BUNDLES = {
    "original": PLANS / "ladybugdb-option-b",
    "predecessor": PLANS / "ladybugdb-wal-recovery-amendment",
    "repair": PLANS / "ladybugdb-query-memory-repair",
}
MANIFEST = BUNDLE / "references/authority-rescope/current-source-hashes.json"
FAILED_PROOF = BUNDLE / "references/authority-rescope/failed-proof-summary.json"
OUT = REPO / ".authority-evidence"
ARCHIVE_REL = ".authority-evidence/baseline-source.tar.gz"
PATCH_REL = ".authority-evidence/baseline-tracked.diff"
ARTIFACTS = Path(sys.argv[1]) if len(sys.argv) > 1 else None
EXCLUDE_FROM_ARCHIVE = (".repair-evidence/", ".authority-evidence/", ".ruff_cache/")
NATIVE_PIN = "crates/pim-ladybug/native/ladybug-native.lock.json"


def sha(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while chunk := f.read(1 << 16):
            h.update(chunk)
    return h.hexdigest()


def tree_hashes(root, rel_to):
    out = {}
    for p in sorted(Path(root).rglob("*")):
        if p.is_symlink():
            out[str(p.relative_to(rel_to))] = "symlink:" + os.readlink(p)
        elif p.is_file():
            out[str(p.relative_to(rel_to))] = sha(p)
    return out


def digest_of(mapping):
    return hashlib.sha256(json.dumps(mapping, sort_keys=True).encode()).hexdigest()


def git_bytes(*args) -> bytes:
    return subprocess.check_output(["git", *args], cwd=REPO)


def git(*args) -> str:
    return git_bytes(*args).decode()


def source_digest():
    """Identical to the frozen verify.py source_digest."""
    names = git("ls-files", "--cached", "--others", "--exclude-standard", "-z").split("\0")
    files = {}
    for name in sorted(set(names)):
        if name and name.startswith(
            ("crates/", "scripts/", "docs/", "Cargo.", ".cargo/", "README", "LICENSE")
        ):
            p = REPO / name
            if p.is_file() and not p.is_symlink():
                files[name] = sha(p)
    return digest_of(files)


def main():
    errors = []
    manifest = json.loads(MANIFEST.read_text())
    expected = manifest["files"]

    # 1. Frozen manifest matches the working tree before any capture.
    for name, digest in expected.items():
        p = REPO / name
        if not p.is_file():
            errors.append(f"manifest file missing: {name}")
        elif sha(p) != digest:
            errors.append(f"manifest hash differs: {name}")

    # 2. Predecessor evidence recorded by the failed proof still matches.
    proof = json.loads(FAILED_PROOF.read_text())
    recorded = proof["outputs"]["repo_evidence"]
    for name, digest in recorded.items():
        p = REPO / name
        if not p.is_file() or sha(p) != digest:
            errors.append(f"predecessor evidence differs from failed-proof record: {name}")

    # 3. Inventories before capture.
    evidence_before = tree_hashes(REPO / ".repair-evidence", REPO)
    bundles_before = {k: digest_of(tree_hashes(v, v)) for k, v in PREDECESSOR_BUNDLES.items()}
    for key, path in PREDECESSOR_BUNDLES.items():
        if not path.is_dir():
            errors.append(f"predecessor bundle missing: {key} {path}")
    if errors:
        return fail(errors)

    head = git("rev-parse", "HEAD").strip()
    branch = git("rev-parse", "--abbrev-ref", "HEAD").strip()
    identity = source_digest()
    status = git("status", "--porcelain=v1", "-z", "--untracked-files=all").split("\0")
    deleted = sorted(e[3:] for e in status if e[:2].strip() == "D" or e[1:2] == "D")
    patch = git_bytes("diff", "--binary", "HEAD")

    # 4. Archive: every manifest file plus every non-ignored tracked/untracked file present.
    names = set(git("ls-files", "--cached", "--others", "--exclude-standard", "-z").split("\0"))
    names.discard("")
    members = sorted(
        n
        for n in names | set(expected)
        if not n.startswith(EXCLUDE_FROM_ARCHIVE)
        and (REPO / n).is_file()
        and not (REPO / n).is_symlink()
    )
    missing_manifest = sorted(set(expected) - set(members))
    if missing_manifest:
        return fail([f"manifest file not archivable: {n}" for n in missing_manifest])

    OUT.mkdir(exist_ok=True)
    archive = REPO / ARCHIVE_REL
    if archive.exists() or (REPO / ".authority-evidence/baseline.json").exists():
        return fail(["refusing to overwrite existing .authority-evidence baseline"])
    archived = {}
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.PAX_FORMAT) as tar:
        for n in members:
            data = (REPO / n).read_bytes()
            info = tarfile.TarInfo(n)
            info.size = len(data)
            info.mode = (REPO / n).stat().st_mode & 0o777
            info.mtime = int((REPO / n).stat().st_mtime)
            tar.addfile(info, io.BytesIO(data))
            archived[n] = hashlib.sha256(data).hexdigest()
    tmp = archive.with_suffix(".tmp")
    with open(tmp, "wb") as f:
        with gzip.GzipFile(fileobj=f, mode="wb", mtime=0) as gz:
            gz.write(raw.getvalue())
        f.flush()
        os.fsync(f.fileno())
    tmp.replace(archive)
    (REPO / PATCH_REL).write_bytes(patch)

    # 5. Re-read the archive independently and compare to the manifest.
    with tarfile.open(archive) as stored:
        seen = {}
        for m in stored.getmembers():
            if m.name in seen:
                errors.append(f"duplicate archive member {m.name}")
            stream = stored.extractfile(m)
            if stream is None:
                errors.append(f"unreadable archive member {m.name}")
                continue
            with stream:
                seen[m.name] = hashlib.sha256(stream.read()).hexdigest()
    for name, digest in expected.items():
        if seen.get(name) != digest:
            errors.append(f"archive member differs from manifest: {name}")
    if seen != archived:
        errors.append("archive contents differ from captured bytes")

    # 6. Nothing preserved changed during capture.
    if tree_hashes(REPO / ".repair-evidence", REPO) != evidence_before:
        errors.append(".repair-evidence changed during capture")
    bundles_after = {k: digest_of(tree_hashes(v, v)) for k, v in PREDECESSOR_BUNDLES.items()}
    if bundles_after != bundles_before:
        errors.append("predecessor bundle changed during capture")
    if source_digest() != identity:
        errors.append("source identity changed during capture")
    for name, digest in expected.items():
        if sha(REPO / name) != digest:
            errors.append(f"source changed during capture: {name}")
    if errors:
        return fail(errors)

    evidence_manifest = {"files": evidence_before}
    (OUT / "predecessor-evidence-manifest.json").write_text(
        json.dumps(evidence_manifest, indent=2, sort_keys=True) + "\n"
    )
    baseline = {
        "schema": "pim-authority-baseline/1",
        "plan_id": "ladybugdb-journal-authority",
        "node": "capture-baseline",
        "captured_at_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "source_files": expected,
        "source_manifest": str(MANIFEST),
        "source_manifest_sha256": sha(MANIFEST),
        "archive": ARCHIVE_REL,
        "archive_sha256": sha(archive),
        "archive_member_count": len(archived),
        "archive_members_digest": digest_of(archived),
        "archive_excludes": list(EXCLUDE_FROM_ARCHIVE),
        "tracked_diff": PATCH_REL,
        "tracked_diff_sha256": hashlib.sha256(patch).hexdigest(),
        "deleted_tracked_files": deleted,
        "deleted_tracked_note": "Deleted paths have no working-tree bytes; their content is in HEAD and the reverse side of tracked_diff.",
        "source_identity": {
            "head": head,
            "branch": branch,
            "source_sha256": identity,
            "source_sha256_method": "frozen verify.py source_digest",
            "native_pin": NATIVE_PIN,
            "native_pin_sha256": sha(REPO / NATIVE_PIN),
            "native_pin_matches_manifest": sha(REPO / NATIVE_PIN) == expected[NATIVE_PIN],
        },
        "predecessors_preserved": True,
        "predecessor_checks": {
            "repair_evidence_files": len(evidence_before),
            "repair_evidence_digest": digest_of(evidence_before),
            "repair_evidence_unchanged_during_capture": True,
            "repair_evidence_manifest": ".authority-evidence/predecessor-evidence-manifest.json",
            "failed_proof_repo_evidence_matched": sorted(recorded),
            "bundles_unchanged_during_capture": bundles_before,
        },
        "criteria_supersession": {
            "C2": {
                "original": "A complete application command atomically commits original journal events, native graph, all merge/app/clock metadata and request outcome; rejection and precommit death publish none of them.",
                "status": "replaced",
                "replacement": "One authoritative Git publication commits a complete original-event command, semantic metadata and frozen result atomically; a separate native transaction applies the complete command and marker. Pre-authority rejection publishes no command; post-authority failure is pending/unknown, never rollback.",
                "authority": "plan-assets/journal-authority-contract.md section 6",
            },
            "C8": {
                "original": "New defaults select Ladybug, explicit Git behavior remains honest, configured SQLite paths are refused unchanged, and no shipped dependency or normal Ladybug execution path retains SQLite or a full duplicate Rust Projection.",
                "status": "amended",
                "replacement": "Defaults select Git command authority plus Ladybug graph; explicit Git remains honest, SQLite paths remain refused unchanged, and no shipping SQLite or duplicate full normal-path Rust Projection remains.",
                "authority": "plan-assets/journal-authority-contract.md section 6",
            },
            "unchanged": "C1, C3-C7, C9, C10 remain in force, interpreted with journal authority and honest pending outcomes.",
            "superseded_designs": "native-only authority and the witness protocol",
        },
        "implementation_started": False,
    }
    (OUT / "baseline.json").write_text(json.dumps(baseline, indent=2) + "\n")
    print(json.dumps({"status": "ok", "archive_sha256": baseline["archive_sha256"],
                      "members": len(archived), "source_sha256": identity}))
    return 0


def fail(errors):
    print(json.dumps({"status": "failed", "errors": errors}, indent=2))
    return 1


def guarded():
    try:
        return main()
    except Exception as exc:  # noqa: BLE001 — any error fails closed with no baseline.json
        return fail([f"{type(exc).__name__}: {exc}"])


if __name__ == "__main__":
    raise SystemExit(guarded())
