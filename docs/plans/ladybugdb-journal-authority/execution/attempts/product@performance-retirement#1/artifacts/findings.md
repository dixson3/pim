# performance-retirement attempt #1 — blocked

## Blocking finding
The frozen 10k/20k fixture (plan sha256 901dc6b5…, verified identical) cannot be command-built at the
frozen default 64 MiB native buffer pool. Every run failed in `add_edges` with
"Buffer manager exception: Unable to allocate memory! The buffer pool is full":

| run | checkpoint threshold | commands applied / 370 |
|---|---|---|
| journal authority (product default) | 8 MiB (budget value) | 119 (CommittedPending, post-commit checkpoint failed) |
| journal authority, diagnostic | 16 MiB | 163 |
| journal authority, diagnostic | disabled | 157 (in-transaction failure; final checkpoint IO error) |
| legacy native (pim-repair-repro) | 8 MiB | 119 |

The predecessor recorded the same failure (x11: 64 MiB, add_edges, index 164) and flagged an
edges-phase checkpoint at <= 8 MiB WAL as the main open risk of design D4. That risk is now
measured: it fails. The cause is the native engine's memory use for this table layout at 10k
nodes. It is not specific to journal authority. The only remedies are a larger pool (raises a
frozen budget value) or a native schema/layout redesign (outside this node). Under the contract
this is a demonstrated inability to meet the budget, which needs an operator decision.

## Consequences
- No `.authority-evidence/metrics.json` was written. No metric is reported as measured.
- history_build, write_command, wal/disk/checkpoint, three-owner RSS and owner metrics cannot be
  produced on the frozen fixture.
- The `journal_authority_parity` test target was not created (cargo: "no test target named").
  A digest-only stub would not be genuine parity coverage.
- scripts/check-journal-authority.py was not extended with the negative-controls, measure and
  fault-ledger verbs or the --budget/--evidence-dir flags.
- Docs/overview, platform and package re-runs were not done.

## Product changes made (uncommitted, kept)
- pim-core: `RejectReason::CommandTooLarge`, `MAX_COMMAND_MUTATIONS` (500),
  `MAX_COMMAND_WORKING_SET_BYTES` (32 MiB), `command_too_large()`, `CommandOutcome::error_code()`.
  Core and owner error codes go through it (`command_too_large`, exit 4).
- pim-ladybug: journal-authority `stage` rejects an over-limit command before staging.
  `EngineConfig::checkpoint_threshold_bytes`, default 8 MiB (budget auto_checkpoint_threshold_mib),
  applied in both SystemConfig builders. Note that at 8 MiB the build fails earlier (119) than at
  16 MiB (163). The operator should weigh this when deciding.
- pim-regression: `authority_fixture` (copied generator) and the `pim-authority-measure` harness
  (build/reads/limits modes; diagnostic-only threshold override). The `limits` mode and the reads
  mode were not run.
- No test covers CommandTooLarge yet.

## Resource use
No fault campaign. Fault ledger untouched (0 scenarios / 0 s). The measurement builds were
ordinary workloads in scratch stores (4 builds, about 2.5 min total). No real stores were touched.
.repair-evidence was not modified. No commits.
