---
type: Review
okf_spec: OKF-PLAN
description: Independent reading APPROVE with two nonblocking clarifications for cross-phase decode refusal and conditional generated-schema consistency.
---
# Supplemental Red-Team: plan-013-james-dixson-079bc7

## Verdict: APPROVE
**Mode:** reading

Approval remains for the bounded plan, with two clarification recommendations below. Neither is a measured implementation failure: no repair exists yet, and I have not executed a candidate implementation.

## 1. SQLite admission and later typed-decode refusal are coupled

**Yes: metadata/schema-safe opening alone is insufficient to satisfy the combined preservation obligation.**

The present production sequence is:

1. `SqliteJournal::open` enables WAL.
2. `init` checks schema/version.
3. App `open_uri` passes that journal into `fold`.
4. `Store::open` performs replay, where `Op` decoding occurs.

Consequently, merely moving metadata/schema recognition before step 1 and making the shared decoder strict would leave this sequence possible:

> Valid current metadata and schema, DELETE-mode database, unknown typed Op → admission succeeds → WAL conversion changes the database → replay refuses the Op.

That is **not** a successful implementation of the combined C3/C5/C6 contract. A refusal after changing protected input cannot be counted as a preserved D21 refusal.

### Does the contract prescribe a particular solution?

No, and it need not mandate one prematurely. Two bounded approaches merit implementation evaluation:

- **Preflight relevant persisted rows through the production decoder before any writable setup/conversion.** This must use the same decoding semantics as replay, not a harness-only validator. If admission is store-wide, inspect all relevant namespaces rather than proving only the selected namespace.
- **Avoid mutation before deferred decode succeeds**, potentially retaining the existing journal mode. However, retaining the mode alone is not proof: writable connection behavior, destructor effects and subsequent setup must also satisfy the declared schedules.

Neither approach licenses recovery, locking architecture, copying the store, universal race guarantees or a second decoder.

### Is the plan explicit enough?

The required outcome is present: C3 says invalid existing data must not reach a writable handle; C5 prohibits rewritten input on unknown-typed-data refusal; C6 requires protected-byte evidence for D21. **The specific cross-phase DELETE-mode case is not stated clearly enough to make the implementation coupling unmistakable.**

I recommend this explicit addition to Issue 1.2/2.1 and the contract:

> For a clean existing database with valid current metadata/schema but an unknown typed Op, both DELETE and closed-WAL-header cases must refuse through the real app/backend decode path without changing protected bytes or sidecars, including after handle destruction. Metadata/schema admission alone does not authorize journal-mode conversion before required decode validation. Test valid-current counterparts for continued usability.

This is a clarification of existing preservation obligations, not a new safety programme.

## 2. Conservative sidecar refusal versus retained H0 schedules

**I found no inherent conflict in the inspected H0 valid reopen schedules.**

- `crates/pim-regression/src/runner.rs` explicitly executes `drop(ctx)` before `OpenMode::Existing`, and drops that reopened context before opening the rebuild journal.
- `surface.rs` executes CLI operations sequentially through completed subprocess calls.
- `replay.rs` appends and replays using the same SQLite journal handle; it does not require opening a second SQLite handle against its live writer.
- The inspected SQLite equivalence tests drop or scope-close the writer before reopening.
- `pim-node/tests/roundtrip.rs` similarly scopes the first store before the second open.

These schedules are compatible **in principle** with refusal of preexisting sidecars and continued admission of clean, closed WAL-header databases.

There is an important implementation constraint: a new no-checkpoint-on-close setting or changed connection lifetime could leave WAL/SHM after otherwise ordinary valid use. Blanket sidecar refusal could then reject the next H0 reopen. The contract already requires clean reopen and the retained gate, so this is an implementation acceptance obligation—not evidence that the accepted sidecar policy is contradictory.

Do not make those tests pass by deleting sidecars, checkpointing during refused admission, relabelling valid cells unsupported, or weakening their semantic predicates. Preserve normal successful-close behavior or prove a supported sidecar admission subcase. A genuine inability to satisfy both obligations must return to master.

I did **not** rerun H0 or measure post-repair sidecar states.

## 3. Generated schema and binding-model scope

There is a real **conditional** consistency obligation.

The committed Python schema exports `Edge` and `ExternalRef`, but not `Op` or `Iota`. Both exported definitions currently omit `additionalProperties`.

Therefore:

- A strict decoder change confined to `Op`/`Iota`, with journal-specific handling of their nested payloads, does **not automatically** require refreshing the committed Python schema.
- Adding `#[serde(deny_unknown_fields)]` directly to shared `Edge`/`ExternalRef` may change their schemars output and consequently the generated Python models. This consequence is **inferred**, not measured against a candidate patch.
- The repository already has `test_schema_is_current`, comparing native schema output against the committed schema. `gen_models.py` documents the schema/model generation chain.

The current source allowlist does not clearly include those generated Python artifacts. I recommend a conditional scope clause:

> Check generated-schema impact of shared model changes. If native schema output changes, obtain master confirmation for the narrow generated-schema/model refresh and run the existing schema-currentness check; otherwise retain evidence that no refresh is needed. No binding API expansion, native-runtime coverage claim or unrelated model redesign is authorized.

Do not regenerate blindly, and do not assume that excluding broad binding work permits leaving generated artifacts stale.

## Concerns

