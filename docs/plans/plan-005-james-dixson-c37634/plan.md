---
type: Plan
okf_spec: OKF-PLAN
description: 'Bindings parity: expose store/namespace/app resolution, generic verbs,
  the AppSpec `[[commands]]` runner and registry builtins (readiness, gate.resolve,
  gate.show) through pim-node (napi) and pim-py (pyo3), mirroring pim-cli semantics'
id: plan-005-james-dixson-c37634
author: james-dixson
created: '2026-10-24'
status: drafting
---
# Plan: Bindings parity: expose store/namespace/app resolution, generic verbs, the AppSpec `[[commands]]` runner and registry builtins (readiness, gate.resolve, gate.show) through pim-node (napi) and pim-py (pyo3), mirroring pim-cli semantics

**ID:** plan-005-james-dixson-c37634
**Author:** james-dixson
**Created:** 2026-10-24
**Status:** drafting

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
| #4 | pim-node/pim-py: expose builtins by registry id (readiness, gate.resolve, gate.show) | include | mirrors bead `pim-1ya`; D3 | TBD |
| #5 | `pim app lint <ns>`: D17 projection lint | exclude | mirrors bead `pim-5fk`; unrelated to bindings | — |
| #1–#3 | plan-001/002/004 execution tracking | exclude | closed trackers | — |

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
_To be determined after scoping and investigation._

## Epics
_To be determined._

## Gates
### Start Gate (mandatory)
- Type: human
- Approvers: operator

## Risks & Mitigations
| # | Risk | Severity | Mitigation |
| :-- | :-- | :-- | :-- |

## Success Criteria
| # | Criterion | Verification | Discharged-by |
| :-- | :-- | :-- | :-- |
