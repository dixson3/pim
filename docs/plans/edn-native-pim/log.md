# Execution log

## 2026-11-15 — Planning persisted; execution not started

- Operator selected a Lispy EDN graph language for PIM plans, process flows, app definitions and resumable instances; requested a Markdown plan before compaction and execution through fresh acpx sessions.
- Operator clarified that `.edn` is acceptable. The plan uses `.edn` by default, an optional `.pim` alias, and a content-declared format/version/role plus app/schema resolution. No universal EDN schema convention is assumed.
- Baseline inspected: `main` at `46dddcc`; no pre-existing working-tree changes were reported. Existing `MemoryJournal`, `Store::apply`, AppSpec modules, journal identity contracts, Momotron examples and the draft AppSpec-v2 proposal informed the plan.
- Created local epic `pim-pan` and phase beads `pim-pan.1` through `pim-pan.9` with dependency links. All remain open. Existing `pim-gmi` / GitHub #50 is related architecture work, not a duplicate implementation epic or accepted contract.
- The yf-plan skill/manager was not found under the repository or installed agent roots. Wrote a standalone plan without fabricating formal approval/intake/landing receipts.
- Used the installed acpx skill to prepare a fresh-session `exec --file` handoff. Local acpx version: `0.22.0`. No execution agent was launched through acpx; no production source or Momotron files were changed.
- Overview disposition: no change to `docs/overview/` in this planning turn. No ADR decision/amendment or implementation milestone occurred; the plan explicitly schedules overview disposition at those milestones and distinguishes proposed from implemented capabilities.
- Validation: local Markdown links, code fences and whitespace checks passed for all three files; `bd dep cycles` found no cycles. Independent focused plan/handoff review reported no material issues. Production tests were not run because this turn changes planning documents only.
- Next action after compaction: read `plan.md`, query `bd show pim-pan.1 --json`, and launch `session-prompt.md` through the operator-selected acpx adapter for P0 only.

## 2026-11-15 — Operator-directed Opus controller hierarchy

- The operator stopped the initial direct Codex/acpx launch. P0 remains `in_progress`; no P0 artifacts or commits were present afterward. Do not resume that cancelled session.
- New execution requirement: interactive coordinator launches an Opus 5.5 plan-controller through acpx; the controller launches Opus 5.5 workers through acpx, actively supervising them synchronously; the interactive coordinator checks the controller asynchronously.
- Created fresh Claude controller `pim-edn-plan-controller`, acpx record `3137c65e-d0f7-4ca4-889f-71557d647e80`. The adapter rejected literal `opus-5-5`; session metadata verifies native model ID `opus` has display name `Opus 5.5`. All prompts explicitly select that ID; no model fallback is authorized.
- Persisted `controller-prompt.md` and updated the plan's execution protocol. Current phase authorization remains P0 only. Runtime logs/status live under `/tmp/pim-edn-controller-3137c65e/`; planned asynchronous checks are approximately every two minutes while active.
- Controller owns subsequent plan/bead updates and verified P0 completion. Worker scope is contract/parser/fixture artifacts; it returns evidence to the controller. No P1 launch or push is authorized by this orchestration change.

## 2026-11-15 — P0 execution started under Opus controller

- Controller `pim-edn-plan-controller` (acpx record `3137c65e-d0f7-4ca4-889f-71557d647e80`, Claude adapter, model `opus` = Opus 5.5) began P0 at 10:15 PST. Checkout: `main` at `0344f23`, clean; no P0 artifacts existed from the cancelled direct session.
- Epic `pim-pan` set `in_progress`; `pim-pan.1` remains `in_progress` until the controller verifies acceptance.
- Worker: fresh acpx Claude session `pim-edn-P0-opus-worker-1`, `--model opus`, prompt [handoffs/P0-worker.md](handoffs/P0-worker.md). Scope: `contracts.md`, parser-selection evidence/probes, fixture/acceptance matrix and illustrative fixtures under this plan directory. Worker does not touch beads, plan.md, log.md or `evidence/P0.md`, and does not commit.
- Supervision: controller waits synchronously on each worker turn, reviews actual files, sends corrections to the same session, and writes evidence/bookkeeping. Runtime status: `/tmp/pim-edn-controller-3137c65e/progress.json` (disposable). Default acpx permission policy unchanged.

