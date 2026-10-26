---
type: Evidence
okf_spec: OKF-PLAN
description: Assertion-based characterization of current pim lifecycle and edge behaviour on fresh SQLite/Git stores (probes target baseline, 50 cases), with setup, negative controls, cleanup and follow-ups.
---
# Baseline characterization (plan-006 Issue 1.2, discharges SC2)

Everything below labelled **measured** came from the commands in section 3, run in the worktree
on branch `plan-006-james-dixson-f3ddb6-execute`. Production source is unchanged from the
execution-start commit `e0d3abc` (section 7). Scenario IDs and requirement IDs come from
[scenario-matrix.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/design/scenario-matrix.md) and [grounding.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/design/grounding.md).
The probes assert **current** behaviour, including behaviour the investigation may judge
undesirable. Nothing was fixed.

## 1. Artifacts

| Path | Role |
| :-- | :-- |
| [probes/run.sh](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh) | Wrapper: one named target, fresh store dir, target-dir policy, exit propagation, cleanup |
| [probes/Cargo.toml](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/probes/Cargo.toml) | Package `pim-plan006-probes`, empty `[workspace]`, path deps to unchanged crates |
| [probes/Cargo.lock](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/probes/Cargo.lock) | Own lock, a strict version subset of the root lock |
| [probes/.gitignore](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/probes/.gitignore) | Ignores `target/` |
| [probes/src/lib.rs](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/probes/src/lib.rs) | Shared harness: `PIM_PROBE_TMP` scratch dirs, case runner, `CASES` count, negative-control switch |
| [probes/tests/baseline.rs](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/probes/tests/baseline.rs) | The `baseline` target: 50 cases over real APIs |
| [probes/fixtures/baseline-ops.json](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/probes/fixtures/baseline-ops.json) | Frozen canonical bytes, sha256, derived ids and journal JSON for 8 ops |

APIs exercised (all unchanged crates): `pim_core::Store` over `pim_sqlite::SqliteJournal`
(file DB) and `pim_git::GitJournal` (bare repo), including tenant handles
(`SqliteJournal::open_tenant`, `GitJournal::into_tenant`) and git `sync` through a bare remote.
`pim_core::appspec::readiness::readiness` with the shipped `apps/*.toml`. Generic verbs via the
pim-app in-process layer (`pim_app::open`, `init::run_in`, `node::run_in`,
`appcmd::run_command`, `node::select`, `node::status_ops`, `store::find_node`); this is the code
path the CLI calls. The Node facade `pim_node::Facade` / `facade::parse_mutation` was built with
`default-features = false`, so napi is off. The CLI binary was not built.

### run.sh design decisions

- **Allowed targets are derived dynamically** from the `[[test]]` `name =` entries in the sibling
  `Cargo.toml`. A declared target whose `tests/<name>.rs` is missing is rejected. Only
  `baseline` is declared now. Later issues add `tests/<name>.rs` **and** a `[[test]]` entry,
  with no change to run.sh. `autotests = false` keeps undeclared files from becoming targets.
- `PIM_PROBES_TARGET_DIR` is resolved to an absolute physical path **without creating
  anything**: the nearest existing ancestor is resolved with `pwd -P`. The path is rejected
  (exit 3) if it lies inside `git rev-parse --show-toplevel` of the script dir. It is also
  rejected if it has `.`/`..` segments below a missing directory. Only after the check does
  run.sh `mkdir -p` it.
- `--offline` is **not** passed. All dependencies were verified cached by building with
  `cargo test --locked --offline` (section 2). The plan's exact command (`--locked` only) was
  kept, so a machine with a cold registry can still fetch. `--locked` guarantees the lock is
  never rewritten.
- run.sh `unset`s `PIM_PROBE_FREEZE`, so it can never regenerate fixtures. Cargo's exit code
  is preserved (`probe-exit: N`, then `exit N`).
- Negative control: `PIM_PROBE_NEGATIVE_CONTROL=1` makes case `NC-001` panic. It is off by
  default. NC-001 is counted in the passing `CASES` total when off, so 49 of the 50 cases are
  scenario cases.
