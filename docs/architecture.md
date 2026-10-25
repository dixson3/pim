# pim architecture

**Status:** synthesis of plan-001 (Issue 8.1)
**Date:** 2026-10-22
**Sources:** ADRs [0001](adr/0001-journal-is-truth.md)–[0011](adr/0011-dsl-and-ontology-verdicts.md)
(index: [docs/adr/README.md](adr/README.md)), the plan
[plan-001](plans/plan-001-james-dixson-c3af0a/plan.md), and the files in this repository.

This document brings together what plan-001's experiments decided and what was actually built.
It adds no new decisions. Each statement cites the ADR, finding or file it comes from. Where
an ADR and the code disagree, both are given.

**Audit clarification (2026-10-25):** reconciled identity, namespace validation and binding
claims with [ADR 0012](adr/0012-cli-surface-and-journal-bindings.md) and the implementation
sources cited below. Historical benchmark/probe measurements are unchanged; this adds no
lifecycle, gate, encryption or reference-standard decision.

## 1. What pim is

pim is a Rust library and CLI for agent memory. Memory is a graph of nodes and typed edges
with labels, props and external references. Issues, guidance and provenance are declarative
"memory apps" over that graph. Formulas (DAG templates) and gates are poured into it. Storage
is a pluggable journal, with sqlite and git implementations
([plan Objective](plans/plan-001-james-dixson-c3af0a/plan.md), requirements 1–8).

## 2. Architecture diagram

![pim architecture (plan-001 intake diagram)](diagrams/architecture.png)

Source: [diagrams/architecture.d2](diagrams/architecture.d2). It was copied from the plan's
intake diagram (`docs/plans/plan-001-james-dixson-c3af0a/diagrams/`); the only later edit is
plan-005's `pim-app` box, the library crate the CLI and both bindings now call instead of
`pim-core` directly. The diagram was drawn before execution and differs from the build in
these ways:

| Diagram says | As built | Source |
| :-- | :-- | :-- |
| Formula sits inside `pim-core` | Formulas are a separate crate, `pim-formula`, that pours through the public `Store` API only. Core gained one method, `Store::predict_create_ids`. | [ADR 0008](adr/0008-formula-model.md) Decision |
| AppSpec carries "rules" | The AppSpec TOML validator is the only core rule layer. Typed/ranged props (P4) and cross-object rules (P6–P9, G1–G3) remain unenforced globally; G3 has an app-command-only `same_kind` check, bypassable by generic writes. | [ADR 0007](adr/0007-appspec-rule-layer.md) Decision |
| Backends named `JournalSqlite` / `JournalGitObjects` | `SqliteJournal` (`crates/pim-sqlite`) and `GitJournal` (`crates/pim-git`), with tenant handles `SqliteTenant` / `TenantJournal` | [ADR 0006](adr/0006-storage-backends.md) Context |
| Each backend serves both shapes equally | Both do, but the defaults differ: git for project-local, sqlite for central | [ADR 0006](adr/0006-storage-backends.md) Decision |
| `pim-node` / `pim-py` sit over the whole core | Through plan-001 both bound `pim-core` + `pim-sqlite` only, with no gix. Since plan-005 both also link `pim-app`, which pulls in `pim-git`, so they open `sqlite:` and `git:` stores | [ADR 0010](adr/0010-embedding-architecture.md) Decision; plan-005 D4; `crates/pim-node/Cargo.toml`, `crates/pim-py/Cargo.toml` |
| Research box with no outcome | DSL: **Defer**. OWL/SHACL/SPARQL: **optional-export**. | [ADR 0011](adr/0011-dsl-and-ontology-verdicts.md) Decision |
| No wasm or sidecar slot | The fourth embedding slot is an out-of-process sidecar, and wasm is not supported | [ADR 0010](adr/0010-embedding-architecture.md) Decision |
| No probe crates | `pim-linkprobe` and `pim-rules-probe` exist as experiment crates outside the workspace | `Cargo.toml` `exclude`; [ADR 0007](adr/0007-appspec-rule-layer.md) |

