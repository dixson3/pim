---
type: Review
okf_spec: OKF-PLAN
description: "[red-team pass 1, reading] REVISE — 7 concerns: validate_spec(known_builtins) contradicts 'core unchanged' (measured); reserved-name rejection is not current behaviour; existing builtin_names() means generic verbs (term clash); provenance [readiness] block underspecified incl. derived-from; 1.2/2.2 ordering leaves main.rs referencing deleted modules; SC6 lacks embedded-copy diff; SC7 vacuous; defaults value type; prime untested; envelope shape unpinned."
plan: plan-004-james-dixson-cd0d76
pass: 1
date: 2026-10-22
---
# Plan Red-Team: plan-004-james-dixson-cd0d76

## Verdict: REVISE
**Mode:** reading

## Strengths
- Code citations check out: `ready.rs` is 138 lines and `gate.rs` 214 (measured `wc -l`); `CommandSpec` at `commands.rs:90-110` has exactly the fields and `deny_unknown_fields` the plan states; `appcmd.rs` exposes `prescan` (38), `resolve_commands` (79), `clap_command` (88), `run` (288); `apps/issue.toml:50-82` holds the three readiness roles and `[readiness]`; `apps/provenance.toml:75` has `blocking = true` on `derived-from` with no `[readiness]` table.
- Gate placement is correct: the only capability gate (Rust toolchain) blocks 1.1, the root, and its condition does not depend on anything inside its Blocks set.
- Dependency chain is a clean DAG (1.1 → 1.2/1.3 → 2.1 → 2.2/2.3 → 3.1/3.2 → 3.3); every issue's preconditions are produced by a declared predecessor.
- All bundle checkers pass (doc_lint, plan_extract --strict, gate_consistency, okf reindex, audit).
- SC5, SC7, SC8, SC9, SC10 are RED today (measured below), so the criteria distinguish the plan's work from prior state.

