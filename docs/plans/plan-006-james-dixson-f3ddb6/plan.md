---
type: Plan
okf_spec: OKF-PLAN
description: Design-only lifecycle and edge-identity investigation with proposed ADRs
  and reproducible probes, leaving shipped behavior unchanged.
id: plan-006-james-dixson-f3ddb6
author: james-dixson
created: '2026-10-25'
status: executing
deliverable_class: standard
fingerprint: abdf60d6b2390184c0864c985f5dd8764f650971582bc15b2f5abcf0ee6f9895
epic: pim-mol-p9j
---
# Plan: Memory lifecycle and edge identity — design and probes

**ID:** plan-006-james-dixson-f3ddb6
**Author:** james-dixson
**Created:** 2026-10-25
**Status:** executing
**Deliverable-class:** standard
**Epic:** pim-mol-p9j
**Fingerprint:** abdf60d6b2390184c0864c985f5dd8764f650971582bc15b2f5abcf0ee6f9895

## Objective

Investigate #7's lifecycle and edge-identity alternatives and deliver proposed ADRs, explicit query/readiness/history policies, merge and migration contracts, and reproducible executable evidence. Keep shipped behavior unchanged. This plan authorizes investigation only; architecture acceptance and implementation require separate operator decisions.

## Motivation

pim currently gives core closed precedence over app workflow state, treats tombstoned blockers as satisfied, and removes deleted edges from current traversal. The operator wants memory to remain followable and auditable while optionally excluded from normal views, without treating guidance retirement, claim retraction or hidden unfinished work as issue completion. A vocabulary rename would not resolve these semantic differences.

The operator chose **design and probes only** and **excluded unfinished work still blocks** as the starting hypothesis. Stable edge-instance identity is a preference to test, not an approved API. See [decision authority](references/decision-authority.md).

## Upstream Issues

| Issue | Title | Disposition | Notes | Resolved By |
| :-- | :-- | :-- | :-- | :-- |
| #7 | Separate memory participation and persistence lifecycle from app workflow states | partial | Deliver design/evidence only; all production migration/API work remains deferred and #7 stays open | 5.2 |

## Investigation Findings

- [EXP-001 — Lifecycle](findings/exp-001-lifecycle.md): 92 existing tests passed and a disposable SQLite probe confirmed deferred blockers, tombstone satisfaction, edge removal and status-filter disagreement. No universal archive/restore primitive exists. Mixed-app readiness currently uses one supplied AppSpec; destination-specific interpretation needs investigation.
- [EXP-002 — Compatibility](findings/exp-002-compatibility.md): 54 core tests passed, overlapping EXP-001. Birth hashing, unchecked replay versus local validation, backend formats and native low-level surfaces require independent compatibility evidence. A possible stale incoming-index effect under same-ID endpoint replacement remains **unverified**, not a confirmed bug.
- Production baseline: `60e5caa7bec392181b6ba0d8d23f214d8528a48d`. Investigators worked from planning commit `301d7b9`; production source was unchanged. Planning measurements are not substitute execution deliverables: persist their reproducers and measure again.

## Approach

### Scope and authority

Use state machines, guards and query policies, not a required monadic abstraction. Distinguish existence/deletion, default participation and app workflow analytically without assuming three stored fields. Compare:

1. App-only domain state with declarative default views.
2. Orthogonal reversible participation on nodes and, if justified, edges.
3. Derived participation with explicit overrides.

For each, compare shared replicated policy with local/personal filtering. Define AppSpec version changes, derivation precedence, override clearing and unbound namespace behavior. Reject a universal primitive if evidence does not justify it.

Complete lifecycle investigation **before** evaluating an edge-identity recommendation. Then compare fresh replacement IDs, stable birth/instance IDs and relation-key IDs. Preserve independent parallel assertions and citations. Endpoint/type immutability is a question, not an approved restriction. Define whole-map/per-property updates, key removal versus null, restore payload ownership, presence versus participation, and conflicting operations.

No changes to `crates/**/src/**`, shipped `apps/*.toml`, public schemas, workspace manifests, shipped operation variants or existing journals are allowed. Probes live in this bundle's `probes/`, with their own Cargo manifest/lock and `[workspace]` boundary; path dependencies may reference unchanged local crates. Generated stores/build output stay in temporary locations. No operator store is opened. Root Cargo.lock must not change. Issue 1.2 supplies `probes/run.sh`: accept exactly one named test target, resolve its sibling manifest, create a fresh store/fixture-output directory with `mktemp -d` on every run, set CARGO_TARGET_DIR from `PIM_PROBES_TARGET_DIR` when provided (must resolve outside the checkout; otherwise reject) or default to a fresh `mktemp -d`, print the selected target mode so evidence records it, run `cargo test --locked --manifest-path ... --test "$1" -- --nocapture`, and preserve the test exit while an EXIT trap removes temporary output. Fixture creation and lock generation are separate recorded setup steps. The wrapper must reject unknown targets and propagate failures; negative controls verify both. Workspace and binding-parity validation runs in a disposable copy of the exact execution source, without a shared target-dir override, so the unchanged binding recipe's `target/debug/pim` and addon-path assumptions hold. Record copy provenance, before/after lock hashes and cleanup; never alter the shipped recipe. Tests that expose bugs record them as follow-up work, not permission to fix production code.

