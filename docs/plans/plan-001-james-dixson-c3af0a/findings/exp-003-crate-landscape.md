---
type: Finding
okf_spec: OKF-PLAN
description: "Pure-Rust stack is viable: gix + rusqlite(bundled) + redb; rules via ascent (compile-time) or rhai/steel/scryer (interpreted); oxigraph in-memory Store works as SPARQL layer over an exported projection; sled/cozo/datafrog stale; horned-owl LGPL, uniffi/cozo MPL flagged; wasm is a sidecar target (gix not wasm-portable)."
plan: plan-001-james-dixson-c3af0a
experiment: EXP-003 (crate landscape, sizing input for EXP-002/005/007/008/009)
date: 2026-10-20
---
## Finding: Rust crate landscape for pim (sizing input for EXP-002/005/007/008/009)

### Approach Tested

Fetched crates.io API (`/api/v1/crates/<name>`) for ~65 crates — latest version, release date, license, `rust-version`; GitHub API for stars / `pushed_at` / archived flag on 35 repos; raw README / Cargo.toml fetches for grite, turso, oxigraph, scryer, nemo, steel, rudof, pydantic-core; one web search pass for scryer embedding, trealla bindings, pydantic+pyo3, oxigraph in-memory. No repo writes. All dates as of 2026-10-20. "Stale" = no crates.io release in >18 months (before 2025-04-20).

### Result

**1. Git object store** (measured)

| crate | ver | released | stars / pushed | license | MSRV | fit |
|---|---|---|---|---|---|---|
| gix | 0.89.0 | 2026-10-08 | 12.0k / 2026-10-20 | MIT OR Apache-2.0 | 1.88 | pure Rust; `gix-odb`/`gix-ref`/`gix-object` (all 2026-10-08) give direct blob write + ref transactions without a worktree |
| git2 | 0.21.0 | 2026-05-18 (crate meta touched 2026-10-06) | 2.1k / 2026-10-20 | MIT OR Apache-2.0 | – | libgit2 1.9.7 via `libgit2-sys 0.18.8`; `vendored-libgit2`/`vendored-openssl` needed for clean static links |

- **measured:** grite's `Cargo.toml`: `git2 = { version = "0.20", features = ["vendored-libgit2", "vendored-openssl"] }` and `sled = "0.34"`. grite uses **git2**, not gix, and uses sled as its KV.
- **inferred:** gix's ergonomics for "objects/refs as DB" are `repo.write_blob(bytes)` / `repo.write_object(tree)` and `repo.edit_reference(RefEdit{..})` (transactional ref edits); git2 equivalent is `odb.write(ObjectType::Blob, ..)` + `repo.reference(..)`. Both do the job; gix avoids a C build and OpenSSL. **uncorroborated** by a compile test in this experiment.

**2. Embedded SQL** (measured)

| crate | ver | released | stars / pushed | license | MSRV | fit |
|---|---|---|---|---|---|---|
| rusqlite | 0.40.2 | 2026-08-08 | 4.4k / 2026-10-18 | MIT | – | `bundled` feature; sync; best for project-local DB and a single-process central DB |
| sqlx / sqlx-sqlite | 0.9.0 | 2026-05-21 | 17.6k / 2026-10-16 | MIT OR Apache-2.0 | **1.94** | async, compile-time checked SQL; MSRV is aggressive; heavier dep tree |
| turso (turso_core) | 0.8.3 stable, 0.9.0-pre.1 | 2026-10-12 | 24.9k / 2026-10-20 | MIT | – | README: "runs in production… not yet reached 1.0… keep independent backups"; `limbo` crate (0.0.22, 2025-06) is the dead old name |
| libsql | 0.10.0 | 2026-10-13 | – | MIT | – | C-SQLite fork with sync/replication; alternative central-DB path |

**3. Embedded KV** (measured)

| crate | ver | released | stars / pushed | license | MSRV | verdict |
|---|---|---|---|---|---|---|
| redb | 4.4.0 | 2026-10-13 | 4.9k / 2026-10-18 | MIT OR Apache-2.0 | 1.90 | keep: ACID B-tree, pure Rust, active |
| fjall | 3.1.12 | 2026-10-03 | 2.4k / 2026-10-19 | MIT OR Apache-2.0 | 1.90 | keep as LSM option for write-heavy logs |
| sled | 0.34.7 stable (2021-09-12); 1.0.0-alpha.124 (2024-10) | last commit 2026-04-04 | 9.1k | MIT/Apache-2.0 | – | **STALE**: no stable release in 5 years, alpha stalled 2 years. Drop (note grite still depends on it) |

**4. Datalog / rule engines** (measured unless noted)

