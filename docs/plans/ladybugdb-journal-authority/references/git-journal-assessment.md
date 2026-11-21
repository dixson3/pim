**Recommendation: use a new Git command-journal format with one authoritative ref, published durably before Ladybug materialization. The existing Git journal is reusable as transport and encoding infrastructure, but cannot serve unchanged as command authority.** Git is viable only with an explicit, qualified durability adapter; the current implementation does not establish power-loss durability.

This was read-only research: no edits, builds, probes, or additional agents.

**What exists**

The specified checkout uses **`gix 0.89`, not `git2/libgit2`** ([Cargo.toml:35](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/Cargo.toml:35)). `GitJournal` writes one commit per namespace append; each tree contains only that append’s metadata and event chunk, with history retained through parents ([lib.rs:1](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-git/src/lib.rs:1)).

`Journal::append_batch` defaults to sequential namespace appends and explicitly permits partial success. It carries no request receipt, result, expected head, or complete clock state ([journal.rs:29](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-core/src/journal.rs:29)). `Store::commit` nevertheless restores memory on any append error, which cannot undo previously published namespace refs ([store.rs:512](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-core/src/store.rs:512)).

Ladybug already has useful command semantics: original events, namespace clocks, commit records, and optional receipts currently persist together in a native transaction ([store.rs:996](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-ladybug/src/store.rs:996)); exact request retries return the stored outcome ([store.rs:1458](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-ladybug/src/store.rs:1458)). Move authority for these into Git.

**Concrete format and commit protocol**

Use a dedicated repository and one direct ref, for example `refs/pim/authority`. Each successful command creates one single-parent commit whose tree contains:

- A versioned envelope: store UUID, command ID, sequence, expected parent, command/import kind, replica identity, and required replay/schema versions.
- Exact original iotas in original issue order, with explicit namespace membership and ordinal. Preserve stamps, timestamps, generated IDs and provenance; never reconstruct events from final graph rows.
- Resulting global and namespace clock/high-water state, including advances not recoverable solely from event maxima.
- Request ID, canonical request digest and digest version, plus serialized outcome containing stable generated IDs and result identity.

The commit OID identifies the committed envelope externally; do not embed its own OID inside it. Receipt indexes can be rebuilt from history or maintained as copy-on-write Git trees under the same root. They must not require a second authoritative ref.

Introduce `CommandJournal::commit(expected_head, envelope)` returning explicit **Committed / Rejected / OutcomeUnknown**, plus head, command replay and request-status APIs. Keep `Journal` as the event-transport interface.

Acquire a repository-wide cross-process writer lock **before** reading the authoritative head, checking receipts, catching Ladybug up, validating and assigning stamps. Hold it through durable publication. Use a Git ref lock and strict CAS as additional protection: `MustNotExist` for initialization, otherwise `MustExistAndMatch(parent)`. Reject symbolic authority refs.

Existing `commit_as` is insufficiently strict for this purpose: non-HEAD refs use `ExistingMustMatch`, allowing recreation after deletion ([gix object.rs:380](/Users/james/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gix-0.89.0/src/repository/object.rs:380)). Separate commit-object creation from ref publication.

Publication order must be:

1. Write and durably synchronize all newly required blobs, trees and commit objects, including newly created directory entries.
2. Write and synchronize the ref lockfile.
3. Atomically replace the authoritative ref; synchronize its containing directory and any newly created ancestors.
4. Only then acknowledge durable commitment.
5. Apply events and advance Ladybug’s applied-head marker together in one native transaction.

A materialization failure leaves a committed command awaiting replay. It must never become “command rejected.” Queries either catch up to an explicitly captured journal head or report lag.

**Durability qualification and uncertain outcomes**

Installed libgit2 1.9.7 headers expose `GIT_OPT_ENABLE_FSYNC_GITDIR`; synchronized writes are **disabled by default** ([common.h:458](/opt/homebrew/Cellar/libgit2/1.9.7_2/include/git2/common.h:458)). I found installed headers/binaries but no libgit2 implementation source in the searched Cargo, workspace and cache locations. Therefore directory synchronization, ordering, platform flush semantics and error coverage remain unverified. Enabling that option is not sufficient evidence of the required guarantee.

