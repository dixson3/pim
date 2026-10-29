---
type: Evidence
okf_spec: OKF-PLAN
description: 'Retry-limit escalation: prior H1/H2/null-payload cases corrected, but an id-less CLI array element still disappears into a passing empty result.'
---
# Personal completion recheck — round 3

**Reviewed code:** `424d0bbd280c4517df3ebf768a700a5635f5cd03`.
**Corpus:** `0b156f783aa9495116af24ff87fc51cb559f63aed0c1f07a3cfe6a19a3bb5828`.

**Disposition: HOLD — retry-limit escalation, not verified.** No further repair was dispatched. The executor explicitly reported max-attempts=3, recorded yf_attempts=2 preserved on the affected work, and that the next detected failure must escalate. On the new failure below, planner notified the master and instructed the executor to hold without edits or counter resets. Executor acknowledged clean/stable code and no bead/plan mutation. The recorded counter is still 2; this document does not pretend it was incremented or that the limit was raised.

## Independent checks that passed

All checks in this round were performed personally by the planner, not by conflicted delegates.

- Fresh `check-h0.sh all`: exit 0 with 103 cells, 92 mandatory evaluated, zero expectation mismatches, 19/19 runtime controls. Normal semantic totals remain 87 shipped-pass / 3 measured-defect / 3 accepted-unimplemented / 2 unsupported / 8 not-run. Current-format safety refuses exit 1; the shipped adversarial batch refuses its 28 forgeries with exit 2.
- Full run launched under an owned armed HOME/.gitconfig and GIT_OBJECT_DIRECTORY sentinel: zero hook/object files escaped.
- Exact prior residual-H1 transformations rerun against this independent real report: original exit 1; all seven malformed variants exit 2. This includes schedule relabel/rejection-assertion removal, missing operations, missing/contradictory step evidence, wrong/missing exact-stream hashes and missing label maps. Commands and input digests are in `h1-personal-recheck.json`.
- Exact direct backend integration-test entrypoint under an owned armed HOME with config-suppression variables absent: exit 0 and **zero** outside hook writes. A separate unconfined Git push positive control invoked the same hook once, proving it was armed. `h2-personal-recheck.json` records setup, command, hashes, outputs and control.
- Exact prior CLI null-payload proxy: real CLI calls forwarded, only claim data.node and ready data.ready replaced with null. Bootstrap and certification now both exit **1**, with zero setup errors. Thus complete observed nonconformance is not misclassified as unusable/setup failure. `h4-null-payload-recheck.json` retains the proof.
- Source inspection confirms required evidence is now derived from canonical fixture/cell/stream data in evidence.rs; library entrypoints require hermetic Git config, and integration tests self-reexecute with cleared environment/owned HOME rather than mutating multithreaded environment state.

These checks establish progress; they do not override the remaining false green.

## Remaining measured H4 defect: invalid array elements are silently dropped

Location: `crates/pim-regression/src/surface.rs`, `ids` normalizer. For an array, it still uses `filter_map` over each element's `id.as_str()`. An element with no usable ID disappears instead of making the payload fail its declared shape.

**Personal reproduction:** use a disposable Node proxy forwarding the actual freshly built pim executable, preserving command exits and all envelope metadata. Change only successful `ready` payload `data.ready` to `[{}]`. The array's element is malformed, but the normalizer returns `[]`.

Observed result: **bootstrap exit 0**, 103 cells, 92/92 mandatory evaluated, zero mismatches. Both `I1.main/sqlite/cli/reopen` and `I1.main/git/cli/reopen` remain `shipped-pass`; their observation records ready as `data_types.ready="array"` and normalized `value=[]`. This is a false green under the already-requested required nested payload-shape checks, not a request for production fixes or new capabilities.

Exact command/proxy bytes/output and hashes: `h4-array-element-repro.json`. Complete malformed report: `invalid-array-element-report.json`.

- Proxy SHA-256: `a44b0b4cc0d3d10909b6478a74eef5f958ea272a1e39a1ca965a065ff91d48ce`.
- Malformed report SHA-256: `09c005287aa1b889130200b96174153ef1759e4b5172ea0d9cc261dec677f180`.

Executor independently confirmed the source cause and is holding without another repair.

## Operator decision required before another attempt

Recommended narrowly bounded authorization: raise/authorize the affected retry budget explicitly for one repair that validates each required array element before normalization, never silently filtering malformed elements into a valid empty result. Include missing/null/wrong-type IDs, null/id-less elements, and mixed valid+invalid arrays in the selected CLI result shapes; retain genuine empty-array and valid populated-array positive controls. Preserve complete genuine nonconformance as exit 1 and missing/contradictory report provenance as exit 2.

Alternatively, hold or re-scope without further execution. No retry-limit reset or waiver is implied by the recommendation. Any new approval must be routed through the master.

## Independent tooling blocker remains

The operator separately selected planning a yf compatibility blocker. That work has **not** been started by this planner. H0's unchanged gate-typed Begin wrapper still yields the required pour-fidelity count mismatch. Even after a future successful harness recheck, the appropriate state is **H0_REPAIRS_VERIFIED_TOOLING_BLOCKER_REMAINS**, never READY_TO_LAND until the separately authorized tooling/gate resolution is complete.

No graph edits, gate retyping, dependency changes, production fixes, global tools, implementation push, merge-back or apply occurred in this review. Historical execution/review rounds remain unchanged. Planning and execution resources remain available for resumption.
