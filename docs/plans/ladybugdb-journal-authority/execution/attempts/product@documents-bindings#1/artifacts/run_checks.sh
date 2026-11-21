#!/usr/bin/env bash
# documents-bindings#1 worker check run. Writes only under
# .authority-evidence/documents-bindings/attempt-1/checks.
set -u
cd /Users/james/workspace/dixson3/pim-ladybugdb-option-b
EV=.authority-evidence/documents-bindings/attempt-1
mkdir -p "$EV/checks"
: > "$EV/checks/summary.txt"
run() { local n=$1; shift; "$@" > "$EV/checks/$n.log" 2>&1; echo "$n rc=$?" >> "$EV/checks/summary.txt"; }
jq -r '.files | to_entries[] | "\(.value)  \(.key)"' .authority-evidence/predecessor-evidence-manifest.json \
  | shasum -a 256 -c - > "$EV/checks/predecessor_evidence.log" 2>&1; echo "predecessor_evidence rc=$?" >> "$EV/checks/summary.txt"
run fmt_check cargo fmt -p pim-core -p pim-git -p pim-ladybug -p pim-owner -p pim-app -p pim-cli -p pim-node -p pim-py --check
run journal_documents cargo test --locked -p pim-app --test journal_documents
run journal_authority_cli cargo test --locked -p pim-cli --test journal_authority_cli
run full_core_git cargo test --locked -p pim-core -p pim-git
run full_pim_ladybug cargo test --locked -p pim-ladybug
run full_pim_owner cargo test --locked -p pim-owner
run full_pim_app cargo test --locked -p pim-app
run full_pim_cli cargo test --locked -p pim-cli
run full_pim_node cargo test --locked -p pim-node
run clippy cargo clippy --locked -p pim-core -p pim-git -p pim-ladybug -p pim-owner -p pim-app -p pim-cli -p pim-node -p pim-py --all-targets -- -D warnings
run workspace_check cargo check --locked --workspace --all-targets
if [ -e .authority-evidence/fault-ledger.jsonl ]; then echo "fault_ledger present" >> "$EV/checks/summary.txt"; else echo "fault_ledger absent (no campaign)" >> "$EV/checks/summary.txt"; fi
