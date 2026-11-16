#!/usr/bin/env bash
# PIM EDN document binding parity (plan edn-native-pim P7a), the sibling of
# scripts/binding-parity.sh: the same document sequence through
#   * the CLI      `pim --json --replica r-parity doc ...` with PIM_ACTOR=parity
#   * Node         `doc(op, args, {actor, replica})` from pim.node
#   * Python       `pim.doc(op, args, actor=, replica=)` from the wheel
# each in its own temp dir, then masks run-specific values and diffs the
# `data` (or `error`) streams. Exit 0 iff all three are identical.
#
# Inputs are built first, as in binding-parity.sh: `cargo build -p pim-cli`,
# `npm ci && npm run build` in crates/pim-node, and
# `uv run crates/pim-py/scripts/build_native.py`.
#
# Sequence (F-01 = crates/pim-document/tests/fixtures/valid/issue-plan.edn):
#   instantiate F-01 (--instance-id inst-1), ready, claim research,
#   claim research --by other (conflict), close research, ready,
#   update with F-01 unchanged (no-op), export, freeze into f.db,
#   --frozen ready f.db, restore into r.db twice (restored, then
#   already_restored), restore with relative paths (CLI run inside its dir;
#   bindings with `cwd` = that dir: paths come back relative, as written),
#   app-compile S-01 (crates/pim-document/tests/appdef).
# Format sequence (C8.6 canonical definition export): format F-01 (stdout
#   text), format F-01 --out c.edn (new file), the same --out again
#   (destination_not_empty), format the instance i.edn and S-01
#   (role_mismatch), --out x.txt (unsupported_extension), and an option
#   `format` does not take (`--definition`: invalid_args).
# Process sequence (P6; F-04 = .../valid/research-process.edn under the
# shipped `process` app), on its own instance p.edn:
#   instantiate F-04 (--instance-id inst-p), ready (refused: dependency
#   readiness is not enabled by the process app), run-start research,
#   run-ready, retrieve: claim / fail (retry) / claim / complete, assess
#   and synthesize: claim / complete, critique: claim / complete with
#   outputs.route = accept, a second complete of critique (conflict),
#   run-show, freeze into pf.db, then with --frozen: run-ready, sufficient
#   claim / complete (selects accept), package claim / complete with a
#   result, run-show (completed, refine skipped).
#   CLI passes outputs/result as JSON text, Node as JSON values, Python
#   through the `doc_run_complete` wrapper (mappings).
# Guards: every step except claim.conflict, p.ready.refused,
# p.critique.again and the format.* refusals must succeed (`data`) on every side, and every side must
# emit the same number of steps; otherwise FAIL, so a sequence failing
# identically everywhere cannot pass.
#
# Masking rules (`normalize` below), nothing else:
#   1. keys ending in `_at` -> "<ts>"; inside strings (the exported EDN
#      text), `"at" <digits>` -> `"at" <ts>`;
#   2. the side's temp dir (and its realpath) inside any string -> "<tmp>";
#   3. every 64-hex substring is replaced, everywhere it occurs, by `<h:N>`
#      (N = order of first appearance in the side's stream, keys sorted);
#      a 12-hex word that prefixes one of them gets the same `<h:N>`.
#      Ids are deterministic under the pinned replica, but frontiers and
#      digests hash the event timestamps; cross-references must still line
#      up.
#   4. the step `format.bad-option` only: `error.message` -> "<clap>". It is
#      a clap-level refusal; the CLI prints clap's text with its usage
#      lines, the bindings the facade's one-line form (documented in
#      crates/pim-node/src/facade/doc.rs). Its code and details still
#      compare, and before masking each side's raw message must name the
#      rejected argument (`definition`), else FAIL.
# Errors compare in full: {code, message, details} (document_code, rule,
# diagnostics), since the bindings carry the CLI envelope's details.
#
# MIT, James Dixson.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

say() { echo "doc-parity: $*" >&2; }
fail() { echo "doc-parity: FAIL $*" >&2; exit 1; }

command -v jq >/dev/null 2>&1 || fail "jq is required"
command -v node >/dev/null 2>&1 || fail "node is required"
command -v uv >/dev/null 2>&1 || fail "uv is required"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

