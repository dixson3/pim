---
type: Plan
okf_spec: OKF-PLAN
description: 'Bindings parity: expose store/namespace/app resolution, generic verbs,
  the AppSpec `[[commands]]` runner and registry builtins (readiness, gate.resolve,
  gate.show) through pim-node (napi) and pim-py (pyo3), mirroring pim-cli semantics'
id: plan-005-james-dixson-c37634
author: james-dixson
created: '2026-10-24'
status: reconciling
deliverable_class: standard
fingerprint: 98a6cbf13fc6e7b52dd0266ef357bec41bd21ddf27c41c5e6b5b738f848b0e73
epic: pim-mol-tjr
---
# Plan: Bindings parity: expose store/namespace/app resolution, generic verbs, the AppSpec `[[commands]]` runner and registry builtins (readiness, gate.resolve, gate.show) through pim-node (napi) and pim-py (pyo3), mirroring pim-cli semantics

**ID:** plan-005-james-dixson-c37634
**Author:** james-dixson
**Created:** 2026-10-24
**Status:** reconciling
**Deliverable-class:** standard
**Epic:** pim-mol-tjr
**Fingerprint:** 98a6cbf13fc6e7b52dd0266ef357bec41bd21ddf27c41c5e6b5b738f848b0e73

## Objective
Bindings parity: expose store/namespace/app resolution, generic verbs, the AppSpec `[[commands]]` runner and registry builtins (readiness, gate.resolve, gate.show) through pim-node (napi) and pim-py (pyo3), mirroring pim-cli semantics

## Motivation
plan-002 moved pim's real surface — unified store open, `_config` namespace/app bindings,
stamping, the generic node/edge/label/comment verbs and the AppSpec `[[commands]]` runner —
into `crates/pim-cli`, and plan-004 added the built-in registry (readiness, gate.resolve,
gate.show) there too. `pim-cli` is a **bin-only crate** (no `lib.rs`), so none of that is
linkable. The two in-process bindings, `pim-node` (napi-rs 3, 287 LoC) and `pim-py` (pyo3,
151 LoC, sharing `pim-node::Facade`), predate plan-002: they expose raw `create/apply/get/query`
over `pim-core` + `pim-sqlite` with no namespace resolution, no app binding, no stamping and no
app verbs. A Node or Python host (pi-durable extensions, pydantic-ai tools) therefore cannot
run the same `claim`/`ready`/`remember` loop the CLI and the `pim` skill document.