## 3. Consolidated architecture

### 3.1 Truth model: the journal ([ADR 0001](adr/0001-journal-is-truth.md))

- The journal of **iotas** is the only authoritative state. An iota is one operation on one
  node, stamped `(lamport, replica)`, with `ns`, `target`, optional `by`, a display-only `at`
  and an `Op`: `Create`, `Set`, `Close`, `Reopen`, `Tombstone`, `EdgeAdd`, `EdgeRemove`,
  `LabelAdd`, `LabelRemove`, `RefAdd`, `RefRemove`, `Comment` or `GateResolve`.
- Every projection is disposable. Cold rebuild must equal the live projection
  (`cold_rebuild_matches_live_projection`). Folding is deterministic and order-independent,
  using table-driven `Lww`/`Union`/`Max` merges (`shuffled_fold_order_converges`).
- `Store::apply` is transactional. Each batch is validated against a scratch projection, and
  on any error nothing is written (`blocking_cycle_rejected_transactionally`).
- A snapshot is a cache. If it disagrees with replay, replay wins.

### 3.2 Identity and tenancy ([ADR 0002](adr/0002-content-hash-ids-and-namespaces.md))

- `NodeId`, `EdgeId` and `RefId` are the sha256 of the canonical JSON of the creating iota.
  The id being derived is zeroed and `at` is left out.
- The git backend's chunk id is the BLAKE2b-256 of grite's CBOR preimage. It names a unit of
  replication, not a node, and the two ids are deliberately kept separate.
- The human id is a 12-hex **display prefix** (`NodeId::short()`), not a third scheme.
  Machine output always carries the full hex.
- `ns` is on every iota and is hashed into ids. It is the multi-tenant dimension.
  ADR 0012 supersedes the original cross-namespace-edge prohibition: a source spec checks
  edge type, both endpoint kinds and required edge props; the destination's own spec is not
  consulted. Tenant handles still restrict the projection and writes to their tenant.
- SQLite journal rows use primary key `(ns, lamport, replica)` and a non-unique `(ns, target)`
  index (`crates/pim-sqlite/src/lib.rs`); this is not an implemented SQLite replication path.

### 3.3 Graph model ([ADR 0003](adr/0003-open-kind-and-appspec.md), [ADR 0004](adr/0004-first-class-edges.md))

- Node `kind` is an open string. Facets are labels. Provenance and confidence are `props`,
  not core fields. Memories are nodes.
- Edges are first-class `Edge { id, from, to, ty, props }`. Removal is a tombstone. The
  materializer replaces props as a whole on later same-ID replay, but `Store::apply` derives
  a fresh edge ID for each add; no public identity-preserving update/re-add API exists.
  Any such API remains pending an operator decision (ADR 0004).
- The AppSpec declares which edge types block. Blocking cycles are rejected at write. After a
  merge, a blocking cycle can still appear. Readiness reports it in
  `ReadinessReport::cycles` instead of looping (`crates/pim-core/src/appspec/readiness.rs`
  lines 38–42).

### 3.4 Memory apps ([ADR 0003](adr/0003-open-kind-and-appspec.md), [ADR 0007](adr/0007-appspec-rule-layer.md))

- An AppSpec is TOML that declares `kinds`, `label_sets`, `edge_types` (with `blocking`),
  `transitions` and `required_props`. It is validated inside `Store::apply`
  (`crates/pim-core/src/appspec.rs`).
- Required props are checked for presence/non-null, not arbitrary types/ranges; status has
  special string, declared-value and transition checks. Typed/ranged props remain D5.
- Three apps ship: `apps/issue.toml`, `apps/guidance.toml` and `apps/provenance.toml`.
  Runtime AppSpecs can also be imported into the journal (ADR 0012); apps are not limited
  to bundled documents. The app runner's `same_kind` check is not a core/global invariant.