## Concerns
| # | Severity | Basis | Concern | Recommendation |
| :-- | :-- | :-- | :-- | :-- |
| C1 | medium-high | measured: `sed -n 369-376p crates/pim-core/src/appspec.rs` + `grep -rn "validate_spec()"` → `validate_spec(&self)` takes no parameters and is called only from `AppSpec::from_toml`, which is itself called from 4 CLI sites (`config.rs:80,120,507`, `init.rs:193`) | Issue 1.3 and R1 say `validate_spec` takes `known_builtins: &[&str]`, but S4 says "pim-core unchanged except the parse-only CommandSpec fields". These contradict: adding the parameter changes a public core API and `from_toml` (which validates internally) must either grow the same parameter or stop validating builtins — in which case a spec with an unknown builtin id passes `from_toml` and 1.3's "rejected at import" is not where the plan says it is. The plan does not declare which. | Pick one and state it in S4 and 1.3: (a) split a core `validate_builtins(&self, known: &[&str])` called by the CLI after `from_toml` (core API addition, declared), or (b) keep the id check entirely CLI-side in `init`/`config` bind paths and have core only enforce "exactly one of create/update/list/builtin" + `defaults` shape. Name the 4 `from_toml` call sites that must gain the check. |
| C2 | medium | measured: `sed -n 251-262p crates/pim-cli/src/main.rs` → app commands whose name is in `builtin_names()` are silently skipped (`continue`); `grep -n reserved crates/pim-core/src/appspec/commands.rs` → only arg names are reserved, not command names | R3's mitigation "generic verb names are reserved and rejected at import" is not current behaviour: a `[[commands]]` row named like a generic verb is dropped at dispatch, not rejected. And core cannot know the CLI's generic verb list without the same parameter problem as C1. | Either add this rejection to 1.3 explicitly (same `known` mechanism as the builtin ids, passing the generic verb list), or downgrade R3's mitigation to "shadowed rows are skipped at dispatch (existing behaviour)" and accept that. |
| C3 | medium | measured: `grep -n "fn builtin_names" crates/pim-cli/src/main.rs` → an existing `builtin_names()` already means *generic clap verbs* | The plan uses "builtin" for the opposite concept (spec-enabled registry verbs). Issue 2.2 edits `main.rs` where both meanings will coexist; the 2.2 error text "bind an app that exposes `readiness`" and the ADR amendment will be read against a codebase where `builtin` = generic. | Rename the existing helper (`generic_verb_names()`) in 2.2, or pick a different registry term (`enabled`/`native`) and apply it consistently in schema (`builtin =`), ADR, and SKILL.md. |
| C4 | medium | measured: `sed -n 10-33p crates/pim-core/src/appspec/readiness.rs` — roles are `Dependency` (from blocked until to satisfied), `Blocker`, `Children`, `Parent`; satisfied = tombstoned OR status in `done_statuses` OR resolved gate | R4's provenance definition ("a claim is pending while any `supports`/`refutes` edge targets an open `evidence` node") maps to `readiness = "dependency"` on `supports`/`refutes` with `done_statuses = ["closed"]` — coherent for the *claim* side. But: (i) `derived-from` is already `blocking = true` and defaults to `Dependency` role (`appspec.rs:259`), so `pending` would also block claims on unfinished parents of derivation chains, which R4 does not mention; (ii) `actionable_statuses` for claims must be chosen (`proposed`? `contested`?) and `exclude_kinds` for `source`/`evidence`, none of which 2.3 states; (iii) the current `[readiness]` validation at `appspec.rs:468-473` requires a `Parent` role whenever `Children` is used — fine here, but 2.3 should say the roles it sets. | In 2.3 write the full `[readiness]` block for provenance (actionable_statuses, done_statuses, exclude_kinds) and the `readiness =` role on `supports`, `refutes`, and `derived-from`; decide whether `derived-from` keeps its blocking role under `pending`. |
| C5 | low-medium | inferred: 1.2 says "existing tests re-pointed through the builtin API" while 2.2 deletes the clap variants; between 1.2 and 2.2 (1.3, 2.1) the crate must still compile with `ready.rs`/`gate.rs` gone but `Command::Ready/Gate` present in `main.rs` | Issue ordering leaves an intermediate state where `main.rs` references deleted modules. SC2 (ready.rs gone) is discharged by 1.2 but `main.rs` still imports them until 2.2. | Either let 1.2 leave thin shims in `ready.rs`/`gate.rs` delegating to the registry (and move the "deleted" assertion of SC2 to 2.2), or merge the `main.rs` variant deletion into 1.2 with 2.2 keeping only the error text + prime table. |
| C6 | low | measured: `grep -c 'ready' ~/.agents/skills/pim/SKILL.md` → 2; `grep -n 'pim-cli/apps' crates/pim-cli/src/init.rs` → embedded via `include_str!("../apps/…")` | Installed skill copy still documents `pim ready`; 3.1 notes `skills/install.sh --force` as an operator close step — adequate. Embedded spec copies are resynced per 2.3; the plan does not say how "match" is verified for SC6. | Add a `diff -q apps/issue.toml crates/pim-cli/apps/issue.toml` (×3) clause to SC6's verification. |
| C7 | low | inferred: SC1 is marked "green today by design" and discharged by 1.1 | A criterion green before any issue runs cannot distinguish plan work from prior state (#384). It is honestly labelled, so this is informational. | Keep as regression guard; no change needed beyond the label already present. |

## Measurements
| Check | Command | Exit | Note |
| :-- | :-- | --: | :-- |
| doc_lint | `uv run $S/doc_lint.py --path $P/plan.md --json` | 0 | PASS, 0 errors / 0 warnings |
| plan_extract | `uv run $S/plan_extract.py $P --json --strict` | 0 | 3 epics extracted |
| gate_consistency | `uv run $S/gate_consistency.py $P --json` | 0 | PASS, 3 gates, 1 evaluated |
| okf reindex | `uv run $S/okf.py reindex --check $P --json` | 0 | clean |
| plan_manager audit | `uv run $S/plan_manager.py audit $P --json-output` | 0 | pass, okf_native |
| plan_manager ready-check | `uv run $S/plan_manager.py ready-check $P --json` | 3 | expected: no `reviews/pass-N.md` yet |
| SC5 pre-state | `cargo run -q -p pim-cli -- --help \| grep -cE '^  (ready\|gate) '` | — | 2 matches → SC5 RED today |
| SC7 pre-state | `grep -c 'init --app issue' scripts/harness-smoke.sh`; `grep -c ready scripts/harness-smoke.sh` | — | 2 / 0: smoke already binds issue but never runs `ready`; SC7's grep clause is **already green**; the `bash harness-smoke.sh` clause is the only live part (see Missing) |
| SC8 pre-state | `grep -c builtin skills/pim/SKILL.md; grep -ci shape …` | — | 0 / 0 → RED; SKILL.md:79,81 list `ready`/`gate` as generic |
| SC9 pre-state | `grep -c '^## Amendment 1' docs/adr/0012-…md` | — | 0 → RED |
| SC10 pre-state | `bd show pim-0cz --json \| jq .[0].status` | — | `open` → RED |
| validate_spec signature | `sed -n 388p crates/pim-core/src/appspec.rs` | — | `pub fn validate_spec(&self)` — no `known_builtins` param (C1) |

## Missing
- SC7's first clause (`grep -q 'init --app issue'`) is already satisfied; the smoke script contains no `ready` invocation at all, so "runs `ready` only after bind" is vacuously true before work. Add a positive clause: `grep -q 'pim .*ready' scripts/harness-smoke.sh` so 3.1 must actually add the call.
- No statement of the `defaults` value type contract: `BTreeMap<String, serde_json::Value>` on a struct deriving `Eq` — `serde_json::Value` implements `Eq`, but mixing `toml` deserialization into `serde_json::Value` needs a `toml::Value → serde_json::Value` mapping (datetimes have no JSON form). State the accepted scalar set (bool/int/string) or use `toml::Value`.
- `prime` output change (2.2) has no success criterion or test name; add a `prime_lists_builtins_*` test or fold into SC5.
- No JSON-envelope compatibility note: `ready`/`gate` today emit specific `--json` shapes consumed by the installed skill; 1.2 says "existing behaviour preserved" but no SC pins the envelope.

## Gate Assessment
Start gate (human) and Reconcile gate are standard. The Rust-toolchain capability gate blocks 1.1 (the root), is `auto`/probe with a runnable test, and its condition does not depend on any artifact inside its Blocks set — reachable and frontloaded. No additional gates needed; the plan has no destructive or external-write step beyond bead close (3.3) and the upstream tracker, both operator-authorized by protocol.

## Upstream Assessment
`no-upstream-issues` is correctly recorded with the measured `gh issue list` result and date. The coarse tracker is deferred to execute start via `/yf-beads-upstream`, consistent with AGENTS.md ("one coarse tracking issue per plan"). Follow-on for napi/pyo3 bindings (3.3) is correctly a new bead extending `pim-71y`/`pim-1jg` rather than scope. No supersedes or partials to assess.

## Resolutions

All concerns resolved by the main session on 2026-10-22. Missing items: SC7 gains a positive `pim .*ready` clause; `defaults` typed as toml scalars; `prime_lists_builtins` test in SC5; `builtin_envelope_*` golden tests pin the JSON shapes (SC2). Pass frozen.
| Concern | Severity | Resolution | Actor | Status |
| :-- | :-- | :-- | :-- | :-- |
| C1 validate_spec parameter vs core unchanged | medium-high | S4 now declares one core API addition `AppSpec::validate_builtins(&self, known)`, called at the four named CLI sites; `validate_spec` signature unchanged; 1.3 rewritten accordingly | main-session | resolved |
| C2 reserved generic names | medium | `validate_builtins` also rejects command names that collide with generic verbs at import; R3 rewritten; test `builtin_spec_rejects_generic_name` | main-session | resolved |
| C3 builtin term clash | medium | 1.1 renames the existing `builtin_names()` to `generic_verb_names()`; `builtin` reserved for the registry | main-session | resolved |
| C4 provenance readiness underspecified | medium | 2.3 writes the full `[readiness]` block (actionable/done statuses, exclude_kinds) and per-edge roles: `blocker` on supports/refutes, `dependency` kept on derived-from; R4 updated | main-session | resolved |
| C5 1.2/2.2 intermediate state | low-medium | 1.2 leaves thin shims; 2.2 deletes them; the file-absence assertion moved from SC2 to SC5 | main-session | resolved |
| C6 SC6 embedded diff | low | SC6 adds `diff -q` for all three embedded copies | main-session | resolved |
| C7 SC1 green by design | low | Label retained; no change | main-session | resolved |