ADR 0010 fixes the embedding order CLI → napi → pyo3 and makes the CLI `--json` envelope the
contract every binding is checked against. Three follow-on beads carry this gap: `pim-71y`
(napi), `pim-1jg` (pyo3), `pim-1ya` (builtins by registry id, mirrored as dixson3/pim#4).
This plan groups them.

## Scoping decisions (2026-10-24)
| # | Decision | Choice | Rationale |
| :-- | :-- | :-- | :-- |
| D1 | Where the shared logic lives | **Extract a new library crate** (working name `crates/pim-app`) holding store/config resolution, generic verbs, `[[commands]]` runner, builtins and envelope shaping; `pim-cli` becomes a thin clap shell over it | Bindings must link it; a `lib.rs` in `pim-cli` would drag clap into native addons; shelling out violates "in-process" (ADR 0010) |
| D2 | Binding API shape | **Envelope mirror**: one method per generic verb / app command / builtin, same argument names as the CLI, returning the envelope `data` object; errors raise with the stable code prefix | Lets every binding be diffed against `pim --json`; typed wrappers deferred to a follow-on |
| D3 | Builtins (`pim-1ya`) | **In scope**: `readiness`, `gate.resolve`, `gate.show` callable by registry id, honouring the bound spec's enablement and `defaults` | Same registry, same enablement rule as the CLI (ADR 0012 Amendment 1) |
| D4 | Storage backends in bindings | **Both sqlite and git** — the unified store open resolves `sqlite:`/`git:` in-process | Operator decision; supersedes ADR 0010's "no gix" note for bindings — ADR amendment required |
| D5 | Publishing | **Out of scope** — plan ends at locally buildable `pim-node` addon and `pim-py` wheel with tests | npm/PyPI remain deferred (ADR 0010) |
| D6 | Docs | Update `~/.agents/skills/pim` (binding surface) and amend ADR 0012 (shared crate) and ADR 0010 (git in bindings) | Keep the three surfaces documented from one place |

**Constraints.** `pim-core` must keep compiling for wasm targets (ADR 0010); the CLI envelope
and `scripts/harness-smoke.sh` are unchanged by the extraction (pure refactor, SC-gated); pyo3
stays abi3 with no shared pyo3 types (pydantic models remain generated from `schemars`).

**Success criteria (draft).** A Node and a Python test each run `init --app issue` →
`create` → `claim` → `ready` → `close` against the same store and the returned objects equal
the CLI's envelope `data` for the same calls; all existing `pim-cli` tests pass unchanged
after the extraction; builtins respect `[[commands]]` enablement in both bindings.

## Upstream Issues
| Issue | Title | Disposition | Notes | Resolved By |
|-------|-------|-------------|-------|-------------|
| #4 | pim-node/pim-py: expose builtins by registry id (readiness, gate.resolve, gate.show) | include | mirrors bead `pim-1ya`; D3 | 2.2, 3.1 |
| #5 | `pim app lint <ns>`: D17 projection lint | exclude | mirrors bead `pim-5fk`; unrelated to bindings | — |
| #1–#3 | plan-001/002/004 execution tracking | exclude | closed trackers | — |
| #6 | plan-005-james-dixson-c37634 execution tracking | tracker | https://github.com/dixson3/pim/issues/6 — filed at intake | reconcile step |

## Investigation Findings
### Experiments
- **EXP-001 — clap coupling of the extractable modules.** Which of `store.rs`, `config.rs`,
  `node.rs`, `dag.rs`, `appcmd.rs`, `envelope.rs`, `builtins/*` take `clap::ArgMatches` (or
  other CLI-only types) as input, and what plain-data signature (`BTreeMap<String,String>` /
  typed arg struct) replaces it so the same runner serves clap and the bindings? Output: a
  module-by-module coupling table and a proposed `pim-app` public API.
- **EXP-002 — gix in native addons.** Does `pim-git` link and run inside a napi cdylib and
  an abi3 pyo3 extension module (measured: build time, artifact size, any link failures on
  macOS arm64)? Output: measurements plus the feature-flag shape if git must be optional.

### EXP-001 result — coupling is shallow ([findings/exp-001-clap-coupling.md](findings/exp-001-clap-coupling.md))
- **measured:** `cargo check --lib` with all 12 `pim-cli` modules `pub mod`'d fails on exactly one symbol (`generic_verb_names`, builtins/mod.rs:174); with a 3-line stub it compiles clean and `cargo test -p pim-cli` passes 124/124. All 58 integration tests spawn the binary (`CARGO_BIN_EXE_pim`) and import nothing from the crate (`rg '^use pim_cli' tests/` = 0).
- **measured:** only 5 functions take `ArgMatches`: `Builtin::run` + its 3 impls, and `appcmd::run`. The builtins already have typed inner entry points (`gate_resolve::run(inv,&ResolveOpts)`, `readiness::run(inv,explain)`, `gate_show::run(inv,gate)`); the `ArgMatches` impls are 8–12-line adapters. `process::exit`: 0; printing: `main.rs` only; env reads: `store::actor()` only (PIM_ACTOR/USER/USERNAME).
- **measured:** every verb returns `Result<(Value, String)>`; `Envelope` is built only in `main::outcome_of`. A 28-line `collect_args(&CommandSpec, &BTreeMap<String,String>)` probe reproduced clap's required/`enum`/default/unknown checks.
- **inferred (corroborated by the probe):** extraction = `git mv` ~5.2k lines + ~150–250 edited lines (visibility, `check_spec(spec, generic:&[&str])`, `Builtin::args()->Vec<ArgDef>` + `run(&Context,&BTreeMap)`, `appcmd::run(spec_cmd, args map, by, ctx)`, `Invocation`→`Context`, actor injection) + ~150–250 new lines (`lib.rs`, `Context`, `collect_args`, `ArgDef`→`clap::Arg` builder). `prescan`/`clap_command` stay in `pim-cli`.
- **decision point:** keep `clap` as a dependency of `pim-app` with the derive attrs in place (minimal diff; bindings compile but never call clap) vs mirror structs (+300–400 lines). Recommendation: keep clap, gate behind a `cli` feature only if the addon size delta matters.
- `Context` = `UserCtx {store_uri, resolved{ns, binding, spec}, raw, opened}` + `actor: Option<String>` + `cwd`. Explicit `--store`/`--namespace` already short-circuits the `.pim/pim.toml` walk (store.rs:218), so bindings need no new discovery API.

### EXP-002 result — gix links and runs in both addons ([findings/exp-002-gix-in-addons.md](findings/exp-002-gix-in-addons.md))
- **measured:** `pim-git` (gix 0.89, default features) added to `pim-node` builds with zero link errors in the napi cdylib (incl. `cargo test -p pim-node` under `dyn-symbols`: 3 passed, git round-trip ok) and in the abi3 pyo3 wheel (`cp310-abi3-macosx_11_0_arm64`, pytest 4 passed, ad-hoc `Store("git:…")` round-trip ok).
- **measured:** release artifact cost ≈2.1× — dylib 3.34→6.99 MB, wheel 1.62→2.98 MB, `.so` 3.55→7.19 MB; dev dylib 7.0→21.1 MB. Cold dev build +1.2 s; release CPU ≈2.8× (wall +2 s warm). `otool -L` unchanged (libiconv, libSystem only); no `-sys`/openssl/ssh crates — gix-zlib is pure Rust. 235 crates under pim-git vs 48 under pim-sqlite.
- **measured:** `pim-git/src/sync.rs:33` — gix 0.89 has no push; fetch/push shell out to the `git` binary. A binding-exposed `sync` needs `git` on PATH, same as the CLI.
- **recommendation adopted:** pim-git unconditional in `pim-node` (and so in `pim-py`); no `git` cargo feature. Record the numbers in the ADR 0010 amendment.

### Approach hypothesis
Move the modules behind D1 into `crates/pim-app` with a `Context` (opened store + resolved
ns/app + actor) and plain-data verb functions returning `Result<Value>`; `pim-cli` maps clap
matches to those calls and wraps the envelope; `pim-node::Facade` and `pim-py` call the same
functions and convert `Value` at the boundary. Builtins are dispatched by registry id through
the same `[[commands]]` enablement check the CLI uses.

## Approach
Three layers, one implementation (D1, D2; EXP-001, EXP-002):

![pim-app layering](diagrams/layers.png)

1. **`crates/pim-app` (new library).** `git mv` the twelve `pim-cli` modules except `main.rs`
   into it (EXP-001: ~5.2k lines move; the 14 inline-variant verbs are hoisted into arg structs in 1.1; one missing symbol). It owns store/namespace/app
   resolution, `Context` (opened store, resolved ns/binding/spec, `raw`, `actor`, `cwd`), the generic
   verbs, the `[[commands]]` runner and the builtin registry. The two `ArgMatches` seams are
   replaced with plain data: `appcmd::run(spec_cmd, &BTreeMap<String,String>, by, &Context)`
   validated by `collect_args` (required / `enum` / default / unknown → `invalid_args`), and
   `Builtin::args() -> Vec<ArgDef>` + `run(&Context, &BTreeMap<String,String>)`. `clap` stays a
   dependency of `pim-app` with the derive attrs in place (EXP-001 recommendation 1); a `cli`
   feature is a later size optimisation, not part of this plan. `pim-app` never reads
   `PIM_ACTOR` — the actor is injected into `Context`. Every verb keeps returning
   `Result<(Value, String)>`. `envelope.rs` (`Envelope`, `exit_code_for`, the `[code] message`
   shaping) moves to `pim-app` so every surface shapes errors identically; only the envelope
   *wrapping* (`main::outcome_of`), printing and process exit stay in `pim-cli/src/main.rs`.
   The generic-verb arg structs (`CreateArgs`, `UpdateArgs`, `ListArgs`, edge/label/comment/ref
   args — 45 derive fields, plus the 14 verbs that are inline enum variants today and are
   hoisted into named arg structs in 1.1) additionally derive `serde::Deserialize`. The serde
   name rule is: `Arg::get_long()` when the arg has a long name, else the positional's id; `Vec`,
   `bool` and `Option` fields carry `#[serde(default)]`; cross-field clap constraints
   (`conflicts_with`, the one at `node.rs:133`) are re-checked in the verb body so both paths
   return the same `invalid_args`. A binding passes one JSON object per verb and `pim-app`
   deserializes it — the method table and the CLI flag table are the same list. Two input
   paths, two boolean encodings: the derive-struct path (generic verbs) takes JSON booleans; the
   `BTreeMap<String,String>` path (`run`/`builtin`) takes `"true"`/`"false"`, absent = false.
   `Context` keeps the store handle open for the lifetime of the handle but on every verb call
   recomputes `Resolved{ns, binding, spec}` (a `_config` read) **and re-attaches the spec to the
   store handle** (`Opened::set_spec`: the `_config` spec for config writes, the bound spec unless
   `raw` for user writes — today `with_appspec` is consuming and attached once per process), so
   `init`/`appBind` on an open handle are visible to the next call, matching the CLI's
   per-invocation resolution. CLI-only verbs with no binding method: `sync`, `formula`, `prime`,
   `app import/export` (file I/O stays in the shell); 4.2 lists them.
2. **`pim-cli` becomes the clap shell**: `prescan`, `clap_command` (built from `CommandSpec.args`
   and `ArgDef`), env/cwd reads, envelope wrapping and printing. The argv→verb dispatch table
   stays byte-for-byte (imports and the `check_spec` call site change); the 58 integration tests
   that spawn the binary are the regression gate (EXP-001).
3. **Bindings mirror the envelope** (D2). `pim-node` gains a `Pim` class (napi) with `open(store,
   ns, {actor, raw, cwd})` and one method per generic verb, `run(command, args)` for app verbs and
   `builtin(id, args)` for registry builtins, each returning the envelope `data` object; errors are
   thrown as `[code] message` as today. `pim-py` wraps the same facade (pyo3, abi3) with the same
   method names; pydantic models stay schemars-generated. All verb/builtin logic lives in the
   binding-neutral `pim-node::facade` module (`Value` in, `Value` out); `#[napi] class Pim` in
   `binding.rs` and the pyo3 class are thin wrappers, which is what lets `pim-py` reuse it under
   `default-features = false`. Both depend on `pim-app`, which pulls in `pim-git` unconditionally
   (D4; EXP-002: links in both addons, release artifacts ≈2.1×, no new system libs). `init(dir,
   app)` is exposed as a binding method (it writes `.pim/pim.toml` + `.gitignore` under `dir`).
   `sync` is **not** exposed in this plan (gix 0.89 has no push; the CLI shells out to `git`) —
   the omission is documented in 4.2 and filed as a follow-on in 4.4. The existing low-level
   `PimStore`/`Store` API is kept for compatibility.

   Switch-type arguments (`--explain`, `--run`, `--reject`) are carried in the args map as the
   strings `"true"`/`"false"`, absent meaning false; the Node/Python boundary accepts booleans and
   coerces them, so `Record<string, string | boolean>` / `dict[str, str | bool]`.

Parity is checked, not asserted: a shared fixture script runs the same `init --app issue →
create → claim → ready → close` sequence through `pim --json` and through each binding against
separate stores, with one pinned actor on every side (`PIM_ACTOR=parity` for the CLI,
`actor: "parity"` for the bindings) so `assignee` needs no masking, and diffs the `data` objects
after masking ids/timestamps/store URIs.

## Epics

### Epic 1: Extract `pim-app`
- Issue 1.1: Create `crates/pim-app` (lib) and `git mv` `app, appcmd, builtins/*, config, dag, envelope, formula, init, node, prime, ref_cmd, store` from `pim-cli`; add `lib.rs` with `pub mod`s and the visibility bumps EXP-001 lists (22 structs/enums); hoist the 14 inline-variant verbs (`Show { id }`, `Close { id, reason, by }`, `Edge::Add {…}`, …) into named arg structs (`Show(ShowArgs)` etc.) — a clap-visible refactor the 58 binary tests cover; `with_store!` and `Opened` become `pub` (bindings still call only `pim-app` fns); `builtins::check_spec(spec, generic: &[&str])` takes the generic-verb list as a parameter with a test asserting the `pim-cli` clap-derived list equals the constant (`config_spec()` passes `&[]` — the `_config` spec has no `[[commands]]`); `pim-cli` depends on `pim-app`; the argv→verb dispatch table in `main.rs` is byte-for-byte (imports and the `check_spec` call site change); `cargo test --workspace` green (124 `pim-cli` tests unchanged)
- Issue 1.2: Plain-data seams — `Context` (replacing `UserCtx`/`Invocation`: opened store, `store_uri`, `Resolved`, `raw`, `actor: Option<String>`, `cwd`), `pim_app::open(&StoreLocator, cwd, mode) -> Context`; `appcmd::run(spec_cmd, args: &BTreeMap<String,String>, by: Option<&str>, &Context)` with `collect_args(&CommandSpec, given)` as the single validation point; `Builtin::args() -> Vec<ArgDef{name,long,switch,value_name}>` and `run(&Context, &BTreeMap<String,String>)`; `pim-cli` rebuilds clap `Arg`s from `ArgDef` and flattens `ArgMatches` into the map (switches as `"true"`/`"false"`, absent = false); `Context` holds the store handle, recomputes `Resolved` per verb call and re-attaches the spec via a new `Opened::set_spec(&mut self, Option<AppSpec>)` at every verb entry; `serde::Deserialize` on every generic-verb arg struct (name = `get_long()` else positional id; `#[serde(default)]` on `Vec`/`bool`/`Option`; `conflicts_with` re-checked in the verb body); `store::actor()` reads env only in `pim-cli`; unit tests `collect_args_*` (default fill, missing required, bad enum, unknown key, `collect_args_switch_*` present/absent/invalid), `argdef_roundtrip_*` (clap args built from `ArgDef` parse the same argv as before) and `argnames_match_clap` (serde field names == `get_long().unwrap_or(get_id())` for every arg of every verb) and `conflicts_rechecked` (`{open:true, closed:true}` → `invalid_args` on the serde path)
  - depends-on: 1.1

### Epic 2: Node binding (`pim-71y`, `pim-1ya`)
- Issue 2.1: `pim-node` depends on `pim-app`; verb logic goes in the binding-neutral `facade` module (`facade::Pim`, `Value` in / `Value` out, compiled with `--no-default-features`), and `binding.rs` adds the thin `#[napi] class Pim` with `open(store: string, namespace?: string, opts?: {actor?, raw?, cwd?, replica?, create?: boolean})` (`create` maps to `OpenMode::Create`), `init(dir: string, app: string)`, and generic verbs `nodeCreate/nodeShow/nodeUpdate/nodeClose/nodeReopen/nodeRm/nodeList`, `edgeAdd/edgeRm/edgeList`, `labelAdd/labelRm`, `comment`, `refAdd/refList`, `appBind/appShow/namespaceList`, each taking one args object deserialized into the `pim-app` arg struct (field names = CLI long names; booleans coerced to `"true"`/`"false"`), returning the envelope `data` `Value` (the `.1` human string discarded) and throwing `[code] message`; `index.d.ts` regenerated; `npm run build` (`napi build --platform --release`) produces `crates/pim-node/pim.node`, `package-lock.json` is committed so `npm ci` works on a clean checkout, and `crates/pim-node/.gitignore` keeps `node_modules` ignored (already present at line 3); `tests/verbs_roundtrip.rs` covers sqlite and git stores (EXP-002 template) and an error-code case
  - depends-on: 1.2
- Issue 2.2: App verbs and builtins in Node — `run(command: string, args: Record<string,string>, by?: string)` dispatching through the bound spec's `[[commands]]` (template or builtin rows) and `builtin(id: 'readiness'|'gate.resolve'|'gate.show', args)` that honours enablement and `defaults` exactly as the CLI (`builtin_enabled` check shared from `pim-app`; a disabled builtin returns the same `invalid_args` error); `tests/app_verbs.rs`: `init(dir, "issue")` on an already-open handle followed by `run('create')` (stale-`Resolved` regression), `appBind` then `run` on the same handle, `create → claim → ready → close`, `run('ready', {explain: true})` and `builtin('gate.resolve', {run: true})` switch handling, `builtin('readiness')` on an unbound namespace fails
  - depends-on: 2.1
  - resolves-upstream: #4 (include)

### Epic 3: Python binding (`pim-1jg`, `pim-1ya`)
- Issue 3.1: `pim-py` wraps the same facade: `pim.Pim(store, namespace=None, *, actor=None, raw=False, cwd=None)` with snake_case methods mirroring Issue 2.1 returning `dict`s, plus `run(command, args, by=None)` and `builtin(id, args)`; errors raise `pim.PimError(code, message)`; `python/pim/__init__.py` typed signatures; `tests/test_verbs.py` covers sqlite and git stores, app verbs, builtins and enablement; wheel builds abi3 via `scripts/build_native.py`; `pyproject.toml` gains `[dependency-groups] dev = ["pytest", "maturin"]`
  - depends-on: 1.2, 2.2
  - resolves-upstream: #4 (include)

### Epic 4: Parity, docs, record
- Issue 4.1: Parity harness `scripts/binding-parity.sh`: builds its inputs first (`cargo build -p pim-cli`, `npm --prefix crates/pim-node ci && npm --prefix crates/pim-node run build` → `crates/pim-node/pim.node` — a `package-lock.json` is committed in 2.1, `uv run crates/pim-py/scripts/build_native.py`), then runs the fixture sequence on the `issue` namespace (`init --app issue`, `create`, `claim`, `ready --explain`, `node show`, `close`, `create --kind gate`, `gate.show`, `gate.resolve`) plus one negative case (`builtin('gate.show')` on a `provenance` namespace → the same disabled-builtin error envelope on all three sides) through `pim --json` with `PIM_ACTOR=parity`, `node -e` against `pim.node` with `actor: "parity"`, and `uv run python` against the wheel with `actor="parity"`; masks `id`/`*_at`/`store` and diffs the three `data` streams; exit 0 on identical output; wired into `scripts/harness-smoke.sh` behind a `PIM_BINDINGS=1` switch
  - depends-on: 2.2, 3.1
- Issue 4.2: Docs — `skills/pim/SKILL.md` (and the installed `~/.agents/skills/pim` via `skills/install.sh --force`, operator step) gains a `## Bindings` section with the Node/Python method table (derived from the same verb list as the CLI flag table), the envelope-mirror rule, the two boolean encodings, and the CLI-only list (`sync`, `formula`, `prime`, `app import/export`); `crates/pim-node/README.md` and `crates/pim-py/README.md` updated; `docs/architecture.md` crate diagram adds `pim-app`
  - depends-on: 2.2, 3.1
- Issue 4.3: ADRs — ADR 0012 Amendment 2 (`pim-app` library crate; `pim-cli` is the clap shell; plain-data seams) and ADR 0010 Amendment 1 (git backend in the in-process bindings with the EXP-002 numbers: release dylib 3.3→7.0 MB, wheel 1.6→3.0 MB, cold dev +1.2 s, `otool -L` unchanged; `sync` needs `git` on PATH); `docs/adr/README.md` index updated
  - depends-on: 4.1
- Issue 4.4: Close beads `pim-71y`, `pim-1jg`, `pim-1ya` with the resolving commits; file follow-on beads titled `publish pim-node to npm and pim-py to PyPI` (D5), `typed wrappers over the binding envelope` (D2) and `expose sync in the bindings` (needs `git` on PATH); the plan's own coarse upstream tracker (filed at intake per AGENTS.md) is closed at reconcile
  - depends-on: 4.1, 4.2, 4.3

## Gates
### Start Gate (mandatory)
- Type: human
- Approvers: operator

### Capability Gate: Native toolchains
- Type: auto
- Condition: stable Rust with cargo/rustfmt/clippy, Node ≥ 20 with npm, and maturin resolvable through `uvx`
- Test: cargo clippy --version && node --version && npm --version && uv --version && uvx maturin --version
- Blocks: 2.1, 3.1
- Instructions: `rustup component add rustfmt clippy`; install Node 20+ (`HOMEBREW_NO_AUTO_UPDATE=1 brew install node`); `uvx maturin --version` (uv fetches it on first use)
- gate_type: auto
- test_class: probe
- cwd: .

### Reconcile Gate
- Type: auto (all execution beads closed)
- Blocks: reconcile step

## Risks & Mitigations
| # | Risk | Severity | Mitigation |
| :-- | :-- | :-- | :-- |
| R1 | Extraction silently changes CLI behaviour | med | Dispatch in `main.rs` untouched; the 58 binary-spawning integration tests run unchanged (EXP-001); SC1 |
| R2 | `collect_args` and clap disagree on an edge case (defaults, enum values, switches) | med | `argdef_roundtrip_*` tests parse the same argv both ways; parity harness (4.1) diffs real envelopes |
| R3 | Binding artifact size (≈2.1× release, 3× dev) is unacceptable for a host | low | Numbers recorded in ADR 0010 amendment; a `git` cargo feature is a documented follow-on, not needed to ship (EXP-002) |
| R4 | napi `dyn-symbols` test linking breaks once `pim-app` + gix are linked | low | EXP-002 measured `cargo test -p pim-node` green with gix; keep napi default features |
| R5 | Three API surfaces drift (CLI, Node, Python) | med | One `pim-app` implementation; the parity script is a smoke-suite member; method tables generated from one list in SKILL.md |
| R6 | `pim-py` wraps `pim-node` (`default-features = false`) — a napi-only change can break the wheel | low | Logic lives in `facade`, not the `#[napi]` impl; SC4 checks `--no-default-features`; 3.1 depends on 2.2; `build_native.py` runs in SC5 |
| R7 | EXP-002 measured macOS arm64 only; Linux wheels/addons and a CI matrix are unmeasured | low | Out of scope for this plan (D5 defers publishing); the follow-on publishing bead carries the CI matrix; nothing in this plan asserts Linux results |

## Success Criteria
| # | Criterion | Verification | Discharged-by |
| :-- | :-- | :-- | :-- |
| SC1 | Workspace builds, lints and tests green (regression guard; green today by design) | `cargo fmt --check && cargo clippy --workspace -- -D warnings && cargo test --workspace` → exit 0 | 1.1, 1.2 |
| SC2 | `pim-app` exists, `pim-cli` links it, no verb logic left in `pim-cli` | `test -f crates/pim-app/src/lib.rs && grep -q 'pim-app' crates/pim-cli/Cargo.toml && ! test -f crates/pim-cli/src/appcmd.rs && ! test -d crates/pim-cli/src/builtins` → exit 0 | 1.1 |
| SC3 | Plain-data seams tested | `cargo test -p pim-app collect_args_ -- --list \| grep -q collect_args_ && cargo test -p pim-app collect_args_ && cargo test -p pim-cli argdef_roundtrip_ -- --list \| grep -q argdef_roundtrip_ && cargo test -p pim-cli argdef_roundtrip_` → exit 0 | 1.2 |
| SC4 | Node binding exposes generic verbs, app verbs and builtins over sqlite and git | `grep -q 'pim-app' crates/pim-node/Cargo.toml && cargo test -p pim-node verbs_roundtrip -- --list \| grep -q verbs_roundtrip && cargo test -p pim-node app_verbs -- --list \| grep -q app_verbs && cargo check -p pim-node --no-default-features && cargo test -p pim-node && test -f crates/pim-node/package-lock.json && npm --prefix crates/pim-node ci --silent && npm --prefix crates/pim-node run build --silent && test -f crates/pim-node/pim.node` → exit 0 | 2.1, 2.2 |
| SC5 | Python wheel builds abi3 and the verb/builtin tests pass | `uv run crates/pim-py/scripts/build_native.py && uv run --directory crates/pim-py --group dev pytest tests -q` → exit 0 | 3.1 |
| SC6 | CLI, Node and Python produce identical envelope `data` for the fixture sequence | `test -x scripts/binding-parity.sh && bash scripts/binding-parity.sh` → exit 0 | 4.1 |
| SC7 | Skill and crate READMEs document the binding surface | `grep -q '^## Bindings' skills/pim/SKILL.md && grep -q 'builtin(' crates/pim-node/README.md && grep -q 'builtin(' crates/pim-py/README.md && grep -q 'pim-app' docs/architecture.md` → exit 0 | 4.2 |
| SC8 | ADR 0012 Amendment 2 and ADR 0010 Amendment 1 recorded | `grep -q '^## Amendment 2' docs/adr/0012-cli-surface-and-journal-bindings.md && grep -q '^## Amendment 1' docs/adr/0010-embedding-architecture.md` → exit 0 | 4.3 |
| SC9 | Beads `pim-71y`, `pim-1jg`, `pim-1ya` closed; publishing and typed-wrapper follow-ons filed | `bd show pim-71y --json \| jq -e '.[0].status == "closed"' && bd show pim-1jg --json \| jq -e '.[0].status == "closed"' && bd show pim-1ya --json \| jq -e '.[0].status == "closed"' && bd list --json \| jq -e 'any(.[]; .title \| test("publish"; "i"))' && bd list --json \| jq -e 'any(.[]; .title \| test("typed wrappers"; "i"))'` → exit 0 | 4.4 |
