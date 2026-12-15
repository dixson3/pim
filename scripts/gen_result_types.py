#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.10"
# dependencies = []
# ///
"""Generate binding result types from docs/contract/data.schema.json (issue #11).

One input, one subcommand per output:

    uv run scripts/gen_result_types.py typescript           # write crates/pim-node/dts-header.d.ts
    uv run scripts/gen_result_types.py python               # write crates/pim-py/python/pim/shapes.py
    uv run scripts/gen_result_types.py typescript --check   # fail if the committed file is stale

The TypeScript output is the napi `dtsHeaderFile` of crates/pim-node: `napi build` puts it at
the top of the generated index.d.ts, so it keeps the two default header lines. It declares
every definition the Node binding returns (reachable from a Node call form in `x-operations`;
a definition marked `x-binding` for another binding is left out) and, for each call form that
is typed for one argument value only (`builtin` with `id` `readiness`, `verb` with a verb
name), an overload merged into the generated class; every other argument value keeps the
class's own `any` signature.

The Python output is the module `pim.shapes`: a `TypedDict` per object definition the Python
binding returns (keys the schema does not require are `NotRequired`), `Literal` for enums and
constants, unions for `oneOf` and null, and `dict[str, Any]` only for the open maps. A
definition with a key that is not a Python identifier (the edge key `from`) uses the
functional `TypedDict` form. `TypedDict` and `NotRequired` come from `typing_extensions`
(Python 3.10, and pydantic validation of a `TypedDict` before 3.12). Each `TypedDict` carries
`__pydantic_config__` with `extra` "forbid", or "allow" where the schema leaves the object
open, so `pydantic.TypeAdapter` refuses keys the schema does not list.

The schema subset is `type`, `properties`, `required`, `additionalProperties`, `items`,
`enum`, `const`, `oneOf`, `$ref` and null as a type, plus `description`, `x-binding` and
`x-variants`. Any other construct is refused: the script exits with an error instead of
emitting `any`. So is a `type` list of several types with `enum` or `const`, such as
`["string", "null"]` with an enum: write it as a `oneOf`.

Author: James Dixson (dixson3). License: MIT.
"""

from __future__ import annotations

import argparse
import json
import keyword
import re
import sys
import textwrap
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
SCHEMA = ROOT / "docs" / "contract" / "data.schema.json"
TS_OUT = ROOT / "crates" / "pim-node" / "dts-header.d.ts"
PY_OUT = ROOT / "crates" / "pim-py" / "python" / "pim" / "shapes.py"
REGENERATE = "uv run scripts/gen_result_types.py typescript"
PY_REGENERATE = "uv run scripts/gen_result_types.py python"

TOP_KEYS = {"$schema", "$id", "title", "description", "x-operations", "x-untyped", "$defs"}
KEYWORDS = {"type", "properties", "required", "additionalProperties", "items", "enum", "const", "oneOf", "$ref"}
ANNOTATIONS = {"description", "x-binding", "x-variants"}
TS_TYPES = {"string": "string", "integer": "number", "number": "number", "boolean": "boolean", "null": "null"}

#: The parameters after the argument a call form is typed for, as the generated class
#: declares them (crates/pim-node/src/binding.rs `ts_args_type`). An argument-valued call
#: form on a method not listed here is refused.
NODE_REST_PARAMS = {
    "Pim.builtin": "args?: Record<string, string | boolean>, opts?: { lockTimeoutMs?: number }",
    "Pim.verb": "args?: Record<string, unknown>, opts?: { lockTimeoutMs?: number }",
}

#: The binding the TypeScript output is for.
BINDING = "node"


class SchemaError(Exception):
    pass


def _ref_name(ref: str, defs: dict[str, Any], path: str) -> str:
    if not ref.startswith("#/$defs/"):
        raise SchemaError(f"{path}: unsupported $ref {ref!r}")
    name = ref.removeprefix("#/$defs/")
    if name not in defs:
        raise SchemaError(f"{path}: dangling $ref {ref!r}")
    return name


def _check_keys(schema: dict[str, Any], path: str) -> None:
    unknown = set(schema) - KEYWORDS - ANNOTATIONS
    if unknown:
        raise SchemaError(f"{path}: unsupported schema keywords {sorted(unknown)}")


def _is_open(schema: dict[str, Any], path: str) -> bool:
    extra = schema.get("additionalProperties", False)
    if extra not in (True, False):
        raise SchemaError(f"{path}: additionalProperties must be true or false, not {extra!r}")
    return extra is True


