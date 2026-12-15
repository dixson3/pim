"""docs/contract/data.schema.json against real binding output (issue #11).

The schema describes the `data` values of the stable operation families. This
module checks it four ways:

- it stays inside the JSON Schema subset a type generator handles;
- its copies of the graph model agree with crates/pim-py/schema/pim-model.schema.json;
- every operation in `x-operations` runs through the Python `Pim`, `ReadSession`
  or `Store` on each backend its row names, and the returned value validates
  against the row's definition (unknown keys and missing required keys fail);
- every public method of `Pim`, `ReadSession` and `Store` and every module
  function is in `x-operations` or `x-untyped`.

The validator below implements the subset only; it adds no dependency.
"""

from __future__ import annotations

import inspect
import json
import re
import shutil
from collections import defaultdict
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pim
import pytest
from pim import Pim, PimError, ReadSession, Store

ROOT = Path(__file__).resolve().parents[3]
SCHEMA = json.loads((ROOT / "docs/contract/data.schema.json").read_text())
MODEL = json.loads((ROOT / "crates/pim-py/schema/pim-model.schema.json").read_text())
DEFS: dict[str, Any] = SCHEMA["$defs"]
OPS: dict[str, Any] = SCHEMA["x-operations"]
UNTYPED: list[dict[str, Any]] = SCHEMA["x-untyped"]
SCENARIO = json.loads((ROOT / "docs/contract/parity.scenario.json").read_text())

# ---- the subset validator ---------------------------------------------------

SUBSET = {"type", "properties", "required", "additionalProperties", "items", "enum", "const", "oneOf", "$ref"}
ANNOTATIONS = {"description"}
TYPES = {"string", "integer", "number", "boolean", "object", "array", "null"}


def _type_ok(value: Any, name: str) -> bool:
    return {
        "string": lambda v: isinstance(v, str),
        "integer": lambda v: isinstance(v, int) and not isinstance(v, bool),
        "number": lambda v: isinstance(v, (int, float)) and not isinstance(v, bool),
        "boolean": lambda v: isinstance(v, bool),
        "object": lambda v: isinstance(v, dict),
        "array": lambda v: isinstance(v, list),
        "null": lambda v: v is None,
    }[name](value)


class Validator:
    """Validate a value against a definition; records every definition used."""

    def __init__(self) -> None:
        self.used: set[str] = set()

    def errors(self, value: Any, schema: dict[str, Any], path: str = "$") -> list[str]:
        if "$ref" in schema:
            name = schema["$ref"].removeprefix("#/$defs/")
            self.used.add(name)
            target = DEFS[name]
            if "x-variants" in target:
                return self._variant(value, name, target, path)
            return self.errors(value, target, path)
        out: list[str] = []
        if "oneOf" in schema:
            results = [self._trial(value, alt, path) for alt in schema["oneOf"]]
            ok = [i for i, r in enumerate(results) if not r[0]]
            if len(ok) != 1:
                detail = "; ".join(e for r in results for e in r[0][:2])
                return [f"{path}: matches {len(ok)} oneOf alternatives, not 1 ({detail})"]
            self.used |= results[ok[0]][1]
            return []
        if "type" in schema:
            names = schema["type"] if isinstance(schema["type"], list) else [schema["type"]]
            if not any(_type_ok(value, n) for n in names):
                return [f"{path}: {value!r:.80} is not {names}"]
        if "const" in schema and value != schema["const"]:
            out.append(f"{path}: {value!r} != const {schema['const']!r}")
        if "enum" in schema and value not in schema["enum"]:
            out.append(f"{path}: {value!r} not in {schema['enum']}")
        if isinstance(value, dict) and "properties" in schema:
            props = schema["properties"]
            for key in schema.get("required", []):
                if key not in value:
                    out.append(f"{path}: missing required key {key!r}")
            for key, item in value.items():
                if key in props:
                    out += self.errors(item, props[key], f"{path}.{key}")
                elif schema.get("additionalProperties") is not True:
                    out.append(f"{path}: key {key!r} is not in the schema")
        if isinstance(value, list) and "items" in schema:
            for i, item in enumerate(value):
                out += self.errors(item, schema["items"], f"{path}[{i}]")
        return out

    def _trial(self, value: Any, schema: dict[str, Any], path: str) -> tuple[list[str], set[str]]:
        saved = self.used
        self.used = set()
        try:
            return self.errors(value, schema, path), self.used
        finally:
            self.used = saved

    def _variant(self, value: Any, name: str, target: dict[str, Any], path: str) -> list[str]:
        """An open map with named variants: select the variant by its discriminator key."""
        if not isinstance(value, dict):
            return [f"{path}: {name} is not an object"]
        for v in target["x-variants"]:
            d = v["discriminator"]
            if d is None:
                hit = not value
            else:
                hit = d["key"] in value and ("const" not in d or value[d["key"]] == d["const"])
            if hit:
                return self.errors(value, {"$ref": f"#/$defs/{v['definition']}"}, path)
        return [f"{path}: {name} {value!r:.120} matches no named variant"]


