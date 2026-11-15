# P1 reviewer re-check (read-only)

The implementation worker addressed your findings 1–9. Its claims:

- placeholder and cascade fixes;
- refused edges still resolve their endpoints;
- only collection frames count toward depth, with a separate `#_`/tag prefix bound of 128;
- `validate()` emits a Warning (`role_mismatch`) for unchecked roles;
- a scope index, with a linear-scaling ratio test;
- the fuzz classifier is rule-based;
- a syntax-only pre-scan plus a compact CST arena (hostile peak RSS 19–151 MB for non-PIM input, ~0.9 GB for a 16 MiB valid document with 337k diagnostics);
- app names ending in `.toml`/`.edn`/`.pim` are refused as locators;
- `replace_node_text` checks token boundaries.

The controller verified: 73 tests pass, clippy exits 0, `pim-document` is fmt-clean and the workspace builds.

Same rules as before: read-only, with scratch files only under `/tmp/pim-edn-controller-3137c65e/resume/review/`. Re-run your repro probes against the current tree and confirm or refute each fix. Check in particular that the CST rewrite did not break losslessness, spans or the edit primitive, and that no expected fixture diagnostic changed. Report only:

- any finding that remains or regressed;
- any new blocker or major defect introduced by the rewrite;
- a one-line verdict.

Keep it short.
