# pim skill

Harness skill for the `pim` CLI: the binary on PATH, `--json` envelopes, and `SKILL.md` as the
agent-facing guide (CLI-as-skill, plan-001 Issue 6.1; see exp-007).

## Prerequisites

| Tool | Install |
|:--|:--|
| `pim` | `cargo install --path crates/pim-cli` (from the repo root) |

## Install

```bash
skills/install.sh                       # ~/.agents/skills, ~/.claude/skills, ~/.codex/skills
skills/install.sh --dry-run             # show what would be copied
skills/install.sh --dest /tmp/s --force # explicit destination(s); repeatable
```

Each destination receives a copy of `skills/pim/` as `<dest>/pim/`. An existing `pim/` is left
alone unless `--force` is given.

## Verify

`scripts/harness-smoke.sh` runs `pim --json status`, `prime` and an invalid call, then the issue
loop in a tempfile store (`init --app issue`, `node create`, `claim`, `node list`, `close`),
asserting every envelope. Run from the repository it builds `crates/pim-cli` and uses that
binary (set `$PIM` to test an installed one). The human gate that runs the skill inside
claude-code, codex and pi is resolved by the operator.

After a CLI change, re-install the binary and re-copy the skill (operator-side):
`cargo install --path crates/pim-cli && skills/install.sh --force`.

## Measurement (Issue 6.1, 2026-10-22, arm64 macOS, rustc 1.99.1)

| Metric | Value |
|:--|:--|
| `pim --json status` per call, debug build (mean of 50) | 9.7 ms |
| `pim --json status` per call, release build (mean of 50) | 9.2 ms |
| `scripts/harness-smoke.sh` end to end, binary already built (3 invocations + asserts) | 0.27 s wall |
| `cargo build --release -p pim-cli` with workspace deps already compiled | 10.7 s wall |
| binary size: debug / release | 28.6 MB / 8.2 MB |

The per-call cost was measured as process spawn + SQLite/clap init, before SQLite was retired.
Since plan `ladybugdb-option-b` a persistent store is reached through its per-store owner
process, started on first use and reused until it idles out, so the first call on a store also
pays owner startup (see `scripts/bench-ladybug.sh`).

## File layout

```
skills/pim/
├── README.md   # this file
└── SKILL.md    # agent-facing guide: start-here, envelope contract, command table
```