- **Bare `cargo test` leaks a temp dir (Issue 5.1 review R5.1-C10; documented, not changed).**
  Without run.sh, `PIM_PROBE_TMP` is unset and `probe_tmp()` (`probes/src/lib.rs`) falls back
  to a `tempfile` dir `$TMPDIR/pim-probe-XXXXXX` that it deliberately `mem::forget`s, so the
  dir (and every store below it) **outlives the process and is never removed**. Cleanup at
  exit was not added because a `static` is never dropped and the `lifecycle_models` binary
  could in principle run several `#[test]` functions sharing the root. Always use run.sh (its
  EXIT trap removes the store dir); after a bare `cargo test`, remove
  `$TMPDIR/pim-probe-*` by hand. The reviewer observed two such empty residue dirs from
  pre-review non-wrapper runs; they live outside the checkout and were left in place.

## 2. Setup steps (separate from runs; recorded)

**Lock generation (measured, 2026-10-25).** Seeded from the root lock, then only the workspace
member was resolved, offline:

```sh
P=docs/plans/plan-006-james-dixson-f3ddb6/probes
cp -f Cargo.lock $P/Cargo.lock
cargo update --offline -w --manifest-path $P/Cargo.toml
# output: "Adding pim-plan006-probes v0.0.0", "Removing ..." (napi-sys, pyo3*, schemars*, ...)
```

The resulting `(name, version)` set is a strict subset of the root lock plus
`pim-plan006-probes 0.0.0`: 236 vs 271 packages, 0 version differences. This was checked with
a `tomllib` comparison. Probe lock sha256:
`df9e137970be412bc411a198ac7ac182020d9b610597bedf42bc0a43ff01ea84`. It was unchanged across
all later runs (`--locked`).

**Offline-cache check (measured):**
`CARGO_TARGET_DIR=/tmp/p6-probes-target cargo test --locked --offline --manifest-path $P/Cargo.toml --test baseline --no-run`
returned `Finished` and needed no network.

**Fixture freeze (measured, one-time; not part of run.sh):**

```sh
T=$(mktemp -d /tmp/pim-probe-freeze.XXXXXX)
PIM_PROBE_FREEZE=1 PIM_PROBE_TMP=$T CARGO_TARGET_DIR=/tmp/p6-probes-target \
  cargo test --locked --offline --manifest-path $P/Cargo.toml --test baseline -- --nocapture
rm -rf "$T"
# CASE S-EI-001+FRZ-001 ok | FROZE .../probes/fixtures/baseline-ops.json (8 ops)
```

The freeze writes `fixtures/baseline-ops.json` from the SQLite run. It first asserts that the
SQLite and Git runs produce identical records. Fixture sha256:
`23a645a2ef0df1b9ef222d2b89b2ff69d570a8abcc418666d75a23e0df74faf0`. Inputs: ns `probe`, replica
`probe-r1`, actor `probe-actor`, no AppSpec. The op sequence is create A, create B,
set A.title, edge_add A→B `blocks` `{note:n}`, close A (reason `done`), reopen A,
edge_remove, tombstone B. Each record holds:

- `canonical`: `Iota::canonical_bytes` of the stored iota (at excluded, ids as stored);
- `canonical_sha256`;
- `derived_id`: node id for create, edge id for edge_add, recomputed from the stored iota and
  asserted equal (S-EI-001);
- `iota_json_at0`: the journal JSON with `at` zeroed, because `at` is wall-clock and
  display-only.

Every normal run then compares byte-for-byte against this file. Re-freezing is a deliberate,
recorded setup step only.

## 3. Runs (measured)

