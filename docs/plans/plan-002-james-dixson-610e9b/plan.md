---
type: Plan
okf_spec: OKF-PLAN
description: 'Store-backed pim CLI: node/edge CRUD, AppSpec-validated writes, unified
  store open (D1/D2), issue-loop and guidance conveniences'
id: plan-002-james-dixson-610e9b
author: james-dixson
created: '2026-10-22'
status: reconciling
deliverable_class: standard
fingerprint: 8bbebd667d4bec455ac5af938a1122541d4cb7f3f4135c5b1b5c3a8bc0217ea6
epic: pim-mol-wam
---
# Plan: Store-backed pim CLI: node/edge CRUD, AppSpec-validated writes, unified store open (D1/D2), issue-loop and guidance conveniences

**ID:** plan-002-james-dixson-610e9b
**Author:** james-dixson
**Created:** 2026-10-22
**Status:** reconciling
**Deliverable-class:** standard
**Epic:** pim-mol-wam
**Fingerprint:** 8bbebd667d4bec455ac5af938a1122541d4cb7f3f4135c5b1b5c3a8bc0217ea6

## Objective
Give the `pim` CLI a complete, store-backed surface with three orthogonal global options —
`--store <uri>` (physical journal), `--namespace <ns>` (sub-store / app instance), `--app
<name>` (interpretation) — and two verb families: **generic DAG verbs** (`node`, `edge`,
`label`, `comment`, `ready`) that work on any namespace, and **app verbs** declared as data in
an AppSpec's `[[commands]]` section (e.g. `remember`, `recall`, `claim`, `close`) that are
available only when a namespace is bound to that app. Namespace→app bindings and the AppSpec
documents themselves live **inside the journal** (reserved `_config` namespace), so a store
is self-describing across clones, syncs and central deployments; `pim app
import|export|list|bind` move specs in and out. Every node is stamped with the app and spec
hash it was created under. All commands open the store one way (ADR 0006 discovery, D1/D2).

## Motivation
plan-001 left a CLI shaped by its experiments: `formula pour` is the only create path and
`ready` reads a JSONL file. The core already supports every op the CLI needs and `AppSpec`
already validates kinds, props, labels, edge types and transitions — none of it reachable
from a shell (bead `pim-yzx`). A first draft of this plan (reviews/pass-1..3) put the active
app in a file, `.pim/app.toml`, resolved per invocation. The operator rejected that model on
2026-10-22: an AppSpec *is the interpretation of a namespace*, so the binding belongs with the
data, several apps must coexist in one store, and one app must be instantiable several times
(one namespace each). A file next to the store cannot follow a central sqlite store or a bare
git repository; a journal-resident binding can. This revision supersedes that draft.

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

| Can edges cross namespaces today? | Yes: `validate` resolves `edge.to` in the whole projection with no namespace check (uncorroborated by a test; 2.4 adds one) | `crates/pim-core/src/store.rs:445-447` |
| Is `Namespace` on every iota? | Yes; `Store::nodes(ns)` filters by it | `model.rs:205-206`, `store.rs:230` |

## Approach

### Model (core `Store`/journal/merge untouched; `AppSpec` gains a parse-only section)

```text
store      = one journal (sqlite file | git repo/bare repo)        --store sqlite:PATH | git:PATH
namespace  = a sub-store; the unit an app is bound to               --namespace NS   (default from config)
app        = an AppSpec document, content-addressed by blake2b hash --app NAME       (implied by the binding)
```

Reserved namespace `_config` holds three node kinds, validated by a built-in `_config` spec:

| kind | props | purpose |
| :-- | :-- | :-- |
| `appspec` | `name`, `version`, `toml` (full document), `hash` | the spec itself; immutable; a new version is a new node |
| `binding` | `namespace`, `appspec` (node id), `active` | which spec validates a namespace; rebinding closes the old binding node |
| `settings` | `default_namespace`, `codec` | store-level defaults; `codec = "none"` is the **reserved seam for encryption-at-rest (plan-003)** — `open()` refuses any other value with `unsupported` so an encrypted store is never misread as plaintext |

