# P1 correction 1 (controller, after independent review)

The controller verified your report on the tree: 56 tests pass, clippy exits 0, `pim-document` is fmt-clean and the workspace builds. The `pim-regression` fmt drift is pre-existing and accepted as baseline.

An independent Opus reviewer found no blocker or major issues. The controller accepts the following findings for fixing. The repros use scratch binaries in `/tmp/pim-edn-controller-3137c65e/resume/review/probe`, which you may read and run (`CARGO_TARGET_DIR=/tmp/pim-edn-controller-3137c65e/resume/review/target cargo run -q [--release] --bin <name>`); do not edit them. Ownership rules are unchanged; work in `crates/pim-document/**` only.

1. **Collect all resolution diagnostics (§D).** In `resolve.rs:831-837`, an edge that fails its type, props or alias check is dropped, so its endpoints are never resolved. Example: `(task a) (edge e "" a missing)` reports only `bad_argument`. Keep the refused edge's endpoint references and resolve them for diagnostics only. Add tests for the three repros: bad type, reserved prop, duplicate edge alias, each plus `unresolved_reference` for `missing`.
2. **Consistent, order-independent cascade suppression.** In `resolve.rs:462-477`, `:522-525` and `:590-604`, also reserve a placeholder alias for refused *known* forms (bad arity, misplaced structural head) whose first argument is a valid alias. A placeholder must never win over, or block, a real declaration of the same alias in either order. For `(story a) (task a)` and `(task a) (story a)`, the real `task a` must be kept and the diagnostics must be the same except for position-determined ordering. Add tests.
3. **Depth rule (C1.10/G-01).** Count only collection frames against the 128 limit. Bound `#_`/tag prefix chains separately (for example a fixed separate prefix limit), so a `#_` inside a valid depth-128 document is accepted and a `#inst` at depth 128 reports `unsupported_construct`. Keep G-03 (100k `#_` and 100k openers on a small stack) passing, and add the reviewer's "deep `#_` at 128" case as a test.
4. **`validate()` must not overstate.** For `:instance` and `:app-definition`, return a `Severity::Warning` diagnostic stating that the body is not checked in this version (reuse an existing code; do not invent one), and update the doc comment. Add a test.
5. **Quadratic `SCOPE/ALIAS` lookup** (`resolve.rs:1026-1033`). Index scopes by name, fix the duplicate-scope cascade (`s/c` under a duplicate `s`), and add a scaling test that stays fast, for example 20k scopes well under one second in the debug build, or a deterministic operation-count assertion.
6. **Fuzz excuse precision** (`tests/oracle.rs:345`). Classify each divergence by the specific C1.4 rule via the diagnostic message or category, not by the characters a token contains, so that rejecting a valid keyword like `:a` would fail the test. Keep the reviewer-noted spec-defensible cases (`:1`, `:-1`, `:/`, `1.`, `1.e5`, `.5`) as explicitly named categories.
7. **Memory amplification on 16 MiB input** (reviewer: 1.1–2.3 GB peak). Make a proportionate reduction:
   - compute duplicate-detection keys only for map keys and set elements;
   - store trivia compactly;
   - reject a non-`(pim` first form as early as the contract's first-error semantics allow without changing any expected diagnostic.

   Report peak memory before and after for the reviewer's `hostile` cases (`/usr/bin/time -l`). No hard numeric target, but aim for a large reduction without changing behaviour.
8. Nits:
   - Treat app names ending in `.toml` or `.edn` as locators (`app_locator_unsupported`).
   - `replace_node_text` should reject a replacement that changes token boundaries: after reparse, require the same node count and kinds around the edit, and test the `{:n"x"}` case.

Then re-run and report:

- `cargo fmt -p pim-document --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test -p pim-document` (with counts per test target)
- `cargo build --workspace`

Reply concisely, listing the files changed, each finding with its resolution and test name, the before and after memory figures, and anything you declined, with a reason.