- Readiness comes from AppSpec edge-type **roles** (`dependency`, `blocker`, `parent`,
  `children`) and gate state, with `bd ready` parity. No rule engine was needed for it
  ([ADR 0007](adr/0007-appspec-rule-layer.md) Consequences;
  `crates/pim-core/src/appspec/readiness.rs`).
- The rule-engine comparison (`crates/pim-rules-probe`) measured three engines. TOML
  expressed 8 of 13 provenance rules, ascent 13 and rhai 13. When an enforced cross-object
  layer is built, it will be **ascent** behind a `Store::apply` hook, not rhai
  ([ADR 0007](adr/0007-appspec-rule-layer.md)).

### 3.5 Queries ([ADR 0005](adr/0005-queries-in-rust-no-duckdb.md), [ADR 0011](adr/0011-dsl-and-ontology-verdicts.md))

- Queries are Rust functions over the in-memory `Projection`. DuckDB is dropped, and no
  string query DSL exists.
- Readiness and blocking stay Rust, written as stratified, Datalog-shaped rules with no
  recursion through negation (ADR 0011 Include).
- SPARQL survives only as an **optional RDF 1.2 export** into an in-memory oxigraph
  `Store::new()`, behind a feature flag and never inside `apply`. It is gated on a code
  experiment that has not been run (ADR 0011, "R8" section).

### 3.6 Storage backends and deployment shapes ([ADR 0006](adr/0006-storage-backends.md))

| Shape | Default | Alternative | Entry point |
| :-- | :-- | :-- | :-- |
| project-local | `GitJournal::project_local`, `refs/pim/<ns>/` in the project's own `.git`, no working-tree files | `SqliteJournal::project_local` at `.pim/pim.db` | `crates/pim-git/src/shape.rs`, `crates/pim-sqlite/src/shape.rs` |
| central multi-tenant | `SqliteJournal::central` + one `SqliteTenant` per tenant | bare repo + `TenantJournal` per tenant | same files |

- Isolation is enforced by the **tenant handle** (`namespace_isolation_*`, 4 tests). git has
  no per-ref read ACL.
- Git sync is push-rebase by event-id diff, ported from grite `sync.rs:205`, and never
  rewrites remote history (`sync_converges`). gix 0.89 has no push, so `GitJournal::sync`
  shells out to `git` (`crates/pim-git/src/sync.rs`).
- External refs survive rebuild on both backends and git sync (`external_ref`, 3 tests).
  SQLite has no implemented sync/replication protocol. References are opaque pointers;
  journal apply/replay/sync never dereferences their targets. Retrieval is a separate,
  explicitly authorized host operation ([ADR 0013](adr/0013-external-references-and-resolution-boundary.md)).
  Its URI profile and resolver trait direction remain proposals, not implemented APIs.

### 3.7 Formulas ([ADR 0008](adr/0008-formula-model.md))

- Formula v1 is a subset of beads' TOML. It is poured by `pim_formula::pour` as **one**
  `Store::apply` batch, in two passes. `predict_create_ids` fills `id_mapping`.
- The output `{attached, created, id_mapping, new_epic_id, phase}` is key-compatible with
  `bd mol pour --json`.
- Edges point from the dependent to its dependency. The root kind is `epic`.
- Vars are strings. Static `loop.count|range` unrolls at hydrate time. A re-pour creates a
  fresh, disjoint subgraph.

### 3.8 Gates, triggers and loops ([ADR 0009](adr/0009-gates-and-loops.md))

- Gates have a `GateKind` (human, command, timer or external) and a composition (all, any or
  n-of-m). A failing command gate never auto-closes (`crates/pim-core/src/gate.rs`; the
  `gate.resolve` / `gate.show` builtins, exposed by the issue app as `pim resolve` / `pim gate`).
- Triggers (`Store::on_close`, `Store::on_gate_resolved`; `crates/pim-core/src/trigger.rs`)
  fire after a successful **local** `apply`. Dispatch is queued and non-recursive, bounded by
  `max_depth` 64 and `max_events` 1024. Failures are recorded, never rolled back.
