# 0022 — Removing journal values

**Status: accepted and implemented for `edn:` stores (2026-12-15).** [Issue #76](https://github.com/dixson3/pim/issues/76) asked for the decision. [Replacement rules](../../crates/pim-app/src/redact.rs) · [Protected values](../../crates/pim-app/src/redact/guard.rs) · [Compress command](../../crates/pim-app/src/compress.rs) · [Store backend](../../crates/pim-app/src/edn.rs) · [Position tests](../../crates/pim-cli/tests/edn_redact_cli.rs) · [Integrity tests](../../crates/pim-cli/tests/edn_redact_integrity_cli.rs) · [Acceptance test](../../crates/pim-cli/tests/edn_redact_acceptance_cli.rs) · [EDN file stores](0021-edn-file-stores.md)

A worker agent finishes a step and reports its result. The report quotes an API key from the log it read, and the orchestrator records the report as the attempt's output. The key is now a value in the journal, and it travels with every `graph export` and every restored copy. This record decides how an operator removes such a value and what the store can still prove afterward.

## Why a value cannot be edited in place

In an `edn:` store a command's `:digest` covers its events, values included, and each command names the digest of the one before it. The digest of the last command is the store's **head**. Changing one value changes that command's digest and breaks the chain from there to the head. PIM refuses such a file as defective. A `ladybug:` store has the same property through its Git command journal: the value is in a commit, and every later commit names it. [Chain rules](0021-edn-file-stores.md#original-decision)

Every way of removing a value gives up either the history or the stable identifiers. The table shows which.

## Decision

`pim compress` can replace named values while it rewrites an `edn:` store as its current state: one record per node and a **snapshot** line that names the head the records came from. The store format and its version do not change. The table gives each option and the reason.

| Option | Decision | Reason |
|---|---|---|
| Redacting compress for `edn:` stores | Delivered | A compression already replaces the history with the current state, so it is the one moment when no command digest covers the value. The format and every identifier stay as they are. |
| Per-value digests in a version 2 store format, so a value can be replaced by its digest and the chain still verifies | Not chosen | The genesis hash covers the format version, so every `journal_id` would change. Node, edge and reference IDs are derived from the creating event's content and would need a new rule. A digest left in place of a short secret can also be searched. |
| Sanitized export: an archive with named values removed that says it is not the authority | Not decided here. [Issue #117](https://github.com/dixson3/pim/issues/117) | It leaves the value in the store. It helps a publisher who must keep the full history privately. |
| Write-time refusal of values that match a configured pattern | Not decided here. [Issue #118](https://github.com/dixson3/pim/issues/118) | It is a backstop before the fact and cannot remove a value already stored. |
| A remedy for `ladybug:` stores | None today. [Issue #119](https://github.com/dixson3/pim/issues/119) | `pim compress` applies to `edn:` stores only. See [`ladybug:` stores](#ladybug-stores). |

## Naming the values

The operator names each value as a **literal**, the exact text to remove. `pim compress --redact-value TEXT` takes a literal on the command line and may be repeated. `pim compress --redact-values-file FILE` reads one literal per line and may also be repeated. The file is UTF-8 with LF or CRLF line ends. PIM ignores a leading byte order mark and empty lines and treats every other character, spaces included, as part of the literal. Python takes a list of literals as `redact_value` and one file path as `redact_values_file`. Node takes them as `'redact-value'` and `'redact-values-file'`. [Python](../../crates/pim-py/README.md#removing-a-value-from-an-edn-store) · [Node](../../crates/pim-node/README.md#removing-a-value-from-an-edn-store) · [Tutorial](../tutorial/edn-store.md#remove-a-leaked-value)

Prefer the values file. A literal on a command line is visible in the process list and in shell history. The values file is itself a copy of the value, and deleting it is the operator's job.

A literal matches as an exact, case-sensitive substring. PIM refuses an empty literal and a literal that is part of the marker text. Messages and results refer to a literal by its number in the order given and never by its text.

## What is replaced and what refuses

PIM replaces the whole value that contains a literal. It does not cut the literal out of a longer string.

| Where the literal is | Result |
|---|---|
| A string or number at any depth inside a node prop value or an edge prop value | Replaced |
| A comment body, a close reason or the target of an external reference | Replaced |
| Free text of a process run. A run executes a process, an occurrence is one step of it, and an attempt is one claim of that step. The replaceable fields are an attempt's `outputs.NAME`, `result` and `reason`; a run's `outputs.NAME.value`, `outcome_reason`, `invocation.params` and `round_decision.reason`; and an occurrence's `definition.props.NAME` | Replaced |
| An ID, namespace, kind, node status, prop name, nested key, label (live or removed), edge type, reference kind or role, actor, replica, time or stamp | Refused |
| Any node of the `_config` namespace | Refused |
| A prop of a live element (start event, end event, task or exclusive gateway) of a live process definition in the store, or the `outcome` or `pim-alias` prop of a sequence flow between two of its elements | Refused |
| On any node: the props `app`, `app_hash`, `status` and `assignee`. On any edge: the prop `pim-alias` | Refused |
| On a run, occurrence or attempt: every prop the replaced row above does not list. This includes the outputs named `route`, `candidates` and `verdict` and an occurrence's `definition.props` named `result`, `outputs`, `outcomes`, `default`, `rework` and `repeat` | Refused |
| On a node with a `gate` prop: the whole `gate` spec and every field of a `gate_result:ID` prop except its `detail` | Refused |
| On a task or epic of the `issue` app: `hook_seals`, `hook_generation` and `completion_guard` | Refused |
| A number in one of the refused places above, such as an attempt number, and an attempt or run output that the definition declares as a number or integer. When the records do not show the declared types, every number in an attempt's `outputs` and `result` and in a run's `outputs` | Refused |
| A string equal to the full ID of a node, edge or reference in the store | Refused |

One refused position refuses the whole command with `invalid_args`, and PIM writes nothing. Each refusal has a reason:

- **Structure.** A name, an ID or a label is how PIM and its clients find a record. Replacing it would detach edges, break queries or merge two records under one marker.
- **Process definitions.** A run stores the digest of the definition it started with, and every later operation on a running run refuses a changed definition with `process_definition_changed`. A replaced element prop would stop those runs. PIM also computes each live definition's digest before and after the replacement and refuses the command if one differs.
- **Values PIM reads back.** A status, an assignee, a route, a gate command or a run's bookkeeping decides what a later command does. A marker in one of them would change behavior instead of removing text.

## The marker

The replacement is the fixed text `[pim:redacted]`. Rust, Python and Node export it as `REDACTION_MARKER`. It carries no digest of the value it replaced. Anyone can test guesses against a digest of a short or predictable secret, such as a token with a known prefix. The digest would be a searchable copy in the place the value was removed from.

## Checks before the file is replaced

PIM builds the new file in memory and checks it before it touches the store.

1. It reads the new text back and scans its records for the literals again.
2. It searches the bytes of the new text for every literal, in its raw form and in the escaped form the file prints inside a string. A match refuses the command. This catches a literal that would survive anywhere the record rules do not look, including the file's own syntax and digests.
3. It writes the text to a temporary file beside the store, reads that file back, checks that it loads to the redacted state, and renames it over the store file.

It then removes the sidecar log (`NAME-log.edn`, an optional second file that holds recent commands) and any temporary files left under the store's or the sidecar's name by an interrupted write, because either can hold the value.

## What the command reports

A redacting compress returns the fields of a plain compress and four more.

| Field | Meaning |
|---|---|
| `redacted` | The number of values replaced |
| `matched` | For each literal, the number of values replaced |
| `present_before` | For each literal, whether its text was in the store file or the sidecar before the rewrite |
| `positions` | The node ID and field of each replaced value, such as `props.body` or `comments[0]` |

A `matched` entry of `0` does not mean the store never held that literal. A value that a later update overwrote exists only in history. The compression drops it without counting it, and the literal's `present_before` entry is `true`.

## Compression and redaction

A redaction is a compression. It drops the history as [ADR 0021](0021-edn-file-stores.md#original-decision) describes: individual events, which actor wrote each one, command boundaries and most timestamps. A store that has never been compressed loses its full audit trail at the first redaction.

The snapshot keeps the head and sequence number of the last command, so the store ID, head and sequence number are the same before and after. So is `journal_id`, the genesis hash that the chain starts from, which PIM derives from the store ID. They name the history the state came from. The next command chains from that head.

ADR 0021 states that compression does not change the effective graph. That holds for a plain compress. A redacting compress produces a graph that differs from the plain result in exactly the replaced values, each of which is now the marker. Every record, ID, edge, label, status and stamp is otherwise equal.

## What readers see

Every reader returns the marker where the value was. The CLI tests read it from the store, through `offline:PATH` on the store file and on an export, and from a store restored from that export. The Python and Node tests read it from the store and from a restored copy. The marker is an ordinary string value to all of them.

The store records nothing else about the redaction. No command is appended, no field says that a redaction happened, when, or by whom. A reader who sees `[pim:redacted]` knows only that this value was replaced or that someone wrote that text.

## What a recipient can verify

The digests in a store file are plain SHA-256 hashes without a signature. They show that a file is consistent with a head. The recipient must learn the expected `store_id` and `head` from the publisher by another route.

| File received | What the file proves | What it cannot prove |
|---|---|---|
| A store or export with its full history, never compressed | The chain from the genesis hash to the head, and each command's digest over its events. Every value in the file is the value that was committed under that head. An export also carries a checksum of the bytes after its first line. | That the head is the publisher's latest. A file cut off at an earlier command is consistent with that earlier head. |
| A compressed store or its export, redacted or not | The snapshot's own digest covers its records, clock, head and sequence number. Commands after the snapshot chain from its head. An export also carries a checksum of the bytes after its first line. | That the records follow from the history the head names. The file holds no history to replay, with or without a redaction. A holder of the earlier full history can replay it to that head and compare: after a plain compress the states are equal, and after a redaction they differ in the replaced values. |
| A copy restored with `graph import` | The same as the archive it came from. The store ID, `journal_id` and head are preserved. | The same as the archive. |
| A copy made with `graph import --fork` | Internal consistency under a new store ID and a new chain. | Any relation to the original by ID or head. |

A recipient who needs to check values against their original commands must receive the uncompressed history. A redacted store cannot offer that for any value, replaced or not.

## Who decides and who runs it

Removing a value discards history, so it is an operator decision behind a human gate. PIM does not find leaked values and does not decide to remove them.

1. **Find.** A scanning tool, a reviewer agent or a person notices the value. The orchestrator stops dispatching work that writes to the store and reports the finding to the operator without copying the value into another record.
2. **Decide.** The operator revokes or rotates the secret first, because copies outside the store may exist. The operator then decides whether to give up the store's history. If the audit trail matters, the operator first moves a full export to a place with restricted access. That export still holds the value.
3. **Run.** The operator, or the orchestrator on the operator's instruction, writes the literal to a values file outside the store directory and runs `pim compress --redact-values-file FILE` through the CLI, or `compress` through Python or Node. No agent needs the value in its prompt.
4. **Check.** The caller reads `matched`, `present_before` and `positions`, confirms that the sidecar is gone, and deletes the values file. If the command is refused, see the limits below.
5. **Record.** PIM records only the marker. If the team wants a record of the decision, the orchestrator adds a comment afterward that names the affected node and does not quote the value.

## Limits

- **Copies outside the store.** Earlier exports, backups, copies of the file, the Git history of a committed store file and remnants on the storage device still hold the value. Finding and deleting them is the operator's job.
- **Restoring an old export brings the value back.** A store restored from an export made before the redaction holds the value again. No command merges history into an existing `edn:` store: `graph import` only creates a new store and refuses an existing destination with `conflict`. An import therefore cannot put the value back into a redacted store, and it cannot clean an old export.
- **Hash commitments remain.** PIM does not recompute IDs or stored digests. A node, edge or reference ID is a hash over the event that created it, including props given at creation, edge props or the reference target. `result_sha256` on an attempt covers the submitted outputs. `invocation.params_sha256` on a run covers the invocation's parameters. The mount digest covers the mounted document. Anyone who can guess the value can confirm the guess against these hashes. They cannot recover a value they cannot guess.
- **Refused positions stay.** A literal in a label, a key, an ID, the `_config` namespace, a process definition, or a string or number PIM reads back is refused, not removed. A removed label still counts, because the record keeps it. PIM has no command that cleans such a store. The operator rotates the secret and either accepts the remaining text or retires the store: recreate the needed records in a new store and delete the old files and their copies.
- **Later steps see the marker.** If a later step of a run reads an output that was redacted, it reads `[pim:redacted]`. The orchestrator must supply the real input by another route or rerun the producing step.
- **PIM matches only the exact text.** A base64 or URL-encoded copy, a different case, or a value split across two fields is a different literal. Name each form.
- **`ladybug:` stores are not covered.** See below.

## An interrupted redaction

A crash between the rename of the new store file and the removal of the sidecar leaves `NAME-log.edn` beside the redacted store. That sidecar still holds the value. Readers ignore it, because its last command equals the snapshot's head, and they return the redacted state.

The operator sees the state as a `NAME-log.edn` file that exists after a redaction that did not report success. Running the same redacting compress again finishes the removal. For one literal it reports `matched` as `[0]`, `present_before` as `[true]` and `sidecar_removed` as `true`. The next write of any command also removes the folded sidecar. A redaction is finished only when a run has returned its result and no `NAME-log.edn` or temporary file remains beside the store.

## `ladybug:` stores

`pim compress` refuses a `ladybug:` store with `unsupported`, with or without a redaction. The value stays in the store's Git command journal, in its native graph and in every authority backup exported from it. [Issue #119](https://github.com/dixson3/pim/issues/119) tracks a remedy.

An operator of such a store can rotate the secret, restrict who receives the store directory and its exports, and stop publishing exports that contain the value. The operator cannot remove the value from the `ladybug:` store or produce an export of it without the value.

The operator can also move the work to an `edn:` store. `graph import` creates a new `edn:` store, under a new store ID, from a `graph export` of the `ladybug:` store, and a redacting compress then applies to the new store. The `ladybug:` directory, the export file and every backup still hold the value until the operator deletes them. [Tutorial: remove a leaked value](../tutorial/edn-store.md#remove-a-leaked-value)

[EDN file stores](0021-edn-file-stores.md) · [Journal and identity](0001-journal-and-identity.md) · [Consumer contract](0020-consumer-contract.md) · [Client interfaces](0010-client-interfaces.md)
