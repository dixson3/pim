---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream #7: Separate memory participation and persistence lifecycle
  from app workflow states'
---
# Upstream #7: Separate memory participation and persistence lifecycle from app workflow states

URL: https://github.com/dixson3/pim/issues/7

State at capture: OPEN

Complete body captured after authorized publication (2026-10-28 UTC):

## Current operator direction — BPMN and architecture hydration (2026-10-28 UTC)

The operator now requests BPMN-flavored process definitions instantiated into namespaces, task-driven advancement, cross-app/namespace state checks, and a planning-process application linking generated issue/research/experiment work to provenance facts and process occurrences. No BPMN encoding or execution formalism has been selected.

New coarse scopes: #36 real-backend reloadable regression corpus (H0); #37 normative BPMN/formalism study; #38 core/AppSpec factoring and cross-ADR implications; #39 accepted lifecycle hydration (H2); #40 bounded BPMN runtime hydration (H3); #41 planning-process/provenance demonstration (H4); #42 maintained layman overview. Existing #28 is H1 stable-edge hydration. #25/#8/#9 retain run, event/host authority and portability decisions; #26 retention, #34 safe restore and #35 production deletion preview remain separate gates for capabilities that need them.

Recommended ordering is interleaved, not one all-designs-first waterfall: start #36 and #37 independently; hydrate settled #28/#39 slices after their applicable contracts and regression gates; use #37 to inform #38, #25, #8 and #9; implement #40 only against accepted profile-specific interfaces, then #41. Scope-specific milestones can be prerequisites without demanding closure of every broader issue. No new architecture or execution approval is inferred from this roadmap.

Every accepted/amended ADR or hydration milestone must check/update the layman overview (or record a no-change rationale), distinguishing implemented, accepted-unimplemented, proposed and unsupported behavior.

**Current development policy:** incremental real-core hydration is permitted as architectural points are settled, under scoped acceptance/execution gates. Backward compatibility and forward migrations are not requirements during this phase. Reloadable multi-app regression datasets must preserve established ADR behavior, identity/provenance and current-format safety; no permission to erase existing or real beads data is implied.

---

## Historical scope (retained; current direction above supersedes conflicting phase-policy/prerequisite wording)

## Accepted plan-009 decisions and remaining owners — 2026-10-28 UTC

The operator accepted **INT-01, INT-02 and REC-01–REC-12**, and rejected **AD-8a**, then authorized reconciliation and follow-up tracking. This supersedes conflicting pending-choice wording in the historical sections below; accepted plan-008 lifecycle decisions remain in force. Source review: plan-009 at `1a939eda2b43637d7548dcdefd4808ddafb2a471`, raw record SHA-256 `becae44e38e29a638255014212b6c226e3b8da5461d48a2b739a226091885b03`.

The selected direction is C's operation-named removal of incident blocking edges, with retained lineage, explicit authority-checked phases and survivor retention. INT-01 permits the deletion operation to emit the individually named removals. INT-02 permits causal parent propagation of the root removal/completion mechanism, including across namespaces; it does not permit release from a tombstone alone. L is not adopted and AD-8a is rejected. This is design acceptance, not production implementation.

**Restore is not yet safe/reliably reversible under concurrent retry.** Acceptance includes disclosure of PR1-1j, not a guarantee that it is solved. New #34 owns the stronger restore contract and D4 release choice (irreversible-first versus restore-enabled). New #35 owns production preview/apply integrity and authorization enforcement; a registry-model demonstration is not a production security design.

**Explicit D5 ownership:** this umbrella retains the cross-app question of which apps, if any, get cancellation states and declared cascade policies. #29 must make those choices explicitly for the actual beads-compatible app set; do not leave them implicit in conformance mapping. #25 consumes cancellation/failure semantics for whole-run ownership, and #8 consumes explicit synchronization/cascade authority. Default remains retain-all/no app cascade; cancellation is not successful completion. Acceptance of REC-10 does not select particular app policies.

Existing owners remain #25 walk/run ownership, #8 replacement synchronization/gates, #26 retention/purge, #27 formats and #28 edge implementation. No duplicate investigation is filed for those already-covered scopes. #7 and #29 stay OPEN; #24 remains closed as investigation delivered. Implementation and new execution plans require separate authorization.

---

## Latest clarification — test-only pim stores and beads replacement

The operator confirms **there are no active pim stores**: existing stores are repository test fixtures. Active-store migration requirements will be supplied when such stores exist. #27 now distinguishes forward-format engineering and deliberate regression fixtures from a production migration project; no universal historical-fixture upgrade chain blocks current investigations.

