#!/usr/bin/env bash
# plan-008 probe runner (Issue 1.2; extended by later issues via suites.json).
#
#   bash probes/run.sh                    run every ACTIVE suite in suites.json plus its negative
#                                         controls; verify; never writes into the bundle. Exits
#                                         non-zero if any suite is still PENDING.
#   bash probes/run.sh --only <suite>     one suite (dev convenience), same checks.
#   bash probes/run.sh --capture [s...]   same checks, then (re)write evidence/<file>.json for the
#                                         named suites (all active ones when none are named; a
#                                         no-list capture still fails at the end if any suite is
#                                         pending).
#
# Fails non-zero on: a cargo failure; any `fail` verdict (the suites have no expected-fail
# mechanism; capability gaps are `unsupported`); zero RESULT lines; a missing mandatory
# measurement; a coverage cell without a result; a negative control that does not make its
# suite fail on exactly the flipped assertion; evidence_hash set / source_revision / control
# verdicts differing from the committed evidence file (stale evidence; check mode); a change
# to `git status` of the checkout during the run (a store or file written into the checkout).
#
# Isolation: CARGO_TARGET_DIR = PIM_PROBES_TARGET_DIR (must resolve OUTSIDE the checkout) or a
# fresh mktemp dir; every store lives below a fresh mktemp dir exported as PIM_PROBE_TMP; an
# EXIT trap removes both (the target only in fresh mode). git child processes (pim-git sync)
# run with GIT_CONFIG_NOSYSTEM=1 and GIT_CONFIG_GLOBAL=/dev/null. `cargo test --locked
# --offline`; when the local cargo cache lacks a dependency a NOTICE is printed and
# `cargo fetch --locked` downloads it (recorded, never hidden).
#
# Portable to macOS /bin/bash 3.2 (no associative arrays, no mapfile).
#
# Adapted (copied, not edited) from plan-006 docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh
# (sha256 6940ce00c20c1afed0b3e02205f718b01354090a078f3903b2890b8147dca8c5): target-dir
# resolution/rejection, scratch dir and EXIT-trap cleanup. MIT, James Dixson.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd -P)"
MANIFEST="$SCRIPT_DIR/Cargo.toml"
BUNDLE="$(cd "$SCRIPT_DIR/.." && pwd -P)"

usage() {
  sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//' >&2
}

MODE=check
ONLY=""
CAPTURE_SET=0
CAPTURE_ARGS=""
INVOCATION="probes/run.sh"
if [ "$#" -gt 0 ]; then
  case "$1" in
    --only)
      [ "$#" -eq 2 ] || { echo "error: --only takes exactly one suite" >&2; usage; exit 2; }
      ONLY="$2"; INVOCATION="probes/run.sh --only $2" ;;
    --capture)
      MODE=capture; CAPTURE_SET=1; shift
      CAPTURE_ARGS="$*"
      INVOCATION="probes/run.sh --capture${CAPTURE_ARGS:+ $CAPTURE_ARGS}" ;;
    -h|--help) usage; exit 0 ;;
    *) echo "error: unknown argument '$1'" >&2; usage; exit 2 ;;
  esac
fi

PY() { env -u VIRTUAL_ENV uv run --no-project --quiet python "$SCRIPT_DIR/collect.py" "$@"; }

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

# Absolute physical path of $1 without creating anything.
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
      return 1 ;;
  esac
  printf '%s%s\n' "$(cd "$p" && pwd -P)" "$rest"
}

# ---- plan (validates suites.json against coverage.json first)
PLAN_FILE="$(mktemp "${TMPDIR:-/tmp}/pim-p8-plan.XXXXXX")"
if [ -n "$ONLY" ]; then
  PY plan --only "$ONLY" > "$PLAN_FILE" || { rm -f "$PLAN_FILE"; exit 2; }
elif [ "$CAPTURE_SET" = 1 ] && [ -n "$CAPTURE_ARGS" ]; then
  # shellcheck disable=SC2086  # suite names are plain words
  PY plan --capture $CAPTURE_ARGS > "$PLAN_FILE" || { rm -f "$PLAN_FILE"; exit 2; }
else
  PY plan > "$PLAN_FILE" || { rm -f "$PLAN_FILE"; exit 2; }
fi
RUN_SUITES="$(awk '$1=="RUN"{print $2":"$3}' "$PLAN_FILE")"
PENDING="$(awk '$1=="PENDING"{print $2" (Issue "$3")"}' "$PLAN_FILE")"
rm -f "$PLAN_FILE"
if [ -z "$RUN_SUITES" ]; then
  echo "error: no active suite selected (accidentally empty run)" >&2
  exit 1
fi

