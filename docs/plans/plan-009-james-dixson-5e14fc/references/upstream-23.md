---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream issue #23 - Investigate participation, views-only selection,
  and optional workflow state classes'
---
# Upstream #23: Investigate participation, views-only selection, and optional workflow state classes

- **Number:** 23
- **Title:** Investigate participation, views-only selection, and optional workflow state classes
- **URL:** https://github.com/dixson3/pim/issues/23
- **State:** CLOSED
- **Labels:** 

## Body

## Added consumer constraint and migration scope

The operator's primary adoption target is replacing DAG-oriented beads usage in yoshiko-flow. #29 inventories the actual consumer contract, proposes `beads-*.toml` apps and captures compatibility/conformance tests; #30 implements the future pim-backed beads CLI/JSON emulator. Start #29's inventory before or alongside this investigation and use concrete consumer workflows to evaluate the alternatives here. Do not postpone discovering those requirements until after lifecycle contracts are accepted. Full emulator implementation/conformance is not a prerequisite to starting #23.

Separate adapter syntax/JSON matching from library semantics: the emulator cannot hide missing readiness, dependency, gate, formula/loop, wisp or state behavior in a shadow graph engine. Conversely, do not force every beads-specific workflow into universal pim core classes; evaluate whether app definitions/library extension points suffice. Upstream-oriented beads features are excluded.

There are no active pim stores, only repository test fixtures. No real-store migration or exhaustive historical-fixture upgrade chain is needed before this investigation; the operator will identify active-store requirements later. Use disposable fixtures and preserve deliberate regression evidence. #27 contains the revised scope.

---

## Purpose and authority
Follow-up to #7 and plan-006. Investigation/design only; no implementation is authorized. The operator favors Included/Excluded but explicitly requests a genuine views-only comparison before selection. App workflow should be the sole authority for domain state unless an evidenced common classification is useful.

## Compare explicitly
1. App-only state and declarative default views, with no stored participation field. This variant was not separately exercised in plan-006; do not treat its rejection as measured.
2. Orthogonal shared reversible Included/Excluded for nodes and edges, with optional app coupling and local narrowing.
3. Participation derived from AppSpec state mappings, with an explicit override/preference policy.
4. Optional workflow state classes (Jira analogy), including an Included/Active/Excluded candidate. Test whether Active is a separate execution/progress dimension rather than a third participation value.

Jira's documented status categories are To do, In progress and Done; custom statuses map to a category. This is an analogy, not evidence that universal progress categories fit all memory apps. Source: https://support.atlassian.com/jira-cloud-administration/docs/what-is-a-workflow-status/ . No claim that crossing a category automatically provides a particular trigger contract.

## Questions and constraints
- Distinguish visibility/participation, workflow progress/completion, existence, and retention. A completed task can remain included; excluded unfinished work can still block. An accepted claim or active rule may remain useful indefinitely without an execution phase.
- If optional classes are useful, compare a derived classification of authoritative app state with an independently mutable core register. Avoid recreating competing status authorities. Define unmapped/unbound kinds and cross-app querying.
- Apps may opt into coupling participation to state, or leave it independent. Specify precedence, override handling, atomicity, re-inclusion and AppSpec changes.
- Test boundary-transition events versus ordinary state transitions: same-class moves, crossing/re-crossing, retries, replay, merged concurrent transitions, reclassification caused by a new AppSpec. No host side effects during fold/rebuild/sync.
- Distinguish object revisions/supersession, claim validity/assessment, AppSpec versioning and storage-format versioning. Versioning is not synonymous with progress or exclusion. Demonstrate correction/retraction and as-of provenance queries.
- Explicitly settle removal of core open/closed as a workflow authority, including how legacy meaning is migrated without silently mapping Close to exclusion.

## Required output
An ADR with worked issue/guidance/provenance examples, actual views-only probes, merge and historical-query contracts, optional-class counterexamples, and a recommendation that can reject universal classes. Preserve measured/model distinctions from plan-006. Upstream #7 is the umbrella, not a blocker requiring umbrella closure.

## Upstream dependency sequence
First investigation under umbrella #7. Outputs feed #24 and #25; compare actual views-only behavior before accepting A2. Follow #7 for the full recommended order.

