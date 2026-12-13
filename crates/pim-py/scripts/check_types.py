#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.10"
# dependencies = ["pyright", "pydantic>=2,<3"]
# ///
"""Strict pyright check of the Python result types (issue #11).

    uv run crates/pim-py/scripts/check_types.py

Runs pyright in strict mode on crates/pim-py/tests/typecheck: typed_sample.py must have no
error, and wrong_key_sample.py must have an error on each line marked `# expect-error` and
nowhere else. pyright resolves `pim` from crates/pim-py/python (no build needed) and pydantic
from this script's environment. The first run downloads pyright, so it needs the network;
the pytest suite does not run this check.

Author: James Dixson (dixson3). License: MIT.
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent / "tests" / "typecheck"


def main() -> int:
    r = subprocess.run(
        [sys.executable, "-m", "pyright", "--outputjson", "--pythonpath", sys.executable,
         "-p", str(HERE / "pyrightconfig.json")],
        capture_output=True, text=True,
    )
    try:
        report = json.loads(r.stdout)
    except json.JSONDecodeError:
        print(r.stdout, r.stderr, sep="\n", file=sys.stderr)
        return 2
    errors: dict[str, set[int]] = {}
    for d in report["generalDiagnostics"]:
        if d["severity"] == "error":
            errors.setdefault(Path(d["file"]).name, set()).add(d["range"]["start"]["line"] + 1)
            print(f"{Path(d['file']).name}:{d['range']['start']['line'] + 1}: {d['message'].splitlines()[0]}")
    lines = (HERE / "wrong_key_sample.py").read_text().splitlines()
    expected = {i for i, line in enumerate(lines, 1) if line.rstrip().endswith("# expect-error")}
    ok = True
    if errors.get("typed_sample.py"):
        print(f"FAIL typed_sample.py: errors on lines {sorted(errors['typed_sample.py'])}", file=sys.stderr)
        ok = False
    got = errors.get("wrong_key_sample.py", set())
    if got != expected:
        print(f"FAIL wrong_key_sample.py: errors on {sorted(got)}, expected exactly {sorted(expected)}",
              file=sys.stderr)
        ok = False
    print(f"pyright {report.get('version')}: typed_sample clean, {len(got)} expected errors in wrong_key_sample"
          if ok else "type check failed")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