- A runtime loop is **growth**: a trigger re-pours a formula partial with `attach_to`, and
  the bound is stored as data. There is no native loop construct
  (`loop_terminates_after_count_iterations_via_gate_trigger`).
- Triggers never fire on iotas that arrive through sync + rebuild. A concurrent close on two
  clones duplicates an iteration, and the `pour_key` reconcile is the required fix (see §6).

### 3.9 Embedding ([ADR 0010](adr/0010-embedding-architecture.md))

- The order is CLI `pim --json`, then napi-rs (`pim-node`), then pyo3/maturin (`pim-py`, one
  abi3 wheel, pydantic models generated from schemars), then an out-of-process sidecar.
- Wasm is not supported. `pim-core` compiles for `wasm32-wasip1` and
  `wasm32-unknown-unknown`. `pim-sqlite` compiles only for `wasm32-unknown-unknown`, via
  `sqlite-wasm-rs`. `pim-git` compiles for neither target.
- CLI `--json` emits `{schema_version, ok, data|error{code,message}}`; native `Pim` bindings
  return `data` or raise exceptions, not the envelope (ADR 0012 Amendment 2). Python reuses
  `pim-node::facade` with `default-features = false`; legacy `PimStore` / `pim.Store` remain.
  Parity compares normalized IDs, timestamps, stores and temp paths. Step 15 compares only
  error code between CLI and bindings, while Node/Python compare full messages
  (`scripts/binding-parity.sh`; plan-005 retrospective RE-003).
  The harness path costs about 9 ms per call: 9.2 ms in release, mean of 50
  (`skills/pim/README.md`, Measurement).
- **Harness CLI gate, verified.** The operator ran `pim --json status` through the skill in
  **claude-code, codex and pi**. All three returned
  `{"schema_version":1,"ok":true,"data":{"schema_version":1,"version":"0.1.0"}}`. This
  resolved gate `pim-mol-m2f.12` (SC8; `bd show pim-mol-m2f.12` close reason). ADR 0010
  explicitly left this claim to the operator.

## 4. Crate map (what exists)

Workspace members come from the root `Cargo.toml`. "Probe" crates are experiment artefacts
kept outside the workspace build graph.

| Path | Role | Notes |
| :-- | :-- | :-- |
| `crates/pim-core` | model, ids, journal trait + `MemoryJournal`, merge, transactional `Store`, AppSpec loader/validator, readiness, gates, triggers | front-end-free: no `println!` (SC7b) |
| `crates/pim-app` | library behind the CLI and both bindings (plan-005): store/namespace/app resolution, `Context`, the generic verbs, the `[[commands]]` runner, the builtin registry and the envelope; every verb returns `(data, human)` | `crates/pim-app/src/lib.rs`; depends on `pim-core`, `pim-sqlite`, `pim-git`, `pim-formula` |
| `crates/pim-cli` | `pim` binary: a clap shell over `pim-app` (argv parsing, env reads, envelope printing). Generic verbs (DAG shape): `status`, `prime`, `init`, `app`, `namespace`, `node`, `edge`, `label`, `comment`, `formula pour`, `ref`. App verbs from the bound spec's `[[commands]]`: templates, and builtins from the registry `readiness`, `gate.resolve`, `gate.show` (issue: `ready`, `resolve`, `gate`; provenance: `pending`) | generic verbs: `crates/pim-cli/src/main.rs` `enum Command`; templates: `appcmd.rs`; builtins: `builtins/` ([ADR 0012](adr/0012-cli-surface-and-journal-bindings.md) Amendment 1). Global `--store`/`--namespace`/`--app` |
| `crates/pim-sqlite` | `SqliteJournal` (rusqlite bundled, WAL), `SqliteTenant`, `PROJECT_DB = ".pim/pim.db"` | ADR 0006 |
| `crates/pim-git` | `GitJournal` (gix 0.89, grite chunk format, `refs/pim/<ns>/{wal,snapshots}`), `TenantJournal`, sync | `tests/bench.rs` is the ADR 0006 benchmark |
| `crates/pim-formula` | formula TOML v1 parser, validator, hydrator, `pour` | trigger-loop tests in `tests/trigger_loop.rs` |
| `crates/pim-node` | napi-rs 3 binding. `Pim` (plan-005): data returns / exceptions over `pim-app` (one method per generic verb, `run`, `builtin`); `PimStore` (`open` / `apply` / `create` / `get` / `query`): the low-level API over core + sqlite | `README.md` records build times and packaging shape; surface: `skills/pim/SKILL.md` "Bindings" |
| `crates/pim-py` | pyo3 0.30 + maturin binding: `pim.Pim` (same data/exception contract, shared `pim-node` facade without napi) and the low-level `pim.Store`. Pydantic v2 models are generated from `schema/pim-model.schema.json` | `docs/pydantic-ai-tool-interface.md`; tests under `tests/` |
| `crates/pim-linkprobe` | probe: gix + rusqlite cdylib link spike (EXP-010) | excluded in root `Cargo.toml` |
| `crates/pim-rules-probe` | probe: provenance rules in ascent and rhai vs TOML | has its own `[workspace]` table (ADR 0007) |
| `apps/` | `issue.toml`, `guidance.toml`, `provenance.toml` AppSpecs | ADR 0003 / 0007 |
| `skills/` | `pim/SKILL.md` (harness skill), `pim/README.md`, `install.sh` (installs to `~/.agents/skills`, `~/.claude/skills`, `~/.codex/skills`) | Issue 6.1 |
| `examples/pi-durable-ext` | pi-durable extension registering a `pim_query` tool over `pim-node` | pinned pi commit `fdce48eb…` in its `README.md` |
| `scripts/harness-smoke.sh` | asserts the `--json` envelope (`status`, `prime`, error case) | ADR 0010 regression check |

