# Observe a guarded issue through a disconnect

The terminal viewer prints one JSON frame per poll for a guarded issue, its bound process invocations and its evidence references. The frame includes each run’s hook, status, occurrences and attempt history. The issue’s `effective_status` includes a live claim. In the recorded example the claimed issue has stored status `open` and effective status `in_progress`. [Recorded frames](prototype-trace.json)

Build the release CLI and Python binding from the repository root. The viewer requires Unix file locking, an existing EDN store and its `.edn.lock` file. The demo uses the `acpx` executable on `PATH` (tested with 0.23.0).

```sh
cargo build --release -p pim-cli
uv run crates/pim-py/scripts/build_native.py --release
uv run scripts/test_observe_issue.py > target/observation-trace.json
```

For an existing store, supply its EDN file and issue ID. Namespace defaults are `work` and `reviews`. Omit `--once` for continuous output. Add `--acpx-cwd DIR --acpx-session NAME` to sample the local `acpx codex status` for that session.

```sh
uv run scripts/observe_issue.py "$STORE_FILE" "$ISSUE_ID" --once
```

## What the recorded run showed

The driver created a temporary issue store, claimed an epic, sealed its `design` and `release` hooks, and verified that PIM refused an early close. It cancelled the first `design` invocation and invoked the same hook again with `retry=True`. The guard retained both runs, marked invocation 2 as deciding, and required it to succeed. Within invocation 2 the review task failed and was claimed again with a new attempt ID. The successful `design` and `release` tasks recorded the artifact filename and SHA-256 in their outputs. The issue also carried an artifact reference with the same digest. The driver checked these fields against the bytes of the temporary evidence file.

| Phase | Reader observation |
| --- | --- |
| Invocation and task retries | The `design` guard moved from failed after cancellation to pending after invocation 2. Both run IDs remained visible. The task retry inside invocation 2 retained its failed first attempt. |
| Before the batch | Both viewers showed the same cursor, claimed issue, one cancelled run, two completed runs, satisfied guard and artifact reference. |
| After the first event, while the writer held the lock | The warm viewer reported `writer_busy` and retained its previous cursor and view. A cold viewer returned an empty cursor and view. A separate Rust CLI read with a zero lock timeout returned `db_busy`. |
| Second viewer suspended | With polls withheld for five logical seconds, its last view aged by five seconds and the last ACPX sample expired at the configured threshold. The driver then discarded this viewer. |
| After release | The first viewer saw the updated title and guarded closure together at a new cursor. Its observation age was zero while the ACPX sample remained expired. |
| Reconnect | A new viewer reproduced the first viewer’s entire accepted view and cursor. Fresh live PIM queries of the quiescent store matched that view across both namespaces. An independent hash over the expected batch bytes and absent sidecar matched the cursor. The `--once` terminal entry point also matched. |

**Controlled boundary.** PIM generated the title-update and guarded-close batch on a byte-identical copy of the temporary store. The driver appended the resulting 1,021-byte command to the test store under its exclusive EDN lock, flushed and synced its first 472 bytes, then polled with the second event still unwritten. It appended and synced the remainder before releasing the lock. This exercises visibility of an actual PIM command at a deterministic byte boundary using a test writer. The native append path, crashes and owner-backed publication/application gaps were outside this experiment. Run IDs, timestamps and content hashes vary on each execution. [Test driver](../../scripts/test_observe_issue.py)

**Cursor and consistency.** The viewer holds a nonblocking shared lock across hashing and projection. It opens the graph through `offline:` and issues only reads. Its SHA-256 equality token covers the bytes of the main file and optional sidecar, framing each with presence and length. Compaction or physical re-encoding can change the token even when visible state is identical. The token has no sequence, event history or resume offset. Reconnection rebuilds the current view. File hashing and the separate projection calls cost time under the shared lock and can delay a writer. The observed atomicity applies to writers honoring this lock on the tested local filesystem. [Viewer](../../scripts/observe_issue.py)

**Age, liveness and progress.** `observer_age_s` measures time since the last successful graph poll, including a poll that found an unchanged cursor. `acpx_status` preserves the last successful ACPX report, and `acpx_sample_age_s` plus `heartbeat` describe its freshness. The demo sampled a private session name in a disposable working directory and received `no-session`. It used an injected monotonic clock to test expiry exactly at five seconds. This is a viewer-local status-sample TTL. It does not establish a worker lease or prove that a running worker is making progress. Accepted progress comes from PIM’s issue, guard, run, attempt and evidence records. The demo exercised expiry without starting a live agent or sending a prompt.
