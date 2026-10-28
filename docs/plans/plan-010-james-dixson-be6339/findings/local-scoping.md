---
type: Finding
okf_spec: OKF-PLAN
description: 'Local intake evidence: existing formula/app/readiness/trigger seams are not a BPMN runtime; existing owners reused and independent hydration gates identified. No standards study or new ADR selection performed.'
---
# Local scoping evidence

Read-only agent `a50ea667-3fb8-482` inspected the open issue bodies, accepted plan-008/009 decisions, edge acceptance context and relevant Rust/app sources. The parent used those findings to write the issue scopes; the agent did not write code or issues.

## Existing code seams at intake

- `crates/pim-app/src/config.rs`: AppSpec import and namespace binding are not themselves process definition/instance identity.
- `crates/pim-formula/src/lib.rs`, `pour.rs`, `hydrate.rs`: reusable templates produce namespace-local atomic graph batches. Re-pour creates new nodes; substitution-time conditions are not a live cross-app expression engine.
- `crates/pim-core/src/appspec/readiness.rs`: the evaluator receives one AppSpec, including when interpreting foreign nodes, and currently treats tombstones as satisfied. `appspec.rs::effective_status` still gives core closed status precedence. These are differences from the accepted target, not endorsements of shipped behavior.
- `crates/pim-core/src/trigger.rs`: local post-commit close/gate callbacks are not durable process advancement. Replay does not emit effects; callback failure does not roll back the committed write.
- `crates/pim-core/src/store.rs`: namespace-local apply and journal reconstruction exist. Actual backends are `crates/pim-sqlite` and `crates/pim-git`.
- `apps/provenance.toml`: claims, evidence, sources and confidence-bearing relations supply a starting vocabulary but identify cross-object/edge constraints that the current spec cannot express.
- `appspec/commands.rs`: substitution and named checks are not an arbitrary runtime predicate language. `model.rs::Op` does not yet implement the accepted stable-edge payload updates, participation or deletion manifest.

## Authority and owner reuse

Plan-008/009 `design/operator-decisions.md` are accepted scoped authority. Plan-006's proposed edge ADR is historical; the subsequent summarized acceptance in #28 controls without accepting every unresolved ED clause. New model choices require explicit review.

Existing #25/#8/#9/#26 own run, gate/host, portability and retention questions. #27 changes phase policy; #28 retains stable-edge code ownership; #29/#30 retain conformance/emulator boundaries; #34/#35 retain safe restore and production deletion-preview work. New issues are complementary, not alternate owners.

## Consequences for sequence

The parent split the initially suggested broad hydration scope into corpus (#36), lifecycle slices (#39), runtime (#40) and consumer demonstration (#41), reusing #28 for H1. Standards/formalism work (#37) and app/core ADR factoring (#38) are separate so source semantics and architecture decisions cannot be conflated. #42 carries the maintained product overview.

Independent corpus/index/accepted-state work can proceed before all research is complete. Process advancement, mixed-app conditions, event correlation and completion require their applicable semantics and interfaces first. Safe restore, purge and production preview remain conditional capability gates rather than global blockers.

## Limits

No OMG/Camunda/OWL normative analysis, semantic equivalence proof, prototype runtime or production hydration was performed in this intake. Named formalisms are investigation candidates. Code observations are scoping evidence, not a full audit or a claim that current behavior satisfies future requirements.