F01="$root/crates/pim-document/tests/fixtures/valid/issue-plan.edn"
S01="$root/crates/pim-document/tests/appdef/issue.app.edn"
F04="$root/crates/pim-document/tests/fixtures/valid/research-process.edn"
[ -f "$F01" ] && [ -f "$S01" ] && [ -f "$F04" ] || fail "fixtures missing"

# ---- build inputs -----------------------------------------------------------
quietly() {
  local label="$1"
  shift
  say "building $label"
  "$@" >"$tmp/build.log" 2>&1 || { cat "$tmp/build.log" >&2; fail "building $label"; }
}
quietly pim-cli cargo build -p pim-cli
pim="${CARGO_TARGET_DIR:-$root/target}/debug/pim"
quietly "pim-node (npm ci)" npm --prefix crates/pim-node ci
quietly pim-node npm --prefix crates/pim-node run build
addon="$root/crates/pim-node/pim.node"
[ -f "$addon" ] || fail "no $addon after the pim-node build"
quietly pim-py env -u VIRTUAL_ENV uv run -q crates/pim-py/scripts/build_native.py
site="$(tail -1 "$tmp/build.log")"
[ -d "$site/pim" ] || fail "build_native.py printed no wheel dir ($site)"

pyrun() {
  env -u VIRTUAL_ENV PYTHONPATH="$site" \
    uv run -q --no-project --with 'pydantic>=2,<3' python "$@"
}

for side in cli node py; do mkdir -p "$tmp/$side"; done

# ---- CLI --------------------------------------------------------------------
cli_side() {
  local d="$tmp/cli" out="$tmp/cli.jsonl" j
  : >"$out"
  emit() {
    local step="$1"
    shift
    j="$(cd "$d" && env -u PIM_STORE -u PIM_NAMESPACE PIM_ACTOR=parity \
      "$pim" --json --replica r-parity doc "$@" || true)"
    printf '%s' "$j" | jq -e 'type == "object" and has("ok")' >/dev/null ||
      fail "cli step $step: not an envelope: $j"
    printf '%s' "$j" | jq -c --arg step "$step" \
      'if .ok then {step: $step, data: .data}
       else {step: $step, error: .error} end' >>"$out"
  }
  emit instantiate instantiate "$F01" "$d/i.edn" --instance-id inst-1
  emit ready ready "$d/i.edn"
  emit claim claim "$d/i.edn" research
  emit claim.conflict claim "$d/i.edn" research --by other
  emit close close "$d/i.edn" research --reason done
  emit ready.after ready "$d/i.edn"
  emit update.noop update "$d/i.edn" "$F01"
  emit export export "$d/i.edn"
  emit freeze freeze "$d/i.edn" "$d/f.db"
  emit frozen.ready --frozen ready "$d/f.db"
  emit restore restore "$d/i.edn" "$d/r.db"
  emit restore.again restore "$d/i.edn" "$d/r.db"
  emit restore.relative restore i.edn r2.db
  emit app-compile app-compile "$S01"

  # Format sequence (C8.6).
  emit format format "$F01"
  emit format.out format "$F01" --out "$d/c.edn"
  emit format.exists format "$F01" --out "$d/c.edn"
  emit format.instance format "$d/i.edn"
  emit format.app-definition format "$S01"
  emit format.bad-ext format "$F01" --out "$d/x.txt"
  emit format.bad-option format "$F01" --definition

  # Process sequence (P6).
  local p="$d/p.edn" pf="$d/pf.db" run
  emit p.instantiate instantiate "$F04" "$p" --instance-id inst-p
  emit p.ready.refused ready "$p"
  emit p.run-start run-start "$p" research
  run="$(jq -r 'select(.step == "p.run-start") | .data.result.run' "$out")"
  emit p.run-ready run-ready "$p" "$run"
  emit p.retrieve.claim run-claim "$p" "$run:research/retrieve"
  emit p.retrieve.fail run-fail "$p" "$run:research/retrieve" --reason "checks failed"
  emit p.retrieve.claim2 run-claim "$p" "$run:research/retrieve"
  emit p.retrieve.complete run-complete "$p" "$run:research/retrieve" --outputs '{"sources":3}'
  for el in assess synthesize; do
    emit "p.$el.claim" run-claim "$p" "$run:research/$el"
    emit "p.$el.complete" run-complete "$p" "$run:research/$el"
  done
  emit p.critique.claim run-claim "$p" "$run:research/critique"
  emit p.critique.complete run-complete "$p" "$run:research/critique" --outputs '{"route":"accept"}'
  emit p.critique.again run-complete "$p" "$run:research/critique"
  emit p.run-show run-show "$p" "$run"
  emit p.freeze freeze "$p" "$pf"
  emit p.frozen.run-ready --frozen run-ready "$pf" "$run"
  emit p.sufficient.claim --frozen run-claim "$pf" "$run:research/sufficient"
  emit p.sufficient.complete --frozen run-complete "$pf" "$run:research/sufficient"
  emit p.package.claim --frozen run-claim "$pf" "$run:research/package"
  emit p.package.complete --frozen run-complete "$pf" "$run:research/package" --result '{"status":"succeeded"}'
  emit p.frozen.run-show --frozen run-show "$pf" "$run"
}

