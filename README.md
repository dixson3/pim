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
is an append-only journal of original operations (iotas). The default store is **LadybugDB**
(an embedded graph database, pinned to the release `LadybugDB/ladybug v0.22.3`, storage
version 49): it keeps the original iotas and an indexed graph rebuilt from them, committed
together in one native transaction per command. A persistent store is served by its own
private **owner** process, so several CLI, Node and Python clients can use one store at once.
The **git** journal (`refs/pim/<ns>/`, no working-tree files) remains a supported explicit
backend. **SQLite is retired**: pim refuses every SQLite store unchanged
([ADR 0006](docs/adr/0006-storage-backends.md), amendment 2026-11-17).

Status: plan-001 experiment build, version 0.1.0. The decisions are recorded in
[docs/adr/](docs/adr/README.md). The consolidated design, benchmarks, deferred list and
follow-on objective are in [docs/architecture.md](docs/architecture.md).

## Layout

| Path | What |
| :-- | :-- |
| `crates/pim-core` | model, ids, journal trait, merge, transactional `Store`, AppSpec validator, readiness, gates, triggers. Has no front-end dependencies |
| `crates/pim-cli` | the `pim` binary: global `--store`/`--namespace`/`--app`; `init`, `app`, `namespace`; generic `node`, `edge`, `label`, `comment`, `formula pour`, `ref` (verbs on the DAG's shape); plus the bound app's verbs from its `[[commands]]` — templates, and builtins the spec enables such as issue `ready`/`resolve`/`gate` and provenance `pending`, and the process app's `run` ([ADR 0012](docs/adr/0012-cli-surface-and-journal-bindings.md), Amendment 1); `doc` for PIM EDN documents. Every command emits a `--json` envelope |
| `crates/pim-document` | the PIM EDN document language: reader, lossless source model, declaration and app-definition compiler, diagnostics ([docs/pim-edn/](docs/pim-edn/reference.md)) |
| `crates/pim-ladybug` | `LadybugStore`, the default store: original iotas + reducer records in LadybugDB, safe-open format admission, verified rebuild, import/export |
| `crates/pim-owner` | the per-store owner (one writable database per store, private Unix socket, protocol v1), client and `pim owner` verbs; Git-common-dir store location |
| `crates/pim-git` | `GitJournal`, the git backend (gix, grite WAL format), with push-rebase sync |
| `crates/pim-formula` | formula TOML parser, hydrator and pour |
| `crates/pim-node` | Node binding (napi-rs 3); packages bundle a verified `pim-owner` |
| `crates/pim-py` | Python binding (pyo3 + maturin, generated pydantic models); wheels bundle a verified `pim-owner` |
| `crates/pim-regression` | non-published regression harness: historical H0 corpus runner (keeps a test-only SQLite reference reader for historical evidence), LadybugDB parity, `defaults_retirement`, the `pim-ladybug-bench` measurement binary |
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

# LadybugDB vs the captured SQLite baseline, 10k nodes / 20k edges (ADR 0006 amendment)
scripts/bench-ladybug.sh

# historical memory/git journal benchmark (ADR 0006, 2026-10-22)
cargo test -p pim-git --release --test bench -- --ignored --nocapture

# installed-package checks (macOS arm64 / Linux x86_64 packages with the bundled owner)
scripts/check-ladybug-packages.sh

# rule-engine probe (ADR 0007)
cargo test --manifest-path crates/pim-rules-probe/Cargo.toml --all-features
```

## Platforms and install

| target | status |
| :-- | :-- |
| macOS arm64 (macOS 14 or later) | supported: CLI, owner, Node and Python packages built and checked (`scripts/check-ladybug-packages.sh`, 65/65). Packages bundle Homebrew OpenSSL 4 relinked to `@loader_path` and are ad-hoc signed, not notarized |
| Linux x86_64 (glibc 2.39 or later, OpenSSL 3, GLIBCXX 3.4.31) | packages cross-built on arm64 Linux and checked in an emulated amd64 container (60/60); not yet run on real x86_64 hardware. Wheel tag `linux_x86_64`, not manylinux |
| anything else | refused: the build pins per-target native archives and the packager exits 3; owners report `unsupported` |

The native engine is the immutable `LadybugDB/ladybug v0.22.3` release archive with recorded
SHA-256 checksums (`crates/pim-ladybug/native/ladybug-native.lock.json`, forced through
`.cargo/config.toml`); a build that would select another library fails. `cargo install --path
crates/pim-cli` gives a `pim` that is its own owner executable. Node and Python packages ship
`pim-owner` plus `pim-owner.manifest.json` next to the native library and verify the platform,
identity and SHA-256 before starting it.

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
themselves live in the journal (`_config`), so a store is self-describing.

Store resolution: `--store URI` (`ladybug:DIR`, `ladybug-memory:` or `git:PATH`), else the
`store` key of the nearest `.pim/pim.toml`, else an implicit LadybugDB store. Inside a git
repository the implicit store is `<git-common-dir>/pim/store`, shared by every linked
worktree. Outside git it is `<cwd>/.pim/store`. An explicitly configured `git:` store stays
git. pim never creates an empty store in place of history it cannot read: it refuses a
`sqlite:` locator, a `.pim/pim.db` file, or a git journal that already holds `refs/pim/*`
history, and changes nothing. The first command against a persistent store starts that
store's owner (`pim owner serve`, launched from the running `pim` itself, never found on
`PATH`). The owner exits after 5 minutes idle; `PIM_OWNER_IDLE_TIMEOUT_MS` sets the delay
for owners started by that command. Use `pim owner status|stop|locate --store-dir DIR` to
inspect or stop one.

```bash
pim --json init --app issue                       # LadybugDB store; namespace `local` bound to issue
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
self-contained instance file that the `pim doc` commands operate on, freeze into a LadybugDB
store and restore. See [docs/pim-edn/](docs/pim-edn/operations.md) for the language, commands, the
process profile and limits.

```bash
pim --json doc validate plan.edn                  # exact file:line:col diagnostics
pim --json doc instantiate plan.edn run.edn       # a new instance (the full journal) in one file
pim --json doc ready run.edn                      # the issue app's readiness, in the document
pim --json doc claim run.edn research             # by alias, under a file lock
pim --json doc freeze run.edn run.db              # verbatim into a LadybugDB store; then `doc --frozen ...`
pim --json doc format plan.edn                    # canonical layout of a definition (explicit only)
```

The operator verified the skill in claude-code, codex and pi. All three returned the
`pim --json status` envelope (gate `pim-mol-m2f.12`; see
[docs/architecture.md](docs/architecture.md) §3.9).

## License

MIT, Copyright (c) 2026 James Dixson ([LICENSE](LICENSE)).
