# Issue 70 implementation record

The plan uses the existing #71 changes in this checkout. Fresh implicit stores use inline EDN at `<git-common-dir>/pim/store.edn` or `<cwd>/.pim/store.edn`. An entry at the old Ladybug location takes precedence during discovery, including when both stores exist. Explicit and configured locators still win. Outside Git, plain `init` records a project-relative URI. Worktrees rediscover the Git common directory. The change to unqualified opens advances `pim-plan-contract` to version 3.

The rebuilt CLI passed the harness smoke test. The three cross-process discovery regressions passed for outside-Git initialization and reopen, an existing Ladybug store with and without a sibling EDN file, and reads and writes across linked worktrees. A cross-client check initialized an implicit Git store with the CLI, wrote a task through Node and read its ID through Python.

## Verification

- All 156 CLI tests, 54 Python tests and four JavaScript tests passed. The eight executable tutorials and calculator demo passed.
- Rust workspace tests ran by package. Three Ladybug owner startup checks timed out in the broader runs. All three passed individually, and all 17 owner contract and nine affected native binding tests passed in their full test binaries with a soft file-descriptor limit of 1,024.
- After sharing the resolved-store constructors, the store unit tests, cross-process regression, CLI capability and initialization tests, and final binding checks passed. Workspace formatting, Clippy with warnings as errors and `git diff --check` passed.
