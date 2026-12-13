# 0001 — Journal and identity

A persistent `ladybug:` store is a journal-authority store. It records an accepted command in a private command journal, a bare Git repository inside the store, before applying it to the Ladybug graph. Its command envelope preserves the original events and the command result. A writer acquires the journal lease, reconciles any publication whose outcome is unknown, and brings the graph to the journal head before admitting the next command. One native transaction applies the graph rows, indexes and the applied-head receipt together. [Command envelope and admission](../../crates/pim-core/src/authority.rs) · [Command journal](../../crates/pim-ladybug/src/command_journal.rs) · [Store implementation](../../crates/pim-ladybug/src/store/authority.rs)

A rejected command, a publication whose outcome is unknown, and a committed command whose materialization is pending require different handling. A caller can resolve the request identity after an uncertain publication. A native failure after confirmed publication leaves the command committed. Fresh reads require the materialization to cover the journal head; the owner catches up once and otherwise answers `not_current`.

**Other store modes.** `ladybug-memory:` runs the same protocol and outcomes over a volatile in-memory journal. `offline:` has no journal of its own: it replays events read from a store or an export into a private read-only store (ADR 0020). The earlier native-authoritative format, which committed events and graph in one Ladybug transaction with no command journal, is retired; see the amendment below.

**Rebuild.** `pim owner maintenance --action rebuild` repairs the native graph from the journal. It runs offline, holding the owner locks, and is refused with `already_owned` while an owner serves the store. It replays the validated journal into a separate candidate, compares the candidate with an independent fold of the journal's events, and only then replaces `native/`. The replaced directory is kept under `native-evidence/`, and the journal is never written. The rebuild is refused with `authority_refused`, changing nothing, when the existing native receipts show history the journal lacks. A store whose `native/` is missing or damaged reports `rebuild_required` and names this command. The `--json` result reports the head, the commands, events and records applied, and where the old native data was preserved.

**Identity.** A namespace scopes its events. Nodes, edges and external references written through a store receive identifiers derived from their creation events. Subsequent changes retain the target's identity. Replicas and logical clocks support deterministic replay. Journal import and graph import carry identifiers as recorded and do not re-derive them; only the EDN instance path checks derivation. External references identify resources such as URLs or files. Resolving those resources belongs to the consumer. [Core model](../../crates/pim-core/src/model.rs)

Known open defects in this area: [#53](https://github.com/dixson3/pim/issues/53) (buffer pool exhaustion under concurrent handles) and [#54](https://github.com/dixson3/pim/issues/54) (an open writer after authority data becomes undecodable). The replay of a same-id edge with a changed destination ([#14](https://github.com/dixson3/pim/issues/14)) is fixed; see the 2026-12-12 amendment.

## Amendment (2026-11-22): native-authoritative stores retired

Stores in the native-authoritative format are no longer created or served. `pim owner init --legacy-native` has been removed. Opening such a store through the CLI, the owner, `offline:`, the frozen-document path or a binding is refused with `unsupported`, naming the retired format. Detection is read-only: the store's files are never modified, renamed or deleted, and there is no migration. The in-place rebuild that only that format supported is gone; `--action rebuild` now means the journal rebuild described above. This removal is part of consumer contract version 2 (ADR 0020).

## Amendment (2026-12-10): the Git command journal is deprecated

ADR 0021 deprecates the Git command journal inside `ladybug:` stores. It is not removed. `ladybug:` stores are still created with a Git journal, an owner and a native graph, existing stores keep working, and everything above still describes them. No new capability will be built on the Git journal.

Removing it is a separate decision with three preconditions, set out in [ADR 0021](0021-edn-file-stores.md):

1. The `ladybug:` authority moves to the command log of ADR 0021 through the existing `CommandJournal` trait.
2. The crash and unknown-outcome contract is restated for an append. Today the data is durable before the commit point; an append makes the write itself the commit point.
3. Consumers move to a new contract version, because head identifiers stop being Git commit ids.

The default `edn:` backend uses its own hash-chained command log. Local clients can share an EDN store through advisory locks. Clients that need durable command receipts can select `ladybug:`.

## Amendment (2026-12-12): replaying a same-id edge converges

A write through a store derives a fresh edge identifier, so two `EdgeAdd` events for one edge identifier arrive only from imported or merged history. When they name different destinations, the event with the greater stamp wins. A stamp is the event's logical clock, then its replica. Folding the two events in either order gives the same graph: the edge points at the winner's destination, and only that destination lists it as an incoming edge. A later `EdgeRemove` leaves the edge under neither destination. Folding a stale `EdgeAdd` after the winner changes no edge.

Before this fix, the reference fold left an incoming entry under the old destination when the older event was folded first. Readiness reads incoming edges, so the old destination could stay blocked. For example, evidence E `supports` claim K1 and is then replaced by E `supports` K2: while E was open, K1 kept waiting on it. A store whose history holds such a replacement now unblocks the old destination when its only blocker came through that entry, and incoming reads of the old destination no longer return the edge. The EDN store folds with the reference reducer and changes. The Ladybug graph replaced the edge's link row and gave the corrected answer before and after; the parity tests compare both backends with a rebuild from the reducer records. [Reducer](../../crates/pim-core/src/merge.rs) · [Replacement tests](../../crates/pim-core/tests/edge_replace.rs) · [Backend parity](../../crates/pim-regression/tests/ladybug_parity.rs)