Every node created under a bound namespace is stamped `app = "<name>"` and `app_hash =
"<hash>"` (props, set by the CLI before `apply`), so the journal says which spec each node
was validated against; D17's projection lint can later diff a namespace against a newer spec.
`.pim/pim.toml` is **local-only**: `store` URI, `replica`, optional `default_namespace`
override. It is never the source of truth.

### Resolution order at every invocation

1. store: `--store` → `.pim/pim.toml` `store` → ADR 0006 discovery (git repo enclosing cwd →
   `git:`; else `sqlite:.pim/pim.db`).
2. namespace: `--namespace` → `pim.toml` → `_config/settings.default_namespace` → error.
3. app: the namespace's active `binding` → `--app` must equal it or error `conflict`; an
   unbound namespace with `--app` → error `invalid_args` ("bind first"); unbound and no
   `--app` → **generic mode**.

**One spec per `Store` handle.** `Store` carries a single `Option<AppSpec>` applied to every
namespace (measured: red-team pass 4 spike). The CLI therefore sequences: open with no spec →
fold `_config` (reads need none) → `_config` writes run under the built-in `_config` spec →
`with_appspec(bound_spec)` (which also resets `blocking_edge_types`) before any user-namespace
write. `Opened::with_spec(spec)` re-attaches per variant; a command never writes to `_config`
and a user namespace in the same `apply`.

**Merge semantics for `_config`.** `appspec` nodes are keyed by content hash: `import` is a
no-op when a node with that `hash` exists, and two replicas importing the same document
converge to two nodes with equal `hash` that resolve identically. A binding is resolved as the
open `binding` node for the namespace with the greatest `(created_at, node id)`; a merge that
leaves two open bindings is reported by `pim app list` as `ambiguous` and `bind` repairs it by
closing the losers. Resolution never depends on node id alone.

### Verb families

| Family | Verbs | Available when |
| :-- | :-- | :-- |
| store/config | `init`, `app import\|export\|list\|show\|bind\|unbind`, `namespace list\|create\|default`, `status`, `prime` | always |
| generic DAG | `node create\|show\|update\|close\|reopen\|rm\|list`, `edge add\|rm\|list`, `label add\|rm`, `comment`, `ready`, `ref …`, `gate …`, `formula pour` | always; on a bound namespace they are validated by the binding's spec; `--raw` bypasses validation and stamps the actor `raw:<actor>` |
| app verbs | whatever the bound spec's `[[commands]]` declares | only on a bound namespace; `pim --namespace NS --help` renders them |

### App commands as data (hybrid)

`[[commands]]` in an AppSpec declares verbs with two template kinds — **create** and
**update** — plus **list** filters. No expressions: `{arg}` substitution and `{actor}`,
`{now}` only.

```toml
[[commands]]
name = "remember"
description = "record a rule or guidance"
args = [{ name = "text", positional = true }, { name = "scope", flag = true, required = true },
        { name = "kind", flag = true, default = "rule", enum = ["rule", "guidance"] },
        { name = "supersedes", flag = true, node = true }]
[commands.create]
kind = "{kind}"; props = { text = "{text}" }; labels = ["scope:{scope}"]
edges = [{ when = "supersedes", to = "{supersedes}", type = "supersedes", then_set_target = { status = "superseded" } }]

[[commands]]
name = "claim"
args = [{ name = "id", positional = true, node = true }]
[commands.update]
set = { status = "in_progress", assignee = "{actor}" }
refuse_if = { assignee_set_to_other = true }

[[commands]]
name = "recall"
[commands.list]
filter = { status = "active" }; show = ["text", "labels"]
```

A generic runner in `pim-cli` expands a command into `Mutation`s and calls `Store::apply`;
cross-node constraints the spec cannot express are carried by a **closed set of named checks**
in the runner — exactly two: `same_kind` (edge template; guidance G3) and
`assignee_set_to_other` (`refuse_if`; issue `claim`). Adding a third is an ADR amendment.

### Decisions

