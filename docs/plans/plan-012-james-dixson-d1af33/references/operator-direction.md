---
type: Reference
okf_spec: OKF-PLAN
description: 'Operator requirements for BPMN-flavored workflows, core/app investigation, incremental real-core hydration and reloadable regression evidence; no compatibility or forward-migration requirement during this phase.'
---
# Operator direction — 2026-10-28 UTC

## Scope and authority

The operator submitted the same request twice; it is captured once. This document records requirements and current development policy, not an accepted BPMN encoding or authorization to execute every new issue. The operator subsequently selected **issues plus initial overview**, not immediate detailed standards research or wholesale implementation.

## Desired application

The operator wants BPMN-flavored workflows in pim, grounded in the workflow modeling and execution rules rather than merely the notation. Starting references are the [OMG specification](https://www.omg.org/spec/BPMN) and [Camunda reference](https://camunda.com/bpmn/reference/). Normative versions, profiles and implementation differences must be established during investigation.

A selected process definition should be loadable/instantiable into a namespace, conceptually similar to formula pour/hydration. Updating a task should advance the relevant process state, nodes, edges or gates. Cross-namespace and cross-app state checks may expose additional work on readiness; this must not be confused with automatic authority to execute it.

The motivating example is an alternative planning process: a BPMN-specified plan-development flow generates planning, research and experimentation work in issue namespaces. Facts about development/execution are stored as memories, with links to experiments/tasks and the relevant process steps. Model definition, process run and repeated step occurrence distinctly enough to preserve history; their exact representation remains an investigation question.

## Investigation obligations

- Separate BPMN semantics/formalism modeling from consequences for PIM core, AppSpec expressiveness, accepted ADRs and pending investigations.
- Compare potentially more general node/edge factorizations, including Petri/workflow nets, state-based, rule/dataflow and graph approaches where relevant. Investigate what RDF/OWL2 or constraints could contribute, without assuming ontology inference supplies operational execution. A general ontology app is desired but out of scope.
- Explicitly distinguish unsupported behaviors and engine-specific semantics from the standard. Do not silently call a linear/DAG subset BPMN conformance.
- Preserve reusable standards-processing scripts and source/version/hash/license information. Open-source tools only; Python via uv; ask before system-level installation. Parsing/schema validation is not proof of workflow semantics.

## Revised architecture-hydration policy

The operator says:

> it is ok to integrate code/design spikes into the pim core as we settle on architectural points so we can test with a 'real' pim implementation as we proceed through development.

> while we are doing this, we do not need to worry about backwards compatibility or forward migrations, but we should retain strong regression datasets so we can for example, reload graphs of various apps into pim and validate new capabilities do not break established ADR behaviour.

This supersedes the earlier requirement for forward migration **during this development phase**, not the historical record of that earlier decision. New issues and updates to #27/#28 must remove migration-chain prerequisites rather than leave them implied.

The policy does not authorize data deletion, accidental mutation of unsupported input, changing identity/provenance without an explicit contract, or weakening accepted semantic assertions to make tests pass. No active PIM stores have been declared; actual beads data remains protected. Compatibility with an explicitly chosen external consumer interface is a separate question from compatibility between PIM versions.

Hydration checkpoints must distinguish real library/backend behavior from candidate-model evidence. Start with reloadable multi-app graphs and accepted independent slices; do not wait for all restore, purge and BPMN investigations before writing any core code. Conversely, do not implement unresolved run/event semantics as an accidental architectural decision. Each slice needs its applicable accepted contract, scoped execution approval and regression gate.

## Maintained explanation

Maintain a layman-oriented PIM document grounded in ADRs, the data model and core/app behavior. Render multiple/tabbed sections with Archify diagrams, not d2. Distinguish implemented, accepted-unimplemented and proposed/unsupported capabilities. An ADR or hydration milestone requires a content-impact check and an update or explicit no-change rationale. The document is explanatory, not a new source of architectural authority.

## Current handoff

The coarse upstream scopes and hydration order are in `../roadmap.md`. This plan remains **scoping**: no executable plan fingerprint, implementation approval or claim of completed standards research is implied. Detailed investigations and hydration slices are to be planned separately.
