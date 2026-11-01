---
type: Evidence
okf_spec: OKF-PLAN
description: Master-owned direct integration of the reviewed execute branch into main, exact-commit revalidation and publication; no formal land --apply.
---
# Direct delivery — plan-013

Authority: operator standing authorization for the agreed ordering, applied by the master after the planner's independent completion review (APPROVE, `reviews/completion-review.md`). This is a direct integration under the loosened delivery model, not a formal yf-plan `land --apply`; no landing receipt or FULL fidelity result is claimed.

## Commits

| Item | Value |
| :-- | :-- |
| Approved base | `60c1e5dacb1eb1971dd438306edd25eb89db540f` |
| Reviewed execute head | `720ac15d198ddb49db21ee8c1ef477b6a48af009` |
| Merge into main | `0ccd9638fd513d4fe8423c954225017d545589a0` |
| Integration hygiene commit | `ba2d6a00f6400b055cfb96bcdb5c8d1394fb52a3` |
| Published main = origin/main | `ba2d6a00f6400b055cfb96bcdb5c8d1394fb52a3` |

The hygiene commit changed only `crates/pim-regression/src/adversarial.rs` (new plan-013 code; `type Variant` alias) and `crates/pim-regression/tests/manifest_contract.rs` (pre-existing plan-012 harness test; `type Tamper` alias and `expect_err`). No assertion, predicate, oracle, fixture or production behaviour changed. `manifest_contract.rs` is not in the plan-012 frozen-source manifest. These were needed because `cargo clippy --workspace --all-targets -- -D warnings` failed on the merge commit; the reviewer's "clippy clean" was evidently measured without test targets.

A formatter rewrote `manifest_contract.rs` in the working tree after the commit (rustfmt-only, verified by regenerating from `HEAD` and comparing); the file was restored to the committed bytes before publication. Rustfmt conformance is not enforced in this repository and was already non-conforming at the base.

## Exact-commit validation at `ba2d6a0`

| Check | Result |
| :-- | :-- |
| `cargo test --workspace --all-targets` | 352 passed, 4 failed. All four are `crates/pim-regression/tests/surface_smoke.rs` tests that panic on unset `PIM_REGRESSION_PIM_BIN`; this design predates plan-013 (unchanged since `b1c6096`) and those tests run and pass under `scripts/check-h0.sh surfaces`. Disclosed, not fixed here. |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0 |
| `crates/pim-py` pytest | 17 passed |
| `bash scripts/check-h0.sh all` | exit 0; 103 cells, 93/93 mandatory evaluated, 0 mismatches, 0 setup errors; semantic: shipped-pass 90, measured-defect 1 (D22), accepted-unimplemented 3, unsupported 2, not-run 7; 72 forgery/regression controls behaved as expected; full `current-format-safety` certification still refuses (D22 only); narrow `safe-opening-identity` profile exit 0. |

Raw logs and SHA-256 sums: `assets/fixtures/direct-delivery-ba2d6a0/`.

## Scope delivered

- #17/#18: production SQLite existing/new admission split (`crates/pim-sqlite/src/admission.rs`, open-mode propagation through app/CLI/facade), bounded conservative refusal of unsupported sidecar states, tested WAL/SHM-without-rollback-journal subcase per operator decision ESC-004, hot rollback journal refused.
- #21: strict typed journal decoding for all Ops/Iota/Edge/ExternalRef across SQLite and Git consumers, free props and custom refs retained; generated Python schema/model refresh limited to the four authorized additions.
- H0: D17/D21 expectations transitioned after observing UnexpectedDefectPass under the old expectations; live D18 added; controls retargeted to D22, which remains a real defect.

Out of scope and unchanged: #47 facade coercion, #19/#20/#22, recovery/migration/locking, universal concurrency claims.