A primary product goal is to replace the operator's beads usage in yoshiko-flow. New issues:
- #29: inventory the actual yoshiko-flow bd consumer contract, define the appropriate `beads-*.toml` app set, and build semantic/CLI/JSON conformance tests against a pinned real-bd baseline.
- #30: implement `beads-emulator`, reproducing the selected CLI/JSON contract using pim libraries underneath. Argument/JSON/error impedance matching is allowed; authoritative DAG, graph, memory, readiness and state management belong in pim libraries/apps, not a second engine in the adapter.

Include the used task/epic, gate, formula, loop, wisp, ready, dependency, reference and DAG maintenance workflows. Upstream-oriented integrations are excluded; local reference metadata may still be needed. Discover exact requirements from yoshiko-flow callers, not from an assumption of complete bd compatibility. Do not replicate known bd bugs without an explicit consumer need and approved rationale.

**Updated recommended order:** begin #29's consumer inventory/baseline capture immediately before or alongside #23; use its scenarios to constrain #23, #24, #25, #8 and #26 before their contracts are finalized. Keep the existing investigation order below. #27 is proportionate forward-format/test-fixture work until active stores exist. #28 and #30 can be implemented incrementally after their applicable contracts and pim prerequisites are ready; #30 must not bypass missing pim capabilities. Full conformance gates the eventual yoshiko-flow cutover, not the start of #23. Do not replace the installed bd executable or import/delete beads data without separate operator authorization.

---

## Current operator decisions and next-plan sequence — post-plan-006 review

**This section supersedes conflicting preference/deferred-decision and compatibility wording in the historical context below.** Plan-006 is delivered; tracker #13 is closed. Its design/probe bundle is at https://github.com/dixson3/pim/tree/main/docs/plans/plan-006-james-dixson-f3ddb6 . The review response authorizes these upstream updates and future plan intake, not immediate implementation or a blanket acceptance of all bundled ADR clauses.

### Decided

- **Edge-identity recommendation accepted:** stable birth-hash assertion-instance identity, payload updates under that identity, per-top-level-key merge, immutable endpoints/type (new instance for a changed relationship), and distinct presence versus participation concerns. Removal concurrent with a payload update does not implicitly restore the edge; retained payload is available for a permitted restore. Parallel assertions and old citations remain meaningful. Track implementation preparation in #28. Lifecycle-dependent clauses and remaining ED choices still require resolution; the prior preference-only wording is historical, not the current authority.
- **Pre-v1 policy is migration-forward:** until the operator declares a v1 tag, migrate previous store/layout versions to current. Do not require backward API compatibility, old clients on new stores, downgrades or mixed-version interoperability. Track the upgrade contract in #27. This is not permission for data corruption, silent loss of retained provenance, or destructive cleanup without a retention decision.

### Direction to investigate, not yet a settled contract

- Favor Included/Excluded but run an actual views-only comparison. App workflow should be authoritative for domain state. Investigate optional common classes inspired by Jira, including the operator's Included/Active/Excluded suggestion; do not mandate progress classes for every memory app. Apps may couple their state overlays to participation or leave them independent. Clarify revision/supersession and provenance versioning separately. See #23.
- Tombstoning a node should, in the operator's preferred model, remove its dependency relations by tombstoning incident edges. A resulting split into disconnected flows is acceptable, but needs impact awareness and explicit readiness/scope semantics. Gate synthesis or downstream cancellation are alternatives to investigate, not approved automatic behavior. See #24.
- The initiating/first node's app may own overall walk completion. Treat this as a hypothesis and distinguish it from interpreting each prerequisite's state. Investigate explicit run/session ownership that survives root/app-instance tombstoning or ephemerality. See #25.
- Explore ephemeral namespaces/app instances versus per-node retention, with incident-edge consequences and physical removal on run completion. Do not equate a projection deletion with erasure from journals, Git history, backups or offline replicas. No purge is authorized now. See #26.

### Recommended order for new plans

