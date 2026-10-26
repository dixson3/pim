---
type: Evidence
okf_spec: OKF-PLAN
description: How plan-007 confines real-bd captures to disposable stores, what was verified, and what remains a limit.
---
# Capture isolation (Issue 2.1)

Tooling: [`probes/capture.py`](../probes/capture.py); controls:
[`probes/test_capture.py`](../probes/test_capture.py) (16 tests, `uv run --no-project python -m
unittest discover -s probes -p 'test_*.py'` → `OK`, measured 2026-10-25 on macOS / bd 1.3.1).
Revised after independent review (F8): routing-check timing corrected, the real home is taken
from the passwd database instead of `$HOME`, and a unix-socket control was added.
Labels: **enforced** (a mechanism outside bd prevents it), **checked** (verified by a command
whose result gates execution), **observed** (measured side effect), **limit** (not established).

No experiment in this issue, positive or negative, targeted a real beads database. Refusals were
exercised with decoy paths, scratch git repos and a fake `bd` script.

## 1. Harness-enforced controls

| Control | Mechanism | Negative control |
| :-- | :-- | :-- |
| No network, including loopback | `sandbox-exec` profile `(deny network*)` around every bd process | `test_network_is_denied_even_to_loopback`: a live 127.0.0.1 listener is reachable unconfined (control) and `nc` under the profile fails with `Operation not permitted`. |
| No unix-domain socket connections | same `(deny network*)` | `test_unix_socket_connect_is_denied`: a live AF_UNIX listener outside the root is reachable unconfined and under the same profile **minus** the network deny (differential control), and is refused under the full profile. nc prints no message here, so the attribution rests on the differential. |
| No writes outside the sandbox root | `(deny file-write* (subpath "/"))` then allow only the root, `/dev/null`, `/dev/tty`, `/dev/fd/*`, `/dev/dtracehelper` | `test_write_outside_root_is_denied`: `touch` of a sibling scratch canary fails with `Operation not permitted`, canary absent; `touch` inside the root succeeds. |
| No reads of the operator's real home (every real store, config and repo on this host) | `(deny file-read* (subpath "<real home>"))`, real home from `pwd.getpwuid(uid)`, not `$HOME` | `test_real_home_is_unreadable`: `ls <home>` fails with `Operation not permitted`. |
| No inherited environment | bd is launched via `env -i` with an allowlist: PATH (bd dir, /usr/bin, /bin), HOME/TMPDIR/XDG_* inside the root, `LANG=C`, `TZ=UTC`, `BD_NON_INTERACTIVE=1`, `BEADS_ACTOR=plan007-fixture`, fixed git identity, `GIT_CONFIG_NOSYSTEM=1` | `test_parent_routing_env_does_not_reach_bd` sets `BEADS_DIR`, `BEADS_DB`, `BEADS_DOLT_SERVER_HOST`, `BD_SOCKET` in the parent to decoys; bd still resolves inside the root and the decoy stays empty. |
| No routing/server/telemetry variables can be added | `Sandbox.env` accepts only `BD_JSON_ENVELOPE`, `BD_NO_DEP_TYPE_WARNING`, `BEADS_MAX_ROWS`, and rejects any path value outside the root | `test_refuses_routing_variables_and_outside_paths` (BEADS_DIR, BEADS_DB, BD_SOCKET, BEADS_DOLT_SERVER_HOST, BEADS_DOLT_SHARED_SERVER, BD_OTEL_ENABLED, BEADS_METRICS_ENDPOINT, DOLT_REMOTE). |
| Only bd runs; no consumer helpers, gates or shells | `Sandbox.run` fixes the program to the pinned bd realpath; `probe_raw` allows only touch/ls/nc/cat/true for self-tests | `test_argv_program_is_fixed_and_probe_tools_are_allowlisted`. |
| Fresh destination, safe base | base must not be in the real home, below a `.git`/`.beads`/`.beads-planning`/`.beads.gate.lock`, or in a git work tree; destination must not exist | `test_refuses_base_inside_git_work_tree`, `test_refuses_base_below_beads_marker`, `test_refuses_base_inside_operator_home`, `test_refuses_preexisting_destination`. |
| Cleanup removes only harness-created roots | marker file + not-in-home check | `test_cleanup_refuses_unmarked_directory`. |

