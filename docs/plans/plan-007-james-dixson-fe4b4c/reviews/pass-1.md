---
type: Review
okf_spec: OKF-PLAN
description: Independent reading review approves requirements capture with two low nonblocking execution-evidence cautions.
---
# Plan Red-Team: plan-007-james-dixson-fe4b4c

## Verdict: APPROVE
**Mode:** reading

Approval is for the requirements-capture plan to proceed to operator approval—not authorization to execute probes or implement compatibility. No blocking defect was established.

## Strengths

- **Stage boundary is explicit and consistent.** The plan, scope, operator-direction reference and upstream triage agree: deliver consumer requirements, representative real-bd evidence and a #23 handoff. App definitions, full conformance, emulator implementation and lifecycle acceptance remain deferred. #29 stays open.
- **Inventory completeness is distinguished from behavioral coverage.** Issue 1.2 requires disposition of every candidate within declared source roots; Issue 1.3 and Epic 2 select bounded representative observations. The plan neither treats a literal `bd` search as complete inventory nor substitutes ten successful probes for compatibility coverage.
- **Source selection reflects actual implementation structure.** Targeted reading corroborated the scout’s warnings: `_shared/sync.py` documents canonical helpers and vendored copies; `yf/src/embed.rs` distinguishes release-embedded and debug-source behavior; `plan-execute.formula.toml` explicitly delegates execution structure to dynamic injection. The plan accounts for all three instead of treating installed scripts or static formulas as authoritative alone.
- **Safety is a prerequisite, not an assumed property of `--sandbox`.** Issue 2.1 precedes baseline execution and requires routing negative controls, isolated configuration, fail-closed initialization and confinement evidence. Existing stores, upstream helpers and arbitrary command gates are excluded. The unproven safety premise is acknowledged rather than presented as a planning result.
- **Consumer demand remains separate from incidental implementation behavior.** Contracts require source evidence, consumed fields, exit handling and state expectations. Mocks are not promoted to real-bd measurements; normalization cannot erase consumer-sensitive distinctions.
- **Pim’s broader purpose is preserved.** Guidance supersession, claims/evidence/retraction and non-DAG ontology relationships constrain later design. Boundary labels remain hypotheses; neither beads readiness nor issue lifecycle becomes a universal core requirement.
- **The dependency graph is feasible.** Source pinning precedes both enumeration and isolation work; contracts and verified capture tooling precede observations; synthesis precedes independent review. Future implementation decisions are not prerequisites for this capture stage.

## Concerns

| # | Severity | Basis | Concern | Recommendation |
| :-- | :-- | :-- | :-- | :-- |
| C1 | low | inferred: Issue 1.1 establishes the inventory boundary, while later independent review challenges its coverage; no explicit scope-change rule is stated. | “Complete within scope” could become misleading if execution excludes a difficult current consumer surface merely because its invocation is dynamic or its provenance is unavailable. The existing unresolved-disposition requirement substantially mitigates this. | In `capture/source-scope.md`, distinguish source-boundary exclusions from unresolved candidates inside that boundary. Record changes to the boundary and their reasons; retain difficult current consumers as unresolved rather than silently removing them from coverage counts. |
| C2 | low | inferred: Issue 2.1 requires confinement proof and lists negative controls, but the proof method is intentionally deferred. | An isolated HOME and sanitized environment alone would not demonstrate that the pinned binary cannot write outside its sandbox or contact a service. This is an execution acceptance risk, not an established defect: the plan already requires stronger evidence and permits halting. | Make `evidence/isolation.md` distinguish controls imposed by the harness, checks of actual bd routing, observed filesystem/process/network effects, and residual limits. Do not label confinement established solely because fixture creation succeeded or a mock rejected unsafe arguments. If evidence is insufficient, halt real-bd mutations as specified. |

Both concerns are nonblocking implementation guidance for existing deliverables, not requests to expand this stage into full inventory during planning or a general sandbox framework.

