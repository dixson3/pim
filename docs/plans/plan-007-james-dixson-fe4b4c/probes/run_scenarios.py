#!/usr/bin/env -S uv run --no-project --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Execute capture/scenarios.json against real bd in confined disposable stores (plan-007 Issue 2.2).

Each scenario runs in its own fresh `capture.Sandbox` (embedded store), REPEATS times. Every bd
call is retained raw (argv, exit, stdout, stderr) under evidence/baseline/raw/<scenario>/run-<n>.json
together with before/after graph state (`bd export`). Checks compare observations to the
consumer expectation recorded in the scenario; a mismatch is a measured FINDING, never a harness
failure. A scenario whose sandbox cannot be established is recorded `not-run` with the reason.

Step templating: "{{step.path}}" substitutes a value from an earlier step's JSON stdout
(dotted path; integer segments index arrays), e.g. "{{a.id}}" or "{{pour.id_mapping.x}}".
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from capture import IsolationError, Sandbox  # noqa: E402

TEMPLATE = re.compile(r"\{\{([A-Za-z0-9_-]+)((?:\.[^.}\[]+|\[[^\]]+\])*)\}\}")
SEG = re.compile(r"\.([^.\[\]]+)|\[([^\]]+)\]")
ID_RX = re.compile(r"\bfx-(?:mol-|wisp-)?[a-z0-9]{2,}(?:\.[0-9]+)*\b")
HOST_SANDBOX_RX = re.compile(r"(?:/private)?(?:/var/folders/[^\"\s]*?|/tmp)/plan007-[a-z0-9-]+?-[a-z0-9_]{6,}")
REV_RX = re.compile(r'"revision": "-?\d+"')
TS_RX = re.compile(r"\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?Z?")


def dig(obj, path: str):
    segs = [a or b for a, b in SEG.findall(path)] if path.startswith((".", "[")) else [p for p in path.split(".") if p]
    for seg in segs:
        if isinstance(obj, list):
            try:
                obj = obj[int(seg)]
            except (ValueError, IndexError):
                return None
        elif isinstance(obj, dict):
            obj = obj.get(seg)
        else:
            return None
    return obj


def parse_json(text: str):
    text = text.strip()
    if not text:
        return None
    try:
        return json.loads(text)
    except json.JSONDecodeError:
        pass
    docs, dec, i = [], json.JSONDecoder(), 0  # concatenated documents
    while i < len(text):
        while i < len(text) and text[i] in " \r\n\t":
            i += 1
        if i >= len(text):
            break
        try:
            d, i = dec.raw_decode(text, i)
        except json.JSONDecodeError:
            return None
        docs.append(d)
    return {"__concatenated__": docs}


def subst(value, outputs):
    if isinstance(value, list):
        return [subst(v, outputs) for v in value]
    if not isinstance(value, str):
        return value

    def rep(m):
        v = dig(outputs.get(m.group(1)), m.group(2))
        if v is None:
            raise KeyError(f"template {m.group(0)} unresolved")
        return v if isinstance(v, str) else json.dumps(v)
    return TEMPLATE.sub(rep, value)


def normalize(text: str, sb, idmap: dict) -> str:
    """Documented normalization: sandbox path, generated ids (by first appearance), timestamps and
    the opaque per-write `revision` counter. Ordering is preserved (see order_insensitive)."""
    t = sb.normalize(text) if sb is not None else text
    t = REV_RX.sub('"revision": "<REV>"', t)
    t = ID_RX.sub(lambda m: idmap.setdefault(m.group(0), f"<ID{len(idmap) + 1}>"), t)
    return TS_RX.sub("<TS>", t)


OPS = {
    "eq": lambda a, b: a == b, "ne": lambda a, b: a != b,
    "in": lambda a, b: a in b, "contains": lambda a, b: b in a if a is not None else False,
    "not_contains": lambda a, b: b not in a if a is not None else True,
    "truthy": lambda a, b: bool(a), "falsy": lambda a, b: not a,
    "len_eq": lambda a, b: a is not None and len(a) == b, "type": lambda a, b: type(a).__name__ == b,
    "set_eq": lambda a, b: a is not None and set(a) == set(b),
}


