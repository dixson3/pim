# Operator scope for the initial PIM overview

This record preserves the explicit operator instructions supplied for this overview. It is not an ADR, a standard assessment or implementation approval. The source is the delegated task instruction; unlike the repository excerpts, it is not evidence from commit `7fc06d3`.

- Deliver an initial layman overview now, alongside a separately owned issue roadmap. Do not implement a BPMN engine or perform deep standards research.
- Distinguish shipped behavior at `7fc06d3`, accepted-but-unimplemented decisions, and proposed or unresolved directions.
- Use a desired planning-process / issues / facts example. Treat BPMN process definitions, instances and step occurrences as proposed distinctions to investigate, not an accepted PIM model.
- An ontology app is desired but is not implemented in this scope. BPMN and OWL 2 are investigation targets, not conclusions.
- During architecture hydration, backward compatibility and forward migrations are not required. Preserve ADR semantics through reloadable regression datasets. Real beads and existing datastores must remain untouched.
- Completion is not exclusion or tombstoning. Namespace does not mean isolation with no external references. Stable-edge upgrades, P-style participation and new deletion/restore behavior must not be described as shipped.
- PR1-1j safe restore remains unresolved; AD-8a was rejected.

The illustrative example adds fictional reminder-feature names to explain the requested distinctions. It does not report a real experiment, assert a measured result, or create real work records.

A subsequent parent handoff identified GitHub issue #42 as the maintained-overview owner and #37 as the BPMN/formalism-study owner. These are ownership references, not completion claims or a live upstream status check. The current operator requirements are separately captured in plan-010's `references/operator-direction.md` and pinned here as requirements, not implementation proof.
