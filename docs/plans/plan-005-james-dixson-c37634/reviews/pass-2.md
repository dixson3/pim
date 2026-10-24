---
type: Review
okf_spec: OKF-PLAN
description: "[red-team] Pass 2 (reading): REVISE"
pass: 2
mode: reading
date: '2026-10-24'
---
# Plan Red-Team: plan-005-james-dixson-c37634

## Verdict: REVISE
**Status:** all 7 concerns resolved by main-session (2026-10-24); Missing: CLI-only verb list stated (sync, formula, prime, app import/export), `with_store!`/`Opened` made pub, `config_spec()` passes `&[]`. Frozen.
**Mode:** reading

## Pass-1 resolution check (all landed in plan.md)
| Concern | Plan text found | Holds |
| :-- | :-- | :-- |
| C1 envelope location | Approach 1: "`envelope.rs` (`Envelope`, `exit_code_for`, …) moves to `pim-app` … only the envelope *wrapping* (`main::outcome_of`), printing and process exit stay in `pim-cli/src/main.rs`" | yes |
| C2 serde on arg structs | Approach 1: "additionally derive `serde::Deserialize` with field names equal to their clap long names"; 1.2: "`argnames_match_clap` (serde field names == `Cli::command()` arg ids…)" | landed — but internally inconsistent, see C3 below |
| C3 stale Resolved | Approach 1: "`Context` keeps the store handle open … but recomputes `Resolved{ns, binding, spec}` on every verb call"; 2.2 test "`init(dir, "issue")` on an already-open handle followed by `run('create')`" | landed — but incomplete, see C1 below |
| C4 switch convention | Approach 3: "strings `"true"`/`"false"`, absent meaning false … `Record<string, string \| boolean>`"; 1.2 `collect_args_switch_*` | yes |
| C5 facade-neutral logic | Approach 3 + 2.1: "verb logic goes in the binding-neutral `facade` module … `#[napi] class Pim` … thin"; SC4 has `cargo check -p pim-node --no-default-features` | yes |
| C6 SC7 clause | `grep -q '^## Bindings' skills/pim/SKILL.md`; 4.2 names the heading | yes (`rg -c '^## Bindings' skills/pim/SKILL.md` → 0 today) |
| C7 SC9 | `jq -e 'any(.[]; .title \| test("publish"; "i"))'` + `typed wrappers` clause; 4.4 names titles | yes |
| C8 1.1 wording | "argv→verb dispatch table in `main.rs` is byte-for-byte (imports and the `check_spec` call site change)" | yes |
| Missing items | `sync` excluded + follow-on (Approach 3, 4.4); `init(dir, app)` exposed (2.1); `PIM_ACTOR=parity`/`actor: "parity"` (Approach, 4.1); R7 Linux; 4.1 names build steps; gate text aligned; 4.4 tracker | yes |

## Strengths
- All eight pass-1 resolutions are present in the plan text, not just the resolutions table.
- Beads still open (`bd show pim-71y pim-1jg pim-1ya` → all `open`); capability gate measured green in pass 1; SC2/4/5/6/8 remain RED by construction.
- `generic_verb_names` (`main.rs:173`) is derived from `Cli::command()`, so the 1.1 "clap list equals constant" test is cheap and real.
- `scripts/harness-smoke.sh` already builds `pim-cli` (`line 23`) and runs the same `init --app issue → create → ready → claim → list → close` loop the parity fixture mirrors; `PIM_BINDINGS=1` opt-in keeps it fast by default.

