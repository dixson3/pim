---
type: Design
okf_spec: OKF-PLAN
status: proposed
description: 'Proposed impact-preview and survivor-policy contract for node deletion (#24): snapshot identity, authority binding, deterministic impact sets, stale/authority revalidation, non-disclosure, four survivor policies and the minimal walk-scope handoff. Model-tested, not shipped.'
---
# Impact preview and survivor-policy contract (proposed)

**Status: proposed.** Nothing here is implemented in pim at `30052b3`; shipped pim has no preview,
token, deletion operation, cancellation or synchronization API (`evidence/baseline.json` →
`unsupported`). The contract was exercised against the bundle-local candidate models C and L
(`evidence/preview.json`, `evidence/survivors.json`, layer `model`). A model pass is not a shipped
capability. Obligation IDs (OB-*) refer to `capture/contracts.md`.

## 1. Preview request and guarantees

`preview(delete node N, mode = strict | partial)` is **read-only** (AD-1: a view never writes or
feeds readiness). It simulates the deletion on the actor-visible snapshot and returns the impact
below. It never promises anything about:

- namespaces outside the actor's read scope (they are *unknown*, not empty);
- remote or late edges not yet merged (OB-10);
- authority at apply time (re-checked, §3).

`unknown_namespaces` is `true` unless the caller's read scope is declared complete. A preview never
claims a complete global frontier.

## 2. Preview output (all lists sorted; row order is not a contract, R-36)

| Field | Meaning |
| :-- | :-- |
| `snapshot.namespaces`, `snapshot.heads`, `snapshot.digest`, `snapshot.bound_digest` | Actor-readable namespaces; per-namespace record count and max stamp; digest of visible record ids; store-scope digest of exactly those namespaces (what apply re-checks). |
| `authority` | Actor, write/read sets and an authority **epoch** (changes on any grant or revocation). |
| `token` | `H(bound snapshot digest, authority epoch, operation, candidate)`. Binds — never grants — authority. |
| `affected_edges`, `edge_details[]` | Every visible incident edge by **birth identity** with `from`, `to`, `type`, `direction` (`incoming` / `outgoing` / `self`, counted once), `owner_ns`, `disposition` (`remove` named removal under C; `retain-lineage`; `derived-dead` under L) and `write_authorized`. |
| `newly_ready`, `newly_blocked`, `still_blocked[]` | Readiness deltas with blocker node, edge identity and role for everything still blocked. Empty lists are explicit and mean "no such change", never success (OB-01/OB-11). |
| `frontier_after` | All ready nodes in the visible snapshot across all components (a set, not a next node). |
| `components_before`, `components_after` | Weakly connected live components over effective edges. |
| `lost_sync` | Survivor pairs `[u, v]` where `u` transitively waited on `v` before and no longer does: ordering that only the deleted node carried (Q24-4). |
| `dangling_after` | Survivors that would be held only by a tombstoned endpoint (C: an edge the operation cannot remove). |
| `excluded_unfinished_prerequisites` | The deleted node or its prerequisites that are excluded (P-style participation) yet unfinished: deleting them releases dependents by named removal — the preview must say so because exclusion alone never would (OB-03). |
| `unauthorized_effects`, `cross_namespace_readiness_effects` | Whether any affected edge is outside the actor's write authority; which other namespaces' readiness would change (L changes them **without any write there**). |
| `would_outcome` | `applied`, `partial` or `refused` under the current authority. |

## 3. Apply, revalidation and staleness (OB-15)

`apply(token)` performs, in order:

0. **Token integrity.** The token must be one this service issued, and the preview must be
   unmodified. Apply then acts only on the issued operation (node **and** mode), never on fields the
   caller edited. Otherwise it returns `refused` and writes nothing.
   *Model:* a replica-side registry of issued previews. This is the binding mechanism tested, not a
   cryptographic proposal.
   *Evidence:* supplemental PR1-4a (edited node), PR1-4b (edited mode) and PR1-4c (unknown token).
   Before PR-1 the model ignored the token: editing `operation.node` deleted a different node. That
   was a gap in the probe's fidelity, not a shipped defect — shipped pim has no preview API.
1. **Authority epoch** equal to the token's? Otherwise `stale-authority` (no write; recompute).
   This catches a permission revocation or an owner-authority change **even when the graph is
   unchanged** (S-F13-03, S-F13-04).
