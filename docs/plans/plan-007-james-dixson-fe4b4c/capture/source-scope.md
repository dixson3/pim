---
type: Evidence
okf_spec: OKF-PLAN
description: Pinned yoshiko-flow source boundary, installed-copy divergence and tool identity for plan-007 consumer capture.
---
# Source scope and provenance (Issue 1.1)

Machine-readable companion: [source-manifest.json](source-manifest.json), produced by
[`probes/source_manifest.py`](../probes/source_manifest.py). Evidence labels: **measured**
(observed by a command recorded here), **inferred** (reasoned from measured facts),
**unresolved** (not determined).

## Pinned inputs

| Input | Pin | Evidence |
| :-- | :-- | :-- |
| yoshiko-flow source | `8c97581e85fd48ebdfac45866b03fd213b9a783a` (branch `main`), <https://github.com/dixson3/yoshiko-flow> | measured: `git rev-parse HEAD`; porcelain empty before and after capture; content read only via `git ls-tree`/`git cat-file` at that commit, so uncommitted state cannot enter the inventory. |
| bd | `bd version 1.3.1 (Homebrew)`, sha256 `eaf8c29f…b1fd` (`/opt/homebrew/Cellar/beads/1.3.1/bin/beads`) | measured |
| dolt (on PATH, not used by bd embedded mode as far as known) | `dolt version 2.5.0` | measured presence; use by bd unresolved |
| yf kernel binary | `yf 0.5.0 (5677780-dirty)` | measured. **Deviation:** built from `5677780` (an ancestor of the source pin, 17 commits behind) plus unknown uncommitted changes. `git diff 5677780 8c97581e -- yf/ _shared/ skills/yf-{beads-*,plan,research,incubator}` touches only `skills/yf-beads-init/evals/triggers.json`; the `-dirty` delta cannot be audited from the binary (unresolved). |
| uv / python / git | uv 0.13.3, CPython 3.14.8, git 2.54.0 | measured |
| pim | primary `main` at the plan's local approved base (`9f97cd5` + bookkeeping); execution worktree branch `plan-007-james-dixson-fe4b4c-execute` | measured |

Re-acquire inputs: `git clone https://github.com/dixson3/yoshiko-flow && git -C yoshiko-flow checkout 8c97581e85fd48ebdfac45866b03fd213b9a783a`, install beads 1.3.1, then run
`uv run --no-project probes/source_manifest.py --source-root <checkout> --pim-root <pim> --out <file>`.
Installed-copy sections will reflect the re-running host, not this one.

## Boundary

The inventory boundary is a set of path roots of the pinned tree, longest prefix wins. All
2,906 tracked blobs classify; **0 unclassified** (measured).

**Included (current consumer candidates, 660 files, 157 contain a `bd` token):** `skills/`
(all 20 skills, not only beads-named ones), canonical `_shared/`, Rust `yf/src/`, `yf/tests/`,
`yf/profiles/`, `yf/build.rs`, `Cargo.toml`, `scripts/` (CI checks and negative-control
fixtures), `tests/` fixtures, `.github/` workflows, root instruction/spec docs (`AGENTS.md`,
`CLAUDE.md`, `SPEC.md`, `TESTING.md`, `GUARDRAILS.md`, `CHANGE-VALIDATION.md`,
`DRIFT-CHECK.md`, `README.md`, `CONTRIBUTING.md`, `VOICE.md`) and current docs (`docs/yf/`,
`docs/MIGRATION.md`, `docs/recommended-settings.md`, `docs/validation-layers.md`,
`docs/README.md`). Per-root counts: `scope.summary_included` in the manifest.

**Excluded source roots (with rationale; not counted as current demand):**

| Root | Files / with bd token | Why excluded |
| :-- | --: | :-- |
| `docs/plans/` | 2013 / 555 | Design history. Usable as provenance for a current contract, never as demand on its own. |
| `docs/research/` | 105 / 48 | Historical research evidence. |
| `web/` | 107 / 32 | Published site derived from skill/docs prose: duplicates, not an independent consumer. |
| `Incubator/` | 7 / 7 | Exploratory (grite-migration); not shipped. |
| `CHANGELOG.md` | 1 / 1 | Release history. |
| `docs/diagrams/`, `_ref/`, `Cargo.lock`, `LICENSE`, configs | — | No executable consumer. `.gitignore` mentions bd lock/db files; recorded under evidence for isolation (below), not as a consumer. |

**Exclusion is not the same as unresolved.** A candidate *inside* the boundary whose command or
parser cannot be determined is retained in `call-sites.json` as `unresolved` and stays in the
coverage counts. No in-boundary file was dropped for difficulty.

**Boundary changes:** none after the initial definition. Any later change is appended here
with its reason.

## Installed operational surfaces (separately hashed)

Measured over `~/.agents/skills`, `~/.claude/skills`, `~/.pi/agent/skills`,
`~/.config/opencode/skills` (manifest `installed[]`). Only the two first roots carry yf skills;
each carries all 20. Non-yoshiko-flow skills are recorded by name and file count only.
Normalization applied before comparison: drop `<!-- yf-skills:` marker lines and blank the
`SKILL_DIR_INSTALLED_AT="…"` stamp in `SKILL.md` (per `yf/src/marker.rs` `strip_marker` /
`stamp_install_dest`); `__pycache__`, `.pytest_cache` and `.pyc` are ignored as runtime residue.

- measured: every `SKILL.md` is identical-after-normalization; every other beads-relevant
  installed file (yf-plan, yf-research, yf-incubator, yf-beads-*) is byte-identical to source,
  **except** `yf-beads-init/evals/triggers.json`: the source adds a fixture line
  `bd init -q --non-interactive --skip-hooks --skip-agents -p evalfx` (commit `58ce4ec`).
- measured: `yf-change-validation/scripts/{change_validation,test_change_validation}.py`
  differ; the installed copy matches source commit `208f5e9`. Not a bd consumer.
- measured: installed-only `yf-plan/test-harness/topology.txt` and
  `test-harness/.scratch/sandbox.env` exist in both roots (local runtime residue; contents not
  read, to avoid capturing environment values).
- measured: no routine `beads` skill is installed in any root. Its expected workflow
  (`bd prime/ready/claim/close`) is therefore known only from references inside yf skills —
  a provenance gap, recorded rather than assumed.
- measured: pim's `.beads/formulas/` staged `plan-execute`, `plan-investigate` and
  `yf-research` formulas match source byte-for-byte.

**Consequence (inferred):** source and installed contracts do not diverge on the beads
consumer surface except the eval fixture above and the unauditable `-dirty` yf build. Contracts
are extracted from source; installed equivalence is a measured property of this host only.

## Observations relevant to later issues

- measured (source commit `31d83e5`, `.gitignore`): "bd >= 1.3 recreates `/.beads.gate.lock`
  at the repo root on every call" — a write outside `.beads/`; Issue 2.1 must account for it.
- measured: `skills/yf-beads-init/scripts/beads_init.py` is a retired shim; the engine is
  `yf/src/beads_init.rs` (EXP-001). Disposition follows in `call-sites.json`.

## External repositories unchanged

measured: yoshiko-flow HEAD and porcelain identical before/after (`source.unchanged_during_capture: true`).
Re-checked at each later issue close.
