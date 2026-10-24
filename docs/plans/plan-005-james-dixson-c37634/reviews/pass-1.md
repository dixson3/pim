---
type: Review
okf_spec: OKF-PLAN
description: "[red-team] Pass 1 (reading): REVISE"
pass: 1
mode: reading
date: '2026-10-24'
---
# Plan Red-Team: plan-005-james-dixson-c37634

## Verdict: REVISE
**Status:** all 8 concerns resolved by main-session (2026-10-24); Missing items resolved: `sync` excluded + follow-on, `init(dir, app)` exposed, actor pinned in 4.1, R7 (Linux unmeasured), 4.1 names the build steps; gate Condition/Instructions aligned; 4.4 notes the plan tracker. Frozen.
**Mode:** reading

## Strengths
- Both findings are measurement-backed and the plan's load-bearing claims re-check: `rg -c '#\[test\]' crates/pim-cli/tests` = 58, `CARGO_BIN_EXE_pim` in all 13 test files, `rg '^use pim_cli' crates/pim-cli/tests` = 0 hits, `crates/pim-cli/src/lib.rs` absent, exactly 5 `ArgMatches` signatures (`appcmd.rs:307`, `builtins/mod.rs:60`, `readiness.rs:41`, `gate_resolve.rs:90`, `gate_show.rs:30`), `generic_verb_names` the single root-crate dependency (`builtins/mod.rs:174` → `main.rs:173`).
- `apps/issue.toml` has the fixture rows the SC sequence needs: `create` (149), `claim` (168), `close` (177), `ready` builtin `readiness` (202), `gate.resolve` (207), `gate.show` (212).
- `crates/pim-py/Cargo.toml:23` is `pim-node = { path = "../pim-node", default-features = false }` and `pim-node/src/lib.rs:23-26` gates `binding` behind `cfg(feature = "napi")` — R6 and the EXP-002 "pim-py inherits gix" inference are consistent with the tree.
- Capability gate is reachable and green today: `cargo clippy --version && node --version && npm --version && uv --version && uvx maturin --version` → exit 0 (clippy 0.1.99, node v24.20.0, maturin 1.15.0).
- SC rows are clause-form with concrete commands; SC2/SC4/SC5/SC6/SC8 are RED today as expected (`! test -f crates/pim-cli/src/appcmd.rs` fails; no `## Amendment 1` in ADR 0010; no `scripts/binding-parity.sh`).
- Beads `pim-71y`, `pim-1jg`, `pim-1ya` exist and are open; #4 is wired to 2.2 and 3.1; D1–D6 each state a rationale.

