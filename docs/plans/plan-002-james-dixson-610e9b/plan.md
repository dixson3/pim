---
type: Plan
okf_spec: OKF-PLAN
description: 'Store-backed pim CLI: node/edge CRUD, AppSpec-validated writes, unified
  store open (D1/D2), issue-loop and guidance conveniences'
id: plan-002-james-dixson-610e9b
author: james-dixson
created: '2026-10-22'
status: ready-for-approval
---
# Plan: Store-backed pim CLI: node/edge CRUD, AppSpec-validated writes, unified store open (D1/D2), issue-loop and guidance conveniences

**ID:** plan-002-james-dixson-610e9b
**Author:** james-dixson
**Created:** 2026-10-22
**Status:** ready-for-approval

## Objective
Give the `pim` CLI a complete, store-backed node/edge surface so an agent can record, read,
update and close memories without a formula: `pim node create|show|update|close|reopen|list`,
`pim edge add|rm`, `pim label add|rm`, `pim comment`, plus issue-loop (`claim`, `close
--reason`) and guidance (`remember`, `recall`) conveniences. Every write is validated against
the active AppSpec (`--app`, defaulting to `.pim/app.toml`). All commands open the store the
same way, following ADR 0006 (git project-local when inside a repository, `.pim/pim.db`
otherwise, `--db`/`--git` to override), which also retires `pim ready --iotas` (D1/D2 in
`docs/architecture.md`). Bindings keep their current surface; follow-on beads record the
wrapper work.

## Motivation
plan-001 delivered a nine-crate workspace and a CLI shaped by its experiments: `formula
pour` is the only create path, `gate resolve` the only update path, and `ready` reads a
JSONL file instead of the store. `Store::apply` already supports every op the CLI needs
(`Create`, `Set`, `Close`, `Reopen`, `Tombstone`, `EdgeAdd/Remove`, `LabelAdd/Remove`,
`Comment`) and `AppSpec` already validates kinds, required props, label sets, edge types and
status transitions — none of it reachable from a shell. The operator noticed this gap the
day plan-001 landed (bead `pim-yzx`). Without it the `pim` skill installed in claude-code,
codex and pi cannot do the one thing beads does: record an issue. `docs/architecture.md`
lists the shared store-open (D1, D2) as the first follow-on item; doing it here avoids a
fourth copy of `StoreArgs`.

## Upstream Issues
| Issue | Title | Disposition | Notes | Resolved By |
|-------|-------|-------------|-------|-------------|

no-upstream-issues: `gh issue list --repo dixson3/pim --state open --limit 10` returned `[]` on 2026-10-22 (#1 is the closed plan-001 tracker). Local bead `pim-yzx` is the originating follow-on and is resolved by this plan. The coarse tracking issue for this plan (AGENTS.md convention) is filed at execute start via `/yf-beads-upstream` and stamped with `stamp-tracker`; it is not a plan issue.

## Investigation Findings
No experiments were dispatched. Every question this plan raises is answered by code or an
accepted ADR, read during scoping (2026-10-22):

| Question | Answer | Source |
| :-- | :-- | :-- |
| Does the core support the ops the CLI needs? | Yes: `Op::{Create,Set,Close,Reopen,Tombstone,EdgeAdd,EdgeRemove,LabelAdd,LabelRemove,Comment}`; `Mutation::{create,on,edge_add}` builders; `Store::apply` returns `ApplyReport.created` | `crates/pim-core/src/model.rs:103-170`, `store.rs:55-130,261` |
| Can writes be validated against an AppSpec? | Yes: `Store::with_appspec`, `AppSpec::{prepare_op,check_create,transition_allowed,kind,edge_type,label_set}` | `crates/pim-core/src/appspec.rs:366-600`, `store.rs:193` |
| How do commands open the store today? | Each of `formula.rs`, `gate.rs`, `ref_cmd.rs`, `prime.rs` carries its own `--db .pim/pim.db` (+ `--git` in ref only); `ready.rs` takes `--iotas <jsonl>` and never opens a store | `crates/pim-cli/src/*.rs` |
| What default does ADR 0006 want? | git project-local when inside a repository, `.pim/pim.db` fallback; sqlite for central. "CLI-wide change… owed to the front-end work" | `docs/adr/0006-storage-backends.md:143-149` |
| What statuses/transitions exist for the issue app? | task: open → in_progress/blocked/deferred/closed, etc.; `initial_status` per kind | `apps/issue.toml:18-105` |
| Does the guidance app model `remember`? | kinds `rule`/`guidance` with `text` prop, one `scope:*` label, `supersedes` edge; statuses active/superseded/retired | `apps/guidance.toml` |
| Error/exit contract? | `Envelope::error(code,…)`, `exit_code_for`: 0 ok, 2 invalid_args **and appspec_violation**, 3 not_found, 4 conflict, 5 db_busy. An AppSpec rejection (bad kind, missing required prop, illegal transition, undeclared edge type) is `appspec_violation` / exit 2 via `Error::exit_code()` through `Envelope::from_error`; the CLI's own `exit_code_for` lacks that arm today (maps to 1) — 1.1 adds `"appspec_violation" => 2` and the `ERROR_CODES` entry so CLI-built rejections (e.g. 3.2's G3 check) exit 2 too. A blocking cycle is `conflict` / exit 4 | `crates/pim-cli/src/envelope.rs:49-118`, `pim-core/src/error.rs` (`AppSpecViolation`), `store.rs:454-457` |
| Test harness? | `crates/pim-cli/tests/{cli,formula_pour,gate_cli,prime,ready,ref_cmd}.rs` with `tempfile` | `crates/pim-cli/Cargo.toml:23` |

