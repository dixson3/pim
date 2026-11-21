# LadybugDB vs captured SQLite baseline (10k nodes / 20k edges)

Fixture parity: FAILED
- missing output generate-a.json
- missing output import-b.json
- missing output import-c.json
- missing output measure-a.json
- missing output owner-a.json
- missing output owners3.json

| metric | unit | SQLite (baseline) | memory ref | Ladybug native | Ladybug owner | native/SQLite | owner/SQLite |
|---|---|---|---|---|---|---|---|
| history: create 10k nodes (100 batches) | ms | 339.7 | — | — | — | — | — |
| history: create batch p50 | ms | 3.034 | — | — | — | — | — |
| history: add 20k edges (200 batches) | ms | 1858.3 | — | — | — | — | — |
| history: edge batch p95 | ms | 13.7 | — | — | — | — | — |
| history: labels | ms | 342.8 | — | — | — | — | — |
| history: closes | ms | 578.9 | — | — | — | — | — |
| cold open (SQLite: open+replay; Ladybug: open+first read; owner: start+connect) | ms | 118.0 | 22.0 | — | — | — | — |
| rebuild from journal (mean of 3; Ladybug: verified native rebuild) | ms | 74.0 | 30.7 | — | — | — | — |
| verify (fold journal, compare stored graph) | ms | — | — | — | — | — | — |
| import 42k original events into a new store (one native transaction) | ms | — | — | — | — | — | — |
| point lookup per op | us | 0.110 | 0.112 | — | — | — | — |
| adjacency (out+in) per op | us | 0.348 | 0.357 | — | — | — | — |
| readiness, full namespace p50 | ms | 10.6 | 8.792 | — | — | — | — |
| incremental append (set) p50 | ms | 9.789 | 9.325 | — | — | — | — |
| incremental append (set) p95 | ms | 10.3 | 9.905 | — | — | — | — |
| incremental append (edge) p50 | ms | 9.919 | 9.410 | — | — | — | — |
| owner RPC round trip p50 (absent point read) | ms | — | — | — | — | — | — |
| owner warm connect (second client) | ms | — | — | — | — | — | — |
| process max RSS: measure | MB | 193.3 | 204.7 | 9.300 | — | 0.050 | — |
| process max RSS: history build | MB | 127.6 | — | 3131.0 | — | 24.5 | — |
| owner RSS idle / active (one store) | MB | — | — | — | — | — | — |
| three stores: in-process idle RSS aggregate | MB | 241.5 | — | 0.000 | — | 0.000 | — |
| three stores: owner RSS aggregate idle | MB | — | — | — | — | — | — |
| three stores: owner RSS aggregate active | MB | — | — | — | — | — | — |
| store on disk (a) | MB | 16.7 | — | 8917.2 | — | 534.0 | — |

- Ratios are LadybugDB / SQLite baseline; > 1 means slower or larger. No speedup is claimed.
- SQLite numbers are the captured pre-retirement baseline (same machine class, separate run); SQLite is not re-measured.
- Ladybug native = in-process exclusive LadybugStore session; owner = per-store owner over a Unix socket (one RPC per graph read).
- Query samples are smaller than the baseline's 10,000 ids to fit the check budget (sizes in each run's `knobs`); per-op values are comparable, totals are not.
- Stores b and c are built by importing store a's original events (identical history); only store a replays the batched history build.
