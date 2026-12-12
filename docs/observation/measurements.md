# PIM observer read measurements

An observer in these trials displayed one task’s changing title. Each run began with a fresh graph, a warm reader and one writer. The two graph sizes count user tasks. The stores also contain app and namespace metadata. The three-observer runs use three independent processes reading the same task.

## What each poll reads

| Path | Work and visibility | Identity available to the caller |
|---|---|---|
| Document CLI, `doc show instance.edn n0` | Each invocation opens the instance, validates its sections, rebuilds the memory journal and graph, and resolves the alias. `doc show` without an alias lists the instance namespace’s live nodes. Separate instance files require separate reads. | The summary exposes `instance_id` and `frontier`. The targeted read returns the alias and node. The frontier hashes each section’s namespace, event count and highest stamp. It is an opaque equality token. Ordering or ancestry across restored or forked files requires more evidence. |
| EDN CLI, `node show ID` | Each process opens the store under a shared advisory lock, reads the whole file and any sidecar, validates the command chain and reconstructs the graph before the namespace-scoped lookup. A writer takes the exclusive lock. | The format carries a store ID, sequence and chained digest. A snapshot can stand in for its covered history. The targeted read does not return that chain position. |
| EDN Python, `Pim.node_show(id=...)` | The same Python handle serves each poll. Each call still opens and replays the EDN store, then releases its lock. This removes CLI startup while preserving per-call file work. | Same EDN chain. `Pim.last_command` supplies no EDN read cursor. |
| Owner CLI, `node show ID` | A new CLI process connects to the running store owner on each poll and requests a namespace-scoped node view. The native graph remains open across polls. | The owner journal identifies a store and journal. Its head carries a sequence and root ID. An ordinary node result carries no snapshot head. |
| Owner Python, `Pim.node_show(id=...)` | Each observer keeps its Python handle and owner client. Three observers share one owner. | A successful mutation can return a durable receipt on the writing handle. That receipt identifies the committed command. `Heads` and `ReadinessAt` are Rust owner protocol operations. `ReadinessAt` can return its view and both heads from one read. A separate head request and node read can race. |

A store-wide head can advance on a write in any namespace. A filtered reader needs the namespace as well as the store and journal identity to interpret its view. In a disposable EDN probe with one distinct task in each of `obs` and `peer`, `node list` returned just the selected namespace’s title, and `--namespace obs node show <peer-id>` returned `not_found`. Reads of multiple namespaces made in separate calls may span different commits. A document frontier covers all sections of that instance, including sections outside the visible task list.

On an owner-backed store the command journal publishes before the native transaction applies the mutation. A `committed_pending` receipt can precede query visibility. `with_snapshot_heads` captures a freshness target, checks the applied head inside the native snapshot, and can report `NotCurrent` when the snapshot is behind. A snapshot served successfully can include later commits than the captured target. An owner process generation identifies the running server. For durable comparisons use the journal identity and `(sequence, root ID)` on a known lineage. For EDN use the store identity and validated chain position. Equal sequence numbers alone can refer to different contents. The benchmark’s title number is a per-trial probe and provides no durable store-wide cursor.

Implementation references: [instance replay](../../crates/pim-app/src/document/persist.rs), [summary and alias projection](../../crates/pim-app/src/document/ops.rs), [document frontier](../../crates/pim-document/src/instance.rs), [EDN open and locking](../../crates/pim-app/src/edn.rs), [EDN chain](../../crates/pim-document/src/store_file.rs), [node resolution](../../crates/pim-app/src/node.rs), [journal identity and receipts](../../crates/pim-core/src/authority.rs), [owner wire contract](../../crates/pim-owner/src/wire.rs), [snapshot freshness](../../crates/pim-ladybug/src/store/authority.rs), [Python client](../../crates/pim-py/README.md).

## Reproduction and instrumentation

From the repository root, build the release clients and run the matrix. The runner writes temporary stores under `target` and starts a private runtime directory directly under the repository root to fit the Unix-domain socket path limit. Use a short checkout path. Supply a new output filename to preserve the recorded measurements.

```sh
cargo build --release -p pim-cli
uv run crates/pim-py/scripts/build_native.py --release
uv run scripts/benchmark-observation.py target/observer-results.json
```