def evaluate(check: dict, calls: dict, outputs: dict, state_after):
    kind = check["kind"]
    if kind == "exit":
        actual = calls[check["step"]]["exit"]
    elif kind == "stderr":
        actual = calls[check["step"]]["stderr"]
    elif kind == "stdout":
        actual = calls[check["step"]]["stdout"]
    elif kind == "json":
        actual = dig(outputs.get(check["step"]), check.get("path", ""))
    elif kind == "json_ids":  # list of ids at path (list of objects)
        lst = dig(outputs.get(check["step"]), check.get("path", ""))
        actual = sorted(x.get("id") for x in lst) if isinstance(lst, list) else None
    elif kind == "state":  # attribute of one exported row selected by title
        rows = [r for r in (state_after or []) if r.get("title") == check["title"]]
        actual = dig(rows[0], check.get("path", "")) if rows else "<absent>"
    elif kind == "state_count":
        actual = len(state_after or [])
    else:
        raise ValueError(kind)
    expected = subst(check.get("value"), outputs) if check.get("value") is not None else None
    if check["op"] in ("set_eq",) and isinstance(expected, list):
        expected = [subst(v, outputs) for v in expected]
    ok = OPS[check["op"]](actual, expected)
    return {"check": check, "actual": actual if not isinstance(actual, str) or len(actual) < 400 else actual[:400] + "…",
            "expected": expected, "matched": bool(ok)}


def run_once(sc: dict, base: Path | None):
    try:
        sb = Sandbox.create(base=base, name=sc["id"].lower())
    except IsolationError as e:
        return {"status": "not-run", "reason": f"isolation: {e}"}
    rec = {"status": "run", "calls": [], "checks": []}
    try:
        try:
            sb.init(prefix="fx")
        except IsolationError as e:
            return {"status": "not-run", "reason": f"isolation: {e}"}
        outputs, calls = {}, {}
        for f in sc.get("files", []):  # inert fixture files copied from the bundle into the store
            src = (Path(__file__).resolve().parent / f["fixture"]).resolve()
            dest = (sb.root / "work" / "fx" / f["dest"]).resolve()
            if not str(dest).startswith(str(sb.root)) or not str(src).startswith(str(Path(__file__).resolve().parent.parent)):
                raise IsolationError("fixture path escapes sandbox or bundle")
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(src.read_bytes())
        for st in sc.get("setup", []):
            args = subst(st["args"], outputs)
            c = sb.run(args, label=f"setup:{st['name']}", stdin=st.get("stdin"))
            calls[st["name"]] = {"exit": c.exit, "stdout": c.stdout, "stderr": c.stderr}
            outputs[st["name"]] = parse_json(c.stdout)
            rec["calls"].append({"phase": "setup", "name": st["name"], "argv": c.argv, "exit": c.exit,
                                 "stdout": c.stdout, "stderr": c.stderr})
            if c.exit != 0 and not st.get("may_fail"):
                rec.update(status="setup-failed", reason=f"setup step {st['name']} exit {c.exit}")
                return rec
        rec["state_before"] = sb.state(label="before")
        for st in sc["steps"]:
            args = subst(st["args"], outputs)
            stdin = subst(st.get("stdin"), outputs) if st.get("stdin") else None
            c = sb.run(args, label=st["name"], stdin=stdin, workdir=st.get("workdir", "fx"))
            calls[st["name"]] = {"exit": c.exit, "stdout": c.stdout, "stderr": c.stderr}
            outputs[st["name"]] = parse_json(c.stdout)
            rec["calls"].append({"phase": "step", "name": st["name"], "argv": c.argv, "exit": c.exit,
                                 "stdout": c.stdout, "stderr": c.stderr, "seconds": c.seconds})
        rec["state_after"] = sb.state(label="after")
        for chk in sc.get("checks", []):
            try:
                rec["checks"].append(evaluate(chk, calls, outputs, rec["state_after"]))
            except (KeyError, ValueError, TypeError) as e:
                rec["checks"].append({"check": chk, "matched": None, "error": str(e)})
        idmap: dict = {}
        rec["normalized"] = [{"name": x["name"], "argv": normalize(" ".join(x["argv"]), sb, idmap), "exit": x["exit"],
                              "stdout": normalize(x["stdout"], sb, idmap), "stderr": normalize(x["stderr"], sb, idmap)}
                             for x in rec["calls"]]
        rec["raw_sandbox_root"] = "<SANDBOX>"
        for chk in rec["checks"]:
            if isinstance(chk.get("actual"), str):
                chk["actual"] = sb.normalize(chk["actual"])
        for x in rec["calls"]:
            x["argv"] = [sb.normalize(a) for a in x["argv"]]
            x["stdout"], x["stderr"] = sb.normalize(x["stdout"]), sb.normalize(x["stderr"])
        return rec
    finally:
        sb.cleanup()


