---
type: Plan
okf_spec: OKF-PLAN
description: 'Experiment plan for pim: Rust agent-memory core with pluggable sqlite/git
  backends, beads-style CLI, formulas, memory-app rulesets, SPARQL/ontology and DSL
  exploration'
id: plan-001-james-dixson-c3af0a
author: james-dixson
created: '2026-10-20'
status: reconciling
deliverable_class: standard
fingerprint: c7f2330dba7de2bc445fe47717977cdb478ee1932c38c6ed45248a0e02583964
epic: pim-mol-m2f
---
# Plan: Experiment plan for pim: Rust agent-memory core with pluggable sqlite/git backends, beads-style CLI, formulas, memory-app rulesets, SPARQL/ontology and DSL exploration

**ID:** plan-001-james-dixson-c3af0a
**Author:** james-dixson
**Created:** 2026-10-20
**Status:** reconciling
**Deliverable-class:** standard
**Epic:** pim-mol-m2f
**Fingerprint:** c7f2330dba7de2bc445fe47717977cdb478ee1932c38c6ed45248a0e02583964

## Objective
Run a bounded set of experiments that settle the technology choices for **pim**, a Rust
agent-memory system, and leave behind a **thin core crate** (model trait, backend trait,
CLI stub) that the experiments were run against. Each experiment ends in a decision record
(ADR) under `findings/`. The DSL / lisp / symbolic-logic layer and the SPARQL / OWL / SHACL
ontology angle are **research-only** in this plan: they produce a survey and a
go / no-go / orthogonal verdict, not code.

Requirements the experiments must cover:

1. Rust implementation exposing a library API; CLI wrapper inspired by beads
   (`~/workspace/3rdparty/beads`) and grite (`~/workspace/3rdparty/grite`).
2. Pluggable storage backends: **sqlite** and **git** (grite-style — git object store as
   the database, no working-tree files). Two deployment shapes: a central multi-tenant
   store spanning projects, and a project-local store that travels with the repo.
3. Model supports **attaching external references** (URL, file location, …) to memories.
4. Consumed as a CLI from claude, codex and pi; **embeddable** in pi-durable (TS) and
   pydantic (Python).
5. **Memory apps** as pluggable, config-driven label sets + operational rules over the DAG:
   issue/epic/worklog (beads), rules/guidance (`bd remember`, grite memory labels),
   provenance facts with confidence scores traceable to origin, ontology structures.
6. **Formulas**: DAG templates hydrated and poured into the store (beads `bd mol pour`).
7. **Gates** as a first-class use case; loops possibly expressible as a formula partial that
   the store can re-trigger.
8. Query via **SPARQL** (graph query language) — to be evaluated, may be orthogonal.

## Motivation
The operator runs yf-plan / yoshiko-flow on top of beads (Go + Dolt) today. Beads has
proven the DAG-of-issues + formulas + gates model, but its storage (Dolt), its single
"issue" memory app, and its lack of provenance / rules / ontology structure limit it as a
general agent memory. Three prior vault incubators (`ystack/ybeads`, `git-work`, `dagmarch`)
reached **conflicting** storage/query conclusions (redb journal vs git-object-DB + DuckDB;
SPARQL dismissed) and `beads-vs-replacement` was poured to adjudicate but never ran. This
plan replaces unresolved "feelings" with measured experiments against a real core, so a
follow-on build plan starts from decisions rather than open questions.

## Upstream Issues
| Issue | Title | Disposition | Notes | Resolved By |
|-------|-------|-------------|-------|-------------|

no-upstream-issues: `gh issue list --limit 5 --json number,title,state` returned `[]` on 2026-10-20 (repository created the same day).

## Investigation Findings

Four reading investigations ran (2026-10-20); full text under `findings/`.