def check(value: Any, definition: str, *, nullable: bool = False, array: bool = False,
          validator: Validator | None = None) -> list[str]:
    v = validator or Validator()
    if value is None and nullable:
        return []
    if array:
        if not isinstance(value, list):
            return [f"$: expected an array of {definition}"]
        return [e for i, item in enumerate(value) for e in v.errors(item, {"$ref": f"#/$defs/{definition}"}, f"$[{i}]")]
    return v.errors(value, {"$ref": f"#/$defs/{definition}"})


# ---- (1) the schema itself ----------------------------------------------------

OPEN_MAPS = {
    "NodeRecord.props", "StatusNodeRecord.props", "EdgeRecord.props", "EdgeView.props",
    "ErrorDetails", "ErrorDetailsContract", "ErrorDetailsCommandOutcome.command",
}


def _walk(schema: Any, path: str):
    yield path, schema
    if isinstance(schema, dict):
        for key, prop in schema.get("properties", {}).items():
            yield from _walk(prop, f"{path}.{key}")
        if isinstance(schema.get("items"), dict):
            yield from _walk(schema["items"], f"{path}[]")
        for i, alt in enumerate(schema.get("oneOf", [])):
            yield from _walk(alt, f"{path}|{i}")


def test_schema_uses_only_the_generator_subset() -> None:
    assert set(SCHEMA) == {"$schema", "$id", "title", "description", "x-operations", "x-untyped", "$defs"}
    open_maps = set()
    for name, definition in DEFS.items():
        for path, node in _walk(definition, name):
            keys = {k for k in node if not k.startswith("x-")}
            assert keys <= SUBSET | ANNOTATIONS, f"{path}: keywords outside the subset: {keys - SUBSET - ANNOTATIONS}"
            if "$ref" in node:
                assert node["$ref"].removeprefix("#/$defs/") in DEFS, f"{path}: dangling {node['$ref']}"
                assert keys <= {"$ref", "description"}, f"{path}: $ref with siblings"
            types = node.get("type", [])
            for t in types if isinstance(types, list) else [types]:
                assert t in TYPES, f"{path}: unknown type {t}"
            if node.get("type") == "object" or "properties" in node:
                assert "additionalProperties" in node, f"{path}: object without additionalProperties"
                if node["additionalProperties"] is True:
                    open_maps.add(path)
    assert open_maps == OPEN_MAPS, "an open map was added or closed: update OPEN_MAPS and the task record"
    assert "x-variants" in DEFS["ErrorDetails"]
    for v in DEFS["ErrorDetails"]["x-variants"]:
        assert v["definition"] in DEFS


