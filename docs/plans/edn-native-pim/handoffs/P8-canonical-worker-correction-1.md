# C8.6 correction 1 (controller, after scoped review)

The reviewer accepted C8.6, with minor findings. Please fix all of the following. The same rules apply as before: work in the foreground, make no commits, and leave the docs and bookkeeping alone.

1. **Round-trip guard** (`format.rs:243-246`). Also require that the header `:id` and `:doc` of the reparsed output equal the input's. If they differ, return `nonrepresentable_value`. Add a test.
2. **Missing parent directory for `--out`** (`file.rs:256`). Map `NotFound` to a classified error that names the `--out` path, for example `not_found: <out>: parent directory does not exist`. Add a test.
3. **Temp-file prefix** (`file.rs:258-274`). Give the `format` writer its own temp prefix (for example `.<name>.fmt-tmp-`), so the instance writer's `clean_temps` cannot remove it. Document the possible leftover after a crash.
4. **Parity guard.** In `doc-parity.sh`, assert that each side's raw `format.bad-option` message mentions the rejected argument before masking it.
5. **Help order.** Move the `Format` variant next to `Export`, so that the Commands list and the summary agree.

Re-run and report concisely:

- fmt (changed crates)
- clippy
- `cargo test -p pim-document -p pim-app -p pim-cli -p pim-node -p pim-py`
- the Python tests
- `npm --prefix crates/pim-node run build`
- `scripts/doc-parity.sh`
- `scripts/binding-parity.sh`
