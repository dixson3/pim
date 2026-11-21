# LadybugDB vs captured SQLite baseline (10k nodes / 20k edges)

Fixture parity: OK

| metric | unit | SQLite (baseline) | memory ref | Ladybug native | Ladybug owner | native/SQLite | owner/SQLite |
|---|---|---|---|---|---|---|---|
| history: create 10k nodes (100 batches) | ms | 339.7 | — | 90978.7 | — | 267.9 | — |
| history: create batch p50 | ms | 3.034 | — | 907.8 | — | 299.2 | — |
| history: add 20k edges (200 batches) | ms | 1858.3 | — | 564543.3 | — | 303.8 | — |
| history: edge batch p95 | ms | 13.7 | — | 3337.1 | — | 244.0 | — |
| history: labels | ms | 342.8 | — | 170962.4 | — | 498.8 | — |
| history: closes | ms | 578.9 | — | 35754.7 | — | 61.8 | — |
| cold open (SQLite: open+replay; Ladybug: open+first read; owner: start+connect) | ms | 118.0 | 22.0 | 203.6 | 819.2 | 1.730 | 6.940 |
| rebuild from journal (mean of 3; Ladybug: verified native rebuild) | ms | 74.0 | 30.7 | 6812.4 | — | 92.0 | — |
| verify (fold journal, compare stored graph) | ms | — | — | 405.6 | — | — | — |
| import 42k original events into a new store (one native transaction) | ms | — | — | 12697.2 | — | — | — |
| point lookup per op | us | 0.110 | 0.112 | 5952.7 | 7541.5 | 54109.4 | 68551.6 |
| adjacency (out+in) per op | us | 0.348 | 0.357 | 1221.3 | 1280.0 | 3513.7 | 3682.3 |
| readiness, full namespace p50 | ms | 10.6 | 8.792 | 73827.2 | 90614.2 | 6974.4 | 8560.2 |
| incremental append (set) p50 | ms | 9.789 | 9.325 | 28.2 | 28.0 | 2.880 | 2.860 |
| incremental append (set) p95 | ms | 10.3 | 9.905 | 32.1 | 30.1 | 3.100 | 2.910 |
| incremental append (edge) p50 | ms | 9.919 | 9.410 | 45.1 | 45.9 | 4.540 | 4.630 |
| owner RPC round trip p50 (absent point read) | ms | — | — | — | 7.362 | — | — |
| owner warm connect (second client) | ms | — | — | — | 3.716 | — | — |
| process max RSS: measure | MB | 193.3 | 204.7 | 826.7 | — | 4.280 | — |
| process max RSS: history build | MB | 127.6 | — | 334.6 | — | 2.620 | — |
| owner RSS idle / active (one store) | MB | — | — | — | 91.0 / 161.5 | — | — |
| three stores: in-process idle RSS aggregate | MB | 241.5 | — | 373.2 | — | 1.550 | — |
| three stores: owner RSS aggregate idle | MB | — | — | — | 255.3 | — | — |
| three stores: owner RSS aggregate active | MB | — | — | — | 407.4 | — | — |
| store on disk (a) | MB | 16.7 | — | 92.6 | — | 5.540 | — |

- Ratios are LadybugDB / SQLite baseline; > 1 means slower or larger. No speedup is claimed.
- SQLite numbers are the captured pre-retirement baseline (same machine class, separate run); SQLite is not re-measured.
- Ladybug native = in-process exclusive LadybugStore session; owner = per-store owner over a Unix socket (one RPC per graph read).
- Query samples are smaller than the baseline's 10,000 ids to fit the check budget (sizes in each run's `knobs`); per-op values are comparable, totals are not.
- Stores b and c are built by importing store a's original events (identical history); only store a replays the batched history build.