| Order | Issue | Output and dependency |
| :-- | :-- | :-- |
| 1 | #23 — participation, views-only and optional classes | Settle domain authority versus participation, and whether classes are useful at all. |
| 2 | #24 — tombstones, incident edges and DAG splitting | Use #23's distinctions to define deletion, survivor scope and impact reports. |
| 3 | #25 — walk ownership and mixed-app completion | Use #23/#24 to define per-dependency satisfaction separately from whole-run completion. |
| 4 | #8 — gate taxonomy, authority and synchronization | Finalize against #24/#25; research can proceed earlier, but do not assume automatic gate synthesis. |
| 5 | #26 — ephemerality and physical purge | Requires the lifecycle/deletion/run-completion contracts and relevant #8 gate rules. |
| 6 | #27 — migration-forward implementation contract | Final semantic migrations depend on the preceding decisions; inventory and safety repairs can start earlier. |
| 7 | #28 — stable edge-instance implementation | Accepted direction; execution still needs a new approved plan, lifecycle contracts, safe migration and #14 index repair. |

This is a recommended design/finalization sequence, not a claim that all investigation must run serially. #7 remains the umbrella and is not a prerequisite whose closure blocks its own children. #9 portability can investigate independently; app-instance exports must align with #25/#26, and version policy with #27. Encryption plan-003 stays scoping until the data model and core contracts are sufficiently settled.

**Existing defect work:** #14–#16 can be fixed independently against current semantics; they inform new edge/readiness tests. #17–#22 need triage under #27, not automatic closure when backward compatibility is dropped. Safe writing, faithful decoding, deterministic sync and recoverable upgrades remain requirements. Resolve relevant safety defects before introducing new-format writes or purge operations.

### Interpretation guidance for the next sessions

- Workflow classification is a projection of domain meaning; participation decides default inclusion. A completed task may remain included, while excluded unfinished work may still block. A long-lived accepted claim need not have a meaningful In progress phase.
- Jira documents To do / In progress / Done categories for custom workflow statuses: https://support.atlassian.com/jira-cloud-administration/docs/what-is-a-workflow-status/ . The analogy motivates investigation; it does not establish automatic boundary-trigger semantics for pim.
- Removing a dependency is not the same as recording that its work succeeded. A run owner may aggregate explicit outcomes without becoming a second mutable authority over every node's local state.
- Content history/revisions, AppSpec version, store format and retention are separate axes. Explicit ephemerality may waive payload history, but retained identity/provenance and anti-resurrection guarantees must be specified.

---

## Historical intake context (preserved; superseded where noted above)

## Purpose and operator direction
Seed a future yf-plan investigation into memory-native lifecycle primitives, with an explicit ADR before implementation. The 2026-10-25 ADR audit exposed two status representations and hidden precedence rules. The operator questions whether core open/closed is an issue-workflow assumption that should instead be application-level.

Desired behavior: preserve nodes and edges so they remain followable and auditable, while optionally omitting them from the normal/default/active flow. This is distinct from an app's open/closed/reopen workflow. Candidate terms include active/inactive and live/tombstoned/deprecated; none is selected. Do not merely rename the existing enum.

Encryption (plan003) must remain scoping until the underlying data model and core primitives are solid. This issue authorizes context capture, not a lifecycle migration.

## Current apps: evidence matrix
Baseline: dixson3/pim a3aff5d. Read all three `apps/*.toml` files.

| App/kinds | App states | Normal application selection |
| :-- | :-- | :-- |
| issue task/epic | open, in_progress, blocked, deferred, closed | ready selects unblocked open nodes; reopen is supported |
| issue gate | open, closed | not a ready candidate; satisfaction/closure releases dependents |
| guidance rule/guidance | active, superseded, retired | recall selects active; superseded/retired may return to active; supersedes links preserve lineage |
| provenance claim | proposed, accepted, contested, retracted | pending uses proposed/contested; accepted/retracted count as done; explanation output is broader |
| provenance source/evidence | open, closed | excluded from ready candidates; closed counts as done; unfinished evidence can block claims |

Sources: `apps/issue.toml:18–37,50–143`; `apps/guidance.toml:20–30,47–100`; `apps/provenance.toml:38–52,66–117,175–181`.