| # | Severity | Basis | Concern | Recommendation |
| :-- | :-- | :-- | :-- | :-- |
| C1 | medium | inferred: inspected opening/folding/replay sequence and C3–C6; no candidate repair executed | Separate metadata admission and strict decoding could overlook mutation before a later typed-decode refusal. The contract states preservation but does not explicitly name this combined case. | Add the valid-metadata/unknown-Op DELETE and closed-WAL-header matrix, including destructor checks and real app opening. |
| C2 | low-medium | inferred: shared Edge/ExternalRef schema derivation and existing generated-schema chain; candidate output not measured | A particular strict-decoding implementation could require generated artifacts outside the stated allowlist. | Add conditional schema-impact verification and narrowly authorized refresh, or document unchanged output. |

## Measurements

From the repository root, the following read-only command exited **0**:

```bash
uv run --no-project python -c 'import json,pathlib; d=json.loads(pathlib.Path("crates/pim-py/schema/pim-model.schema.json").read_text())["$defs"]; print({k:d[k].get("additionalProperties","ABSENT") for k in ("Edge","ExternalRef")}); print("Op/Iota exported:", "Op" in d, "Iota" in d)'
```

Output:

```text
{'Edge': 'ABSENT', 'ExternalRef': 'ABSENT'}
Op/Iota exported: False False
```

This establishes only the committed schema contents, not the effect of a future decoder implementation.

## Gate and Scope Assessment

These seams do not justify expanding into #47, migration, recovery, locking or broad binding redesign. The SQLite coupling belongs within the existing preservation contract. Generated-schema maintenance is conditional and should receive a precise master scope confirmation if required.

**Recommendation:** incorporate the two clarifications before handoff. No measured blocking cross-artifact contradiction was established.

## Strengths

- Targets real production opening and decoding boundaries rather than a harness-only repair.
- Explicit operator authorization permits bounded unsupported sidecar-state refusal while preserving clean current stores, absent-path creation and memory.
- Requires authoritative-byte preservation, sidecar observations and destructor checks; excludes recovery, migration and universal race guarantees.
- Protects valid identity/provenance, arbitrary properties, optional/default fields and patch targets while requiring strict typed-journal decoding through actual consumers.
- Preserves H0 semantic assertions and historical evidence; requires effective control mutations and keeps D22 as a genuine certification failure.
- Inspected H0 reopen schedules close prior handles or finish subprocesses before reopening, so conservative sidecar refusal is not inherently incompatible with those schedules.

## Missing

- **C1 clarification:** Explicitly couple successful metadata/schema recognition to later unknown-Op refusal. Add valid-current-schema DELETE and closed-WAL-header cases that verify protected-byte and sidecar preservation through real opening/replay and handle destruction. Metadata recognition alone must not authorize mutation before required decoding.
- **C2 conditional obligation:** Assess generated-schema impact of shared `Edge`/`ExternalRef` changes. If output changes, obtain narrow master confirmation for generated schema/model maintenance and run the existing currentness check; otherwise document unchanged output.
- Implementation measurements remain outstanding. This reading pass did not establish candidate-repair correctness, post-repair sidecar behavior or a passing integrated H0 run.

## Gate Assessment

The execution dependencies remain coherent: baseline evidence precedes repairs; combined regressions and H0 transition follow repairs; integrated validation follows both. No identified capability gate depends on evidence obtainable only inside its own blocked work.

Standing authorization does not replace master verification of the reviewed scope and hashes or authorize planner execution. C1 clarifies an existing preservation obligation. C2 may require a narrowly confirmed artifact-scope adjustment, not a broad binding project.

Actual preservation failures must block affected delivery. Tooling workarounds must not waive product checks, weaken valid H0 reopen expectations or relabel supported valid cases as unsupported.

## Upstream Assessment

#17/#18/#21 remain appropriately included and tied to production repair and validation tasks. The opening/decode coupling belongs within their combined scope rather than requiring a new defect owner.

#19/#20/#22 remain unresolved; D22 must continue to prevent full current-format-safety certification. The facade coercion defect remains excluded and tracked by #47. Neither clarification authorizes its repair.

#27/#36 remain partial, and #46 bookkeeping remains deferred and nonblocking. Generated-schema maintenance, if required by the selected implementation, is a consistency obligation—not evidence of broader binding delivery. Upstream reconciliation must remain scoped to demonstrated outcomes and preserve existing issue bodies and mappings.

## Resolutions

| Concern | Severity | Resolution | Actor | Status |
| :-- | :-- | :-- | :-- | :-- |
| C1 | medium | Added exact valid-metadata/unknown-Op DELETE and closed-WAL-header preservation case to C5 and issue 1.2, with store-wide shared decode and destructor requirements. Verify: `rg -n 'Explicit cross-phase case\|Metadata/schema recognition alone' docs/plans/plan-013-james-dixson-079bc7/design/repair-contract.md docs/plans/plan-013-james-dixson-079bc7/plan.md` → exit 0. | main-session | resolved |
| C2 | low-medium | Added actual generated-schema impact comparison, existing test_schema_is_current and conditional master confirmation before any required Python artifact refresh, with no expansion/unchanged-output alternative. Verify: `rg -n 'test_schema_is_current' docs/plans/plan-013-james-dixson-079bc7/design/repair-contract.md docs/plans/plan-013-james-dixson-079bc7/plan.md` → exit 0. | main-session | resolved |

## Presentation provenance

Read-only independent agent `889cf5f8-1684-41a`, pass index 1. Primary supplied two follow-up questions about cross-phase coupling and generated schema during the review; those questions were not verdicts. Returned report preserved here, with only the local absolute cwd rendered as repository root for portability. Missing template sections were returned by the same reviewer in a follow-up formatting completion and appended before resolution; this is still one review cycle. Main session owns resolutions. Both resolution commands were run and exited 0; implementation outcomes remain unverified. No implementation or H0 rerun was claimed. All concerns resolved; this pass is frozen.
