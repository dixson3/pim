---
type: Review
okf_spec: OKF-PLAN
description: "[red-team pass 4, execution; first pass over v2] REVISE — 12 concerns, none high: Store holds one AppSpec so the CLI must swap specs between _config and user writes (spike-measured); 'no core changes' contradicts 3.1; first-pass clap parse loses trailing globals (spike-measured, argv pre-scan works); SC3b green by an existing test; readiness derived from a pass over the superseded draft; concurrent-replica binding merge undefined; 3.2→2.2 dep lost; tabled dep; named-check set; stamp overwrite; --help outside a store."
plan: plan-002-james-dixson-610e9b
pass: 4
date: 2026-10-22
---
# Plan Red-Team: plan-002-james-dixson-610e9b

## Verdict: REVISE
**Mode:** execution

Pass index 4; fresh review of the v2 content (global `--store/--namespace/--app`, journal-resident `_config`, stamping, `[[commands]]`, dynamic subcommands). All checkers pass; every measured concern below is a text-level amendment, not a redesign. No `high`.

## Strengths
- Core support claims verified: `Store::apply` (store.rs:261), `with_appspec` (193), `nodes(ns)` (230), `validate` checks the *target* node's namespace but not `edge.to` (store.rs:417-425, 444-446) — cross-namespace edges are permitted today, as the Findings row says.
- Stamping `app`/`app_hash` as props is compatible with validation: `check_create` (appspec.rs:579-600) checks only `required_props` and `status`; extra props pass. Spike: create `task` with `app`/`app_hash` under the issue spec → `Ok(1)`.
- Dynamic clap subcommands are feasible on clap 4.6.7: spike built `remember` from a resolved namespace at runtime; `--help` on the bound namespace lists it, unbound namespace yields `InvalidSubcommand`.
- `[[commands]]` cannot leak into shipped specs early: `AppSpec` is `deny_unknown_fields` (appspec.rs:343), and 3.3 ← 3.2 ← 3.1 orders the schema before the data.
- Prior-pass resolutions that still apply (error codes, cwd-explicit discovery, `Opened` enum, embedded byte-equal copies, SC4/SC5/SC10/SC13 hardening) re-verified and hold (see Measurements).
- `blake2`, `tempfile`, `toml 0.9` already workspace deps; `GitJournal`/`SqliteJournal` exist.

