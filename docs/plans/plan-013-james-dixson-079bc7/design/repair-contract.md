---
type: Design
okf_spec: OKF-PLAN
description: Bounded safe-open and typed-journal decode acceptance contract; invalid data is refused, identities are preserved, and recovery and broader input validation remain outside scope.
---
# Safe opening and identity/decode repair contract

This is the executable-plan contract for #17/#18/#21, not a new storage format or accepted lifecycle ADR. It elaborates accepted P1–P3 only within the selected repair. The SQLite sidecar/concurrency boundary remains pending ESC-002; this document cannot be called ready until that decision and feasibility evidence are recorded. See bundle-root `scope-answers.md`; all contract obligations are also bound by the plan's issue text.

## C1 — Ownership, new creation and existing admission

New file initialization requires this invocation to acquire an absent path atomically; neither a preceding exists() check nor an empty-file test is sufficient. A collision must not overwrite, truncate, delete, adopt or stamp the winner's file. Explicit in-memory creation remains supported. Existing-only opening never creates a database or parent directory, including after a race. Existing zero-byte or schema-empty files are ambiguous, not proof of authorized new creation.

For existing data, validate the current version marker and required structures before writable schema setup, journal-mode conversion or any mutation to protected authoritative data. No initialization DDL or missing-version insertion runs on this path. Existing malformed or missing structures are refused, not filled in with empty tables.

## C2 — Version and schema recognition

Require exactly one unambiguous `schema_version` with the supported canonical TEXT value and usable current metadata/journal structures. Test missing metadata/table/row; duplicate equal and conflicting version rows; NULL/BLOB/integer storage classes where schema permits; empty, whitespace, leading-zero, signed, decimal, negative, nonnumeric and huge values; unsupported old/future values; version 1 with missing/renamed journal, missing columns or incompatible primary-key constraints. Do not coerce values into version 1 or use the first row from ambiguous metadata.

Recognition verifies the minimum required current structures, not an exact whole-database schema fingerprint. Do not prohibit harmless extra tables/columns solely because they are extra, and do not add an automatic migration/index-repair path. The exact required columns/constraints/index behavior and permissible extras are pinned by tests against `SCHEMA_SQL` at the execution baseline. Existing invalid input may return existing error categories with useful context; a new public taxonomy is not required.

## C3 — Refusal safety and concurrency boundary

Refusal must preserve authoritative main DB, WAL and recovery-journal content, version metadata, retained records and identity/provenance. Observe pre/during/post filesystem membership and byte digests; distinguish derived coordination artifacts (such as SHM) from authoritative bytes rather than claiming every file is equivalent. A SQLite read-only connection can create SHM; immutable mode can ignore committed WAL and is not proof of safe admission. Do not silently copy/replace the store, recover/checkpoint it, or ignore WAL to manufacture a clean opening result.

Pending ESC-002: define safe behavior for live sidecar/pending-recovery/concurrent-access states after bundled-rusqlite investigation. Until resolved, no general refusal-before-mutation or concurrent-opening guarantee is asserted. A failed opening or init must not write local app configuration. No destructive tests use actual operator data or the real beads database.

## C4 — Closed typed journal shapes

Refuse unrecognized typed fields at the shared production deserialization boundaries: Iota envelope; all thirteen Op variants, including unit variants; flattened Edge and ExternalRef payloads. Test JSON Op decode (SQLite) and CBOR Vec<Iota> decode (Git WAL AND snapshot path). A serde annotation is an implementation technique, not proof; every shape must be exercised, especially flattened/unit variants.

Keep Props and Set.value arbitrary nested JSON, keep RefKind::Custom, and preserve current documented defaulted/optional fields and ID case normalization. Do not impose byte-for-byte raw input roundtrip as a universal decoder policy: omitted defaults and canonical ID spelling can legitimately serialize differently. Do not broaden this repair to materialized Node/Comment/Stamp, AppSpec, gate or unrelated API schemas without a demonstrated required path.

## C5 — Identity/provenance and refusal observations

