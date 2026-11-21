#!/usr/bin/env bash
# native-materialization#1 worker check run. Writes only under
# .authority-evidence/native-materialization/attempt-1 (EV).
set -u
cd /Users/james/workspace/dixson3/pim-ladybugdb-option-b
EV=.authority-evidence/native-materialization/attempt-1
mkdir -p "$EV/checks"
FILES=(Cargo.lock crates/pim-ladybug/Cargo.toml crates/pim-ladybug/src/envelope.rs
  crates/pim-ladybug/src/error.rs crates/pim-ladybug/src/repo.rs crates/pim-ladybug/src/schema.rs
  crates/pim-ladybug/src/store.rs crates/pim-ladybug/src/store/authority.rs
  crates/pim-ladybug/tests/atomic_store.rs crates/pim-ladybug/tests/format_admission.rs
  crates/pim-ladybug/tests/journal_materialization_contract.rs)
shasum -a 256 "${FILES[@]}" > "$EV/tree-pre.sha256"
uname -a > "$EV/uname.txt"; rustc -Vv > "$EV/rustc.txt"
# predecessor evidence
jq -r '.files | to_entries[] | "\(.value)  \(.key)"' .authority-evidence/predecessor-evidence-manifest.json \
  | shasum -a 256 -c - > "$EV/checks/predecessor_evidence.log" 2>&1; echo "predecessor_evidence rc=$?" > "$EV/checks/summary.txt"
run() { local n=$1; shift; "$@" > "$EV/checks/$n.log" 2>&1; echo "$n rc=$?" >> "$EV/checks/summary.txt"; }
run fmt_check cargo fmt -p pim-ladybug --check
run journal_materialization_contract cargo test --locked -p pim-ladybug --test journal_materialization_contract
run atomic_store cargo test --locked -p pim-ladybug --test atomic_store
run format_admission cargo test --locked -p pim-ladybug --test format_admission
run full_pim_ladybug cargo test --locked -p pim-ladybug
run full_core_git cargo test --locked -p pim-core -p pim-git
run clippy_ladybug_core_git cargo clippy --locked -p pim-ladybug -p pim-core -p pim-git --all-targets -- -D warnings
run workspace_check cargo check --locked --workspace --all-targets
shasum -a 256 "${FILES[@]}" > "$EV/tree-post.sha256"
if [ -e .authority-evidence/fault-ledger.jsonl ]; then echo "fault_ledger present" >> "$EV/checks/summary.txt"; else echo "fault_ledger absent (no campaign)" >> "$EV/checks/summary.txt"; fi