## 5. Measured benchmark

Copied verbatim from [ADR 0006](adr/0006-storage-backends.md) ("Benchmark"); the numbers were
not re-derived.

- Workload: 10,000 `issue` nodes + 20,000 edges through `Store::apply` in batches of 500; 200
  single-iota appends; a cold rebuild; a point read of all nodes; a 5-deep walk from 1,000 roots.
- Host: Apple M5, 24 GiB, macOS 27.0.1, rustc 1.99.1, release profile.
- Command: `cargo test -p pim-git --release --test bench -- --ignored --nocapture`.

Each cell shows run 1 / run 2.

| backend | create 10k nodes (ms) | create 20k edges (ms) | single append (ms/op) | cold rebuild (ms) | rebuild after +200 singles (ms) | point read (ns/op) | 5-deep walk (µs/walk) | on disk (MB) |
| :-- | --: | --: | --: | --: | --: | --: | --: | --: |
| memory | 105.0 / 119.5 | 557.1 / 565.2 | – | 31.8 / 34.1 | – | 217 / 220 | 3.7 / 4.1 | – |
| sqlite | 189.7 / 153.9 | 895.9 / 901.9 | 0.096 / 0.116 | 97.9 / 94.2 | 97.2 / 97.1 | 229 / 230 | 4.0 / 4.1 | 12.6 |
| git (bare) | 201.3 / 194.1 | 794.9 / 792.9 | 2.307 / 2.193 | 126.8 / 138.8 | 216.5 / 197.3 | 224 / 243 | 3.8 / 4.9 | 4.4 |

Git extras from ADR 0006:

- The WAL had 260 commits.
- A snapshot write took 293.4 / 293.0 ms.
- A cold rebuild from the snapshot took 104.4 / 107.5 ms.

What ADR 0006 reads from this:

- Bulk writes are dominated by core's per-batch projection clone.
- A git append costs about 2.2 ms against about 0.1 ms for sqlite.
- Git rebuild grows by about 0.4 ms per WAL commit.
- Reads and walks do not depend on the backend.

Other measurements, cited, not re-derived:

- **Rule engines:** [ADR 0007](adr/0007-appspec-rule-layer.md), first table.
- **Wasm compile probe:** [ADR 0010](adr/0010-embedding-architecture.md), "Wasm probe".
- **pim-node build times:** `crates/pim-node/README.md`, "Build times".
- **CLI per-call latency:** `skills/pim/README.md`, "Measurement".