| Run | Command (from worktree root) | Result |
| :-- | :-- | :-- |
| SC2, fresh-temp (hermetic) | `test -s docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh && bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh baseline` | exit 0, wall 12 s (cold build of 201 crates: `Finished ... in 11.73s`), `target-mode: fresh-temp /private/var/folders/.../pim-probes-target.2g2K0j`, `CASES baseline=50`, `CASES-SUMMARY target=baseline run=50 passed=50 failed=0`, `test result: ok. 1 passed; 0 failed`, `probe-exit: 0` |
| Shared override | `PIM_PROBES_TARGET_DIR=/tmp/p6-probes-target bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh baseline` | exit 0, wall 1 s, `target-mode: override /private/tmp/p6-probes-target`, `CASES baseline=50`, `passed=50 failed=0`, `probe-exit: 0` |
| Other cwd | `cd /tmp && bash <worktree>/docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh baseline` | `CASES baseline=50`, `probe-exit: 0` |
| Lint | `cargo clippy --locked --offline --tests` and `cargo fmt --check` in probes/ | 0 warnings, fmt clean; `shellcheck run.sh` clean |
| **Issue 5.1 review re-run** (after R5.1-C7 `lc040` change), fresh-temp | `bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh baseline` | exit 0, `target-mode: fresh-temp …/pim-probes-target.eDSF5e`, `CASES baseline=50`, `run=50 passed=50 failed=0`, `probe-exit: 0`; no `pim-probes-target.*` / `pim-probe-store.*` left in `$TMPDIR` |
| Issue 5.1 negative control | `PIM_PROBE_NEGATIVE_CONTROL=1 PIM_PROBES_TARGET_DIR=/tmp/p6-probes-target bash …/run.sh baseline` | `CASE NC-001 FAIL`, `CASES baseline=49`, `failed=1`, `probe-exit: 101` |
| Issue 5.1 lint | `cargo clippy --locked --offline --tests`; `rustfmt --edition 2024 --check tests/*.rs src/lib.rs` | 0 warnings; fmt clean |

Environment: rustc/cargo 1.99.1 (stable per `rust-toolchain.toml`), macOS, 10 CPUs,
`RUSTC_WRAPPER` unset. Last run 2026-10-25T22:02Z. The `/tmp/p6-probes-target` override dir
lies outside the checkout. Later issues reuse it.

**Isolated-store cleanup proof (measured).** After each run the printed `store-tmp:` directory
no longer exists (`store-tmp absent after run`). In fresh-temp mode the target dir is also gone
(`target-mode absent after run`). In override mode the target dir is intentionally retained.
The store dir was also removed after the failing negative-control run (section 5). Every probe
store is created below `PIM_PROBE_TMP`. No operator store was opened.

## 4. Scenario results

Layer `real` throughout. "Matches" compares the measurement with the planning findings
([exp-001](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/findings/exp-001-lifecycle.md), [exp-002](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/findings/exp-002-compatibility.md))
and the grounding anchors. `[sqlite]`/`[git]` cases ran the same function on both backends.