## Concerns
| # | Severity | Basis | Concern | Recommendation |
| :-- | :-- | :-- | :-- | :-- |
| C1 | medium | measured: sandbox spike against pim-core — `_config` create with issue spec attached → `appspec violation [unknown_kind]: kind "appspec"`; user-ns `task` create with `_config` spec attached → `unknown_kind: "task"`; `s.with_appspec(cfg)` swap → `Ok` | `Store` holds exactly one `Option<AppSpec>` and applies it to every namespace; there is no detach. S7 "`_config` validation is an ordinary AppSpec compiled in" is achievable with no core change only if the CLI swaps specs via `with_appspec` (consumes `self`) between `_config` writes and user-namespace writes. 1.1/1.2 do not state this sequencing; `init` (import+bind, then "creates the namespace") and `bind --force` touch both. | In 1.2 state: open with no spec → fold `_config` → `_config` writes under the built-in spec → `with_appspec(bound_spec)` before any user-ns write; the `Opened`/`with_store` helper must support re-attaching per variant. Note `with_appspec` also replaces `blocking_edge_types`. |
| C2 | medium | measured: `grep -n 'no core changes\|No core changes' plan.md` → 2 hits (Approach heading, S7); 3.1 reads "`[[commands]]` schema in `pim-core::appspec`"; SC9 runs `cargo test -p pim-core commands_` | The plan claims "no core changes" and then adds a schema to `pim-core::appspec` (3.1). Internal contradiction. | Reword S7/Approach: "no changes to `Store`/journal/merge; `AppSpec` gains a parse-only `[[commands]]` section (3.1)". |
| C3 | medium | measured: spike — first-pass `try_get_matches_from` with `ignore_errors(true).allow_external_subcommands(true)` returns `namespace = None` when `--namespace` follows the verb (`pim remember hi --scope x --namespace bound`); argv pre-scan returns `Some("bound")` for both orders and for `--help` | R3's mitigation ("first-pass parse of the global options") as literally implemented loses trailing globals, so app verbs with the flag after the verb fail with `InvalidSubcommand`. | 3.2: resolve `--store/--namespace/--app` by scanning argv (both `--k v` and `--k=v`) before building the clap tree, or document that globals must precede the verb. Add a `dynamic_help` case with the flag after the verb. |
| C4 | medium | measured: `cargo test -p pim-cli resolve_ -- --list` → lists `gate_cli_plain_resolve_runs_passing_command`; ready-check SC3b `holds_now: true` | SC3b is GREEN before any work (#384): the `resolve_` filter matches an existing gate test. | Rename filter to a prefix no current test has (e.g. `resolve_ns_`) and `grep -q resolve_ns_bound` in the list check. |
| C5 | medium | measured: `plan_manager.py ready-check` → `{"ready":true,"verdict":"APPROVE","review_pass":3,"stale_approved":false}`; `git log` shows plan.md v2 (9200e5b) committed after pass-3 (f84d355) | The readiness verdict is derived from a pass that reviewed the superseded draft; the freshness check does not notice plan.md changed after the last pass. | Main session writes this pass as `reviews/pass-4.md` before any approval. Upstream (yf-plan): compare plan.md mtime/hash against the latest pass file in `ready-check`. |
| C6 | low-medium | measured: `grep -n 'Issue 3.2' -A1 plan.md` → `depends-on: 3.1, 2.4, 2.5`; 2.4 and 2.5 depend on 2.1 only | pass-2 C1 ("3.2 depends on 2.2") is a phantom in v2: no path from 3.2 to 2.2, yet `update` templates (`claim`) set status/transitions that 2.2 implements and tests. | Add `2.2` to 3.2's `depends-on`. |
| C7 | medium | inferred: the design's motivation is clones/sync, but no row addresses two replicas concurrently creating `appspec` nodes with the same hash or two `active` bindings for one namespace | After merge a namespace may have two active bindings or two `appspec` nodes per hash; resolution order step 3 ("the namespace's active binding") is undefined then. | Resolve bindings by `(namespace, max created_at)` or `(hash)` not node id; `bind` keys on hash; add an R-row and a 1.2 test with a `MemoryJournal` merge. |
| C8 | low | measured: `grep -n tabled Cargo.toml crates/*/Cargo.toml` → none | 2.3 names `tabled` rendering; it is a new dependency not called out. | State the new dep in 2.3 (or render by hand). |
| C9 | low | inferred: Approach says `same_kind` is "the one place the runner carries a named check", yet `refuse_if = { assignee_set_to_other = true }` is a second named check | Grammar claim and example disagree; R4 relies on the grammar being fixed. | Enumerate the closed set of named checks in 3.1 (`same_kind`, `assignee_set_to_other`). |
| C10 | low | inferred: `check_set` (appspec.rs:620-640) does not restrict arbitrary props | `node update --set app=x` can overwrite the stamp; D17 lint would then lie. | 2.2: refuse `--set app/app_hash` unless `--raw`. |
| C11 | low | inferred: `--help` with app verbs requires opening the store before building the clap tree | `pim --help` outside any store or with a missing default namespace must not error before printing help. | 3.2: fall back to the static tree on any open/resolve failure. |
| C12 | low | measured: ready-check SC1 `holds_now: true` | SC1 is green before work (regression guard, expected). | Acceptable; note it is not a discharge criterion. |

## Measurements
| Check | Command | Exit | Note |
| :-- | :-- | --: | :-- |
| doc_lint | `uv run $SKILL_DIR/scripts/doc_lint.py --path plan.md --json` | 0 | PASS, 0 findings |
| plan_extract | `uv run $SKILL_DIR/scripts/plan_extract.py <dir> --json --strict` | 0 | 4 epics, 17 issues |
| gate_consistency | `uv run $SKILL_DIR/scripts/gate_consistency.py <dir> --json` | 0 | PASS |
| check_amendment_log | `scripts/check_amendment_log.py` | absent | repo checker not present |
| check-req-coverage | `scripts/checks/check-req-coverage.py` | absent | repo checker not present |
| okf reindex | `uv run $SKILL_DIR/scripts/okf.py reindex --check <dir> --json` | 0 | clean |
| audit | `uv run $SKILL_DIR/scripts/plan_manager.py audit <dir> --json-output` | 0 | pass |
| ready-check | `uv run $SKILL_DIR/scripts/plan_manager.py ready-check <dir> --json` | 0 | ready:true from pass-3 (C5) |
| SC1 | `cargo fmt --check && cargo clippy … && cargo test --workspace` | 0 | GREEN by prior state (C12) |
| SC2 | `test "$(grep -l 'fn open_store' …\| wc -l)" -eq 0 && test -f …/store.rs` | 1 | RED: 2 `open_store` copies (formula.rs:75, gate.rs:95) |
| SC3 | `cargo test -p pim-cli discovery …` | 1 | RED, expected |
| SC3b | `cargo test -p pim-cli resolve_ -- --list \| grep -q resolve_ && …` | 0 | GREEN by prior state (C4) |
| SC3c | `cargo test -p pim-cli app_ …` | 1 | RED, expected |
| SC4 | `ready --help \| grep -q -- --namespace && ! … --iotas` | 1 | RED, expected (`--iotas` present, ready.rs:28) |
| SC4b | `cargo test -p pim-cli init_ …` | 1 | RED, expected |
| SC5 | `cargo test -p pim-cli node_ …` | 1 | RED, expected |
| SC6 | `grep -q appspec_violation crates/pim-cli/tests/node_cli.rs && …` | 2 | not-yet-dischargeable (named path absent) |
| SC7 | `cargo test -p pim-cli edge_ …` | 1 | RED, expected |
| SC8 | `cargo test -p pim-cli label_comment …` | 1 | RED, expected |
| SC9 | `cargo test -p pim-core commands_ … && cargo test -p pim-cli convenience_ …` | 1 | RED, expected |
| SC9b | `cargo test -p pim-cli dynamic_help …` | 1 | RED, expected |
| SC10 | `grep -q 'claim' scripts/harness-smoke.sh && bash scripts/harness-smoke.sh` | 1 | RED, expected |
| SC11 | `for v in …; do grep -q -- "$v" skills/pim/SKILL.md \|\| exit 1; done` | 1 | RED, expected |
| SC11b | `cargo run -q -p pim-cli -- --json prime \| grep -q resolution` | 1 | RED, expected |
| SC12 | `grep -q '^## Decision' docs/adr/0012-… && grep -Eq 'D1 …' docs/architecture.md` | 2 | not-yet-dischargeable (named path absent) |
| SC13 | `bd list --json \| grep -q 'pim-node' && … jq -e '.[0].status == "closed"'` | 1 | RED, expected |
| spike (a)(c)(d) | `$(mktemp -d)` bin with `pim-core` path dep: `_config` create under issue spec; swap via `with_appspec`; user-ns create under `_config` spec; stamps under issue spec | 0 | unknown_kind / Ok / unknown_kind / Ok(1) (C1, strengths) |
| spike (b) | `$(mktemp -d)` clap 4.6.7: first-pass `ignore_errors+allow_external_subcommands` vs argv pre-scan; `--help` | 0 | clap first-pass drops trailing `--namespace`; pre-scan works both orders; help lists `remember` (C3) |
| p1-C1 holds | `grep -c appspec_violation plan.md` | 0 | 7 hits; `error.rs:68,75` maps AppSpecViolation→2; `envelope.rs:105-109` still lacks the arm (1.1 adds it) |
| p1-C5 holds | `grep -c 'explicit .cwd.' plan.md` | 0 | 1 |
| p1-C7 holds | `grep -c 'enum Opened' plan.md` | 0 | 1 |
| p1-C3/C4/C11/C12 hold | SC13 uses `jq -e`; SC10 greps `claim`; SC5 lists `node_git_`+`node_sqlite_`; SC4 asserts `--namespace` AND `! --iotas` | 0 | v2 variants, intent preserved |
| p2-C1 | `grep -n 'Issue 3.2' -A1 plan.md` | 0 | phantom in v2 (C6) |
| p2-C2 holds | `grep -c byte-equal plan.md` | 0 | 2 |
| p3-C1 holds | `grep -c '"appspec_violation" => 2' plan.md` | 0 | 3 |
| cross-ns edge claim | `sed -n 417,425p;440,446p store.rs` | 0 | target-ns check present, `edge.to` ns unchecked |
| residue | `git status --short`; temp dirs removed | 0 | clean |

## Missing
- Attach/swap sequencing for the single store-wide spec (C1).
- Merge semantics for `_config` nodes under concurrent replicas (C7).
- `pim namespace create` semantics: a namespace has no object in the core; what node does `create` write?
- Dependency 3.2 → 2.2 (C6); `tabled` dependency (C8).
- Behaviour of `--raw` on `_config` (should be refused; `appspec` nodes are "immutable").

## Gate Assessment
Start gate human; capability gate (Rust toolchain) blocks 1.1 only, its condition is independent of its `Blocks` set (no cycle), and 1.1 is the earliest issue — correctly frontloaded. Measured: `cargo --version && cargo clippy --version && cargo build -q -p pim-cli` exercised by SC1 run, exit 0. Reconcile gate standard.

## Upstream Assessment
`no-upstream-issues` justified; `gh issue list` evidence dated and the closed #1 noted. Tracker-at-execute-start via `/yf-beads-upstream` consistent with AGENTS.md. `pim-yzx` closure is in 4.4/SC13. No supersedes/partials to assess. The superseded draft is recorded in Motivation and will be recorded in ADR 0012 (4.3), which is adequate provenance.

## Resolutions

All concerns resolved by the main session on 2026-10-22 (Missing items — namespace kind in _config, --raw refused on _config — folded into 1.2); pass frozen.
| Concern | Severity | Resolution | Actor | Status |
| :-- | :-- | :-- | :-- | :-- |
| C1 single store-wide spec; swap sequencing | medium | Approach now states the one-spec-per-Store fact and the open→fold _config→_config-spec writes→with_appspec(bound) sequencing; `Opened::with_spec`; 1.2 implements; no command writes both namespaces in one apply | main-session | resolved |
| C2 "no core changes" vs 3.1 | medium | Heading and S7 reworded: Store/journal/merge untouched; pim-core::appspec gains a parse-only [[commands]] section | main-session | resolved |
| C3 first-pass parse loses trailing globals | medium | 3.2 and R3: globals resolved by argv pre-scan (both forms, any position); dynamic_help tests cover flag-after-verb | main-session | resolved |
| C4 SC3b green by existing test | medium | SC3b filter renamed `resolve_ns_` with `grep -q resolve_ns_bound` | main-session | resolved |
| C5 readiness from superseded pass | medium | This pass-4.md is on disk before any approval; ready-check now keys on it. Upstream yoshiko-flow follow-on (plan.md hash vs latest pass) to be filed at land-the-plane with pim-o5u | main-session | resolved |
| C6 3.2 → 2.2 dep | low-medium | 3.2 depends-on now 3.1, 2.2, 2.4, 2.5 | main-session | resolved |
| C7 concurrent-replica binding merge | medium | Approach "Merge semantics for _config": appspec dedup by hash, binding winner by (created_at, node id), `app list` reports ambiguous, `bind` repairs; R9 added; 1.2 tests a two-replica merge | main-session | resolved |
| C8 tabled dependency | low | 2.3 names tabled (MIT) as a new dependency | main-session | resolved |
| C9 named-check set | low | Closed set enumerated in Approach and 3.1: {same_kind, assignee_set_to_other}; a third is an ADR amendment | main-session | resolved |
| C10 stamp overwrite via --set | low | 2.2 refuses --set app/app_hash unless --raw | main-session | resolved |
| C11 --help outside a store | low | 3.2 falls back to the static tree on open/resolve failure; tested | main-session | resolved |
| C12 SC1 green (regression guard) | low | SC1 labelled as a regression guard, green by design | main-session | resolved |
