#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# ///
"""Preserve the predecessor's accepted-stage evidence (read-only copy).

Plan `ladybugdb-query-memory-repair`, node `capture-reproduce`. Reads the
predecessor's `execution/attempts/product@*` directories, `state.json` and
the successor bundle's `references/retirement` + `references/predecessor`;
writes one deterministic tar.gz and a per-file sha256 manifest. Source
directories are never modified. Each attempt's tree digest is recomputed
with the same algorithm as `capture-baseline.py` and compared with the
`baseline.json` pre-change capture; any mismatch exits 1.

    preserve-evidence.py --predecessor P --bundle B --baseline baseline.json --out DIR

Author: James Dixson. MIT.
"""

from __future__ import annotations

import argparse
import gzip
import hashlib
import json
import sys
import tarfile
from pathlib import Path


def sha_file(p: Path) -> str:
    h = hashlib.sha256()
    try:
        with open(p, "rb") as f:
            for chunk in iter(lambda: f.read(1 << 20), b""):
                h.update(chunk)
    except OSError as e:
        # Propagate with the path; main() turns it into exit 2, never a pass.
        raise OSError(f"cannot hash {p}: {e}") from e
    return h.hexdigest()


def tree_digest(root: Path) -> dict:
    files = sorted(p for p in root.rglob("*") if p.is_file())
    h = hashlib.sha256()
    for p in files:
        h.update(p.relative_to(root).as_posix().encode() + b"\0" + sha_file(p).encode() + b"\n")
    return {"files": len(files), "sha256": h.hexdigest()}


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--predecessor", required=True)
    ap.add_argument("--bundle", required=True)
    ap.add_argument("--baseline", required=True)
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    pred, bundle, out = Path(a.predecessor), Path(a.bundle), Path(a.out)
    try:
        base = json.loads(Path(a.baseline).read_text())
        recorded = base["pre_change_capture"]["predecessor"]["stage_evidence"]
        out.mkdir(parents=True, exist_ok=True)
        roots: list[tuple[str, Path]] = [
            (f"predecessor/attempts/{d.name}", d)
            for d in sorted((pred / "execution" / "attempts").iterdir())
            if d.is_dir() and d.name.startswith("product@")
        ]
        roots.append(("predecessor/state.json", pred / "execution" / "state.json"))
        roots.append(("successor-references/retirement", bundle / "references" / "retirement"))
        roots.append(("successor-references/predecessor", bundle / "references" / "predecessor"))

        drift = []
        for arc, d in roots:
            if arc.startswith("predecessor/attempts/"):
                want = recorded.get(d.name, {}).get("tree")
                if want != tree_digest(d):
                    drift.append(d.name)

        manifest: dict[str, str] = {}
        tar_path = out / "accepted-stage-evidence.tar.gz"
        with (
            open(tar_path, "wb") as raw,
            gzip.GzipFile(fileobj=raw, mode="wb", mtime=0) as gz,
            tarfile.open(fileobj=gz, mode="w", format=tarfile.PAX_FORMAT) as t,
        ):
            for arc, src in roots:
                files = [src] if src.is_file() else sorted(p for p in src.rglob("*") if p.is_file())
                for p in files:
                    name = arc if src.is_file() else f"{arc}/{p.relative_to(src).as_posix()}"
                    ti = t.gettarinfo(str(p), arcname=name)
                    ti.mtime, ti.uid, ti.gid, ti.uname, ti.gname = 0, 0, 0, "", ""
                    with open(p, "rb") as f:
                        t.addfile(ti, f)
                    manifest[name] = sha_file(p)
        doc = {
            "schema": "pim-repair-preserved-evidence/1",
            "archive": tar_path.name,
            "archive_sha256": sha_file(tar_path),
            "files": manifest,
            "file_count": len(manifest),
            "attempt_tree_drift_vs_baseline": drift,
            "sources_modified": False,
        }
        (out / "MANIFEST.json").write_text(json.dumps(doc, indent=2, sort_keys=True) + "\n")
    except (OSError, KeyError, json.JSONDecodeError) as e:
        print(f"error: {type(e).__name__}: {e}", file=sys.stderr)
        return 2
    print(json.dumps({"files": len(manifest), "archive_sha256": doc["archive_sha256"], "drift": drift}))
    return 1 if drift else 0


if __name__ == "__main__":
    sys.exit(main())
