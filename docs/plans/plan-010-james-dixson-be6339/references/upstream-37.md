---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream #37: Investigate BPMN execution semantics and general graph/workflow
  formalisms'
---
# Upstream #37: Investigate BPMN execution semantics and general graph/workflow formalisms

URL: https://github.com/dixson3/pim/issues/37

State at capture: OPEN

Complete body captured after authorized publication (2026-10-28 UTC):

## Objective
Extract the graph and execution rules needed for BPMN-flavored workflows in pim, not just symbols or XML shapes. Separate standards modeling from the later PIM ADR/core/app factoring decision.

## Source and coverage contract
Start with https://www.omg.org/spec/BPMN and https://camunda.com/bpmn/reference/ . Pin the normative edition and document/schema versions; distinguish OMG semantics, explanatory references, engine-specific extensions and limitations. A vendor implementation is not the standard's definition.

Inventory the whole relevant standard surface before proposing staged support: processes, collaborations/choreography distinctions, sequence/message/data associations, tasks, branching and joins, repeated/multi-instance activities, subprocess/call scopes, timers/messages/signals, boundary and event subprocesses, error/escalation/cancel/terminate, compensation, data/conditions and instance completion. Do not silently reduce a requested BPMN input to a DAG or represent ignored constructs as supported. Propose an executable profile and explicit diagnostics for unsupported constructs; full conformance is not presumed.

## Alternative formalisms
Compare Petri/workflow/colored nets, statecharts/state machines, rule/dataflow approaches and suitable graph-rewriting models against concrete BPMN behaviors. Investigate RDF/OWL2 and possibly SHACL for vocabulary, typing, relationships, validation or inference versus operational execution. Explain open-world/closed-world, monotonic/nonmonotonic and temporal differences where relevant, with sources and counterexamples. Do not assume an OWL ontology executes a process or preselect one universal graph encoding. A general ontology app remains outside this issue.

## Evidence and reusable tools
Use yf-research for the tracked standards study. Produce clause-linked requirements, a construct/behavior matrix, small positive/negative XML examples and execution traces, formalism mappings/losses and an unsupported register. XSD validation alone does not establish execution correctness. Preserve reusable scripts for XSD/XSLT/XML/RDF extraction and tests, source/hash manifests and licenses. Use open-source processors only; Python via uv. Ask before system-level installs. Disable unintended XML external-entity/network resolution and script execution on untrusted input. Do not redistribute standards artifacts without checking their terms.

## Output and boundaries
A cited semantics/formalism comparison and proposed support stages, NOT an accepted PIM encoding or production implementation. Feed the separate core/app factoring investigation and existing #25 run ownership, #8 gates/events and #9 portability. An initial representative requirement set may unblock draft discussions, but hydration cannot claim a behavior before its semantics are settled.


## Development and authority boundary
During the current architecture-hydration phase, backward compatibility and forward migrations are not requirements. Preserve reloadable regression datasets and accepted ADR behavior; this is not authority to erase existing data or the real beads database. Current-format integrity, identity/provenance and explicit unsupported input handling still matter. Model success is not real-backend proof. Filing this issue does not approve a particular architecture or execute its implementation plan.

## Sequence and ownership
Can start alongside #36. Feeds #38 and coordinated #25/#8/#9 investigations. No dependency on completing the authoring-tool track.

