"""#86: `Store.query(props=...)` filters on properties, matching `pim node list --prop`."""

from __future__ import annotations

import json
import os
import subprocess
from pathlib import Path
from typing import Any

import pytest
from pim import Store

ROOT = Path(__file__).resolve().parents[3]


@pytest.fixture(scope="module")
def cli() -> Path:
    """The `pim` CLI binary, built here; the test fails rather than skips without it."""
    subprocess.run(["cargo", "build", "-q", "-p", "pim-cli"], cwd=ROOT, check=True)
    target = Path(os.environ.get("CARGO_TARGET_DIR") or ROOT / "target")
    if not target.is_absolute():
        target = ROOT / target
    binary = target / "debug" / "pim"
    assert binary.is_file(), f"pim CLI not found at {binary}"
    return binary


@pytest.fixture
def populated(tmp_path: Path) -> tuple[str, str, dict[str, str], dict[str, list[str]]]:
    """An `edn:` store with nodes covering every positive case.

    Returns the store URI, its namespace, the node ids by name and the
    `Store.query` results (sorted ids) by case, collected before `close()`.
    """
    uri = f"edn:{tmp_path / 's.edn'}"
    store = Store(uri)
    ids = {
        "num": store.create("issue", {"n": 1, "color": "red"}),
        "text": store.create("issue", {"n": "1", "color": "red"}),
        "rule": store.create("rule", {"n": 1, "color": "blue"}),
        "nulled": store.create("issue", {"k": None, "color": "red"}),
    }
    nulled = store.get(ids["nulled"])
    assert nulled is not None and "k" in (nulled.props or {})  # stored as null, not dropped

    def q(**kw: Any) -> list[str]:
        return sorted(n.id.root for n in store.query(**kw))

    results = {
        "one": q(props={"n": 1}),
        "text": q(props={"n": "1"}),
        "several": q(props={"n": 1, "color": "red"}),
        "missing": q(props={"k": None}),
        "with_kind": q(kind="issue", props={"color": "red"}),
    }
    namespace = store.namespace
    store.close()
    return uri, namespace, ids, results


def cli_ids(cli: Path, uri: str, namespace: str, *filters: str) -> list[str]:
    out = subprocess.run(
        [str(cli), "--json", "--store", uri, "--namespace", namespace, "node", "list", *filters],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    return sorted(n["id"] for n in json.loads(out)["data"]["nodes"])


def test_props_filters_match_the_cli(cli: Path, populated: tuple[Any, ...]) -> None:
    uri, ns, ids, got = populated
    cases = {
        # One property: the number 1 does not match the text "1".
        "one": (["--prop", "n=1"], {ids["num"], ids["rule"]}),
        "text": (["--prop-str", "n=1"], {ids["text"]}),
        # Several properties: all must match.
        "several": (["--prop", "n=1", "--prop", "color=red"], {ids["num"]}),
        # None matches a property that is unset or stored as null.
        "missing": (["--prop", "k=null"], set(ids.values())),
        # props combined with kind.
        "with_kind": (["--kind", "issue", "--prop", "color=red"], {ids["num"], ids["text"], ids["nulled"]}),
    }
    for case, (filters, expected) in cases.items():
        assert got[case] == sorted(expected), case
        assert cli_ids(cli, uri, ns, *filters) == got[case], case


def test_props_stored_as_null_is_matched_by_none() -> None:
    store = Store()
    nulled = store.create("issue", {"k": None})
    store.create("issue", {"k": 0})
    assert [n.id.root for n in store.query(props={"k": None})] == [nulled]


def test_props_must_be_a_mapping() -> None:
    store = Store()
    with pytest.raises(ValueError, match=r'^\[invalid_args\].*"props" must be an object'):
        store.query(props=["n", 1])  # type: ignore[arg-type]


@pytest.mark.parametrize(
    ("query", "key"),
    [
        ({"prop": {"n": 1}}, '"prop"'),
        ({"kind": 1}, '"kind"'),
        ({"status": True}, '"status"'),
        ({"label": ["x"]}, '"label"'),
        ({"limit": -1}, '"limit"'),
        ({"limit": 1.5}, '"limit"'),
        ({"limit": "2"}, '"limit"'),
    ],
)
def test_malformed_query_is_refused(query: dict[str, Any], key: str) -> None:
    # The raw handle reaches keys the wrapper's signature does not expose.
    store = Store()
    with pytest.raises(ValueError, match=r"^\[invalid_args\]") as ei:
        store._inner.query(json.dumps(query), None)
    assert key in str(ei.value)


def test_limit_and_null_keys() -> None:
    store = Store()
    for _ in range(3):
        store.create("issue")
    assert len(store.query(limit=2)) == 2
    assert len(store.query(limit=0)) == 0
    # A whole-valued float is an integer limit; null means absent.
    assert len(json.loads(store._inner.query(json.dumps({"limit": 2.0}), None))) == 2
    assert len(json.loads(store._inner.query(json.dumps({"kind": None, "props": None, "limit": None}), None))) == 3
