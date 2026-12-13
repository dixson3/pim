"""plan-005 Issue 3.1 (SC5): `pim.Pim`, the envelope mirror over pim-app.

Generic verbs over LadybugDB (in-process `ladybug-memory:` and persistent,
owner-served `ladybug:` stores: write, reopen, read back), app verbs
(`run`), builtins and their enablement, `PimError(code, message)`, and the
refusal of the retired `git:` scheme.
"""

from __future__ import annotations

import copy
import json
from pathlib import Path

import pim
import pytest
from pim import Pim, PimError


def memory_store(tmp_path: Path) -> str:
    """A LadybugDB store owned by the handle (one handle per test)."""
    return "ladybug-memory:"


def ladybug_store(tmp_path: Path) -> str:
    """A persistent LadybugDB store served by the bundled owner."""
    return f"ladybug:{tmp_path / 'pim.store'}"


def open_pim(
    store: str, ns: str = "work", *, create: bool = True, cwd: Path | None = None, gate_commands: bool = False
) -> Pim:
    return Pim(store, ns, actor="tester", create=create, cwd=cwd, gate_commands=gate_commands)


def id_of(v: dict) -> str:
    return v["node"]["id"]


def ready_ids(v: dict) -> list[str]:
    return [n["id"] for n in v["ready"]]


def _verbs_roundtrip(store: str) -> None:
    pim_ = open_pim(store)
    assert pim_.store_uri == store
    assert pim_.namespace == "work"

    v = pim_.node_create({"kind": "issue", "prop-str": ["title=hello"], "label": ["mem"]})
    assert isinstance(v, dict)
    a = id_of(v)
    assert v["node"]["props"]["title"] == "hello"
    assert v["node"]["labels"] == ["mem"]
    # Keyword arguments merge in, `_` -> `-`.
    b = id_of(pim_.node_create(kind="issue", prop=["n=1"]))

    # Unique prefix resolves like the CLI.
    assert id_of(pim_.node_show({"id": a[:12]})) == a

    v = pim_.node_update({"id": a, "set-str": ["title=renamed"], "add-label": ["x"]})
    assert v["node"]["props"]["title"] == "renamed"
    pim_.label_add({"id": a, "label": "y"})
    v = pim_.label_rm({"id": a, "label": "x"})
    assert v["node"]["labels"] == ["mem", "y"]

    v = pim_.edge_add({"from": a, "to": b, "type": "blocks"})
    edge = v["edge"]["id"]
    assert pim_.edge_list({"id": a})["edges"][0]["to"] == b
    v = pim_.edge_list({"id": b, "incoming": True})
    assert v["direction"] == "incoming" and len(v["edges"]) == 1
    assert pim_.edge_rm({"from": a, "edge": edge})["removed"] == edge

    pim_.comment({"id": a, "text": "a note", "by": "alice"})
    pim_.ref_add({"node": a, "kind": "url", "target": "https://example.org"})
    assert len(pim_.ref_list({"node": a})["refs"]) == 1

    assert pim_.node_close({"id": b, "reason": "done"})["node"]["status"] == "closed"
    assert pim_.node_list({"closed": True})["count"] == 1
    pim_.node_reopen({"id": b})
    assert pim_.node_list(open=True)["count"] == 2
    pim_.node_rm({"id": b, "yes": True})
    assert pim_.node_list()["count"] == 1
    assert isinstance(pim_.namespace_list()["namespaces"], list)
    del pim_

    # Reopen without `create`: the node comes back from the journal.
    v = open_pim(store, create=False).node_show({"id": a})
    assert v["node"]["props"]["title"] == "renamed"
    assert v["node"]["labels"] == ["mem", "y"]


def test_verbs_roundtrip_ladybug(tmp_path: Path) -> None:
    _verbs_roundtrip(f"ladybug:{tmp_path / 'pim.store'}")


def test_retired_git_scheme_is_refused(tmp_path: Path) -> None:
    repo = tmp_path / "pim.git"
    for create in (False, True):
        with pytest.raises(PimError) as ei:
            Pim(f"git:{repo}", "work", actor="tester", create=create)
        assert ei.value.code == "unsupported"
        assert "retired" in ei.value.message
    assert not repo.exists(), "nothing created"
    assert list(tmp_path.iterdir()) == []


