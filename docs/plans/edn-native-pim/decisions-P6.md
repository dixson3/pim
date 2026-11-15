---
type: Decision request
plan: docs/plans/edn-native-pim/plan.md
phase: P6 (pim-pan.7), with consequences for P7 (pim-pan.8) and P8 (pim-pan.9)
status: accepted — ship process AppSpec and bounded execution (1=yes, 2=A)
created: 2026-11-15
author: James Dixson
---

# P6 decision: ship the process AppSpec and bounded execution (B-5, B-6)

## Operator decision — 2026-11-15

The operator selected **“Bounded execution (Recommended)”** in the interactive coordinator's structured decision question. This accepts Decision 1 = yes and Decision 2 = A below for this plan's scoped P6 slice. Ship the process AppSpec and implement acyclic task/exclusive-gateway execution in `pim-app`, with separate run/occurrence/attempt identities and journaled durable resume. Continue P6, P7 and P8 automatically under the existing authorization. Unsupported constructs remain explicitly refused. This does not close or settle all work in #25, #37, #38 or #40.

## Decision context

P0–P5 and P7a are complete, independently reviewed and validated. The source is uncommitted, left for operator review. Two of the remaining phases introduce **new process semantics** that neither the plan nor any accepted contract has settled:

- **P6** needs B-5 and B-6.
- **P7's process parity** inherits them.

Before the decision above, the standing continuation authority did not cover picking those semantics. The operator has now accepted the grouped recommendation. Every other open item was resolved by ordinary choices; see "Already resolved by the controller" at the end.

## Evidence

- **No accepted profile.** P0's contracts.md C12 marks execution **blocked (B-5)** and the process app **proposed (B-6)**.
- **The process-semantics owners are all open:**
  - #25 `pim-pfw`: run ownership and identity.
  - #37 `pim-d5c`: BPMN semantics study.
  - #38 `pim-xon`: core-versus-app factoring. It says: "do not make core a BPMN-only engine or move authoritative execution into a CLI adapter."
  - #40 `pim-b9x`: H3 hydration. It says it should "Implement a bounded end-to-end BPMN application … **after its semantic profile and core/app contracts are accepted**."
- **What already works for process definitions:**
  - A proposed `process` AppSpec sketch (S-03, `fixtures/sketch/process-app.sketch.toml`) parses under the real `AppSpec::from_toml`.
  - The F-04 Momotron research process lowers to 38 iotas with non-blocking `sequence-flow`/`element-of` edges, measured against real `pim-core`.
  - `pim-document` already parses process scope forms and refuses unsupported BPMN constructs.
  - None of this is shipped.
- **Momotron's actual behaviour** (contracts.md §M) gives a concrete candidate:
  - DAG-only graphs;
  - exactly one start and one end;
  - exclusive gateway routing from `outputs.route`, otherwise `default`;
  - unselected branches skipped;
  - bounded rework as new attempts;
  - separate run state per run.

## Decision 1 (B-6): ship a `process` AppSpec?

**Recommended: yes, as a fourth shipped app (`apps/process.toml`), with the S-03 shape.** That shape is:

- kinds `process`, `start-event`, `end-event`, `task` and `exclusive-gateway`;
- non-blocking edge types `sequence-flow` and `element-of`.

Why this is recommended:

- It is an app, not a core change: ADR 0003 open kinds and ADR 0012 shipped apps.
- It keeps flows out of dependency readiness, as #38 requires.

Alternatives:

- **(b) Test/catalog-only.** Callers pass the app document explicitly. Nothing ships, and P6 and P7 still need Decision 2.
- **(c) Defer.** Process definitions stay unloadable by default (F-04 gives `app_unresolved`).

## Decision 2 (B-5): accept a bounded execution profile for this plan's P6 slice?

**Recommended option (A): accept the C12 proposal as a bounded first slice of #40**, explicitly *not* closing #25, #37, #38 or #40.

The profile has these parts:

- **Identity.** Runs, occurrences and attempts are graph nodes:
  - `process-run`, linked to its definition by `instance-of`;
  - `occurrence`, linked by `occurrence-of` to the element and by `in-run` to the run;
  - `attempt`, linked by `attempt-of` to its occurrence.
  - Two runs never share occurrences. A retry is a new attempt and never overwrites an earlier one.
- **States and activation.** Activation follows Momotron's `classify`/`settle` (C12):
  - states are pending, running, succeeded, failed, skipped and blocked;
  - start and end auto-succeed;
  - the gateway routes from `outputs.route`, otherwise from `default`, otherwise it fails;
  - unselected branches are skipped.
- **Scope.** Acyclic graphs with exclusive gateways only. Everything in the C12 unsupported register is refused with `unsupported_bpmn_construct`. That includes parallel and inclusive gateways, loops, timers, messages and subprocesses.
- **Where activation lives:**
  - a `pim-app` application-layer module plus a `process` builtin, run through the existing app dispatch;
  - **journaled** advancement: every transition is an ordinary mutation, so freeze, restore and resume work unchanged;
  - no `pim-core` change and no new rule evaluator, consistent with ADR 0007 and ADR 0011.
- **Momotron's role.** Momotron stays the external executor. PIM decides which work is actionable; Momotron runs agents and commands and reports results through PIM's app interface.

Consequences of (A):

- P6 implements and tests traces T1–T6 from `fixture-matrix.md`.
- P7 can then reach behavioural parity with Momotron's research process.
- The profile becomes a concrete input for #38 and #40, which may later supersede it.

Alternatives:

- **(B) Activation as a `pim-core` function, as readiness is.** This would need an ADR 0005/0007 disposition, and it pre-empts #38's core-versus-app factoring. Not recommended now.
- **(C) Definitions only, no execution in PIM.**
  - P6 shrinks to definition loading, the C12 topology validation and the unsupported register.
  - Process runs stay in Momotron's own ledger.
  - P7 delivers plan-level parity (epics, issues, dependencies, executors and checks as data) and EDN process *definitions* consumed by Momotron's existing runner. It does not deliver PIM-side run state.
  - This is the lowest-risk option, but it does not meet the plan's P6 acceptance (two runs, routing, mid-run resume) inside PIM. The plan would be recorded as delivering a reduced P6.
- **(D) Stop the plan after P5/P7a.** Leave P6, P7 and P8 open until #37, #38 and #40 conclude.

## What happens with each choice

| Choice | Next work |
| :-- | :-- |
| 1 = yes, 2 = (A) | P6 full (bounded profile), then P7 full Momotron parity, then P8. |
| 1 = yes or (b), 2 = (C) | P6 reduced (definitions and validation), then P7 plan parity plus EDN process definitions, then P8, with a recorded reduced scope. |
| 2 = (B) | ADR disposition work before P6. |
| 2 = (D) | P8 qualification of P0–P5 and P7a only. The epic stays open. |

## Already resolved by the controller (ordinary choices within accepted architecture; recorded in contracts.md "Amendments")

- **B-1:** lineage and metadata are stored in the journal on the `_config` binding node, with no new kind and no schema change.
- **B-3:** option (c), built-in alias tables only. `(form …)` is refused because it is still a proposal.
- **B-4:** Option A. EDN app definitions compile to canonical AppSpec TOML.
- **B-10:** serde_json `float_roundtrip`, a decode-accuracy defect fix.
  - Measured drift went from 3,166 iotas (200 ids) to 0.
  - H0 `all` passes.
  - **Please tell the #27 / current-format owner.**
- **B-7, provisional:** the native binding path, delivered by P7a. It routes through the `Pim` envelope facade, not the lossy #47 `Facade`.
- **B-9, conservative default:** no TOML or YAML entry point is removed in this plan. Removal needs a separate operator approval.

## Also for operator attention

- **Uncommitted source.** All P1–P5 and P7a production changes remain **uncommitted** in the working tree, as instructed. The baseline is `d60bacc`; the per-phase evidence lists the files. Please review and commit, or give authority to commit, when convenient.
- **Formatting baseline.** `cargo fmt --all --check` fails on pre-existing `crates/pim-regression` drift. That drift is not from this plan, and CI would fail on it independently.
