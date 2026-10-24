---
type: Plan
okf_spec: OKF-PLAN
description: 'Spec-enabled built-in verbs: readiness and gate operations become a
  Rust builtin registry exposed only through AppSpec [[commands]] with app-idiomatic
  names; remove generic pim ready/gate'
id: plan-004-james-dixson-cd0d76
author: james-dixson
created: '2026-10-24'
status: reconciling
deliverable_class: standard
fingerprint: a4ea721f26b1bff5e7065a48fba15a0fd5a158c9f92268ae9f84de6b2f423d7f
epic: pim-mol-52g
---
# Plan: Spec-enabled built-in verbs: readiness and gate operations become a Rust builtin registry exposed only through AppSpec [[commands]] with app-idiomatic names; remove generic pim ready/gate

**ID:** plan-004-james-dixson-cd0d76
**Author:** james-dixson
**Created:** 2026-10-24
**Status:** reconciling
**Deliverable-class:** standard
**Epic:** pim-mol-52g
**Fingerprint:** a4ea721f26b1bff5e7065a48fba15a0fd5a158c9f92268ae9f84de6b2f423d7f
## Objective
Move `ready` and `gate resolve|show` out of the generic verb family and into a **built-in
registry** that an AppSpec enables and names through `[[commands]]`:

```toml
[[commands]]
name = "ready"                 # app-idiomatic name
description = "tasks with nothing blocking them"
builtin = "readiness"          # registry id; args/flags fixed per builtin
defaults = { explain = false } # flag defaults the spec may pin
```

The generic `pim ready` and `pim gate` verbs are removed. A namespace exposes a built-in only
when its bound spec declares it; unbound namespaces and specs without the declaration have no
such verb. The rule, recorded as an ADR 0012 amendment: **generic verbs act on the DAG's
shape; anything whose meaning depends on the spec is an app verb — a template, or a built-in
the spec enables.** Shipped specs: `issue` exposes `ready`, `resolve`, `gate`; `provenance`
exposes `pending` (readiness over `supports`/`refutes`); `guidance` exposes none.

## Motivation
After plan-002 the operator observed that `pim ready` and `pim gate` run on any namespace
although every input they use — blocking edge types, `readiness` roles, `[readiness]
gate_kinds`/`gate_labels`, gate composition — comes from the bound AppSpec. On an unbound or
guidance namespace they are meaningless (`ready` lists every open node). They are generic
only because plan-001 built them before AppSpec existed and plan-002 carried them across as
`AppPolicy::Optional`. The readiness and gate computations (transitive blocking, `all/any/
n_of_m` composition, `command`/`timer`/`external` gate kinds) are graph algorithms that the
closed `[[commands]]` template language cannot express, so they must stay in Rust; what
changes is who may *expose* them and under what name. Bead `pim-0cz`. This plan runs before
plan-003 (encryption) at the operator's direction.

## Upstream Issues
| Issue | Title | Disposition | Notes | Resolved By |
|-------|-------|-------------|-------|-------------|

no-upstream-issues: `gh issue list --repo dixson3/pim --state open --limit 10` returned `[]` on 2026-10-22. The coarse tracker is filed at execute start via `/yf-beads-upstream`.

## Investigation Findings
No experiments; answers read from code on 2026-10-22:

| Question | Answer | Source |
| :-- | :-- | :-- |
| Where do `ready`/`gate` get their semantics? | entirely from the spec: `[[edge_types]].blocking/readiness`, `[readiness].gate_kinds/gate_labels`; `GateKind` {human, command, timer, external}, composition `all/any/n_of_m` | `apps/issue.toml:50-82`, `crates/pim-core/src/gate.rs:10-112`, `appspec/readiness.rs` |
| How are they wired today? | top-level clap verbs in `crates/pim-cli/src/ready.rs` (138 lines) and `gate.rs` (214 lines), `AppPolicy::Optional` | `crates/pim-cli/src/{ready,gate,store}.rs` |
| What does `[[commands]]` look like? | `CommandSpec { name, description, args, create, update, list }` with `deny_unknown_fields`; runner builds clap subcommands from it (`appcmd.rs`: `prescan`, `resolve_commands`, `clap_command`, `run`) | `crates/pim-core/src/appspec/commands.rs:92-110`, `crates/pim-cli/src/appcmd.rs:38-288` |
| Does provenance declare blocking edges? | yes (`blocking = true` on an evidence edge type) but no `[readiness]` section | `apps/provenance.toml:75` |

