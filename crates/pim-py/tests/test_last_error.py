"""`Pim.last_error()` through the Python binding.

Author: James Dixson (dixson3). License: MIT.

A refused call records the structured error it raised; a later successful
call clears it. An argument refused before the store is reached (a non-string
`run` argument) is recorded too, as Node `lastError()` records it.
"""

from __future__ import annotations

from pathlib import Path

import pytest
from pim import Pim, PimError


def test_last_error_after_a_refused_and_a_successful_call(tmp_path: Path) -> None:
    p = Pim("edn:work.edn", "work", create=True, cwd=tmp_path)
    assert p.last_error() is None

    with pytest.raises(PimError) as ei:
        p.node_show({"id": "0" * 64})
    err = p.last_error()
    assert err is not None
    assert err == {
        "code": ei.value.code,
        "message": ei.value.message,
        "details": ei.value.details,
        "exit_code": ei.value.exit_code,
    }
    assert err["code"] == "not_found" and err["exit_code"] == 3

    p.node_create({"kind": "task"})
    assert p.last_error() is None

    with pytest.raises(PimError) as ei:
        p.verb("no_such_verb", {})
    assert ei.value.code == "invalid_args"
    err = p.last_error()
    assert err is not None
    assert err["code"] == "invalid_args" and err["exit_code"] == 2

    p.node_list()
    assert p.last_error() is None


def test_last_error_records_a_refused_run_argument(tmp_path: Path) -> None:
    p = Pim("edn:work.edn", "work", create=True, cwd=tmp_path)
    p.node_list()
    with pytest.raises(PimError) as ei:
        p.run("create", {"n": 1})  # type: ignore[dict-item]
    assert ei.value.code == "invalid_args"
    err = p.last_error()
    assert err is not None and err["code"] == "invalid_args" and err["message"] == ei.value.message
