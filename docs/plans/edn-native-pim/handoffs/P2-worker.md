# P2 worker prompt — load PIM EDN definitions into the in-memory runtime (pim-pan.3)

You are the **P2 implementation worker**, launched through acpx by the Opus plan-controller `pim-edn-plan-controller`. The controller supervises you synchronously, reviews your diff, runs its own checks and owns all bookkeeping. Work in `/Users/james/workspace/dixson3/pim` (branch `main`). Read `AGENTS.md` first.

**Working-tree state you inherit (do not reset or commit it):** P1 is complete and reviewed, but intentionally **uncommitted**. That covers `crates/pim-document/**` (untracked), the root `Cargo.toml` members line and `Cargo.lock`. An untracked `.pi/` directory is unrelated; leave it alone. Build on the P1 crate and do not rewrite it. If you find a P1 defect that blocks P2, fix it minimally and report it separately.

## Required reading

- `docs/plans/edn-native-pim/plan.md` (sections P2 and P3), `evidence/P0.md` and `evidence/P1.md` (P2 handoff).
- `contracts.md`: these clauses are normative for P2.
  - **C4.2–C4.8** (alias carriers, derived alias map, replica per writer session, determinism)
  - **C5.1–C5.4** (roles; `instantiate` only into an empty destination; `role_mismatch`; `destination_not_empty`)
  - **C6.4** (pinning via existing `import_spec` + `bind` + `stamp_props`)
  - **C9.2–C9.5** (single namespace; admission order; private store published only on success; `predict_create_ids` immediately before `apply`; error location by replay on a scratch clone)
  - **§L.4**
  - **§D** (core passthrough codes and surface mapping)
  - **§H P2**
- `fixture-matrix.md`: every `ready-P2` row. These are F-01 P2 rows (instantiate, `_config` closure, 13 user iotas, readiness, alias resolution, default-replica versus injected-replica ids, `destination_not_empty`), F-02/F-03 P2 rows, N-27, N-28, N-29 and N-39.
- The P1 public API in `crates/pim-document/src/lib.rs`: `compile_definition`, `AppCatalog`, `Compiled::plan`, `Plan::{create_mutations, mutations, steps, ns}` and `ResolvedApp`.
- `crates/pim-app/src/config.rs` (`import_spec`, `bind`, `write`, `stamp_props`, `fold`, `config_spec`), `store.rs` (`Opened`, `with_store!`), `context.rs`, `appcmd.rs` and `builtins/`. Also `crates/pim-core/src/store.rs` (`Store::apply`, `predict_create_ids`, `set_appspec`) and `journal.rs` (`MemoryJournal`).
- The P0 oracle `docs/plans/edn-native-pim/probes/issue-plan-oracle/` for the expected iota order and ready sets.

## Deliverable

1. **`pim-app` document glue** (new module, for example `crates/pim-app/src/document.rs`), shared by CLI and bindings. The `pim-document` crate must stay free of `pim-app`.
   - `instantiate(bytes_or_compiled, &AppCatalog, InstantiateOptions { actor, replica: Option<String> }) -> Result<Instance, …>`
   - Admission order (C9.3):
     1. In a **fresh private** `Store<MemoryJournal>`, run `_config` `import_spec` with the resolved app's exact bytes, then `bind` the namespace, under the config spec.
     2. `set_appspec` to the bound app spec.
     3. `predict_create_ids` on `plan.create_mutations()`, then **immediately** one `Store::apply` of `plan.mutations(&ids)`.
     4. Publish the instance only on success; discard it on any error.
   - Every create is stamped `app`/`app_hash` exactly as `pim-app`'s existing writes are. Use the existing stamping, or prove the props are byte-identical.
   - **Replica (C4.7):** the default is a fresh `pim-doc-<uuid-v4>`-style id per writer session; an injected replica is honoured (tests). Generating it is an ordinary choice. Prefer no heavy new dependency, and justify any you add. Identical replica plus identical inputs must give identical ids.
   - **Errors (C9.5, §D):** if the apply fails, locate the first failing declaration by replaying the plan mutation-by-mutation on a scratch clone, and report the core code/`rule` with that declaration's span and alias. Wrong role is `role_mismatch` (N-39). Instantiating into a non-empty destination is `destination_not_empty` with the destination unchanged. Make **repeat-load behaviour explicit and tested**.
   - `Instance` exposes the store (or a safe view), namespace, resolved app, compiled semantic/source hashes, and a **derived** alias→id map (C4.3: fold `pim-alias:` labels and `pim-alias` edge props from the store; never trust the plan). Also `ambiguous_alias` detection.
   - Distinguish `instantiate` from `resume` in the public API. `resume` may return an explicit `unsupported` until P3; do not fake it.