## Approach
Four layers, each an epic, in dependency order:

1. **Shared store open** (`crates/pim-cli/src/store.rs`): one `StoreArgs` (`--db`, `--git`,
   `--ns`, `--replica`, `--app`, `--no-app`) and one `open(&StoreArgs) -> OpenedStore` that
   implements ADR 0006 discovery, loads the AppSpec (explicit `--app` → `.pim/app.toml` →
   none-with-`--no-app`), and returns a `Store` already configured with `with_appspec` and
   `with_blocking_edge_types`. Existing commands migrate onto it; `ready` drops `--iotas`.
2. **Node and edge verbs** (`node.rs`, `edge.rs`, `label.rs`, `comment.rs`): thin clap
   wrappers that build `Mutation`s and call `Store::apply`; the AppSpec rejects what it
   should and the envelope carries the stable code. `list` supports `--kind`, `--status`,
   `--label`, `--open/--closed`, and a `tabled` human rendering.
3. **Conveniences**: `pim claim`/`pim close` on the issue app, `pim remember`/`pim recall`
   on the guidance app — each is a named composition of layer-2 mutations, not new core.
4. **Surface updates**: `prime` command table, `skills/pim/SKILL.md`, harness smoke, README;
   ADR 0012 records the CLI surface and the discovery rule; follow-on beads for the binding
   wrappers.

Decisions taken at scoping (S1–S5) and their basis:

| # | Decision | Basis |
| :-- | :-- | :-- |
| S1 | Absorb D1/D2 (shared store open with ADR 0006 defaults; `ready` reads the store) | the CRUD verbs need an open anyway; a fourth `StoreArgs` copy is the thing to avoid |
| S2 | AppSpec validation on by default via `--app` → `.pim/app.toml`; `--no-app` for raw writes | matches ADR 0003 (open kind + AppSpec validated at apply); keeps D17 lint small |
| S3 | Conveniences in scope: `remember`/`recall`, `claim`/`close --reason`, `comment`, table output for `list` | operator choice; all compose existing ops |
| S4 | Skill updated; napi/pyo3 wrappers deferred to follow-on beads filed by this plan | keeps the plan CLI-only; bindings already expose `Store::apply` |
| S5 | No new core ops; anything the AppSpec cannot express stays on the ADR 0007 deferred list | plan does not reopen accepted ADRs |

Edge direction follows `apps/issue.toml`: `pim edge add <from> <to> --type blocks` writes
the iota on `from` (the dependent), as `bd dep add` does.

## Epics

