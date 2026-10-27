---
type: Evidence
okf_spec: OKF-PLAN
description: 'Issue 1.2 isolation record for the plan-008 probe crate: build/scratch locations, checkout and root-manifest invariance, no real stores, dependency record, cold-host notes, interface mismatches and confounders.'
---

> `<scratch-root>` = the host's system temporary directory, outside the git checkout (portable placeholder for the literal path used on the execution host).
# Probe isolation record (Issue 1.2)

Measured in worktree `/Users/james/workspace/dixson3/pim/.worktrees/plan-008-james-dixson-c340b7`,
branch `plan-008-james-dixson-c340b7-execute`, at HEAD `10e1461` (before the Issue 1.2 commit).

## Pinned production source

| Check | Result |
| :-- | :-- |
| `git diff --stat a2c2679 HEAD -- crates apps Cargo.toml Cargo.lock` | empty, exit 0 (production paths equal the pim baseline) |
| `git rev-parse HEAD:crates` (= `source_revision` in `evidence/baseline.json`) | `2793bf2eba1fac1cf0e2883143da3d2e1c47452f` |
| `git rev-parse HEAD:apps` | `05c30ce52503878bfc0c269a30d33b7f33315758` |
| AppSpecs used | `capture/fixtures/appspecs/*.toml` (byte-equal to `apps/*.toml`, `cmp` verified) and `capture/fixtures/appspecs-variants/issue-v{2,3}x.toml` |

## Build output and scratch stores

- `CARGO_TARGET_DIR`: a fresh `mktemp -d "$TMPDIR/pim-p8-target.XXXXXX"` (default; removed by
  the EXIT trap) or `PIM_PROBES_TARGET_DIR` (used here: `<scratch-root>/pim-p8-target`, outside the
  checkout). An override inside the checkout is rejected before anything is created:
  `PIM_PROBES_TARGET_DIR=$PWD/tmp-target bash probes/run.sh --only baseline` -> exit 3, no
  `tmp-target` directory created.
- Scratch: a fresh `mktemp -d "$TMPDIR/pim-p8-store.XXXXXX"` (here under
  `/private/var/folders/xc/.../T/`) exported as `PIM_PROBE_TMP`; run.sh refuses a scratch dir
  inside the checkout. Every store is `$PIM_PROBE_TMP/NNN-<label>/pim.db` (SQLite) or
  `.../pim.git` (bare Git); the two-replica sync remote is `$PIM_PROBE_TMP/NNN-s56_remote/remote.git`;
  `pim init` writes its `.pim/pim.toml` into the scratch store dir; run logs live in
  `$PIM_PROBE_TMP/_logs`. After the fresh-temp run no `pim-p8-target.*` / `pim-p8-store.*`
  directory remained in `$TMPDIR` (EXIT trap verified).
- Every store is opened through an explicit `sqlite:<scratch>/pim.db` or `git:<scratch>/pim.git`
  locator with explicit namespace, replica and actor, or directly via `SqliteJournal::open` /
  `GitJournal::{init_bare,open}` on scratch paths. pim-app local-config discovery starts at the
  scratch dir (ancestors are `$TMPDIR` only).

## Proof that nothing was written into the checkout

- run.sh snapshots `git status --porcelain=v1 --untracked-files=all` of the checkout before the
  build and after all suite and negative-control runs, and fails on any difference. Every run
  reported in this issue printed `checkout git status unchanged by the run`.
- Before the commit the only status entries were the authored bundle files
  (`?? .../probes/{Cargo.toml,Cargo.lock,collect.py,run.sh,suites.json,README.md,src/lib.rs,tests/baseline.rs}`,
  `?? .../evidence/{baseline.json,isolation.md}`); after the commit `git status --short` is empty.
- `find . \( -name .pim -o -name '*.db' -o -name pim.git -o -name '*.db-wal' \)` in the
  worktree finds only `docs/plans/plan-006-james-dixson-f3ddb6/probes/fixtures/legacy/legacy.db`,
  a tracked plan-006 fixture that plan-008 never opens.

## Root manifests, real stores, home config

- Root `Cargo.toml` / `Cargo.lock` untouched: `shasum -a 256 -c` of the root `Cargo.lock`
  taken before the probe build -> OK; `git diff -- Cargo.toml Cargo.lock` empty. No `cargo`
  command ran in the root workspace.
- No real beads or pim store: no `bd`, `pim`, `gh` or `herdr` command was run by the probes or
  the runner; `.beads/` was not read.