| # | Decision | Basis |
| :-- | :-- | :-- |
| S1 | Absorb D1/D2: one store open, `ready` reads the store | fourth `StoreArgs` copy is what to avoid |
| S2 | Namespace is the app instance; binding and spec live in `_config` inside the journal | operator direction 2026-10-22; a file cannot follow a central store |
| S3 | Hybrid: generic verbs in Rust, app verbs from `[[commands]]` with create/update/list templates only | config-driven apps without a DSL (ADR 0011 defers expressions) |
| S4 | Nodes stamped `app`/`app_hash` as props | journal self-describing; enables D17 lint; no core change |
| S5 | `pim app import/export` round-trips a spec as a TOML file; `bind` is explicit, `init` does import+bind+default in one step | operator request |
| S6 | Skill updated; napi/pyo3 wrappers deferred to follow-on beads | keeps the plan CLI-only |
| S8 | Reserve the encryption seam, do not build it: `settings.codec`, a single `config.rs` read/write path, no plaintext assumptions outside `pim-core` | plan-003 (encryption-at-rest, envelope keys per namespace) folds in without a journal migration |
| S7 | No changes to `Store`, journals or merge; `pim-core::appspec` gains a parse-only `[[commands]]` section (3.1); `_config` validation is an ordinary AppSpec compiled into the binary | plan does not reopen accepted ADRs |

## Epics

### Epic 1: Store, namespace and app resolution
- Issue 1.1: Store-open module `crates/pim-cli/src/store.rs` — `GlobalArgs` (`--store`, `--namespace`, `--app`, `--replica`, `--raw`) as clap global options; `open(&GlobalArgs, cwd: &Path) -> Result<Opened>` with `enum Opened { Sqlite(Store<SqliteJournal>), Git(Store<GitJournal>) }` and a `with_store` helper (CLI-only); store URI parsing (`sqlite:PATH`, `git:PATH`) and ADR 0006 discovery from an explicit `cwd` (never `set_current_dir`); `.pim/pim.toml` local overrides; `"appspec_violation" => 2` added to `envelope::exit_code_for` and `ERROR_CODES`; unit tests per branch on tempfile paths
- Issue 1.2: `_config` namespace — built-in `_config` AppSpec (kinds `appspec`, `binding`, `settings`; a `namespace` kind recording created user namespaces so `namespace list` has something to list) compiled in; `Resolved { ns, binding: Option<Binding>, spec: Option<AppSpec> }` computed by folding `_config` at open; `settings.codec` read first and any value other than `"none"` refused with `unsupported` (reserved for plan-003 encryption); all `_config` reads and writes go through one `config.rs` module (`fold`, `write`) so a payload codec can be inserted at one point later; spec attach/swap sequencing per the Approach (`Opened::with_spec`); binding resolution by `(created_at, node id)` and `appspec` dedup by `hash`; resolution order and the `conflict`/`invalid_args` errors; `_config` is rejected as a user namespace for generic verbs and `--raw` is refused on it; tests `resolve_ns_*` cover bound, unbound, mismatched `--app`, missing default namespace, and a two-replica `MemoryJournal` merge that yields duplicate bindings and checks the deterministic winner
  - depends-on: 1.1
- Issue 1.3: `pim app` verbs — `import <file> [--name N]` (stores the document as an `appspec` node, content-hash dedup, prints name+hash), `export <name>[@hash] [-o file]` (round-trips byte-exact), `list`, `show <name>`, `bind <ns> <name>[@hash]` (closes any active binding, creates the new one; refuses if the namespace has nodes whose `app` stamp differs unless `--force`), `unbind <ns>`; `pim namespace list|create|default <ns>`; tests include import→export byte-equality and rebind; integration test `init_creates_and_binds` lives with 1.4
  - depends-on: 1.2
- Issue 1.4: Init verb `pim init [--app issue|guidance|provenance|<file>] [--namespace NS]` — creates the store if absent (sqlite when no enclosing git repo), writes `.pim/pim.toml`, imports the named shipped spec (copies under `crates/pim-cli/apps/` kept byte-equal to `apps/*.toml` by a unit test), creates and binds the namespace, sets it as default; idempotent; `--force` to rebind
  - depends-on: 1.3
- Issue 1.5: Migrate `ref`, `gate`, `formula`, `prime` onto `GlobalArgs`/`open`; delete private `open_store` copies; `ready` drops `--iotas` and reads the resolved namespace with its bound spec (`--app` no longer takes a path); one test shows `formula pour` on a bound namespace rejected with `appspec_violation` when the formula's kinds are not in the spec, accepted with `--raw`
  - depends-on: 1.2

