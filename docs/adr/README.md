# Architecture Decision Records

Decision records for pim. [plan-001](../plans/plan-001-james-dixson-c3af0a/plan.md)
established this series; later plans and operator-approved audit follow-ups add records or
amend existing decisions. A record is never deleted, only superseded. Partial supersession
names the affected provision and its replacement; historical measurements remain dated.

## Index

| Number | Title | Status | Date |
| :-- | :-- | :-- | :-- |
| [0000](0000-template.md) | Template | n/a | 2026-10-20 |
| [0001](0001-journal-is-truth.md) | The journal of iotas is the source of truth; the projection is disposable; Amendment 1 journal and indexed graph commit together in LadybugDB | accepted | 2026-10-20 (amended 2026-11-17) |
| [0002](0002-content-hash-ids-and-namespaces.md) | Content-hash node ids, a display prefix for humans, and a namespace on every iota; cross-namespace prohibition superseded by 0012 | accepted | 2026-10-20 (clarified 2026-10-25) |
| [0003](0003-open-kind-and-appspec.md) | Open node `kind` plus labels; memory apps are declarative AppSpecs validated at `apply` | accepted | 2026-10-20 (clarified 2026-10-25) |
| [0004](0004-first-class-edges.md) | Edges are first-class, carry `props`, are removed by tombstone, and blocking types are AppSpec-declared and cycle-checked at write | accepted | 2026-10-20 (clarified 2026-10-25) |
| [0005](0005-queries-in-rust-no-duckdb.md) | Queries run in Rust over the in-memory projection; DuckDB is dropped; SPARQL stays a research question; Amendment 1 reads go through a fallible graph-read boundary over LadybugDB | accepted | 2026-10-20 (amended 2026-11-17) |
| [0006](0006-storage-backends.md) | Storage backends: git by default for project-local memory, sqlite by default for central multi-tenant memory; Amendment 1 LadybugDB default store with per-store owners, SQLite retired | accepted | 2026-10-22 (clarified 2026-10-25, amended 2026-11-17) |
| [0007](0007-appspec-rule-layer.md) | The TOML AppSpec validator stays the only core rule layer; command-scoped checks are distinct; ascent (not rhai) if a rule layer is built | accepted | 2026-10-22 (clarified 2026-10-25) |
| [0008](0008-formula-model.md) | Formulas are a beads TOML subset poured by a public-API library function in one transactional apply; composition, typed vars and re-pour idempotency are deferred | accepted | 2026-10-22 |
| [0009](0009-gates-and-loops.md) | Loops are formula partials re-poured by a store trigger that fires only on local writes; no native loop construct | accepted | 2026-10-22 |
| [0010](0010-embedding-architecture.md) | Embedding order is CLI `--json` → napi-rs → pyo3; the fourth slot is a sidecar, not wasm; Amendment 1 git backend in the bindings | accepted | 2026-10-22 (amended 2026-10-25) |
| [0011](0011-dsl-and-ontology-verdicts.md) | DSL and ontology verdicts: Datalog-style queries and formula language deferred; OWL/SHACL/SPARQL is an optional export | accepted | 2026-10-22 |
| [0012](0012-cli-surface-and-journal-bindings.md) | CLI surface: `--store`/`--namespace`/`--app`, journal-resident AppSpec bindings in `_config`, generic verbs plus app verbs from `[[commands]]`; Amendment 1 built-in registry; Amendment 2 `pim-app` library crate | accepted | 2026-10-24 (amended 2026-10-25) |
| [0013](0013-external-references-and-resolution-boundary.md) | External references are pointers; resolution is explicit and outside journal processing | accepted | 2026-10-25 |

## Decision

Every record uses [0000-template.md](0000-template.md): the H2 sections `Context`, `Decision`,
`Consequences`, `Evidence`, in that order. `Evidence` cites finding lines as GFM links and
quotes the finding's own text; inferred claims are marked *inferred*. Status values:
`proposed`, `accepted`, `superseded by ADR NNNN`, `deprecated`.

The 2026-10-25 audit corrections do not decide the future
[lifecycle model](https://github.com/dixson3/pim/issues/7),
[gate semantics](https://github.com/dixson3/pim/issues/8), or
[binding-portability scope](https://github.com/dixson3/pim/issues/9).
ADR 0013's URI profile and resolver API are explicitly proposals, not implemented guarantees.
[Encryption plan-003](../plans/plan-003-james-dixson-8e42f8/plan.md) remains in scoping until
the data model and core primitives are solid; no cryptographic design is accepted here.
