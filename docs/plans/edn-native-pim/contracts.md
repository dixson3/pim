---
type: Contract
phase: P0
bead: pim-pan.1
plan: docs/plans/edn-native-pim/plan.md
status: P0 accepted by controller 2026-11-15 (see evidence/P0.md)
created: 2026-11-15
author: James Dixson
---

# PIM EDN contracts (P0)

This document settles the plan's "Contracts to settle in P0" table, one section per row (C1–C13).
It also gives the envelope grammar (§G), the normative definition lowering (§L), the diagnostics
contract (§D), ADR compatibility (§ADR), the AppSpec v2 disposition (§V2), the issue impact map
(§I), the Momotron inventory (§M), blocked decisions (§B) and per-phase constraints (§H).
Companion files: [parser-selection.md](parser-selection.md), [fixture-matrix.md](fixture-matrix.md),
[fixtures/](fixtures/), [probes/](probes/).

**Status labels** (each decision has exactly one):

- **accepted**: already true under an accepted ADR or current code (cited).
- **P0-decided**: an ordinary scoped implementation choice made here. It changes no accepted
  semantics.
- **proposed-ADR-change**: would change or extend accepted semantics. It needs operator/ADR
  disposition and must not be implemented as if accepted.
- **blocked**: an exact decision is still needed (§B lists the question and who decides).

External proposals keep their real status: AppSpec v2 (`pim-gmi`, GitHub #50,
`docs/proposals/appspec-as-graph-journal-write-view-read.md`) is a **draft proposal**. The process
execution profile in C12 is a **proposal** for B-5. Neither is accepted here.

**Baseline.** Checkout `main` at `be4c089` (the controller's handoff commit on top of launch
baseline `0c42637`; planning baseline `46dddcc`), clean apart from an untracked `.pi/`. This
contract work changed no production source and no Momotron file. Momotron was read-only at
`aa14026`; that repository has **no `AGENTS.md`** (checked `ls -a` and `git ls-files`), so only
the source files cited in §M were read.

---

## K. Current capabilities and known failures (evidence for every contract below)

| # | Fact | Source |
| :-- | :-- | :-- |
| K-1 | `MemoryJournal` appends per namespace, never deduplicates and is `Clone`. The `Journal` trait is `append`/`replay`/`namespaces` only. | `crates/pim-core/src/journal.rs:11-22`, `:32-78` |
| K-2 | `Store::apply(ns, muts)` is atomic for **one namespace**. It validates each iota on a scratch projection and appends only after the whole batch passes. On error the journal, projection and clock are unchanged. | `crates/pim-core/src/store.rs:277-334`; ADR 0001 |
| K-3 | `predict_create_ids` is exact only if the predicted batch is the next write to that store. | `store.rs:328-352` |
| K-4 | There is **no public verbatim-iota restore API** on `Store`. Old iotas can enter only through `Journal::append` directly or git sync union (`crates/pim-git/src/sync.rs:99`). `Store::apply` always re-stamps and re-derives ids (`store.rs:354-395`). | as cited |
| K-5 | `AppSpec` decoding is closed (`#[serde(deny_unknown_fields)]` on the root). Any new section is an AppSpec format change. | `crates/pim-core/src/appspec.rs:343-345` |
| K-6 | Readiness is a Rust fold over the spec's edge roles. Under the issue app, **epics are ready** (only `gate` is excluded). | `appspec/readiness.rs:134`; `apps/issue.toml`; measured by the oracle below |
| K-7 | `pim-app`'s `Opened` has only `Sqlite` and `Git` variants. App verbs (`claim`, `close`, builtin `ready`) run through `Context`, so there is **no app dispatch over `Store<MemoryJournal>` today**. | `crates/pim-app/src/store.rs:334-339`; `appcmd.rs:239` |
| K-8 | App binding: `_config` `appspec` nodes carry props `name`, `version`, `toml`, `hash` (blake2b-256 hex of the exact bytes). `binding` nodes carry `namespace`, `appspec`, `active`. Creates are stamped `app`/`app_hash`. The shipped issue spec hash is `6756aa8d567d2049980ecea6f36a0fbf49f063c389c4d65b9be31804c86664c5`. | `crates/pim-app/src/config.rs:91`, `:356-385`, `:504-532`, `:567-590`; ADR 0012 |
| K-9 | **No edge payload update.** `Op` has no edge-set operation, and replacing an edge means a new `EdgeId`. #28 accepted stable edge-instance identity as a direction; it is not implemented. | `crates/pim-core/src/model.rs:111-172`; ADR 0004 audit; GitHub #28 |
| K-10 | SQLite rejects a duplicate `(ns, lamport, replica)` as a conflict. `SqliteJournal::in_memory()` exists. | `crates/pim-sqlite/src/lib.rs:204`, `:275`, test `duplicate_key_is_conflict` `:436` |
| K-11 | Known defects: D22/#22 (corrupt snapshot is fatal although the WAL is intact, measured). #47/`pim-mmz` (the low-level facade envelope silently drops unknown keys). Only the narrow `safe-opening-identity` profile (D17/D18/D21) is certified, not whole current-format safety. | `docs/regression/coverage.md:53-56`, `:93-107`; bead `pim-mmz` |
| K-12 | Separately opened handles have **no writer coordination**: each validates against its own in-memory projection, so two processes can both pass `assignee_set_to_other` and both append. *Inferred from code, not measured.* | `store.rs:277-334`; `appcmd.rs:331` |
| K-13 | **Measured:** the same lowering applied to two fresh stores with the **same replica id** yields **identical** node ids (`at` is excluded from identity). A different replica yields different ids. Parallel identical edges get distinct ids. A cycle or unknown kind rejects the whole batch with the journal unchanged. | [probes/issue-plan-oracle/output.txt](probes/issue-plan-oracle/output.txt) |
| K-15 | **Measured: number text behaviour in this workspace.** `serde_json` 1.0.154 is unified with features `default`/`std`/`alloc` only (`cargo tree -e features -i serde_json --workspace`), so `float_roundtrip` and `arbitrary_precision` are **off**. `canonical_json` prints floats with `serde_json`'s shortest round-trip formatter: `1.0`, `-0.0`, `0.1`, `1000000000000000.0` (1e15), `1e+16`, `1e+300`, `5e-324`, `1.5e-7`. Every float text contains `.` or `e`. Integers print as plain digits (`-9223372036854775808`, `18446744073709551615`). Re-reading that text with std `str::parse::<f64>` is bit-exact for 2,000,000 random finite f64 values. With `serde_json`'s **default** parser, **593,418 of 2,000,000** were not bit-exact (first: `1.0715660391465826e-75`). With `float_roundtrip` enabled: 0. Consequence: any backend path that decodes stored iota JSON with `serde_json` can change a hard-to-parse float by one ULP, so its recomputed canonical bytes, digest or derived id can differ. This is a pre-existing risk, not caused by EDN (B-10). | [probes/number-roundtrip/output.txt](probes/number-roundtrip/output.txt), [output-float_roundtrip.txt](probes/number-roundtrip/output-float_roundtrip.txt); `Cargo.lock` `serde_json 1.0.154` |
| K-14 | Formula pour is the precedent for public-API lowering: creates first, `predict_create_ids`, one transactional apply, `id_mapping`. A step name is a label, not a key. | `crates/pim-formula/src/pour.rs:15-33`, `:244`; ADR 0002(b), ADR 0008 |

---

## C1. EDN profile

