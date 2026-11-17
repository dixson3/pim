# LadybugDB backend spikes

Status: completed feasibility investigation (operator authorized 2026-11-16; evidence recorded 2026-11-17 UTC)
Tracking: local bead `pim-mqb`; related existing investigation https://github.com/dixson3/pim/issues/49.

## Scope

Compare A: append-only EDN transaction journal plus disposable LadybugDB projection, and B: explicit event journal plus graph in one LadybugDB transaction. Both must support concurrent clients of one logical store and independent instances for different stores/repositories. Worktrees may share a store explicitly; repository/worktree paths are not silently treated as independent histories.

Execute isolated experiments, retain reproducible source and receipts under `docs/research/003-ladybugdb-backends/`. No production backend replacement, ADR amendment, data migration, real-store recovery or service installation is authorized by this spike. The operator authorized execution in this conversation. `yf` is unavailable on PATH; this is a manually recorded scope, not a claim of formal yf-plan execution.

## Evidence contract

Measure current LadybugDB 0.22.3 where available. Compare direct multiprocess handles with a local single-owner process serving multiple connections. Cover independent stores, shared-path aliases, validation races, commit/rollback, process death before/after authoritative commit, EDN incomplete tail/corruption, replay, query results and representative timings. Record distinctions between a synthetic model, actual PIM replay, API/build smoke tests and production guarantees. Do not call process-kill tests power-loss tests.

Use Python via uv for executable orchestration and a standalone Rust crate for native integration measurements. Keep durable event bytes separate from their query indexes. Preserve journal authority and avoid dual-authority protocols. Evaluate beads/Dolt ownership lessons from cited sources.

## Deliverables

Reproducible probes, machine-readable receipts, comparison report with recommendation and explicit untested boundaries. Execution worklist/status lives in beads; this file records scope and authority only. No adoption decision is implied by a passing spike.

Completed evidence: [investigation report](../../research/003-ladybugdb-backends/README.md). All three Python suites and both Rust executables pass; Ruff and uv-environment Pyright pass. B is recommended as the next integration candidate with per-store ownership. Native materializer equivalence, application-query parity and production lifecycle/packaging remain adoption work, not delivered product capabilities. Overview checked: no update because no ADR decision or product implementation milestone occurred.
