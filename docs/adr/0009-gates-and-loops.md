# ADR 0009: Loops are formula partials re-poured by a store trigger that fires only on local writes; no native loop construct

**Status:** accepted
**Date:** 2026-10-22
**Plan:** plan-001-james-dixson-c3af0a (Issue 5.3)

## Context

Plan objective 7 asks for "Gates as a first-class use case; loops possibly expressible as a
formula partial that the store can re-trigger" (plan.md lines 45–46). Issue 5.1 built gate
semantics (`crates/pim-core/src/gate.rs`). Issue 5.2 added a trigger hook and a bounded loop
(count 3). This record settles three questions:

1. **Loop model.** A runtime loop can be built in two ways. One is the 5.2 path: a formula
   partial that a trigger re-pours once per iteration. The other is a native loop construct
   inside the formula or the store (beads' `loop.until` / `loop.max` / `on_complete.for_each`,
   which ADR 0008 deferred to this record; 0008 lines 75–77, 89–90).
2. **Remote closes.** Does a trigger fire when a close comes from another clone through the
   git backend's fetch (Issue 2.4 sync, `crates/pim-git/src/sync.rs`)? And how does pim stop
   two clones from both running the same trigger?
3. **DSL questions.** What must the DSL research (Epic 7, ADR 0011) answer before loops go
   further?

What 5.2 built (commit `dc4ddaf`):

- **Triggers** (`crates/pim-core/src/trigger.rs`).
  - `Store::on_close` and `Store::on_gate_resolved` register `FnMut(&mut Store, &Event)`
    callbacks.
  - After each successful `Store::apply`, the store derives events from the iotas it just
    committed. `Close` means an `Op::Close` moved a node from open to closed. `GateResolved`
    means a gate node went from unresolved to closed, or to `status = resolved`.
  - Dispatch is synchronous and runs in registration order and iota order.
  - A write made inside a trigger does not recurse. Its events are queued behind the current
    event, breadth-first, with `depth + 1`.
  - Two limits stop a runaway chain: `max_depth` (default 64) and `max_events` per top-level
    apply (default 1024).
  - A trigger error, or a dropped event, is recorded as a `TriggerFailure`. The apply is
    never failed and never rolled back.
- **Loop demo** (`crates/pim-formula/tests/trigger_loop.rs`). Each iteration is a pour of the
  `loop-body` partial with `PourOptions::attach_to` the loop node. The counter is stored in
  the data: each iteration root has `formula_vars.iteration`, and the loop node has `count`.
  The trigger is therefore stateless.
- **Poured gates now carry their definition.** `pour` stores
  `GateSpec::from_formula_parts(...)` in the gate node's `gate` prop
  (`crates/pim-formula/src/pour.rs` lines 216, 320). Before this, `pim gate resolve` reported
  "not a gate" on every poured gate. `auto` gates have no condition to record, so they get no
  `gate` prop. A command gate with no `await_id` fails the pour.

## Decision

pim expresses a runtime loop as **growth**: a trigger re-pours a formula partial once per
iteration, and the loop bound is stored as data. pim adds **no native loop construct** (no
`loop.until`, no `on_complete.for_each`, no evaluator in the store). A trigger fires **only
on writes this replica makes through `Store::apply`**. It never fires on iotas that arrive
through `GitJournal::sync` + `Store::rebuild`.

Rules:

- **Static loops stay in hydration.** `loop.count|range` unrolls at pour time (ADR 0008).
  Runtime iteration is trigger + re-pour, and nothing else.
- **The graph stays acyclic.** An iteration is a new subgraph. It is attached to the loop
  node by `parent-child`, and nothing loops back. The write-time cycle check on blocking edges
  (ADR 0004 line 49) stays in force.
- **Store loop state as data, not in trigger memory.** The iteration number goes on the
  iteration root (`formula_vars`). The bound goes on the loop node (`count`). The trigger
  only reads them. Any replica that folds the same journal then makes the same decision.
- **Edge-triggered on local writes only.** Events come from `apply`, never from `rebuild`
  (trigger.rs lines 17–19). Each `Close` iota is therefore acted on by exactly one replica:
  the one that wrote it. A sequential hand-off between clones does not fire twice. This is
  measured, not inferred (see Evidence).
