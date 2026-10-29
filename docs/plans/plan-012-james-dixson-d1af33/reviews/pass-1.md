---
type: Review
okf_spec: OKF-PLAN
description: "APPROVE reading pass; three nonblocking clarifications on app-binding reload, replay modes and retained-suite selectors."
---
# Plan Red-Team: plan-012-james-dixson-d1af33

## Verdict: APPROVE
**Mode:** reading

Approval here is the red-team recommendation that the bounded plan may proceed to operator review. It does **not** accept P1–P3, approve execution, certify any capability, or authorize production repairs.

## Strengths

- **Scope is genuinely bounded.** #36 and #27 are explicitly partial, with implementation issues mapped to each contribution. The plan does not make completing #14–#22, migrations, BPMN, restore/purge or native-binding expansion prerequisites for establishing the harness.
- **Bootstrap is not correctness certification.** Separate execution outcomes and five semantic statuses prevent a reproduced defect from becoming a correctness pass. Mandatory coverage, unexpected-defect-pass handling, negative controls and a positive certifier control address several common false-green mechanisms.
- **The proposed implementation has credible existing seams.** Source inspection found actual journal replay, Store reconstruction, Git snapshot/tail and local-remote sync paths. Existing SQLite copied-iota tests demonstrate exact replay; Git sync tests demonstrate rejected-push/rebase/dedup schedules. This supports feasibility without claiming the new corpus has executed.
- **Identity handling is materially stronger than normalized projection equality alone.** Exact-stream replay preserves iotas, actors, timestamps and derived identities. Independent logical loads use explicit mappings rather than claiming historical identity continuity.
- **Backend and surface distinctions are honest.** SQLite copied-journal replay is not called transport sync; old SQLite-only facade coverage is distinguished from newer multi-backend Rust facade tests; neither constitutes Node/Python runtime proof.
- **Accepted semantics and shipped calibration are separated.** The reviewed plan-008 and plan-009 operator decisions support the treatment of participation and named-deletion targets as accepted but unimplemented. In particular, tombstone-only prerequisite release is not reclassified as desired behavior.
- **Protected-data boundaries are explicit.** The runner owns temporary stores, rejects existing-store destinations and path escapes, scrubs ambient store selection, and keeps injected raw-input probes distinct from valid-writer evidence.
- **Frozen evidence and explanation remain separate concerns.** Historical bundles are retained unchanged; new translations receive their own provenance. Overview changes require an impact assessment rather than automatic source re-pinning.

## Concerns

| # | Severity | Basis | Concern | Recommendation |
| :-- | :-- | :-- | :-- | :-- |
| C1 | medium | inferred: the mandatory-stage contract records AppSpec digests and observations but does not explicitly require a post-reopen operation demonstrating that the effective binding/spec was restored | Read-only projection equality can survive loss of application validation context. In the inspected source, `pim-app::Context::enter_user` resolves and attaches the effective spec; merely reopening a core Store is not equivalent. An adapter could therefore preserve data while unintentionally weakening the application-semantic meaning of a reload cell. This is a nonblocking test-design clarification, not a demonstrated implementation defect. | For at least one bound case per backend, require post-reopen effective namespace/app/spec verification and a known AppSpec-invalid operation that remains rejected without journal mutation. Record the effective spec, not only the fixture-supplied digest. Keep deliberately unbound N1 distinct. |
| C2 | low | inferred: the corpus contract requires valid captured-stream replay but also says a raw-iota injection adapter is “confined to negative fixtures” | The intended distinction is understandable, but the wording could make legitimate exact-stream replay appear prohibited or encourage an overly broad injection escape hatch. | Name separate modes: validated, unchanged replay of a captured valid stream; and deliberate malformed/raw injection confined to negative fixtures. Both remain scratch-only, with provenance and identity checks. |
| C3 | low | inferred: Issue 4.2 refers to existing cross-crate safety tests “listed in the corpus contract,” while that document identifies suite categories and some facade names rather than a complete command list | The existing-suite regression floor is less precise than the new harness targets. This does not undermine feasibility, but leaves the executor room to select a narrower suite than the reviewer expects. | Record exact package/test-target selectors for the retained journal, sync, app and facade suites in the execution recipe. Preserve the already-required missing-target and zero-selected-test failures. |

No high-severity or blocking findings were established. These inferred clarifications do not block the verdict.

## Measurements

Commands ran from `/Users/james/workspace/dixson3/pim`. The three commands below were executed in an `&&` chain under a 60-second tool timeout; the chain completed successfully.

