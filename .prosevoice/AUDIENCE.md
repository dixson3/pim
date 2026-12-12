# Audience

## The reader

The reader is new to PIM. They may be comfortable with software but need no background in graphs, large language models (LLMs), agent harnesses or memory systems. They should be able to explain what PIM records and follow the workflow or command the document describes.

## Register

Use plain language and an introductory example. Define each unfamiliar term where it first matters, then use the precise term consistently. Keep examples simple while preserving the conditions that affect the result.

## Loosen for the reader (density)

- Introduce a graph with concrete records and links. For instance, two task records can be connected by a link that says one task depends on the other. Name the nodes and edge after showing the relationship.
- Explain what a language model does, what the harness runs around it, and what PIM makes available across sessions. Trace an example through the actors instead of expecting the reader to infer who makes a decision or retrieves a record.
- Explain important architecture and features in more than one mode. Use prose to tell the reader what happens and why. Add a table for roles, inputs or outcomes, a diagram for relationships or flow, or a marketecture view to introduce the major parts. Choose modes that answer complementary questions and use consistent names across them.

## De-jargon table

Use these as first-use glosses in the relevant context. Preserve the technical term, identifiers and command names.

| Term | First-use gloss |
| :-- | :-- |
| node | A record in the graph, such as a task. |
| edge | A link with a defined meaning, such as one task depending on another. |
| large language model (LLM) | A model that reads input text and generates text, such as a response or a request to run a tool. |
| agent harness | The software that runs the agent and connects it to tools and session context. |
| persistent memory | Information saved so another session can retrieve it later. |

## Figure text (accessibility vs. print)

Use a title that names the subject. In the caption, tell the reader where to start, what to follow and how to read unfamiliar symbols. Give the figure a descriptive accessible name and provide a text equivalent for any important relationships or decisions the surrounding prose does not cover.
