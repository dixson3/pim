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

Like an installed wheel (scripts/ladybug-packages/package.py), the unpacked
package gets the bundled owner next to its extension: `pim/pim-owner` (built
from this workspace) and `pim/pim-owner.manifest.json` (written by the owner
itself), so persistent LadybugDB stores work from the source tree too.
"""

from __future__ import annotations

import argparse
import json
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
    if sys.platform == "linux":
        # Match package.py: the extension and owner both use system OpenSSL 3.
        # A local Linux wheel needs no auditwheel repair or bundled OpenSSL.
        cmd.extend(["--compatibility", "linux"])
    if release:
        cmd.append("--release")
    env = dict(os.environ)
    if sys.platform == "darwin":
        # maturin otherwise exports 11.0, under which the pinned LadybugDB
        # engine's C++ bridge (long-double std::to_chars, macOS >= 13.3)
        # does not compile; the same target as the packages
        # (scripts/ladybug-packages/package.py).
        env.setdefault("MACOSX_DEPLOYMENT_TARGET", "14.0")
    subprocess.run(cmd, check=True, cwd=CRATE, stdout=sys.stderr, env=env)
    (wheel,) = wheels.glob("pim-*.whl")
    shutil.rmtree(site, ignore_errors=True)
    with zipfile.ZipFile(wheel) as z:
        z.extractall(site)
    bundle_owner(site / "pim", target, release)
    return site


def bundle_owner(pkg: Path, target: Path, release: bool) -> None:
    """Build `pim-owner` and place it (+ its manifest) beside the extension."""
    cmd = ["cargo", "build", "-p", "pim-owner", "--bin", "pim-owner"]
    if release:
        cmd.append("--release")
    subprocess.run(cmd, check=True, cwd=WORKSPACE, stdout=sys.stderr)
    exe = pkg / "pim-owner"
    shutil.copy2(target / ("release" if release else "debug") / "pim-owner", exe)
    os.chmod(exe, 0o755)
    out = subprocess.run([str(exe), "manifest"], check=True, capture_output=True, text=True).stdout
    env = json.loads(out)
    if not env.get("ok"):
        raise SystemExit(f"pim-owner manifest failed: {out}")
    (pkg / "pim-owner.manifest.json").write_text(json.dumps(env["data"], indent=2) + "\n")


def main() -> None:
    ap = argparse.ArgumentParser(description=(__doc__ or "").partition("\n")[0])
    ap.add_argument("--release", action="store_true", help="optimized build")
    print(build(release=ap.parse_args().release))


if __name__ == "__main__":
    main()