### Epic 2: Generic DAG verbs
- Issue 2.1: Node create and show — `pim node create --kind K [--prop k=v]... [--prop-str k=v]... [--label L]... [--by A]` (JSON-then-string prop parsing; on a bound namespace `prepare_op`/`check_create` apply and `app`/`app_hash` are stamped; `--raw` skips both and stamps the actor `raw:<actor>`); `pim node show <id>`; envelope `data = {store, ns, app, node}`; tests in `crates/pim-cli/tests/node_cli.rs` on both backends (`node_sqlite_*`, `node_git_*`) in bound, unbound and raw modes, including a required-prop rejection asserting `appspec_violation`
  - depends-on: 1.2
- Issue 2.2: Node update, close, reopen, rm — `update <id> [--set k=v]... [--status S] [--add-label L] [--rm-label L]` (`transition_allowed` → `appspec_violation`; `--set app=…`/`app_hash=…` refused with `invalid_args` unless `--raw`); `close <id> [--reason R]`; `reopen`; `rm <id> --yes` (Tombstone); tests cover an illegal transition and a write to a tombstoned node
  - depends-on: 2.1
- Issue 2.3: Node list — `pim node list [--kind K] [--status S] [--label L] [--app A] [--open|--closed] [--limit N]`; JSON `data.nodes` sorted by `created_at`; `tabled` human rendering (new dependency `tabled`, MIT; id prefix, kind, status, title-or-text, labels); tests assert filters and that `--json` is unaffected by rendering
  - depends-on: 2.1
- Issue 2.4: Edge verbs — `pim edge add <from> <to> --type T [--prop k=v]...` (type checked against the bound spec → `appspec_violation`; cycles → `conflict`/4; direction rule from `apps/issue.toml` printed in `--help`); `edge rm <from> <edge-id>`; `edge list <id> [--incoming]`; tests include a cycle and a **cross-namespace edge** (issue → provenance claim) proving the core permits it and recording the behaviour in ADR 0012
  - depends-on: 2.1
- Issue 2.5: Label and comment — `pim label add|rm <id> <label>` (exclusive label sets enforced by the spec), `pim comment <id> <text> [--by A]`; round-trip through rebuild
  - depends-on: 2.1

### Epic 3: App commands as data
- Issue 3.1: `[[commands]]` schema in `pim-core::appspec` (parse + `validate_spec` only; no runtime) — args (positional/flag, required, default, enum, `node`), `create` / `update` / `list` templates, edge templates with `when`, `then_set_target`, `same_kind`; `refuse_if` with the closed check set {`same_kind`, `assignee_set_to_other`}; rejected shapes produce `invalid_args` at import time; unit tests over the three shipped specs extended with commands
  - depends-on: 1.2
- Issue 3.2: Command runner `crates/pim-cli/src/appcmd.rs` — global options are resolved by an **argv pre-scan** (`--k v` and `--k=v`, any position; measured in pass 4 that a first-pass clap parse drops trailing globals) before the clap tree is built; dynamic subcommands from the resolved spec's `[[commands]]` (`pim --namespace NS --help` lists them; unbound lists none); if the store cannot be opened or the namespace resolved, `--help` falls back to the static tree instead of erroring; `{arg}`/`{actor}`/`{now}` substitution; expansion to `Mutation`s and one transactional `Store::apply`; `list` templates render like `node list`; `dynamic_help_*` tests include the flag after the verb and `--help` outside any store
  - depends-on: 3.1, 2.2, 2.4, 2.5
- Issue 3.3: Ship commands in the three specs — `apps/issue.toml`: `create`, `claim`, `close`, `reopen`; `apps/guidance.toml`: `remember`, `recall`, `retire`; `apps/provenance.toml`: `claim-fact`, `cite`, `support`, `refute`; integration tests `convenience_*` run each through the runner on a bound namespace, including guidance supersession with the same-kind refusal
  - depends-on: 3.2