| crate | ver | released | stars / pushed | license | fit |
|---|---|---|---|---|---|
| ascent | 0.8.1 | 2026-08-29 | 591 / 2026-08-29 | MIT | proc-macro Datalog over Rust types; rules compiled at build time; lattices; good for static edge/transition rules |
| crepe | 0.2.0 | 2025-12-14 | 535 / 2025-12-14 | MIT OR Apache-2.0 | same model as ascent, smaller, less active |
| datafrog | 2.0.1 | 2019-01-02 (meta touched 2026-10-12) | 906 / 2026-08-19 | Apache-2.0/MIT | **STALE** release; engine only, no rule syntax |
| egglog | 3.0.0 | 2026-08-19 | 860 / 2026-10-20 | MIT | e-graphs + Datalog; runtime-loaded programs; overkill unless equality saturation needed |
| cozo | 0.7.6 | 2023-12-11 | 4.1k / last commit 2024-12-04 | **MPL-2.0** | **STALE** (34 months) and MPL file-level copyleft; not MIT-incompatible for linking but flag |
| nemo (knowsys/nemo) | not on crates.io (0.10.2-dev in repo) | – | 309 / 2026-10-20 | Apache-2.0 OR MIT | git-dependency only; runtime rule language; has Python bindings |

- **inferred:** ascent/crepe fit "allowed edges, state transitions, validations" when the rule set is fixed at compile time; cozo/nemo/egglog fit when rules must be user-editable at runtime. Only cozo offers a persisted graph+Datalog store, and it is unmaintained. Corroborated by two signals (crates.io date + GitHub commit date).

**5. Embeddable scripting / logic** (measured)