| Finding | Key result |
| :-- | :-- |
| [exp-001 prior-art synthesis](findings/exp-001-prior-art-synthesis.md) | ybeads, git-work, dagmarch and claim-atlas **converge** on journal-as-truth + disposable cache. Real conflicts: ID scheme (recommend content-hash, from git-work), node kind (recommend open kind + config-driven AppSpec — new ground), multi-tenant namespaces (no prior note covers it). Candidate core model in Rust-ish pseudocode. Research 060 (beads-vs-replacement) never recorded a verdict; this plan proceeds without it. |
| [exp-002 beads + grite source](findings/exp-002-beads-grite-source.md) | Borrow grite's git layout verbatim (`refs/grite/wal` commit-per-append, CBOR chunks, BLAKE2b event ids, push-rebase by id diff, no working tree) but prefer gix over git2 and add a tenant ref namespace. Borrow beads' formula TOML subset (vars/steps/needs/gate/condition/children/loop.count) and the `id_mapping` pour contract; defer extends/advice/compose. **Premise corrected:** beads formulas already have `loop`, `expand`, `on_complete.for_each`. Dolt-replacement spec = history + branch/merge resolver + remote sync + unsynced class. |
| [exp-003 crate landscape](findings/exp-003-crate-landscape.md) | Pure-Rust stack viable: gix 0.89 + rusqlite 0.40 (bundled) + redb 4.4. Rules: ascent (compile-time Datalog) vs rhai/steel/scryer (interpreted). oxigraph 0.5 in-memory `Store` works as a SPARQL layer over an exported projection; `shacl_validation` exists. Stale: sled, cozo, datafrog. Licence flags: horned-owl LGPL, uniffi/cozo MPL. gix is not wasm-portable. |
| [exp-007 embedding targets](findings/exp-007-embedding-targets.md) | pi-durable (`@earendil-works/pi-durable` 1.3.0, `~/workspace/3rdparty/pi/packages/durable`) is Node ≥22.19 primary, Cloudflare Durable Object secondary. `ExecutionEnv.exec()` makes a `pim --json` subprocess a sanctioned tool path; napi-rs viable on Node; wasm only if the DO host matters. CLI-as-skill convention confirmed (binary on PATH + `--json` + SKILL.md). pydantic: pyo3 0.30 vs pydantic-core's pinned 0.26 → dict/JSON-schema adapter, not shared types (inferred). |

Experiment renumbering after investigation: EXP-001/003 (reading) and the sizing half of
EXP-007 are **done** above; the remaining experiments are this plan's execution epics.

## Approach

A Cargo workspace with a thin **`pim-core`** crate (model + traits + in-memory projection), a
**`pim-cli`** crate (clap, grite-style JSON envelope), and one crate per backend and per
binding. Each experiment is an epic that ends in a decision record under `docs/adr/`. The
core follows the hard requirements extracted in exp-001 (front-end-free, synchronous,
transactional `apply`, journal is truth, refs are pointers never content).

![pim architecture](diagrams/architecture.png)

Approach choices and the finding that motivates each:

| Choice | Basis |
| :-- | :-- |
| Journal of iotas is truth; projection is disposable and rebuilt cold | exp-001 convergence (ybeads SPEC §7, git-work GUARDRAIL #25) |
| Content-hash node IDs with short display prefix; `namespace` on every iota | exp-001 (git-work GUARDRAIL #32); multi-tenant is new ground — ADR required |
| Open node `kind` + labels; memory apps = declarative **AppSpec** validated at `apply` | exp-001 recommendation; departs from ybeads' closed `work_kind` — ADR required |
| Edges first-class with `props` (confidence rides on edges and nodes) | exp-001 (git-work GUARDRAIL #56); claim-atlas provenance |
| git backend = grite wire format (CBOR chunk, BLAKE2b id, commit-per-append, snapshots) under `refs/pim/<ns>/`; implemented with gix | exp-002 §A/§E; exp-003 §1 |
| sqlite backend = rusqlite bundled, namespace column | exp-003 §2 |
| Formula v1 = beads TOML subset; `id_mapping` / `new_epic_id` output verbatim | exp-002 §C/§E |
| Gate = node with `GateKind` + composition; beads' sibling-gate + `blocks` edge at pour | exp-002 §C; exp-001 gate row |
| Bindings in order: CLI `--json` → napi-rs → pyo3/maturin; wasm as a probe only | exp-007 recommendations |
| DSL and ontology/SPARQL are research-only (S4); oxigraph projection is the hypothesis to test later | exp-003 §4–6; exp-001 SPARQL row (dagmarch "wrong shape" is recorded, not accepted) |

Rule-engine choice for AppSpec (config validator vs ascent Datalog) is **deliberately left to
Epic 3** — it is the one experiment where the finding did not settle the question.

### Scoping decisions

| # | Decision | Choice |
| :-- | :-- | :-- |
| S1 | Deliverable | Findings (ADRs) **plus** a thin core crate kept in-repo |
| S2 | Integration targets in scope | CLI from claude/codex/pi; pi-durable embedding; pydantic embedding |
| S3 | Git backend shape | grite-style only (git object store as DB) — beads-style files-in-tree not compared |
| S4 | DSL / ontology / SPARQL | Research-only this plan (survey + verdict); code experiments deferred |
| S5 | Language / tooling | Rust workspace (cargo); Python helpers via `uv` |
| S6 | Task tracking | beads, local-only; one coarse GitHub tracking issue |

Prior-vault inputs: `~/Documents/Obsidian/Primary/Incubator/{ystack/ybeads,git-work,dagmarch,beads-vs-replacement,claim-atlas,context-engineering}`.

## Epics

### Epic 1: Workspace and thin core crate
- Issue 1.1: Cargo workspace scaffold — `Cargo.toml` (workspace), `crates/pim-core`, `crates/pim-cli` (clap 4, `--json` envelope `{schema_version, ok, data|error{code,message}}` with the grite exit-code map), `LICENSE` (MIT, James Dixson 2026), `rust-toolchain.toml`, `cargo test --workspace` green, GitHub Actions `ci.yml` running fmt/clippy/test
- Issue 1.2: Core model and traits in `crates/pim-core` from the exp-001 pseudocode — `NodeId` (sha256 of create iota, short display), `Namespace`, `Iota`/`Op`, first-class `Edge` with `props`, `ExternalRef` (Url/Path/Node/Commit/Blob/Custom; pointer only), `Node`, `Journal`, `Materializer` (table-driven LWW/Union/Max merge), `Store` with transactional `apply`; in-memory `Journal`; blocking-cycle rejection at write; cold-rebuild test (replay == live projection)
  - depends-on: 1.1
- Issue 1.3: ADRs under `docs/adr/` — `0001-journal-is-truth.md`, `0002-content-hash-ids-and-namespaces.md` (must state why node id = sha256 of the create iota while event id = BLAKE2b-256 of the grite CBOR preimage, and whether a short human id is a third scheme or a display prefix of the first), `0003-open-kind-and-appspec.md`, `0004-first-class-edges.md`, `0005-queries-in-rust-no-duckdb.md`; each cites the finding lines it rests on
  - depends-on: 1.2
- Issue 1.4: cdylib link spike — a throwaway crate `crates/pim-linkprobe` depending on gix + rusqlite(bundled) built as a napi-rs 3 cdylib and as a pyo3 0.30 cdylib (maturin); record both exit codes and build times in `findings/exp-010-cdylib-link.md`; converts exp-003 §7's two uncorroborated link inferences to measurements before Epics 2–5 commit to the embedding story
  - depends-on: 1.1
- Issue 1.5: Upstream tracking issue — file the single `plan-001-james-dixson-c3af0a execution tracking` issue on `dixson3/pim` through `/yf-beads-upstream` (never a raw `gh issue create`) and stamp it on the plan epic via `plan_manager.py stamp-tracker`; discharges scoping decision S6
  - depends-on: 1.1

### Epic 2: Storage backends (EXP-002)
- Issue 2.1: sqlite journal crate `crates/pim-sqlite` — `Journal` over rusqlite (bundled); iota table keyed `(ns, lamport, replica)`; rebuild-equivalence test against the in-memory journal on the same iota stream
  - depends-on: 1.2
- Issue 2.2: git-object journal crate `crates/pim-git` — `Journal` over gix; grite wire format (`GRITECNK` CBOR chunk, BLAKE2b-256 event id, `meta.json`), one commit per append on `refs/pim/<ns>/wal`, snapshot ref `refs/pim/<ns>/snapshots/<ts>`; no working-tree files; rebuild-equivalence test
  - depends-on: 1.2
- Issue 2.3: Deployment shapes — project-local (a project's own `.git`) and central multi-tenant (bare repo with per-namespace refs; one sqlite with namespace column); isolation test: namespace A cannot read/alter namespace B through either backend. All tests use `tempfile` repositories — project-local is a shape, never the pim development repo's `.git`
  - depends-on: 2.1, 2.2
- Issue 2.4: Sync round-trip for the git backend — fetch/push `refs/pim/*`, push-rebase by event-id diff (grite `sync.rs:205` port), two clones converge on identical projections
  - depends-on: 2.2
- Issue 2.5: External references end-to-end — `pim ref add|list|rm` on both backends; refs survive rebuild and sync
  - depends-on: 2.3
- Issue 2.6: Benchmark and ADR — 10k nodes / 20k edges create, point read, 5-deep DAG walk, cold rebuild on both backends; `docs/adr/0006-storage-backends.md` records numbers and the default-backend verdict per deployment shape
  - depends-on: 2.4, 2.5

### Epic 3: Memory apps as config (EXP-005)
- Issue 3.1: AppSpec TOML format and loader — `kinds`, `label_sets`, `edge_types` (with `blocking: bool`), `transitions` (status state machine), `required_props` per kind/label; validator invoked inside `Store::apply`; rejected mutations return a stable error code
  - depends-on: 1.2
- Issue 3.2: Three app specs under `apps/` — `issue.toml` (task/epic/gate, `blocks`/`parent-child`/`waits-for`/`discovered-from`, beads status machine), `guidance.toml` (rules/guidance with scope + supersedes), `provenance.toml` (claim/source/evidence; `confidence: f32` required on `supports`/`refutes` edges; `cites` edge to an `ExternalRef`); table-driven tests of allowed and forbidden mutations per app
  - depends-on: 3.1
- Issue 3.3: Readiness and `pim ready` — computed from the AppSpec's blocking edge types and gate state, not hard-coded; parity test with beads semantics on the issue app
  - depends-on: 3.2
- Issue 3.4: Rule-engine comparison — re-express `provenance.toml`'s rules in ascent (compile-time Datalog) and in rhai (runtime script) against the same fixtures; measure LOC, build time, and which rules each cannot express; `docs/adr/0007-appspec-rule-layer.md`
  - depends-on: 3.2

### Epic 4: Formulas (EXP-004)
- Issue 4.1: Formula TOML v1 parser in `crates/pim-formula` — beads subset: `formula`, `vars` (default/required/enum), `[[steps]]` with `id/title/type/labels/metadata/needs|depends_on/condition/children/loop.count|range`, `[steps.gate]` (`type`, `await_id`, `timeout`); search path `.pim/formulas/`, `~/.pim/formulas/`
  - depends-on: 1.2
- Issue 4.2: Pour — two-pass clone (create with substituted vars, then rewire edges through `id_mapping`), gate step emits sibling gate node + `blocks` edge, transactional via `Store::apply`; JSON output `{new_epic_id, id_mapping, created}` byte-compatible with `bd mol pour` for the common keys; `pim formula pour` CLI
  - depends-on: 4.1, 3.1
- Issue 4.3: Formula gap analysis and ADR — re-pour/idempotency, typed vars, partials (`extends`/`expand`) deferred list; `docs/adr/0008-formula-model.md`
  - depends-on: 4.2

### Epic 5: Gates and loops (EXP-006)
- Issue 5.1: Gate semantics — `GateKind` human/command/timer/external, composition all/any/n-of-m, `pim gate resolve`, command-gate runner judged by exit code; gate never auto-closes on failure
  - depends-on: 3.1
- Issue 5.2: Trigger hook — minimal in-core event subscription (`on_close`, `on_gate_resolved`) exposed through the `Store`; demonstrate a bounded loop (count 3) implemented as a formula partial re-poured by the trigger; prove termination and that the journal records every iteration
  - depends-on: 4.2, 5.1
- Issue 5.3: ADR `docs/adr/0009-gates-and-loops.md` — loop-as-formula-partial-plus-trigger vs native loop verdict; whether a trigger fires on a remote-originated close that arrives via git-backend fetch (and how duplicate firing across clones is prevented); what the DSL research (Epic 7) must answer before loops go further
  - depends-on: 5.2

### Epic 6: Embedding and harness CLI (EXP-007)
- Issue 6.1: CLI skill — `skills/pim/SKILL.md` + `install.sh` installing to `~/.agents/skills`, `~/.claude/skills`, `~/.codex/skills` on the `yf-beads-*` pattern; `pim prime` context command; smoke script `scripts/harness-smoke.sh` that runs `pim --json status` and asserts the envelope
  - depends-on: 2.1, 3.3
- Issue 6.2: Node binding crate `crates/pim-node` — napi-rs 3 binding (open store, apply, query); a pi-durable extension under `examples/pi-durable-ext/` registering a `pim_query` tool, tested against `~/workspace/3rdparty/pi/packages/durable` (pin the monorepo commit in the example README); read `jhonsfran/pi-durable-memory` and `kevinqz/optchat-durable` first for extension shape; record cold/incremental build times and npm packaging shape; a `roundtrip` test creates a node through the binding and reads it back
  - depends-on: 2.1, 1.4
- Issue 6.3: Python binding crate `crates/pim-py` — pyo3 0.30 + maturin wheel; pydantic v2 models generated from `schemars` JSON schema of `Node`/`Edge`/`ExternalRef`; `tests/test_roundtrip.py` run with `uv run --with maturin --with pydantic pytest`; one-page note on the pydantic-ai tool interface (fetched, not inferred)
  - depends-on: 2.1, 1.4
- Issue 6.4: wasm probe and ADR — attempt `wasm32-wasip1` and `wasm32-unknown-unknown` builds of `pim-core` + `pim-sqlite` (via `sqlite-wasm-rs`) and `pim-git`; record which compile; `docs/adr/0010-embedding-architecture.md` with the CLI → napi → pyo3 → (wasm | sidecar) decision, including the 6.1 harness-skill measurement
  - depends-on: 6.1, 6.2, 6.3

### Epic 7: Research-only tracks (EXP-008 / EXP-009)
- Issue 7.1: DSL survey via `/yf-research` —: lisp / prolog / datalog / miniKanren-style traversal over a memory DAG; can a formula be a function and a plan step a subroutine; steel, rhai, scryer-prolog, ascent, egglog, nemo fit; cite exp-003 §4–5 and the ystack CONCEPTS.md rejection of lisp-as-execution-model; output `docs/research/001-memory-dsl/` with a go / no-go / defer verdict. Operator-driven across sessions: this issue closes only when the research reaches status `packaged` and `docs/research/001-memory-dsl/index.md` exists; the research's own beads epic is separate from this plan's epic
- Issue 7.2: Ontology survey via `/yf-research` —: can OWL / SHACL formalize AppSpec label sets and formula shapes; can SPARQL walk provenance (evaluate one concrete provenance query over an oxigraph projection of the `provenance.toml` app, on paper if not in code); oxigraph in-memory projection vs native store; rudof `shacl_validation`; Protege/OWL authoring workflow; output `docs/research/002-memory-ontology/` with an integral / optional-export / orthogonal verdict. Same close condition as 7.1 (`packaged` + `docs/research/002-memory-ontology/index.md`)
- Issue 7.3: Research synthesis note `docs/adr/0011-dsl-and-ontology-verdicts.md` consolidating 7.1 and 7.2 into what the follow-on build plan must include, defer, or drop
  - depends-on: 7.1, 7.2

### Epic 8: Synthesis
- Issue 8.1: Architecture synthesis `docs/architecture.md` — consolidated architecture from ADRs 0001–0011, the measured benchmark table, the deferred list, and a scoped objective statement for the follow-on build plan; `README.md` updated to describe the repo
  - depends-on: 1.3, 1.5, 2.6, 3.4, 4.3, 5.3, 6.1, 6.4, 7.3

## Gates

### Start Gate (mandatory)
- Type: human
- Approvers: operator

### Capability Gate: Rust toolchain
- Type: auto
- Condition: stable Rust with cargo, rustfmt and clippy is on PATH
- Test: cargo --version && cargo fmt --version && cargo clippy --version
- Blocks: 1.1
- Instructions: `rustup toolchain install stable && rustup component add rustfmt clippy`
- gate_type: auto
- test_class: probe
- cwd: .

### Capability Gate: Node runtime for pi-durable
- Type: auto
- Condition: Node ≥ 22.19 and the pi monorepo checkout with `packages/durable` exist
- Test: node -e 'const [a,b]=process.versions.node.split(".").map(Number); process.exit(a>22||(a===22&&b>=19)?0:1)' && test -d "$HOME/workspace/3rdparty/pi/packages/durable"
- Blocks: 6.2
- Instructions: install Node 22.19+ (e.g. `brew install node@22`) and clone `~/workspace/3rdparty/pi`
- gate_type: auto
- test_class: probe
- cwd: .

### Capability Gate: Python binding toolchain
- Type: auto
- Condition: `uv` can run maturin
- Test: uv tool run maturin --version
- Blocks: 6.3
- Instructions: `uv tool install maturin`
- gate_type: auto
- test_class: probe
- cwd: .

### Capability Gate: Harness CLI verification
- Type: human
- Condition: the operator has invoked `pim --json status` from a skill in claude-code, codex and pi and confirms the envelope was returned in each
- Test: bash scripts/harness-smoke.sh
- Blocks: 8.1
- Instructions: after Issue 6.1 lands, open each harness, run the pim skill, paste the three envelopes into the gate resolution note. This gate reads evidence produced by 6.1 and cannot be hoisted.
- gate_type: human
- test_class: manual
- cwd: .

### Reconcile Gate
- Type: auto (all execution beads closed)
- Blocks: reconcile step

## Risks & Mitigations
| # | Risk | Severity | Mitigation |
| :-- | :-- | :-- | :-- |
| R1 | gix write ergonomics for refs/objects prove worse than git2 and stall Epic 2 | med | exp-002 notes the git2 surface used by grite is small; 2.2 may fall back to git2 (vendored) behind the same `Journal` trait and record it in ADR 0006 |
| R2 | One iota schema does not serialize cleanly into both sqlite rows and git op-blobs (exp-001 flags this uncorroborated) | med | 2.1 and 2.2 share one fixture iota stream and a rebuild-equivalence test; divergence is a finding, not a blocker |
| R3 | Multi-tenant namespaces in the git backend (per-ns refs in a bare repo) have no prior art | med | 2.3 isolation test is the acceptance criterion; central sqlite is the fallback shape |
| R4 | AppSpec expressiveness is insufficient for provenance rules and the plan quietly hard-codes them | high | 3.4 forces the same rules through ascent and rhai; ADR 0007 must list rules the TOML validator cannot express |
| R5 | Scope creep from beads' full formula grammar (extends/advice/compose ≈ 11k lines) | med | 4.1 is the measured subset from exp-002 §C; anything else goes on the 4.3 deferred list |
| R6 | pydantic-core pins pyo3 0.26; shared types impossible with pyo3 0.30 | low | 6.3 uses schemars → generated pydantic models with JSON over the boundary from the start |
| R7 | pi-durable API is experimental and shifts under 6.2 | low | pin the monorepo commit in the example's README; the deliverable is build-time measurements, not a published package |
| R8 | Research tracks (Epic 7) return "orthogonal" and the SPARQL requirement is dropped without a measurement | med | 7.2 must evaluate oxigraph over an exported projection with a concrete provenance query, even if only on paper; ADR 0011 records the measured gap |
| R9 | Harness verification gate (human, mid-DAG) stalls completion | low | Gate blocks only 8.1; all other epics proceed; it is honestly mid-run because it reads 6.1's output |

## Success Criteria
| # | Criterion | Verification | Discharged-by |
| :-- | :-- | :-- | :-- |
| SC1 | Workspace builds and tests pass | `cargo test --workspace` → exit 0 | 1.1, 1.2 |
| SC2 | Both backends rebuild an identical projection from the same iota stream | `cargo test -p pim-sqlite -p pim-git rebuild_equivalence -- --list \| grep -q rebuild_equivalence && cargo test -p pim-sqlite -p pim-git rebuild_equivalence` → exit 0 | 2.1, 2.2 |
| SC3 | Namespace isolation holds in both deployment shapes | `cargo test -p pim-git -p pim-sqlite namespace_isolation -- --list \| grep -q namespace_isolation && cargo test -p pim-git -p pim-sqlite namespace_isolation` → exit 0 | 2.3 |
| SC3b | External refs survive rebuild and sync on both backends | `cargo test --workspace external_ref -- --list \| grep -q external_ref && cargo test --workspace external_ref` → exit 0 | 2.5 |
| SC4 | Two git clones converge after push-rebase | `cargo test -p pim-git sync_converges -- --list \| grep -q sync_converges && cargo test -p pim-git sync_converges` → exit 0 | 2.4 |
| SC5 | AppSpec loader validates mutations; three app specs load and reject forbidden mutations | `cargo test -p pim-core appspec -- --list \| grep -q appspec && cargo test -p pim-core appspec` → exit 0 | 3.1, 3.2 |
| SC5b | `pim ready` derives readiness from the AppSpec, matching beads semantics on the issue app | `cargo test -p pim-core readiness -- --list \| grep -q readiness && cargo test -p pim-core readiness` → exit 0 | 3.3 |
| SC6 | A beads-subset formula parses and pours with `id_mapping` output | `cargo test -p pim-formula -- --list \| grep -q pour && cargo test -p pim-formula` → exit 0 | 4.1, 4.2 |
| SC6b | Gates resolve by kind and composition; a failing command gate never auto-closes | `cargo test -p pim-core gate -- --list \| grep -q gate && cargo test -p pim-core gate` → exit 0 | 5.1 |
| SC7 | A bounded loop runs via trigger + re-pour and terminates | `cargo test -p pim-formula loop_terminates -- --list \| grep -q loop_terminates && cargo test -p pim-formula loop_terminates` → exit 0 | 5.2 |
| SC7b | Core is front-end-free: no `println!` in `pim-core` | `test -d crates/pim-core/src && ! rg -n 'println!' crates/pim-core/src` → exit 0 | 1.2 |
| SC8 | CLI skill returns the JSON envelope from all three harnesses | manual: operator resolves the Harness CLI verification gate with three pasted envelopes | 6.1 |
| SC8b | gix + bundled sqlite link as napi and pyo3 cdylibs on this host (or the failure is recorded) | `grep -q 'exit' docs/plans/plan-001-james-dixson-c3af0a/findings/exp-010-cdylib-link.md` → exit 0 | 1.4 |
| SC8c | The S6 tracking issue exists and is stamped on the epic | `gh issue list --search "plan-001-james-dixson-c3af0a execution tracking" --json number \| grep -q number` → exit 0 | 1.5 |
| SC9 | napi and pyo3 bindings build and round-trip a node | `cargo build -p pim-node && cargo test -p pim-node roundtrip -- --list \| grep -q roundtrip && cargo test -p pim-node roundtrip && uv run --with maturin --with pydantic --with pytest pytest crates/pim-py/tests` → exit 0 | 6.2, 6.3 |
| SC10 | Every experiment has a decision record with a Decision section | `test "$(ls docs/adr/*.md 2>/dev/null \| wc -l)" -ge 11 && test "$(grep -L '^## Decision' docs/adr/*.md \| wc -l)" -eq 0` → exit 0 | 1.3, 2.6, 3.4, 4.3, 5.3, 6.4, 7.3 |
| SC11 | Both research tracks produce a verdict | `grep -q 'status: packaged' docs/research/001-memory-dsl/index.md && grep -q 'status: packaged' docs/research/002-memory-ontology/index.md` → exit 0 | 7.1, 7.2 |
| SC12 | Architecture synthesis exists and names the follow-on plan objective | `grep -q "Follow-on plan" docs/architecture.md` → exit 0 | 8.1 |