### Epic 4: Surface, docs, follow-ons
- Issue 4.1: Prime surface — `prime` command table includes the global options, the resolution order, the generic verbs and, when a namespace is bound, its app commands; store summary reports store URI, namespaces with their bindings; `--help` text updated for every verb
  - depends-on: 1.5, 2.3, 3.3
- Issue 4.2: Skill and smoke — `skills/pim/SKILL.md` documents `--store/--namespace/--app`, the generic vs app verb families, `init`/`app import|export|bind`; `scripts/harness-smoke.sh` runs `init --app issue`, `node create`, `claim`, `node list`, `close` in a tempfile store and asserts the envelopes; `skills/install.sh` re-run (operator-side step, documented in the close note)
  - depends-on: 4.1
- Issue 4.3: ADR 0012 `docs/adr/0012-cli-surface-and-journal-bindings.md` — the store/namespace/app model, `_config` kinds, stamping, resolution order, hybrid command templates and their deliberate limits (no expressions, no cross-node constraints beyond `same_kind`), cross-namespace edges, `--raw`, the clock-skew caveat on binding resolution (`created_at` is replica-local; `app list`/`bind` is the repair path), the reserved `settings.codec` seam for plan-003; supersedes the per-invocation `--app` draft; `docs/architecture.md` D1/D2 marked done, D17 noted as now feasible; README updated
  - depends-on: 4.1
- Issue 4.4: Follow-on beads — `pim-node` and `pim-py` wrappers for the generic verbs and the command runner; a D17 projection-lint bead (`pim app lint <ns>` diffing stamps vs the active spec); close `pim-yzx` as resolved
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
| R1 | Git discovery or a test writes `refs/pim/*` into the pim development repo | med | discovery takes `cwd` explicitly; integration tests use `Command::current_dir` on tempfile repos; stated in 1.1 |
| R2 | `_config` fold on every open adds latency on large stores | low | `_config` is tiny; measured in 1.2's test and recorded in ADR 0012; snapshot support already exists for git |
| R3 | Dynamic clap subcommands from `[[commands]]` fight clap's static parsing (help, completions) | med | 3.2 resolves globals by argv pre-scan (a first-pass clap parse loses trailing globals — measured), builds the tree at runtime, falls back to the static tree when the store cannot open; completions cover generic verbs only (recorded as a limit in ADR 0012) |
| R9 | Two replicas create duplicate `appspec`/`binding` nodes under concurrent edits | med | `appspec` dedup by content hash; binding winner by `(created_at, node id)`; `app list` reports `ambiguous`; `bind` repairs; tested in 1.2 |
| R4 | Template language creep: `[[commands]]` grows conditionals/expressions | med | 3.1 fixes the grammar to substitution + `when` + `refuse_if`; anything else goes to the ADR 0011 DSL deferred list |
| R5 | Rebinding a namespace to a different spec leaves nodes invalid under the new rules | med | `bind` refuses when stamps differ unless `--force`; D17 lint bead filed in 4.4 |
| R6 | `formula pour` changes behaviour on bound namespaces | low | acknowledged and tested in 1.5; `--raw` opts out |
| R7 | Cross-namespace edges are permitted by the core but no app can express rules about them | low | 2.4 tests and ADR 0012 records it as allowed-but-unvalidated; constraint language deferred |
| R8 | Spec stored in the journal diverges from `apps/*.toml` in the repo | low | import is content-hashed; `export` round-trips byte-exact; 1.4's unit test keeps the embedded copies equal to `apps/` |

