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
import sys
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent.parent / "scripts"


def _ensure_pim() -> None:
    if os.environ.get("PIM_PY_NO_BUILD") == "1" or importlib.util.find_spec("pim") is not None:
        return
    sys.path.insert(0, str(SCRIPTS))
    from build_native import build

    sys.path.insert(0, str(build()))


_ensure_pim()
