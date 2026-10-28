---
type: Decision
okf_spec: OKF-PLAN
description: 'Operator accepted INT-01/INT-02 and REC-01–REC-12, rejected AD-8a; explicit-removal deletion direction accepted, safe reversible restore and production preview enforcement tracked separately.'
status: accepted
author: James Dixson
accepted: '2026-10-28'
---
# Accepted operator decisions — plan-009

## Authority and scope

This is the **current scoped decision authority** for the plan-009 deletion investigation. The operator saved the full-statement review, asked for its consequences, then explicitly requested follow-up tracking, reconciliation and commit.

**Accepted:** INT-01, INT-02 and REC-01–REC-12. **Rejected:** AD-8a. None of the 15 items in the saved review was deferred or unreviewed; D4 and D5 were not resolved by those selections. There were no comments or additional conditions in the saved form. The subsequent request explicitly requires follow-up on the lack of a safe reversible-restore guarantee and on otherwise unowned open questions.

Acceptance applies to the exact reviewed statements, including their limits and exceptions. It is not blanket acceptance of all evidence, unreviewed contract details, future implementation choices or a claim that all desired guarantees are already met. Accepted plan-008 separation of participation, visibility and completion remains in force. No production implementation or new plan execution is authorized here.

The [historical ADR](deletion-adr.md) and [decision package](decision-package.md) remain the original proposed investigation artifacts with a current-authority notice. Their historical proposed/unaccepted wording describes delivery-time status; this record controls the subsequent operator decisions.

## Exact input and provenance

- Source commit reviewed: `1a939eda2b43637d7548dcdefd4808ddafb2a471`.
- Saved at `2026-10-28T03:02:06.353274+00:00`; reconciled on 2026-10-28 UTC.
- Raw review SHA-256: `becae44e38e29a638255014212b6c226e3b8da5461d48a2b739a226091885b03`.
- Catalog SHA-256: `278bb4235d85aeb50bf81de61e6f6f5ecc24abb9aeacc381f745941f3f10ed58`.
- Catalog fingerprint: `746a52b36ebcc40ab3d0102d7aa97f9e180e6ee0f0f583bb7dfec700dc56a4fa`.
- Bundle-root files: `references/operator-review-record.json`, `references/operator-review-catalog.json`, `references/operator-reconciliation.json`.
- Original working input: repository path `docs/reviews/plan-009/review-record.json`.

The reviewer-name field was left blank. Authority is the saved review plus the operator's explicit subsequent instruction, not an authenticated browser signature. The raw JSON is preserved byte-for-byte, including its historical `repositoryApplied: false`; the separate reconciliation receipt records application. `implementationAuthorized` remains false.

The archived JSON contains every complete reviewed statement, title, source and choice. The table below identifies scope; it does not replace or shorten those normative statements.

## Decision register

| Item | Decision | Meaning and retained qualification |
| :-- | :-- | :-- |
| INT-01 | accept | Per-edge, birth-identified removals emitted by a previewed, enumerated deletion operation count as explicit, named, journaled removals under AD-8. |
| INT-02 | accept | Parent-propagated release may inherit its actual underlying named-removal/completion mechanism, including across namespaces. No arbitrary tombstone-only release is permitted. |
| AD-8a | reject | A node tombstone is not by itself removal of every incident edge. Accepted AD-8 is not amended this way. |
| REC-01 | accept | Select C's operation-named incident blocking-edge removal direction under confirmed INT-01, not the altered-setup C0 fallback. |
| REC-02 | accept | Do not adopt endpoint-derived liveness L as investigated. |
| REC-03 | accept | Tombstone is not successful completion or a standalone readiness-satisfaction mechanism; shipped readiness must change. |
| REC-04 | accept | Unremoved dependency/blocker/children edges remain constraints; authorize narrowly scoped dangling blocking-edge repair. Parent-role propagation is the explicit exception. |
| REC-05 | accept | Namespace-local atomicity, phased foreign work, replay-derived retry and current authority checks; local-view guards and the PR1-1j concurrent-restore exception remain limits. |
| REC-06 | accept | Strict default, explicitly requested partial mode, truthful unresolved effects and non-disclosure. |
| REC-07 | accept | Preserve nonblocking lineage and birth-identity addressability; deletion is not purge. |
| REC-08 | accept | Restore remains optional and cause-scoped with the stated race exception; irreversible-first is permitted, not selected as the release policy. |
| REC-09 | accept | Bind preview/apply to issued operation/node/mode, snapshot and authority; actual production enforcement remains to be designed. |
| REC-10 | accept | Retain surviving components by default; cancellation/cascade/replacement synchronization require explicit authority, and cancellation is not successful completion. |
| REC-11 | accept | Report root-deleted rather than silently choose a replacement walk root. |
| REC-12 | accept | Add operation/cause and deletion-manifest information. Shipped EdgeRemove already has birth-derived identity. |

