# Tutorial verification

**PASS** against the installed journal-authority candidate on macOS arm64: 44 CLI calls, including expected errors, followed by a successful owner shutdown (`was_running: true`). Each subprocess had a 60-second timeout. All stores and owner directories were newly created and disposable.

Executable SHA-256:

```text
5a68124981f6220c808674f34f8fcee95fdc97288bd7405f3d03ecbbc2115ec9
```

From the repository root, with `pim`, `jq` and `uv` on PATH:

```bash
uv run docs/tutorial/verify.py
```

The verifier uses `pim` from PATH; set `PIM` to override the executable. It prints the location of full JSON responses and stops its own owner in `finally`. The publication run retained its responses at `/tmp/pim-tutorial-verify-eeqmdniu/results.json`; this machine-local path is temporary. Running the verifier generates fresh evidence.

Verified operations:

- Persistent `ladybug:` initialization, app binding, status and primer.
- Epic/task creation, priority, parent membership and dependency wiring.
- Human approval gate creation, inspection, resolution and dependent readiness.
- Ready-task selection using the tutorial's exact `jq` expressions.
- Claim/assignment conflict, close, reopen, deferred/blocked/open transitions, and rejection of an illegal transition.
- Explicit `git:` initialization and retrieval across CLI processes.
- Process-local `ladybug-memory:` behavior: a subsequent CLI process cannot reuse the first process's app binding.
- An epic's explicit `blocked` status alone does not block its children; dependencies supply dependency holds.

This is a sequential functional check. It does not establish concurrent atomic work acquisition, authenticated approval enforcement, remote synchronization, process branching gateways, gate approval-reset semantics or large-store capacity. The state table is taken from the issue AppSpec; the verifier exercises representative allowed and rejected transitions rather than every state pair.
