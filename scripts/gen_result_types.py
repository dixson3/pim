#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.10"
# dependencies = []
# ///
"""Generate binding result types from docs/contract/data.schema.json (issue #11).

One input, one subcommand per output:

    uv run scripts/gen_result_types.py typescript           # write crates/pim-node/dts-header.d.ts
    uv run scripts/gen_result_types.py typescript --check   # fail if the committed file is stale

The TypeScript output is the napi `dtsHeaderFile` of crates/pim-node: `napi build` puts it at
the top of the generated index.d.ts, so it keeps the two default header lines. It declares
every definition the Node binding returns (reachable from a Node call form in `x-operations`;
a definition marked `x-binding` for another binding is left out) and, for each call form that
is typed for one argument value only (`builtin` with `id` `readiness`, `verb` with a verb
name), an overload merged into the generated class; every other argument value keeps the
class's own `any` signature.

The schema subset is `type`, `properties`, `required`, `additionalProperties`, `items`,
`enum`, `const`, `oneOf`, `$ref` and null as a type, plus `description`, `x-binding` and
`x-variants`. Any other construct is refused: the script exits with an error instead of
emitting `any`.

Author: James Dixson (dixson3). License: MIT.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
SCHEMA = ROOT / "docs" / "contract" / "data.schema.json"
TS_OUT = ROOT / "crates" / "pim-node" / "dts-header.d.ts"
REGENERATE = "uv run scripts/gen_result_types.py typescript"

TOP_KEYS = {"$schema", "$id", "title", "description", "x-operations", "x-untyped", "$defs"}
KEYWORDS = {"type", "properties", "required", "additionalProperties", "items", "enum", "const", "oneOf", "$ref"}
ANNOTATIONS = {"description", "x-binding", "x-variants"}
TS_TYPES = {"string": "string", "integer": "number", "number": "number", "boolean": "boolean", "null": "null"}

#: The parameters after the argument a call form is typed for, as the generated class
#: declares them (crates/pim-node/src/binding.rs `ts_args_type`). An argument-valued call
#: form on a method not listed here is refused.
NODE_REST_PARAMS = {
    "Pim.builtin": "args?: Record<string, string | boolean>",
    "Pim.verb": "args?: Record<string, unknown>",
}

#: The binding every generated output is for.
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
        names = schema["type"] if isinstance(schema["type"], list) else [schema["type"]]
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
            doc += f"\n\nNamed variants a caller can narrow to by their discriminator key: {names}."
        lines = _doc(doc, "")
        is_object = schema.get("type") == "object" and "oneOf" not in schema and "$ref" not in schema
        if is_object and schema.get("properties"):
            lines += [f"export interface {name} {{", *self._members(schema, name, "  "), "}"]
        else:
            lines.append(f"export type {name} = {self.type_of(schema, name, '')}")
        return lines


def _forms(schema: dict[str, Any]) -> list[tuple[str, dict[str, Any]]]:
    return [(op, form) for op, row in schema["x-operations"].items() for form in row[BINDING]]


def _return_type(form: dict[str, Any]) -> str:
    t = form["definition"]
    if form["array"]:
        t = f"{t}[]"
    if form["nullable"]:
        t = f"{t} | null"
    return t


def typescript(schema: dict[str, Any]) -> str:
    unknown = set(schema) - TOP_KEYS
    if unknown:
        raise SchemaError(f"top level: unsupported keys {sorted(unknown)}")
    defs: dict[str, Any] = schema["$defs"]
    ts = TypeScript(defs)

    # The definitions the Node binding returns, and everything they name.
    wanted: set[str] = set()
    todo = [form["definition"] for _op, form in _forms(schema)]
    while todo:
        name = todo.pop()
        if name in wanted:
            continue
        if name not in defs:
            raise SchemaError(f"x-operations names an unknown definition {name!r}")
        marked = defs[name].get("x-binding")
        if marked not in (None, BINDING):
            raise SchemaError(f"{name} is marked for {marked} but a {BINDING} call form reaches it")
        wanted.add(name)
        found: set[str] = set()
        ts.refs(defs[name], name, found)
        todo += sorted(found)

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


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Generate binding result types from the data schema.")
    sub = parser.add_subparsers(dest="output", required=True)
    ts = sub.add_parser("typescript", help=f"the Node dtsHeaderFile ({TS_OUT.relative_to(ROOT)})")
    ts.add_argument("--out", type=Path, default=TS_OUT)
    ts.add_argument("--check", action="store_true", help="fail if the file differs from the generated text")
    args = parser.parse_args(argv)
    try:
        schema = json.loads(SCHEMA.read_text())
        text = typescript(schema)
    except (OSError, json.JSONDecodeError) as e:
        print(f"gen_result_types: cannot read {SCHEMA}: {e}", file=sys.stderr)
        return 2
    except SchemaError as e:
        print(f"gen_result_types: {e}", file=sys.stderr)
        return 2
    if args.check:
        current = args.out.read_text() if args.out.exists() else None
        if current != text:
            print(f"{args.out} is not current: run `{REGENERATE}`, then "
                  "`npm --prefix crates/pim-node run build:debug`", file=sys.stderr)
            return 1
        return 0
    args.out.write_text(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
