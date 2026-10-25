# ADR 0007: The TOML AppSpec validator stays the only enforced rule layer; cross-object rules are listed, not hard-coded, and go to ascent (not rhai) when a rule layer is built

**Status:** accepted
**Date:** 2026-10-22
**Plan:** plan-001-james-dixson-c3af0a (Issue 3.4)

## Context

ADR 0003 made memory apps declarative AppSpecs enforced inside `Store::apply`, and deferred
the rule engine to this record. Plan risk R4 is that the TOML validator is too weak for
provenance and that the gap gets quietly hard-coded in Rust. This record must list the rules
the validator cannot express.

The experiment (Issue 3.4) took every rule `apps/provenance.toml` needs and evaluated it three
ways against the same fixtures (`crates/pim-rules-probe`):

- **toml**: the pim-core AppSpec validator (Issue 3.1), plus core's write-time cycle check on
  blocking edges.
- **ascent** 0.8: compile-time Datalog in an `ascent!` block (`src/ascent_engine.rs`).
- **rhai** 1.27: a runtime-loaded script (`rules/provenance.rhai`).

The fixture is a base graph of 4 claims, 2 sources and 3 evidence nodes, plus 27 probe
batches. Six probes are allowed and 21 must be rejected. A further fixture checks a derived
value (P9). The toml engine applies each probe to a spec-attached store. The rule engines
apply it to a plain store, extract facts before and after, and reject the probe if the after
state has a violation the before state did not. This is how a rule layer would run inside
`Store::apply` on its scratch projection. Status transitions are checked as
`pre_status -> status`.

Measured on this host (10 cores; other agents' builds were running, so read the timings as
relative):

| | toml | ascent | rhai |
| :-- | :-: | :-: | :-: |
| Rules expressed (of 13) | 8 | 13 | 13 |
| Rule-source LOC (non-blank, non-comment) | 61 (`provenance.toml`, 8 rules only) | 88 (`ascent!` block, policy tables included) | 121 (script) |
| Clean dev build of the probe lib | 5.2 s (baseline, no engine) | 6.7 s (+1.5 s) | 12.3 s (+7.1 s) |
| Clean release build | 6.8 s | 11.6 s (+4.8 s) | 19.8 s (+13.0 s) |
| Unique crates in the dependency tree | 37 | 75 | 58 |
| Rebuild after editing one rule | n/a | 0.8 s (macro re-expansion) | 0 s (script read at runtime) |
| Eval, violations + derive on the base graph (release, mean of 200) | n/a | 91 µs | 190 µs |

Rule-by-rule results (`cargo run --release --all-features --bin probe-report`):

| Rule | toml | ascent | rhai |
| :-- | :-: | :-: | :-: |
| P1 node kind is claim / source / evidence | yes | yes | yes |
| P2 required props (`statement`, `title`, `summary`) | yes | yes | yes |
| P3 `supports` / `refutes` carry a `confidence` | yes (presence only) | yes | yes |
| P3B edge endpoint kinds | yes | yes | yes |
| P3C edge type is declared | yes | yes | yes |
| P4 `confidence` is a number in [0, 1] | **no** | yes¹ | yes |
| P5 claim status machine and declared statuses | yes | yes | yes |
| P6 a cited source carries at least one ExternalRef | **no** | yes | yes |
| P7 one evidence node may not both support and refute one claim | **no** | yes | yes |
| P8 an `accepted` claim needs a support ≥ 0.7 and no stronger refutation | **no** | yes | yes |
| P9 derived best support and best refutation per claim | **no** | yes (`agg max`) | yes |
| P10 label sets: declared values, `applies_to`, exclusive | yes | yes | yes |
| P11 `derived-from` is acyclic | yes (core cycle check) | yes (closure) | yes (hand-written DFS) |

¹ ascent relations need `Eq + Hash`, so `f64` cannot be a column. Confidence enters as integer
thousandths, and the Rust fact loader decides whether the JSON value is a number. The
Datalog program checks the range only.

## Decision

The TOML AppSpec validator stays the only rule layer enforced by `Store::apply`. Rules it
cannot express are listed below and pinned by tests that show they are *accepted* today. They
must not be hard-coded in `pim-core`. When an enforced cross-object rule layer is built, it
will be ascent behind a `Store::apply` hook, not rhai. Building it stays deferred under ADR
0011's revisit conditions.

Rules the TOML validator cannot express (R4 list):

