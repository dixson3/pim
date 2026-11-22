#!/usr/bin/env bash
# Binding parity harness (plan-005 4.1): the same fixture sequence through
#   * the CLI      `pim --json ...`            with PIM_ACTOR=parity
#   * Node         `node -e` on pim.node       with {actor: "parity"}
#   * Python       `uv run python` on the wheel with actor="parity"
# each against its own explicit temp Ladybug store `ladybug:<dir>/.pim/store`
# Each store has an owner. Cross-client access to one shared owner is
# exercised by scripts/check-ladybug-packages.sh.
#
# Inputs are built first: `cargo build -p pim-cli`, `npm ci && npm run build`
# in crates/pim-node (-> crates/pim-node/pim.node), and
# `uv run crates/pim-py/scripts/build_native.py` (-> the unpacked wheel dir).
#
# Fixture (namespace `local`, bound by `init --app issue`):
#   init, create, claim, ready --explain, node show, close,
#   node create --kind gate (one human condition, approver `parity`),
#   create --needs <gate>, ready --explain (held by the gate),
#   gate (gate.show), resolve --condition parity (gate.resolve), ready --explain
# Negative (a second store, `init --app provenance`, which enables no gate
# builtin):
#   neg.run.gate          CLI `pim gate X`  / bindings run("gate", {gate: X})
#   neg.builtin.gate.show CLI `pim gate X`  / bindings builtin("gate.show", ...)
#
# Masking rules (scripts/binding-parity.sh `normalize`), nothing else:
#   1. every 64-hex string that is the value of an `id` key anywhere in a
#      side's stream is replaced, everywhere it occurs (ids, `gate`
#      references, ...), by `<id:N>`, N = order of first appearance; cross-
#      references therefore still have to line up;
#   2. keys ending in `_at` -> "<ts>";  3. key `store` -> "<store>";
#   4. the side's temp dir (and its realpath) inside any string -> "<tmp>";
#   5. errors compare as {code, message} (the CLI envelope's `details` has no
#      binding counterpart);
#   6. step `neg.builtin.gate.show` compares only `code` between the CLI and
#      the bindings: the CLI cannot address a builtin by id, so its closest
#      call is the verb `gate`, whose message names the verb rather than the
#      id. Node and Python are still compared with full messages, and
#      `neg.run.gate` compares the full message on all three sides.
#
# MIT, James Dixson.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

say() { echo "parity: $*" >&2; }
fail() { echo "parity: FAIL $*" >&2; exit 1; }

command -v jq >/dev/null 2>&1 || fail "jq is required"
command -v node >/dev/null 2>&1 || fail "node is required"
command -v uv >/dev/null 2>&1 || fail "uv is required"

tmp="$(mktemp -d /tmp/pim-parity.XXXXXX)"
export PIM_OWNER_RUNTIME_DIR="$tmp/rt" PIM_OWNER_STATE_DIR="$tmp/state"
cleanup() {
  local store
  for store in "$tmp"/{cli,node,py}/{work,prov}/.pim/store; do
    if [[ -d "$store" ]]; then "$pim" owner stop --store-dir "$store" >/dev/null 2>&1 || true; fi
  done
  rm -rf "$tmp"
}
trap cleanup EXIT

# ---- build inputs -----------------------------------------------------------
# quietly LABEL CMD... : run a build step, showing its log only on failure.
quietly() {
  local label="$1"
  shift
  say "building $label"
  "$@" >"$tmp/build.log" 2>&1 || { cat "$tmp/build.log" >&2; fail "building $label"; }
}
quietly pim-cli cargo build -p pim-cli
pim="$root/target/debug/pim"
quietly "pim-node (npm ci)" npm --prefix crates/pim-node ci
quietly pim-node npm --prefix crates/pim-node run build
addon="$root/crates/pim-node/pim.node"
[ -f "$addon" ] || fail "no $addon after the pim-node build"
quietly pim-py env -u VIRTUAL_ENV uv run -q crates/pim-py/scripts/build_native.py
site="$(tail -1 "$tmp/build.log")"
[ -d "$site/pim" ] || fail "build_native.py printed no wheel dir ($site)"
# The local addon needs the same verified owner bundle as the local wheel.
mkdir "$tmp/addon"
cp "$addon" "$site/pim/pim-owner" "$site/pim/pim-owner.manifest.json" "$tmp/addon/"
addon="$tmp/addon/pim.node"

pyrun() {
  env -u VIRTUAL_ENV PYTHONPATH="$site" \
    uv run -q --no-project --with 'pydantic>=2,<3' python "$@"
}

for side in cli node py; do mkdir -p "$tmp/$side/work" "$tmp/$side/prov"; done

GATE_SPEC='{"composition":{"mode":"all"},"conditions":[{"id":"parity","kind":"human","approver":"parity"}]}'

