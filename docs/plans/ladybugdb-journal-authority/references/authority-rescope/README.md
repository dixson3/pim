# Recovery protocol alternatives after the failed witness proof

Investigation date: 2026-11-21. Status: source-based research and proposed directions, not an approved design, implementation or successful durability proof. Tracking: `pim-c5g`.

## Finding and recommendation

A post-commit witness cannot repair the information loss demonstrated by the failed proof. The next approach should put **complete recovery data and the commit decision in one coherent durability protocol**, rather than infer commitment from a damaged tail or add metadata after the existing native COMMIT.

There are two credible directions:

1. **Native transactional recovery redesign:** retain Option B's single native authority, but change the native commit/replay/checkpoint protocol. Prepare immutable transaction redo units, protect their contents, and make a durable publication decision the authoritative native commit boundary. This needs a native fork or supported upstream change; it is not a PIM wrapper or configuration fix.
2. **Irrevocable exact-event journal before materialization:** persist a complete ordered command package before touching Ladybug, define that durable preparation as the PIM commit decision, and make native journal/graph/receipts an atomic materialization of it. This is the least invasive candidate with the existing engine pin, but explicitly changes Option B's native-authority architecture.

Recommendation: if keeping **native-only authority** is mandatory, investigate direction 1 with a small protocol design and upstream qualification first. If minimizing custom database-engine maintenance matters more, prefer direction 2 and explicitly amend the authority/commit semantics. Do not spend another campaign trying to make an after-the-fact witness sufficient. Neither direction is proved here.

## What the failed proof rules out

The native engine can durably commit before a separate witness is published. After later truncation, the surviving bytes and old witness can be identical to those from an interrupted append that never committed. Checksums and `verify()` establish properties of surviving data, not that missing history never existed.

The reconciled prototype actually accepted loss of complete unwitnessed native commits in S01 and eleven S03 cases. Its own scenario assertions incorrectly treated those outcomes as success. The interrupted campaign exceeded wall-clock limits and had incomplete memory/accounting evidence. These are recorded failures, not positive proof of the witness proposal. See [failed-proof summary](evidence/failed-proof-summary.json).

A last-good offset, successful prefix replay, larger single `pwrite`, post-commit filesystem clone, or a second copy written after native commit does not eliminate the same interval. Keeping an older generation is useful for refusal/diagnosis, but cannot recreate its missing successor.

## Direction 1: native prepared frames and authoritative publication

A transaction unit would contain the complete redo necessary to recover one atomic command: original events, graph/hidden-metadata effects, clocks and receipt membership, or the engine's equivalent complete transactional redo. Bind its store identity, sequence, predecessor/history identity, exact length and whole-unit digest. Preserve event bytes and command membership; do not re-execute high-level commands that allocate new identities.

The proposed sequence is:

1. Write a complete prepared unit to staging without changing committed history. Large units can use many writes; correctness must not depend on one write being atomic.
2. Synchronize the prepared contents and required namespace entries, and establish whatever protected copies the chosen failure model requires.
3. Publish a protected native commit decision identifying that unit. **Native replay must use this decision as commit authority.** A prepared unit is not itself today's recoverable COMMIT followed by a new witness.
4. Publish in-memory visibility and return the result. If the process dies after the authoritative decision but before response, recover the complete original command.
5. Transfer committed units into a validated checkpoint generation before reclaiming their last protected recovery copies. Retire data and decision evidence together under a crash-safe protocol.

This changes the engine's definition of when a transaction becomes committed. It can retain journal, graph, clocks and receipts in one native transaction boundary, but cannot be presented as merely retaining the old WAL semantics. Legacy malformed WAL cannot be retroactively classified by the new protocol.

A commit decision and a surviving complete frame provide a recovery route. A surviving decision with missing data requires reconstruction from an intact redundant copy or explicit refusal. Missing newest decision evidence is not permission to silently choose an older generation. The precise replication/publication scheme and fault assumptions are unresolved design work: checksums, two files, alternating metadata slots and atomic rename do not by themselves prove that the latest committed history cannot disappear.