## Concerns
| # | Severity | Basis | Concern | Recommendation |
| :-- | :-- | :-- | :-- | :-- |
| C1 | medium | measured: `rg -n 'fn with_appspec' crates/pim-core/src/store.rs` → `193: pub fn with_appspec(mut self, spec)` (consuming); `config.rs:695-706` `for_config_writes`/`for_user_writes` consume `Ctx` and bake the spec into `handle.opened`; `init.rs:115` attaches the `_config` spec | The pass-1 C3 fix ("recompute `Resolved` per call") does not cover the AppSpec **attached to the store handle**. On a long-lived handle, `init`/`appBind` leave the `_config` spec (or no spec) attached to `Opened`; the next `run('create')` validates against the wrong spec even though `Resolved.spec` is fresh. The CLI never hits this because each process attaches once. | In 1.2 state that per-call resolution also **re-attaches** the spec: add `Opened::set_spec(&mut self, Option<AppSpec>)` (or `mem::take` + `with_spec`) and call it from every verb entry, `_config` spec for config writes, bound spec (unless `raw`) for user writes. Keep the 2.2 stale-handle test; it is the witness. |
| C2 | medium | measured: `rg -n 'gate' apps/provenance.toml` → 0 hits; `rg -n 'builtin = ' apps/provenance.toml` → only `readiness` (180); `gate.resolve`/`gate.show` enabled only in `apps/issue.toml:209,214`; `gate` kind at `issue.toml:34` | 4.1's fixture runs "`gate.show`/`gate.resolve` on a `provenance` namespace". Provenance does not enable those builtins, so all three surfaces return the disabled-builtin `invalid_args` error — the harness would be diffing error envelopes, not `data`, and SC6 cannot discharge as written. | Run the gate steps on the `issue` namespace (create a `gate` kind node, `gate.show`, `gate.resolve`), or add gate commands to `provenance.toml` as an explicit 4.1 deliverable. Keep one negative case (`builtin('gate.show')` on provenance → same error on all sides) if that was the intent. |
| C3 | medium | measured: `rg -c 'long = "'` → 11 renames (`prop`, `prop-str`, `label`, `set`, `set-str`, `add-label`, `rm-label`, `stamp`, `type`…); 16 positional fields with no `#[arg]`; 14 verbs are **inline enum variants** (`Show { id }`, `Close { id, reason, by }`, `Edge::Add {…}`), not structs; 9 `bool` fields | The serde commitment is under-specified three ways: (a) Approach says serde names = clap **long names**, 1.2's test says serde names == clap **arg ids** — for `#[arg(long = "prop")] props` the id is `props` and the long is `prop`, so the two statements cannot both hold; (b) positionals have no long name, so the rule is undefined for `id`/`from`/`to`/`label`/`text`; (c) 14 verbs have no struct to derive on — the executor must hoist variant fields into structs (a clap-visible refactor the 58 tests cover, but the plan says "~5.2k lines move unchanged"). Separately, 2.1 says binding booleans are "coerced to `"true"`/`"false"`" for generic verbs, but serde `bool` fields (`yes`, `open`, `closed`, `incoming`) reject strings. | Rewrite the rule: serde name = `Arg::get_long()` when present, else the positional's id; test compares against `get_long().unwrap_or(get_id())`. Name the struct-hoist for the 14 inline variants in 1.1 (`Show(ShowArgs)` etc.) and add `#[serde(default)]` for `Vec`/`bool`/`Option` fields. Split the switch convention: BTreeMap path (`run`/`builtin`) uses `"true"`/`"false"`; derive-struct path uses JSON booleans. |
| C4 | medium | measured: `uv run --directory crates/pim-py --no-sync pytest --version` → exit 2 `Failed to spawn: pytest`; `crates/pim-py/pyproject.toml` has `dependencies = ["pydantic>=2,<3"]` and no dev group; `tests/conftest.py` docstring names `uv run --with maturin --with pydantic --with pytest pytest crates/pim-py/tests` | SC5's verification command cannot go green: `pytest` is not a dependency of the `pim-py` project, so `uv run --directory crates/pim-py pytest` fails before any test runs. Nothing in 3.1 adds it. | Either change SC5 to the conftest-documented command, or add `[dependency-groups] dev = ["pytest", "maturin"]` to `pyproject.toml` as a 3.1 deliverable and keep the SC5 form. |
| C5 | low-medium | measured: `ls crates/pim-node/` → no `node_modules`, no `package-lock.json`; `package.json:27` `"build": "napi build --platform --release"` needs `@napi-rs/cli` (devDependency) | 4.1 runs `npm --prefix crates/pim-node run build` but never runs `npm install`; on a clean checkout the harness fails at the first build step. SC4 does not exercise `npm run build` either, so 2.1's "`npm run build` produces `pim.node`" is unverified until 4.1. | Add `npm --prefix crates/pim-node ci` (commit a lockfile) or `npm install` to 4.1's build prelude; add `test -f crates/pim-node/pim.node` after the build in SC4 or SC6. |
| C6 | low | inferred: `node.rs:133` `#[arg(long, conflicts_with = "closed")]`; 1 occurrence in the four arg files | clap's `conflicts_with` is enforced only on the argv path; the serde path accepts `{open: true, closed: true}`. One known case; a parity diff on an error envelope, not data. | Note in 1.2 that cross-field clap constraints are re-checked in the verb body (or a `validate()` on the struct) so both paths return the same `invalid_args`. |
| C7 | low | inferred: `store.rs:308` `OpenMode {Existing, Create}`; `init.rs` opens with `Create`; 2.1 `open(store, namespace?, opts)` lists no mode | 2.2's test calls `init(dir, "issue")` on an already-open handle, but `open` defaults to `Existing` and fails on a store that does not exist yet. The test is only reachable if `open` can create. | Add `create?: boolean` to `open` opts (maps to `OpenMode`), or make `init` a static that returns a handle. |