| crate | ver | released | stars / pushed | license | MSRV | embed API / Rust primitives |
|---|---|---|---|---|---|---|
| rhai | 1.26.1 | 2026-09-10 | 5.7k / 2026-10-17 | MIT OR Apache-2.0 | 1.66 | mature `Engine::register_fn`; 1.x stable |
| rune | 0.14.2 | 2026-05-22 | 2.3k / 2026-10-11 | MIT OR Apache-2.0 | 1.88 | `Module::function`; pre-1.0 but stable cadence |
| steel-core | 0.8.3 | 2026-08-20 | 2.6k / 2026-10-20 | MIT OR Apache-2.0 | – | Scheme; README: "API relatively stable, may change pre-1.0"; `register_fn` + FFI |
| koto | 0.16.1 | 2026-01-05 | 886 / 2026-08-06 | MIT | – | embed API present; small community |
| scryer-prolog | 0.10.0 | 2025-09-27 | 2.5k / 2026-09-19 | **BSD-3-Clause** | 1.85 | `MachineBuilder::build()`, `consult_module_string`, `run_query` → iterator of bindings; maintainers (issue #2885) call it usable but early; Rust-defined predicates via FFI only |
| trealla | no Rust crate (404 for trealla / trealla-rs / trealla-sys) | – | 392 / 2026-10-20 | MIT | C library; Go/JS bindings run via WASI; Rust would need hand FFI or wasmtime |
| canrun (miniKanren) | 0.5.0 | 2023-05-31 | 55 / 2025-03 | MIT/Apache-2.0 | 1.64 | **STALE**; toy-scale |

**6. RDF / SPARQL / OWL / SHACL** (measured)

| crate | ver | released | stars / pushed | license | MSRV | fit |
|---|---|---|---|---|---|---|
| oxigraph (+oxrdf, spargebra, oxrdfio) | 0.5.12 | 2026-10-18 | 2.0k / 2026-10-18 | MIT OR Apache-2.0 | 1.87 | SPARQL 1.1 Query/Update/Federated; `Store::new()` is in-memory, `Store::open` RocksDB; RDF 1.2 behind feature |
| sophia | 0.10.0 | 2026-05-19 | 331 / 2026-09-30 | **Apache-2.0 / CECILL-B** | – | generic RDF traits; no SPARQL engine |
| rio_turtle | 0.8.6 | 2026-04-11 | – | Apache-2.0 | 1.75 | parsers only; superseded by oxrdfio |
| shacl_validation / shacl_ast (rudof) | 0.2.12 / 0.2.9 | 2026-04-22 | 131 / 2026-10-20 | MIT OR Apache-2.0 | – | SHACL core validator, Rust lib + Python bindings; the `rudof` crate name (0.1.12, 2024) is the old umbrella |
| horned-owl | 4.0.0 | 2026-09-17 | 109 / 2026-10-19 | **LGPL-3.0** | 1.88 | OWL parsing/model; dynamic-link constraint under MIT; no reasoning |
| whelk (INCATools/whelk-rs) | 0.2.0 | 2026-08-24 | 23 / 2026-06-29 | MIT OR Apache-2.0 | 1.85 | OWL EL reasoner; 16 downloads; research-grade |

- **measured:** oxigraph README shows `Store::new()` + `SparqlEvaluator::new()` — yes, it works as an in-process query layer over an exported projection loaded from Turtle/N-Quads.

**7. Embedding Rust in TS/Node and Python** (measured)

| crate | ver | released | stars / pushed | license | MSRV | note |
|---|---|---|---|---|---|---|
| napi | 3.14.2 | 2026-10-06 | 8.0k / 2026-10-20 | MIT | 1.88 | prebuilt-binary workflow; de facto Node choice |
| neon | 1.1.2 | 2026-10-02 | 8.4k / 2026-10-02 | MIT/Apache-2.0 | – | stable 1.x; fewer CI templates than napi |
| wasm-bindgen | 0.2.129 | 2026-09-25 | – | MIT OR Apache-2.0 | 1.81 | needs `sqlite-wasm-rs` 0.6.2 (2026-10-20, MIT) for SQLite; gix is not wasm-portable (fs/mmap) |
| uniffi | 0.32.2 | 2026-09-23 | 5.0k / 2026-10-16 | **MPL-2.0** | – | Python/Kotlin/Swift; no first-class Node |
| pyo3 | 0.30.1 | 2026-10-14 | 16.3k / 2026-10-18 | MIT OR Apache-2.0 | 1.85 | — |
| maturin | 1.15.0 | 2026-08-24 | – | MIT OR Apache-2.0 | 1.89 | — |

- **measured:** pydantic-core `main` Cargo.toml pins `pyo3 = "0.26"`. **inferred:** pydantic cannot share pyo3 types with a 0.30 extension; wrap `#[pyclass]` objects in pydantic via `model_validate` on plain dicts/`__dict__` or custom `__get_pydantic_core_schema__`, not direct subclassing. `pyo3-pydantic` exists only as a git crate (serde round-trip). **uncorroborated** for the specific 0.30 incompatibility beyond the version pins.
- **inferred:** rusqlite `bundled` + gix link cleanly under napi and pyo3 (both are plain cdylib builds; bundled SQLite is a C file compiled by `cc`; gix is pure Rust). git2 with `vendored-openssl` also links but adds OpenSSL build time. **uncorroborated** — no build executed here.

**8. CLI** (measured): clap 4.6.7 (2026-09-14, MIT OR Apache-2.0, MSRV 1.85), clap_complete 4.6.11 (2026-09-15), clap_mangen 0.3.3 (2026-08-12). No dedicated JSON-output-convention crate found; conventional stack is `serde_json` 1.0.154 + `tabled` 0.22.0 (2026-09-05, MIT) for human output. `clio` 0.3.5 (2023-12) is stale; `miette` 7.6.0 (2025-04-27) is near the 18-month line.

### Implications for Plan

- Pure-Rust stack (gix + rusqlite bundled + redb) is viable for every binding target except wasm, where gix drops out and SQLite needs `sqlite-wasm-rs`. Treat wasm as a sidecar target, not a primary.
- Following grite's git2+sled choice would import a stale KV; grite-compatibility does not require the same libraries, only the same object/ref layout.
- No maintained embedded "graph + Datalog store" exists; the rule layer must sit over SQL/RDF, with rules either compiled (ascent) or interpreted (rhai/steel/scryer).
- License flags for MIT project: horned-owl (LGPL-3.0), uniffi and cozo (MPL-2.0), sophia (CECILL-B dual), scryer (BSD-3, compatible).
- MSRV: sqlx 0.9 requires 1.94; rusqlite_migration 1.95. Everything else ≤1.90.

### Recommendations

| category | default | fallback | basis |
|---|---|---|---|
| 1 git store | gix 0.89 | git2 0.21 (vendored) | measured currency; inferred ergonomics |
| 2 embedded SQL | rusqlite 0.40 `bundled` (project-local and central) | sqlx-sqlite 0.9 if async/central server needed; turso only after 1.0 | measured |
| 3 KV | redb 4.4 | fjall 3.1; drop sled | measured |
| 4 rules | ascent 0.8 (compile-time rules over graph edges) | egglog 3.0 or nemo (git) for runtime-loaded rules; drop cozo | measured dates; inferred fit |
| 5 scripting | rhai 1.26 (stable embed, register_fn) | steel 0.8 if Lisp is a requirement; scryer 0.10 for Prolog, accepting pre-1.0 API | measured |
| 6 RDF | oxigraph 0.5 in-memory Store over an exported projection; shacl_validation 0.2 for shapes | sophia for trait-level RDF; avoid horned-owl under MIT; whelk if EL reasoning needed | measured |
| 7 bindings | napi 3.x (Node) + pyo3 0.30/maturin 1.15 (Python); pydantic via dict/schema adapter | neon 1.1; uniffi only for Swift/Kotlin | measured versions; inferred link behaviour (uncorroborated) |
| 8 CLI | clap 4.6 + clap_complete + serde_json `--json` flag | tabled for tables | measured |

Follow-up experiment: a 20-line crate that depends on gix + rusqlite(bundled) and builds as napi cdylib and pyo3 cdylib, to convert the two uncorroborated link inferences into measurements.