### Epic 1: Shared store open and discovery (D1/D2)
- Issue 1.1: Store-open module `crates/pim-cli/src/store.rs` — `StoreArgs` (`--db`, `--git`, `--ns`, `--replica`, `--app`, `--no-app`) and `open(&StoreArgs, cwd: &Path) -> Result<Opened>` implementing ADR 0006: explicit `--git`/`--db` win; else if a git repository encloses `cwd` use `GitJournal` on it; else `<cwd>/.pim/pim.db`. Backend dispatch is CLI-only: `enum Opened { Sqlite(Store<SqliteJournal>), Git(Store<GitJournal>) }` with a `with_store(|s| ...)` helper (no `Box<dyn Journal>` impl in `pim-core`, S5). AppSpec resolution returns `Option<AppSpec>`: `--app <path>` → `<cwd>/.pim/app.toml` if present → `None`; `--no-app` forces `None`. **Each verb declares `AppPolicy::Required | Optional`**: node/edge/label/comment/claim/remember/recall are `Required` (error `invalid_args` naming the missing file unless `--no-app`); `ref`, `gate`, `formula pour`, `prime`, `ready` are `Optional` and keep today's unvalidated behaviour when no app resolves — so migrating them changes nothing where no `.pim/app.toml` exists, and where one does, `formula pour` becomes validated (acknowledged change, tested in 1.2). Also adds `"appspec_violation" => 2` to `envelope::exit_code_for` and `ERROR_CODES` with a unit test. Discovery takes `cwd` explicitly so unit tests never `set_current_dir`; chdir coverage lives only in integration tests via `Command::current_dir` on a `tempfile` repo, never the development repo
- Issue 1.2: Migrate `ref`, `gate`, `formula`, `prime` onto `StoreArgs`/`open` with `AppPolicy::Optional`; delete their private `open_store` copies; existing integration tests pass unchanged except for flag help text; one new test shows `formula pour` rejected with `appspec_violation` when a `.pim/app.toml` that lacks the formula's kinds is present, and accepted with `--no-app`
  - depends-on: 1.1
- Issue 1.4: `pim init [--app issue|guidance|provenance|<path>]` — creates `.pim/`, copies the named shipped AppSpec (embedded in the binary via `include_str!` of copies kept under `crates/pim-cli/apps/`, synced from `apps/*.toml` by a unit test that asserts byte-equality, so the crate stays packageable standalone) to `.pim/app.toml`, and creates the sqlite journal when no git repository encloses `cwd`; idempotent, refuses to overwrite an existing `app.toml` without `--force`; this is the bootstrap S2's default depends on
  - depends-on: 1.1
- Issue 1.3: `pim ready` reads the store — drop `--iotas`, take `StoreArgs`; `--app` continues to select the AppSpec (default from the opened store); `--explain` unchanged; rewrite `tests/ready.rs` to seed a tempfile store via the CLI
  - depends-on: 1.2

### Epic 2: Node and edge verbs
- Issue 2.1: Node create and show — `pim node create --kind K [--prop k=v]... [--label L]... [--by A]` (props parsed as JSON when valid, else string; `prepare_op` fills `initial_status`; `check_create` enforces required props); `pim node show <id>` (full id or unique prefix) returning the serialized `Node`; envelope `data` = `{backend, ns, app, node}`; integration tests in `crates/pim-cli/tests/node_cli.rs` on sqlite and git backends (`node_sqlite_*`, `node_git_*`) including a required-prop rejection asserting `appspec_violation`
  - depends-on: 1.1
- Issue 2.2: Node update, close, reopen, tombstone — `pim node update <id> [--set k=v]... [--status S] [--add-label L] [--rm-label L]` (status change checked by `transition_allowed`, rejected with `appspec_violation` / exit 2); `pim node close <id> [--reason R]`; `pim node reopen <id>`; `pim node rm <id>` (Tombstone, `--yes` required); tests cover an illegal transition and a tombstoned node rejecting a later write
  - depends-on: 2.1
- Issue 2.3: Node list — `pim node list [--kind K] [--status S] [--label L] [--open|--closed] [--limit N]` over `Store::nodes(ns)`; JSON `data.nodes` sorted by `created_at`; human rendering as a `tabled` table (id prefix, kind, status, title-or-text prop, labels); tests assert filter semantics and that `--json` output is unaffected by table rendering
  - depends-on: 2.1
- Issue 2.4: Edge verbs — `pim edge add <from> <to> --type T [--prop k=v]...` (undeclared edge type → `appspec_violation`; blocking-cycle rejection surfaces as `conflict` / exit 4); `pim edge rm <from> <edge-id>`; `pim edge list <id> [--incoming]`; tests include a cycle attempt across two nodes
  - depends-on: 2.1
