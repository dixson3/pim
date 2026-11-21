**The existing pin cannot provide the requested recovery guarantee through replay configuration.** A viable alternative needs either a changed native commit protocol or storage that independently preserves authoritative WAL contents. Transaction framing alone improves validation; it cannot distinguish an interrupted append from later destruction of a committed suffix.

This was read-only: no edits, builds, probes, plans, or agents. Source findings use bundled v0.22.3 code; binary/source equivalence remains unverified.

**Where native commit becomes authoritative**

Three points differ:

- **Recovery authority:** a decoded COMMIT makes the preceding transaction eligible for replay. [`dryReplay()`](/Users/james/workspace/dixson3/pim/docs/plans/ladybugdb-wal-recovery-amendment/references/recovery-source/native/src/storage/wal/wal_replayer.cpp:929) advances its accepted offset at COMMIT; it does not consult a persisted durable sequence.
- **Guaranteed durability under the storage contract:** [`waitForDurabilityNoLock()`](/Users/james/workspace/dixson3/pim/docs/plans/ladybugdb-wal-recovery-amendment/references/recovery-source/native/src/storage/wal/wal.cpp:273) flushes, synchronizes the file and initially its parent directory, then advances an **in-memory** durable sequence.
- **Visibility and response:** [`TransactionManager::commit()`](/Users/james/workspace/dixson3/pim/docs/plans/ladybugdb-wal-recovery-amendment/references/recovery-source/native/src/transaction/transaction_manager.cpp:111) publishes after that durability wait. Checkpoint failure can subsequently report an error despite a durable commit.

A complete COMMIT may survive before the synchronization call returns—or before it begins. Recovery accepts that surviving transaction. Therefore neither publication, native return, nor caller acknowledgement defines the complete history recovery must preserve.

