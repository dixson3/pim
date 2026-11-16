# P8 completeness correction — implement accepted C8.6 before final closure

The interactive coordinator reviewed the final P8 evidence. The operator's instruction remains **complete all planned work**. The evidence explicitly lists **C8.6 canonical definition export as accepted but unimplemented**. Recording this accepted requirement as a residual does not finish it. Reopen P8 (`pim-pan.9`) and the epic for this bounded correction; do not redo other phases.

## Concrete missing behavior and integration points

`contracts.md` C8.6 requires an explicit canonical export (`format` / `export --canonical`), with C1.8 value printing, §L.3 declaration ordering, two-space indentation and one declaration per line. Normal no-op read/write must remain byte-preserving.

Existing operations do not meet this requirement: `DocCommand::Export` in `crates/pim-app/src/doccmd.rs` accepts instances, and `document::export_definition` snapshots a runtime instance. A caller with only a valid definition file cannot canonicalize that definition without instantiation. Implement the direct definition operation.

Delegate to a fresh **Opus 5.5 acpx worker**, then an independent scoped Opus reviewer, with the same synchronous controller supervision and ownership rules. A concrete recommended interface is **`pim doc format DEF [--out F]`**, emitting canonical EDN to stdout or a new output file. Keep source read-only by default and never overwrite an existing file silently. Add the corresponding shared document-facade operation and Node/Python API support so parity does not regress. This is a formatter, not a runtime instantiate/resume/mutation path.

Reuse the resolved `Definition`, `lower::semantic_form` / `semantic_hash` in `crates/pim-document/src/lower.rs`, and existing EDN value printing/export code as appropriate; do not serialize the semantic JSON object as the authoring format. Output stays Lispy EDN declarations. Preserve semantic graph data, namespace, app binding/hash, alias/reference meaning, labels, property values and process scope. Discarding comments/layout is expected ONLY for this explicit operation. Existing localized editing and no-op read/write behavior remain unchanged. Preserve integer-vs-float and negative-zero distinctions; do not route float values through lossy JSON text parsing.

## Acceptance

- A definition file can be formatted directly through the library, CLI, Node and Python without creating an instance, journal events, store, or external side effects.
- Input validation/refusal uses the existing exact diagnostics. Wrong roles and malformed input fail safely, with no partial file output.
- Issue and process fixtures, generic and shorthand forms, labels/references, awkward property keys, nested values and exact numeric cases retain semantic equality. `semantic_hash(input) == semantic_hash(format(input))`.
- Formatting is idempotent; order/indentation match C8.6/§L.3. Reordered semantically equal definitions canonicalize consistently.
- File/stdout behavior and unchanged-input guarantees are tested; existing output files refused; ordinary parser/source edit behavior remains byte-preserving.
- Shared binding parity covers the new operation, including invalid options/roles. Run appropriate focused tests, formatting/clippy, and affected integration checks. Broaden only if changes warrant it.
- An independent scoped reviewer confirms these points and any findings are resolved before closure.

Update `docs/pim-edn` reference/operations/limits/examples, CLI help as needed, contracts.md's P8 reconciliation and evidence/P8.md to reflect delivery instead of accepted-unimplemented. Re-pin and re-check the overview because it pins contracts/evidence. Preserve historic initial qualification results and append the exact new verification evidence; do not claim tests ran on the new tree when they predate the change. Reclose P8/epic only after the correction is verified.

The other recorded limits are not automatically new scope. This instruction specifically addresses the accepted C8.6 omission. Do not claim formatting baseline drift has been fixed: the coordinator verified no diff under `crates/pim-regression`. The coordinator independently ran the current overview check and it passed, resolving the stale initial overview exit-code report.

All prior constraints continue: Opus5.5 verified for every prompt; source uncommitted; plan bookkeeping committed; no push/merge/real-store mutation; preserve all existing work. Keep the status pointer `/tmp/pim-edn-controller-3137c65e/P1/progress.json` accurate. This invocation's runtime is `/tmp/pim-edn-controller-3137c65e/P8-canonical/`; its `exit-code` replaces `approved-P6/exit-code` as the active wrapper marker. Continue until this accepted requirement and final closure are complete.