def test_verbs_list_matches_methods() -> None:
    assert len(pim.VERBS) == 23
    for name in pim.VERBS:
        assert callable(getattr(Pim, name)), name


def test_init_and_app_verbs(tmp_path: Path) -> None:
    p = open_pim(ladybug_store(tmp_path), cwd=tmp_path)
    source = Path(__file__).resolve().parents[3] / "apps" / "issue.app.edn"
    (tmp_path / "my issue.edn").write_bytes(source.read_bytes())
    v = p.init(".", "file:my%20issue.edn")
    assert v["app"] == "issue" and v["namespace"] == "work"
    assert (tmp_path / ".pim" / "pim.json").is_file()
    assert p.app_show({"app": "issue"})["app"]["name"] == "issue"
    p.app_bind({"ns": "other", "app": "issue"})
    names = json.dumps(p.namespace_list())
    assert "other" in names and "work" in names


@pytest.mark.parametrize("store_fn", [memory_store, ladybug_store], ids=["ladybug-memory", "ladybug"])
def test_app_verbs_create_claim_ready_close(tmp_path: Path, store_fn) -> None:
    p = open_pim(store_fn(tmp_path))
    p.init(str(tmp_path), "issue")

    a = id_of(p.run("create", {"title": "a", "priority": "p1"}))
    v = p.run("create", {"title": "b", "needs": a})
    b = id_of(v)
    assert v["node"]["kind"] == "task" and v["node"]["props"]["app"] == "issue"

    v = p.run("claim", {"id": a}, by="alice")
    assert v["node"]["effective_status"] == "in_progress"
    assert v["node"]["props"]["assignee"] == "alice"

    v = p.run("ready")
    assert "blocked" not in v and b not in ready_ids(v)
    for explain in (True, "true"):
        v = p.run("ready", {"explain": explain})
        assert v["blocked"][0]["id"] == b
    assert "blocked" not in p.run("ready", {"explain": False})
    assert isinstance(p.builtin("readiness", {"explain": True})["blocked"], list)

    v = p.run("close", {"id": a, "reason": "done"})
    assert v["node"]["effective_status"] == "closed"
    assert b in ready_ids(p.run("ready"))

    for bad in ({"explain": "maybe"}, {"bogus": "x"}, {"explain": 1}):
        with pytest.raises(PimError) as ei:
            p.run("ready", bad)  # type: ignore[arg-type]
        assert ei.value.code == "invalid_args"


def test_builtin_gate_resolve_run(tmp_path: Path) -> None:
    p = open_pim(memory_store(tmp_path), cwd=tmp_path, gate_commands=True)
    p.init(".", "issue")
    spec = {"composition": {"mode": "all"}, "conditions": [{"id": "ok", "kind": "command", "command": "exit 0"}]}
    g = id_of(p.node_create({"kind": "gate", "prop": [f"gate={json.dumps(spec)}"], "prop-str": ["title=g"]}))

    with pytest.raises(PimError) as ei:
        p.builtin("gate.resolve", {"gate": g, "run": True, "reject": True})
    assert ei.value.code == "invalid_args"

    v = p.builtin("gate.resolve", {"gate": g, "run": True, "by": "ci"})
    assert v["closed_now"] is True
    assert v["recorded"][0]["exit_code"] == 0
    assert p.builtin("gate.show", {"gate": g})["closed"] is True
    # The same builtin through the app's command row.
    assert p.run("gate", {"gate": g})["closed"] is True


def _command_gate(p: Pim, conditions: dict[str, str]) -> str:
    spec = {
        "composition": {"mode": "all"},
        "conditions": [{"id": c, "kind": "command", "command": cmd} for c, cmd in conditions.items()],
    }
    return id_of(p.node_create({"kind": "gate", "prop": [f"gate={json.dumps(spec)}"], "prop-str": ["title=g"]}))


def _touch(path: Path) -> str:
    return f"touch '{path}'"


