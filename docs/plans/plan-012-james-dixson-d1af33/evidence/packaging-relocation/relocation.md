---
type: Evidence
okf_spec: OKF-PLAN
description: 'Authorized byte-preserving relocation of three round-3 raw captures into the existing fixture subtree; code verification and fidelity remain separate.'
---
# Authorized raw-capture relocation

## Authority and purpose

The operator selected **Authorize bounded relocation (Recommended)** in the master session. This authorizes only relocation of the three named round-3 raw captures into the installed audit's existing `assets/fixtures/**` subtree. It does not authorize modifying their contents, global exclusions, production code, the frozen plan-007/008/009 corpus, fidelity gates or landing.

The captures contain exact historical scratch paths. They are recorded test inputs, not current references to live temporary resources. The installed yf-plan `OKF-EXTENSION.md` §3b already declares `assets/fixtures/**` for this category. No installed tooling or exclusion rule was edited.

## Current locations and byte identity

All paths below are relative to this plan bundle. The full machine-readable before/after SHA-256, Git blob, size and mode inventory is `evidence/packaging-relocation/mapping.json`.

| Old path | Current path | SHA-256 before = after | Mode before = after |
| :-- | :-- | :-- | :-- |
| evidence/round-3/counterexamples/h2-gitconfig-hooks/gitconfig | assets/fixtures/round-3-raw-captures/h2-gitconfig-hooks/gitconfig | 15731cbc48e12c07de8422fea47c378b245a6b4f596fbb10600c575ea533c8aa | 0644 / Git 100644 |
| evidence/round-3/counterexamples/h2-gitconfig-hooks/pre-push | assets/fixtures/round-3-raw-captures/h2-gitconfig-hooks/pre-push | e394aa3e1f159a94d2c2ac0754779fd3deeb890909c085c614783617a060dca8 | 0755 / Git 100755 |
| evidence/round-3/counterexamples/h4-null-payload-proxy/pim-proxy | assets/fixtures/round-3-raw-captures/h4-null-payload-proxy/pim-proxy | f6f542263028d0e512a81b268d572e256c8de5e7785c35b4b2396e5fbe171795 | 0755 / Git 100755 |

The Git blob IDs are also unchanged. Historical command lines, report contents, original validation records and red audit receipt remain unchanged; they correctly describe the locations and commands used at the time. This mapping—not rewriting those records—is the current lookup authority. Other files in the old counterexample directories remain there.

## Active reference and reproduction guidance

Use the current locations above when locating the archived inputs. The parent `evidence/round-3/counterexamples/README.md` points readers of the old directories here. The plan's root index also links this current packaging record.

**Do not execute the captures in place.** Their embedded temporary paths deliberately remain byte-exact. For a new experiment, copy them to a newly owned disposable root and explicitly parameterize only that new copy, recording the translation and command. Do not alter the originals to make them executable on a different machine.

For present implementation verification, use the maintained harness at reviewed execution commit `b1c6096de6411b254a6da10e35eb512f98bb9120`: `scripts/check-h0.sh all`, `backend_matrix`, `surface_smoke` and the archived personal proxy recipes. These active source/tests do not refer to the old capture paths. No production store or actual beads DB is a test target.

This packaging change performs syntax/config parsing and location/hash/mode/reference checks only. It does not claim a new runtime regression execution. Existing independent runtime verification remains `evidence/planner-review-round-4/completion-review.md`.

## Audit evidence and remaining boundary

The original red audit at `evidence/planner-review-round-4/audit.json` is retained byte-for-byte. The post-relocation audit is separately recorded at `evidence/packaging-relocation/audit-after.json`; reference/syntax/preservation results are in `checks.json`. Read those actual receipts rather than inferring success merely from the move.

Post-relocation checks passed: all three payloads retain their exact SHA-256, Git blob and file/Git modes; 142 pre-existing historical evidence/review files retain their bytes (the three moved inputs are verified at their new locations); all 363 frozen files match; active source/reproducers contain no old-path dependencies. Shell/Node syntax checks and explicit-file Git-config parsing passed without executing the captured hooks/proxy. Changed active references passed link/anchor and authoring checks. The installed portability audit now reports **pass**, with five previously disclosed report-only warnings; the original red receipt remains unchanged.

H1–H6 bounded code verification is separate from packaging conformance. The required pour-fidelity 3-versus-4 gate-count failure remains independent and unwaived. No READY_TO_LAND, production change, global exclusion patch, tooling-plan activation, merge, push or apply is implied by this relocation.