| ID | Decision | Status | Source |
| :-- | :-- | :-- | :-- |
| C1.1 | A PIM document is UTF-8 text without a BOM (`invalid_encoding`). It holds **exactly one** top-level form `(pim HEADER BODY...)`, with optional whitespace, commas and comments around it. A second top-level form is `extra_top_level_form`. Valid EDN with any other top-level form is `not_pim_document`. | P0-decided | plan.md §Proposed language shape |
| C1.2 | Admitted EDN constructs: lists (declarations only), vectors, maps, strings, keywords, symbols, integers, floats, `true`/`false`/`nil`, `;` comments, `,` whitespace and `#_` discards. | P0-decided | — |
| C1.3 | Constructs recognized and **refused** with `unsupported_construct` (detail names the construct): sets `#{}`, characters `\c`, every tagged literal (including `#inst`, `#uuid` and `#pim/...`), `N`/`M`-suffixed numbers, and lists in value position. These are valid EDN, but they have no exact JSON property mapping in v1. | P0-decided | parser-selection.md |
| C1.4 | **Stricter than EDN** (rejected at the syntax layer as `invalid_token`, even where some generic readers accept them): symbols or keywords containing `:` or `#` after the first character; `::kw`; `#:ns{}`; Clojure reader macros `'`, `@`, `` ` ``, `^` and `~`; `#"re"`; `#(...)`; leading-zero integers (`007`); `0x..`; ratios. Only the `\t \r \n \\ \"` and `\uXXXX` escapes are allowed. A lone surrogate is `invalid_escape`. | P0-decided | parser-selection.md probe |
| C1.5 | **Duplicate map keys** and **duplicate set elements** are errors (`duplicate_map_key`, `duplicate_set_element`), never last-wins. The diagnostic points at the second occurrence. | P0-decided (EDN spec) | probe: `mentat_edn`/`umol-edn` silently collapse |
| C1.6 | **Value mapping** (definition property values map to `serde_json::Value`): `nil`→`null`; booleans→bool; string→string; **integer** must fit i64→JSON integer (else `integer_out_of_range`; never wrap, widen or convert to float); **float**→finite f64, correctly rounded (`1e999` is `float_out_of_range`, never ±inf; NaN/Inf cannot be written); **keyword value**→string (`:open`→`"open"`, `:a/b`→`"a/b"`); vector→array; map→object. **Symbols in values** are `symbol_in_value`, because references are declarations, not data. | P0-decided | `pim-core` `Props` = `BTreeMap<String, serde_json::Value>` (`model.rs:12`) |
| C1.7 | **Property keys** are keywords (`:title`→`"title"`, `:a/b`→`"a/b"`) or strings, copied verbatim. **No case conversion is ever applied** (`:min_sources` stays `min_sources`). Two keys that map to the same JSON key are `duplicate_property_key`. | P0-decided | — |
| C1.8 | Canonical **printing** of values (for semantic form and canonical export): object keys sorted; a key that is a valid simple keyword prints as a keyword, otherwise as a string; strings are raw UTF-8 with only `"` `\` and C0 controls escaped (`\t \r \n` named, others `\uXXXX`). Formatting never changes the JSON value. | P0-decided | — |
| C1.8a | **Number text (exact).** An EDN float is printed as **exactly the text `pim_core::model::canonical_json` emits for that f64** (serde_json's shortest round-trip formatter, K-15). An integral float keeps `.0` (`1.0`, `1000000000000000.0`). `-0.0` keeps its sign. Exponent form is `e+NNN` / `e-NNN` (`1e+16`, `1e+300`, `5e-324`), which is valid EDN (`ex` may be `e+`). That text always contains `.` or `e`, so it re-reads as a float, never as an integer. An EDN integer is plain digits with an optional `-`. The lexer parses the signed text straight into i64, so `-9223372036854775808` is accepted. The JSON number kind is preserved: integer↔integer, float↔float, and a float is never turned into an integer or the reverse. | P0-decided | K-15 |
| C1.8b | **Number reading.** EDN float text is converted with std `str::parse::<f64>` (correctly rounded; 0 mismatches measured) and wrapped with `serde_json::Number::from_f64`. Integers use `Value::from(i64)`. **Never** build a `serde_json::Value` by rendering JSON text and re-parsing it with `serde_json`'s default parser (K-15). Consequently, for every representable value (all finite f64, i64, `null`, booleans, strings, arrays, objects), EDN print → EDN read → `canonical_json` is the identity on bytes. Representing u64 above `i64::MAX` is refused (C11.6). | P0-decided | K-15 |
| C1.9 | Multiline strings with literal newlines are allowed and preserved exactly. | P0-decided | EDN spec |
| C1.10 | Limits: input ≤ 16 MiB (`size_limit_exceeded`); nesting depth ≤ 128 (`depth_limit_exceeded`). The reader is iterative and must not panic or overflow the stack on any input, including 100,000-deep nesting and every truncation of a valid fixture. | P0-decided | probe: `edn-format` aborted at 10k; `clojure-reader` owned conversion aborted at 100k |
| C1.11 | No evaluation. Parenthesized forms are inert data. Reading never runs code, never resolves a reference, never reads another file and never touches the network. There are no reader-tag handlers. | accepted | ADR 0011 (drops Lisp-as-execution-model); ADR 0013 |

## C2. Parser and source model

| ID | Decision | Status | Source |
| :-- | :-- | :-- | :-- |
| C2.1 | Own minimal iterative reader in new crate `crates/pim-document` (`syntax` module). `edn-format =3.3.0` is a dev-only differential oracle. | P0-decided | [parser-selection.md](parser-selection.md) |
| C2.2 | Lossless CST: every node has a byte span plus 1-based line and column (columns count Unicode scalar values). Comments, whitespace, commas and `#_` discards are trivia attached to the following node or to the closing delimiter. `print(parse(x)) == x` byte-for-byte for every accepted input. | P0-decided | plan.md P1 |
| C2.3 | Four layers, kept separate (plan P1): **syntax** (CST) → **declarations** (typed forms with spans) → **resolved graph input** (aliases resolved, app vocabulary applied, values as JSON) → **mutation plan** (`Vec<pim_core::Mutation>` plus alias→index). Semantic canonicalization (§L.5) operates on the resolved graph input. Formatting operates on the CST. Runtime ids appear only at apply time. | P0-decided | plan.md P1 |
| C2.4 | The reader accepts sets, characters, tags and `N`/`M` numbers into the CST, so it can report exact `unsupported_construct` diagnostics (C1.3) instead of generic syntax errors. | P0-decided | — |

## C3. Vocabulary

| ID | Decision | Status | Source |
| :-- | :-- | :-- | :-- |
| C3.1 | **Structural forms**: `pim` (envelope), `namespace` (definition body), `app` (app-definition body, P5), `instance`/`journal`/`event`/`end` (instance body, P3), `process` (scope form, process app only, C12). | P0-decided | §G |
| C3.2 | **Generic forms**, always available in a namespace body: `(node ALIAS KIND PROPS?)`; `(edge ALIAS TYPE FROM TO PROPS?)`, with literal direction FROM→TO; `(label TARGET "text")`; `(ref TARGET REFKIND "locator" OPTS?)`. KIND and TYPE are keywords or strings. REFKIND ∈ `:url :path :node :commit :blob` or `{:custom "name"}`. OPTS is `{:role "..."}`. Refs have no alias in v1: a ref is identified by (target, kind, locator, role), and an exact duplicate is `duplicate_declaration`. No `comment` form: comments are history, not definition. | P0-decided | `model.rs:25-61` (`RefKind`, `ExternalRef`) |
| C3.3 | **App-derived forms**: every kind declared by the bound AppSpec whose name is a valid PIM symbol becomes `(KIND ALIAS PROPS?)`. Every declared edge type becomes `(TYPE ALIAS FROM TO PROPS?)` with literal direction. Issue app: `task`, `epic`, `gate`, `blocks`, `parent-child`, `waits-for`, `discovered-from`, `related`. | P0-decided | `apps/issue.toml` |
| C3.4 | **App alias forms** (P1–P4: a built-in data table for app name `issue`; later per B-3): `issue` = node kind `task`; `(depends-on ALIAS DEPENDENT PREREQUISITE PROPS?)` = `blocks` DEPENDENT→PREREQUISITE; `(contains ALIAS CONTAINER MEMBER PROPS?)` = `parent-child` **MEMBER→CONTAINER**. Direction follows the issue app's documented convention (the edge is written on the dependent/child; `apps/issue.toml` header). An alias entry is pure data (form name, target kind or type, argument roles, from/to mapping). It cannot introduce validation or code. | P0-decided | `apps/issue.toml:7-10`; ADR 0012 (`bd dep add` direction) |
| C3.5 | On app resolution, the alias table is checked against the resolved spec: every target kind or edge type must be declared (`vocabulary_mismatch`). Structural, generic, app-derived and alias names must be pairwise disjoint (`form_name_collision`). Both are app-resolution errors, raised before any declaration is read. An app that declares a **label set named `pim-alias`** would make core validate the alias carrier labels as set values (`appspec.rs:72-76`), so it is refused at app resolution with `reserved_label_set` (A-01). | P0-decided | `crates/pim-core/src/appspec.rs:72-76` |
| C3.6 | An unknown head symbol is `unknown_form`. A known BPMN construct outside the process profile is `unsupported_bpmn_construct` (C12). A wrong argument count is `bad_arity`. A wrong argument type (for example a string where an alias is required) is `bad_argument`. A form outside its permitted parent (for example `process` under the issue app, or `node` at document top level) is `form_not_allowed_here`. | P0-decided | — |
| C3.7 | Prop constraints come only from the AppSpec, at apply (`missing_required_prop` and the other rule ids are passed through). The document layer constrains only **reserved** keys: create props `app` and `app_hash` (ADR 0012), and the alias carriers `pim-alias` (edge prop) and the label prefix `pim-alias:` (C4.2). Writing them is `reserved_property`. | accepted (stamps) / P0-decided (alias carriers) | ADR 0012 *Stamping* |
| C3.8 | App command forms are data. Loading a document never runs an app command, builtin, gate command or executor. Executor and check maps (`argv` vectors) are inert props. | accepted | ADR 0011, ADR 0013; plan.md P3 ("No subprocess or agent launches from parse/import") |

## C4. Identity