# ---- Node -------------------------------------------------------------------
read -r -d '' NODE_JS <<'EOF' || true
const fs = require('fs');
const path = require('path');
const { doc } = require(process.env.PARITY_ADDON);
const d = process.env.PARITY_BASE;
const F01 = process.env.PARITY_F01;
const S01 = process.env.PARITY_S01;
const opts = { actor: 'parity', replica: 'r-parity', cwd: d };
const out = [];
const emit = (step, op, args) => {
  try {
    out.push({ step, data: doc(op, args, opts) });
  } catch (e) {
    const m = /^\[([a-z_]+)\] ([\s\S]*)$/.exec(e.message);
    if (!m || e.code !== m[1] || typeof e.details !== 'object') throw e;
    out.push({ step, error: { code: e.code, message: m[2], details: e.details } });
  }
};
const i = path.join(d, 'i.edn');
emit('instantiate', 'instantiate', { definition: F01, out: i, 'instance-id': 'inst-1' });
emit('ready', 'ready', { file: i });
emit('claim', 'claim', { file: i, alias: 'research' });
emit('claim.conflict', 'claim', { file: i, alias: 'research', by: 'other' });
emit('close', 'close', { file: i, alias: 'research', reason: 'done' });
emit('ready.after', 'ready', { file: i });
emit('update.noop', 'update', { file: i, definition: F01 });
emit('export', 'export', { file: i });
emit('freeze', 'freeze', { file: i, db: path.join(d, 'f.db') });
emit('frozen.ready', 'ready', { file: path.join(d, 'f.db'), frozen: true });
emit('restore', 'restore', { file: i, db: path.join(d, 'r.db') });
emit('restore.again', 'restore', { file: i, db: path.join(d, 'r.db') });
emit('restore.relative', 'restore', { file: 'i.edn', db: 'r2.db' });
emit('app-compile', 'app-compile', { file: S01 });

// Format sequence (C8.6).
emit('format', 'format', { file: F01 });
emit('format.out', 'format', { file: F01, out: path.join(d, 'c.edn') });
emit('format.exists', 'format', { file: F01, out: path.join(d, 'c.edn') });
emit('format.instance', 'format', { file: i });
emit('format.app-definition', 'format', { file: S01 });
emit('format.bad-ext', 'format', { file: F01, out: path.join(d, 'x.txt') });
emit('format.bad-option', 'format', { file: F01, definition: true });

