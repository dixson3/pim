**No: the existing persisted bytes cannot, in general, distinguish an incomplete unacknowledged final transaction from an acknowledged transaction whose WAL was subsequently truncated or damaged.** They can identify a successfully decoded commit boundary. They cannot establish that this boundary includes every acknowledged transaction.

This was a read-only investigation: no edits, builds, native probes, recovery opens, or copies.

For source references below:

- **P** = [investigated repository](/Users/james/workspace/dixson3/pim-ladybugdb-option-b).
- **N** = [bundled lbug-src/src](/Users/james/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/lbug-0.22.3/lbug-src/src).

The native lock pins v0.22.3, commit `6a3e04a8f28474a258f68fe5030dfd88df26eff6`, storage version 49, and release static-library hashes (**P**, `crates/pim-ladybug/native/ladybug-native.lock.json:5–20`). The inspected source is the crate’s bundled source; I did not independently establish binary/source equivalence.

**What the implementation establishes**

1. **Framing and checksums identify readable records, not acknowledgement history.**  
   Records contain a length, serialized type/payload, and owner-catalog trailer (**N**, `storage/wal/wal_record.cpp:21–42`). `LocalWAL` wraps individual records in checksum-object boundaries (`local_wal.cpp:140–145`); `ChecksumWriter` appends a checksum after the object (`checksum_writer.cpp:52–57`). `ChecksumReader` checks that checksum, but also converts read failures inside an object into the same corruption exception (`checksum_reader.cpp:31–61`). Consequently, the exception itself does not distinguish interrupted writing from subsequent damage.

2. **COMMIT is a record, not a persisted acknowledgement witness.**  
   `CommitRecord` serializes only the base WAL record; its deserializer constructs an empty commit record (**N**, `storage/wal/records/commit_record.cpp:14–20`). The WAL’s `appendedCommitSequence` and `durableCommitSequence` are in-memory members initialized to zero (`include/storage/wal/wal.h:90–91`). They are not durable high-water marks in these records.

3. **Normal success waits for durability operations.**  
   `Transaction::writeCommitToWAL` appends COMMIT before flushing the local WAL (`transaction/transaction.cpp:76–84`). `WAL::logCommittedWAL` flushes that WAL and waits for durability (`storage/wal/wal.cpp:41–53`). The wait flushes buffered bytes, syncs the file, initially syncs its parent directory, and only then advances the in-memory durable sequence (`wal.cpp:273–310`). Publication follows that wait (`transaction/transaction_manager.cpp:129–137`).  
   This supports a durability-before-success ordering, subject to the filesystem/device contract. It does not persist whether a caller actually received success. A post-commit checkpoint can also fail after durability (`transaction_manager.cpp:174–187`).

4. **Multi-write interruption is supported by the source.**  
   `InMemFileWriter::flush` writes its pages separately (**N**, `common/serializer/in_mem_file_writer.cpp:67–71`); `BufferedFileWriter` flushes buffers through `writeFile` (`buffered_file.cpp:25–43,52–58`), whose local implementation uses `pwrite` (`common/file_system/local_file_system.cpp:543`). This supports the reported interruption mechanism. It does **not** establish that replacing it with one large `pwrite` would provide crash-atomic transaction writes.

5. **Non-strict replay accepts a prefix without proving why the remainder failed.**  
   [`dryReplay`](/Users/james/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/lbug-0.22.3/lbug-src/src/storage/wal/wal_replayer.cpp:929) advances its accepted offset after decoded COMMIT records and also tracks CHECKPOINT boundaries. Its catch-all handler rethrows only when strict replay is enabled (`929–984`). The comment that corruption “should only happen” in the last transaction is an assumption, not validation. Active replay subsequently truncates to its selected replay boundary (`712–809`). Non-strict replay therefore cannot be treated as a narrowly scoped “discard only proven unacknowledged bytes” API.

**Current PIM recovery and verification**

PIM enables strict replay and checksums (**P**, `crates/pim-ladybug/src/store.rs:335–336`). Current D9 recovery triggers on `.wal.checkpoint` or `.shadow`, not an ordinary malformed active WAL (`recovery.rs:84–85,126–132,457–467`). It copies the database and recovery artifacts, validates the copy, and publishes through an intent protocol (`recovery.rs:381–430,457–492`). Validation still uses strict configuration; journal-fold verification is conditional on receiving a policy (`store.rs:402–439`).

[`verify()`](/Users/james/workspace/dixson3/pim-ladybugdb-option-b/crates/pim-ladybug/src/store.rs:934) reads surviving events and graph records, folds those events, and compares the results (`934–943`). **It checks internal consistency, not historical completeness.** Losing a whole transaction’s events and corresponding graph changes can leave a perfectly consistent earlier state.

PIM’s events, graph updates, commit row, and optional request receipt are written in the same native transaction (`store.rs:1012–1063`). That preserves atomic application semantics, but those records can disappear together. Neither a surviving contiguous sequence nor surviving request receipts prove that a later acknowledged suffix never existed.

