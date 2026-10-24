---
type: Finding
okf_spec: OKF-PLAN
description: "Coupling is shallow — every verb already returns `Result<(Value, String)>`; only 4 `ArgMatches` signatures (builtins) and 1 crate-root symbol (`generic_verb_names`) block a lib split; `cargo check --lib` on the moved modules needs a 1-function stub; all 124 tests spawn the binary and stay unchanged."
experiment: EXP-001
date: '2026-10-24'
---
## Finding: EXP-001 — clap coupling of the extractable modules in crates/pim-cli

### Approach Tested

1. `rg -n` counts over `crates/pim-cli/src` for `clap::`/`ArgMatches`, `#[arg]/#[command]` derive attrs, `process::exit`, `println!`, `env::var`, `with_store!`, `fn ... global: &GlobalArgs, cwd: &Path`, `UserCtx::open`/`Ctx::open` call sites, filesystem reads/writes.
2. Read `main.rs`, `store.rs` (GlobalArgs/Opened/with_store!/open), `config.rs` (Resolved/Ctx/UserInfo/UserCtx), `appcmd.rs` (prescan/clap_command/Values/run), `builtins/mod.rs` + `gate_resolve.rs`, `envelope.rs`, `node.rs run`.
3. Compile probe: added `src/lib.rs` with `pub mod` of all 12 modules, `cargo check --lib`; then stubbed the one missing symbol and ran `cargo check --all-targets` + `cargo test -p pim-cli`.
4. Wrote a throwaway `collect_args(spec, BTreeMap) -> Result<BTreeMap>` reproducing clap's required/choices/default checks against `CommandSpec`, with a unit test. Probe file removed; worktree clean.

### Result

- **measured:** clap references per file — (`rg -c 'clap::|ArgMatches|Command::new|Arg::new'`): appcmd 7, builtins/gate_resolve 9, builtins/mod 4, gate_show 3, readiness 3, main 3, every other module 1 (the `use clap::{Args,Subcommand}` import). Derive attribute lines (`#[arg(`/`#[command(`): node 24, dag 13, app 10, formula 6, ref_cmd 6, store 5, init 2, main 4. Total derive-only modules: app, dag, formula, init, node, prime, ref_cmd, store (GlobalArgs).

- **measured:** `fn ... ArgMatches` signatures —: exactly 4 — `Builtin::run` trait method (builtins/mod.rs:60) and its 3 impls (readiness:41, gate_resolve:90, gate_show:30). `appcmd::run` (appcmd.rs:305) takes `matches: &ArgMatches` too (missed by that regex because it is a multi-line signature) — so 5 functions.

- **measured:** CLI-only side effects —: `process::exit`: 0 hits (main uses `ExitCode`). `println!/eprintln!`: main.rs 6, config.rs 1 (inside a `#[cfg(test)]` perf test, line 1000). `std::env::var`: only `store.rs:58-60` (`actor()`: PIM_ACTOR/USER/USERNAME). `std::env::current_dir`: main.rs only (`cwd()`). Filesystem outside the store: `store::find_local_config` (ancestor walk for `.pim/pim.toml`), `store::open_uri` (`create_dir_all`), `init.rs:50-77` (writes `.pim/pim.toml` + `.gitignore`), `app.rs:196,222` (`app import <file>` / `app export --out`).

- **measured:** `with_store!` uses —: 23 across 12 files (app 6, dag 3, prime 2, config 2, store 2, one each elsewhere). Each verb opens its own store: `UserCtx::open|Ctx::open` call sites = 16 across 12 files; 21 functions carry `global: &GlobalArgs, cwd: &Path`.

- **measured:** compile probe —: `cargo check --lib` with all 12 modules `pub mod`'d yields **1 error**: `error[E0425]: cannot find function generic_verb_names in the crate root --> builtins/mod.rs:174:26`. After a 3-line stub: 0 errors, 0 warnings; `cargo check --all-targets -p pim-cli` finishes; `cargo test -p pim-cli` = **passed=124 failed=0** (33 unit + 58 integration + doc/other).

- **measured:** tests —: 58 `#[test]` across 13 files in `tests/`; `CARGO_BIN_EXE_pim` appears in all 13; `rg '^use pim_cli' tests/` = 0 hits (no internal imports).

