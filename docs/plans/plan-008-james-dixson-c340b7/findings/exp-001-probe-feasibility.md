---
type: Finding
okf_spec: OKF-PLAN
description: 'Existing views and replay interfaces support calibration, but every lifecycle alternative needs explicitly bounded model extensions; plan-006 A1 is not views-only.'
---
## Finding: EXP-001 — Feasible comparison with explicit model boundaries

### Approach Tested

Independent investigator `c8aa0516-8ff6-456` inspected source/AppSpecs, plan-006 probes and plan-007 handoff in an isolated worktree at `ac56c24`. No repository changes or bd operations were performed. This file preserves the load-bearing findings; it is not a claim that the parent reran the investigator's tests.

**measured, investigator-reported:**

```text
cargo test --locked --offline -p pim-core --test appspec --test readiness --test appspec_apps
exit 0: appspec 7 passed; appspec_apps 8 passed; readiness 10 passed
cargo test --locked --offline -p pim-core --lib trigger::tests
exit 0: 8 passed, 46 filtered out
git status --short
[empty]
```

These calibrate current-library behavior, not proposed lifecycle models. Parent independently read `AppSpec::effective_status` and `ListFilter` and confirmed the two authority/filter limitations below.

### Result

- **inferred:** core still has competing workflow representations. `crates/pim-core/src/model.rs::Op` includes Close/Reopen separate from Set; `merge.rs::Projection::fold` keeps a dedicated close register. `appspec.rs::effective_status` gives core closed precedence over `props.status`. Corroboration: `crates/pim-app/src/node.rs::status_ops` translates closed into Close and reopening into a property write plus Reopen; plan-006 S-LC-019/020 characterize the split. Removing core workflow authority requires a candidate contract and legacy fixture, not a claim about current behavior.
- **measured, parent source read:** `commands.rs::ListFilter` contains kind, one effective status, required labels and core-open filtering. **inferred:** real views exist but richer node/edge view expressions require a labeled extension. Corroboration: `apps/guidance.toml` declares active-status recall and `appcmd.rs::run` dispatches through `node.rs::select`. Selection excludes tombstones; generic listing does not universally hide completed records. The Node facade's status query differs from effective-status app selection.
- **inferred:** current local validation is atomic but not an arbitrary graph guard engine. `Store::apply` validates against a scratch projection then appends/folds; `transition_allowed` permits self-transitions. Corroboration: passing mutation tables assert unchanged journal/projection on refusal. Provenance P8 confidence acceptance is explicitly not expressible in shipped AppSpec validation; the separate rules probe does not prove enforcement.
- **inferred:** readiness separates candidate eligibility from satisfaction, but has no participation input. `readiness_with` and `Eval::satisfied` use AppSpec roles/states; tombstones satisfy dependencies. Corroboration: passing readiness status-gating tests. Therefore tombstoning an excluded unfinished prerequisite would change semantics and is not an admissible substitute.
- **inferred:** local event dispatch differs from replay. `Store::apply` emits after commit; `rebuild` directly folds without dispatch; triggers currently expose Close/GateResolved only. Corroboration: passing no-event-on-failed-apply/rebuild and post-commit-trigger-error tests. There is no demonstrated durable exactly-once host-effect guarantee.
- **inferred:** journal-prefix reconstruction is possible, but no shipped historical-query API or historical AppSpec policy was identified. `Journal::replay` supplies ordered iotas and `Materializer::fold` can reconstruct a prefix; `Iota.at` is display-only. Corroboration: plan-006 records no history API and its models retain separate history. Cutoffs must distinguish logical stamps, observed prefixes and wall time.
- **inferred:** AppSpecs are content-addressable but invocation-resolved. `crates/pim-app/src/config.rs::{fold,resolve,stamp_props}` records app/hash at creation; `Store::set_appspec` changes future rules without journaling a class event. Corroboration: command-definition rechecks mid-invocation. Creation stamps do not settle later rebinding or historical classification.
- **inferred:** mixed-app edges need core and app-surface probes. Mutation validates source namespace/spec while destination can differ; app arguments use namespace-scoped lookup; readiness uses one AppSpec. Corroboration: plan-006 S-LC-025 and plan-007 NB-4. Opaque Node refs and traversable edges must be tested separately.
- **inferred:** plan-006 A1 is not a views-only candidate: its hide action writes a domain hide-state. Corroboration: probe header, implementation and decision-package erratum agree. Reusing it unchanged would repeat the biased comparison.

Reusable infrastructure: plan-006 `probes/tests/baseline.rs`, `probes/src/lib.rs`, `probes/tests/lifecycle_models.rs`, legacy fixtures and `probes/run.sh`. Inspect/copy the needed pieces with attribution and pinned hashes; do not edit earlier evidence. Its external build/scratch isolation and exit propagation are useful, not proof that a new candidate satisfies an oracle.

Known confounders are F1 stale incoming indexes after same-ID retarget, F2/F3 cycle/readiness defects, and F4–F9 storage/serialization/sync defects. Hold normal comparison endpoints immutable, distinguish ontology nonblocking cycles from scheduling cycles, and preserve existing defect controls. Do not repair these under #23 or treat their failures as candidate-selection evidence.

### Implications for Plan

**inferred:** no new operator decision blocks drafting, corroborated by #23 and the recorded scope: override policy, unmapped behavior and history interpretation are explicitly investigation questions. Execution still requires approval.

Keep three result categories: current-library observation, candidate-model execution, proposed contract. Freeze observable scenario oracles before candidate implementations; share fixtures/report formats but not hidden satisfaction logic that predetermines the winner. Views must not manufacture lifecycle writes; richer predicates are capabilities to compare, not evidence for rejecting views-only.

### Recommendations

Freeze evidence and scenario oracles; calibrate shipped views; implement sibling bounded candidate models; test merge/event/history contracts; synthesize an ADR and independently review fairness and remaining gaps. Required observations include exact blocker IDs, read-only journal invariance, edge-selection independence, coupled-write atomicity, unmapped diagnostics, duplicate delivery versus new retry operations, both replica arrival orders, class-event traces, zero replay host effects, AppSpec-induced reclassification, and before/after correction provenance. Count unsupported cells explicitly. Negative controls must demonstrate that the runner rejects a flipped expectation rather than passing by construction.
