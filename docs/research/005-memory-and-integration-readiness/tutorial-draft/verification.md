# Tutorial verification

Result: **PASS** against the actual user installation, `/Users/james/.cargo/bin/pim`.

Installed release binary: `/Users/james/.local/share/pim/releases/journal-authority-16c69e269889/pim-cli/bin/pim`.

Verified SHA-256:

```text
5a68124981f6220c808674f34f8fcee95fdc97288bd7405f3d03ecbbc2115ec9
```

Reproduction:

```bash
uv run verify.py
```

The final run passed **44 CLI calls plus one successful owner-stop call**. Each subprocess had a 60-second timeout. It used only new disposable stores, with explicit private owner runtime and state:

- Store root: `/tmp/pim-tutorial-verify-0rar0_sj`
- Owner runtime: `/tmp/pt-qqsr0l6c` (private `mkdtemp` directory)
- Owner state: `/tmp/pim-tutorial-verify-0rar0_sj/owner-state`
- Full JSON responses: `/tmp/pim-tutorial-verify-0rar0_sj/results.json`

These temporary evidence paths are machine-local and may eventually be removed. The verifier recreates the evidence on each run.

## What passed

- `status`, persistent `ladybug:` initialization with `--app issue`, and `prime`.
- `create` for an epic and tasks; `--priority`, `--parent`, and `--needs`.
- Generic `node create --kind gate` with a structured human approval condition.
- `edge add` for gate membership and dependency; `edge list`.
- `ready` and `ready --explain`: draft ready initially, publication held by draft and gate; publication still held after draft completion; publication ready after approval.
- Exact `jq` expressions from the tutorial for `.data.node.id` and first ready task selection.
- `claim`, assignment conflict for a different actor, and removal of in-progress work from readiness.
- `gate`, `resolve --condition review --by reviewer`, recorded approval satisfaction and gate closure.
- `close --reason`, `reopen`, `node update --status` through deferred, open, blocked, and closed, plus `node show`.
- Expected `appspec_violation` for `deferred → in_progress`.
- Explicit `git:` initialization in a new repository, creation, and retrieval in a subsequent CLI process.
- `ladybug-memory:` initialization followed by expected `invalid_args` when another process tries the issue app's `create` verb: the binding did not persist.
- An epic's explicit `blocked` status alone does not remove its child task from readiness. An initial extra assertion assumed otherwise and failed; the test and explanation were corrected using observed behavior and the readiness implementation.

## Cleanup and boundaries

Every verifier run stopped its own LadybugDB owner in `finally`, reporting `{"was_running": true}`. This includes the initial successful installation run (`/tmp/pim-tutorial-verify-j635sxs7`), the parent-status investigation (`/tmp/pim-tutorial-verify-wk0pr5sx`), and the final successful run above. The earlier candidate-wrapper exploration owner at `/tmp/pim-tutorial.C8PjhH/store` was also explicitly stopped with the candidate wrapper. Disposable data was retained for inspection. No existing store owners were stopped.

The workflow was checked sequentially. It does not establish concurrent atomic “take next” semantics, authenticated approval enforcement, Git remote synchronization, process branching gateways, or gate approval-reset semantics. The state table comes from the current issue AppSpec; the verifier exercises the transitions listed above rather than every pair in the table.

Authority used: the installed CLI's behavior; the candidate's help and `prime`; `apps/compat/issue.toml`, `crates/pim-app/src/appcmd.rs`, and `crates/pim-core/src/appspec/readiness.rs` in `/Users/james/workspace/dixson3/pim-ladybugdb-option-b`. The installed `pim` skill's SQLite guidance is obsolete for this release.

Only draft documentation and the verification script were written under this task's output directory. No product source or installed package was changed; no commit, push, or publication was performed.