| Case | Measured result (asserted) | vs planning |
| :-- | :-- | :-- |
| S-LC-001 [sqlite, git] | Deferred A: B blocked by {A}; A neither ready nor blocked. After Close(A), B ready | Matches EXP-001 probe, A8/A9 |
| S-LC-002 | in_progress and status=`blocked` blockers: dependents blocked; blockers neither ready nor blocked | Matches A8 |
| S-LC-003 [sqlite, git] | Tombstoning an **unfinished** blocker (open or deferred) satisfies it: dependents ready. Tombstoned nodes are absent from the report; core status stays `open` | Matches EXP-001, A9 (LC-25 consequence confirmed) |
| S-LC-004 | Local edge to a never-created target → `not_found`. The same edge injected by replay materializes; waiter **blocked** with blocker = missing id | Matches A9/A14/A15. The "pre-create replay" sub-variant was not run; see section 6 |
| S-LC-007 (X0) | Epic P `blocks` A; child C `parent-child`→P. C blocked via role Parent (node P). Closing A readies P and C | Matches A10 |
| S-LC-008 (X0/X2) | Open evidence `supports` claim: claim blocked (role Blocker). `cites` inert; evidence and source never ready. Tombstoned evidence and closed evidence both release the claim | Matches EXP-001 provenance row |
| S-LC-010 | Closed blocker satisfied; closed and then tombstoned still satisfied | Matches A9 |
| S-LC-011 | `find_node` with a full id resolves a tombstoned node (`tombstoned: true` in `node_json`). A 12-hex prefix of it → `not_found`; the live prefix resolves; full id in another ns → `not_found` | Matches A21 |
| S-LC-012 | Guidance via app verbs: `recall` = {r2} only. `node list` = {r1 superseded, r2, r3 retired}; tombstoned r4 omitted. `--status retired` = {r3}; `--open` = 3 (core status); `--closed` = 0 | Matches A6 and EXP-001 guidance row |
| S-LC-013 | `supersedes` chain new→old (superseded)→oldest (retired and tombstoned) is followable over live edges. Active view = {new}. After `edge rm` of new→old, the chain is broken in traversal; the journal keeps edge_add and edge_remove | Matches A12/A16/A22 |
| S-LC-014 [sqlite, git] | Removed edge absent from `edges_out`, `edges_in` and `find_edge`; dependent ready; journal holds edge_add and edge_remove | Matches EXP-001, A16 |
| S-LC-017 | Tombstoned T keeps `edges_out` (1) and `edges_in` (1); X keeps its incoming edge from T; Y blocked by T is ready | Matches A12 |
| S-LC-018 | Closed B with an open `blocks` dependency: status `closed`, blocked=true, ready=false; blockers listed | Matches A8 / LC-06 |
| S-LC-019 | App `node update --set status=closed`: JSON `status: open`, `effective_status: closed`. `list --closed` = 0, `--status closed` = 1. Core: Set status=closed dispatches 0 `on_close`; Close dispatches 1 | Matches EXP-001 probe and A1/A6/A28 |
| S-LC-020 | Close, then Set status=open (spec accepts closed→open): core `closed`, `props.status=open`, effective `closed` | Matches A1 (precedence) |
| S-LC-021 | `status_ops`: open→in_progress = [set]; →closed = [close]; closed→in_progress = [set, reopen]. App: deferred → close keeps `props.status=deferred`; `reopen` yields `open` (the initial status), not `deferred` | Matches A4/A5 |
| S-LC-022 | Bound guidance rule: generic close → `appspec_violation` containing `unknown_status`. `--raw` close (`cx.raw=true`) ok: status `closed`, `props.status=active`, effective `closed`. Bound reopen rejected; `recall` omits it | Matches A2, G1 |
| S-LC-023 | `accepted` and `retracted` claims both satisfy `derived-from` (dependency) and `supports` (blocker): all 4 dependents ready | Matches A9 + ADR 0012 provenance readiness |
| S-LC-024 | Node facade `query({status:"closed"})` = 0, `{status:"open"}` = 1 (core). Shared `node::select --status closed` = 1 (effective); `--closed` = 0 | Matches A27. **First runtime measurement**: EXP-001 noted the native behaviour "was not exercised" |
| S-LC-025 | Issue task `blocks` → `accepted` provenance claim in ns `prov`: under the issue spec T is blocked by K (`accepted` is not in issue `done_statuses`). The same projection under the provenance spec for ns `work`: `blocks` has no role, so T is neither blocked nor ready | Confirms the EXP-001 inference (source-spec interpretation, A11); first runtime probe of mixed-app readiness |
| S-LC-026 [sqlite, git] | Tenant(work) handle: claim K absent, T keeps its edge to K, T blocked with blocker K (missing = unsatisfied). The projection holds 1 node. Node ids are identical across backends | Settles the EXP-002 open point "already-recorded cross-namespace edges viewed through a restricted projection" |
| S-LC-027 | Tenant(prov): T invisible; K has 0 incoming edges (unrestricted view: 1); full-id lookup of T → `not_found`. Tenant `replay(work)` and `append(prov)` through the work tenant → `invalid_args` | Matches A26. Covered for R1 only; see section 6 |
| S-LC-028 | Unbound ns: `ready` → `invalid_args` (no such verb); any kind is accepted; list shows all; no `status` prop injected | Matches ADR 0012 unbound mode, G6 |
| S-LC-029 | Git, two clones and a bare remote: local Close on b dispatches 1. a receives it via `sync` + `rebuild`: 0 dispatched, node closed, projections equal | Matches A28 / ADR 0009 |
| S-LC-030 [sqlite, git] | `rebuild()` equals live, and a fresh-handle rebuild equals live. The data includes closed, tombstoned and removed-edge nodes and 2 refs (path ref under tmp, `https://invalid.example`). A fresh store with an `on_close` trigger dispatches 0. The path ref target was never created | Matches LC-19. "No ref retrieval" is shown only for the filesystem path; network non-access is **inferred** from source (ADR 0013) |
| S-LC-035 | Equal-lamport Close@a vs Reopen@b → open; Reopen@a vs Close@b → closed. Replica `b` wins by tiebreak; replicas converge | Matches A20/merge LWW |
| S-LC-039 | Tombstoned node: all 12 ops rejected with `conflict` (set, close, reopen, tombstone, label_add, label_remove, comment, gate_resolve, edge_remove, ref_remove, edge_add, ref_add), plus an incoming edge_add; journal length unchanged | Matches A29. Broader than the existing 5-op unit test |
| S-LC-040 | Journal replay for tombstoned T = [create, edge_add, ref_add, edge_remove, tombstone]; replay succeeds although the ref's path does not exist (asserted). *Issue 5.1 R5.1-C7:* the earlier summary "ref never resolved" was not asserted and was withdrawn; whether a dereference is ever *attempted* is not observable by this case | Matches LC-35 (inertness of refs rests on source/ADR 0013, not on this case) |
| S-LC-041 | `Op` serde rejects `untombstone`, `restore`, `undelete`, `edge_update`, `exclude`. Reopen on a tombstoned node → `conflict` | Matches A13 |
| S-LC-042 | `waits-for` W blocked by children {C1, C2} (role Children). Tombstoning the unfinished C1 leaves only C2 blocking; closing C2 readies W | Matches A9/A10 (LC-25) |
| S-LC-043 | Open gate blocks T; the gate is never ready. `GateResolve` → T ready, gate stays core `open` and is still not a candidate. Close(gate) also satisfies | Matches A9, G2 |
| S-LC-044 | Concurrent Tombstone@a and Set title@b: after sync both replicas show the node tombstoned **and** carrying b's title; a further local Set → `conflict` | Matches A15 / CM-14 |
| S-LC-045 | Two merged 2-node `parent-child` cycles, each with its parent epic blocked by open task Z. `cycles` lists **1 node per cycle** (2 of 4 members). Where the blocked parent's id sorts first, its child is **ready** (not blocked). Where the child's id sorts first, the child is blocked via Parent. Replicas converge; a new local edge closing the cycle → `conflict` | **Contradicts** the readiness module doc (`readiness.rs:38-42`: "every node on such a cycle is reported"). New: readiness under a merged parent cycle depends on id order. See follow-up F2 |
| S-EI-001 + FRZ-001 | 8 ops match the fixture byte-for-byte on SQLite **and** Git (identical bytes and ids across backends). Node and edge ids recomputed from stored iotas equal the stored ids | Matches A19, ADR 0002 cross-backend equality |
| S-EI-002 | `apply` with a supplied bogus id and a wrong `from`: stored id = the id derived from the journal iota; `from` = target; the wrong `from` node is untouched | Matches A18 |
| S-EI-003 | A newer same-ID EdgeAdd replayed after removal restores the edge (same id); props replaced wholesale (`{w:1,note:x}` → `{w:2}`) | Matches A16 / EI-03 |
| S-EI-004 | **CONFIRMED stale incoming entry.** Provenance E `supports` K1 is replaced by a replayed same-ID EdgeAdd E→K2. `edges_in(K1)` still yields 1 edge whose `to` is K2. Readiness (Blocker role reads `edges_in`) **still blocks K1**. Folding the same iota set in order orig→repl gives stale=1; repl→orig gives 0, so the projections are **not equal** (fold-order dependent) | Confirms the EXP-002 / A17 inference (EI-05). New: the readiness consequence and the order dependence. See follow-up F1 |
| S-EI-005 | Two `supports` E→K edges (0.9, 0.4) get distinct ids; 2 incoming. Removing the first leaves the 0.4 edge; K still blocked | Matches EI-09 (current) |
| S-EI-007 | Concurrent same-ID EdgeAdds `{p:2,q:1}`@ra and `{p:1,q:2}`@rb at equal lamport → `{p:1,q:2}`: ra's p edit is lost (whole-map LWW). Concurrent node Sets p@ra and q@rb → both kept | Matches A16/A20, ADR 0004 `0004:72-73` |
| S-EI-010 | Concurrent "replacement" (remove e plus a fresh add T→A2) on a and b: merged result has 2 parallel T→A2 edges with distinct fresh ids; e gone; replicas converge | Matches strategy A expectation (EI-09/EI-15 input) |
| S-EI-013 | Tombstone(X)@a concurrent with edge M→X@b: the merged edge into tombstoned X materializes (`edges_in(X)` = 1) and M is ready. A new local edge into X → `conflict` | Matches A14/A15, EI-07 |
| S-EI-015 | Cross-ns edge T(work)→K(prov): same id and payload in the unrestricted and work-tenant views; the id is recomputable inside the tenant; the prov tenant sees no incoming edge | Matches EI-14 (current) |
| S-EI-017 | Merged `blocks` cycle A↔B: both blocked, each by the other (permanent mutual block). `report.cycles` is **EMPTY** | **Contradicts** ADR 0004 `0004:66-68` ("Readiness now reports merged blocking cycles in `ReadinessReport::cycles`") and the matrix wording. Only Parent-role cycles are tracked. See follow-up F3 |
| S-EI-018 | `parse_mutation` fills `id = ZERO` and `from = target`. Facade apply with a supplied id stores a fresh derived id | Matches A27 / EI-06 |
| S-EI-019 | edge_add into tombstoned B → `conflict`; the pre-existing C→B edge is kept in `edges_out` and `edges_in` | Matches A14 / LC-08 |
| NC-001 | Negative control off by default → ok | — |

