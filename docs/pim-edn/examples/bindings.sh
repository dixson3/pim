#!/usr/bin/env bash
# Re-runs the Node and Python examples in docs/pim-edn/operations.md.
# MIT, James Dixson.
#
# Usage (from the repository root), after building the bindings as
# scripts/doc-parity.sh does:
#   (cd crates/pim-node && npm ci && npm run build)
#   uv run crates/pim-py/scripts/build_native.py      # prints the wheel site dir
#   docs/pim-edn/examples/bindings.sh [ADDON] [SITE]
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$here/../../.." && pwd)"
addon="${1:-$root/crates/pim-node/pim.node}"
site="${2:-$root/target/pim-py/site}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir "$work/node" "$work/py"
cp "$here/storage-plan.edn" "$work/node/"
cp "$here/review-process.edn" "$work/py/"

echo '$ node docs/pim-edn/examples/bindings.mjs crates/pim-node/pim.node WORKDIR'
node "$here/bindings.mjs" "$addon" "$work/node"
printf '[exit %d]\n\n' "$?"

echo '$ PYTHONPATH=target/pim-py/site uv run --no-project --with pydantic python docs/pim-edn/examples/bindings.py WORKDIR'
env -u VIRTUAL_ENV PYTHONPATH="$site" uv run --no-project --with pydantic python "$here/bindings.py" "$work/py"
printf '[exit %d]\n' "$?"