- **measured:** builtins already have plain-data entry points —: `gate_resolve::run(inv, &ResolveOpts)` (ResolveOpts = gate, condition, reject, run, reason, by, cwd), `readiness::run(inv, explain: bool)`, `gate_show::run(inv, gate: &str)`. The `Builtin::run(ArgMatches)` impls are 8-12-line adapters over them. `Invocation<'a> { global: &GlobalArgs, cwd: &Path }`.

- **measured:** arg-collection probe —: `collect_args(&CommandSpec, &BTreeMap<String,String>)` (28 lines) passed a test covering default fill-in, missing required, bad `enum` value, unexpected key. Note: the TOML key is `enum`, not `choices` (`ArgSpec` fields: name, positional, flag, required, default, choices(serde `enum`), node, help).

- **measured:** envelope —: `Envelope::success(data)` / `Envelope::from_error(&Error)` wrap after the fact; `exit_code_for(code)` maps invalid_args→2, appspec_violation→2, not_found→3, conflict→4, db_busy→5, else 1, with `Error::exit_code()` override. Verbs never touch `Envelope`; `main::outcome_of` wraps `Result<(Value,String)>`.

- **inferred:** coupling table — (corroborated by the lib probe compiling with only the one stub):

| module | clap-coupled fns | CLI-only side effects | plain-data signature | move? |
|---|---|---|---|---|
| store.rs | `GlobalArgs` (derive Args) | `actor()` env read; `find_local_config` fs walk; `discover_git_workdir` | keep `GlobalArgs` as plain struct (derive behind `cli` feature); `actor(by, env_lookup: impl Fn)` or take `actor: Option<String>` in Context | y |
| config.rs | none (uses GlobalArgs fields only) | none | `Ctx::open(&StoreLocator, mode)`, `UserCtx::open(&Locator)`; `UserInfo`→`Context` fields | y |
| envelope.rs | none | none | unchanged; `data` already a `Value` before wrapping | y |
| node.rs | `NodeArgs`/`NodeCommand`/`CreateArgs`/`UpdateArgs`/`ListArgs` (derive) | `render_node`, `render_table` (tabled) produce the human String half of the tuple — no printing | make enums/structs `pub`; `run(&NodeCommand, &Context)`; keep rendering (bindings discard `.1`) | y |
| dag.rs | `EdgeCommand`/`LabelCommand`/`CommentArgs` (derive) | none | same pattern, 3 run fns | y |
| app.rs | `AppCommand`/`NamespaceCommand` (derive) | `app import` reads file, `export --out` writes | `import_text(spec_toml: &str)` + CLI reads the file; export returns toml in `data` | y |
| ref_cmd.rs, formula.rs, init.rs, prime.rs | derive structs | init writes `.pim/pim.toml`; prime takes `version: &'static str` | `pub` structs; init stays (bindings call with explicit dir) | y |
| appcmd.rs | `prescan` (argv), `clap_command` (builds `clap::Command` from `CommandSpec.args` + `--by`), `run(_, &ArgMatches, ..)` | none | split: `run(spec_cmd, &ArgValues{vals: BTreeMap<String,String>, by: Option<String>}, &Context)`; `prescan`/`clap_command` stay in pim-cli | run: y; prescan/clap_command: n |
| builtins/mod.rs | `Builtin::clap_args`, `Builtin::run(ArgMatches)`, `check_defaults` (inspects `Arg` action), `clap_command`, `usage`; calls `crate::generic_verb_names()` | none | `Builtin::args() -> &[ArgDef{name, long: bool, switch: bool, value_name}]` (plain), `run(&Context, &BTreeMap<String,String>)`; `check_spec(spec, generic: &[&str])` takes the name list as a parameter | y (clap adapter n) |
| builtins/{readiness,gate_resolve,gate_show} | the `impl Builtin::run` adapters only | `ShellRunner` runs gate command conditions (inherent, not CLI) | already `run(inv, &Opts)`; change `Invocation`→`&Context` | y |

- **inferred:** `Context` must carry —: `Opened` (store handle), `StoreUri` string (envelope `store` head), `Resolved { ns, binding: Option<Binding{app,hash,node,appspec,ambiguous}>, spec: Option<AppSpec> }`, `raw: bool`, `replica`, `actor: Option<String>` (default; `--by` per call overrides), `cwd: PathBuf` (gate command conditions, relative `--cwd`). This is exactly `UserCtx = {UserInfo{store_uri, resolved, raw}, opened}` plus actor/cwd. **Uncorroborated**: whether bindings want one long-lived Context (store folded once) vs per-call open as today — today every verb re-opens and re-folds (16 call sites).

