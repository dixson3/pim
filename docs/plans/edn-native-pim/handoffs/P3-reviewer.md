# P3 independent review: instance documents, document-mode operations and the `pim doc` CLI (pim-pan.4)

You are an **independent, read-only reviewer**, launched through acpx by the plan controller. The implementation worker is idle.

## What to review

The P3 changes in `/Users/james/workspace/dixson3/pim`:

- `crates/pim-document/src/{instance,edit}.rs` and its `lib.rs` wiring;
- `crates/pim-app/src/document/{persist,ops,update,file,surface}.rs`;
- `crates/pim-app/src/document.rs` (P3 parts);
- `crates/pim-app/src/doccmd.rs`, plus the modified `builtins/mod.rs`, `args.rs`, `lib.rs` and `crates/pim-cli/src/main.rs`;
- the tests `crates/pim-app/tests/document_p3.rs`, `crates/pim-cli/tests/doc_cli.rs` and `crates/pim-app/tests/fixtures/s02-instance-issue-plan.edn`.

P1 and P2 are already accepted (`evidence/P1.md`, `evidence/P2.md`). Look at them only where P3 depends on them.

## Rules

- **Read-only:** do not edit, create, stage or delete repository files.
- Scratch work goes only under `/tmp/pim-edn-controller-3137c65e/P3/review/`, using `CARGO_TARGET_DIR` there for scratch crates.
- Running the repository's tests and the built `target/debug/pim` binary against scratch files under that directory is allowed.
- Do not launch agents.

## Normative references

- `docs/plans/edn-native-pim/contracts.md`: C5.2, C5.4, C7, C8.1–C8.6, C10.1–C10.4, C10.6, C11.1, C11.3, C11.6, §G instance grammar, §D;
- `fixture-matrix.md` (every `ready-P3` row);
- `plan.md` (the P3 acceptance);
- the worker brief `handoffs/P3-worker.md`.

## Challenge

1. **History authority.**
   - Does `resume` append verbatim iotas without re-stamping or re-deriving?
   - Do ids, `at`, `by` and lamports survive export, resume and export byte for byte?
   - After resume, is the clock above the maximum lamport, with a fresh replica?
   - Is anything (an alias table, a projection) stored as authority?
2. **Strict reading (C11.3).**
   - Do tampered, truncated, reordered or mis-namespaced files get exactly the specified first code, in the specified check order?
   - Can a crafted file pass validation yet resume into a different state than its events imply? Consider forged digests that stay self-consistent, a crafted `_config` with a different app spec, or a binding to another namespace.
3. **Concurrency and atomicity (C10).**
   - Does the lock cover the whole sequence from read to directory fsync?
   - Is the frontier check correct?
   - Can a stale writer, a symlinked path, a read-only directory or a crash leave a partial or corrupted file?
   - Is the lock file handled safely, and are temp files cleaned only under the lock?
   - Is O-02 a meaningful test, i.e. does it involve real contention?
4. **Operations.**
   - Do claim, close, reopen and set go through app rules?
   - Does `set` refuse reserved keys and alias carriers?
   - Does a refused or no-op operation leave the file bytes unchanged?
   - Is `update` safe: lineage checks, additive only, the right refusals, no silent overwrite or duplication?
   - Does `export_definition` round-trip to an equivalent new instance?
5. **Source `edit` (C8.5).** Is it localized, reparse-verified and protected against stale sources? Can an edit corrupt comments or layout, or diverge from the intended diff?
6. **CLI and surface.**
   - Is the §D mapping onto existing envelope codes consistent with the CLI's conventions (ADR 0012)?
   - Do `--json` envelopes carry `details.diagnostics`?
   - Can the subcommands touch real stores, given that `--store`, `--namespace` and `--app` are refused?
   - Does anything launch a subprocess?
7. **Acceptance.**
   - Is any `ready-P3` row missing or weakly asserted?
   - Is the S-02 golden meaningful?
   - Are the plan P3 acceptance items all demonstrated, including the full walk with close and reopen?
8. **Boundaries.** No `pim-core`, `pim-sqlite`, `pim-git` or persistence-format change, and no `serde_json` feature change.

## Output

List findings, most severe first. For each finding give:

- severity: blocker, major, minor or nit;
- file:line;
- a concrete reproduction;
- the contract clause it breaks;
- a suggested fix.

Then list what you confirmed, and finish with a one-line verdict. Do not pad.
