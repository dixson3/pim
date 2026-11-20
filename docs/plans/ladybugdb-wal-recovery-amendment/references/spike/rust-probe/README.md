# Standalone LadybugDB Rust API/build probe

Author: James Dixson. License: MIT. Measured 2026-11-17 UTC.

Both executable probes pass with `lbug = "=0.22.3"`. This directory is its own Cargo workspace, with its own lockfile and target directory. The only local dependency is `pim-core = { path = "../../../../crates/pim-core" }`; that resolves to the existing repository crate. No production changes or workspace manifest changes are needed.

## Reproduce

Run from this directory:

```sh
mkdir -p scratch
/usr/bin/time -l cargo build --locked --bins -j 4 > scratch/rebuild.log 2>&1
/usr/bin/time -l target/debug/ladybugdb-rust-probe > scratch/api.log 2>&1
/usr/bin/time -l target/debug/pim_parity > scratch/parity.log 2>&1
```

`/usr/bin/time -l` is the macOS measurement command. Each run uses unique database paths under `scratch/`, retains them for inspection, and panics or returns a nonzero exit on a failed assertion. `target/` and `scratch/` are ignored. Executables use 64 MiB buffer pools per Database and two query execution threads; builds use four Cargo jobs. No release-profile build was measured.

## Build measurements

Host: macOS arm64, 24 GiB physical memory; Rust 1.100.0 (0ef1bc386, 2026-11-09), Cargo 1.100.0 (3acc79c0c, 2026-11-05), Apple clang 21.0.0 (clang-2100.4.1.1), CMake 4.5.0. Initial build started around 03:51:58 UTC.

| Measurement | Exact observed result |
| --- | ---: |
| Initial dependency/bootstrap `cargo build -j 4` wall time | 31.88 s |
| Initial Cargo-reported time | 31.84 s |
| Initial maximum resident set size (`time -l`) | 411,877,376 bytes |
| Subsequent `cargo build --bins -j 4` wall time | 1.07 s |
| Final formatted `cargo build --locked --bins -j 4` wall time | 1.39 s |
| Final build maximum resident set size | 290,914,304 bytes |
| API executable, debug/unstripped | 22,115,240 bytes |
| PIM parity executable, debug/unstripped | 25,292,456 bytes |

The initial command started while the application was a bootstrap main, to overlap dependency work with probe authoring. Subsequent builds compiled/linked the completed probes. These are **not cold-build or full native-source compilation measurements**: registry/download and OS caches were not cleared or audited beforehand, and editor analyzers ran during authoring and may have warmed subsequent builds. `time -l` process RSS is not a sampled sum of simultaneous process-tree memory.

The default build selected a prebuilt native archive rather than compiling the full C++ engine. Build metadata confirms `static:+whole-archive=lbug` and `static=lbug_rs`; runtime reports:

```text
lbug=0.22.3
library_source=release:LadybugDB/ladybug/latest
storage_version=49
liblbug.a SHA-256=540a316e3b25797fbf1ab58ffa5dd73c2724a28659c7b1cafecc6872e417493e
```

The archive resides at `target/debug/build/lbug/8a5d7edb117c3a1b/out/lbug-prebuilt/latest/lib/liblbug.a` in this run. The crate's default native selector is mutable `latest`: the exact Rust crate pin and Cargo.lock do **not** pin the engine release. The SHA-256 records the artifact actually tested; it is not an upstream authenticity verification. A future reproducible deployment should pin and verify native artifacts separately.

Native requirements observed/source-inspected:

- A C++20-capable compiler and SDK/linker are needed for the `cxx` bridge (`-std=c++2a`). This run used Xcode's Apple clang.
- Default archive acquisition uses a shell download script and curl/network access when not cached. Source fallback uses CMake and potentially Ninja; fallback build duration and prerequisites were not exercised.
- OpenSSL development libraries must be discoverable (build script uses pkg-config or platform fallback locations).
- `otool -L` confirms no dynamic `liblbug`, but does list `/usr/lib/libc++.1.dylib`, `/usr/lib/libSystem.B.dylib`, `/opt/homebrew/opt/openssl@4/lib/libssl.4.dylib`, and `/opt/homebrew/opt/openssl@4/lib/libcrypto.4.dylib`. Static engine linkage does not make this a fully static or independently portable executable.
- `LBUG_SHARED`, `LBUG_LIBRARY_DIR`, `LBUG_INCLUDE_DIR`, `LBUG_BUILD_FROM_SOURCE`, `LBUG_RUST_BUILD_FROM_SOURCE`, and `LBUG_PREBUILT_CACHE_DIR` were unset. No Cargo target-directory override was set; metadata verified this directory's target and workspace roots.

