---
type: Reference
okf_spec: OKF-PLAN
description: Include exactly #17/#18/#21; H0 foundation and all other defect/architecture owners remain outside the repair scope.
---
# Upstream Issue Triage: Safe opening and identity/decode

Disposition vocabulary: include, exclude, partial, supersede, deferred.

Full current GitHub bodies and comments were retrieved using authenticated gh read commands under the installed upstream skill. `references/issue-17.json`, `issue-18.json`, `issue-21.json` retain the full responses; each is OPEN with an empty comments array. `references/upstream-17.md`, `upstream-18.md`, `upstream-21.md` are the portable body copies. No upstream body, mapping, comment or state was changed during this scan.

| Issue | Disposition | Reason and exit boundary |
| :-- | :-- | :-- |
| #17 | include | Prevent unsupported SQLite recognition from mutating database schema/journal mode or associated state before refusal. No older-format interpretation required. |
| #18 | include | Stop silently adopting an existing database whose version row is absent; distinguish genuinely new construction from ambiguous existing content. |
| #21 | include | Prevent typed decode from silently discarding hash-relevant structure and accepting identity-changing records; valid current structure and extensible app props retain meaning. |

No new duplicated defect tickets. Existing local hoisted tombstones are not proof of completion. The future execution graph will carry new repair tasks, with original mappings preserved. A single coarse plan tracker belongs at authorized intake, not three extra issue mirrors now.

#19/#20/#22 remain later journal/admission/recovery owners. #14/#15/#16 and accepted-unimplemented lifecycle/edge clauses remain explicitly unresolved. #27/#36 stay partial; H0 delivered implementation is reused and its historical receipts are immutable. #46 bookkeeping is not repaired by this plan. #42 is an explanation-impact obligation, not wholesale overview redesign. This triage records inherited user scope, not invented individual answers.
