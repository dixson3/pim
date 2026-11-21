"""Make `import pim` work for the SC9 command, run from the workspace root:

    uv run --with maturin --with pydantic --with pytest pytest crates/pim-py/tests

That command gives an ephemeral env with maturin + pydantic + pytest but no
pim. Unless `pim` is already importable (e.g. after `maturin develop` into a
venv), build the wheel with the env's maturin (incremental cargo build) and
put the unpacked wheel first on `sys.path` before the tests import it.
Set PIM_PY_NO_BUILD=1 to require a pre-installed `pim` instead.
"""

from __future__ import annotations

import importlib.util
import os
import subprocess
import sys
import tempfile
from pathlib import Path

import pytest

SCRIPTS = Path(__file__).resolve().parent.parent / "scripts"


def _ensure_pim() -> None:
    if os.environ.get("PIM_PY_NO_BUILD") == "1" or importlib.util.find_spec("pim") is not None:
        return
    sys.path.insert(0, str(SCRIPTS))
    from build_native import build

    sys.path.insert(0, str(build()))


def _owner_env() -> Path:
    """Private, short owner runtime/state dirs (Unix socket paths are
    bounded) for every LadybugDB owner the tests start."""
    base = Path(tempfile.mkdtemp(prefix="pim-pyt-", dir="/tmp"))
    for d in ("rt", "st"):
        (base / d).mkdir(mode=0o700)
    os.environ["PIM_OWNER_RUNTIME_DIR"] = str(base / "rt")
    os.environ["PIM_OWNER_STATE_DIR"] = str(base / "st")
    return base


_ensure_pim()
OWNER_BASE = _owner_env()


@pytest.fixture(scope="session", autouse=True)
def _stop_owners(tmp_path_factory: pytest.TempPathFactory):
    """Stop every owner started under this session's temp dirs."""
    yield
    import pim

    exe = Path(pim.__file__).parent / "pim-owner"
    base = tmp_path_factory.getbasetemp()
    roots = (str(base), str(Path(base).resolve()))
    ps = subprocess.run(["ps", "-axo", "args="], capture_output=True, text=True).stdout
    for line in ps.splitlines():
        parts = line.split()
        if "serve" in parts and "--store-dir" in parts:
            store = parts[parts.index("--store-dir") + 1]
            if store.startswith(roots):
                subprocess.run([str(exe), "stop", "--store-dir", store], capture_output=True, timeout=60)
