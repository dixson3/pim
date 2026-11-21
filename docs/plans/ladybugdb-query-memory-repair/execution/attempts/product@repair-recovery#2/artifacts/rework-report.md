# repair-recovery attempt #2: rework report

Scope: the controller's retry decision on attempt #1. It asked for four things: show that the 13:26:09
post-receipt rewrites changed formatting only, rerun the required checks and the extra checks on the
final bytes, refresh the post-change hashes, and account for post-receipt auto-format. The design is
not reopened. The attempt #1 implementation, its receipts and `.repair-evidence/recovery-report.md`
are preserved unchanged.

## 1. The 13:26:09 rewrites were formatting only (proved)

- Pre-format bytes reconstructed: the pre-attempt copies of `store.rs` and `recovery_contract.rs`
  come from `.repair-evidence/rollback/untracked.tar`. Their sha256 equals attempt #1's
  `pre-change-sha256.txt` (`1b7e28a2…`, `afb0feb4…`). Every edit, write and heredoc append from
  attempt #1's session log (`01a1fac6-0cdf…`) was then replayed in order. The replay reproduces
  attempt #1's `post-change-sha256.txt` exactly for all three files: `a6aa13ea…`, `f7b5ab9f…`,
  `19293bb9…`. Copies are in `format-proof/*.preformat.txt`.
- The formatter was pi-lens's deferred rustfmt over the pim-ladybug and pim-owner crates, run at
  agent_end. It processed 11 files: `pilens:format:start` fileCount=11 at 21:26:09.683Z, rustfmt cwd
  logged in `~/.pi-lens/extension.log`. Its notice listed only the two test files, but store.rs was in
  the same pass.
- `rustfmt --edition 2024` applied to the replayed bytes produces the current bytes for all three
  files: `7a7e31fc…`, `05907607…`, `fcb898ad…`. Receipt: `receipts/07-format-only-proof.log`.
- Non-whitespace difference: store.rs none, query_write_memory_contract.rs none,
  recovery_contract.rs one trailing comma in the `.args([...])` array literal. None of these changes
  behaviour.

## 2. Required check failed once on the final bytes, and the cause was fixed (test-only)

The first rerun (`receipts/01-check-recovery.log`) failed with exit 101:
`death_after_native_commit_before_ack_keeps_the_whole_commit` read an empty marker, `left: ""`
against `right: "after-commit"`. Cause: a race in the test fixture. The predecessor's
fault hook `hang_here` (store.rs) writes the marker with `fs::write`, which creates the file before
it writes the bytes. The parent waited only for the file to exist and then read its contents. This
test is a predecessor test, not one that attempt #1 added. It passed in all of attempt #1's runs.
Before the fix, 50 further runs (10 full, 40 filtered) all passed (`receipts/06`), so the observed
rate was 1 in 56.

Fix: a `wait_for_content` helper in `tests/recovery_contract.rs` polls until the marker is
non-empty. Both tests that read the marker contents now use it (`death_inside…`, `death_after…`).
Shipping code is unchanged. The new recovery tests from attempt #1 only test the marker for
existence, and at that point their content is already present (`lock`) or is not read, so they need
no change. Patch: `marker-race-fix.patch`. After the fix: 20 full-suite and 40 filtered repeats all
passed (`receipts/19`).

The failed run left behind one `hang-after` child (pid 526). The test panicked before its
`sigkill`. It was killed and the kill is logged (`receipts/21`). pid 97972, from an earlier stage,
is left untouched as before.

## 3. Checks on the final bytes (all exit 0)

| receipt | command | result |
|---|---|---|
| 10 | `cargo test --locked -p pim-ladybug --test recovery_contract` (required: recovery) | 15 passed |
| 11 | `cargo test --locked -p pim-ladybug --test format_admission` (required: safe-open) | 17 passed |
| 12 | `cargo test --locked -p pim-ladybug --test query_write_memory_contract` | 3 passed |
| 13 | `cargo clippy --locked -p pim-ladybug -p pim-owner --all-targets -- -D warnings` | clean |
| 14 | `cargo build --locked -p pim-ladybug -p pim-owner` (no fault-injection) | ok |
| 15 | atomic_store | 14 passed |
| 16 | native_artifact | 11 passed |
| 17 | owner_contract lost-ack test | 1 passed |
| 18 | `cargo check` pim-ladybug/owner/app/regression `--all-targets` | ok |
| 19 | recovery_contract repeats after fix | 0/20 full, 0/40 filtered failures |

`post-change-sha256.txt` was refreshed. Against attempt #1, the only differences are store.rs,
query_write_memory_contract.rs (formatter) and recovery_contract.rs (formatter plus the race fix).

## 4. Post-receipt auto-format accounted for

- This attempt made no edit to a `.rs` file with harness edit/write tools. The test fix was prepared
  in a scratch copy, run through rustfmt there (no change) and copied in with `cp`.
- `receipts/20-rustfmt-fixed-point.log`: all 16 repair files except format_admission.rs pass
  `rustfmt --check`. A later formatter pass therefore cannot change them.
- Remaining exposure: `tests/format_admission.rs` (`1f0200db…`, unchanged since attempt #1) has two
  rustfmt hunks at lines 520 and 528. Each is a one-line closure wrapped into a block. Neither attempt
  formatted it. A future session that touches the file and runs the deferred formatter would change
  its hash, with formatting only. It was left as it is, because reformatting it is outside this retry.

## 5. docs/overview

No change. Attempt #1's rationale still holds: the overview makes no recovery claims, and acceptance
is still blocked. This retry changes only test code.

## Limitations (in addition to attempt #1's)

- The marker race was observed once and is fixed in the tests. The predecessor hook `hang_here` (and
  the new `fault_point`) still write non-atomically. Any future test that reads marker contents has
  to use `wait_for_content`.
- format_admission.rs is not rustfmt-clean (see above).
