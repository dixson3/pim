"""`Pim.store_identity()` on `edn:`, `offline:`, `ladybug-memory:` and `ladybug:` stores.

Author: James Dixson (dixson3). License: MIT.
"""

from __future__ import annotations

import re
from pathlib import Path

import pim
import pytest
from pim import Pim, PimError


def _task(p: Pim, title: str) -> None:
    p.node_create(kind="task", prop_str=[f"title={title}"])


def _header_id(file: Path) -> str:
    m = re.search(r':id "([^"]+)"', file.read_text().splitlines()[0])
    assert m is not None
    return m.group(1)


def test_edn_identity_matches_cursor_header_export_and_fork(tmp_path: Path) -> None:
    p = Pim("edn:work.edn", "work", actor="tester", create=True, cwd=tmp_path)
    p.init(str(tmp_path), "issue")
    _task(p, "one")

    ident = p.store_identity()
    cursor = p.read_session().cursor
    assert ident["backend"] == "edn"
    assert {k: ident[k] for k in ("store_id", "head", "seq")} == cursor
    assert isinstance(ident["head"], str) and isinstance(ident["seq"], int)
    assert ident["store_id"] == _header_id(tmp_path / "work.edn")
    assert ident["journal_id"] and ident["journal_id"] != ident["store_id"]
    assert p.last_command() is None

    _task(p, "two")
    after = p.store_identity()
    assert after["store_id"] == ident["store_id"] and after["journal_id"] == ident["journal_id"]
    assert after["head"] != ident["head"] and after["seq"] == ident["seq"] + 1

    exported = pim.graph_export("file:out.edn", store="edn:work.edn", cwd=tmp_path)
    assert exported["head"] == after["head"] and exported["journal_id"] == after["journal_id"]
    pim.graph_fork("file:out.edn", store="edn:forked.edn", cwd=tmp_path)
    forked = Pim("edn:forked.edn", "work", cwd=tmp_path).store_identity()
    assert forked["store_id"] != after["store_id"]

    offline = Pim("offline:work.edn", "work", cwd=tmp_path).store_identity()
    assert offline["backend"] == "offline"
    assert {k: offline[k] for k in ("store_id", "journal_id", "head", "seq")} == {
        k: after[k] for k in ("store_id", "journal_id", "head", "seq")
    }


def test_ladybug_memory_identity_matches_the_last_receipt(tmp_path: Path) -> None:
    p = Pim("ladybug-memory:", "work", actor="tester", create=True, cwd=tmp_path)
    p.init(str(tmp_path), "issue")
    _task(p, "one")
    receipt = p.last_command()
    assert receipt is not None
    ident = p.store_identity()
    assert p.last_command() is None, "a read clears the receipt"
    assert ident["backend"] == "ladybug-memory"
    assert ident["journal_id"] == receipt["journal_id"] and ident["head"] == receipt["head"]
    assert ident["seq"] == ident["head"]["sequence"]
    assert ident["store_id"] and ident["store_id"] != ident["journal_id"]


def test_ladybug_identity_matches_receipt_export_and_fork(tmp_path: Path) -> None:
    store = f"ladybug:{tmp_path / 'store'}"
    p = Pim(store, "work", actor="tester", create=True, cwd=tmp_path)
    p.init(str(tmp_path), "issue")
    _task(p, "one")
    receipt = p.last_command()
    assert receipt is not None
    ident = p.store_identity()
    assert ident["backend"] == "ladybug"
    assert ident["journal_id"] == receipt["journal_id"] and ident["head"] == receipt["head"]
    assert ident["seq"] == ident["head"]["sequence"]

    exported = pim.graph_export("file:out.edn", store=store, cwd=tmp_path)
    assert exported["head"] == ident["head"] and exported["store_id"] == ident["store_id"]
    forked_store = f"ladybug:{tmp_path / 'forked'}"
    pim.graph_fork("file:out.edn", store=forked_store, cwd=tmp_path)
    forked = Pim(forked_store, "work", cwd=tmp_path).store_identity()
    assert forked["store_id"] != ident["store_id"]


def test_a_call_refused_before_it_reaches_the_handle_clears_the_receipt(tmp_path: Path) -> None:
    p = Pim("ladybug-memory:", "work", actor="tester", create=True, cwd=tmp_path)
    p.init(str(tmp_path), "issue")
    _task(p, "one")
    assert p.last_command() is not None
    with pytest.raises(PimError) as ei:
        p.run("create", {"title": 1})  # type: ignore[dict-item]
    assert ei.value.code == "invalid_args"
    assert p.last_command() is None


def test_a_python_type_error_records_nothing(tmp_path: Path) -> None:
    p = Pim("ladybug-memory:", "work", actor="tester", create=True, cwd=tmp_path)
    p.init(str(tmp_path), "issue")
    _task(p, "one")
    receipt = p.last_command()
    assert receipt is not None and p.last_error() is None
    with pytest.raises(TypeError):
        p.run("create", {"title": object()})  # type: ignore[dict-item]
    with pytest.raises(TypeError):
        p.run_complete("occ")  # type: ignore[call-arg]
    assert p.last_command() == receipt
    assert p.last_error() is None
