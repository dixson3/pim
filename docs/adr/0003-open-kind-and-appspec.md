# ADR 0003: Open node `kind` plus labels; memory apps are declarative AppSpecs validated at `apply`

**Status:** accepted
**Date:** 2026-10-20
**Plan:** plan-001-james-dixson-c3af0a (Issue 1.3)

## Context

pim is meant to host several "memory apps" on one core: beads-style issue tracking,
rules/guidance, provenance facts with confidence, ontology structures. Each app has its own
vocabulary of node kinds, label sets, edge types and validity rules. The prior art split on
how to express that vocabulary:

- **ybeads** fixes a closed `work_kind` taxonomy in the core with derived role facets
  (container / gate / molecule), a fixed field table, and `labels: string[]` merged by set
  union.
- **git-work** makes `kind` an open string with a minimal required field set
  (`id, kind, created, updated`) and treats everything else as convention.
- **beads** has a closed issue-type enum plus a registry of custom types, free-form labels, and
  a `metadata` JSON blob; its memories are flat `kv.memory.<key>` strings with no model.

A closed enum in core means every new app is a core change. An open string with no
validation means every app re-implements its own checks and nothing stops an agent from
writing `kind: "isue"`. The plan brief fixes the middle path: apps are config-driven label
sets with per-app validation rules. exp-001 flagged this as the largest departure from ybeads
and the one choice no reviewed note corroborates.

## Decision

Node `kind` is an open string in core; apps are declared, not coded.

- **Core model.** `Node.kind: String`, `Node.labels: BTreeSet<String>`, `Node.props: Props`
  (`BTreeMap<String, serde_json::Value>`), `Node.status: String` (`"open"` / `"closed"` as
  the only core-known values). Core validation is structural only: `Create` requires a
  non-empty `kind`; labels and `Set` fields must be non-empty; tombstoned nodes reject
  further ops. Core knows no kind names, label names or edge-type names except the
  configurable blocking set (ADR 0004).
- **Facets are labels.** What ybeads models as derived role facets (container, gate,
  molecule) are labels an app declares and may require; readiness, gating and formula pour
  read them as labels, not as core types.
- **AppSpec** is a declarative TOML document (Issue 3.1) loaded at store open and enforced
  inside `Store::apply`. Its sections: `kinds`, `label_sets`, `edge_types` (each with
  `blocking: bool`), `transitions` (status state machine), `required_props` per kind or
  label. Three specs are the fixtures: the beads-like issue app, a rules/guidance app, and
  `provenance.toml` carrying claim-atlas-style confidence and evidence fields in `props`.
- **Validated at `apply`.** The AppSpec validator runs on each iota inside the same scratch
  pass as structural validation; a rejected mutation fails the whole batch (ADR 0001
  transactionality) and returns a stable error code. Nothing is validated at fold or replay —
  a journal written under an older AppSpec still replays; the spec governs new writes only.
- **Provenance and confidence are not core fields.** They are `props`; current AppSpec
  required-prop checks require presence and a non-null value on declared kinds or edge
  types (ADR 0004 for edges), not arbitrary JSON types or numeric ranges. Status is a
  special case with string, declared-value and transition checks. Typed/ranged prop
  declarations remain deferred (ADR 0007 P4; architecture D5).
- **Memories are nodes.** beads' `kv.memory.<key>` strings are not borrowed; a memory is a
  node of an app-declared kind with labels and props, so it participates in edges, provenance
  and readiness like everything else.
- **Rule engine deferred.** Whether AppSpec rules are expressed only as the TOML validator
  above, compiled through ascent Datalog, or scripted in rhai is **explicitly deferred to
  ADR 0007 (Issue 3.4)**, which re-expresses `provenance.toml`'s rules in ascent and in rhai
  against the same fixtures and records which rules the TOML validator cannot express. This
  ADR fixes only that validation is declarative, app-scoped, and happens at `apply`.

## Audit clarification (2026-10-25)

The required-prop wording above corrects an overstatement of implemented validation, without
changing the open-kind decision. Source: `crates/pim-core/src/appspec.rs` (`check_create`,
`check_set`, `check_edge_add`); ADR 0007's historical probe already records confidence
presence separately from its unenforced type/range constraint.