## Consequences and consistency

INT-01 resolves the interpretation condition behind 29 of C's 265 binding model passes; it does not change any measured outcome or establish production correctness. INT-02 resolves the separate parent-propagation interpretation; zero frozen passes depended on it. The 275 assertions remain 265 binding plus ten measurements, and supplemental results remain separate.

INT-02 permits a computed readiness change in a foreign namespace without writing a record there when a parent's genuine underlying blockage is removed or completed. The child's parent edge need not itself be removed. This is not authority to mutate a foreign record or a waiver for any other unfinished prerequisite. A purely local-edge reading of AD-8 must be qualified accordingly.

The accepted direction intentionally differs from shipped tombstone-satisfaction behavior. It also refines the earlier broad preference to tombstone incident edges: blocking edges are removed explicitly where authorized, while lineage remains and unseen/unauthorized effects may remain unresolved. It remains consistent with the accepted stable assertion identity and non-task memory constraints.

## Restore is not yet a safe reversible guarantee

PR1-1j remains a real design limitation. A replica that has not observed a concurrent restore may retry deletion and leave an old-cause removal after merge: node live, edge removed, dependent potentially ready. Existing modeled restore/retry cannot recover that original relationship; explicit re-add creates a new identity.

Accepting REC-05 and REC-08 acknowledges those bounded clauses; it does **not** declare that exception fixed, waive the need to investigate a stronger guarantee, or authorize presenting restore as safely reversible. The operator explicitly requested that follow-up. A local active-operation check and convergent replay are not, by themselves, proof of safe concurrent reversal.

D4 remains undecided: irreversible-first versus restore-enabled delivery. Acceptance of optionality must not silently choose a shipping policy. Production restore needs an explicit supported guarantee and evidence boundary before any implementation is described as safe.

## Remaining work and deduplication

The open-issue inventory was checked before filing. Only two new scopes were needed; existing owners retain the others.

| Question | Owner | Disposition |
| :-- | :-- | :-- |
| Safe reversal under concurrent retry/restore; supported guarantee and D4 release choice | [#34](https://github.com/dixson3/pim/issues/34), bead `pim-3kg` | New explicit follow-up for PR1-1j; related to #28 implementation and #27 formats, not a duplicate general identity issue. |
| Production preview/apply integrity, freshness and mutation-time authority | [#35](https://github.com/dixson3/pim/issues/35), bead `pim-ibj` | New explicit owner; registry-model evidence is not production security/durability. No cryptographic scheme or encryption-plan expansion mandated. |
| D5 app-specific cancellation states/cascade rules | [#7](https://github.com/dixson3/pim/issues/7), with beads-app mapping in [#29](https://github.com/dixson3/pim/issues/29) | Added explicit obligations to both existing bodies. Defaults remain retain-all/no cascade; no app policy selected. #25/#8 consume the resulting semantics. |
| Whole-walk ownership, mixed-app completion and root-deleted scope | [#25](https://github.com/dixson3/pim/issues/25) | Already explicit; no duplicate issue. |
| Replacement synchronization and execution authority | [#8](https://github.com/dixson3/pim/issues/8) | Already explicit; no automatic topology repair. |
| Retention, anti-resurrection and physical purge | [#26](https://github.com/dixson3/pim/issues/26) | Already explicit; no purge authorized. |
| Format changes / stable-edge API implementation | [#27](https://github.com/dixson3/pim/issues/27) / [#28](https://github.com/dixson3/pim/issues/28) | Existing owners; consume accepted constraints and follow-up decisions. |
| Full consumer conformance / emulator | [#29](https://github.com/dixson3/pim/issues/29) / [#30](https://github.com/dixson3/pim/issues/30) | Remain open; no adapter-owned shadow semantics. |

#24 and tracker #33 remain closed as investigation delivered. The new issues are open and mapped, with discovered-from links to the #24 bead; no artificial blocking dependencies were added. The new restore follow-up does not automatically prevent #25 planning from proceeding with its unresolved boundary explicit. Plan-003 encryption remains untouched.

Final issue bodies and full-body verification receipts are retained under bundle-root `references/reconciliation-upstream/`. GitHub issue changes were authorized and published through the upstream skill; this reconciliation authorizes a local Git commit, not a Git push.