## Success Criteria
| # | Criterion | Verification | Discharged-by |
| :-- | :-- | :-- | :-- |
| SC1 | Workspace builds, lints and tests green (regression guard; green today by design) | `cargo fmt --check && cargo clippy --workspace -- -D warnings && cargo test --workspace` → exit 0 | 1.1, 2.1 |
| SC2 | One store-open implementation; no per-command copies | `test "$(grep -l 'fn open_store' crates/pim-cli/src/*.rs \| wc -l)" -eq 0 && test -f crates/pim-cli/src/store.rs` → exit 0 | 1.1, 1.5 |
| SC3 | Store URI parsing and ADR 0006 discovery tested per branch | `cargo test -p pim-cli discovery -- --list \| grep -q discovery && cargo test -p pim-cli discovery` → exit 0 | 1.1 |
| SC3b | Resolution order (bound / unbound / mismatched `--app` / no default / duplicate bindings) tested | `cargo test -p pim-cli resolve_ns_ -- --list \| grep -q resolve_ns_bound && cargo test -p pim-cli resolve_ns_` → exit 0 | 1.2 |
| SC3c | `app import` → `export` is byte-exact and `bind`/`unbind` round-trip | `cargo test -p pim-cli app_ -- --list \| grep -q app_roundtrip && cargo test -p pim-cli app_` → exit 0 | 1.3 |
| SC4 | `pim ready` has no `--iotas` and reads the store | `cargo run -q -p pim-cli -- ready --help \| grep -q -- --namespace && ! cargo run -q -p pim-cli -- ready --help \| grep -q -- --iotas` → exit 0 | 1.5 |
| SC4b | `pim init` creates store, imports and binds a shipped spec | `cargo test -p pim-cli init_ -- --list \| grep -q init_creates_and_binds && cargo test -p pim-cli init_` → exit 0 | 1.4 |
| SC5 | Node verbs integration-tested on both backends in bound, unbound and raw modes | `cargo test -p pim-cli node_ -- --list \| grep -q node_git_ && cargo test -p pim-cli node_ -- --list \| grep -q node_sqlite_ && cargo test -p pim-cli node_ -- --list \| grep -q node_raw_ && cargo test -p pim-cli node_` → exit 0 | 2.1, 2.2, 2.3 |
| SC6 | AppSpec rejections exit 2 with `appspec_violation` from both core and CLI paths | `grep -q appspec_violation crates/pim-cli/tests/node_cli.rs && grep -q '"appspec_violation" => 2' crates/pim-cli/src/envelope.rs && cargo test -p pim-cli appspec_reject -- --list \| grep -q appspec_reject && cargo test -p pim-cli appspec_reject` → exit 0 | 1.1, 2.1, 2.2 |
| SC7 | Edge verbs; cycle rejected; cross-namespace edge permitted and tested | `cargo test -p pim-cli edge_ -- --list \| grep -q edge_cross_namespace && cargo test -p pim-cli edge_` → exit 0 | 2.4 |
| SC8 | Label and comment round-trip through rebuild | `cargo test -p pim-cli label_comment -- --list \| grep -q label_comment && cargo test -p pim-cli label_comment` → exit 0 | 2.5 |
| SC9 | `[[commands]]` parses and validates; runner executes every shipped app command | `cargo test -p pim-core commands_ -- --list \| grep -q commands_ && cargo test -p pim-core commands_ && cargo test -p pim-cli convenience_ -- --list \| grep -q convenience_ && cargo test -p pim-cli convenience_` → exit 0 | 3.1, 3.2, 3.3 |
| SC9b | App verbs appear in `--help` only on a bound namespace | `cargo test -p pim-cli dynamic_help -- --list \| grep -q dynamic_help && cargo test -p pim-cli dynamic_help` → exit 0 | 3.2 |
| SC10 | Harness smoke runs init → create → claim → list → close | `grep -q 'claim' scripts/harness-smoke.sh && bash scripts/harness-smoke.sh` → exit 0 | 4.2 |
| SC11 | Skill documents the three global options and both verb families | `for v in -- --store -- --namespace -- --app "node create" "edge add" "app import" "app bind" remember claim; do grep -q -- "$v" skills/pim/SKILL.md \|\| exit 1; done` → exit 0 | 4.1, 4.2 |
| SC11b | `pim prime` lists generic verbs and the resolution order | `cargo run -q -p pim-cli -- --json prime \| grep -q resolution` → exit 0 | 4.1 |
| SC12 | ADR 0012 exists with a Decision section; architecture D1/D2 marked done | `grep -q '^## Decision' docs/adr/0012-cli-surface-and-journal-bindings.md && grep -Eq 'D1 \|.*\| (done\|landed)' docs/architecture.md` → exit 0 | 4.3 |
| SC13 | Follow-on beads exist and pim-yzx is closed | `bd list --json \| grep -q 'pim-node' && bd list --json \| grep -q 'app lint' && bd show pim-yzx --json \| jq -e '.[0].status == "closed"'` → exit 0 | 4.4 |
