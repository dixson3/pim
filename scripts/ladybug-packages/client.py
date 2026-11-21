"""Installed-package client driver for scripts/check-ladybug-packages.sh
(plan `ladybugdb-option-b`, step `bindings-packages`). Run with an isolated
virtualenv's interpreter (`python -I`), so `import pim` resolves only the
installed wheel. Reads one JSON spec (argv[1]):
  {store, ns?, opts?, low?: {path, replica}, ops: [...]}
and prints one JSON line per op: {"ok":true,"data":...,"command"?} or
{"ok":false,"error":{"code","message","details"?,"exitCode"?}}. `command` is
the durable receipt (`Pim.last_command()`) of a committed command on a
journal-authority store; `details`/`exitCode` are `PimError.details` /
`exit_code` (typed command outcomes keep their structure).
"""

from __future__ import annotations

import json
import sys
import time

import pim

spec = json.loads(sys.argv[1])


def out(v: object) -> None:
    sys.stdout.write(json.dumps(v, default=lambda o: o.model_dump(mode="json")) + "\n")
    sys.stdout.flush()


def attempt(f) -> bool:
    try:
        line = {"ok": True, "data": f()}
        p = handle.get("pim")
        if p is not None and hasattr(p, "last_command"):
            c = p.last_command()
            if c is not None:
                line["command"] = c
        out(line)
        return True
    except pim.PimError as e:
        err = {"code": e.code, "message": str(e)}
        if getattr(e, "details", None) is not None:
            err["details"] = e.details
        if getattr(e, "exit_code", None) is not None:
            err["exitCode"] = e.exit_code
        out({"ok": False, "error": err})
    except Exception as e:  # noqa: BLE001 - reported, not swallowed
        msg = str(e)
        code = msg[1 : msg.index("]")] if msg.startswith("[") and "]" in msg else type(e).__name__
        out({"ok": False, "error": {"code": code, "message": msg}})
    return False


handle = {}


def _open():
    if "low" in spec:
        handle["low"] = pim.Store(spec["low"]["path"], spec["low"].get("replica"), spec.get("ns"))
        return {"backend": handle["low"].backend}
    if "store" in spec:
        o = spec.get("opts") or {}
        handle["pim"] = pim.Pim(spec["store"], spec.get("ns"), **o)
        return {"store": handle["pim"].store_uri}
    return {}


opened = attempt(_open)

for op in spec.get("ops", []):
    kind = op["op"]
    if not opened and kind != "identity":
        out({"ok": False, "error": {"code": "not_opened", "message": "open failed"}})
        continue
    p = handle.get("pim")
    low = handle.get("low")
    if kind == "identity":
        attempt(pim.native_identity)
    elif kind == "init":
        attempt(lambda: p.init(op["dir"], op["app"], **(op.get("args") or {})))
    elif kind == "verb":
        attempt(lambda: p.verb(op["name"], op.get("args")))
    elif kind == "run":
        attempt(lambda: p.run(op["command"], op.get("args"), op.get("by")))
    elif kind == "loop_create":

        def loop():
            ids = []
            for i in range(op["n"]):
                ids.append(p.run("create", {"title": f"{op['prefix']}-{i}"})["node"]["id"])
            return {"ids": ids}

        attempt(loop)
    elif kind == "low_create":
        attempt(lambda: low.create(op["kind"], op.get("props")))
    elif kind == "low_get":
        attempt(lambda: low.get(op["id"]))
    elif kind == "low_apply":
        attempt(lambda: low.apply(op["mutations"]).model_dump(mode="json"))
    elif kind == "sleep_ms":
        attempt(lambda: time.sleep(op["ms"] / 1000))
    else:
        out({"ok": False, "error": {"code": "bad_op", "message": kind}})
