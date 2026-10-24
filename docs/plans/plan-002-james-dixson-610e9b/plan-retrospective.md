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
| `asked` | resolve-start-gate |
| `answered` | inconclusive: wrapper pim-mol-lgg poured as issue_type gate (not task); resolved gate pim-mol-57c and closed wrapper by hand |
| `frontloadable` | no |
| `detected_by` | mechanical-check |
| `evidence` | resolve-start-gate verdict inconclusive: no start-gate wrapper task (title Begin: …) |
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
| `when` | 2026-10-24 |
| `stop_class` |  |
| `asked` | land --dry-run halt primary-checkout-dirty-outside-plan-dir (?? .yf/plan-002-contract.txt, resolvable_by_agent) |
| `answered` | left the parent session's delegation contract in place; added /.yf/plan-002-contract.txt to .git/info/exclude (local, reversible) instead of git stash |
| `frontloadable` | yes |
| `detected_by` | mechanical-check |
| `evidence` | land --dry-run verdict fail halt_class 5; .gitignore ignores only /.yf/*/* |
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
| `when` | 2026-10-24 |
| `stop_class` |  |
| `asked` | land --dry-run apply_command |
| `answered` | manifest apply_command names repo-relative skills/yf-plan/scripts/plan_manager.py, which does not exist outside the yoshiko-flow repo; handed the operator the same command with the absolute SKILL_DIR path |
| `frontloadable` | yes |
| `detected_by` | self-report |
| `evidence` | ls skills/yf-plan -> No such file or directory |
| `escape_class` |  |
| `adjudication` |  |
| `origin` |  |
| `culpability` |  |
| `prevention` |  |
| `cost` |  |
| `sc_flipped_post_approval` |  |
| `halts_post_irreversible` |  |

