# ADR 0008: Formulas are a beads TOML subset poured by a public-API library function in one transactional apply; composition, typed vars and re-pour idempotency are deferred

**Status:** accepted
**Date:** 2026-10-22
**Plan:** plan-001-james-dixson-c3af0a (Issue 4.3)

## Context

pim needs DAG templates ("formulas") that agents instantiate into the store, the role
`bd mol pour` plays in beads. Issues 4.1 and 4.2 built the parser, hydrator and pour in
`crates/pim-formula`; this record fixes the model and records the gap against beads.

The questions:

1. **How much of beads' grammar.** beads' formula layer is about 11.6k lines and includes
   `extends`, `expand`, `advice`, `compose`, aspects, `loop` (count/range/until) and
   `on_complete.for_each`. The plan's premise that beads had no partials or loops was wrong
   (exp-002 §C).
2. **Where pour lives and how it reaches the store.** exp-001 requires the formula engine to
   be a separate crate with no privileged access to the store, and the expansion to be
   transactional. pim node ids are content hashes of the create iota (ADR 0002), so they are
   not known before `Store::apply` assigns them. That clashes with a single batch that
   creates nodes and then wires edges between them.
3. **Re-pour, idempotency, typed variables.** Issue 5.2 will re-pour a formula partial from a
   trigger to build a bounded loop, so the semantics of pouring twice matter. beads variables
   are strings, and its `type` field is advisory only.

The alternatives were: (a) port beads' composition layer whole; (b) the measured beads subset
plus a library pour; (c) put formulas inside `pim-core`. (a) was rejected on size, since
composition is most of beads' complexity. (c) breaks the separate-crate constraint.

## Decision

Formula v1 is the beads TOML subset (`formula`, `vars` with default/required/enum, `steps`
with `id/title/description/type/labels/metadata/priority/needs|depends_on/condition/children/
loop.count|range/gate`). It is poured by `pim_formula::pour(store, ns, formula, opts)`, a
public-API library function, as **one** `Store::apply` batch. The output is key-compatible with
`bd mol pour --json`.

- **Two passes, one transaction.** Pass 1 hydrates the template (vars, conditions, static loop
  expansion) and emits all creates: the root, every step, and a sibling gate node per gated
  step. The new additive core method `Store::predict_create_ids` returns the exact ids those
  creates will get, and these fill `id_mapping`. Pass 2 adds the edges through `id_mapping`,
  plus a `LabelAdd` op per label. Both passes go in a single `apply`, so a failure (missing
  attach target, AppSpec violation, blocking cycle, hydration error) writes nothing. After the
  apply, `pour` checks the assigned ids against the prediction.
  `Formula::plan_pour` returns the batch without applying it. This is the dry run, and
  `pim formula pour --dry-run` uses it.
- **Only public API.** `predict_create_ids` is the one core addition. It is public and
  generic, and it reuses the same iota builder as `apply`, so it cannot drift from it. Core
  knows nothing about formulas.
- **Edge direction follows beads.** An edge points from the dependent to its dependency,
  matching beads' `(issue_id, depends_on_id, type)`. `needs` becomes `step -blocks-> need`, a
  gate becomes `step -blocks-> gate`, and nesting becomes `child -parent-child-> parent`. A
  gate is a sibling: it shares its step's parent. Edge and node vocabularies are
  `PourOptions` fields. The defaults are `blocks`, `parent-child`, `gate`, and root kind
  `epic`. beads uses `molecule` for the root, but pim's `issue` app declares
  `task/epic/gate`.
- **Output contract.** `PourResult` serializes to `{attached, created, id_mapping,
  new_epic_id, phase}`, the same keys and value types as `bd mol pour --json` (bd 1.1.0).
  The `id_mapping` keys are the formula name (root), `<formula>.<step-id>` and
  `<formula>.gate-<step-id>`. `attached` is always `0` and `phase` is always `liquid`.
  `schema_version` comes from pim's envelope rather than the payload.
- **Provenance on nodes.** Every poured node carries `formula` and `step_id` props. The root
  also carries `formula_vars` (the resolved vars), in the role of beads'
  `source_formula`/`source_location`.
- **Re-pour = fresh subgraph.** Each pour creates new nodes. Ids include the lamport stamp, so
  two pours of the same formula with the same vars are disjoint. There is no upsert, and
  idempotency is the caller's job, as in beads. `PourOptions::attach_to` hangs the new root
  under an existing node with a `parent-child` edge. This is the hook Issue 5.2's trigger uses
  to re-pour a partial once per loop iteration.
- **Variables are strings.** `[vars.x] type = ...` is parsed and carried but not enforced.
  Conditions compare strings and test truthiness (`""/false/0/no/off` are false). This matches
  beads, where `VarDef.Type` is advisory.
- **Loops are static.** `loop.count|range` expands at hydrate time into `<id>-1..<id>-N`
  chained by `needs`. A runtime loop (`until`, `on_complete.for_each`) is not part of the
  formula model; it is trigger + re-pour (Issue 5.2, ADR 0009).

### Deferred list

The parser reports these keys as warnings and otherwise ignores them. Each entry needs its own
decision before it is implemented.