@pytest.mark.parametrize("store", ["ladybug-memory:", "edn:work.edn"])
def test_gate_commands_refused_by_default(tmp_path: Path, store: str) -> None:
    p = open_pim(store, cwd=tmp_path)
    p.init(".", "issue")
    a, b = tmp_path / "a", tmp_path / "b"
    g = _command_gate(p, {"a": _touch(a), "b": _touch(b)})

    # Explicit run: refused with structured details, nothing spawned.
    with pytest.raises(PimError) as ei:
        p.builtin("gate.resolve", {"gate": g, "run": True})
    err = ei.value
    assert err.code == "unsupported"
    assert err.details["reason"] == "gate_command_refused"
    assert err.details["gate"] == g
    assert err.details["alias"] is None
    assert [(c["condition"], c["command"]) for c in err.details["commands"]] == [
        ("a", _touch(a)),
        ("b", _touch(b)),
    ]
    # `run` with `reject` keeps its earlier answer.
    with pytest.raises(PimError) as ei:
        p.builtin("gate.resolve", {"gate": g, "run": True, "reject": True})
    assert ei.value.code == "invalid_args"

    # Implicit path: returns normally, checks the gate, runs nothing.
    for call in (lambda: p.builtin("gate.resolve", {"gate": g}), lambda: p.run("resolve", {"gate": g})):
        v = call()
        assert v["recorded"] == [] and v["closed_now"] is False
        assert [c["condition"] for c in v["commands_not_run"]] == ["a", "b"]
    shown = p.builtin("gate.show", {"gate": g})
    assert shown["closed"] is False
    assert not a.exists() and not b.exists()


def test_gate_commands_opt_in_executes(tmp_path: Path) -> None:
    p = open_pim(memory_store(tmp_path), cwd=tmp_path, gate_commands=True)
    p.init(".", "issue")
    a, b = tmp_path / "a", tmp_path / "b"
    g = _command_gate(p, {"a": _touch(a)})
    assert p.run("resolve", {"gate": g, "run": True})["closed_now"] is True
    h = _command_gate(p, {"b": _touch(b)})
    v = p.builtin("gate.resolve", {"gate": h})
    assert v["closed_now"] is True and "commands_not_run" not in v
    assert a.exists() and b.exists()


def test_gate_commands_option_is_typed() -> None:
    with pytest.raises(TypeError):
        Pim("ladybug-memory:", "work", gate_runner=object())  # type: ignore[call-arg]


def test_builtin_enablement(tmp_path: Path) -> None:
    p = open_pim(memory_store(tmp_path))
    # Unbound namespace: no builtin is enabled.
    with pytest.raises(PimError) as ei:
        p.builtin("readiness")
    assert ei.value.code == "invalid_args"
    with pytest.raises(PimError) as ei:
        p.run("create", {"title": "t"})
    assert ei.value.code == "invalid_args"
    with pytest.raises(PimError) as ei:
        p.builtin("frobnicate")
    assert ei.value.code == "invalid_args"

    # `guidance` does not enable `gate.show`.
    p.init(str(tmp_path), "guidance")
    with pytest.raises(PimError) as ei:
        p.builtin("gate.show", {"gate": "abc"})
    assert ei.value.code == "invalid_args"


def test_errors(tmp_path: Path) -> None:
    p = open_pim(memory_store(tmp_path))
    with pytest.raises(PimError) as ei:
        p.node_show({"id": "0" * 64})
    err = ei.value
    assert err.code == "not_found"
    assert str(err) == f"[not_found] {err.message}"
    clone = copy.deepcopy(err)
    assert (clone.code, clone.message) == (err.code, err.message)

    # Missing store without `create`.
    with pytest.raises(PimError) as ei:
        Pim(f"ladybug:{tmp_path / 'missing.store'}", "work")
    assert ei.value.code == "not_found"

    with pytest.raises(PimError) as ei:
        p.verb("frobnicate")
    assert ei.value.code == "invalid_args"
    with pytest.raises(PimError) as ei:
        p.node_create({"kind": "issue", "bogus": 1})
    assert ei.value.code == "invalid_args"
    with pytest.raises(PimError) as ei:
        p.run("ready", {"explain": None})  # type: ignore[dict-item]
    assert ei.value.code == "invalid_args"
