---
type: Evidence
task: pim-68y
title: Bundled EDN AppSpecs as the defaults
status: accepted
created: 2026-11-16
author: James Dixson
---

# pim-68y evidence: bundled EDN AppSpecs as the defaults

## Request and scope

The operator asked: "can we use the EDN versions over the TOML versions?" This task makes EDN the bundled authoring source and default input for the four public apps (issue, guidance, provenance, process) and for the internal `_config` app.

The runtime and persistence model is unchanged:

- EDN compiles, through the existing code, to canonical AppSpec TOML.
- That TOML is what is imported and stored.
- It is hashed by its exact bytes (ADR 0012).

Nothing from the following draft proposals was added: AppSpec-as-graph, `_schema`, dynamic admission/views/forms, evaluation, and new app semantics.

The baseline is the committed implementation: PIM `189d39f` and `1088f9c`, Momotron `296cc44`. All pim-68y source and documentation changes are **uncommitted**, left for operator review. Plan bookkeeping is committed.

## Delivered (working tree)

### Bundled sources

| File | Status | Notes |
| :-- | :-- | :-- |
| `apps/issue.app.edn`, `guidance.app.edn`, `provenance.app.edn`, `process.app.edn` | Authoritative | Adopted from the parent's exports. Each is byte-equal to a fresh `app-export --out`. |
| `apps/_config.app.edn` | Authoritative, new | Metadata storage and binding rules. Not a schema for every AppSpec field. |
| `apps/README.md` | New | Authority, regeneration, the historical-hash recovery path, and attribution (MIT, © James Dixson). |
| `apps/compat/*.toml` | Compatibility and regression fixtures | Moved byte-exact from `apps/*.toml`. `compat/_config.toml` is the old `CONFIG_SPEC_TOML` text. |

`crates/pim-cli/apps/*.toml` (the duplicate embed inputs) was removed. The empty `.lock` files left by the export were deleted.

### Single embed point

`crates/pim-document/src/bundled.rs` compiles each bundled EDN once and caches it in a `OnceLock`. A file that fails to compile, or whose name doesn't match, produces an invariant panic; this is tested. The dependency graph is acyclic: `pim-app` → `pim-document` → `pim-core`.

### Loaders switched

These all resolve to the bundled EDN:

- `init::SHIPPED` (names), `shipped()` and `spec_text`, which return the compiled canonical TOML
- `init` and `pim app import`, which also accept `.edn` and `.pim` files
- `AppCatalog::embedded` (the old `EMBEDDED_APPS` is removed)
- `config_spec()` (the old `CONFIG_SPEC_TOML` is removed)
- the regression harness, via `shipped()`
- the bindings, through `pim-app`

`pim-rules-probe` and the `pim-core` tests read `apps/compat/*.toml`, which is labelled as a fixture.

### Store safety

Without `--force`, `init` now runs `precheck_bind` **before** any write. A refused `init` imports no spec, writes no journal entries, changes no binding and does not create or change `.pim/pim.toml`. On a fresh default SQLite location, opening the store can still create an empty `.pim/pim.db`, which is HEAD behaviour. `--force` is unchanged.

### Equivalence

All five EDN files are tested for:

- typed `AppSpec` equality with the previous TOML inputs;
- export fixpoints and a TOML fixpoint;
- embedded bytes equal to the files on disk;
- a hash equal to the compiled TOML's hash and different from the raw TOML's.

`_config` is the same AppSpec as before.

### Documentation

- `docs/pim-edn`: a bundled-apps section, the hashes, regeneration steps, C13, limits, and examples regenerated with real output.
- `README.md` and `skills/pim/SKILL.md`.
- The overview: one EDN-tab block, plus a renderer `moved` field with tests.

## Hash behaviour (measured)

The old hash is blake2b-256 of the raw TOML. The new hash is blake2b-256 of the canonical compiled TOML.

| App | Old shipped hash (raw TOML) | New shipped hash (compiled EDN) |
| :-- | :-- | :-- |
| issue | `6756aa8d567d2049980ecea6f36a0fbf49f063c389c4d65b9be31804c86664c5` | `bc4ad21526ca8df47c28bde93bf5d0d48f04f1d654d5e2d0d69c344d40dab505` |
| guidance | `5a9e4a8cca06ef59757657bbf8a3db49059788c283630a7ce0d36b9549764187` | `dadb6903c34dd1f903c1d43491ddedf07763b8526d716e763278a0905d784ae7` |
| provenance | `0ea5031f1a97a6b201417315bf880bb6fc8d52b513515c84808b4377734ebfa5` | `b8117069592ed0c3b7abe334b2893617627103ee6b8fee34e027a17ee979f334` |
| process | `35123b87035d45af01673932076fd5b27167cb17ed5dc81642ce8f6279ea9120` | `c306a45c2608c781ea54acd690cda8eb15959c9a47af6d18963b09f31d56095e` |
| _config | never stored | `543a30e16ecee14d192db98fd62f5e559b197da82ebb19722683d4e0c414b70b` (never stored or bound) |

### Existing stores and instances

Existing stores and instances keep their stored bytes and are never rewritten or silently rebound. This was verified for:

- old-hash stores, which reopen and operate;
- the S-02 golden instance (pinned to `6756…`), which works through the CLI with no `--app-file`, including `freeze`, `restore` and `--frozen`;
- `doc update`, which stamps new nodes with the stored hash.

### Pins

- A pin mismatch is refused in both directions.
- A definition pinned to an old hash needs `--app-file apps/compat/X.toml`. This is documented.

### Regression fixtures changed (with reasons)

