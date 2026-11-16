# pim-68y correction 1 (controller, after independent review)

The reviewer approves the change, with one major finding to fix first. My own qualification on your tree matched yours:

- 638 tests
- clippy
- 33 Python tests
- doc parity (44) and binding parity (15)
- H0 `all`, with 0 mismatches
- oracle-mapping
- 58 PIM-backed Momotron tests on the rebuilt wheel

Fix the items below. Ownership is unchanged, so do not edit `docs/**` in this turn. Run everything in the foreground and do not commit.

1. **Major: a refused `init` still imports the spec** (`crates/pim-app/src/init.rs:184` imports before the conflict check at `:194`).
   - **Repro:**
     1. In a temp store, run `pim init --app apps/compat/issue.toml`.
     2. Run `pim init --app issue`. It is correctly refused with `conflict`.
     3. `pim app list` now shows two `issue` specs, and the name lookups in `app bind` / `app export` now pick the new one.
   - **Fix:** without `--force`, compute the hash of the text that would be imported and check it against the existing binding *before* importing. A refused `init` must write nothing.
   - **Test:** after the refused `init` there is exactly one spec, and the journal is unchanged. Extend `init_cli.rs:233`.
   - If `--force` semantics need care, keep the existing `--force` behaviour and document it.
2. **Minor: the re-pin rule in `tests/regression/check-oracle-mapping.py:116` is too broad.** Limit it to exactly the four fresh-init assertions (`I1.effective-spec`, `I1.cli-effective-spec`, `G1.cli-effective-spec`, `P1.cli-effective-spec`) and to their hash leaves. A stored historical hash must not be re-pinnable through this rule. Re-run the script; it must exit 0.
3. **Minor: `apps/README.md` should say how to recover an old hash.** A definition pinned to a historical raw-TOML hash (for example `:app_hash "6756…"`) fails with `app_hash_mismatch` against the defaults. Recovery is `--app-file apps/compat/issue.toml`, or the original TOML. Existing stores and instances carry their own bytes and are unaffected.
4. **Nit: attribution.** The canonical EDN has no comments, so state in `apps/README.md` that the bundled EDN files are MIT, © James Dixson, as covered by the repository `LICENSE`, and that the design notes are kept in `apps/compat/`. Keep the "file equals canonical export" fixpoint.

Then re-run and report, with exit statuses and counts:

- fmt on the changed crates
- clippy
- `cargo test --no-fail-fast --workspace --exclude pim-regression`
- the `check-oracle-mapping.py` script
- `scripts/check-h0.sh all`, in the foreground, only if you changed the regression harness or oracles; otherwise state that you did not run it

Keep the report concise.
