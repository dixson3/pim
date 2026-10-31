---
type: Escalation
okf_spec: OKF-PLAN
description: Open questions raised to the upstream controller during execution, with
  alternatives, a recommended default, and what happens if no answer arrives.
---
# Escalations

Questions this plan raised to its upstream controller, newest last. Each `## ESC-NNN` section
is one entry; `ESC-NNN` ids are append-only and are never reused or renumbered.

**The architecture is WRITE-THEN-NOTIFY, never ask-and-await.** The herdr channel has no
answer-return primitive, so the escalation IS this artifact and any push is merely a
notification about it. That is why `on_no_answer` is required on every entry: an escalation
that omits its own default pretends to a round-trip the transport cannot deliver.

`recommended` is stored SEPARATELY from `answer`, and the separation is the point. The
dominant operator input across the corpus is a choice among stated alternatives, and a schema
that records only the resolution destroys the default it was chosen against.

An escalation whose recommended default was taken **without an answer arriving** is
`resolved`, not `raised` — with `answer` recording the default that was taken. Leaving it
`raised` would make every fire-and-forget escalation trip the close-time open-escalation
warning, which would train a reader to ignore it.

## ESC-001

| Field | Value |
| :-- | :-- |
| `question` | For bounded #21 unknown journal-field decoding, keep adjacent low-level facade outer-envelope coercion outside this plan, or include that extra repair? |
| `alternatives` | Keep outer facade coercion outside, document limitation for later tracking; Include outer facade coercion refusal in this plan |
| `recommended` | Keep outer facade coercion outside, document limitation for later tracking |
| `on_no_answer` | Continue drafting only the assigned typed-journal #21 repair, make no universal lossless-input claim, await master scope verification before intake |
| `detected_by` | self-report |
| `evidence` | Investigator 51e23209: parse_mutation accepts by:42 and target:42 as absent and ignores outer unknown key. See findings/exp-002-wire.md and retained external probe. Universal duplicate-key and known-field birth-hash validation exceed reported defect. |
| `asked_of` |  |
| `state` | resolved |
| `answer` | Master: keep strict typed journal decoding for #21; adjacent facade parse_mutation loss is a measured follow-up, not this slice or a universal lossless-binding claim. Preserve free props/defaults/patch identity. Track through scoped bd/upstream; no new prerequisite or blanket duplicate-key/birth-hash enforcement. Follow-up created pim-mmz -> GitHub #47. |
| `raised_when` | 2026-10-30 |
| `resolved_when` | 2026-10-30 |
| `no_answer_taken` | no |
| `push_batch` |  |

## ESC-002

| Field | Value |
| :-- | :-- |
| `question` | May this bounded safe-opening slice conservatively refuse SQLite states with live WAL/SHM or pending recovery journals when no no-write coherent admission can be proven, rather than invent recovery/copy/locking machinery? |
| `alternatives` | Permit explicit conservative refusal, retain valid clean-store operation and leave recovery out; Require admitting live sidecar states, investigate a broader safe admission protocol before readiness |
| `recommended` | Permit explicit conservative refusal, retain valid clean-store operation and leave recovery out |
| `on_no_answer` | Continue source and bundled-rusqlite investigation, leave this admission boundary unresolved and do not assert readiness |
| `detected_by` | self-report |
| `evidence` | EXP-001 Python SQLite probe: read-only sees committed WAL version 999 but creates SHM, immutable sees stale base version 1 without writes. Existing zero-byte/empty/metadata-only files currently adopted. findings/exp-001-sqlite.md and assets/exp-001-sqlite/readonly-results.jsonl. |
| `asked_of` |  |
| `state` | resolved |
| `answer` | Operator exact answer: Accept bounded refusal (Recommended). Master receipt references/sqlite-admission-decision.json: permit conservative refusal only where bundled-rusqlite cannot establish coherent no-write admission for WAL/SHM/pending-recovery states; preserve DB/sidecars and report unsupported admission rather than corruption. Clean valid current, absent creation and memory supported; zero-byte/schema-empty may refuse. No recovery/copy/locking or erasure. Bundled matrix in exp-001b-bundled distinguishes RO auxiliary writes and writable checkpoint/recovery; contract uses conservative refusal for unproven sidecar states. |
| `raised_when` | 2026-10-30 |
| `resolved_when` | 2026-10-30 |
| `no_answer_taken` | no |
| `push_batch` |  |