- **inferred:** `generic_verb_names` — is the sole root-crate dependency and is derived from the clap `Cli` tree; pim-app needs it only for `check_spec` (name-shadowing check). Corroborated: the stub with the 12 literal names compiled and all 124 tests passed.

### Implications for Plan

- The refactor is envelope-preserving by construction: `main.rs` stays the only place that builds `Envelope`, prints, and maps exit codes; verbs return `(Value, String)` today and after. All 58 integration tests spawn the binary and import nothing from the crate, so none need edits if `main.rs` keeps the same argv→verb dispatch (measured: 0 `use pim_cli` in tests).
- Decision needed on the derive structs: (a) keep `clap` as a dependency of pim-app (derive attrs stay on the arg structs; napi/pyo3 compile clap but never call it) — diff ≈ move files + `pub` on 22 private structs/enums + 1 param on `check_spec`; or (b) strip derives and have pim-cli define mirror structs + `From` impls — adds ~300-400 lines of mirror code for node/dag/app/ref/formula/init. (a) is the minimal path; a `cli` cargo feature gating `derive(Args)` via `cfg_attr` gets both at the cost of ~60 `cfg_attr` lines.
- appcmd/builtins split: `prescan` + `clap_command` (both builders, ~110 lines) stay in pim-cli; `appcmd::run` and `Builtin` lose `ArgMatches` in favour of `BTreeMap<String,String>` validated by a `collect_args`-style fn (probe: 28 lines + test). The CLI path becomes clap → `ArgMatches` → flatten to map → same validation (double-validated, harmless) or clap-only, same `invalid_args` code either way.
- `check_defaults` inspects `Arg::get_action()` to tell switch from value flags; the plain `ArgDef { switch: bool }` carries that bit, and `clap_command` in pim-cli reconstructs `Arg`s from `ArgDef`s (one small builder, ~25 lines).
- Discovery (`.pim/pim.toml`, git workdir): keep in pim-app as `store::open(global, cwd, mode)`; bindings pass `GlobalArgs { store: Some(url), namespace: Some(ns), .. }` and a `cwd` — explicit URL simply short-circuits the walk (`resolve_uri` checks `--store` first, store.rs:218-224). No new API needed for "explicit store + ns".
- Diff-size estimate (inferred from line counts, uncorroborated): ~5,200 lines move via `git mv` (unchanged content); edited lines ≈ 150-250 (visibility, `check_spec` param, `Builtin` trait signature + 3 impls, `appcmd::run` signature + map adapter, `Invocation`→`Context`, `actor` injection); new lines ≈ 150-250 (lib.rs, `Context`, `collect_args`, `ArgDef`→`Arg` builder, Cargo.toml). main.rs shrinks only by `generic_verb_names` moving to a literal list or staying put. pim-node/pim-py integration is outside this estimate.

### Recommendations

1. Extract with option (a) first (pim-app depends on clap, derives stay); gate with a `cli` feature later only if binary size of the napi/pyo3 artifacts matters. Measure the artifact delta before doing (b).
2. Replace `Builtin::clap_args`/`run(ArgMatches)` with `args() -> Vec<ArgDef>` and `run(&Context, &BTreeMap<String,String>)`; keep `gate_resolve::run(inv, &ResolveOpts)` style typed opts as the inner layer — they already exist.
3. Change `appcmd::run` to `run(spec_cmd, args: &BTreeMap<String,String>, by: Option<&str>, ctx)`; add `collect_args(spec, given)` (probe above) as the single validation point so bindings get the same `invalid_args` messages as clap for missing/invalid/unknown args.
4. Pass `generic: &[&str]` into `builtins::check_spec`; pim-cli supplies `Cli::command()` names, pim-app's own callers supply a const list — add a test asserting the const equals the clap-derived list.
5. Make `actor()` take the default from `Context.actor` (populated by pim-cli from env) so pim-app never reads `PIM_ACTOR`; bindings pass it explicitly.
6. Keep `main.rs` dispatch byte-for-byte; run the 58 integration tests as the regression gate — they are the envelope contract.
