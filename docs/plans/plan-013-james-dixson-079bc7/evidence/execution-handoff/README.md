---
type: Evidence
okf_spec: OKF-PLAN
description: Parent root verification, intake-mirror close and planning-wisp burn readback at execution start.
---
# Execution handoff: root verification, mirror close and wisp burn

This record is additive. The pour receipts under `assets/execution-roles/` and the disclosures below are unchanged.

## What the parent verified (as reported by `pim-plan-safeopen`)

These are the parent's claims, not this executor's measurements:

- Live root `pim-mol-5u3` has `plan_dir` and the full origin fingerprint `9a39f7312e0a5ae88e23aa0a24ac320e22d6976d73e6a57ef83397dd02d18a91`, with external_ref #48.
- The stored and current plan fingerprints match, and resume state is `present`.
- The native pour IDs match the finalized role receipt (SHA `b81e2d4dbaf5f6f64ab5fb87b9acef5a27fa4d6a287bf8961f84c9b38133b1a1`), and all three evidence hashes match.
- Actual human gate `pim-mol-0sf` and wrapper `pim-mol-vzv` are both closed, with the installed resolver's reasons.
- Independent `pour_fidelity --strict` exited 0: 6/6 issues, 8/8 edges, 3/3 epics, 2/2 gates, native role check passed, and nothing duplicated, dropped or invented.

The parent authorized two actions: ordinary-close the intake mirror `pim-yck` only, and burn exactly `pim-wisp-ayt`.

## Actions taken by the executor, with readback

| Action | Exit | Readback |
| :-- | :-- | :-- |
| `bd close pim-yck` (ordinary close, mirror only) | 0 | `post-pim-yck.json`: closed, external_ref #48 retained, reason states this is a handoff and not product completion |
| `bd mol burn pim-wisp-ayt --force` | 0 | `burn-pim-wisp-ayt.txt`: 1 ephemeral issue deleted, no digest. `post-wisp.json`: not found |
| Root `pim-mol-5u3` | — | `post-root.json`: still open, #48 and origin stamp intact |

The pre-action state is in `pre-readback.json`.

## Disclosures carried forward

- The first pour script aborted before any side effect: `json-get` printed Python `False`, so the eligibility check refused. Nothing was created.
- In the second script, bash 3.2 has no associative arrays and failed after the three child epics and issue 1.1 were created. Work resumed from the retained create outputs, and no duplicates were made. The parent's fidelity check above found nothing duplicated.
