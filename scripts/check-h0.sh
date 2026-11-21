#!/usr/bin/env bash
# H0 regression gate (plan-012). Modes:
#   surfaces  build pim + pim-regression; retained CLI and pim-node facade
#             selectors; the surface_smoke target (real CLI cells,
#             rust-facade cells, runtime not-run inventory).
#   all       surfaces + retained backend journal/sync and core/app/formula
#             selectors + plan-013 safe-open/strict-decode targets +
#             manifest_contract, backend_matrix, report_contract,
#             safeopen_contract + the real bootstrap (a whole-safety certify
#             run that must REFUSE, and the narrow repaired profile, which
#             must certify).
#
# Owns one temporary root (marked) and removes it on success AND failure.
# Accepts no store destination: every store lives under that root. Optional
# outputs (never store destinations):
#   H0_REPORT=FILE    keep the bootstrap report JSON at FILE
#   H0_RECEIPTS=DIR   copy command receipts (logs) into DIR
# Exit: 0 pass; 1 a selector/bootstrap/check failed; 2 usage/infrastructure.
set -euo pipefail

usage() { echo "usage: $0 surfaces|all" >&2; exit 2; }
[ "$#" -eq 1 ] || usage
MODE="$1"
case "$MODE" in surfaces | all) ;; *) usage ;; esac

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

# Ambient store selection is scrubbed: pim reads only --store/.pim/git
# discovery, and the harness never passes ambient values through.
for v in $(env | sed -n 's/^\(PIM_[A-Z_]*\)=.*/\1/p'); do unset "$v"; done
# Ambient Git repository/object/alternate/config/trace overrides are removed
# (the harness binary/library also refuses them fail-closed), then the
# hermetic config used by every inherited Git subprocess is set.
for v in $(env | sed -n 's/^\(GIT_[A-Z0-9_]*\)=.*/\1/p'); do unset "$v"; done
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null GIT_TERMINAL_PROMPT=0

T="$(mktemp -d "${TMPDIR:-/tmp}/pim-h0.XXXXXX")"
touch "$T/.pim-regression-scratch"
cleanup() {
  local rc=$?
  if [ -f "$T/.pim-regression-scratch" ]; then rm -rf "$T"; fi
  exit "$rc"
}
trap cleanup EXIT
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$T/target}"
RECEIPTS="$T/receipts"
mkdir -p "$RECEIPTS"
FAIL=0

# run_selector LABEL MIN_NONZERO_TARGETS cargo-args...
# Fails on a nonzero exit, any failed test, or fewer than MIN targets that
# actually ran tests (a zero-test selection is a failure, never a pass).
run_selector() {
  local label="$1" min="$2"
  shift 2
  local log="$RECEIPTS/$label.log" rc=0
  echo "== $label: cargo $*"
  { echo "\$ cargo $*"; cargo "$@" 2>&1; } >"$log" || rc=$?
  echo "EXIT_CODE=$rc" >>"$log"
  local nonzero failed
  nonzero=$(grep -E '^test result: ' "$log" | grep -cvE ' 0 passed;' || true)
  failed=$(grep -E '^test result: ' "$log" | sed -E 's/.* ([0-9]+) failed;.*/\1/' | awk '{s+=$1} END {print s+0}')
  grep -E '^test result: ' "$log" | sed "s/^/   [$label] /"
  if [ "$rc" -ne 0 ] || [ "$failed" -ne 0 ] || [ "$nonzero" -lt "$min" ]; then
    echo "   FAIL $label: exit=$rc failed=$failed nonzero_targets=$nonzero (need >= $min)"
    FAIL=1
  fi
}

echo "== build pim and pim-regression"
if ! cargo build --locked -q -p pim-cli -p pim-regression >"$RECEIPTS/build.log" 2>&1; then
  cat "$RECEIPTS/build.log" >&2
  exit 2
fi
PIM_BIN="$CARGO_TARGET_DIR/debug/pim"
REG_BIN="$CARGO_TARGET_DIR/debug/pim-regression"
for b in "$PIM_BIN" "$REG_BIN"; do
  [ -x "$b" ] || { echo "missing binary $b" >&2; exit 2; }
done

run_selector cli 2 test --locked -p pim-cli --test convenience_cli --test app_cli
run_selector facade 3 test --locked -p pim-node --test roundtrip --test verbs_roundtrip --test app_verbs
export PIM_REGRESSION_PIM_BIN="$PIM_BIN" PIM_REGRESSION_FACADE_RECEIPT="$RECEIPTS/facade.log"
run_selector surface_smoke 1 test --locked -p pim-regression --test surface_smoke