- git child processes (pim-git sync shells out to `git fetch/push` on local bare-repo paths)
  run with `GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL=/dev/null`, `GIT_TERMINAL_PROMPT=0` and
  `GIT_DIR`/`GIT_WORK_TREE`/`GIT_INDEX_FILE` unset; remotes are scratch paths only (no network).

## Dependency record

- `probes/Cargo.lock` was seeded by copying the root `Cargo.lock` and letting cargo prune it
  with `cargo build --offline --tests` (CARGO_TARGET_DIR=<scratch-root>/pim-p8-target). Result: 234
  packages; versus the root lock only removals (pim-cli, pim-node, pim-py, napi*, pyo3*,
  futures*, ...) plus the `pim-plan008-probes` package; no version of any shared package
  changed.
- `cargo fetch --locked --offline` succeeds on this host: **no dependency was downloaded**.
  run.sh prints a NOTICE and falls back to `cargo fetch --locked` if the cache lacks a crate.
- Ad hoc schema check (not part of run.sh):
  `env -u VIRTUAL_ENV uv run --no-project --offline --with jsonschema python ...` validated
  `evidence/baseline.json` and each of its 250 results against `capture/evidence-schema.json`
  (Draft 2020-12) from the local uv cache; nothing downloaded.

## Cold-host notes

Requires a Rust toolchain supporting edition 2024 (measured: cargo 1.99.1), git >= 2.32
(`GIT_CONFIG_GLOBAL`; measured 2.54.0), uv (measured 0.13.3) and Python >= 3.11. A fresh-temp
run (full build of pim-core/sqlite/git/app and the probes, 17 negative controls) took ~30 s
wall on this host with a warm cargo registry; a host without the registry cache downloads the
locked crates once (NOTICE printed).

## Runs (Issue 1.2)

| Command | Exit | Key output |
| :-- | --: | :-- |
| `PIM_PROBES_TARGET_DIR=<scratch-root>/pim-p8-target bash probes/run.sh --capture baseline` (x2) | 0 | 250 results; both captures byte-identical (identical evidence_hash sets) |
| `PIM_PROBES_TARGET_DIR=<scratch-root>/pim-p8-target bash probes/run.sh --only baseline` | 0 | `evidence up to date (250 hashes match)`; 10/10 measurements; 17/17 controls |
| same, after setting one committed `evidence_hash` to zeros (file restored afterwards, `cmp` OK) | 1 | `STALE: committed R-B-S02-a: evidence_hash does not match its content`; hash set differs |
| same, after editing one committed `observed` value but not its hash (restored) | 1 | `STALE: committed R-B-S02-c: evidence_hash does not match its content` |
| `bash probes/run.sh` (no args, fresh-temp target) | 1 | baseline passes; `FAIL: mandatory suites still pending: views_only (2.1), participation (2.2), classes (2.3), merge_history (3.1)` (expected until those issues) |
| `bash probes/run.sh --only views_only` | 2 | `suite 'views_only' is pending` |
| collector fed a synthetic empty log / a log missing `R-B-S56-b` / a log with one `fail` | 1 / 1 / 1 | `accidentally empty suite`; `mandatory measurement M-B-SYNC-ZERO-EFFECTS missing` + coverage cell `baseline:S-56.b`; `unexpected fail verdicts` |

## Interface mismatches (shipped interfaces versus what the oracle asks to observe)

1. Readiness satisfaction (`Eval::satisfied`) is private; satisfaction is inferred from blocker
   presence (R-B-S04-c). `readiness_with` is public and used via the `ready`/`pending` builtins.
2. `Blocker` carries node, edge type, role and `via`, but no edge id and no reason text; edge
   labels are mapped from the unique fixture edge (from, to, type) (R-B-S04-b, R-B-S44-b).
3. Iotas carry no batch/operation identity (R-B-S10-b); `ApplyReport` only counts iotas.
4. issue@v1 declares no `[commands.list]` view; `ListFilter`/`ListArgs` have no negation;
   `--open` filters the core register while `--status` filters the effective status
   (R-B-S01-a, R-B-S04-a, R-B-S42-*).
5. `Store::set_appspec` is not journaled (verified in a scratch store); the pim-app `app bind`
   IS journaled in `_config` (binding create + old binding `Set active=false` + `Close
   'rebound'`, all attributed) (R-B-S32-a).
6. **`app bind` dispatches a Close event.** Retiring the old binding issues `Op::Close` on the
   `_config` binding node, and `on_close` triggers are not namespace-filtered, so a rebind
   delivers one Close event (`{"kind":"close","ns":"_config"}`) to host effect sinks
   (R-B-S32-e, recorded `unsupported`, measured effects = 1).
