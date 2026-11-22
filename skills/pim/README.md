# Install the PIM skill

From the repository root, install the CLI and the agent-facing command guide.

```sh
cargo install --locked --path crates/pim-cli
skills/install.sh
pim --json status
```

The installer copies `skills/pim/` into `~/.agents/skills`, `~/.claude/skills` and `~/.codex/skills`. Use `--dry-run` to preview, `--dest DIR` to select a destination, and `--force` to replace a previously installed copy.
