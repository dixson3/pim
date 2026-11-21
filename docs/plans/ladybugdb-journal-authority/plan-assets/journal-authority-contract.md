# Authoritative command journal with Ladybug materialization

## 1. Selected architecture and authority

James Dixson selected the second recovery approach: publish an irrevocable exact-event command journal before applying it to Ladybug. This contract replaces the native-only Option B transaction authority, the query repair's native durability interpretation, and the failed witnessed-WAL protocol. It preserves their unaffected obligations. Earlier runs remain blocked historical evidence. This is repair successor 3 under an explicit architectural re-scope, not an operational retry.

The authority is a dedicated Git command journal implemented with the existing `gix` dependency. Ladybug contains an incrementally maintained graph, hidden reducer state, derived event/receipt indexes and an applied-head marker. Its files are disposable **only for this new journal-authority format and only when the complete authoritative journal is intact**. Existing native-authoritative stores must not be reinterpreted, migrated, deleted, salvaged or downgraded automatically.

Approval of this reviewed definition authorizes its implementation in the existing isolated dirty checkout, including the durability adapter and tests below. There is no second routine design/resource gate. A demonstrated inability to meet this contract, missing platform durability capability, changed engine pin or increased budget blocks execution for an operator decision; it does not authorize another protocol silently.

## 2. Concrete journal protocol

Introduce a command-journal interface distinct from the namespace `Journal` transport API. The current transport's sequential `append_batch` and per-namespace refs are not a command-wide authority. Keep explicit `git:` reference-backend behavior separate and honest.

Use a dedicated private repository, one direct authority ref such as `refs/pim/authority`, one parent chain and one complete command per published root. No SQLite, new binary append-WAL, Git subprocess runtime dependency, second authoritative ref, or native engine/version change is introduced. Existing `gix` object/CBOR utilities may be reused; its rename/commit helper is not evidence of fsync durability.

Each versioned envelope binds store/journal identity, command identity, sequence, parent, command kind, required replay/materializer schema, exact ordered original Iotas with namespaces/ordinals, resulting clocks/high-water state, request identity and versioned canonical request digest, and frozen versioned result. Include metadata/clock advances not reconstructible solely from event maxima. The envelope must not contain its own Git OID. Immutable receipt indexes, if needed for bounded startup/status latency, belong to the same root and are validated/reconstructible from its history.

One command-wide writer/maintenance lock is held from reading the authority, checking retries and admitting a fresh command through publication/application. Require native applied head M = journal head J before admitting a new mutation. Validate and allocate original identities/clocks once against J plus staged writes; preserve savepoints. Freeze the exact package before publication. A stale parent rejects before publication; never silently rebase or regenerate stamped events.

Publish as follows:

1. Write complete blobs, trees and commit objects as preparation. Synchronize all newly needed data and namespace entries, including newly created ancestors, under the supported filesystem/device flush contract.
2. Prepare a direct-ref lockfile and synchronize its bytes. Use strict expected-parent CAS (`MustExistAndMatch`), or `MustNotExist` for a genuinely new journal. Missing authority in an existing initialized store is corruption, not permission to recreate it.
3. Atomically replace the authority ref and synchronize the containing directory/required ancestors. Only after successful required barriers may the caller receive a confirmed durable commit. Objects existing without authoritative reachability are preparation, never independently committed commands.
4. Apply the committed envelope incrementally to Ladybug and atomically advance its applied-head receipt in the same native transaction as graph, hidden metadata, clocks and derived event/receipt indexes.
5. Return the frozen result with command/head identity and explicit application status.

The API distinguishes **Rejected**, **AuthorityOutcomeUnknown**, **CommittedApplied**, and **CommittedPending**. Any error after possible ref replacement is unknown until resolved under ownership; do not roll back, retry with new events or report ordinary rejection. Resolve against the validated authoritative chain, including later heads, and complete required durability barriers before confirming a still-live uncertain publication. No native application begins on an unconfirmed live authority publication. After restart, a valid surviving published root is authoritative even without an acknowledgement; never demote it because a response or side record is absent.

An initialized envelope binds journal UUID/genesis and format identity. Initialization itself must have an explicit crash protocol; missing refs or objects in a previously initialized journal must not become a fresh empty store. Reject symbolic authority refs, wrong journal identity, malformed sequences, missing reachable objects and inconsistent envelopes without fallback to an older valid prefix.

## 3. Durability and preservation boundaries

Qualify ordered object/ref/directory persistence on supported local macOS arm64 and Linux x86_64 filesystems. Determine and implement required macOS full-flush behavior and Linux synchronization behavior; do not substitute rename atomicity for durability or assume `gix` automatically supplies barriers. Unsupported mounts/capabilities fail durable-store admission. Do not offer a silently weaker process-death mode.

