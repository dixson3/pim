---
type: Retrospective
okf_spec: OKF-PLAN
---
# Plan retrospective

Stops and deviations recorded during execution, newest last. Each `## RE-NNN` section is
one entry; `RE-NNN` ids are append-only and are never reused or renumbered.

`detected_by` records WHO found the entry and `evidence` records the command and output
substantiating any state claim in it, or the literal `unverified`. Both exist because an
entry's trust level is a property of who found it, and the recorder is usually the subject:
a retrospective built from an actor's own account would faithfully transcribe a false claim
rather than detect one. A state assertion with no evidence is a narration, not a finding.

## RE-001

| field | value |
| :-- | :-- |
| `kind` | deviation |
| `when` | 2026-10-24 |
| `stop_class` |  |
| `asked` | resolve-start-gate returned inconclusive: no start-gate wrapper task (title Begin:) — this bd pours the Begin wrapper as issue_type gate, not task |
| `answered` | resolved pim-mol-83m (human gate) and pim-mol-o1c (Begin wrapper) by hand via bd gate resolve |
| `frontloadable` | no |
| `detected_by` | mechanical-check |
| `evidence` | resolve-start-gate --json verdict inconclusive; bd show pim-mol-o1c issue_type=gate |
| `escape_class` |  |
| `adjudication` |  |
| `origin` |  |
| `culpability` |  |
| `prevention` |  |
| `cost` |  |
| `sc_flipped_post_approval` |  |
| `halts_post_irreversible` |  |

## RE-002

| field | value |
| :-- | :-- |
| `kind` | deviation |
| `when` | 2026-10-25 |
| `stop_class` |  |
| `asked` | Issue 1.2 specified Builtin::run(&Context) / appcmd::run(..,&Context) |
| `answered` | implemented as &mut Context (spec re-attach + Resolved refresh mutate the handle); ArgDef gained help+conflicts_with to keep --help byte-identical |
| `frontloadable` | partial |
| `detected_by` | self-report |
| `evidence` | commit 21d3005; cargo test --workspace 275/0 |
| `escape_class` |  |
| `adjudication` |  |
| `origin` |  |
| `culpability` |  |
| `prevention` |  |
| `cost` |  |
| `sc_flipped_post_approval` |  |
| `halts_post_irreversible` |  |

## RE-003

| field | value |
| :-- | :-- |
| `kind` | deviation |
| `when` | 2026-10-25 |
| `stop_class` |  |
| `asked` | 4.1 negative case requires the same disabled-builtin error envelope on all three sides |
| `answered` | CLI has no builtin-by-id call; step 15 compares CLI vs bindings by code only (Node vs Python full message); step 14 (verb gate) compares full message on all three sides |
| `frontloadable` | yes |
| `detected_by` | self-report |
| `evidence` | bash scripts/binding-parity.sh exit 0, 15 steps |
| `escape_class` |  |
| `adjudication` |  |
| `origin` |  |
| `culpability` |  |
| `prevention` |  |
| `cost` |  |
| `sc_flipped_post_approval` |  |
| `halts_post_irreversible` |  |

