# AppSpec builtin registry

A builtin ID identifies a Rust handler. An AppSpec exposes the handler in a bound namespace with `(command NAME {:builtin "ID"})`. Call `pim --namespace NS NAME ...` using the command name from that namespace's app. For example, issue's `ready` and provenance's `pending` both call `readiness`. There are four registered IDs. [Registry and default validation](../../crates/pim-app/src/builtins/mod.rs)

| Registry ID | Shipped app | CLI command | Shipped default overrides |
| --- | --- | --- | --- |
| `readiness` | issue | `ready` | None |
| `readiness` | provenance | `pending` | `:defaults {:explain true}` |
| `gate.show` | issue | `gate GATE` | None |
| `gate.resolve` | issue | `resolve GATE [FLAGS]` | None |
| `process` | process | `run OP TARGET [FLAGS]` | None |

For a builtin row, the author chooses the public name, description and optional `:defaults`. The registry supplies every positional argument and flag. Defaults keys name long flags without `--`. Switches take EDN booleans, value flags take strings or integers. The collector uses a supplied argument first, then the row default. With neither, a switch is false, an optional value is absent, and a missing positional argument is an error. The handler interprets absent values as described below. Flag applicability is still checked after defaults are applied. [Argument collector](../../crates/pim-app/src/args.rs)

## `readiness`

`ready [--explain]` in issue and `pending [--explain]` in provenance evaluate the bound app's actionable and done statuses, excluded kinds, gate rules, and edge readiness roles. There are no positional arguments. `data.ready` lists ready nodes. `--explain` also includes `data.blocked` with the blockers for each held node. Cycles appear when detected. The registry default for `--explain` is false. Provenance enables it by default to expose evidence holding claims. [Handler](../../crates/pim-app/src/builtins/readiness.rs) · [Provenance AppSpec](../../apps/provenance.app.edn)

## `gate.show` and `gate.resolve`

`gate GATE` reads the gate's evaluated state. Its only argument is the required gate node ID or unique prefix in the resolved namespace. `resolve GATE` takes the same positional argument and records condition results. When the gate's composition is satisfied it closes. A failed condition can still produce a successful CLI envelope. Inspect `data.state.satisfied` for the decision. [Show handler](../../crates/pim-app/src/builtins/gate_show.rs) · [Resolve handler](../../crates/pim-app/src/builtins/gate_resolve.rs)

| `resolve` flag | Behavior when supplied | When omitted |
| --- | --- | --- |
| `--condition ID` | Select a condition for reporting or execution | Use the handler's condition selection |
| `--reject` | Record a rejected report. Conflicts with `--run` | False. A human/external report records a pass |
| `--run` | Execute the gate's command conditions, filtered by `--condition` when supplied. Exit code zero passes | False. With no selection or rejection, report an eligible open human/external condition, otherwise run pending command conditions, otherwise recheck timers |
| `--reason TEXT` | Attach a note to a reported result | No note |
| `--by ACTOR` | Set acting identity | CLI actor, first nonempty of `PIM_ACTOR`, `USER`, `USERNAME`, then `cli` |
| `--cwd DIR` | Set the working directory for command conditions | Inherit the runner's working directory |

