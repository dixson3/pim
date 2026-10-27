---
type: Finding
okf_spec: OKF-PLAN
description: '29 existing tests and 3 scratch probes pass: shipped tombstone releases readiness while retaining edges; same-namespace removal order matters, cross-namespace atomic cascade is unavailable, and restore/update are not shipped APIs.'
---
## Finding: EXP-001 — deletion and topology probe seams

### Approach Tested

Investigator `ce3999be-df60-4e6` used an isolated worktree at `f8f7cf1dc3347e2e29e96022f75dba0fe26648df`. **Measured:** `git diff --exit-code 30052b3 HEAD -- crates Cargo.toml Cargo.lock` returned 0; production and dependency inputs matched `30052b3`. No real stores, bd invocation, primary-plan edits or upstream writes occurred. The only investigator code was a disposable test source, archived verbatim as `findings/exp-001-probe.rs` (bundle-root path). It is not installed into production.

Main-session verification inspected that archived source and the agent branch diff: exactly one added test file, no production edits. The source's original location was `crates/pim-core/tests/exp001_scratch.rs`; reproduction requires copying it to that location in a disposable checkout at the pinned baseline, then running its test command. Its include path assumes that original location. Never copy it into the primary checkout for production delivery.

### Result

**measured:** The command outcomes below were reported by the investigator; the main session verified the saved probe source and isolated change scope. It did not independently rerun the Rust tests.

**Measured by the investigator:** all five commands exited 0; 29 existing tests plus 3 scratch probes passed, none ignored. Reported test execution times were 0.00–0.01 seconds per selection, excluding compilation.

| Command | Passed | Failed | Filtered |
| :-- | --: | --: | --: |
| `cargo test -p pim-core --test readiness` | 10 | 0 | 0 |
| `cargo test -p pim-core --lib store::tests::` | 11 | 0 | 43 |
| `cargo test -p pim-sqlite --test journal` | 6 | 0 | 0 |
| `cargo test -p pim-sqlite --test shapes namespace_isolation_` | 2 | 0 | 0 |
| `cargo test -p pim-core --test exp001_scratch -- --nocapture` | 3 | 0 | 0 |

Scratch outputs:

```text
one tombstone iota; retained incoming=1 outgoing=1; dependent ready; deleted status=open; reverse replay equal; outgoing cleanup/reopen=conflict
tombstone-first batch refused with unchanged journal/projection; remove-first succeeds
cross-namespace edge exists; cascade batch invalid_args; journal/projection unchanged
```

**Measured:** for A blocks B, B related C, tombstoning B adds one journal entry, retains both incident edges, makes A ready and leaves B's status open without closed_at. Reverse fold matches live projection. Corroborating source: `crates/pim-core/src/merge.rs` `Projection::fold(Op::Tombstone)` only sets the tombstone flag; `crates/pim-core/src/appspec/readiness.rs` `Eval::satisfied` returns true for a tombstoned target. Existing `readiness_ignores_other_namespaces_and_tombstones` independently passes.

**Inferred:** the shipped release is not the mechanism accepted by AD-8: neither completion nor an explicit named EdgeRemove was journaled. Corroborated by journal count/source and the accepted lifecycle snapshot. Shipped behavior does not persist a fabricated successful completion, despite naming the readiness predicate satisfied. Preserve both distinctions.

**Measured:** same-namespace edge removal before tombstone succeeds; opposite order refuses without changing projection/log. Cross-namespace incoming cleanup cannot share one apply namespace and likewise leaves state unchanged. `Store::apply` scratch-validates before one append; `Store::validate` refuses all mutations targeting a tombstoned node and enforces a single mutation-target namespace. `Journal::append` is namespace-scoped.

**Inferred:** current APIs can support removal-before-tombstone for a same-namespace example, not a general cross-namespace atomic incoming-edge cascade. Corroborated by both probe outputs and signatures. This does not rule out a future backend protocol.

**Measured:** two SQLite namespace-isolation tests pass. Seams include `SqliteTenant::{check,append,replay,namespaces}` and analogous git `TenantJournal` methods. **Inferred:** a restricted projection cannot promise a complete incoming frontier across tenants; corroborated by restricted namespaces enumeration and `Store::rebuild`. Missing endpoints are unsatisfied, unlike known tombstones. Cross-namespace CLI test `edge_cross_namespace_is_permitted` was identified, not run.

**Measured:** reverse delivery of the scratch stream converges; existing cold-rebuild, shuffled-fold, copied-iota/replay and duplicate-key atomicity tests pass. **Inferred:** merged late edges can materialize around tombstoned endpoints even when local edge addition is refused, corroborated by `fold` lacking endpoint validation and reverse delivery. Independently authored offline schedules were not exhaustively tested.

**Inferred:** node/edge restore and edge-payload-update are not public shipped operations. Corroborated by `Op`, `Store::build_iota` and passing `ref_remove_and_edge_ids_are_derived`. Another EdgeAdd is a new assertion; raw stamped fold liveness is not a restore authorization API.

**Inferred:** passing cycle tests do not settle #15/#16. Corroborated by the weak existing parent-cycle assertion and inspected historical S-LC-045 / S-EI-017 reproducer source in plan-006. Those historical reproducers were not rerun. Local blocking-cycle refusal and nonblocking-cycle allowance passed.

### Implications for Plan

**Inferred from captured consumer requirements, corroborated by requirements JSON and non-beads scenarios:** trace concrete IDs, not generic beads parity.

| Inputs | Implication |
| :-- | :-- |
| R-11; S-F3-01/03/06, S-F7-01 | Return all newly ready survivors; distinguish global versus root/subtree scope. |
| R-06; S-F3-04 | Direct children are not transitive descendants. |
| R-12/R-14; S-F3-03, S-F4-01 | Distinguish blocking/soft roles and local/merged cycle behavior. |
| R-15; S-F4-02; CC-C-19/20/21/27 | Consumer close -r tombstone vocabulary is not pim Op::Tombstone; restore in bd proves no pim restore API. |
| R-26/R-27; S-F10-01/02, S-F2-05 | Rollback/retry/rebuild checks cannot imply multi-namespace atomicity. |
| R-08/R-33; S-F2-02 | Close guards and unresolved deferral do not authorize cancellation. |
| R-35; S-F6-01, S-F3-06 | Disconnection does not automatically complete containers. |
| R-20/R-22; S-F7-01, S-F9-01 | Growing graphs/late edges and inert external references matter. |

**Inferred, corroborated by saved scenarios and AppSpecs:** NB-1 supersession is not completion; NB-2 confidence/support/refutation needs retained explanations; NB-3 ontology cycles are legitimate; NB-4 cross-app linkage is a hypothetical model, not a shipped declaration; NB-5 completion can remain recallable; NB-6 retention is not workflow deletion. These constrain models rather than being newly measured behaviors.

### Recommendations

**Inferred, supported by the executed MemoryJournal/SQLite seams:** the bounded investigation is feasible. Freeze representative fixtures spanning directions, parent propagation, parallel assertions, nonblocking provenance, disconnected survivors, cycles, tenant scope and late edges. Compare C and L with an explicit AD-8 compatibility column; add hybrids only for demonstrated gaps. Probe independent schedules and unsupported restore/update cells rather than simulating missing APIs as shipped features. Preview must name edges and its authority/snapshot limitations. Compare all four survivor policies without implementing automatic cancellation or inferred synchronization. Keep #15/#16 fixes and downstream ownership/gates/purge outside scope.