## Measurements

| Check | Command | Exit | Note |
| :-- | :-- | --: | :-- |
| Current capability gate | `test -d "${YF_SOURCE_ROOT:-$(dirname "$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")")/yoshiko-flow}/.git" && bd --version && command -v uv` | 0 | Run from pim root. Source checkout and tools were available; bd reported 1.3.1. This establishes availability, not isolation. |
| Source revision | `git -C /Users/james/workspace/dixson3/yoshiko-flow rev-parse HEAD` | 0 | Returned `8c97581e85fd48ebdfac45866b03fd213b9a783a`, matching the scout. |
| Source tracked working-tree diff | `git -C /Users/james/workspace/dixson3/yoshiko-flow diff --quiet` | 0 | No unstaged tracked differences. This check does not establish absence of staged changes or untracked files. |

Additional evidence was read directly from the bundle and the three targeted source files identified above. No mutation probes, full inventory, test execution, database operations or issue changes were performed. Conformance and bundle-audit outcomes were supplied by the caller and recorded in the bundle; they were not independently rerun in this reading pass.

## Missing

- **No blocking planning artifact is missing.** Complete call-site enumeration, installed-copy reconciliation, isolation proof and behavioral captures are execution deliverables, not facts this review assumes already established.
- The scout establishes source accessibility and identifies important strata; it does **not** establish inventory completeness or sandbox safety. The plan correctly preserves those limits.
- Whether selected observations will resolve enough questions for #23 remains unknown until capture. An explicit unknown is acceptable evidence, but the handoff should state which lifecycle questions it leaves unanswered rather than implying that representative coverage settles them.

## Gate Assessment

- **Start gate:** Appropriate. It preserves the distinction between the operator’s planning request and later execution consent.
- **Source/tool capability gate:** Reachable and currently passes. Its evidence does not depend on blocked Issue 1.1; pinning is correctly left to that issue.
- **Safety prerequisite:** Issue 2.1 provides the required barrier before Issue 2.2. Its evidence must necessarily be produced during tooling development, so it is not an omitted frontloaded approval gate. Fixture mutations used to establish safety must themselves obey the restricted, disposable-store authorization.
- **Reconcile gate:** Appropriately follows execution completion. Independent substantive review is an explicit predecessor, not replaced by validator success.
- No dependency cycle, unmet issue prerequisite or measured gate-placement defect was found.

## Upstream Assessment

The partial disposition of #29 matches its captured issue text and the operator’s narrower request. Consumer inventory and real-bd baseline evidence can inform #23 before app mapping and full conformance exist; the plan avoids making completion of those later stages a circular prerequisite.

The ten scenario families are sensible selection categories, not a substitute for discovering actual requirements. Source extraction must still retain consumer-backed history/provenance, discovery/linkage, removed-object references and transaction/resume assumptions even when they fit awkwardly into those categories.

Excluding #23, #30, #27 and #7 from completion is justified. Local external references remain in scope despite upstream integration being excluded. Test-only pim stores do not justify using or deleting real beads stores. The final handoff and reconciliation must preserve these distinctions and leave broader #29 open.

## Resolutions

| Concern | Severity | Resolution | Actor | Status |
| :-- | :-- | :-- | :-- | :-- |
| C1 | low | Issue 1.1 now requires recorded boundary changes and retention of difficult consumers as unresolved. Evidence: `grep -q 'record every boundary change and reason' docs/plans/plan-007-james-dixson-fe4b4c/plan.md` → exit 0. | main-session | resolved |
| C2 | low | Issue 2.1 now separates enforced controls, actual routing, observed effects and residual limits; fixtures/mocks alone are insufficient. Evidence: `grep -q 'Successful fixture creation or mocked argument rejection alone is not confinement proof' docs/plans/plan-007-james-dixson-fe4b4c/plan.md` → exit 0. | main-session | resolved |
