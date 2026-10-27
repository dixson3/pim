---
type: Reference
okf_spec: OKF-PLAN
description: 'Guide to plan-008 capture files: frozen oracles, coverage, source pins, evidence schema and copied fixtures.'
---
# capture/ (Issue 1.1)

| File | Purpose |
| :-- | :-- |
| `source-manifest.json` | pim baseline `a2c2679`; verification that production paths equal it; sha256 + git blob of every source file the probes depend on; `crates`/`apps` tree hashes; plan-006/007 inputs with hashes; copied fixtures; deliberate exclusions. |
| `scenarios.json` | **Frozen** oracle matrix (`frozen: true`, `frozen_at_issue: "1.1"`): candidates, specs, declared app policies (POL-*, CM-*), logical fixtures (FX-*), 19 families F-00..F-18, scenarios with observable candidate-neutral assertions, negative controls (NC-*), bounded conflict pairs (CP-*) and their non-exhaustiveness disclosure. |
| `coverage.json` | #23 question groups Q-01..Q-20 -> scenarios; NB-1..NB-6 -> scenarios; plan-007 handoff questions HQ-01..HQ-16 and requirement IDs with `tested` / `proposed-contract` / `deferred` dispositions (`kind: consumer-requirement`); bd 1.3.1 divergences BD-01..BD-08 (`kind: observed-bd-1.3.1-divergence`, never an oracle); family x candidate dispositions for all 7 candidates; `mandatory_measurements` per suite for `probes/run.sh`. |
| `evidence-schema.json` | JSON Schema 2020-12 for one RESULT object, a negative-control record and an `evidence/<suite>.json` file; `evidence_hash` definition. |
| `oracle-amendments.md` | Append-only amendment log (empty at freeze). |
| `fixtures/appspecs/*.toml` | Verbatim shipped AppSpecs at the baseline. |
| `fixtures/appspecs-variants/issue-v2x.toml`, `issue-v3x.toml` | Oracle-only variant specs derived mechanically from `apps/issue.toml` (header states the delta). Not yet parsed by pim at freeze; Issue 1.2 must load them and record an amendment if either is rejected. |
| `fixtures/plan-007-requirements.json` | Verbatim plan-007 requirement rows (source of requirement titles/strength in coverage). |

Id namespaces: plan-008 families are `F-00`..`F-18` (hyphen). Plan-007 consumer families are
`F1`..`F10` and plan-006 defects `F1`..`F9` (no hyphen); defects appear here only as controls
`S-91`..`S-99` in family `F-00`. Plan-007 requirement ids `R-NN` and plan-008 result ids
`R-<suite>-NNN` are distinguished by shape.

Portable excerpts and provenance for every input live in `references/input-evidence.md`.
