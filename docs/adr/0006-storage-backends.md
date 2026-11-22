# 0006 — Store selection and ownership

A `ladybug:` locator selects a persistent PIM store directory. For example, `--store ladybug:/tmp/team-pim` selects the store at `/tmp/team-pim`. Clients can share that directory and select their namespaces independently. A `file:` DSN locates an EDN document for app or graph interchange. [File DSN syntax](../pim-edn/README.md#file-dsns-and-graph-interchange)

The CLI searches upward for `.pim/pim.json`. Its `store`, `default_namespace` and `replica` fields control store selection, the default namespace and the writer identity. A project can keep the store alongside its files or point multiple projects at a shared directory. [Configuration and CLI examples](../../README.md)

One owner serves a persistent Ladybug store. Concurrent local clients connect to that owner, which coordinates commands and reads. Independent stores have independent owners. The directory contains the store envelope, command journal and native materialization. Preserve the journal when backing up or rebuilding a store. [Owner implementation](../../crates/pim-owner/src/owner.rs) · [Journal contract](0001-journal-is-truth.md)

## Amendment (2026-11-22): `git:` journal backend retired

The `git:` journal backend and its `pim-git` crate have been removed. That backend kept per-namespace journals under `refs/pim/<ns>/wal` in a Git repository, with snapshots and push/pull namespace sync. None of it remains.

- `--store git:PATH` and `"store": "git:..."` in `.pim/pim.json` are refused with `unsupported` before any filesystem access. There is no fallback to another store. The Node and Python bindings refuse a `git:` locator the same way.
- The supported locators are `ladybug:DIR`, `ladybug-memory:` and `offline:PATH`. The capability manifest's `backends` no longer lists `git`.
- Git still determines the default location. Inside a Git repository, discovery selects `ladybug:<git-common-dir>/pim/store`, shared by all worktrees. Outside Git it selects `ladybug:<cwd>/.pim/store`.
- If the enclosing repository holds refs under `refs/pim/*` and no LadybugDB store exists yet, implicit discovery refuses with `unsupported` and asks for `--store ladybug:PATH` or a `store` setting. The refs are detected read-only. PIM never reads them as data, rewrites or removes them. There is no migration tool.
- The private command journal of a journal-authority store (`<store>/journal/`, a bare Git repository holding `refs/pim/authority`) is part of the Ladybug store, not the retired backend. It now lives in `pim-ladybug` (`pim_ladybug::command_journal`). [Command journal](../../crates/pim-ladybug/src/command_journal.rs)
- Namespace names still match `[A-Za-z0-9._-]+`, without a leading `.` or a trailing `.lock`. `pim_app::config::validate_namespace_name` enforces the rule and reports "is not a valid namespace name".