## 2026-11-15 — P0 complete (pim-pan.1 closed)

- The worker `pim-edn-P0-opus-worker-1` (Opus 5.5, model verified before each prompt) ran three synchronously supervised turns: deliverables, correction 1 (process-app sketch and oracle, number round-trip, label-set collision, consistency) and correction 2 (total restore check order). Each turn exited 0. There were no permission denials and no nested agents.
- Deliverables: `contracts.md`, `parser-selection.md`, `fixture-matrix.md`, `fixtures/` (4 valid, 3 sketch, 39 invalid), `probes/` (standalone; outside the workspace).
- Controller re-ran the crate check, the issue and process oracles and the number probe; outputs were byte-identical. Anchors matched the matrix 38/38, and the link/whitespace/fence/ID checks found 0 problems. Details: [evidence/P0.md](evidence/P0.md).
- Decisions:
  - Parser: an own iterative reader in a new `crates/pim-document`, with `edn-format` as a dev-only oracle.
  - Envelope: `(pim {:format :pim/document :version 1 :role …})`, with no tags.
  - Aliases are persisted as `pim-alias:` labels and the `pim-alias` edge prop.
  - Each writer session gets a fresh replica.
  - App resolution uses a closed catalog with an optional hash pin.
  - An instance is one `.edn` journal export, with per-event digests and a trailer.
  - Concurrency is a file lock plus a frontier check.
  - AppSpec v2 (#50) is not adopted, and the process execution profile stays a proposal (B-5/B-6).
- New measured risk B-10: the workspace `serde_json` lacks `float_roundtrip`, causing 1-ULP float drift on default-parser decode. It is pre-existing; the decider is the operator / #27 owner.
- Overview: no change. P0 is a contract milestone with no ADR acceptance or user-visible implementation; the rationale is in the evidence.
- Next bead: `pim-pan.2` (P1). It is not launched; it awaits operator direction.

## 2026-11-15 — P1 execution started (pim-pan.2 in progress)

- The operator authorized "continue with P1 and work until complete" (handoffs/P1-controller.md, commit `d60bacc`). The scope is P1 only; P2 is not authorized.
- `pim-pan.2` was claimed (`in_progress`). Baseline: `main` at `d60bacc`, tracked tree clean, unrelated untracked `.pi/`.
- Implementation worker: fresh acpx Claude session `pim-edn-P1-opus-worker-1`, `--model opus` (verified to be Opus 5.5 before the first prompt), with prompt [handoffs/P1-worker.md](handoffs/P1-worker.md). The worker owns only `crates/pim-document/**`, the root `Cargo.toml` members line and `Cargo.lock`. It does not commit or touch bookkeeping.
- Review: a fresh read-only Opus acpx reviewer reads the finished diff. Corrections go back to the same implementation worker.
- Source and test changes are left unstaged for operator review; the controller commits only plan bookkeeping. Runtime status lives in `/tmp/pim-edn-controller-3137c65e/P1/progress.json`.

## 2026-11-15 — Operator pause, then resume with continuation authority

- The operator paused all execution during P1 turn 1. That turn ended `cancelled`; it was not delivered. The partial P1 draft was preserved: root `Cargo.toml` change plus untracked `crates/pim-document/` with six modules and copied fixtures, but no lib root, lowering or tests yet.
- The operator then authorized automatic continuation through P8 ([handoffs/continue-through-P8.md](handoffs/continue-through-P8.md)) and resumed work.
  - The controller continues as native session `f6dbba74-…` with new acpx record `32a4fd57-3b77-4e28-bcad-16b87f1608de`; the old record `3137c65e-…` is closed.
  - The P1 worker's native session `c5c51091-c370-4c74-bdb7-7f0f2fd7b2cf` was resumed under name `pim-edn-P1-opus-worker-1` with new record `49c0b79a-8d59-4727-babb-3cd0574a956d`. Its model was verified as `opus` = Opus 5.5.
  - The resume prompt is [handoffs/P1-worker-resume.md](handoffs/P1-worker-resume.md). Its scope is P1 only, completed over the existing draft without a restart.
- Production source stays uncommitted. Runtime logs: `/tmp/pim-edn-controller-3137c65e/resume/`.

## 2026-11-15 — P1 complete (pim-pan.2 closed); P2 started

- The resumed worker finished the P1 draft (56 tests). Fresh reviewer `pim-edn-P1-opus-reviewer-1` (Opus 5.5) reported 0 blocker/major, 7 minor and 3 nits. The same worker fixed all of them (73 tests), and the reviewer's re-check verdict was "accept P1".
- Controller validation on the final tree:
  - `cargo fmt -p pim-document --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test -p pim-document` (73 passed) and `cargo build --workspace` all exited 0.
  - `cargo fmt --all --check` fails only on pre-existing `pim-regression` drift.
- Source is uncommitted: `Cargo.toml`, `Cargo.lock` and untracked `crates/pim-document/`.
- Residual: a valid 16 MiB document can peak at about 1–2 GB of memory (linear); recorded for P8 hardening.
- Overview: no change. P1 is an internal library that is not wired into the CLI or runtime. Details: [evidence/P1.md](evidence/P1.md).
- `pim-pan.2` closed and `pim-pan.3` (P2) claimed. The worker prompt is [handoffs/P2-worker.md](handoffs/P2-worker.md).

## 2026-11-15 — P2 complete (pim-pan.3 closed); P3 started

- P2 worker `pim-edn-P2-opus-worker-1` (Opus 5.5) implemented in-memory `instantiate` in `pim-app::document`, plus `Opened::Memory`.
- Fresh reviewer `pim-edn-P2-opus-reviewer-1` accepted P2 with 0 blocker/major findings. Its four requested fixes were applied by the same worker:
  - narrow dispatch replaces `context()`;
  - nodes and edges share one alias space;
  - `instantiate_into` takes an `Option` slot;
  - malformed carriers are reported.
- Controller validation: clippy and fmt clean; `cargo test -p pim-document -p pim-app -p pim-cli` passed 222. Every `ready-P2` row is covered. Details: [evidence/P2.md](evidence/P2.md).
- Source remains uncommitted, now including `pim-app` changes.
- Overview: no change (no CLI or binding surface yet).
- Closed `pim-pan.3` and claimed `pim-pan.4`. The P3 handoff is [handoffs/P3-worker.md](handoffs/P3-worker.md).

## 2026-11-15 — P3 complete (pim-pan.4 closed); P4 started

- The P3 worker `pim-edn-P3-opus-worker-1` delivered:
  - instance documents (export, strict resume, `export_definition`);
  - document-mode operations under an exclusive lock with atomic replace;
  - `update` and source `edit`;
  - the `pim doc` CLI.
- Reviewer `pim-edn-P3-opus-reviewer-1` found one major issue (F1: `update` reverted runtime props) and three minor ones. All were fixed. The re-check verdict was "accept P3".
- Controller validation: 251 tests passed; clippy and fmt clean; a hands-on CLI walk passed. Details are in [evidence/P3.md](evidence/P3.md).
- **Controller decision (B-1):** lineage and instance metadata are stored in the journal as optional props on the `_config` `binding` node. There is no new kind and no spec or schema change, so no ADR is changed. Further amendments recorded in contracts.md:
  - three-way `update`;
  - C11.3 step 7 extension;
  - the §D mapping table.
- **Overview:** deferred to P8. The overview's statuses are tied to a committed baseline, and this source is uncommitted pending operator review.
- Both reviewer acpx wrappers exited with status 5 after `[done] end_turn`. The outputs were complete and no denials appear in the logs.
- `pim-pan.4` closed; `pim-pan.5` (P4) claimed.

## 2026-11-15 — P4 complete (pim-pan.5 closed); P5 started

- The P4 worker `pim-edn-P4-opus-worker-1` delivered:
  - a verbatim SQLite `restore` and `write_transaction` (`BEGIN IMMEDIATE`);
  - frozen-instance glue;
  - the `pim doc freeze|restore|--frozen` commands;
  - a Git parity check.
- The worker's first turn ended without a report while `check-h0.sh all` was still running. The controller waited on that existing process, which exited 0, then asked the same session for its report.
- **B-10 measured and fixed:** SQLite decode drift on 3,166 of 10,200 iotas (200 ids), down to 0 after enabling serde_json `float_roundtrip`. This was a controller decision, treated as a defect fix: no stored bytes or formats changed. The #27 owner should be informed.
- **Review:** reviewer `pim-edn-P4-opus-reviewer-1` found no blocker or major issues. Three minor fixes were applied: the restore race now returns `already_restored`, publishing uses an atomic no-clobber hard link, and the retry predicate is exact.
- **Controller validation:**
  - 461 tests pass and clippy is clean.
  - `scripts/check-h0.sh all` on the final tree: PASS (mandatory 93/93, mismatches 0, only the pre-existing D22 measured defect, adversarial PASS).
  - See [evidence/P4.md](evidence/P4.md).
- **Overview:** deferred to P8, because the source is uncommitted.
- `pim-pan.5` closed and `pim-pan.6` (P5) claimed.

## 2026-11-15 — P5 complete (pim-pan.6 closed); P7a split out and started; P6 needs an operator decision

**P5 delivered.** Worker `pim-edn-P5-opus-worker-1` delivered EDN `:app-definition` documents. They compile to canonical AppSpec TOML and are validated, imported, bound and pinned through the existing paths.

- **Review:** reviewer `pim-edn-P5-opus-reviewer-1` accepted the work with no blocker or major findings. The worker applied six fixes: the hashed TOML stdout, stored-source reporting, located spec errors, and the field path moved out of `alias`, among others.
- **Validation:** the controller ran 493 tests, plus clippy and fmt, all clean. Details are in [evidence/P5.md](evidence/P5.md).
- **Decisions (ordinary, no ADR change):**
  - B-4 resolved as Option A.
  - B-3 resolved as option (c). `(form …)` is refused because it is still only proposed.
  - AppSpec v2 is not adopted.

**P6 is blocked on an operator decision.** P6 (`pim-pan.7`) needs B-5 (an accepted bounded execution profile) and B-6 (a shipped `process` AppSpec). The process-semantics owners #25, #37, #38 and #40 are all open, and #40 explicitly requires an accepted profile before execution. Proceeding would choose new process semantics that the plan has not settled. A grouped decision brief will be prepared after the independent work finishes.

**P7a split out.** The controller created `pim-pan.10` (P7a). It exposes the document API through the Node and Python bindings and is independent of B-5/B-6. It depends on P5 and blocks P7 and P8. The worker prompt is [handoffs/P7a-bindings-worker.md](handoffs/P7a-bindings-worker.md).

## 2026-11-15 — P7a complete (pim-pan.10 closed); paused for operator decision on P6

- **P7a delivered.** Worker `pim-edn-P7a-opus-worker-1` exposed the document API through Node (napi) and Python (pyo3). Both use a strict, binding-neutral `doc(op, args, opts)` that reuses the CLI's own clap and `doccmd::run` path.
- **Review.** Reviewer `pim-edn-P7a-opus-reviewer-1` found one major issue: Node `opts` silently dropped unknown keys. That issue and six others were fixed.
- **Controller validation:**
  - 523 Rust tests passed;
  - 30 Python tests passed;
  - `doc-parity.sh` PASS (14 steps);
  - `binding-parity.sh` PASS;
  - clippy clean.

  Details are in [evidence/P7a.md](evidence/P7a.md).
- **P6 is blocked on an operator decision.** P6 (`pim-pan.7`) needs B-5 (the process execution profile) and B-6 (shipping the process AppSpec). Those are new process semantics not settled by the plan or by any accepted contract, and #25, #37, #38 and #40 are all still open.
  - The grouped brief, with a recommendation, alternatives and consequences, is in [decisions-P6.md](decisions-P6.md).
  - P7 and P8 depend on P6 and its outcome.
  - No further phase is launched until the operator decides.

## 2026-11-15 — Operator accepted bounded process execution; P6 started

- The operator selected **"Bounded execution (Recommended)"**: Decision 1 = yes (ship the `process` AppSpec) and Decision 2 = A (a bounded, acyclic, exclusive-gateway execution profile in `pim-app`, journaled, with separate run, occurrence and attempt identities and durable resume). The operator also authorized automatic continuation through P7 and P8. This invocation's runtime logs are in `/tmp/pim-edn-controller-3137c65e/approved-P6/` and `/P6/`.
- Contract records updated:
  - C12 execution is now accepted for this slice.
  - B-5 and B-6 are marked resolved.
  - The F-04 and T1–T6 matrix rows are `ready-P6`.
  - The ADR disposition records no `pim-core` change and no rule evaluator, so ADR 0005/0007/0011 are compatible without amendment.
  - #25, #37, #38 and #40 remain open investigations.
- `pim-pan.7` claimed. The worker prompt is [handoffs/P6-worker.md](handoffs/P6-worker.md).

## 2026-11-15 — P6 complete (pim-pan.7 closed); P7 started

- **Delivered.** Worker `pim-edn-P6-opus-worker-1` delivered the shipped `process` app and the bounded execution profile.
- **Review.** Reviewer `pim-edn-P6-opus-reviewer-1` first returned **not accepted**, with four majors:
  - gateway→gateway routing;
  - runs reading the live definition;
  - double claims on a generic SQLite store;
  - run nodes left unguarded.

  All were fixed across three correction turns, and the re-check accepted.
- **Controller correction.** My correction-2 prompt claimed "566 pass" when my run had shown one failure. That failure was a flaky new test caused by an existing open-admission race; it was re-verified clean with `--no-fail-fast`.
- **Final validation:** 569 Rust tests, 32 Python tests, and doc-parity (37 steps). Details are in [evidence/P6.md](evidence/P6.md).
- **Bookkeeping.** contracts.md amendments record the new code, the rules, and the guard rule.
- **Next.** `pim-pan.7` is closed and `pim-pan.8` (P7) is claimed. The handoff is [handoffs/P7-worker.md](handoffs/P7-worker.md). Momotron's primary checkout holds someone else's uncommitted work, so P7 uses an isolated worktree branch `pim-edn-p7` at `fdd1768`, with changes left uncommitted.

## 2026-11-15 — P7 complete (pim-pan.8 closed); P8 started

- **Isolation.** Momotron work ran in the isolated worktree `momotron-pim-edn-p7` (branch `pim-edn-p7`, at `fdd1768`) and is uncommitted. The primary Momotron checkout was never touched.
  - The operator committed their own pending Momotron work (`82a788a`, `4b62f96`) during P7.
  - The P7 patch applies cleanly to `4b62f96`, with no file overlap.
  - On a scratch rebase, the only failure was the pre-existing `test_handoff`.
- **Delivered.** An optional PIM backend: `momotron pim …` over `pim.doc_*`, with EDN fixtures, a converter, gap reporting, and parity, resume and provenance tests.
  - B-7 resolved as the native binding.
  - B-9 resolved as retain: YAML stays the default.
- **Review.** The reviewer `pim-edn-P7-opus-reviewer-1` ran four rounds, finding majors in the first three: multi-worker run duplication, attempt overwrite, crashed-assignee recovery, claimant identity, and a gateway crash window. All were fixed. The final re-check found no blocker or major issues.
- **Final verification.** 452 tests pass; the 58 PIM-backed tests pass in required mode; ruff is clean. Details: [evidence/P7.md](evidence/P7.md).
- **Bookkeeping.** `pim-pan.8` is closed and `pim-pan.9` (P8) is claimed.

## 2026-11-15 — P8 complete (pim-pan.9 closed); plan and epic complete

- **Docs.** P8 docs worker `pim-edn-P8-opus-worker-1` wrote:
  - `docs/pim-edn/` (reference, operations with real outputs, process profile, roles and persistence, format transition, limits);
  - updates to `README.md` and `SKILL.md`;
  - overview tab "10 · PIM EDN (working tree)". It is labelled "Implemented in reviewed working tree · not yet committed (baseline d60bacc)" and never "Shipped".
- **Controller reconciliation.** The controller reconciled contracts.md with the P8 discrepancies (C13 dispositions, C12 placement, extra rules, unimplemented C8.6 canonical export). It then re-pinned the overview once, after fixing a cited range that had shifted by one line.
- **Final qualification (controller):**
  - clippy clean and build passes;
  - 610 workspace tests passed (excluding `pim-regression`, which `check-h0` covers);
  - `check-h0.sh all` PASS;
  - 32 Python tests passed;
  - doc-parity (37 steps) and binding-parity (15 steps) both PASS;
  - Momotron worktree: 452 passed, plus 58 PIM-backed tests in required mode, ruff clean;
  - overview check PASS.
  - The only failing check is `cargo fmt --all`, on pre-existing `pim-regression` drift.
- **Final review.** Integrated reviewer `pim-edn-P8-opus-reviewer-1` found **P8 acceptance met**, with no blocker or major issues. Its three documentation fixes were applied.
- **Closure.** `pim-pan.9` and the epic `pim-pan` are closed. Details are in [evidence/P8.md](evidence/P8.md).
- **Pending operator action:**
  - review and commit the uncommitted PIM source, and the Momotron worktree branch `pim-edn-p7` (it applies cleanly to Momotron `main` `4b62f96`);
  - inform the #27 owner of the B-10 `float_roundtrip` change;
  - update Momotron's README, SPEC and requirements docs;
  - decide on the generated overview receipts.

## 2026-11-15 — P8 reopened: implement accepted C8.6 canonical definition export

- The coordinator and operator pointed out that C8.6, the explicit canonical export (`format` / `export --canonical`), is accepted in the contract but was never implemented. Recording it as a residual limit does not complete it.
- `pim-pan.9` and the epic `pim-pan` are reopened for this one correction. No other phase is redone.
- The work goes to a fresh Opus worker using [handoffs/P8-canonical-worker.md](handoffs/P8-canonical-worker.md), followed by an independent scoped reviewer.
- Runtime files are in `/tmp/pim-edn-controller-3137c65e/P8-canonical/`.

## 2026-11-15 — C8.6 delivered; P8 and epic re-closed

- **Delivered:** `pim doc format DEF [--out F]` across library, CLI, facade, Node and Python.
- **Implementation and review:**
  - Worker: `pim-edn-P8c-opus-worker-1`.
  - Scoped reviewer: `pim-edn-P8c-opus-reviewer-1`. It accepted with minor findings; all five were fixed, and the re-check accepted with nothing new.
- **Controller verification** on the corrected tree:
  - 628 workspace tests;
  - 33 Python tests;
  - doc-parity: 44 steps;
  - binding-parity;
  - `check-h0` all: PASS;
  - Momotron PIM-backed tests: 58 on the rebuilt wheel.
  - `fmt --all` still fails only on the existing `pim-regression` drift.
- **Docs:** updated, including `limits.md`, where C8.6 moved to "Resolved".
- **Contracts:** contracts.md records C8.6 as delivered.
- **Overview:** re-pinned after review (two excerpt ranges extended to sentence boundaries; README drift hash refreshed). Check: PASS.
- **Beads:** `pim-pan.9` and `pim-pan` re-closed. Details are in [evidence/P8.md](evidence/P8.md).

## 2026-11-16 — pim-68y: bundled EDN AppSpecs as defaults (closed)

- **Scope.** This is an operator-authorized follow-up. The original epic stays closed.
  - All five built-in apps (issue, guidance, provenance, process and `_config`) are now bundled as EDN app definitions in `apps/*.app.edn`.
  - They compile once into canonical AppSpec TOML, which is what is stored and hashed. The persistence model is unchanged.
  - The TOML files moved to `apps/compat/` as labelled compatibility and regression fixtures.
- **Hashes.** The new shipped hashes are the hashes of the compiled TOML, so they differ from the old raw-TOML hashes.
  - Old stores and instances keep their stored bytes and are never rebound.
  - The fresh-init regression oracles were re-pinned under a narrowly scoped, checked rule.
- **Review.** The reviewer approved with one major finding: a refused `init` was importing the spec. That is fixed with `precheck_bind`, and the re-check approved.
- **Qualification.** All checks pass: 639 Rust and 33 Python tests, both parity scripts, H0 `all`, oracle mapping, the overview check, and the 58 PIM-backed Momotron tests.
- **Records.** Details are in [followups/edn-defaults/evidence.md](followups/edn-defaults/evidence.md). Source and docs remain uncommitted for review.