## Approach
1. **Registry** (`crates/pim-cli/src/builtins/`): `trait Builtin { id, fixed args (clap), run(ctx, matches) }` with three implementations moved from `ready.rs`/`gate.rs`: `readiness` (list ready nodes, `--explain`), `gate.resolve`, `gate.show`. The registry is CLI-side; `pim-core` keeps the algorithms.
2. **Schema**: `CommandSpec` gains `builtin: Option<String>` and `defaults: BTreeMap<String, Value>`; exactly one of `create|update|list|builtin` is set (validated at `validate_spec`/import). `defaults` keys must name a flag the builtin declares; unknown ids and unknown flags are `invalid_args` at import time.
3. **Dispatch**: `appcmd.rs` builds the clap subcommand from the builtin's fixed arg set, applies `defaults`, and routes to `Builtin::run` with the resolved store/spec. Help text is `[app] <description>` like template verbs.
4. **Removal**: top-level `Ready` and `Gate` variants deleted from `main.rs`; `prime` and `SKILL.md` describe built-ins as app verbs; smoke uses `pim ready` only after `init --app issue`.
5. **Shipped specs** updated; `provenance.toml` gains a `[readiness]` section and `pending`.
6. **ADR 0012 amendment** with the generic-vs-app rule and the builtin registry as the third verb mechanism.

| # | Decision | Basis |
| :-- | :-- | :-- |
| S1 | Remove generic `ready`/`gate` (no hidden aliases) | operator 2026-10-22; pre-1.0 |
| S2 | Spec may set name, description, flag defaults; args/flags fixed per builtin | operator 2026-10-22 |
| S3 | issue exposes ready/resolve/gate; provenance exposes `pending`; guidance none | operator 2026-10-22 |
| S4 | Registry lives in `pim-cli`. `pim-core` changes are limited to: the parse-only `CommandSpec` fields; `validate_spec` enforcing exactly-one-of create/update/list/builtin and the `defaults` value shape; and one **declared public API addition**, `AppSpec::validate_builtins(&self, known: &[&str]) -> Result<()>`, which the CLI calls after `from_toml` at its four spec-loading sites (`config.rs:80,120,507`, `init.rs:193`) with the registry ids and the generic verb names. No algorithm changes | declared core API addition; everything else CLI-side |
| S5 | `formula pour`, `ref`, `label`, `comment`, `node`, `edge` stay generic (shape operations) | the rule above |

## Epics

### Epic 1: Registry and schema
- Issue 1.1: Builtin registry `crates/pim-cli/src/builtins/mod.rs` — `trait Builtin` (id, `clap_args()`, `run(&Resolved, &ArgMatches) -> Result<(Value, String)>`), `registry() -> &[&dyn Builtin]`, lookup by id, `check_defaults`; rename the existing `main.rs` `builtin_names()` (which means *generic clap verbs*) to `generic_verb_names()` so the term `builtin` is used only for the registry; unit test that ids are unique and every builtin's flags parse
- Issue 1.2: Move readiness and gate into builtins — `builtins/readiness.rs` (from `ready.rs`: list + `--explain`), `builtins/gate_resolve.rs`, `builtins/gate_show.rs` (from `gate.rs`); existing behaviour preserved, including the `--json` `data` shapes, pinned by golden tests `builtin_envelope_*`; `ready.rs`/`gate.rs` reduced to thin shims delegating to the registry so the crate compiles until 2.2 removes them; existing tests re-pointed through the builtin API
  - depends-on: 1.1
- Issue 1.3: Schema — `CommandSpec.builtin: Option<String>` and `defaults: BTreeMap<String, toml::Value>` restricted to scalars (bool, integer, string; anything else rejected); `validate_spec` (unchanged signature) enforces exactly one of create/update/list/builtin and the scalar restriction; new `AppSpec::validate_builtins(&self, known: &[&str]) -> Result<()>` rejects an unknown builtin id and a command name that collides with a generic verb (the CLI passes both lists; generic verb names are reserved at import, not merely shadowed at dispatch); `defaults` keys ⊆ the builtin's flags is checked CLI-side in the registry (`Builtin::check_defaults`) at the same four sites; unit tests `builtin_spec_*` incl. `builtin_spec_rejects_unknown` and `builtin_spec_rejects_generic_name`
  - depends-on: 1.1