## ESC-003

| Field | Value |
| :-- | :-- |
| `question` | Permit one-character Markdown pipe escaping in frozen pass-1 resolution table while retaining original bytes/hash and exact correction receipt? |
| `alternatives` | Permit presentation-only escape with original preserved and checks rerun; Keep frozen file unchanged and retain disclosed full-lint failure |
| `recommended` | Permit presentation-only escape with original preserved and checks rerun |
| `on_no_answer` | Hold final READY notification, preserve frozen report, no shared tooling edits |
| `detected_by` | mechanical-check |
| `evidence` | Full markdown_lint.py exit 1: ML005 reviews/pass-1.md line150 has6cells expected5 because regex alternation pipe inside code span is not table-escaped. Last red-team APPROVE and installed ready-check green. Old report SHA99a6ee1a9d6f58a4edd4795c53ed863487b6ab35c1b983965427f25235c01d0e. |
| `asked_of` |  |
| `state` | resolved |
| `answer` | Master applies standing authorization to exactly one non-semantic Markdown pipe escape, not a new individual operator answer. Authority receipt references/formatting-correction-authority.json. Original archive SHA99a6ee1a9d6f58a4edd4795c53ed863487b6ab35c1b983965427f25235c01d0e reverified before edit. Exactly one backslash added; current path SHA7d769184c801faacbf72c4b680df744162e7838a56d5def9323b7aa943ae6280. Rendered commands byte-identical, both exit0 with equal matched records; plan/contract hashes unchanged. Exact diff in evidence/review-formatting-correction.json; no verdict/finding/resolution semantics changed, no new review cycle. |
| `raised_when` | 2026-10-30 |
| `resolved_when` | 2026-10-30 |
| `no_answer_taken` | no |
| `push_batch` |  |

## ESC-004

| Field | Value |
| :-- | :-- |
| `question` | C3 conservative sidecar refusal (implemented, a155f05) makes a second SqliteJournal handle on a LIVE store refuse Unsupported. That breaks the Issue 2.3 central/project-local shape tests (crates/pim-sqlite/tests/shapes.rs, concurrent per-tenant connections on one DB): 2 tests fail. Which admission boundary applies? |
| `alternatives` | A: Keep conservative refusal exactly as the accepted ESC-002 default, amend shapes.rs to hold tenant handles sequentially or share one connection, and document that concurrent multi-handle use of one SQLite store is unsupported; B: Add a tested supported subcase per C3 — WAL/SHM present but NO -journal is validated through an ordinary READ_ONLY non-create connection (exp-001b: preserves main DB and WAL bytes and sees committed WAL, SHM is derived and modified, reported not hidden), while -journal (hot rollback) stays refused Unsupported. safe_open sidecar tests then assert authoritative main/WAL preservation and separately record SHM deltas, shapes.rs unchanged |
| `recommended` | B: Add a tested supported subcase per C3 — WAL/SHM present but NO -journal is validated through an ordinary READ_ONLY non-create connection (exp-001b: preserves main DB and WAL bytes and sees committed WAL, SHM is derived and modified, reported not hidden), while -journal (hot rollback) stays refused Unsupported. safe_open sidecar tests then assert authoritative main/WAL preservation and separately record SHM deltas, shapes.rs unchanged |
| `on_no_answer` | Keep conservative refusal (A production behaviour) but do NOT edit shapes.rs: the two failures stay visible and disclosed at review handoff, 1.2 stays open, 2.2/3.1 not started on it |
| `detected_by` | self-report |
| `evidence` | assets/validation/admission/pim-sqlite-conservative.log at a155f05: safe_open 27/27, journal 6/6, shapes 0/2 with Unsupported(sidecar state -wal, -shm). exp-001b-bundled: RO read of committed WAL preserves main+WAL and creates/modifies SHM, hot journal gives SQLITE_READONLY_ROLLBACK with files preserved. |
| `asked_of` |  |
| `state` | resolved |
| `answer` | Admit tested WAL subcase (Recommended) |
| `raised_when` | 2026-10-30 |
| `resolved_when` | 2026-10-30 |
| `no_answer_taken` | no |
| `push_batch` |  |

