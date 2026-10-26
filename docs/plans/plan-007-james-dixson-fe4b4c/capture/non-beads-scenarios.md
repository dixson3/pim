---
type: Evidence
okf_spec: OKF-PLAN
description: Non-beads graph/memory scenarios that expose where yoshiko-flow's beads requirements must not become universal pim core rules.
---
# Non-beads counterexamples

**Purpose.** Each scenario below is a legitimate pim workload whose natural semantics conflict
with a requirement captured from yoshiko-flow's beads consumers. They exist to *expose
overfitting*: a candidate requirement that one of these scenarios breaks belongs at the
adapter or app boundary, not in universal core. They do not approve a reasoner, an ontology
standard, a participation model or a new universal state machine; #23 decides those.

Evidence basis: pim's shipped AppSpecs [`apps/guidance.toml`](https://github.com/dixson3/pim/blob/d0b17f0e2b745b772c2abd95a93a6bf9fbccb9ee/apps/guidance.toml)
and [`apps/provenance.toml`](https://github.com/dixson3/pim/blob/d0b17f0e2b745b772c2abd95a93a6bf9fbccb9ee/apps/provenance.toml) (pim repo; permalinks pin
`origin/main` `d0b17f0`, whose blobs `d3016a30`/`48fa9faf` are identical to the execution base
`9f97cd5`), #23's captured questions (`references/upstream-23.md`) and
the operator direction (`references/operator-direction.md`; both paths relative to
this plan bundle's root).
Everything here is **model** (reasoned use case), not a measurement; no pim or bd behavior was
probed for this file. Protégé/OWL vocabulary is a domain reference only.

Cross-references `R-…` point to [requirements.md](requirements.md); `F#` to the ten scenario
families in [scenarios.json](scenarios.json).

## NB-1 Guidance supersession: replaced, never completed

A rule `R1` ("use bd batch for dep wiring") is superseded by `R2`. pim's guidance app models
this as a `supersedes` edge `R2 → R1` and moves `R1` to `superseded`; nodes are *retired, never
closed* (`apps/guidance.toml` header, invariants G2/G3).

- **Breaks if universal:** a single open/closed lifecycle (F2), "closed means done", and close
  reasons as the record of completion. `superseded` is not success or failure; `R1` stays
  queryable, and "what did we believe on date D" needs it.
- **Breaks if universal:** `supersedes` read as a blocking dependency (F3). `R2` does not wait
  for `R1`; neither is "ready". A readiness frontier is meaningless for this kind.
- **Constraint for #23:** participation (is `R1` in default views?) is separate from workflow
  progress; a superseded rule may be excluded from a default view yet must remain addressable.

## NB-2 Claims, evidence and retraction: confidence on edges, non-terminal states

`claim` C is `proposed`; evidence E1 `supports` C (confidence 0.8) and E2 `refutes` C (0.6).
Per `apps/provenance.toml` P8, C may become `accepted` only with a support ≥ 0.7 and no
higher-confidence refutation. Later E3 refutes at 0.9; C becomes `contested`, then the author
`retracted` it.

- **Breaks if universal:** edges as untyped blockers without props (F3). Here the edge carries
  a required numeric `confidence`, and the *same* edge type participates in a state guard.
- **Breaks if universal:** `closed` as the only terminal state (F2). `accepted` and `retracted`
  are both "done" for listing purposes (`done_statuses` is cross-kind), but `accepted` can return
  to `contested` when new evidence arrives — terminal is not irreversible.
- **Breaks if universal:** "reopen" as an exceptional correction (F2). For claims, re-assessment
  is the normal path.
- **Constraint for #23:** retraction must not erase history: as-of queries ("was C accepted on
  date D, on what evidence?") need retained edges and states.

## NB-3 Ontology relations: not a DAG, cycles may be legitimate

Concepts `Dog`, `Canine`, `Mammal`: `Dog subClassOf Canine`, `Canine equivalentTo Dog`
(symmetric), `Mammal hasPart Organ`, `Organ partOf Mammal` (inverse pair). An `equivalentTo` or
`sameAs` pair is a two-node cycle by construction; mutual `relatedTo` links are common.

- **Breaks if universal:** cycle rejection or cycle warnings on every edge type (F4). yoshiko-flow
  runs `bd dep cycles` as a health signal; for ontology relations a cycle is data.
- **Breaks if universal:** parent/child containment as the only hierarchy (F9). An ontology class
  can have many superclasses; `subClassOf` is a typed many-to-many relation, not a container.
- **Breaks if universal:** readiness computed over *all* edges (F3). Only edge types an app
  declares as blocking may participate.
- **Not claimed:** that pim should reason over these relations (transitive closure,
  classification). That is explicitly out of scope.

## NB-4 Cross-app linkage: a claim citing work

Provenance claim C cites issue I ("bd 1.3.1 types the start wrapper as gate" — see the baseline)
and guidance rule R2 is linked to C by a **hypothetical cross-app edge**. No shipped AppSpec
defines such an edge: guidance's `elaborates` runs guidance → rule *within* the guidance app
(`apps/guidance.toml`). The scenario is a model of a plausible need, not grounded in a shipped
definition.

- **Breaks if universal:** external refs as the only cross-object linkage (F9) and single-app
  stores. Links cross kinds and apps; closing I must not change C's assessment.
- **Constraint:** whether cross-app edges participate in readiness or views is an app-policy
  question, not a core default.

## NB-5 Durable records: completion that stays included

A closed issue documenting a postmortem, an accepted claim, and an active rule are all
"finished" from a workflow view yet are exactly what an agent should recall.

- **Breaks if universal:** "closed ⇒ excluded from default listings" (F1: `bd list` hides closed
  unless `--all`; yoshiko-flow passes `--all` deliberately where it needs history). The default
  filter is a beads-app view, not a memory rule.

## NB-6 Ephemeral work without a workflow

A scratch exploration (a pim analogue of a wisp, F8) holding hypotheses that are later either
promoted into durable claims or discarded.

- **Breaks if universal:** ephemerality tied to molecules/epics or to a burn-with-digest
  lifecycle. Retention and promotion are separate from issue structure.

## Summary of boundary pressure

| Captured beads expectation (family) | Counterexample | Tentative boundary |
| :-- | :-- | :-- |
| Single open/closed lifecycle; close = done (F2) | NB-1, NB-2 | app policy |
| Every dependency blocks; frontier over all edges (F3) | NB-1, NB-2, NB-3 | app policy over a general typed-edge capability |
| Cycles are errors (F4) | NB-3 | app policy (per edge type) |
| Parent/child is the hierarchy (F9) | NB-3, NB-4 | adapter syntax over general typed edges |
| Default listing hides closed (F1) | NB-5 | adapter/app view |
| Wisps as molecule children with burn (F8) | NB-6 | app policy; retention is a general capability question for #23/#26 |

All rows are hypotheses for #23, not accepted architecture.
