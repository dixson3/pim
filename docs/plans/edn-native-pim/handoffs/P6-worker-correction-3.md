# P6 correction 3 (controller; the reviewer re-check accepted P6, and these minors close it)

The scratch repros are in `/tmp/pim-edn-controller-3137c65e/P6/review/` (`re1`, `re2`, `re3`). The same rules apply as before.

1. **Digest coverage** (`pim-document/src/process.rs:215`).
   - Hash every element prop except the reserved stamps (`app`, `app_hash`), the alias carriers, and runtime-only props.
   - At minimum, include everything that goes into the executor packet: `params`, `outputs`, `title` and `description`.
   - Add a test: a mid-run edit of `params` must be refused through the digest. The `doc update` and `doc set` guards from item 3 are the first line of defence.
2. **Historical read fidelity** (`process.rs:544, 901`).
   - For a completed run whose definition has changed, do not report today's element props or `max_cycles`.
   - Either snapshot the definition-derived fields on each occurrence at `start`, or omit those fields in historical mode and mark them as such.
   - Prefer the snapshot if it is cheap.
   - Add a test using the `re3` case.
3. **Guard symmetry** (`document/ops.rs:158`).
   - After the apply, `doc set` (and `doc --frozen set`) must call `check_running_runs` and roll back if it refuses.
   - Apply the same check in the generic `guard_generic` path for writes to definition element nodes and `sequence-flow`/`element-of` edges of a process that has a running run.
   - Add tests for `doc set` and for a generic `node update` while a run is in progress.
4. **No code change for the low-level `Store` facade bypass** (`pim-node/src/facade.rs:80`, `pim-py/src/lib.rs:161-163`). Add one sentence to both READMEs and the facade doc comment: the low-level facade is an unvalidated raw path (as with #47), and run state written through it is not guarded.

Re-run and report concisely, with exit statuses and counts, all of the following:

- fmt
- clippy
- `cargo test -p pim-document -p pim-app -p pim-cli -p pim-node -p pim-py`
- the Python tests
- `scripts/doc-parity.sh`
