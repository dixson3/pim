---
type: Reference
okf_spec: OKF-PLAN
description: 'Issue 2.2 participation suite: candidates P (registers) and D (AppSpec-derived + overrides), storage choice, declared precedence, verdict accounting, representational cost and findings.'
---
# participation suite (Issue 2.2)

Evidence: `evidence/participation.json` (449 results: P 226, D 223; 21/21 negative controls).
Run: `bash probes/run.sh --only participation`.

pim ships **no** participation. Every register, override, mapping, coupling verb, edge rule
and narrowing file below is a **candidate model** written in this bundle (layer
`candidate-model`). Writes go through real `Store::apply` calls in scratch stores so that
atomicity, journaling, merging and replay are measured against the library. A green result
is a statement about the model, not about shipped pim.

| File | Content |
| :-- | :-- |
| `../participation.rs` | Driver: two `Suite`s, kept separate (`R-PD-P-*` = P, `R-PD-D-*` = D). |
| `fixture.rs` | Fixtures copied verbatim from `views_only/fixture.rs` (commit 9e2a271, sha256 in header); V-only view-def helpers removed. |
| `common.rs` | Neutral: state snapshot, POL view clauses (app-declared view policy), readiness explanation over the shipped `readiness_with` (adapted from V-rich), CM-1 fixture lookup. No participation logic. |
| `p_model.rs` | Candidate `P` model. |
| `d_model.rs` | Candidate `D` model (no code shared with P). |
| `cand.rs` | Dispatch only (`Cand::P` -> `p_model`, `Cand::D` -> `d_model`) plus label rendering. |
| `scen_a.rs`, `scen_b.rs` | Scenario drivers S-01..S-24 and S-25..S-58: the same user-visible operations against either candidate, compared with the frozen oracle. |

## Storage choice (both candidates)

Model-namespaced **properties on the target node**, written with `Op::Set` in the node's own
namespace: P `p8.p.part`, D `p8.d.override` (values `Included` / `Excluded`; clear = `null`).
Reason: a coupled domain change plus participation decision is then ONE `Store::apply` batch
(the only atomic unit the library offers; it is single-namespace). A sidecar namespace would
have made coupling non-atomic. Edge decisions (`p8.p.edge.<edge>`, `p8.d.edge.<edge>`) are
hosted on the edge's from-node because pim has no edge-level Set op - a disclosed workaround.
Agent-local narrowing is a JSON file in the agent's scratch dir (never journaled).

## P (independent registers)

- P-DEFAULT: absent register = Included for every node/edge (bound or not, mapped or not).
- P-PREC (default listings): local narrowing > register Excluded > register Included (pins
  over closed/gate/deferred view clauses, never over the ephemeral retention clause) > view
  clauses. Record listings are the "explicit request" and list existing records regardless of
  participation (annotated).
- P-SAT: participation never feeds readiness.
- Opt-in couplings COUP-P-PIN (close + Included, S-10) and COUP-P-EDGES (node + incident edge
  registers, S-12) in one batch.
- **P-operational-edge** (separate, labelled sub-policy, S-08 variant `op-edge`):
  `p8.p.opedge.<edge>` = Excluded makes an edge stop blocking in the MODEL's readiness only, via
  a named journaled op with actor. Compared, not assumed: shipped readiness still blocks, and
  this policy releases an unfinished prerequisite without it finishing.

## D (derived + overrides)

- Mappings (proposed AppSpec `[participation]` table, keyed by spec identity): `D-MAP-H1`
  (closed -> Included; gate -> Excluded), `D-MAP-H1+couple-edges`, `D-MAP-H2` (deferred ->
  Excluded, review Included), `D-MAP-H3` (no deferred row), `D-MAP-G1`, `D-MAP-P1`.
- D-PREC: local narrowing > explicit override > derived mapping row > D-UNMAPPED default
  (Included + `unmapped` diagnostic) > D-UNBOUND default (Included + `unbound` diagnostic).
- Edge rule per app: `independent` (declared type -> Included) or opt-in `endpoint-coupled`;
  the SOURCE namespace's mapping governs a cross-app edge.
- Rebinding re-derives with NO journaled participation write; overrides persist (S-34).
- Closed and ephemeral stay VIEW clauses: a closed -> Excluded row is forbidden (S-38/S-53,
  F-12); ephemerality is retention.

## Candidate-declared expectations (not oracle amendments)

