# P3 worker prompt — operate on a PIM EDN issue plan and continue safely (pim-pan.4)

You are the **P3 implementation worker**, launched through acpx by the Opus plan-controller `pim-edn-plan-controller`. The controller supervises you synchronously, reviews your diff, runs its own checks and owns all bookkeeping. Work in `/Users/james/workspace/dixson3/pim` (branch `main`). Read `AGENTS.md` first.

**Inherited working tree (uncommitted by design; do not reset, stage or commit):**

- P1: `crates/pim-document/**`, root `Cargo.toml` and `Cargo.lock`.
- P2: the `pim-app` document glue and in-memory dispatch. See `evidence/P2.md` for the exact files and API.
  - Dispatch goes through `Instance::dispatch`/`dispatch_as`/`run_command`/`run_builtin`; there is no raw `context()`.
  - `instantiate_into` takes `&mut Option<Instance>`.
  - `AliasMap::diagnostics()` reports ambiguous and malformed carriers.
  - Also fix the "a edge" message typo in `document.rs`.
- Untracked `.pi/` is unrelated; leave it alone.

Build on this tree and do not rewrite earlier phases. Fix a defect from P1 or P2 minimally, and only if it blocks P3; report any such fix separately.

## Required reading

- `docs/plans/edn-native-pim/plan.md` (P3 and P4), `evidence/P1.md` and `evidence/P2.md` (P3 handoff).
- `contracts.md`. These sections are normative for P3:
  - **C5.2** (`resume`, `update`, `export_instance`, `export_definition`) and **C5.4**;
  - **C7** (one `.edn` instance file; journal authoritative; no sidecar; definition never modified by operations);
  - **C8.1–C8.6** (runtime ops through existing app dispatch; field mutability; new-revision rules; failure atomicity; localized source `edit` with reparse-verified diff and `stale_document`; explicit canonical export only);
  - **C10.1–C10.4, C10.6** (exclusive `std::fs::File::lock` on `<name>.edn.lock` held from read to directory fsync; temp + fsync + rename + directory fsync; `:frontier` revision and `expected_frontier`; `revision_conflict`; `lock_unavailable`; fresh replica per writer session);
  - **C11.1** (instance export format: verbatim iotas as EDN string-keyed maps, per-event digest of `canonical_bytes` excluding `at`, `end` trailer digest including `at`) and **C11.6** (`nonrepresentable_value`);
  - **C11.3**, as far as `resume` must validate what it reads. Reuse the full C11.3 check order; the SQLite restore destination logic is P4.
  - **§G** (`:instance` grammar and the closed instance header: `:id`, `:definition {...}`, `:frontier`);
  - **§D** surface mapping (CLI, Node and Python share one mapping onto existing envelope codes).
- `fixture-matrix.md`: every `ready-P3` row, meaning the F-01 P3 rows and O-01–O-09. Also S-02: P3 generates and pins the real instance file for F-01 after claiming `research`.
- The existing CLI and bindings structure (`crates/pim-cli`, `crates/pim-node`, `crates/pim-py`), plus ADR 0010/0012 for envelope and error-code conventions.

## Deliverable

1. **Instance document** (`pim-document` syntax plus `pim-app` glue):
   - `export_instance(&Instance) -> bytes`: deterministic and canonical. Every `_config` and user-namespace iota is exported verbatim, ordered by stamp, with digests and the trailer.
   - `resume(bytes) -> Instance`: strictly validates the document (C11.3 checks, file-only part), appends the verbatim iotas into a fresh `MemoryJournal` without `Store::apply`, rebuilds, and binds the pinned app from the instance's own `_config` (C6.2 order). It **never** re-stamps or re-derives events. The clock continues above the maximum lamport, under a fresh replica id.
   - `export_definition(&Instance) -> bytes` (`:definition`, no history, no ids). Instantiating its output yields a **new** instance.
   - Number text follows C1.8a/b. Refuse `nonrepresentable_value` on export.