def _model_type(schema: dict[str, Any]) -> Any:
    """A comparable type for a model-schema property: aliases resolve to their
    JSON type, structs to their name, `null` alternatives are dropped."""
    if "$ref" in schema:
        name = schema["$ref"].removeprefix("#/$defs/")
        target = MODEL["$defs"][name]
        if target.get("type") == "string" and "properties" not in target:
            return "string"
        return name
    if "anyOf" in schema:
        alts = [_model_type(a) for a in schema["anyOf"] if a.get("type") != "null"]
        assert len(alts) == 1, schema
        return alts[0]
    t = schema["type"]
    if isinstance(t, list):
        t = [x for x in t if x != "null"]
        assert len(t) == 1, schema
        t = t[0]
    if t == "array":
        return ("array", _model_type(schema["items"]))
    return t


COPY_NAMES = {"Node": "NodeRecord", "Edge": "EdgeRecord", "ExternalRef": "RefRecord",
              "Comment": "CommentRecord", "Stamp": "StampRecord", "RefKind": "RefKind"}


def _copy_type(schema: dict[str, Any]) -> Any:
    if "$ref" in schema:
        name = schema["$ref"].removeprefix("#/$defs/")
        return {v: k for k, v in COPY_NAMES.items()}.get(name, name)
    t = schema["type"]
    if isinstance(t, list):
        t = [x for x in t if x != "null"]
        assert len(t) == 1, schema
        t = t[0]
    if t == "array":
        return ("array", _copy_type(schema["items"]))
    return t


@pytest.mark.parametrize(("model", "copy"), [
    ("Node", "NodeRecord"), ("Node", "StatusNodeRecord"), ("Edge", "EdgeRecord"),
    ("ExternalRef", "RefRecord"), ("Comment", "CommentRecord"), ("Stamp", "StampRecord"),
])
def test_graph_model_copies_agree_with_the_model_schema(model: str, copy: str) -> None:
    m, c = MODEL["$defs"][model], DEFS[copy]
    copy_props = {k: v for k, v in c["properties"].items() if not (copy == "StatusNodeRecord" and k == "effective_status")}
    assert set(copy_props) == set(m["properties"]), f"{copy} and model {model} differ in property names"
    for key, prop in m["properties"].items():
        assert _copy_type(copy_props[key]) == _model_type(prop), f"{copy}.{key}: type differs from model {model}"
    assert set(m["required"]) <= set(c["required"]), f"{copy} drops a key the model requires"
    assert c["additionalProperties"] is False


def test_ref_kind_copy_agrees_with_the_model_schema() -> None:
    model = MODEL["$defs"]["RefKind"]["oneOf"]
    names = sorted(a["const"] for a in model if "const" in a)
    custom = [a for a in model if a.get("type") == "object"]
    copy = DEFS["RefKind"]["oneOf"]
    assert sorted(copy[0]["enum"]) == names
    assert copy[1]["properties"].keys() == custom[0]["properties"].keys() == {"custom"}


def test_binding_only_definitions_appear_only_in_their_binding() -> None:
    for op, row in OPS.items():
        for binding in ("python", "node"):
            for form in row[binding]:
                marked = DEFS[form["definition"]].get("x-binding")
                assert marked in (None, binding), f"{op}: {binding} form names {form['definition']} ({marked} only)"
                assert set(form) >= {"method", "definition", "nullable", "array", "backends"}, (op, form)


# ---- (3) real output ------------------------------------------------------------

#: Python call form -> backends it ran on; filled by the `outputs` fixture.
Record = tuple[str, str, str, Any, dict[str, Any]]  # (op, method, backend, value, form)


def _form(op: str, method: str, argument: dict[str, str] | None = None) -> dict[str, Any]:
    for form in OPS[op]["python"]:
        if form["method"] == method and form.get("argument") == argument:
            return form
    raise AssertionError(f"no python form {method} {argument} for {op}")


