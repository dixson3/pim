Follow-on from plan **plan-005-james-dixson-c37634** (bindings parity), local beads `pim-5bp` and `pim-yos`.

plan-005 deliberately limited the Node and Python bindings to an **envelope mirror**: one method per generic verb, app command and builtin, returning the CLI's `--json` envelope `data` as an untyped object/dict. This issue tracks the two places that limit was drawn on purpose.

1. **Typed wrappers over the envelope** (`pim-5bp`; scoping decision D2). Add typed TypeScript declarations and pydantic models over the envelope `data`. The pydantic models should be generated from `schemars`, keeping pyo3 abi3 with no shared pyo3 types. The parity harness (`scripts/binding-parity.sh`) remains the contract the typed layer must not drift from.
2. **`sync` in the bindings** (`pim-yos`). `sync` is on the documented CLI-only list (`skills/pim/SKILL.md`, `## Bindings`). `pim-git` sync shells out to `git` because gix 0.89 has no push, so exposing it in-process makes `git` on PATH a runtime requirement of the bindings (noted in ADR 0010 Amendment 1). This needs an explicit decision and an error envelope for "git not found".

Both widen the same binding contract in `crates/pim-node` and `crates/pim-py`, so they should share one design pass.
