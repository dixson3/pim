**There is enough accepted evidence to begin controlled Momotron integration on macOS arm64 without finishing performance optimization.** There is not enough evidence to declare the current dirty checkout production-accepted. Use the existing packaged build as a pinned integration candidate, preserve the blocked work, and make Momotron’s actual persistence and recovery workflow the next gate.

I performed only file inspection, Git status and archive hashing; no edits, builds, native experiments or agents.

For references below, **A** means `/Users/james/workspace/dixson3/pim/docs/plans/ladybugdb-journal-authority/execution/attempts/`; **P** means `/Users/james/workspace/dixson3/pim-ladybugdb-option-b/`.

**What is already accepted**

- **Documents and bindings:** [documents-bindings#1 decision](</Users/james/workspace/dixson3/pim/docs/plans/ladybugdb-journal-authority/execution/attempts/product@documents-bindings#1/decision.json>) explicitly accepts the stage. Runner checks passed `journal_documents` **9/9** and `journal_authority_cli` **6/6**. The controller verified 26 artifact hashes and 37 changed-file hashes at acceptance. Broader Rust-suite, workspace, formatting and Clippy receipts also exist; they are distinct from runner-required checks.
- **Owner/client behavior:** [owner-client-outcomes#2 decision](</Users/james/workspace/dixson3/pim/docs/plans/ladybugdb-journal-authority/execution/attempts/product@owner-client-outcomes#2/decision.json>) accepts command outcomes **10/10**, owner contract **16/16**, snapshot contract **4/4**, and app-query contract **2/2**. Attempt #1’s failure was real: detached owners inherited another child’s pipe descriptors. The retry fixed descriptor inheritance, retained the original eight-client test’s strength, and added a regression with a failing negative control.
- **Materialization/recovery:** [native-materialization#1 decision](</Users/james/workspace/dixson3/pim/docs/plans/ladybugdb-journal-authority/execution/attempts/product@native-materialization#1/decision.json>) accepts materialization **16/16**, atomic store **15/15**, and format admission **20/20**. It covers Git authority, atomic applied-marker advancement, replay and isolated graph rebuild. Three deterministic SIGKILL tests ran; these are ordinary contract tests, **not the deferred native fault campaign**.

**Installed packages and usable artifacts**

The installed-package receipts under `A/product@documents-bindings#1/artifacts/evidence/packages/` report:

- `macos-arm64-installed-package-evidence.json`: **72/72**, using Node **24.20.0**, npm **12.2.2**, Python **3.12.16**.
- `linux-x86_64-installed-package-evidence.json`: **68/68**, under emulated amd64 Linux on XFS.

These exercised actual installed CLI, npm and wheel artifacts: Node creates a store; Python reads Node writes; CLI reads Python writes; Node reads CLI writes; concurrent writers produce unique IDs; independent stores remain isolated; all clients share one owner; receipts name authority heads; errors are structured; reads omit mutation receipts. Bundled-owner identity, tampering, missing manifests and wrong platforms were checked.

Existing macOS packages remain in [P/target/pim-packages/aarch64-apple-darwin](</Users/james/workspace/dixson3/pim-ladybugdb-option-b/target/pim-packages/aarch64-apple-darwin>):

| Artifact | SHA-256 prefix |
|---|---|
| `pim-cli-0.1.0-aarch64-apple-darwin.tar.gz` | `92be3ca6d3ffaa9d` |
| `dixson3-pim-node-0.1.0.tgz` | `cad23f6dc6bda554` |
| `pim-0.1.0-cp310-abi3-macosx_14_0_arm64.whl` | `16c69e2698898611` |

I hashed all three; they match the adjacent `platform-native-manifest.json`. That manifest records bundled owner protocol **3**, Ladybug **0.22.3**, storage version **49**, native release/ archive hashes, linkage and macOS **14+ arm64** requirements. Its native-member hashes agree with the installed receipt.

Linux archives remain in `P/.authority-evidence/documents-bindings/attempt-1/packages-linux/packages/`; I confirmed existence, not their hashes. The macOS receipt’s temporary installation `/tmp/pim-pk-aprf8t4f` no longer exists. These are therefore **available installable artifacts with prior execution evidence**, not a currently verified installation.

**Persistence, backup and hydration**

The evidence is stronger than simple CRUD, but its layers matter:

- `A/product@documents-bindings#1/artifacts/evidence/checks/full_core_git.log` records `exact_retry_after_lost_reply_and_restart_returns_frozen_receipt`.
- `.../full_pim_ladybug.log` records `verified_rebuild_repairs_a_damaged_graph_from_the_journal_only` and `incremental_import_rebuild_and_reference_agree_on_hidden_state`.
- `.../journal_documents.log` records exact-chain/request-history backup restoration, tamper/foreign-command/clobber refusals, and absent-destination failure atomicity.
- `.../journal_authority_cli.log` records real-process `owner_backup_and_restore_preserve_the_exact_chain` and one-import document freeze.

**Full authority backup and EDN are different contracts.** Authority backup preserves store identity, command chain and request history. Restoring while the original identity exists is refused; explicit `owner reconcile` after original loss is tested and documented in the stage result. EDN instance freeze/import preserves original events without restamping, but should not be represented as an equivalent full-authority backup.

Hydration has supporting tests: `full_pim_app.log` includes `f01_memory_freeze_reopen_export_reload`, definition instantiation, app import and restore tests; `full_pim_cli.log` includes `process_runs_through_owner`. This supports reconstructing PIM state from documents/journals. It does **not establish an exercised Momotron adapter lifecycle**.

The [Node API declaration](</Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-node/index.d.ts:136>) exposes document instantiate/freeze/restore and process `run-start`, `run-ready`, `run-show`, `run-claim`, `run-complete`, `run-fail`, returning CLI-equivalent data. `full_pim_node.log` records process trace and gate/run-switch parity. Momotron-consumable primitives exist; actual Momotron integration remains the missing consumer-level proof.

**What remains separate and unfinished**

1. **Missing parity target:** [performance-retirement#1 decision](</Users/james/workspace/dixson3/pim/docs/plans/ladybugdb-journal-authority/execution/attempts/product@performance-retirement#1/decision.json>) records exit 101 because `journal_authority_parity` does not exist. This is an acceptance implementation gap, not a parity mismatch.
2. **Native fault campaign:** none ran; no campaign ledger or campaign-budget consumption. Installed Node/Python packages also lack live pending-outcome fault injection.
3. **Performance:** no `metrics.json`, no frozen metrics. The 10k-node/20k-edge fixture exhausts the 64 MiB pool at command 119/370 with 8 MiB checkpoints, 163 with 16 MiB, and 157 with checkpoints disabled. Dynamic sizing/layout remedies remain unproven.
4. **Final verification/audit:** [plan.yaml:396](</Users/james/workspace/dixson3/pim/docs/plans/ladybugdb-journal-authority/plan.yaml:396>) requires `verify-all`, then independent acceptance. Accepted earlier stages do not satisfy these.
5. **Unaccepted modifications:** the blocked attempt preserves `CommandTooLarge` rejection, the 8 MiB checkpoint change, fixture and measurement harness. Package reruns and the rejection regression are unfinished. Earlier acceptance must not be transferred to this dirty tree.
6. **Platforms/documentation:** Linux evidence is emulated; no Linux Rust suites. Windows/Linux arm64 are refused. Overlayfs failed durable-journal admission. ADR/overview completion remains open.

**Minimum integration path**

Pin the existing macOS packages and manifests; install them into an isolated Momotron test environment. Preserve the checkout and blocked-stage evidence. Exercise a small disposable process through hydration, ready/claim/complete/fail, owner stop/restart, reopen, export/reload, and full-backup restoration with identity handling. Confirm Momotron correctly handles typed uncertain/pending outcomes without blindly resubmitting mutations.

Defer large-fixture optimization, dynamic sizing and layout redesign to separately scoped work. Do not promise a safe capacity from the failure counts. If Momotron’s representative workload hits memory limits, sizing becomes an integration requirement; otherwise, record the tested workload envelope and proceed with **controlled integration**, leaving final production acceptance explicitly open.
