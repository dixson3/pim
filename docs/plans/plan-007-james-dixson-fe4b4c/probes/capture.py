#!/usr/bin/env -S uv run --no-project --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Minimal isolated real-bd capture harness (plan-007 Issue 2.1).

Every bd process runs:
  * under macOS `sandbox-exec` with a profile that DENIES all network access, DENIES file
    writes outside the disposable sandbox root, and DENIES reads of the operator's real home
    (where every real beads store, config and repository on this host lives);
  * with an environment built from scratch (`env -i` semantics): an allowlist only, never an
    inherited variable, so no BEADS_*/BD_*/DOLT_* routing, socket or server setting leaks in;
  * with cwd inside the sandbox. Every call, including the first (`bd metrics off`, `bd init`),
    is already confined by the kernel profile and the scratch environment; after init,
    `bd where --json` must confirm the active database resolves inside the sandbox root before
    any further command runs.

The harness FAILS CLOSED: it refuses a sandbox base inside a git work tree or below any beads
marker, a pre-existing destination, any non-allowlisted extra variable, any argv not starting
with `bd`, a failed `bd init`, and a routing check that resolves outside the root. There is no
fallback to a real database.

This is capture tooling, not an emulator or conformance framework.
"""
from __future__ import annotations

import hashlib
import json
import os
import pwd
import shutil
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass, field
from pathlib import Path

MARKER = ".plan007-sandbox"
# From the passwd database, not $HOME: a parent with HOME overridden must not redirect the
# read-deny and the base check away from the operator's real home.
REAL_HOME = os.path.realpath(pwd.getpwuid(os.getuid()).pw_dir)
BEADS_MARKERS = (".beads", ".beads-planning", ".beads.gate.lock")
# Variables the harness itself sets. Nothing else ever reaches bd.
ALLOWED_EXTRA = {"BD_JSON_ENVELOPE", "BD_NO_DEP_TYPE_WARNING", "BEADS_MAX_ROWS"}
ROUTING_PREFIXES = ("BEADS_", "BD_", "DOLT_")


class IsolationError(RuntimeError):
    """A precondition for safe real-bd execution does not hold. Nothing was run against bd."""


class InitFailed(IsolationError):
    """`bd init` did not succeed; the sandbox is unusable and no mutation follows."""


def _within(path: str, root: str) -> bool:
    p, r = os.path.realpath(path), os.path.realpath(root)
    return p == r or p.startswith(r + os.sep)


def check_base(base: Path) -> Path:
    """Validate a sandbox base directory. Returns its realpath or raises IsolationError."""
    b = Path(os.path.realpath(base))
    if not b.is_dir():
        raise IsolationError(f"base is not a directory: {b}")
    if _within(str(b), REAL_HOME):
        raise IsolationError("base lies inside the operator home (real stores live there)")
    for anc in [b, *b.parents]:
        for m in BEADS_MARKERS:
            if (anc / m).exists():
                raise IsolationError(f"beads marker {m} found at ancestor {anc}")
        if (anc / ".git").exists():
            raise IsolationError(f"git marker found at ancestor {anc}")
    r = subprocess.run(["git", "-C", str(b), "rev-parse", "--show-toplevel"], capture_output=True, text=True)
    if r.returncode == 0:
        raise IsolationError(f"base is inside a git work tree: {r.stdout.strip()}")
    return b


def profile_text(root: str) -> str:
    return "\n".join([
        "(version 1)",
        "(allow default)",
        "(deny network*)",
        '(deny file-write* (subpath "/"))',
        f'(allow file-write* (subpath "{root}") (literal "/dev/null") (literal "/dev/tty")'
        ' (literal "/dev/dtracehelper") (regex #"^/dev/fd/"))',
        f'(deny file-read* (subpath "{REAL_HOME}"))',
        "",
    ])


@dataclass
class Call:
    argv: list[str]
    exit: int
    stdout: str
    stderr: str
    seconds: float
    label: str = ""

    def json(self):
        try:
            return json.loads(self.stdout)
        except json.JSONDecodeError:
            return None


@dataclass
class Sandbox:
    root: Path
    bd: str
    calls: list[Call] = field(default_factory=list)
    profile: Path | None = None

    # ---------------------------------------------------------------- construction
    @classmethod
    def create(cls, base: Path | None = None, name: str = "fx", bd: str | None = None) -> "Sandbox":
        if sys.platform != "darwin" or not shutil.which("sandbox-exec"):
            raise IsolationError("sandbox-exec unavailable: confinement cannot be enforced")
        bd_path = os.path.realpath(bd or shutil.which("bd") or "")
        if not bd_path or not os.access(bd_path, os.X_OK):
            raise IsolationError("bd binary not found")
        b = check_base(base or Path(tempfile.gettempdir()))
        root = Path(tempfile.mkdtemp(prefix=f"plan007-{name}-", dir=b))
        root = Path(os.path.realpath(root))
        if any(root.iterdir()):
            raise IsolationError("destination not empty")
        (root / MARKER).write_text(json.dumps({"created": time.time(), "name": name}))
        for d in ("home", "tmp", "xdg/config", "xdg/cache", "xdg/data", "xdg/state", "work", "out"):
            (root / d).mkdir(parents=True)
        sb = cls(root=root, bd=bd_path)
        sb.profile = root / "profile.sb"
        sb.profile.write_text(profile_text(str(root)))
        return sb

    @classmethod
    def create_at(cls, dest: Path, bd: str | None = None) -> "Sandbox":
        """Use an explicit destination: it must not exist (negative-control entry point)."""
        if dest.exists():
            raise IsolationError(f"destination already exists: {dest}")
        check_base(dest.parent)
        dest.mkdir()
        sb = cls.__new__(cls)
        Sandbox.__init__(sb, root=Path(os.path.realpath(dest)), bd=os.path.realpath(bd or shutil.which("bd") or ""))
        (sb.root / MARKER).write_text("{}")
        for d in ("home", "tmp", "xdg/config", "xdg/cache", "xdg/data", "xdg/state", "work", "out"):
            (sb.root / d).mkdir(parents=True)
        sb.profile = sb.root / "profile.sb"
        sb.profile.write_text(profile_text(str(sb.root)))
        return sb

    # ---------------------------------------------------------------- environment
    def env(self, extra: dict[str, str] | None = None) -> dict[str, str]:
        r = str(self.root)
        env = {
            "PATH": f"{os.path.dirname(self.bd)}:/usr/bin:/bin",
            "HOME": f"{r}/home", "TMPDIR": f"{r}/tmp",
            "XDG_CONFIG_HOME": f"{r}/xdg/config", "XDG_CACHE_HOME": f"{r}/xdg/cache",
            "XDG_DATA_HOME": f"{r}/xdg/data", "XDG_STATE_HOME": f"{r}/xdg/state",
            "LANG": "C", "LC_ALL": "C", "TZ": "UTC",
            "BD_NON_INTERACTIVE": "1", "BEADS_ACTOR": "plan007-fixture",
            "GIT_CONFIG_NOSYSTEM": "1", "GIT_AUTHOR_NAME": "fixture", "GIT_AUTHOR_EMAIL": "fixture@invalid",
            "GIT_COMMITTER_NAME": "fixture", "GIT_COMMITTER_EMAIL": "fixture@invalid",
        }
        for k, v in (extra or {}).items():
            if k not in ALLOWED_EXTRA:
                raise IsolationError(f"refusing non-allowlisted variable {k}")
            if "/" in v and not _within(v, r):
                raise IsolationError(f"refusing {k}: path outside sandbox")
            env[k] = v
        return env

    @staticmethod
    def inherited_routing_names() -> list[str]:
        """Names (never values) of routing variables present in the parent environment."""
        return sorted(k for k in os.environ if k.startswith(ROUTING_PREFIXES))

    # ---------------------------------------------------------------- execution
    def _exec(self, argv: list[str], cwd: Path, stdin: str | None, timeout: int, extra=None) -> subprocess.CompletedProcess:
        if not _within(str(cwd), str(self.root)):
            raise IsolationError("cwd outside sandbox")
        e = self.env(extra)
        cmd = ["/usr/bin/sandbox-exec", "-f", str(self.profile), "/usr/bin/env", "-i",
               *[f"{k}={v}" for k, v in e.items()], *argv]
        return subprocess.run(cmd, cwd=cwd, input=stdin, capture_output=True, text=True, timeout=timeout, env={})

    def run(self, args: list[str], *, workdir: str = "fx", stdin: str | None = None, timeout: int = 120,
            label: str = "", extra: dict[str, str] | None = None) -> Call:
        """Run `bd <args>` confined. args must NOT include the program name."""
        if args and args[0] in ("bd", self.bd):
            raise IsolationError("pass bd arguments only; the program is fixed")
        cwd = self.root / "work" / workdir
        cwd.mkdir(parents=True, exist_ok=True)
        t = time.monotonic()
        p = self._exec([self.bd, *args], cwd, stdin, timeout, extra)
        c = Call(["bd", *args], p.returncode, p.stdout, p.stderr, round(time.monotonic() - t, 3), label)
        self.calls.append(c)
        return c

    def probe_raw(self, argv: list[str], cwd: Path | None = None, timeout: int = 30) -> subprocess.CompletedProcess:
        """Run a fixed system tool under the same profile (confinement self-test only)."""
        allowed = {"/usr/bin/touch", "/bin/ls", "/usr/bin/nc", "/bin/cat", "/usr/bin/true"}
        if argv[0] not in allowed:
            raise IsolationError(f"probe_raw refuses {argv[0]}")
        return self._exec(argv, cwd or self.root / "work", None, timeout)

    # ---------------------------------------------------------------- lifecycle
    def verify_routing(self, workdir: str = "fx") -> dict:
        c = self.run(["where", "--json"], workdir=workdir, label="routing-check")
        info = c.json()
        if c.exit != 0 or not isinstance(info, dict):
            raise IsolationError(f"bd where failed (exit {c.exit})")
        for k in ("path", "database_path"):
            if k not in info or not _within(info[k], str(self.root)):
                raise IsolationError(f"bd routing resolves outside sandbox: {k}")
        return info

    def init(self, prefix: str = "fx", workdir: str = "fx") -> dict:
        self.run(["metrics", "off"], workdir=workdir, label="telemetry-off")
        c = self.run(["init", "-q", "--non-interactive", "--skip-hooks", "--skip-agents", "-p", prefix],
                     workdir=workdir, label="init")
        if c.exit != 0:
            raise InitFailed(f"bd init exit {c.exit}")
        return self.verify_routing(workdir)

    def state(self, workdir: str = "fx", label: str = "state") -> list[dict] | None:
        """Graph state via `bd export` to a sandbox file (issues + dependencies + labels)."""
        out = self.root / "out" / f"{label}-{len(self.calls)}.jsonl"
        c = self.run(["export", "-o", str(out)], workdir=workdir, label=f"{label}:export")
        if c.exit != 0 or not out.exists():
            return None
        return [json.loads(ln) for ln in out.read_text().splitlines() if ln.strip()]

    def fs_listing(self) -> list[str]:
        return sorted(str(p.relative_to(self.root)) for p in self.root.rglob("*"))

    def normalize(self, text: str) -> str:
        return text.replace(str(self.root), "<SANDBOX>")

    def cleanup(self) -> None:
        if not (self.root / MARKER).exists():
            raise IsolationError("refusing to remove a directory this harness did not create")
        if _within(str(self.root), REAL_HOME):
            raise IsolationError("refusing to remove anything inside the operator home")
        shutil.rmtree(self.root)


def sentinel_stats(paths: list[str]) -> dict:
    """Metadata-only observation of out-of-sandbox locations (never file contents)."""
    out = {}
    for p in paths:
        P = Path(os.path.expanduser(p))
        if not P.exists():
            out[p] = None
            continue
        entries = []
        for f in sorted(P.rglob("*")) if P.is_dir() else [P]:
            try:
                st = f.stat()
                entries.append(f"{f.relative_to(P) if P.is_dir() else f.name}|{st.st_size}|{st.st_mtime_ns}")
            except OSError:
                continue
        out[p] = hashlib.sha256("\n".join(entries).encode()).hexdigest()
    return out


if __name__ == "__main__":  # smoke: create, init, where, cleanup
    sb = Sandbox.create()
    try:
        print(json.dumps({"routing": {k: sb.normalize(v) if isinstance(v, str) else v for k, v in sb.init().items()}}))
    finally:
        sb.cleanup()
