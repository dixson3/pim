---
type: Reference
okf_spec: OKF-PLAN
description: Operator authorized planning for requirements capture only; beads compatibility is one application of a broader pim platform.
---
# Operator authority and sequence

Source: this planning conversation, 2026-10-25; upstream snapshots are preserved beside this file. This is a faithful scope summary, not a transcript or independent measurement.

The operator requested: “lets start a plan based on your recommendation, a #29 requirements capture (1); we will do subsequent plans after based on your recommended sequence and the results”. This authorizes drafting and review, not plan execution.

The preceding accepted sequencing recommendation is staged: #29 consumer requirements and representative real-bd evidence first, then #23 lifecycle/views/classes. App mapping and the full conformance suite are later stages of #29. #24 deletion, #25 walk ownership, #8 gates and #26 ephemerality follow their actual design dependencies. #27 covers proportionate forward-format engineering; #28 stable edges and #30 emulator are later implementation efforts.

## Required distinctions

- The operator wants a `beads-emulator` using pim libraries, with CLI/JSON impedance matching but no adapter-owned graph/state engine. Upstream integrations are excluded; local refs and DAG maintenance may remain required.
- Pim is a superset platform with prospective ontology, validation and provenance use cases. Beads-specific states, DAG restrictions and readiness rules must not be silently universalized. Protégé is a reference, not a selected standard/reasoner.
- No active pim stores exist: only repo test fixtures. Active-store migration requirements will be supplied later. This says nothing about the disposability of existing beads databases.
- Stable edge-instance identity with immutable endpoints/type is an accepted direction; participation/views/classes and deletion/run/retention semantics remain investigations. This plan accepts none of those unresolved contracts.
- Non-beads use cases constrain future design; this stage neither implements them nor proves a general ontology model.
- Partial delivery must leave #29 open. Original plan-006 findings distinguish candidate models, measured behavior, expected counterexamples and unresolved choices; keep that discipline here.