**What is provable under each failure model**

- **Process kill only:** Assume previously successful synchronization remains intact, no external mutation or storage corruption, correct append ordering, and intact checkpoint recovery. Under those assumptions, an interrupted append cannot have returned successful commit acknowledgement before its durability wait completed. Recovering through the valid preceding boundary can preserve all acknowledged commits; a complete transaction beyond the last caller acknowledgement may also survive. This is a conclusion from the failure model and ordering, not a classification encoded in the damaged bytes.
- **Corruption, external truncation, or storage durability failure:** The same database/WAL bytes can result from an unacknowledged interrupted append or from truncating a previously acknowledged append to that position. No examination of those identical bytes can distinguish the histories.
- **Power loss:** Guarantees depend on actual synchronization and hardware behavior. The source attempts macOS `F_FULLFSYNC`, with supported-error fallback to `fdatasync`/`fsync` (**N**, `common/file_system/local_file_system.cpp:570–595`). Source inspection and SIGKILL results do not prove power-loss behavior. Even strict replay cannot detect an acknowledged suffix removed exactly at an otherwise valid transaction boundary.

**Smallest safe choices with the existing pin**

1. **Retain strict refusal for ambiguous malformed WAL.** Preserve originals for diagnosis. This keeps conservative admission but cannot guarantee arbitrary-kill availability, nor detect clean-boundary rollback.
2. **Authorize recovery under an explicit process-kill-only contract.** Extend isolated-copy recovery, retain checksums, validate metadata and graph/journal consistency, and publish only under documented assumptions. Merely setting non-strict replay and calling `verify()` is insufficient to claim acknowledged-history preservation under corruption. The broad replay exception handler and checkpoint interactions need explicit admission restrictions.
3. **Require independent completeness evidence before automatic recovery under a broader model.** Existing bytes lack that evidence. A durable witness or changed engine/storage protocol would be needed.

A witness should identify the store, commit generation/sequence and committed history digest; it must be durable **before** success can be returned. Writing it after sending success leaves an acknowledgement-without-witness window. Writing it before sending success necessarily permits witnesses for commits whose responses were never received—an acceptable conservative ambiguity.

A witness stored inside the same vulnerable transaction does not solve suffix loss. An external witness can remain validation metadata rather than a second event journal: the native transaction still determines atomic membership, and a witness mismatch causes refusal. However, its ordering, missing/torn/stale states, checkpoint lifecycle, and durability become part of the recovery protocol. It detects missing history; it cannot reconstruct it. If the architecture forbids additional authoritative durability metadata, stronger guarantees require an engine-level protocol change or a narrower fault model. Engine changes likewise cannot infer actual client receipt, or recover arbitrary destruction without redundancy.

**Preserved evidence**

All three full refused stores still exist under:

[Scratchpad `keep-rc`](/private/tmp/claude-501/-Users-james-workspace-dixson3-pim-ladybugdb-option-b/cc53e946-a181-45a6-ab9c-11ef9a510a70/scratchpad/keep-rc)

| Store directory | `graph.lbug` bytes | WAL bytes | Total bytes |
|---|---:|---:|---:|
| `refused-91357-r3` | 6,565,888 | 597,315 | 7,163,579 |
| `refused-91451-r1` | 1,802,240 | 185,156 | 1,987,771 |
| `refused-91508-r3` | 6,848,512 | 722,266 | 7,571,154 |

Each contains `graph.lbug`, WAL, `ACKED`, and `pim-store.json`. Read-only comparisons confirmed every database SHA-256 matches its retained artifact hash, and WAL/ACKED/metadata match byte-for-byte. **Full preservation is currently possible; nothing was copied.** The scratchpad path is recorded in `artifacts/experiments/runrc.sh:5`.

The report’s §3.2 labels the **3/17 repetitions “idle”**, while §3.5 discusses the suite’s internal parallelism. That differs from the supplied controller characterization “loaded.” Keep these distinct from the explicitly loaded probe using ten `yes` processes. The associated `result.json` also presents the timing explanation more strongly than the report’s explicitly unproven hypothesis.

**Decisive feasibility tests for the amendment**

- Preserve these matched full fixtures before temporary cleanup.
- Demonstrate indistinguishability: interrupt an unacknowledged append and truncate a fully acknowledged append to identical bytes; test clean-COMMIT-boundary truncation too.
- Compare recovery against an independently durable acknowledgement ledger, not only `verify()`.
- Test malformed final records, earlier-record corruption with later commits, damaged headers, and frozen-WAL/shadow/checkpoint combinations. Establish exactly what the non-strict path discards.
- For a witness design, inject failure around native commit, witness write/sync/rename, response, checkpoint and recovery publication; require mismatch to refuse safely.
- Validate power-loss claims separately with storage fault injection, and confirm behavior against the pinned release binary.

No such tests were run during this investigation.
