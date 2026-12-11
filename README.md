# pim

PIM stores work and its supporting evidence in a graph. Each namespace runs one app. A single store can hold an issue tracker, guidance rules, provenance records and process runs, with links between their nodes.

## Start an issue tracker

Install from the repository root with the pinned Rust toolchain. The build selects the LadybugDB native library for macOS arm64 or Linux x86_64. On Linux, install the system OpenSSL 3 libraries (`libssl.so.3` and `libcrypto.so.3`) before building and running PIM.

```sh
cargo install --locked --path crates/pim-cli
mkdir calculator && cd calculator
pim --json init --app issue
pim --json create 'Implement addition' --priority p1
pim --json ready
```

Copy `data.node.id` from the response to `create`, then run `pim --json claim <id>`. Use `pim --json prime` to see the namespace binding and the commands it supports.

## Apps and stores

| App | Work it records |
| --- | --- |
| `issue` | Epics, tasks, dependencies and review gates |
| `guidance` | Scoped rules and guidance, including replacements and retirements |
| `provenance` | Claims, sources, evidence and confidence |
| `process` | Acyclic process definitions, exclusive gateways, task occurrences and run outcomes |

PIM records changes in an append-only journal. A persistent LadybugDB store has one owner process shared by CLI, Node and Python clients. The owner publishes each accepted command to the journal first and then applies it to the queryable graph in a separate native transaction. A failure between the two leaves the command committed and pending; the next owner applies it. Use `--store ladybug:DIR` for an explicit store directory. `ladybug-memory:` provides process-local storage, and `offline:PATH` reads an export or a store directory read-only, without an owner; it also reads a store whose owner is running. The `git:` journal backend and the native-authoritative store format have been retired: both are refused with `unsupported`. If a store reports `rebuild_required`, stop its owner and run `pim owner maintenance --action rebuild`, which rebuilds the graph from the journal.

`--store edn:PATH` keeps a store in one EDN file beside your work, with no owner process and no native graph. Each command locks the file, appends one line and exits. `--sidecar-log` journals to `NAME-log.edn` instead, `pim compress` rewrites the file as its current state, and `graph import` with an `edn:` destination creates such a store from a `ladybug:` export. It has no command receipts and no `graph export`. Use `ladybug:` for concurrent long-lived clients. The Git command journal inside `ladybug:` stores is deprecated and still in use; see the [EDN store tutorial](docs/tutorial/edn-store.md) and [ADR 0021](docs/adr/0021-edn-file-stores.md).

The shipped apps are EDN definitions in [apps/](apps/). Use a `file:` DSN to load or export an app or graph. For example, `pim --json app export issue -o file:issue.app.edn` exports the installed app. `pim --json graph export file:calculator.graph.edn` captures every namespace in the current persistent LadybugDB store, including app bindings and journal history. See the [file DSN reference](docs/pim-edn/README.md), [tutorials](docs/tutorial.md) and [architecture decisions](docs/adr/README.md).

## Consumer contract

`pim --json capabilities` prints the versioned contract this build serves: its version, build identity, backends, app revisions and capabilities. Python's `pim.capabilities()` and Node's `capabilities()` return the same document. Add `--require-contract 1 --require guarded_close` to fail early when a capability is missing. Results are submitted with `--attempt`. An identical retry is acknowledged without writing, while conflicting or stale replies are refused. `--store offline:PATH` inspects an export or a store directory read-only. See the [contract tutorial](docs/tutorial/contract.md) and [ADR 0020](docs/adr/0020-consumer-contract.md).

## Project settings

The CLI searches upward for `.pim/pim.json`. `store` selects the database, `default_namespace` selects an app instance and `replica` identifies the writer in the journal. Relative store paths start at the directory containing `.pim/`. Each field is optional. Without a `store` setting, a project inside a Git repository uses `ladybug:<git-common-dir>/pim/store`, shared by all its worktrees; elsewhere the store is `ladybug:<cwd>/.pim/store`. Git only determines that location.

```json
{
  "store": "ladybug:.pim/store",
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
