# EDN read-session measurements

The benchmark models a Momotron controller inspecting a guarded issue and its current review round through ten Python binding queries. On a store with 1,024 committed commands, the live handles loaded the store 12 times. The session path loaded it twice, once to open the parent handle and once to capture the session. All ten queries then read that captured graph. Median time from the first open through the last reply fell from 351.16 ms to 56.47 ms. Both paths returned the same ten replies in every trial.

## Physical store loads per sequence

| Committed commands | Read path | Binding queries | Live loads opening handles | Loads opening session | Loads during queries | Total loads |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 10 | Live | 10 | 2 | 0 | 10 | 12 |
| 10 | Session | 10 | 1 | 1 | 0 | 2 |
| 1,024 | Live | 10 | 2 | 0 | 10 | 12 |
| 1,024 | Session | 10 | 1 | 1 | 0 | 2 |

The live path opens a `Pim` handle for each of two namespaces, `work` and `reviews`. The session path opens one `Pim` handle for `work` and calls `read_session()` on it. That session also accepts queries scoped to `reviews`. The counts were identical across five pairs on each fixture. The recorded samples include the ordered query names, reply digests, load counts by phase and individual timings. [Raw measurements](read-session-measurements.json)

## Wall-clock time per sequence

| Committed commands | Read path | Handle opens, median ms | Session open, median ms | Total including opens, median ms | Total min–max, ms |
| ---: | --- | ---: | ---: | ---: | ---: |
| 10 | Live | 14.15 | — | 84.67 | 37.47–217.72 |
| 10 | Session | 8.54 | 5.93 | 16.48 | 9.61–46.00 |
| 1,024 | Live | 60.23 | — | 351.16 | 321.73–371.15 |
| 1,024 | Session | 28.04 | 26.79 | 56.47 | 54.50–61.98 |

Each total starts just before the first `Pim` constructor and ends after Python decodes the final reply. The handle column includes both constructors for the live path. The session-open column measures `read_session()` on the newly opened parent. Each column reports its own median across five trials. The small fixture had a wide spread on this shared development machine.

## Workload and instrumentation

The driver creates a temporary `edn:` store with an inline journal. It mounts the tutorial’s review process, seals a guard on an issue with one evidence reference, invokes an article review for that issue and starts a review round. This produces a 10-command fixture, including a second task reserved for fixture growth. The driver commits 1,014 individual title changes to that second task to reach 1,024 commands. Both fixtures retain their full history without compaction. Their main files occupied 45,689 and 517,147 bytes in the recorded run. The large fixture measures longer replay with the same issue and process structure. Some queries, including node lookup, enter the shared transaction path, which clones the in-memory projection for rollback. The load counters exclude these memory copies. A graph with more nodes and edges can therefore cost more per query even after capture. [Review process definition](../tutorial/review-rounds.edn) · [Node query dispatch](../../crates/pim-app/src/node.rs) · [Transaction snapshot](../../crates/pim-core/src/store.rs)

Each path issues these queries in order. The controller uses the invocation result to identify the owner of the review round, then uses the round result to identify the current run.

1. List nodes in `work`.
2. Show the guarded issue.
3. List its evidence references.
4. List mounted graphs in `reviews`.
5. Show the issue’s guard.
6. List process invocations in `reviews` owned by the issue in `work`.
7. Read the rounds for the invoked article’s review step.
8. Show the current round’s run.
9. Read that run’s ready steps.
10. Read issue readiness in `work` with explanations.

The driver starts each sequence in a fresh Python subprocess. It sets `PIM_EDN_LOAD_TRACE=1` immediately before opening the handles and removes it after the query sequence. The parent counts exact stderr lines `pim-edn-load live` and `pim-edn-load capture` from the Rust loader. Two separate stderr markers delimit handle opening, session opening and query execution. A physical load here means a successful EDN store load, whether the operating system serves the bytes from cache or disk. The driver counts binding replies independently. It compares their operation order and a SHA-256 digest of all returned data on the same fixture, and verifies the captured journal cursor before and after the trials. [EDN load instrumentation](../../crates/pim-app/src/edn.rs)

Each pair reads the same store without an intervening write. The first pair runs live then session, and subsequent pairs alternate order. The driver reads recently written fixtures and leaves the operating system’s filesystem cache in place. Timings include the enabled trace and the two markers. Fixture setup, Python startup, imports, result hashing and trace analysis take place outside the timer.

## Reproduce

Run from the repository root. The script emits the fixture cursors and file sizes, individual query orders, load counts by phase, timings, result digests and medians as JSON. Use `--pairs N` to change the default of five pairs per fixture. [Benchmark script](../../scripts/benchmark-read-session.py)

```sh
uv run crates/pim-py/scripts/build_native.py --release
PYTHONPATH="$PWD/target/pim-py/site" uv run scripts/benchmark-read-session.py > target/read-session-results.json
```

The recorded run used the release Python binding from `d80185b` with the EDN load tracing change, uv-managed CPython 3.14.10, Rust 1.100.1 and macOS 26.7.1 on an Apple M5 with 32 GiB of RAM.
