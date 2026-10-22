# /// script
# requires-python = ">=3.10"
# dependencies = ["maturin>=1.15,<2"]
# ///
"""Build the pim wheel with maturin and unpack it into an importable dir.

Used by `tests/conftest.py` (so the SC9 command
`uv run --with maturin --with pydantic --with pytest pytest crates/pim-py/tests`
works from a bare checkout) and by `gen_models.py`. Standalone:

    uv run crates/pim-py/scripts/build_native.py [--release]

prints the directory to put on `sys.path`. Output lives under the cargo
target dir (`<workspace>/target/pim-py/`), so nothing lands in the source tree
and cargo's incremental cache is shared with `cargo build`.
"""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

CRATE = Path(__file__).resolve().parent.parent
WORKSPACE = CRATE.parent.parent


def _maturin() -> list[str]:
    exe = shutil.which("maturin")
    if exe:
        return [exe]
    # `maturin` installed in this interpreter's env but not on PATH.
    return [sys.executable, "-m", "maturin"]


def build(release: bool = False) -> Path:
    """Build the wheel, unpack it, return the unpack dir (a sys.path entry)."""
    target = Path(os.environ.get("CARGO_TARGET_DIR", WORKSPACE / "target"))
    out = target / "pim-py"
    wheels = out / "wheels"
    site = out / "site"
    shutil.rmtree(wheels, ignore_errors=True)
    cmd = [
        *_maturin(),
        "build",
        "--manifest-path",
        str(CRATE / "Cargo.toml"),
        "--interpreter",
        sys.executable,
        "--out",
        str(wheels),
    ]
    if release:
        cmd.append("--release")
    subprocess.run(cmd, check=True, cwd=CRATE, stdout=sys.stderr)
    (wheel,) = wheels.glob("pim-*.whl")
    shutil.rmtree(site, ignore_errors=True)
    with zipfile.ZipFile(wheel) as z:
        z.extractall(site)
    return site


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--release", action="store_true", help="optimized build")
    print(build(release=ap.parse_args().release))


if __name__ == "__main__":
    main()
