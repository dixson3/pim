---
type: Reference
okf_spec: OKF-PLAN
---
# Residual: expose builtins by registry id in pim-node / pim-py

**Bead:** `pim-1ya` (discovered-from `pim-mol-52g.3.3`; relates-to `pim-71y`, `pim-1jg`)
**Plan:** plan-004-james-dixson-cd0d76 (ADR 0012 Amendment 1)

plan-004 moved `ready` and `gate resolve|show` out of the generic CLI verbs into a builtin
registry in `crates/pim-cli/src/builtins/` (`readiness`, `gate.resolve`, `gate.show`). An
AppSpec enables a builtin with a `[[commands]]` row (`builtin = "<id>"`, optional
`defaults = { ... }`).

The napi (`pim-node`) and pyo3 (`pim-py`) wrappers do not expose these. They should expose
builtins by registry id, honouring the bound spec's enablement and `defaults`, alongside the
generic verbs and the `[[commands]]` runner that `pim-71y` / `pim-1jg` already cover.

This likely requires moving the registry (or its `run` functions) out of the `pim-cli` binary
crate into a library both wrappers can link.
