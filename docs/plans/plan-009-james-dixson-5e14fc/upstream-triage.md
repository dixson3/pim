---
type: Triage
okf_spec: OKF-PLAN
description: '#24 included; #7 partial and kept open; lifecycle acceptance is input; defects and downstream implementation/design remain deferred.'
---
# Upstream Issue Triage: node deletion and topology (#24)

Disposition vocabulary: include, exclude, partial, supersede, deferred.

Dispositions inherit the operator's request for #24 and the stated investigation sequence; no additional upstream execution scope is inferred. Full issue snapshots are under references. Current plan008 scoped acceptance overrides older lifecycle wording in snapshots.

| Issue | Disposition | Scope / handoff |
| :-- | :-- | :-- |
| #24 | include | Deliver proposed deletion ADR, impact contract, deterministic probes and survivor alternatives. Issue 3.3 resolves design delivery after authorized publication. |
| #7 | partial | Record this contribution, keep implementation umbrella open. Issue 3.3. |
| #23 | exclude | Completed lifecycle investigation; accepted decisions are binding input, not new execution work. |
| #15 | deferred | Parent-cycle/order defect used as baseline regression, no repair. |
| #16 | deferred | Blocking-cycle diagnostic defect used as baseline regression, no repair. |
| #25 | deferred | Walk ownership follows deletion interface; no full owner design here. |
| #8 | deferred | Gate composition follows deletion/walk; no automatic synthesis. |
| #26 | deferred | Retention and physical erasure remain separate. |
| #27 | deferred | Record required forward-format obligations only. |
| #28 | deferred | Stable edge identity direction constrains this design; no API implementation. |
| #29 | deferred | Consumer requirements constrain probes; app mapping/full conformance remain open. |
| #30 | deferred | No emulator implementation or shadow semantics. |

No upstream mutation or closure occurs during planning. Plan003 encryption remains outside scope.