## 2. Actual bd routing checks

- **checked:** after `bd init`, `bd where --json` must report `path` and `database_path` inside
  the root, else `IsolationError` before any **further** command (`verify_routing`;
  `test_routing_outside_sandbox_fails_closed` feeds an outside answer and the harness refuses).
  The first two calls, `bd metrics off` and `bd init`, are writes that precede this check; they
  are confined by the kernel profile and the scratch environment, which are in force before the
  first bd process starts. The routing check is defense in depth, not the primary barrier.
- **checked:** a failed `bd init` raises `InitFailed`; no command follows
  (`test_failed_init_aborts_before_any_mutation` with a fake bd exiting 1; real bd:
  `test_second_init_fails_closed`, re-init of an initialized store).
- **observed:** routing resolves to `<SANDBOX>/work/fx/.beads` with embedded storage
  `<SANDBOX>/work/fx/.beads/embeddeddolt`, prefix `fx`, `schema_version: 1`.

## 3. Observed effects (real bd, disposable store)

- **Filesystem:** a full init/create/list/ready/export session wrote only inside the root:
  `work/fx/.beads/**` (config.yaml, metadata.json, embeddeddolt/…, gate lock),
  `work/fx/.beads.gate.lock` (the bd ≥ 1.3 root-level lock recorded in yoshiko-flow commit
  `31d83e5`), `work/fx/.git` and `.gitignore` (**`bd init` runs `git init`**), and per-user state
  redirected by HOME: `home/.config/bd/config.yaml`, `home/.beads/eventsData/`,
  `home/.dolt/config_global.json`.
- **stderr:** no `Operation not permitted` or other denial appeared in any bd call, i.e. bd did
  not attempt a denied write/read that surfaced as an error (it may still attempt and swallow;
  see limits).
- **Telemetry:** bd announces anonymous usage metrics; the harness runs `bd metrics off` first,
  which writes `metrics.disabled: true` (endpoint `https://gastownhall-eventsapi.com/mp/collect`)
  into the sandbox config. Network is denied regardless. With metrics off the events directory is
  created but empty.
- **Processes:** no process mentioning the sandbox root survives a call (ps check in
  `test_bd_writes_stay_inside_root_and_home_sentinels_unchanged`); embedded mode starts no server.
- **Out-of-sandbox metadata:** size/mtime digests of `~/.config/bd`, `~/.dolt`,
  `~/.beads/formulas`, `~/.beads/shared-server`, `~/.config/beads`, `~/.beads-planning` are equal
  before and after a real-bd session (metadata only; no file contents read).

## 4. Residual limits

- **limit:** `sandbox-exec` is deprecated by Apple yet functional on this host; confinement is
  only as strong as Seatbelt. The profile is `allow default` minus the three denials above:
  reads outside the real home (system libraries, `/opt/homebrew`, `/private/tmp`) remain allowed,
  and IPC/mach services are not restricted.
- **limit:** silently swallowed denials are not observable from stderr; Seatbelt violation logs
  were not collected. A swallowed write attempt would still be blocked (enforced) but would be
  invisible as a behavioral difference.
- **limit:** the sentinel digest check excludes `~/.beads/eventsData` because the operator's own
  bd use changes it; that location is covered only by the kernel write denial.
- **limit:** macOS-only. On another OS `Sandbox.create` refuses (fails closed) instead of
  degrading.
- **limit:** server, shared-server and proxied-server modes are not exercised (they need
  network/sockets, which the profile denies). Captures characterize **embedded** mode only.
- **limit:** `HOME`-relative behavior is captured with a fresh, empty home. Behavior that depends
  on pre-existing user config or `~/.beads/formulas` is out of scope for this baseline.

**Conclusion:** safe real-bd execution in disposable stores is available on this host with the
controls above. Issue 2.2 may proceed using only `Sandbox`; if any control fails at run time the
harness raises and the scenario is recorded as not run.
