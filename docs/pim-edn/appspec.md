# Author an AppSpec in EDN

Build a ticket tracker with four verbs, then mount and run a proofreading process in the same store. The tracker shows how far you can get with kinds, edges, transitions and command templates. The process shows how a shipped app combines those same graph primitives with an execution engine.

## Compile and bind your first app

Start in a fresh Bash shell at the checkout root with Rust, `jq` and the repository build prerequisites installed. Run the Bash blocks in order. The setup helper changes into a temporary directory, points `p` at a private Ladybug store, sets the actor to `author`, and stops its owner when the shell exits. `id` extracts `.data.node.id` from a successful write. [Setup helper](../tutorial/setup.sh)

```bash
cargo build -p pim-cli -p pim-owner --bins
export PIM="$PWD/target/debug/pim"
source docs/tutorial/setup.sh
examples="$ROOT/docs/tutorial/appspec"
spec="$examples/triage.app.edn"
"$PIM" --json doc validate "$spec" | jq -e '.ok'
"$PIM" --json doc app-compile "$spec" > compiled.json
jq -er '.data.toml' compiled.json
hash=$(jq -er '.data.app_hash' compiled.json)
p init --app "$spec" | jq -e --arg h "$hash" '.data | .bound and .app == "triage" and .hash == $h'
```

Open the complete source alongside the compiled TOML. The outer `pim` map selects document format version 1 and role `:app-definition`. Inside it, `(app triage {:version 1} ...)` names and versions the application. Compilation produces the canonical AppSpec and its `app_hash`. `source_sha256` identifies the EDN bytes. `init` imports the app and binds the `local` namespace to its compiled spec. A binding determines both the verbs available in that namespace and the rules enforced on writes. [triage.app.edn](../tutorial/appspec/triage.app.edn)

## Give tickets a vocabulary and lifecycle

The first five declarations inside `app` specify what can exist and how it can change.

| Declaration in `triage` | Effect |
| --- | --- |
| `kind ticket` | A new ticket needs a `title` property. Its initial status is `open`. `closed` is the other legal status. |
| `label-set priority` | Tickets can carry `priority:normal` or `priority:high`. Exclusivity permits one value of this set on a ticket. |
| `edge-type needs` | Both endpoints must be tickets. The source depends on the target. `:blocking true :readiness :dependency` gives that direction meaning to readiness. |
| `readiness` | Open tickets are candidates. Closed tickets satisfy dependencies. |
| `transition ticket` | Allows `open` to `closed`. Once any transition rows apply to a kind, status changes require a matching row. A write that keeps the current status is allowed. |

The shipped issue app uses this pattern for `task`, `epic` and `gate`. The `blocks` edge points from dependent to prerequisite. `parent-child` points from member to parent, and `waits-for` uses the `:children` readiness role. Gates can hold work while `:exclude_kinds [gate]` keeps them out of the actionable set. Explicit transitions allow reopening tasks and epics. [issue.app.edn](../../apps/issue.app.edn) · [Readiness roles](../../crates/pim-core/src/appspec/readiness.rs)

## Turn graph operations into commands

Read the four `command` rows in `triage.app.edn` from top to bottom.

1. `file` declares a required positional `title`, a `--priority` value constrained by `:enum` and defaulted to `"normal"`, and an optional `--needs` node reference. Its `:create` template substitutes arguments into the property and label strings. `:when "needs"` adds the edge only when the caller supplies the target. This is the pattern used by `issue create` for `--needs` and `--parent`.
2. `finish` uses `:update` with a node argument. `:target "{id}"` selects the existing node and `:set {:status "closed"}` requests the transition. The shipped `issue claim` also sets `assignee` from `"{actor}"` and refuses reassignment with `:refuse_if {:assignee_set_to_other true}`.
3. `inbox` uses `:list` with a kind and status filter. `:show ["title"]` selects a property for the human-readable listing. JSON still includes the matching nodes.
4. `next` selects a compiled handler with `:builtin "readiness"`. The public name is yours to choose. Its argument contract comes from the registry. `:defaults {:explain true}` makes the handler include blockers without an explicit switch. The shipped `issue ready` and `provenance pending` select that same handler. [Builtin reference](builtins.md)

