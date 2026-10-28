---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream #43: Tooling: project-local yf-diagrams-archify adapter and
  diagram routing'
---
# Upstream #43: Tooling: project-local yf-diagrams-archify adapter and diagram routing

URL: https://github.com/dixson3/pim/issues/43

State at capture: OPEN

Complete body captured after authorized publication (2026-10-28 UTC):

## Separate tooling scope
Develop under .agents/skills/yf-diagrams-archify/, with plans/evidence in Incubator/authoring-tools/. This is portable authoring infrastructure, not a PIM ADR or product capability. Intended later destination: dixson3/yoshiko-flow.

Use the installed Archify native authoring/validation/delivery workflow instead of d2 for this project's new documentation. Preserve source candidates, semantic sources and receipts; do not relabel handcrafted output as validated Archify output. No edits to global installations. Establish and test actual project-scope discovery/routing precedence; a differently named skill is not automatically an override for existing d2 references.

Provide portable path/config resolution, reusable diagram artifact contracts, failure reporting, offline exports where supported, link/source freshness checks and browser evidence. Do not fork/vendor all of Archify or broaden a renderer pass into a semantic correctness claim. Existing historical d2 evidence remains unchanged unless a separately requested conversion is needed.

Follow yf-skill-authoring contracts and test positive/near-miss trigger intents. Keep James Dixson/MIT attribution on new code and preserve third-party attribution. No global package installs without approval; open-source dependencies only. Hoisting later requires a generic non-PIM example and removing machine/repo-specific assumptions.

## Sequence and ownership
Tooling home approved: Incubator/authoring-tools/; future project skill .agents/skills/yf-diagrams-archify/. Supplies reusable integration for #44/#45. No PIM ADR dependency.

