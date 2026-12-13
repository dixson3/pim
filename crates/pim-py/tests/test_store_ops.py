"""The operations with no generic verb, through the Python binding, against the CLI.

Author: James Dixson (dixson3). License: MIT.

Module functions `status`, `prime`, `graph_export`, `graph_import` and
`graph_fork`; handle methods `app_import`, `app_export`, `app_list`,
`app_unbind`, `namespace_create`, `namespace_default` and `ref_rm`.

Each side gets its own `edn:` store under a temporary directory, prepared the
same way through the CLI. The CLI runs each operation on one store and the
binding on the other, and their `data` must be equal after masking what differs
between two stores: the rules of scripts/binding-parity.sh (64-hex `id` values
numbered by first appearance, `*_at` keys, `store`, the side's temp dir) plus
the store identity keys `store_id`, `source_store_id`, `journal_id`, `head` and
`file`. The tests run target/debug/pim (`cargo build -p pim-cli`) and fail when
it is missing.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import tomllib
from pathlib import Path
from typing import Any

import pim
import pytest
from pim import Pim, PimError

ROOT = Path(__file__).resolve().parents[3]
CLI = ROOT / "target" / "debug" / "pim"
VERSION = tomllib.loads((ROOT / "crates/pim-py/pyproject.toml").read_text())["project"]["version"]
IDENTITY = {"store_id", "source_store_id", "journal_id", "head", "file"}
HEX = re.compile(r"^[0-9a-f]{64}$")


def cli(cwd: Path, *args: str, store: str = "edn:store.edn") -> dict[str, Any]:
    """`pim --json --namespace work --store STORE ARGS` in `cwd`: the envelope."""
    assert CLI.is_file(), f"{CLI} is not built (cargo build -p pim-cli)"
    out = subprocess.run(
        [str(CLI), "--json", "--store", store, "--namespace", "work", *args],
        cwd=cwd,
        env={**os.environ, "PIM_ACTOR": "parity"},
        capture_output=True,
        text=True,
    )
    return json.loads(out.stdout)


def cli_data(cwd: Path, *args: str, store: str = "edn:store.edn") -> Any:
    env = cli(cwd, *args, store=store)
    assert env["ok"], env["error"]
    return env["data"]


def normalize(value: Any, tmp: Path) -> Any:
    """The masking rules (see the module docstring), applied to one side's value."""
    dirs = sorted({str(tmp), str(tmp.resolve())}, key=len, reverse=True)
    ids: dict[str, str] = {}

    def collect(v: Any) -> None:
        if isinstance(v, list):
            for x in v:
                collect(x)
        elif isinstance(v, dict):
            for k, x in v.items():
                if k == "id" and isinstance(x, str) and HEX.match(x) and x not in ids:
                    ids[x] = f"<id:{len(ids)}>"
                collect(x)

    def walk(v: Any, key: str | None = None) -> Any:
        if key is not None and key.endswith("_at"):
            return "<ts>"
        if key == "store":
            return "<store>"
        if key in IDENTITY:
            return "<identity>"
        if isinstance(v, list):
            return [walk(x) for x in v]
        if isinstance(v, dict):
            return {k: walk(x, k) for k, x in v.items()}
        if isinstance(v, str):
            if v in ids:
                return ids[v]
            for hexid, label in ids.items():
                v = v.replace(hexid, label)
            for d in dirs:
                v = v.replace(d, "<tmp>")
        return v

    collect(value)
    return walk(value)


def prepare(tmp: Path) -> tuple[str, str]:
    """A store prepared through the CLI: the issue app on `work`, one task with one reference."""
    cli_data(tmp, "init", "--app", "issue")
    node = cli_data(tmp, "node", "create", "--kind", "task", "--prop-str", "title=t")["node"]["id"]
    ref = cli_data(tmp, "ref", "add", node, "--kind", "url", "--target", "https://example.com")
    return node, ref["added"]["id"]