The CLI always executes command conditions. A handle opened through `pim-embed`, Node or Python executes them only when its opener allows it. Otherwise `--run` fails with `unsupported` and records nothing when a command would run, and the implicit run checks the gate and lists the commands it skipped in `commands_not_run`. [Who executes gate commands](../adr/0010-client-interfaces.md#amendment-2026-12-13-who-executes-gate-commands-issue-96)

## `process`

`run OP TARGET` takes two required positional arguments. A process target is an alias or node ID, a run target is a run ID, and an occurrence target is an occurrence ID or `RUN:ELEMENT` where `ELEMENT` is the qualified element alias. An owner target identifies the calling task, epic or occurrence. A mounted process can be addressed as `MOUNT#ALIAS`. The operations below are values of `OP` handled by one registry entry. A flag supplied for the wrong operation is rejected. [Handler, argument definitions and dispatch](../../crates/pim-app/src/builtins/process.rs)

| Operation and target | Required flags | Optional flags | Effect |
| --- | --- | --- | --- |
| `start PROCESS` | — | `--by` | Start a run and return its ID and actionable occurrences |
| `ready RUN` | — | — | List occurrences activated in this run |
| `show RUN` | — | — | Show occurrences, attempts, selections and outcome |
| `claim OCCURRENCE` | — | `--by` | Open an attempt on an actionable occurrence |
| `complete OCCURRENCE` | — | `--outputs`, `--result`, `--attempt`, `--result-sha256`, `--by` | Report success and advance according to the definition |
| `fail OCCURRENCE` | — | `--reason`, `--attempt`, `--result-sha256`, `--by` | Record failure and apply the rework policy |
| `cancel RUN` | — | `--reason`, `--by` | End the run with outcome `cancelled` |
| `invoke PROCESS` | `--owner`, `--hook` | `--owner-namespace`, `--plan`, `--generation`, `--params`, `--digest`, `--retry`, `--expect-attempt`, `--by` | Ensure a run for the calling plan, owner, hook and generation |
| `invocations OWNER` | — | `--owner-namespace` | List the owner's invocations |
| `caller RUN` | — | — | Read the binding from run back to caller |
| `repeat PROCESS` | `--owner`, `--hook`, `--subject` | `--owner-namespace`, `--plan`, `--params`, `--max-rounds`, `--independent`, `--by` | Start, resume or advance a bounded series of review runs |
| `rounds OWNER` | `--hook` | `--owner-namespace` | Read the series and recorded decisions |

### Process argument values and defaults

| Flag | Meaning and default |
| --- | --- |
| `--by ACTOR` | Acting identity. Defaults to the CLI actor as for gate resolution. |
| `--outputs JSON` | An object of named outputs from the attempt. Omitted means no outputs supplied. A definition may require outputs to complete successfully. |
| `--result JSON` | Any JSON value reported by the caller. Omitted means no result supplied. |
| `--attempt ID` | Check the identity of the attempt being reported. Omitted means use the running attempt without a caller-supplied ID check. |
| `--result-sha256 SHA256` | Check the digest of the submitted completion or failure report. Omitted means no caller-supplied digest check. |
| `--reason TEXT` | Failure or cancellation reason. Optional for failure. Cancellation defaults to `cancelled`. |
| `--owner OWNER` | Required on `invoke` and `repeat`. Use an owner ID, unique prefix or alias. `invocations` and `rounds` take the owner positionally. |
| `--owner-namespace NS` | Defaults to the current run namespace. Supply the caller's namespace when it differs. |
| `--hook HOOK` | The caller's logical hook name. Required for `invoke`, `repeat` and `rounds`. |
| `--plan PLAN` | Plan instance. Defaults to the guarded owner's sealed plan when present, otherwise its mount name, otherwise the inherited calling plan. Supply an explicit value when none can be derived. |
| `--generation N` | Assert the owner's current nonnegative hook generation. Omission uses the current generation. |
| `--params JSON` | Invocation parameters, pinned as a JSON object. Default `{}`. |
| `--digest SHA256` | Assert the target process mount or definition digest. Omitted means no caller-supplied digest check. |
| `--retry` | False by default. Request another invocation attempt after a terminal, unsuccessful one. |
| `--expect-attempt N` | Positive attempt number to ensure on retry, for replay of the same request. Requires `--retry`. No caller-supplied number by default. |
| `--subject REV` | Required on `repeat`. The revision ID or digest under review. |
| `--max-rounds N` | Positive series bound. Use the owner's declared bound or the existing series' pinned bound. A new series with no declaration needs an explicit value. |
| `--independent` | Request a reviewer different from the reviser. The effective policy uses the pinned series value, then the owner's declaration, then the switch, otherwise false. |

The caller performs the task and submits results. The process handler records attempts, advances the graph and enforces the run, invocation and series rules. See the [process runtime](../../crates/pim-app/src/process.rs), [invocation defaults](../../crates/pim-app/src/invoke.rs) and [repeat policy](../../crates/pim-app/src/repeat.rs).

## Templates and document forms

| App | Template commands grouped by action | Builtin commands |
| --- | --- | --- |
| [issue](../../apps/issue.app.edn) | `:create` → `create`. `:update` → `claim`, `close`, `reopen` | `ready`, `resolve`, `gate` |
| [process](../../apps/process.app.edn) | None | `run` |
| [guidance](../../apps/guidance.app.edn) | `:create` → `remember`. `:list` → `recall`. `:update` → `retire` | None |
| [provenance](../../apps/provenance.app.edn) | `:create` → `claim-fact`, `support`, `refute`. `:update` → `cite` | `pending` |
| [_config](../../apps/_config.app.edn) | None | None |

A template's `:args` define its CLI inputs and its `:create`, `:update` or `:list` map describes the operation. For example, issue's `claim` uses an update template. Process's `run claim` selects an operation of a builtin. The packaged [compatibility process v1 spec](../../apps/compat/process.v1.app.edn) also names its builtin `run` with ID `process`.

An app-definition **declaration** describes the schema (`kind`, `label-set`, `edge-type`, `readiness`, `transition`) or exposes a `command`. For example, a `(readiness {...})` declaration configures how dependencies are evaluated. A separate `(command ready {:builtin "readiness"})` exposes that evaluation on the CLI. [App-definition grammar](../../crates/pim-document/src/appdef.rs)

A graph-definition **form** creates or annotates graph data. The generic forms are `node`, `edge`, `label` and `ref`. The compiler derives shorthand from the app vocabulary and supplies specific aliases and scopes. In issue, `(issue a {:title "Draft"})` creates a task. `(depends-on d a b)` emits a `blocks` edge from `a` to `b`. `(contains c parent child)` emits `parent-child` from `child` to `parent`. In process, `(process ...)` scopes elements and emits `element-of` edges. `start` and `end` create event nodes, and `sequence-flow` creates a typed edge. These names are resolved when compiling a graph document. [Vocabulary and alias direction](../../crates/pim-document/src/vocab.rs)

The fixed `pim doc` commands operate on documents and instances. For example, `pim doc ready` uses a bound readiness builtin and `pim doc claim` uses the bound app's `claim` command. For a worked example of authoring, binding and invoking both kinds of app command, see the [AppSpec tutorial](appspec.md).