Valid current streams retain exact node/edge/reference IDs, actors, namespace, replica/Lamport, timestamps, external references, relationships/multiplicity and semantic projection through both backends, close/reopen, Git WAL/snapshot replay and supported rebuilds. The birth identity hash excludes `at` and zeroes only the relevant birth ID: Create target, EdgeAdd edge.id, RefAdd ref.id. Patch targets remain existing identities, not the patch's recomputed hash. Preserve canonical serialization/hash algorithm and existing valid golden outputs.

Unknown typed data must produce an explicit error at the actual decode/open phase, not a success with dropped fields, replacement empty projection, rewritten input or lossy snapshot. Warm rebuild failure leaves prior projection intact. Test that snapshot creation cannot re-encode unknown WAL structure into an apparently valid replacement. Opening-time refusal after a malformed-data injection is an observed refusal, not a harness setup error; fixture-creation/injection failure remains setup failure.

Universal raw duplicate-key validation, known-field forged birth-hash validation and outer low-level facade mutation-envelope coercion are not included by default. Props duplicate keys already collapsed into a Value cannot be reconstructed. These exclusions are honest residual limits, not a claim that malformed input is correct. ESC-001 governs the facade boundary.

## C6 — H0 current transition and frozen evidence

Use existing H0 adapters and real production libraries; no shadow opening/decoder implementation. Retain fresh pre-fix D17/D21/D22 observations and add a live D18 companion constructed by a valid writer followed by explicit metadata-removal injection. Preserve D17 `refused && target_unchanged` and D21 `refused || identity_preserved`; add explicit D21 refusal and protected-byte evidence. Keep D22's actual intact-WAL failed-replay defect.

After real repair, demonstrate original expected-defect classifications become UnexpectedDefectPass, then update ONLY current expectation/signature metadata, generator definitions, emitted oracles, manifest pins and implementation-gap explanations. The review records why each change is justified. Frozen plan-006/007/008/009 and delivered plan-012 receipts remain immutable; no historical “correction” or rebase of semantic assertions.

Replace D18 current-not-run record with mandatory SQLite admission evidence while retaining historical provenance. Additional edge matrices belong in production tests rather than forcing every case into H0. Repaired-only certification may succeed over an explicit narrow set; `current-format-safety` still contains D22 and must refuse with exit 1. Do not relabel D14–D16/D19/D20, A8/A9 or unsupported/not-run surfaces as fixed.

## C7 — Controls must still introduce real faults

Reassign expected-defect classifier controls to D22: false healthy replay/equivalence must yield UnexpectedDefectPass; changed intact-WAL signature must yield DefectSignatureChanged. Add repaired-property regressions for D17/D18 refusal-with-mutation or adoption and D21 accepted identity loss, expecting UnexpectedFailure. Require evaluated matching baselines, changed observations, named assertion changes and exact verdicts. A no-op or ShippedPass control is not detection.

For report adversarial tests, contradictory edited hashes/refusal/identity with redigested evidence must yield unusable-evidence exit 2. A consistent semantic regression with honestly recomputed classification/summary yields nonconformance exit 1, not unusable evidence. Preserve genuine usable report and narrowly repaired-profile success exit 0. Record cell/field deltas and diagnostics; count actual forgeries separately from no-ops. Keep full-profile --expect-original 1 because D22 is real.

## C8 — Validation and delivery

New production tests must fail on published code for the specific semantic defect, not missing artifacts, setup failure or zero selection, and pass after repair. Pin source/corpus/oracle hashes and test selection counts in new plan-013 receipts. Add new targets to the existing relevant gate if it would otherwise skip them. Run real SQLite, core/Git decode, app/CLI/facade, regression contract tests and `bash scripts/check-h0.sh all`; re-run on the exact integration commit before scoped publication. Verify 363 frozen historical hashes and all 16 H0 delivery receipt hashes.

Update current docs/regression gap/coverage context only; accepted P1–P3 text is unchanged. Assess docs/overview after implementation: update sourced explanatory content when a claim changes, or retain a precise no-change rationale distinguishing the newly bounded repair from still-unfixed recovery. No unrelated overview redesign or historical diagram rewriting. New explanatory diagrams use Archify.

Formal tooling checks remain honest, but no YF repair programme is required for direct validated delivery. Tool-only obstacles go to master with the smallest practical artifact/workflow alternative. Product correctness/safety failures stop affected delivery.
