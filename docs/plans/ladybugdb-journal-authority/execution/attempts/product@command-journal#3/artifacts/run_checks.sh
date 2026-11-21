#!/usr/bin/env bash
# command-journal attempt #3 (operational recovery): re-verify the settled tree. Runs from the repo root.
# Writes logs to .authority-evidence/command-journal/attempt-3/ (attempt-1/2 evidence untouched).
set -u
REPO=/Users/james/workspace/dixson3/pim-ladybugdb-option-b
cd "$REPO" || exit 2
E=.authority-evidence/command-journal/attempt-3
mkdir -p "$E/checks"
export CARGO_TERM_COLOR=never
FILES=(Cargo.lock crates/pim-core/src/authority.rs crates/pim-core/src/lib.rs
  crates/pim-core/tests/command_outcome_contract.rs crates/pim-git/Cargo.toml
  crates/pim-git/src/authority.rs crates/pim-git/src/lib.rs
  crates/pim-git/tests/command_authority_contract.rs
  docs/adr/0001-journal-is-truth.md docs/adr/0005-queries-in-rust-no-duckdb.md
  docs/adr/0006-storage-backends.md docs/adr/0012-cli-surface-and-journal-bindings.md
  docs/overview/content.json docs/overview/source-map.json docs/overview/sources.json
  scripts/authority/linux-qualify.sh scripts/authority/supervise.py
  scripts/authority/test_supervise.py
  Incubator/authoring-tools/prototype/receipts/shell/test.json)
shasum -a 256 "${FILES[@]}" > "$E/tree-pre.sha256"

run() { # name, cmd...
  local name=$1; shift
  local t0=$(date +%s)
  "$@" > "$E/checks/$name.log" 2>&1
  local rc=$?
  echo "$name rc=$rc seconds=$(( $(date +%s) - t0 ))" | tee -a "$E/checks/summary.txt"
}
: > "$E/checks/summary.txt"
uname -a > "$E/uname.txt"; rustc -Vv > "$E/rustc.txt"; cargo -V >> "$E/rustc.txt"
run fmt_check cargo fmt -p pim-core -p pim-git --check
run command_outcome_contract cargo test --locked -p pim-core --test command_outcome_contract
run command_authority_contract cargo test --locked -p pim-git --test command_authority_contract
run full_core_git cargo test --locked -p pim-core -p pim-git
run clippy_core_git cargo clippy --locked -p pim-core -p pim-git --all-targets -- -D warnings
SW=$(mktemp -d)
run supervisor_selftest uv run --no-project scripts/authority/test_supervise.py "$E/supervisor-selftest.json" "$SW"
rm -rf "$SW"
shasum -a 256 "${FILES[@]}" > "$E/tree-post.sha256"
if cmp -s "$E/tree-pre.sha256" "$E/tree-post.sha256"; then echo "tree_stable=yes" | tee -a "$E/checks/summary.txt"
else echo "tree_stable=NO" | tee -a "$E/checks/summary.txt"; fi
