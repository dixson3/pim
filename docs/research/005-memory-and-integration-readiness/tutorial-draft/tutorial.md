# A small issue-tracking workflow with pim

This tutorial uses the installed `pim` CLI and its built-in `issue` app. You will create an epic, two tasks, and a human approval gate, then complete them in dependency order. Commands were verified against the installed journal-authority candidate; see [verification results](tutorial/verification.md).

Here, **gateway means an approval gate**: publication waits for a recorded human approval. A process branching gateway chooses or joins execution paths. That is a different process-model concept; these issue dependency edges do not implement branch activation.

## 1. Create a disposable graph

Use Bash, `jq`, and the installed `pim` on your PATH. The companion verifier also needs `uv`. These environment variables isolate the tutorial's owner process from your normal stores. Run the sections in the same shell.

```bash
export PATH="$HOME/.cargo/bin:$PATH"
WORK=$(mktemp -d /tmp/pim-tutorial.XXXXXX)
export PIM_OWNER_RUNTIME_DIR=$(mktemp -d /tmp/pt.XXXXXX)
export PIM_OWNER_STATE_DIR="$WORK/owner-state"
export PIM_ACTOR=author
cd "$WORK"
STORE="ladybug:$WORK/store"

# Keep every call explicitly directed at this store and request JSON.
p() { pim --json --store "$STORE" "$@"; }
p status
p init --app issue
p prime
```

`init` creates the store, binds the `local` namespace to the `issue` app, and writes `.pim/pim.toml` in this disposable working directory. The app supplies kinds, allowed status transitions, edge semantics, and commands such as `create` and `ready`. `prime` reports the resolved store and command contract.

A store URI (also called a DSN) selects storage; a namespace selects an app instance inside that store.

| Store URI | Behavior |
| --- | --- |
| `ladybug:/absolute/directory` | Persistent store accessed through its per-store owner process; separate CLI invocations see the same graph. |
| `git:/absolute/repository` | Explicit Git journal backend; initialization example below. |
| `ladybug-memory:` | Process-local store. A CLI invocation ends the process, so a later invocation cannot reuse its graph or app binding. Useful for in-process library work, not this shell workflow. |

SQLite is retired in this build. Store discovery is explicit `--store`, then nearest `.pim/pim.toml`, then the enclosing repository's shared LadybugDB store, then `.pim/store` under the working directory. The help footer still contains obsolete `.pim/pim.db` wording; use the current `prime` resolution and explicit URIs.

JSON responses have `ok` and either `data` or `error`. Successful create commands put the identifier at `.data.node.id`. Stop if a command fails; do not continue with an empty identifier.

## 2. Create an epic and dependent tasks

```bash
EPIC=$(p create 'Publish tutorial' --kind epic | jq -er '.data.node.id')
DRAFT=$(p create 'Write draft' --parent "$EPIC" --priority p1 | jq -er '.data.node.id')
RELEASE=$(p create 'Publish draft' --parent "$EPIC" --needs "$DRAFT" | jq -er '.data.node.id')
```

`--parent` adds a `parent-child` edge **child → parent**. Children can be ready while their epic remains open. Parent dependency blockers propagate to children; simply setting the epic's status to `blocked` does **not** propagate a dependency hold in this build. Closing children does not automatically close the epic.

`--needs` adds a `blocks` edge **dependent → prerequisite**. Thus `RELEASE → DRAFT` means publication waits for the draft. It does not mean publication blocks drafting. For additional prerequisites, use `edge add` as in the next section. Multiple prerequisites must all be satisfied.

## 3. Add a human approval gate

There is no `gate-create` verb. The generic node command creates a gate with a structured condition; `gate` inspects it and `resolve` records an outcome.

```bash
GATE=$(p node create --kind gate \
  --prop-str 'title=Approve publication' \
  --prop 'gate={"composition":{"mode":"all"},"conditions":[{"id":"review","kind":"human","approver":"reviewer"}]}' \
  | jq -er '.data.node.id')
p edge add "$GATE" "$EPIC" --type parent-child
p edge add "$RELEASE" "$GATE" --type blocks
p edge list "$RELEASE"
p gate "$GATE"
```

Publication now depends on both the draft and approval. The gate's `review` condition starts unsatisfied. `approver` names the intended reviewer; `--by` below records the acting identity. This example does not establish an authenticated identity or authorization boundary.

