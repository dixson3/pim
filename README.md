# pim

An orchestrator agent assigns a calculator change to a coding agent. A test agent reports three passes. Before the orchestrator can close the job, it needs to know which code revision was tested, whether that same revision passed review, and whether the release still needs a human decision.

PIM keeps those answers between agent sessions. The orchestrator uses PIM to discover eligible work, claim it for a worker and connect the result to the job that requested it. A successor agent can open the store and resume from the last recorded handoff.

**[Open the illustrated guide](docs/overview/index.html)** in a browser. The single file works offline. It follows agents reviewing a calculator plan, then shows how the orchestrator attaches recurring test and review procedures to implementation work.

## Pick a starting point

- **Explore proposed Casefile workflows.** Follow a borrower reassessment, a worktree handoff or a distributed factory task from assignment through evidence-backed closure. [Casefile use cases and implementation tracker](docs/casefile/index.md)
- **Follow a handoff.** Start with the planner agent’s draft. See what each reviewer agent receives, what it reports and when the orchestrator waits for human approval. [Walkthrough](docs/overview/walkthrough.md)
- **Build the calculator.** Trace an implementation issue to its test and code-review runs, then try the calculator against its requirements. [Calculator example](examples/calculator/README.md)
- **Run a review.** Each example pairs an agent workflow with a UML activity diagram, its complete EDN definition and three executable outcomes. [Plan review](examples/review-processes/plan-review.md) · [Code review](examples/review-processes/code-review.md) · [Prosevoice](examples/review-processes/prosevoice.md)

Beads inspired PIM’s issue tracking. Today Beads can be embedded in Go and can atomically claim the next ready issue. PIM connects tickets to reusable review procedures and the evidence behind a decision. [Beads comparison](docs/overview/beads.md) · [Architecture](docs/architecture.md)

## Give the orchestrator its first issue

Install from the repository root with the pinned Rust toolchain. The build selects the LadybugDB native library for macOS arm64 or Linux x86_64. On Linux, install the system OpenSSL 3 libraries (`libssl.so.3` and `libcrypto.so.3`) before building and running PIM.

```sh
cargo install --locked --path crates/pim-cli
mkdir calculator && cd calculator
pim --json init --app issue
pim --json create 'Implement addition' --priority p1
pim --json ready
```

An orchestrator reads `data.node.id` from the `create` response and uses `pim --json claim <id>` to take the job. `ready` lists candidates and `claim` records the assignment. `pim --json prime` tells an agent which app it is using and which commands it can call.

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

Use `--store edn:PATH` to choose another journal file. Use `--sidecar-log` to append commands to `NAME-log.edn`, or `pim compress` to replace the history with a snapshot. `pim compress --redact-values-file FILE` also replaces a leaked value, such as an API key, with the marker `[pim:redacted]`; [ADR 0022](docs/adr/0022-removing-journal-values.md) lists what it refuses and the copies it cannot reach. `graph export` packages the snapshot and available commands from both files into one archive. Open it with `offline:PATH` or use `graph import` to restore it to a fresh EDN store. The backend supports attempt and invocation retries through graph state. Consumers that require durable command receipts can select `ladybug:`, which still uses its deprecated Git command journal. See the [EDN store tutorial](docs/tutorial/edn-store.md) and [ADR 0021](docs/adr/0021-edn-file-stores.md).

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

Before merging a pull request, run these checks from a clean checkout of its head commit on macOS arm64 or Linux x86_64 with glibc. Use the Rust toolchain selected by `rust-toolchain.toml` and the platform dependencies listed above.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Then run the binding checks, in this order:

```sh
cargo build -p pim-cli
uv run --with maturin --with pydantic --with pytest pytest crates/pim-py/tests
npm --prefix crates/pim-node ci
npm --prefix crates/pim-node run build:debug
npm --prefix crates/pim-node test
uv run crates/pim-py/scripts/check_types.py
scripts/binding-parity.sh
```

- The Python tests build the extension and its bundled owner, then exercise the Python `Pim` and `Store` API, including the parity scenario on Ladybug and EDN and comparisons with the `pim` CLI that `cargo build -p pim-cli` produces.
- `npm ci` installs the napi-rs build tool that the Node package pins.
- `npm run build:debug` builds the Node addon `crates/pim-node/pim.node`.
- `npm test` runs every `.cjs` test in `crates/pim-node/tests` one file at a time. This includes the parity scenario on EDN and Ladybug, for which the test builds `pim-owner` and stages it beside a copy of the addon.
- The result types of both bindings are generated from `docs/contract/data.schema.json` by `scripts/gen_result_types.py`. The Python tests run `gen_result_types.py python --check` and `npm test` runs `gen_result_types.py typescript --check`; each fails when a committed type file differs from what the schema generates. `npm test` therefore needs `uv` on `PATH`.
- `npm test` starts with `npm run test:types`, a `tsc` compile of `crates/pim-node/tests/types/results.ts`, which shows that each typed method returns its declared type and that reading a field the type lacks fails to compile.
- `uv run crates/pim-py/scripts/check_types.py` runs pyright in strict mode on two samples in `crates/pim-py/tests/typecheck`, which shows that the annotated Python methods type-check and that reading a key a result type lacks is reported. Its first run downloads pyright.
- `scripts/binding-parity.sh` runs one fixture through the CLI, Node and Python on Ladybug stores and compares the three step by step. It runs `npm ci` and a release build of the addon itself, and leaves the release `pim.node` in place, so run it last, or run `npm run build:debug` again before `npm test`.

The build without the LadybugDB engine has its own checks. Cargo unifies features across a workspace build, so each check names one package:

```sh
cargo test -p pim-app --no-default-features -- --test-threads=2
cargo test -p pim-embed --no-default-features -- --test-threads=2
cargo clippy -p pim-embed --no-default-features --all-targets -- -D warnings
scripts/check-edn-only-consumer.sh
```

- The `pim-app` tests show that `edn:` stores, `offline:` inspection of EDN files and the document API work without the engine, and that Ladybug stores, owner operations and store discovery inside Git are refused with `unsupported`.
- The `pim-embed` tests run the handle, read sessions and the README examples that need no engine, and show that the capability manifest omits the Ladybug backends.
- The Clippy check keeps the feature-off code of `pim-embed` and `pim-app` free of warnings.
- The script builds a crate outside this repository that depends on `pim-embed` with `default-features = false`, without the engine pin of `.cargo/config.toml`, runs the issue app's create, ready, claim and close on an `edn:` store, and checks that the build compiles no `lbug`, `cmake` or `cxx` and that the binary links no OpenSSL. With `--full-engine` it also reports what a consumer outside the repository sees when it builds the engine without and with the pin.

Run the [published overview checks](docs/overview/README.md#build-and-verify) for source pins, live issue citations, and desktop and mobile browser accessibility. In the pull request, record the commit SHA and the result of each check. Include the host OS and architecture, the resolved Rust, rustfmt and Clippy versions, and the time of the live issue check. The maintainer verifies that the results cover the current head before merging. Refresh the results if the head changes.

The workspace contains the graph model in `crates/pim-core`, document handling in `crates/pim-document`, the LadybugDB store and command journal in `crates/pim-ladybug`, the per-store owner process in `crates/pim-owner`, shared application operations in `crates/pim-app`, the Rust client interface that the CLI and both bindings run through in `crates/pim-embed`, the `pim` binary in `crates/pim-cli`, the Node and Python bindings in `crates/pim-node` and `crates/pim-py`, and cross-backend regression tests in `crates/pim-regression`. Agents can install the [CLI skill](skills/pim/README.md).

## License

[MIT](LICENSE), James Dixson.
