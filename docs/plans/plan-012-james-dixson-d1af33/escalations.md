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
| `question` | Authorize exactly one additional bounded H4 correction attempt after the round-3 retry-limit escalation? |
| `alternatives` | Authorize one extra attempt (Recommended); Hold or re-scope without another attempt |
| `recommended` | Authorize one extra attempt (Recommended) |
| `on_no_answer` | Hold H0 and dispatch no further correction. |
| `detected_by` | operator |
| `evidence` | Master twice relayed the SAME explicit operator answer: Authorize one extra attempt (Recommended). Round-3 evidence commit e9790e48f6ad5ed77ae25c61e3f060def7203c97; counter history must not reset; any further failure escalates. |
| `asked_of` | w1Q:pM |
| `state` | answered |
| `answer` | Operator selected "Authorize one extra attempt (Recommended)". Master confirms this is exactly ONE grant, not a second attempt: bounded H4 required nested/per-element validation, malformed/mixed-element controls, valid empty-list/genuine positives and preserved prior oracles. Any further failure escalates; no reset or silent default increase, production repair, policy change, fidelity waiver, tooling activation or landing. |
| `raised_when` | 2026-10-29 |
| `resolved_when` | 2026-10-29 |
| `no_answer_taken` | no |
| `push_batch` |  |

## ESC-002

| Field | Value |
| :-- | :-- |
| `question` | Apply the new operator direction to set the effective PIM retry limit/default to 10 and resume the bounded H4 correction, superseding the prior unconsumed one-attempt grant? |
| `alternatives` | Set supported PIM project max-attempts to 10 and resume bounded H4; Keep the existing retry setting and hold |
| `recommended` | Set supported PIM project max-attempts to 10 and resume bounded H4 |
| `on_no_answer` | Do not change retry policy or resume without the routed operator direction. |
| `detected_by` | operator |
| `evidence` | New exact operator direction relayed by master: tell the planner to update the counter to 10, correct the default and try again. Master explicitly defines 10 as max-attempts, not failures consumed; shared/global tooling changes require separate scope reporting. |
| `asked_of` | w1Q:pM |
| `state` | resolved |
| `answer` | New operator direction: "tell the planner to update the counter to 10, correct the default and try again". Master clarified 10 is max-attempts, not consumed failures. Effective ordinary PIM project configuration is now 10 from .yf/plan/config.json; verified through actual _resolve_max_attempts in config-resolve. Earlier ESC-001 one-attempt grant remains unconsumed and is superseded, not accumulated. Prior attempt counts/history retained. Shared installed MAX_ATTEMPTS_DEFAULT=3 is not patched; its exact path/scope was reported to master for separate authorization if a package-wide change is intended. Resume only bounded H4; no production repair, fidelity waiver, tooling activation or landing. |
| `raised_when` | 2026-10-29 |
| `resolved_when` | 2026-10-29 |
| `no_answer_taken` | no |
| `push_batch` |  |