## Current model and concrete problems
- Core `Node.status` defaults to open and Close/Reopen changes it. Application state is `props.status`. `AppSpec::effective_status` gives core closed precedence, otherwise app status, otherwise core status (`crates/pim-core/src/appspec.rs:562–570`). These are competing status sources, not independent dimensions.
- Generic node list includes all non-tombstoned nodes unless filtered. `--status` tests effective app status; `--open/--closed` test core lifecycle (`crates/pim-app/src/node.rs:362–390`). A retired rule/retracted claim can still be core-open. Bound guidance and claim schemas reject literal closed/open transitions outside their vocabularies.
- Frontend `status_ops` compensates: requested closed emits Close; leaving core closed sets the app property and emits Reopen; other changes set the property (`crates/pim-app/src/node.rs:276–289`). Direct property writes and status operations are not interchangeable.
- Tombstone is not archive: local operations on a tombstoned node and new incoming edges are rejected, but the node remains in the projection, existing edges remain, and journal history is retained (`crates/pim-core/src/store.rs:442–468,827–869`; `merge.rs:329–332`). There is no current untombstone mutation.
- Readiness treats tombstoned targets as satisfied (`crates/pim-core/src/appspec/readiness.rs:206–219`). Tombstoning unfinished evidence or a task can release dependents. Hiding should not accidentally imply completion.
- Edge removal removes it from current outgoing/incoming indexes. Historical events persist, but default traversal cannot follow that removed edge; normal EdgeAdd derives a fresh ID. Edges have neither application status nor reversible inactive state (`model.rs:60–76`; `merge.rs:207–220,333–352`; `store.rs:378–392`). Coordinate with the separate edge-identity decision.
- Guidance already approximates the requested behavior: retired/superseded nodes remain queryable and their lineage remains followable, while recall filters them out.

## Working conceptual separation — hypothesis, not decision
Investigate three concerns independently:
1. Existence/deletion: live versus tombstoned; physical erasure/retention is a separate concern.
2. Default participation/visibility: included versus archived/inactive, potentially reversible.
3. Domain state: issue workflow, guidance validity, claim assessment, gate satisfaction.

A single live/tombstoned/deprecated enum conflates these. Deprecation can be a domain judgment or supersession relation, not deletion. Active/inactive also overlaps guidance's existing active status and needs precise naming.

Compare at least these alternatives: (a) app-only state plus declarative default-view policy; (b) an orthogonal shared reversible participation field on nodes and optionally edges; (c) participation derived from AppSpec statuses/metadata with explicit overrides. Determine whether one universal primitive is actually warranted.

## Open questions for scoping/investigation
- Does inactive affect only search/list defaults, or also inference, readiness and traversal? Can inactive unfinished work still block? Following an explicit historical reference should have a separately specified policy.
- Is visibility shared replicated memory, or agent-local/personal view preference? Avoid journaling a local UI filter by accident.
- Are node and edge participation independent? What happens to edges incident to an inactive/deleted node?
- Does tombstone remain irreversible? What do restore, undelete, retention and audit mean? Distinguish suppressed materialization from actual data erasure.
- Can apps declare actionable/done/visible statuses without core knowing open/closed? How do gate completion and app transition guards compose with persistence state?
- Are default views versioned with AppSpecs? How are cross-app queries and unbound namespaces interpreted?

## Sync, compatibility and migration constraints
LWW registers currently govern properties/status/edge liveness; node tombstones only become true. Replay does not enforce current AppSpec transitions, and concurrent remote edits can materialize even when a local operation would have been rejected. Specify conflict semantics for any reversible state.

Do not rewrite creation iotas to migrate vocabulary: IDs hash creation content. Define old-journal defaults, a non-destructive mapping for legacy Close/Reopen, old-client behavior, schema/versioning, native binding/CLI compatibility, and cold-rebuild/replica-convergence tests. A historical Close must not silently become archive without evidence that meaning is preserved.

## State machines, not a required monad
This is a domain model of states, transitions, guards and query policies, potentially a product of independent state machines. A monad composes computations with effects/context; a State monad could implement transitions but does not select the right domain primitives. No monadic abstraction is assumed or required.

## Expected future plan outputs
A context-grounded lifecycle ADR with alternatives and app-by-app examples; explicit default versus historical query/traversal policies for nodes and edges; migration and merge contracts; and executable probes/tests showing preserved historical followability, inactive blockers, cross-app consistency, concurrent transitions, and replay equivalence. Keep current behavior unchanged until that decision is approved.

## Operator follow-up and cold-session handoff (2026-10-25)

The operator is **leaning toward option B (stable edge-instance identity), but explicitly defers the decision until the lifecycle investigation is complete**. This is a preference to test, not approval to add an edge-update API. New sessions will plan the separate axes; this issue preserves their shared context.

### Edge identity alternatives to evaluate with lifecycle

