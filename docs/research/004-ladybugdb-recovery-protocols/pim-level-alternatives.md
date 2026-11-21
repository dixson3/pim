**With the native pin unchanged, none of these alternatives transparently preserves both the current native commit boundary and automatic recovery of every complete but unwitnessed commit under subsequent WAL damage.** Shadow generations offer the smallest structural change, but do not close that ambiguity. A retained payload protocol can close the data-loss gap by making durable preparation irrevocable. Git authority offers a clearer separation of durable history from native recovery, with the largest departure from accepted Option B.

This was read-only research: no edits, probes, builds, recovery opens, or agents.

**Evidence and constraints**

[ADR 0001 Amendment 1](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/docs/adr/0001-journal-is-truth.md:85) and [ADR 0006 Amendment 1](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/docs/adr/0006-storage-backends.md:186) require original events, derived graph, clocks, commit records and receipts to commit in one native transaction. The graph is derived; original Iotas remain the authority. [store.rs](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-ladybug/src/store.rs:995) implements that boundary.

The [final attempt report](</Users/james/workspace/dixson3/pim/docs/plans/ladybugdb-wal-recovery-amendment/execution/attempts/product@prove-recovery-design#2/artifacts/implementation-report.md>) establishes that S01/S03 accepted losing complete native commits beyond the witness floor. Its campaign also exceeded its wall-clock budget; no proof passed. The [investigation](/Users/james/workspace/dixson3/pim/docs/plans/ladybugdb-wal-recovery-amendment/references/recovery-investigation.md) explains why surviving bytes cannot distinguish interrupted append from subsequent truncation of a completed transaction. Journal/graph parity cannot prove historical completeness.

Assumptions below: one serialized writer; no out-of-protocol native writes; exact original event payloads retained; filesystem synchronization behaves as documented. Correlated destruction of every retained copy requires independent replication or backup. Process-kill evidence would not establish power-loss guarantees.

| Alternative | Relationship to accepted Option B | Complete native commit before acknowledgement |
|---|---|---|
| Shadow generation | Keeps journal/graph co-transactionality; adds publication and generation semantics | Preserved if staging remains recoverable; ambiguous damaged staging still requires refusal or additional authority |
| Retained redo/intent | Adds external authoritative recovery payload and decision semantics | Recoverable if preparation is irrevocable and payload survives; may also finish commands that never native-committed |
| Git authority/native cache | Replaces native authority and native commit point | Preserved when Git commits first; native-only commits are prohibited protocol states |

**1. Per-command shadow generation, verified checkpoint, durable publication**

Start from an immutable, checkpointed current generation. Register a unique candidate durably **before any native mutation**: store UUID, parent generation/digest, command identity, payload digest, candidate path and protocol version. Clone or copy the immutable parent, execute one native transaction, checkpoint and close, verify expected history plus graph parity, then publish the candidate.

Publication needs a metadata protocol: synchronize candidate data and directories; durably record its verified identity/hash; write and synchronize a replacement current-generation manifest; atomically rename that manifest and synchronize its parent directory. Retain the previous generation until recovery and reader-retention rules permit deletion. A filesystem clone only optimizes copying; neither cloning nor rename alone proves crash durability.

The difficult interval is **native commit → checkpoint/verification → publication**. A candidate may contain a complete command while the current manifest still names its parent. Recovery must inspect registered candidates and roll forward valid committed successors before accepting another writer. It must not discard them merely because publication never happened.

Current [recovery.rs](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-ladybug/src/recovery.rs:433) explicitly discards pre-intent staging. That policy is suitable only where staging contains no unique authoritative history; it cannot be reused for command generations.

A pre-command descriptor locates an orphan but cannot establish whether its native transaction committed. A post-commit marker leaves the same unwitnessed interval. If damaged staging is ambiguous, preserving current semantics means retaining it and refusing—not returning the parent as recovered success. Calling only manifest publication “commit” would make unpublished native commits disposable, explicitly changing the requested preservation rule.

Concurrent read snapshots must pin a generation for their entire operation. Publication routes new snapshots to the successor; existing readers keep the old generation. This requires generation-aware handles, bounded retention/backpressure, and an amendment to the current single-database-object lifecycle. Repeated generations under long readers can defeat disk and memory limits.

**Assessment:** least structural disruption, but not a complete solution to the stated damaged-unwitnessed-commit problem.

**2. Retained complete redo/intent payload**

Before entering native commit, durably record a framed, checksummed, ordered command package containing:

- Exact Iotas, identities, stamps, actors, replicas and timestamps.
- Parent history digest, sequence, namespaces, relevant app/lineage state and reducer version.
- Request ID, payload digest, receipt/result information, and sufficient deterministic data to reproduce all associated metadata.

A high-level instruction such as “increment” or “claim next task” is insufficient: re-execution can allocate different identities or depend on changed state.

Two semantics are possible:

- **Preparation remains abortable.** Payload retention prevents byte loss, but ambiguous native completion still cannot be classified. Recovery must refuse, or risk committing a command that never committed.
- **Durable preparation is irrevocable.** Validate and allocate events under the writer lock first; once the package is durable, recovery must eventually apply it. Native failure after preparation becomes pending/unknown, not rejected. Replay is idempotent, using original events and receipts without re-stamping.

The second approach covers every complete native commit because its package necessarily preceded it. It also completes some commands killed before native commit. That is an explicit new PIM commit decision, not merely better WAL recovery.

Native transactions can still atomically materialize journal, graph and receipts. However, the retained package and preparation decision now constitute external recovery authority. They need a new store-envelope/protocol version and ADR amendment. Truncating redo after a verified checkpoint requires a durable base-generation/high-water manifest and retained fallback; deleting it merely because native commit returned recreates the gap.

Readers may continue seeing the previous snapshot while preparation/materialization is pending, but acknowledgement and request status must consistently expose the new decision semantics.

**Assessment:** smallest functional change that can meet the broader preservation goal with unchanged native code, provided irrevocable preparation is accepted.

**3. Git/reference journal authority with disposable native materialization**

Commit exact events and command metadata to Git first, then apply them to Ladybug. Bind each native snapshot to an authoritative Git head. On native corruption, rebuild from Git; never publish native events absent from that authority.

The existing [GitJournal implementation](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-git/src/lib.rs:402) supplies journal append machinery, but adoption is not configuration-only. Existing per-namespace WAL refs require a command-wide root manifest or equivalent transaction mechanism for commands touching multiple namespaces, `_config`, clocks and receipts. Object durability, ref-update durability, orphan objects and recovery need explicit verification; Git object creation alone is not a committed command.

This preserves original-event authority and uses established reference behavior, but supersedes Option B’s native atomic authority. Git commits become the commit point. A failed native update means committed history awaiting materialization. Reads must use one known materialized head and either wait for requested freshness or explicitly report lag.

The historical Git benchmark in [ADR 0006](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/docs/adr/0006-storage-backends.md:43) measured roughly 2.2 ms single appends, but used different command shapes and cannot establish present feasibility.

**Cost and bounded experiments**

The [measurement contract](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/.repair-evidence/measurement-contract.json) requires **370 commands**, including twenty indivisible 500-mutation label commands, over 10k nodes/20k edges. A 300-second history limit permits about **811 ms average per command**, tighter than a 2-second p95 alone. The [budget file](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/.repair-evidence/repair-budget.json) specifies 64 MiB pools, 576 MiB aggregate three-owner RSS and 128 MiB disk growth; its status field still says proposed.

Shadow generations add copying, checkpointing, verification and publication per command; full-history verification each time risks cumulative quadratic work. Redo/Git add sequential durable writes and replay retention, generally less copying, but retain native mutation/checkpoint costs. Keeping old and new databases open can multiply pools; 64 MiB is not total RSS.

Recommend these **future experiments**, not another broad campaign:

1. Specify every crash interval and expected outcome first. Require an independent ledger of completed native commits, including unwitnessed ones.
2. Test orphan staging, torn preparation, complete commit before publication, lost response, interrupted checkpoint, clean-boundary truncation and repeated recovery. Ambiguous states must never silently revert.
3. Measure fixed 100/500-mutation commands at three fixture sizes with overlapping snapshots. Stop on explicit resource limits.
4. Only then run three unchanged full histories and the prescribed concurrent-client/RSS measurements. Use an external wall-clock watchdog that survives controller failure and accounts for host sleep.

**Recommendation:** investigate irrevocable retained payload preparation first. It adds the least machinery capable of reconstructing the missing history, but requires explicit commit-semantics approval. Keep shadow generations as checkpoint/publication infrastructure. If external recovery authority is unacceptable, retain refusal; shadow copying cannot remove the ambiguity.
