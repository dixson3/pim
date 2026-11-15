---
type: Evidence
phase: P7a (split from P7/P8 by the controller)
bead: pim-pan.10
status: accepted
created: 2026-11-15
author: James Dixson
---

# P7a evidence: PIM EDN document API through Node and Python bindings

## Why this phase was split out

P7 (Momotron) and P8 both need the document API through the bindings. B-7's recommended native-binding path is one route; P8's binding examples are the other. Neither depends on the pending process-profile decision (B-5/B-6, see [../decisions-P6.md](../decisions-P6.md)). The controller therefore created `pim-pan.10`. It depends on P5 and blocks P7 and P8.

## Scope (uncommitted; baseline `d60bacc`)

| Area | Changes |
| :-- | :-- |
| `crates/pim-node/src/facade/doc.rs` (new) | Shared `doc(op, args, opts)` entry point: `DocOpts`, `DocError`, `DOC_OPS`, strict args, `doc_value` |
| `crates/pim-node` (other files) | `facade.rs`, `lib.rs`, `binding.rs` (napi `doc`); `Cargo.toml` (workspace `clap`); regenerated `index.d.ts`; `README.md`; `tests/doc_facade.rs` |
| `crates/pim-py` | `src/lib.rs` (`doc`, plus `PimError` with `details` and `exit_code`); `python/pim/__init__.py` (`doc` and 15 `doc_*` wrappers); `tests/test_doc.py`; `README.md` |
| `scripts/doc-parity.sh` (new) | `binding-parity.sh` is unchanged |

## How it works

- Strict JSON args are converted into the CLI's own clap `DocArgs`, then run through `pim_app::doccmd::run` and `surface::error_envelope`. The CLI's semantics therefore carry over by construction, and nothing is reimplemented.
- The code does not use the lossy #47 `Facade` and spawns no subprocess.
- Unknown or mistyped keys, in both args and opts, are refused with `invalid_args`.
- Documents are passed as paths only. Relative paths resolve against `cwd`, and returned paths are written exactly as the CLI prints them.

## Execution identity

Every prompt was preceded by a check that `opus` resolves to Opus 5.5; the log is `/tmp/pim-edn-controller-3137c65e/P7a/model-evidence.txt`.

| Role | Name | acpx record | Native session |
| :-- | :-- | :-- | :-- |
| Worker | `pim-edn-P7a-opus-worker-1` | `a0ef186e-b259-4914-a24a-8aa87b35a2aa` | `d40d7f51-5b9e-416c-a826-beabb64a2d1c` |
| Reviewer | `pim-edn-P7a-opus-reviewer-1` | `a8dfd9af-4f1c-41fd-b495-b4eadbe12897` | `e63410a8-cf45-435d-98a9-e2c7a4231ef9` |

### Turns

1. Worker, [P7a-bindings-worker.md](../handoffs/P7a-bindings-worker.md).
2. Reviewer, [P7a-reviewer.md](../handoffs/P7a-reviewer.md). It found **1 major** issue (Node `opts` silently dropped unknown keys) and 5 minor issues plus 1 nit. The verdict was to accept once the major issue was fixed.
3. Worker, [P7a-worker-correction-1.md](../handoffs/P7a-worker-correction-1.md). All 7 findings were fixed:
   - strict `opts` on every surface;
   - kwarg collisions refused;
   - CLI-identical relative paths;
   - full clap error content;
   - Python `exit_code`;
   - stricter parity guards;
   - a test that positional and option names don't collide.

## Controller validation (final tree)

| Check | Result |
| :-- | :-- |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0 |
| `cargo test -p pim-node -p pim-py -p pim-app -p pim-cli -p pim-document -p pim-sqlite -p pim-git -p pim-core` | **523 passed**, 0 failed |
| `uv run --with maturin --with pydantic --with pytest pytest crates/pim-py/tests` | 30 passed |
| `scripts/doc-parity.sh` | PASS. 14 steps identical across CLI, Node and Python, including a relative-path step with `cwd` set. |
| `scripts/binding-parity.sh` (regression) | PASS, 15 steps |

## Residual limits

- Python document results are plain dicts. `gen_models.py` covers only the pim-core schema types.
- Documents must be passed as paths; an in-memory bytes input would be a follow-up.
- Clap-level error wording is not byte-identical to the CLI. The error code and exit code are identical.
- Not published: no npm or PyPI release.
- `skills/pim/SKILL.md` binding table not updated. That file is outside this plan's ownership, and updating it is a P8 documentation item.

## B-7

Resolved provisionally, toward the native-binding path. P7 can call `pim.doc_*` from Python against the same semantics as the CLI. The final choice of P7 ownership path is recorded when P7 runs.