| Check | Command | Exit | Note |
| :-- | :-- | --: | :-- |
| Plan document lint | `uv run /Users/james/.agents/skills/yf-plan/scripts/doc_lint.py --path docs/plans/plan-012-james-dixson-d1af33/plan.md --json` | 0 | PASS; zero errors and warnings. |
| Strict extraction | `uv run /Users/james/.agents/skills/yf-plan/scripts/plan_extract.py docs/plans/plan-012-james-dixson-d1af33 --json --strict` | 0 | Four epics, eight issues, seven dependency edges, three gates and seven criteria; zero unparsed/recovered entries. |
| Gate consistency | `uv run /Users/james/.agents/skills/yf-plan/scripts/gate_consistency.py docs/plans/plan-012-james-dixson-d1af33 --json` | 0 | PASS; no findings. |

Read-only source inspection included:

- `crates/pim-core/src/journal.rs`
- `crates/pim-sqlite/tests/journal.rs`
- `crates/pim-git/tests/journal.rs`
- `crates/pim-git/tests/sync.rs`
- `crates/pim-app/src/context.rs`
- `crates/pim-cli/tests/convenience_cli.rs`
- `crates/pim-node/tests/verbs_roundtrip.rs`
- Accepted plan-008 and plan-009 `design/operator-decisions.md`

This reading pass did **not** rerun runtime suites, reproduce D17/D21/D22, validate a generated report, or test new harness code. Investigator runtime results were treated as attributed evidence, not independent measurements by this reviewer. No investigation worktrees, real `.beads` databases or operator stores were accessed; no repository files were written.

## Missing

No approval-blocking omission was established for the stated partial scope.

Execution must still produce the actual enumerated manifest, per-assertion authority mappings, defect signatures, frozen-preservation receipts and evidence reports. Their absence before implementation is expected, not a failed criterion.

The exact bounded Git schedules and backend-stage labels must remain visible in those artifacts; the family count and minimum cell count alone are not semantic coverage.

## Gate Assessment

The policy gate is reachable and appropriately frontloaded:

- P1–P3 proposals already exist, so acceptance need not await an issue that the gate blocks.
- Issue 1.1 may inventory source and formats without declaring new policy accepted.
- Issue 1.2 and all implementation work depend on explicit acceptance.
- The linear implementation dependencies supply the schemas, corpus, adapters and classifier before the final surface and evidence work consumes them.

The file-existence test cannot establish consent. The plan correctly labels it `test_class: consent`, requires comparison with the actual routed operator answer and reviewed digests, and expressly prohibits automatic resolution from that test. This remains a procedural human boundary, not machine authentication.

Any substantive amendment to P1–P3 requires renewed review/acceptance; a general plan approval or authorization to study unknown results is insufficient. No gate authorizes choosing D4/D5, treating restore as safely reversible, or waiving production safety defects.

## Upstream Assessment

The preserved #36/#27 bodies support the proposed partial delivery: real-backend regression infrastructure and bounded current-format policy without a migration chain or universal repair program.

The plan preserves individual #14–#22 ownership and distinguishes historical evidence from fresh reproduction. Requiring fresh D17/D21/D22 companions while retaining explicit current-not-run records for the other defects is reasonable for this bootstrap scope. A mismatch or unexpected pass must trigger review rather than automatic closure.

#28/#39 capability implementation, #40/#41 prerequisites, consumer conformance and process-model work remain outside this plan. Neither successful bootstrap nor red-team approval releases those dependencies or certifies trusted import/sync/recovery.

## Resolutions

| Concern | Severity | Resolution | Actor | Status |
| :-- | :-- | :-- | :-- | :-- |
| C1 app binding after reopen | medium | Added post-reopen effective spec and invalid-write rejection with zero mutation in Issue 3.1 and corpus floor. Evidence: `rg -q 'effective namespace/app/spec restored' docs/plans/plan-012-james-dixson-d1af33/design/corpus-contract.md` exit 0. | main-session | resolved |
| C2 valid replay versus injection | low | Named separate validated captured-stream and malformed negative-injection modes. Evidence: `rg -q 'Two separate scratch-only stream modes' docs/plans/plan-012-james-dixson-d1af33/design/corpus-contract.md` exit 0. | main-session | resolved |
| C3 exact retained-suite selectors | low | Added four exact retained-suite commands and mode ownership; unmeasured suites remain execution obligations. Evidence: `rg -q 'cargo test --locked -p pim-core -p pim-app -p pim-formula' docs/plans/plan-012-james-dixson-d1af33/design/corpus-contract.md` exit 0. | main-session | resolved |

**Final status:** resolved; pass frozen. These are drafting clarifications, not claims that future tests already pass.