| ID | Decision | Status | Source |
| :-- | :-- | :-- | :-- |
| C4.1 | Runtime ids are unchanged: `NodeId`/`EdgeId`/`RefId` = sha256 of the canonical birth iota (`at` excluded). Machine output uses full hex; the 12-hex short form is display only. | accepted | ADR 0002; `model.rs:340-369` |
| C4.2 | **Source aliases are not ids.** A node's qualified alias is persisted as a label `pim-alias:<qualified-alias>`, added by `LabelAdd` in the instantiate batch. This follows ADR 0002(b): a formula step name is a label, not a key. An edge's alias is persisted as edge prop `"pim-alias"` at `EdgeAdd`. Both live in the journal, so they survive SQLite/Git freezing without new storage. | P0-decided | ADR 0002(b); oracle |
| C4.3 | The alias→id map is **derived** by folding labels and edge props. It is never stored separately, never authoritative and never written to an instance document. Two live (non-tombstoned) entities with the same alias in one namespace give `ambiguous_alias` when used or exported. In v1, generic writes can still remove or forge `pim-alias:` labels (protection is B-8). | P0-decided | — |
| C4.4 | Four different hashes, never conflated: **source hash** = sha256 of the exact file bytes; **semantic hash** = sha256 of canonical JSON of the semantic form (§L.5); **app identity** = (name, blake2b-256 hex of the spec document bytes) per ADR 0012; **birth-event ids** per C4.1. | P0-decided (sha256 reuses `canonical_json`, `model.rs:369`) | ADR 0012 *`_config`* |
| C4.5 | **Parallel edges** stay distinct: each edge declaration has its own alias and therefore its own `EdgeAdd`, so two edges with equal type, endpoints and props still have different `EdgeId`s (measured, K-13). | accepted (ADR 0004) / P0-decided (alias rule) | oracle |
| C4.6 | Changing a node prop is a `Set` on the same `NodeId` (measured). Node kind, alias and app stamps are immutable. Edge type and endpoints are immutable (ADR 0004; #28). **Edge props are immutable until #28 (H1) delivers payload updates**: an edit is refused with `edge_payload_update_unsupported`, never done as remove-and-re-add under the same alias. | accepted / P0-decided | ADR 0004 audit; #28 |
| C4.7 | **Replica per writer session.** `instantiate` and every `resume` writer session use a fresh replica id (`pim-doc-<uuid-v4>`) unless the caller injects one (tests; sketch S-02 shows the placeholder `pim-doc-<uuid-v4>`). Reason: same replica plus identical content gives identical ids (K-13). Two copies of an instance resumed elsewhere must never mint the same `(lamport, replica)` with different content. | P0-decided | K-13; K-10 |
| C4.8 | Determinism: identical semantic form, replica, actor, app binding and an empty destination give identical ids, because lowering order is canonical (§L.3) and `at` is excluded. Independent instantiations are not required to share ids, and by C4.7 they do not by default. | P0-decided | plan.md P2 ("without requiring equal birth IDs") |
| C4.9 | Namespace names follow existing rules (`pim_git::validate_namespace`, `_config` reserved). A namespace symbol in a document is the runtime namespace name verbatim. | accepted | `config.rs:386-394` |

## C5. Roles and operations

| ID | Decision | Status | Source |
| :-- | :-- | :-- | :-- |
| C5.1 | `:role` is mandatory and never inferred. There are three roles. **`:definition`** is reusable authored intent (one `namespace` body in v1). **`:app-definition`** is an AppSpec authored in EDN (P5). **`:instance`** is a machine-written runtime journal export (P3/P4). | P0-decided | plan.md decisions |
| C5.2 | Library operations (names are the contract; CLI spellings are decided in P3): `validate(doc, catalog)` works on any role. `instantiate(definition, catalog, {replica?, actor}) → Instance` targets a fresh in-memory store (P2). `resume(instance_doc) → Instance` (P3). `update(instance, definition')` applies an alias-keyed diff limited to C8.2 (P3). `export_instance(instance) → :instance` (P3). `export_definition(instance) → :definition` is a projection snapshot with no history and no ids, and instantiates as a **new** instance (P3). `freeze(instance, sqlite_path)` / `restore(...)` arrive in P4. `import_app(app_definition)` arrives in P5. | P0-decided | plan.md P2-P5 |
| C5.3 | Passing the wrong role to an operation is `role_mismatch` (for example `instantiate(:instance)`, or `resume(:definition)`). | P0-decided | fixture N-39 |
| C5.4 | **No silent duplication or overwrite.** `instantiate` always creates a new instance into an empty destination, and refuses a non-empty one with `destination_not_empty`. A definition is never "re-imported into" an instance. `update` requires the instance's recorded definition `:id` to equal the new definition's `:id` (`lineage_mismatch`). Resuming the same instance document twice gives two writer sessions with different replica ids. That is a fork, not a duplicate import (C10.6). | P0-decided | plan.md Roles row |

## C6. App resolution

| ID | Decision | Status | Source |
| :-- | :-- | :-- | :-- |
| C6.1 | The namespace header is `{:app NAME}` with optional `:app_hash "<64 hex>"`. `:app` is required (`app_required`): no document uses generic unbound mode. A pinned hash must be the full 64 hex digits (`invalid_app_hash` otherwise) and must equal the resolved document's hash exactly (`app_hash_mismatch`). | P0-decided | ADR 0012 (`--app NAME[@HASH]`) |
| C6.2 | **Closed resolution sources, in order:** (1) on resume/update, the app already bound in the instance's own `_config` closure; (2) the **caller-supplied catalog**: the embedded shipped apps (`issue`, `guidance`, `provenance`, kept byte-equal to `apps/*.toml`) plus app documents whose **bytes** the caller passes explicitly. A document cannot name a path or URL (`app_locator_unsupported`). Loading never reads files or the network to find an app. | P0-decided | ADR 0013; plan.md App resolution row |
| C6.3 | No hash pin: use the single catalog entry with that name. Several entries with that name and different hashes: `app_ambiguous`. None: `app_unresolved`. | P0-decided | `config.rs:290-309` (`find_spec` analogue) |
| C6.4 | **Pinning.** Instantiate writes the resolved spec into the instance's `_config` with the existing `import_spec` + `bind` (props in K-8), then stamps every create with `app`/`app_hash` through the existing `stamp_props`. The instance reopens with exactly that spec. A newer catalog version never reinterprets a resumed instance (C6.2 order). | accepted (mechanism) / P0-decided (use) | `config.rs:356`, `:504`, `:567` |
| C6.5 | **Dependency closure (v1)** = {the bound app document, the built-in `_config` spec}. One app per namespace. No cross-namespace or cross-app references (`unresolved_reference`; deferred). An instance missing its closure is `incomplete_closure` (C11). | P0-decided | ADR 0012 (Store carries one spec) |
| C6.6 | **Inline versus referenced app definitions.** A `:definition` document never embeds an app. An `:app-definition` is a separate document passed in the catalog (P5). An `:instance` carries its app inside its `_config` journal (C11), so it is self-contained. | P0-decided | — |
| C6.7 | How an EDN app-definition is stored and hashed: Option A (default, no ADR change) compiles it to canonical TOML and imports that. Options B and C need decisions (B-4). | P0-decided default + blocked alternatives | §B B-4 |

## C7. Authority

| ID | Decision | Status | Source |
| :-- | :-- | :-- | :-- |
| C7.1 | A definition document is authoritative for authored intent. An instance's journal is authoritative for runtime facts. Every projection, ready list, rendering and definition snapshot is derived and rebuildable. | accepted (ADR 0001) / P0-decided (document mapping) | ADR 0001 |
| C7.2 | **One file per instance**: a single `.edn` document with `:role :instance`. Its `journal` sections hold the only authority (C11.1). It carries no projection, no alias table, no JSON sidecar and no derived state. It is not a declared bundle of several files. | P0-decided | plan.md Authority row |
| C7.3 | The commit boundary is replacement of that one file (C10.1). `_config` and the user namespace commit together, so the instance is atomic at file level although `Store::apply` is per namespace. | P0-decided | — |
| C7.4 | Operations never modify the definition source file. It changes only through an explicit `edit` (C8.5). | P0-decided | plan.md P3 |
| C7.5 | After P4 `freeze`/`restore`, the SQLite store is the authority for that instance. The source EDN instance file stays byte-unchanged but is no longer authoritative. Continuing to write both forks the instance (distinct replicas by C4.7). Merging forks is not offered in v1. | P0-decided | ADR 0006 |

## C8. Editing

| ID | Decision | Status | Source |
| :-- | :-- | :-- | :-- |
| C8.1 | Runtime operations on an instance (P3): `ready` through the app's enabled `readiness` builtin; `claim`, `close` (complete) and `reopen` through the issue app's `[[commands]]`; set/unset of non-reserved node props; label add/remove. All of them go through the existing app dispatch (`pim-app`), so app rules apply (`refuse_if`, transitions). | P0-decided (uses accepted ADR 0012 mechanisms) | `apps/issue.toml` `[[commands]]`; ADR 0012 |
| C8.2 | **Field mutability during a run.** Mutable: node props (non-reserved), status (only via app commands/transitions), labels, new nodes and new edges with new aliases (through `update`). Immutable: node kind, any alias, app stamps, edge type and endpoints, edge props until #28. Removing a declaration is never implied by a diff: `update` refuses with `structural_removal_unsupported`. Deletion is an explicit tombstone or `edge_remove` operation (P3 may defer it). | P0-decided | ADR 0004; #28; ADR 0003 |
| C8.3 | These need a **new definition revision** (a new instance, or a later explicit migration): changing a kind, retargeting an edge, renaming an alias, or changing the app or app hash. | P0-decided | — |
| C8.4 | **Failure atomicity.** An invalid operation or batch leaves the instance file bytes, clock, projection and journal unchanged. Validation happens on the in-memory store first (`Store::apply` semantics, K-2). The file is written only after success. | accepted (K-2) / P0-decided (file) | ADR 0001 |
| C8.5 | **Localized source edits** (explicit `edit` on a definition file) patch only the CST spans of the changed values, inserted map entries or inserted declarations, and keep all other bytes, including comments, exactly. After patching, the file is reparsed and the semantic diff must equal the intended diff exactly, or the edit aborts without writing. A stale edit (source sha256 differs from the one read) is `stale_document`. | P0-decided | plan.md Editing row |
| C8.6 | **Canonical export** is explicit only (`format`/`export --canonical`). It uses the C1.8 value printing, declaration order per §L.3, two-space indentation and one declaration per line. It is never applied implicitly. A no-op read/write preserves bytes exactly (C2.2). | P0-decided | — |

## C9. Transactions

| ID | Decision | Status | Source |
| :-- | :-- | :-- | :-- |
| C9.1 | `Store::apply` is single-namespace atomic. **No whole-document multi-namespace atomicity is advertised**, and a loop over namespace applies is not called atomic. | accepted | K-2 |
| C9.2 | v1 restriction: exactly one user namespace per definition document (`multi_namespace_unsupported`). | P0-decided | — |
| C9.3 | **Admission order for instantiate:** (1) `_config` `import_spec` and `bind` under the built-in config spec; (2) switch the store's spec to the bound app spec (`set_appspec`); (3) one `Store::apply` with the full namespace mutation plan. Two applies on two namespaces are atomic as a unit **only because the destination is a fresh, private store that is published only on success** and discarded on any error. | P0-decided | `config.rs:474` (`write` needs the config spec); `store.rs:202` |
| C9.4 | `predict_create_ids` and `apply` run back to back on the same `&mut Store`, with nothing in between (K-3). | P0-decided | K-3 |
| C9.5 | Error location: if step (3) fails, P2 replays the plan mutation by mutation on a scratch copy (`MemoryJournal` is `Clone`) to find the first failing declaration, then reports the core error code and rule with that declaration's span and alias. The real store never sees a partial batch. | P0-decided | K-1 |
| C9.6 | Restore (P4) writes all namespaces of one instance in **one SQLite transaction** through a new backend restore API (C11.2). This does not claim cross-namespace atomicity for `Store::apply`. | P0-decided | K-4 |

## C10. Concurrent operations

| ID | Decision | Status | Source |
| :-- | :-- | :-- | :-- |
| C10.1 | Document mode (instance `.edn`): take an exclusive advisory lock with `std::fs::File::lock` (stable since Rust 1.89; toolchain is 1.100) on the sibling file `<name>.edn.lock`. Hold it from read → parse → validate → apply → write temp in the same directory → fsync → rename → fsync directory. Lock timeout is `lock_unavailable`. The lock file is never deleted while held. | P0-decided | plan.md Concurrent row |
| C10.2 | **Revision** = sha256 of canonical JSON `{ns: [iota_count, max_lamport, replica_of_max]}` over every namespace in the instance. It is written to the instance header as `:frontier`. A caller may pass `expected_frontier`; a mismatch is `revision_conflict`. Without one, the operation still re-reads under the lock, so read-modify-write sees the latest state. | P0-decided | Momotron `expected_revision` precedent (§M) |
| C10.3 | Stale claimers: the second claim re-reads under the lock, sees `assignee` set and is refused by the issue app's `refuse_if assignee_set_to_other` (`conflict`). Two stale claimers cannot both succeed. | P0-decided (relies on accepted ADR 0012 check) | `appcmd.rs:331` |
| C10.4 | Replacing a temp file alone is not concurrency control. A stale writer that skips the lock is unsupported. | P0-decided | plan.md |
| C10.5 | Backends (P4): writes through separate handles over one SQLite file need one write transaction (`BEGIN IMMEDIATE`) spanning catch-up replay → validate → append. That is a new `pim-sqlite` API. Until then EDN-instance operations write only document mode or a single-handle SQLite store. The Git backend gets no EDN writer path in this plan; it is a replay/parity consumer only. | P0-decided | K-12; ADR 0006; plan.md P4 |
| C10.6 | Writer identity: each writer session uses a fresh replica id (C4.7), so concurrent forks never collide on stamps. | P0-decided | K-10 |

## C11. History and restore

| ID | Decision | Status | Source |
| :-- | :-- | :-- | :-- |
| C11.1 | Instance export holds the complete supported closure: every iota of `_config` and of the user namespace, **verbatim** (including `at` and `by`), ordered by stamp, one `(journal "<ns>" ...)` section per namespace. Each event is `(event {<JSON wire fields as EDN string keys>} {:digest "<sha256 of Iota::canonical_bytes()>"})`. `canonical_bytes()` **excludes `at`** (`model.rs:299-336`, `HashInput` has no `at`), so the per-event digest covers every identity-bearing field but not `at`. The `(end {:events N :digest D})` trailer holds D = sha256 over the concatenation, in order, of `canonical_json(serde_json::to_value(iota))` for each **full** iota, `at` included. **`at` integrity therefore rests on the trailer digest alone.** Event payload numbers follow C1.8a/C1.8b. Sketch: [fixtures/sketch/instance-issue-plan.sketch.edn](fixtures/sketch/instance-issue-plan.sketch.edn). | P0-decided | ADR 0001; `model.rs:276-369` |
| C11.2 | Restore is a separate, explicit operation that appends verbatim iotas through a new backend API: memory = `MemoryJournal` append; SQLite = one transaction (C9.6). Then `Store::open` rebuilds. **Old events are never sent through `Store::apply` and never re-stamped.** | P0-decided | K-4; plan.md History row |
| C11.3 | **Validation before any write, in one total order; validation stops at the first failing check and reports only that code** (consistent with §D). Each step runs only if every earlier step passed. (1) Syntax, envelope and role: the C1/§G/§D codes, with `role_mismatch` if the role is not `:instance`. (2) Trailer: the `(end ...)` form is present and last, and `:events` equals the number of `event` forms; otherwise `partial_document`. Truncation is classified here before any digest check, so a removed trailing event or trailer is always `partial_document`. (3) Strict decode of every event in document order (`Iota` uses `deny_unknown_fields`; values per C1.8b): an unknown or malformed field is `unknown_event_field`. (4) Each event's `ns` equals its `journal` section; otherwise `namespace_mismatch`. (5) Within each section, stamps are unique and strictly increasing by `(lamport, replica)`; otherwise `invalid_event_order`. (6) Per-event `:digest` equals sha256 of `canonical_bytes()` (`at` excluded); the first mismatch in document order is `digest_mismatch`. (7) The trailer digest over full iotas (`at` included; the only `at` check) matches; otherwise `digest_mismatch`. (8) Recomputed content ids equal the recorded target, `edge.id` or `ref.id` for `Create`/`EdgeAdd`/`RefAdd`; otherwise `identity_mismatch`. (9) Closure: every non-create target has a create in the document; the namespace has an active binding to an `appspec` node in the document; every `app_hash` stamp matches that node's `hash`; otherwise `incomplete_closure`. (10) Destination comparison, C11.5. Reasons for the order: document-local integrity (2–9) is decided without reading the destination, so a bad file always gets the same code whatever the destination holds. Cheap structural checks come before hashing. Identity recomputation (8) runs after both digests, so plain tampering surfaces as `digest_mismatch`; `identity_mismatch` means digests that are consistent with each other but forged ids. | P0-decided | #21 strict decode; ADR 0002; §D |
| C11.4 | **Clock continuity:** after restore, `rebuild` observes the maximum lamport (`store.rs:252-264`), so new writes have a higher lamport and a new replica id (C4.7). | accepted mechanism / P0-decided use | `store.rs:250-265` |
| C11.5 | **Destination comparison (step 10 of C11.3; reached only by a fully valid document), evaluated in this order:** (a) destination empty → restore; (b) any `(ns, lamport, replica)` stamp present in both document and destination with different canonical content → `restore_conflict`, which takes precedence over (c) and (d); (c) the destination's iota set equals the document's exactly → `already_restored` (success, no write); (d) otherwise, a non-empty destination (proper subset, superset, or disjoint data) → `destination_not_empty` (v1; merge is out of scope). On any error the destination is unchanged, because all checks precede the single write transaction. | P0-decided | K-10; plan.md P4 |
| C11.6 | **Value representability:** JSON↔EDN is bijective under C1.6/C1.8a/C1.8b, except that payload keys stay EDN strings (exact JSON keys). Restore builds values directly (C1.8b), never through `serde_json` text re-parsing. The digests are computed on the **restored values**: if an exporting backend already drifted a float on decode (K-15), the export is internally consistent but differs from the originally appended bytes. Exact provenance across a backend therefore depends on B-10. A JSON integer outside i64 (u64 above `i64::MAX`) cannot be exported: `nonrepresentable_value`, export refused, never coerced. | P0-decided | — |
| C11.7 | Durable home for instance metadata (instance id, definition provenance) once frozen to SQLite or Git: **blocked (B-1)**. The P3 document-mode header is enough for P3. | blocked | §B |

## C12. Process scope

**Definition lowering (P0-decided; B-6 accepted by the operator 2026-11-15: the `process` app ships).** The planned
app `process` is fully written as the **proposed** sketch
[fixtures/sketch/process-app.sketch.toml](fixtures/sketch/process-app.sketch.toml) (S-03,
blake2b-256 `5d7efede743c92a5ff5bf12b70f62c23675df0190b3e059bf8a25024105203a7`; parsed by real
`AppSpec::from_toml` in [probes/process-definition-oracle](probes/process-definition-oracle/)).
Every kind has statuses `open`/`closed` and initial status `open`. There are no transitions (any
declared status may follow any other), no label sets, no `[readiness]` and no `[[commands]]`, so
there is no `ready` builtin. Required props: `process` needs `title`, `task` needs `executor`,
`exclusive-gateway` needs `outcomes`. `apps/process.toml` is not created in P0. It declares these kinds: `process`,
`start-event`, `end-event`, `task` and `exclusive-gateway`. Its edge types are `sequence-flow`
and `element-of`, both **non-blocking**. Neither is a dependency, so AppSpec readiness and the
blocking-cycle check never treat flows as dependencies. **Measured:** the store's blocking set
is empty; a sequence-flow cycle is **accepted by core**, so only C12 profile validation refuses
it; a flow into a `start-event` is refused by core as `appspec_violation`
[`edge_kind_not_allowed`], from the sketch's `from`/`to` lists; a `task` without `executor` is
`missing_required_prop` (#38: "a sequence/control edge is not
automatically a dependency"). Forms: `(process ALIAS PROPS? ELEMENT... FLOW...)` is a scope;
`start`, `end`, `task` and `exclusive-gateway` declare elements;
`(sequence-flow ALIAS FROM TO PROPS?)` declares a flow. In the process vocabulary,
`start` and `end` are alias forms for kinds `start-event` and `end-event`. The kind `process` has
no separate derived node form: its only form is the `process` scope form, which the vocabulary
declares explicitly, so it does not trip the C3.5 collision rule. The vocabulary also lists the
known-unsupported construct names, so they produce `unsupported_bpmn_construct`.
**Nesting is scope plus membership, never ownership.** Each element's qualified alias is `<process>/<element>`, and it gets a generated
`element-of` edge element→process with alias `<process>/<element>#element-of`. `#` cannot occur in
a user alias, so these never collide. Nesting implies no cascading deletion or lifecycle. The
expected graph for [fixtures/valid/research-process.edn](fixtures/valid/research-process.edn) is
in fixture-matrix.md F-04.

**Definition validation (P6, app layer, outside `pim-core`).** These rules mirror Momotron
(§M) and run at document compile time: exactly one start and one end per process; no flow into a
start or out of an end; every element reachable from start and able to reach end; flows out of an
`exclusive-gateway` all carry an `:outcome` from its declared `:outcomes`; other flows carry none;
`:default` must be one of `:outcomes`; the sequence-flow graph is acyclic
(`process_cycle_unsupported`); a join that mixes branches of one gateway with paths outside them
is `ambiguous_join`; a task needs an `:executor`. The diagnostic code is `invalid_process` with a
`rule` detail. Like the `same_kind` runner check (ADR 0007 audit), generic writes can bypass these
rules. They are not global core invariants.

**Execution: accepted for this plan's bounded P6 slice (B-5 = Decision 2 option A, operator 2026-11-15; see [decisions-P6.md](decisions-P6.md)).** It does not close #25/#37/#38/#40, and they may supersede it. The bounded profile below is derived from Momotron's actual behavior
(§M), not an accepted contract:

- Identity. A run is a node of kind `process-run` with an `instance-of` edge to the
  definition's process node. An occurrence is a node of kind `occurrence`, with edges
  `occurrence-of` → element and `in-run` → run; v1 has at most one occurrence per element per run
  because flows are acyclic. An attempt is a node of kind `attempt` with an `attempt-of` edge →
  occurrence. A rework/retry is a new attempt on the same occurrence and never overwrites a prior
  one. Two runs of one definition never share occurrences.
- State. Occurrence states are `pending`, `running`, `succeeded`, `failed`, `skipped` and
  `blocked`. A gateway occurrence records a `selection` outcome.
- Activation (Momotron `classify`). With no predecessors an occurrence is ready. If any
  predecessor flow is broken it is blocked. If any is still pending it waits. If every
  predecessor flow is inactive it is skipped. Otherwise it is ready. A flow is active when its
  source succeeded and, for a gateway source, its outcome equals the selection. Start and end
  events auto-succeed when ready. Routing comes from the predecessor's `outputs.route`, else the
  gateway's `:default`, else the route fails.
- Activation is a separate algorithm from AppSpec dependency readiness (plan.md). Where it lives was settled for this slice by the operator's decision (decisions-P6.md): a `pim-app`
  application-layer module with journaled advancement; #38/#40 may revisit.

**Unsupported register (v1 profile; every item gets `unsupported_bpmn_construct` naming the
construct, never `unknown_form` and never a silent drop):** parallel gateway and AND-join;
inclusive gateway; event-based gateway; sequence-flow cycles and loops (rework is bounded retry
instead, as in Momotron); multi-instance activities; sub-process and call activity (Momotron
`subprocess`, expanded inline there: a P7 gap); human approval gate (Momotron `gate` with
`approve`/`reject`: a P7 gap, possibly mapped later to the issue app `gate` kind); timer, message,
signal, conditional, error, escalation, compensation, cancel and terminate events; boundary
events; event sub-processes; data objects, data stores and associations; flow condition
expressions (only declared outcome labels are allowed); message flows, collaborations,
choreography, pools and lanes; BPMN XML import; Momotron planning-only features (`builtin`
executor ops, `candidate: stage`, `phase`, `approval_gate`, `review_process`). **No full BPMN
conformance is claimed.** A dependency cycle (blocking edges, rejected at write) and a
sequence-flow cycle (a loop, refused by profile validation) are different things with different
diagnostics.

## C13. Format transition

| Format / entry point | Today | Disposition in this plan | Status |
| :-- | :-- | :-- | :-- |
| PIM EDN (`.edn` default; `.pim` optional alias) | none | Target native authoring and interchange format. Path loading accepts only `.edn` and `.pim` (`unsupported_extension` otherwise). In-memory and string APIs take no extension. **The extension never selects or overrides semantics**; `:format`/`:version`/`:role` do. | P0-decided |
| AppSpec TOML: `apps/*.toml`, `AppSpec::from_toml` (`appspec.rs:371`), `pim app import`, `pim init --app`, embedded copies, `_config` `toml` prop | authoritative app format | **Retain** (B-9 resolved 2026-11-15: no removal in this plan). EDN app-definitions compile to it (C6.7 Option A; B-4 resolved). | accepted for this plan |
| Formula TOML (`crates/pim-formula/src/parse.rs`, `formula pour`; beads compatibility) | beads-subset formulas (ADR 0008) | **Retain, out of scope.** EDN does not replace formulas in this plan. | P0-decided |
| `.pim/pim.toml` (local store selection) | local-only config (ADR 0012) | **Retain.** It is not a graph document. | P0-decided |
| Momotron YAML plans, processes and config (`momotron_lib/yamlio.py`, `schema.py`) | Momotron's authoring format | P7 adds EDN input. The two cited YAML files stay as regression evidence. YAML removal needs P7 parity plus operator approval. | P0-decided |
| `docs/overview/appspec-yaml/`, `appspec-use-cases/` (proposal sketches) | explanatory proposals | **Retain unchanged** as historical evidence. New EDN examples carry their real status: implemented, accepted-unimplemented or proposed (P8). | accepted (AGENTS.md overview rule) |
| Canonical iota JSON, JSON API envelopes, SQLite/Git storage, regression manifests | wire and storage | **Unchanged.** | accepted |
| `crates/pim-rules-probe` TOML | historical probe | **Unchanged.** | accepted |

---

## G. Envelope and grammar sketch (v1)

```text
document    := trivia (pim-form) trivia EOF
pim-form    := "(" "pim" header body* ")"
header      := { :format :pim/document, :version 1, :role ROLE [, :id STRING] [, :doc STRING] }
               ; closed: any other key -> unknown_header_key; missing -> missing_header_key
ROLE        := :definition | :app-definition | :instance

;; role :definition
body        := ns-form                              ; exactly one in v1
ns-form     := "(" "namespace" NS-SYMBOL ns-header decl* ")"
ns-header   := { :app APP-NAME [, :app_hash HEX64] }  ; APP-NAME symbol or string
decl        := node-decl | edge-decl | label-decl | ref-decl | scope-decl
node-decl   := "(" "node" ALIAS KIND PROPS? ")" | "(" NODE-FORM ALIAS PROPS? ")"
edge-decl   := "(" "edge" ALIAS TYPE REF REF PROPS? ")" | "(" EDGE-FORM ALIAS REF REF PROPS? ")"
label-decl  := "(" "label" REF STRING ")"
ref-decl    := "(" "ref" REF REFKIND STRING { :role STRING }? ")"
scope-decl  := "(" "process" ALIAS PROPS? element-or-flow* ")"      ; process app only (C12)
ALIAS       := symbol matching ^[A-Za-z][A-Za-z0-9_.-]{0,63}$       ; no '/', ':' or '#'
REF         := ALIAS | SCOPE "/" ALIAS                              ; resolved per section L.2
KIND, TYPE  := keyword | string
PROPS       := map   ; keys keyword|string; values per C1.6

;; role :app-definition (P5): "(" "app" NAME {:version INT} app-decl* ")"
;;   sketch: fixtures/sketch/app-definition-issue.sketch.edn
;; role :instance (P3/P4): "(" "instance" {...} ")" ("(" "journal" NS-STRING event* ")")* "(" "end" {...} ")"
;;   sketch: fixtures/sketch/instance-issue-plan.sketch.edn
;;   instance header keys: :id (uuid string), :definition {:semantic_sha256 :source_sha256 :source},
;;   :frontier (C10.2). Closed like the document header.
```

A namespaced tagged literal such as `#pim/document` is **not** used. The list envelope stays
readable by any generic EDN reader with no handler registration (plan.md recommends this). A tag
anywhere is `unsupported_construct` in v1.

## L. Normative definition lowering (P1 resolve + P2 apply)

1. **Collect** every declaration with its span. Aliases share **one space per scope** (nodes and
   edges together). A re-declared alias is `duplicate_alias`, whose detail also gives the first
   declaration's span. An inner-scope alias may not shadow an outer one.
2. **Resolve references** after collection, so forward references are fine. A bare symbol
   resolves in the current scope, then each enclosing scope, then the namespace. `SCOPE/ALIAS`
   resolves only inside that scope. No match is `unresolved_reference`. In v1, a reference must
   name a node for edge endpoints, label and ref targets (`bad_argument` if it names an edge).
3. **Plan mutations in canonical order**, independent of document order: (a) one `Create` per
   node, sorted by qualified alias. Props are the C1.6 values plus the stamps `app` and
   `app_hash`; `prepare_op` adds the initial `status` when it is absent. (b) One `LabelAdd` per
   (node, label) pair, sorted by (qualified alias, label), where the labels are the
   `pim-alias:<qualified-alias>` carrier plus the declared `label` forms. (c) One `EdgeAdd` per
   edge, including generated `element-of` edges, sorted by qualified edge alias. Edge props are
   the declared props plus `"pim-alias"`. (d) One `RefAdd` per ref, sorted by (target alias,
   kind, locator, role). Every mutation has `by = actor`.
4. **Apply** (P2, C9.3): `predict_create_ids` on (a), then substitute endpoints into (b)–(d), then
   one `Store::apply`. The alias→id result is derived again from the store by C4.3; it is not
   trusted from the plan.
5. **Semantic form** (the semantic hash input, computed before apply):
   `{"format":"pim/document","version":1,"role":"definition","namespace":NS,"app":{"name":N[,"hash":H if pinned]},"nodes":[{"alias","kind","props","labels"}...],"edges":[{"alias","type","from","to","props"}...],"refs":[...]}`.
   Arrays are sorted as in step 3. `labels` excludes the alias carrier. Props exclude the stamps
   and the initial `status` that `prepare_op` injects; authored values are kept as written. The
   result goes through `pim_core::model::canonical_json`, then sha256. Header `:id` and `:doc`,
   comments, layout, declaration order and the choice of generic versus alias forms do **not**
   affect it. Fixtures F-01, F-02 and F-03 must therefore have equal semantic hashes.

The oracle [probes/issue-plan-oracle](probes/issue-plan-oracle/) hand-applies steps 3–4 for F-01
against real `pim-core` and the shipped issue spec. Its output is pinned in fixture-matrix.md F-01.

## D. Diagnostics contract

- Library type (P1): `Diagnostic { code, rule: Option<String>, severity: Error|Warning, file: Option<String>, span: Option<{byte_start, byte_end, line, column, end_line, end_column}>, alias: Option<String>, form: Option<String>, message, related: Vec<{span, message}> }`.
  Lines and columns are 1-based. Columns count Unicode scalar values. A file-level diagnostic
  (for example `unsupported_extension`) has `span: None`.
- **Determinism.** The syntax layer stops at the first syntax error (the reader is not
  error-recovering). Envelope errors stop at the first one. Vocabulary/resolution diagnostics are
  all collected, then sorted by (`byte_start`, `code`, `alias`). Core apply errors report the
  first failing declaration in canonical order (C9.5). Identical input always gives identical
  output.
- **Anchors**: `unknown_form` is the head symbol. `bad_arity` is the list's opening paren.
  `duplicate_alias` is the second alias symbol, and `related` gives the first. `unresolved_reference` is the
  reference symbol. Header errors are the offending key or value, or the header map if a key is
  missing. `unsupported_construct` is the construct's first token. `duplicate_map_key` and
  `duplicate_property_key` are the second key. `unbalanced_delimiter` is the innermost unclosed
  opener. A core error passed through (`appspec_violation`, `conflict`) points at the failing
  declaration's opening paren and carries the core `rule`.
- **Code set (closed for v1; new codes need a contract update).**
  Syntax: `invalid_encoding`, `size_limit_exceeded`, `depth_limit_exceeded`, `invalid_token`,
  `invalid_escape`, `invalid_number`, `integer_out_of_range`, `float_out_of_range`,
  `unbalanced_delimiter`, `odd_map_entries`, `duplicate_map_key`, `duplicate_set_element`.
  Profile: `unsupported_construct`, `symbol_in_value`, `duplicate_property_key`,
  `reserved_property`.
  Envelope: `not_pim_document`, `extra_top_level_form`, `missing_header_key`,
  `unknown_header_key`, `unknown_format`, `unsupported_version`, `unknown_role`,
  `unsupported_extension`, `role_mismatch`.
  Vocabulary/resolution: `unknown_form`, `unsupported_bpmn_construct`, `form_not_allowed_here`,
  `bad_arity`, `bad_argument`, `invalid_alias`, `duplicate_alias`, `duplicate_declaration`,
  `unresolved_reference`, `ambiguous_alias`, `multi_namespace_unsupported`, `invalid_process`
  (rules include `process_cycle_unsupported`, `undeclared_outcome` and `ambiguous_join`).
  App: `app_required`, `app_unresolved`, `app_ambiguous`, `app_hash_mismatch`,
  `invalid_app_hash`, `app_locator_unsupported`, `vocabulary_mismatch`, `form_name_collision`,
  `reserved_label_set`.
  Core passthrough: `appspec_violation` (with the AppSpec `rule` id) and `conflict` (blocking
  cycle). Runtime (P3+): `destination_not_empty`, `lineage_mismatch`, `revision_conflict`,
  `lock_unavailable`, `stale_document`, `structural_removal_unsupported`,
  `edge_payload_update_unsupported`. Restore (P4), listed in C11.3 check order: `role_mismatch`, `partial_document`, `unknown_event_field`,
  `namespace_mismatch`, `invalid_event_order`, `digest_mismatch`,
  `identity_mismatch`, `incomplete_closure`, `restore_conflict`, `destination_not_empty`;
  export only: `nonrepresentable_value`. Outcome, not an error: `already_restored`.
- **Surface mapping (P3, no new envelope codes):** syntax, profile, envelope, vocabulary and app
  errors map to existing `invalid_args`, except that `app_unresolved` maps to `not_found` and
  `unsupported_*` to `unsupported`. `appspec_violation` passes through. `revision_conflict`,
  `restore_conflict`, `destination_not_empty` and `conflict` map to `conflict`. The envelope
  `details.diagnostics` carries the full list. The CLI, Node and Python all use this one mapping.

## ADR. Compatibility

| ADR | Effect of this slice | Status |
| :-- | :-- | :-- |
| 0001 journal is truth | The instance document is a verbatim journal export. Projections and aliases are derived. Restore is explicit and never re-applies events. No `Op` change. | compatible (accepted) |
| 0002 ids and namespaces | Ids are unchanged. An alias is a label, following the formula step-name precedent. Instance docs carry full ids. | compatible |
| 0003 open kind and AppSpec | EDN app-definitions compile to the existing AppSpec (Option A). Adding `[[forms]]` (B-3) or typed props would be an AppSpec format change. | compatible; B-3 = proposed-ADR-change |
| 0004 first-class edges | Parallel edges preserved. Edge props stay immutable until #28 (H1). No re-add-under-alias workaround. | compatible; depends on #28 for edits |
| 0005 queries in Rust | Ready lists use the existing Rust readiness builtin. | compatible |
| 0006 storage backends | No storage format change. SQLite gains a restore API and a write-transaction API. Git is a parity consumer only. Instance metadata storage is B-1. | compatible; B-1 open |
| 0007 rule layer | No rule engine added. Process topology validation is an app-layer document check, not a `pim-core` invariant. Its placement must be confirmed in B-5. | compatible; B-5 open |
| 0008 formulas | Formula TOML and pour are unchanged and serve as the lowering precedent. | compatible |
| 0009 gates and loops | Loops stay growth or re-pour. The process profile refuses sequence-flow cycles. | compatible |
| 0010 embedding | CLI, napi and pyo3 share `pim-app` glue over `pim-document`. | compatible |
| **0011 DSL verdicts** | **Reconciled.** PIM EDN is *declarative data compiled to existing mutations*. It is not the deferred query/formula DSL, not an execution language and not Lisp-as-execution-model: there is no eval, macro or host execution, and parenthesized forms are inert. New execution or rule semantics (the process activation of C12) are **separate decisions** (B-5) and are not adopted by adopting the syntax. | compatible (accepted verdict unchanged) |
| 0012 CLI and bindings | The `_config` import/bind/stamp mechanisms are reused unchanged. Error codes are reused. Adding a memory variant to `Opened` is an implementation extension. A `_config` `document` kind (B-1 option a), or storing EDN as the spec document (B-4 option b), would be **proposed-ADR-change**. | compatible; B-1/B-4 open |
| 0013 external references | Loading never resolves refs, app locators or executors. ExternalRef targets are kept verbatim. | compatible |

## V2. AppSpec v2 (`pim-gmi`, #50) disposition

The draft proposal (`docs/proposals/appspec-as-graph-journal-write-view-read.md`, status `draft`;
#50 open) splits admission, views, commands and surface, stores app documents as `_config`
subgraphs, and adds a `_schema` meta-app, `compile_document` and a Datalog view language.
**P0-decided: this slice does not adopt it, in whole or in part.** The P5 app-definition format is
a new *serialization of the existing AppSpec* (Option A). Admission/views/commands/surface,
`_schema` bootstrap, canonical subgraph hashing and a rule evaluator each keep their **proposed**
status under #50/#9/#38. The EDN vocabulary stays compatible with a later adoption: the proposal
itself says formats are "interchangeable serializations of the same subgraph" (proposal §Costs 5).
An `(app ...)` document could then compile to a subgraph instead of TOML. That is a later,
separately approved change (B-4 option c).

## I. Impact map (read-only; no issue or bead was modified)

| Item | Local bead | Relation to this plan |
| :-- | :-- | :-- |
| #9 binding portability | `pim-302` | C6/C7/C11 supply one concrete answer for *definitions* (app pinned by hash, closure carried in the instance `_config`). It does not settle #9's general bundle question. Instance metadata storage (B-1) should be decided with #9. |
| #25 walk ownership and run identity | `pim-pfw` | Owns run/occurrence/attempt identity. C12's identity model is a proposal handed to #25 and #38 (B-5). P6 must not start without that disposition. |
| #28 H1 stable edge identity | `pim-z7a` | Accepted direction, not implemented (K-9). C4.6 and C8.2 keep edge props immutable until H1 delivers. Nothing here preempts H1's operation design. |
| #37 BPMN semantics study | `pim-d5c` | The C12 unsupported register is a v1 subset. #37's construct matrix should supersede or extend it. No conformance is claimed. |
| #38 process factoring and AppSpec expressiveness | `pim-xon` | Decides where activation lives and how the `process` app is factored (B-5, B-6). C12 non-blocking flow edges follow #38's "control edge is not a dependency". |
| #40 H3 BPMN profile hydration | `pim-b9x` | P6 is a *slice* of #40, not its closure. It needs B-5/B-6 acceptance. |
| #50 AppSpec v2 | `pim-gmi` | Not adopted (§V2). |
| #47 facade drops unknown keys | `pim-mmz` | P7 must not route EDN data through the lossy low-level facade. Use the `Pim` app facade, or fix #47 first. |
| #22 corrupt snapshot fatal (D22) | — | P4 restore must not depend on snapshots; restore writes the journal only. |
| #36 H0 regression corpus | `pim-pjv` | P4/P8 run its real-backend checks and preserve its expected-defect controls. |
| #27 current-format safety | `pim-3id` | Restore refuses non-empty or unknown destinations (C11.5), consistent with P1 of `docs/regression/current-format-contract.md`. |
| #8 gates and execution authority | `pim-6q8` | Executor and check props stay inert (C3.8). Gate execution is not part of loading. |
| #41 H4 planning-process app | `pim-hd8` | Downstream consumer of P6/P7. No change. |

## M. Momotron inventory (read-only, `~/workspace/dixson3/momotron` at `aa14026`)

**Plan fields** (`skills/momotron/scripts/momotron_lib/schema.py:300-322`, `validate_plan` `:325-353`):

| Field | Momotron behavior | PIM EDN (P0 fixture F-01 / later) | Status |
| :-- | :-- | :-- | :-- |
| `schema_version`, `type: Plan`, `okf_spec` | format markers | replaced by the `pim` header (`:format`/`:version`/`:role`) | mapped |
| `id` | plan identifier | header `:id` | mapped |
| `title`, `objective`, `review_process` | plan metadata | props on the top-level epic `choose-engine` | mapped (data only; review semantics P7 gap) |
| `epics[{id,title,description}]` | grouping; `step.epic` must exist | `epic` nodes plus `contains` (parent-child child→epic) | mapped |
| `steps[].id/title/description` | step identity and text | alias plus props | mapped |
| `steps[].type` task/process/gate | task needs executor; process needs `process`; gate has outcomes | task = issue-app `task`; process step = `task` with `:process`/`:params` props (invocation **data only**; semantics P6/P7); gate = P7 gap (approve/reject) | partial |
| `steps[].depends_on` | edge dep→step in the product graph (`graph.py:398-431`) | `depends-on` = `blocks` dependent→prerequisite | mapped |
| `steps[].executor{kind,role,adapter,timeout,cwd,session,independent,allowed_operations}`; script `argv/env`; builtin `op` | validated (`schema.py:145-187`) and dispatched by the runner | inert nested props (C3.8). Builtin ops are planning-only (unsupported) | mapped as data |
| `steps[].checks[{argv,cwd,timeout,name}]` | run by the runner after submit (`runner.py:611`) | nested props with argv vectors | mapped as data |
| `steps[].params`, `inputs`, `outputs`, `rework{max_cycles}`, `outcomes`, `default`, `attachments`, `description_asset` | various | nested props | data mapped; semantics P6/P7 |
| `criteria[{id,text,verified_by}]` | `verified_by` must name steps | prop vector on the plan epic; `verified_by` holds **strings, not resolved** | partial (P7 gap) |
| `motivation`, `scope`, `environment`, `bindings`, `inputs`, `outputs`, `successor_of` | metadata | props when needed | P7 |

**Process fields** (`schema.py:194-232`, `_node_semantics` `:235-256`): `id`, `version`,
`kind` (general/review/planning), `title`, `description`, `parameters{type,required,default,description}`,
`inputs`, `outputs` and `approval_gate` map to props on the `process` node (F-04). Node
`type` maps as start→`start-event`, end→`end-event`, task→`task`, gateway→`exclusive-gateway`.
`gate` and `subprocess` are unsupported in v1. Node props kept as data: `title`, `description`,
`executor`, `process`, `params`, `outcomes`, `default`, `rework`, `checks`, `outputs`, `inputs`,
`phase` and `candidate`. An edge `{from,to,outcome}` maps to `sequence-flow` with `{:outcome ...}`.

**Actual execution behavior** (what P6/P7 parity means):

- Graphs are **DAGs**: `validate_graph` calls `topo()` (`graph.py:182-227`). Per process there is
  exactly one start and one end, with reachability both ways, no edge into start and none out of
  end (`graph.py:148-180`). Gateway out-edges all carry declared outcomes. Joins that mix
  branches are rejected (`ambiguous-join`, `graph.py:265-292`).
- Process steps expand **inline** with the prefix `<step>/`. Plan `depends_on` connects to the
  expansion's entry and exit. Subprocesses recurse, and recursion is refused (`graph.py:327-370`,
  `:398-431`).
- Run state is separate from the graph. `new_run` sets each node to
  `{state: pending, attempts: [], cycles: 0}` (`ledger.py:253-269`). `settle` skips unselected
  paths and auto-completes start and end (`runner.py:175-193`). Readiness is `classify`
  (`graph.py:456-468`), with edge status per `edge_status` (`graph.py:442-454`). `ready_nodes` is
  at `runner.py:195-201`. A run completes when every node has succeeded or been skipped
  (`runner.py:204-231`).
- Claim → attempt (`ledger.py:278-303`). Submit records the result, then runs checks
  (`runner.py:842-881`). The rules controller accepts on success with passing checks, retries
  otherwise (bounded by `rework.max_cycles`), and routes a gateway from the predecessor's
  `outputs.route`, else `default`, else fails (`runner.py:1196-1240`).
- Concurrency: every mutation runs under `ledger.transact`, which locks, checks
  `expected_revision` (`revision-conflict`), increments `revision` and writes atomically
  (`ledger.py:158-199`). C10.2 follows the same pattern.
- Several runs per bundle (product/review/planning), with a `stale-run` guard. Run kinds and
  review approval semantics are outside the v1 profile (P7 gap).

## B. Blocked or open decisions (exact question, decider, phases blocked)

| ID | Exact decision needed | Recommended answer | Decider | Blocks |
| :-- | :-- | :-- | :-- | :-- |
| B-1 | Once an instance is frozen to SQLite or Git, where do instance metadata (instance id, definition `:id`, semantic and source hashes, source name) live durably? (a) a new `_config` kind `document` with those props (amends ADR 0012's `_config` kind table); (b) labels or props on every node; (c) a new SQLite table (storage format change under ADR 0006 and the current-format contract). | (a) | operator (ADR 0012 amendment) | P4 freeze metadata only. P1–P3 unaffected. |
| B-2 | *(dependency, not a new decision)* Edge payload updates need #28/H1 delivered. Until then edits are refused (C4.6). | — | #28 owner | in-run edge prop edits (P3/P6) |
| B-3 | Where do authoring vocabulary aliases (`issue`, `depends-on`, `contains`) live for apps other than the built-in issue table? (a) a new AppSpec `[[forms]]` section (AppSpec format change; ADR 0003/0012 amendment); (b) a separate vocabulary document pinned by hash next to the app; (c) built-in tables only. | (a), as data affecting lowering only | operator | P5 vocabulary for non-shipped apps |
| B-4 | How is an EDN app-definition stored and hashed? (a) compile to canonical TOML and import that (no ADR change; `app_hash` = blake2b of the generated TOML; EDN source hash kept as an extra prop); (b) store the EDN bytes as the spec document, changing ADR 0012's `toml` prop and hash basis; (c) a #50 subgraph. | (a) for this plan; (c) only through #50 | operator | P5 beyond Option A |
| B-5 | Accept a bounded process **execution** profile: the run/occurrence/attempt representation, activation and skip semantics, gateway routing authority, rework as attempts, and where activation lives (pim-core function like readiness, or an app-layer module) under ADR 0007/0011. The C12 proposal is one candidate. | the C12 proposal, after #37/#25 input | operator via #38/#40 (with #25) | **resolved 2026-11-15 (operator: decisions-P6.md, 1=yes / 2=A)**; P6 slice only |
| B-6 | Accept and ship a `process` AppSpec (kinds `process`, `start-event`, `end-event`, `task`, `exclusive-gateway`; non-blocking `sequence-flow` and `element-of`). | as C12 | operator (#38) | **resolved 2026-11-15 (operator: decisions-P6.md, 1=yes / 2=A)**; P6 slice only |
| B-7 | P7 semantic ownership path: the native binding (`pim-py` `Pim`) or a JSON CLI adapter. | native binding, after #47 is resolved or avoided | P7 session plus operator | P7 |
| B-8 | Whether to protect the alias carriers (`pim-alias:` labels, `pim-alias` edge prop) from generic writes, the way `app`/`app_hash` are protected. This is an ADR 0012-style amendment. | defer; detect with `ambiguous_alias` | operator | none (hardening) |
| B-9 | Approval to remove TOML/YAML authoring entry points after parity (C13). | per P8 evidence | operator | P8 |
| B-10 | Should the workspace enable `serde_json`'s `float_roundtrip` feature (or otherwise use a correctly rounded parser) on journal decode paths, given K-15's 1-ULP float drift? This is a `crates/` and current-format-safety change; it alters no wire bytes, only the accuracy of decoding. | enable it, with an H0 regression run | operator (current-format owner, #27/`pim-3id`) | exact float provenance through SQLite/Git in P4. P1–P3 avoid it via C1.8b. |

**Settled for P1/P2:** identity (C4), roles (C5), atomicity (C9), app resolution (C6) and the
EDN profile and lowering (C1, §L) have no blocked item. B-1 through B-10 affect P4–P8 only.

## H. Phase handoff constraints (summary)

- **P1** (`pim-pan.2`): create the `crates/pim-document` workspace member with modules
  `syntax`/`profile`/`envelope`/`vocab`/`resolve`/`lower`/`diag`; implement C1–C3, §G, §L.1–3
  and §L.5, and §D. Pass every P1 row of fixture-matrix.md. Do not depend on `pim-app` and do not
  apply mutations.
- **P2** (`pim-pan.3`): implement `instantiate` (C5.2) over `Store<MemoryJournal>` with
  `_config` import/bind/stamp (C6.4, C9.3), §L.4 and C9.5. Add the `pim-app` glue plus
  `Opened::Memory` (or an equivalent path) so issue-app dispatch works in memory (K-7). Pass the
  P2 rows.
- **P3** (`pim-pan.4`): instance document format (C7, C11.1), document-mode locking and revision
  (C10.1–4), the operations of C8.1 through existing app dispatch, `update` limits (C8.2), source
  `edit` (C8.5), and the surface mapping in §D.
- **P4** (`pim-pan.5`): restore and freeze (C11), the SQLite restore and write-transaction APIs
  (C9.6, C10.5), and B-1.
- **P5** (`pim-pan.6`): `:app-definition` with Option A (C6.7); B-3, B-4 and B-6 as decided.
- **P6** (`pim-pan.7`): only after B-5 and B-6. Definition validation and the unsupported register
  from C12.
- **P7** (`pim-pan.8`): §M parity table, B-7, and Momotron changes in Momotron's own checkout.
- **P8** (`pim-pan.9`): C13 dispositions, the overview update (implemented, accepted or
  proposed), and B-9.

## Amendments recorded during execution (controller, 2026-11-15)

These are ordinary scoped decisions made within accepted architecture. No ADR is changed by them.

- **B-1 resolved (P3).** Definition lineage and instance metadata are stored in the journal as optional props on the existing `_config` `binding` node:
  - `document_instance_id`, `document_definition_id`, `document_semantic_sha256`, `document_source_sha256` and `document_source`;
  - `document_definition`, the last-applied §L.5 semantic form.

  They are written at instantiate (`config::bind_with`), and every `update` sets them in the same file commit. The built-in `config_spec` and its kinds are unchanged; `binding` already admits extra props, and `fold` ignores them. The instance header `:id` and `:definition` are a **view** of these props. Because the props live in the journal, they survive SQLite freezing without a sidecar or a schema change.
- **C8.2 / C5.4 `update` is a three-way diff** against `document_definition`:
  - author unchanged → no write;
  - author changed and live value equals the old authored value → write;
  - author changed and live value differs from both → `revision_conflict` (alias and prop named).

  Labels and effective status follow the same rule.
- **C11.3 step 7 (extended).** In order: the trailer digest, then the header `:frontier` against the recomputed revision, then the header `:id`/`:definition` against the journal lineage record. Each failure is `digest_mismatch`. A journal without a lineage record on the active binding is `incomplete_closure` (step 9). P4 restore uses this same order.
- **§D surface mapping (as implemented in `pim_app::document::surface`; shared by the CLI and later bindings):**

  | Document code | Envelope code |
  | :-- | :-- |
  | syntax, profile, envelope, vocabulary, app (except `app_unresolved`), restore-integrity, `lineage_mismatch` | `invalid_args` |
  | `app_unresolved` | `not_found` |
  | `unsupported_*`, `*_unsupported`, `nonrepresentable_value` | `unsupported` |
  | `appspec_violation` | `appspec_violation` |
  | `conflict`, `revision_conflict`, `restore_conflict`, `destination_not_empty`, `stale_document` | `conflict` |
  | `lock_unavailable` | `db_busy` |

  `details` carries `document_code`, `rule` (when present) and `diagnostics`.
- **Additional codes used:** `invalid_event_order` (C11.3 step 5).
- **Instance paths are canonicalized before locking**, so symlinks share one lock (C10.1). Writes happen only when the frontier or the journal-derived header changed (C8.6).

- **B-5 and B-6 accepted by the operator (2026-11-15) for this plan's bounded slice** ([decisions-P6.md](decisions-P6.md)).
  - **Process app:** a shipped `process` AppSpec with the S-03 kinds and non-blocking flows.
  - **Run identity and state:**
    - run, occurrence and attempt nodes and edges, as in C12;
    - Momotron-derived activation and skip, with gateway routing by `outputs.route`, then `default`, then fail;
    - rework creates a new attempt, bounded by `rework.max_cycles`.
  - **Scope:** acyclic graphs with exclusive gateways only. Everything else is `unsupported_bpmn_construct`.
  - **Implementation:** activation is a `pim-app` application-layer module plus a `process` builtin, and advancement is journaled.
  - **Momotron** remains the external executor.
  - **ADR disposition:** no `pim-core` change and no new rule evaluator, so the change is compatible with ADR 0005/0007/0011 and no amendment is needed. ADR 0003 open kinds and ADR 0012 shipped apps cover the new app. #25, #37, #38 and #40 remain open investigations; this slice is a concrete input to them, not their conclusion.
- **P6 additions (2026-11-15):**
  - New §D code `process_definition_changed` (envelope `conflict`).
  - New `invalid_process` rules:
    - `invalid_rework`, `invalid_outcomes`, `duplicate_outcome`, `missing_outcome`, `unexpected_outcome`, `element_outside_process`, `cross_process_flow` and `run_state_in_definition`;
    - spellings for C12 checks that were stated but unnamed: `start_event_count`, `end_event_count`, `flow_into_start`, `flow_out_of_end`, `unreachable_element` and `cannot_reach_end`.
  - New unsupported rule `implicit_parallel_split`.
  - New AppSpec guard rule `run_state_protected`.
  - Runs pin `definition_sha256` and occurrence start-time snapshots (see [evidence/P6.md](evidence/P6.md)).
- **P8 reconciliation (2026-11-15):** the P6 rule list also includes `missing_executor` and `undeclared_default` (implemented). C8.6 explicit canonical *definition* export (`format` / `export --canonical`) is **not implemented**: only instance `export` and `export --definition` (a snapshot) exist. It is recorded in `docs/pim-edn/limits.md` as accepted-unimplemented. C4.7 per-session replicas apply to `pim doc` writer sessions. Generic `pim run` on a store uses the store handle's configured replica, as other generic verbs do (documented limit).
- **C8.6 delivered (2026-11-15, P8 correction).** The earlier reconciliation recorded explicit canonical definition export as accepted but not implemented. It is now implemented as `pim doc format DEF [--out F]`:
  - library `pim_document::format_definition` / `print_definition`;
  - shared facade `doc("format")`, plus Node and Python `doc_format`.

  Output follows §L.3 order, two-space indentation, one declaration per line and C1.8 values. Forms are always generic, except the bound app's scope form. The output is recompiled before it is returned: semantic hash, `:id` and `:doc` must match, otherwise `nonrepresentable_value` and no output. No-op read/write and localized `edit` remain byte-preserving. `export --canonical` was not added; `format` is the C8.6 operation.