def content(tmp: Path, store: str) -> dict[str, Any]:
    """Node and edge content of `store` in `tmp`, read through the CLI."""
    nodes = cli_data(tmp, "node", "list", store=store)["nodes"]
    edges = [cli_data(tmp, "edge", "list", n["id"], store=store)["edges"] for n in nodes]
    return {"nodes": nodes, "edges": edges}


def test_status_reports_this_package_version(tmp_path: Path) -> None:
    s = pim.status()
    assert s["version"] == VERSION
    c = cli_data(tmp_path, "status")
    assert {k: v for k, v in s.items() if k != "version"} == {k: v for k, v in c.items() if k != "version"}


def test_handle_and_module_operations_return_the_cli_data(tmp_path: Path) -> None:
    a, b = tmp_path / "cli", tmp_path / "bin"
    a.mkdir()
    b.mkdir()
    node_a, ref_a = prepare(a)
    node_b, ref_b = prepare(b)
    p = Pim("edn:store.edn", "work", actor="parity", cwd=b)

    def same(name: str, cli_args: tuple[str, ...], got: Any) -> None:
        assert normalize(got, b) == normalize(cli_data(a, *cli_args), a), name

    primed = pim.prime(store="edn:store.edn", namespace="work", cwd=b)
    assert primed["version"] == VERSION
    same("prime", ("prime",), primed)

    same("namespace_create", ("namespace", "create", "extra"), p.namespace_create(ns="extra"))
    same("namespace_default set", ("namespace", "default", "extra"), p.namespace_default(ns="extra"))
    same("namespace_default show", ("namespace", "default"), p.namespace_default())
    same("namespace_default restore", ("namespace", "default", "work"), p.namespace_default({"ns": "work"}))
    same("app_list", ("app", "list"), p.app_list())
    same("app_export", ("app", "export", "issue", "-o", "issue.toml"), p.app_export(app="issue", output="issue.toml"))
    same("app_import", ("app", "import", "issue.toml"), p.app_import(file="issue.toml"))
    same("app_bind", ("app", "bind", "extra", "issue"), p.app_bind(ns="extra", app="issue"))
    same("app_unbind", ("app", "unbind", "extra"), p.app_unbind(ns="extra"))
    same("ref_rm", ("ref", "rm", node_a, ref_a), p.ref_rm(node=node_b, reference=ref_b))
    assert p.last_error() is None
    with pytest.raises(PimError) as ei:
        p.ref_rm(node=node_b)
    assert ei.value.code == "invalid_args"
    err = p.last_error()
    assert err is not None and err["code"] == "invalid_args"

    opts: dict[str, Any] = {"store": "edn:store.edn", "namespace": "work", "cwd": b}
    exported = pim.graph_export("file:out.edn", **opts)
    same("graph_export", ("graph", "export", "file:out.edn"), exported)
    # Import and fork write a new store, so both sides name it.
    imported = pim.graph_import("file:out.edn", **{**opts, "store": "edn:imported.edn"})
    cli_import = cli_data(a, "graph", "import", "file:out.edn", store="edn:imported.edn")
    assert normalize(imported, b) == normalize(cli_import, a)
    assert imported["forked"] is False and imported["store_id"] == exported["store_id"]
    forked = pim.graph_fork("file:out.edn", **{**opts, "store": "edn:forked.edn"})
    cli_fork = cli_data(a, "graph", "import", "--fork", "file:out.edn", store="edn:forked.edn")
    assert normalize(forked, b) == normalize(cli_fork, a)
    assert forked["forked"] is True
    assert forked["store_id"] != forked["source_store_id"] == exported["store_id"]
    assert content(b, "edn:forked.edn") == content(b, "edn:store.edn")


