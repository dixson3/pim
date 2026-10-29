---
type: Design
okf_spec: OKF-PLAN
description: 'Finite bootstrap floor: ten executable/calibration families, nine defect records and two accepted-unimplemented guards, with explicit backend and surface coverage.'
---
# Proposed corpus and runner contract

## Finite case inventory

IDs are stable. Assertions carry individual oracle IDs within the family. Preserve source commit/hash, scenario IDs and authority (`accepted`, `shipped-calibration`, `historical-measurement`, `proposed`) per assertion; do not derive expected behavior from the implementation being tested.

| Family | Minimum assertions | Source intent |
| :-- | :-- | :-- |
| I1 | Completion/reopen preserves record, close reason, actor/comment/ref evidence; read-only lookup does not append journal records | plan-007 NB-5; plan-008 S-01 |
| I2 | Unfinished dependency blocks; explicit completion or gate resolution changes appropriate readiness; listing alone does not satisfy | plan-008 S-04/S-08/S-52/S-54 |
| G1 | Supersession/active scoped recall plus old-rule point lookup and lineage | plan-007 NB-1; plan-008 S-02/S-49 |
| P1 | Distinct support/refute/citation, confidence payload, explicit claim-state transitions and evidence retention | plan-007 NB-2; plan-008 S-03/S-06/S-35/S-50 |
| P2 | Same-endpoint parallel edges have distinct birth IDs; remove one without collapsing the other | plan-009 B-06/S-F04-01/S-F07-02 |
| X1 | Real foreign prerequisite, missing endpoint and inert ExternalRef remain distinguishable; pointer text and identities retained | plan-008 S-19/S-20; plan-009 B-10/B-11; ADR 0013 |
| N1 | Nonblocking two-way relation cycle reloads unchanged without imposing a global DAG rule | plan-007 NB-3; plan-008 S-09 |
| F1 | Rejected local batch has zero appended effects and unchanged projection after reopen | plan-008 S-11/S-56; existing transactional journal tests |
| G2 | Generic-write policy limits are recorded separately from guidance command enforcement | ADR 0007; existing appspec_apps inexpressible-rule test |
| X2 | Shipped provenance AppSpec refuses hypothetical claim-to-issue link; no cross-app link capability inferred | plan-007 NB-4; plan-008 S-18 |
| D14–D22 | One individually owned defect record per #14–#22, subvariants when the issue covers multiple paths | plan-006 baseline/compatibility probes and current issue bodies |
| A8 | Visibility/participation must not satisfy unfinished prerequisites; accepted target, not a shipped P-register | accepted plan-008 AD-1/AD-3/AD-8 |
| A9 | Tombstone alone is not completion; named removal and preserved lineage remain distinct | accepted plan-009 INT-01/INT-02/REC-03/REC-07 |

This is **21 families**: ten seed/calibration families, nine defect families, two target guards. D15/D16 retain blocking-cycle counterexamples separately from N1. Each case may have several assertions, but adding a new app/process or fixing a defect is not implied. G2's current permissiveness can match a calibration oracle without certifying the missing policy; its unimplemented policy assertion stays unsupported/accepted-unimplemented as appropriate. X2's safe refusal can pass the refusal oracle while the requested cross-app link capability remains unsupported.

## Mandatory execution floor

- For I1/I2/G1/P1/P2/X1/N1/F1: both file-backed SQLite and Git, through real Rust library/application APIs, at live, all-handles-dropped/reopen and Store reconstruction stages. Compare actual node/edge/reference/readiness/journal observations; F1 additionally compares before/after rejection. This yields at least 48 required case/backend/stage cells, each with named assertions.
- For at least I1 on each backend, after reopen verify the effective namespace/app/spec restored through `pim-app::Context::enter_user`, not just the fixture-supplied digest. Execute a known AppSpec-invalid mutation and assert it remains rejected with unchanged journal/projection. Persist the effective spec digest in the observation. Keep deliberately unbound N1 distinct; reopening a bare Store is not proof of restored app validation.
- G2 and X2: both backends through actual app/generic-command paths at live and reopen. Keep calibration and unsupported target assertions distinct.
- Replay-copy one captured valid stream spanning P1/P2/X1 into both backend journals; compare exact iotas, actors, timestamps, content IDs, birth IDs and projections. Independent logical loads instead compare declared logical labels and persist label-to-ID mappings; never claim their generated IDs equal historical ones.
- Git P2: snapshot-plus-tail and fresh full-WAL reconstruction are separate cells. Never call SQLite copied-journal replay native transport sync.
- Git P2/X1 finite schedules: replica A then B, B then A, repeated duplicate exchange, and rejected-push/retry/dedup. Record exact operations and delivery order; no general convergence claim.
- Fresh failure companions: D17 (unsupported SQLite version refusal target mutation), D21 (unknown-field identity loss), D22 (current-format corrupt Git snapshot with intact WAL). Each records injected-input provenance, pre/post authoritative bytes or refs, observed mismatch and its named owner. A failure to reproduce must fail expected-defect matching and trigger review; it does not silently become a pass or close an issue. D14–D16/D18–D20 may remain historical-measured/current-not-run with explicit reasons, source hashes and repair lane, rather than blocking bootstrap on all reproductions.
- CLI cells: I1, G1 and P1 on both backends using the built pim executable in separate child processes and explicit scratch store URIs. Verify JSON envelope/result semantics after reopening, not merely command exit.
- Binding coverage: run existing pim-node Rust facade roundtrip/verbs/app-verb tests and label them `rust-facade`, not Node runtime. Inventory actual Node-addon and Python runtime cells; they may be `not-run` with tooling reason in this bounded profile. No native-binding implementation or package installation is required. Never manufacture Git coverage from the SQLite-only older Facade, or native sync support from a core API.
- A8/A9: record accepted source assertions and implementation gaps. Run existing basic read-only visibility and tombstone-only-release calibration where available, but never count an absent participation/deletion API as implemented. Candidate-model rows cannot enter real-backend certification.