- Issue 2.5: Comment — `pim comment <id> <text> [--by A]` (`Op::Comment`); `node show` already renders comments; test round-trips through rebuild
  - depends-on: 2.1

### Epic 3: Issue-loop and guidance conveniences
- Issue 3.1: Issue loop — `pim claim <id> [--by A]` (status → `in_progress`, prop `assignee`=A; refuses with `conflict` if already claimed by another actor) and top-level `pim close <id> --reason R` as an alias of `node close`; requires the opened app to define an `in_progress` status for the node's kind, else `invalid_args`; tests on `apps/issue.toml`
  - depends-on: 2.2
- Issue 3.2: Guidance — `pim remember "<text>" --scope S [--kind rule|guidance] [--supersedes <id>]` creates the node with `scope:S` label and, when `--supersedes` is given, adds the `supersedes` edge and moves the old node to `superseded`; `pim recall [--scope S] [--kind K]` lists active nodes with their `text`; the CLI also enforces G3 (a `--supersedes` target must have the same kind) since the AppSpec cannot; tests on `apps/guidance.toml` including supersession and a cross-kind refusal
  - depends-on: 2.2, 2.4

### Epic 4: Surface, docs, follow-ons
- Issue 4.1: `prime` command table and `--help` text updated for every new verb; `pim prime` store summary reports the discovered backend and app
  - depends-on: 1.3, 2.3, 2.4, 2.5, 3.1, 3.2
- Issue 4.2: Skill and smoke — `skills/pim/SKILL.md` command table and rules cover node/edge/label/comment/claim/remember/recall and the discovery rule; `scripts/harness-smoke.sh` additionally creates, lists and closes a node in a tempfile store and asserts the envelopes; `skills/install.sh` re-run (operator-side effect outside the repo: documented as a manual step in the issue's close note, not run by tests)
  - depends-on: 4.1
- Issue 4.3: ADR 0012 `docs/adr/0012-cli-node-surface.md` — the verb set, the store-discovery rule, the AppSpec-default rule, and what is deliberately absent (bulk/batch create, `--graph`, metadata CAS); `docs/architecture.md` D1/D2 rows marked done and README command list updated
  - depends-on: 4.1
- Issue 4.4: Follow-on beads — file `pim-node` and `pim-py` wrapper beads (create/show/update/close/list/edge over the binding) with `discovered-from` this plan's epic, and close `pim-yzx` as resolved by this plan
  - depends-on: 4.2

## Gates

### Start Gate (mandatory)
- Type: human
- Approvers: operator

### Capability Gate: Rust toolchain
- Type: auto
- Condition: stable Rust with cargo, rustfmt and clippy on PATH and the workspace builds
- Test: cargo --version && cargo clippy --version && cargo build -q -p pim-cli
- Blocks: 1.1
- Instructions: `rustup toolchain install stable && rustup component add rustfmt clippy`
- gate_type: auto
- test_class: probe
- cwd: .

### Reconcile Gate
- Type: auto (all execution beads closed)
- Blocks: reconcile step

## Risks & Mitigations
| # | Risk | Severity | Mitigation |
| :-- | :-- | :-- | :-- |
| R1 | Git discovery picks the pim development repo itself during tests and writes `refs/pim/*` into it | med | 1.1 tests set cwd to a `tempfile` repo; plan-001's rule (no test touches the dev repo's `.git`) is restated in 1.1 |
| R2 | `.pim/app.toml` default breaks existing `ref`/`gate`/`formula` callers, or silently starts validating `formula pour` | med | 1.1's `AppPolicy` makes the app `Optional` for those verbs; the one real behaviour change (`formula pour` validated when an app file exists) is tested in 1.2 and recorded in ADR 0012; 1.4 provides the bootstrap so `Required` verbs have a path to a valid app |
| R3 | Prop values: `--prop confidence=0.9` must become a JSON number for the provenance app's rules, but `--prop title=123` should stay a string | low | 2.1 parses JSON first and falls back to string; `--prop-str k=v` forces string; documented in SKILL.md |
| R4 | Edge direction confusion between `pim edge add` and beads `bd dep add` | low | 2.4 copies the direction rule verbatim from `apps/issue.toml` header and prints it in `--help` |
| R5 | `claim` semantics diverge from beads (pool aliases, idempotent re-claim) | low | 3.1 implements only idempotent self-claim + conflict on foreign claim; pools are out of scope and listed in ADR 0012 |
| R6 | Migrating `ready` off `--iotas` breaks plan-001's SC5b test fixtures | low | 1.3 rewrites `tests/ready.rs` to seed via the CLI; the `pim-core` readiness unit tests are untouched |

