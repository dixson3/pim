---
type: Evidence
okf_spec: OKF-PLAN
description: 'Parent confirmation: PR-1 corrected or honestly narrowed; proposed investigation may land with concerns. Full regeneration passes at e9b278b; INT-01/INT-02/AD-8a and production implementation remain unaccepted.'
---
# Parent delivery confirmation — PR-1 follow-up

## Main-session verification

Reviewed executor delivery `04fa6ae12fe12c60b1081205d30d159d4677c95e`, followed by parent editorial/metadata correction and evidence regeneration in execution commit `e9b278b`. Original rejection and reproduction outputs remain unchanged. New replay outputs are in `evidence/parent-review-confirmation-reproductions.json` (bundle-root path).

Parent independently ran the original three counterexample commands, all 22 supplemental expectations, 5,814 package checks, 29 unit tests, strict recorded verification including shipped smoke (110 checks/notes), and then the full sandboxed runner after final wording edits: 45 shipped tests, zero failures; shipped/model/comparison aggregates all exit0. No frozen capture or production change. All C/L per-assertion results and C0 supplemental results are exactly unchanged; all 22 PR-1 cases unchanged. Python executable AST is identical after stripping docstrings. Model-source hashes were regenerated through the actual full runner, not patched by hand.

Final editorial corrections: resolution metadata now says22 cases; foreign-edge wording is scoped to dependency/blocker/children roles with the parent exception explicit; find_op docstring states the local-view constraint. Also repaired an unescaped table pipe and reindexed the worktree to remove links to primary-only parent reports. Markdown lint, portability audit and whitespace checks pass; execution worktree clean; merge-tree with primary clean at verification.

## Parent disposition

**Accept the corrected delivery as a proposed design/probe investigation, with concerns.** This is neither operator acceptance of the ADR/INT-01/INT-02/AD-8a nor implementation authority. The 29 INT-01-dependent C passes remain conditional. The 22 supplemental cases include counterexamples/limitations whose expected failures reproduce; their green checks do not mean those limitations were fixed. Retry versus an unseen concurrent restore remains a real unresolved design limitation; restricted preview cannot predict hidden effects, and token integrity is only a registry model. Do not call the restore design implementation-ready.

Landing/publication still needs operator authorization. The existing dry-run blocker is untracked `.archify/` review UI artifacts; preserve them and obtain a scoped stash/restore or separate-commit decision. Reconcile gate/step remain open. No merge-back, push or publication performed by this review.

## Independent focused confirmation (verbatim)

## Verdict: APPROVE WITH CONCERNS — proposed investigation only

Reviewed worktree **`04fa6ae`**. I read the original parent rejection and the complete resolution record, inspected the corrected model, regression definitions, evaluator, ADR, preview contract and relevant shipped Rust code. I did **not** rerun the parent’s validators, tests or saved reproductions; no additional experiment was necessary. No writes, commits or `bd` operations.

**No material blocker remains to landing this as a proposed design/probe investigation.** This does not accept the ADR, INT-01, INT-02 or AD-8a, authorize implementation, or certify production durability/concurrency.

Paths below are relative to the plan bundle unless prefixed `crates/`.

### Verification of PR-1 dispositions

1. **Retry authority, unresolved phases and replay recovery — corrected within the model’s stated scope.**  
   `probes/model/pimmodel.py:598–674` reconstructs the manifest from the tombstone journal record, derives remaining work from live manifest edges, and checks `can_write(ns)` inside every phase execution. Unauthorized remaining work produces `partial`, not `applied`; replay recovery no longer needs `self.ops`. Late edges are excluded from the recorded manifest.

   Review A’s N1/N2 are addressed by `find_op()` selecting the currently winning tombstone/restore record before retry. A locally observed restore or subsequent deletion prevents the obsolete operation from proceeding. The regression definitions exercise both sequences. The pre-first-phase interruption is explicitly `not-started`.

   This is **recovery from replayed model records**, not tested SQLite/git crash durability or crash atomicity inside a phase. The ADR accurately distinguishes that boundary.

2. **Propagated releases — interpretation exposed rather than silently permitted.**  
   `run_model.py:64–95` traces parent propagation to allowed root mechanisms and marks successful traces as INT-02; unresolved propagation remains disallowed. The assertion evaluator at line 307 uses only the configured frozen vocabulary.

   The all-transition count at lines 535–537 addresses Review A’s accounting concern. I inspected both recorded candidate files: **54 runs each, every run carrying the counter, all zero**. `comparison.json` separately records zero INT-02-dependent frozen passes for both candidates. INT-02 remains an unanswered decision, not an accepted policy.

3. **Late outgoing blocker repair — corrected narrowly.**  
   `pimmodel.py:502–517` permits explicit repair only for stored-live, dangling, blocking-role edges, with write authority over the owner namespace. It works despite a tombstoned owner without weakening generic `remove_edge`. Lineage repair is refused. REC-04 describes this distinction.

4. **Preview binding and mode — corrected as a registry model.**  
   `pimmodel.py:719–800` records the requested mode, registers the canonical issued preview, refuses unknown tokens or modified previews, and applies the issued node and mode after authority/snapshot checks. The regression code tests node edits, mode edits, forged tokens and strict/partial behavior.

   `design/impact-preview.md` accurately identifies this as supplemental registry evidence, not cryptographic token security. Restricted-visibility prediction mismatch remains explicitly documented as PR1-4f.

5. **Shipped birth identity — corrected.**  
   REC-12 now agrees with `crates/pim-core/src/model.rs:132–135,178–193`, `store.rs:385–389` and `crates/pim-app/src/dag.rs:258–263`: shipped removal carries the birth-derived `EdgeId`; the missing information is the removal operation/cause.

6. **Supplemental accounting — substantively corrected.**  
   `design/decision-package.md:116–118` acknowledges supplemental runs and excludes them from frozen coverage. Recorded PR-1 evidence contains **22 cases: 18 regressions, two counterexamples and two limitations**, all explicitly excluded from frozen counts. A limitation’s passing expectation is not presented as proof that the limitation was fixed.

### PR1-1j: real residual limitation, not a landing blocker here

The code supports the documented race: retry consults its local journal; restore emits edge-restoration records only for removals it currently sees. Consequently, a concurrent unseen retry removal can survive the merged node restoration, release the dependent and be unrecoverable through those restore/retry APIs.

The ADR now qualifies the local-view guard and explicitly discloses this result in REC-05 and REC-08; the decision package repeats it in §8. The regression labels it **`limitation`**, not a corrected guarantee.

Thus the investigation does **not** establish safe retry/restore composition under concurrency. That prevents treating it as implementation-ready restore semantics, but does not undermine a design-only delivery that preserves the counterexample, leaves policy unaccepted and recommends irreversible-first delivery. Its formal named-removal compliance remains subject to the package’s broader INT-01 qualification.

### Nonblocking wording concerns

- `evidence/parent-review-resolution.md:4` still says **16 supplemental regression cases**. The body and evidence correctly say 22; this is stale metadata, not corrupted accounting.
- `design/decision-package.md:77–78` still broadly says late/unauthorized/invisible edges remain blocking and reported. Qualify this with the **dependency/blocker/children-role** scope used in REC-04; the parent-role exception is otherwise correctly disclosed.
- `pimmodel.py:646–651` retains an unconditional-sounding docstring about never resuming superseded operations. Add “on the retrying replica’s current view” for consistency with the now-correct ADR.

These are proportionate editorial follow-ups, not grounds for another implementation or redesign cycle.
