---
type: Finding
okf_spec: OKF-PLAN
description: Bundled SQLite read-only admission preserves authoritative bytes in measured WAL/hot-journal schedules; writable close/recovery changes them and must not precede refusal.
---
## Finding: Read-only admission is feasible within exact P1.5, not a universal race guarantee

### Approach Tested

Resumed read-only investigator `4625ebee-42a8-403` corrected its overbroad inference that any SHM activity violates P1.5. The exact accepted requirement protects authoritative bytes/references; derived coordination artifacts must be observed separately. It ran actual rusqlite 0.40.2 / bundled SQLite 3.53.2 in owned `/tmp/pim-exp001c.JNyoj9/`, comparing files before read, after read, after explicit close and final-reader drop. Sources/results retained in `assets/exp-001b-bundled/`.

```bash
CARGO_TARGET_DIR=/tmp/pim-exp001.7AwNWp/target cargo run --offline --manifest-path /tmp/pim-exp001c.JNyoj9/Cargo.toml
NO_CKPT=1 CARGO_TARGET_DIR=/tmp/pim-exp001.7AwNWp/target cargo run --offline --manifest-path /tmp/pim-exp001c.JNyoj9/Cargo.toml
```

Both exited 0. No repository implementation changes.

### Result

**measured:** base version 1 plus committed WAL version 999 is read as 999 using ordinary READ_ONLY with/without existing SHM. Main DB and existing 4,152-byte WAL stay byte-identical and present through read/close; SHM is created/modified. Fully backfilled WAL is retained unchanged. A controlled live writer→RO reader→writer close→reader close sequence retains authoritative main/WAL contents and presence throughout.

**measured:** a clean checkpointed WAL-header database without sidecars gains an empty (0-byte) WAL and SHM on RO read, but existing main bytes remain equal. This auxiliary creation is explicitly reported, never silently normalized into whole-directory equality.

**measured negative control:** READ_WRITE without CREATE, doing only metadata reads, checkpoints on close, changes main DB and deletes WAL/SHM. Even a backfilled WAL is deleted. Setting existing `SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE` prevents these measured close-time mutations but is not authority to admit through a writable handle.

**measured hot-journal control:** subprocess crash leaves 204,800-byte DB and 13,840-byte hot rollback journal. RO returns SQLITE_READONLY_ROLLBACK (extended 776) and preserves both files before/during/after. Writable read recovers version 1, changes/shrinks DB and deletes journal during read; no-checkpoint-on-close does not prevent recovery.

**inferred**, corroborated by bundled measurements and SQLite pager/WAL source behavior: ordinary non-CREATE RO connection with consistent read transaction is a feasible bounded admission candidate. It sees committed WAL; immutable stale reading is not acceptable. Keep refusal before any writable handle whose read or drop can mutate authoritative bytes. Existing no-checkpoint-on-close is defense only, not a substitute for read-only recognition.

### Implications for Plan

Correct the earlier stronger zero-filesystem-effects premise rather than invent a broader conservative WAL refusal policy. Define protected authoritative main DB and existing WAL/recovery-journal contents/presence; report SHM and zero-byte new WAL separately. Test explicit close/destructor paths, not just DDL absence. Recovery-required read errors safely refuse without writable fallback. Supported current WAL data must not be mistaken for the base file alone.

Read-only preflight does not make a subsequent pathname reopen atomic. Hostile pathname replacement, cross-process version changes between phases, corrupt WAL variants, denied SHM access and other VFS/platform behavior remain unverified. Do not claim transactional or universal cross-process admission. The new-file path still needs exclusive creation/no overwrite and actual Existing noncreation.

### Recommendations

Use the accepted authoritative-byte boundary, not an undeclared whole-directory prohibition. Retain negative writable-open/drop and hot-recovery controls to prove tests detect real faults. Pin explicit deterministic concurrent schedules that are actually exercised; disclose out-of-profile hostile replacement and broader cross-process admission rather than claiming them solved. Master must verify this precise boundary before readiness/intake. No recovery protocol, immutable shortcut, store replacement or shared tooling repair is required by these measurements.
