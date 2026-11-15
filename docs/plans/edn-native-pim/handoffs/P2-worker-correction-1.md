# P2 correction 1 (controller, after independent review)

The controller verified your report: clippy and fmt are clean, and 216 tests pass across pim-document, pim-app and pim-cli. An independent Opus reviewer accepted P2 with no blockers or majors.

Fix these findings before P3 builds on your API. The probe is at `/tmp/pim-edn-controller-3137c65e/P2/review/probe` (read and run it, but do not edit it). Same ownership rules as before.

1. **`Instance::context()` hazards** (`document.rs:306,314,322`).
   - Replacing `handle.opened` makes `store()` and `into_parts()` panic.
   - Changing `locator.namespace` redirects `ready()`.
   - Replace raw `&mut Context` exposure with a narrow dispatch entry point, for example `Instance::dispatch(|cx| …)` or specific `run_command` / `run_builtin` wrappers.
   - Re-pin the instance namespace and spec at each entry.
   - After the call, verify the backend is still memory and the namespace is unchanged, otherwise return an error.
   - `store()` and `into_parts()` must not panic on a public path.
   - Add tests reproducing both hazards.
2. **One alias space (§L.1, C4.3)** (`document.rs:427-472`).
   - A node and an edge carrying the same alias must give `ambiguous_alias` for lookups of either kind and appear in `ambiguous()`.
   - Add a test using the reviewer's repro (a forged `pim-alias:membership-e1` node label).
3. **`instantiate_into` contract** (`document.rs:553`).
   - Today the whole destination handle is replaced, silently resetting policy, blocking edge types and triggers.
   - Either preserve the destination's configuration, or refuse a destination whose configuration is not the default.
   - Document the chosen behaviour and test it.
4. **Non-string edge `pim-alias` value** (`document.rs:406`).
   - A non-string value under the reserved key must not be silently ignored.
   - Surface it: treat it as a malformed carrier and make it visible through `ambiguous()`, a diagnostic list, or an error on lookup. Choose one, document it and test it.

Then re-run and report, with exit statuses and counts:

- `cargo fmt -p pim-app -p pim-document --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test -p pim-document -p pim-app -p pim-cli`
- `cargo build --workspace`

Include an updated API summary for P3. Be concise.
