# Issue 70 implementation record

The plan uses the existing #71 changes in this checkout. Fresh implicit stores use inline EDN at `<git-common-dir>/pim/store.edn` or `<cwd>/.pim/store.edn`. An entry at the old Ladybug location takes precedence during discovery, including when both stores exist. Explicit and configured locators still win. Outside Git, plain `init` records a project-relative URI. Worktrees rediscover the Git common directory. The change to unqualified opens advances `pim-plan-contract` to version 3.

The rebuilt CLI passed the harness smoke test. The three cross-process discovery regressions passed for outside-Git initialization and reopen, an existing Ladybug store with and without a sibling EDN file, and reads and writes across linked worktrees.
