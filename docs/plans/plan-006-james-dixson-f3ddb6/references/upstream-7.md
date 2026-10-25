---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream issue #7 - Separate memory participation and persistence lifecycle
  from app workflow states'
---
# Upstream #7: Separate memory participation and persistence lifecycle from app workflow states

- **Number:** 7
- **Title:** Separate memory participation and persistence lifecycle from app workflow states
- **URL:** https://github.com/dixson3/pim/issues/7
- **State:** OPEN
- **Labels:** enhancement

## Body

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

