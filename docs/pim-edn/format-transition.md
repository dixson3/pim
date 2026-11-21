# Format transition: EDN, TOML and YAML

PIM EDN is the intended native format for authoring and interchange, for both namespace graphs
and app definitions. This plan **adds** EDN entry points. It does **not remove** any TOML or YAML
entry point.

## Final dispositions

The table follows contracts.md C13, with the dispositions reached by the end of the plan.
**Decision B-9 is decided: retain.** No TOML or YAML entry point is removed in this plan.
Removing any of them later needs a separate approval from the operator.

| Format or entry point | Before this plan | Final disposition | Status |
| :-- | :-- | :-- | :-- |
| PIM EDN documents (`.edn`; `.pim` as an alias) | none | **Added** as the native authoring and interchange format: `pim doc …`, Node `doc(...)` and Python `pim.doc*`. Path loading accepts only `.edn` and `.pim`. The `:format`, `:version` and `:role` header decides the semantics, never the extension | implemented in the working tree |
| EDN app-definitions (`:role :app-definition`) | none | **Added**. They compile to canonical AppSpec TOML (decision B-4, Option A), which is stored and hashed exactly like any AppSpec. Usable through `--app-file`, `pim doc app-compile` and `app-export` | implemented in the working tree |
| AppSpec TOML: `AppSpec::from_toml`, `pim app import X.toml`, `pim init --app X.toml`, `--app-file X.toml`, the `_config` `toml` prop | the authoritative app format | **Retained** as an explicit and compatibility input, and still the stored and hashed form. It is **no longer the bundled default source**: the shipped apps (including `process`, the fourth, and the internal `_config`) are authored in `apps/*.app.edn` and compiled to canonical TOML ([reference](reference.md#bundled-apps)). The pre-EDN files are kept byte-exact under `apps/compat/`, which is how a definition pinned to an old hash is resolved; the embedded copies under `crates/pim-cli/apps/` were removed | retained (B-9); EDN is the bundled default (implemented in the working tree) |
| Formula TOML (`formula pour`; beads compatibility) | beads-subset formulas (ADR 0008) | **Retained, out of scope.** EDN does not replace formulas | retained |
| `.pim/pim.toml` (local store selection) | local config (ADR 0012) | **Retained.** It is not a graph document | retained |
| Momotron YAML plans, processes and config | Momotron's authoring format | **Retained, and still the default.** EDN is available through Momotron's optional PIM backend ([below](#momotron)) | retained (B-9) |
| `docs/overview/appspec-yaml/`, `docs/overview/appspec-use-cases/` (proposal sketches) | explanatory proposals | **Retained unchanged** as historical evidence. New EDN examples state their real status | retained |
| Canonical iota JSON, JSON API envelopes, SQLite and Git storage, regression manifests | wire and storage formats | **Unchanged by EDN.** (SQLite storage was later retired by plan `ladybugdb-option-b`; LadybugDB is the default store and Git is unchanged.) Instance documents carry the same iota JSON fields, written as EDN | unchanged |
| `crates/pim-rules-probe` TOML | historical probe | **Unchanged** | unchanged |

### Parity behind the dispositions

- **App definitions.** Every bundled app definition (`apps/{issue,guidance,provenance,process,_config}.app.edn`)
  compiles to TOML whose typed AppSpec equals the pre-EDN TOML it replaced (`apps/compat/`; for
  `_config`, the former built-in text). Each file is exactly the canonical export of that spec.
  An issue plan behaves the same under the pre-EDN TOML app and the EDN app: the same
  ready sets, the same claim, close and reopen behaviour, and the same refusals. Only the app
  hashes differ, by design ([old and new hashes](reference.md#bundled-apps)). `app-export` round-trips every shipped app and every AppSpec field,
  and refuses, by name, anything that has no EDN form.
- **Plans and processes.** In Momotron, the same `Worker` runs on both backends and gives equal
  dispatch sequences, node states, routes, check gating, bounded retries and packets. Only the
  ordering of independent ready steps differs.
- **Equivalence with generic verbs.** An EDN issue plan matches the same plan built by hand with
  `init --app issue`, `node create` and `edge add`. Birth ids and alias carriers differ by
  design.

Parity is proven, but removal still needs the operator's separate approval, and none was
requested in this plan. No real beads or stores were migrated or deleted.

## What did not change

- The AppSpec structure, its rule semantics, `config_spec` and the way an app is stored and
  hashed. An EDN app is stored as its generated TOML; the EDN source hash is kept in the
  optional `edn_source_sha256` prop.
- AppSpec v2 (`pim-gmi`, #50) is **not adopted**, in whole or in part: no admission, views or
  surface split, no `_schema` app, no subgraph storage and no new rule evaluator. EDN is a
  second serialization of today's AppSpec.
- Per-app alias tables through `(form ...)` or `[[forms]]` remain **proposed** (decision B-3).
  Only the built-in `issue` and `process` tables exist.

## Momotron

Momotron is a separate repository. Its integration work is in the isolated worktree
`momotron-pim-edn-p7` (branch `pim-edn-p7`). That work is **not yet committed**, and it is
pending operator review.

- **YAML stays the default.** The config key `backend` is `"yaml"` by default. `"pim"` opts in,
  through project or user `config.json`, or `--set backend=pim`. Every `momotron pim` action
  except `binding` and `convert` refuses with `backend-disabled` unless the backend is `pim`.
  The YAML path, its files and its 390 tests are unchanged.
- **How it reaches PIM.** The backend calls PIM only through the native Python binding's document
  API (`pim.doc_*`). It does not use the low-level `Store` facade (#47), and it launches no PIM
  subprocess. The binding is an optional extra, `momotron[pim]`.
- **Ownership.** PIM owns plan validation, readiness, process activation and routing, run,
  occurrence and attempt identity, the process retry budget, and durable state. Momotron owns
  dispatch and executors, checks, parameter binding and accept-or-retry decisions. Momotron also
  owns the plan-task retry budget, because the issue app has no attempt model.
- **Converted fixtures.** `processes/research/process.edn` and
  `processes/research/examples/plan-with-research.edn` sit next to the YAML originals, which are
  kept as regression evidence. `momotron pim convert` writes EDN with the same semantic hash.
- **Gaps are explicit.** These are reported as `pim-gap` errors rather than dropped:
  - `gate` steps and `subprocess`;
  - `builtin` executor operations, `phase` and `candidate`;
  - `approval_gate` and review or planning semantics;
  - the `command` and `acpx` executor adapters.

  Fields that are only data are carried through as props. The full field map is in Momotron's
  `docs/pim-backend.md`.
- **Validation (P7).** 452 Momotron tests passed, 58 of them PIM-backed and run in required
  mode.

Momotron's README, SPEC, architecture and requirements documents were deliberately not updated in
P7. That is a follow-up for the operator ([limits.md](limits.md)).