2. **Bound snapshot** (store-scope digest of the token's namespaces) equal? Otherwise
   `stale-snapshot` (no write; recompute). A revocation of *read* access is therefore reported as an
   authority change, not misreported as a graph change.
3. The ordinary deletion apply, which **re-validates authority in store scope at mutation time**.
   A token is never a capability.

`strict` refuses before writing if any edge the candidate must remove is owned outside the actor's
write authority. `partial` (C only) applies the authorized phases, leaves the rest **dangling and
reported**, and returns `partial`.

The preview carries its mode. Partial-mode previews are supplemental model evidence:
- PR1-4d: the preview predicts `partial`, and the token apply returns `partial`.
- PR1-4e: a strict preview predicts `refused`, and apply refuses.
- PR1-4f (limitation): when the actor cannot read the foreign namespace, the preview cannot see the
  foreign edge. It predicts `applied` with `unknown_namespaces: true`, while the store-scope apply
  returns `partial` without disclosing it.

The frozen F13 scenarios exercise only strict mode, snapshot staleness and authority staleness.

**Non-disclosure.** Responses carry identities only from namespaces the actor can read. A refusal
or `partial` reveals *that* inaccessible effects exist (a boolean and a fixed reason), never their
identities or counts. Revealing existence is inherent in refusing; a deployment that must hide even
existence would have to return a generic refusal for every failure, which this contract permits but
does not require.

## 4. Measured against the models

| Check | Scenarios / examples | C | L |
| :-- | :-- | :-- | :-- |
| Deterministic: two previews of one snapshot identical | S-F13-01 + 9 setups (diamond, chain split, empty frontier, merged cycle, self-loop, cross-namespace, root deletion, blocker-role evidence, provenance) | pass | pass |
| Preview predicts the applied newly-ready set and frontier | same 9 setups, preview then real delete | 9/9 consistent | 9/9 consistent |
| Stale snapshot after an unseen edge add | S-F13-02 | `stale-snapshot`; recomputed preview lists `e1`, `e9` | same |
| Write revoked, graph unchanged | S-F13-03 | `stale-authority`, no tombstone | same |
| Read+write revoked | S-F13-04 | `stale-authority`; response discloses neither `X` nor `e1` | same |
| Restricted visibility | S-F13-05 | `unknown_namespaces: true`; foreign edge absent from preview; empty `newly_ready` explicit | same |
| Lost synchronization | S-F13-01 chain split | `[[W,Y],[X,Y]]` | same |
| Release mechanism of what the preview predicts | S-F13-01 | named removal (pass) | derived from tombstone — **AD-8 fail** |

Exact outputs: `evidence/preview.json` → `scenario_previews`, `consistency`. The preview contract
itself is candidate-neutral; what differs is the *mechanism* behind a predicted release (OB-02).

## 5. Survivor policies (OB-14) — none automatic

Measured on the chain-split setup `W→X→M→Y` with `M` deleted (`evidence/survivors.json` →
`comparison`; identical for C and L):

| Policy | Authorized by | Without authorization / input | Authorized result | Completed by policy | Canceled by policy | Frontier after |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| Retain all components (default) | none | n/a — this *is* the outcome of a deletion | no status changes | none | none | `X`, `Y` (C via named removal) |
| Operator-selected component cancellation | operator | `refused` | `W`, `X` → `canceled` | none | `W`, `X` | `Y`; `W` **still blocked by `X`** (canceled is not completion) |
| App-specific cascade | app declaration + operator | `refused` (undeclared in shipped `issue` app: S-F14-04; unauthorized: S-F14-06) | direct dependents (`X`) → `canceled` | none | `X` | `Y` |
| Explicit replacement synchronization | operator, explicit node and order | `refused` without node/order (no inference) | new open node `S1`, edges `X→S1→Y` | none | none | `Y`; `X` blocked by `S1` |

Rules the contract fixes:

- **Cancellation is not completion.** A canceled state must be a distinct app state, not in the
  app's done statuses, and does not release dependents. The shipped `issue` app has no such state;
  S-F14-03 uses a modelled `issue-cancel` extension and S-F14-06 a modelled `issue-cascade`
  extension (`capture/scenarios.json` → `apps`). An app without a cancel state refuses.
- **No automatic cascade, cancellation or gate synthesis.** Every policy other than retain-all is an
  explicit, authorized step after (or alongside) the deletion. Cascades and guards never run during
  merge or replay (AD-7).
- **Replacement synchronization (handoff to #8).** *Who authorizes:* the operator (or an app rule the
  operator enabled) with write authority over every namespace the new edges are owned by. *Where it
  belongs:* an ordinary node in the namespace of the first ordered survivor, with edges whose
  payload records the authorizing actor. *How the order is obtained:* only from explicit input;
  connectivity, the deleted node's history or `lost_sync` may be **shown** to the operator but are
  never turned into an order automatically. Gate kinds and gate composition belong to #8.

## 6. Walk scope after root deletion (handoff to #25)

A walk rooted at a deleted node reports `state: root-deleted`, `auto_rerooted: false` and the
explicit options `explicit-reroot`, `global-scope`, `close-walk` (S-F14-01; both candidates).
Survivors keep their state; no re-rooting, cancellation or completion happens. Run ownership across
apps and the meaning of walk completion remain #25's.

## 7. Limits

- Authority is modelled as per-actor namespace sets with an epoch; no ACL, encryption (plan-003) or
  real identity system is implied.
- Store-scope apply validation assumes the store hosts the foreign namespaces. With tenant-scoped
  journals (shipped SQLite/git tenants, `evidence/baseline.json` B-10) a foreign incoming edge is
  invisible at apply and behaves like a late edge: under C it stays dangling and reported; under L it
  is silently released.
- Two concurrent writers plus duplicates were scheduled; preview staleness against three-way races
  is not covered (`capture/coverage.json` → `excluded_combinations`).