Count: 50 cases. 49 are scenario cases covering 45 distinct scenario IDs (33 S-LC and 12 S-EI;
4 IDs ran on both backends). NC-001 is the negative control.

## 5. Negative controls (measured)

| Control | Command | Result |
| :-- | :-- | :-- |
| Unknown target | `run.sh nosuch` | `error: unknown target 'nosuch'`, usage, exit 2 |
| No argument | `run.sh` | `error: expected exactly one target argument, got 0`, exit 2 |
| Extra argument | `run.sh baseline extra` | `... got 2`, exit 2 |
| In-checkout target dir (absolute) | `PIM_PROBES_TARGET_DIR=$PWD/target-probe-nc run.sh baseline` | `error: ... is inside the git checkout ...`, exit 3, directory **not created** |
| In-checkout target dir (relative, from probes/) | `PIM_PROBES_TARGET_DIR=./target bash run.sh baseline` | rejected, exit 3, not created |
| `..` below a missing dir | `PIM_PROBES_TARGET_DIR=/tmp/p6-nonexist/../$PWD/x` | rejected, exit 3 |
| Failing test propagates | `PIM_PROBE_NEGATIVE_CONTROL=1 PIM_PROBES_TARGET_DIR=/tmp/p6-probes-target run.sh baseline` | `CASE NC-001 FAIL ...`, `CASES baseline=49`, `failed=1`, `test result: FAILED`, `probe-exit: 101`, exit 101; store dir removed |