| Id | App | Rule | Why TOML cannot express it |
| :-- | :-- | :-- | :-- |
| P4 | provenance | `confidence` is a number in [0, 1] | Props are checked for presence only. There are no value types or ranges. |
| P6 | provenance | the target of a `cites` edge carries at least one ExternalRef | The rule spans two objects (an edge and its target's refs). Refs are not validated at all. |
| P7 | provenance | one evidence node may not both `supports` and `refutes` the same claim | The rule spans two edges. |
| P8 | provenance | a claim may be `accepted` only with a support ≥ 0.7 and no stronger refutation | A transition guard over incident edges, with a numeric threshold. |
| P9 | provenance | best support and best refutation per claim | An aggregation (derived state), not a check. |
| G1 | guidance | every rule or guidance node carries a `scope:*` label | Label sets are optional. There is no "at least one of" constraint. |
| G2 | guidance | the target of a `supersedes` edge is in status `superseded` | The rule spans two objects (an edge and its target's status). |
| G3 | guidance | `supersedes` connects nodes of the same kind | `from` / `to` are independent lists, with no variable shared between endpoints. |

The codebase must follow these rules:

- **Static, per-object rules stay in TOML.** These are kinds, required props, edge endpoint
  kinds, transitions, label sets and blocking edges. P4 is the only gap that is per-object.
  The follow-on fix is to add typed and ranged prop declarations to the AppSpec format (for
  example `prop_types = { confidence = "number[0,1]" }`), not a rule engine.
- **Cross-object rules (P6–P9, G1–G3) are not enforced as core/global invariants, and they
  are not written in Rust in `pim-core`.** Since plan-002, G3 is checked by the app-command
  runner's opt-in `same_kind` edge-template check (ADR 0012), not by generic edge writes.
  Generic writes can still bypass it. Tests pin that the core TOML validator accepts them:
  `appspec_provenance_app_inexpressible_rules_are_accepted`,
  `appspec_guidance_app_inexpressible_rules_are_accepted` and `rules_probe_toml_validator`.
  A test must change before a rule may change.
- **When an enforced rule layer is built**, it is an optional crate with these properties:
  - Its rules are an `ascent!` program over facts extracted from the scratch projection.
  - It is invoked by a `Store::apply` hook with the semantics this probe uses: reject when the
    post-state adds a violation, and check transitions from the pre-state.
  - The probe's 27 fixtures are its acceptance tests.
  - It is not a workspace member of the core build.
- **rhai is not the rule layer.** It stays a candidate only for *user-authored* traversal or
  policy scripts, per ADR 0011.
- **`crates/pim-rules-probe` stays out of the workspace.** It has its own `[workspace]` table,
  so the ascent proc-macro and the rhai interpreter never enter the core build graph. To run
  it: `cargo test --manifest-path crates/pim-rules-probe/Cargo.toml --all-features`.

Why ascent over rhai, from the measurements:

- Both engines expressed all 13 rules and agreed on all 28 fixtures.
- ascent's rules are shorter (88 vs 121 LOC). Its rules are declarative, so P11's closure is
  two lines in ascent and a hand-written DFS in rhai.
- ascent costs less to build (+1.5 s vs +7.1 s clean dev) and evaluates about 2× faster.
- ascent always terminates, and its stratified negation is checked at compile time. A rhai
  script needs operation and expression-depth limits. The probe hit rhai's default
  debug-build expression-depth limit while compiling one compound `if` condition in the
  script, and had to raise it.
- A schema mismatch fails to compile in ascent. In rhai it surfaces at runtime, as a panic or
  silently as `()`.
- rhai's one real advantage is that rules can be edited at runtime with no rebuild:
  `rules_probe_rhai_rules_change_without_rebuild` loosens P8's threshold from a string. pim
  originally shipped versioned config with the binary; plan-002 also permits importing
  runtime AppSpec TOML into the journal. This does not add runtime rule scripts or reverse
  the engine choice. A threshold such as P8's 0.7 should instead be an AppSpec parameter
  fed to the compiled rules.

## Audit clarification (2026-10-25)

The probe tables and timings above are the original plan-001 measurements. The later
`same_kind` command-runner check and runtime AppSpec import are scoped additions from
[ADR 0012](0012-cli-surface-and-journal-bindings.md), now implemented in
`crates/pim-app/src/appcmd.rs` (`plan_edges`) and `crates/pim-app/src/config.rs`
(`import_spec`). They do not close G3 globally or introduce an enforced rule engine.

## Consequences

- **Easier.** Adding an app with only static rules remains a TOML file. The R4 gap is
  explicit, enumerated, and covered by tests rather than discovered later. Readiness
  (Issue 3.3) needed no rule engine: edge-type *roles* in the AppSpec (`dependency`,
  `blocker`, `parent`, `children`) were enough to reach `bd ready` parity. This fits ADR
  0011's rule that readiness stays stratified Rust functions.
- **Harder.** Until the rule layer exists, a provenance memory can hold data that violates
  P4 and P6–P8, such as a confidence of `"high"`, a citation with no ExternalRef, or an
  accepted claim with no support. Consumers must treat these as unchecked.
- **Invariant semantics bite.** Under "reject if the post-state adds a violation", P8
  rejects adding a stronger refutation to an already `accepted` claim, not just the
  acceptance itself. Whether such rules should *reject* writes or *derive* a status (demote
  to `contested`) is owed to the rule-layer design. P9 shows that derivations are a separate
  output from rejections.
- **Owed.** Typed and ranged prop declarations in the AppSpec format (closes P4). Also the
  `Store::apply` rule-layer hook and the ascent crate, gated on ADR 0011's revisit conditions:
  a 10k-node / 20k-edge benchmark and a BYODS prototype. A threshold-parameter mechanism (for
  P8-style constants) is owed too.
- **Measurement caveats.** Build times were taken on a shared, busy machine. The LOC counts
  include policy tables. The TOML count covers only the 8 rules it can express.

## Evidence

| Claim | Source | Quote |
| :-- | :-- | :-- |
| R4 and this ADR's obligation | [plan Risks](../plans/plan-001-james-dixson-c3af0a/plan.md) line 251 | "AppSpec expressiveness is insufficient for provenance rules and the plan quietly hard-codes them … ADR 0007 must list rules the TOML validator cannot express" |
| The experiment's scope | [plan Issue 3.4](../plans/plan-001-james-dixson-c3af0a/plan.md) line 156 | "re-express `provenance.toml`'s rules in ascent (compile-time Datalog) and in rhai (runtime script) against the same fixtures; measure LOC, build time, and which rules each cannot express" |
| ascent fits fixed edge and transition rules | [exp-003 §4](../plans/plan-001-james-dixson-c3af0a/findings/exp-003-crate-landscape.md) line 48 | "proc-macro Datalog over Rust types; rules compiled at build time; lattices; good for static edge/transition rules" |
| Compiled vs runtime-editable split | [exp-003 §4](../plans/plan-001-james-dixson-c3af0a/findings/exp-003-crate-landscape.md) line 55 | *inferred* "ascent/crepe fit 'allowed edges, state transitions, validations' when the rule set is fixed at compile time; cozo/nemo/egglog fit when rules must be user-editable at runtime" |
| rhai is the stable scripting host | [exp-003 §5](../plans/plan-001-james-dixson-c3af0a/findings/exp-003-crate-landscape.md) line 61 | "mature `Engine::register_fn`; 1.x stable" |
| The rule layer sits over the store; no graph+Datalog store exists | [exp-003 Implications](../plans/plan-001-james-dixson-c3af0a/findings/exp-003-crate-landscape.md) line 102 | "the rule layer must sit over SQL/RDF, with rules either compiled (ascent) or interpreted (rhai/steel/scryer)" |
| Recommended picks | [exp-003 table](../plans/plan-001-james-dixson-c3af0a/findings/exp-003-crate-landscape.md) lines 113–114 | "ascent 0.8 (compile-time rules over graph edges)"; "rhai 1.26 (stable embed, register_fn)" |
| Ascent alone evaluates over host data | [001 Summary](../research/001-memory-dsl/Summary.md) lines 49–50 | "only Ascent documents evaluating rules over host-owned data structures (BYODS), and it is compile-time" |
| Fewest-copy path | [001 Summary](../research/001-memory-dsl/Summary.md) lines 296–297 | "The concrete Rust path with the fewest copies is Ascent + BYODS for the fixed rule set" |
| Scripting only for needs fixed rules cannot meet | [001 Summary](../research/001-memory-dsl/Summary.md) lines 319–320 | "A steel or rhai spike only if a user-authored traversal need arises that the fixed Datalog rules cannot express" |
| Rule engine deferred with revisit conditions; 0007 is the input | [ADR 0011 Decision](0011-dsl-and-ontology-verdicts.md) | "Revisit after two things exist: a measured benchmark at about 10k nodes / 20k edges … and a BYODS prototype … ADR 0007's ascent-vs-rhai comparison (Issue 3.4) is the in-plan input to this." |
| ADR 0003 deferred the engine here | [ADR 0003 Decision](0003-open-kind-and-appspec.md) | "Whether AppSpec rules are expressed only as the TOML validator above, compiled through ascent Datalog, or scripted in rhai is **explicitly deferred to ADR 0007 (Issue 3.4)**" |
| Measured | `crates/pim-rules-probe` | `tests/compare.rs`: `rules_probe_toml_validator`, `rules_probe_engines_match_every_fixture`, `rules_probe_every_rule_has_a_fixture`, `rules_probe_rhai_rules_change_without_rebuild` (4 pass, `--all-features`). The matrix, LOC and eval timings come from `src/bin/probe-report.rs`. Build times come from clean `CARGO_TARGET_DIR`s per feature. |
| Inexpressible rules pinned in core | `crates/pim-core/tests/appspec_apps.rs` | `appspec_provenance_app_inexpressible_rules_are_accepted`, `appspec_guidance_app_inexpressible_rules_are_accepted` |