Libgit2’s transaction API also explicitly updates refs **one by one**, stopping on failure ([transaction.h:98](/opt/homebrew/Cellar/libgit2/1.9.7_2/include/git2/transaction.h:98)); it does not solve multi-ref atomicity.

The installed gix lock path calls tempfile persistence for atomic replacement without an explicit durability barrier in that function ([commit.rs:60](/Users/james/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gix-lock-26.0.1/src/commit.rs:60)). Its atomicity claim must not be promoted into a durability claim.

Define backend capabilities separately for process-crash recovery and power-loss durability. Qualification must cover filesystem directory persistence, device flush behavior—including macOS full-flush requirements where applicable—and synchronization failures. Unsupported hosts must fail durable-mode admission or explicitly offer a weaker contract. Implement these barriers around Git objects and refs; this requires neither SQLite nor a separate append-log.

Before ref publication, written objects are merely dangling preparation artifacts. **Reachability from the authoritative ref is the commitment rule**, never object existence or reflog presence.

After a possible ref replacement, any failure is OutcomeUnknown until resolved under the writer lock. Search the authoritative chain for the request/command, including when later commits have advanced the head. If present, complete durability barriers before confirming; if unavailable or unverifiable, remain unknown and block dependent writes. After restart, validate the reachable chain, rebuild receipts/clocks, and reconcile Ladybug. Never auto-promote dangling commits. Missing reachable objects are corruption, not permission to roll back silently.

Every retryable accepted command, including a no-op, needs a receipt-bearing commit with unchanged clocks when appropriate. Require request IDs—or expose a stable command token before submission—for meaningful lost-acknowledgement recovery.

**Implementation map**

- **Reuse:** canonical CBOR, chunk framing and hashing ([lib.rs:471](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-git/src/lib.rs:471)); Git object/tree helpers; original-event folding, overlays/savepoints, request-digest checks and outcome serialization.
- **Replace:** per-namespace publication, default batch behavior, native-authoritative `persist`, native receipt/clock reads, and generic “commit error means rollback” handling.
- **Adapt:** replay to validated global command order; enforce chunk hashes, event identities, namespace agreement, sequence/parent continuity and clock consistency. Current chunk reading checks decoded count ([lib.rs:293](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-git/src/lib.rs:293)).
- **Exclude from authority:** existing sync rebases local chunks and deduplicates by chunk ID ([sync.rs:205](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-git/src/sync.rs:205)). Authority replication must preserve command history; divergent histories require explicit import, not rebase.
- **Retention/export:** retain the entire parent chain and receipts initially. Coordinate GC/repacking with writers; prohibit concurrent pruning of prepared objects. Snapshots accelerate replay but cannot justify deleting exact history. Export a captured authoritative head and complete reachable closure. Existing Ladybug export includes events/clocks but omits receipts and command boundaries ([store.rs:869](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-ladybug/src/store.rs:869)). Preserve its duplicate/conflicting-event import rules, while journaling imports atomically with explicit provenance.

**Proposed fault tests**

1. Kill/power-cut at every object, directory-sync, ref-write, rename and acknowledgement boundary: recovery yields complete old or new authority; acknowledged commands always survive.
2. Race writers, ref deletion and same/different-digest retries: one serial history, no stamp reuse or duplicated result identity.
3. Lose acknowledgement, then advance the head: retry returns the original receipt and IDs.
4. Fail Ladybug before/during/after application: restart replays once logically, with applied-head atomicity.
5. Exercise receipt-only no-ops, multi-namespace commands, clock-only advancement and conflicting imports.
6. Run coordinated GC, backup/restore and corruption cases; dangling objects never count as committed.

**Disqualifying gaps:** inability to enforce ordered object/ref/directory durability, qualify host flush behavior, serialize writers and maintenance, or distinguish uncertain publication from rejection. Until those are resolved and fault-tested, this Git path must not advertise authoritative power-loss-safe commits.