def _literal(value: Any, path: str) -> str:
    if isinstance(value, bool) or value is None:
        return json.dumps(value)
    if isinstance(value, (str, int)):
        return json.dumps(value)
    raise SchemaError(f"{path}: unsupported literal {value!r}")


def _doc(text: str | None, indent: str) -> list[str]:
    if not text:
        return []
    if "*/" in text:
        raise SchemaError(f"description contains '*/': {text[:60]!r}")
    lines = text.split("\n")
    if len(lines) == 1 and len(text) < 90:
        return [f"{indent}/** {text} */"]
    return [f"{indent}/**", *[f"{indent} * {line}".rstrip() for line in lines], f"{indent} */"]


def _type_names(schema: dict[str, Any], path: str) -> list[str]:
    """The names in `type`. A list of several types with `enum` or `const` is refused: the
    value set would apply to every listed type, and a `null` member would be lost."""
    names = schema["type"] if isinstance(schema["type"], list) else [schema["type"]]
    if len(names) > 1 and ("enum" in schema or "const" in schema):
        raise SchemaError(f"{path}: a type list {names} with enum or const is not supported; use oneOf")
    return names


def _key(name: str) -> str:
    return name if re.fullmatch(r"[A-Za-z_$][A-Za-z0-9_$]*", name) else json.dumps(name)


class TypeScript:
    def __init__(self, defs: dict[str, Any]) -> None:
        self.defs = defs

    def refs(self, schema: Any, path: str, out: set[str]) -> None:
        """Collect the definitions `schema` names."""
        if not isinstance(schema, dict):
            raise SchemaError(f"{path}: a schema must be an object")
        if "$ref" in schema:
            out.add(_ref_name(schema["$ref"], self.defs, path))
        for key, prop in schema.get("properties", {}).items():
            self.refs(prop, f"{path}.{key}", out)
        if "items" in schema:
            self.refs(schema["items"], f"{path}[]", out)
        for i, alt in enumerate(schema.get("oneOf", [])):
            self.refs(alt, f"{path}|{i}", out)
        for v in schema.get("x-variants", []):
            out.add(_ref_name(f"#/$defs/{v['definition']}", self.defs, path))

    def type_of(self, schema: dict[str, Any], path: str, indent: str) -> str:
        """The TypeScript type of an inline schema."""
        _check_keys(schema, path)
        if "$ref" in schema:
            if set(schema) - {"$ref", "description"}:
                raise SchemaError(f"{path}: $ref with sibling keywords")
            return _ref_name(schema["$ref"], self.defs, path)
        if "oneOf" in schema:
            if set(schema) - {"oneOf", "description"}:
                raise SchemaError(f"{path}: oneOf with sibling keywords")
            alts = [self.type_of(a, f"{path}|{i}", indent) for i, a in enumerate(schema["oneOf"])]
            return " | ".join(alts)
        if "type" not in schema:
            raise SchemaError(f"{path}: a schema without type, $ref or oneOf")
        names = _type_names(schema, path)
        parts = [self._one_type(schema, name, path, indent) for name in names]
        return " | ".join(parts)

    def _one_type(self, schema: dict[str, Any], name: str, path: str, indent: str) -> str:
        if name in TS_TYPES:
            if "const" in schema:
                return _literal(schema["const"], path)
            if "enum" in schema:
                return " | ".join(_literal(v, path) for v in schema["enum"])
            return TS_TYPES[name]
        if name == "array":
            if "items" not in schema:
                raise SchemaError(f"{path}: an array without items")
            item = self.type_of(schema["items"], f"{path}[]", indent)
            return f"Array<{item}>" if " | " in item else f"{item}[]"
        if name == "object":
            return self._object_body(schema, path, indent)
        raise SchemaError(f"{path}: unsupported type {name!r}")

    def _object_body(self, schema: dict[str, Any], path: str, indent: str) -> str:
        props = schema.get("properties", {})
        open_ = _is_open(schema, path)
        if not props:
            return "{ [key: string]: unknown }" if open_ else "Record<string, never>"
        lines = ["{", *self._members(schema, path, indent + "  "), f"{indent}}}"]
        return "\n".join(lines)

    def _members(self, schema: dict[str, Any], path: str, indent: str) -> list[str]:
        props = schema.get("properties", {})
        required = schema.get("required", [])
        missing = set(required) - set(props)
        if missing:
            raise SchemaError(f"{path}: required keys without a property: {sorted(missing)}")
        out: list[str] = []
        for key, prop in props.items():
            out += _doc(prop.get("description"), indent)
            opt = "" if key in required else "?"
            out.append(f"{indent}{_key(key)}{opt}: {self.type_of(prop, f'{path}.{key}', indent)}")
        if _is_open(schema, path):
            out.append(f"{indent}[key: string]: unknown")
        return out

    def definition(self, name: str) -> list[str]:
        schema = self.defs[name]
        _check_keys(schema, name)
        doc = schema.get("description", "")
        if "x-variants" in schema:
            names = ", ".join(f"`{v['definition']}`" for v in schema["x-variants"])
            first = schema["x-variants"][0]["definition"]
            doc += (
                f"\n\nNamed variants: {names}. A key check does not narrow this type to a variant:"
                f" check the variant's discriminator key, then cast, for example `value as {first}`."
            )
        lines = _doc(doc, "")
        is_object = schema.get("type") == "object" and "oneOf" not in schema and "$ref" not in schema
        if is_object and schema.get("properties"):
            lines += [f"export interface {name} {{", *self._members(schema, name, "  "), "}"]
        else:
            lines.append(f"export type {name} = {self.type_of(schema, name, '')}")
        return lines