The recorded run used revision `0e6410313a64b1bc44b6aedc12251e05dad3efb0`, release builds, macOS 26.7.1 arm64, Apple M5, 32 GiB RAM and uv-managed Python 3.14.10. Each viewer performed a warm-up read, then polled on a 75 ms start-to-start schedule; a late poll resumed as soon as possible. Idle trials ran for 1.2 seconds with no probe writes. Each busy trial used the CLI writer to set the same task’s title to `1` through `20`. The writer waited 35 ms **after** each reply before issuing the next command. After the last reply the readers had 300 ms to drain. Every backend and size has a fresh zero-observer trial with the identical writer. Python and CLI share that backend’s baseline. Graphs used inline EDN journal mode and no compaction. Each matrix cell was run once, sequentially, on a shared development host. Sub-millisecond differences and differences between individual baseline and loaded runs are subject to scheduling, cache and background load.

**Visibility.** The intended interval starts at publication and ends when the reader has decoded a response containing probe sequence `k` or later. The public clients expose no monotonic publication timestamp. For each commit/viewer pair the runner records the writer call start `s`, acknowledged return `a`, and earliest qualifying response `r`, on the same host clock. The true interval is bounded below by `max(0,r−a)` and above by `r−s`. Both percentile bounds use nearest rank. A reader can see a commit while the writer is still returning. The lower bound can therefore be zero. The raw results include every call interval, observer trace and first qualifying sequence. Overtaken writes take the time of the first later sequence and count once per eligible observer. Exact matches are counted separately. Idle update latency is inapplicable. A commit still unseen after drain would count as missing and would have no finite observed latency.

**Costs.** CPU is user plus system CPU time per trial for the viewer processes and their polled CLI children, excluding warm-up. Owner CPU is the shared server’s `psutil` counter delta and includes writer work. RSS is each component’s maximum: viewer and CLI use lifetime `getrusage` high-water marks including warm-up, while owner RSS is sampled at start, each writer reply and end. These values cannot be added into a simultaneous process-tree peak. Logical file input is the inline store or instance file length sampled before each read, summed over polls; a racing write can move the actual open one revision ahead. Logical result bytes are compact UTF-8 JSON of the returned data. CLI stdout bytes in the raw data also include the envelope. Python has no CLI stdout. Owner file input is unmeasured. Neither IPC framing nor physical device reads, filesystem cache misses, ancillary config reads or native storage pages are counted. The result JSON preserves byte counts as integers. RSS and byte columns below use binary units.

## Busy update and writer latency

Each latency column gives p50 / p95 in milliseconds. Writer impact is the loaded writer p95 minus its zero-observer p95 for the same size and backend. A negative delta is an observed run difference.

| Tasks | Read path | Viewers | Reached / eligible | Exact | Visibility lower | Visibility upper | Writer | Writer p95 Δ |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 8 | document | 0 | — | — | — | — | 31.6 / 41.7 | — |
| 8 | document | 1 | 20 / 20 | 19 | 53.1 / 63.8 | 81.5 / 95.2 | 27.2 / 36.4 | -5.3 |
| 8 | document | 3 | 60 / 60 | 55 | 54.7 / 69.9 | 85.4 / 101.2 | 29.2 / 34.4 | -7.2 |
| 8 | cli-edn | 0 | — | — | — | — | 29.0 / 33.4 | — |
| 8 | cli-edn | 1 | 20 / 20 | 17 | 29.8 / 65.9 | 50.5 / 84.5 | 21.1 / 25.1 | -8.2 |
| 8 | cli-edn | 3 | 60 / 60 | 49 | 38.5 / 70.3 | 58.1 / 94.0 | 19.5 / 27.9 | -5.5 |
| 8 | python-edn | 1 | 20 / 20 | 19 | 34.7 / 65.2 | 67.8 / 98.8 | 30.4 / 35.3 | 1.9 |
| 8 | python-edn | 3 | 60 / 60 | 57 | 30.8 / 57.5 | 57.7 / 85.4 | 28.6 / 31.9 | -1.4 |
| 8 | cli-owner | 0 | — | — | — | — | 82.1 / 91.9 | — |
| 8 | cli-owner | 1 | 20 / 20 | 20 | 10.4 / 20.5 | 86.0 / 99.2 | 76.1 / 85.1 | -6.8 |
| 8 | cli-owner | 3 | 60 / 60 | 60 | 16.2 / 28.9 | 88.6 / 111.9 | 72.0 / 87.3 | -4.6 |
| 8 | python-owner | 1 | 20 / 20 | 20 | 2.9 / 19.4 | 82.6 / 101.1 | 77.8 / 86.7 | -5.2 |
| 8 | python-owner | 3 | 60 / 60 | 60 | 5.8 / 25.3 | 87.7 / 100.1 | 79.1 / 87.8 | -4.1 |
| 96 | document | 0 | — | — | — | — | 44.0 / 47.0 | — |
| 96 | document | 1 | 20 / 20 | 20 | 30.8 / 72.6 | 65.5 / 116.5 | 40.0 / 43.9 | -3.1 |
| 96 | document | 3 | 60 / 60 | 60 | 35.4 / 71.8 | 71.2 / 110.8 | 36.8 / 45.3 | -1.8 |
| 96 | cli-edn | 0 | — | — | — | — | 31.9 / 35.6 | — |
| 96 | cli-edn | 1 | 20 / 20 | 18 | 22.9 / 81.4 | 51.3 / 116.1 | 27.6 / 36.6 | 1.0 |
| 96 | cli-edn | 3 | 60 / 60 | 53 | 39.9 / 73.5 | 60.3 / 98.6 | 21.3 / 31.6 | -4.0 |
| 96 | python-edn | 1 | 20 / 20 | 19 | 23.6 / 49.1 | 51.8 / 78.9 | 29.5 / 34.8 | -0.8 |
| 96 | python-edn | 3 | 60 / 60 | 57 | 30.4 / 61.1 | 58.0 / 95.9 | 27.7 / 32.6 | -3.0 |
| 96 | cli-owner | 0 | — | — | — | — | 83.6 / 95.7 | — |
| 96 | cli-owner | 1 | 20 / 20 | 20 | 10.9 / 34.0 | 89.3 / 104.8 | 74.1 / 86.8 | -8.9 |
| 96 | cli-owner | 3 | 60 / 60 | 60 | 17.8 / 32.1 | 94.3 / 112.0 | 73.8 / 86.3 | -9.5 |
| 96 | python-owner | 1 | 20 / 20 | 20 | 3.7 / 25.3 | 89.2 / 109.8 | 81.3 / 90.4 | -5.3 |
| 96 | python-owner | 3 | 60 / 60 | 60 | 8.0 / 25.1 | 85.3 / 111.4 | 76.5 / 89.1 | -6.7 |

