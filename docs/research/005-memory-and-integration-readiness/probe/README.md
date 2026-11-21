# Controlled Momotron consumer probe

Result: **PASS for the minimal consumer lifecycle; persistent live-owner restart is not established.** This is controlled integration readiness, not production or final acceptance. No product, installed skill, package, real store, or existing plan was modified.

Reproduce with:

```sh
uv run /Users/james/workspace/dixson3/pim/docs/research/005-memory-and-integration-readiness/probe/probe.py
```

The script creates a new disposable project under `/Users/james/.local/state/pim/integration-candidates/journal-authority-16c69e269889/probe/`. It invokes `uv run /Users/james/.agents/skills/momotron/scripts/momotron.py pim ...`, explicitly selects the pinned wheel with `MOMOTRON_PIM_SITE`, and uses no build flag. `PYTHONPATH` exposes the same pinned site's dependencies. Owner state and Momotron configuration are isolated under the disposable project; the socket runtime is a private `/tmp/pim-probe-*` directory to satisfy macOS's socket path limit. Bytecode writes are disabled.

Final evidence: `run-ba4a3de1/results.json` (pass), `run-ba4a3de1/commands.json` (exact argv, cwd, wall times and return codes), and per-operation `.stdout` / `.stderr`. Disposable project: `/Users/james/.local/state/pim/integration-candidates/journal-authority-16c69e269889/probe/run-ba4a3de1`. Every subprocess is bounded to 60 seconds; execution has a 540-second budget. Final run took 4.477 seconds. All execution runs together were well below 600 seconds. Setup failures and their logs remain preserved.

## Storage routes and evidence

1. **Document route:** Momotron initializes `plan.inst.edn` and a two-task `processes/two-task.inst.edn`, then calls the binding's `doc_*` API. The first task is claimed, reopened in a fresh CLI process with the same attempt and run identities, and submitted. This exercises EDN-file hydration into transient document/native state and persistence in EDN files. It is not evidence of durable native owner reopen.
2. **Persistent frozen route:** After task one, Momotron freezes both instances into `plan.db/` and `processes/two-task.db/`. These are directories containing `journal/pim-command-journal.json` and `native/pim-store.json`, not SQLite files despite Momotron's stale SQLite wording. Momotron sets `mode: frozen` and uses the same native document API with `frozen=True`. Task two is claimed and submitted in this mode; the process and plan finish. Fresh CLI status reports the plan closed, both tasks succeeded, and no orphan or abandoned runs. Thus real Momotron persisted mutation and fresh-process reopen of Git-journal/Ladybug frozen stores passed.
3. **Owner boundary limit:** The frozen API encountered owner-runtime validation when the initial socket path was too long, but all explicit orderly `owner stop --store-dir ...` calls in the final run reported `was_running: false`; final owner status reported `stopped`, and the isolated state directory had no files. The probe does not establish a resident owner lifecycle or restart of a live owner. Do not label the status timing as proven live-owner stop/restart. Long-lived owner-served operation remains unverified.
4. **Export/reload:** Momotron has no export verb. The packaged native CLI exported both frozen stores as instance EDN and loaded them with `pim doc show`. The script asserts exact equality of each exported/reloaded summary and the corresponding frozen summary, including node identities, event count, frontier, instance identity and definition. This is native document reload, not full authority-backup restoration or a second native store with duplicated identity.

## Final-run wall times

Each row is one observation (n=1); the two export/reload rows are distinct plan and process operations, not repeated benchmark samples. Times include CLI/uv/Python startup. OS, loader, package and uv caches were not flushed; prior setup runs warmed caches. No percentile or scalability inference is justified.

| Operation | Route | Seconds |
| --- | --- | ---: |
| Binding load | Pinned wheel via Momotron | 0.209 |
| Initialize plan + process | EDN hydration | 0.217 |
| Ready | EDN | 0.176 |
| Claim task one | EDN | 0.224 |
| Reopen status | EDN, fresh process | 0.170 |
| Resume same attempt | EDN, fresh process | 0.176 |
| Submit task one | EDN | 0.186 |
| Freeze plan + process | Persistent journal/Ladybug directories | 0.992 |
| Frozen reopen status | Persistent frozen | 0.240 |
| Claim task two | Persistent frozen | 0.405 |
| Submit task two | Persistent frozen | 0.350 |
| Finish process and close plan | Persistent frozen | 0.344 |
| Status after orderly stop requests | Persistent frozen; no live owner was stopped | 0.204 |
| Export plan / process | Native CLI | 0.029 / 0.023 |
| Reload exported plan / process | EDN hydration via native CLI | 0.008 / 0.008 |

Packaged `pim --help` also passed. All owner cleanup calls used explicit disposable store directories; final status was stopped for both. No process was killed.

## Preserved setup findings and limits

- `run-8f704abc`: `pim binding` failed because the isolated script environment could not see pydantic. Exposing the pinned site's dependencies with `PYTHONPATH` resolved this without changing packages or consumer source.
- `run-84b7a23c`: the completed EDN lifecycle and freeze passed, but frozen reopen rejected a socket path longer than 100 bytes. A short private runtime directory resolved this configuration constraint.
- `run-3fd800a1`: mixed EDN/frozen lifecycle passed; the probe's first shutdown command incorrectly used global `--store` instead of owner `--store-dir`. `followup.py` corrected shutdown, verified fresh-process status and export/reload, and left both stores stopped. The final `probe.py` includes the corrected commands. These were probe setup defects, not a substantive consumer format/backend incompatibility.

Momotron's inspected `pim_backend.py` document wrapper translates `PimError` into a generic `pim-*` envelope and retains selected fields (`op`, code, message, document code, rule, diagnostics and exit code). It has no explicit typed uncertain/pending-write reconciliation or request-identity handling. Its process `pending` branch means retryable task failure, not a pending durable write. This probe does not inject uncertain outcomes or establish safe resubmission; controlled use must stop on such an outcome rather than blindly retry. Progress/supervision commands are YAML-only, so PIM progress was exercised through task submission.

The evidence supports a small controlled Momotron integration using the tested document/frozen lifecycle. Memory growth, large-plan hydration, sustained owner operation, concurrency, crash recovery, retries/failures, typed pending outcomes and full backup restoration remain untested. Memory/performance investigation can remain deferred for this bounded integration scope; this single small warm-cache lifecycle does not clear those broader concerns.
