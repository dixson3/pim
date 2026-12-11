# Source from Bash at the repository root. Run each tutorial in a fresh shell.
set -euo pipefail
ROOT=$(pwd -P)
PIM=${PIM:-$ROOT/target/debug/pim}
WORK=$(mktemp -d /tmp/pimt.XXXXXX)
export PIM_OWNER_RUNTIME_DIR="$WORK/rt" PIM_OWNER_STATE_DIR="$WORK/state"
export PIM_ACTOR=author
cd "$WORK"
p() { "$PIM" --json "$@"; }
ladybug() { "$PIM" --json --store "ladybug:$WORK/store" "$@"; }
if [[ ${1:-} == ladybug ]]; then
  p() { ladybug "$@"; }
fi
id() { jq -er '.data.node.id'; }
finish() {
  if [[ -d "$WORK/store" ]]; then "$PIM" --json owner stop --store-dir "$WORK/store" --wait-ms 5000 >/dev/null; fi
}
trap finish EXIT
# Encode checkout paths that contain spaces or reserved characters.
app_file() { uv run python -c 'from pathlib import Path; import sys; print(Path(sys.argv[1]).as_uri())' "$ROOT/apps/$1.app.edn"; }
