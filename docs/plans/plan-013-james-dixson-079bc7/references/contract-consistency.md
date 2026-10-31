---
type: Reference
okf_spec: OKF-PLAN
description: The repair implements accepted bounded P1 refusal and identity requirements without amending policy, lifecycle ADRs or recovery ownership.
---
# SPEC and contract consistency

There is no repo-root SPEC.md, CHANGE-VALIDATION.md or DRIFT-CHECK.md at the published baseline. Relevant authority is the accepted bounded current-format contract, journal/identity ADRs and actual code/tests, not a YF product-spec or trigger-eval suite. The installed plan skill is used for bundle checks only.

## Accepted policy

Read `docs/regression/current-format-contract.md` in full. Its acceptance receipt records the exact operator answer “Accept P1–P3 as written (Recommended)”, separately from H0 plan approval. Proposal SHA-256 is `3849f383a4fe5167b86ffac09fab66954f3349e7fb5cc826cfb39073d0aba72d`; companion profile SHA-256 `cef864e4630b7e1c0cfc020e9f15f7f9c04d15cdf7d01e525de0369039afe165`. This is historical authority, not acceptance of new plan-013 content.

Load-bearing exact P1 text:

> 3. No backward-read compatibility, conversion chain, forward migration or mixed-version writer promise is required. Safe refusal is a valid intended result. No auto-stamp or rewrite of an unrecognized store is authorized.
>
> 4. Preserve exact retained identities, hashes and lineage. A decoder that drops identity-bearing unknown fields and recomputes a different hash has not preserved the record. In the bounded fixture loader, unknown schema fields and unsupported encodings are rejected before invoking backend creation or writes; no lossy best-effort fallback.
>
> 5. A future backend repair must prove refusal before mutation of the protected target's authoritative bytes/references. This plan measures current behavior in disposable copies and labels violations with their existing defect owner. It does not promise transactional admission for current backends.

P2 requires reloadable semantic equivalence and explicit distinctions between replay, snapshot fallback, inference and measurements. P3 separates bootstrap from all-shipped-pass certification. Plan-013 keeps those meanings. Existing policy text is not edited; only its current implementation-gap explanations may be updated after repair.

| Authority / source | Repair mapping | Unchanged boundary |
| :-- | :-- | :-- |
| P1.1–P1.3, P1.5; `pim-sqlite/src/lib.rs` open/init; app OpenMode | C1–C3 / issues 1.1–1.2 | No migration or operator-store adoption; sidecar/concurrency resolution must not waive authoritative-byte preservation |
| P1.4; ADR 0002; `pim-core/src/model.rs` canonical_bytes/content_id | C4–C5 / issue 2.1 | No hash algorithm change, no universal patch rehash; arbitrary app props remain extensible |
| P2; journal-is-truth; `Store::rebuild` staged projection | C5, C8 / issue 2.2 | No #22 snapshot-fallback repair or #19/#20 journal admission/sync fence |
| P3; H0 oracle/evidence/control contracts | C6–C7 / issue 3.1 | D22 and all unfixed owner gaps remain explicit; historical evidence immutable |
| Accepted plan-008/009 and stable-edge direction | C5 / issue 2.2 | No participation/completion/deletion/edge API implementation or ADR amendment |
| Current `docs/overview/overview.md` pinned explanatory baseline | C8 / issue 3.2 | Planning changes no shipped claim. Implementation must update sourced claims or retain an explicit no-change rationale. |

## Overview planning disposition

The existing overview was read: it distinguishes shipped, accepted-unimplemented and proposed behavior and explicitly disclaims all replay/concurrency defects being solved. Drafting this plan does not change implementation or an ADR, so no current overview pin, content or diagram is changed now. The execution task re-assesses after real repair and must preserve residual recovery/identity/input-validation limits. A narrow safe-opening repair is not general import/sync/recovery certification.