def order_insensitive(norm_calls: list[dict]) -> list:
    """Same transcript with JSON arrays sorted canonically: equality here but not in the exact
    form means repeats differ ONLY in ordering (e.g. rows keyed by random ids)."""
    def canon(v):
        if isinstance(v, list):
            return sorted((canon(x) for x in v), key=lambda x: json.dumps(x, sort_keys=True))
        if isinstance(v, dict):
            return {k: canon(x) for k, x in v.items()}
        return v
    out = []
    for c in norm_calls:
        j = parse_json(c["stdout"])
        out.append([c["name"], c["exit"], canon(j) if j is not None else c["stdout"], c["stderr"]])
    return out


def renormalize(rec: dict) -> list[dict]:
    idmap: dict = {}
    return [{"name": x["name"], "argv": normalize(" ".join(x["argv"]), None, idmap), "exit": x["exit"],
             "stdout": normalize(x["stdout"], None, idmap), "stderr": normalize(x["stderr"], None, idmap)}
            for x in rec.get("calls", [])]


def summarize(out: Path, scen: dict) -> list:
    summary = []
    for sc in scen["scenarios"]:
        d = out / "raw" / sc["id"]
        if sc.get("disposition") != "run":
            summary.append({"id": sc["id"], "statuses": ["not-run"], "reason": sc.get("not_run_reason")})
            continue
        runs = [json.loads(HOST_SANDBOX_RX.sub("<SANDBOX>", f.read_text())) for f in sorted(d.glob("run-*.json"))]
        for r, f in zip(runs, sorted(d.glob("run-*.json"))):
            r["normalized"] = renormalize(r)
            f.write_text(json.dumps(r, indent=1) + "\n")
        norms = [r["normalized"] for r in runs]
        summary.append({
            "id": sc["id"], "statuses": [r["status"] for r in runs],
            "checks": [[c.get("matched") for c in r.get("checks", [])] for r in runs],
            "checks_consistent_across_repeats": len({json.dumps([c.get("matched") for c in r.get("checks", [])]) for r in runs}) == 1,
            "normalized_stable_exact": len(runs) > 1 and all(n == norms[0] for n in norms),
            "normalized_stable_order_insensitive": len(runs) > 1 and all(order_insensitive(n) == order_insensitive(norms[0]) for n in norms),
        })
    (out / "run-summary.json").write_text(json.dumps(summary, indent=1) + "\n")
    return summary


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--scenarios", required=True)
    ap.add_argument("--out-dir", required=True)
    ap.add_argument("--repeats", type=int, default=2)
    ap.add_argument("--only", nargs="*")
    ap.add_argument("--summarize-only", action="store_true", help="recompute normalization/summary from retained raw runs")
    a = ap.parse_args()
    scen = json.loads(Path(a.scenarios).read_text())
    out = Path(a.out_dir)
    (out / "raw").mkdir(parents=True, exist_ok=True)
    if a.summarize_only:
        for x in summarize(out, scen):
            print(json.dumps(x))
        return 0
    summary = []
    for sc in scen["scenarios"]:
        if sc.get("disposition") != "run" or (a.only and sc["id"] not in a.only):
            continue
        runs = []
        for n in range(1, a.repeats + 1):
            r = run_once(sc, None)
            d = out / "raw" / sc["id"]
            d.mkdir(parents=True, exist_ok=True)
            (d / f"run-{n}.json").write_text(json.dumps(r, indent=1) + "\n")
            runs.append(r)
        stable = (len(runs) > 1 and all(r.get("normalized") == runs[0].get("normalized") for r in runs))
        checks = [[c.get("matched") for c in r.get("checks", [])] for r in runs]
        summary.append({"id": sc["id"], "statuses": [r["status"] for r in runs], "checks": checks,
                        "normalized_stable_across_repeats": stable})
        print(json.dumps(summary[-1]))
    summarize(out, scen)
    return 0


if __name__ == "__main__":
    sys.exit(main())
