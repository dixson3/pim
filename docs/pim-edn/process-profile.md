# The supported process profile (bounded BPMN slice)

PIM can store process definitions and run them, within a deliberately small profile:

- acyclic flows of tasks and exclusive gateways, between exactly one start and one end;
- runs with separate run, occurrence and attempt identities;
- journaled advancement, so runs survive save, freeze, restore and resume.

PIM decides which work is actionable and records the results it is told about. It never runs
an agent, a command or a check: an external executor (Momotron) does that.

## Status

| What | Status |
| :-- | :-- |
| Everything this page describes as behaviour | **Implemented** in the reviewed working tree on baseline `d60bacc`, not yet committed |
| Authority | The operator accepted Decision 1 = yes (ship the `process` app) and Decision 2 = A (bounded execution) on 2026-11-15, **for this plan's slice only** ([decisions-P6.md](../plans/edn-native-pim/decisions-P6.md); contracts.md C12 and Amendments) |
| BPMN conformance | **Not claimed.** Constructs outside the profile are refused by name |
| The process-semantics investigations | **Still open:** #25 (run ownership and identity), #37 (BPMN semantics study), #38 (core versus app factoring) and #40 (H3 BPMN profile hydration). This slice is an input to them. It does not conclude them, and they may supersede it |
| Parallel split and join, loops, timers, messages, sub-processes and the rest of the [unsupported register](#unsupported-register) | **Proposed or unscoped.** Not accepted, not implemented |

## The `process` app

`process` is the fourth shipped app, embedded in the CLI and the bindings like the others. It
is authored in `apps/process.app.edn` and stored as its canonical compiled TOML (hash
`c306a45c…`; see [bundled apps](reference.md#bundled-apps)). The pre-EDN
`apps/compat/process.toml` keeps the original design comments.

| Kinds | Role |
| :-- | :-- |
| `process` (requires `title`), `start-event`, `end-event`, `task` (requires `executor`), `exclusive-gateway` (requires `outcomes`) | definition elements. Status is `open` or `closed`, a definition lifecycle, never run state |
| `process-run` (requires `process`), `occurrence` (requires `element`), `attempt` (requires `n`) | run state, written only by the `process` builtin |

| Edge types (all **non-blocking**, none with a readiness role) | From → to |
| :-- | :-- |
| `sequence-flow` | start-event, task, gateway → task, gateway, end-event |
| `element-of` | element → process |
| `instance-of` | process-run → process |
| `occurrence-of` | occurrence → element |
| `in-run` | occurrence → process-run |
| `attempt-of` | attempt → occurrence |

Flows are not dependencies, so AppSpec dependency readiness and the blocking-cycle check never
see them. The app enables **no `readiness` builtin**, which means `pim doc ready` on a process
instance is refused. Its one command is `run` (builtin `process`), which provides **process
activation**: a separate algorithm that never reports `ready` nodes.

## Writing a definition

See the [process forms](reference.md#alias-tables) and the example
[examples/review-process.edn](examples/review-process.edn):

```clojure
(namespace review-process {:app process}
  (process review {:title "Draft and review"}
    (start begin)
    (task draft {:title "Draft" :executor {:kind :agent :role "writer"} :rework {:max_cycles 2}})
    (task critique {:executor {:kind :agent :role "critic"}})
    (exclusive-gateway ok {:outcomes [:accept :refine] :default :refine})
    (task refine {:executor {:kind :agent :role "writer"}})
    (task publish {:executor {:kind :agent :role "publisher"}})
    (end done)
    (sequence-flow f1 begin draft)
    (sequence-flow f2 draft critique)
    (sequence-flow f3 critique ok)
    (sequence-flow f4 ok publish {:outcome :accept})
    (sequence-flow f5 ok refine {:outcome :refine})
    (sequence-flow f6 refine publish)
    (sequence-flow f7 publish done)))
```

Executor, check and parameter maps are stored as inert data.

### Definition rules

These rules are checked when a definition document is compiled (`validate`, `instantiate`,
`update`). They are checked again when a run starts, against the graph read from the store,
because generic writes can bypass the document compiler. Every violation is `invalid_process`
with a `rule` and a source location:

| Rule | Refused |
| :-- | :-- |
| `missing_executor` | a `task` without `:executor` |
| `invalid_outcomes` | gateway `:outcomes` that is not a non-empty vector of distinct names |
| `undeclared_default` | a gateway `:default` that is not one of its `:outcomes` |
| `invalid_rework` | `:rework` that is not a map with a non-negative integer `:max_cycles` |
| `start_event_count`, `end_event_count` | not exactly one start event or one end event per process |
| `flow_into_start`, `flow_out_of_end` | a flow into a start event or out of an end event |
| `missing_outcome`, `undeclared_outcome`, `duplicate_outcome` | a gateway outflow with no `:outcome`, an outcome not in `:outcomes`, or two outflows with the same outcome |
| `unexpected_outcome` | an `:outcome` on a flow out of anything but a gateway |
| `process_cycle_unsupported` | a sequence-flow cycle (anchored at the flow that closes it) |
| `unreachable_element`, `cannot_reach_end` | an element not reachable from start, or unable to reach end |
| `ambiguous_join` | an element that depends both on a gateway's branches and on a path outside them |
| `element_outside_process`, `cross_process_flow` | an element outside any `(process ...)` scope, or a flow between two processes |
| `run_state_in_definition` | a declared run-state node or run link |

A second outflow from a start event or a task is an implicit parallel split. It is refused as
`unsupported_bpmn_construct` with rule `implicit_parallel_split`.

A sequence-flow cycle and a dependency cycle are different things. A dependency cycle on
blocking edges is rejected by core at write time (`conflict`). A sequence-flow cycle is a loop,
which this profile refuses. Bounded rework takes its place.

## Run, occurrence and attempt identity

| Node | Created | Linked by | Meaning |
| :-- | :-- | :-- | :-- |
| `process-run` | `run-start` | `instance-of` → process | one execution of a definition |
| `occurrence` | `run-start`, **one per element**, in the same atomic batch | `occurrence-of` → element, `in-run` → run | that element within that run |
| `attempt` | each `run-claim` | `attempt-of` → occurrence | one try, numbered `n` = 1, 2, … |

Two runs of one definition never share an occurrence. A retry is a new attempt and never
overwrites an earlier one, so failed attempts stay in the history with their reason. Flows are
acyclic, so there is at most one occurrence per element per run. Run nodes carry no aliases, are
stamped like any other node and live in the definition's namespace. They are addressed by id or
unique id prefix. An occurrence can also be addressed as `RUN:ELEMENT-ALIAS`, for example
`1659dfb9…:review/draft`.

## States

| Node | States | Allowed moves (enforced by core through the app's transitions) |
| :-- | :-- | :-- |
| run | `running`, `completed` | running → completed |
| occurrence | `pending`, `running`, `succeeded`, `failed`, `skipped`, `blocked` | pending → running, succeeded or skipped; running → succeeded, failed, pending (a retry) or blocked |
| attempt | `running`, `succeeded`, `failed` | running → succeeded or failed |

States with no outgoing move are final. A gateway occurrence also records its `selection`, and a
task occurrence its rework `cycles`. The views also report each occurrence's derived
`activation`: `ready`, `waiting`, `blocked` or `skip`.

## Activation

Activation follows Momotron's behaviour (`edge_status`, `classify`, `settle`). A flow's status
comes from its source occurrence:

| Source state | Flow |
| :-- | :-- |
| skipped | *inactive* |
| failed or blocked | *broken* |
| not yet succeeded | *pending* |
| succeeded | *active*, except that a flow out of a gateway is active only when its `:outcome` equals the gateway's selection (otherwise *inactive*) |

A pending occurrence is then classified as follows:

- With no incoming flows, it is ready.
- With any broken flow, it is blocked.
- With any pending flow, it waits.
- With every flow inactive, it is skipped.
- Otherwise it is ready.

After every transition, PIM settles the run in topological order: it records `skipped` for
skipped occurrences and `succeeded` for ready start and end events, which never need an
attempt. A run is `completed` when every occurrence has succeeded or been skipped.

`run-ready` lists the actionable occurrences, with element, kind, title, executor and attempt
count. `run-show` lists every occurrence with its status, selection and attempts.

## Routing

An exclusive gateway is an occurrence like a task: the executor claims it and completes it, and
PIM chooses the route. The selection is:

1. the `outputs.route` that the gateway's predecessors reported on their latest successful
   attempts;
2. otherwise the gateway's `:default`;
3. otherwise nothing: the gateway occurrence fails.

A route that is not among the gateway's declared outcomes also falls back to `:default` in the
same way. The gateway's own attempt stores `outputs = {route, candidates}`, so a gateway that
feeds another gateway routes on it. Branches that are not selected are skipped.
[operations.md](operations.md#process-runs) shows `critique` completing with
`--outputs '{"route":"accept"}'`, the gateway selecting `accept`, `publish` running and `refine`
being skipped.

## Rework and failure

`run-fail` records the attempt as failed. For a task occurrence:

- while `cycles` < `rework.max_cycles`, the occurrence goes back to `pending` and `cycles`
  increases, so a new claim opens attempt `n + 1`;
- otherwise the occurrence becomes `blocked`.

`max_cycles` defaults to 1, as in Momotron, so a task gets `max_cycles + 1` attempts in total. A
failed gateway attempt fails its occurrence. Anything downstream of a failed or blocked
occurrence is blocked by activation.

**There is no recovery verb for a blocked occurrence.** Momotron's human recovery has no PIM
equivalent yet, so a run with a blocked occurrence stays `running`. `run-complete` and
`run-fail` accept `--attempt ID` to refuse unless that attempt is the running one.

## Pinning and guards

- **Pinned definitions.** `run-start` records `definition_sha256`, a digest of every element
  prop except the stamps and `status`, and snapshots each occurrence's element at start time.
  Two kinds of operation are then refused with `conflict` and document code
  `process_definition_changed` if the definition has changed:
  - any later write to the run;
  - any read of a *running* run.

  A *completed* run stays readable from its snapshots after the definition changes, and reports
  `definition_current: false`.
- **No mid-run definition changes.** Three paths are refused when they would change the
  definition of a process that has a running run: `doc update`, `doc set` (including
  `--frozen`), and generic writes such as `node update`.
- **Protected run state.** Generic verbs may not create, change or link run nodes:
  `appspec_violation` with rule `run_state_protected`. `--raw` is the explicit, recorded bypass.
  A damaged run shape gives `invalid_args` with a message prefixed `malformed_run:`, never an
  internal error.
- **Unguarded path.** The low-level Node/Python `Store`/`PimStore` facade does not apply these
  guards. It is documented as an unvalidated raw path (as with #47). Use `doc(...)` or the
  `Pim` facade.

## Where runs can be written

| Mode | Write path | Concurrency |
| :-- | :-- | :-- |
| Document (`pim doc run-* INST.edn`) | the instance file, under its lock | the lock plus optional `--expected-frontier` |
| Frozen (`pim doc --frozen run-* DB`) | the frozen LadybugDB store, under its exclusive lock, one native transaction | serialized; the loser re-reads and is refused |
| Generic LadybugDB store (`pim run …`) | one owner transaction per command, reading current committed state | serialized, as above |
| Git store | **read-only** for runs (`unsupported`) | none |

Every transition is an ordinary mutation in one atomic apply, so freeze, restore, export and
resume see runs exactly like any other history.

## Unsupported register

Each of these is refused with `unsupported_bpmn_construct`, naming the construct. None is
ignored, and none falls through to `unknown_form`.

**Recognized form names** (exactly as written):

| Category | Forms |
| :-- | :-- |
| gateways | `parallel-gateway`, `inclusive-gateway`, `event-based-gateway`, `complex-gateway` |
| sub-processes | `sub-process`, `subprocess`, `call-activity`, `event-sub-process`, `transaction` |
| repetition | `multi-instance`, `loop` |
| approval | `gate` (Momotron's approve/reject gate) |
| events | `timer-event`, `message-event`, `signal-event`, `conditional-event`, `error-event`, `escalation-event`, `compensation-event`, `cancel-event`, `terminate-event`, `boundary-event` |
| data | `data-object`, `data-store`, `association` |
| collaboration | `message-flow`, `collaboration`, `choreography`, `pool`, `lane` |

**Refused by validation:**

| Construct | How it is refused |
| :-- | :-- |
| implicit parallel split (two outflows from a start event or task) | rule `implicit_parallel_split` |
| AND-join | follows from refusing every parallel split |
| sequence-flow cycles and loops | `invalid_process` (`process_cycle_unsupported`); bounded rework instead |
| flow condition expressions | only declared `:outcome` labels exist |

**Not representable** (no form exists):

- BPMN XML import;
- Momotron planning-only features: `builtin` executor operations, `candidate: stage`, `phase`,
  `approval_gate` and `review_process`.

The Momotron integration reports these, and `gate` and `subprocess` steps, as explicit
`pim-gap` errors rather than dropping them ([format-transition.md](format-transition.md)).

## Executor responsibilities (outside PIM)

| PIM owns | The executor (Momotron) owns |
| :-- | :-- |
| definition validation, activation, gateway routing, skip | dispatching agents and scripts |
| run, occurrence and attempt identity; the process retry budget | running checks and deciding accept versus retry |
| durable, journaled state; concurrency refusals | parameter binding (`{param:…}`); `run-start` records no run parameters |

## Bounded-slice limits

All of these are recorded in [limits.md](limits.md). The main ones:

- no recovery from `blocked`;
- no run parameters;
- no definition export (`export --definition`) for process instances, because of scoped
  aliases (`unsupported`);
- the ordering of independent actionable steps differs from Momotron's YAML runner (alias order
  versus declaration order);
- #25, #37, #38 and #40 remain open.
