# Reproduce round-2 report transformations, not a production harness helper.
# Usage: uv run --no-project python residual-h1-transforms.py BASE_REPORT OUT_DIR
# BASE_REPORT is this directory's independently generated bootstrap-report.json.
# No store/backend is opened. The generated reports are deliberately invalid.
import copy
import hashlib
import json
import sys
from pathlib import Path

base = json.loads(Path(sys.argv[1]).read_text())
out = Path(sys.argv[2])
out.mkdir(parents=True, exist_ok=True)
variants = {
    "baseline": None,
    "sync-erase-required-rejection": "P2.main/git/library/sync:rejected-push-retry",
    "sync-missing-operations": "P2.main/git/library/sync:rejected-push-retry",
    "live-missing-step": "N1.main/sqlite/library/live",
    "live-failed-step-summary-true": "N1.main/sqlite/library/live",
    "exact-wrong-stream-hash": "P1.main/sqlite/library/replay-exact",
    "exact-missing-stream-hash": "P1.main/sqlite/library/replay-exact",
    "missing-label-map": "N1.main/sqlite/library/live",
}
for name, cell_id in variants.items():
    report = copy.deepcopy(base)
    if cell_id:
        c = next(c for c in report["cells"] if c["cell_id"] == cell_id)
        obs = c["evidence"]["observation"]
        if name == "sync-erase-required-rejection":
            obs["sync"]["schedule"] = "a-then-b"
            obs["sync"]["rejected_push"] = False
            c["assertions"] = [a for a in c["assertions"] if not a["id"].endswith("push-rejected-then-retried")]
        elif name == "sync-missing-operations":
            del obs["sync"]["operations"]
        elif name == "live-missing-step":
            del obs["scopes"]["a"]
        elif name == "live-failed-step-summary-true":
            obs["scopes"]["a"].update(ok=False, journal_delta=0, error="conflict")
        elif name == "exact-wrong-stream-hash":
            obs["exact"]["stream_sha256"] = "0" * 64
        elif name == "exact-missing-stream-hash":
            del obs["exact"]["stream_sha256"]
            del obs["exact"]["replayed_sha256"]
        elif name == "missing-label-map":
            obs.pop("label_map", None)
            c["label_map"] = None
        encoded = json.dumps(obs, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode()
        c["observation_sha256"] = hashlib.sha256(encoded).hexdigest()
    path = out / (name + ".json")
    path.write_text(json.dumps(report, indent=2) + "\n")
    print(name, hashlib.sha256(path.read_bytes()).hexdigest())