The manifest explicitly enumerates the expected cells rather than expanding an uncontrolled Cartesian product. Every non-applicable cell has a profile reason. Mandatory cells cannot be downgraded to not-run merely to keep a green bootstrap. Missing build/runtime dependencies on a mandatory cell are an infrastructure failure to escalate, not a waiver.

## Strict fixture admission and isolation

Use a non-published workspace test-support crate `crates/pim-regression` with fixture, loader, oracle, runner and result modules; logical sources and expectation data live under `tests/regression/`. The executable is named `pim-regression`. Reuse Store/Journal/pim-app, not a second readiness or lifecycle engine. Two separate scratch-only stream modes are explicit: validated unchanged replay of a captured valid stream for exact identity comparison; and deliberate malformed/raw injection confined to negative fixtures. Neither is a generic production import API; the latter must never become a bypass in the ordinary logical loader.

Decode the full envelope and resolve fixture references before creating a store. Reject unknown envelope fields/version, duplicate logical IDs, dangling fixture references, malformed operations, duplicate expected cells and traversal/symlink escapes. Fixture-level references must resolve; a scenario intentionally modeling a missing graph endpoint declares it as such rather than exploiting malformed fixture input. Record AppSpec bytes/digest, namespaces, actors, order and oracle digest. The runner accepts no existing-store destination and creates/removes only its own temporary roots. Cleanup runs on success and failure; crash tests delete only marked scratch state. Output reports may be written to an explicitly chosen report file, never interpreted as store destinations.

## Result and exit contract

Each record includes case/assertion IDs, source commit/requirement/authority, fixture and oracle digests, app-spec digest, backend, API surface, stage, schedule, logical-ID mapping or exact-stream identity mode, expected behavior, observed outcome, semantic status, owner, evidence and skip reason where applicable. Run metadata includes code revision and corpus digests. Absence of a result is not an implicit skip.

Keep `execution_outcome` (`evaluated`, `setup-error`, `not-run`) separate from semantic status (`shipped-pass`, `measured-defect`, `accepted-unimplemented`, `unsupported`, `not-run`). The report displays all five counts and mandatory denominators, not one green correctness total. Preserve historical observation and current observation in separate fields.

`bootstrap` exits 0 only when the required profile is complete, mandatory cells were evaluated, immutable oracles match observations or declared defect signatures, and harness negative controls worked. Exit 1 means a measured assertion/profile mismatch (including unexpected defect pass); exit 2 means infrastructure/inconclusive failure. A successful bootstrap can still report defects and accepted-unimplemented cells.

`certify --profile <name>` selects a nonempty explicit required-cell set and exits 0 only if every cell is current `shipped-pass` with matching corpus/code identity. Any other semantic status, stale/wrong digest, empty/unknown profile, missing or duplicate cell refuses certification. Exit 1 is observed nonconformance; exit 2 is missing/unusable evidence. No capability certification is granted by plan completion alone.

## Negative controls and acceptance tests

The harness test suite must inject: inverted retained-record visibility; inverted blocker result; collapsed parallel-edge IDs; rejected legitimate cycle; wrongly resolved opaque ref; target mutation despite refusal; omitted/duplicate required result; defect counted as correctness pass; unexpected defect pass; stale oracle/report digest; empty certification selection; unknown fixture field/version; malformed/traversing fixture. Each must produce its exact expected non-success result; setup failure must not satisfy an assertion-negative control. At least one repaired/synthetic valid report must pass certification so an always-failing certifier cannot pass its own tests.

Synthetic report tests validate the classifier only. Real observations must originate from the backend/CLI adapters, and the report must label synthetic records so they cannot certify a real capability.

## Verification packaging

The retained-suite floor is exact (run from the execution worktree, with an owned temporary `CARGO_TARGET_DIR` if needed; all stores remain disposable):

```sh
cargo test --locked -p pim-sqlite -p pim-git --test journal --test sync
cargo test --locked -p pim-cli --test convenience_cli --test app_cli
cargo test --locked -p pim-node --test roundtrip --test verbs_roundtrip --test app_verbs
cargo test --locked -p pim-core -p pim-app -p pim-formula
```

The first two selectors were measured green during investigation; the latter two are execution obligations, not claimed passes. `surfaces` includes the CLI and pim-node selectors plus the new surface target. `all` includes all four selectors plus every new harness target and real bootstrap. Missing targets, zero selected tests, infrastructure errors or new failures are non-success and escalate; do not silently narrow these selectors. These are Rust facade tests, not native runtime import evidence.

Provide dedicated Rust integration targets `manifest_contract`, `backend_matrix`, `report_contract`, `surface_smoke` with explicit named tests and count checks where subprocess filters are used. `scripts/check-h0.sh` builds pim and pim-regression, uses temporary output/store roots, invokes the real bootstrap plus those targets and existing backend/facade suites, and fails on missing targets or zero selected tests. It accepts no ambient store destination and leaves no scratch stores. Commit the machine-readable execution report and concise coverage/defect summary under the plan's `evidence/` during execution, with command receipts and code/corpus hashes. Do not pre-create a fabricated passing report while planning.
