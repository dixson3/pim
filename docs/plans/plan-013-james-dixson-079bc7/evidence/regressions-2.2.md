---
type: Evidence
okf_spec: OKF-PLAN
description: Issue 2.2. Valid current-format streams, identities and multi-app projections stay exact through the repaired admission and decode paths on both backends. #19, #20, #22 and other owners are unchanged.
---
# Issue 2.2: valid current-format regressions on both backends

## What is proven, and where

| Obligation | Evidence | Result |
| :-- | :-- | :-- |
| P1, P2, X1 and the seed families through fresh load (live), close/reopen and rebuild on SQLite and Git | H0 cells `{P1,P2,X1,I1,I2,G1,N1,F1}.main/{sqlite,git}/library/{live,reopen,rebuild}`, plus `P2.main/git/library/full-wal` | All shipped-pass in the post-reclassification report at `75e78a7` (`assets/validation/h0-transition/post-reclass-report.json`) |
| Exact pinned stream: identity, actor, timestamp, provenance and multiplicity, with cross-backend agreement | H0 `{P1,P2,X1}.main/{sqlite,git}/library/replay-exact` (`iotas_identical`, `cross_backend_*`) | All shipped-pass at `75e78a7` |
| Git sync schedules | H0 `{P2,X1}.main/git/library/sync:*` (8 cells) | All shipped-pass at `75e78a7` |
| **New:** the same exact stream through the repaired paths: SQLite `create_new`, then close and re-admission via `open_existing` (twice), warm rebuild, app `OpenMode::Existing`; Git full-WAL reopen, a snapshot per namespace, reopen via the snapshot, app `Existing`, and a valid WAL tail after the snapshot | `crates/pim-regression/tests/exact_stream_persistence.rs` (execute `1348367`). It checks exact iotas, per-namespace (multi-app) counts, birth ids, patch targets, and projections equal to the fresh SQLite load on both backends | 1/1. Added to the `check-h0.sh` harness selector |
| Scoped app/CLI/facade tests on the repaired boundaries, including valid stores still working | `safe_open_app` 6, `safe_open_cli` 4, `safe_open_facade` 2 (issue 1.2), plus the existing CLI/facade suites in the gate | Green (`evidence/admission-1.2.md`, `h0-transition.md`) |
| CLI and Rust-facade surfaces | H0 `{I1,G1,P1}.main/{sqlite,git}/cli/reopen` and `RF.main/{sqlite,git}/rust-facade/suite` | Shipped-pass at `75e78a7` |

Strict decoding admitted the whole pinned stream: the loader decodes it, and replay and admission use the shared closed shapes. No valid current-format record was refused.

## Not claimed

- Native Node or Python runtime cells remain `not-run`. The pim-py binding suite (17/17) runs in its own `uv` environment and is not H0 runtime certification.
- #19 and #20 write fencing, #22 snapshot fallback, and the D14–D16 owners are unchanged and not fixed incidentally.

Test identities, counts and source hashes for the final integrated revision are recorded under issue 3.2 (`evidence/implementation-validation.json`).