def test_binding_and_cli_exports_import_across(tmp_path: Path) -> None:
    prepare(tmp_path)
    from_binding = pim.graph_export("file:bin.edn", store="edn:store.edn", cwd=tmp_path)
    from_cli = cli_data(tmp_path, "graph", "export", "file:cli.edn")
    assert from_binding["store_id"] == from_cli["store_id"]
    via_cli = cli_data(tmp_path, "graph", "import", "file:bin.edn", store="edn:via-cli.edn")
    via_binding = pim.graph_import("file:cli.edn", store="edn:via-binding.edn", cwd=tmp_path)
    assert via_cli["store_id"] == from_binding["store_id"]
    assert via_binding["store_id"] == from_cli["store_id"]
    original = content(tmp_path, "edn:store.edn")
    assert original["nodes"]
    assert content(tmp_path, "edn:via-cli.edn") == original
    assert content(tmp_path, "edn:via-binding.edn") == original


def test_graph_import_compress_on_close_compresses_as_the_cli_does(tmp_path: Path) -> None:
    prepare(tmp_path)
    pim.graph_export("file:out.edn", store="edn:store.edn", cwd=tmp_path)
    pim.graph_import("file:out.edn", store="edn:bin.edn", compress_on_close=True, cwd=tmp_path)
    cli_data(tmp_path, "--compress-on-close", "graph", "import", "file:out.edn", store="edn:cli.edn")
    pim.graph_import("file:out.edn", store="edn:plain.edn", cwd=tmp_path)
    assert "(snapshot" in (tmp_path / "cli.edn").read_text()
    assert "(snapshot" in (tmp_path / "bin.edn").read_text()
    assert "(snapshot" not in (tmp_path / "plain.edn").read_text()
    assert content(tmp_path, "edn:bin.edn") == content(tmp_path, "edn:store.edn")


def test_refused_graph_export_exposes_the_code_as_a_field(tmp_path: Path) -> None:
    prepare(tmp_path)
    pim.graph_export("file:out.edn", store="edn:store.edn", cwd=tmp_path)
    with pytest.raises(PimError) as ei:
        pim.graph_export("file:out.edn", store="edn:store.edn", cwd=tmp_path)
    assert ei.value.code == "conflict" and ei.value.exit_code == 4 and ei.value.details == {}
    assert "destination_not_empty" in ei.value.message
    c = cli(tmp_path, "graph", "export", "file:out.edn")
    assert c["error"]["code"] == ei.value.code and c["error"]["details"] == ei.value.details
    with pytest.raises(PimError) as ei:
        pim.graph_export("out.edn", store="edn:store.edn", cwd=tmp_path)
    assert ei.value.code == "invalid_args" and ei.value.exit_code == 2


def test_prime_export_and_import_on_a_ladybug_store(tmp_path: Path) -> None:
    store = f"ladybug:{tmp_path / 'store'}"
    p = Pim(store, "work", actor="parity", create=True, cwd=tmp_path)
    p.init(str(tmp_path), "issue")
    p.node_create(kind="task", prop_str=["title=t"])
    primed = pim.prime(store=store, namespace="work", cwd=tmp_path)
    assert primed["version"] == VERSION
    exported = pim.graph_export("file:out.edn", store=store, cwd=tmp_path)
    assert exported["store_id"]
    # An import keeps the store identity, so the owner refuses to serve the copy
    # while the original store exists; a fork gets a new identity.
    copy = f"ladybug:{tmp_path / 'copy'}"
    imported = pim.graph_import("file:out.edn", store=copy, cwd=tmp_path)
    assert imported["store_id"] == exported["store_id"]
    with pytest.raises(PimError) as ei:
        Pim(copy, "work", cwd=tmp_path)
    assert ei.value.code == "duplicate_identity"
    forked_store = f"ladybug:{tmp_path / 'forked'}"
    forked = pim.graph_fork("file:out.edn", store=forked_store, cwd=tmp_path)
    assert forked["source_store_id"] == exported["store_id"] != forked["store_id"]
    tasks = Pim(forked_store, "work", cwd=tmp_path).node_list(kind="task")["nodes"]
    assert [n["props"]["title"] for n in tasks] == ["t"]