Useful primitive: immutable transaction-sized units, rather than copying the full database per command. This has a plausible command-proportional I/O cost; that is an engineering hypothesis, not a benchmark result. The engine's native redo and graph application still need atomic visibility, failure handling and checkpoint coordination.

### Required failure contract

The design must state which failures it tolerates: process death, short write, sync failure, a damaged payload or decision copy, interrupted checkpoint, and storage rollback are different cases. Independent copies require explicit failure-domain assumptions. No local protocol can promise detection or reconstruction after coordinated loss of all latest data and every record that it existed.

Crucially, the independently recorded test oracle must track **authoritative commits**, including those without a returned acknowledgement. Prepared-but-uncommitted objects and committed-but-unacknowledged objects must be different test states. A failed new publication must never silently redefine an old authoritative native COMMIT as disposable staging.

## Direction 2: exact-event journal with irrevocable preparation

Serialize commands under the existing owner. Validate, assign original identities/clocks, and construct a full deterministic command package before native mutation. Persist the exact events, parent history identity, command/request identity, affected namespaces and sufficient receipt/metadata information to materialize the command without re-stamping or re-running decisions.

Once the package is durably published, the command is irrevocably committed at the PIM level. Then apply it idempotently in a single native transaction containing the native journal, graph, metadata and receipts. Native failure after that decision means **committed but materialization pending**, not a rejected command. Recovery retries the exact package. Retrying does not guarantee eventual success: persistent native failure requires repair or rebuilding materialization while preserving the committed journal. Reads must not silently present an older materialized head as current; freshness failures and bounded write backpressure need explicit API behavior. A lost response retains the same request outcome.

This closes the native-commit-before-witness gap because the reconstructible command exists before any native transaction can commit. It also means a command may become committed even if the process dies before native COMMIT. That is an explicit semantic change, not a safety bug to hide.

A complete payload that remains abortable does not solve the ambiguity: recovery still cannot infer whether to commit it after native history is damaged. Irrevocability is the decisive difference.

This resembles the earlier journal-authority/materialized-graph option rather than accepted Option B. It requires an ADR and envelope/protocol change, an authoritative publication mechanism, request-state semantics, reader freshness rules and safe journal retention. Native graph reads can remain owner-served snapshots. Original immutable events and complete-command atomicity remain requirements, but the external journal is now authoritative recovery data, not an incidental cache or witness.

An existing Git journal could supply object/ref storage, but adoption is not configuration-only: commands spanning namespaces require a command-wide authoritative root, and object/ref durability and retained-history rules must be demonstrated. A purpose-built immutable command journal is another option. Neither eliminates the need to protect the authority itself against the declared storage faults.

## Comparison

| Approach | Keeps native-only authority? | Reconstructs missing complete commands? | Main limitation |
|---|---|---|---|
| Native prepared-unit/publication protocol | Yes, with changed native commit semantics | Only if protected complete data survives | Native engine work, versioning and independent fault proof |
| Irrevocable exact-event journal | No; requires an explicit architecture amendment | Yes, from surviving authoritative command packages | New commit point, pending-materialization semantics and journal maintenance |
| Full shadow database per command | Not transparently; publication must become a new commit point or committed orphan generations remain authoritative | Only if latest complete generation survives | Commit-to-publication ambiguity, copying/checkpoint costs, retained-reader generations |
| Post-commit witness or backup | Yes, but insufficient | No, if needed payload was not retained before loss | Recreates the demonstrated gap |
| Permissive replay or larger write syscall | Existing authority nominally retained | No general guarantee | Can drop complete commits; write size is not crash atomicity |

Full shadow generations remain useful for checkpoint/recovery publication. They are not recommended as the primary per-command solution: they add copy, checkpoint and validation costs, and merely moving COMMIT into a staging database does not make its completed transactions disposable.

## Upstream evidence and pin qualification

Read-only GitHub inspection found:

- [Issue #1376](https://github.com/LadybugDB/ladybug/issues/1376) tracks commit/checkpoint/recovery failures and fixes. Its recorded update is 2026-11-17. Some fixes remain draft or incomplete; its stress results are upstream evidence, not our validation.
- [Issue #1497](https://github.com/LadybugDB/ladybug/issues/1497) remains open and reports that lenient replay drops intact commits following damaged records, and can replay prior commits twice around a checkpoint. This independently supports rejecting blanket permissive replay.
- [PR #1520](https://github.com/LadybugDB/ladybug/pull/1520) fixes a torn-record read crash by turning it into an exception. It does not prove historical completeness or solve the failed witness argument. The v0.22.3 release notes credit #1522; this report does not infer inclusion of #1520's merge from that release note.
- The latest published release returned by GitHub is still [v0.22.3](https://github.com/LadybugDB/ladybug/releases/tag/v0.22.3), published 2026-11-07. There is no newer stable release identified here to recommend as a tested fix.
- Comparisons between the merge commits for #1358, #1361, #1378 and #1380 and locked commit `6a3e04a8f28474a258f68fe5030dfd88df26eff6` report **diverged** histories. Merge dates do not establish release inclusion. Divergence alone also does not exclude a cherry-picked equivalent.
- The locked commit's `transaction_manager.cpp` matches the crate-bundled file byte-for-byte (SHA-256 `ea7d2dd61105913c6a6eed6ad34a148e0c20bd6a8f07e854e959981aaed74213`). It still throws the “Transaction committed successfully, but the post-commit checkpoint failed” exception at lines 185–188. This establishes source identity for this file, not reproducibility or equivalence of every prebuilt artifact.

Saved upstream issue/PR metadata, bodies, ancestry results and the source snapshot are under [upstream/](upstream/). The original upstream license is included. These files are dated evidence; current upstream may change. No issue, PR, message or other external write was created.

Native redesign should first qualify an exact upstream candidate and identify remaining protocol gaps; it must not import a moving main branch or assume upstream's proposed lenient-tail fix meets PIM's stronger complete-commit contract. Changing the pin needs its own packaging/source-identity and format-compatibility evidence on both supported platforms.

## A bounded next investigation, before another implementation attempt

1. **Choose authority explicitly.** Native protocol redesign or an irrevocable exact-event journal. Do not describe one as preserving the other's commit point.
2. **Specify the state machine before coding.** Mark exact prepare, authoritative commit, visibility, acknowledgement and reclamation points. List the required independent evidence and declared corruption/rollback exclusions.
3. **Replay the failed counterexample first.** A complete authoritative commit followed by loss/truncation before acknowledgement must recover exactly or refuse explicitly. A coherent older prefix is not successful recovery. Include newest-decision loss and clean-boundary truncation.
4. **Use a small deterministic fault matrix.** Interrupt each durable-write/publication transition; damage payload and decision copies separately; exercise repeated recovery and checkpoint reclamation. Stop on the first unsupported guarantee rather than launch a broad random campaign.
5. **Prove the supervisor first.** The previous monotonic-only watchdog did not enforce elapsed time across macOS sleep. Use sleep-inclusive deadlines, durable start/end records, bounded child commands and process-group ownership. On wake or supervisor loss, terminate the owned campaign and record timeout/unknown honestly. Treat sleep during a campaign as invalidating it; do not subtract it silently. A machine cannot execute a kill while suspended, so do not promise termination at an asleep wall-clock instant.
6. **Then measure cost.** The unchanged 370-command history must fit 300 seconds: about 811 ms per command on average, in addition to the 2-second command p95. Keep the original 10k/20k fixture, 500-mutation commands, snapshot concurrency and three-owner memory evidence. Native extra syncs and retained journal/generation costs cannot be excluded from measurements.

No new native experiments or proof budget were consumed in this investigation. No engine pin, approved plan, shipping implementation or real store was changed. All blocked runs remain blocked. This research does not create a third repair successor or authorize a narrower fault model.

## Supporting source investigations

- [Native alternatives and commit-boundary analysis](native-alternatives.md)
- [PIM-level alternatives and resource implications](pim-level-alternatives.md)
- [Failed proof and controller decision](evidence/failed-proof-summary.json)

Architecture overview disposition: no change. These are proposals, not accepted ADR amendments or implemented behavior; updating `docs/overview/` to present them as current behavior would be premature.
