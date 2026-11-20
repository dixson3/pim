# LadybugDB backend and ownership spikes

Author: James Dixson (dixson3). Measured 2026-11-17 UTC on macOS arm64.
Tracking: `pim-mqb`; related investigation [PIM #49](https://github.com/dixson3/pim/issues/49).
Status: executable feasibility spikes complete; no backend adoption or ADR amendment.

## Recommendation

Use **one owner per canonical store**, with multiple client connections through that owner. Independent stores can have independent owners concurrently. Route current-state reads through the owner as well as writes. A process embedding one store exclusively can own the same database directly; parallel CLI/binding processes should connect to its owner instead of opening their own handles.

Both candidate persistence designs passed the bounded experiments:

- **A:** append-only EDN transaction records are authoritative; LadybugDB is a disposable in-memory or disk projection.
- **B:** explicit journal records and graph updates commit in one LadybugDB transaction; the journal remains logically authoritative.

Given the operator's parallel-client requirement and acceptance of independent instances, **B is the simpler candidate for the next PIM integration slice**. It avoids the committed-journal/unavailable-projection interval and custom append recovery. Choose A instead if an independently readable EDN history is a primary product requirement. A remains viable; the tests demonstrate catch-up after durable append and before graph commit. Both need ownership management for a shared persistent graph.

Do not remove SQLite yet. The work establishes storage/ownership feasibility, not a replacement materializer or complete application behavior. In particular, the real-PIM test uses PIM's existing Rust fold after Ladybug event storage.

## Reproduce

From the repository root:

```sh
uv run docs/research/003-ladybugdb-backends/probe.py run
uv run docs/research/003-ladybugdb-backends/owner_boundary.py
uv run docs/research/003-ladybugdb-backends/discovery.py
```

Each Python script pins `ladybug==0.22.3` and `edn-format==0.7.5` through PEP 723 metadata. Tests create isolated temporary stores and stop their owners before normal cleanup. They never open a real PIM or beads store. Test transport is loopback HTTP with an ephemeral port, not a production access-control design. Each database gets a 64 MiB buffer pool and two engine threads.

The [standalone Rust probe](rust-probe/README.md) includes its own manifest, Cargo.lock, reproduction commands, native build details and source. Its two executables were independently rerun after source review. [Python receipts](receipts/python.json), [owner boundary receipts](receipts/owner-boundary.json), [discovery receipts](receipts/discovery.json), [Rust API output](receipts/rust-api.txt) and [real PIM replay output](receipts/rust-parity.txt) retain results. The Python suite's 31 entries include observations and error strings; they are not 31 independent boolean tests.

## Results

| Experiment | A: EDN authority | B: Ladybug authority |
| --- | --- | --- |
| Eight client processes, ten counter mutations each | 80 increments, no lost updates | 80 increments, no lost updates |
| Interleaved graph-plus-projected-commit snapshots | 80 consistent sampled reads | 80 consistent sampled reads |
| Twelve concurrent claim requests | One winner | One winner |
| Same request ID retried; ID reused with different content | Deduplicated; conflict refused | Deduplicated; conflict refused |
| Invalid batch with valid create followed by missing endpoint | Entire observed state unchanged | Entire observed state unchanged |
| Restart after normal owner termination | Same state | Same state |
| Death after authoritative commit but before acknowledgement | Journal replay restored graph; retry deduplicated | Committed state reopened; retry deduplicated |
| Death with uncommitted database mutations | Not this option's tested authority boundary | Full prior snapshot retained |
| Incomplete EDN append | Startup refused; explicit evidence-preserving tail recovery restored prior state | Not applicable |
| Earlier EDN record altered | Refused without changing source bytes | Not applicable |
| Rebuild from EDN into fresh persistent and in-memory graphs | Both equal original snapshot | Not applicable |
| Second owner through symlink alias | Refused by lifetime ownership lock | Refused by lifetime ownership lock |
| Second independent read-write database object | Refused by native file lock | Refused by native file lock |
| Independent read-only object while owner active | Opened, but remained stale after a later commit | Opened, but remained stale after a later commit |

Two independent owner processes, one running each option, simultaneously served four client processes each. Each store received only its own 20 increments. Killing one owner did not prevent the other from committing another mutation. This tests two scratch store roots, not actual Git worktree discovery or many-repository capacity.

Eight simultaneous startup contenders for one store yielded one owner. A separate discovery experiment launched eight short-lived processes using canonical and symlink paths: all discovered the same endpoint and owner generation. A different store got a different owner. Live wrong-store metadata and same-store wrong-generation metadata were refused. A dead owner with a stale descriptor was restarted, retaining store identity and committed state.

For A, a reader can see the previous coherent projection while an EDN append is committed but not yet projected. The sampled read assertion compares graph state with **projected Commit records in the same Ladybug transaction**, not with the live EDN file. Completed writes update the projection before returning success. The death/retry test verifies the separate authoritative boundary.

These are process-death and statement-error tests. They do not establish power-loss, filesystem failure or disk-full durability.

## Stale-reader finding

The current [concurrency documentation](https://docs.ladybugdb.com/concurrency/) specifies one READ_WRITE Database object or multiple READ_ONLY objects. The measured Python 0.22.3 package rejected a second writer, but allowed a separate read-only process to open the owned database. Opening successfully did not provide a current view:

```text
independent reader before owner write: 0
owner after committed write:           1
same independent reader afterward:     0
```

This happened under both persistence options. It does not demonstrate corruption or all possible read-only behavior. It is sufficient to reject independent open handles as the default route for reads requiring current state. Multiple connections through the owner did observe committed changes in the Rust API test and served consistent sampled snapshots in the Python tests.

## PIM semantics and query evidence

The Rust probe generated **28 real Iotas across two namespaces**, covering create, property updates, labels, edge addition/removal, tombstone, comment, close and reopen. Original serialized bytes and deserialized Iotas survived in-memory Ladybug storage and persistent storage reopened after close. Feeding those events unchanged into `MemoryJournal` and `Store::open` reproduced the complete Rust `Projection`, including private merge metadata and incoming-edge indexes. Clocks and namespace sets matched. No events were re-stamped.

This establishes lossless event transport plus existing PIM replay. It does not establish a Ladybug-native fold, concurrent-replica convergence, all AppSpec rules, document closure, process execution, or readiness semantics.

The Python graph workload created a 1,000-node/999-edge chain. A five-hop Cypher query returned the five expected destinations. Native transaction tests verified journal-plus-node/edge visibility before/after commit, explicit rollback, and automatic rollback on a duplicate primary key. A subsequent explicit ROLLBACK reports no active transaction after that statement error.

The chain is a query/API smoke test, not evidence that Cypher simplifies or accelerates full PIM readiness, cycle reporting, provenance or process queries. Those need application-specific equivalence tests in the integration slice.

## Timings and packaging

Final Python run, eight active client processes per store, 80 small writes per option:

| Measurement | A | B |
| --- | ---: | ---: |
| Client-observed write p50 | 38.2 ms | 31.3 ms |
| Client-observed write p95 | 48.0 ms | 35.5 ms |
| Owner restart plus snapshot request | 166.5 ms | 141.9 ms |
| Fresh EDN-to-persistent-graph rebuild plus snapshot | 516.5 ms | Not measured |

The chain batch took 78.1 ms and the five-hop query 4.6 ms. These are single-run feasibility timings including Python/HTTP overhead where applicable, with no SQLite or Rust-projection performance baseline, confidence intervals, sustained throughput or capacity claim. Other development activity ran on the machine. They do not decide backend performance.

Rust dependency/bootstrap build: 31.88 seconds with four Cargo jobs. Final agent incremental locked build: 1.39 seconds. API and PIM parity debug binaries were approximately 22.1 MB and 25.3 MB. This used a prebuilt static engine archive, not a full cold C++ source build. Native linkage still requires libc++ and Homebrew OpenSSL 4 on this machine. Node/Python cdylib packaging was not built.

**Exact crate version does not pin the native engine in the tested default path.** `lbug = "=0.22.3"` reported `library_source=release:LadybugDB/ladybug/latest`, storage version 49. The tested archive SHA-256 is recorded in [native evidence](receipts/rust-native.txt). Before adoption, pin and verify the native artifact separately and compare actual native versions across language bindings. The Python package and Rust crate version numbers alone do not prove identical engine builds.

## Owner strategy for PIM

The spike supports this proposed operational contract:

1. Resolve the explicit store locator to a canonical physical location. Worktrees share history only when configured/discovered to use that same store. Different stores receive independent owners; do not key ownership solely on current working directory, branch, repo basename or one global port.
2. Serialize start/connect decisions with a per-store startup lock. The owner holds a separate lifetime lock while its database is open. Never unlink active lock files.
3. Publish endpoint metadata atomically. Verify the endpoint against expected canonical store location, persistent physical store ID and owner generation. A PID or listening port alone does not establish identity. These identifiers are not authentication.
4. Give each request a connection from the same Database object. Serialize admission plus writes per store; allow read-only transactions through that object. Bound request queues, connections, buffer pools and engine threads. Serialization within one store must not block another store.
5. Deduplicate write requests and distinguish rejected, committed and unknown outcomes. Replay/catch-up happens before serving after restart. Dead owners may be restarted; live identity mismatches are refused.
6. Use a private local transport with appropriate permissions for deployment. Add a maintenance gate covering replacement, restore and backup, plus timeout/cancellation/idle-exit policy. A copied database's physical store identity needs an explicit policy separate from PIM journal/replica identity.

The tests implement a minimal form of items 1–5, not a production daemon. No service was installed. Embedded exclusive ownership remains useful for tests and single-process applications. A globally shared owner hosting many databases is possible but unnecessary to meet the stated requirement and was not tested.

## Beads/Dolt evidence

Read-only research used upstream revision [8cdfa796a8f5](https://github.com/gastownhall/beads/commit/8cdfa796a8f571266f2687f8b80365cbe26a943d), dated 2026-11-13; installed `bd` is 1.3.4. No beads server configuration or real data was changed by these probes.

Beads documents embedded operation, per-project servers and an optional shared server with separate project databases. Worktrees normally share the repository's beads workspace. Its implementation has endpoint discovery and ownership checks, connection pools and maintenance gates. The relevant lesson is to separate logical store discovery, physical ownership and client connections; neither a branch name nor a reachable endpoint proves the right store.

Sources: [Dolt architecture](https://github.com/gastownhall/beads/blob/8cdfa796a8f571266f2687f8b80365cbe26a943d/docs/architecture/dolt.md), [server implementation](https://github.com/gastownhall/beads/blob/8cdfa796a8f571266f2687f8b80365cbe26a943d/internal/doltserver/doltserver.go), [worktrees](https://github.com/gastownhall/beads/blob/8cdfa796a8f571266f2687f8b80365cbe26a943d/docs/reference/worktrees.md), [workspace maintenance gates](https://github.com/gastownhall/beads/blob/8cdfa796a8f571266f2687f8b80365cbe26a943d/internal/workspacegate/gate.go). These are source findings, not a comparative Dolt benchmark or reconstruction of every historical server/serverless transition.

## Remaining adoption evidence

Required before replacing production paths: Ladybug-native projection equivalence including merge metadata; real AppSpec/readiness/process/provenance queries; identity/edge/property schema mapping; out-of-order and multi-replica histories; unknown format refusal and backup/restore; checkpoint-interruption and storage-failure schedules; bounded-memory streaming EDN if A is selected; actual CLI/Node/Python integration and packaging; native artifact pinning; production discovery/access control/lifecycle; and representative scale/performance baselines.

Validation: all three Python suites and both Rust executables pass. Ruff passes, and Pyright run with the probes' uv-managed dependencies reports zero errors/warnings. Independent review narrowed the atomic-read claim and identified cleanup/evidence-preservation weaknesses; cleanup ordering, PID identity checking, tail-byte equality and same-store generation checks were strengthened and suites rerun.

Overview disposition: no change to `docs/overview/`. These are research-only candidates, not an implementation milestone in the product or an accepted architectural change. ADRs 0001/0005/0006 remain unchanged.
