# Read-only code investigation

Paths use logical repo and predecessor_bundle bindings; source hashes are recorded separately. Findings are planning evidence, not executed repair proof.

The evidence supports **three separate repair tracks: recovery after checkpoint failure, query/write amplification, and resource policy**. Increasing the pool alone would leave major performance problems unresolved.

All source references below are in `{repo}`. This investigation was read-only; no builds, benchmarks, edits, or further agents were run.

**Measured evidence and its limits**

The blocked attempt’s REPORT.md (`{predecessor_bundle}/execution/attempts/product@defaults-retirement%231/artifacts/REPORT.md:124`) records:

- Default 64 MiB: failure at the first 500-mutation label command after roughly 22 minutes. Edge batches grew from approximately 2.7 to 16 seconds; late samples were dominated by automatic checkpoints.
- 64 MiB with a 1 GiB checkpoint threshold: edge batches stayed approximately linear at 2.6 seconds, but labels still exhausted the pool **inside the transaction**.
- 512 MiB: history completed in 862 seconds versus 3.1 seconds for the SQLite/reference baseline; readiness took 74 seconds in-process and 91 seconds through the owner, versus 10.6 milliseconds. Event and graph parity held.
- The 512 MiB characterization shared the machine with the official run. These are useful failure and magnitude observations, not clean isolated comparative timings.

“History” here means **building the deterministic command history**, not reading a history listing. Also, the extremely fast baseline graph reads reflect the reference architecture’s materialized Rust projection; they should not be described as SQLite SQL point-query latency.

**1. Checkpoint failure exposes a concrete recovery dead end**

`bench-ladybug-default/generate-a.time` records the native error explicitly:

> Transaction committed successfully, but the post-commit checkpoint failed. The committed data is durable and will be recovered on restart … buffer pool is full …

`store.rs::write_txn` (`{repo}/crates/pim-ladybug/src/store.rs:343`) converts every native `COMMIT` error into `CommitOutcomeUnknown`. That conservative classification is reasonable when the commit outcome cannot be established.

However, `LadybugStore::open_with_policy` (`{repo}/crates/pim-ladybug/src/store.rs:451`) first opens the database **read-only** to validate its internal metadata against the envelope, before opening writable. The subsequent benchmark logs show read-only opening refused because checkpoint recovery is pending. Owner startup and measurement/import paths consequently fail before writable recovery can occur.

This is a directly evidenced interaction between safety admission and native recovery, not merely a slow-query hypothesis. Receipt-based retry cannot resolve a request if the store cannot reopen. The failing benchmark command also had `request None`, so it had no request receipt.

**Repair choice:** design an explicit recovery-aware admission path that retains identity/format checks and never opens a mismatched store writable. Options include supported native nonmutating inspection of recovery-pending stores or recovery/validation on a protected copy under exclusive ownership. Do not simply bypass metadata validation or infer durability by matching an error string.

**2. Point reads reconstruct much more than callers need**

`Repo::records/record` (`{repo}/crates/pim-ladybug/src/repo.rs:378`) reconstructs each complete `NodeRecord` using seven queries: scalar node state, properties, labels, edges, references, comments, and gates. Hidden merge stamps and tombstones are included.

`Session::node` (`{repo}/crates/pim-ladybug/src/store.rs:1487`) calls `merge_record`, so even a status/title lookup pays this reconstruction cost.

`Repo::run` (`{repo}/crates/pim-ladybug/src/repo.rs:123`) caches prepared statements inside `Repo`, but `Session::native` constructs a fresh repository for each read operation, and `stage` constructs one per mutation. Thus the cache is **repository-lifetime**, despite the comment saying “once per connection.” It persists across commit statements but not ordinary repeated point reads. Each native read also opens and commits a read-only transaction.

A further hypothesis is that `WHERE n.id IN $ids`, even for one ID, produces a less selective plan than primary-key equality. The source establishes the query shape, **not its actual native execution plan**.

**Repair choices:** connection/session-owned statement caching; an equality point-read path; visible-state reads distinct from full merge-state reconstruction; bounded bulk record reads. Preserve full hidden state for admission/reduction, exports, verification, and rebuild.