#8 gate redesign, #9 portability redesign, plan-003 encryption, external resolver implementation and skill changes are out of scope. Preserve unrestricted cross-namespace edges, tenant isolation, local-write-only triggers and ADR0013's inert pointer boundary. No automatic reference retrieval during apply/fold/rebuild/sync.

### Evidence and deliverables

All output paths below are relative to this plan directory. Proposed ADRs stay in `design/`; they do not amend the accepted ADR index during this plan. Record relevant provisions of ADR0002/0003/0004/0009/0012/0013 and architecture in `design/grounding.md`, identifying reuse and proposed partial supersession. ADRs distinguish current behavior, recommended future contract, implementation status, unresolved alternatives and operator approval provenance. Do not invent accepted decisions from shipped behavior. This follows the grounding direction in [decision authority](references/decision-authority.md), without modifying yf tooling.

Two evidence layers:

- **Baseline characterization:** assertions against unchanged real pim APIs/CLI and SQLite/Git fixtures, including current undesirable behavior. Persist exact operations, expected results and commands. All passing assertions must report a nonzero case count.
- **Candidate models:** isolated executable reference models with deterministic fixtures and permutations. Label every result as a model result; these cannot certify production backends or a nonexistent future client. A rejected alternative may have expected counterexamples. Compare each candidate against the same scenarios and publish failures, not just the preferred alternative's successes.

The policy matrix covers default list/search, explicit-ID inspection, normal and historical traversal, readiness candidacy, dependency satisfaction, mutation permissions and audit access. Cross every relevant domain state with participation/existence conditions; include task/epic/gate, guidance lineage, claim/source/evidence, incident edges, independent edge exclusion, missing targets, all dependency/parent/children roles, mixed-app/cross-namespace/tenant and unbound scopes. Include closed-but-blocked explanation behavior. The matrix may mark a combination invalid but must explain its guard.

Compatibility evidence freezes exact legacy bytes and IDs; never rewrites creation iotas or equates historical Close with archive. Cover core schema, SQLite version, Git chunks/WAL/snapshots, closed Op decoding, unknown operations/fields, CLI envelopes, shared versus legacy native queries and generated Python models. Current/current behavior is measured on real backends; future reader/writer behavior is explicitly a model/proposal unless an actual isolated candidate exists. Record refusal timing and partial-write risks. Native extension tests must use the repository's actual build recipe, not assume bare pytest installs the extension.

![Design investigation sequence](diagrams/decision-sequence.png)

### Completion boundary

Delivery means an independently reviewed **proposed** decision package with reproducible evidence and explicit limitations. ADR acceptance is deliberately not a completion requirement: operator rejection or requested revisions cannot be silently converted to acceptance. Submit the package for a separate decision after delivery; implementation gets its own plan. Issue #7 remains open with the implementation remainder recorded. No upstream mutation without operator authorization through the upstream skill.

## Epics

### Epic 1: Baseline and decision grounding

- Issue 1.1: Write `design/grounding.md` and `design/scenario-matrix.md`, capturing accepted ADR provisions and stable scenario IDs for the policy axes above.
  - Record source commit/path/line evidence, operator decisions versus hypotheses, app-by-app examples, proposed amendments and the exact out-of-scope boundaries. Derive stable requirement IDs `LC-01` onward and `EI-01` onward; classify each as baseline, candidate invariant or decision question.
  - Discharges SC1.
- Issue 1.2: Create `probes/run.sh`, `probes/Cargo.toml`, `probes/Cargo.lock`, `probes/tests/baseline.rs`, `probes/fixtures/` and `evidence/baseline.md` for assertion-based characterization of current behavior.
  - depends-on: 1.1
  - Reproduce deferred blockers, tombstone release, retained node inspection, edge disappearance, property/status disagreement, mixed-app readiness, same-ID endpoint index behavior, cross-namespace edges under tenant views, local triggers and rebuild without side effects. Use real SQLite/Git where persistence matters; freeze operation bytes and birth IDs. Record measured behavior, including counterexamples, without correcting it. Document isolated-store setup and cleanup.
  - Discharges SC2.

### Epic 2: Lifecycle alternatives

