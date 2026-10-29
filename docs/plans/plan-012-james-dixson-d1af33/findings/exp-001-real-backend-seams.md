---
type: Finding
okf_spec: OKF-PLAN
description: 'Existing real SQLite/Git and CLI tests pass; a test-support crate can reuse their journal/application seams without implementing new semantics.'
---
## Finding: EXP-001 — real backend seams and defect ownership

### Approach Tested

Independent investigator `61d2b213-4883-4cd`, cpa/gpt-6-astra, inspected Rust source, existing tests and current GitHub #14–#22/#27/#36 bodies. Worktree HEAD was 78c714ce2c87a6e97ca85703e36ef32e1af96e08; `git diff --stat 098ee943080fa0f2a8e389e8b47dfdeaf9b13cad HEAD -- crates Cargo.toml` returned empty. Tests used fresh temporary CARGO_TARGET_DIR and existing tests' disposable stores. No production edits, bd commands, migrations, global installs or operator-store probes. Final git status empty.

### Result

**measured:** `cargo test --locked --offline -p pim-sqlite -p pim-git --test journal --test sync` exited 0: Git journal 5 passed, Git sync 2 passed, SQLite journal 6 passed; approximately 20.1 seconds including build. Named tests include rebuild equivalence, snapshot replay, convergence/rejected-push deduplication, copied-iota equality, transactional duplicate-key rejection and Lamport/replica ordering.

**measured:** `cargo test --locked --offline -p pim-cli --test convenience_cli --test app_cli` exited 0: 10 passed, including issue, guidance, provenance and AppSpec import/export on both backends. These are existing-test measurements, not new-corpus or accepted architecture certification.

| Seam | Actual source | Use and limit |
| :-- | :-- | :-- |
| Mutations | `crates/pim-core/src/store.rs::Mutation`, `Store::apply` | Load through real validation; do not create a parallel semantic model. |
| Replay | `crates/pim-core/src/journal.rs::Journal`, `sort_iotas`; `Store::open/rebuild` | Separate logical valid input from raw injected journal fixtures. Rebuild is not local apply validation. |
| Identity | `crates/pim-core/src/model.rs::Iota` canonical_bytes/content_id/derived IDs | Exact identity and provenance comparisons distinct from logical-label comparisons. |
| SQLite | `crates/pim-sqlite/src/lib.rs::SqliteJournal` | File-backed open/append/replay, drop handles then reopen. |
| Git | `crates/pim-git/src/lib.rs::GitJournal`; `src/sync.rs` | Bare/non-bare scratch repos, snapshot/tail versus full-WAL rebuild, actual local remote sync. |
| App binding | `crates/pim-app/src/store.rs::open_uri`; `context.rs::Context` | Bare core Store does not establish app binding equivalence. |
| Binding-neutral high level | `crates/pim-node/src/facade/verbs.rs::Pim` | Both backends via application facade; older `facade.rs::Facade` is SQLite-only. |
| Native runtime | `crates/pim-node/src/binding.rs`; `crates/pim-py/src/lib.rs` | Rust facade tests are not actual Node/Python runtime import proof. |

**measured:** backend `tests/common/mod.rs` helpers are byte-identical and drive five mutation batches. Their normalization zeros timestamps. `canonical_bytes` excludes `at` but includes namespace, replica, Lamport stamp, actor, target and op. Exact copied-stream comparisons must retain timestamp/provenance; independently generated logical stores may compare declared stable labels without asserting historical ID continuity.

All nine upstream issues are OPEN. Their original measurements were not rerun here:

| Owner | Historical probe in plan-006 | Current evidence boundary |
| :-- | :-- | :-- |
| #14 | `baseline.rs::ei004` | Changed-endpoint same-ID replay leaves stale incoming index; H1 owns admissibility/index disposition. |
| #15 | `baseline.rs::lc045` | Merged parent-cycle order dependence; readiness repair lane. |
| #16 | `baseline.rs::ei017` | Missing merged blocking-cycle diagnostics; not a ban on arbitrary graph cycles. |
| #17 | `compatibility.rs::cm002_sqlite_version` | SQLite mutation before unsupported-version refusal. |
| #18 | same family | Ambiguous existing unversioned SQLite input stamped current. |
| #19 | `cm003_sqlite_unknown_op`, `cm003_git_unknown`, `cm005_git_sync` | Stale writer and undecodable admission/promotion. |
| #20 | `cm005_git_sync` | Fast-forward versus divergent WAL version-check discrepancy. |
| #21 | `cm003_sqlite_unknown_field` | Lossy decode and altered derived identity. |
| #22 | `cm004_git_versions` | Current-version corrupt snapshot fails despite intact WAL. |

**measured source corroboration, not reproduction:** SQLite open/init enables WAL and creates schema before version checks; Git integrate created/fast-forward paths promote refs before chunk validation there; current-format snapshot decode propagates failure while unsupported snapshot metadata is skipped. These observations are consistent with retained issue ownership, not proof all reproductions still fail.

### Implications for Plan

**inferred, corroborated by duplicated test helpers and actual app facade:** use a small non-published `crates/pim-regression` test-support crate with strict fixture/loader/oracle/runner/result modules and CLI entrypoint; datasets under `tests/regression`. Keep production crates' semantics unchanged.

**inferred, corroborated by Journal lacking sync and GitJournal owning it:** copied-iota replay into SQLite is not SQLite transport sync. Git schedules need a local bare remote and independent replicas; rebuild after synchronization is explicit. Native runtime and unsupported sync cells must remain visible, not be filled by Rust facade evidence.

**inferred, corroborated by current #27 and execution-order:** retain every #14–#22 owner and individual triage, separate historical measurement from current not-run. Select a bounded representative fresh failure set; do not fix or require all nine before the harness exists.

### Recommendations

Implement stable logical fixtures plus exact raw-stream fixtures; record label-to-ID mapping, source commits, oracle/fixture digests, backend/surface/stage/schedule, expected behavior, observed status, evidence and skip reason. A reproduced defect must not increase the semantic pass count. Unexpected passes require review.

Use live/reopen/rebuild and cross-backend copied-iota comparison for the executable seed set; Git snapshot-plus-tail and full-WAL are separate. Cover at least two explicitly enumerated sync schedules. Keep new architectural decisions, global rule enforcement, BPMN, restore/purge, migrations and binding feature expansion out of scope. Assess docs/overview without automatic repinning.
