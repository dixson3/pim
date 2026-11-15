# P3 reviewer re-check (read-only)

The worker addressed your findings. Its claims:

- **F1 / F4 (lineage):** the definition lineage is now recorded in the journal as optional props on the `_config` `binding` node (`document_instance_id`, `document_definition_id`, `document_semantic_sha256`, `document_source_sha256`, `document_source`, and `document_definition`, which holds the last-applied semantic form). It is written at instantiate via a new `config::bind_with`, and `config_spec` is unchanged.
- **Header:** the header is a journal-derived view. A forged header gives `digest_mismatch` at step 7, and a journal with no lineage record gives `incomplete_closure` at step 9.
- **`update`:** it is now a three-way diff against `document_definition`. An unchanged author writes nothing, an author change is applied when the live value equals the old authored value, and an author change against a different live value gives `revision_conflict`. Labels and status follow the same rule, and lineage `Set`s are written in the same commit.
- **F2:** paths are canonicalized, so symlinks share one lock.
- **F3:** a write happens only when the frontier or the header changed.
- **F6:** `details` now include `rule` and `diagnostics`.
- **F8:** exact truncation codes are asserted.

The controller verified that the tests pass (251), along with clippy and fmt.

Rules are as before: read-only, with scratch files only under `/tmp/pim-edn-controller-3137c65e/P3/review/`. Re-run your probes and challenge the new design in particular:

- Can `update` still overwrite runtime facts?
- Is the three-way rule correct for status, labels and unset values?
- Is the update commit atomic across the `_config` and user namespaces at file level?
- Can lineage be forged or lost on export, resume or re-export?
- Does `bind_with` change any existing `bind` behaviour?
- Does the symlink fix hold?

Report only remaining or new findings (severity, file:line, repro), then give a one-line verdict.
