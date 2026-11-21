# pim

pim is an agent memory system: a Rust library with a CLI wrapper. Memory is a graph of
content-addressed nodes and first-class typed edges, with labels, props and external
references (URL, path, commit and so on).

Behaviour is supplied by declarative **memory apps** (AppSpec TOML). The repository ships
four:

- issue/epic tracking in the style of beads;
- rules and guidance;
- provenance facts with confidence;
- acyclic process definitions with bounded runs (exclusive gateways only; no BPMN conformance).

DAG templates (**formulas**) and **gates** are poured into the same store. The source of truth
is an append-only journal of operations, stored in **sqlite** or in **git objects** under
`refs/pim/<ns>/` with no working-tree files. Any projection is rebuilt from that journal.

Status: plan-001 experiment build, version 0.1.0. The decisions are recorded in
[docs/adr/](docs/adr/README.md). The consolidated design, benchmarks, deferred list and
follow-on objective are in [docs/architecture.md](docs/architecture.md).

## Layout

| Path | What |
| :-- | :-- |
| `crates/pim-core` | model, ids, journal trait, merge, transactional `Store`, AppSpec validator, readiness, gates, triggers. Has no front-end dependencies |
| `crates/pim-cli` | the `pim` binary: global `--store`/`--namespace`/`--app`; `init`, `app`, `namespace`; generic `node`, `edge`, `label`, `comment`, `formula pour`, `ref` (verbs on the DAG's shape); plus the bound app's verbs from its `[[commands]]` — templates, and builtins the spec enables such as issue `ready`/`resolve`/`gate` and provenance `pending`, and the process app's `run` ([ADR 0012](docs/adr/0012-cli-surface-and-journal-bindings.md), Amendment 1); `doc` for PIM EDN documents. Every command emits a `--json` envelope |
| `crates/pim-document` | the PIM EDN document language: reader, lossless source model, declaration and app-definition compiler, diagnostics ([docs/pim-edn/](docs/pim-edn/reference.md)) |
| `crates/pim-sqlite` | `SqliteJournal`, the sqlite backend (rusqlite, bundled) |
| `crates/pim-git` | `GitJournal`, the git backend (gix, grite WAL format), with push-rebase sync |
| `crates/pim-formula` | formula TOML parser, hydrator and pour |
| `crates/pim-node` | Node binding (napi-rs 3) |
| `crates/pim-py` | Python binding (pyo3 + maturin, generated pydantic models) |
| `crates/pim-linkprobe`, `crates/pim-rules-probe` | experiment probes, kept outside the workspace |
| `apps/` | AppSpecs: `issue.toml`, `guidance.toml`, `provenance.toml`, `process.toml` |
| `skills/` | the `pim` harness skill and `install.sh` |
| `examples/pi-durable-ext` | pi-durable extension exposing a `pim_query` tool |
| `scripts/harness-smoke.sh` | envelope smoke test |
| `docs/` | [architecture](docs/architecture.md), [ADRs](docs/adr/README.md), [plan-001](docs/plans/plan-001-james-dixson-c3af0a/plan.md) |

## Build and test

You need stable Rust, pinned in `rust-toolchain.toml`. The commands below are the ones CI runs
(`.github/workflows/ci.yml`):

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The commands below cover the bindings, the benchmark and the probe:

```bash
# Python binding
uv run --with maturin --with pydantic --with pytest pytest crates/pim-py/tests

# Node / pi-durable example (needs the pi monorepo; see its README)
examples/pi-durable-ext/run-test.sh

# storage benchmark (ADR 0006)
cargo test -p pim-git --release --test bench -- --ignored --nocapture

# rule-engine probe (ADR 0007)
cargo test --manifest-path crates/pim-rules-probe/Cargo.toml --all-features
```

## CLI skill

Agent harnesses use pim as a CLI skill: the binary on `PATH`, `--json` on every call, and
[skills/pim/SKILL.md](skills/pim/SKILL.md) as the guide. There is no MCP server
([ADR 0010](docs/adr/0010-embedding-architecture.md)).

```bash
cargo install --path crates/pim-cli   # put `pim` on PATH
skills/install.sh                     # copy the skill to ~/.agents/skills, ~/.claude/skills, ~/.codex/skills
scripts/harness-smoke.sh              # envelopes + the init/create/claim/list/close loop
pim --json prime                      # agent context primer
```

A store is one journal; a namespace is one app instance inside it. Bindings and the AppSpecs
themselves live in the journal (`_config`), so a store is self-describing:

```bash
pim --json init --app issue                       # store + .pim/pim.toml; namespace `local` bound to issue
pim --json create "Write the docs" --priority p1  # app verb from apps/issue.app.edn (command create)
pim --json claim <id>                             # in_progress, assigned to you
pim --json ready                                  # builtin `readiness`, enabled by the issue spec
pim --json node list --open                       # generic verbs work on any namespace
pim --json app import apps/guidance.app.edn && pim --json app bind rules guidance  # a second app
pim --json --namespace rules remember "Run tests first" --scope repo
```

The shipped apps (`issue`, `guidance`, `provenance`, `process`, and the internal `_config`) are
authored as EDN app definitions in [`apps/*.app.edn`](apps/README.md). Each is compiled to
canonical AppSpec TOML, and that TOML is what a store imports, stores and hashes. Explicit
TOML input still works: `pim app import X.toml`, `pim init --app X.toml` and `--app-file X.toml`
accept AppSpec TOML, and the pre-EDN files are kept under `apps/compat/`.

PIM EDN documents are Lispy, declarative `.edn` files: a definition is instantiated into a
self-contained instance file that the `pim doc` commands operate on, freeze into SQLite and
restore. See [docs/pim-edn/](docs/pim-edn/operations.md) for the language, commands, the
process profile and limits.

```bash
pim --json doc validate plan.edn                  # exact file:line:col diagnostics
pim --json doc instantiate plan.edn run.edn       # a new instance (the full journal) in one file
pim --json doc ready run.edn                      # the issue app's readiness, in the document
pim --json doc claim run.edn research             # by alias, under a file lock
pim --json doc freeze run.edn run.db              # verbatim into SQLite; then `doc --frozen ...`
pim --json doc format plan.edn                    # canonical layout of a definition (explicit only)
```

The operator verified the skill in claude-code, codex and pi. All three returned the
`pim --json status` envelope (gate `pim-mol-m2f.12`; see
[docs/architecture.md](docs/architecture.md) §3.9).

## License

MIT, Copyright (c) 2026 James Dixson ([LICENSE](LICENSE)).