The current core open/closed status and application `props.status` have precedence rules;
they are not yet independent persistence and workflow dimensions. The operator requested a
separate [memory lifecycle investigation](https://github.com/dixson3/pim/issues/7) across
issue, guidance and provenance apps. Preserved/followable but normally excluded material,
node/edge participation, tombstones and app state machines must be distinguished before a
replacement is selected. This record does not approve new lifecycle primitives.

## Consequences

- Adding an app is adding a TOML file; no core release. Core tests use fixture specs, so
  app semantics are testable without the CLI.
- Interoperability risk: two apps may use the same `kind` string with different meanings. The
  namespace (ADR 0002) is the intended boundary; an AppSpec applies per namespace.
- Readiness (`pim ready`, Issue 3.3) must be derived from the AppSpec's blocking edge types
  and gate labels, never hard-coded; parity with beads semantics on the issue app is the test.
- Risk R4 (plan): the TOML validator may be too weak for provenance rules and the plan could
  quietly hard-code them in Rust. ADR 0007 is the control: it must list rules the validator
  cannot express before any such rule is written in core.
- A journal replayed under a stricter AppSpec may contain nodes that the spec would now
  reject. This is by design (truth is the journal, ADR 0001); a `pim doctor`-style lint over
  the projection is the right place to surface it, not replay.
- Departure from ybeads is deliberate and uncorroborated; the Epic 3 experiments are its
  first measurement.

## Evidence

| Claim | Source | Quote |
| :-- | :-- | :-- |
| ybeads closed taxonomy | [exp-001 §1 Node row](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 22 | "Issue with fixed field table; `work_kind` taxonomy + role facets (container/gate/molecule derived, not typed) — SPEC.md:137-197" |
| git-work open kind | [exp-001 §1 Node row](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 22 | "Iota; `kind` is an **open string**, min fields `id,kind,created,updated`; everything else conventional — GUARDRAIL.md:40-43" |
| ybeads labels as union set | [exp-001 §1 Label row](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 24 | "`labels: string[]`, merge = set union — SPEC.md:156, 524-532" |
| Recommendation: open kind + facets as labels + per-app rules | [exp-001 §2 Node kind](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 39 | "ybeads closed `work_kind` + facets; git-work open `kind`. Brief says apps are config-driven label sets, so **recommend open kind + facets as labels** (git-work #10) with per-app validation rules. Inferred." |
| Provenance/confidence as app label set over props | [exp-001 §2 Provenance](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 42 | "Only claim-atlas models it, and only as a design sketch (status: scoping, README.md:127). Nothing measured on storage. Keep as a memory-app label set over `props`, not core fields." |
| Departure is the largest and uncorroborated | [exp-001 Implications](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md) line 95 | "The open-kind + AppSpec approach is the largest departure from ybeads and is uncorroborated by any note — it needs its own decision record." |
| beads' closed type set and free labels | [exp-002 §D](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) lines 56, 58 | "issue types … `bug feature task epic chore decision message molecule gate spike story milestone` + registered custom types"; "`labels []string` free-form" |
| beads memories are flat strings; avoid | [exp-002 §E](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 97 | "`kv.memory.<key>` flat string memories — avoid — pim memory needs labels/rules; model memories as first-class entries with label sets" |
| Memory apps = label set + rules at projection time | [exp-002 Recommendations](../plans/plan-001-james-dixson-c3af0a/findings/exp-002-beads-grite-source.md) line 112 | "Memory apps: model as `label set + rules` applied at projection time, not as `kv.*` config rows." — *this ADR places enforcement at `apply` rather than projection so that the journal never holds a rejected write; see ADR 0001.* |
| Rule-engine options and fit (deferred to ADR 0007) | [exp-003 §4](../plans/plan-001-james-dixson-c3af0a/findings/exp-003-crate-landscape.md) line 55; [§5](../plans/plan-001-james-dixson-c3af0a/findings/exp-003-crate-landscape.md) line 61 | *inferred* "ascent/crepe fit 'allowed edges, state transitions, validations' when the rule set is fixed at compile time; cozo/nemo/egglog fit when rules must be user-editable at runtime"; rhai "mature `Engine::register_fn`; 1.x stable" |
| No maintained graph+Datalog store exists | [exp-003 Implications](../plans/plan-001-james-dixson-c3af0a/findings/exp-003-crate-landscape.md) line 102 | "No maintained embedded 'graph + Datalog store' exists; the rule layer must sit over SQL/RDF, with rules either compiled (ascent) or interpreted (rhai/steel/scryer)." |
| Implemented structural validation only | `crates/pim-core/src/store.rs` `Store::validate` | `"create requires a kind"`, `"set requires a field name"`, `"label must not be empty"`, tombstone conflict; no kind or label vocabulary in core. |
