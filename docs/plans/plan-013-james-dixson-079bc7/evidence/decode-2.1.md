---
type: Evidence
okf_spec: OKF-PLAN
description: Issue 2.1 (#21) closed typed journal decode. Red on published code, green after the repair. The master-authorized generated Python delta is exactly four lines, and the binding failure at the branch head is attributed to ESC-004.
---
# Issue 2.1: strict typed journal decode (#21)

## Change (execute branch)

| Commit | Content |
| :-- | :-- |
| `98ed1fe` | Tests only: `crates/pim-core/tests/strict_decode.rs` and `crates/pim-git/tests/strict_decode.rs` |
| `56675b8` | `crates/pim-core/src/model.rs` (SHA-256 `13951d3b…121fa7`): `deny_unknown_fields` on `Iota`, `Edge` and `ExternalRef`, plus a manual `Deserialize` for `Op` through a private closed `OpWire` mirror |
| `5067a16` | Master-authorized generated artifacts and `crates/pim-py/tests/test_strict_models.py` |

The `OpWire` mirror is needed because serde's internally tagged **unit** variants (`reopen`, `tombstone`) ignore extra fields even with `deny_unknown_fields`. This was observed on the first attempt (`unknown field silently dropped by: ["reopen", "tombstone"]`), as C4 warned. The mirror makes those two variants empty struct variants so the check applies. The `Op` wire form and its schemars schema are unchanged.

No consumer change was needed. SQLite replay, SQLite admission (issue 1.2), Git WAL `decode_chunk` and Git snapshot decode all use the shared types.

## Red then green

| Target | Published code (`98ed1fe`) | After the repair |
| :-- | :-- | :-- |
| `pim-core --test strict_decode` (SC2) | 5 passed, 3 failed. All 13 variants, the envelope and the flattened Edge/Ref payloads dropped `x_future` | **8/8** |
| `pim-git --test strict_decode` (SC3) | 1 passed, 6 failed. WAL op/envelope/flattened/unit, snapshot payload, warm rebuild and every CBOR variant admitted the field | **7/7** |

The positive controls passed before and after:

- valid round-trips of all 13 variants;
- free nested `props` and `Set.value`;
- `RefKind::Custom`;
- omitted defaults;
- ID case normalization;
- create, edge and ref birth identities, and identity participation by actor, replica, ns and lamport;
- patch targets are not the patch's own hash;
- golden create id `ac8b758d…80cc1e`, taken from the published algorithm;
- a valid Git stream keeps exact iotas through WAL, snapshot and reopen.

Refusal paths leave Git refs unchanged and produce no replacement snapshot. A failed warm rebuild keeps the prior projection.

Receipts are under `assets/validation/baseline/` (`*-strict_decode-red.log`) and `assets/validation/decode/`. Validation at `5067a16`: SC2 8/8, SC3 7/7, `pim-core --features schema` 107/0, `pim-git` 20/0, and clippy with `-D warnings` exit 0.

## Generated Python artifacts (C4)

- Before any edit, the actual native `model_json_schema()` differed from the committed schema by exactly two lines. The pinned `datamodel-code-generator==0.86.0` was checked first: it reproduces the committed `models.py` byte-for-byte from the committed schema. Run on the new schema, it would add exactly two lines. Diffs: `decode/native-schema.diff` and `decode/generated-models.diff`.
- Master authorization: `references/generated-artifacts-authorization.json`, SHA-256 `00c66c00…950ad3`, byte-identical to master's receipt. Master confirmed planned conditional fidelity; this is not a new individual operator answer.
- Applied with `env -u VIRTUAL_ENV uv run crates/pim-py/scripts/gen_models.py` in the execute worktree only. Exit 0; log in `gen_models.log`. The checkout showed exactly the two authorized files modified.
- Post-generation diffs (`post-generation-*.diff`) have change lines identical to the reviewed diffs: `additionalProperties: false` on `Edge` and `ExternalRef`, and `extra='forbid'` in the `model_config` of `Edge` and `ExternalRef`. Hunk positions are identical. The only textual difference is git's function-context label on the models hunks. No other delta occurred.
- Resulting SHA-256: schema `48f1e481…bcf44`, models `0fdf426a…02720`.
- Python suite at the branch head (`pim-py-tests-after-generation.log`): 16 passed, 1 failed. `test_schema_is_current` passes. The four new strict-model tests pass: valid and unknown-field cases for both models, nested props, a custom ref kind and a default role.
- The one failure, `test_roundtrip`, is `[unsupported] … sidecar state (-wal, -shm)`. It reopens `Store(db)` while the first `Store` is still alive. **Attribution:** at `56675b8` (2.1 only, no admission) plus exactly the authorized generated files and the new test, the suite is **17/17**, including `test_roundtrip` (`pim-py-tests-at-56675b8-with-generation.log`). It is therefore the seventh live-handle case under ESC-004, not a 2.1 or generation defect. It is not edited and stays open with ESC-004.

## Expected downstream, owned elsewhere

- H0 `D21.main/sqlite/library/decode` now satisfies its unchanged predicate. Its old expected-defect expectation reports `UnexpectedDefectPass`, and `NC-unexpected-defect-pass` becomes ineffective. Both are recorded in `decode/workspace-after-2.1-uncommitted.log` and are owned by issue 3.1.
- Excluded and unchanged: outer facade mutation-envelope coercion (#47), raw duplicate-key validation and universal birth-hash validation.
