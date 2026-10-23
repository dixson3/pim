#!/usr/bin/env bash
# Install the pim harness skill (skills/pim/) into agent skill directories.
#
# Default destinations (yf-beads-* pattern: a plain directory copy per harness):
#   $HOME/.agents/skills  $HOME/.claude/skills  $HOME/.codex/skills
#
# Usage: skills/install.sh [--dest DIR]... [--force] [--dry-run]
#   --dest DIR  install into DIR/pim instead of the defaults (repeatable)
#   --force     replace an existing DIR/pim
#   --dry-run   print the actions, change nothing
#
# MIT, James Dixson.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
src="$here/pim"
name="pim"
force=0
dry=0
dests=()

usage() { sed -n '2,11p' "$0" | sed 's/^# \{0,1\}//'; }

while [ $# -gt 0 ]; do
  case "$1" in
    --dest) [ $# -ge 2 ] || { echo "install.sh: --dest needs a directory" >&2; exit 2; }
            dests+=("$2"); shift 2 ;;
    --dest=*) dests+=("${1#--dest=}"); shift ;;
    --force) force=1; shift ;;
    --dry-run) dry=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "install.sh: unknown argument: $1" >&2; usage >&2; exit 2 ;;
  esac
done

[ -f "$src/SKILL.md" ] || { echo "install.sh: missing $src/SKILL.md" >&2; exit 1; }
if [ ${#dests[@]} -eq 0 ]; then
  : "${HOME:?HOME is not set}"
  dests=("$HOME/.agents/skills" "$HOME/.claude/skills" "$HOME/.codex/skills")
fi

run() { if [ "$dry" -eq 1 ]; then echo "would: $*"; else "$@"; fi; }

status=0
for d in "${dests[@]}"; do
  target="$d/$name"
  if [ -e "$target" ] && [ "$force" -ne 1 ]; then
    echo "skip: $target exists (use --force to replace)"
    continue
  fi
  run mkdir -p "$d"
  [ -e "$target" ] && run rm -rf "$target"
  if run cp -Rf "$src" "$target"; then
    [ "$dry" -eq 1 ] || echo "installed: $target"
  else
    echo "failed: $target" >&2
    status=1
  fi
done

if ! command -v pim >/dev/null 2>&1; then
  echo "note: 'pim' is not on PATH; install it with: cargo install --path crates/pim-cli" >&2
fi
exit "$status"
