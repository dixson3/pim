# Journal-authority integration candidate

This candidate is intended for controlled PIM and Momotron integration. Its source corresponds to the accepted `documents-bindings#1` stage of the journal-authority implementation. It is not a declaration that the later performance stage or final production acceptance passed.

The macOS arm64 CLI package passed the accepted installed-package checks. A separate minimal Momotron probe exercised EDN hydration, task claim/submit, fresh-process reopen, freezing into persistent Git-journal/Ladybug stores, and export/reload with matching document summaries, identities and frontiers. That probe took 4.48 seconds with warm caches and single samples; it is not a capacity benchmark.

## Artifact identity

- Version displayed by the CLI: `0.1.0` (the version alone does not uniquely identify this candidate).
- CLI archive SHA-256: `92be3ca6d3ffaa9d9477c39e4582bb6c0577597fcd885a7fc3981f7c23a66a4b`.
- CLI executable SHA-256: `5a68124981f6220c808674f34f8fcee95fdc97288bd7405f3d03ecbbc2115ec9`.
- Native engine: LadybugDB `0.22.3`, unchanged from the accepted implementation pin.

The user installation uses the tested package rather than recompiling unfinished development changes. Native libraries remain beside the actual executable; the user-level `pim` command is a launcher.

## Qualification still outstanding

The later frozen 64 MiB performance workload failed. Complete parity/performance evidence, the full fault campaign, and final independent acceptance remain unfinished. No larger default or supported maximum graph size has been established. Memory/layout profiling is deferred under `pim-6y3`.

The minimal Momotron probe did not prove restart of a resident owner: its shutdown requests found no running owner. Explicit handling of uncertain or committed-pending writes in Momotron also needs qualification (`pim-zss`). A reported write error can require outcome reconciliation; it must not be treated as proof that nothing committed.

Use the [PIM tutorial](tutorial.md) for a verified, small CLI workflow. Its examples use fresh stores and do not migrate existing beads or legacy PIM data.
