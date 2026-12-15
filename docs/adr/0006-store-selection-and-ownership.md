# 0006 — Store selection and ownership

**Locators.** An `edn:PATH` locator selects a journaled EDN file. `ladybug:DIR` selects a persistent PIM store directory; for example, `--store ladybug:/tmp/team-pim`. Clients can share that directory and select their namespaces independently. `ladybug-memory:` is a process-local store with no owner. `offline:PATH` opens an export, an EDN store file or a Ladybug store directory as a private, read-only replay (ADR 0020). No other scheme is accepted. A `file:` DSN locates an EDN document for app or graph interchange and is not a store. [File DSN syntax](../pim-edn/README.md#file-dsns-and-graph-interchange)

**Selection.** The store comes from `--store`, then the `store` field of the nearest `.pim/pim.json` found by searching upward, then discovery. Inside Git, discovery selects `edn:<git-common-dir>/pim/store.edn`, shared by all worktrees. Outside Git it selects `edn:<cwd>/.pim/store.edn`. In either location the old default Ladybug path (`store` beside `store.edn`) wins whenever it exists, including when both exist. A damaged Ladybug store surfaces an error on open. The namespace comes from `--namespace`, then `default_namespace` in the config, then the store's own default recorded in `_config`. The writer identity comes from `--replica`, then `replica`, then `local`. There is no user-level config and no environment variable for the store or namespace; `PIM_ACTOR` sets only the CLI's actor. For implicit selection outside Git, `pim init` records `edn:.pim/store.edn` for the new default or `ladybug:.pim/store` for the existing Ladybug directory. Implicit initialization in Git leaves the shared worktree location to discovery. An explicit persistent `--store` is recorded as supplied. A configured `store` is reused as written. [Configuration and CLI examples](../../README.md)

Namespace names match `[A-Za-z0-9._-]+`, without a leading `.` or a trailing `.lock`; `pim_app::config::validate_namespace_name` reports "is not a valid namespace name".

**Ownership.** One owner process serves a persistent Ladybug store, and concurrent local clients connect to it; it coordinates commands and reads. Independent stores have independent owners. A client starts the owner on demand from a deliberately located executable, never from `PATH`: the CLI runs `pim owner serve`, and a binding runs the `pim-owner` bundled with it after checking its identity. The owner exits after an idle timeout, on `pim owner stop`, or on SIGTERM. Its sockets live under `/tmp/pim-owner-<uid>` and its identity claims under `~/.local/state/pim/owner`, overridable with `PIM_OWNER_RUNTIME_DIR` and `PIM_OWNER_STATE_DIR`. A copied store keeps the original's identity and is refused while the original holds it; a moved store needs `pim owner reconcile` (ADR 0020). `ladybug-memory:` and `offline:` have no owner. [Owner implementation](../../crates/pim-owner/src/owner.rs)

**Ladybug layout.** A store directory holds `pim-journal-store.json` (the store envelope), `journal/` (the command journal, the authority), `native/` (the Ladybug graph derived from it), `owner/` (locks, the endpoint and the owner log) and, after a rebuild, `native-evidence/`. Back up the journal; `native/` can be rebuilt from it with `pim owner maintenance --action rebuild`, and `pim owner backup` and `restore-backup` copy a store as a whole. [Journal contract](0001-journal-and-identity.md)

## Retired formats

**`git:` journal backend (removed 2026-11-22).** That backend kept per-namespace journals under `refs/pim/<ns>/wal` in a Git repository, with snapshots and push/pull namespace sync, in the `pim-git` crate. None of it remains.

- `--store git:PATH` and `"store": "git:..."` are refused with `unsupported` before the store location is touched. The CLI has already read `.pim/pim.json` by then; nothing at the target is opened or created. There is no fallback. The Node and Python bindings refuse a `git:` locator the same way.
- If the enclosing repository holds refs under `refs/pim/*` and neither default store path exists, discovery refuses with `unsupported`. Select a separate store with `--store edn:PATH`, `--store ladybug:PATH` or a `store` setting. The refs are detected read-only and never read as data, rewritten or removed. There is no migration tool.
- The private command journal of a store (`<store>/journal/`, a bare Git repository holding `refs/pim/authority`) is part of the Ladybug store, not the retired backend.

**Native-authoritative stores (removed 2026-11-22).** See ADR 0001. Such a store is refused with `unsupported` and left untouched.

**`.pim/pim.db`.** Discovery refuses when `<cwd>/.pim/pim.db` exists, the file of an earlier embedded store.

Both removals are part of consumer contract version 2 (ADR 0020).

## Amendment (2026-12-10): the `edn:` locator

`edn:PATH` selects a store kept in the EDN file `PATH` (ADR 0021). It is accepted by `--store` and by the `store` field of `.pim/pim.json`, with the same relative-path rules as `ladybug:`. Contract 3 makes EDN the discovery default for new stores. `pim init --store edn:PATH` writes `.pim/pim.json` as for any explicit store.

**Files.** `NAME.edn` is the store file and holds the journal. `NAME-log.edn` is an optional sidecar log. `NAME.edn.lock` is the advisory lock file; it is created on first use and never deleted. A store file may not be named `*-log.edn`. The sidecar and lock paths come from the canonical path of the store file, so a symlink to a store shares its lock.

**No owner.** Writers serialize on the local advisory lock `NAME.edn.lock`. Read-only opens share the lock. High-level Python and Node EDN handles open per call, so an idle handle leaves the store available. A call waits up to 10 seconds in total for the lock before `db_busy`. `PIM_EDN_LOCK_TIMEOUT_MS`, the CLI flag `--lock-timeout-ms` and the bindings' lock-wait options change that wait ([lock waits](0021-edn-file-stores.md#amendment-for-the-lock-wait-option-issue-74)). `offline:PATH` reads a snapshot without creating a lock file. ADR 0021 describes how a gate handles concurrent changes during a child command.

**Creation.** A missing store file is created by the same commands that create a `ladybug:` store: `pim init`, `pim app import`, `pim namespace create` and a binding handle opened with `create`. Any other command on a missing file is `not_found` and creates nothing, not even the lock file. `graph import` with a fresh `edn:` destination restores an EDN archive or converts a Ladybug export.

**Options.** New EDN stores journal inline by default. `--sidecar-log` and `--compress-on-close` apply to `edn:` stores only and are refused with `unsupported` on any other backend. `pim compress` is likewise `edn:` only. [EDN store backend](../../crates/pim-app/src/edn.rs) · [Locator parser](../../crates/pim-app/src/store.rs)

## Amendment (2026-12-13): a build without the LadybugDB engine (issue #91)

`pim-app` and `pim-embed` have a Cargo feature `ladybug`, on by default, that carries the LadybugDB engine, the owner client and the Git library. The `pim` CLI and the Node and Python bindings always build with it, so they serve every store described above. A Rust program can build `pim-embed` with `default-features = false`; that build has none of the three (ADR 0010).

| Store | Full build | Build without the engine |
| :-- | :-- | :-- |
| `edn:PATH` | yes | yes |
| `offline:PATH` of an EDN store file or EDN archive | yes | yes |
| `offline:PATH` of a Ladybug export or store directory | yes | `unsupported` |
| `ladybug:DIR`, `ladybug-memory:` | yes | `unsupported` |

**Refusals.** The build without the engine still parses `ladybug:` and `ladybug-memory:` URIs. Opening one returns `unsupported`; the message names the store and says the build has no Ladybug engine. Nothing is created at the path. The same refusal covers every operation that needs the engine or an owner: `graph export`, `graph import` and `--fork` that read or write a Ladybug backup, including an import of one into an `edn:` store, and every frozen-instance document operation (`doc freeze`, `doc restore` and each `--frozen` form). Such a build cannot decode a Ladybug backup, so it refuses with `unsupported` every file that is neither an EDN archive nor an EDN store file, including a malformed or empty one. The `pim owner` subcommands and the bundled-owner lookup are absent from its `pim-embed` API (ADR 0010).

**Discovery.** The full build finds the Git common directory through the Git library, which this build does not have. Two builds must never choose different default stores in one repository, so this build refuses discovery with `unsupported` whenever it may be inside Git. It checks the directory and every ancestor, along both the path as given and the path with symlinks resolved. It refuses when one of them contains an entry named `.git` or `HEAD`. A `.git` entry is a directory, or the file of a linked worktree or submodule. A `HEAD` entry marks a bare repository or the inside of a Git directory, but a stray file named `HEAD` outside any repository causes the same refusal. The message names the entry it found and says that the entry suggests the directory may be inside a Git repository. It tells the user to name the store with `--store edn:PATH` or in `.pim/pim.json`. Outside Git it selects `edn:<cwd>/.pim/store.edn`, as the full build does, and refuses with `unsupported` when the Ladybug path `<cwd>/.pim/store` exists. It never falls back to `<cwd>/.pim` inside a Git repository.

**Retired formats.** This build has no detection of `refs/pim/*` data of the retired `git:` backend. Discovery inside any Git repository is already refused as above, so a repository holding such data gets that refusal instead of the retired-backend guidance. A `git:` URI is still refused before any I/O, and the message recommends only `edn:PATH`. [Locator and discovery](../../crates/pim-app/src/store.rs) · [Tests without the engine](../../crates/pim-app/tests/no_engine.rs)