## 4. Find and claim the next task

```bash
p ready --explain
NEXT=$(p ready | jq -er '[.data.ready[] | select(.kind == "task")][0].id // empty')
p claim "$NEXT"
```

Initially the task selected is `DRAFT`. `ready` also lists actionable epics, so filter by kind when choosing a task. Gates are excluded from the ready list. With no ready tasks, the `jq -e` extraction fails; do not call `claim` with an empty ID.

There is no `next` verb in this app. This expression selects the first returned task; it does not promise priority scheduling. `ready --explain` returns `.data.ready` and `.data.blocked`, including the dependency blockers.

**Readiness is a query, not an atomic “take next” operation.** `claim` is a separate command that sets `in_progress` and assigns the node to `PIM_ACTOR`. It refuses an existing assignment to another actor. The issue app's claim template does not check dependency readiness, so claiming an arbitrary blocked ID is not a safe substitute for selecting ready work. Do not infer a concurrent scheduler guarantee from this two-command example.

## 5. Finish drafting, approve, then publish

```bash
p close "$DRAFT" --reason 'Draft complete'
p ready --explain
# RELEASE is still held by the approval gate.
p resolve "$GATE" --condition review --by reviewer
p gate "$GATE"
p ready --explain
# RELEASE is now ready.
p claim "$RELEASE"
p close "$RELEASE" --reason Published
```

Resolution records a passing outcome for `review`; because the single required condition is satisfied, it also closes the gate. No command is executed by this human gate. Closing a prerequisite and resolving a gate make dependents eligible; they do not automatically claim or execute those dependents.

## 6. Reopen and change state

```bash
p reopen "$RELEASE"
p node update "$RELEASE" --status deferred
p ready --explain
p node update "$RELEASE" --status open
p node update "$RELEASE" --status blocked
p ready --explain
p node update "$RELEASE" --status open
p close "$RELEASE"
p close "$EPIC"
p node show "$RELEASE"
```

Reopening sets the task to `open`; it does not clear its recorded assignee. Only `open` tasks and epics can be ready, and their dependency checks must also pass. An explicit `blocked` status differs from an open task held by dependency edges: completing prerequisites does not reset an explicitly blocked status.

The built-in issue app permits these transitions for tasks and epics (same-state updates are also allowed):

| From | Allowed new states |
| --- | --- |
| `open` | `in_progress`, `blocked`, `deferred`, `closed` |
| `in_progress` | `open`, `blocked`, `deferred`, `closed` |
| `blocked` | `open`, `in_progress`, `closed` |
| `deferred` | `open`, `closed` |
| `closed` | `open` |

For example, `deferred → in_progress` fails with `appspec_violation`; move to `open` first. Gates allow `open ↔ closed`, but reopening a gate's status alone should not be treated as resetting its recorded approval conditions. This walkthrough reopens a task only.

## 7. Try an explicit Git store (optional)

This uses a new repository inside the disposable directory. `init` rewrites the local config, so continue using explicit store URIs.

```bash
git init -q "$WORK/git-store"
GIT_STORE="git:$WORK/git-store"
pim --json --store "$GIT_STORE" init --app issue
GIT_TASK=$(pim --json --store "$GIT_STORE" create 'Git-backed task' | jq -er '.data.node.id')
pim --json --store "$GIT_STORE" node show "$GIT_TASK"
```

This verifies initialization and persistence across separate CLI calls. It does not demonstrate remote synchronization. Merely running inside a Git checkout selects the default shared LadybugDB store unless config overrides it; selecting the Git backend requires the explicit `git:` URI here.

## 8. Stop the tutorial owner and verify the whole workflow

```bash
p owner stop --store-dir "$WORK/store" --wait-ms 5000
```

This stops only this tutorial's LadybugDB owner. The disposable files remain for inspection. Do not use broad process-kill commands.

From the PIM checkout, run the automated verifier:

```bash
uv run docs/tutorial/verify.py
```

The script uses `pim` on your PATH by default (`PIM` can override the executable), creates fresh disposable stores, and supplies a short private runtime directory plus a private owner-state directory. It applies a **60-second timeout per subprocess**, validates JSON and the exact `jq` identifier-selection expressions above, checks readiness before and after transitions, exercises expected errors, and stops its own owner in `finally`. It retains full responses in a printed `results.json` path. Run normally, without Python optimization (`-O`), because the verification checks use assertions.
