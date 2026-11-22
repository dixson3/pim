# 0014 — EDN documents

PIM uses a bounded, declarative EDN profile. A versioned envelope identifies the role of the document. A graph definition resolves names, validates app rules and compiles to graph operations. An app definition declares vocabulary and behavior. A generated instance document carries its original journal events, supporting resume and persistence with identity intact. [Document implementation](../../crates/pim-document/) · [EDN reference](../pim-edn/README.md)

The process app distinguishes a definition from a run, an occurrence of an element within that run, and an attempt to execute its work. It validates the supported process graph at compilation and again when starting a run. It records claim, completion, routing and bounded rework through app commands. The caller runs the task and supplies its result. [Process implementation](../../crates/pim-app/src/process.rs) · [Process vocabulary](../../apps/process.app.edn)
