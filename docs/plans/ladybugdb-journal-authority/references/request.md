# Operator selection and authority

Verbatim request: **lets do the second approach**.

The selected second approach is a durable exact-event journal published before Ladybug materialization. The journal publication becomes the PIM command commit point; a subsequent native failure means committed history awaiting materialization, not a rejected command. This explicitly replaces native-only Option B and the failed post-commit witness proposal.

This is the operator's architectural re-scope after two unsuccessful repair successors. `successor_of.rescoped_by` records James Dixson's selection; the two-repair cap must not be bypassed or the previous runs marked successful. Develop and review a concrete replacement execution plan through its designated approval gate. Do not treat the selection as approval of an unwritten candidate definition.

Preserve original immutable Iotas, identity/provenance, whole-command semantics, deterministic Rust reduction, namespace/app metadata, typed request outcomes, owner isolation and coherent current reads. Preserve the dirty implementation and all prior evidence. Git command-journal storage is the implementation candidate because it reuses the project's existing Git dependency and avoids designing another binary WAL; its command-wide publication and filesystem durability still require evidence.

Keep the existing pi ACPX Opus 5.5 controller/worker preference and operational supervision after execution approval. Operational recovery must not override substantive failures, budgets or human gates. No landing, product commits, publication, deployment, push, live-store migration, or destructive real-data changes are authorized.