# ---- CLI --------------------------------------------------------------------
cli_side() {
  local base="$tmp/cli" out="$tmp/cli.jsonl" j task gate
  : >"$out"
  # emit STEP DIR ARGS... : one `{step, data|error}` line from `pim --json`
  emit() {
    local step="$1" dir="$2"
    shift 2
    j="$(cd "$dir" && env -u PIM_STORE -u PIM_NAMESPACE PIM_ACTOR=parity "$pim" --json --store "ladybug:$dir/.pim/store" "$@" || true)"
    printf '%s' "$j" | jq -e 'type == "object" and has("ok")' >/dev/null ||
      fail "cli step $step: not an envelope: $j"
    printf '%s' "$j" | jq -c --arg step "$step" \
      'if .ok then {step: $step, data: .data}
       else {step: $step, error: {code: .error.code, message: .error.message}} end' >>"$out"
  }
  local w="$base/work" p="$base/prov"
  emit init "$w" init --app issue
  emit create "$w" create "parity task" --priority p1
  task="$(printf '%s' "$j" | jq -r .data.node.id)"
  emit claim "$w" claim "$task"
  emit ready.explain "$w" ready --explain
  emit node.show "$w" node show "$task"
  emit close "$w" close "$task" --reason done
  emit gate.create "$w" node create --kind gate --prop-str title=parity-gate --prop "gate=$GATE_SPEC"
  gate="$(printf '%s' "$j" | jq -r .data.node.id)"
  emit create.needs "$w" create "parity blocked" --needs "$gate"
  emit ready.held "$w" ready --explain
  emit gate.show "$w" gate "$gate"
  emit gate.resolve "$w" resolve "$gate" --condition parity
  emit ready.after "$w" ready --explain
  emit prov.init "$p" init --app provenance
  emit neg.run.gate "$p" gate "$gate"
  emit neg.builtin.gate.show "$p" gate "$gate"
}

# ---- Node -------------------------------------------------------------------
read -r -d '' NODE_JS <<'EOF' || true
const fs = require('fs');
const path = require('path');
const { Pim } = require(process.env.PARITY_ADDON);
const base = process.env.PARITY_BASE;
const spec = process.env.PARITY_GATE_SPEC;
const out = [];
const open = (dir) => Pim.open(`ladybug:${path.join(dir, '.pim', 'store')}`, null,
  { actor: 'parity', create: true, cwd: dir });
const emit = (step, f) => {
  try {
    const data = f();
    out.push({ step, data });
    return data;
  } catch (e) {
    const m = /^\[([a-z_]+)\] ([\s\S]*)$/.exec(e.message);
    if (!m) throw e;
    out.push({ step, error: { code: m[1], message: m[2] } });
    return null;
  }
};
const w = path.join(base, 'work');
const p = path.join(base, 'prov');
const pim = open(w);
emit('init', () => pim.init(w, 'issue'));
const task = emit('create', () => pim.run('create', { title: 'parity task', priority: 'p1' })).node.id;
emit('claim', () => pim.run('claim', { id: task }));
emit('ready.explain', () => pim.run('ready', { explain: true }));
emit('node.show', () => pim.nodeShow({ id: task }));
emit('close', () => pim.run('close', { id: task, reason: 'done' }));
const gate = emit('gate.create', () => pim.nodeCreate({
  kind: 'gate', 'prop-str': ['title=parity-gate'], prop: [`gate=${spec}`] })).node.id;
emit('create.needs', () => pim.run('create', { title: 'parity blocked', needs: gate }));
emit('ready.held', () => pim.run('ready', { explain: true }));
emit('gate.show', () => pim.builtin('gate.show', { gate }));
emit('gate.resolve', () => pim.builtin('gate.resolve', { gate, condition: 'parity' }));
emit('ready.after', () => pim.run('ready', { explain: true }));
const prov = open(p);
emit('prov.init', () => prov.init(p, 'provenance'));
emit('neg.run.gate', () => prov.run('gate', { gate }));
emit('neg.builtin.gate.show', () => prov.builtin('gate.show', { gate }));
fs.writeFileSync(process.env.PARITY_OUT, out.map((l) => JSON.stringify(l)).join('\n') + '\n');
EOF

node_side() {
  PARITY_ADDON="$addon" PARITY_BASE="$tmp/node" PARITY_OUT="$tmp/node.jsonl" \
    PARITY_GATE_SPEC="$GATE_SPEC" node -e "$NODE_JS"
}

# ---- Python -----------------------------------------------------------------
read -r -d '' PY_SRC <<'EOF' || true
import json, os, pathlib
import pim

base = pathlib.Path(os.environ["PARITY_BASE"])
spec = os.environ["PARITY_GATE_SPEC"]
out = []

def open_(d):
    return pim.Pim(f"ladybug:{d / '.pim' / 'store'}", None, actor="parity", create=True, cwd=d)