# ---- isolation
if [ -n "${PIM_PROBES_TARGET_DIR:-}" ]; then
  TARGET_DIR="$(resolve_path "$PIM_PROBES_TARGET_DIR")" || exit 3
  case "$TARGET_DIR/" in
    "$CHECKOUT"/*)
      echo "error: PIM_PROBES_TARGET_DIR=$TARGET_DIR is inside the git checkout $CHECKOUT" >&2
      exit 3 ;;
  esac
  mkdir -p "$TARGET_DIR"
  echo "target-mode: override $TARGET_DIR"
else
  TARGET_DIR="$(mktemp -d "${TMPDIR:-/tmp}/pim-p8-target.XXXXXX")"
  TARGET_DIR="$(cd "$TARGET_DIR" && pwd -P)"
  FRESH_TARGET=1
  echo "target-mode: fresh-temp $TARGET_DIR"
fi
STORE_TMP="$(mktemp -d "${TMPDIR:-/tmp}/pim-p8-store.XXXXXX")"
STORE_TMP="$(cd "$STORE_TMP" && pwd -P)"
case "$STORE_TMP/" in
  "$CHECKOUT"/*) echo "error: scratch dir $STORE_TMP is inside the checkout" >&2; exit 3 ;;
esac
echo "store-tmp: $STORE_TMP"
LOGDIR="$STORE_TMP/_logs"
mkdir -p "$LOGDIR"
export CARGO_TARGET_DIR="$TARGET_DIR"
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null GIT_TERMINAL_PROMPT=0
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_OBJECT_DIRECTORY GIT_ALTERNATE_OBJECT_DIRECTORIES || true
unset PIM_PROBE_NEGATIVE_CONTROL || true

SOURCE_REV="$(git -C "$CHECKOUT" rev-parse HEAD:crates)"
echo "source-revision (HEAD:crates tree): $SOURCE_REV"
git -C "$CHECKOUT" status --porcelain=v1 --untracked-files=all > "$LOGDIR/status-before"

# ---- dependencies: offline first, recorded network fallback
if cargo fetch --locked --offline --manifest-path "$MANIFEST" > "$LOGDIR/fetch.log" 2>&1; then
  echo "dependencies: offline (local cargo cache)"
else
  echo "NOTICE: dependencies missing from the local cargo cache; downloading with 'cargo fetch --locked' (record this in evidence/isolation.md)"
  cargo fetch --locked --manifest-path "$MANIFEST"
fi

echo "build: cargo test --locked --offline --no-run"
if ! cargo test --locked --offline --manifest-path "$MANIFEST" --no-run > "$LOGDIR/build.log" 2>&1; then
  tail -40 "$LOGDIR/build.log"
  echo "probe-exit: 1 (build failed)"
  exit 1
fi

run_suite() { # suite test logbase
  local ec=0
  cargo test --locked --offline --manifest-path "$MANIFEST" --test "$2" -- --nocapture --test-threads=1 \
    > "$LOGDIR/$3.log" 2>&1 || ec=$?
  echo "$ec" > "$LOGDIR/$3.exit"
  return 0
}

# ---- run suites and their negative controls
for entry in $RUN_SUITES; do
  suite="${entry%%:*}"; test="${entry#*:}"
  if [ ! -f "$SCRIPT_DIR/tests/$test.rs" ]; then
    echo "error: suite $suite is active but tests/$test.rs is missing" >&2
    exit 1
  fi
  echo "suite $suite: cargo test --test $test"
  run_suite "$suite" "$test" "$suite"
  echo "  exit=$(cat "$LOGDIR/$suite.exit") results=$(grep -c '^RESULT ' "$LOGDIR/$suite.log" || true)"
  if [ "$(cat "$LOGDIR/$suite.exit")" != 0 ]; then
    grep -E '^(CASE .* ERROR|SUITE-SUMMARY|thread .* panicked|error)' "$LOGDIR/$suite.log" | head -20 || true
  fi
  for nc in $(PY controls --suite "$suite"); do
    PIM_PROBE_NEGATIVE_CONTROL="$nc" run_suite "$suite" "$test" "$suite.$nc"
    echo "  negative control $nc: exit=$(cat "$LOGDIR/$suite.$nc.exit")"
  done
done

# ---- nothing may have been written into the checkout by the runs
git -C "$CHECKOUT" status --porcelain=v1 --untracked-files=all > "$LOGDIR/status-after"
if ! cmp -s "$LOGDIR/status-before" "$LOGDIR/status-after"; then
  echo "FAIL: git status of the checkout changed during the probe run:"
  diff "$LOGDIR/status-before" "$LOGDIR/status-after" || true
  exit 1
fi
echo "checkout git status unchanged by the run"

# ---- verify (and capture)
status=0
for entry in $RUN_SUITES; do
  suite="${entry%%:*}"
  PY check --suite "$suite" --logdir "$LOGDIR" --mode "$MODE" \
     --source-revision "$SOURCE_REV" --command "bash $INVOCATION" || status=1
done

if [ -z "$ONLY" ] && { [ "$CAPTURE_SET" = 0 ] || [ -z "$CAPTURE_ARGS" ]; } && [ -n "$PENDING" ]; then
  echo "FAIL: mandatory suites still pending (not yet built):"
  echo "$PENDING" | sed 's/^/  - /'
  status=1
fi
echo "probe-exit: $status"
exit "$status"
