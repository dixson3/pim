---
type: Design Proposal
title: Casefile storage and interoperability options
---

# Casefile storage and interoperability options

## Proposed direction

Evolve PIM in place. Preserve EDN authoring, invocation identities, attempt replay and guarded closure. Implement and exercise case ownership on an existing store before adding a remote backend. One authoritative database can hold case lifecycle, issues, claims, gates, accepted results and thin references to externally held evidence. A separate document store can continue to own document bytes. The integrity requirement is that evidence acceptance and case advancement commit together. Two independent API writes to the same database still leave a crash window.

| Candidate | Reuse | Work and decision criteria |
| --- | --- | --- |
| PIM with PostgreSQL and a BDP interface | PIM defines domain operations. A transactional service can own case state and scheduling. BDP relationships can themselves carry identity, properties and revision references. | Implement factory claims, fencing, authorization, durable acknowledgments and case export. Keep mutually dependent issue and process writes within one transactional scope. Generic BDP resource CRUD supplies no Beads scheduling semantics. |
| Beads with Dolt as the sole database | Native formulas, molecules, ready selection, claims, heartbeats and recovery. Beads can represent membership with a custom case type and `member-of` links. | Demonstrate that validated case resolution and its evidence commit atomically through a supported write path. Prevent direct client closure from bypassing case rules. Model distinct assertions explicitly when multiple predicates share an ordered pair. |
| Beads formula import into PIM | Adopt reusable work graphs while keeping PIM as the execution authority. Preserve definition revision, parameters and generated identities. | Specify a supported formula subset. Test dynamic bonding, parallel siblings and joins explicitly. Reject unrepresentable constructs with diagnostics. Lifecycle semantics differ for ephemeral wisps, squashed digests and durable case evidence. |

A greenfield engine is an option if native Beads execution becomes essential and replacing PIM’s contracts is an explicit decision. Carry the existing calculator case and new scenarios forward as acceptance fixtures. Avoid independently authoritative issue status and case lifecycle across two databases. [Existing comparison](https://github.com/dixson3/pim/blob/main/docs/overview/beads.md) · [Beads molecules](https://github.com/gastownhall/beads/blob/v1.4.0/docs/workflows/molecules.md) · [BDP relationship and transaction semantics](https://github.com/gastownhall/bdp/blob/00080a9f404792bf73d5213c0998ff3213ab18b5/specs/generated/bdp.md)

## Deployment and portability evidence

In a local swarm one repo-common store serves multiple worktrees. Beads v1.4.0 linked worktrees can share an embedded tracker without HTTP. For remote native clients, `bd serve` requires Dolt SQL server mode. Two HTTP clients racing for one eligible issue produced one winner in the comparison. Distinct environments retrieve repository commits and versioned documents through authorized resource services. The factory service must bind authenticated worker identity and enforce case permissions. [Worktrees](https://github.com/gastownhall/beads/blob/v1.4.0/docs/reference/worktrees.md) · [Native server deployment](https://github.com/gastownhall/beads/blob/v1.4.0/engdocs/SERVE_RUNBOOK.md)

At Rust revision `41947ce`, `rust:v0:<origin>` exposes Beads v0 operations through BDP calls. Its listener serves one connection at a time and its upstream token authenticates the bridge to Beads. A worker can instead open the adapter in-process. Benchmark the actual provider and client path before selecting it for concurrent factory traffic. PostgreSQL is the Rust implementation’s versioned resource backend. [Bridge](https://github.com/donnabox/bdp-rs/blob/41947ceb6abdc65edb58a05873e4d602d115e330/crates/bdp-v0/src/lib.rs) · [Listener](https://github.com/donnabox/bdp-rs/blob/41947ceb6abdc65edb58a05873e4d602d115e330/crates/bdp-protocol/src/server.rs#L134-L149) · [Backends](https://github.com/donnabox/bdp-rs/blob/41947ceb6abdc65edb58a05873e4d602d115e330/README.md)

Beads v1.4.0 `bd link` accepted a custom `cites` edge and the edge survived JSONL import with both endpoints present. Omitting the target allowed import to succeed with a skipped edge. A provenance transcript binding visible through `bd provenance log` was absent after `bd export --all` and import. BDP 0.2.3 permits filtered current-resource export but refuses filtering in revision-history export. PIM currently exports every namespace in a store. Each candidate needs an explicit shared-store case transfer test with a fresh destination. [Beads export](https://github.com/gastownhall/beads/blob/v1.4.0/docs/cli-reference/export.md) · [BDP export contract](https://github.com/gastownhall/bdp/blob/00080a9f404792bf73d5213c0998ff3213ab18b5/specs/generated/core.md#L2570-L2659) · [PIM archive boundary](https://github.com/dixson3/pim/blob/main/docs/architecture.md)
