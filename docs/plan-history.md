# Plan history

This page records what PIM's delivery plans decided and where each outcome now lives. The plan bundles themselves have been removed from the tree. Retrieve any of them with `git show REV:PATH` at the revisions cited below. Current contracts are in the [architecture decisions](adr/README.md). This page only records how those decisions came about.

## Completed: `current` (PIM storage and applications)

Objective: ship a Ladybug-backed PIM with file DSNs, JSON configuration, current architecture records and executable application tutorials.

| Item | Detail |
| --- | --- |
| Bundle | `Momotron/current/` at `637148b` |
| Approval | Review round 3 approved on 2026-11-21, after two rounds that required revision |
| Delivery | `e26aad7` standardized file DSNs and JSON settings and consolidated the storage and app tutorials. `734c7f2` recorded the controller's acceptance of implementation and verification. |
| Criterion `current` | Storage and configuration round-trip using file DSNs and Ladybug, with the former backend removed. See [ADR 0006](adr/0006-store-selection-and-ownership.md). |
| Criterion `apps` | Four application tutorials and a tested shared-store calculator gate. See [docs/tutorial.md](tutorial.md) and `docs/tutorial/verify.py`. |

The plan also retired the old issue tracker. Before the original was removed, its data was exported and the export was reopened to check it. The archive is stored outside the checkout at `~/.local/share/pim-archives/20261121-150859`. The reopened embedded store holds 329 issues, and the export holds 105 distinct issues, SHA-256 `f567980bf36a050ddc3f4eec234c2fe1288e005a53f28f5cba004f782366b8aa`.

## Former product plans

The `current` plan took inventory of every directory under `docs/plans/` at source tree `f5c3127`. The table below records that inventory, which lists the 18 plans. Three nested `references/predecessor` manifests are snapshots of plans in the table. The numbered series has no plan 011.

Decision key: A = [ADR 0001](adr/0001-journal-and-identity.md), B = [ADR 0003](adr/0003-apps-and-graph-operations.md), C = [ADR 0006](adr/0006-store-selection-and-ownership.md), D = [ADR 0010](adr/0010-client-interfaces.md), E = [ADR 0014](adr/0014-edn-documents.md).