S-04 (P register / D override instead of domain deferral, per representation_freedom),
S-10.a (coupling = close + explicit Included), S-12.b (P: "one operation identity" read as one
atomic apply batch, 3 entries; D: 1 entry, edges re-derived), S-15.a (explicit re-include pins
the closed t3 into the default listing; "clear" is the separate intent that returns to policy
default), S-16.d (P's declared default-by-absence), S-17.d, S-33.b, S-34 (P switches its view
config; D rebinds), S-35.e (self-describing), S-42.f (representation map declared, counts
measured), S-48.f (single-axis rule stated in the note). S-21.b / S-49.a / S-17.b / S-48 use the
CM-1 FIXTURE lookup only where an assertion pairs class with participation; P/D own no class.
No row was added to `capture/oracle-amendments.md`.

## Accounting

| Candidate | pass | unsupported (kind) |
| :-- | --: | :-- |
| P | 202 | 24 (13 not-a-participation-capability, 9 library-limitation, 1 unmet-adoption-requirement, 1 by-design S-33.a) |
| D | 200 | 23 (13 not-a-participation-capability, 9 library-limitation, 1 unmet-adoption-requirement) |

Both: not-a-participation-capability = S-21.a, S-22.a/b, S-23.a, S-30.a/b/c, S-32.c/d, S-38.c,
S-50.a, S-51.a/b (classes/class events/legacy-divergence interpretation; C is Issue 2.3,
interpretation contracts 3.1). library-limitation = S-10.b (no operation identity), S-20.c, S-32.e
(bind dispatches a Close event), S-37.c, S-39.a/b, S-55.b/c, S-58.d. S-18.d = no app declares
`cites-work`.

## Representational cost (per user intent)

| Intent | V (Issue 2.1) | P | D |
| :-- | :-- | :-- | :-- |
| hide one record for everyone | not shared by design (agent-local `id_in` or a domain write) | 1 Set (register) | 1 Set (override), or 0 if a mapping row covers it (gate, deferred under H2) |
| exclude record + incident edges | 0 (view `endpoints_visible`) | 1 + k Sets in one batch (3 here); refused across namespaces | 1 Set (opt-in `endpoint-coupled` rule) |
| close and keep visible | n/a (views follow state) | 2 entries, no operation id | 2 entries, no operation id |
| switch the shared default policy | 1 config Set (`vdefs`) | 0 journaled (P models no persisted shared policy object) | new AppSpec version + rebind (`_config` only); 0 participation writes |
| exclude an edge | 0 (edge predicate) | 1 Set hosted on from-node (needs proposed edge Set op) | same |
| new schema elements | view-def config, predicate language | 4 (`p8.p.*` props, edge hosting, coupling verbs, local file) | 5 (mapping table, edge rule, override props, edge hosting, local file) |

## Findings

- Both candidates keep participation separate from completion, existence, retention and
  readiness: Excluded unfinished prerequisites still block with node+edge ids and reasons (S-04,
  S-06, S-08, S-12.c, S-52.a - D's derived gate exclusion still blocks t8); exclusion never
  tombstones/closes/reopens (S-05, S-15); Close is never mapped to exclusion (S-01.d, S-38.a,
  S-39.d, S-53.d); decisions dispatch zero effects in write/fold/rebuild/git sync (S-24, S-56).
- Costs measured, not assumed: concurrent explicit decisions converge by LWW and silently drop
  the loser (S-29 variant `decision-conflict`); an edge decision survives the edge's removal as a
  dangling property (S-31.a); P's edge coupling cannot be atomic across namespaces (S-12 variant
  `atomic`, refused `invalid_args`); no operation identity for coupled batches (S-10.b);
  re-include vs clear are two intents (S-15.a).
- P cannot tell an unmapped kind or undeclared status from a mapped one (S-16.d detail, S-33.a
  by-design); D reports explicit `unmapped` / `unbound` diagnostics but needs every app to
  maintain complete mappings, and D reads the library effective status so it silently resolves
  legacy dual state (S-38.c note) and depends on the core close register (S-39.b). Review RV-3:
  that dependence is a choice of this D implementation (`d_model` derives from the library
  effective status), not a property of D; V-rich was given an app-status-only reading
  (`Interp::AppStatus`). Under the LS-3 app-state write contract D works with zero core Close
  ops (`R-H-D-S39-b`, merge_history suite), so S-39.b is not counted against D.
- D reclassifies on rebind with no participation write and keeps overrides (S-34); P registers
  are spec-independent (S-32.c detail).
- Non-exhaustive: two replicas, both arrival orders, one duplicate/retry case per pair.