class Recorder:
    def __init__(self, backend: str) -> None:
        self.backend = backend
        self.records: list[Record] = []

    def add(self, op: str, method: str, value: Any, argument: dict[str, str] | None = None) -> Any:
        self.records.append((op, method, self.backend, value, _form(op, method, argument)))
        return value

    def verb(self, p: Pim, op: str, args: dict[str, Any], *, via_verb: bool = False) -> dict[str, Any]:
        if via_verb:
            return self.add(op, "Pim.verb", p.verb(op, args), {"name": op})
        return self.add(op, f"Pim.{op}", getattr(p, op)(args))

    def last(self, p: Pim) -> None:
        self.add("last_command", "Pim.last_command", p.last_command())

    def error(self, p: Pim, fn: Callable[[], Any]) -> dict[str, Any]:
        with pytest.raises(PimError):
            fn()
        return self.add("last_error", "Pim.last_error", p.last_error())


def _open(store: str, ns: str, cwd: Path, **kw: Any) -> Pim:
    return Pim(store, ns, actor="tester", create=True, cwd=cwd, **kw)


def _exercise_pim(rec: Recorder, store: str, cwd: Path, reviews_store: str) -> None:
    p = _open(store, "work", cwd)
    a = rec.verb(p, "node_create", {"kind": "task"})["node"]["id"]
    rec.last(p)
    b = rec.verb(p, "node_create", {"kind": "task", "prop-str": ["title=b"], "label": ["x"]}, via_verb=True)["node"]["id"]
    rec.verb(p, "node_show", {"id": a})
    rec.verb(p, "node_show", {"id": b}, via_verb=True)
    rec.verb(p, "node_update", {"id": b, "set-str": ["note=n"]})
    rec.verb(p, "node_update", {"id": b, "add-label": ["y"]}, via_verb=True)
    e1 = rec.verb(p, "edge_add", {"from": a, "to": b, "type": "relates"})["edge"]["id"]
    rec.verb(p, "edge_add", {"from": a, "to": b, "type": "weighs", "prop": ["w=1"]}, via_verb=True)
    rec.verb(p, "edge_list", {"id": a})
    rec.verb(p, "edge_list", {"id": b, "incoming": True}, via_verb=True)
    rec.verb(p, "label_add", {"id": a, "label": "l"})
    rec.verb(p, "label_rm", {"id": a, "label": "l"}, via_verb=True)
    rec.verb(p, "label_add", {"id": a, "label": "m"}, via_verb=True)
    rec.verb(p, "label_rm", {"id": b, "label": "y"})
    rec.verb(p, "comment", {"id": a, "text": "first"})
    rec.verb(p, "comment", {"id": a, "text": "second", "by": "other"}, via_verb=True)
    r1 = rec.verb(p, "ref_add", {"node": a, "kind": "url", "target": "https://example.org", "role": "source"})
    rec.verb(p, "ref_add", {"node": a, "kind": "ticket", "target": "T-1"}, via_verb=True)
    rec.verb(p, "ref_add", {"node": b, "kind": "path", "target": "docs/notes.md"})
    rec.verb(p, "ref_list", {"node": a})
    rec.verb(p, "ref_list", {"node": a}, via_verb=True)
    rec.verb(p, "ref_rm", {"node": b, "reference": rec.records[-3][3]["added"]["id"]})
    rec.verb(p, "node_show", {"id": a})  # labels, comments, refs and edges
    rec.verb(p, "edge_rm", {"from": a, "edge": e1})
    e3 = rec.verb(p, "edge_add", {"from": b, "to": a, "type": "back"})["edge"]["id"]
    rec.verb(p, "edge_rm", {"from": b, "edge": e3}, via_verb=True)
    rec.verb(p, "node_close", {"id": a, "reason": "done"})
    rec.last(p)
    rec.verb(p, "node_reopen", {"id": a})
    rec.verb(p, "node_close", {"id": a}, via_verb=True)
    rec.verb(p, "node_reopen", {"id": a}, via_verb=True)
    rec.verb(p, "node_close", {"id": a, "reason": "again"})
    c = rec.verb(p, "node_create", {"kind": "scrap"})["node"]["id"]
    d = rec.verb(p, "node_create", {"kind": "scrap"})["node"]["id"]
    rec.verb(p, "node_rm", {"id": c, "yes": True})
    rec.verb(p, "node_rm", {"id": d, "yes": True}, via_verb=True)
    rec.verb(p, "node_list", {"kind": "nothing"})
    rec.verb(p, "node_list", {}, via_verb=True)
    rec.add("store_identity", "Pim.store_identity", p.store_identity())
    rec.last(p)  # a read: no receipt
    rec.error(p, lambda: p.node_show({"id": "f" * 64}))
    rec.error(p, lambda: p.node_show({"id": "zz"}))
    assert r1["added"]["role"] == "source"

    # A namespace with a bound app: `app` is not null, readiness works.
    p.init(cwd, "issue")
    rec.verb(p, "node_show", {"id": b})
    t1 = rec.verb(p, "node_create", {"kind": "task", "prop-str": ["title=t1"]})["node"]["id"]
    t2 = rec.verb(p, "node_create", {"kind": "task", "prop-str": ["title=t2"]})["node"]["id"]
    rec.verb(p, "edge_add", {"from": t2, "to": t1, "type": "blocks"})
    rec.verb(p, "node_list", {"kind": "task"})
    rec.add("readiness", "Pim.builtin", p.builtin("readiness"), {"id": "readiness"})
    rec.add("readiness", "Pim.builtin", p.builtin("readiness", {"explain": True}), {"id": "readiness"})
    spec = {"composition": {"mode": "all"},
            "conditions": [{"id": "c", "kind": "command", "command": f"touch '{cwd / 'never'}'"}]}
    gate = p.node_create({"kind": "gate", "prop": [f"gate={json.dumps(spec)}"], "prop-str": ["title=g"]})["node"]["id"]
    rec.error(p, lambda: p.builtin("gate.resolve", {"gate": gate, "run": True}))
    assert not (cwd / "never").exists()

    # A consumer-contract refusal (`contract_code`), as in test_parity.
    shutil.copy(ROOT / SCENARIO["definition"], cwd / "rounds.edn")
    q = _open(reviews_store, "reviews", cwd)
    q.graph_mount({"file": "rounds.edn", "as": "rv"})
    run = q.run("run", {"op": "start", "target": "rv#round"})["run"]
    occ = f"{run}:rv#round/review"
    attempt = q.run("run", {"op": "claim", "target": occ})["attempt"]
    rec.error(q, lambda: q.run_complete(occ, attempt=attempt, outputs={"verdict": "accept"}, result_sha256="0" * 64))