- Issue 2.1: Implement isolated reference models for all three lifecycle alternatives in `probes/tests/lifecycle_models.rs`; publish `evidence/lifecycle.md` with common scenario results and counterexamples.
  - depends-on: 1.2
  - Model hide/restore independently from workflow, node/edge participation, deleted/missing endpoints, every readiness role, mixed apps and raw namespaces, default/history views, shared/local policy and AppSpec changes. Test excluded unfinished work still blocking and explicit historical followability; report alternatives that cannot meet those invariants. Include deterministic permutations and duplicated/stale/equal-clock events. State that models do not add production operations.
  - Discharges SC3.
- Issue 2.2: Write `design/lifecycle-adr.md` and `design/policy-matrix.md` as a proposed lifecycle recommendation grounded in 2.1.
  - depends-on: 2.1
  - Compare all alternatives, state transition guards and query/inference/readiness policies; explain field placement and replication or their absence. Distinguish deletion, physical erasure, retention, restoration and app deprecation. Record falsifying evidence, unresolved choices, consequences and proposed partial supersession; mark lifecycle investigation complete only when all scenario dispositions are explicit. Do not mark the ADR accepted.
  - Discharges SC1, SC3.

### Epic 3: Edge identity after lifecycle investigation

- Issue 3.1: Compare all three identity strategies in `probes/tests/edge_models.rs` and `evidence/edge-identity.md` using lifecycle findings.
  - depends-on: 2.2
  - Test assertion multiplicity, stable citations, endpoint/type changes, incoming/outgoing index consistency, whole-map/per-property edits, delete/null, update/remove/restore and replacement races, restore payload ownership, tombstoned endpoints and tenant/cross-namespace boundaries. Enumerate event-order permutations and compare final projections; distinguish unsupported states and expected counterexamples from harness failure. No public update API is added.
  - Discharges SC4.
- Issue 3.2: Write `design/edge-identity-adr.md` as a proposed recommendation with explicit lifecycle prerequisites and alternatives.
  - depends-on: 3.1
  - Explain relationship versus assertion-instance semantics, creation hashes, references, mutability, merge policy, removal versus participation and restoration. Respect the operator's stable-instance preference without treating it as approval. Record rejected alternatives and unresolved decisions honestly.
  - Discharges SC1, SC4.

### Epic 4: Combined compatibility and migration contract

- Issue 4.1: Freeze legacy fixtures in `probes/fixtures/legacy/` and `probes/tests/compatibility.rs` baseline cases, producing `evidence/compatibility-baseline.md` on real current backends.
  - depends-on: 1.2
  - Freeze exact operation bytes, birth IDs, SQLite databases and Git WAL/snapshot fixtures for Close/Reopen, tombstones, removed edges, retired guidance, retracted claims and bindings. Measure current append/replay/snapshot/sync/cold-rebuild equivalence, closed Op decoding, version refusal timing and partial-write behavior. Runs alongside Epics 2 and 3 so 2.1 and 3.1 can cite frozen fixtures.
  - Discharges SC5.
- Issue 4.2: Write `design/compatibility.md` and candidate merge/migration cases in `probes/tests/compatibility.rs`, producing `evidence/compatibility.md`.
  - depends-on: 3.2, 4.1
  - Specify non-destructive defaults/mapping for Close/Reopen, tombstones, removed edges and app states without rewriting creation iotas. Model candidate reversible conflicts and old/new reader-writer combinations separately from actually measured versions; cover unknown operations and additive fields, trigger side effects and binding/API/schema migration surfaces. Record where no actual future reader exists and the follow-up test obligation.
  - Discharges SC5.

### Epic 5: Independent review and decision handoff

- Issue 5.1: Commission a fresh read-only reviewer to challenge `design/` claims against runnable probes and baseline code; persist `evidence/independent-review.md` and resolve or explicitly defer each concern.
  - depends-on: 4.2
  - Replay baseline and candidate tests from clean temporary stores, inspect negative controls, verify nonzero case counts and provenance labels. Verify the production diff is empty: `git diff --stat <execution-start> -- crates apps Cargo.toml Cargo.lock rust-toolchain.toml scripts examples skills` must print nothing (generated schemas live under `crates/pim-py/schema/`), while changes under this plan directory are expected bookkeeping. Verify no automatic ADR acceptance. Any design correction affecting prior evidence requires rerunning affected probes; unresolved high concerns block delivery, and an unsound candidate must be rejected rather than hidden.
  - Discharges SC6.
