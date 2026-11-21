#!/usr/bin/env bash
# Baseline workspace test run on the imported source state, before any pim-ladybug changes.
set -u
A="$1"; cd /Users/james/workspace/dixson3/pim-ladybugdb-option-b
for v in $(env | sed -n 's/^\(PIM_[A-Z_]*\)=.*/\1/p'); do unset "$v"; done
run() { local name="$1"; shift; local log="$A/receipts/$name.log"; local t0=$(python3 -c 'import time;print(time.time())');
  { echo "\$ $*"; echo "cwd=$(pwd) git_head=$(git rev-parse HEAD) started=$(date -u +%FT%TZ)"; "$@" 2>&1; echo "EXIT_CODE=$?"; } > "$log";
  local t1=$(python3 -c 'import time;print(time.time())'); echo "WALL_SECONDS=$(python3 -c "print(round($t1-$t0,2))")" >> "$log"; }
run baseline-build cargo build --locked --workspace --all-targets
run baseline-workspace-tests cargo test --locked --workspace --no-fail-fast
run baseline-core-tests cargo test --locked -p pim-core
run baseline-check-h0-all env H0_REPORT="$A/receipts/h0-report.json" bash scripts/check-h0.sh all
echo DONE > "$A/receipts/baseline.done"