## Missing
- **`formula` and `prime` move to `pim-app` (1.1) but have no binding method.** Consistent with the objective, but 4.2's "method table derived from the same verb list as the CLI flag table" will then differ from the CLI list; say explicitly which CLI verbs are CLI-only (`sync`, `formula`, `prime`, `app lint`).
- **`with_store!` is `pub(crate)`** (`store.rs:272`). If `facade::Pim` needs to touch `Opened` directly (e.g. for C1's re-attach), 1.2 must export it or wrap it; the plan's "plain-data verb functions" hides this only if every binding call goes through a `pim-app` fn.
- **`config_spec()` calls `check_spec(&spec)`** (`config.rs:81`); after the signature change it needs a generic list inside `pim-app` with no clap. State the rule (`_config` spec has no `[[commands]]` → pass `&[]`).

## Gate Assessment
- Start Gate: human, standard.
- Capability Gate: unchanged from pass 1, reachable, green today, correctly placed before 2.1/3.1. Condition/Instructions now consistent.
- Reconcile Gate: standard.
- No frontloading miss. No new gate needed for C1–C7; they are plan-text fixes.

## Upstream Assessment
- #4 include → 2.2, 3.1 unchanged and correct. #5, #1–#3 exclude justified.
- 4.4 now names the plan's own tracker; no change.

## Resolutions
| Concern | Severity | Resolution | Actor | Status |
| :-- | :-- | :-- | :-- | :-- |
| C1 | medium | Approach + 1.2: per-call resolution also re-attaches the spec via new `Opened::set_spec` at every verb entry (`_config` spec for config writes, bound spec unless `raw`); 2.2 stale-handle test retained as witness | main-session | resolved |
| C2 | medium | 4.1 fixture now runs the gate steps on the `issue` namespace (`create --kind gate`, `gate.show`, `gate.resolve`) and keeps one negative case on `provenance` diffing the error envelope | main-session | resolved |
| C3 | medium | Serde rule rewritten: name = `get_long()` else positional id; `#[serde(default)]` on Vec/bool/Option; 1.1 hoists the 14 inline-variant verbs into named structs; two boolean encodings split (JSON bool on derive path, "true"/"false" on map path); `argnames_match_clap` compares against `get_long().unwrap_or(get_id())` | main-session | resolved |
| C4 | medium | 3.1 adds `[dependency-groups] dev = ["pytest","maturin"]`; SC5 uses `uv run --directory crates/pim-py --group dev pytest` | main-session | resolved |
| C5 | low-medium | 2.1 commits `package-lock.json`; 4.1 prelude runs `npm ci` before `npm run build`; SC4 adds `npm ci && npm run build && test -f pim.node` | main-session | resolved |
| C6 | low | Approach + 1.2: `conflicts_with` re-checked in the verb body; `conflicts_rechecked` test on the serde path | main-session | resolved |
| C7 | low | 2.1 `open` opts gain `create?: boolean` mapping to `OpenMode::Create` | main-session | resolved |

Residue note: the C4 probe created `crates/pim-py/.venv`; it was removed (`git status --short` clean).
