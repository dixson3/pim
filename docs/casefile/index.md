---
okf_version: "0.3"
title: PIM Casefiles
description: Use cases, design options and delivery criteria for case-scoped orchestration in PIM.
license: MIT
---

# PIM Casefiles

These proposals describe how an orchestrator could plan work, invoke reusable procedures, record evidence and hand a case to another worker. The implementation tracker records delivery status. Accepted architecture decisions live in the ADR collection. [Delivery tracker #102](https://github.com/dixson3/pim/issues/102) · [Architecture decisions](https://github.com/dixson3/pim/blob/main/docs/adr/README.md)

## Use cases

- [Underwriting decision and asset reassessment](underwriting.md) — repeat a process for each asset, collect a missing deed and preserve the basis of the decision.
- [Software delivery from linked worktrees](worktrees.md) — isolate concurrent cases, hand off a branch and record its integration.
- [Software factory across repositories and environments](factory.md) — claim work, materialize pinned inputs and recover from a lost worker.

## Design proposals

- [Casefile ownership and execution model](casefile-model.md) — case identity, invocations, attempts, guidance, evidence, gates and selective export.
- [Casefile storage and interoperability options](architecture-options.md) — PIM, Beads/Dolt, BDP/PostgreSQL and single-datastore transaction boundaries.
- [Draft RFC on a BDP scope per Casefile](bdp-scope-rfc.md) — an alternative delivery sequence starts with a PostgreSQL scope lifecycle test and compares adapting PIM with building `bpim`. [RFC discussion](https://github.com/dixson3/pim/issues/125)

## Delivery sequence

1. Establish [case ownership and isolation (#103)](https://github.com/dixson3/pim/issues/103) on an existing PIM backend.
2. Specify [process instantiation and repeat (#104)](https://github.com/dixson3/pim/issues/104), [guidance at dispatch (#105)](https://github.com/dixson3/pim/issues/105), [evidence-backed resolution (#106)](https://github.com/dixson3/pim/issues/106) and [durable gates (#107)](https://github.com/dixson3/pim/issues/107).
3. Exercise [selective archive and restore (#108)](https://github.com/dixson3/pim/issues/108) and [distributed claims and handoff (#109)](https://github.com/dixson3/pim/issues/109) against the shared-store scenarios.
4. Qualify [backends and interoperability (#110)](https://github.com/dixson3/pim/issues/110) and run the [Momotron integration fixtures (#111)](https://github.com/dixson3/pim/issues/111) before accepting an architecture decision.