### Epic 2: Dispatch and removal
- Issue 2.1: Runner dispatch — `appcmd.rs` builds a clap subcommand from `Builtin::clap_args()` with `defaults` applied, routes to `run`; help shows `[app] <description>`; integration tests `builtin_dispatch_*` on a bound namespace incl. a `defaults = { explain = true }` case and a spec with two names for one builtin
  - depends-on: 1.2, 1.3
- Issue 2.2: Remove generic verbs — delete `Ready`/`Gate` from `main.rs` and the `ready.rs`/`gate.rs` shims; `pim ready` on an unbound namespace exits `invalid_args` ("no such verb; bind an app that exposes `readiness`"); `prime` command table lists built-ins under the bound app (test `prime_lists_builtins`); tests `generic_ready_removed_*`
  - depends-on: 2.1
- Issue 2.3: Shipped specs — `apps/issue.toml`: `ready` (readiness), `resolve` (gate.resolve), `gate` (gate.show); `apps/provenance.toml`: `[readiness] actionable_statuses = ["proposed", "contested"]`, `done_statuses = ["closed", "accepted", "retracted"]`, `exclude_kinds = ["source", "evidence"]`; `supports` and `refutes` get `blocking = true, readiness = "blocker"` (the target claim is pending while the source evidence/claim is open — edge direction is from evidence to claim); `derived-from` keeps `readiness = "dependency"` (a derived claim is pending until its parent claim is done — deliberate, stated in the spec header, as is the fact that `done_statuses` is cross-kind by design: `closed` for source/evidence, `accepted`/`retracted` for claims); `pending` (readiness, `defaults = { explain = true }`); `apps/guidance.toml` unchanged; embedded copies under `crates/pim-cli/apps/` resynced; `convenience_builtin_*` tests
  - depends-on: 2.1

### Epic 3: Surface and record
- Issue 3.1: Skill and smoke — `skills/pim/SKILL.md` moves `ready`/`gate` from the generic table to the app-verb section with the rule stated; `scripts/harness-smoke.sh` runs `ready` only after `init --app issue`; `skills/install.sh --force` is an operator step noted at close
  - depends-on: 2.2, 2.3
- Issue 3.2: ADR 0012 amendment `docs/adr/0012-cli-surface-and-journal-bindings.md` — "Amendment 1: built-in registry" section with the generic-vs-app rule, the three verb mechanisms (generic Rust, template, enabled builtin), and the fixed-args/renamable-name contract; `docs/architecture.md` verb table updated; README updated
  - depends-on: 2.2, 2.3
- Issue 3.3: Close bead `pim-0cz` as resolved; file a follow-on bead for the napi/pyo3 wrappers to expose builtins by registry id (extends `pim-71y`/`pim-1jg`)
  - depends-on: 3.1, 3.2

## Gates

### Start Gate (mandatory)
- Type: human
- Approvers: operator

### Capability Gate: Rust toolchain
- Type: auto
- Condition: stable Rust with cargo, rustfmt and clippy on PATH and the workspace builds
- Test: cargo --version && cargo clippy --version && cargo build -q -p pim-cli
- Blocks: 1.1
- Instructions: `rustup toolchain install stable && rustup component add rustfmt clippy`
- gate_type: auto
- test_class: probe
- cwd: .

### Reconcile Gate
- Type: auto (all execution beads closed)
- Blocks: reconcile step

