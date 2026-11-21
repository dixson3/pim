# Document roles and persistence

This page explains the three kinds of PIM EDN document, the operations that move between them,
and how an instance is kept safe on disk and in a frozen store. Everything here is
**implemented** in the reviewed working tree on baseline `d60bacc`, which is not yet
committed. Command spellings are in [operations.md](operations.md).

> **Storage update (plan `ladybugdb-option-b`, 2026-11-17).** Frozen stores are LadybugDB
> stores now. SQLite is retired; a pre-existing SQLite frozen file is refused with
> `unsupported` and left unchanged. The semantics below are unchanged: verbatim freeze, the
> restore check order, the destination states, one atomic write per operation, fresh writer
> replicas, and the frozen store as authority. The mechanism differs:
> - a frozen operation runs under the owner protocol's **exclusive maintenance lock** instead
>   of SQLite `BEGIN IMMEDIATE`, and imports exactly the new original events in one native
>   transaction;
> - an absent restore destination is built in a private staging directory and published
>   with the crash-safe no-clobber protocol;
> - an existing destination is compared through a read-only native open.
>
> A store served by a live owner is `lock_unavailable` to frozen operations until
> `pim owner stop`. See [ADR 0006](../adr/0006-storage-backends.md), Amendment 1.

## Three roles

| Role | Who writes it | What it is | Authority for |
| :-- | :-- | :-- | :-- |
| `:definition` | people | reusable authored intent: one namespace of nodes, edges, labels and refs | what the author asked for |
| `:app-definition` | people | an AppSpec written in EDN; it compiles to canonical AppSpec TOML | the app's rules, once compiled and pinned |
| `:instance` | PIM only | one running copy of a definition: its complete journal | what actually happened |

A definition never contains its app or any runtime state. An app-definition is passed to PIM
explicitly (`--app-file`), never fetched by name. An instance carries its app inside its own
`_config` journal, so a single file is self-contained.

Projections, ready lists, renderings and definition snapshots are all derived from the journal
and can be rebuilt. ADR 0001 ("journal is truth") is unchanged.

## The instance document

An instance is one `.edn` file with `:role :instance`. It is not a bundle of files, and it has
no sidecar.

```clojure
(pim {:format :pim/document :version 1 :role :instance}
  (instance {:id "plan-1"
             :definition {:id "storage-plan" :semantic_sha256 "…" :source "storage-plan.edn"
                          :source_sha256 "…"}
             :frontier "…"})
  (journal "_config"
    (event {"at" … "by" "alice" "lamport" 1 "ns" "_config" "op" {…} "replica" "pim-doc-…" …}
           {:digest "…"})
    …)
  (journal "storage-plan"
    (event {…} {:digest "…"})
    …)
  (end {:events 21 :digest "…"}))
```

- **Journal sections.** Each section holds every event of one namespace verbatim, in stamp
  order, including `at` (time) and `by` (actor). `_config` comes first and holds the app document
  and the namespace binding.
- **Event digests.** Each event's `:digest` is the SHA-256 of its canonical bytes, which exclude
  `at`.
- **Trailer.** The `(end ...)` trailer holds the event count and a digest over every full event,
  `at` included. It is the only integrity check on timestamps.
- **Header.** The header `:id`, `:definition` and `:frontier` are a *view*. The instance and
  lineage metadata really live in the journal, as props on the `_config` binding node:
  `document_instance_id`, `document_definition_id`, `document_semantic_sha256`,
  `document_source_sha256`, `document_source` and `document_definition`, the last applied
  semantic form. They therefore survived freezing to SQLite, and now survive freezing to a
  LadybugDB store, with no schema change (decision B-1).
- **No alias table.** Aliases are derived from the journal's alias carriers each time.

The digests give **integrity, not authenticity**. A self-consistent forged file, with every
digest recomputed, is accepted.

## Operations

### Instantiate

`instantiate DEF OUT` reads a `:definition` and creates a **new** instance:

1. In a fresh private in-memory store, PIM imports the resolved app's exact bytes into
   `_config` and binds the namespace.
2. It switches to the bound app's rules.
3. It predicts every create id and applies the whole namespace in **one** atomic batch.
4. Only on success does it publish the store and write OUT.

Any failure discards the private store. Core errors such as `missing_required_prop` or a blocking
cycle (`conflict`) are reported at the failing declaration's source location. OUT must not
exist. Instantiating twice creates two independent instances. With the default fresh replica
they have different ids. Re-importing a definition into an existing instance is never possible:
`instantiate` refuses an instance file with `role_mismatch`. The writer session's replica is
fresh unless `--replica` injects one.

### Resume and operate