// Process sequence (P6): outputs / result as JSON values.
const p = path.join(d, 'p.edn');
const pf = path.join(d, 'pf.db');
emit('p.instantiate', 'instantiate', { definition: process.env.PARITY_F04, out: p, 'instance-id': 'inst-p' });
emit('p.ready.refused', 'ready', { file: p });
emit('p.run-start', 'run-start', { file: p, process: 'research' });
const run = out[out.length - 1].data.result.run;
const occ = (el) => `${run}:research/${el}`;
emit('p.run-ready', 'run-ready', { file: p, run });
emit('p.retrieve.claim', 'run-claim', { file: p, occurrence: occ('retrieve') });
emit('p.retrieve.fail', 'run-fail', { file: p, occurrence: occ('retrieve'), reason: 'checks failed' });
emit('p.retrieve.claim2', 'run-claim', { file: p, occurrence: occ('retrieve') });
emit('p.retrieve.complete', 'run-complete', { file: p, occurrence: occ('retrieve'), outputs: { sources: 3 } });
for (const el of ['assess', 'synthesize']) {
  emit(`p.${el}.claim`, 'run-claim', { file: p, occurrence: occ(el) });
  emit(`p.${el}.complete`, 'run-complete', { file: p, occurrence: occ(el) });
}
emit('p.critique.claim', 'run-claim', { file: p, occurrence: occ('critique') });
emit('p.critique.complete', 'run-complete', { file: p, occurrence: occ('critique'), outputs: { route: 'accept' } });
emit('p.critique.again', 'run-complete', { file: p, occurrence: occ('critique') });
emit('p.run-show', 'run-show', { file: p, run });
emit('p.freeze', 'freeze', { file: p, db: pf });
emit('p.frozen.run-ready', 'run-ready', { file: pf, run, frozen: true });
emit('p.sufficient.claim', 'run-claim', { file: pf, occurrence: occ('sufficient'), frozen: true });
emit('p.sufficient.complete', 'run-complete', { file: pf, occurrence: occ('sufficient'), frozen: true });
emit('p.package.claim', 'run-claim', { file: pf, occurrence: occ('package'), frozen: true });
emit('p.package.complete', 'run-complete', { file: pf, occurrence: occ('package'), result: { status: 'succeeded' }, frozen: true });
emit('p.frozen.run-show', 'run-show', { file: pf, run, frozen: true });
fs.writeFileSync(process.env.PARITY_OUT, out.map((l) => JSON.stringify(l)).join('\n') + '\n');
EOF

node_side() {
  PARITY_ADDON="$addon" PARITY_BASE="$tmp/node" PARITY_OUT="$tmp/node.jsonl" \
    PARITY_F01="$F01" PARITY_S01="$S01" PARITY_F04="$F04" node -e "$NODE_JS"
}

# ---- Python -----------------------------------------------------------------
read -r -d '' PY_SRC <<'EOF' || true
import json, os, pathlib
import pim

d = pathlib.Path(os.environ["PARITY_BASE"])
F01, S01 = os.environ["PARITY_F01"], os.environ["PARITY_S01"]
out = []

def emit(step, op, args):
    try:
        data = pim.doc(op, args, actor="parity", replica="r-parity", cwd=d)
    except pim.PimError as e:
        out.append({"step": step, "error": {"code": e.code, "message": e.message, "details": e.details}})
        return
    out.append({"step": step, "data": data})

i = str(d / "i.edn")
emit("instantiate", "instantiate", {"definition": F01, "out": i, "instance-id": "inst-1"})
emit("ready", "ready", {"file": i})
emit("claim", "claim", {"file": i, "alias": "research"})
emit("claim.conflict", "claim", {"file": i, "alias": "research", "by": "other"})
emit("close", "close", {"file": i, "alias": "research", "reason": "done"})
emit("ready.after", "ready", {"file": i})
emit("update.noop", "update", {"file": i, "definition": F01})
emit("export", "export", {"file": i})
emit("freeze", "freeze", {"file": i, "db": str(d / "f.db")})
emit("frozen.ready", "ready", {"file": str(d / "f.db"), "frozen": True})
emit("restore", "restore", {"file": i, "db": str(d / "r.db")})
emit("restore.again", "restore", {"file": i, "db": str(d / "r.db")})
emit("restore.relative", "restore", {"file": "i.edn", "db": "r2.db"})
emit("app-compile", "app-compile", {"file": S01})

# Format sequence (C8.6), through the doc_format wrapper.
def fmt(step, *args, **kw):
    try:
        data = pim.doc_format(*args, actor="parity", replica="r-parity", cwd=d, **kw)
    except pim.PimError as e:
        out.append({"step": step, "error": {"code": e.code, "message": e.message, "details": e.details}})
        return
    out.append({"step": step, "data": data})

fmt("format", F01)
fmt("format.out", F01, out=str(d / "c.edn"))
fmt("format.exists", F01, out=str(d / "c.edn"))
fmt("format.instance", i)
fmt("format.app-definition", S01)
fmt("format.bad-ext", F01, out=str(d / "x.txt"))
fmt("format.bad-option", F01, definition=True)

# Process sequence (P6): the doc_run_* wrappers (mappings for outputs/result).
def wrap(step, fn, *args, **kw):
    try:
        data = fn(*args, actor="parity", replica="r-parity", cwd=d, **kw)
    except pim.PimError as e:
        out.append({"step": step, "error": {"code": e.code, "message": e.message, "details": e.details}})
        return
    out.append({"step": step, "data": data})