def emit(step, f):
    try:
        data = f()
    except pim.PimError as e:
        out.append({"step": step, "error": {"code": e.code, "message": e.message}})
        return None
    out.append({"step": step, "data": data})
    return data

w, p = base / "work", base / "prov"
h = open_(w)
emit("init", lambda: h.init(w, "issue"))
task = emit("create", lambda: h.run("create", {"title": "parity task", "priority": "p1"}))["node"]["id"]
emit("claim", lambda: h.run("claim", {"id": task}))
emit("ready.explain", lambda: h.run("ready", {"explain": True}))
emit("node.show", lambda: h.node_show({"id": task}))
emit("close", lambda: h.run("close", {"id": task, "reason": "done"}))
gate = emit("gate.create", lambda: h.node_create(
    {"kind": "gate", "prop-str": ["title=parity-gate"], "prop": [f"gate={spec}"]}))["node"]["id"]
emit("create.needs", lambda: h.run("create", {"title": "parity blocked", "needs": gate}))
emit("ready.held", lambda: h.run("ready", {"explain": True}))
emit("gate.show", lambda: h.builtin("gate.show", {"gate": gate}))
emit("gate.resolve", lambda: h.builtin("gate.resolve", {"gate": gate, "condition": "parity"}))
emit("ready.after", lambda: h.run("ready", {"explain": True}))
prov = open_(p)
emit("prov.init", lambda: prov.init(p, "provenance"))
emit("neg.run.gate", lambda: prov.run("gate", {"gate": gate}))
emit("neg.builtin.gate.show", lambda: prov.builtin("gate.show", {"gate": gate}))
pathlib.Path(os.environ["PARITY_OUT"]).write_text("".join(json.dumps(l) + "\n" for l in out))
EOF

py_side() {
  PARITY_BASE="$tmp/py" PARITY_OUT="$tmp/py.jsonl" PARITY_GATE_SPEC="$GATE_SPEC" \
    pyrun -c "$PY_SRC"
}

# ---- normalizer (the masking rules in the header) ---------------------------
read -r -d '' NORM_PY <<'EOF' || true
import json, os, re, sys

src, dst, tmpdir, code_only = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4]
code_only = set(filter(None, code_only.split(",")))
temps = sorted({tmpdir, os.path.realpath(tmpdir)}, key=len, reverse=True)
HEX = re.compile(r"^[0-9a-f]{64}$")
lines = [json.loads(l) for l in open(src) if l.strip()]
ids = {}

def collect(v):
    if isinstance(v, dict):
        for k, x in v.items():
            if k == "id" and isinstance(x, str) and HEX.match(x) and x not in ids:
                ids[x] = f"<id:{len(ids) + 1}>"
            collect(x)
    elif isinstance(v, list):
        for x in v:
            collect(x)

def mask(v, key=None):
    if key is not None and key.endswith("_at"):
        return "<ts>"
    if key == "store":
        return "<store>"
    if isinstance(v, dict):
        return {k: mask(x, k) for k, x in v.items()}
    if isinstance(v, list):
        return [mask(x) for x in v]
    if isinstance(v, str):
        if v in ids:
            return ids[v]
        for t in temps:
            v = v.replace(t, "<tmp>")
    return v

for l in lines:
    collect(l)
with open(dst, "w") as f:
    for l in lines:
        l = mask(l)
        if l["step"] in code_only and "error" in l:
            l["error"] = {"code": l["error"]["code"]}
        f.write(json.dumps(l, sort_keys=True) + "\n")
EOF

normalize() { # SIDE CODE_ONLY_STEPS SUFFIX
  pyrun -c "$NORM_PY" "$tmp/$1.jsonl" "$tmp/$1.$3" "$tmp/$1" "$2"
}

# ---- run and diff -----------------------------------------------------------
say "running the fixture: cli"
cli_side
say "running the fixture: node"
node_side
say "running the fixture: python"
py_side

code_only="neg.builtin.gate.show"
for side in cli node py; do
  normalize "$side" "$code_only" norm
done
normalize node "" full
normalize py "" full

steps="$(wc -l <"$tmp/cli.norm" | tr -d ' ')"
for side in node py; do
  n="$(wc -l <"$tmp/$side.norm" | tr -d ' ')"
  [ "$n" = "$steps" ] || say "$side emitted $n steps, cli $steps"
done

rc=0
diff -u --label cli "$tmp/cli.norm" --label node "$tmp/node.norm" || rc=1
diff -u --label cli "$tmp/cli.norm" --label python "$tmp/py.norm" || rc=1
diff -u --label node "$tmp/node.full" --label python "$tmp/py.full" || rc=1

if [ -n "${PARITY_VERBOSE:-}" ]; then cat "$tmp/cli.norm" >&2; fi
if [ "$rc" -ne 0 ]; then
  echo "parity: FAIL the CLI / Node / Python streams differ (diff above)" >&2
  exit 1
fi
echo "parity: PASS ($steps steps identical across CLI, Node and Python)"