## Concerns
| # | Severity | Basis | Concern | Recommendation |
| :-- | :-- | :-- | :-- | :-- |
| C1 | medium | measured: `rg -n '^pub fn\|^impl\|^pub struct' crates/pim-cli/src/envelope.rs` → `Envelope` (39), `exit_code_for` (103); `rg -n 'fn outcome_of' crates/pim-cli/src` → `main.rs:213` | Plan contradicts itself on where the envelope lives. Approach layer 1: "the envelope and exit codes stay in `pim-cli/src/main.rs`"; layer 2 lists `Envelope` as part of the clap shell. Issue 1.1 `git mv`s `envelope` into `pim-app`, and D1 says `pim-app` holds "envelope shaping". `exit_code_for` is in `envelope.rs`, not `main.rs`. An executor following 1.1 moves it; one following the Approach keeps it. | Pick one and align all three statements. Moving `envelope.rs` (Envelope + `exit_code_for`) into `pim-app` is the better choice — bindings need the same code→message shaping for `[code] message` — then reword Approach to "the envelope *wrapping* and process exit stay in `main.rs`". |
| C2 | medium | measured: `rg -c '#\[arg\(' crates/pim-cli/src/{node,dag,app,ref_cmd}.rs` → 23 + 9 + 8 + 5 = 45 derive fields; `rg -n 'derive\(.*Args' crates/pim-cli/src/node.rs` → `#[derive(Debug, Args)]` with no `Deserialize` | The plain-data seams in 1.2 cover only `appcmd::run` and `Builtin::run`. The ~20 generic-verb methods in 2.1 (`nodeCreate`, `nodeUpdate`, `nodeList`, `edgeAdd`, …) take clap derive structs (`CreateArgs`, `UpdateArgs`, `ListArgs`, …) that have no plain-data constructor. The plan never says what the Node/Python *input* shape is or how 45 fields get into those structs — that is either 45 fields of hand-written napi + pyo3 glue (×2) or a missing seam. D2 promises "same argument names as the CLI" but nothing establishes the mapping. | Add to 1.2: derive `serde::Deserialize` on the arg structs with `#[serde(rename_all = "kebab-case")]`/explicit renames matching the clap long names, and a unit test asserting serde field names == `Cli::command()` arg ids. Binding methods then take one JSON object (`nodeCreate(args: object)`) deserialized at the boundary. State this in 2.1/3.1 so the method table is derivable from one list (R5). |
| C3 | medium | inferred: EXP-001 marks "one long-lived Context vs per-call open" **Uncorroborated**; `UserCtx::open`/`Ctx::open` = 16 call sites, each re-folds; plan 2.1 `open(store, ns, opts)` returns a handle reused across calls | `Context` holds `Resolved{ns, binding, spec}` captured at `open`. A handle used for `appBind` → `run('create')`, or `init --app issue` (2.2 test) → verbs, has a stale `binding`/`spec`. The CLI never sees this because every invocation re-resolves. The plan does not decide whether `Context` is re-resolved per call or invalidated on mutation, and no test exercises bind-then-run on one handle. | In 1.2 define `Context` as: store handle long-lived, `Resolved` recomputed per verb call (cheap: `_config` read) — or make `appBind`/`init` refresh it. Add to 2.2's test: `init --app issue` and `appBind` on an already-open handle followed by `run('create')`. |
| C4 | low-medium | inferred: `apps/issue.toml` `[[commands]].args` are all value-taking (`positional`/`flag` with VALUE); builtins carry switches (`--explain`, `--run`, `--reject`); `ArgDef{switch: bool}` is defined but the map is `BTreeMap<String,String>` | How a switch is represented in the map (key present? `"true"`? `"1"`?) is unspecified, and `collect_args` was only probed against valued args. Node signature `args: Record<string,string>` cannot express a boolean idiomatically; a mismatch here produces a parity diff on `ready --explain` and `resolve --run`. | Specify the convention in 1.2 (`"true"`/`"false"` with absent = false), add `collect_args_switch_*` tests, and widen the TS type to `Record<string, string \| boolean>` with coercion at the boundary. |
| C5 | low-medium | measured: `crates/pim-node/src/lib.rs:21-26` — `pub mod facade;` unconditional, `mod binding` behind `cfg(feature = "napi")`; `crates/pim-py/src/lib.rs:13` `use pim_node::Facade` | Issue 2.1 says "new `#[napi] class Pim`" but not that the verb/builtin logic goes into the binding-neutral `facade` module with only the napi glue in `binding.rs`. If an executor puts logic in the `#[napi]` impl, 3.1 cannot reuse it under `default-features = false` and R6's mitigation fails. | Reword 2.1: extend `facade::Facade` (or a new `facade::Pim`) with `Value`-in/`Value`-out methods; `#[napi] class Pim` in `binding.rs` is a thin wrapper. Add `cargo check -p pim-node --no-default-features` to SC4. |
| C6 | low | measured: `grep -qi 'bindings' skills/pim/SKILL.md` → exit 0 today | SC7's first clause is already green; it cannot distinguish the plan's work from the prior state (#384). The row as a whole is still RED (node README clause exits 1), so the SC is not broken, but the clause carries no signal. | Change to `grep -q '^## Bindings' skills/pim/SKILL.md` (or the exact heading 4.2 will add). |
| C7 | low | inferred: SC9 uses `bd list --json \| grep -qi 'publish'`; `bd list` defaults to open issues and `grep` matches any field | A substring match on the whole JSON is a weak witness; it would also pass on a description that merely mentions publishing. | Use `bd list --json \| jq -e 'any(.[]; .title \| test("publish"; "i"))'` and, for the typed-wrapper follow-on, a second clause so both D5 and D2 follow-ons are checked. |
| C8 | low | inferred: Issue 1.1 says "`main.rs` unchanged in dispatch" while also requiring `check_spec(spec, generic: &[&str])` and the `generic_verb_names` move | `main.rs` *must* change in 1.1 (pass the list, `use pim_app::…`). "Unchanged in dispatch" is the intent, but the wording invites a "no edits to main.rs" reading. | Say "argv→verb dispatch table in `main.rs` byte-for-byte; imports and the `check_spec` call site change". |

## Missing
- **`sync` in the binding surface.** EXP-002 rec 5 requires a decision (expose with a `git`-on-PATH note, or exclude). Neither 2.1 nor 3.1 lists `sync`, and 4.2 does not say to document the omission. State it in D4 or 2.1.
- **`init` as a binding method.** 2.2's test calls `pim_app::init` from Rust; whether Node/Python hosts get `init(dir, app)` (which writes `.pim/pim.toml` + `.gitignore` to a cwd) is unspecified, yet the parity fixture starts with `init --app issue`.
- **Actor alignment in the parity harness.** `claim` sets `assignee = "{actor}"`; the CLI reads `PIM_ACTOR`/`USER`, the bindings take `opts.actor`. 4.1 masks `id`/`*_at`/`store` but not `assignee`; the harness must pin the same actor on both sides or the diff fails on the first `claim`.
- **Linux/CI wheel.** EXP-002 explicitly did not measure Linux or the `uv`-driven CI wheel; R3/R4 cite macOS arm64 only. Either add a risk row or note the CI matrix is out of scope.
- **Issue 4.1 build prerequisites.** `node -e` against "the built addon" presumes `npm run build` (`napi build --platform --release`, `package.json:27`) ran; neither 2.1 nor 4.1 names the build step or where the parity script finds the `.node` file.

## Gate Assessment
- **Start Gate**: human, standard.
- **Capability Gate: Native toolchains**: reachable — its Test depends on nothing produced by 2.1/3.1, and it measured exit 0 today. Placement is correct (blocks the first issues that need node/maturin; 1.1/1.2 need only cargo). The Condition text "`d2` absent is acceptable" has no counterpart in Test or Instructions — harmless, delete it. Instructions say `uv tool install maturin` while Test uses `uvx maturin`; both resolve, but say one.
- **Reconcile Gate**: standard auto.
- No frontloading miss; no gate guards a step that produces its own evidence.

## Upstream Assessment
- #4 `include` → 2.2, 3.1 with D3 cited: correct and specific; the bead mapping (`pim-1ya`) is stated.
- #5 `exclude`: unrelated to bindings, justified.
- #1–#3 `exclude` as closed trackers: fine.
- Not listed but relevant: the plan proposes a new crate (`pim-app`) and an ADR 0010 amendment that reverses an "no gix in bindings" statement; neither has an upstream tracker. Per AGENTS.md ("one coarse tracking issue per plan") the plan's own tracker should be filed at execute time — note it under 4.4 or the reconcile step.

## Resolutions
| Concern | Severity | Resolution | Actor | Status |
| :-- | :-- | :-- | :-- | :-- |
| C1 | medium | `envelope.rs` moves to `pim-app`; Approach layer 1/2 reworded: only wrapping (`main::outcome_of`), printing and exit stay in `main.rs` | main-session | resolved |
| C2 | medium | 1.2 adds `serde::Deserialize` on all generic-verb arg structs (field names = clap long names) + `argnames_match_clap` test; 2.1/3.1 take one args object per verb | main-session | resolved |
| C3 | medium | Approach + 1.2: store handle long-lived, `Resolved` recomputed per verb call; 2.2 test adds `init`/`appBind` on an open handle followed by `run('create')` | main-session | resolved |
| C4 | low-medium | Switch convention `"true"`/`"false"`, absent = false, stated in Approach and 1.2; `collect_args_switch_*` tests; TS/py types widened to `string | boolean`; 2.2 tests `ready --explain` and `gate.resolve --run` | main-session | resolved |
| C5 | low-medium | 2.1 reworded: logic in `facade::Pim` (`Value` in/out), `#[napi] class Pim` thin; SC4 adds `cargo check -p pim-node --no-default-features`; R6 updated | main-session | resolved |
| C6 | low | SC7 first clause now `grep -q '^## Bindings' skills/pim/SKILL.md`; 4.2 names that heading | main-session | resolved |
| C7 | low | SC9 uses `jq -e any(.title | test("publish"))` and a second clause for `typed wrappers`; 4.4 names the follow-on titles | main-session | resolved |
| C8 | low | 1.1 reworded: dispatch table byte-for-byte; imports and the `check_spec` call site change | main-session | resolved |