| Former plan directory | Objective and disposition |
| --- | --- |
| `plan-001-james-dixson-c3af0a` | Establish the Rust core, CLI and host embeddings (A, D), central/project-local journal storage (C), external references and content IDs (A), pluggable issue, guidance and provenance apps (B), formula pours, gates and bounded loops (B, E). Retire the initial backend comparison, harness-specific integration experiments and research into executable DSLs, SPARQL and ontology standards. EDN provides the data language (E). |
| `plan-002-james-dixson-610e9b` | Ship one store opener, orthogonal store/namespace/app selection (C, D), graph CRUD, journal-stored app imports and bindings, app/hash stamps and named app commands (A, B). Readiness subsequently became app-controlled. |
| `plan-003-james-dixson-8e42f8` | Retire the unimplemented optional at-rest encryption, age recipient keys, namespace data keys, signed events/ACL and key-management commands. |
| `plan-004-james-dixson-cd0d76` | Enable and name readiness, gate inspection and resolution through AppSpec command declarations. Keep generic commands structural (B). |
| `plan-005-james-dixson-c37634` | Extract shared app runtime, store selection, generic operations and named command dispatch for the CLI, Node and Python (D). Retire historical parity receipts. |
| `plan-006-james-dixson-f3ddb6` | Compare lifecycle and edge identity models, query/readiness/history behavior, merge and migration policies. Preserve shipped event identity, edges and app-owned state (A, B). Retire proposed extensions, compatibility contracts and probes. Open follow-ups: issues #14, #15, #16. |
| `plan-007-james-dixson-fe4b4c` | Capture versioned yoshiko-flow consumers, command/JSON/exit/state expectations, representative real-bd behavior and unknowns. Retire external consumer baseline and handoff. The issue app and machine interface survive (B, D). |
| `plan-008-james-dixson-c340b7` | Compare views-only selection, independent node/edge inclusion, AppSpec-derived participation with overrides, and derived or stored progress classes. Retire candidate implementations and recommendations. The bound app supplies workflow state and readiness (B). |
| `plan-009-james-dixson-5e14fc` | Compare explicit incident-edge tombstones with endpoint-derived liveness, preview deletion impact, and study disconnected readiness under concurrent merges. Retire proposed impact preview, automatic consequences and investigation oracles. Current projection and readiness are covered by A and B. |
| `plan-010-james-dixson-be6339` | Scope BPMN, separate definition/run/occurrence/attempt identity and describe product capabilities. B and E cover the bounded process profile and maintained overview. Preserve reloadable multi-app checks under `tests/regression/`. Retire the hydration sequence, standards study, proposed stable edge/lifecycle API, generalized cross-app planning, external execution, safe reversal, purge and deletion-preview roadmap. |
| `plan-012-james-dixson-d1af33` | Establish reloadable multi-app fixtures, semantic oracles, backend/surface matrix, typed outcomes, fail-closed selection and bounded admission/reload behavior. Keep current-format and replay semantics (A, C, E) and executable regression suite. Retire old adapter rows, evidence and certification reports. |
| `plan-013-james-dixson-079bc7` | Refuse unsafe store opens and lossy typed decoding, preserving existing stores, identities, provenance and reload oracles (A, C). Retire admission rules and sidecar experiments specific to the removed backend. |
| `edn-native-pim` | P0–P2 define a bounded EDN profile, parse and compile declarations, and instantiate through the real runtime (E). P3–P5 operate/update instances, freeze/restore exact events and compile app definitions (A, B, E). P6 covers definition/run separation, routing and rework (E). P7 external Momotron integration belongs to that consumer. P8 qualification is retained through implementation tests and current reference/tutorials. Retire phase documents, duplicate fixtures and evidence. |
| `ladybugdb-spikes` | Compare an EDN log plus derived graph with a native event/graph transaction, including owner concurrency, path aliases, crashes, rollback, replay, queries and timings. Retire feasibility probes and recommendations. C covers per-store ownership and A covers current authority. |
| `ladybugdb-option-b` | Deliver Ladybug memory and persistent stores, complete commands, materialization and app-query parity, per-store owners/concurrent clients, EDN persistence, Rust/Node/Python access and backend retirement (A, C, D, E). Retire native-only authority as the default durable contract and the old migration/benchmark campaign. |
| `ladybugdb-query-memory-repair` | Diagnose failed workloads, query amplification, snapshot consistency, write working sets, checkpoint cost, recovery ambiguity, and package/retirement criteria. Fresh reads and recoverable publication are covered by A and C. Retire the Option B campaign, budget gates and package acceptance history. |
| `ladybugdb-wal-recovery-amendment` | Prototype acknowledgement witnesses, refuse ambiguous recovery, protect acknowledged/complete history, cover mutation retries, repair reads/writes and qualify finite resource costs. Retire the post-commit witness design and its verification campaign. A covers durable authority, explicit uncertainty and rebuilding. |
| `ladybugdb-journal-authority` | Preserve original command data in an irrevocable private Git journal, apply Ladybug materialization, report pending/unknown outcomes, enforce fresh reads, integrate document and binding operations, and qualify performance/packages. A, C, D and E retain the functional contracts. Retire baseline capture, historical acceptance and workload budgets as product documentation. The `git:` journal backend was later retired in `637148b`. See C. |

## Proposed: `plan-process-program`

This plan covers plan-oriented work and executable process delivery: six epics, 13 work steps and six acceptance criteria. It was frozen and validated at `a9b8b2d`, and none of it has been implemented. [Issue #52](https://github.com/dixson3/pim/issues/52) is the canonical record. The issue includes the complete plan definition and instructions for recreating it as a Momotron plan when work starts. The bundle was last present at `Momotron/plan-process-program/` in `637148b`.
