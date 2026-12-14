"""Type-checked, never executed: reads of keys the result types do not have.

crates/pim-py/scripts/check_types.py requires pyright strict mode to report an error on
every line marked `# expect-error`, and on no other line (issue #11).

Author: James Dixson (dixson3). License: MIT.
"""

from __future__ import annotations

from typing import Any

import pim
from pim import Pim


def wrong(p: Pim) -> list[object]:
    return [
        p.node_create({"kind": "task"})["nodes"],  # expect-error
        p.label_add({"id": "a", "label": "l"})["node"]["effective_status"],  # expect-error
        p.verb("comment", {"id": "a", "text": "t"})["node"]["effective_status"],  # expect-error
        p.builtin("readiness")["store"],  # expect-error
        pim.status()["store"],  # expect-error
    ]


def not_a_plain_dict(p: Pim) -> dict[str, Any]:
    return p.node_create({"kind": "task"})  # expect-error


def omitted_when_empty(p: Pim) -> list[str]:
    return p.node_create({"kind": "task"})["node"]["labels"]  # expect-error