- **A — fresh identity on replacement (current behavior):** remove the old edge and add a new edge, optionally in one apply batch. Citations to the old edge remain historical; concurrent replacements may produce parallel edges.
- **B — stable edge-instance identity (operator preference, not selected):** retain the original creation/add hash as identity and introduce explicit updates targeting that ID. This does not require relation-key identity. Preserve independent parallel assertions and citations. Endpoints/type remaining immutable is a proposed starting point, not an approved restriction.
- **C — relation-key identity:** derive identity from a scoped `(from, type, to)` key. Deduplication comes at the cost of collapsing independent assertions unless qualifiers join the key; assess migration and concurrency costs.

Investigate whether an edge represents a relationship instance or an independent evidence assertion. Define whole-property-map versus per-property updates, merge/conflict rules, removal versus participation, restoration semantics, endpoint/type immutability, concurrent replacement/update/removal, history traversal, tenant visibility, and wire/API migration before proposing operations. Materializer replay can replace an edge with the same supplied ID; public `Store::apply` currently derives fresh edge IDs. Replay capability is not an existing update API.

### Preserve these distinctions

- Existence/deletion, default participation, and application workflow are distinct questions. Do not assume they require three stored fields; compare app-defined views, derived participation, and explicit participation primitives.
- State machines/product states and transition guards are the relevant framing; a monad does not choose the domain primitives.
- Guidance retirement/supersession and provenance retraction must not be flattened into issue completion. Historical objects should remain followable when excluded from default views.
- Tombstoning currently satisfies readiness dependencies; removing an edge removes it from current traversal. Neither is automatically a suitable archive primitive. Preserve and test those distinctions during migration design.
- Cross-namespace edges are permitted on unrestricted stores and validated by the source AppSpec; tenant-scoped handles still enforce isolation. Do not reintroduce a blanket cross-namespace prohibition.

### Related planning axes and boundaries

- Lifecycle and edge identity: this issue. **Complete the lifecycle investigation before choosing the edge-identity contract.** This is not a blanket requirement to finish lifecycle implementation before planning the other axes.
- Gate semantics: https://github.com/dixson3/pim/issues/8. Coordinate participation/readiness semantics, but research gate types and execution authority independently; do not presume a redesign is approved.
- Binding portability: https://github.com/dixson3/pim/issues/9. Distinguish AppSpec source documents, binding manifests, and portable app-instance bundles before choosing what travels.
- ADR/SPEC grounding standard: https://github.com/dixson3/yoshiko-flow/issues/453 (high priority).
- External references: local `docs/adr/0013-external-references-and-resolution-boundary.md` records the accepted pointer-only boundary. Apply/fold/rebuild/sync never dereference targets; explicit resolution is host-authorized and treats external content as untrusted. The RFC 3986/RFC 8089 URI profile and core-defined/host-implemented resolver-trait shape remain **proposals**, not shipped APIs. Resolver credentials are host-managed. Include these boundaries when considering portability; reference resolution is not a prerequisite to lifecycle design.
- Encryption: plan-003 remains in scoping until data models and core primitives are sufficiently solid. No cryptographic implementation or new lifecycle/gate/binding API was authorized by the audit follow-up.

### Published baseline for new planning sessions

The audit corrections, short-ID implementation, and deferred edge-identity decision are now **committed and pushed to `main`**: https://github.com/dixson3/pim/commit/60e5caa7bec392181b6ba0d8d23f214d8528a48d. This supersedes the earlier uncommitted-worktree warning. New sessions should fetch/pull this commit (or a descendant) before planning. Coordinate overlapping files across sessions.

Implemented: 12–64-hex node-ID input, namespace-wide collision-safe human prefixes among all non-tombstoned nodes (including closed/app-inactive nodes), unchanged full machine IDs/core `short()`/EdgeId/RefId semantics, and preserved cross-namespace formula attachment by full ID. New deterministic fixtures are in `crates/pim-app/tests/short_node_ids.rs`.

Verified in this handoff: `cargo test --workspace` passed (297 tests, one benchmark ignored); workspace clippy with warnings denied, workspace fmt check, Markdown lint and `git diff --check` passed. LSP had no server response and was inconclusive. Review found and corrected a cross-namespace formula-attachment regression; the native-binding negative-ID fixture now distinguishes too-short `invalid_args` from valid-prefix `not_found`.

Read local ADR0002, ADR0003, ADR0004, ADR0009, ADR0012, ADR0013, the ADR index and `docs/architecture.md`, along with the source evidence in the issue, before drafting plans. Audit correction tasks `pim-5l1`, `pim-2tt`, and `pim-3rl` are complete; design beads `pim-k5l`, `pim-6q8`, and `pim-302` remain open. No plan execution is approved by this handoff.

