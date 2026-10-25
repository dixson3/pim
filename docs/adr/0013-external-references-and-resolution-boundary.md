# ADR 0013: External references are pointers; resolution is explicit and outside journal processing

**Status:** accepted
**Scope:** pointer/resolution boundary; URI profile and resolver API below are proposed
**Date:** 2026-10-25
**Plan:** plan-001-james-dixson-c3af0a (Issues 1.2 and 2.5); ADR audit follow-up `pim-5l1`

## Context

Plan-001 adopted external references as pointers rather than attached content, and the model
already implements that boundary. ADRs 0001, 0002 and 0006 describe their journal identity
and persistence but do not state who may resolve them. The operator accepted recording this
boundary during the 2026-10-25 ADR audit follow-up and requested a URI-standard direction
that could lead to a resolver trait in `pim-core`.

An external reference currently contains `id`, `kind`, `target` and optional `role`.
`RefKind` is `Url`, `Path`, `Node`, `Commit`, `Blob` or `Custom(String)`; `target` is an opaque
string. A path or commit hash may need context that the current value does not carry. A
reference's existence does not prove that the target is available, authorized, unchanged or
safe to retrieve.

The alternatives are implicit resolution inside journal processing, an explicit host
resolver, or no resolution interface at all. Implicit resolution would make replay depend
on network/filesystem availability, credentials and mutable external content. An explicit
interface can preserve the existing boundary without preventing retrieval tools.

## Decision

**An `ExternalRef` is a pointer, never an implicit content attachment or I/O instruction.**
Core journal processing stores and folds references; it does not resolve them.

- `Store::apply`, fold, rebuild and journal sync must not fetch a URL, read a referenced
  filesystem path, invoke a resolver or run a referenced command. This does not prohibit
  backend I/O needed to persist or transport the journal itself.
- Adding a reference does not import its target's bytes into the journal. If an application
  wants to record a quotation, observation or fetched artifact, that is a separate explicit
  operation with its own provenance and storage policy, not a hidden effect of `RefAdd`.
- `RefId` identifies the reference-add event under ADR 0002. It is not the target's content
  digest, a guarantee of freshness, or a universal deduplication key for equal locators.
- Target text is preserved as supplied. Do not silently canonicalize a stored locator or
  rewrite historical iotas: reference identity depends on the hashed add iota.
- A future resolver is explicitly invoked by an application/host, separately from journal
  processing. A trait and associated data/error types may live in `pim-core`, while concrete
  network/filesystem/VCS implementations and credentials remain host-owned. Merely defining
  a trait in core does not authorize `Store` to call it.
- Resolution must not grant access merely because a locator was present in a synced graph.
  The host supplies authority and policy; target content is untrusted input. Resolver
  credentials are host-managed, not embedded in reference targets or journal props.

This decision records the accepted boundary; it does **not** introduce URI validation,
resolver code, a new reference wire format, or a journal migration.

## Consequences

Replay stays independent of external target availability. A journal can preserve a broken,
private or temporarily unavailable reference without failing to rebuild. Applications remain
responsible for retrieval policy and for explicitly recording what they observed.

### Proposed URI profile — not yet an enforced contract

Use [RFC 3986](https://www.rfc-editor.org/rfc/rfc3986) as the syntax basis for a future portable
locator profile, rather than inventing another generic URL grammar. Use
[RFC 8089](https://www.rfc-editor.org/rfc/rfc8089) for filesystem URI interoperability. A future
plan must ratify the profile and compatibility rules before adding validators:

| Target | Proposed portable representation | Open question |
| :-- | :-- | :-- |
| Web resource | Absolute `https:` URI; explicit policy for other schemes | Redirect/origin policy, version pinning, fragment interpretation and offline behavior |
| Filesystem resource | `file:` URI for explicitly machine-local use; relative paths need an explicit base/context | Portable project-relative roots, symlink traversal and authorized filesystem boundaries |
| pim node | Fully scoped store identity, namespace and full node ID | URI scheme/authority grammar, stable store identity and remapping between stores |
| VCS commit/blob | Repository identity plus complete object ID and object kind | Scheme, hash-algorithm identification, repository lookup and optional path/revision selectors |
| Custom reference | Explicitly registered scheme or resolver-specific typed locator | Extension/versioning rules and unsupported-scheme behavior |

A scheme allowlist is a host policy, not proof that any target of an allowed scheme is safe.
For example, HTTP access still needs origin/address/redirect controls; file access still
needs root and symlink checks. Reject embedded secrets in newly designed portable locators.
Existing opaque `Path`, `Commit`, `Blob`, `Node` and custom targets must not become invalid on
replay merely because they do not satisfy the future profile.

Decide parsing and comparison separately from stored bytes: normalized lookup must not
silently change a `RefId`. Mutable URLs and paths need an explicit distinction between a
locator and a verified snapshot/content digest. URI fragments/selectors and the relation
between `RefKind` and URI scheme remain design questions, not current guarantees.

### Proposed resolver contract — no trait implementation in this change

A future `ReferenceResolver`-style trait should separate:

- **Request:** the reference, explicit resolution/base context, and a host-granted policy or
  capability. Parsing/dispatch is separate from effectful retrieval.
- **Result:** resolved identity/locator, media type and provenance, with optional content
  digest/revision and bounded or streaming content. Retrieval returns data to the caller;
  it does not mutate the graph automatically.
- **Errors:** unsupported locator/scheme, missing context, denied, not found, unavailable,
  integrity mismatch and resource-limit failures, without leaking credentials.
- **Execution:** the host owns timeouts, cancellation, byte limits, caching/freshness and
  authentication. Choose synchronous versus asynchronous/streaming interfaces before
  fixing a public trait; do not force a runtime dependency into the synchronous core.

The pointer boundary is accepted now. The exact URI grammar, supported schemes, resolver
signature, capability model and migration rules require a later decision and tests. No
`pim://` syntax or resolver implementation is claimed to exist.

## Evidence

| Claim | Source | Quote / basis |
| :-- | :-- | :-- |
| Pointer-only is an adopted requirement | [plan-001](../plans/plan-001-james-dixson-c3af0a/plan.md), lines 85–87 and Issue 1.2 | "refs are pointers never content"; "ExternalRef (Url/Path/Node/Commit/Blob/Custom; pointer only)" |
| Core does not resolve targets | [prior-art synthesis](../plans/plan-001-james-dixson-c3af0a/findings/exp-001-prior-art-synthesis.md), line 86 | "Attached refs are pointers; core never resolves" |
| Current reference model is opaque | [model.rs](../../crates/pim-core/src/model.rs), `RefKind` and `ExternalRef` | "Core never resolves these"; "nothing here dereferences `target`" |
| Current app surface adds/lists/removes pointers | [ref_cmd.rs](../../crates/pim-app/src/ref_cmd.rs), `AddArgs`, `execute` | Target is documented as "URL, path, hash, ..." and recorded with `Mutation::ref_add` |
| URI and resolver details are future design, not measured implementation | Operator's 2026-10-25 audit follow-up; task `pim-5l1` | Requested a ref/URI standard direction that can lead to a core resolver trait; the proposals above require a subsequent decision |
