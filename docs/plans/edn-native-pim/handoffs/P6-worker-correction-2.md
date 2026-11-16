# P6 correction 2 (controller)

I verified correction 1: clippy is clean and 566 tests pass across 8 crates. One behaviour still needs to change.

**Completed runs must stay readable after a definition update.** Today, `run show` on a completed run is refused with `process_definition_changed` once the definition changes. History must stay readable.

- **Read operations** (`run show`, `run ready`) on a **completed** run must always succeed from its journaled state. They report the recorded `definition_sha256`, plus a flag such as `definition_current: false` when the live graph differs.
- **Writes** to any run, and reads of a **running** run whose definition changed, keep refusing with `process_definition_changed`. A running run cannot reach this state through `update` anyway, because of guard (b).
- **Tests to add:**
  - complete a run, update the definition, then `run show` succeeds with the flag;
  - a write to that completed run is refused.

Re-run fmt, clippy, `cargo test -p pim-app -p pim-cli -p pim-document`, `scripts/doc-parity.sh`, then report concisely. The same rules apply as before: work in the foreground only, make no commits, and do not touch bookkeeping.