An earlier run.sh revision created the rejected directory with `mkdir -p` before checking. It
was fixed before the final runs (the path is now resolved without creating it), and all
controls were re-run.

## 6. Coverage gaps within the baseline target

Every scenario the matrix tags `baseline` has a case. These parts were not measured here:

- **X1/X5 (excluded node/edge)** in S-LC-007/008/010/011/012/013/029/039/040/045: there is no
  shipped primitive. These parts belong to `lifecycle_models` (model layer).
- **S-LC-004 "pre-create replay" variant** (edge folded before the target's create): not run.
  Only a never-created target and a foreign-tenant target (S-LC-026) were measured. Reason:
  readiness behaviour is identical for any absent target (A9). The pre-create ordering is
  covered in the compatibility target (S-CM-006 / permutations).
- **S-LC-027 roles R5/R6 across tenants**: measured with a `blocks` (R1) cross-ns edge only.
  Tenant visibility is enforced at the journal handle (A26), independent of edge type. This is
  **inferred**, not measured, for `supersedes`/`cites`.
- **S-LC-030 / LC-19 "no ref retrieval"**: measured for a filesystem path (never created). No
  network monitor was used, so non-access for URLs is **inferred** from source and ADR 0013.
- **S-LC-024** covers the legacy `Facade::query`, not the `Pim` verbs mirror or Python. The
  binding-parity recipe is Issue 5.2 / S-CM-012.

## 7. Root lock and production diff (measured)

```text
root Cargo.lock sha256 before: 1dafbd410543093dddcd47596849c9701724cb22429da06501c1febd7e9e8145
root Cargo.lock sha256 after:  1dafbd410543093dddcd47596849c9701724cb22429da06501c1febd7e9e8145
$ git diff --stat e0d3abc -- crates apps Cargo.toml Cargo.lock rust-toolchain.toml scripts examples skills
(no output)
```

`cargo fmt --manifest-path probes/Cargo.toml` formats only the probes package, because it is
its own workspace. The empty production diff above was re-checked after formatting.

## 8. Follow-up (not fixed)

These are defects or discrepancies found while characterizing. Each has a runnable reproducer
in `probes/tests/baseline.rs`. No production code was changed.

Follow-up beads (local tracker, cross-referenced per Issue 5.1 review R5.1-C8): F1 `pim-jl8`,
F2 `pim-fqy`, F3 `pim-pw6`.

- **F1: stale incoming index after same-ID endpoint replacement (S-EI-004, `ei004`; bead
  `pim-jl8`).**
  `Projection::insert_edge` (`crates/pim-core/src/merge.rs:198-208`) overwrites
  `edges_out[i]` and adds `(from, id)` to `edges_in[new_to]`, but it never removes the entry
  from `edges_in[old_to]`. `edges_in(old_to)` resolves that entry through `find_edge` and
  returns the replaced edge, whose `to` is the new destination. Measured consequences:
  - Readiness Blocker-role checks still block the old destination.
  - The projection differs with fold order (orig→repl keeps the stale entry; repl→orig does
    not). This breaks the "fold is order-independent" property (`docs/architecture.md:51-60`;
    LC-18/EI-11).
  - Reachability: public `apply` never emits a same-ID add (A18). Only replay of such an iota
    reaches it: a foreign or crafted journal, or a future identity-preserving update with
    mutable endpoints (strategy B/EI-17). Impact on journals written by shipped pim is
    **inferred** to be nil.
  - Input for Issue 3.x (edge_models, EI-11/EI-17).
- **F2: merged parent-cycle readiness depends on id order (S-LC-045, `lc045`; bead
  `pim-fqy`).**
  `cycles` records only the re-entered node, not every member. This contradicts
  `readiness.rs:38-42`. Also, a child whose blocked parent sorts first by id is reported
  **ready** because of memoization during the cycle walk. Only reachable after a merge (local
  writes reject the cycle).
- **F3: merged dependency-role cycles are not reported (S-EI-017, `ei017`; bead `pim-pw6`).**
  `ReadinessReport::cycles` stays empty for a merged `blocks` A↔B cycle. The two nodes just
  block each other. ADR 0004 `0004:66-68` says readiness reports merged blocking cycles in
  `cycles`. Either the ADR text or the implementation is wrong. Deciding which is outside this
  plan's authority.

## 9. Reproduce

```sh
# from the worktree root
bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh baseline            # hermetic
PIM_PROBES_TARGET_DIR=/tmp/p6-probes-target \
  bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh baseline          # warm shared target
PIM_PROBE_NEGATIVE_CONTROL=1 bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh baseline  # must exit nonzero
```