## Risks & Mitigations
| # | Risk | Severity | Mitigation |
| :-- | :-- | :-- | :-- |
| R1 | `pim-core::validate_spec` needs the builtin id list but the registry is CLI-side | low | 1.3 passes `known_builtins` in; import-time validation happens in the CLI where both exist |
| R2 | Removing `pim ready` breaks the installed skill and any operator muscle memory | low | 3.1 updates skill + smoke; `pim ready` on an unbound namespace prints a pointed error (2.2) |
| R3 | Two spec names for one builtin (e.g. `ready` and `next`) collide with a template or generic verb name | low | `validate_spec` rejects duplicate names within a spec; `validate_builtins` rejects generic verb names at the CLI's four import/bind sites (today such rows are silently skipped at dispatch — 1.3 turns that into an import error) |
| R4 | Provenance readiness semantics are undefined (what blocks a claim?) | med | 2.3 writes the full `[readiness]` block and per-edge roles (`blocker` on supports/refutes, `dependency` on derived-from); recorded in the spec header and ADR amendment |

## Success Criteria
| # | Criterion | Verification | Discharged-by |
| :-- | :-- | :-- | :-- |
| SC1 | Workspace builds, lints and tests green (regression guard; green today by design) | `cargo fmt --check && cargo clippy --workspace -- -D warnings && cargo test --workspace` → exit 0 | 1.1 |
| SC2 | Registry exists with three builtins; envelope shapes pinned | `test -d crates/pim-cli/src/builtins && cargo test -p pim-cli registry_ -- --list \| grep -q registry_ids_unique && cargo test -p pim-cli registry_ && cargo test -p pim-cli builtin_envelope_ -- --list \| grep -q builtin_envelope_ && cargo test -p pim-cli builtin_envelope_` → exit 0 | 1.1, 1.2 |
| SC3 | Schema validates builtin/defaults; rejects unknown ids and generic names | `cargo test -p pim-core builtin_spec_ -- --list \| grep -q builtin_spec_rejects_unknown && cargo test -p pim-core builtin_spec_ -- --list \| grep -q builtin_spec_rejects_generic_name && cargo test -p pim-core builtin_spec_` → exit 0 | 1.3 |
| SC4 | Builtins dispatch through `[[commands]]` with defaults applied | `cargo test -p pim-cli builtin_dispatch_ -- --list \| grep -q builtin_dispatch_defaults && cargo test -p pim-cli builtin_dispatch_` → exit 0 | 2.1 |
| SC5 | Generic `ready`/`gate` removed, shims gone, prime lists builtins | `! cargo run -q -p pim-cli -- --help \| grep -qE '^  (ready\|gate) ' && ! test -f crates/pim-cli/src/ready.rs && ! test -f crates/pim-cli/src/gate.rs && cargo test -p pim-cli generic_ready_removed_ -- --list \| grep -q generic_ready_removed && cargo test -p pim-cli generic_ready_removed_ && cargo test -p pim-cli prime_lists_builtins -- --list \| grep -q prime_lists_builtins && cargo test -p pim-cli prime_lists_builtins` → exit 0 | 2.2 |
| SC6 | Shipped specs expose the builtins and the embedded copies match | `grep -q 'builtin = "readiness"' apps/issue.toml && grep -q 'name = "pending"' apps/provenance.toml && ! grep -q builtin apps/guidance.toml && diff -q apps/issue.toml crates/pim-cli/apps/issue.toml && diff -q apps/provenance.toml crates/pim-cli/apps/provenance.toml && diff -q apps/guidance.toml crates/pim-cli/apps/guidance.toml && cargo test -p pim-cli convenience_builtin_ -- --list \| grep -q convenience_builtin && cargo test -p pim-cli convenience_builtin_` → exit 0 | 2.3 |
| SC7 | Smoke runs `ready` only on a bound namespace and passes | `grep -q 'init --app issue' scripts/harness-smoke.sh && grep -qE 'pim .*ready' scripts/harness-smoke.sh && bash scripts/harness-smoke.sh` → exit 0 | 3.1 |
| SC8 | SKILL.md states the generic-vs-app rule and lists ready under app verbs | `grep -q 'builtin' skills/pim/SKILL.md && grep -qi 'shape' skills/pim/SKILL.md` → exit 0 | 3.1 |
| SC9 | ADR 0012 carries Amendment 1 | `grep -q '^## Amendment 1' docs/adr/0012-cli-surface-and-journal-bindings.md` → exit 0 | 3.2 |
| SC10 | Bead pim-0cz closed and the bindings follow-on filed | `bd show pim-0cz --json \| jq -e '.[0].status == "closed"' && bd list --json \| grep -q 'builtins by registry id'` → exit 0 | 3.3 |
