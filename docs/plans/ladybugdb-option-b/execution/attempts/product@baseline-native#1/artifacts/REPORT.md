# baseline-native — report (attempt product:baseline-native#1)

Author: James Dixson (dixson3), MIT. Executed 2026-11-17 UTC on macOS arm64 (aarch64-apple-darwin).

## Outcome

- **Source capture.** `source` (`/Users/james/workspace/dixson3/pim`) and `repo` (`/Users/james/workspace/dixson3/pim-ladybugdb-option-b`) are distinct canonical git roots. The repo HEAD `1dcdd08` is an ancestor of source HEAD. Commits between them touch only the planning ledger. The import brought in 118 dirty product inputs: 78 modified, 8 deleted and 32 untracked files. They include the `apps/*.app.edn` + `apps/compat/*.toml` move, `pim-document/src/bundled.rs` and `docs/research/003-ladybugdb-backends`. After import, every tracked non-excluded file and every imported path hash-matched source (0 mismatches) before any test ran. Exclusions were deliberate and recorded: Incubator/ (31), the planning bundle/ledger, `.pi/` scheduler state and 28,200 generated clj-kondo/lsp cache files. No real stores and nothing git-ignored were captured. The source was only read. Post-check: imported bytes are unchanged, and source HEAD moved only through runner checkpoint commits to `execution/state.json`. See `source-capture.json`, `source-postcheck.json` and `capture_source.py`.
- **Fixture inventory.** `fixture-inventory.json` lists SHA-256 for 203 regression, oracle, fixture and example files across 15 roots. 11 of them are untracked in repo HEAD and were imported.
- **Tests before change** (receipts/): workspace 679 passed. The only failure is `pim-regression --test surface_smoke` (2 tests), which needs `PIM_REGRESSION_PIM_BIN`/`..._FACADE_RECEIPT` from `check-h0.sh`. It was triaged individually and passes 5/5 under `scripts/check-h0.sh all`, which itself passes. Node/Python `binding-parity.sh` passes 15 steps and `doc-parity.sh` passes 44 steps. The known D17/D18/D21 defects are expected-refusal profiles in H0.
- **Performance baseline** (`baseline.json#performance_baseline`, `baseline-measurements/`, harness `baseline-bench/`): SQLite + Rust reference on a deterministic 10,000-node / 20,000-edge issue-app history (42,000 iotas, seed 0x5eed0b2026):

  | Measurement | Result |
  | --- | --- |
  | Cold open + replay | 118 ms |
  | Rebuild p50 | 74 ms (MemoryJournal: 31 ms) |
  | Point lookup | 0.11 µs/op |
  | Adjacency | 0.35 µs/op |
  | Full-namespace readiness | in `measure-a.json` |
  | Single-mutation append p50 / p95 | 9.8 / 10.3 ms |
  | Peak RSS | ~193 MB |
  | Idle three-store aggregate RSS | 247 MB |

  These are single runs and support no speed claim. The fixture generator is fixed so the later Ladybug run can replay the identical shape.
- **Immutable native engine.** `crates/pim-ladybug`, a workspace member, pins `lbug =0.22.3` → LadybugDB release `v0.22.3` (commit `6a3e04a8…`). `.cargo/config.toml` forces `LBUG_VERSION`/`LBUG_LINUX_VARIANT`. `build.rs` refuses unpinned builds and library-selecting overrides; negative receipts are in `receipts/native-guard-negative.log`. Every `Engine` constructor runs `native::verify_linked()`, which refuses mutable `latest`, a CI run, external or source libraries, wrong storage versions and unsupported targets. The lock records release-asset and `liblbug.a`/header SHA-256 for macOS arm64 and Linux x86_64 (compat). The linked archive `540a316e…` matches the lock. Reported storage version: 49. The engine is statically linked.
- **Scaffold.** It contains only the `PimStoreMeta` metadata table at schema version 0, marked non-admissible, plus in-memory and new-persistent construction. Existing paths are refused unchanged. Transactions use explicit commit/rollback and keep the original error. Physical PIM schema and safe-open are left to `ladybug-store`.

## Checks

| Check | Result |
| --- | --- |
| `cargo test --locked -p pim-ladybug --test native_artifact` | 11 passed |
| `cargo test --locked -p pim-core` | pass |
| clippy `-D warnings` / fmt (pim-ladybug) | pass |
| Post-change workspace | 690 passed; only the triaged surface_smoke precondition |

## Findings / residual risks

1. In the same process, a second read-write `Database` on an owned path is **not** refused by the native lock. A canary test covers this. The owner-runtime lifetime lock must exclude in-process duplicates.
2. The macOS test binaries link Homebrew OpenSSL 4 dynamically. Packaging must address this.
3. Archive checksums are enforced by the test/packaging gate, not by `cargo build` alone, because build-script ordering between lbug and pim-ladybug is not guaranteed.
4. Linux x86_64 has not been built or run here. Its checksums come from the release asset only.
5. Bindings do not link the engine yet.

## Product changes in repo (uncommitted)

The repo has these changes: `Cargo.toml` (+member) and `Cargo.lock` (new packages only, no version changes to existing ones). It also has the new `.cargo/config.toml` and `crates/pim-ladybug/**`. See `pim-ladybug-scaffold.patch` and `.sha256`. These sit on top of the imported source state. Nothing was committed or pushed.

Overview disposition: no change to `docs/overview/`. pim-ladybug is an unwired scaffold, SQLite remains the shipped backend, and ADRs are unchanged.