7. `EdgeRemove` has no reason field (R-B-S37-c); actor is retrievable only from the journal.
8. No history query API: as-of answers use `Journal::replay` prefixes (lamport cutoff) folded
   with `Materializer::fold`; every such result is labelled as a probe technique (S-08.c,
   S-25.b, S-28.b, S-35.*, S-36.a/c, S-37.a).
9. Only `Close` and `GateResolved` events exist; other transitions appear only as journal
   `Set` iotas (R-B-S21-a, R-B-S22-a, R-B-S23-a).
10. `NodeReadiness` has no eligibility-reason field (R-B-S44-c); the shipped issue frontier
    contains the container e1 (R-B-S44-e); an undeclared kind is silently ready (R-B-S16-c);
    an unbound namespace refuses `ready` with `invalid_args` (R-B-S17-c).
11. After rebinding to issue@v3x, t2 keeps the now-undeclared status `deferred` with no
    diagnostic and is silently unsatisfied (R-B-S33-a/b).

## Confounders

- The `support`/`refute` verbs substitute templates, so `confidence` is stored as a string
  (`"0.8"`); FX-PROV-A edges are therefore written with `edge add --prop confidence=0.8`
  (JSON number). Likewise `update --set-str yf_attempts=1` stores `"1"` (R-B-S46-b).
- `pending --explain` lists accepted c1 under `blocked` (blocked is status-independent); S-03.a
  measures pending as membership of the ready list.
- Concurrent claims (S-25) resolve by per-prop LWW on `(lamport, replica)`; with equal lamports
  the replica id decides (`b` > `a`, bob wins). Deterministic, but tied to replica naming.
- The readiness builtin evaluates timer gates against wall-clock `now`; no timer gates are used.
- `_config` binding precedence uses replica-local wall-clock `created_at`; `bind` retires
  earlier bindings so a single active binding exists in every probe.
- Label collisions: FX-ISSUE-A edge labels c1, c2, r1 equal FX-PROV-A / FX-GUIDE-A node labels,
  so in stores holding both, issue edges are labelled `w/c1`, `w/c2`, `w/r1`, ... .
- Known defects F1-F3 are reproduced as controls (R-B-S91-a, S92-a, S93-a); F4-F9 are
  storage/sync defects cited from plan-006 compatibility evidence and recorded `not-run`. No
  plan-008 measurement constructs same-ID retargeting edges, merged blocking/parent cycles
  outside S-92/S-93, foreign-version databases or undecodable sync chunks.
- Under `PIM_PROBE_NEGATIVE_CONTROL` only the targeted scenario's case runs (speed); the
  collector still requires the flipped assertion to be the only `fail`.

## Final-HEAD re-verification (Issue 3.3; independent review RV-9)

The sections above are the Issue 1.2 snapshot (HEAD `10e1461`; its pending-suite exit 1 was
expected then). Re-verified at `f89c7f9` (the RV-1..RV-9 resolution commit) in the same
worktree:

| Check | Result |
| :-- | :-- |
| `env -u VIRTUAL_ENV PIM_PROBES_TARGET_DIR=<scratch-root>/pim-p8-target bash probes/run.sh` (no args) | exit 0; 5 active suites, 1,994 results (250/388/449/372/535), 0 fail; mandatory measurements 10/10, 8/8, 8/8, 7/7, 9/9; negative controls 17/17, 20/20, 21/21, 16/16, 7/7; every evidence file "up to date (hashes match)"; "checkout git status unchanged by the run" |
| `git diff --stat a2c2679 HEAD -- crates apps Cargo.toml Cargo.lock` | empty, exit 0 (production paths and the root manifest/lock equal the pim baseline) |
| `git diff --stat 1caa5e6 HEAD -- crates apps Cargo.toml Cargo.lock docs/plans/plan-006-james-dixson-f3ddb6 docs/plans/plan-007-james-dixson-fe4b4c` | empty, exit 0 (plan-006/007 untouched) |
| `git rev-parse HEAD:crates` / `HEAD:apps` | `2793bf2e…` / `05c30ce5…` (unchanged; `source_revision` of every evidence file) |
| `git diff --name-only main...HEAD \| grep -v '^docs/plans/plan-008-james-dixson-c340b7/'` | no output (grep exit 1): 64 paths, all in the bundle |
| `find . \( -name .pim -o -name '*.db' -o -name pim.git -o -name '*.db-wal' \)` | only the tracked plan-006 fixture `legacy.db`, never opened |
| `git status --short` before and after | empty |

No `bd`, `gh`, `herdr`, `pim` or `git push` command was run; no real store was opened.