2. **In-memory app dispatch (K-7, §H P2).** Add `Opened::Memory(Store<MemoryJournal>)`, or an equivalent minimal path, so that the issue app's existing dispatch (the `ready` builtin, `claim`, `close`) can run against an in-memory instance through the same code paths as SQLite/Git. Update `with_store!`, `set_spec` and `backend` consistently, and keep the SQLite/Git behaviour unchanged. P2 needs **readiness** through the app's enabled builtin. `claim`/`close` surfaces belong to P3, but they must not be broken by the new variant.
3. **Tests**, in `pim-app` or a new integration test, deterministic and asserting exact values:
   - Every `ready-P2` matrix row. For F-01:
     - `_config` closure: one `appspec` node with exact props and hash, plus one active binding;
     - exactly **13** user iotas in the pinned order;
     - every create stamped `app`/`app_hash`, with `status=open`;
     - ready = {choose-engine, e1, research} via the issue app's readiness builtin;
     - the 4 node aliases and 4 edge aliases resolve to the applied ids;
     - default replicas give different ids, while the same injected replica gives equal ids;
     - F-02 and F-03 give ids equal to F-01 under the same replica;
     - `destination_not_empty` leaves the destination unchanged.
   - N-27 (`conflict` at the `b-needs-a` declaration @ 7:5), N-28 (`appspec_violation`/`unknown_status` @ 4:5, alias `research`) and N-29 (`missing_required_prop` @ 4:5), each with a **fresh destination still empty** (zero partial writes). N-39 gives `role_mismatch` @ 3:46.
   - **Equivalence with an existing input path (plan P2 acceptance):** build the same issue plan through an existing non-EDN path, such as the existing formula TOML pour (`pim-formula`) where representable, or the existing `pim-app` create/dep write operations. Show the **same app behaviour**: the same kinds, edge types and directions, props and ready-set evolution. Birth ids need not be equal. State which path you used and any representational gap.
   - Property-bearing edges (the `reason` on `decision-input`) are visible through public queries.

## Validation you must run and report

- `cargo fmt -p pim-document -p pim-app --check` (and `cargo fmt --all --check`; note that the pre-existing `crates/pim-regression` drift is a known baseline failure, not yours)
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test -p pim-document -p pim-app`
- `cargo test -p pim-cli` (the dispatch change touches the CLI's shared code)
- `cargo build --workspace`

If the Node or Python bindings compile against `Opened`, build them as part of `--workspace` and report the result.

## Ownership and prohibitions

- You own `crates/pim-app/**`, `crates/pim-document/**` (minimal P1 fixes only) and the resulting `Cargo.toml`/`Cargo.lock` changes. Touch `crates/pim-cli`, `pim-node` or `pim-py` only where the `Opened` change forces a compile fix. Do not touch `crates/pim-core` unless something is impossible otherwise; if so, stop and report it first.
- **Do not** `git add`, commit, stash, reset, branch or push. Do not update beads, `plan.md`, `log.md`, `handoffs/` or `evidence/`. Do not launch agents or acpx sessions.
- **Not in P2:** instance `.edn` documents, locking, `resume`, `update`, `edit`, a CLI command surface (P3); SQLite freeze/restore (P4); `:app-definition` (P5); process execution or shipping `apps/process.toml` (P6); Momotron (P7). Do not change serde_json features (B-10) or any persistence format.

## Return format

1. Changed and added files.
2. Public API summary for P3.
3. Commands with exit statuses and test counts.
4. A coverage table: each `ready-P2` row mapped to its test and pass.
5. Interpretations and choices, including the replica generator and the equivalence path.
6. Residual gaps and P3 notes.