if [ "$MODE" = all ]; then
  # SQLite is retired from the product (plan ladybugdb-option-b); its historical
  # journal/safe-open suites run on the harness-only legacy_sqlite reference.
  run_selector backends 5 test --locked -p pim-git -p pim-regression --test journal --test sync --test strict_decode --test legacy_sqlite_journal --test legacy_sqlite_safe_open
  run_selector safeopen 2 test --locked -p pim-cli -p pim-node --test safe_open_cli --test safe_open_facade
  run_selector core 6 test --locked -p pim-core -p pim-app -p pim-formula
  run_selector harness 5 test --locked -p pim-regression --test manifest_contract --test backend_matrix --test report_contract --test safeopen_contract --test exact_stream_persistence

  REPORT="${H0_REPORT:-$T/bootstrap-report.json}"
  REV="$(git rev-parse HEAD)"
  [ -n "$(git status --porcelain -- crates tests/regression Cargo.toml Cargo.lock scripts)" ] && REV="$REV-dirty"
  echo "== bootstrap (code revision $REV)"
  rc=0
  "$REG_BIN" bootstrap --corpus tests/regression --report "$REPORT" --code-revision "$REV" \
    --pim-bin "$PIM_BIN" --facade-receipt "$RECEIPTS/facade.log" | tee "$RECEIPTS/bootstrap.log" || rc=$?
  echo "EXIT_CODE=$rc" >>"$RECEIPTS/bootstrap.log"
  if [ "$rc" -ne 0 ]; then echo "   FAIL bootstrap exit=$rc"; FAIL=1; fi

  # Certification of trusted current-format safety must REFUSE (exit 1)
  # while #22 remains (#17/#18/#21 repaired by plan-013): a pass here would
  # be a false green.
  crc=0
  "$REG_BIN" certify --corpus tests/regression --report "$REPORT" --profile current-format-safety \
    --code-revision "$REV" | tee "$RECEIPTS/certify-current-format-safety.log" || crc=$?
  echo "EXIT_CODE=$crc" >>"$RECEIPTS/certify-current-format-safety.log"
  if [ "$rc" -eq 0 ] && [ "$crc" -ne 1 ]; then echo "   FAIL certify current-format-safety exit=$crc (expected refusal 1)"; FAIL=1; fi

  # Adversarial certifier probes on THIS real report: every forgery (empty,
  # forged, invented, duplicated, re-digested, omitted, relabelled, stale,
  # synthetic) must be refused as unusable evidence (2).
  arc=0
  "$REG_BIN" adversarial --corpus tests/regression --report "$REPORT" --profile current-format-safety \
    --code-revision "$REV" --expect-original 1 | tee "$RECEIPTS/adversarial-current-format-safety.log" || arc=$?
  echo "EXIT_CODE=$arc" >>"$RECEIPTS/adversarial-current-format-safety.log"
  if [ "$rc" -eq 0 ] && [ "$arc" -ne 0 ]; then echo "   FAIL adversarial certifier probes exit=$arc"; FAIL=1; fi

  # plan-013: the NARROW repaired profile (#17/#18/#21 only) must certify
  # (0), and its forgeries must still be refused. This is not whole
  # current-format safety.
  src=0
  "$REG_BIN" certify --corpus tests/regression --report "$REPORT" --profile safe-opening-identity \
    --code-revision "$REV" | tee "$RECEIPTS/certify-safe-opening-identity.log" || src=$?
  echo "EXIT_CODE=$src" >>"$RECEIPTS/certify-safe-opening-identity.log"
  if [ "$rc" -eq 0 ] && [ "$src" -ne 0 ]; then echo "   FAIL certify safe-opening-identity exit=$src (expected 0)"; FAIL=1; fi
  sarc=0
  "$REG_BIN" adversarial --corpus tests/regression --report "$REPORT" --profile safe-opening-identity \
    --code-revision "$REV" --expect-original 0 | tee "$RECEIPTS/adversarial-safe-opening-identity.log" || sarc=$?
  echo "EXIT_CODE=$sarc" >>"$RECEIPTS/adversarial-safe-opening-identity.log"
  if [ "$rc" -eq 0 ] && [ "$sarc" -ne 0 ]; then echo "   FAIL adversarial safe-opening-identity probes exit=$sarc"; FAIL=1; fi
fi

if [ -n "${H0_RECEIPTS:-}" ]; then
  mkdir -p "$H0_RECEIPTS"
  cp -f "$RECEIPTS"/*.log "$H0_RECEIPTS"/
fi
if [ "$FAIL" -ne 0 ]; then
  echo "check-h0 $MODE: FAIL"
  exit 1
fi
echo "check-h0 $MODE: PASS"
