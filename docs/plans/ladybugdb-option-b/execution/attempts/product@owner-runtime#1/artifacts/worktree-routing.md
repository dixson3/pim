# Store routing: explicit locators, Git common directory and isolation

Source: `crates/pim-owner/src/locate.rs`. Evidence: `owner_contract::linked_worktrees_share_the_common_store_and_isolation_is_explicit` and `aliases_reach_one_owner_copies_and_moves_are_refused_until_reconciled`.

| locator | resolves to | `how` |
|---|---|---|
| `--store-dir PATH` (explicit; wins) | `PATH`. A relative path is taken from `--cwd` or the process cwd. An existing path is canonicalized; for an absent store the parent is canonicalized | `explicit` |
| default (project discovery from cwd) | `<git common dir>/pim/store`. Every linked worktree, and any subdirectory, of the same repository shares it | `git-common` |
| `--isolated` | `<the worktree's own git dir>/pim/isolated-store`. For a linked worktree this is `.git/worktrees/<name>/pim/isolated-store`; for the main checkout it is `.git/pim/isolated-store`. It is always distinct from the shared store | `git-isolated` |
| outside any Git repository, no explicit path | refused (`invalid_args`): pass an explicit store directory | — |

- Discovery uses `gix::discover` (no `git` subprocess or PATH dependency), then the repository's `common_dir()` / `git_dir()`, canonicalized.
- The store lives inside the Git metadata directory, so it is never committed and never appears in any worktree's checkout.
- After resolution the **canonical** store directory identifies the store everywhere: the socket name (sha256 of the canonical path), the endpoint, locks and claims. Locking is never scoped by branch, repository basename or a fixed port.
- Locate/routing creates nothing. `pim owner init` creates a store at the resolved location using no-clobber publication; it never adopts or overwrites an existing path.

## Verified in owner_contract (real `git init` + `git worktree add`)
- `locate` from the main checkout, the linked worktree and a nested subdirectory of the worktree → the same `<main>/.git/pim/store`.
- The store is created from the linked worktree. A write there is visible from the main checkout and the subdirectory, through the same owner (same generation).
- `--isolated` from the worktree → `.git/worktrees/wt/pim/isolated-store`, with a different owner and its own data. Its writes are not visible in the shared store, and shared data is not visible in it.
- A second repository resolves to a different store. A plain directory outside Git is refused.
- Aliases (a symlink to the store, a path with `..`) reach the same owner generation. Copies are refused with `duplicate_identity` and moves with `store_relocated`, both with bytes unchanged. A move is accepted only after explicit `reconcile`, and the envelope/identity bytes are unchanged afterwards.

## Not yet done (later steps)
- The pim CLI/app default locator still uses ADR 0006 (Git-first: `git:<worktree>`) and the SQLite fallback. Switching implicit project-local stores to this Ladybug routing is staged for app-documents / defaults-retirement, as the plan requires.