- **A concurrent close is a known duplicate.** If two clones close the same node before
  either syncs, both write a `Close` iota. Both triggers fire, and the merged journal holds
  two copies of the next iteration. Node ids include replica and lamport, so the copies do
  not collide (`trigger_concurrent_close_on_two_clones_duplicates_iteration`). The follow-on
  build must close this gap with a deterministic **pour key**. ADR 0008 deferred the key
  (line 93). This record makes it a requirement:
  - every trigger re-pour stamps `pour_key = hash(loop node id, formula, resolved vars)` on
    the new root;
  - a trigger does not pour when a live root with that key already exists locally;
  - after a sync, a level-triggered reconcile keeps the root whose create has the lowest
    `(lamport, replica)` for each `pour_key`, and tombstones the others. Every replica
    computes the same winner, and tombstoning a node twice changes nothing, so any replica
    may run the reconcile.
- **A missed firing is repaired by the same reconcile.** A trigger fires only where it is
  registered. A close written by a front end that has no loop trigger (today the CLI
  registers none) stalls the loop. The reconcile also scans for closed iterations with
  `iteration < count` and no successor `pour_key`, and pours the missing successor. Because
  of the pour key, that is safe on any replica.
- **Triggers never fail or undo the write that caused them.** Errors and limit hits are
  reported through `Store::trigger_failures`. `pim-core` stays front-end-free: it has no
  threads and writes nothing to stdout or stderr.

## Consequences

- **Easier.**
  - A loop is ordinary data. Every iteration is in the journal: one root create, one gate
    close and one root close per iteration, asserted in
    `loop_terminates_after_count_iterations_via_gate_trigger`.
  - A cold rebuild reproduces the projection, and replaying history never re-runs side
    effects.
  - Termination has two guards. The bound is in the data, and the store's depth limit stops
    a buggy trigger that has no bound (`loop_terminates_even_without_a_count_via_depth_guard`).
  - Gates poured from formulas can now be resolved with `pim gate resolve`.
- **Harder.**
  - Triggers are Rust closures registered at runtime. They are not declared in a formula or
    an AppSpec, so they do not sync, and each front end must install them itself.
  - Until the pour key and the reconcile exist, a loop driven from two clones at once can
    duplicate an iteration.
  - A trigger error leaves the write committed with no follow-up action. Callers must read
    `trigger_failures`.
- **Deferred / owed.**
  - The `pour_key` idempotency key and the post-sync reconcile (rules above).
  - A declarative trigger binding, for example `[steps.on_close] repour = "loop-body"` in a
    formula or an AppSpec rule, so that the CLI and the bindings install triggers from data.
  - The `until` / `max` predicate question, which waits on the DSL research below.
- **What the DSL research (Epic 7) must answer before loops go further.** ADR 0011 defers the
  formula/execution language. Its revisit condition is "a written formula-as-growth design
  that shows a loop and a partial application as unrolled traces" (ADR 0011 lines 84–88,
  153; 001 Summary lines 316–318). This record and the 5.2 tests supply the loop half, as a
  journal trace. Still open:
  1. **Partial application as an unrolled trace.** `expand` / `extends` are deferred
     (ADR 0008 lines 86–87). Today `attach_to` is the only composition. The design document
     must show a partial applied with bound vars as growth, not as a call.
  2. **Rules or code for the loop predicate** (C1, unresolved; 001 Summary line 167; ADR 0011
     lines 140–143). A `count` bound needs no language. An `until` predicate does. It can be
     a stratified Datalog rule over the projection; "a Datalog layer cannot host unbounded
     loops by construction" (001 Summary lines 181–182, citing EX13). That route waits on ADR 0011's deferred Ascent benchmark
     and BYODS prototype (ADR 0011 lines 79–83). Or it can stay harness code, the position of
     the single local source, EX14 (001 Summary line 152).
  3. **Where non-termination is bounded.** "A task that emits a new molecule is a macro that
     expands stochastically and may not terminate" (001 Summary line 153). The depth guard
     bounds only one synchronous dispatch. A loop driven by the harness across sessions is
     bounded only by its data (`count`). The research must say whether a hard `max` must
     always be present.
  4. **Whether trigger bindings belong in the DSL.** If triggers become declarative (owed
     above), the binding language is part of the formula layer that ADR 0011 deferred. It
     must not become an eval loop inside the store (ADR 0011 line 99).

### Audit follow-up (2026-10-25)