def _forms(schema: dict[str, Any], binding: str = BINDING) -> list[tuple[str, dict[str, Any]]]:
    return [(op, form) for op, row in schema["x-operations"].items() for form in row[binding]]


def _reachable(schema: dict[str, Any], binding: str) -> set[str]:
    """The definitions `binding` returns, and everything they name."""
    unknown = set(schema) - TOP_KEYS
    if unknown:
        raise SchemaError(f"top level: unsupported keys {sorted(unknown)}")
    defs: dict[str, Any] = schema["$defs"]
    ts = TypeScript(defs)
    wanted: set[str] = set()
    todo = [form["definition"] for _op, form in _forms(schema, binding)]
    while todo:
        name = todo.pop()
        if name in wanted:
            continue
        if name not in defs:
            raise SchemaError(f"x-operations names an unknown definition {name!r}")
        marked = defs[name].get("x-binding")
        if marked not in (None, binding):
            raise SchemaError(f"{name} is marked for {marked} but a {binding} call form reaches it")
        wanted.add(name)
        found: set[str] = set()
        ts.refs(defs[name], name, found)
        todo += sorted(found)
    return wanted


def _return_type(form: dict[str, Any]) -> str:
    t = form["definition"]
    if form["array"]:
        t = f"{t}[]"
    if form["nullable"]:
        t = f"{t} | null"
    return t


def typescript(schema: dict[str, Any]) -> str:
    wanted = _reachable(schema, BINDING)
    defs: dict[str, Any] = schema["$defs"]
    ts = TypeScript(defs)

    out = ["/* auto-generated by NAPI-RS */", "/* eslint-disable */", ""]
    out += [
        "// Result types of the stable operation families, generated from",
        "// docs/contract/data.schema.json by scripts/gen_result_types.py",
        f"// (`{REGENERATE}`). Do not edit by hand.",
        "",
    ]
    for name in defs:
        if name in wanted:
            out += ts.definition(name)
            out.append("")

    # Overloads for the call forms typed for one argument value.
    overloads: dict[str, list[str]] = {}
    for op, form in _forms(schema):
        if "argument" not in form:
            continue
        method = form["method"]
        if method not in NODE_REST_PARAMS:
            raise SchemaError(f"{op}: no parameter list known for argument-valued {method}")
        ((param, value),) = form["argument"].items()
        cls, _, name = method.rpartition(".")
        overloads.setdefault(cls, []).append(
            f"  {name}({param}: {_literal(value, op)}, {NODE_REST_PARAMS[method]}): {_return_type(form)}"
        )
    for cls, members in overloads.items():
        out += [
            "/**",
            f" * Overloads merged into the generated `{cls}` class: the argument values typed in",
            " * `x-operations`. Any other value resolves to the class's own signature.",
            " */",
            f"export interface {cls} {{",
            *members,
            "}",
            "",
        ]
    return "\n".join(out)


PY_SCALARS = {"string": "str", "integer": "int", "number": "float", "boolean": "bool", "null": "None"}


def _py_literal(value: Any, path: str) -> str:
    if isinstance(value, str) or (isinstance(value, int) and not isinstance(value, bool)):
        return json.dumps(value)
    raise SchemaError(f"{path}: unsupported literal {value!r}")


