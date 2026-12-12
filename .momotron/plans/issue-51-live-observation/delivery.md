# Delivery record for PIM #51

Momotron run `20261212-01` executes reviewed revision `f0acc0cb744c75e6a6f6bf8b58eea548d1adecaf02be70fbac58f3d5ff720227`. The dependency check found `0e6410313a64b1bc44b6aedc12251e05dad3efb0` on `origin/main` before execution. The feature checkout started at that revision.

## Measurements

The controller accepted and closed `measure`. Commit `fa4d8c6e0026d6c26978a57ef233ed213902ea93` records the benchmark, its raw traces and the report. An independent check of all 46 rows counted 800 eligible commit/viewer pairs, 800 observed at or beyond the probe sequence and 763 observed at the exact sequence. The raw data contains six zero-observer writer baselines across three storage paths and two sizes. [Measurements](../../../docs/observation/measurements.md)

## Prototype

The controller accepted and closed `prototype`. Commit `f0d81acd9bdd6f0642fd1b02c5bf1fe613a640d7` records the viewer and deterministic exercise. An independent `uv run scripts/test_observe_issue.py` run observed `db_busy` during the paused append, preserved the old cursor, and confirmed that the reconnected viewer matched a fresh authoritative read. The writer paused 472 bytes into a 1,021-byte validated command in a temporary store. [Prototype and trace](../../../docs/observation/prototype.md)