def _exercise_reads(rec: Recorder, p: Pim, a: str, b: str) -> None:
    rec.verb(p, "node_show", {"id": a})
    rec.verb(p, "node_show", {"id": b}, via_verb=True)
    rec.verb(p, "node_list", {})
    rec.verb(p, "node_list", {"kind": "nothing"}, via_verb=True)
    rec.verb(p, "edge_list", {"id": a})
    rec.verb(p, "edge_list", {"id": a, "incoming": True}, via_verb=True)
    rec.verb(p, "ref_list", {"node": a})
    rec.verb(p, "ref_list", {"node": a}, via_verb=True)
    rec.add("store_identity", "Pim.store_identity", p.store_identity())


def _ids(rec: Recorder) -> tuple[str, str]:
    """The first two nodes the Pim scenario created (`a` has refs and edges)."""
    made = [v["node"]["id"] for op, _m, _b, v, _f in rec.records if op == "node_create"]
    return made[0], made[1]


def _exercise_session(rec: Recorder, p: Pim) -> None:
    a, b = _ids(rec)
    s = p.read_session()
    assert isinstance(s, ReadSession)
    rec.add("node_show", "ReadSession.node_show", s.node_show({"id": a}))
    rec.add("node_list", "ReadSession.node_list", s.node_list())
    rec.add("node_list", "ReadSession.node_list", s.node_list({"kind": "nothing"}))
    refs = rec.add("ref_list", "ReadSession.ref_list", s.ref_list({"node": a}))
    rec.add("ref_show", "ReadSession.ref_show", s.ref_show({"node": a, "reference": refs["refs"][0]["id"]}))
    rec.add("readiness", "ReadSession.readiness", s.readiness())
    rec.add("readiness", "ReadSession.readiness", s.readiness({"explain": True}))
    assert b