**3. Readiness multiplies those costs; the app adds more work**

`pim-core::readiness_with` and `Eval` (`{repo}/crates/pim-core/src/appspec/readiness.rs:148`) first load namespace nodes, then traverse outgoing/incoming edges and call `node()` repeatedly to test dependency satisfaction. Blockers are memoized; satisfaction/node reads are not. Already-loaded nodes and outgoing edges are not reused as the evaluation’s graph view.

Through `pim-owner::Handler::data` (`{repo}/crates/pim-owner/src/owner.rs:1132`), these graph primitives become separate RPCs. The owner has per-client sessions and connections; a remote session serializes its own client calls. Owner transport adds cost, but the measured 74-second in-process result rules it out as the primary cause.

`pim-app::readiness::report` (`{repo}/crates/pim-app/src/builtins/readiness.rs:87`) additionally constructs `NodeIds`, which loads **all nodes across namespaces**, then calls `node()` for each displayed title. The benchmark invokes core `readiness`, so these app costs are **additional unmeasured amplification**, not an explanation for the recorded 74 seconds.

**Repair choices:** a bounded, operation-scoped graph view or bulk native read plan that reuses nodes/adjacency; an owner-side readiness operation; ID-only prefix indexing and title reuse. A query-wide snapshot needs explicit design: current primitive reads each have their own snapshot, so a long read-only readiness evaluation can span concurrent commits.

**4. Command writes have substantial statement and memory amplification**

`Session::stage` (`{repo}/crates/pim-ladybug/src/store.rs:1244`) performs admission per mutation, then loads the target’s complete base record on first overlay touch. The overlay keeps both base and current records; `apply` clones the existing overlay for rollback, and savepoints clone it again.

`LadybugStore::persist` (`{repo}/crates/pim-ladybug/src/store.rs:889`) performs an event-identity lookup and insert per event, updates namespaces, persists changed records, and writes commit/receipt rows in one native transaction.

`Repo::upsert_record` (`{repo}/crates/pim-ladybug/src/repo.rs:614`) already compares base/current fields. It is **not blindly rewriting every child row**. Nevertheless, changed children generate separate statements; a new live edge involves the edge record/ownership relation, destination merge, and destination adjacency creation.

The default `EngineConfig` (`{repo}/crates/pim-ladybug/src/engine.rs:15`) specifies a 64 MiB native pool, two execution threads, and a 256 GiB virtual database bound. The latter is not an RSS allowance. Rust overlays, collected query results, serialized RPCs, and native resources make pool size an incomplete process-memory budget.

**Hypotheses requiring measurement:** native transaction-local storage, relationship-table allocation, query intermediates, and checkpoint working memory may independently exhaust the pool. The existing threshold experiment already shows checkpoint scheduling alone cannot solve the label failure.

**Bounded diagnostics for the repair plan**

1. **Recovery:** on a disposable copied fixture, reproduce one checkpoint-failing commit; compare original event identities, metadata, commit/receipt rows, and graph state before/after recovery. Exercise reopen and exact retry, including a concurrent client.
2. **Read costs:** cap at 100 representative reads. Count prepares, executions, transactions, returned rows, and RPCs; inspect plans for singleton `IN` versus equality and seven-query reconstruction versus a narrow read.
3. **Readiness:** use a small fixed graph covering all readiness edge roles, gates, cycles, tombstones, and cross-namespace references. Count repeated reads; compare bounded cached/bulk evaluation with the existing oracle and inject a concurrent commit.
4. **Memory/write phases:** reuse a prepared disposable fixture; vary only command size and pool size, with a small preset matrix and hard timeout/RSS limits. Separate staging, persistence, commit, and checkpoint timings. Capture native allocation categories where available.
5. **Bulk persistence:** prototype bounded statement batches inside **one command transaction**, preserving event order, collision checks, namespace clocks, hidden merge state, metadata, and receipts.

Keep defaults retirement blocked pending these results. Retain the store-scoped writer lock, current-state clock admission, per-client context, and idempotent receipt semantics. Internal batching must not split one atomic command into partial commits; command limits, if chosen, must reject before publication. Rebuilds or copies must preserve original events rather than regenerate or restamp them.