## Success Criteria
| # | Criterion | Verification | Discharged-by |
| :-- | :-- | :-- | :-- |
| SC1 | Workspace builds, lints and tests green | `cargo fmt --check && cargo clippy --workspace -- -D warnings && cargo test --workspace` → exit 0 | 1.1, 2.1 |
| SC2 | One store-open implementation; no per-command copies remain | `test "$(grep -l 'fn open_store' crates/pim-cli/src/*.rs \| wc -l)" -eq 0 && test -f crates/pim-cli/src/store.rs` → exit 0 | 1.1, 1.2 |
| SC3 | ADR 0006 discovery is tested for git, sqlite-fallback and explicit-override branches | `cargo test -p pim-cli discovery -- --list \| grep -q discovery && cargo test -p pim-cli discovery` → exit 0 | 1.1 |
| SC4 | `pim ready` has no `--iotas` flag and reads the store | `cargo run -q -p pim-cli -- ready --help \| grep -q -- --db && ! cargo run -q -p pim-cli -- ready --help \| grep -q -- --iotas` → exit 0 | 1.3 |
| SC4b | `pim init` bootstraps `.pim/app.toml` from a shipped app | `cargo test -p pim-cli init_ -- --list \| grep -q init_ && cargo test -p pim-cli init_` → exit 0 | 1.4 |
| SC5 | Node CRUD verbs exist and are integration-tested on both backends | `cargo test -p pim-cli node_ -- --list \| grep -q node_git_ && cargo test -p pim-cli node_ -- --list \| grep -q node_sqlite_ && cargo test -p pim-cli node_` → exit 0 | 2.1, 2.2, 2.3 |
| SC6 | AppSpec rejects an illegal transition and a missing required prop with code `appspec_violation` / exit 2 | `grep -q appspec_violation crates/pim-cli/tests/node_cli.rs && cargo test -p pim-cli appspec_reject -- --list \| grep -q appspec_reject && cargo test -p pim-cli appspec_reject` → exit 0 | 2.1, 2.2 |
| SC7 | Edge verbs exist; a blocking cycle is rejected | `cargo test -p pim-cli edge_ -- --list \| grep -q edge_ && cargo test -p pim-cli edge_` → exit 0 | 2.4 |
| SC8 | Comment round-trips through rebuild | `cargo test -p pim-cli comment -- --list \| grep -q comment && cargo test -p pim-cli comment` → exit 0 | 2.5 |
| SC9 | Issue loop and guidance verbs tested against the shipped apps | `cargo test -p pim-cli convenience -- --list \| grep -q convenience && cargo test -p pim-cli convenience` → exit 0 | 3.1, 3.2 |
| SC10 | Harness smoke exercises create/list/close end-to-end | `grep -q 'node create' scripts/harness-smoke.sh && bash scripts/harness-smoke.sh` → exit 0 | 4.2 |
| SC11 | Skill documents every new verb | `for v in "node create" "node list" "edge add" comment claim remember recall; do grep -q "$v" skills/pim/SKILL.md \|\| exit 1; done` → exit 0 | 4.1, 4.2 |
| SC11b | `pim prime` lists every new verb in its command table | `for v in "node create" "edge add" comment claim remember recall; do cargo run -q -p pim-cli -- --json prime \| grep -q "$v" \|\| exit 1; done` → exit 0 | 4.1 |
| SC12 | ADR 0012 exists with a Decision section and architecture D1/D2 are marked done | `grep -q '^## Decision' docs/adr/0012-cli-node-surface.md && grep -Eq 'D1 \|.*\| (done\|landed)' docs/architecture.md` → exit 0 | 4.3 |
| SC13 | Follow-on binding beads exist and pim-yzx is closed | `bd list --json \| grep -q 'pim-node' && bd show pim-yzx --json \| jq -e '.[0].status == "closed"'` → exit 0 | 4.4 |
