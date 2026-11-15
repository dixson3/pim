# P3 correction 1 (controller, after independent review)

I verified your report: 244 tests pass, clippy and fmt are clean, and a hands-on CLI walk behaved correctly. The independent reviewer accepted P3, **conditional on F1**.

Fix the items below. Ownership rules are unchanged. The reviewer's scratch probes are under `/tmp/pim-edn-controller-3137c65e/P3/review/` (read and run only).

## Controller design decision (F1 + F4, also settling B-1)

Record definition lineage **in the journal**, as optional props on the existing `_config` `binding` node, so it is digest-protected and survives freezing. Do **not** add a `_config` kind or change `config_spec`; the built-in `binding` kind admits extra props.

The props, all set at instantiate:

| Prop | Content |
| :-- | :-- |
| `document_instance_id` | instance id |
| `document_definition_id` | definition `:id`, or null |
| `document_semantic_sha256` | semantic hash |
| `document_source_sha256` | source hash |
| `document_source` | source name, or null |
| `document_definition` | the last-applied **semantic form**, as the JSON value from §L.5 |

- Each successful `update` writes `Set`s on the binding node for these props, in the **same batch/commit** as the graph changes.
  - `Store::apply` is single-namespace, and these props live in `_config`, which is a different namespace from the user graph.
  - Use the private-store publish pattern: apply both on the in-memory instance, then commit by writing the file once.
  - On any error, discard the in-memory result.
- The instance header `:id` and `:definition {...}` become a **view** of these journal props.
  - Export prints them from the journal.
  - Read requires the header to equal the journal-derived values, and reports `digest_mismatch` (step 7) on mismatch.
  - A forged header string can then no longer change identity or defeat `lineage_mismatch`.
- If any existing code path rejects or misreads extra binding props, stop and report. Do not work around it.
- Update the S-02 golden and the P2/P3 tests deliberately, and explain each change.

## Fixes

1. **F1 (major): three-way `update`.** Diff the new definition against the **previous authored definition** (`document_definition`), not against live values.
   - **Author changed, live value equals the old authored value:** write the change.
   - **Author unchanged:** write nothing, whatever the runtime value is.
   - **Author changed, live value differs from both:** refuse with `revision_conflict`, naming the alias and prop, and change nothing.
   - **Labels:** apply the same rule to labels added or removed by the author.
   - Add tests:
     - a runtime `set` followed by `update` with the same definition writes nothing (`iotas:0`, file unchanged);
     - an author change applies;
     - an author change against a runtime-modified value gives a conflict.
2. **F2: symlinks.** Canonicalize the instance path once, before computing the lock path, the temp directory and the rename target. Two links to the same target must share one lock. Test with a symlink.
3. **F3: no-op writes.**
   - Decide whether to write from the change set ("frontier changed or journal-derived header changed"), never from byte comparison.
   - A no-op operation on a valid but non-canonical file leaves its bytes unchanged.
   - Explicit `pim doc export` remains the canonical rewrite.
   - Add a test.
4. **F6.** Put `rule` (and `diagnostics` where available) into `details` for passed-through `appspec_violation` and `conflict` errors in the `pim doc` envelope, without changing other CLI verbs.
5. **F8.**
   - Make the byte-truncation assertions in `resume_refuses_truncated_and_tampered_documents` assert exact codes.
   - Document the `export_definition` closed-status equivalence in code comments.
6. **F5 and F7:** no code change. Confirm in your report the exact mapping table and the step-7 frontier and header check, for the evidence.

## Then re-run and report

Report the exit status and test count for each:

- fmt on the changed crates;
- `cargo clippy --workspace --all-targets -- -D warnings`;
- `cargo test -p pim-document -p pim-app -p pim-cli`;
- `cargo build --workspace`.

Also give the files changed, each fix with its tests, and the golden-file changes. Be concise.
