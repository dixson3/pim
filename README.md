# pim

PIM is graph-based memory for an orchestrator agent. Suppose an implementation plan says to change a function, run its tests, and ask a reviewer whether to release it. Running the tests is mechanical. Deciding whether the change meets the intent takes judgment. PIM gives both steps a place in the same plan. It records which work is eligible, who claimed it, what they returned, and which step those results allow next. The orchestrator dispatches the work.

**Open the [PIM documentation](docs/overview/index.html) locally in a browser.** Start with the illustrated walkthrough, then follow the architecture, tutorials and reference in the same offline reader.

PIM grew out of using Beads to work through issues grouped into epics. Its design keeps that way of working and makes the rules for it an application on a general graph. An orchestrator can embed PIM through Python or Node and use two execution models in one store. [Beads](https://github.com/gastownhall/beads)

- **Execute a plan.** An epic groups issues. Dependencies and gates determine which tasks are eligible. The orchestrator reads `pim ready`, claims a task, then sends it to a worker. Agents can claim independent tasks while a gated task waits for a check or approval. [Issue tutorial](docs/tutorial/issues.md)
- **Execute a process.** A reusable definition describes steps and routes. Each run has its own occurrences and attempts. `pim run ready RUN` shows which occurrences a worker can claim. A worker reports an outcome, and an exclusive gateway can use it to select the next step. Today's process profile supports acyclic flows, bounded retries and repeated child review runs. [Process tutorial](docs/tutorial/process.md)

The two models compose. An issue can require a successful run of a test process before it closes. A claim in the provenance app can link a release decision to the test evidence a reviewer used. Later, another agent can follow those links and see why the release proceeded. [Completion guards](docs/adr/0019-completion-guards.md) · [Calculator release example](examples/calculator/README.md)

## Start an issue tracker

Install from the repository root with the pinned Rust toolchain. The build selects the LadybugDB native library for macOS arm64 or Linux x86_64. On Linux, install the system OpenSSL 3 libraries (`libssl.so.3` and `libcrypto.so.3`) before building and running PIM.

```sh
cargo install --locked --path crates/pim-cli
mkdir calculator && cd calculator
pim --json init --app issue
pim --json create 'Implement addition' --priority p1
pim --json ready
```

Copy `data.node.id` from the response to `create`, then run `pim --json claim <id>`. `ready` lists candidates and `claim` records the assignment. `pim --json prime` shows the namespace binding and the commands it supports.

## Apps

A node can carry properties, labels and comments. An edge connects two nodes. Binding a namespace to an AppSpec gives this general graph a vocabulary and rules, such as which kinds of node an edge may join or which status change a claim permits. Edges can cross namespaces, so an agent reading a task can follow a link to its source or supporting evidence. [AppSpec reference](docs/pim-edn/appspec.md) · [Composition tutorial](docs/pim-edn/composition.md)

| App | Work it records |
| --- | --- |
| `issue` | Epics, tasks, dependencies and review gates |
| `guidance` | Scoped rules and guidance, including replacements and retirements |
| `provenance` | Claims, sources, evidence and confidence |
| `process` | Acyclic process definitions, exclusive gateways, task occurrences and run outcomes |

## Stores and history

The default EDN store journals graph mutations as commands. Opening the store reconstructs its graph from any snapshot and the subsequent commands. Comments, reported outputs and links to evidence supply the reasons that an agent chose to record. Local readers share an advisory lock and writers take turns committing. High-level Python and Node handles open the store per call.

A persistent LadybugDB store has one owner process shared by CLI, Node and Python clients. The owner publishes each accepted command to the journal first and then applies it to the queryable graph in a separate native transaction. If it stops between the two, the next owner applies the committed command. Use `--store ladybug:DIR` for an explicit store directory. `ladybug-memory:` provides process-local storage, and `offline:PATH` gives read-only access to an export or a store, including one with a running owner. The `git:` journal backend and the native-authoritative store format have been retired. Opening either returns `unsupported`. If a store reports `rebuild_required`, stop its owner and run `pim owner maintenance --action rebuild`, which rebuilds the graph from the journal.

Use `--store edn:PATH` to choose another journal file. Use `--sidecar-log` to append commands to `NAME-log.edn`, or `pim compress` to replace the history with a snapshot. `graph export` packages the snapshot and available commands from both files into one archive. Open it with `offline:PATH` or use `graph import` to restore it to a fresh EDN store. The backend supports attempt and invocation retries through graph state. Consumers that require durable command receipts can select `ladybug:`, which still uses its deprecated Git command journal. See the [EDN store tutorial](docs/tutorial/edn-store.md) and [ADR 0021](docs/adr/0021-edn-file-stores.md).

The shipped apps are EDN definitions in [bundled apps](apps/README.md). Use a `file:` DSN to load or export an app or graph. For example, `pim --json app export issue -o file:issue.app.edn` exports the installed app. `pim --json graph export file:calculator.graph.edn` captures every namespace and app binding, together with the history retained by the selected persistent store. See the [file DSN reference](docs/pim-edn/README.md), [tutorials](docs/tutorial.md) and [architecture decisions](docs/adr/README.md).

## Consumer contract

`pim --json capabilities` prints the versioned contract this build serves: its version, build identity, backends, app revisions and capabilities. The current contract is version 3 with `compatible: [3]`. Python's `pim.capabilities()` and Node's `capabilities()` return the same document. Add `--require-contract 3 --require guarded_close` to fail early when a capability is missing. Results are submitted with `--attempt`. An identical retry is acknowledged without writing, while conflicting or stale replies are refused. `--store offline:PATH` inspects a graph export, an EDN store file, or a Ladybug store directory read-only. See the [contract tutorial](docs/tutorial/contract.md) and [ADR 0020](docs/adr/0020-consumer-contract.md).

## Project settings

The CLI searches upward for `.pim/pim.json`. `store` selects the database, `default_namespace` selects an app instance and `replica` identifies the writer in the journal. Relative paths in the `store` setting start at the directory containing `.pim/`. Relative `--store` paths start at the working directory. Each field is optional. An explicit `--store` takes precedence over the configured `store`. With neither, discovery selects `edn:<git-common-dir>/pim/store.edn` in Git, shared by all worktrees, or `edn:<cwd>/.pim/store.edn` outside Git. If the old default Ladybug path (`store` beside `store.edn`) exists, discovery selects it even when both exist. For a new implicit store, `pim init` outside Git records the relative locator shown below. In Git, implicit initialization leaves the location to discovery.

```json
{
  "store": "edn:.pim/store.edn",
  "default_namespace": "local",
  "replica": "workstation"
}
```

## Develop

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The workspace contains the graph model in `crates/pim-core`, document handling in `crates/pim-document`, the LadybugDB store and command journal in `crates/pim-ladybug`, the per-store owner process in `crates/pim-owner`, shared application operations in `crates/pim-app`, the `pim` binary in `crates/pim-cli`, the Node and Python bindings in `crates/pim-node` and `crates/pim-py`, and cross-backend regression tests in `crates/pim-regression`. Agents can install the [CLI skill](skills/pim/README.md).

## License

[MIT](LICENSE), James Dixson.
