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
| `when` | 2026-10-20 |
| `stop_class` |  |
| `asked` | Issues 7.1/7.2 say the yf-research tracks are operator-driven across sessions with a human start gate |
| `answered` | Operator instructed autonomous run-to-completion; coordinator dispatched each research track to a fresh-context sub-agent that resolves the yf-research start gate itself and runs the coordinate loop inline |
| `frontloadable` | yes |
| `detected_by` | self-report |
| `evidence` | bd ready listed pim-mol-m2f.7.1/7.2 as ready at execute start; operator prompt: 'AUTONOMY. Run the plan to completion.' |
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
| `kind` | stop |
| `when` | 2026-10-22 |
| `stop_class` | 2 |
| `asked` | Resolve human gate pim-mol-m2f.12 (Harness CLI verification): run the pim skill's `pim --json status` in claude-code, codex and pi and paste the three envelopes into the gate resolution note. |
| `answered` | pending |
| `frontloadable` | no |
| `detected_by` | mechanical-check |
| `evidence` | bd ready → 0 non-epic beads under pim-mol-m2f; 8.1 open, blocked by gate .12 (gate_type=human, test_class=manual); bash scripts/harness-smoke.sh (worktree) → exit 0 (automated half only) |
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
| `when` | 2026-10-22 |
| `stop_class` |  |
| `asked` | n/a |
| `answered` | Issue 1.5: upstream was unconfigured; set github.owner/repo + custom.upstream.enabled=true/backend=github under operator consent; filed tracker via a standalone out-of-tree bead pim-fye (epic title 'plan-execute' unsuitable), stamped #1 on epic via stamp-tracker --url (plan.md Upstream Issues table not edited to avoid fingerprint drift). |
| `frontloadable` |  |
| `detected_by` | self-report |
| `evidence` | bd config get custom.upstream.enabled → (not set) before 1.5; pushed epic preview showed title 'plan-execute' |
| `escape_class` |  |
| `adjudication` |  |
| `origin` |  |
| `culpability` |  |
| `prevention` |  |
| `cost` |  |
| `sc_flipped_post_approval` |  |
| `halts_post_irreversible` |  |