| Feature (beads) | Status in v1 | Revisit when |
| :-- | :-- | :-- |
| `extends` (inherit vars/steps, override by step id) | deferred | a second formula wants to share a base; needs a merge rule for `needs` across parents |
| `expand` / `expand_vars` (inline another formula) | deferred | partial reuse beyond `attach_to` re-pour; must keep `id_mapping` keys unique (`<formula>.<expanded>.<step>`) |
| `compose` bond points, `advice`/`pointcuts`/aspects | avoided | no use case; it is the bulk of beads' 11.6k lines |
| `on_complete.for_each` (runtime fan-out from step output) | deferred | typed step outputs exist; covered meanwhile by trigger + re-pour |
| `loop.body`, `loop.until` / `loop.max` | deferred | ADR 0009 decides native loop vs trigger |
| `waits_for` (fan-in gate, `waits-for` edge) | deferred | the issue app's `waits-for` readiness is settled (Issue 3.3) |
| typed vars (`int`/`bool` coercion, numeric comparisons), var `pattern` | deferred | a formula needs numeric conditions; it would break beads parity |
| re-pour idempotency key (e.g. `pour_key = hash(formula, vars, attach_to)` checked before apply) | deferred | the 5.2 trigger shows duplicate pours in practice; for now callers check `formula`/`step_id`/`formula_vars` props |
| `--attach` proto bonding (`attached > 0`), `phase = vapor` / wisps | deferred | the unsynced-entry class exists (exp-002 §E wisps row) |
| step `assignee`, `notes`; gate `id`/`repo`, `gh:*` / `mail` gate types | deferred | the gate model (Issue 5.1) needs them; the gate types now accepted are `human/auto/command/timer/external` |

## Consequences

- **Easier.** Any front end (CLI, bindings, a trigger) can pour by calling one function, and
  the result is atomic. Tooling that parses `bd mol pour --json` can read pim's `data`
  payload unchanged. Because a dry run predicts exactly the ids the real pour assigns (when
  nothing is written in between), plans can be previewed and diffed.
- **Harder.** `predict_create_ids` is valid only if the batch is the next write to that store.
  A caller that splices a pour plan into a larger batch must put the plan's creates first, or
  re-plan. Root kind `epic` instead of `molecule` is a vocabulary divergence that
  beads-interop tooling has to map.
- **Owed.** ADR 0009 decides loops (native vs trigger + re-pour) and whether a re-pour
  triggered on two clones can duplicate. That ADR decides between the deferred idempotency
  key and a different mechanism. Composition (`extends`/`expand`) waits for a concrete second
  formula.

## Evidence

| Claim | Source | Quote |
| :-- | :-- | :-- |
| beads' formula layer is large and includes composition | [exp-002 §C](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 37 | "`internal/formula/{types,parser,expand,advice,controlflow,condition,stepcondition,range}.go` (~11.6k lines incl. tests)" |
| Premise corrected: beads has partials and loops | [exp-002 §C](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 67 | "`extends`, `expand`, `advice`, `compose`, `loop`, `on_complete.for_each` all exist" |
| No re-pour/upsert in beads; vars are strings | [exp-002 §C](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 67 | "no re-pour/upsert (pour always creates new issues; idempotency is on the caller) … variables are strings only (`VarDef.Type` is advisory)" (*inferred* in the finding) |
| Pour is two passes through `idMapping`; gate is a sibling issue + `blocks` edge | [exp-002 §C](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 66 | "a step with `gate` additionally emits a sibling issue `<proto>.gate-<step-id>` of type `gate` … plus a `blocks` edge step→gate … pass 2 rewires every edge through `idMapping`" |
| Output JSON keys | [exp-002 §C](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 66 | "Output JSON: `{new_epic_id, id_mapping{old→new}, created, attached, phase}`" |
| Borrow the TOML core verbatim, avoid composition in v1 | [exp-002 §E](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) lines 93-94 | "Formula TOML core (vars, steps, needs, gate, condition, children) \| borrow verbatim" / "extends/advice/aspects/compose bond points \| avoid (v1) \| 11k lines; mark as later" |
| Keep static loops, defer runtime fan-out | [exp-002 §E](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 95 | "keep `loop.count\|range`; defer runtime for_each" |
| Gate shape | [exp-002 §E](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 96 | "Gate as sibling issue + `blocks` edge, `await_type/await_id/timeout` \| borrow verbatim" |
| Scope v1 to the borrow rows | [exp-002 Implications](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 104 | "the pour algorithm is two passes over a flat issue list + edge list with an `idMapping`; gates are just a second issue per step" |
| Keep the `id_mapping` output contract | [exp-002 Recommendations](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 111 | "keep `id_mapping` and `{new_epic_id, created, phase}` JSON output verbatim for tooling compatibility" |
| Blocking edge vocabulary includes `parent-child` | [exp-002 §D](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 72 | "blocking: `blocks parent-child conditional-blocks waits-for`" |
| Formula is a separate crate; expansion transactional | [exp-001](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 27 | "**separate crate, no privileged access** … declarative template, dynamic fan-out, **transactional** expansion" |
| Formula engine uses only public API | [exp-001](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 84 | "Formula engine uses only public API" |
| Key set, key shape, root type and edge directions of a live pour | measured in Issue 4.2 against bd 1.1.0 in a temp repo | `{"attached":0,"created":4,"id_mapping":{"demo":…,"demo.a":…,"demo.b":…,"demo.gate-b":…},"new_epic_id":…,"phase":"liquid","schema_version":1}`; root `issue_type` `molecule`; `b` depends on `a` (`blocks`), on `gate-b` (`blocks`) and on the root (`parent-child`); gate title `Gate: human` |
| pim implementation | `crates/pim-formula/src/pour.rs`; tests `crates/pim-formula/tests/pour.rs` (13 `pour_*` tests); `crates/pim-cli/tests/formula_pour.rs` | `pour_is_one_transaction_and_rolls_back_on_error`, `pour_json_keys_compatible_with_bd_mol_pour`, `pour_twice_creates_fresh_disjoint_subgraphs`, `pour_attach_to_hangs_root_under_existing_node` |
