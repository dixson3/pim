# P5 worker prompt: app definitions in PIM EDN and vocabulary resolution (pim-pan.6)

You are the **P5 implementation worker**, launched through acpx by the Opus plan-controller `pim-edn-plan-controller`. The controller supervises you synchronously, reviews your diff, runs its own checks and owns all bookkeeping.

- Working directory: `/Users/james/workspace/dixson3/pim`, branch `main`.
- Read `AGENTS.md` first.

**Inherited working tree.** It is uncommitted by design; do not reset, stage or commit it.
- It holds the P1–P4 source (see `evidence/P1.md` … `evidence/P4.md`).
- `.pi/` is unrelated; leave it alone.
- Build on the tree. Fix earlier defects minimally, and only when they block P5. Report each such fix separately.

## Required reading

- `docs/plans/edn-native-pim/plan.md` (P5) and `evidence/P4.md` (its P5 handoff).
- `contracts.md`:
  - C3.3–C3.5 (app-derived forms; the built-in `issue` alias table; collision checks);
  - C5.1/C5.2 (`:app-definition` role; `import_app`);
  - C6 (app resolution; C6.6/C6.7 Option A);
  - §G (the `:app-definition` grammar sketch);
  - §V2 (AppSpec v2 is **not adopted**);
  - §B B-3/B-4;
  - the "Amendments recorded during execution" section.
- `fixture-matrix.md` S-01, and the sketch `fixtures/sketch/app-definition-issue.sketch.edn`.
- `crates/pim-core/src/appspec.rs` (the closed `AppSpec` structure with `deny_unknown_fields`), `appspec/commands.rs` and `appspec/readiness.rs`.
- `apps/issue.toml`, `apps/guidance.toml` and `apps/provenance.toml`.
- `docs/proposals/appspec-as-graph-journal-write-view-read.md` is context only. It is a draft and must not be implemented.

## Controller decisions for P5

These are ordinary choices within the plan and the accepted architecture.

- **B-4: Option A.**
  - An `:app-definition` document compiles to **canonical AppSpec TOML**.
  - The TOML is validated by the existing `AppSpec::from_toml` (plus `builtins::check_spec`, where pim-app uses it) and imported through the existing `config::import_spec`.
  - `app_hash` is blake2b-256 of the generated TOML bytes, under ADR 0012 rules.
  - The EDN source hash may be kept as an extra prop on the `_config` `appspec` node: an optional prop, with no kind or spec change.
  - Do **not** store EDN bytes as the spec document. Do **not** build the #50 subgraph form.
- **B-3: Option (c), built-in alias tables only.**
  - Do not add an AppSpec `[[forms]]` section; that would be an AppSpec format change.
  - App-derived forms (one per declared kind and edge type) already give every app a vocabulary.
  - The sketch's `(form …)` declarations stay **proposed**. An `(form …)` in an app-definition is refused with an exact diagnostic, `unsupported_construct` detail "form (B-3, proposed)", and is never silently dropped.
- **Vocabulary.** App-definition forms map **1:1 onto existing AppSpec sections and keys**, with no case conversion:
  - `app`, `kind`, `label-set`, `edge-type`, `readiness`, `transition`, `command`.
  - Keys are spelled exactly as the TOML keys.
  - Symbols are references to declarations in the same document: a kind name, or a label-set or edge-type name.
  - Settle the exact grammar from the S-01 sketch and record it.
  - Every AppSpec field that the closed structure admits must be representable. Anything that cannot be represented must be refused at **export** with `nonrepresentable_value` naming the field. It must never be dropped.

## Deliverable

1. **`pim-document`.**
   - Parse, validate and compile `:app-definition` documents to an `AppSpec` value plus canonical TOML text.
   - Give deterministic diagnostics (§D codes; reuse existing ones):
     - unknown form;
     - bad arity;
     - duplicate declaration;
     - unresolved reference (for example an edge type naming an undeclared kind);
     - unsupported rule or field.
   - Compile with no file or network access.
   - `pim_document::validate` must now check `:app-definition` bodies fully. Remove its P1 warning for this role.
2. **Canonical export.**
   - `export_app_definition(&AppSpec) -> bytes` produces an EDN app-definition for any existing AppSpec, in canonical layout.
   - Round trip: TOML → AppSpec → EDN → AppSpec must give semantically equal AppSpecs for **all three shipped apps**.
3. **`pim-app` glue and CLI.**
   - `import_app(app_definition_bytes)` into a store's `_config` (existing `import_spec` + optional `bind`).
   - An `AppCatalog` entry built from an EDN app-definition, so `instantiate` can use an EDN-defined app.
   - An instance pinned to that app must reopen with the exact pinned spec.
   - CLI: extend `pim doc` minimally, for example `pim doc app-compile <app.edn>` (prints the TOML and hash), `pim doc app-export <app.toml>`, and `--app-file` accepting `.edn` app-definitions. Record the spelling.
   - Existing `pim app import` stays unchanged.
4. **Tests** (deterministic):
   - **S-01 completed** into a full `fixtures`-style file for the issue app. Its compiled AppSpec must be **semantically equal** to `AppSpec::from_toml(apps/issue.toml)`: same kinds, label sets, edge types, readiness, transitions and commands.
   - **Equivalent behaviour.** Instantiate F-01 with (a) the shipped TOML issue app and (b) the EDN-defined issue app. Show equivalent validation, commands (claim/close/reopen) and ready work. The `app_hash` values differ, by design.
   - **Round trip** for guidance and provenance, plus the issue app.
   - **Refusals:**
     - unknown forms;
     - an `(form …)` declaration (proposed B-3);
     - an unresolved kind reference;
     - an unsupported command field;
     - a pinned-hash mismatch.

     An unresolved app binding refuses instead of falling back.
   - **Pinning.** Reopen (`resume`) an instance instantiated from the EDN-defined app. It uses the pinned spec even when the catalog holds a newer version.
   - **Nonrepresentable capability:** export refuses with the field name.

## Validation (report exit statuses and counts)

- fmt on the changed crates, with `--check`;
- `cargo clippy --workspace --all-targets -- -D warnings`;
- `cargo test -p pim-document -p pim-app -p pim-cli -p pim-core`;
- `cargo build --workspace`.

## Ownership and prohibitions

- **You may edit:** `crates/pim-document/**`, `crates/pim-app/**`, `crates/pim-cli/**`, and tests and fixtures under them.
- **You may not edit:**
  - `pim-core` (including AppSpec structure or semantics);
  - `apps/*.toml`;
  - `config_spec`;
  - persistence formats.
- **Do not:**
  - ship a process app;
  - `git add` or commit;
  - touch bookkeeping;
  - launch agents.
- **Not in P5:** process execution (P6) and Momotron (P7).

## Return format

1. The files changed.
2. The settled app-definition grammar.
3. The API and CLI for P6.
4. Commands, with exit statuses and counts.
5. A coverage table against the plan's P5 acceptance and S-01.
6. Interpretations, nonrepresentable fields (if any), residual gaps and P6 notes.
