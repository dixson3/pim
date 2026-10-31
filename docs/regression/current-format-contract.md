# Current-format admission and reload contract (accepted, bounded)

## Acceptance receipt

The operator accepted decisions **P1, P2 and P3 as written**, explicitly and in the master session. The
answer recorded verbatim is "Accept P1–P3 as written (Recommended)". This is separate from the plan approval
("Approve bounded plan (Recommended)"). The receipt is
`docs/plans/plan-012-james-dixson-d1af33/references/policy-acceptance.json`, committed at
`cf0bd0ce043c98300e42138205811e00b9c6d224`.

| Field | Value |
| :-- | :-- |
| Accepted | P1, P2, P3. None amended, none withheld |
| Reviewed proposal | `docs/plans/plan-012-james-dixson-d1af33/design/current-format-contract.md` |
| Proposal SHA-256 (receipt = recomputed at execution) | `3849f383a4fe5167b86ffac09fab66954f3349e7fb5cc826cfb39073d0aba72d` |
| Companion proposal (P3 profile) | `design/corpus-contract.md`, SHA-256 `cef864e4630b7e1c0cfc020e9f15f7f9c04d15cdf7d01e525de0369039afe165` |
| Reviewed plan fingerprint | `2dd5d32c657cac2a4b15027285cf62f1760181494fbd3b46aa6b143aa05d2db7` |

The three decision sections below are copied **verbatim** from the reviewed proposal. Any change to them needs
re-review and a new acceptance; editing this file is not a substitute. Everything outside those three sections
is publication context: the receipt, references to the actual inventory, and known gaps with their owners.
None of that context adds policy.

This is not a new ADR. Existing accepted semantics keep their authority. A requirement stated here describes
the desired safety property. It does **not** state that current backends already satisfy it.

## Actual format inventory

The formats, entry points and version markers this contract governs are measured in
[format-inventory.md](format-inventory.md) and pinned in
[`tests/regression/source-index.json`](../../tests/regression/source-index.json).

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

## Desired safety versus known implementation gaps

| Contract clause | Current implementation (measured or corroborated) | Owner of the later fix |
| :-- | :-- | :-- |
| P1.1 new versus existing input | **Implemented by plan-013 (SQLite):** `SqliteJournal::create_new` acquires an absent path exclusively; `open_existing` never creates; `open_uri` `Existing` uses it (no exists-then-create race) and `Create` never adopts an existing empty or schema-empty file | done for SQLite (#17/#18) |
| P1.2 refusal before promotion | **SQLite implemented by plan-013:** version, minimum structure and every stored row (all namespaces, shared decoder) are validated read-only before any writable setup; no DDL, stamping or index creation on existing input. **Still open:** Git sync promotes refs before chunk validation (#19/#20) | #19, #20 |
| P1.4 identity preserved | **Implemented by plan-013:** `Iota`, all 13 `Op` variants, `Edge` and `ExternalRef` refuse unknown typed fields on JSON (SQLite) and CBOR (Git WAL and snapshot) decode. Not included: outer facade mutation-envelope coercion (#47), raw duplicate-key and universal birth-hash validation | #47 (facade boundary) |
| P1.5 refusal before mutation | **SQLite implemented by plan-013:** refused existing input keeps its main database and any WAL / rollback journal byte-identical; WAL/SHM state is validated only through a read-only connection (derived SHM changes recorded), a rollback journal is refused unsupported; symlinked paths are resolved first (sidecars live next to the target), and a new store is never created over orphan sidecars. Measured by H0 D17/D18/D21. No universal cross-process admission claim; unix only verified | — (bounded; #22 recovery separate) |
| P1.6 confined fixture paths | **Implemented here** in the `pim-regression` loader only: owned roots, no destination argument, traversal/symlink refusal | this plan (harness only) |
| P2 cold recovery | A corrupt current-version Git snapshot is fatal despite an intact WAL (#22) | #22 (admission/sync/recovery lane) |
| P2 identity under merge/replay | Same-ID EdgeAdd replay leaves a stale index (#14); merged cycles are mishandled (#15/#16) | #28/H1 (#14); readiness lane (#15/#16) |
| P3 certification | `pim-regression certify` refuses everything except all-`shipped-pass` current evidence | this plan (classifier only); no capability is certified |

While these gaps remain open, no trusted import, sync or recovery claim is made. The fixture loader's strict
refusal is the only admission behavior this plan implements. Backend safety defects are measured and deferred,
not fixed. No production format version, migration or fallback is introduced.

**Update (plan-013, bounded repair).** #17, #18 and #21 are repaired as recorded in the rows above, with no
format version, migration, recovery or fallback. The accepted P1–P3 text above is unchanged. #19, #20 and #22
remain open, so whole current-format safety is still not certified: H0 `current-format-safety` refuses (exit 1)
on D22, while the narrow `safe-opening-identity` profile (D17/D18/D21 only) certifies. Evidence:
`docs/plans/plan-013-james-dixson-079bc7/evidence/`.

## Exclusions and retention

No production format change, new backend admission implementation, data migration, active-store inventory, full restore/purge, BPMN model, ontology app, beads importer/cutover or native-binding feature change. Actual beads data is retained. Original plan-007/008/009 files and historical binary fixtures deliberately retained for regressions are untouched. Future active-store declarations or new architectural choices require new explicit scope/acceptance.

## Execution publication boundary

After explicit P1–P3 acceptance, execution may publish this bounded policy to `docs/regression/current-format-contract.md` with an acceptance receipt and actual-format inventory. If implementation discovers that a proposed requirement would conflict with accepted ADRs, stop the affected work and route the concrete conflict to the master. Do not resolve it through a loader trick or a new oracle. Policy publication and implementation evidence remain distinct from closing #27 or #36.
