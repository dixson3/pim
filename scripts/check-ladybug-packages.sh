#!/usr/bin/env bash
# Installed-package concurrency and distribution check for the LadybugDB
# bindings (plan `ladybugdb-option-b`, step `bindings-packages`).
#
#   bash scripts/check-ladybug-packages.sh [--skip-build] [--packages DIR] [--evidence DIR] [--keep]
#
# Builds the local Node package, Python wheel and CLI tarball
# (scripts/ladybug-packages/package.py; nothing is published), installs them
# into isolated environments (npm project, uv virtualenv, extracted CLI) and
# runs real Node / Python / CLI client processes against real per-store
# owners: two independent clients plus the CLI on one store (concurrent
# writers, current reads, per-session identities), independent stores,
# error envelopes, missing / tampered / older bundled owners, native artifact
# identity and linkage, platform refusals and owner process lifecycle.
# See scripts/ladybug-packages/check.py for the full list.
#
# Requires: cargo (workspace toolchain), node + npm, uv, and on macOS the
# Xcode command line tools (otool, install_name_tool, codesign); on Linux
# readelf + ldd. Linux x86_64 is run the same way on a Linux host (see
# scripts/ladybug-packages/linux-container.sh for the container recipe).
#
# Exit 0 iff every check passed. Evidence:
# target/pim-packages/<target>-evidence/installed-package-evidence.json
#
# MIT, James Dixson.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

if [ "${PIM_CHECK_NO_UV:-}" = 1 ]; then
  # System Python (venv + pip) instead of uv; requires --skip-build
  # (packaging uses uv/maturin). Used under qemu emulation, where uv crashes.
  for tool in node npm python3; do
    command -v "$tool" >/dev/null 2>&1 || { echo "check-ladybug-packages: $tool is required" >&2; exit 2; }
  done
  exec python3 scripts/ladybug-packages/check.py "$@"
fi

for tool in cargo node npm uv; do
  command -v "$tool" >/dev/null 2>&1 || { echo "check-ladybug-packages: $tool is required" >&2; exit 2; }
done

exec uv run --no-project --python 3.12 scripts/ladybug-packages/check.py "$@"
