---
type: Research Artifact
okf_spec: OKF-RESEARCH
---
# Cluster: rust-crates (RC)

Retrieval artifact for research question Q3. Source metadata lives in
`sources-rust-crates.json` (merged into `sources.json`). The local crate-landscape
finding is cited as [EX15](sources.md#ex15) from the execution-model cluster.

## Method

- Providers: `fetch_content` (answer mode) on GitHub READMEs and docs.rs crate pages;
  `web_search` for scryer's embedding PR and Ascent BYODS; the crates.io JSON API
  (`/api/v1/crates/<name>/versions`) via `curl` for authoritative license / version /
  `rust_version` fields.
- Failed: `https://rhai.rs/book/rust/register-fn.html` (404; used `rust/functions.html`);
  `https://knowsys.github.io/nemo-doc/` (JS-rendered, not extractable). docs.rs pages for
  `scryer_prolog::Machine` and `crepe` exposed only item names, not method bodies.
- Not found: any statement from steel, rhai, scryer, egglog, crepe, datafrog, or cozo that
  the engine can evaluate rules *in place* over host-owned data without copying. Only
  Ascent's BYODS documents such a mechanism (see RC2/RC3).

## [RC1](sources.md#rc1) [RC2](sources.md#rc2) [RC3](sources.md#rc3) Ascent and BYODS

- Compile-time Datalog embedded via proc macros; relations are struct fields.
  > "Ascent is a logic programming language (similar to Datalog) embedded in Rust via macros." [RC1](sources.md#rc1)
  > "Note that any type that implements `Clone + Eq + Hash` can be used as a relation column." [RC1](sources.md#rc1)
- BYODS lets a relation be backed by a host data structure through read/write traits.
  > "With BYODS, any relation in an Ascent program can be tagged with a data structure provider" [RC2](sources.md#rc2)
  > "The type returned by the `to_rel_index` function of this trait is used to read the relation data, and must implement `RelIndexRead` and `RelIndexReadAll` traits." [RC2](sources.md#rc2)
  > "In this approach, the user supplies a data structure which exposes an interface for fact enumeration; Horn clauses are then compiled to joins which perform tuple enumeration indirectly, via a concretization function." [RC3](sources.md#rc3)
  > "Our results show that Byods offers both improved algorithmic scalability (reduced time and/or space complexity) and runtimes competitive with state-of-the-art parallelizing Datalog solvers." [RC3](sources.md#rc3)
- Registry: ascent 0.8.1, 2026-08-29, MIT, rust_version 1.85 [RC14](sources.md#rc14).

## [RC4](sources.md#rc4) Steel

> "Steel is an embeddable scheme interpreter, with a standalone interpreter/REPL included as well. The language is implemented as a bytecode virtual machine. At the moment, it is mostly compliant with R5RS, only missing let-syntax support." [RC4](sources.md#rc4)
> "The API is relatively stable, however it may change at any time while pre 1.0. Care will be taken to keep things backwards compatible where possible." [RC4](sources.md#rc4)
> "Easy integration with native Rust functions and structs, either through embedding or via FFI." [RC4](sources.md#rc4)

- Registry: steel-core 0.8.3, 2026-08-20, MIT OR Apache-2.0 [RC14](sources.md#rc14).
- No statement on in-place access to host data: not found on page [RC4](sources.md#rc4).

## [RC5](sources.md#rc5) [RC6](sources.md#rc6) Rhai

> "Rhai is an embedded scripting language and evaluation engine for Rust that gives a safe and easy way to add scripting to any application." [RC6](sources.md#rc6)
> "To call these functions, they need to be registered via Engine::register_fn." [RC5](sources.md#rc5)
> "capturing a type wrapped in shared mutability (e.g. `Rc<RefCell<T>>`) allows a script to interact with the external environment through that shared type." [RC5](sources.md#rc5)
> "Freely pass Rust values into a script as variables/constants via an external Scope - all clonable Rust types are supported" [RC6](sources.md#rc6)
> "Minimum Rust version 1.66.0" [RC6](sources.md#rc6)

- Registry: rhai 1.26.1, 2026-09-10, MIT OR Apache-2.0, rust_version 1.66.0 [RC14](sources.md#rc14).
- Host-graph access is by registered functions/closures over shared handles, not by the
  engine reading the graph itself [RC5](sources.md#rc5).

## [RC7](sources.md#rc7) [RC8](sources.md#rc8) [RC9](sources.md#rc9) Scryer Prolog

> "An instance of Scryer Prolog. Created with `MachineBuilder::build`." [RC7](sources.md#rc7)
> "pub fn consult_module_string( &mut self, module_name: & str, program: impl Into< String>, )" [RC7](sources.md#rc7)
> "pub fn run_query(&mut self, query: impl Into< String>) -> QueryState<'_>" [RC7](sources.md#rc7)
> "These changes make it possible to run Prolog queries on a `Machine` instance in a 3rd-party crate that pulls-in Scryer as a library dependency, interfacing with the machine only with in-memory Strings." [RC8](sources.md#rc8)
> "The latest crates.io release can be significantly behind the version available in the git repository" [RC9](sources.md#rc9)

- Registry: scryer-prolog 0.10.0, 2025-09-27, BSD-3-Clause, rust_version 1.85 [RC14](sources.md#rc14).
- Data enters as consulted Prolog text (strings); no in-place host data access: not found
  on page [RC7](sources.md#rc7) [RC8](sources.md#rc8).

## [RC10](sources.md#rc10) egglog

> "The default path: write your sorts, functions, and rules as an egglog program and run it via `EGraph::parse_and_run_program`. Reach for `EGraph::update` only when you really need to do reads and writes from Rust (e.g. building rows from non-egglog data, integrating with a Rust-side data structure)." [RC10](sources.md#rc10)
> "For rules whose RHS needs Rust logic, use `prelude::rust_rule` / `prelude::rust_rule_full`. For new functions callable from egglog expressions, define a custom `Primitive` and register it with the matching `EGraph::add_*_primitive`" [RC10](sources.md#rc10)

- Registry: egglog 3.0.0, 2026-08-19, MIT [RC14](sources.md#rc14). Data is interned into the e-graph's
  tables; "building rows from non-egglog data" implies copying [RC10](sources.md#rc10).

## [RC11](sources.md#rc11) crepe

> "Crepe is a library that allows you to write declarative logic programs in Rust, with a Datalog-like syntax. It provides a procedural macro that generates efficient, safe code and interoperates seamlessly with Rust programs." [RC11](sources.md#rc11)

- Registry: crepe 0.2.0, 2025-12-14, MIT OR Apache-2.0 [RC14](sources.md#rc14).

## [RC12](sources.md#rc12) datafrog

> "A lightweight Datalog engine in Rust" [RC12](sources.md#rc12)
> "The types are mostly wrappers around `Vec<Tuple>` indicating sorted-ness, and the intent is that this code can be dropped in the middle of an otherwise normal Rust program, run to completion, and then the results extracted as vectors again." [RC12](sources.md#rc12)

- Registry: datafrog 2.0.1, 2019-01-02, Apache-2.0/MIT [RC14](sources.md#rc14) — last release almost
  eight years old, matching the local "STALE" assessment [EX15](sources.md#ex15).

## [RC13](sources.md#rc13) cozo (Rust crate)

> "This crate provides the core functionalities of CozoDB. It may be used to embed CozoDB in your application." [RC13](sources.md#rc13)
> "let db = DbInstance::new(\"mem\", \"\", Default::default()).unwrap();" [RC13](sources.md#rc13)
> "SimpleFixedRule — Simple wrapper for custom fixed rule. You have less control than implementing FixedRule directly, but implementation is simpler." [RC13](sources.md#rc13)
> "Storage — Swappable storage trait for Cozo's storage engine" [RC13](sources.md#rc13)

- Registry: cozo 0.7.6, 2023-12-11, MPL-2.0 [RC14](sources.md#rc14). A custom `Storage` impl is the only
  documented route to host-owned data; it must satisfy the MVCC transaction trait [RC13](sources.md#rc13).

## [RC14](sources.md#rc14) crates.io registry snapshot

- The crates.io `nemo` crate (0.2.1, 2015) is unrelated to knowsys/nemo; knowsys/nemo is
  git-only, as the local finding states [RC14](sources.md#rc14) [EX15](sources.md#ex15).

## Findings by question (Q3)

| Crate | Role | Latest (date) | License | MSRV | Embed API | External graph without copy? |
|:--|:--|:--|:--|:--|:--|:--|
| ascent | compile-time Datalog | 0.8.1 (2026-08-29) [RC14](sources.md#rc14) | MIT [RC14](sources.md#rc14) | 1.85 [RC14](sources.md#rc14) | `ascent!` macro, relation fields [RC1](sources.md#rc1) | Yes via BYODS traits [RC2](sources.md#rc2) [RC3](sources.md#rc3) |
| crepe | compile-time Datalog | 0.2.0 (2025-12-14) [RC14](sources.md#rc14) | MIT OR Apache-2.0 [RC14](sources.md#rc14) | n/a | `crepe!` macro [RC11](sources.md#rc11) | not found |
| datafrog | Datalog engine lib | 2.0.1 (2019-01-02) [RC14](sources.md#rc14) | Apache-2.0/MIT [RC14](sources.md#rc14) | n/a | `Relation`/`Variable`/`Iteration` [RC12](sources.md#rc12) | No — `Vec<Tuple>` copies [RC12](sources.md#rc12) |
| egglog | runtime Datalog+EqSat | 3.0.0 (2026-08-19) [RC14](sources.md#rc14) | MIT [RC14](sources.md#rc14) | n/a | `parse_and_run_program`, `update`, `rust_rule`, primitives [RC10](sources.md#rc10) | No — rows built from host data [RC10](sources.md#rc10) |
| cozo | runtime Datalog DB | 0.7.6 (2023-12-11) [RC14](sources.md#rc14) | MPL-2.0 [RC14](sources.md#rc14) | n/a | `DbInstance::run_script`, `FixedRule` [RC13](sources.md#rc13) | Only via custom `Storage` [RC13](sources.md#rc13) |
| nemo | runtime Datalog engine | git-only (crates.io name squatted) [RC14](sources.md#rc14) | MIT/Apache (local) [EX15](sources.md#ex15) | n/a | bindings [EN6](sources.md#en6) | not found |
| steel | Scheme | 0.8.3 (2026-08-20) [RC14](sources.md#rc14) | MIT OR Apache-2.0 [RC14](sources.md#rc14) | n/a | native fn/struct registration, FFI [RC4](sources.md#rc4) | via registered fns only [RC4](sources.md#rc4) |
| rhai | scripting | 1.26.1 (2026-09-10) [RC14](sources.md#rc14) | MIT OR Apache-2.0 [RC14](sources.md#rc14) | 1.66 [RC14](sources.md#rc14) | `Engine::register_fn`, `Scope` [RC5](sources.md#rc5) [RC6](sources.md#rc6) | via registered fns / shared handles [RC5](sources.md#rc5) |
| scryer-prolog | ISO Prolog | 0.10.0 (2025-09-27) [RC14](sources.md#rc14) | BSD-3-Clause [RC14](sources.md#rc14) | 1.85 [RC14](sources.md#rc14) | `MachineBuilder::build`, `consult_module_string`, `run_query` [RC7](sources.md#rc7) | No — facts consulted as text [RC8](sources.md#rc8) |

- Only Ascent documents evaluation over host-owned relation structures (BYODS), and it is
  compile-time: rules are fixed when the Rust crate is built [RC1](sources.md#rc1) [RC2](sources.md#rc2) [RC3](sources.md#rc3).
- Every runtime-loaded engine (egglog, cozo, scryer, nemo) takes data into its own store
  [RC10](sources.md#rc10) [RC13](sources.md#rc13) [RC8](sources.md#rc8); cozo's `Storage` trait is the only swappable backend [RC13](sources.md#rc13).
- Scripting hosts (steel, rhai) do not query the graph themselves; the host exposes
  traversal functions and the script calls them [RC4](sources.md#rc4) [RC5](sources.md#rc5).
- `[uncertain]` crepe's host-data model was not visible on its docs.rs page [RC11](sources.md#rc11).