```bash
draft=$(p file 'Draft the page' | id)
ship=$(p file 'Publish the page' --needs "$draft" --priority high | id)
p inbox | jq -e '.data.count == 2'
p next | jq -e --arg d "$draft" --arg s "$ship" '.data | [.ready[].id] == [$d] and .blocked[0].id == $s and .blocked[0].blockers[0].node == $d'
p finish "$draft" | jq -e '.data.node.status == "closed"'
p next | jq -e --arg s "$ship" '.data | [.ready[].id] == [$s] and .blocked == []'
```

Check the same lifecycle rule through a generic write. To allow reopening, an author would add `(transition ticket {:from :closed :to [:open]})` to the spec. The version bound here has only the forward transition.

```bash
if p node update "$draft" --status open > rejected.json; then exit 1; fi
jq -e '.ok == false and .error.code == "appspec_violation"' rejected.json
```

## Read the process AppSpec as a graph schema

The shipped process app has two groups of kinds. A `process` owns `start-event`, `task`, `exclusive-gateway` and `end-event` elements. An `element-of` edge connects each element to its process. `sequence-flow` connects successive elements. Endpoint constraints prevent a flow from starting at an end event or ending at a start event. Tasks require an `executor` and gateways require `outcomes`.

A run gets a separate `process-run` node linked to the definition by `instance-of`. Each `occurrence` links to its element by `occurrence-of` and to its run by `in-run`. Claiming an actionable occurrence opens an `attempt` linked by `attempt-of`. Separate nodes preserve the history of multiple runs and attempts against one definition. The spec declares statuses and transitions for all three runtime kinds. [process.app.edn](../../apps/process.app.edn)

The final declaration `(command run {... :builtin "process"})` enables activation, claiming and completion. The process handler understands those kind and edge names. The document compiler supplies the `process` scope and `start`/`end` aliases. A new kind or command alone cannot define a new scope or an activation algorithm. [Process handler](../../crates/pim-app/src/builtins/process.rs) · [Document vocabulary](../../crates/pim-document/src/vocab.rs)

## Mount a definition and verify a run

Open `proof.edn`. Its role is `:definition`. The `reviews` namespace selects app `process`. Inside `(process proof ...)`, the `start`, `task` and `end` forms declare three elements. `first` and `last` name the two sequence flows. Compiling this scope also emits the process node and three membership edges. [proof.edn](../tutorial/appspec/proof.edn)

```bash
"$PIM" --json doc app-compile "$ROOT/apps/process.app.edn" | jq -e '.data | .app == "process" and .version == 2'
"$PIM" --json doc validate "$examples/proof.edn" | jq -e '.ok'
p graph mount "$examples/proof.edn" --as v1 | jq -e '.data | .namespace == "reviews" and (.nodes | length) == 4 and .edge_count == 5'
r() { p --namespace reviews run "$@"; }
run=$(r start 'v1#proof' | jq -er '.data.run')
work=$(r ready "$run" | jq -er '.data.actionable[] | select(.element == "v1#proof/read-page") | .occurrence')
r claim "$work" | jq -e '.ok'
r complete "$work" --result '"Proofread"' | jq -e '.ok'
r show "$run" | jq -e '.data | .status == "completed" and .outcome.outcome == "succeeded" and (.occurrences | length) == 3'
```

`next` asked which open tickets have satisfied dependencies across the `local` namespace. `run ready` asked which occurrences can advance in one run in `reviews`. The caller performed the proofreading and reported its result. For a gateway with two outcomes, a typed output contract and bounded review rounds, continue with the [process tutorial](../tutorial/process.md).
