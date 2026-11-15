# P4 correction 1 (controller, after independent review)

The independent reviewer accepted P4 with no blockers or majors. I verified 457 passing tests, clean clippy and fmt, and H0 `all` passing. Please make the fixes below. Ownership rules are unchanged, and do not run long background commands. The reviewer's scratch files are in `/tmp/pim-edn-controller-3137c65e/P4/review/`; you may read and run them but not edit them.

1. **Restore race into a new path (`frozen.rs:234-238`).**
   - **Problem:** two concurrent restores of the same instance into an absent path give one `restored` and one generic `conflict`.
   - **Fix:** when `create_new` loses the race, fall back once to `open_existing_waiting` and run the normal step-10 comparison. The loser should get `already_restored` for an identical set, or the right C11.5 code otherwise. Avoid the "empty file: ambiguous" refusal by waiting for initialisation through the existing admission rules.
   - **Test:** two concurrent restores, threads or processes, over several rounds.
2. **Interrupted restore into a new path (`frozen.rs:236-241`).**
   - **Problem:** an interruption leaves an empty valid store at a path that did not exist before.
   - **Preferred fix:** create and fill the store under a sibling temporary name in the same directory, then publish it atomically without overwriting. Use `std::fs::hard_link` to the final name (fails if the name exists), then remove the temporary name; or another no-clobber atomic step. A crash must leave the final path absent or fully restored. Clean up stale temp names only when that is safe.
   - **If this cannot be done safely** with the existing safe-open rules (for example because admission ties identity to the path), do not force it. Report why, and the controller will record a defined crash boundary instead.
   - **Test:** an injected failure before publish leaves the final path absent.
3. **Retry predicate (`admission.rs:169-171`).** `is_admission_race` must not match on a substring that can appear in the store path. Match exactly against the fixed "changed during admission" refusal for that path. Add a test with a path whose directory name contains the phrase.
4. **Git parity with hard floats (`document_p4.rs:803`).** Run the B-10 hard-float instance through the same Git replay parity check.

Then re-run and report, with exit statuses and counts:

- `cargo fmt` on the changed crates, with `--check`;
- `cargo clippy --workspace --all-targets -- -D warnings`;
- `cargo test -p pim-document -p pim-app -p pim-cli -p pim-sqlite -p pim-git -p pim-core`;
- `cargo build --workspace`.

Do not re-run H0 unless you change `pim-sqlite` admission behaviour beyond item 3. If you do, run `scripts/check-h0.sh all` in the **foreground** and report its result. Be concise.
