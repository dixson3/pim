#!/usr/bin/env bash
# plan-006 probe runner. Usage: run.sh <target>
#
# <target> must be one of the [[test]] names declared in the sibling
# Cargo.toml (derived dynamically, so later issues add a target by adding
# tests/<name>.rs plus a [[test]] entry; nothing here changes).
#
# Every run:
#   * creates a FRESH store/fixture-output dir (mktemp -d), exported as
#     PIM_PROBE_TMP; every probe store lives below it;
#   * picks CARGO_TARGET_DIR: PIM_PROBES_TARGET_DIR if set (must resolve
#     OUTSIDE the git checkout, else rejected), otherwise a fresh mktemp -d;
#     prints `target-mode: override <path>` or `target-mode: fresh-temp <path>`;
#   * runs `cargo test --locked` (never regenerates Cargo.lock; never freezes
#     fixtures: PIM_PROBE_FREEZE is unset);
#   * preserves the cargo exit code; an EXIT trap removes the store dir (and
#     the target dir only in fresh-temp mode).
#
# Negative control: PIM_PROBE_NEGATIVE_CONTROL=1 makes case NC-001 fail.
# MIT, James Dixson.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
MANIFEST="$SCRIPT_DIR/Cargo.toml"

allowed_targets() {
  # Names of [[test]] sections in the manifest, in order.
  awk '
    /^\[\[test\]\]/ { in_test = 1; next }
    /^\[/ { in_test = 0 }
    in_test && /^[[:space:]]*name[[:space:]]*=/ {
      line = $0
      sub(/^[^=]*=[[:space:]]*"/, "", line)
      sub(/".*$/, "", line)
      print line
    }
  ' "$MANIFEST"
}

usage() {
  echo "usage: $(basename "$0") <target>   (one of: $(allowed_targets | tr '\n' ' '))" >&2
}

if [ "$#" -ne 1 ]; then
  echo "error: expected exactly one target argument, got $#" >&2
  usage
  exit 2
fi
TARGET="$1"
if ! allowed_targets | grep -qxF -- "$TARGET"; then
  echo "error: unknown target '$TARGET'" >&2
  usage
  exit 2
fi
if [ ! -f "$SCRIPT_DIR/tests/$TARGET.rs" ]; then
  echo "error: target '$TARGET' is declared but tests/$TARGET.rs is missing" >&2
  exit 2
fi

CHECKOUT="$(git -C "$SCRIPT_DIR" rev-parse --show-toplevel)"
CHECKOUT="$(cd "$CHECKOUT" && pwd -P)"

STORE_TMP=""
TARGET_DIR=""
FRESH_TARGET=0
# shellcheck disable=SC2329  # invoked by the EXIT trap
cleanup() {
  if [ -n "$STORE_TMP" ] && [ -d "$STORE_TMP" ]; then rm -rf "$STORE_TMP"; fi
  if [ "$FRESH_TARGET" = 1 ] && [ -n "$TARGET_DIR" ] && [ -d "$TARGET_DIR" ]; then
    rm -rf "$TARGET_DIR"
  fi
}
trap cleanup EXIT

# Absolute physical path of $1 without creating anything: resolve the
# nearest existing ancestor with `pwd -P` and re-append the rest.
resolve_path() {
  local p="$1" rest=""
  case "$p" in /*) ;; *) p="$PWD/$p" ;; esac
  while [ ! -d "$p" ]; do
    rest="/$(basename "$p")$rest"
    p="$(dirname "$p")"
  done
  case "$rest/" in
    */../*|*/./*)
      echo "error: PIM_PROBES_TARGET_DIR has '.'/'..' below a missing directory: $1" >&2
      return 1
      ;;
  esac
  printf '%s%s\n' "$(cd "$p" && pwd -P)" "$rest"
}

if [ -n "${PIM_PROBES_TARGET_DIR:-}" ]; then
  TARGET_DIR="$(resolve_path "$PIM_PROBES_TARGET_DIR")" || exit 3
  case "$TARGET_DIR/" in
    "$CHECKOUT"/*)
      echo "error: PIM_PROBES_TARGET_DIR=$TARGET_DIR is inside the git checkout $CHECKOUT" >&2
      exit 3
      ;;
  esac
  mkdir -p "$TARGET_DIR"
  echo "target-mode: override $TARGET_DIR"
else
  TARGET_DIR="$(mktemp -d "${TMPDIR:-/tmp}/pim-probes-target.XXXXXX")"
  TARGET_DIR="$(cd "$TARGET_DIR" && pwd -P)"
  FRESH_TARGET=1
  echo "target-mode: fresh-temp $TARGET_DIR"
fi

STORE_TMP="$(mktemp -d "${TMPDIR:-/tmp}/pim-probe-store.XXXXXX")"
STORE_TMP="$(cd "$STORE_TMP" && pwd -P)"
echo "store-tmp: $STORE_TMP"
export PIM_PROBE_TMP="$STORE_TMP"
export CARGO_TARGET_DIR="$TARGET_DIR"
unset PIM_PROBE_FREEZE

status=0
cargo test --locked --manifest-path "$MANIFEST" --test "$TARGET" -- --nocapture || status=$?
echo "probe-exit: $status"
exit "$status"
