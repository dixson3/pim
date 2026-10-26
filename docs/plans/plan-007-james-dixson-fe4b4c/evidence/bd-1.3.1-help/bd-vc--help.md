---
type: Evidence
okf_spec: OKF-PLAN
description: Verbatim captured output of `bd vc --help` (bd 1.3.1), wrapped for portability.
---
# Captured output: `bd vc --help`

Verbatim evidence. The fenced block is the exact captured output, byte for byte; nothing in
it was edited or normalized. Any path inside it is bd's own documentation text, not a path
on the capturing host and not a reference made by this bundle. Representation and
verification: `probes/verbatim.py` (bundle-root path).

Command: `bd vc --help`

Capture method: bd 1.3.1 (Homebrew) run as `env -i PATH=<bd dir>:/usr/bin:/bin HOME=<scratch>/home bd vc --help` with cwd in a scratch directory outside any repository, stdout and stderr combined, 2026-10-25. No files were written by the help invocations (measured: the scratch home stayed empty).

Originally retained as: `bd-vc--help.txt`

Original sha256: `d546ba2f65b192a0a682dba63b35b979fd5cc3453b7bf3dc46f6705e62b07661`

```text
Version control operations for the beads database.

These commands provide git-like version control for your issue data, including branching, merging, and
viewing history.

Note: 'bd history', 'bd diff', and 'bd branch' also work for quick access.
This subcommand provides additional operations like merge and commit.

Usage:
  bd vc [command]

Available Commands:
  commit      Create a commit with all staged changes
  merge       Merge a branch into the current branch
  status      Show current branch and uncommitted changes

Flags:
  -h, --help   help for vc

Global Flags:
      --actor string              Actor name for audit trail (default: $BEADS_ACTOR, git user.name, $USER)
      --cpu-profile               Generate CPU profile for performance analysis
      --database string           Run against a different server database for this invocation, without changing the project's configured database (proxied-server mode only)
      --db string                 Database path (default: auto-discover .beads/*.db). In proxied-server mode, a value that isn't an existing path is treated as a database name override (see --database)
  -C, --directory string          Change to this directory before running the command (like git -C)
      --dolt-auto-commit string   Dolt auto-commit policy (off|on|batch). 'on': commit after each write. 'batch': defer commits to bd dolt commit; uncommitted changes persist in the working set until then (a live batch-mode bd process also flushes on SIGTERM/SIGHUP, except in proxied-server mode, where bd dolt commit is the only flush point). In proxied-server mode the deferral covers the writes the CLI makes on that route, including config and version metadata; explicit commit points (bd batch, bd mol bond/pour/squash, bd mol wisp create, and the wisp half of bd mol burn) still commit, and a bd serve process on the same database is unaffected. Default: on. Override via config key dolt.auto-commit
      --global                    Use the global shared-server database (beads_global)
      --ignore-schema-skew        Proceed despite forward schema drift (some queries may fail)
      --json                      Output in JSON format
      --mem-profile string        Write heap profile to FILE on exit (also respects BEADS_MEM_PROFILE)
      --no-color                  Disable color output (also: NO_COLOR=1 or CLICOLOR=0)
  -q, --quiet                     Suppress non-essential output (errors only)
      --readonly                  Read-only mode: block write operations (for worker sandboxes)
      --sandbox                   Sandbox mode: disables Dolt auto-push
  -v, --verbose                   Enable verbose/debug output

Use "bd vc [command] --help" for more information about a command.
```
