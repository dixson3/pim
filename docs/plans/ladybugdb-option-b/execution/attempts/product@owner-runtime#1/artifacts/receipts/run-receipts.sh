#!/usr/bin/env bash
# Receipts for plan ladybugdb-option-b, step owner-runtime. Run from the repo root.
set -u
R="$(cd "$(dirname "$0")" && pwd)"
run() { local name="$1"; shift; echo "\$ $*" > "$R/$name.log"; "$@" >> "$R/$name.log" 2>&1; echo "exit=$?" >> "$R/$name.log"; tail -1 "$R/$name.log" | sed "s/^/$name: /"; }
run check-owner-clients-and-worktrees cargo test --locked -p pim-owner --test owner_contract
run check-engine-crash-recovery cargo test --locked -p pim-ladybug --test recovery_contract
run pim-owner-all cargo test --locked -p pim-owner
run pim-ladybug-all cargo test --locked -p pim-ladybug
run pim-cli-all cargo test --locked -p pim-cli
run pim-app-all cargo test --locked -p pim-app
run workspace-tests cargo test --locked --workspace --no-fail-fast
run check-h0-all bash scripts/check-h0.sh all
run clippy cargo clippy --locked --workspace --all-targets -- -D warnings
run fmt-check cargo fmt --all --check
date -u +%FT%TZ > "$R/receipts.done"
