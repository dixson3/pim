# ADR 0012: CLI surface — store, namespace and app, with journal-resident bindings

**Status:** accepted
**Date:** 2026-10-24
**Plan:** plan-002-james-dixson-610e9b (Issues 1.1–4.3)

## Context

plan-001 left the CLI shaped by its experiments. Each of `formula`, `gate`, `ref` and `prime`
had its own `--db .pim/pim.db` (and `ref` a `--git`), `ready` read a JSONL file of iotas, and
`formula pour` was the only way to create a node. The core already supported every op a CLI
needs, and `AppSpec` already validated kinds, props, labels, edge types and transitions, but
none of that was reachable from a shell (architecture D1, D2; bead `pim-yzx`).

Three questions had to be answered together:

1. **How does a command find its store?** ADR 0006 made git the project-local default but left
   the CLI-wide change "owed to the front-end work".
2. **Where does "which app interprets this data" live?** A first draft of plan-002 (its
   `reviews/pass-1..3`) put the active app in a file, `.pim/app.toml`, resolved per invocation
   with `--app <path>`. The operator rejected that on 2026-10-22: an AppSpec is the
   *interpretation of a namespace*, several apps must coexist in one store, one app must be
   instantiable several times, and a file next to the store cannot follow a central sqlite store
   or a bare git repository.
3. **How do app-specific verbs (`remember`, `claim`) exist without a DSL?** ADR 0011 defers an
   expression language.

## Decision

The CLI has three orthogonal global options — `--store` (physical journal), `--namespace`
(sub-store / app instance) and `--app` (interpretation, asserted against the binding) — and two
verb families: generic DAG verbs in Rust, and app verbs declared as data in the AppSpec's
`[[commands]]`. Namespace→app bindings and the AppSpec documents themselves live inside the
journal, in the reserved `_config` namespace.

### Store resolution (one implementation: `crates/pim-cli/src/store.rs`)

