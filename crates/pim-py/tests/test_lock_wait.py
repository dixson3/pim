"""The lock wait of an `edn:` store (issue #74): `lock_timeout_ms` on the handle, on one
call (`run`, `builtin`, `verb`, `read_session`) and on the module functions, and the
`db_busy` details `{waited_ms, lock_timeout_ms}`. The lock holder is `fcntl.flock` on the
store's lock file, as in test_edn.py. `PIM_EDN_LOCK_TIMEOUT_MS` is unset in every test.

Copyright (c) 2026 James Dixson (dixson3). MIT License.
"""

from __future__ import annotations

import time
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from pathlib import Path
from typing import Any

import pim
import pytest
from pim import Pim, PimError

fcntl = pytest.importorskip("fcntl")


@pytest.fixture(autouse=True)
def _no_env(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delenv("PIM_EDN_LOCK_TIMEOUT_MS", raising=False)


def _store(tmp_path: Path) -> str:
    uri = f"edn:{tmp_path / 'work.edn'}"
    Pim(uri, "iss", cwd=tmp_path, create=True).init(tmp_path, "issue")
    return uri


@contextmanager
def _held(tmp_path: Path) -> Iterator[None]:
    with (tmp_path / "work.edn.lock").open("rb") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        try:
            yield
        finally:
            fcntl.flock(lock, fcntl.LOCK_UN)


def _busy(p: Pim, call: Callable[[], Any]) -> tuple[float, dict[str, Any]]:
    start = time.monotonic()
    with pytest.raises(PimError) as err:
        call()
    elapsed = time.monotonic() - start
    e = err.value
    assert e.code == "db_busy" and e.exit_code == 5, e
    assert set(e.details) == {"waited_ms", "lock_timeout_ms"}, e.details
    assert f"waited {e.details['waited_ms']} ms" in e.message
    last = p.last_error()
    assert last is not None and last["details"] == e.details
    return elapsed, e.details


def test_handle_option_and_per_call_bound_end_in_db_busy_with_the_wait(tmp_path: Path) -> None:
    uri = _store(tmp_path)
    bounded = Pim(uri, "iss", cwd=tmp_path, lock_timeout_ms=200)
    plain = Pim(uri, "iss", cwd=tmp_path)
    with _held(tmp_path):
        for p, call in [
            (bounded, lambda: bounded.verb("node_list")),
            (bounded, lambda: bounded.run("create", {"title": "t"})),
            (plain, lambda: plain.verb("node_list", lock_timeout_ms=200)),
            (plain, lambda: plain.run("create", {"title": "t"}, lock_timeout_ms=200)),
            (plain, lambda: plain.builtin("readiness", lock_timeout_ms=200)),
            (plain, lambda: plain.read_session(lock_timeout_ms=200)),
        ]:
            elapsed, d = _busy(p, call)
            assert d["lock_timeout_ms"] == 200 and d["waited_ms"] >= 200, d
            assert 0.2 <= elapsed < 2, elapsed
        # A per-call 0 fails at once, also over the handle's 200.
        for p in (plain, bounded):
            elapsed, d = _busy(p, lambda p=p: p.verb("node_list", lock_timeout_ms=0))
            assert d["lock_timeout_ms"] == 0 and elapsed < 0.15, (d, elapsed)
        # The module functions take the wait as a keyword.
        start = time.monotonic()
        with pytest.raises(PimError) as err:
            pim.graph_export("file:out.edn", store=uri, namespace="iss", cwd=tmp_path, lock_timeout_ms=200)
        assert err.value.code == "db_busy" and err.value.details["lock_timeout_ms"] == 200
        assert err.value.details["waited_ms"] >= 200 and time.monotonic() - start < 2
    # The bound did not persist: unbounded calls on the same handles succeed.
    assert plain.verb("node_list")["count"] == 0
    assert plain.last_error() is None
    assert bounded.node_list()["count"] == 0
    plain.run("create", {"title": "free"})
    assert pim.graph_export("file:out.edn", store=uri, namespace="iss", cwd=tmp_path,
                            lock_timeout_ms=200)["commands"] > 0


def test_values_that_are_not_whole_non_negative_milliseconds_are_refused(tmp_path: Path) -> None:
    uri = _store(tmp_path)
    wrong: tuple[Any, ...] = (-1, 1.5, True, "5")
    for bad in wrong:
        with pytest.raises(PimError) as err:
            Pim(uri, "iss", cwd=tmp_path, lock_timeout_ms=bad)
        assert err.value.code == "invalid_args", bad
        with pytest.raises(PimError) as err:
            pim.graph_export("file:x.edn", store=uri, cwd=tmp_path, lock_timeout_ms=bad)
        assert err.value.code == "invalid_args", bad
    p = Pim(uri, "iss", cwd=tmp_path)
    for bad in (*wrong, 2**64):
        for call in (
            lambda bad=bad: p.verb("node_list", lock_timeout_ms=bad),
            lambda bad=bad: p.run("ready", lock_timeout_ms=bad),
            lambda bad=bad: p.builtin("readiness", lock_timeout_ms=bad),
            lambda bad=bad: p.read_session(lock_timeout_ms=bad),
        ):
            with pytest.raises(PimError) as err:
                call()
            assert err.value.code == "invalid_args", bad
            last = p.last_error()
            assert last is not None and last["code"] == "invalid_args"
    # Positional calls keep working.
    assert p.verb("node_list", {})["count"] == 0
    assert p.run("ready", {}, None)
    assert p.builtin("readiness", {})
    assert p.read_session().cursor


def test_the_convenience_methods_take_no_per_call_bound(tmp_path: Path) -> None:
    uri = _store(tmp_path)
    p = Pim(uri, "iss", cwd=tmp_path)
    # Every keyword of a convenience method is a verb argument, as before.
    for call in (
        lambda: p.node_list(lock_timeout_ms=200),
        lambda: p.graph_mounts(lock_timeout_ms=200),
        lambda: p.graph_mount({"file": "x.edn"}, lock_timeout_ms=200),
    ):
        with pytest.raises(PimError) as err:
            call()
        assert err.value.code == "invalid_args"
        assert "lock-timeout-ms" in err.value.message