p, pf = str(d / "p.edn"), str(d / "pf.db")
emit("p.instantiate", "instantiate", {"definition": os.environ["PARITY_F04"], "out": p, "instance-id": "inst-p"})
emit("p.ready.refused", "ready", {"file": p})
wrap("p.run-start", pim.doc_run_start, p, "research")
run = out[-1]["data"]["result"]["run"]
occ = lambda el: f"{run}:research/{el}"
wrap("p.run-ready", pim.doc_run_ready, p, run)
wrap("p.retrieve.claim", pim.doc_run_claim, p, occ("retrieve"))
wrap("p.retrieve.fail", pim.doc_run_fail, p, occ("retrieve"), reason="checks failed")
wrap("p.retrieve.claim2", pim.doc_run_claim, p, occ("retrieve"))
wrap("p.retrieve.complete", pim.doc_run_complete, p, occ("retrieve"), outputs={"sources": 3})
for el in ["assess", "synthesize"]:
    wrap(f"p.{el}.claim", pim.doc_run_claim, p, occ(el))
    wrap(f"p.{el}.complete", pim.doc_run_complete, p, occ(el))
wrap("p.critique.claim", pim.doc_run_claim, p, occ("critique"))
wrap("p.critique.complete", pim.doc_run_complete, p, occ("critique"), outputs={"route": "accept"})
wrap("p.critique.again", pim.doc_run_complete, p, occ("critique"))
wrap("p.run-show", pim.doc_run_show, p, run)
emit("p.freeze", "freeze", {"file": p, "db": pf})
wrap("p.frozen.run-ready", pim.doc_run_ready, pf, run, frozen=True)
wrap("p.sufficient.claim", pim.doc_run_claim, pf, occ("sufficient"), frozen=True)
wrap("p.sufficient.complete", pim.doc_run_complete, pf, occ("sufficient"), frozen=True)
wrap("p.package.claim", pim.doc_run_claim, pf, occ("package"), frozen=True)
wrap("p.package.complete", pim.doc_run_complete, pf, occ("package"), result={"status": "succeeded"}, frozen=True)
wrap("p.frozen.run-show", pim.doc_run_show, pf, run, frozen=True)
pathlib.Path(os.environ["PARITY_OUT"]).write_text("".join(json.dumps(l) + "\n" for l in out))
EOF

py_side() {
  PARITY_BASE="$tmp/py" PARITY_OUT="$tmp/py.jsonl" PARITY_F01="$F01" PARITY_S01="$S01" \
    PARITY_F04="$F04" pyrun -c "$PY_SRC"
}

# ---- normalizer (the masking rules in the header) ---------------------------
read -r -d '' NORM_PY <<'EOF' || true
import json, os, re, sys

src, dst, tmpdir = sys.argv[1], sys.argv[2], sys.argv[3]
temps = sorted({tmpdir, os.path.realpath(tmpdir)}, key=len, reverse=True)
HEX64 = re.compile(r"[0-9a-f]{64}")
HEX12 = re.compile(r"\b[0-9a-f]{12}\b")
AT = re.compile(r'"at" \d+')
hexes = {}

def mask(v, key=None):
    if key is not None and key.endswith("_at"):
        return "<ts>"
    if isinstance(v, dict):
        return {k: mask(x, k) for k, x in v.items()}
    if isinstance(v, list):
        return [mask(x) for x in v]
    if isinstance(v, str):
        for t in temps:
            v = v.replace(t, "<tmp>")
        v = AT.sub('"at" <ts>', v)
        v = HEX64.sub(lambda m: hexes.setdefault(m.group(0), f"<h:{len(hexes) + 1}>"), v)
    return v

def short(v):
    if isinstance(v, dict):
        return {k: short(x) for k, x in v.items()}
    if isinstance(v, list):
        return [short(x) for x in v]
    if isinstance(v, str):
        def sub(m):
            for full, tag in hexes.items():
                if full.startswith(m.group(0)):
                    return tag
            return m.group(0)
        return HEX12.sub(sub, v)
    return v

lines = [json.loads(l) for l in open(src) if l.strip()]
for l in lines:
    if l.get("step") == "format.bad-option" and "error" in l:
        if "'definition'" not in l["error"]["message"] and "'--definition'" not in l["error"]["message"]:
            sys.exit(f"format.bad-option: the message does not name the rejected argument: {l['error']['message']!r}")
        l["error"]["message"] = "<clap>"
