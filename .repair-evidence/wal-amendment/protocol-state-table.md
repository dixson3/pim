# Witness protocol state table (prototype, not approved)

Plan `ladybugdb-wal-recovery-amendment`, node `prove-recovery-design`, attempt #2 (evidence
reconciliation). Describes the disposable prototype in `scripts/repair/wal-proof/proto`
(`src/main.rs` sha256 `24c52f76…f0b6d3a5f90517fc`, binary sha256 `f21e8d49…bf9c004a9657a`).
Nothing here is shipping behaviour or an approved design.

"Established" means a scenario receipt (S01–S12, attempt 1) exercises the row against the
pinned lbug 0.22.3 release library. "Not established" means no receipt covers it.

## Write path (one serialized writer)

| # | State after interruption | Native journal | Witness | Client ack | Prototype recovery | Required by amendment | Status |
|---|---|---|---|---|---|---|---|
| W0 | killed before native commit | op absent | old (seq n) | none | admitted-unchanged | op absent, no loss | established (S06 `before-native`) |
| W1 | killed after native commit returns, before witness tmp | op present (seq n+1) | old (seq n) | none | admitted-reconciled; witness advanced to n+1 | complete unwitnessed commit retained | established for an intact WAL (S01-A, S06) |
| W2 | killed after witness tmp written / synced | present | old intact; tmp left | none | stale tmp ignored; reconciled | old witness governs | established (S06, S07 `stale-tmp`) |
| W3 | killed after rename / dir fsync | present | new (n+1) | none | admitted-unchanged | committed-unacknowledged reported | established (S06, S08 unkeyed) |
| W4 | killed before / after ack | present | new | after-ack only | admitted-unchanged | ack ≤ witness ≤ native | established (S06) |
| W5 | native commit outcome unknown (`CommitOutcomeUnknown`) | possibly present | old | typed unknown | writes blocked until recover reconciles | no success, no rollback, block | established for the prototype's simulated injection (S06 `--native-unknown-at`); shipping post-commit checkpoint-error path not traced |
| W6 | exact keyed retry before / after reconciliation | — | — | reconcile-required / replayed | — | no duplicate effect | established (S08) |
| W7 | payload collision, unkeyed lost response | — | — | conflict / explicit unknown | — | never silently replayed | established (S08) |
| W8 | direct Rust API, owner responses, installed language bindings | — | — | — | — | every path obeys ordering | **not established**: prototype wraps `LadybugStore` directly; no owner/binding/pim-app path traced |

## Recovery admission

| # | Store state | Prototype decision | Required | Status |
|---|---|---|---|---|
| R0 | legacy store (no feature) torn or clean | strict refusal / strict admission, no witness created | same | established (S10, three archived fixtures unchanged) |
| R1 | witness missing / malformed / corrupt / wrong store / wrong features | refused, bytes unchanged | same | established (S07) |
| R2 | clean WAL, witnessed history missing at a clean COMMIT boundary | refused `witnessed-history-missing` | same | established (S02) |
| R3 | stale-but-valid witness, longer intact history | admitted, history retained | retain | established (S07) |
| R4 | coordinated rollback of data and witness | not detected | documented exclusion | established as an exclusion (S07) |
| R5 | checksum error in a complete record, later commit after bad region, unknown type, malformed length, damaged header, zero fill, garbage tail | refused unchanged | same | established for prototype classifier (S03, S04) |
| R6 | torn active WAL with checkpoint/shadow artifacts; torn frozen WAL | refused unchanged | same | established (S05) |
| R7 | **torn tail beyond the witness floor** (open transaction or cut record at EOF) | candidate truncated at the last COMMIT boundary, published as `recovered-published` | remove only if positively classified as an incomplete *uncommitted* append; refuse when the suffix could hold a complete commit and evidence cannot exclude it | **violated** (see below) |
| R8 | interrupted recovery publication (6 points) | roll forward to verified new generation; source image retained | old or new generation, never a mixture | established (S11) |
| R9 | retention limit reached | refused pending explicit disposition | refuse rather than delete | established (S11) |

## Row R7: the blocking counterexample

S01 builds `base` with six complete native commits; the writer is killed after native commit 6
returns and before the witness publishes it (witness floor = 5). Copy `X` truncates the WAL
inside commit 6, simulating storage loss of a complete native commit. The prototype classifies
the remainder as `torn-tail`, discards 1300 more bytes, publishes a five-commit store and
reports success. The audit reports `ok` because it checks only acknowledged history and the
witness. The scenario's own check expects this outcome and labels `X` an "unacknowledged
interrupted append", although `base` shows commit 6 was complete. S03 does the same at eleven
4 KiB cuts after an `after-native` kill.

The surviving bytes of `X` are identical to an interrupted, never-committed append of op 6.
The witness only records a floor, and the prototype writes nothing durable between "native
commit returned" and witness publication. Nothing distinguishes the two histories. The
amendment requires refusal in this case ("Do not substitute 'not witnessed' for 'not
committed'"). With that requirement, every torn tail beyond the floor must be refused,
and the witness then gives no salvage beyond what strict refusal already gives. Keeping the
salvage behaviour needs a narrower fault model (process death only, excluding storage
truncation of unwitnessed commits). The amendment forbids adopting that implicitly.
