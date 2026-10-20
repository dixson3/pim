---
type: Review
okf_spec: OKF-PLAN
description: "[red-team pass 2, reading] REVISE — all 9 pass-1 resolutions verified landed; 5 new mechanical concerns from ready-check: SC7b green on a missing dir (#384 class), eight issue titles start with a code span so plan_extract drops the path (SC12 no-such-file; yf-plan extractor defect), SC2/3/3b/4 lack the empty-filter guard, SC11 and SC8b dischargeable by empty dirs/files."
plan: plan-001-james-dixson-c3af0a
pass: 2
date: 2026-10-20
---
# Plan Red-Team: plan-001-james-dixson-c3af0a

## Verdict: REVISE
**Mode:** reading

(Pass 2. Mode is reading per REQ-AGENT-066, but all seven mechanical checkers and the `ready-check` smoke-run were executed and every pass-1 resolution was re-verified against plan.md at commit `77e5ceb`.)

## Strengths
- All nine pass-1 resolutions actually landed in plan.md — none is a phantom (per-concern evidence in Measurements). 8.1 now depends on 6.1 and 1.5; 6.4 depends on 6.1; Issue 1.4 (`pim-linkprobe`) and 1.5 (tracking issue via `/yf-beads-upstream` + `stamp-tracker`) exist with SC8b/SC8c; 7.1/7.2 carry the `packaged` + `index.md` close condition; 2.3 requires `tempfile` repos; ADR 0002's remit names both hash schemes; 5.3 asks the remote-originated-close question; 6.2 names the two reference extensions; SC7b adds the `println!` clause.
- All five skill checkers exit 0: doc_lint PASS, plan_extract `--strict` 0, gate_consistency PASS (6 gates / 4 evaluated), `okf.py reindex --check` clean (C1 fixed), audit pass.
- The `-- --list | grep -q <filter> &&` guards on SC5, SC5b, SC6, SC6b, SC7, SC9 are handled correctly by the ready-check smoke-run: each is recorded as `ran`, exit 1, `holds_now: false`. `cargo`'s `could not find Cargo.toml` is exit 101 with no `No such file` signature, so the cargo rows (SC1–SC4, SC9) are also `ran`/not-holding, not `unrunnable`. Spike confirms the guard works: on a real crate, `cargo test <nonmatching>` exits 0 but `cargo test <nonmatching> -- --list | grep -q <nonmatching>` exits 1.
- Gate placement is sound: three auto probes at their earliest consumer; the human Harness gate blocks 8.1, which is now a DAG descendant of 6.1, so the gate's evidence is enforced, not just described.

## Concerns
| # | Severity | Basis | Concern | Recommendation |
| :-- | :-- | :-- | :-- | :-- |
| C1 | medium-high | measured: `plan_manager.py ready-check <plan_dir> --json` → exit 3; row SC7b `status: empty-collection-suspect`, `actual_exit: 0`, `holds_now: true`, `missing: ['crates/pim-core/src']` | SC7b `! rg -n 'println!' crates/pim-core/src` is GREEN today: `rg` on a missing directory exits 2 with `No such file`, and the `!` inverts it to 0. This is the #384 class (criterion satisfied by the world's prior state) and ready-check refuses readiness on it, so the plan cannot reach `approved` even after an APPROVE verdict. | Change to `test -d crates/pim-core/src && ! rg -n 'println!' crates/pim-core/src` → exit 0. |
| C2 | medium-high | measured: same `ready-check` run; row SC12 `status: no-such-file`, `missing: ['docs/architecture.md']`; `plan_extract.py --json` title for 8.1 is `"— consolidated architecture …"` (leading `` `docs/architecture.md` `` dropped); same drop on 2.1, 2.2, 3.1, 6.2, 6.3, 7.1, 7.2 | Eight issue titles begin with an inline code span; `plan_extract` masks code spans before matching `Issue N.N:\s*(?P<rest>…)`, so the leading span is swallowed by `\s*` and the extracted title starts at the em-dash. Two effects: (a) `docs/architecture.md` is not in the Epics declared-path set, so SC12's `grep` on the missing file is classified `no-such-file` and blocks ready-check; (b) poured bead titles for those eight issues will read `— Journal over rusqlite …`, `— napi-rs 3 binding …`, etc. | Rewrite the eight titles to start with a word, e.g. `Issue 8.1: Architecture synthesis `docs/architecture.md` — …`, `Issue 2.1: sqlite journal crate `crates/pim-sqlite` — …`. Re-run `ready-check --json` and confirm SC12 becomes `not-yet-dischargeable` and all titles start alphanumerically. (The extractor behaviour itself is a yf-plan defect — see Upstream.) |
| C3 | low-medium | measured: sandbox spike `cargo test --quiet no_such_filter` on a fresh crate → exit 0 | SC2, SC3, SC3b, SC4 are filter-form cargo rows without the `-- --list \| grep -q` guard that pass-1 C4 recommended and the main session applied to the other six. Once the crates exist, a renamed or never-written `rebuild_equivalence` / `namespace_isolation` / `external_ref` / `sync_converges` test leaves the row GREEN with "0 tests run". | Apply the same guard to SC2, SC3, SC3b, SC4. |
| C4 | low | inferred: SC11 is `test -d docs/research/001-memory-dsl && test -d docs/research/002-memory-ontology`; 7.1/7.2's close condition is `packaged` + `index.md` present | SC11 is dischargeable by two empty directories (same shape as pass-1 C3), and is weaker than the issues' own close condition. | `test -f docs/research/001-memory-dsl/index.md && test -f docs/research/002-memory-ontology/index.md` (optionally `grep -q 'status: packaged'` on each). |
| C5 | low | inferred: SC8b is `test -f …/findings/exp-010-cdylib-link.md`; 1.4 promises "both exit codes and build times" | SC8b is dischargeable by an empty file. Acceptable for a finding whose content is prose, but a one-token content check costs nothing. | `grep -q 'exit' …/exp-010-cdylib-link.md` or require the finding frontmatter `type: Finding`. |

