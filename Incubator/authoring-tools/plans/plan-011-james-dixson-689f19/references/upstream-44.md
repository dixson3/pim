---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream #44: Tooling: yf-overview-document source contract, tabbed
  HTML renderer and freshness workflow'
---
# Upstream #44: Tooling: yf-overview-document source contract, tabbed HTML renderer and freshness workflow

URL: https://github.com/dixson3/pim/issues/44

State at capture: OPEN

Complete body captured after authorized publication (2026-10-28 UTC):

## Separate tooling scope
Build the reusable yf-overview-document skill under .agents/skills/, with its plans, tests and artifacts in Incubator/authoring-tools/. PIM is the initial consumer; PIM-specific content remains in docs/overview/ and contains no skill-development material.

Generalize the initial overview prototype into a documented source/schema and layout contract: tabs/sections, glossary, source/commit pins, status labels, diagrams, citations and limitations. Render deterministically to portable HTML; support keyboard navigation, deep links, mobile sizing, reduced motion and usable no-JavaScript content. Integrate Archify without rewriting its validated outputs and preserve the diagram evidence chain.

Define update triggers for accepted/rejected/amended ADRs and implementation milestones. Detect stale content or unresolved source hashes, distinguish authority from explanation, and require explicit evidence before changing implemented/proposed badges. An update check may record a justified no-change result; do not silently ignore known stale claims.

Keep build/test machinery outside product knowledge, with no machine-specific absolute paths in portable artifacts. Test at least one non-PIM document and cold generation/rebuild. Prototype success is not delivery of a finished skill: require discovery/trigger tests, validation and a hoist checklist for yoshiko-flow.

## Sequence and ownership
Reusable diagram integration prerequisite: #43. Initial PIM baseline may use the isolated prototype before this reusable skill is complete; #42 owns product explanation, this issue owns tooling.