def _exercise_store(rec: Recorder, path: str) -> None:
    """The low-level store: validate the raw JSON (a pydantic dump renames `from`)."""
    st = Store(path)
    native = st._inner
    created = json.loads(native.apply(json.dumps([
        {"op": {"op": "create", "kind": "k", "props": {"a": 1}}},
        {"op": {"op": "create", "kind": "k"}},
    ]), None))
    rec.add("store_apply", "Store.apply", created)
    n1, n2 = created["created"]
    rec.add("store_apply", "Store.apply", json.loads(native.apply(json.dumps([
        {"target": n1, "op": {"op": "label_add", "label": "l"}},
        {"target": n1, "op": {"op": "edge_add", "to": n2, "type": "blocks", "props": {"w": 1}}},
        {"target": n1, "op": {"op": "edge_add", "to": n2, "type": "plain"}},
        {"target": n1, "op": {"op": "ref_add", "kind": "url", "target": "https://example.org"}},
        {"target": n1, "op": {"op": "ref_add", "kind": {"custom": "ticket"}, "target": "T-1", "role": "r"}},
        {"target": n1, "by": "me", "op": {"op": "comment", "body": "hi"}},
        {"target": n2, "op": {"op": "close", "reason": "x"}},
    ]), None)))
    for nid in (n1, n2):
        text = native.get(nid)
        rec.add("store_get", "Store.get", None if text is None else json.loads(text))
    rec.add("store_get", "Store.get", None if (t := native.get("0" * 64)) is None else json.loads(t))
    rec.add("store_query", "Store.query", json.loads(native.query(json.dumps({"kind": "k"}), None)))
    rec.add("store_query", "Store.query", json.loads(native.query(json.dumps({"kind": "none"}), None)))
    # The Python methods still return the pydantic models.
    assert isinstance(st.apply([{"op": {"op": "create", "kind": "z"}}]), pim.ApplyReport)
    assert isinstance(st.get(n1), pim.Node)
    assert all(isinstance(n, pim.Node) for n in st.query(kind="k"))
    st.close()


def _exercise_lock_wait(rec: Recorder, cwd: Path) -> None:
    """A real `db_busy` of an `edn:` lock wait, with its details (`ErrorDetailsLockWait`)."""
    fcntl = pytest.importorskip("fcntl")
    p = Pim("edn:work.edn", "work", cwd=cwd, lock_timeout_ms=0)
    with (cwd / "work.edn.lock").open("rb") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        try:
            rec.error(p, lambda: p.node_list())
        finally:
            fcntl.flock(lock, fcntl.LOCK_UN)


@pytest.fixture(scope="module")
def outputs(tmp_path_factory: pytest.TempPathFactory) -> list[Record]:
    records: list[Record] = []
    # edn: and its offline: capture, plus the read session.
    d = tmp_path_factory.mktemp("edn")
    rec = Recorder("edn")
    _exercise_pim(rec, "edn:work.edn", d, "edn:reviews.edn")
    _exercise_session(rec, Pim("edn:work.edn", "work", cwd=d))
    _exercise_lock_wait(rec, d)
    records += rec.records
    off = Recorder("offline")
    _exercise_reads(off, Pim("offline:work.edn", "work", cwd=d), *_ids(rec))
    records += off.records
    # ladybug-memory:
    rec = Recorder("ladybug-memory")
    _exercise_pim(rec, "ladybug-memory:", tmp_path_factory.mktemp("mem"), "ladybug-memory:")
    records += rec.records
    # ladybug: (owner-served) and offline: over its directory.
    d = tmp_path_factory.mktemp("lb")
    rec = Recorder("ladybug")
    _exercise_pim(rec, f"ladybug:{d / 'store'}", d, f"ladybug:{d / 'reviews'}")
    records += rec.records
    off = Recorder("offline")
    _exercise_reads(off, Pim(f"offline:{d / 'store'}", "work", cwd=d), *_ids(rec))
    records += off.records
    # The low-level store.
    for backend, path in (("ladybug-memory", ":memory:"),
                          ("ladybug", str(tmp_path_factory.mktemp("st") / "store")),
                          ("edn", f"edn:{tmp_path_factory.mktemp('stedn') / 's.edn'}")):
        rec = Recorder(backend)
        _exercise_store(rec, path)
        records += rec.records
    rec = Recorder("storeless")
    rec.add("status", "status", pim.status())
    records += rec.records
    return records