[Gate types, execution authority and partial-success semantics](https://github.com/dixson3/pim/issues/8)
are captured for research and a future plan/ADR. This includes time-dependent satisfaction,
command execution policy and the separation between recording results and closing a gate.
The issue does not approve a redesign or change this record's local-write-only trigger rule.

## Evidence

| Claim | Source | Quote |
| :-- | :-- | :-- |
| The plan framed loops as a re-triggered formula partial | [plan.md](../plans/plan-001-james-dixson-c3af0a/plan.md) lines 45–46 | "loops possibly expressible as a formula partial that the store can re-trigger" |
| Runtime loops were deferred to this record | [ADR 0008](0008-formula-model.md) lines 75–77 | "A runtime loop (`until`, `on_complete.for_each`) is not part of the formula model; it is trigger + re-pour (Issue 5.2, ADR 0009)." |
| beads has native loops, but no re-pour or upsert | [exp-002 §C](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 67 | "`extends`, `expand`, `advice`, `compose`, `loop`, `on_complete.for_each` all exist … no re-pour/upsert (pour always creates new issues; idempotency is on the caller)" (*inferred* in the finding) |
| Keep static loops, adapt runtime ones | [exp-002 §E](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 95 | "keep `loop.count\|range`; defer runtime for_each" |
| Iteration as growth, with loop control outside the store | [001 Summary](../research/001-memory-dsl/Summary.md) line 152 (EX14, single local source) | "A DAG has no back-edges. ybeads expresses \"refine until good enough\" not as a cycle but as monotonic growth … the loop control lives in yharness, not ybeads" |
| The research answer is growth, not an eval loop | [001 Summary Q2](../research/001-memory-dsl/Summary.md) lines 175–178 | "the evidence supports doing so only at the level of a deterministic graph-rewrite algebra — pour, gate-resolve, discovered-from growth — not as an eval loop inside the store" |
| Formula language deferred; revisit with a growth design | [ADR 0011](0011-dsl-and-ontology-verdicts.md) lines 84–88 | "Loops and recursion stay *growth* … Revisit with a written formula-as-growth design that shows a loop and a partial application as unrolled traces … This matches the trigger + re-pour loop in Issue 5.2 / ADR 0009." |
| C1 (rules vs code) is unresolved | [001 Summary](../research/001-memory-dsl/Summary.md) lines 167–169 | "The disagreement (C1 in triangulation) is whether the surrounding control flow is rules or code; the evidence does not resolve it" |
| A loop can run with a bound and stops on its own (count 3), and every iteration is journaled | `crates/pim-formula/tests/trigger_loop.rs` line 148, `loop_terminates_after_count_iterations_via_gate_trigger` (measured: `cargo test -p pim-formula loop_terminates`, 3 passed) | asserts iterations `[1, 2, 3]`, 3 root creates, 3 gate closes, 3 root closes, and rebuild equality |
| A loop driven only by the trigger stops at `count` with queued, non-recursive dispatch | `trigger_loop.rs` line 243 (measured) | `assert_eq!(s.triggers_dispatched(), 3)` with depths 0, 1, 2 |
| The depth guard bounds a trigger that has no bound | `trigger_loop.rs` line 301; `trigger.rs` line 468 (measured) | depth-8 event dropped and recorded as a `TriggerFailure` |
| Rebuild does not fire triggers | [trigger.rs](../../crates/pim-core/src/trigger.rs) lines 17–19; test line 383 | "Events are derived only from local `apply` calls. Iotas folded by [`Store::rebuild`] … emit nothing" |
| Sync delivers remote iotas by rebuild, not by apply | [sync.rs](../../crates/pim-git/src/sync.rs) lines 96–98 | "Callers holding a [`pim_core::Store`] must [`pim_core::Store::rebuild`] afterwards to fold pulled iotas." |
| A remote close arriving via sync does not fire, so there is no duplicate | `crates/pim-formula/tests/trigger_sync.rs` line 139 (measured, two tempfile clones and a bare remote) | receiving clone `triggers_dispatched() == 0`; iterations `["1", "2", "3"]`; projections equal |
| Concurrent closes on two clones duplicate an iteration | `trigger_sync.rs` lines 169–186 (measured) | `assert_eq!(iterations(&a), ["1", "2", "2"])` |
| Re-pour idempotency key was deferred here | [ADR 0008](0008-formula-model.md) line 93 | "re-pour idempotency key (e.g. `pour_key = hash(formula, vars, attach_to)` checked before apply) \| deferred" |
| Poured gates carry a resolvable definition | `trigger_loop.rs` lines 344, 389 (measured); CLI check (`pim formula pour` on the `yf-research` fixture, then `pim gate resolve --by operator`) | `"closed_now":true` |
