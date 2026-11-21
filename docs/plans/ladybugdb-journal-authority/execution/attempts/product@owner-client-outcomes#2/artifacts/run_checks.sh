#!/usr/bin/env bash
# owner-client-outcomes#2 worker check run. Writes only under
# .authority-evidence/owner-client-outcomes/attempt-2 (EV).
set -u
cd /Users/james/workspace/dixson3/pim-ladybugdb-option-b
EV=.authority-evidence/owner-client-outcomes/attempt-2
mkdir -p "$EV/checks"
FILES=(crates/pim-core/src/authority.rs crates/pim-core/src/error.rs crates/pim-core/src/store.rs
  crates/pim-core/src/txn.rs crates/pim-ladybug/src/error.rs crates/pim-ladybug/src/lib.rs
  crates/pim-ladybug/src/store.rs crates/pim-ladybug/src/store/authority.rs
  crates/pim-owner/src/cli.rs crates/pim-owner/src/client.rs crates/pim-owner/src/error.rs
  crates/pim-owner/src/owner.rs crates/pim-owner/src/paths.rs crates/pim-owner/src/wire.rs
  crates/pim-owner/tests/command_outcome_contract.rs crates/pim-owner/tests/owner_contract.rs)
shasum -a 256 "${FILES[@]}" > "$EV/tree-pre.sha256"
find .repair-evidence .authority-evidence/command-journal .authority-evidence/native-materialization .authority-evidence/owner-client-outcomes/attempt-1 \
  .authority-evidence/baseline.json .authority-evidence/baseline-source.tar.gz \
  .authority-evidence/baseline-tracked.diff .authority-evidence/predecessor-evidence-manifest.json \
  -type f -print0 | sort -z | xargs -0 shasum -a 256 > "$EV/prior-evidence-pre.sha256"
uname -a > "$EV/uname.txt"; rustc -Vv > "$EV/rustc.txt"
jq -r '.files | to_entries[] | "\(.value)  \(.key)"' .authority-evidence/predecessor-evidence-manifest.json \
  | shasum -a 256 -c - > "$EV/checks/predecessor_evidence.log" 2>&1; echo "predecessor_evidence rc=$?" > "$EV/checks/summary.txt"
run() { local n=$1; shift; "$@" > "$EV/checks/$n.log" 2>&1; echo "$n rc=$?" >> "$EV/checks/summary.txt"; }
run fmt_check cargo fmt -p pim-core -p pim-git -p pim-ladybug -p pim-owner -p pim-app --check
# Declared node checks
run command_outcome_contract cargo test --locked -p pim-owner --test command_outcome_contract
run owner_contract cargo test --locked -p pim-owner --test owner_contract
run query_snapshot_contract cargo test --locked -p pim-owner --test query_snapshot_contract
run query_app_contract cargo test --locked -p pim-app --test query_app_contract
# Regression
run full_core_git cargo test --locked -p pim-core -p pim-git
run full_pim_ladybug cargo test --locked -p pim-ladybug
run full_pim_owner cargo test --locked -p pim-owner
run full_pim_app cargo test --locked -p pim-app
run full_pim_cli cargo test --locked -p pim-cli
run clippy cargo clippy --locked -p pim-core -p pim-git -p pim-ladybug -p pim-owner -p pim-app --all-targets -- -D warnings
run workspace_check cargo check --locked --workspace --all-targets
shasum -a 256 "${FILES[@]}" > "$EV/tree-post.sha256"
find .repair-evidence .authority-evidence/command-journal .authority-evidence/native-materialization .authority-evidence/owner-client-outcomes/attempt-1 \
  .authority-evidence/baseline.json .authority-evidence/baseline-source.tar.gz \
  .authority-evidence/baseline-tracked.diff .authority-evidence/predecessor-evidence-manifest.json \
  -type f -print0 | sort -z | xargs -0 shasum -a 256 > "$EV/prior-evidence-post.sha256"
if [ -e .authority-evidence/fault-ledger.jsonl ]; then echo "fault_ledger present" >> "$EV/checks/summary.txt"; else echo "fault_ledger absent (no campaign)" >> "$EV/checks/summary.txt"; fi