def _camel(key: str) -> str:
    return "".join(part[:1].upper() + part[1:] for part in re.split(r"[^A-Za-z0-9]+", key) if part)


def _py_doc(text: str, indent: str) -> list[str]:
    if '"""' in text:
        raise SchemaError(f'description contains \'"""\': {text[:60]!r}')
    text = text.replace("\\", "\\\\")
    wrapped = textwrap.wrap(text, width=96 - len(indent), break_long_words=False, break_on_hyphens=False)
    if len(wrapped) == 1:
        return [f'{indent}"""{wrapped[0]}"""']
    return [f'{indent}"""{wrapped[0]}', *[f"{indent}{line}" for line in wrapped[1:]], f'{indent}"""']


def _py_comment(text: str) -> list[str]:
    return [f"# {line}" for line in textwrap.wrap(text, width=94, break_long_words=False, break_on_hyphens=False)]


class Python:
    """Python source for the definitions: `TypedDict`s, aliases and their order."""

    def __init__(self, defs: dict[str, Any]) -> None:
        self.defs = defs
        #: Emitted blocks by name, and the names in dependency order.
        self.blocks: dict[str, list[str]] = {}
        self.order: list[str] = []
        #: The pydantic `extra` setting of each emitted `TypedDict`.
        self.extra: dict[str, str] = {}
        self._visiting: set[str] = set()

    def emit(self, name: str) -> None:
        """Emit definition `name` after every definition it names."""
        if name in self.blocks:
            return
        if name in self._visiting:
            raise SchemaError(f"{name}: a recursive definition is not supported")
        self._visiting.add(name)
        schema = self.defs[name]
        _check_keys(schema, name)
        doc = schema.get("description", "")
        if "x-variants" in schema:
            names = ", ".join(f"`{v['definition']}`" for v in schema["x-variants"])
            first = schema["x-variants"][0]["definition"]
            doc += (
                f" Named variants: {names}. A key check does not narrow this type to a variant:"
                f" check the variant's discriminator key, then cast, for example `cast({first}, value)`."
            )
            for v in schema["x-variants"]:
                self.emit(v["definition"])
        is_object = schema.get("type") == "object" and "oneOf" not in schema and "$ref" not in schema
        if is_object and (schema.get("properties") or not _is_open(schema, name)):
            block = self.typed_dict(name, schema, doc)
        else:
            block = [*_py_comment(doc), f"{name} = {self.type_of(schema, name, name)}"]
        self._visiting.discard(name)
        self.blocks[name] = block
        self.order.append(name)

    def typed_dict(self, name: str, schema: dict[str, Any], doc: str) -> list[str]:
        props = schema.get("properties", {})
        required = schema.get("required", [])
        missing = set(required) - set(props)
        if missing:
            raise SchemaError(f"{name}: required keys without a property: {sorted(missing)}")
        fields = []
        for key, prop in props.items():
            t = self.type_of(prop, f"{name}.{key}", name + _camel(key))
            fields.append((key, t if key in required else f"NotRequired[{t}]"))
        self.extra[name] = "allow" if _is_open(schema, name) else "forbid"
        functional = any(not key.isidentifier() or keyword.iskeyword(key) for key, _t in fields)
        if functional:
            lines = [*_py_comment(doc), f'{name} = TypedDict("{name}", {{']
            lines += [f"    {json.dumps(key)}: {t}," for key, t in fields]
            return [*lines, "})"]
        lines = [f"class {name}(TypedDict):", *_py_doc(doc, "    ")] if doc else [f"class {name}(TypedDict):"]
        lines += [f"    {key}: {t}" for key, t in fields]
        if not fields and not doc:
            lines.append("    pass")
        return lines

    def type_of(self, schema: dict[str, Any], path: str, inline_name: str) -> str:
        """The Python type of an inline schema; an inline closed object becomes `inline_name`."""
        _check_keys(schema, path)
        if "$ref" in schema:
            if set(schema) - {"$ref", "description"}:
                raise SchemaError(f"{path}: $ref with sibling keywords")
            ref = _ref_name(schema["$ref"], self.defs, path)
            self.emit(ref)
            return ref
        if "oneOf" in schema:
            if set(schema) - {"oneOf", "description"}:
                raise SchemaError(f"{path}: oneOf with sibling keywords")
            alts = []
            for i, alt in enumerate(schema["oneOf"]):
                keys = "".join(_camel(k) for k in alt.get("properties", {})) or str(i)
                alts.append(self.type_of(alt, f"{path}|{i}", inline_name + keys))
            return " | ".join(alts)
        if "type" not in schema:
            raise SchemaError(f"{path}: a schema without type, $ref or oneOf")
        names = _type_names(schema, path)
        return " | ".join(self._one_type(schema, n, path, inline_name) for n in names)

    def _one_type(self, schema: dict[str, Any], name: str, path: str, inline_name: str) -> str:
        if name in PY_SCALARS:
            if "const" in schema:
                return f"Literal[{_py_literal(schema['const'], path)}]"
            if "enum" in schema:
                return f"Literal[{', '.join(_py_literal(v, path) for v in schema['enum'])}]"
            return PY_SCALARS[name]
        if name == "array":
            if "items" not in schema:
                raise SchemaError(f"{path}: an array without items")
            return f"list[{self.type_of(schema['items'], f'{path}[]', inline_name)}]"
        if name == "object":
            if not schema.get("properties") and _is_open(schema, path):
                return "dict[str, Any]"
            if inline_name in self.defs or inline_name in self.blocks:
                raise SchemaError(f"{path}: inline object name {inline_name} is already taken")
            self.blocks[inline_name] = self.typed_dict(inline_name, schema, schema.get("description", ""))
            self.order.append(inline_name)
            return inline_name
        raise SchemaError(f"{path}: unsupported type {name!r}")