2. **Operations on an instance file (document mode)**, through existing app dispatch over `Opened::Memory`:
   - **Read-only:** `validate`, `inspect`/`show`, `ready`.
   - **Mutating:** `claim`, `close` (complete), `reopen`, prop set/unset (non-reserved), label add/remove, and `update(instance, definition')`, which is an alias-keyed additive diff limited to C8.2. It refuses `structural_removal_unsupported`, `edge_payload_update_unsupported` and `lineage_mismatch`.
   - Every mutating operation follows this sequence:
     1. take the lock;
     2. re-read the file and check `expected_frontier` if given;
     3. resume;
     4. apply through app rules;
     5. export;
     6. write a temp file in the same directory, fsync, rename, then fsync the directory;
     7. release the lock.
   - A failed operation leaves the file bytes unchanged (C8.4).
3. **Source `edit`** on a `:definition` file (C8.5). It patches CST spans only, using the P1 `replace_node_text` primitive and insertion where needed. It reparses and requires the semantic diff to equal the intended diff exactly. It checks the source sha256 (`stale_document`) and writes atomically.
4. **CLI surface:** a bounded subcommand group, for example `pim doc validate|instantiate|show|ready|claim|close|reopen|set|update|edit|export`. Final spelling is your choice, consistent with existing CLI conventions; record it. It emits the existing JSON envelope with the §D mapping and `details.diagnostics`. **No subprocess or agent is launched by parse, instantiate or operations** (O-09).
   - Wire the same `pim-app` functions into the Node and Python bindings only where the existing binding pattern makes this a thin pass-through. If a binding requires a larger design, record it as a P8 gap rather than inventing semantics.
5. **Tests**, deterministic, asserting exact codes and bytes. Cover every `ready-P3` row:
   - the full F-01 walk: load, then ready(research), claim, complete, ready(decide), save, close and reopen. The reopened instance has unchanged ids and history and the same ready set; a new writer uses a new replica.
   - O-01 stale frontier;
   - O-02, two **real concurrent processes** claiming `research`: exactly one succeeds and the file holds exactly one claim;
   - O-03 invalid batch, leaving the file, clock and journal unchanged;
   - O-04 crash injected between the temp write and the rename, after which the last committed file reloads;
   - O-05/O-06 `edit`;
   - O-07/O-08 `update` refusals;
   - O-09 no subprocess.
   - Pin the generated S-02 instance file as a golden fixture under the crate's tests. Also add a resume round trip with `nonrepresentable_value`, a resume of a truncated or tampered file (`partial_document`/`digest_mismatch`), and a CLI-level smoke test of the subcommands.

## Validation you must run and report

- `cargo fmt` on the changed crates, with `--check`. The pre-existing `pim-regression` drift is a known baseline failure.
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test -p pim-document -p pim-app -p pim-cli`
- Binding tests if you changed the bindings, following the repository's existing test commands for `pim-node` and `pim-py`.
- `cargo build --workspace`

## Ownership and prohibitions

- **You may edit:** `crates/pim-app/**`, `crates/pim-document/**`, `crates/pim-cli/**`, and binding crates only for the thin pass-through. Plus the resulting `Cargo` changes.
- **You may not edit:** `pim-core`, `pim-sqlite`, `pim-git` or persistence formats. If such a change is unavoidable, stop and report it first.
- **Do not:**
  - `git add`, commit, stash, reset or push;
  - update beads, plan, log, handoffs or evidence;
  - launch agents or acpx sessions.
- **Not in P3:** SQLite freeze/restore and B-1 metadata (P4); `:app-definition` (P5); process execution or shipping a process app (P6); Momotron (P7). Do not change `serde_json` features (B-10).

## Return format

1. Files changed.
2. API and CLI summary for P4.
3. Commands with exit statuses and test counts.
4. A coverage table mapping each `ready-P3` row to its test and its pass.
5. Interpretations and choices.
6. Residual gaps and P4 notes.
