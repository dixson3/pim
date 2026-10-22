#!/usr/bin/env bash
# Build the pim napi addon and run the pi-durable extension test against the
# pi monorepo checkout at $PI_MONOREPO (default ~/workspace/3rdparty/pi).
#
# Prereq (once): `cd $PI_MONOREPO && npm ci --ignore-scripts` (populates its
# gitignored node_modules; no build of the pi packages is needed).
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
export PI_MONOREPO="${PI_MONOREPO:-$HOME/workspace/3rdparty/pi}"
profile="${PIM_PROFILE:-debug}"

[ -d "$PI_MONOREPO/node_modules" ] || {
	echo "missing $PI_MONOREPO/node_modules; run: (cd $PI_MONOREPO && npm ci --ignore-scripts)" >&2
	exit 2
}

flag=""; [ "$profile" = release ] && flag="--release"
(cd "$root" && cargo build -p pim-node $flag)

target="${CARGO_TARGET_DIR:-$root/target}/$profile"
case "$(uname -s)" in
	Darwin) lib="$target/libpim_node.dylib" ;;
	Linux) lib="$target/libpim_node.so" ;;
	*) lib="$target/pim_node.dll" ;;
esac
cp -f "$lib" "$here/pim.node"

# Borrow the monorepo's dependency tree (realpaths stay outside node_modules,
# so the `source` condition resolves to the pi packages' .ts sources).
ln -sfn "$PI_MONOREPO/node_modules" "$here/node_modules"

cd "$here"
exec "$PI_MONOREPO/node_modules/.bin/vitest" --run --config vitest.config.ts "$@"
