"""The generated result types (`pim.shapes`) and the annotations that name them (issue #11).

- The committed shapes.py is what scripts/gen_result_types.py writes.
- Every Python method and module function in `x-operations` is annotated with exactly the
  definition the table assigns it (`| None` where the table says so); `verb` and `builtin`
  carry one `@overload` per typed argument value and a `dict[str, Any]` fallback.
- The `Store` rows keep their pydantic models.
- Every result type is exported from the package.
- The generator refuses a `type` list of several types with `enum` or `const`.

Author: James Dixson (dixson3). License: MIT.
"""

from __future__ import annotations

import ast
import importlib.util
import json
import subprocess
import sys
from pathlib import Path
from typing import Any

import pim
import pytest
from pim import shapes
from typing_extensions import get_overloads  # not typing: Python 3.10 has none

ROOT = Path(__file__).resolve().parents[3]
SCHEMA = json.loads((ROOT / "docs/contract/data.schema.json").read_text())
FORMS = [(op, f) for op, row in SCHEMA["x-operations"].items() for f in row["python"]]
GENERATOR = ROOT / "scripts" / "gen_result_types.py"


def test_shapes_module_is_current() -> None:
    r = subprocess.run([sys.executable, str(GENERATOR), "python", "--check"], capture_output=True, text=True)
    assert r.returncode == 0, r.stderr or "run `uv run scripts/gen_result_types.py python`"


def _expected(form: dict[str, Any], name: str) -> str:
    t = f"list[{name}]" if form["array"] else name
    return f"{t} | None" if form["nullable"] else t


def _target(method: str) -> Any:
    cls, _, name = method.rpartition(".")
    return getattr(getattr(pim, cls) if cls else pim, name)


def _literals(annotation: str) -> list[str]:
    """The values of a `Literal[...]` annotation string."""
    node = ast.parse(annotation, mode="eval").body
    assert isinstance(node, ast.Subscript) and ast.unparse(node.value) == "Literal", annotation
    elts = node.slice.elts if isinstance(node.slice, ast.Tuple) else [node.slice]
    return [ast.literal_eval(e) for e in elts]


@pytest.mark.parametrize(("op", "form"), FORMS, ids=[f"{op}:{f['method']}" for op, f in FORMS])
def test_each_listed_method_names_its_definition(op: str, form: dict[str, Any]) -> None:
    fn = _target(form["method"])
    fn = fn.fget if isinstance(fn, property) else fn
    if form["method"].startswith("Store."):
        # The low-level store keeps returning its pydantic models.
        assert fn.__annotations__["return"] == _expected(form, form["model"])
        return
    if "argument" not in form:
        assert fn.__annotations__["return"] == _expected(form, form["definition"]), op
        return
    ((param, value),) = form["argument"].items()
    assert callable(fn), form["method"]
    overloads = get_overloads(fn)
    literal = [o for o in overloads if o.__annotations__[param].startswith("Literal[")]
    hits = [o for o in literal if value in _literals(o.__annotations__[param])]
    assert len(hits) == 1, f"{form['method']}: {len(hits)} overloads take {param}={value!r}"
    assert hits[0].__annotations__["return"] == _expected(form, form["definition"]), f"{form['method']}({value})"


@pytest.mark.parametrize("method", ["Pim.verb", "Pim.builtin"])
def test_argument_valued_methods_end_with_the_untyped_fallback(method: str) -> None:
    overloads = get_overloads(_target(method))
    assert len(overloads) >= 2
    param = next(iter(overloads[-1].__annotations__))
    assert overloads[-1].__annotations__[param] == "str"
    assert overloads[-1].__annotations__["return"] == "dict[str, Any]"
    for o in overloads[:-1]:
        assert o.__annotations__[param].startswith("Literal["), o.__annotations__


def test_run_has_no_overloads() -> None:
    """`run` takes an app-defined command name; no table row types one of its values."""
    assert not any(f["method"] == "Pim.run" for _op, f in FORMS)
    assert get_overloads(pim.Pim.run) == []
    assert pim.Pim.run.__annotations__["return"] == "dict[str, Any]"


def test_every_result_type_is_exported() -> None:
    missing = [n for n in shapes.__all__ if n not in pim.__all__ or getattr(pim, n) is not getattr(shapes, n)]
    assert not missing, f"add to pim/__init__.py imports and __all__: {missing}"
    assert not {"Node", "Edge", "ExternalRef", "ApplyReport"} & set(shapes.__all__)
    assert pim.Node is pim.models.Node and issubclass(pim.ApplyReport, pim.BaseModel)


def test_the_python_error_definition_is_exported_not_the_node_one() -> None:
    assert "ErrorPython" in shapes.__all__ and "ErrorNode" not in shapes.__all__
    assert pim.Pim.last_error.__annotations__["return"] == "ErrorPython | None"


def _generator() -> Any:
    spec = importlib.util.spec_from_file_location("gen_result_types", GENERATOR)
    assert spec and spec.loader
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


@pytest.mark.parametrize("value", [{"enum": ["a", "b"]}, {"const": "a"}])
def test_the_generator_refuses_a_type_list_with_a_value_set(value: dict[str, Any]) -> None:
    gen = _generator()
    schema = {"type": ["string", "null"], **value}
    with pytest.raises(gen.SchemaError, match="type list"):
        gen.TypeScript({}).type_of(schema, "T.k", "")
    with pytest.raises(gen.SchemaError, match="type list"):
        gen.Python({}).type_of(schema, "T.k", "TK")


def test_the_generator_keeps_null_in_a_type_list_and_a_single_type_enum() -> None:
    gen = _generator()
    assert gen.TypeScript({}).type_of({"type": ["string", "null"]}, "T.k", "") == "string | null"
    assert gen.Python({}).type_of({"type": ["string", "null"]}, "T.k", "TK") == "str | None"
    assert gen.TypeScript({}).type_of({"type": "string", "enum": ["a", "b"]}, "T.k", "") == '"a" | "b"'
    assert gen.Python({}).type_of({"type": "string", "enum": ["a", "b"]}, "T.k", "TK") == 'Literal["a", "b"]'


def test_the_package_is_marked_typed() -> None:
    assert (Path(pim.__file__).parent / "py.typed").is_file(), "py.typed is missing from the built package"
