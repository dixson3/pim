---
type: Finding
okf_spec: OKF-PLAN
description: Consumer capture must include shared helpers and the Rust kernel; bd isolation is plausible but has not been demonstrated.
---
## Finding: Pinned inventory is feasible; disposable-bd captures require isolation proof

### Approach Tested

A read-only planning investigator inspected the clean yoshiko-flow checkout at `8c97581e85fd48ebdfac45866b03fd213b9a783a`, selected installed skill copies, consumer tests and `bd version`, `bd --help`, `bd init --help`, `bd dolt --help`. It ran no mutation probes, tests or real-store operations. The investigator and source checkouts remained clean. Paths below are relative to that pinned yoshiko-flow revision; the canonical source can be obtained from `https://github.com/dixson3/yoshiko-flow`.

### Result

- **measured:** Git HEAD matched the above hash, porcelain was empty before and after, and `bd version` reported `bd version 1.3.1 (Homebrew)`.
- **measured:** Relevant surfaces extend beyond skill scripts: `skills/yf-plan`, `skills/yf-research`, `skills/yf-incubator`, the five named `yf-beads-{authoring,extra,hygiene,init,upstream}` families, `_shared/`, `yf/src/`, formulas, tests, protocols and agent instructions. This is a scout, not a complete consumer inventory.
- **measured:** `_shared/sync.py:6–28` identifies canonical shared helpers; `_shared/json_extract.py:17–35` and `_shared/pour_fidelity.py:122–142` encode JSON/dependency assumptions. Formula structure is supplemented dynamically: `skills/yf-plan/formulas/plan-execute.formula.toml:15–33` says execution/reconcile structure is injected.
- **measured:** `yf/src/beads_init.rs:224,303,466–565` owns status/doctor/init/config/export/hook/setup calls. `skills/yf-beads-init/scripts/beads_init.py:6–20,32–42` is a retired exit-2 shim. Executing documented helper names alone would miss the current consumer.
- **measured:** Representative contracts include object/array/envelope/concatenated JSON and error-to-empty behavior (`plan_manager.py:4639–4699`); missing issue versus unavailable DB (`close_cascade.py:74–108`); resolve-gate-before-wrapper-close (`plan_manager.py:6018–6049`); explicit gate/all enumeration and formula show (`verify_beads.py:61–80`); and local external-ref persistence (`upstream.py:263,630,1114,1216`). These paths are under the corresponding skill's scripts directory.
- **measured:** `test_stamp_tracker.py:70–99` uses fake subprocess JSON. Unit fixtures are consumer evidence, not proof of real-bd behavior.
- **measured:** Four sampled installed files matched source byte-for-byte: plan manager, beads-init shim, upstream helper and plan-execute formula. Plan/research SKILL.md matched after removing only deployment marker and installed-path stamp, consistent with `yf/src/cmd/common.rs:91–145` and `yf/src/marker.rs:59,230–263`. This does not establish fleet-wide equivalence. Release-embedded versus debug-source behavior also differs (`yf/src/embed.rs:3–20`).
- **measured:** The installed routine `beads` skill was absent in the sampled installation. Record this provenance gap, not a presumed complete inherited workflow.
- **measured:** bd help advertises explicit directory/database selection, read-only mode and embedded initialization with skip-hooks/skip-agents/non-interactive controls. `--sandbox` only disables Dolt auto-push; it is not a security boundary. No confinement was tested.
- **measured:** yoshiko-flow `bootstrap.sh:41–76,116` only passes scratch HOME to selected commands; `smoke.sh:58–74` uses bare init and masks errors, while lines 80–88 can link real configuration. Do not adopt it unchanged as a safe capture recipe.

### Implications for Plan

- **inferred:** Pinned-source inventory is practical, corroborated by a clean source revision and matching installed samples. Snapshot the full scoped manifest and installed differences during execution.
- **inferred:** Isolated embedded captures are plausible, corroborated by help controls and the existing scratch harness, but **confinement remains unverified**. Issue 2.1 must establish it before any baseline mutation; do not claim this scout proved safety.
- **inferred:** Source assumptions, mocks and measured behavior must remain distinct, corroborated by retired-helper drift and mock tests. Comprehensive scoped candidate disposition is not comprehensive behavioral testing.
- **inferred:** Running broad repair/bootstrap helpers would exceed scope, corroborated by their hook/config/export effects and the operator's requirements-only boundary.

### Recommendations

Enumerate direct/wrapped/declarative consumers plus canonical helpers, Rust kernel, formulas, current tests and operational installed-copy differences. Keep historical plans/research as supporting material with explicit dispositions. Capture local-reference semantics even where the containing helper also supports excluded upstream writes. No unsafe or unavailable source is silently counted as covered.

Build a minimal explicit confinement check and negative controls before real-bd fixture mutations; disable inherited routing and network/host side effects. Do not run the existing smoke bootstrap, real upstream helpers or arbitrary command gates. Keep exact argv/output/exits/version/state and explicit per-family unknowns. App design, emulator, full conformance and migration remain later work; #29 stays open.
