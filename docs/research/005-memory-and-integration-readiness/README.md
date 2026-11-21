# PIM integration candidate and deferred memory work

The operator's priority is to exercise PIM through Momotron, including hydration from persistent files, persisted mutations and reopen. The selected path uses the already accepted macOS package artifacts as a controlled integration candidate. Memory sizing and layout optimization are deferred under the operator's explicit conditional permission, tracked as `pim-6y3`.

The candidate is installed at:

`/Users/james/.local/state/pim/integration-candidates/journal-authority-16c69e269889/`

- `pim-candidate`: launcher for the packaged CLI.
- `momotron-with-pim`: launcher selecting this exact Python binding through `MOMOTRON_PIM_SITE`.
- `site/`: isolated Python package installation.
- `node/node_modules/@dixson3/pim-node/`: isolated Node package installation.
- `archives/`: immutable input packages, verified against their native manifest.

Nothing was installed globally or rebuilt from the dirty product checkout. [Candidate manifest](candidate-manifest.json) records full hashes and provenance. The source stage is accepted `documents-bindings#1`; later unaccepted performance-retirement edits are not included.

## What the existing evidence supports

The accepted macOS packages passed 72/72 installed-client checks. Accepted contract tests cover original-event authority, typed command outcomes, exact retries, coherent snapshots, native replay/rebuild, document handling and full authority backup/restore. See [readiness assessment](integration-readiness.md) for exact test and artifact references.

This supports a controlled integration candidate, not a completed production acceptance. The frozen 10k/20k workload failed at 64 MiB; final parity target implementation, complete performance metrics, the full fault campaign and final independent acceptance remain unfinished. The original execution remains blocked and its evidence is preserved.

The actual Momotron probe **passed** for a two-task lifecycle. It hydrated an EDN workspace, claimed/submitted the first task, reopened it in fresh processes, froze both instances into persistent Git-journal/Ladybug stores, claimed/submitted the second task there, completed the process, and exported/reloaded matching document summaries, identities and frontiers. [Probe report](probe/README.md), [result](probe/run-ba4a3de1/results.json), and [exact commands/timings](probe/run-ba4a3de1/commands.json) preserve the evidence.

The final run took 4.48 seconds. Individual wall times (one sample each, warm caches, CLI startup included): initialization 0.217 s, EDN submit 0.186 s, freeze 0.992 s, persistent frozen submit 0.350 s and persistent fresh-process status 0.240 s. These are small-lifecycle observations, not cold-start or large-graph benchmarks.

Resident-owner restart was **not** established: shutdown reported `was_running: false`. The probe proves persistent frozen-store reopen, not restart of a live owner. Explicit handling of uncertain/pending writes also remains an integration gap; Momotron currently translates binding errors generically. Stop and inspect such outcomes rather than blindly resubmitting.

Reproduce with:

```sh
uv run /Users/james/workspace/dixson3/pim/docs/research/005-memory-and-integration-readiness/probe/probe.py
```

For normal integration commands, `momotron-with-pim` selects the pinned site and its dependencies; both launchers share a private short socket directory and isolated owner-state directory. Binding lookup through that launcher and CLI help both passed. The probe uses separate disposable owner locations.

## Memory policy: what is known now

The pinned native engine takes a buffer-pool limit when the database opens. Resident usage can vary within that limit through allocation and eviction; there is no supported public API to grow or shrink the limit live. The native zero/default sizing option chooses a size at startup, not continuously and not from graph size.

PIM already exposes `owner serve --buffer-pool-bytes`. Consistent propagation through automatic startup, creation, restore and rebuild needs additional work. A configurable fixed cap changed by a controlled owner restart is the near-term option; an automatic restart policy must preserve committed/pending outcomes and original request identities.

Node count alone is not a sound sizing rule. Logical edges, property values, comments, hidden merge state, retained event history and checkpoint allocations also contribute. Rust-side journal/history memory sits outside the native pool. A database can evict persistent pages, but still needs enough memory for non-evictable work.

Normal opens reuse the persistent native graph while validating authoritative history. Full journal rebuild creates and validates a new graph and is much heavier. Current code also retains/clones history during validation, so hydration and total memory use cannot be explained by native pool size alone. [Memory/control assessment](memory-controls.md) records source-level evidence and layout candidates.

The recommended later work is a bounded pool study, separate hydration/reopen/rebuild measurements, and profiling with graph shape and history length varied independently. No larger default, automatic resizing policy, safe maximum node count or revised RSS budget has been established. The authorized 128/192/256 MiB experiments have not been run in this investigation.

## Scope and provenance

[Decision scope](decision-scope.md) records why integration work takes priority. `pim-nx1` is complete for this investigation and handoff; `pim-6y3` tracks deferred memory/layout work, and `pim-zss` tracks resident-owner restart and explicit uncertain-write handling in Momotron. No native engine pin, shipping source, real store or blocked predecessor was changed by this investigation. The product source digest still exactly matches the blocked performance attempt: `79420fdc715e00afcf998527227449b1697b542d80d365bcf5450cd3e532be4c`.