BACKENDS = ["edn", "ladybug-memory", "ladybug", "offline", "storeless"]
USED: set[str] = set()


@pytest.mark.parametrize("backend", BACKENDS)
def test_output_matches_the_schema(outputs: list[Record], backend: str) -> None:
    failures = []
    seen = 0
    for op, method, b, value, form in outputs:
        if b != backend:
            continue
        seen += 1
        v = Validator()
        errs = check(value, form["definition"], nullable=form["nullable"], array=form["array"], validator=v)
        USED.update(v.used)
        failures += [f"{op} via {method}: {e}" for e in errs]
    assert seen, f"nothing ran on {backend}"
    assert not failures, "\n".join(failures)


def test_every_table_row_ran_on_each_backend_it_names(outputs: list[Record]) -> None:
    ran: dict[tuple[str, str, str], set[str]] = defaultdict(set)
    for op, method, backend, _v, form in outputs:
        ran[(op, method, json.dumps(form.get("argument")))].add(backend)
    missing = []
    for op, row in OPS.items():
        for form in row["python"]:
            key = (op, form["method"], json.dumps(form.get("argument")))
            gap = set(form["backends"]) - ran[key]
            if gap:
                missing.append(f"{op} via {form['method']}: not run on {sorted(gap)}")
    assert not missing, "\n".join(missing)


def _values(outputs: list[Record], definition: str) -> list[Any]:
    return [v for _o, _m, _b, v, f in outputs if f["definition"] == definition]


def test_the_required_cases_were_produced(outputs: list[Record]) -> None:
    nodes = [v["node"] for v in _values(outputs, "NodeResult")]
    nodes += [n for v in _values(outputs, "NodeListResult") for n in v["nodes"]]
    has = lambda key: any(key in n for n in nodes)  # noqa: E731
    for key in ("props", "labels", "comments", "refs", "edges_out", "closed_at", "close_reason"):
        assert has(key), f"no node result with {key}"
    assert any(not ({"props", "labels", "comments", "refs", "edges_out"} & n.keys()) for n in nodes)
    assert any(n["status"] == "closed" for n in nodes)
    lists = _values(outputs, "NodeListResult")
    assert any(v["count"] == 0 for v in lists) and any(v["count"] > 0 for v in lists)
    heads = [v for d in ("NodeResult", "NodeListResult", "PlainNodeResult", "EdgeAddResult") for v in _values(outputs, d)]
    assert any(v["app"] is None for v in heads) and any(v["app"] == "issue" for v in heads)
    refs = {(b, v["backend"]) for o, _m, b, v, f in outputs if f["definition"] == "RefResult"}
    assert {b for b, _ in refs} >= {"edn", "ladybug-memory", "ladybug", "offline"}
    ready = _values(outputs, "ReadinessResult")
    assert any("blocked" in v for v in ready) and any("blocked" not in v for v in ready)
    assert any(v.get("blocked") for v in ready), "no blocked node under explain"
    errors = [v["details"] for v in _values(outputs, "ErrorPython") if v is not None]
    assert {} in errors
    assert any("contract_code" in d for d in errors)
    assert any(d.get("reason") == "gate_command_refused" for d in errors)
    assert any("waited_ms" in d for d in errors), "no lock-wait db_busy"
    receipts = [(b, v) for o, _m, b, v, _f in outputs if o == "last_command"]
    assert any(v is not None for b, v in receipts if b in ("ladybug-memory", "ladybug"))
    assert all(v is None for b, v in receipts if b == "edn")
    idents = {(b, json.dumps(v["head"] is None), type(v["head"]).__name__)
              for o, _m, b, v, _f in outputs if o == "store_identity"}
    assert ("edn", "false", "str") in idents
    assert ("ladybug", "false", "dict") in idents and ("ladybug-memory", "false", "dict") in idents
    assert ("offline", "true", "NoneType") in idents and ("offline", "false", "str") in idents
    gets = [v for o, _m, _b, v, _f in outputs if o == "store_get"]
    assert None in gets and any(v and "edges_out" in v for v in gets)


