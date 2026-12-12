# Voice

## How the author argues (patterns to preserve)

- Speak as a software technical leader who has built and operated agent-driven workflows. Use the direct, conversational register of a technical talk.
- Lead with the behavior or decision the reader needs to understand. Explain it with a concrete example, such as the orchestrator claiming a task and recording the worker’s result.
- Preserve meaningful qualifications about versions, backends, prerequisites and failure conditions. State proposals as proposals and tie claims about current behavior to evidence.

## Register / mechanics

- Use active voice and name the actor. In a workflow, identify what the orchestrator, worker, tool or human does and what PIM records.
- Use present tense for current behavior and second person for instructions the reader can carry out. Keep exact command names, flags and field names in code spans.

## Readability (flow & density)

- Give each paragraph one job. Split a sentence that asks the reader to track several actors, conditions or outcomes at once.
- Put the consequence near the mechanism that causes it. Use a concrete input, operation or recorded result when a claim would otherwise be abstract.

## Do / Don't

| Do | Don't |
| :-- | :-- |
| Start with the claim, instruction or example. | Announce what the section will cover or recap it at the end. |
| Ground claims about PIM in code, tests, command output or checked-in definitions. Use ADRs to support design intent and verify current behavior separately. | Infer shipped behavior from an ADR, a diagram or a feature name. |
| Show what an agent can do or what the system records. | Use promotional adjectives or imply guarantees the software does not provide. |

## Generative-cadence tells (AI slop)

- Flag signposting such as “Let’s dive into” and “It’s worth noting.” Start with the next fact.
- Flag canned contrasts, stacked asides and slogan-like closers. Keep the technical distinction or consequence and state it directly.