def python(schema: dict[str, Any]) -> str:
    wanted = _reachable(schema, "python")
    defs: dict[str, Any] = schema["$defs"]
    py = Python(defs)
    for name in defs:
        if name in wanted:
            py.emit(name)
    out = [
        '"""Result types of the stable operation families of the Python binding (issue #11).',
        "",
        "Generated from docs/contract/data.schema.json by scripts/gen_result_types.py",
        f"(`{PY_REGENERATE}`). Do not edit by hand.",
        "",
        "The binding returns plain dicts; these types describe them for a type checker. To validate",
        "a result, use `pydantic.TypeAdapter(NodeResult).validate_python(value)`: each `TypedDict`",
        "sets `__pydantic_config__` so keys the schema does not list are refused, except in the",
        "open maps and the `contract_code` error details.",
        "",
        "Author: James Dixson (dixson3). License: MIT.",
        '"""',
        "",
        "from typing import Any, Literal",
        "",
        "from typing_extensions import NotRequired, TypedDict",
        "",
        "__all__ = [",
        *[f'    "{name}",' for name in py.order],
        "]",
        "",
    ]
    for name in py.order:
        out += ["", *py.blocks[name], ""]
    out += ["", "# pydantic reads `__pydantic_config__` from each TypedDict, nested ones included."]
    for extra in ("forbid", "allow"):
        names = [n for n in py.order if py.extra.get(n) == extra]
        if names:
            out += ["for _shape in (", *[f"    {n}," for n in names], "):"]
            out.append(f'    setattr(_shape, "__pydantic_config__", {{"extra": "{extra}"}})')
    out.append("del _shape")
    return "\n".join(out) + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Generate binding result types from the data schema.")
    sub = parser.add_subparsers(dest="output", required=True)
    ts = sub.add_parser("typescript", help=f"the Node dtsHeaderFile ({TS_OUT.relative_to(ROOT)})")
    ts.add_argument("--out", type=Path, default=TS_OUT)
    ts.add_argument("--check", action="store_true", help="fail if the file differs from the generated text")
    py = sub.add_parser("python", help=f"the Python TypedDict module ({PY_OUT.relative_to(ROOT)})")
    py.add_argument("--out", type=Path, default=PY_OUT)
    py.add_argument("--check", action="store_true", help="fail if the file differs from the generated text")
    args = parser.parse_args(argv)
    try:
        schema = json.loads(SCHEMA.read_text())
        text = typescript(schema) if args.output == "typescript" else python(schema)
    except (OSError, json.JSONDecodeError) as e:
        print(f"gen_result_types: cannot read {SCHEMA}: {e}", file=sys.stderr)
        return 2
    except SchemaError as e:
        print(f"gen_result_types: {e}", file=sys.stderr)
        return 2
    if args.check:
        current = args.out.read_text() if args.out.exists() else None
        if current != text:
            if args.output == "typescript":
                hint = f"`{REGENERATE}`, then `npm --prefix crates/pim-node run build:debug`"
            else:
                hint = f"`{PY_REGENERATE}`"
            print(f"{args.out} is not current: run {hint}", file=sys.stderr)
            return 1
        return 0
    args.out.write_text(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