#: Definitions no test can produce: derived from the code only.
DERIVED_ONLY = {"ErrorDetailsCommandOutcome", "ErrorDetailsNotCurrent", "ErrorNode"}


def test_every_definition_was_validated_against_output(outputs: list[Record]) -> None:
    v = Validator()
    for _o, _m, _b, value, form in outputs:
        check(value, form["definition"], nullable=form["nullable"], array=form["array"], validator=v)
    unused = set(DEFS) - v.used - DERIVED_ONLY
    assert not unused, f"definitions never matched by real output: {sorted(unused)}"


# ---- (4) completeness ---------------------------------------------------------

def _python_public() -> set[str]:
    out = set()
    for cls in (Pim, ReadSession, Store):
        for name, member in vars(cls).items():
            if not name.startswith("_") and (inspect.isfunction(member) or isinstance(member, property)):
                out.add(f"{cls.__name__}.{name}")
    for name in pim.__all__:
        # Functions only: `__all__` also exports the result types, some of them aliases.
        if inspect.isroutine(getattr(pim, name)):
            out.add(name)
    return out


def test_every_public_python_entry_is_typed_or_listed_untyped() -> None:
    typed = {f["method"] for row in OPS.values() for f in row["python"]}
    untyped = [u["python"] for u in UNTYPED]
    assert len(untyped) == len(set(untyped)), "an x-untyped entry is listed twice"
    public = _python_public()
    left_out = public - typed - set(untyped)
    assert not left_out, f"public entries neither typed nor in x-untyped: {sorted(left_out)}"
    unknown = (typed | set(untyped)) - public
    assert not unknown, f"x-operations / x-untyped name entries that do not exist: {sorted(unknown)}"
    argument_valued = {f["method"] for row in OPS.values() for f in row["python"] if "argument" in f}
    assert argument_valued <= set(untyped), "an argument-valued method is not untyped for its other values"


def test_untyped_entries_give_a_reason_and_the_issue() -> None:
    for u in UNTYPED:
        assert set(u) <= {"python", "node", "reason", "issue"} and u["reason"], u
        if u["reason"].startswith("not a result shape"):
            assert "issue" not in u, u
        else:
            assert u.get("issue") == "issue #113", u


def _node_members() -> dict[str, set[str]]:
    """Members of each class and the module functions in crates/pim-node/index.d.ts."""
    text = (ROOT / "crates/pim-node/index.d.ts").read_text()
    out: dict[str, set[str]] = defaultdict(set)
    cls = None
    for line in text.splitlines():
        if m := re.match(r"export declare class (\w+)", line):
            cls = m.group(1)
        elif line.startswith("}"):
            cls = None
        elif m := re.match(r"export declare function (\w+)", line):
            out[""].add(m.group(1))
        elif cls and (m := re.match(r"\s+(?:static |get )?(\w+)\(", line)):
            out[cls].add(m.group(1))
    return out


def test_node_names_exist_in_the_node_declarations() -> None:
    members = _node_members()
    names = [f["method"] for row in OPS.values() for f in row["node"]] + [u["node"] for u in UNTYPED if u.get("node")]
    for name in names:
        cls, _, method = name.rpartition(".")
        assert method in members[cls], f"{name} is not declared in crates/pim-node/index.d.ts"
