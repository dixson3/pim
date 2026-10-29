---
type: Design
okf_spec: OKF-PLAN
description: 'Proposed bounded admission/reload policy; implementation gaps remain defects, not certified safety.'
---
# Proposed current-format admission and reload contract

## Status and authority

This is a **proposal for explicit operator acceptance**, not a new accepted ADR. It elaborates the recorded no-compatibility/no-migration direction into a finite test contract. Approval to build the harness alone does not accept this document. The execution handoff must name whether decisions P1–P3 in plan.md were accepted. If the operator accepts only the study/implementation plan, work that publishes this policy as accepted remains blocked.

Existing accepted semantics retain authority. The corpus describes actual results separately; a contract requirement is not a statement that current production backends already satisfy it. No code fixes to #14–#22 are authorized by this plan.

## P1 — Protected inputs and admission boundary

1. New, deliberately empty scratch stores may be initialized by existing supported APIs. Existing nonempty inputs must not be silently treated as new stores.
2. Recognize the current supported storage/layout, journal encoding, AppSpec and API envelope separately; do not infer their versions from each other. Unsupported, ambiguous, undecodable or corrupt input must not be promoted to authoritative current data merely because a parser accepted part of it.
3. No backward-read compatibility, conversion chain, forward migration or mixed-version writer promise is required. Safe refusal is a valid intended result. No auto-stamp or rewrite of an unrecognized store is authorized.
4. Preserve exact retained identities, hashes and lineage. A decoder that drops identity-bearing unknown fields and recomputes a different hash has not preserved the record. In the bounded fixture loader, unknown schema fields and unsupported encodings are rejected before invoking backend creation or writes; no lossy best-effort fallback.
5. A future backend repair must prove refusal before mutation of the protected target's authoritative bytes/references. This plan measures current behavior in disposable copies and labels violations with their existing defect owner. It does not promise transactional admission for current backends.
6. Fixture paths are not arbitrary destinations. The runner creates its own temporary root, strips ambient store selection, and constrains all store files, Git remotes and cache deletion to descendants it created. It must reject an operator-selected existing destination, path traversal and symlink escape. Neither repository .beads nor home/operator stores may be used, even as a convenient source fixture.

## P2 — Reload and reconstruction boundary

- Stable logical source objects and observable assertions are versioned separately from replaceable current encodings. Re-encoding requires a recorded mapping, oracle digest and comparison; it cannot rewrite accepted expectations to obtain green tests.
- Compare normalized observations after fresh load, close/reopen and supported rebuild/replay paths. Normalize only declared incidental values such as generated scratch-root paths or timestamps; never normalize away IDs, hashes, multiplicity, provenance, tombstones or ordering whose semantics the oracle asserts.
- Cold recovery means a specifically named reconstruction path and input condition, not merely another read from the same in-memory object. Git journal/cache rebuild and snapshot fallback must be distinguished. SQLite reopen is not falsely called a journal rebuild when the adapter has no such operation.
- Replay/sync results are scoped to the recorded operation schedule. At least two distinct supported replica schedules are needed for the bounded sync case; neither establishes general convergence. A schedule that cannot run is explicit unsupported/not-run, not inferred success.
- Crash/failure cases record injection point, valid-writer versus hand-injected provenance, target pre/post digest and expected safety property. Unsupported injected records do not prove normal valid writers produce them.
- New process/BPMN, stable-edge, participation, deletion/restore and purge capabilities gain real-backend certification only in their own approved slices. Candidate-model evidence stays historical evidence.

## P3 — Bootstrap results versus capability certification

Every case/backend/surface/operation cell carries one of five semantic statuses: `shipped-pass`, `measured-defect`, `accepted-unimplemented`, `unsupported`, `not-run`. The first requires an actual observation matching its oracle. The second requires a reproduced mismatch, named upstream owner and diagnostic evidence. The third requires accepted source semantics with an implementation gap; no runtime pass is claimed. Unsupported has a specific profile reason. Not-run has a reason and cannot be silently omitted.

Bootstrap success means the manifest is complete, mandatory executable coverage ran, observations are faithful, expected defects match their recorded signature and all negative controls detect their intended violation. It does **not** mean every semantic assertion passed. Keep status totals and required coverage denominators separate from the bootstrap exit code. An unexpected mismatch, unexpected pass of an expected defect, missing/duplicate result, bad manifest, failed negative control or missing mandatory run fails bootstrap and requires reviewed reclassification rather than automatic oracle rebasing.

Capability certification is a separate fail-closed operation over an explicit required-cell set. Every required cell must be `shipped-pass` with current matching evidence. A measured defect, accepted-unimplemented, unsupported, not-run, empty selection or missing cell must refuse certification. This plan tests the classifier and refusal behavior; it does not certify future capabilities or remove #40's whole-issue prerequisites on #36/#38.

## Exclusions and retention

No production format change, new backend admission implementation, data migration, active-store inventory, full restore/purge, BPMN model, ontology app, beads importer/cutover or native-binding feature change. Actual beads data is retained. Original plan-007/008/009 files and historical binary fixtures deliberately retained for regressions are untouched. Future active-store declarations or new architectural choices require new explicit scope/acceptance.

## Execution publication boundary

After explicit P1–P3 acceptance, execution may publish this bounded policy to `docs/regression/current-format-contract.md` with an acceptance receipt and actual-format inventory. If implementation discovers that a proposed requirement would conflict with accepted ADRs, stop the affected work and route the concrete conflict to the master. Do not resolve it through a loader trick or a new oracle. Policy publication and implementation evidence remain distinct from closing #27 or #36.