## Polling cost

Values are totals across observers for the complete trial, except RSS, which shows the largest individual process in each group. Owner rows report logical result bytes only for the read volume. Zero-observer owner rows give the server cost of the writer alone.

| Tasks | Read path | Load | Viewers | Polls | File KiB | Result KiB | Viewer CPU ms | Owner CPU ms | RSS MiB viewer / CLI / owner |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 8 | document | idle | 1 | 17 | 227.3 | 6.5 | 212.5 | — | 25.6 / 10.5 / — |
| 8 | document | idle | 3 | 50 | 668.5 | 19.1 | 431.1 | — | 25.6 / 10.5 / — |
| 8 | document | busy | 1 | 23 | 391.8 | 8.8 | 234.4 | — | 25.5 / 10.7 / — |
| 8 | document | busy | 3 | 69 | 1168.6 | 26.4 | 572.6 | — | 25.6 / 10.7 / — |
| 8 | cli-edn | idle | 1 | 16 | 169.5 | 7.4 | 243.4 | — | 25.6 / 10.6 / — |
| 8 | cli-edn | idle | 3 | 50 | 529.7 | 23.0 | 425.7 | — | 25.7 / 10.6 / — |
| 8 | cli-edn | busy | 1 | 21 | 328.1 | 9.7 | 213.6 | — | 25.7 / 10.7 / — |
| 8 | cli-edn | busy | 3 | 63 | 995.0 | 29.0 | 525.0 | — | 25.6 / 10.8 / — |
| 8 | python-edn | idle | 1 | 17 | 180.1 | 7.8 | 49.9 | — | 45.0 / — / — |
| 8 | python-edn | idle | 3 | 51 | 540.3 | 23.5 | 114.1 | — | 45.0 / — / — |
| 8 | python-edn | busy | 1 | 23 | 358.2 | 10.6 | 54.2 | — | 45.0 / — / — |
| 8 | python-edn | busy | 3 | 69 | 1076.1 | 31.8 | 186.5 | — | 45.0 / — / — |
| 8 | cli-owner | busy | 0 | 0 | — | — | — | 419.9 | — / — / 114.4 |
| 8 | cli-owner | idle | 1 | 17 | — | 7.8 | 163.0 | 219.1 | 25.5 / 10.0 / 101.0 |
| 8 | cli-owner | idle | 3 | 51 | — | 23.3 | 344.0 | 571.6 | 25.6 / 10.0 / 104.9 |
| 8 | cli-owner | busy | 1 | 35 | — | 16.0 | 265.2 | 755.7 | 25.7 / 10.0 / 116.6 |
| 8 | cli-owner | busy | 3 | 102 | — | 46.7 | 640.0 | 1453.7 | 25.6 / 10.0 / 118.8 |
| 8 | python-owner | idle | 1 | 17 | — | 7.8 | 15.4 | 98.8 | 45.9 / 5.7 / 101.1 |
| 8 | python-owner | idle | 3 | 51 | — | 23.3 | 39.4 | 280.0 | 45.9 / 5.7 / 108.4 |
| 8 | python-owner | busy | 1 | 37 | — | 16.9 | 25.7 | 576.3 | 45.9 / 5.7 / 118.3 |
| 8 | python-owner | busy | 3 | 111 | — | 50.8 | 56.2 | 754.1 | 45.8 / 5.7 / 125.6 |
| 96 | document | idle | 1 | 17 | 1472.1 | 6.5 | 261.6 | — | 25.6 / 13.6 / — |
| 96 | document | idle | 3 | 51 | 4416.2 | 19.5 | 785.4 | — | 25.6 / 13.7 / — |
| 96 | document | busy | 1 | 26 | 2344.4 | 9.9 | 355.4 | — | 25.5 / 13.6 / — |
| 96 | document | busy | 3 | 78 | 7042.2 | 29.8 | 1009.2 | — | 25.6 / 13.8 / — |
| 96 | cli-edn | idle | 1 | 17 | 777.6 | 7.8 | 265.1 | — | 25.5 / 12.4 / — |
| 96 | cli-edn | idle | 3 | 51 | 2332.9 | 23.5 | 584.3 | — | 25.6 / 12.4 / — |
| 96 | cli-edn | busy | 1 | 23 | 1165.6 | 10.6 | 293.5 | — | 25.5 / 12.5 / — |
| 96 | cli-edn | busy | 3 | 66 | 3356.8 | 30.4 | 741.7 | — | 25.7 / 12.6 / — |
| 96 | python-edn | idle | 1 | 17 | 777.6 | 7.8 | 152.2 | — | 47.0 / — / — |
| 96 | python-edn | idle | 3 | 51 | 2332.9 | 23.5 | 431.9 | — | 46.9 / — / — |
| 96 | python-edn | busy | 1 | 23 | 1167.4 | 10.6 | 128.8 | — | 47.2 / — / — |
| 96 | python-edn | busy | 3 | 69 | 3506.2 | 31.8 | 359.6 | — | 47.2 / — / — |
| 96 | cli-owner | busy | 0 | 0 | — | — | — | 453.7 | — / — / 118.7 |
| 96 | cli-owner | idle | 1 | 17 | — | 7.8 | 166.6 | 226.7 | 25.7 / 10.2 / 105.1 |
| 96 | cli-owner | idle | 3 | 51 | — | 23.3 | 352.3 | 591.3 | 25.6 / 10.2 / 107.5 |
| 96 | cli-owner | busy | 1 | 35 | — | 16.0 | 263.1 | 769.2 | 25.6 / 10.2 / 119.6 |
| 96 | cli-owner | busy | 3 | 105 | — | 48.0 | 674.2 | 1586.2 | 25.6 / 10.3 / 122.0 |
| 96 | python-owner | idle | 1 | 17 | — | 7.8 | 23.6 | 152.8 | 46.0 / 5.7 / 104.5 |
| 96 | python-owner | idle | 3 | 51 | — | 23.3 | 42.4 | 272.6 | 46.0 / 5.7 / 110.9 |
| 96 | python-owner | busy | 1 | 37 | — | 16.9 | 32.2 | 613.5 | 46.0 / 5.7 / 120.7 |
| 96 | python-owner | busy | 3 | 108 | — | 49.4 | 71.1 | 796.3 | 46.0 / 5.7 / 128.5 |

Across the busy trials readers reached all 800 eligible commit/viewer pairs. With 96 tasks and three observers, the EDN CLI displayed 53 of 60 exact titles, compared with 57 for the reused EDN Python handle. Both owner paths displayed all 60, with a slower writer that left more time between updates. At that size, three idle Python owner observers used 42 ms of viewer CPU plus 273 ms of owner CPU. Three idle document CLI observers used 785 ms of viewer CPU and sampled about 4.3 MiB of instance input for 51 polls. These comparisons apply to a one-node projection, a fixed post-reply writer delay and a 75 ms poll period.

[Raw measurements and per-observer traces](measurements.json) · [Benchmark driver](../../scripts/benchmark-observation.py)