## 6. Consolidated deferred list

Everything an ADR or the code marks as deferred, owed or not yet built. The follow-on plan
draws its scope from this list.

| # | Item | Status today | Source |
| :-- | :-- | :-- | :-- |
| D1 | `pim ready` reads the journal from a **JSONL file of iotas** (`--iotas`), not from the sqlite/git store the other commands use | done (plan-002): `ready` reads the resolved namespace of the store | [ADR 0012](adr/0012-cli-surface-and-journal-bindings.md) Decision |
| D2 | CLI default backend: commands default to `--db .pim/pim.db`. ADR 0006 makes git the project-local default, which needs repo discovery with a `.pim/pim.db` fallback, applied across the whole CLI | done (plan-002): one store open, `--store` → `.pim/pim.toml` → enclosing git repo → `.pim/pim.db` | [ADR 0012](adr/0012-cli-surface-and-journal-bindings.md) Decision |
| D3 | Copy-on-write or delta scratch projection in `Store::apply`. The per-batch clone dominates bulk writes | inferred lever, unmeasured per apply | [ADR 0006](adr/0006-storage-backends.md) Consequences |
| D4 | Multi-writer central benchmark (concurrent tenants on one sqlite file vs one bare repo); snapshot GC; sync fetch via gix (push still needs `git`) | deferred | [ADR 0006](adr/0006-storage-backends.md) Consequences |
| D5 | **Typed / ranged AppSpec props** (e.g. `prop_types = { confidence = "number[0,1]" }`), which closes P4 | owed | [ADR 0007](adr/0007-appspec-rule-layer.md) Decision, Consequences |
| D6 | **Rule-layer hook in `Store::apply`** + an optional ascent crate for P6–P9 and G1–G3, with the 27 probe fixtures as acceptance tests. Also a threshold-parameter mechanism (P8's 0.7) and the reject-vs-derive semantics question | deferred, gated on D14 | [ADR 0007](adr/0007-appspec-rule-layer.md) Decision, Consequences |
| D7 | **`pour_key = hash(loop node id, formula, resolved vars)`** for idempotent re-pour, plus a post-sync, level-triggered reconcile. The lowest `(lamport, replica)` wins and the rest are tombstoned. The reconcile also pours missed successors | **required** by ADR 0009 | [ADR 0009](adr/0009-gates-and-loops.md) Decision; [ADR 0008](adr/0008-formula-model.md) Deferred list |
| D8 | **Trigger firing on remote-originated closes.** Triggers never fire on iotas that arrive through `GitJournal::sync` + `rebuild`. Remote closes are handled only by the D7 reconcile, and concurrent closes duplicate until it exists | decided "never fires"; reconcile owed | [ADR 0009](adr/0009-gates-and-loops.md) Decision, Consequences (`trigger_concurrent_close_on_two_clones_duplicates_iteration`) |
| D9 | Declarative trigger binding (e.g. `[steps.on_close] repour = "loop-body"`). The CLI registers no triggers today | owed | [ADR 0009](adr/0009-gates-and-loops.md) Decision, Consequences |
| D10 | Formula grammar: `extends`, `expand`, `on_complete.for_each`, `loop.until/max`, `waits_for`, typed vars, `--attach`/vapor phase, step `assignee`/`notes`, `gh:*`/`mail` gates; `compose`/`advice` **avoided** | deferred | [ADR 0008](adr/0008-formula-model.md) Deferred list |
| D11 | **Wasm**: no runtime round-trip, no VFS choice. `wasm32-wasip1` sqlite needs a WASI sysroot. `pim-git` stays native-only | not supported; revisit on a DO/browser host | [ADR 0010](adr/0010-embedding-architecture.md) Decision, Consequences |
| D12 | Sidecar wrapper (HTTP or MCP over the envelope); npm and PyPI publishing | not built | [ADR 0010](adr/0010-embedding-architecture.md) Consequences |
| D13 | **Run the SPARQL provenance query in code before the RDF export is committed.** Use oxigraph 0.5.x over a synthetic `provenance.toml` journal, and record footprint, rebuild time per 10^5 events and the result rows. The RDF 1.2 export feature itself (reifier IRIs, SHACL Core shapes from AppSpec, PROV-O / P-Plan mapping) waits on this | gate; nothing executed yet | [ADR 0011](adr/0011-dsl-and-ontology-verdicts.md) Include, "R8" table |
| D14 | Datalog rule engine (ascent + BYODS). It needs a 10k/20k closure/readiness benchmark and a zero-copy BYODS prototype first | deferred | [ADR 0011](adr/0011-dsl-and-ontology-verdicts.md) Defer |
| D15 | Formula/execution language. It needs a written **formula-as-growth design** showing a loop and a partial application as unrolled traces. The `until` predicate (rules vs harness code), the hard-`max` question and trigger bindings in the DSL are open | deferred | [ADR 0011](adr/0011-dsl-and-ontology-verdicts.md) Defer; [ADR 0009](adr/0009-gates-and-loops.md) "What the DSL research must answer" |
| D16 | Scripting host (steel/rhai) for user-authored traversal; SHACL-SPARQL transition checks and SHACL-AF | deferred | [ADR 0011](adr/0011-dsl-and-ontology-verdicts.md) Defer |
| D17 | Projection lint (`pim doctor`-style) for journal content that a stricter AppSpec would now reject | owed; now feasible: nodes carry `app`/`app_hash` stamps, so `pim app lint <ns>` can diff a namespace against a newer spec | [ADR 0003](adr/0003-open-kind-and-appspec.md) Consequences; [ADR 0012](adr/0012-cli-surface-and-journal-bindings.md) Consequences |

**Dropped** ([ADR 0011](adr/0011-dsl-and-ontology-verdicts.md) Drop):

- runtime-editable rule engines (cozo, nemo, egglog);
- lisp-as-execution-model;
- OWL as a validation layer;
- Protégé authoring;
- the unqualified "SPARQL is the wrong shape" prior.

## Follow-on plan

**Objective (scoped).** Turn the plan-001 thin core into a usable agent-memory build without
reopening any accepted ADR:

1. **One store-backed CLI.** Every command, including `pim ready` (D1), reads and writes the
   same journal. The default backend follows ADR 0006: git project-local when inside a
   repository, `.pim/pim.db` otherwise, and sqlite for central (D2).
2. **Idempotent loops.** Implement `pour_key` stamping, the local skip and the post-sync
   reconcile from ADR 0009 (D7, D8). Add a declarative trigger binding so the CLI and the
   bindings install loop triggers from data (D9).
3. **Stronger static validation.** Add typed and ranged prop declarations to the AppSpec
   format (D5). Add the `Store::apply` rule-layer hook as an extension point with no engine
   behind it, keeping ADR 0007's pinned-acceptance tests (D6 hook only).
4. **Apply cost.** Replace the per-batch projection clone with a copy-on-write or delta
   scratch projection, and re-run the ADR 0006 benchmark to show the effect (D3).
5. **The R8 gate.** Run the provenance SPARQL query on oxigraph over a synthetic provenance
   journal and record the three numbers (D13). Commit the optional RDF export feature only if
   the query passes. Otherwise, write a superseding ADR.

**Out of scope** (each stays on the deferred list until its revisit condition is met):

- the ascent rule engine (D6, D14);
- a DSL or formula language (D15, D16);
- formula composition (D10);
- wasm (D11);
- the sidecar and publishing (D12);
- the multi-writer benchmark (D4).

**Done when:**

- `pim ready` gives the same answer from `--db` and `--git` stores as from today's JSONL
  fixture.
- A concurrent-close test on two clones converges to one iteration after sync + reconcile.
- A `confidence = "high"` write is rejected by the AppSpec.
- The ADR 0006 table is re-measured.
- The R8 numbers exist in an ADR.
