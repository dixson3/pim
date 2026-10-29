---
type: Evidence
okf_spec: OKF-PLAN
description: 'Complete open-issue ordering review: 35 GitHub issues covered; local hoist tombstones distinguished from completion; safety, dependency and sequencing review performed without new tests or upstream mutations.'
---
# Open-issue ordering review — 2026-10-29 UTC

## Coverage and authority

Read the fully paginated GitHub open-issue inventory, all three comments on the two issues with comments, current plan status and local bead mappings/dependencies. There were 35 open issues and no pull requests in the returned set. API relationship summaries reported no nonzero dependency/sub-issue counts; relevant sequencing is recorded in issue bodies and the local graph.

All 35 open issues had exact external-ref mappings. Thirty-two PIM issues are archived in this plan; the three separate tooling issues are archived in their tooling plan. A machine check verifies disjoint coverage and exactly one primary disposition per issue. Multiple milestones of a coarse issue are discussed explicitly, not counted as duplicate work.

Twenty-one architecture/tooling issue bodies previously reviewed in the preceding intake were byte-compared against the fresh inventory and were unchanged. Newly examined older work and all comments were included. Historical #7 comments predate subsequent accepted decisions and the new phase policy; they were not treated as current authority over the scoped acceptance records/current issue body.

Source snapshots and coverage receipts are under `references/open-issue-order-*.json`. The recommendation is `execution-order.md`. No GitHub issue status, title, body or dependency was changed; no local dependency edge was changed or hoisted defect reopened. The local administrative review task is distinct from those upstream work items.

## Bookkeeping verification

Read-only verifier `69f7e49f-1a37-46f` found:

- #6 maps to completed plan-005 epic `pim-mol-tjr`, with implementation and recorded native/parity evidence. Commits `21d3005`, `93f927f`, `77343d2` and `e33b58d` are ancestors of HEAD and cached origin/main. The recorded disabled-builtin negative comparison is by error code, not an unqualified identical-message guarantee.
- #6 is therefore a completion-reconciliation candidate, not a new implementation plan. This review did not rerun its tests or close the tracker.
- #14–#22 map to local closed records whose reasons explicitly say hoisted upstream. They are unresolved defects, not delivered fixes. Together with #6 they explain 35 GitHub open versus 25 locally open push candidates.
- Plans 003/010/011 remain scoping without approved execution fingerprints. The parent separately queried `bd list --all --type gate --json` (the ordinary list omits gates): all 28 recorded gate beads are closed. These scoping plans still require future operator start-gate approval; absence of an open bead is not execution authority.

## Safety prerequisite review

Read-only investigator `2acab05a-4d39-44e` checked issue bodies against current code and recorded plan-006 reproductions, without rerunning them:

- #17/#18: `crates/pim-sqlite/src/lib.rs` initialization changes WAL/schema state before version refusal and treats an absent version row as initialization. Define safe recognition/refusal rather than require migration.
- #21: `crates/pim-core/src/model.rs` decoding and subsequent re-encoding can lose unknown outer fields and invalidate birth identity. Require faithful accepted-input identity or explicit rejection, not necessarily opaque forward compatibility.
- #19/#20: `crates/pim-core/src/store.rs` can retain an old projection after failed reconstruction; `crates/pim-git/src/sync.rs` admits fast-forward heads differently from divergent histories. Define journal health/write fencing and validation before authoritative promotion. Staging a fetch is not the same as admitting it.
- #22: Git replay can reject a bad current-version snapshot despite intact WAL. This is a recovery concern, not a requirement to migrate old formats.
- #15/#16: current same-version concurrent graphs expose order-sensitive dependency readiness and incomplete cycle reporting in `appspec/readiness.rs`. Fix the chosen dependency relation without banning legitimate process or ontology cycles.
- #14: `merge.rs::insert_edge` can retain a stale incoming index for injected same-ID endpoint replacement, while public writes derive fresh IDs. The accepted immutable-endpoint model needs an explicit admissibility/index disposition, not an obligation to support mutable endpoints or erase the old counterexample.

Recorded probe sources include plan-006 `probes/tests/baseline.rs` (`lc045`, `ei017`, `ei004`) and `compatibility.rs` (`cm002_sqlite_version`, `cm003_sqlite_unknown_field`, `cm003_git_unknown`, `cm003_sqlite_unknown_op`, `cm005_git_sync`, `cm004_git_versions`). Several format probes inject unsupported data; they do not establish that ordinary valid writers produce it.

The key sequencing result is corpus bootstrap before trustworthy certification: tests may first record named defects, but later correctness gates cannot count expected defects as correct behavior. The new no-migration phase policy does not dismiss all integrity bugs.

## Independent ordering critique

Read-only critic `73a49e36-7c6f-46a` reviewed the proposed order against all issue bodies. It found complete coverage and no unavoidable circular dependency, while recommending five adjustments. All were incorporated:

1. Label the default lane as priority order, not universal prerequisites. Independent readiness fixes, lint and some app-state slices may proceed earlier.
2. Bring #41's native consumer requirements forward alongside #29 mapping, while retaining its implemented demonstration after #40.
3. Bound #38 finalization to the agreed factoring/profile deliverable and explicitly preserve the current whole-issue #36/#38 prerequisites on #40. A partial-milestone substitution requires reconciliation, not interpretation.
4. Show deletion/restore/purge as separate capability branches, not a hidden barrier before the native process runtime. Resolve D4 before choosing a deletion shipping profile without presuming irreversible-first.
5. Keep #10 publication scoped to explicit included capabilities. Wrappers and sync are separate optional deliverables, and Linux/Windows CI preparation can start before final publication.

The review is not the formal approval cycle for any execution plan. The plan remains scoping.

## Overview impact and limits

No architectural decision, implementation behavior or advertised capability changed; this is scheduling/ownership clarification. The existing overview therefore requires no semantic/source re-pin solely because of the order review. No PIM runtime tests, standards study or model experiments were run, and no product-code change is claimed. Previously uncommitted overview/prototype/instruction changes remain outside this review's scoped plan-bookkeeping commits.