- **`tests/regression/gen-corpus.py`**: `SPEC` is re-pinned to the new hashes, with the old values kept in a comment.
- **`oracles/I1.json`, `G1.json`, `P1.json`**: only the hashes produced by a fresh shipped `init` changed, at the `reopen` stage. The three oracle sha256 values in `manifest.json` were updated to match.
- **`streams/pxx-valid.jsonl`**: unchanged. It is historical stored data.
- **`crates/pim-regression/src/result.rs`**: library `replay-exact` cells take their expected digests from the stream's stored `_config` bytes, and fail closed if those are missing. A test independently pins the expected digest to `0ea5…`.
- **`check-oracle-mapping.py`**: a re-pin rule limited to an explicit list of 8 hash leaves across the four fresh-init assertions. The reviewer probed it and found that it cannot re-pin a stored historical hash. The script exits 0 with every old predicate accounted for.

No assertion was removed and no expected defect was relaxed.

## Execution identity

Every prompt was preceded by a check that `opus` resolves to Opus 5.5, for the controller and for each worker and reviewer session (`/tmp/pim-edn-controller-3137c65e/edn-defaults/model-evidence.txt`).

| Role | Name | acpx record | Native session |
| :-- | :-- | :-- | :-- |
| Controller | `pim-edn-plan-controller` | `32a4fd57-3b77-4e28-bcad-16b87f1608de` | `f6dbba74-6c1d-4bfc-898b-a7fc51bd9c8b` |
| Worker | `pim-68y-opus-worker-1` | `6892ff8b-3822-4a2b-acee-6fd553f1c0b4` | `fabcd0da-3dc6-4558-834f-e49c18abd870` |
| Reviewer | `pim-68y-opus-reviewer-1` | `04937182-6a5a-47e2-826d-ddf5352be96f` | `98aafad3-61f7-4c16-bec0-21141b9aad26` |

### Turns

1. **Worker** ([worker.md](worker.md)): implementation. 638 tests, H0 PASS.
2. **Review** ([reviewer.md](reviewer.md)): approved with **1 major** finding. A refused `init` imported the new spec, so later name lookups picked it up. There were also minor findings: the re-pin rule was too broad, the docs pointed at deleted TOML, recovery after a hash mismatch was undocumented, and attribution was missing.
3. **Worker correction** ([worker-correction-1.md](worker-correction-1.md)): `precheck_bind`, the narrowed re-pin rule, and the README.
4. **Worker docs turn** ([worker-docs.md](worker-docs.md)): docs, overview, and the renderer `moved` field.
5. **Re-check** ([reviewer-recheck.md](reviewer-recheck.md)): **approve**. Finding 1 was verified fixed, including edge cases; the re-pin rule is sound; docs and hashes are accurate. Wording nits only.
6. **Worker wording fix** ([worker-wording.md](worker-wording.md)): precise "refused `init`" guarantees in the docs and in the `init.rs` comments.

## Controller qualification

The final run was on the tree after the correction and docs turns, before the wording-only fix. Logs are in `/tmp/pim-edn-controller-3137c65e/edn-defaults/qual-final/`.

| Check | Result |
| :-- | :-- |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0 |
| `cargo test --no-fail-fast --workspace --exclude pim-regression` | **639 passed**, 0 failed |
| Python binding tests | 33 passed |
| `scripts/doc-parity.sh` / `scripts/binding-parity.sh` | PASS, 44 and 15 steps |
| `scripts/check-h0.sh all` | **PASS**: bootstrap mandatory 93/93, 0 mismatches, only the existing D22 measured defect; the reviewer confirmed the expected-defect controls hold |
| `tests/regression/check-oracle-mapping.py` | exit 0 |
| Overview `render.mjs --check` | PASS: 11 sections, 32 sourced blocks, 27 pins (`test_overview.py`: 251 checks, worker run) |
| Rebuilt wheel, then Momotron `MOMOTRON_PIM_REQUIRE=1 … -m pim` | 58 passed |
| `cargo fmt --all --check` | exit 1, only the existing `crates/pim-regression` drift (untouched apart from the worker's own formatted lines in `result.rs` and its tests) |

After the wording-only fix, which changed docs and `init.rs` comments, the controller re-ran:

- clippy: exit 0;
- `cargo test -p pim-app -p pim-cli`: 259 passed;
- the overview check: PASS.

An earlier controller run on the first worker turn also passed: 638 tests, H0, parity, oracle-mapping, and Momotron 58.

### Overview re-pin, inspected by the controller

| Source | Change | Excerpt |
| :-- | :-- | :-- |
| `issue`, `provenance` | `moved` to `apps/compat/` (byte-identical) | unchanged |
| `readme` | drift hash refreshed | unchanged |
| `edn-language` | sha only | unchanged |
| `process-app` | now `apps/process.app.edn`, lines 1–22 (whole file) | changed |

## Residual limits

- **Comments.** The canonical bundled EDN has no comments. Design notes live in `apps/compat/`, and attribution is in `apps/README.md`.
- **Lock files.** `app-export --out` leaves an empty `.lock` file.
- **Foreign-stamp check.** It matches by app name, not hash. This is HEAD behaviour; nodes keep their stamps.
- **Stale paths in historical files.** `tests/regression/source-index.json`, `gen-source-index.py` and the oracle citation strings still name `apps/*.toml`. They are historical evidence and were left unchanged.
- **Unrelated failure.** The out-of-workspace `pim-rules-probe` has a `compare` test that fails identically at HEAD.
- **Generated receipts.** Running `test_overview.py` rewrote tracked receipts under `Incubator/authoring-tools/prototype/receipts/shell/`. Keep or discard them at your discretion.
- **Untracked editor state.** The `.clj-kondo/` and `.lsp/` directories under `apps/`, `crates/pim-document/tests/appdef/` and `docs/pim-edn/examples/` are not part of this change.
