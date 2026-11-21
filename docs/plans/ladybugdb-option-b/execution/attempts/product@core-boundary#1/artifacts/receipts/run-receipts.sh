#!/usr/bin/env bash
# core-boundary receipts: assigned checks, full workspace, H0 harness, binding/doc parity.
set -u
A="$1"; cd /Users/james/workspace/dixson3/pim-ladybugdb-option-b
for v in $(env | sed -n 's/^\(PIM_[A-Z_]*\)=.*/\1/p'); do unset "$v"; done
run() { local name="$1"; shift; local log="$A/receipts/$name.log"; local t0=$(python3 -c 'import time;print(time.time())');
  { echo "\$ $*"; echo "cwd=$(pwd) git_head=$(git rev-parse HEAD) started=$(date -u +%FT%TZ)"; "$@" 2>&1; echo "EXIT_CODE=$?"; } > "$log";
  local t1=$(python3 -c 'import time;print(time.time())'); echo "WALL_SECONDS=$(python3 -c "print(round($t1-$t0,2))")" >> "$log"; }
run check-transaction-and-reducer-boundary cargo test --locked -p pim-core --test storage_contract
run check-app-reference-parity cargo test --locked -p pim-app
run workspace-tests cargo test --locked --workspace --no-fail-fast
run fmt-check cargo fmt --all --check
run clippy cargo clippy --locked -p pim-core -p pim-app -p pim-sqlite -p pim-git -p pim-regression -p pim-node --all-targets -- -D warnings
run check-h0-all env H0_REPORT="$A/receipts/h0-report.json" bash scripts/check-h0.sh all
run binding-parity bash scripts/binding-parity.sh
run doc-parity bash scripts/doc-parity.sh
echo DONE > "$A/receipts/receipts.done"