## Measurements
| Check | Command | Exit | Note |
| :-- | :-- | --: | :-- |
| doc_lint | `uv run doc_lint.py --path <plan>/plan.md --json` | 0 | PASS, 0 errors / 0 warnings, 2 files |
| plan_extract | `uv run plan_extract.py <plan_dir> --json --strict` | 0 | 8 epics; 8 titles start with `—`/`TOML` (C2) |
| gate_consistency | `uv run gate_consistency.py <plan_dir> --json` | 0 | PASS, 6 gates, 4 evaluated |
| okf reindex | `uv run okf.py reindex --check <plan_dir> --json` | 0 | clean; 0 ghost / 0 missing — pass-1 C1 holds |
| plan_manager audit | `uv run plan_manager.py audit <plan_dir> --json-output` | 0 | pass, okf_native |
| ready-check | `uv run plan_manager.py ready-check <plan_dir> --json` | 3 | 3 reasons: verdict REVISE (expected), SC7b empty-collection-suspect, SC12 no-such-file |
| smoke rows | (from ready-check) | — | SC1–SC4, SC9 `ran` 101; SC5–SC7, SC8b, SC8c, SC10, SC11 `ran` 1; SC8 manual; all `holds_now: false` except SC7b |
| spike: filter hazard | `cargo test --quiet no_such_filter` (fresh crate, mktemp) | 0 | unguarded filter passes on nothing (C3) |
| spike: guard | `cargo test no_such_filter -- --list \| grep -q no_such_filter` | 1 | guard fails as intended |
| pass-1 C2 holds | `grep -n "depends-on: 1.3, 1.5, 2.6, 3.4, 4.3, 5.3, 6.1, 6.4, 7.3"` / `"depends-on: 6.1, 6.2, 6.3"` | 0 | lines 187, 177 |
| pass-1 C3/C4 hold | `grep -c -- '-- --list \| grep -q'` → 6; SC7 row contains `pim-formula` | 0 | 6 guarded rows |
| pass-1 C5 holds | `grep -c "pim-linkprobe\|exp-010"` → 2; `grep -c "depends-on: 2.1, 1.4"` → 2 | 0 | 1.4 exists; 6.2/6.3 depend on it |
| pass-1 C6 holds | `grep -c "stamp-tracker\|yf-beads-upstream"` → 1 (Issue 1.5) | 0 | SC8c present |
| pass-1 C7 holds | `grep -c "packaged"` → 2 | 0 | 7.1 and 7.2 |
| pass-1 C8 holds | `grep -c "BLAKE2b-256 of the grite CBOR preimage"` → 1 | 0 | in 1.3 |
| pass-1 C9 holds | `grep -c "tempfile"` → 1 | 0 | in 2.3 |
| Missing items from pass 1 | `grep -c "println"`, `"remote-originated"`, `"jhonsfran"` → 1 each | 0 | all three carried in |

## Missing
- No remaining omissions against the stated objective and scope. The three pass-1 "Missing" items (println clause, remote-originated close in 5.3, reference extensions in 6.2) are present.
- plan.md does not note that `ready-check` is the mechanical arbiter of SC shape; after fixing C1–C2, re-running `ready-check --json` and seeing only the verdict reason remaining is the exit test for this revision.

## Gate Assessment
- Rust / Node / Python capability gates: probes, placed at earliest consumer (1.1, 6.2, 6.3); pass-1 measured all three satisfiable on this host; nothing changed.
- Harness CLI verification (human): blocks 8.1, test is 6.1's `scripts/harness-smoke.sh`; 8.1 → 6.1 edge now exists so the gate is reachable only after its evidence is built. No cycle; cannot be hoisted earlier. R9 names the mid-DAG cost.
- Start / Reconcile gates: standard. `gate_consistency` PASS.

## Upstream Assessment
- Upstream Issues table empty with `no-upstream-issues` marker; appropriate for a same-day repo. S6 tracking issue now owned by Issue 1.5 through `/yf-beads-upstream` (not raw `gh`), SC8c checks it.
- Skill-level defect surfaced, outside this plan's repo: `plan_extract.py` drops a leading inline code span from an issue title because `ISSUE` is matched on the masked line and `\s*` consumes the masked span before `rest` (C2). Worth filing against yf-plan / yoshiko-flow; the plan-side rewrite is the immediate fix.

## Resolutions

All concerns resolved by the main session on 2026-10-20; pass frozen.
| Concern | Severity | Resolution | Actor | Status |
| :-- | :-- | :-- | :-- | :-- |
| C1 SC7b green on missing dir | medium-high | SC7b now `test -d crates/pim-core/src && ! rg ...`; ready-check row no longer empty-collection-suspect | main-session | resolved |
| C2 code-span-leading titles / SC12 no-such-file | medium-high | Eight titles (2.1, 2.2, 3.1, 6.2, 6.3, 7.1, 7.2, 8.1) rewritten to start with a word; plan_extract titles all alphanumeric-leading; SC12 no longer no-such-file. Extractor defect to be filed against yoshiko-flow at close-time (follow-on) | main-session | resolved |
| C3 SC2/SC3/SC3b/SC4 unguarded filters | low-medium | `-- --list | grep -q <filter> &&` guard applied to SC2, SC3, SC3b, SC4 | main-session | resolved |
| C4 SC11 empty dirs | low | SC11 now greps `status: packaged` in both research index.md files | main-session | resolved |
| C5 SC8b empty file | low | SC8b now `grep -q exit` on the finding | main-session | resolved |