The [failed attempt](/Users/james/workspace/dixson3/pim/docs/plans/ladybugdb-wal-recovery-amendment/execution/attempts/product@prove-recovery-design#2/artifacts/implementation-report.md:24) demonstrates the problem: S01 and S03 treated loss of complete, unwitnessed native commits as successful recovery.

**1. Transaction framing plus protected commit authority**

A native redesign could use:

1. Immutable transaction frames containing store/generation identity, transaction sequence, predecessor digest, exact length, original event bytes, redo contents and a whole-frame digest.
2. Durable frame storage before any commit decision becomes authoritative.
3. A protected commit descriptor naming the frame’s exact extent and digest.
4. Recovery and publication governed by that descriptor.

The crucial change is step 4: a complete frame awaiting its descriptor is **prepared**, not committed. The descriptor is the commit decision. Merely adding metadata after today’s recoverable COMMIT recreates the gap—even if metadata precedes visibility.

This requires changing both native commit and native recovery semantics. It cannot retroactively classify existing ambiguous WAL tails.

“Protected” needs an explicit contract. Checksums detect torn metadata; alternating slots preserve an older valid value. Neither proves that the newest committed descriptor was not subsequently destroyed. Protection could mean independently retained metadata replicas or an append-only decision history with a specified corruption tolerance. Selecting an older valid slot silently after losing the newest decision is unacceptable.

If the descriptor survives but its frame fails validation, recovery **detects missing committed data and refuses**. Reconstruction requires another intact frame copy. If both descriptor and frame disappear consistently, local validation cannot establish the missing history.

A pre-commit **intent** can improve detection without redefining native COMMIT: persist the intended sequence before entering native commit, and refuse unresolved cases. It closes an evidence gap by making uncertainty visible, but cannot distinguish “never committed” from “committed then lost.” Automatically abandoning that intent recreates the problem.

**2. Redundant WAL**

Redundancy can supply the missing reconstruction material. Copies need independently verifiable frame identities, matching history chains and explicit handling of conflicting or incomplete copies.

Ordering remains decisive:

- **Native COMMIT, then mirror:** leaves an authoritative commit with only one copy.
- **Require two complete copies to commit:** changes commit authority; one complete copy becomes prepared data.
- **Preserve today’s first complete COMMIT as authoritative:** redundancy must already protect its payload and decision when that COMMIT becomes recoverable. A later asynchronous copy cannot guarantee this.

A practical native design can durably replicate prepared payloads first, then publish a protected commit decision. Recovery accepts an unacknowledged decision whenever its required payload survives; missing payload causes refusal or reconstruction from another replica.

This tolerates only specified losses. Two files on one filesystem do not establish independent failure domains. Coordinated truncation of every copy and its decision evidence remains undetectable without another trusted record.

**3. Intact generations**

Immutable generations can prevent an interrupted append or checkpoint from damaging the only committed representation:

- Build and synchronize a candidate generation containing the previous committed history plus the complete command.
- Publish an authoritative generation descriptor using a defined durable namespace protocol.
- Retain the previous generation and sufficient independent decision evidence until reclamation is safe.

A killed candidate write leaves the prior generation intact. But an old generation alone cannot reconstruct a newer committed command. Losing the published generation while selecting its predecessor is still data loss unless a protected descriptor detects it or another copy reconstructs it.

For existing native semantics, copying a live database after commit is another post-commit gap. Making generation publication the commit point requires changed authority, or a storage layer that durably preserves every relevant native write before it becomes recoverable.

**Checkpoint and reclamation are part of the protocol**

Current [`rotateForCheckpoint()`](/Users/james/workspace/dixson3/pim/docs/plans/ladybugdb-wal-recovery-amendment/references/recovery-source/native/src/storage/wal/wal.cpp:66) synchronizes and renames active WAL to frozen WAL, then synchronizes the directory. The [checkpointer](/Users/james/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/lbug-0.22.3/lbug-src/src/storage/checkpointer.cpp:581) flushes shadow data, records CHECKPOINT, and applies shadow pages. [`retireFileNoLock()`](/Users/james/workspace/dixson3/pim/docs/plans/ladybugdb-wal-recovery-amendment/references/recovery-source/native/src/storage/wal/wal.cpp:234) truncates, synchronizes, removes and directory-syncs retired WAL.

A replacement must transfer both **contents and completeness evidence** into a validated checkpoint before retiring their last protected copies. The checkpoint descriptor should bind the committed history endpoint and all required database/graph files. Retention must span interrupted publication, restart and cleanup. Keeping only an older checkpoint protects a prefix, not later commits.

PIM must retain exact original events and command membership throughout; replay cannot replace them with newly authored equivalent events.

**What existing configuration/API can do**

[`SystemConfig`](/Users/james/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/lbug-0.22.3/lbug-src/src/include/main/database.h:60) exposes checksums, strict replay and checkpoint controls. None supplies protected durable transaction decisions, redundant WAL, or permanent generation retention.

Non-strict replay catches broad deserialization failures and accepts a preceding boundary. Strict replay detects malformed bytes but cannot detect clean-boundary suffix removal. Disabling checkpoints retains more WAL; it does not protect that WAL.

There is a C++ filesystem registration API, but [`Database::initMembers()`](/Users/james/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/lbug-0.22.3/lbug-src/src/main/database.cpp:159) initializes storage and performs recovery during construction, before ordinary post-construction registration. This is not a demonstrated drop-in recovery interception API. A native fork/change is needed for altered commit authority; an independently engineered storage layer could preserve existing semantics without changing the WAL format.

**Failure assumptions and decisive experiments**

No single `pwrite` is assumed atomic. [Native writes and synchronization](/Users/james/workspace/dixson3/pim/docs/plans/ladybugdb-wal-recovery-amendment/references/recovery-source/native/src/common/file_system/local_file_system.cpp:517) include multi-write behavior and macOS `F_FULLFSYNC` with fallback. SIGKILL establishes neither power-loss durability nor protection against later corruption.

Proposed bounded experiments—not executed:

1. **Authority boundary:** one command containing several original events; stop at frame write, frame sync, decision write/sync, publication and response. Independently record authoritative commits, including unacknowledged ones.
2. **Indistinguishability:** create identical surviving bytes from interrupted append and committed-suffix truncation; include exact-boundary truncation. Require refusal unless independent evidence distinguishes them.
3. **Protection matrix:** damage each payload/decision copy individually, tear metadata slots, remove the newest descriptor, and substitute a stale generation. Require exact reconstruction or explicit refusal.
4. **Checkpoint lifecycle:** interrupt rotation, shadow synchronization, decision publication, application and reclamation. Compare exact event bytes and whole-command membership against the independent authority ledger.
5. **Storage model:** inject short/reordered writes and synchronization failures separately from SIGKILL; test power loss on a declared storage stack.

The acceptance rule must count every authoritative native commit, not merely acknowledged requests or internally consistent surviving state. No design should promise reconstruction—or even detection—under arbitrary coordinated loss of data and all evidence that it existed.

---

A full immutable commit image is a credible alternative, provided **image completion and commit authority are explicitly separated**. I’ll leave upstream issue/PR inclusion to your investigation.

A concrete protocol would be:

1. Create a fresh image containing the previous committed history plus the entire command, preserving original event bytes and command membership. Include store identity, generation, predecessor digest, exact size and content digest.
2. Synchronize the complete image and its directory entry. Validate it before publication.
3. Publish a protected decision naming that exact image. This decision becomes the native commit authority.
4. Publish in-memory visibility and eventually return success. Retain the predecessor and required redundant copies through checkpoint/reclamation.

A large `pwrite` is unnecessary for correctness: the image can use many writes because an interrupted staging image has no commit authority. A complete staged image without a publication decision is also uncommitted **under this new protocol**.

That last condition is essential. If ordinary LadybugDB COMMIT occurs inside the staged image and still counts as an authoritative native commit, discarding the unpublished image would violate the requirement. The implementation must explicitly make that internal operation preparation, with native recovery honoring the outer publication decision. Wrapping today’s native commit with a later rename or manifest does not accomplish this by itself.

The publication mechanism also needs a precise failure contract:

| Surviving state | Permissible recovery |
|---|---|
| Old authority; incomplete or complete staged image | Recover old committed image, provided staging never acquired commit authority |
| New authoritative decision; intact matching image | Recover new image, including an unacknowledged command |
| New decision; image missing or damaged | Reconstruct from an intact duplicate, otherwise refuse |
| New decision lost; old decision/image remain | Cannot safely infer that the old generation is latest without independent completeness evidence |
| All newer data and authority evidence coherently lost | No general local detection or reconstruction guarantee |

Atomic namespace replacement can provide a publication boundary under a documented filesystem crash model, with file and directory synchronization. It does not make the image’s writes atomic, provide immunity to subsequent corruption, or prove the newest generation survives. A kill during publication may leave its outcome unknown to the caller; recovery must accept whichever valid authoritative publication survived.

Compared with transaction-framed WAL, immutable images simplify recovery: validate a complete committed object rather than interpret a damaged mutable suffix. They can also prevent staging writes from overwriting committed data. **They do not independently solve historical completeness or same-volume corruption.** Retaining the predecessor supplies rollback material, not the missing latest command. Stronger protection requires an intact copy of the latest committed image and protected evidence identifying it.

For this design, the decisive experiment is a publication-boundary matrix: interrupt every image-write/sync and decision-write/sync step, then separately destroy the newest image, newest decision, and both. The oracle must distinguish prepared images from authoritative commits and require every authoritative unacknowledged commit to be recovered exactly or explicitly refused. Falling back to a valid predecessor must never count as success when a later authoritative commit is known to have existed.