There is no separate "open" step. Every operation re-reads the instance file and **resumes** it:
it runs the document integrity and closure checks (the same steps 1–9 as
[restore](#restore)), rebuilds the store from the verbatim events, and continues the clock
above the highest recorded lamport, with a fresh writer-session replica. The bound app comes
from the instance's own `_config`, so a newer catalog app never reinterprets an existing
instance.

Runtime operations go through the bound app's own dispatch, so app rules apply: `ready`,
`claim`, `close`, `reopen`, `set` (non-reserved props and labels) and the process `run-*`
operations.

### Update

`update INST DEF2` applies a new revision of the *same* definition. The new definition's header
`:id` and namespace must match the recorded lineage (`lineage_mismatch`). The update is a
**three-way diff** against the definition the instance last applied:

| Author's value | Live value | Result |
| :-- | :-- | :-- |
| unchanged | anything | nothing written; runtime facts win |
| changed | equals the old authored value | the change is written |
| changed | already equals the new value | nothing to write |
| changed | differs from both | `revision_conflict`, naming the alias and prop; nothing written |

Labels and effective status follow the same rule. Status changes go through the app's
transitions. New nodes and edges with new aliases are added. Some changes are refused:

| Change | Refusal |
| :-- | :-- |
| removing a declaration | `structural_removal_unsupported`. Removal is never implied by a diff |
| changing a node kind, an edge type or an endpoint, or renaming an alias | `structural_removal_unsupported`. These need a new definition, so a new instance |
| changing an edge's props | `edge_payload_update_unsupported`. Edge payload updates wait for #28 (H1) |
| changing the definition of a process that has a running run | `process_definition_changed` |

The graph changes and the lineage update commit together in one file replacement.

### Edit a definition source

`edit DEF ALIAS --set ...` changes a **definition file** in place:

- It patches only the bytes of the changed values or inserted map entries. Comments, layout and
  every other byte stay exactly as they were.
- It re-parses the result and aborts unless the semantic change equals the intended one.
- It refuses edits that would cross a token boundary.
- `--expected-sha256` refuses a stale edit (`stale_document`) if the file changed since you read
  it.

Operations never modify a definition file. Only `edit` does.

### Export

- `export INST` prints the canonical instance document. With `--out F`, the written file is
  byte-identical to a file PIM wrote; on stdout the CLI adds one trailing newline.
- `export INST --definition` prints a reusable `:definition` snapshot from the current
  projection. It has no history, no ids and only generic forms, and it instantiates as a *new*
  instance. It is not available for process instances, because of scoped aliases, and it does
  not reproduce the original lowering exactly: a closed node comes back with an equivalent
  effective status.
- Values that cannot be represented are refused (`nonrepresentable_value`), for example a JSON
  integer above `i64::MAX`.

## Locking and revisions

**Lock.** Every write takes an exclusive advisory lock on the sibling file `<file>.lock` (for
example `plan.edn.lock`). It holds the lock from the re-read through validation, apply, writing a
temp file in the same directory, fsync, rename and directory fsync. A wait longer than
`--lock-timeout-ms` (default 10 s) is `lock_unavailable`, envelope `db_busy`. The lock file is
never deleted. Paths are canonicalized before locking, so a symlink and its target share one
lock. Read-only operations do not lock: the atomic rename means they always see a complete
committed file. Temp files left by a crashed writer are removed by the next lock holder.

**Revision.** The `frontier` is the SHA-256 of canonical JSON
`{namespace: [event_count, max_lamport, replica_of_max]}` over every namespace. It is printed
after each write and stored in the header. Pass `--expected-frontier REV` to refuse
(`revision_conflict`, envelope `conflict`) unless the file is still at the revision you read.
Without it, the operation still re-reads under the lock, so a read-modify-write such as `claim`
always sees the latest state. Two stale claimers therefore cannot both succeed: the second is
refused by the issue app's `assignee_set_to_other` rule.

**Failure atomicity.** An invalid operation leaves the file bytes, clock and journal unchanged,
because validation happens in memory before any write. An operation that changes nothing writes
nothing; even a non-canonical file keeps its bytes. A crash between writing the temp file and
the rename leaves the last committed file intact.

A writer that bypasses the lock (for example by editing the file directly) is unsupported.
Temp-file replacement on its own is not concurrency control.

## Freeze

`freeze INST DB` copies the instance's journal **verbatim** into a LadybugDB store. Iotas, ids, actors,
timestamps, app binding and lineage are kept exactly, and nothing is re-applied or re-stamped.
DB must be a new path or an existing empty store. The instance file is read under its lock and
is **not changed**.

After a freeze, **the frozen store is the instance's authority**. The file is still valid, but it
is no longer authoritative. Writing to both creates a fork. Every `pim doc` writer session uses a
fresh replica, so `pim doc` writes to the two copies never collide on stamps. Generic `pim run`
writes reuse the handle's configured replica, so forked copies written that way can collide (see
[limits.md](limits.md)). Merging forks is not offered.

### Operating on a frozen store

`pim doc --frozen OP DB ...` runs the same operations on the frozen store. Each write runs under
the store's exclusive lock: it reads the whole store to catch up, checks the closure and the
optional `--expected-frontier`, runs the operation through the app's dispatch, and then
imports exactly the new events in one native transaction (`--lock-timeout-ms` bounds the wait;
a store served by a live owner is `lock_unavailable`). Separate handles and processes therefore
serialize. Each writer session has a fresh replica, and the clock continues above the restored
maximum. `--frozen export DB` gives the instance document back; when nothing changed it is
byte-identical to the frozen file.

Generic verbs on the frozen store (`pim --store ladybug:DB ...`) go through the store's owner:
each command is one serialized owner transaction, but without the instance closure and
frontier checks or a fresh replica per session. See [limits.md](limits.md). They use the
handle's configured replica (`--replica`, else `.pim/pim.toml`, else `local`).

## Restore

`restore INST DB` restores an instance document into a LadybugDB store. It checks the document completely
before touching the destination, and it reports the **first** failure only:

| Step | Check | Code |
| :-- | :-- | :-- |
| 1 | syntax, envelope, role `:instance` | the syntax and envelope codes; `role_mismatch` |
| 2 | the `(end ...)` trailer is present and last, and its count matches; truncation is reported here | `partial_document` |
| 3 | strict decode of every event (unknown or malformed fields refused) | `unknown_event_field` |
| 4 | every event's namespace matches its section | `namespace_mismatch` |
| 5 | stamps strictly increase within each section | `invalid_event_order` |
| 6 | each event's digest | `digest_mismatch` |
| 7 | the trailer digest (the only check on `at`), then the header `:frontier`, then the header lineage against the journal | `digest_mismatch` |
| 8 | recomputed ids equal the recorded ids | `identity_mismatch` |
| 9 | closure: every target has its create; an active binding to an app document in the file; every `app_hash` stamp matches it; a lineage record exists | `incomplete_closure` |
| 10 | destination comparison (below) | see below |

Steps 1–9 never read the destination, so a bad file always gets the same code. Tampering
usually surfaces as `digest_mismatch`. `identity_mismatch` means the digests agree with each
other but the ids are forged.

**Destination states**, evaluated in this order:

| Destination | Outcome |
| :-- | :-- |
| path absent | created and restored (see crash boundaries) |
| existing store, empty | restored in one native transaction |
| an event stamp present in both, with different content | `restore_conflict` (takes precedence) |
| exactly the same events as the document | `already_restored`: success, nothing written |
| anything else non-empty (subset, superset, unrelated data) | `destination_not_empty`; merging is out of scope |

An existing path must first pass the LadybugDB safe-open rules (format envelope, header and
storage version, no symlink alias tricks), so only a recognized current store is accepted; a
SQLite file is refused `unsupported`. On every refusal the destination is unchanged, because
all checks run before the single write transaction, and the comparison uses a read-only open.

**Crash boundaries.**

- **Absent path.** PIM never half-creates the store. It creates and fills it in a private
  staging directory, closes and checkpoints it, then publishes it with the crash-safe
  no-clobber protocol. A crash leaves the path absent or fully restored. A concurrent restorer that loses
  the publish race compares against the winner's complete store and gets `already_restored` or
  the refusal from the table above.
- **Existing empty store.** The restore is one transaction: all or nothing.
- **Leftover staging directory.** A crash before publishing can leave the staging directory
  behind. It is never adopted, and it is not cleaned up automatically, because it cannot be
  told apart from a live restorer's.

Old events are never sent through the normal write path, and never re-stamped. Exact float
round trips rely on the workspace's `serde_json` `float_roundtrip` feature (decision B-10),
and the LadybugDB store keeps the original event payloads exactly.

## Git

The Git backend is a **parity consumer only**. Restored events, including floats that are hard
to round-trip, replay identically through the Git journal. There is no document writer path to
Git: `pim doc` writes files and LadybugDB stores, and `pim run` refuses writes on Git.

## Authority summary

| State | Authoritative copy |
| :-- | :-- |
| a definition you are editing | the definition file |
| an instance before freezing | the instance `.edn` file |
| an instance after `freeze` or `restore` | the frozen LadybugDB store; the file is a historical copy |
| any projection, ready list or snapshot | none: derived and rebuildable |