# First appearance in sorted-key order, so key order across sides is moot.
masked = [mask(json.loads(json.dumps(l, sort_keys=True))) for l in lines]
with open(dst, "w") as f:
    for l in masked:
        f.write(json.dumps(short(l), sort_keys=True) + "\n")
EOF

normalize() { # SIDE
  pyrun -c "$NORM_PY" "$tmp/$1.jsonl" "$tmp/$1.norm" "$tmp/$1" || fail "$1: normalizing failed (see above)"
}

# ---- run and diff -----------------------------------------------------------
say "running the sequence: cli"
cli_side
say "running the sequence: node"
node_side
say "running the sequence: python"
py_side

for side in cli node py; do normalize "$side"; done

steps="$(wc -l <"$tmp/cli.norm" | tr -d ' ')"
for side in node py; do
  n="$(wc -l <"$tmp/$side.norm" | tr -d ' ')"
  [ "$n" = "$steps" ] || fail "$side emitted $n steps, cli $steps"
done

# Every side must exercise what the sequence claims: all steps succeed
# except claim.conflict, which must be the conflict.
for side in cli node py; do
  bad="$(jq -r 'select((.step == "claim.conflict" or .step == "p.ready.refused" or .step == "p.critique.again" or .step == "format.exists" or .step == "format.instance" or .step == "format.app-definition" or .step == "format.bad-ext" or .step == "format.bad-option") != has("error")) | .step' "$tmp/$side.jsonl")"
  [ -z "$bad" ] || fail "$side: unexpected outcome at step(s): $(echo $bad)"
  jq -e -s '
    (map(select(.step == "claim.conflict"))[0].error.details.document_code == "conflict") and
    (map(select(.step == "update.noop"))[0].data.written == false) and
    (map(select(.step == "restore"))[0].data.status == "restored") and
    (map(select(.step == "restore.again"))[0].data.status == "already_restored") and
    (map(select(.step == "restore.relative"))[0].data.file == "i.edn") and
    (map(select(.step == "restore.relative"))[0].data.store == "r2.db") and
    (map(select(.step == "p.ready.refused"))[0].error.code == "invalid_args") and
    (map(select(.step == "format"))[0].data.text | startswith("(pim {:format :pim/document :version 1 :role :definition")) and
    (map(select(.step == "format.out"))[0].data.role == "definition") and
    (map(select(.step == "format.exists"))[0].error.details.document_code == "destination_not_empty") and
    (map(select(.step == "format.instance"))[0].error.details.document_code == "role_mismatch") and
    (map(select(.step == "format.app-definition"))[0].error.details.document_code == "role_mismatch") and
    (map(select(.step == "format.bad-ext"))[0].error.details.document_code == "unsupported_extension") and
    (map(select(.step == "format.bad-option"))[0].error.code == "invalid_args") and
    (map(select(.step == "p.critique.again"))[0].error.details.document_code == "conflict") and
    (map(select(.step == "p.retrieve.fail"))[0].data.result.status == "pending") and
    (map(select(.step == "p.retrieve.claim2"))[0].data.result.n == 2) and
    ([map(select(.step == "p.frozen.run-ready"))[0].data.actionable[].element] == ["research/sufficient"]) and
    (map(select(.step == "p.sufficient.complete"))[0].data.result.selection == "accept") and
    (map(select(.step == "p.frozen.run-show"))[0].data.status == "completed") and
    ([map(select(.step == "p.frozen.run-show"))[0].data.occurrences[] | select(.element == "research/refine") | .status] == ["skipped"])
  ' "$tmp/$side.jsonl" >/dev/null || fail "$side: the sequence did not produce the expected outcomes"
done

rc=0
diff -u --label cli "$tmp/cli.norm" --label node "$tmp/node.norm" || rc=1
diff -u --label cli "$tmp/cli.norm" --label python "$tmp/py.norm" || rc=1

if [ -n "${PARITY_VERBOSE:-}" ]; then cat "$tmp/cli.norm" >&2; fi
if [ "$rc" -ne 0 ]; then
  echo "doc-parity: FAIL the CLI / Node / Python streams differ (diff above)" >&2
  exit 1
fi
echo "doc-parity: PASS ($steps steps identical across CLI, Node and Python)"
