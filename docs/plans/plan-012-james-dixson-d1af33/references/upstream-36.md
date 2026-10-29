---
type: Reference
okf_spec: OKF-PLAN
description: 'Upstream issue #36 - H0: Build reloadable multi-app regression corpus
  and real-backend hydration gates'
---
# Upstream #36: H0: Build reloadable multi-app regression corpus and real-backend hydration gates

- **Number:** 36
- **Title:** H0: Build reloadable multi-app regression corpus and real-backend hydration gates
- **URL:** https://github.com/dixson3/pim/issues/36
- **State:** OPEN
- **Labels:** 

## Body

## Purpose
Establish the first real-PIM hydration checkpoint before new core semantics are relied upon. This is a reusable executable corpus, not another disposable candidate model. It permits incremental accepted architecture to be exercised before all investigations finish.

## Scope and acceptance
- Curated logical source graphs, loaders, journal/replay fixtures and expected behaviors for issue, guidance, provenance, cross-namespace and cyclic/non-task graphs. Add process cases as their contracts are accepted.
- Separate stable semantic oracles from replaceable current-format encodings. Regenerating a fixture or loader must not silently change an assertion, discard a counterexample or convert unsupported/not-run to pass.
- Matrix each case to source requirement/accepted ADR, backend, API surface and status: shipped pass, measured defect, accepted-unimplemented, unsupported or not-run. Known failures have named owners and cannot disappear behind one green total.
- Exercise SQLite and Git, reopen/cold rebuild, replay/sync where supported, operation ordering, edge identity/parallel assertions, bindings, foreign prerequisites, lineage and crash/failure cases. No claimed convergence from one schedule.
- Preserve frozen plan-007/008/009 evidence as historical oracles; new or changed setups remain separate. Translate consumer intent explicitly rather than treating all observed bd behavior as desirable.
- Fixtures must be isolated from actual operator stores and real beads data. Never run destructive tests against the repository's tracker.

## Gate/output
A repeatable real-library/CLI loader-and-assertion runner, small versioned datasets, negative controls, machine-readable per-case results and an ADR coverage index. Each later hydration slice adds cases and proves the applicable previously accepted behavior remains intact. Historical binary layouts may be retired only with deliberate evidence retention; a universal migration chain is not required.

#27 owns current-format safety policy; #14–#22 keep their measured defect ownership; #28 remains stable-edge implementation. This issue supplies test infrastructure, not a competing lifecycle engine.


## Development and authority boundary
During the current architecture-hydration phase, backward compatibility and forward migrations are not requirements. Preserve reloadable regression datasets and accepted ADR behavior; this is not authority to erase existing data or the real beads database. Current-format integrity, identity/provenance and explicit unsupported input handling still matter. Model success is not real-backend proof. Filing this issue does not approve a particular architecture or execute its implementation plan.

## Sequence and ownership
Can start alongside #37. Supplies the real-backend gate for #28 (H1), #39 (H2) and later #40/#41. #27 handles current-format safety, not a migration-chain prerequisite.