Evidence must distinguish documented OS/filesystem guarantees, observed syscall ordering, deterministic persistence-model/fault injection and process-death tests. These do not certify arbitrary physical media against power failure. The claim is durable acknowledged journal publication under the documented working filesystem/device contract. A successful flush that lies, coordinated rollback/destruction of all authoritative evidence, or malicious rewriting of a valid historical ref is outside that contract; record those limits explicitly. Detectable authority damage causes preservation/refusal, not native-cache fallback or successful prefix recovery.

Retain the entire authoritative parent chain, exact events, result receipts and required metadata initially. Disable uncontrolled automatic GC/pruning; no concurrent external maintenance of the private repository. Any supported repack/GC/backup participates in the same lock and protects prepared/live snapshot objects. Do not implement history pruning in this plan. A full backup captures a head plus complete reachable closure; validate closure on restore. Reflogs are not a second commit authority.

Native WAL damage can be resolved by replacing **only derived native data** from the intact journal, in an isolated candidate with identity checks and coherent snapshot/lifetime handling. Preserve failed native bytes as evidence under finite retention and report their disk cost. Never make a legacy native-authoritative directory disposable. No real stores may be used as fault fixtures.

## 4. Command outcomes, clients and read freshness

Generate/retain an internal command token on the client before its first mutating request when the caller supplied none. Carry it through begin, commit, reconnect and status lookup. Bind transaction identity once; reject begin/commit key substitution. Same key plus same canonical digest returns the frozen original result without executing the body; same key/different digest conflicts. A later unkeyed call without the retained token is a new command, not an exactly-once promise.

Change core `Transactional`/implicit `apply` outcomes and `transaction<T>` so durable commit information cannot be discarded. Staged inner/savepoint reports are not durable command receipts. Propagate structured unknown/pending/applied outcomes through owner wire, CLI, Node and Python; do not collapse them to strings, generic retryable errors, or unqualified success. Read-only request-status resolution must remain available during native failure.

Every accepted retryable command, including a zero-event no-op, gets its frozen receipt-bearing envelope. Persistent config/app/lineage changes remain original-event commands. Session-only context and read-only diagnostics remain ephemeral. Maintenance acceptance and completion are distinct: a supported maintenance envelope captures a deterministic operation/target/version and status never claims it finished before it did. No new external side effects are added.

After pending or unknown publication/application, block further mutating admission and bound waits/queues; do not accumulate an unbounded journal of commands validated against stale graph state. Resolve/replay under ownership without generating new Iotas. Persistent failure can require rebuilding or repair; retrying is not a guarantee of progress.

Default graph reads must be current with respect to authority captured at call acceptance. Coordinate capture with opening the native read transaction and read the applied marker inside that snapshot. A single consistent later committed head is acceptable; an older head is not silently current. Compound local/remote reads share one native snapshot or owner snapshot token. Pending materialization returns a typed availability/freshness result after bounded waiting. This plan adds no optional stale-read mode. Existing readers at an earlier valid snapshot may finish under bounded lifetime/resource rules; rebuild publication must respect their lifetime.

## 5. Native materialization and application/document surfaces

Retain transaction-local overlay/reducer validation and incremental native writes. `materialize_committed` requires the native applied marker to match the envelope parent; an already-applied matching head is idempotent success, while a gap/conflict requires ordered catch-up or refusal. Atomic native writes include visible/hidden records, edge identity/adjacency, tombstones, derived events, clocks, request indexes and journal/command/materializer-version marker. Post-native-commit uncertainty is resolved against that marker; the Git envelope remains authoritative throughout.

Replay, verification, recovery and original-event export source truth from Git. Full Rust folds remain regression/rebuild tools, never a second full normal-path Projection. Preserve accepted query optimization work but revalidate it; an unaccepted query stage is not evidence of safety.

Freeze/export captures one journal head and closure, preserving original Iotas, `_config`, pins, lineage, duplicate handling and conflicting-stamp rejection. Imports become one atomic import envelope and never re-stamp historical events or apply local mutation admission to historical data. Existing EDN event documents remain event transport, not a promise to preserve original request-deduplication history. Full authority backup/restore preserves command boundaries, receipts and complete closure. Document these distinct contracts and preserve no-clobber behavior.

Default persistent selection becomes the Git command journal plus Ladybug graph, with an explicit new envelope feature/format. Explicit `git:` behavior remains available and cannot silently point at the new private journal. Configured SQLite paths remain refused unchanged. Define the volatile in-memory equivalent without durable-disk promises. Native release pin and shipping platform set remain unchanged.

## 6. Acceptance and inherited criteria