## API/transaction checks

`src/main.rs` exercises actual `Database::in_memory(config)`, `Database::new(path, config)`, `Connection::new(&db)`, `prepare`, `execute` with typed `Value` parameters, and query-result iteration. Transactions use Cypher `BEGIN TRANSACTION`, `COMMIT`, and `ROLLBACK` through `query`.

For an in-memory database and each of two simultaneously open disk databases:

1. Create Event, Entity, and Link tables.
2. Within one transaction, insert a journal Event with STRING payload, two graph nodes, and one relationship. The writer sees `(1, 2, 1)` event/node/edge counts; a second Connection sees `(0, 0, 0)` until commit, then `(1, 2, 1)`.
3. Insert another event/node/edge batch, verify writer-local counts and observer invisibility, then explicitly roll back. Both connections return `(1, 2, 1)`.
4. Insert a third batch, then deliberately violate the Event primary key. The query fails and the engine automatically aborts the transaction; explicit `ROLLBACK` then reports `No active transaction for ROLLBACK`. Both connections still return `(1, 2, 1)`.
5. Write an extra Event to disk database A; B remains unchanged. Drop and reopen both Database objects and verify their separate expected counts.

Final verified API run: exit 0, internal elapsed **0.386903 s**, process wall **0.82 s**, maximum resident set **57,049,088 bytes**. Timing is a smoke-run measurement, not a benchmark.

## Real pim-core journal roundtrip

`src/bin/pim_parity.rs` creates a real `Store<MemoryJournal>` via current `Store::apply` and `Mutation` APIs. Across two namespaces it produces 28 original Iotas covering create, property update, label add/remove, edge add/remove, tombstone, comment, close, and reopen. Initial text includes quotes, a newline, and Unicode; the create actor is James Dixson.

Original journal Iotas are serialized to JSON without modification, stored using prepared parameters in Ladybug Event nodes keyed by stable sequential INT64 event index, and retrieved ordered by that index. Assertions check index continuity, exact serialized payload strings, and complete deserialized Iota equality. The code calls `MemoryJournal::append` with each Iota's original namespace, then `Store::open` to replay; it never calls `Store::apply` on restored events and never re-stamps them.

The assertion compares the **full Projection** using its derived equality. Source inspection confirmed this includes private per-node merge metadata (create/field/status stamps, label/edge liveness bookkeeping, etc.) and the incoming-edge index, not just visible nodes. Namespace lists and Lamport clock maxima also match. The same check passes for an in-memory database and a disk database reopened after clean close.

Final verified parity run: exit 0, internal elapsed **0.183171 s**, process wall **0.65 s**, maximum resident set **25,100,288 bytes**.

This proves lossless Ladybug storage and transport of these real PIM journal events followed by PIM's own replay. **It does not prove Ladybug-native materializer equivalence.** It uses the default PIM merge policy and a single generating replica; it is not an exhaustive operation or conflict-resolution suite.

## Evidence and bounds

Local evidence: `scratch/environment.txt`, `scratch/build.log`, `scratch/final-build.log`, `scratch/verified-build.log`, `scratch/api-verified.log`, `scratch/parity-verified.log`, `scratch/native-measurements.txt`, `scratch/linkage.txt`. These logs and database files are intentionally untracked. Cargo formatting and the final locked build succeeded. Active LSP diagnostics were inconclusive because no primary server answered; executable build and assertion results provide the verification.

Shared-connection checks interleave calls on one thread. They do not establish simultaneous writer behavior, threaded safety, multi-process access, same-path multiple Database support, crash/power-loss durability, fsync guarantees, sustained throughput, or extension support. Clean close/reopen is the only persistence check here. Full concurrency/durability experiments belong to the separate Python work. No overview/architecture changes were made because this assignment explicitly limits writes to this standalone research directory. No git commits were created.
