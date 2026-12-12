# Illustration guidance

## Style block

Use UML notation wherever it fits the relationship being explained. Use activity diagrams for workflows and decisions, sequence diagrams for calls and handoffs, state machine diagrams for states and transitions, and class diagrams for static types and their relationships. Use UML activity notation for flow and directed acyclic graphs for dependency and process structures in the PIM overview reader. Follow the [overview diagram conventions](../docs/overview/diagrams/README.md).

Use a marketecture view when introducing conceptual architecture. Show the major components, the actors that use them and the few relationships needed to explain how they fit together. Label the view as conceptual. Use a separate technical view when the reader needs exact sequencing, dependencies or implementation boundaries.

Use consistent colors to distinguish human actions from agent actions within a figure and across related figures. Label roles or use swimlanes so the distinction is visible without color. Identify the orchestrator, worker, tool and human where they participate, and label any decision that requires a human gate.

## Aspect

- Size each diagram for its labels and arrow paths. Preserve legibility on narrow screens and stack related figures when a side-by-side layout would make them hard to read.

## Accuracy and accessibility

- Check actors, arrow directions, guards, states and boundaries against the sources that define them. Use the same terms as the surrounding prose and label what PIM records when it matters to the workflow.
- Keep text legible against its background and redundantly encode any distinction made with color. Provide useful alt text and a text description for complex figures.
- Keep editable diagram sources with the documentation or link to the source and its regeneration instructions.
