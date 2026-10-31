# H0 regression coverage

**Bootstrap is not certification.** This page summarizes what the H0 bootstrap measured. A
`shipped-pass` cell means that an actual observation matched its oracle in this finite profile. It does not
certify a capability. Certification is the separate `pim-regression certify --profile` operation. Whole
current-format safety and accepted deletion semantics refuse today; only the narrow plan-013
`safe-opening-identity` profile (SQLite safe admission and unknown-field refusal) certifies.

Produced from a `pim-regression bootstrap` report by `tests/regression/gen-coverage.py`. The committed
machine-readable reports and command receipts are in the plan bundles:
`docs/plans/plan-012-james-dixson-d1af33/evidence/` (H0 delivery) and
`docs/plans/plan-013-james-dixson-079bc7/evidence/` (safe-opening transition).

## Totals

Bootstrap exit **0**: the profile is complete, every mandatory cell was evaluated, every cell
matched its expectation, and 27/27 runtime negative controls detected their violation.

| Semantic status | Cells |
| :-- | --: |
| `shipped-pass` | 90 |
| `measured-defect` | 1 |
| `accepted-unimplemented` | 3 |
| `unsupported` | 2 |
| `not-run` | 7 |

| Execution outcome | Cells |
| :-- | --: |
| `evaluated` | 93 |
| `setup-error` | 0 |
| `not-run` | 10 |

Required denominators: **103** enumerated cells; **93/93** mandatory cells
evaluated; **0** expectation mismatches. The 48-cell seed floor (8 cases × 2 backends ×
live/reopen/rebuild) is part of the mandatory set.

## Per family

| Family | Kind | Cells | Statuses | Owners |
| :-- | :-- | --: | :-- | :-- |
| I1 | seed | 8 | shipped-pass 8 | — |
| I2 | seed | 6 | shipped-pass 6 | — |
| G1 | seed | 8 | shipped-pass 8 | — |
| P1 | seed | 10 | shipped-pass 10 | — |
| P2 | seed | 13 | shipped-pass 13 | — |
| X1 | seed | 12 | shipped-pass 12 | — |
| N1 | seed | 6 | shipped-pass 6 | — |
| F1 | seed | 6 | shipped-pass 6 | — |
| G2 | calibration | 5 | shipped-pass 4, unsupported 1 | — |
| X2 | calibration | 5 | shipped-pass 4, unsupported 1 | — |
| A8 | accepted target guard | 5 | accepted-unimplemented 1, shipped-pass 4 | — |
| A9 | accepted target guard | 6 | accepted-unimplemented 2, shipped-pass 4 | — |
| D17 | defect record | 1 | shipped-pass 1 | #17 |
| D18 | defect record | 1 | shipped-pass 1 | #18 |
| D21 | defect record | 1 | shipped-pass 1 | #21 |
| D22 | defect record | 1 | measured-defect 1 | #22 |
| D14 | defect record | 1 | not-run 1 | #14 |
| D15 | defect record | 1 | not-run 1 | #15 |
| D16 | defect record | 1 | not-run 1 | #16 |
| D19 | defect record | 1 | not-run 1 | #19 |
| D20 | defect record | 1 | not-run 1 | #20 |
| RF | surface inventory | 4 | not-run 2, shipped-pass 2 | — |

## Exactly what is covered

| Backend | Surface | Evaluated stages |
| :-- | :-- | :-- |
| git | cli | reopen |
| git | library | full-wal, live, rebuild, recovery, reopen, replay-exact, sync:a-then-b, sync:b-then-a, sync:duplicate-exchange, sync:rejected-push-retry |
| git | rust-facade | suite |
| sqlite | cli | reopen |
| sqlite | library | admission, decode, live, rebuild, reopen, replay-exact |
| sqlite | rust-facade | suite |

- **Stages.** `live` is the load through `pim-app`. `reopen` comes after every handle is dropped, and checks the
  effective binding through `Context::enter_user` plus AppSpec-invalid writes. `rebuild` is a bare core
  `Store::rebuild`; on Git it is snapshot-plus-tail when P2 wrote a snapshot. `full-wal` is Git with no
  snapshot.
- **Exact-stream replay.** One captured valid stream spanning P1, P2 and X1 (28 iotas) is copied into fresh
  SQLite and Git journals, and identity is compared exactly. This is copied-journal replay, **not** SQLite sync.
- **Git schedules (P2/X1 only).** `a-then-b`, `b-then-a`, `duplicate-exchange` and `rejected-push-retry`.
  Each makes a claim about its recorded operations only; **no general convergence claim** is made.
- **CLI.** I1, G1 and P1 on both backends, using the built `pim` executable in fresh scrubbed processes.
- **rust-facade.** These are the existing `pim-node` Rust tests. On SQLite they include the older SQLite-only
  `Facade`; the Git scope is `verbs_roundtrip_git`. **This is not Node or Python runtime evidence.**
- **Not run in this profile.** Node addon and Python runtime cells. D14, D15, D16, D19 and D20 keep their
  plan-006 historical measurement and owner, and were not re-measured.

## Capability gaps and blocking owners

| Capability | H0 evidence | Blocking owners |
| :-- | :-- | :-- |
| Trusted admission of existing SQLite input | **Repaired (plan-013):** D17 and D18 shipped-pass (refused, files unchanged, no stamp). Bounded: no universal cross-process admission claim | — (#17, #18 repaired) |
| Lossless decode / identity preservation | **Repaired (plan-013):** D21 shipped-pass (unknown typed field refused at open, files unchanged). Outer facade envelope coercion excluded | — (#21 repaired); #47 facade boundary |
| Cold recovery from a corrupt snapshot | D22 measured (fatal although the WAL is intact) | #22 |
| Journal admission and sync promotion | D19, D20 historical (not re-measured) | #19, #20 |
| Stable edge identity under replay | D14 historical | #14 / #28 |
| Readiness under merged cycles | D15, D16 historical; N1 legitimate nonblocking cycle shipped-pass | #15, #16 |
| Participation does not satisfy prerequisites | A8 calibration shipped-pass; target accepted-unimplemented (no API) | plan-008 AD-1/3/8 → #39 |
| Tombstone is not completion | A9 target accepted-unimplemented (tombstone releases the dependent) | plan-009 INT-01/02 → #39, #34 |
| Generic writes enforcing cross-object rules | G2 target unsupported by design (ADR 0007 R4) | — (not an accepted target) |
| Cross-app links | X2 refusal calibration only; target unsupported | — (not accepted) |
| Native Node/Python runtime parity | not run | #10, #11, #12 |

Certification profiles in the manifest: `current-format-safety` (D17/D18/D21/D22) and `accepted-deletion-semantics`
(A9 target) **refuse**: D22 (#22) is still a measured defect. The narrow `safe-opening-identity` profile
(D17/D18/D21 only, plan-013) certifies; it is **not** whole current-format safety. This report does not close
#27 or #36, and the prerequisites of #40 are not waived.