Original C1, C3–C7, C9 and C10 remain in force, interpreted with journal authority and honest pending outcomes. C2 is explicitly replaced: **one authority publication atomically commits all original events, semantic metadata and frozen command result; one separate native transaction materializes the complete command. Pre-authority rejection publishes no command; post-authority failure cannot uncommit it.** C8 is amended only to describe the default as Git authority + Ladybug graph; no shipping SQLite, duplicate full normal-path Rust Projection or dishonest explicit Git fallback is permitted.

Amend ADRs 0001/0006 and relevant 0005/0012 contracts, including blanket failed-commit rollback claims, and update `docs/overview/` at architectural/implementation milestones. Clearly label selected-but-unimplemented versus implemented behavior. Do not erase prior ADR decisions or measurements; append explicit supersession. New diagrams, if needed, use Archify. There is no documentation-only declaration that implementation is complete.

Required tests bind independently expected original history, command/result identity and applied heads, rather than checking only the recovered graph's self-consistency:

- Object/ref preparation, strict CAS, absent/deleted/symbolic refs, initialization and every durability barrier/error boundary; acknowledged roots survive the persistence model, unacknowledged surviving authority is retained, dangling preparation is never promoted.
- Cross-namespace atomic publication, precommit rejection/savepoints, concurrent admission, exact request retry/lost reply, key substitution/conflict, receipt-only commands and clock-only metadata.
- Native death/failure before/during/after materialization, repeated recovery, complete native application without reply, damaged native tail/cache and rebuild from the intact original-event journal. Never accept dropping an authoritative command.
- Authority missing/corrupt closure, clean-boundary history loss where newer evidence survives, foreign identities and legacy stores; refuse/preserve rather than fall back or erase evidence.
- Snapshot/head races, pending write backpressure/fresh-read refusal, owner identity/lifetime, independent stores, linked worktrees and genuine concurrent installed CLI/Node/Python clients.
- Visible and hidden reducer parity, reordered/multi-replica/import histories, real application readiness, event EDN versus full-backup semantics, no-clobber restore, explicit Git and format/platform admission.

The frozen verifier executes named test targets directly; a target absent, empty, skipped, ignored-only, timed out or unsupported is not a pass. Workers add substantive tests for the cases above and retain justified existing tests. Replace witness/native-authority-specific assertions with the mapped new authority assertions; do not weaken unaffected semantics. Independent acceptance audits coverage and frozen command logs, not merely worker summaries.

## 7. Resources, experiments and completion

`performance-budget.json` retains the previous exact numerical contract as historical input. Its old plan/status labels are provenance, not a pending gate in this plan. Approval of this plan adopts those limits for the new architecture. Measure the entire owner and authoritative-journal/native path: 64 MiB native pool, 576 MiB three-owner RSS, 300 s 370-command 10k-node/20k-edge build, native/owner point p95 1/2 ms, core/app readiness 5/8 s, 500-mutation command p95 2 s, startup 500 ms, checkpoint 1 s, native WAL growth 16 MiB, total store growth 128 MiB, queue/connections 64, operation cache 16 MiB and command working set 32 MiB. Journal/index files, backups retained during the measured workload and synchronization cost are not excluded. Preserve the exact fixture, sample counts, concurrency and comparator definitions. Linux remains package/safety evidence, not a new latency claim. No narrowing the fixture or inflating limits silently.

Per substantive fault campaign: at most 12 named scenarios, at most 120 s each, one integrated run at most 1800 s, aggregate experimental elapsed time at most 3600 s and aggregate test-process RSS at most 2 GiB. Keep an append-only start/end ledger across attempts; incomplete runs count and do not reset the budget. Builds/ordinary unit suites are accounted separately and cannot masquerade as fault experiments. Final verification has a 14100 s aggregate ceiling, with 1800 s per command unless the frozen script sets a smaller bound. Resource limits are stop conditions, not promises of a pass.

Before native fault experiments, implement and test a sleep/clock-aware independent supervisor with durable ownership/start/deadline receipts, process-tree termination and final accounting. A monotonic-only timeout is insufficient. Host sleep/clock discontinuity invalidates the campaign, and owned children must be stopped on wake; do not promise a kill while the machine is asleep. The supervisor must remain effective after the ACP turn/controller disconnects. Verify prior processes stopped before any operational retry. Preserve incomplete ledgers. No random campaign begins before deterministic counterexamples pass.

Capture/archive the dirty source baseline before shipping edits and preserve all existing proof/evidence stores. Execution is serialized in the bound isolated checkout. Product code stays uncommitted; plan bookkeeping is committed as it changes. Independent acceptance must finish original semantic/package/default-retirement obligations, apply this authority mapping, and report actual limits. No product landing, publication, push, deployment or real-store migration is authorized by plan approval.
