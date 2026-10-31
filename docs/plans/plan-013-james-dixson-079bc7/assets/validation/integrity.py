# /// script
# requires-python = ">=3.10"
# ///
"""plan-013 frozen-evidence integrity check.

Recomputes SHA-256 for every file listed in plan-012's frozen historical
source manifest (expected 363) and its direct-delivery receipt manifest
(expected 16) under ROOT. Prints one JSON object; exit 0 only when both
counts match the expectation and there are no mismatches.

Usage: uv run integrity.py ROOT
"""
import hashlib
import json
import pathlib
import sys

root = pathlib.Path(sys.argv[1]).resolve()
p12 = root / "docs/plans/plan-012-james-dixson-d1af33"
frozen = json.loads((p12 / "references/frozen-source-hashes.json").read_text())["files"]
dd = p12 / "assets/fixtures/direct-delivery-5f8da18"
receipts = json.loads((dd / "SHA256SUMS.json").read_text())


def sha(p: pathlib.Path) -> str | None:
    return hashlib.sha256(p.read_bytes()).hexdigest() if p.is_file() else None


frozen_bad = [x["path"] for x in frozen if sha(root / x["path"]) != x["sha256"]]
receipt_bad = [p for p, h in receipts.items() if sha(dd / p) != h]
out = {
    "root": str(root),
    "frozen_checked": len(frozen),
    "frozen_mismatches": frozen_bad,
    "receipts_checked": len(receipts),
    "receipt_mismatches": receipt_bad,
    "frozen_manifest_sha256": sha(p12 / "references/frozen-source-hashes.json"),
    "receipt_manifest_sha256": sha(dd / "SHA256SUMS.json"),
}
ok = len(frozen) == 363 and len(receipts) == 16 and not frozen_bad and not receipt_bad
out["pass"] = ok
print(json.dumps(out, indent=2))
sys.exit(0 if ok else 1)