> **Superseded in part (2026-11-17)** by
> [ADR 0006 Amendment 1](0006-storage-backends.md#amendment-1-2026-11-17-ladybugdb-is-the-default-store-sqlite-is-retired):
> the order below is unchanged up to the local config, but implicit discovery now selects the
> LadybugDB store `<git-common-dir>/pim/store` inside Git and `<cwd>/.pim/store` outside it;
> locators are `ladybug:DIR`, `ladybug-memory:` and `git:PATH`; every `sqlite:` / `.pim/pim.db`
> store is refused unchanged. The implementation is `crates/pim-app/src/store.rs`.

- Order: `--store sqlite:PATH|git:PATH` → the `store` key of the nearest `.pim/pim.toml` →
  ADR 0006 discovery (a non-bare git repository enclosing the cwd → `git:<worktree>`, WAL under
  `refs/pim/*`) → `sqlite:<cwd>/.pim/pim.db`.
- Discovery takes the cwd explicitly and never changes the process directory.
- `.pim/pim.toml` is local-only (`store`, `replica`, `default_namespace`) and is never the
  source of truth. `pim init` writes it and a `.pim/.gitignore`.
- Commands other than `init`, `app import` and `namespace create|default` refuse a missing store
  with `not_found`; `prime` reports it instead.

### The `_config` namespace (one module: `crates/pim-cli/src/config.rs`)

| kind | props | purpose |
| :-- | :-- | :-- |
| `appspec` | `name`, `version`, `toml`, `hash` | an imported spec; immutable; a new version is a new node |
| `binding` | `namespace`, `appspec` (node id), `active` | which spec validates a namespace |
| `settings` | `default_namespace`, `codec` | store defaults; `codec` is the encryption seam |
| `namespace` | `name` | a created user namespace |

- `_config` is validated by a built-in AppSpec compiled into the binary. A `Store` carries one
  spec, so a handle writes either `_config` (under the built-in spec) or a user namespace (under
  its bound spec), never both; `config::write` refuses a write without the `_config` spec.
- `appspec` nodes are keyed by blake2b-256 of the exact document bytes: importing an existing
  hash is a no-op, and `pim app export` returns the document byte-exact.
- The active binding of a namespace is the **open** `binding` node for it with the greatest
  `(created_at, node id)`. A merge that leaves two open bindings is reported as `ambiguous` by
  `pim app list`/`namespace list`/`prime`; `pim app bind` repairs it by closing every active
  binding before creating the new one.
- **Clock-skew caveat.** `created_at` is replica-local wall-clock time. Under skew the winner is
  deterministic (every replica picks the same node) but not necessarily the most recent bind.
  `pim app list` and `pim app bind` are the detection and repair path.
- **Encryption seam (plan-003).** Every `_config` read goes through `config::fold` and every
  write through `config::write`. `settings.codec` is read first; any value other than `"none"`
  is refused with the new stable error code `unsupported` (exit 1), so an encrypted store is
  never read as plaintext. No plaintext assumption about `_config` exists outside that module.
- `_config` is rejected as a user namespace (`invalid_args`), so generic verbs and `--raw` can
  never write it.

### Namespace and app resolution

- Namespace: `--namespace` → `.pim/pim.toml` `default_namespace` →
  `_config/settings.default_namespace` → `invalid_args`.
- App: the namespace's active binding. `--app NAME[@HASH]` must match it (`conflict`, exit 4);
  `--app` on an unbound namespace is `invalid_args` ("bind first"); unbound without `--app` is
  **generic mode** — any kind, no validation, no app verbs. (Before Amendment 1, `ready` used a
  generic spec here.)
- `pim init [--app issue|guidance|provenance|FILE] [--namespace NS]` creates the store, imports
  the spec (the shipped ones are embedded, kept byte-equal to `apps/*.toml` by a unit test),
  binds the namespace (default `local`) and makes it the default. It is idempotent; `--force`
  rebinds.

### Stamping and `--raw`

- Every node created on a bound namespace is stamped with props `app` and `app_hash`. Formula
  pour stamps by `Set` ops in the same apply, so the planned content-hash ids are unchanged.
- Validated writes may not set `app`/`app_hash` themselves (`invalid_args`).
- `pim app bind` refuses a namespace holding nodes stamped by another app unless `--force`.
- `--raw` attaches no spec, skips stamping, and records the actor as `raw:<actor>`. It is
  refused for app verbs (they are the spec's own semantics).

### Generic verbs

`node create|show|update|close|reopen|rm|list`, `edge add|rm|list`, `label add|rm`, `comment`,
`ref`, `formula pour`. (`ready` and `gate` were generic until Amendment 1 made them builtins.)
On a bound namespace the spec validates them through `Store::apply` (rejections are `appspec_violation`, exit 2); blocking cycles are `conflict`
(exit 4).

**Cross-namespace edges are allowed and validated by the source spec.** An edge is written on
its `from` node, which must be in the resolved namespace; `--to-namespace` names the target's
namespace. The core resolves `edge.to` in the whole visible projection. The source namespace's
spec checks the edge type, `from` kind, **`to` kind and required edge props** (presence/non-null).
The destination namespace's own spec is not consulted. This supersedes ADR 0002's original
prohibition without weakening tenant-handle isolation: only nodes visible through that handle
can be resolved.

### App verbs: `[[commands]]` (hybrid, no expressions)

- `pim-core::appspec::commands` parses and validates the section only; the runner is
  `crates/pim-cli/src/appcmd.rs`. Three template kinds: `create`, `update`, `list`.
- Templates support only `{arg}`, `{actor}` and `{now}`. A template entry whose placeholder names
  an absent optional argument is omitted; an edge template with `when = "<arg>"` is emitted only
  when that argument was given. Those two rules are the whole of the conditional logic.
- Cross-node checks are a **closed set of two**, implemented in the runner: `same_kind` (edge
  template; guidance G3) and `assignee_set_to_other` (`update.refuse_if`; issue `claim`). An
  unknown check is an import-time `invalid_args`. **Adding a third check is an amendment to this
  ADR.**
- A command expands to mutations applied in one transactional `Store::apply`.
- Global options are found by an **argv pre-scan** (`--k v` and `--k=v`, any position) before
  the clap tree is built: a first-pass clap parse drops globals that follow an unknown
  subcommand. When the store cannot be opened or the namespace resolved, the static tree is used,
  so `--help` works anywhere. App verbs may not shadow generic verbs (since Amendment 1 such a
  name is rejected at import).
- Shipped: issue `create|claim|close|reopen`; guidance `remember|recall|retire`; provenance
  `claim-fact|cite|support|refute`.

This decision supersedes the per-invocation `--app <path>` / `.pim/app.toml` draft of plan-002.

## Consequences

- One store-open implementation; architecture D1 and D2 are done. `pim ready` reads the store.
- A store is self-describing: cloning, syncing or centralizing it carries its specs and
  bindings. Several apps coexist in one store, and one app can be bound to several namespaces.
- D17 (projection lint) is now feasible: every node records the app and spec hash it was
  validated against, so `pim app lint <ns>` can diff a namespace against a newer spec (bead filed
  by plan-002 Issue 4.4).
- `_config` is folded on every open. Measured cost is small (below), and `_config` stays tiny.
- **Limits, by design.** Templates have no expressions, conditionals beyond `when`, or
  cross-node constraints beyond the two named checks; anything more belongs to the deferred DSL
  (ADR 0011). Shell completions cover the static (generic) verbs only, since app verbs exist only
  after the store is resolved. Template values are strings (no typed args; D5 owns typed props).
- Behaviour change: `formula pour` on a bound namespace is validated (a formula whose kinds the
  spec does not declare is rejected; `--raw` opts out). Commands no longer default to namespace
  `local`; it comes from `pim init`/`pim namespace default`.
- Owed: napi/pyo3 wrappers for the generic verbs and the runner (beads filed by Issue 4.4).

## Evidence

| Claim | Source | Quote |
| :-- | :-- | :-- |
| `_config` fold over a namespace of 2,000 nodes costs a few ms (R2) | `crates/pim-cli/src/config.rs`, test `resolve_ns_config_fold_cost_is_small` (run 2026-10-24, arm64 macOS, debug build) | "_config fold over 2000 user nodes: 2.380667ms" |
| Concurrent binds converge on one winner regardless of merge order | `config.rs` test `resolve_ns_duplicate_bindings_merge_deterministically` | "winner independent of merge order" |
| The core permits a cross-namespace edge | `crates/pim-cli/tests/dag_cli.rs` `edge_cross_namespace_is_permitted`; `crates/pim-core/src/store.rs` `validate` (resolves `edge.to` via `scratch.get`, no namespace check) | `assert_eq!(e["edge"]["to_node"]["ns"], "facts")` |
| A first-pass clap parse loses trailing globals; the pre-scan does not | [plan-002 pass-4 C3](../plans/plan-002-james-dixson-610e9b/reviews/pass-4.md) line 29; `crates/pim-cli/tests/appcmd_cli.rs` `dynamic_help_global_flag_after_the_verb` | "clap first-pass drops trailing `--namespace`; pre-scan works both orders" (line 70) |
| An AppSpec rejection exits 2 from both core and CLI paths | `crates/pim-cli/src/envelope.rs` `exit_code_for`; `tests/node_cli.rs` `appspec_reject_*` | `"appspec_violation" => 2` |
| `Store` holds one spec for every namespace | [plan-002 pass-4 C1](../plans/plan-002-james-dixson-610e9b/reviews/pass-4.md) line 27 | "`Store` holds exactly one `Option<AppSpec>` and applies it to every namespace; there is no detach." |

## Amendment 1: built-in registry (plan-004, 2026-10-24)

**Plan:** plan-004-james-dixson-cd0d76. **Bead:** `pim-0cz`.

### Context

`ready` and `gate resolve|show` were listed above as generic verbs and ran on any namespace, yet
every input they use comes from the bound AppSpec: blocking edge types and their `readiness`
roles, `[readiness]` statuses and `gate_kinds`/`gate_labels`, and gate composition. On an
unbound or guidance namespace they were meaningless (`ready` listed every open node through a
fallback spec). They were generic only because plan-001 built them before AppSpec existed. The
computations themselves — transitive blocking, `all`/`any`/`n_of_m` composition over `human`,
`command`, `timer` and `external` conditions — are graph algorithms the closed `[[commands]]`
template language cannot express, so they stay in Rust.

### Decision

**The rule.** Generic verbs act on the DAG's **shape**; anything whose meaning depends on the
spec is an **app verb** — a template, or a builtin the spec enables. `node`, `edge`, `label`,
`comment`, `ref` and `formula pour` are shape operations and stay generic.

**Three verb mechanisms.**

| Mechanism | Defined in | Exposed on | Example |
| :-- | :-- | :-- | :-- |
| generic verb | Rust, `crates/pim-cli/src/main.rs` `enum Command` | every namespace | `node create` |
| template app verb | the spec's `[[commands]]` (`create`/`update`/`list`) | namespaces bound to that spec | issue `claim` |
| enabled builtin | Rust, `crates/pim-cli/src/builtins/`; enabled by a `[[commands]]` row with `builtin = "<id>"` | namespaces bound to a spec that enables it | issue `ready` |

**Registry.** `crates/pim-cli/src/builtins/` holds `trait Builtin` (`id`, `clap_args`, `run`,
`check_defaults`) and three implementations: `readiness` (`--explain`), `gate.resolve`
(`GATE`, `--condition`, `--reject`, `--run`, `--reason`, `--by`, `--cwd`) and `gate.show`
(`GATE`). The registry is CLI-side; `pim-core` keeps the algorithms.

**Contract: fixed arguments, renamable name.** A row enabling a builtin supplies only `name`,
`description` and `defaults`:

```toml
[[commands]]
name = "pending"
description = "claims awaiting review"
builtin = "readiness"
defaults = { explain = true }
```

The builtin's arguments and flags are fixed; `args` on such a row is rejected. `defaults` pins
flag defaults: keys must name a flag of the builtin, switches take a bool and value flags a
string or integer (`check_defaults`). One builtin may be enabled under several names.

**Validation.** `pim-core` parses `builtin` and `defaults` (scalars only) and enforces exactly
one of `create`/`update`/`list`/`builtin` in `validate_spec`. The core cannot know the registry,
so it exposes `AppSpec::validate_builtins(known, generic)`, which the CLI calls with the
registry ids and the generic verb names wherever it parses a spec (`config_spec`,
`SpecEntry::spec`, `import_spec`, the embedded-copy test). An unknown builtin id, an unknown or
mistyped default, and a command name that collides with a generic verb are `invalid_args` at
import. Generic verb names are therefore **reserved at import**, replacing the earlier "such a
command is skipped" rule above.

**Removal.** The generic `ready` and `gate` verbs are removed, with no hidden aliases (pre-1.0).
On an unbound namespace, or one whose app does not enable the builtin, `pim ready` is
`invalid_args`: "no such verb "ready"; bind an app that exposes `readiness`". The generic
fallback readiness spec described under *Namespace and app resolution* is gone.

**Shipped specs.**

| App | Builtin rows |
| :-- | :-- |
| issue | `ready` → `readiness`; `resolve` → `gate.resolve`; `gate` → `gate.show` |
| provenance | `pending` → `readiness`, `defaults = { explain = true }` |
| guidance | none |

Provenance gains a `[readiness]` section (`actionable_statuses = ["proposed", "contested"]`,
`done_statuses = ["closed", "accepted", "retracted"]`, `exclude_kinds = ["source",
"evidence"]`). `supports` and `refutes` become `blocking = true, readiness = "blocker"`: the
target claim is pending while the evidence (or claim) bearing on it is not done. `derived-from`
keeps `readiness = "dependency"`: a derived claim is pending until its parent claim is done.
`done_statuses` is cross-kind by design — `closed` for sources and evidence, `accepted` and
`retracted` for claims. Making `supports`/`refutes` blocking also subjects them to cycle
rejection.

### Consequences

- `pim --help` and `pim prime` show `ready`/`gate` only under a bound app that enables them;
  `prime` reports each builtin row with its fixed usage and registry id.
- A stored spec with a `[[commands]]` row named after a generic verb no longer resolves
  (`invalid_args`) instead of being silently shadowed; re-import it under another name.
- The data payloads of the three builtins are unchanged from the former generic verbs (pinned
  by the `builtin_envelope_*` tests); builtin rows do not add the `command` key template verbs
  add.
- Owed: the napi/pyo3 wrappers expose builtins by registry id (follow-on bead filed by plan-004
  Issue 3.3; extends `pim-71y` / `pim-1jg`).

### Evidence

| Claim | Source |
| :-- | :-- |
| Builtin data shapes match the former generic verbs | `crates/pim-cli/src/builtins/mod.rs` tests `builtin_envelope_readiness`, `_gate_show`, `_gate_resolve` |
| Unknown ids and generic names are rejected | `crates/pim-core/src/appspec/commands.rs` tests `builtin_spec_rejects_unknown`, `builtin_spec_rejects_generic_name`; `crates/pim-cli/tests/builtin_dispatch.rs` `builtin_dispatch_import_rejects_bad_rows` |
| `defaults` apply at dispatch | `builtin_dispatch.rs` `builtin_dispatch_defaults_applied` |
| Generic `ready`/`gate` are gone | `crates/pim-cli/tests/ready.rs` `generic_ready_removed_*` |
| Provenance `pending` semantics | `crates/pim-cli/tests/convenience_cli.rs` `convenience_builtin_provenance_pending` |

## Amendment 2: `pim-app` library crate (plan-005, 2026-10-25)

**Plan:** plan-005-james-dixson-c37634. **Beads:** `pim-71y`, `pim-1jg`, `pim-1ya`.

### Context

Everything this record describes — store and namespace resolution, `_config` bindings, generic
verbs, the `[[commands]]` runner and the builtin registry — lived in `crates/pim-cli`, a
bin-only crate. The in-process bindings (`pim-node`, `pim-py`) could not link it, so they
exposed only the raw `pim-core` API with no namespace resolution, app binding or app verbs.

### Decision

- **`crates/pim-app` is the library; `pim-cli` is the clap shell.** All verb modules
  (`app`, `appcmd`, `builtins/*`, `config`, `dag`, `envelope`, `formula`, `init`, `node`,
  `prime`, `ref_cmd`, `store`) moved to `pim-app`. `pim-cli/src/main.rs` keeps argv pre-scan,
  the clap tree, env/cwd reads, envelope wrapping, printing and exit codes. The tables above
  that cite `crates/pim-cli/src/...` now read `crates/pim-app/src/...`.
- **Plain-data seams.** `Context` (opened store, `store_uri`, resolved ns/binding/spec, `raw`,
  `actor`, `cwd`) replaces `UserCtx`/`Invocation`; it re-resolves the binding and re-attaches
  the spec (`Opened::set_spec`) at every verb entry, so a long-lived handle sees `init`/`app
  bind` made through it. `appcmd::run` and `Builtin::run` take a `BTreeMap<String,String>`
  validated by `collect_args` (the single validation point); `Builtin::args()` returns plain
  `ArgDef`s, from which `pim-cli` rebuilds clap `Arg`s. Generic-verb arg structs derive
  `serde::Deserialize` with the CLI long names, so a binding passes one JSON object per verb.
- **No env reads in `pim-app`.** The actor default (`PIM_ACTOR` → `USER` → `USERNAME`) is read
  by `pim-cli` and injected into `Context`; bindings pass `actor` explicitly.
- **`clap` stays a `pim-app` dependency** (derive attributes in place); a `cli` feature to drop
  it from the addons is a later size optimisation.
- **Bindings mirror the payload, not the envelope.** `pim-node` (`class Pim`) and `pim-py`
  (`pim.Pim`) expose one method per generic verb, `run(command, args, by)` and `builtin(id, args)`,
  each returning the CLI envelope's `data` on success and raising an exception on failure.
  Builtins honour the bound spec's enablement and `defaults` through the same `pim-app` code
  the CLI uses. CLI-only: `sync`, `formula`, `prime`, `app import/export`.
- **Shared binding facade and retained low-level APIs.** Python reuses `pim-node::facade`
  through a `pim-node` dependency with `default-features = false`, so it does not link napi.
  The legacy Node `PimStore` and Python `pim.Store` core/SQLite APIs remain alongside `Pim`.
- **Generic verb names** are `pim_app::builtins::GENERIC_VERBS`; a `pim-cli` test asserts it
  equals the clap-derived list.

### Consequences

- One implementation serves three surfaces; `scripts/binding-parity.sh` compares a 15-step
  fixture (`PIM_BINDINGS=1 scripts/harness-smoke.sh`), not byte-identical raw outputs. It
  normalizes generated IDs (preserving references), `_at` timestamps, store values and temp
  paths. Errors compare code/message, not CLI-only details. Step 15
  (`neg.builtin.gate.show`) compares **error code only** between CLI and bindings because the
  CLI has no builtin-by-id call; Node/Python still compare full messages. Step 14
  (`neg.run.gate`) compares code/message on all three.
- The CLI's unknown-verb error now carries the same `invalid arguments:` prefix as every other
  `invalid_args` error (parity fix found by the harness).
- This resolves the "Owed" item of Amendment 1.

### Audit clarification (2026-10-25)

Cross-namespace validation is verified in `crates/pim-core/src/store.rs:397`
(`validate_appspec`) and `crates/pim-core/src/appspec.rs:714` (`check_edge_add`). The facade
sharing is recorded in `crates/pim-py/Cargo.toml`. Parity limits follow the normalizer and
diffs in `scripts/binding-parity.sh` and
[plan-005 retrospective RE-003](../plans/plan-005-james-dixson-c37634/plan-retrospective.md#re-003)
(line 66 at audit time). This clarification qualifies the historical PASS message; it does
not rerun or alter that measurement.

### Evidence

| Claim | Source |
| :-- | :-- |
| Coupling was shallow; extraction needs one stub | [exp-001](../plans/plan-005-james-dixson-c37634/findings/exp-001-clap-coupling.md) |
| Plain-data validation matches clap | `crates/pim-app` tests `collect_args_*`, `argnames_match_clap`, `conflicts_rechecked`; `crates/pim-cli` tests `argdef_roundtrip_*` |
| Handle re-resolves per call | `crates/pim-app` test `context_rebinds_on_same_handle`; `crates/pim-node/tests/app_verbs.rs` `init_then_run_on_same_handle` |
| CLI, Node and Python agree under the harness normalizations | **measured**: `bash scripts/binding-parity.sh` → exit 0, "PASS (15 steps identical across CLI, Node and Python)"; the success text denotes the normalized comparison above, with step 15's code-only CLI comparison |

## Amendment 3 (2026-11-20): structured command outcomes and the private authority journal

**Plan:** `ladybugdb-journal-authority`. Supersedes the implicit assumption that a failed
command commit means nothing was journaled. Mutating commands will report one of
`rejected`, `authority_outcome_unknown`, `committed_applied`, `committed_pending`
(`pim_core::authority::CommandOutcome`, implemented with a serde wire form), with client-retained
command tokens for exact retry. Explicit `git:PATH` stays the namespace-transport backend and
must never point at a private command journal (`pim-command-journal.json` marker); refusing such a
path in `git:` resolution is not yet implemented. **Status:** core outcome types and the durable journal are implemented; propagation
through owner, CLI, Node and Python is selected, not implemented.