- Issue 5.2: Publish `design/decision-package.md`, `design/traceability.md` and `evidence/validation.md`, with exact commands, results and a scoped implementation remainder for #7.
  - depends-on: 5.1
  - resolves-upstream: #7 (partial)
  - Map requirement/scenario IDs bidirectionally to ADR clauses, probe cases, measured results and SC1–SC6. Record accepted-ADR provisions reused/proposed superseded, all assumptions and limitations, current versus modeled versus unmeasured behavior, operator decision points and proposed follow-up scope. Run baseline workspace tests/fmt/clippy and repository binding-parity recipe; record tool/setup failures as inconclusive, never pass. Keep ADRs proposed, #7 open and encryption scoping; do not implement or push. Before closing 5.2, a fresh read-only reviewer must inspect the completed decision package, traceability map and validation report against 5.1's reviewed evidence, recording the final verdict in `evidence/final-handoff-review.md`. New or changed design claims return to independent semantic review and affected probes are rerun. SC6 cannot discharge before this final review; unresolved high findings block delivery.
  - Discharges SC1, SC6.

## Gates

### Start Gate (mandatory)
- Type: human
- Approvers: operator
- Condition: Operator approves this investigation plan, not its future ADR conclusions or implementation.
- Test: manual
- gate_type: human
- test_class: consent
- cwd: repo-root

### Reconcile Gate
- Type: auto (all execution beads closed)
- Approvers: coordinator
- Blocks: reconcile step
- gate_type: auto
- test_class: manual
- cwd: repo-root

No additional human mid-run gate is necessary: the work only produces proposed designs. The dependency from 2.2 to 3.1 enforces lifecycle-before-identity ordering. A later architecture-acceptance decision cannot be frontloaded before its evidence exists and is outside this execution DAG.

## Risks & Mitigations

| # | Risk | Severity | Mitigation |
| :-- | :-- | :-- | :-- |
| R1 | Model tests mistaken for production proof | high | Separate baseline/candidate evidence and version labels; independent review checks claimed scope. |
| R2 | Hiding accidentally satisfies unfinished dependencies | high | Test all readiness roles and missing/tombstoned/mixed-app targets, not only issue blocks. |
| R3 | Serialized defaults or legacy mapping change identity/meaning | high | Freeze exact operation bytes and birth IDs; specify conservative defaults and refusal policies. |
| R4 | Replay accepts states local writes reject | high | Test local validation separately from shuffled replay, duplicates and conflict traces. |
| R5 | Stable edge preference predetermines design | med | All identity alternatives use the same fixtures only after lifecycle findings. |
| R6 | Historical followability leaks tenant data or dereferences external content | high | Restricted-view probes and inert-pointer assertions; preserve source-spec cross-namespace support. |
| R7 | Proposed ADRs silently supersede accepted decisions | high | Bundle-local proposed status and explicit acceptance provenance; no accepted-index changes. |
| R8 | Broad matrix becomes unbounded investigation | med | 1.1 freezes scenario IDs; publish uncovered combinations and their rationale, with high-risk gaps blocking review rather than silently sampling. |
| R9 | Real regressions discovered during characterization expand scope | med | Capture measured reproducer and follow-up bead; no production fixes in this plan. |

## Success Criteria

Commands run from repository root. Rust integration tests must contain assertions and report nonzero cases; file existence alone is not discharge. Manual rows require evidence-backed review, not an existence check. SC6 includes the no-production-change boundary and full validation results.

| # | Criterion | Verification | Discharged-by |
| :-- | :-- | :-- | :-- |
| SC1 | Proposed decisions compare alternatives, preserve domain distinctions and trace ADR/requirement/scenario authority without claiming acceptance | manual: Review `design/grounding.md`, both proposed ADRs and `design/traceability.md`; every requirement maps to evidence or an explicit unresolved decision; accepted ADR precedence is preserved. | 1.1, 2.2, 3.2, 5.2 |
| SC2 | Real current behavior is reproducible on isolated stores, including known status, tombstone, history and scope differences | `test -s docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh && bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh baseline` → exit 0 | 1.2 |
| SC3 | All lifecycle candidates have common-scenario evidence for hidden blockers, views, history and concurrency; recommendation reflects counterexamples | `test -s docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh && bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh lifecycle_models` → exit 0 | 2.1, 2.2 |
| SC4 | Edge alternatives are evaluated after lifecycle investigation with multiplicity, citations, index and conflict evidence | `test -s docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh && bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh edge_models` → exit 0 | 3.1, 3.2 |
| SC5 | Legacy identity and replay are preserved in real baseline fixtures; candidate migration/merge semantics and actual versus modeled client coverage are explicit | `test -s docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh && bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh compatibility` → exit 0 | 4.1, 4.2 |
| SC6 | Independent review verifies evidence quality, unchanged production behavior and an actionable design-only handoff | manual: Review `evidence/independent-review.md`, `evidence/final-handoff-review.md`, `evidence/validation.md` and `design/decision-package.md`; inspect execution-start diff, nonzero case counts and negative controls, workspace/binding results, no unresolved high findings, proposed ADR status and explicit #7 remainder. | 5.1, 5.2 |
