---
type: Request for Comments
status: Draft
---

# RFC — A BDP scope for each Casefile

A team starts from a Jira story or GitHub issue. It wants a plan it can revise, standard procedures it can invoke, and a record it can reopen after the worktrees are gone. This RFC proposes one versioned Beads Protocol (BDP) scope per Casefile, backed by PostgreSQL. It asks whether to deliver that design through PIM or through a greenfield client and service package called `bpim`. The existing PIM architecture remains the shipped baseline. The first decision is which assumptions to test. [Casefile program](https://github.com/dixson3/pim/issues/102) · [Provider qualification](https://github.com/dixson3/pim/issues/110)

## The case and its plan

The **Casefile** owns the request, plan revisions, invocations, attempts, gates, decisions and evidence. A **Plan** describes the work currently proposed to satisfy the request. Keeping their identities distinct lets a reviewer replace part of a plan without losing the reasons earlier work was undertaken. A plan definition can be shared as EDN. A portable Casefile additionally carries the history and evidence needed to interpret a particular execution.

For example, Momotron invokes plan validation, prepares a branch and worktree, dispatches implementation, and calls the standard test and review processes. An integration test fails at commit A. The worker submits its result against the attempt it claimed. PIM records the frozen inputs, tested commit, output and decision. An authorized plan amendment adds a fix and a new test, each linked to the finding. A policy may require a human to approve that amendment. The earlier verdict still applies to A. The eventual merge and cleanup have their own outcomes. Archive verification must work after removing the worktree. [Software delivery scenario](https://github.com/dixson3/pim/blob/b1ad0f6/docs/casefile/worktrees.md)

| Owner | Responsibilities |
|---|---|
| BDP provider on PostgreSQL | Typed resources and relationships, revision history, guarded mutations, changefeed, and atomic execution of installed operations. The optional Issue package supplies dependency readiness and claim operations. |
| PIM domain package and client, or `bpim` | Case membership and authorization, legal transitions, frozen guidance, formula compilation, attempt fencing, evidence acceptance, plan amendment and EDN interchange. Clients drive the ready/claim loop. The service validates the claim and commits the accepted outcome and successor obligations together. |
| Momotron | Own the standard plan, code review, integration and cleanup definitions. Dispatch agents and tools, request human decisions, reconcile external effects such as PR creation after a crash, and submit their evidence. |

## Formulas and execution forms

Support Beads formula TOML, an explicit EDN encoding of the supported Beads formula language, and existing native PIM workflow EDN. Keep source format independent of execution form. A caller can publish or fetch a pinned definition and either materialize it as an issue dependency graph or register and repeatedly invoke it as a process. Preserve source identity, original revision, parameters and generated identities. Retrying an invocation after a lost reply recovers the original IDs. An intentional repeat creates a distinct run.

Use equivalent TOML and EDN fixtures with two parallel steps and a dependent join. PIM’s current process validator rejects parallel splits. Specify and test join readiness on the process target before claiming equivalence. Declare supported composition, dynamic bonding and wisp retention explicitly. Report an unsupported construct before committing a partial graph. Evidence required for a decision must be durable. [Formula loader](https://github.com/dixson3/pim/issues/115) · [Process validator](https://github.com/dixson3/pim/blob/b1ad0f6/crates/pim-document/src/process.rs#L760-L779) · [Beads formula model](https://github.com/gastownhall/beads/blob/fc380a5e/internal/formula/types.go#L72-L128)

## Scope, discovery and archive

Place all mutually dependent case writes in the case scope. Keep a registry outside it with the stable case ID, authorized endpoint, lifecycle generation, and eventually the verified archive locator and digest. A factory-wide ready index can suggest candidate scopes. Each scope rechecks eligibility, identity and permissions when granting the claim. This permits stale index entries and gives no global priority guarantee. If strict global ordering is required, specify that scheduling contract separately. Transactions stop at scope boundaries. Shared guidance and formulas therefore need pinned revisions and an explicit policy for including their contents in an archive. [Transaction boundary](https://github.com/gastownhall/bdp/blob/8d9cab67/specs/generated/bdp.md#L292-L305)

1. **Close and seal.** PIM records the terminal decision. An authorized provider operation then fences every write path, drains in-flight writes, and returns the sealed scope identity, generation and final cut. A retry can recover that result.
2. **Export and verify.** Retain the whole durable BDP revision stream and a PIM EDN manifest identifying plan revisions, pinned shared definitions and guidance, evidence digests, and required external bytes. Declare whether the archive promises offline inspection, self-contained inspection or resumable restoration. Restore into isolation and verify a prior revision, tombstone, decision and original acknowledgment. Fence prior live leases.
3. **Retire conditionally.** Release live rows only for the verified sealed generation. Keep a directory record that resolves old links. Test crashes between directory and scope updates, including after purge but before acknowledgment. Never reassign a retired case identity to unrelated work. [Scope lifecycle proof](https://github.com/dixson3/pim/issues/124) · [Case archive contract](https://github.com/dixson3/pim/issues/108)

### What the reviewed implementations establish

| Source baseline | Consequence |
|---|---|
| [BDP `8d9cab67`](https://github.com/gastownhall/bdp/blob/8d9cab67/specs/generated/core.md#L2326-L2340) | History export takes a consistent whole-scope cut. Filtering applies to current state. Ephemeral resources are excluded. History restore is an advertised provider capability. |
| [Beads `d021f43`](https://github.com/gastownhall/beads/blob/d021f43/internal/httpapi/bdp_serve.go#L129-L155) | One served workspace exposes one unversioned BDP scope. The bridge provides Beads operations through calls. Its BDP mount lacks revision export and import. It provides a behavioral reference for work items. |
| [Rust PostgreSQL provider `690fc1c5`](https://github.com/donnabox/bdp-rs/blob/690fc1c5/crates/bdp-postgres/src/lib.rs#L1657-L1832) | Named scopes share tables. Revision export includes tombstones, while import creates fresh revisions and declines history restoration. Internal call frames and replay entries are outside the resource export. The stock listener binds one scope. Multi-scope routing, authorization and retirement need implementation. |
| [PIM `b1ad0f6`](https://github.com/dixson3/pim/blob/b1ad0f6/crates/pim-app/src/closeguard.rs#L6-L26) and [Momotron `fa35c61`](https://github.com/dixson3/momotron/blob/fa35c61/skills/momotron/scripts/momotron_lib/graph_layout.py#L73-L91) | Existing consumers depend on pinned invocations, attempt identity, guarded closure, export/restore and offline inspection. Preserving EDN syntax alone would leave these behaviors untested. |

PostgreSQL needs durable registry state, which can live in a management scope or a provider table. Start with cases, tasks, invocations and evidence as BDP resources. Use existing replay storage if it satisfies retry and restore requirements, or record an acknowledgment resource in the same transaction. Add indexes or derived tables for measured lookup costs. A scope purge must account for resources, edges, frames and replay records. A scoped handle alone supplies no tenant authorization. These are source findings and proposed tests. A live archive, concurrency or deletion experiment is still outstanding. [Provider migrations](https://github.com/donnabox/bdp-rs/tree/690fc1c5/crates/bdp-postgres/migrations)

## Changes worth testing below PIM

| Proposed provider capability | Acceptance test |
|---|---|
| Optional management package for provisioning, authorized discovery, sealing and conditional retirement | A worker races the seal. Its entire transaction lands before the recorded cut or fails. An old retire request cannot affect a restored case. |
| Faithful history restore with declared replay and continuation behavior | Restore IDs, pins, tombstones and service-set fields. A client retry recovers its acknowledged result. An obsolete cursor or claim cannot operate on a new generation. [Upstream restore question](https://github.com/gastownhall/bdp/issues/744) |
| Package validation inside the provider transaction | Inserting a new blocker competes with completion. Direct writes, batch writes and package calls all enforce the same live transition rule. Privileged history restore preserves earlier decisions without re-executing external actions. |
| Per-acquisition claim token in the Issue package | The same principal reacquires a task. Its earlier token cannot release, transfer or resolve the new attempt. A valid handoff preserves the retry budget. [PIM handoff requirement](https://github.com/dixson3/pim/issues/123) |

Use the existing changefeed for after-commit work. Formula interpretation, review policy and what constitutes adequate evidence remain domain decisions. The package handler runs on the server so another client cannot bypass those rules through generic CRUD.

## Would greenfield `bpim` be easier?

For the first Casefile running on PostgreSQL, **probably yes**. A thin client can expose discovery, formula loading, ready/claim, result submission and archive operations over one provider package. It can dispense with Ladybug, the current owner process and backend selection. For a drop-in replacement for Momotron, the answer is open. Both implementations need the server-side work above. A new client also needs a way to reuse or reproduce the EDN compiler, invocation identities, guarded closure, evidence replay and Python binding behavior that Momotron exercises. Forking a specification defines a contract. An executable provider and conformance tests deliver it.

| Choice | What it saves | What the project would own |
|---|---|---|
| Evolve PIM over BDP | Reuse EDN, bindings, dispatch contracts and fixtures. | Adapt existing authority, identity and recovery assumptions. Remove Ladybug from this path. |
| Greenfield `bpim` on an upstream BDP baseline with an optional package | Start with only the Casefile operations. Reuse upstream Core and provider tests wherever the wire behavior agrees. | New client/package, server integration and either a Momotron adapter or a deliberately smaller consumer contract. |
| `bpim` with a maintained BDP spec fork | Specify changes that the pinned upstream contract cannot express, on an independent release schedule. | Pin the upstream base, publish a versioned delta and capability identifiers, run upstream and fork-specific conformance tests, and maintain provider code, migrations and rebases. Identify each incompatible wire behavior before selecting this option. |

**Decision experiment.** Run the same story fixture against a PIM adapter and a minimal `bpim` client over a common provider prototype. Load a formula, race two workers, transfer an attempt, reject a stale submission, apply a review-triggered amendment, then seal, restore and inspect the case offline. Exercise one existing Momotron workflow through its normal entry point. Record which provider changes both paths shared, frontend and binding changes specific to each, upstream conformance differences, recovery failures and measured implementation effort. Select the greenfield path if it materially simplifies the required consumer contract. Maintain a spec fork only for a demonstrated contract delta that an advertised extension cannot express. Record the decision in a subsequent ADR.
