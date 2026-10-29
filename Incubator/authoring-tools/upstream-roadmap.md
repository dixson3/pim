# Authoring-tool roadmap

This is the **separate tooling track**, approved for project-local incubation. It is not part of PIM ADRs or product knowledge. The initial PIM overview uses an isolated prototype; the reusable skills below are not yet implemented or installed.

The [2026-10-29 ordering review](plans/plan-011-james-dixson-689f19/execution-order.md) recommends **#43 → #45 → #44** for one context: establish the adapter, prioritize the review portal for upcoming ADR decisions, then generalize overview maintenance. #44 and #45 share #43 as a prerequisite and may proceed together; no dependency between them was added.

| Issue | Scope | Planned home | Sequence |
| :-- | :-- | :-- | :-- |
| [#43](https://github.com/dixson3/pim/issues/43) | Archify adapter and actual project-local routing/override | `.agents/skills/yf-diagrams-archify/` | First reusable integration; no global skill modification |
| [#44](https://github.com/dixson3/pim/issues/44) | Overview source/schema, tabbed renderer, freshness and update workflow | `.agents/skills/yf-overview-document/` | After #43; generalize the baseline prototype |
| [#45](https://github.com/dixson3/pim/issues/45) | Structured full-statement reviews with comments/exceptions and explicit reconciliation | `.agents/skills/yf-review-portal/` | After #43; coordinate source/status concepts with #44 |

## Isolation and reuse

Plans live under `plans/`, beginning with `plan-011-james-dixson-689f19` as a scoping record. Templates, test fixtures, receipts and helper code stay here or in the eventual skill directory. Product-specific explanatory content and diagram sources/outputs stay with that product. Do not put skill implementation explanations into PIM ADRs or `docs/overview/`.

The intended later destination is `dixson3/yoshiko-flow`; hoisting is not authorized now. Validate each skill against a non-PIM example and remove project/machine assumptions before proposing that move. Keep James Dixson/MIT attribution on new code, retain third-party attribution, and use open-source dependencies.

## Initial prototype contribution

`prototype/` contains the baseline renderer, diagram-regeneration wrapper and browser/freshness tests. It consumes PIM content but is not a PIM memory or process engine. It deliberately precedes completed reusable skills so that product explanation does not wait on all tooling design.

The prototype does not prove project skill discovery/override behavior, generic review catalogs, conditional approval reconciliation or a complete reusable update workflow. Those remain #43–#45 deliverables. The initial PIM overview contributes to product issue #42; it does not close all maintenance work.

## Review portal preservation requirements

Generalize the prior plan-008/009 full-statement review behavior without weakening it: no preselected votes, partial reviews, independently scoped choices, comments and conditions, pinned sources/catalogs, safe import/export, atomic repository Save/Load and optimistic revisions. Saved input is not acceptance, implementation permission, commit or publication. Retain immutable raw inputs and separate authorized reconciliation receipts.

A rejected item does not choose its opposite; acceptance with an exception must not flatten to unconditional acceptance. Old catalogs must not silently carry votes onto changed statements. Diagram validation is not proof that a diagram's claims are true. The portal is reusable for plans, ADRs, diagrams and other structured artifacts, with honest self-reported identity and no unattended authority escalation.

## Next session

Scope #43 first, using the installed Archify skill and actual harness project-scope discovery rules. Keep `plan-011` in scoping until its selected deliverable has detailed acceptance tests and review; do not execute the whole tooling roadmap from this document. #44/#45 may exchange draft contracts while waiting for the reusable adapter interface.
