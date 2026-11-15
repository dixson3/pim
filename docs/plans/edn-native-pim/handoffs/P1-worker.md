# P1 worker prompt — PIM EDN reader, source model and declaration compiler (pim-pan.2)

You are the **P1 implementation worker**, launched through acpx by the Opus plan-controller `pim-edn-plan-controller`. The controller supervises you synchronously, reviews your diff, runs its own checks and owns all bookkeeping. Work in `/Users/james/workspace/dixson3/pim` (branch `main`; tracked tree clean at `d60bacc` plus the controller's bookkeeping commit; an untracked `.pi/` directory is unrelated, so leave it alone). Read `AGENTS.md` first.

## Required reading (P0 is closed; do not redo its investigation)

- `docs/plans/edn-native-pim/plan.md` (sections P1 and P2) and `evidence/P0.md` (its "P1 handoff" section).
- `docs/plans/edn-native-pim/contracts.md`: these are normative for you. You implement C1 (including C1.8a/b), C2, C3 (including C3.5 and `reserved_label_set`), §G, §L.1–3, §L.5 and §D.
- `docs/plans/edn-native-pim/parser-selection.md` (the parser decision and oracle rules) and `fixture-matrix.md` (exact expected codes and positions).
- The fixtures under `docs/plans/edn-native-pim/fixtures/` and the probes under `probes/`. The issue-plan oracle shows the exact pim-core lowering for F-01.
- The relevant `pim-core` APIs: `model.rs` (`Mutation`/`Op`/`Props`/`canonical_json`), `appspec.rs` (`AppSpec::from_toml`, kinds, edge types, label sets) and the way `pim-app` computes the app hash (`crates/pim-app/src/config.rs`). You must reproduce `blake2b-256(apps/issue.toml)` = `6756aa8d567d2049980ecea6f36a0fbf49f063c389c4d65b9be31804c86664c5` exactly.

## Deliverable

A new workspace member, **`crates/pim-document`** (package `pim-document`). Follow the repository's existing crate conventions: `version`/`edition`/`license`/`authors`/`repository` come from `workspace = true`, as in `crates/pim-formula/Cargo.toml`, and the crate gets a short `description`. MIT and James Dixson attribution follow the repository's existing file-header practice.

- Add the crate to the root `Cargo.toml` `members`.
- Dependencies: `pim-core`, `serde_json`, `sha2` and `hex`, all workspace deps. **`blake2` (already a workspace dep) is also permitted**, solely to compute the ADR 0012 app hash identically to `pim-app`. Record this as a P1 implementation choice in your report.
- Dev-dependency: `edn-format = "=3.3.0"`, in this crate only. Do not add it to `[workspace.dependencies]`.
- No dependency on `pim-app`, and no probe crate in the workspace.

Modules: `syntax`, `profile`, `envelope`, `vocab`, `resolve`, `lower`, `diag` (internal splits are fine).

1. **syntax**
   - An own, **iterative** (explicit-stack, no recursion over input depth) lexer and lossless CST.
   - Every node carries a byte span plus 1-based line and column, where columns count Unicode scalar values.
   - Comments, whitespace, commas and `#_` discards are trivia (C2.2).
   - `print(parse(x)) == x` byte-for-byte for every accepted input.
   - Limits: 16 MiB and depth 128.
   - It must never panic or overflow the stack on any input.
   - It recognizes sets, characters, tags and `N`/`M` numbers so the profile layer can refuse them precisely (C2.4).
   - It enforces the C1.4 stricter-than-EDN token rules.
   - Number reading follows C1.8b: `str::parse::<f64>` plus `Number::from_f64`, and i64 parsed straight from signed text. **Never** round-trip values through `serde_json` text parsing.
2. **profile**: the C1 admitted set and the C1.6/C1.7 value and key mapping (no case conversion), with `duplicate_property_key`, `symbol_in_value`, `unsupported_construct`, `reserved_property` and C1.8a canonical value printing.
3. **envelope**: the §G header (closed keys), format, version and role, `not_pim_document`, `extra_top_level_form`, `unsupported_extension` for path-based loading (`.edn`/`.pim` only; the string API takes no extension and never infers semantics from one).
4. **vocab**: structural forms, generic forms (`node`, `edge`, `label`, `ref`), app-derived forms from the resolved AppSpec, the built-in data-only `issue` alias table (`issue`, `depends-on`, `contains`, with the direction in C3.4) and the C3.5 checks (`vocabulary_mismatch`, `form_name_collision`, `reserved_label_set`).
   - App resolution uses a **caller-supplied catalog of app document bytes** (C6.2/C6.3): `app_required`, `app_unresolved`, `app_ambiguous`, `invalid_app_hash`, `app_hash_mismatch`, `app_locator_unsupported`.
   - The crate must never read files or the network to find an app.
   - Tests pass `apps/issue.toml` via `include_str!`. You may also expose an embedded-catalog constructor built from `include_str!` of the shipped `apps/*.toml`.
5. **resolve**: §L.1–2, covering scopes, forward references, `duplicate_alias` with a `related` first span, `unresolved_reference`, `invalid_alias`, `duplicate_declaration`, `multi_namespace_unsupported` and `bad_argument` for an edge used as an endpoint.
   - Process scope forms follow C12 for parsing and resolution only. They are reachable only when a catalog app declares the vocabulary.
   - With the shipped catalog, F-04 must yield `app_unresolved` at 8:37.
   - Do not ship a process AppSpec.
6. **lower**: §L.3, a deterministic, canonically ordered **plan** of creates, label adds (including the `pim-alias:<qualified-alias>` carrier), edge adds (props include `"pim-alias"`) and ref adds, with stamps `app`/`app_hash` and `by = actor`.
   - Endpoints stay symbolic (alias or index), because ids are predicted only at apply time in P2.
   - Provide the alias→plan-index mapping, and make it straightforward for P2 to turn the plan into `pim_core` mutations after `predict_create_ids`.
   - **Do not apply anything to a Store.**
   - Also implement the §L.5 semantic form and semantic hash (sha256 of `canonical_json`), plus the source hash (sha256 of bytes).
7. **diag**: the §D `Diagnostic` struct, the closed code set used by P1, the anchor rules, and deterministic ordering (syntax and envelope stop at the first error; vocabulary and resolution errors are collected and sorted by (`byte_start`, `code`, `alias`)).
8. **Source-preserving edit primitive (P1 scope only)**: span-addressable CST access plus a primitive that replaces one value's span text and reparses.
   - Test it on F-01: change `decide`'s `:title`. Every other byte (comments, layout) must be unchanged, and the semantic diff must be exactly that title.
   - The full `edit` operation with stale-source checks is P3; do not build it.

## Tests (deterministic; assert exact codes and positions)

Copy the plan fixtures **byte-identically** into `crates/pim-document/tests/fixtures/` (or another crate-local location), and include a test or report check proving that their sha256 equals the plan copies. Do not edit the fixtures under `docs/plans/`. Cover every **`ready-P1`** row of `fixture-matrix.md`:

- **F-01–F-04.**
  - F-01's resolved graph must match the matrix tables exactly: node kinds, props, labels, edge type and direction, edge props, the canonical 13-step order, and the stamps with the real issue hash.
  - F-01, F-02 and F-03 have equal semantic hashes and different source hashes.
  - No-op print is byte-identical.
  - F-04 → `app_unresolved` @ 8:37.
- **Every P1 N-row**: assert the expected code, detail and `line:col` exactly. "Some error occurred" is not a pass.
- **G-01–G-18 and A-01–A-02.**
  - G-03: 100,000 `[` in a thread with a deliberately small stack, so that iterative behaviour is proven.
  - G-07: every byte-prefix truncation of F-01 and F-04, run twice, gives identical results and no panic.
  - G-09: a differential test against `edn-format` (check depth ≤128 before calling it; ignore its positions) over the valid and sketch fixtures and over generated valid documents. A generated case that `edn-format` accepts and PIM rejects at the syntax layer must be on the C1.4 stricter-than-EDN list.
  - G-18: 100,000 seeded random finite f64 values, print → read → `canonical_json` byte-identical. Use a fixed seed and a self-contained PRNG; adding no new dependency is preferred.
- A golden check that `edn-format`-accepted values and PIM values agree on F-01's property payloads.

## Validation you must run and report

- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets -- -D warnings` (CI requirement; `.github/workflows/ci.yml`)
- `cargo test -p pim-document`
- `cargo build --workspace`, to show the manifest change does not break other members.

Report the exact commands, exit statuses and test counts, and show that the fixture tests actually ran (test names or counts per group). If an unrelated pre-existing failure appears, report it verbatim and do not "fix" unrelated code.

## Ownership and prohibitions (controller-imposed)

- You own **only** `crates/pim-document/**`, the root `Cargo.toml` `members` line, and the resulting `Cargo.lock` changes. Touch nothing else in `crates/`, `apps/`, `docs/` or bindings.
- **Do not** `git add`, `git commit`, stash, reset, branch or push. Source changes stay unstaged for operator review.
- Do not update beads, `plan.md`, `log.md`, `handoffs/` or `evidence/`.
- Do not launch agents, subagents or acpx sessions; there is no nested delegation.
- Do not apply mutations, depend on `pim-app`, evaluate code, register tag handlers, read paths or URLs named in documents, convert key case, re-parse numbers through `serde_json` text, ship `apps/process.toml`, implement process execution, touch Momotron, or change shared persistence behaviour (B-10 stays open).
- Do not reopen P0 decisions. If a contract is genuinely contradictory or impossible as written, implement the closest faithful reading. Report it under "contract deviations", with the exact clause and reason, rather than silently diverging.

## Return format

1. Changed and added files (exact paths).
2. Public API summary (types and functions P2 will call).
3. Commands run, with exit statuses and test counts.
4. A coverage table: every `ready-P1` matrix ID → test name → pass.
5. Contract deviations or interpretations, and P1 implementation choices.
6. Residual gaps and P2 notes.

Be precise. The controller will verify against the actual diff and test output, and may send corrections in this same session.
