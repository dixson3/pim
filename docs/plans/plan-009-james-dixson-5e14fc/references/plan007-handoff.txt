---
type: Handoff
okf_spec: OKF-PLAN
description: Partial #29 delivery — what #23 may rely on from the captured yoshiko-flow requirements and bd 1.3.1 baseline, and what remains open.
---
# Handoff: #29 stage 1 → #23

**Status of #29:** partially delivered. This package is the consumer inventory, contracts,
representative real-bd baseline and requirement synthesis. App definitions (`beads-*.toml`),
the full conformance suite and the emulator (#30) are **not** delivered; #29 stays OPEN.
#23 may start on this evidence now; it does not need to wait for app mapping.

Read in this order: [requirements.md](requirements.md) →
[non-beads-scenarios.md](non-beads-scenarios.md) →
`evidence/baseline/results.json` (with `interpretation.json` beside it; bundle-root path) →
[consumer-contracts.json](consumer-contracts.json) for any row's source.

## For #23

Each item is a measured or source-backed fact about the beads consumer, followed by the
question it puts to #23. None of them is a decision.

1. **Default visibility is a bundle of beads view policies.** Plain listings hide closed nodes
   (R-04), gates (R-05) and ephemeral nodes (R-21); yoshiko-flow asks for each explicitly
   (`--all`, `--type gate`/`--include-gates`, `--include-ephemeral`) when it needs them.
   *Question:* is "views-only" (#23 option 1) sufficient to reproduce three independent default
   filters, and are they app-declared views rather than a stored participation field? NB-5 shows
   a completed node that must remain recallable.
2. **Readiness is the central workflow computation** (R-11): open, unclaimed, non-gate, all
   *blocking-type* dependencies closed, optionally scoped to a subtree; multi-ready. Only `blocks`
   withholds readiness; `discovered-from`/`related` do not (R-12). **Measured divergence:** bd
   1.3.1 puts open epics in the frontier at every level and scopes `ready --parent`
   recursively, while yoshiko-flow's loop drains `ready` until empty and closes containers itself
   (S-F5-01, S-F3-06). Whether containers belong in a frontier is a view/eligibility question. *Question:* where does "which edge types block" and "which states are eligible"
   live, given NB-1/NB-2/NB-3, where readiness is meaningless or edges carry props?
3. **Completion is `status == closed`, gates included** (R-07), with a verbatim close reason used
   as a tombstone record (R-15) and reopen by status change. *Question:* how does a beads app
   express this without making open/closed a core authority (#23 "removal of core open/closed")?
   NB-1 (superseded, never closed) and NB-2 (accepted can return to contested) are the
   counterexamples.
4. **Close ordering is enforced by the consumer** (R-08, corrected after review F3): yf-plan
   resolves the gate before closing the wrapper and checks this itself. bd 1.3.1 also refuses to
   close a node with an open blocker unless forced, but that refusal is a backstop yoshiko-flow
   does not rely on, and its gate-deferral path (R-33) would need close *not* to refuse.
   *Question:* should ordering be an app transition guard over edges (cf. provenance P8), or stay
   consumer logic?
5. **Gates are ordinary nodes** with structured metadata, resolved by closing, never
   auto-resolved (R-16, S-F5-02), excluded from readiness (R-05). *Question for #8/#23:* is
   "gate" a kind with its own participation in readiness, or a blocking edge with a condition?
6. **Removal is tombstoning, not deletion** (R-15): consumers never delete; bd's delete removes
   incident edges. Deletion semantics are #24's, but #23 must not map Close to exclusion silently.
7a. **Container completion is explicit for the consumer** (R-35): yoshiko-flow closes containers
   bottom-up in its own cascade and expects no auto-close. bd 1.3.1 leaves plain epics open but
   **auto-closes a poured molecule root** when its last step closes (S-F6-01, review F2).
   *Question:* is "all children terminal" a derived view, an app rule, or a stored transition,
   and does it fire on replay/merge?
7. **Claims and resume are state + assignee** (R-09, R-27): claimed nodes leave the frontier;
   resume resets in_progress to open. Retry counts are consumer metadata (R-23).
8. **Typed edges and per-node metadata are general needs** (R-12, R-22, R-23): plausible
   library capabilities, independent of beads.

9. **Row order is not a contract** (R-36): repeats differ in array order; consumers should not
   depend on it, and #23's views should not promise one.

**Lifecycle questions this capture does NOT answer:** concurrent claims by two actors;
merged concurrent transitions; replay/re-fold of transitions; as-of historical queries (bd's
Dolt history was not exercised); behavior under AppSpec change; cross-app edges. #23 must
investigate these directly.

## Version-specific

bd 1.3.1 (Homebrew, sha256 `eaf8c29f…b1fd`), embedded storage, observed in confined fresh
stores. These describe that build, not requirements: gate-typed formula wrappers and molecule
auto-close (R-18, R-35), containers in `ready` and recursive `ready --parent` (R-11), the
unenforced epic-blocking rule (R-13), an unstable 50-row page on `gate list` (R-17), metadata on
`gate list` (R-05), uninitialized `status` without JSON (R-28), numeric coercion in
`--set-metadata` (R-23), unstable row order (R-36). Two were observed only under the harness
environment (non-TTY, `BD_NON_INTERACTIVE=1`, scratch env) and are qualified accordingly: plain
`list --json` returning 55 of 55 despite the documented default limit of 50 (R-04, unexplained),
and the refused id-less close (R-10).
yoshiko-flow's documentation targets bd 1.0.5 in several places; where they disagree, the
consumer's *defensive* behavior still works against 1.3.1, with one exception: the
`resolve-start-gate` wrapper lookup (R-18).

## Unresolved

- R-30 shared-store resolution from linked worktrees: not run (harness runs only bd).
- R-28 wedged-store `status --json` error-at-exit-0: not reproduced (needs a corrupted store).
- R-33 gate deferral by tombstone: consumer description conflicts with measured close refusal.
- R-06 whether any consumer needs dotted child ids; multi-parent tolerance unprobed.
- R-21 wisp semantics: one consumer, retention questions for #26.
- Server/shared-server/proxied modes: not exercised (denied network/sockets by design).
- Consumer-side defects listed in requirements.md: yoshiko-flow follow-ups, not pim work.

## Deferred

- **#29 later stages:** `beads-*.toml` app mapping; a conformance suite derived from
  `scenarios.json` and extended to the unmeasured items above; differential runs against a pim
  implementation.
- **#30 emulator:** CLI/JSON impedance (R-01, R-17, R-25, R-28) and bd maintenance stubs (R-29)
  are adapter work for the emulator. Must not hide missing readiness/gate/formula/loop/wisp
  semantics in an adapter-owned graph engine (operator direction).
- **#24 deletion, #25 walk ownership, #26 ephemerality, #8 gates:** inputs R-15, R-06, R-21,
  R-16 respectively.
- **#27:** no active pim stores; no migration requirement arises from this capture.

Boundary labels throughout are tentative hypotheses. No pim core, app or lifecycle design is
accepted by this handoff.
