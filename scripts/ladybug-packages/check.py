# /// script
# requires-python = ">=3.10"
# dependencies = []
# ///
"""Installed-package concurrency and distribution check (plan
`ladybugdb-option-b`, step `bindings-packages`). Entry point:
`bash scripts/check-ladybug-packages.sh` (see there for options).

Builds the local packages (`package.py`), installs them into isolated
environments (an npm project, a uv virtualenv, an extracted CLI tarball)
and runs real client processes against real per-store owners:

1. refusals before anything is built: unsupported / cross targets;
2. installed artifact identity: installed files == packaged artifacts ==
   platform-native manifest; `nativeIdentity()` / `native_identity()` from
   the installed packages report the pinned engine, the installed library
   path + SHA-256 and a verified bundled owner; the CLI reports the same
   owner identity; native linkage is self-contained (macOS) or limited to
   the recorded system sonames (Linux); npm / uv refuse the package for
   another platform;
3. one store, many clients: Node and Python clients and the CLI share one
   owner (auto-started from the installed Node package's bundled owner, not
   PATH); every client reads the others' committed writes without
   reopening; 2 Node + 2 Python + 1 CLI writer run concurrently; every
   event carries its own session's replica and actor; low-level handles
   (`PimStore` / `Store`) join the same owner;
4. independent stores get independent owners;
5. errors: `not_found` / `invalid_args` envelopes, a legacy SQLite file
   refused unchanged, and missing / tampered / older bundled owners
   refused (`owner_unavailable` / `owner_mismatch`) without creating
   stores, even while a live owner serves the store;
6. process lifecycle: owners outlive their clients, are reused, stop in
   order (`pim owner stop`), leave no processes behind; decoy `pim` and
   `pim-owner` executables placed first on PATH are never run.

Writes `installed-package-evidence.json` (+ a copy of the platform-native
manifest) to the evidence directory; exits non-zero if any check fails.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import platform
import re
import shutil
import signal
import subprocess
import sys
import tarfile
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
LOCK = json.loads((ROOT / "crates/pim-ladybug/native/ladybug-native.lock.json").read_text())

RESULTS: list[dict] = []
# PIM_CHECK_NO_UV=1: use the system Python (venv + pip) instead of uv, e.g.
# under qemu-user emulation where uv itself crashes (linux-container.sh).
NO_UV = os.environ.get("PIM_CHECK_NO_UV") == "1"


def log(msg: str) -> None:
    print(f"check: {msg}", file=sys.stderr, flush=True)


def record(name: str, ok: bool, **details) -> bool:
    RESULTS.append({"check": name, "pass": bool(ok), **details})
    log(f"{'PASS' if ok else 'FAIL'} {name}" + ("" if ok else f" {json.dumps(details)[:2000]}"))
    return ok


def sha256(p: Path) -> str:
    h = hashlib.sha256()
    with p.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def host_target() -> str:
    known = {("Darwin", "arm64"): "aarch64-apple-darwin", ("Linux", "x86_64"): "x86_64-unknown-linux-gnu"}
    t = known.get((platform.system(), platform.machine()))
    if t:
        return t
    out = subprocess.run(["rustc", "-vV"], cwd=ROOT, check=True, text=True, capture_output=True).stdout
    return next(ln.split(": ", 1)[1] for ln in out.splitlines() if ln.startswith("host: "))


class Env:
    """The isolated test environment."""

    def __init__(self, base: Path, pkgs: Path, target: str) -> None:
        self.base = base
        self.pkgs = pkgs
        self.target = target
        self.manifest = json.loads((pkgs / "platform-native-manifest.json").read_text())
        self.rt, self.st = base / "rt", base / "st"
        for d in (self.rt, self.st):
            d.mkdir(mode=0o700)
        self.decoy = base / "decoy"
        self.decoy.mkdir()
        self.mark = base / "decoy-was-run"
        for name in ("pim", "pim-owner"):
            p = self.decoy / name
            p.write_text(f"#!/bin/sh\necho \"$0 $*\" >> '{self.mark}'\nexit 99\n")
            p.chmod(0o755)
        env = {k: v for k, v in os.environ.items() if not k.startswith(("PIM_", "NAPI_RS", "PYTHON", "NODE_", "VIRTUAL_ENV"))}
        env["PIM_OWNER_RUNTIME_DIR"] = str(self.rt)
        env["PIM_OWNER_STATE_DIR"] = str(self.st)
        env["PATH"] = f"{self.decoy}{os.pathsep}{env.get('PATH', '')}"
        self.env = env
        self.node_env = base / "node-env"
        self.py_env = base / "py-env"
        self.cli_dir = base / "cli"

    # ---- installs
    def pkg(self, kind: str) -> Path:
        (p,) = [self.pkgs / x["file"] for x in self.manifest["packages"] if x["kind"] == kind]
        return p

    def install_node(self, where: Path) -> Path:
        where.mkdir()
        (where / "package.json").write_text(json.dumps({"name": "pim-check-env", "private": True, "version": "0.0.0"}))
        r = sh(["npm", "install", "--no-audit", "--no-fund", "--prefer-offline", str(self.pkg("node"))], cwd=where, env=self.env)
        if r.returncode != 0:
            raise SystemExit(f"npm install failed: {r.stderr}")
        shutil.copy2(HERE / "client.js", where / "client.js")
        return where / "node_modules" / "@dixson3" / "pim-node"

    def install_py(self, where: Path) -> Path:
        if NO_UV:
            r = sh([sys.executable, "-m", "venv", str(where)], env=self.env)
            if r.returncode == 0:
                r = sh([str(where / "bin" / "python"), "-m", "pip", "install", "-q", str(self.pkg("python"))], env=self.env)
            if r.returncode != 0:
                raise SystemExit(f"venv/pip install failed: {r.stdout}{r.stderr}")
            shutil.copy2(HERE / "client.py", where / "client.py")
            out = sh([str(where / "bin" / "python"), "-I", "-c", "import pim, os; print(os.path.dirname(pim.__file__))"], env=self.env)
            return Path(out.stdout.strip())
        r = sh(["uv", "venv", "--python", "3.12", str(where)], env=self.env)
        if r.returncode != 0:
            raise SystemExit(f"uv venv failed: {r.stderr}")
        r = sh(["uv", "pip", "install", "--python", str(where / "bin" / "python"), str(self.pkg("python"))], env=self.env)
        if r.returncode != 0:
            raise SystemExit(f"uv pip install failed: {r.stderr}")
        shutil.copy2(HERE / "client.py", where / "client.py")
        out = sh([str(where / "bin" / "python"), "-I", "-c", "import pim, os; print(os.path.dirname(pim.__file__))"], env=self.env)
        return Path(out.stdout.strip())

    def install_cli(self) -> Path:
        with tarfile.open(self.pkg("cli")) as t:
            t.extractall(self.cli_dir, filter="data")
        return self.cli_dir / "pim-cli" / "bin" / "pim"

    # ---- clients
    def node(self, spec: dict, env_dir: Path | None = None) -> subprocess.Popen:
        d = env_dir or self.node_env
        return subprocess.Popen(
            ["node", str(d / "client.js"), json.dumps(spec)], cwd=d, env=self.env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True
        )

    def py(self, spec: dict, env_dir: Path | None = None) -> subprocess.Popen:
        d = env_dir or self.py_env
        return subprocess.Popen(
            [str(d / "bin" / "python"), "-I", str(d / "client.py"), json.dumps(spec)],
            cwd=self.base,
            env=self.env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )

    def cli(self, *args: str, actor: str = "cli", timeout: int = 120) -> dict:
        env = dict(self.env, PIM_ACTOR=actor)
        r = sh([str(self.pim), "--json", *args], env=env, cwd=self.base, timeout=timeout)
        try:
            return json.loads(r.stdout.strip().splitlines()[-1])
        except Exception:  # noqa: BLE001
            return {"ok": False, "error": {"code": "unparsable", "message": r.stdout + r.stderr}}


def sh(cmd: list[str], **kw) -> subprocess.CompletedProcess:
    kw.setdefault("timeout", 600)
    return subprocess.run(cmd, text=True, capture_output=True, **kw)


def finish(p: subprocess.Popen, timeout: int = 300) -> list[dict]:
    try:
        out, err = p.communicate(timeout=timeout)
    except subprocess.TimeoutExpired:
        p.kill()
        out, err = p.communicate()
        return [{"ok": False, "error": {"code": "client_timeout", "message": err[-2000:]}}]
    lines = [json.loads(ln) for ln in out.splitlines() if ln.strip()]
    if p.returncode != 0:
        lines.append({"ok": False, "error": {"code": "client_exit", "message": f"exit {p.returncode}: {err[-2000:]}"}})
    return lines


def ok_all(lines: list[dict]) -> bool:
    return bool(lines) and all(ln.get("ok") for ln in lines)


def owner_status(env: Env, store: Path) -> dict:
    return env.cli("owner", "status", "--store-dir", str(store))


def owner_pid(env: Env, store: Path) -> int | None:
    s = owner_status(env, store)
    o = (s.get("data") or {}).get("owner") if s.get("ok") else None
    return o.get("pid") if o else None


def proc_args(pid: int) -> str:
    r = sh(["ps", "-o", "args=", "-p", str(pid)])
    return r.stdout.strip()


def alive(pid: int) -> bool:
    try:
        os.kill(pid, 0)
        return True
    except ProcessLookupError:
        return False
    except PermissionError:
        return True


def wait_dead(pid: int, secs: float = 20) -> bool:
    end = time.time() + secs
    while time.time() < end:
        if not alive(pid):
            return True
        time.sleep(0.05)
    return not alive(pid)


def comments_of(node: dict) -> list[dict]:
    return node.get("comments") or []


# ---- checks ------------------------------------------------------------------------------------------


def check_refusals_before_build(target: str) -> None:
    for bad in ["x86_64-pc-windows-msvc", "aarch64-unknown-linux-gnu"]:
        r = sh([sys.executable, str(HERE / "package.py"), "--target", bad, "--out", "/nonexistent/never"])
        msg = r.stdout.strip()
        record(
            f"refuse-unsupported-target:{bad}",
            r.returncode == 3 and "unsupported platform" in msg and bad in msg,
            exit=r.returncode,
            output=msg,
        )
    other = "x86_64-unknown-linux-gnu" if target == "aarch64-apple-darwin" else "aarch64-apple-darwin"
    r = sh([sys.executable, str(HERE / "package.py"), "--target", other, "--out", "/nonexistent/never"])
    record(f"refuse-cross-target:{other}", r.returncode == 3 and "cross packaging" in r.stdout, exit=r.returncode, output=r.stdout.strip())


def check_identity(env: Env, node_pkg: Path, py_pkg: Path) -> dict:
    m = env.manifest
    by = {(a["package"], a["member"]): a for a in m["artifacts"]}
    plat = {"aarch64-apple-darwin": "darwin-arm64", "x86_64-unknown-linux-gnu": "linux-x64-gnu"}[env.target]
    addon = node_pkg / f"pim.{plat}.node"
    (ext,) = py_pkg.glob("_native*.so")
    pairs = [
        ("node-addon", addon, by[("node", addon.name)]),
        ("node-owner", node_pkg / "pim-owner", by[("node", "pim-owner")]),
        ("python-extension", ext, by[("python", f"pim/{ext.name}")]),
        ("python-owner", py_pkg / "pim-owner", by[("python", "pim/pim-owner")]),
        ("cli", env.pim, by[("cli", "pim-cli/bin/pim")]),
    ]
    for name, path, art in pairs:
        record(f"installed-artifact-sha256:{name}", path.is_file() and sha256(path) == art["sha256"], path=str(path), sha256=art["sha256"])
    for name, path, _ in pairs:
        record(f"installed-artifact-executable:{name}", os.access(path, os.X_OK) or name.endswith(("addon", "extension")), path=str(path))
    for k in ("node", "python", "cli"):
        p = env.pkg(k)
        exp = next(x for x in m["packages"] if x["kind"] == k)
        record(f"package-file-sha256:{k}", sha256(p) == exp["sha256"], file=p.name)

    # Native linkage of the installed files.
    installed = [p for _, p, _ in pairs] + [p for p in list(node_pkg.glob("*.dylib")) + list(py_pkg.glob("*.dylib"))]
    linkage = {}
    for p in installed:
        if sys.platform == "darwin":
            out = sh(["otool", "-L", str(p)]).stdout.splitlines()[1:]
            deps = [ln.strip().split(" (", 1)[0] for ln in out if ln.strip()]
            ident = sh(["otool", "-D", str(p)]).stdout.splitlines()[1:]
            deps = [d for d in deps if d not in [i.strip() for i in ident]]
            foreign = [d for d in deps if not d.startswith(("/usr/lib/", "/System/", "@loader_path/"))]
        else:
            out = sh(["readelf", "-d", str(p)]).stdout
            deps = re.findall(r"\(NEEDED\)\s+Shared library: \[([^\]]+)\]", out)
            allowed = re.compile(r"^(libc|libm|libdl|libpthread|librt|libgcc_s|libstdc\+\+|ld-linux-x86-64|libssl|libcrypto)\.so")
            foreign = [d for d in deps if not allowed.match(d)]
        linkage[str(p)] = deps
        record(f"native-linkage:{p.name}@{p.parent.name}", not foreign, dependencies=deps, foreign=foreign)

    expected_owner = m["owner_identity"]
    cli_id = env.cli("owner", "identity")
    record("cli-owner-identity", cli_id.get("ok") and cli_id["data"] == expected_owner, reported=cli_id)

    reports = {}
    for lang, proc, pkgdir, lib in (
        ("node", env.node({"ops": [{"op": "identity"}]}), node_pkg, addon),
        ("python", env.py({"ops": [{"op": "identity"}]}), py_pkg, ext),
    ):
        lines = finish(proc)
        rep = lines[-1].get("data") if lines and lines[-1].get("ok") else None
        reports[lang] = rep
        good = bool(rep) and (
            rep["native"]["library_source"] == LOCK["library_source"]
            and rep["native"]["storage_version"] == LOCK["storage_version"]
            and rep["native_verified"] is True
            and Path(rep["library"]).resolve() == lib.resolve()
            and rep["library_sha256"] == sha256(lib)
            and rep["owner"]["ok"] is True
            and Path(rep["owner"]["path"]).resolve() == (pkgdir / "pim-owner").resolve()
            and rep["owner"]["sha256"] == sha256(pkgdir / "pim-owner")
            and rep["owner"]["identity"] == expected_owner
            and rep["expected_owner"] == expected_owner
            and env.target in rep["supported_owner_targets"]
        )
        record(f"binding-native-identity:{lang}", good, report=rep or lines)
    return {"linkage": linkage, "binding_reports": reports, "cli_identity": cli_id.get("data")}


def check_platform_refusal(env: Env, node_pkg: Path) -> None:
    host_os, host_cpu = ("darwin", "arm64") if sys.platform == "darwin" else ("linux", "x64")
    other_os, other_cpu = ("linux", "x64") if sys.platform == "darwin" else ("darwin", "arm64")
    pj = json.loads((node_pkg / "package.json").read_text())
    record("npm-package-declares-platform", pj.get("os") == [host_os] and pj.get("cpu") == [host_cpu], os=pj.get("os"), cpu=pj.get("cpu"))
    # npm enforces os/cpu for a direct install: the same package rebuilt for
    # the other platform (only the declaration changed) is refused here.
    d = env.base / "node-wrong-platform"
    (d / "src").mkdir(parents=True)
    with tarfile.open(env.pkg("node")) as t:
        t.extractall(d / "src", filter="data")
    pkgsrc = d / "src" / "package"
    pj["os"], pj["cpu"] = [other_os], [other_cpu]
    (pkgsrc / "package.json").write_text(json.dumps(pj))
    r = sh(["npm", "pack", "--pack-destination", str(d)], cwd=pkgsrc, env=env.env)
    (tgz,) = d.glob("*.tgz")
    proj = d / "proj"
    proj.mkdir()
    (proj / "package.json").write_text(json.dumps({"name": "x", "private": True, "version": "0.0.0"}))
    r = sh(["npm", "install", "--no-audit", "--no-fund", str(tgz)], cwd=proj, env=env.env)
    record("npm-refuses-other-platform", r.returncode != 0 and "EBADPLATFORM" in (r.stdout + r.stderr), exit=r.returncode, tail=(r.stdout + r.stderr)[-800:])
    other = "x86_64-unknown-linux-gnu" if sys.platform == "darwin" else "aarch64-apple-darwin"
    if NO_UV:
        plat = "macosx_14_0_arm64" if sys.platform != "darwin" else "manylinux_2_28_x86_64"
        r = sh(
            [str(env.py_env / "bin" / "python"), "-m", "pip", "install", "--dry-run", "--no-deps", "--only-binary=:all:",
             "--platform", plat, "--target", str(env.base / "pip-wrong-platform"), str(env.pkg("python"))],
            env=env.env,
        )
        record("pip-refuses-other-platform", r.returncode != 0 and "not a supported wheel" in (r.stdout + r.stderr), exit=r.returncode, tail=(r.stdout + r.stderr)[-800:])
        return
    r = sh(
        ["uv", "pip", "install", "--dry-run", "--python", str(env.py_env / "bin" / "python"), "--python-platform", other, str(env.pkg("python"))],
        env=env.env,
    )
    record("uv-refuses-other-platform", r.returncode != 0, exit=r.returncode, tail=(r.stdout + r.stderr)[-800:])


def check_one_store(env: Env, node_pkg: Path) -> dict:
    s1 = env.base / "s1"
    proj = env.base / "proj"
    proj.mkdir()
    store = f"ladybug:{s1}"

    def nopts(actor: str, create: bool = False) -> dict:
        return {"actor": actor, "replica": actor, "cwd": str(proj), "create": create}

    def popts(actor: str, create: bool = False) -> dict:
        return {"actor": actor, "replica": actor, "cwd": str(proj), "create": create}

    # Node client 0 creates the store (auto-starting the bundled owner) and binds the app.
    lines = finish(
        env.node(
            {
                "store": store,
                "ns": "work",
                "opts": nopts("node-0", True),
                "ops": [{"op": "init", "dir": str(proj), "app": "issue"}, {"op": "run", "command": "create", "args": {"title": "shared"}}],
            }
        )
    )
    record("node-create-store-and-init", ok_all(lines), lines=lines)
    id0 = lines[-1]["data"]["node"]["id"] if ok_all(lines) else None
    pid = owner_pid(env, s1)
    args = proc_args(pid) if pid else ""
    owner_exe = (node_pkg / "pim-owner").resolve()
    # Under binfmt qemu-user emulation `ps` shows the interpreter first
    # (`/usr/bin/qemu-x86_64-static <exe> <argv0> ...`); strip it.
    words = args.split()
    emulated = bool(words) and re.match(r".*/qemu-[a-z0-9_]+(-static)?$", words[0]) is not None
    if emulated:
        words = words[2:]
    record(
        "owner-auto-started-from-installed-node-package",
        bool(pid) and alive(pid) and bool(words) and words[0] in (str(owner_exe), str(node_pkg / "pim-owner")) and "serve" in words,
        pid=pid,
        args=args,
        emulated=emulated,
        expected_exe=str(owner_exe),
    )

    # Python reads it immediately (owner-coherent), then comments.
    lines = finish(
        env.py(
            {
                "store": store,
                "ns": "work",
                "opts": popts("py-0"),
                "ops": [{"op": "verb", "name": "node_show", "args": {"id": id0}}, {"op": "verb", "name": "comment", "args": {"id": id0, "text": "py-0 saw it"}}],
            }
        )
    )
    record("python-reads-node-write", ok_all(lines) and lines[1]["data"]["node"]["props"]["title"] == "shared", lines=lines)

    # The CLI sees the Python comment, and comments itself.
    show = env.cli("--store", store, "--namespace", "work", "--replica", "cli-0", "node", "show", id0, actor="cli-0")
    record("cli-reads-python-write", show.get("ok") and "py-0 saw it" in json.dumps(show), out=show)
    c = env.cli("--store", store, "--namespace", "work", "--replica", "cli-0", "comment", id0, "cli-0 was here", actor="cli-0")
    record("cli-writes", c.get("ok"), out=c)
    lines = finish(env.node({"store": store, "ns": "work", "opts": nopts("node-0"), "ops": [{"op": "verb", "name": "node_show", "args": {"id": id0}}]}))
    record("node-reads-cli-write", ok_all(lines) and "cli-0 was here" in json.dumps(lines), lines=lines)

    # Concurrent writers: 2 Node + 2 Python processes + a CLI loop.
    n = 12
    procs = []
    for i in (1, 2):
        procs.append(
            (
                f"node-{i}",
                env.node(
                    {
                        "store": store,
                        "ns": "work",
                        "opts": nopts(f"node-{i}"),
                        "ops": [
                            {"op": "loop_create", "n": n, "prefix": f"node-{i}"},
                            {"op": "verb", "name": "comment", "args": {"id": id0, "text": f"done node-{i}"}},
                        ],
                    }
                ),
            )
        )
        procs.append(
            (
                f"py-{i}",
                env.py(
                    {
                        "store": store,
                        "ns": "work",
                        "opts": popts(f"py-{i}"),
                        "ops": [
                            {"op": "loop_create", "n": n, "prefix": f"py-{i}"},
                            {"op": "verb", "name": "comment", "args": {"id": id0, "text": f"done py-{i}"}},
                        ],
                    }
                ),
            )
        )
    cli_ids = []
    cli_ok = True
    for k in range(4):
        r = env.cli("--store", store, "--namespace", "work", "--replica", "cli-1", "create", f"cli-1-{k}", actor="cli-1")
        cli_ok &= bool(r.get("ok"))
        if r.get("ok"):
            cli_ids.append(r["data"]["node"]["id"])
    r = env.cli("--store", store, "--namespace", "work", "--replica", "cli-1", "comment", id0, "done cli-1", actor="cli-1")
    cli_ok &= bool(r.get("ok"))
    created = {}
    conc_ok = cli_ok
    for name, p in procs:
        lines = finish(p)
        good = ok_all(lines) and len(lines[1]["data"]["ids"]) == n
        conc_ok &= good
        if good:
            created[name] = lines[1]["data"]["ids"]
        else:
            record(f"concurrent-client:{name}", False, lines=lines)
    created["cli-1"] = cli_ids
    all_ids = [i for ids in created.values() for i in ids]
    record("concurrent-writers-complete", conc_ok, counts={k: len(v) for k, v in created.items()})
    record("concurrent-ids-unique", len(all_ids) == len(set(all_ids)) == 4 * n + 4, total=len(all_ids))

    # A fresh reader sees every committed write and every session's identity.
    lines = finish(
        env.py(
            {
                "store": store,
                "ns": "work",
                "opts": popts("py-reader"),
                "ops": [{"op": "verb", "name": "node_list", "args": {"kind": "task"}}, {"op": "verb", "name": "node_show", "args": {"id": id0}}],
            }
        )
    )
    listed = set()
    node0 = {}
    if ok_all(lines):
        listed = {x["id"] for x in lines[1]["data"]["nodes"]} if "nodes" in lines[1]["data"] else set(re.findall(r'"id": "([0-9a-f]{64})"', json.dumps(lines[1]["data"])))
        node0 = lines[2]["data"]["node"]
    record("reader-sees-all-writes", set(all_ids) | {id0} <= listed, missing=sorted(set(all_ids) - listed)[:5], listed=len(listed))
    seen = {(c.get("by"), c["stamp"]["replica"]) for c in comments_of(node0)}
    want = {(a, a) for a in ["py-0", "cli-0", "node-1", "node-2", "py-1", "py-2", "cli-1"]}
    record("per-session-identities", want <= seen, seen=sorted(map(list, seen)), want=sorted(map(list, want)))

    # Low-level handles join the same owner (default namespace `local`).
    lines = finish(env.node({"low": {"path": str(s1), "replica": "node-low"}, "ops": [{"op": "low_create", "kind": "note", "props": {"title": "low"}}]}))
    low_id = lines[-1]["data"] if ok_all(lines) else None
    lines2 = finish(env.py({"low": {"path": str(s1), "replica": "py-low"}, "ops": [{"op": "low_get", "id": low_id}]}))
    record(
        "low-level-handles-share-the-owner",
        ok_all(lines) and lines[0]["data"]["backend"] == "ladybug" and ok_all(lines2) and lines2[1]["data"]["props"]["title"] == "low",
        node=lines,
        python=lines2,
    )

    # Errors keep their envelopes.
    bogus = "0" * 64
    ln = finish(env.node({"store": store, "ns": "work", "opts": nopts("node-e"), "ops": [{"op": "verb", "name": "node_show", "args": {"id": bogus}}, {"op": "run", "command": "no-such-command"}]}))
    lp = finish(env.py({"store": store, "ns": "work", "opts": popts("py-e"), "ops": [{"op": "verb", "name": "node_show", "args": {"id": bogus}}, {"op": "verb", "name": "no_such_verb"}]}))
    codes = [x.get("error", {}).get("code") for x in ln[1:] + lp[1:]]
    record("error-envelopes", codes == ["not_found", "invalid_args", "not_found", "invalid_args"], codes=codes, node=ln, python=lp)

    record("one-owner-served-every-client", owner_pid(env, s1) == pid and alive(pid), pid=pid, now=owner_pid(env, s1))
    return {"store": str(s1), "owner_pid": pid, "owner_args": args, "created": {k: len(v) for k, v in created.items()}, "id0": id0}


def check_independent_stores(env: Env, s1_pid: int) -> dict:
    s2, s3 = env.base / "s2", env.base / "s3"
    pn = env.node({"store": f"ladybug:{s2}", "ns": "w2", "opts": {"actor": "n2", "replica": "n2", "create": True}, "ops": [{"op": "verb", "name": "node_create", "args": {"kind": "task", "prop-str": ["title=in-s2"]}}]})
    pp = env.py({"store": f"ladybug:{s3}", "ns": "w3", "opts": {"actor": "p3", "replica": "p3", "create": True}, "ops": [{"op": "verb", "name": "node_create", "args": {"kind": "task", "prop-str": ["title=in-s3"]}}]})
    ln, lp = finish(pn), finish(pp)
    record("independent-stores-open-concurrently", ok_all(ln) and ok_all(lp), node=ln, python=lp)
    p2, p3 = owner_pid(env, s2), owner_pid(env, s3)
    record("independent-owners", bool(p2 and p3) and len({p2, p3, s1_pid}) == 3, pids=[s1_pid, p2, p3])
    sid = ln[-1]["data"]["node"]["id"] if ok_all(ln) else "0" * 64
    lx = finish(env.py({"store": f"ladybug:{s3}", "ns": "w2", "opts": {"actor": "p3", "replica": "p3"}, "ops": [{"op": "verb", "name": "node_show", "args": {"id": sid}}]}))
    record("independent-stores-do-not-share-state", len(lx) == 2 and lx[1].get("error", {}).get("code") == "not_found", lines=lx)
    return {"stores": [str(s2), str(s3)], "owner_pids": [p2, p3]}


def check_journal_receipts(env: Env) -> dict:
    """Journal authority through the installed clients: the default store is a
    journal-authority store; every committed command reports its durable
    receipt (`command`) naming exactly the authority head, checked against the
    authority ref read independently from the store's private Git journal;
    reads report no receipt; errors keep structured details and exit codes."""
    s4 = env.base / "s4"
    ref = s4 / "journal" / "refs" / "pim" / "authority"

    def authority() -> str:
        return ref.read_text().strip() if ref.is_file() else ""

    create = lambda t: {"op": "verb", "name": "node_create", "args": {"kind": "task", "prop-str": [f"title={t}"]}}
    ln = finish(env.node({"store": f"ladybug:{s4}", "ns": "w4", "opts": {"actor": "n4", "replica": "n4", "create": True}, "ops": [create("node-receipt")]}))
    record("journal-default-store-format", (s4 / "pim-journal-store.json").is_file() and not (s4 / "pim-store.json").exists(), files=sorted(p.name for p in s4.iterdir()) if s4.exists() else None)
    nc = ln[-1].get("command") if ok_all(ln) else None
    head_after_node = authority()
    record("node-receipt-names-authority-head", bool(nc) and nc.get("status") == "committed_applied" and nc["head"]["id"] == head_after_node, line=ln[-1], authority=head_after_node)
    lp = finish(env.py({"store": f"ladybug:{s4}", "ns": "w4", "opts": {"actor": "p4", "replica": "p4"}, "ops": [create("py-receipt"), {"op": "verb", "name": "node_list", "args": {}}, {"op": "verb", "name": "node_show", "args": {"id": "f" * 64}}]}))
    head_after_py = authority()
    pc = lp[1].get("command") if len(lp) == 4 and lp[1].get("ok") else None
    record("python-receipt-names-authority-head", bool(pc) and bool(nc) and pc.get("status") == "committed_applied" and pc["head"]["id"] == head_after_py and pc["head"]["sequence"] == nc["head"]["sequence"] + 1, line=lp[1] if len(lp) > 1 else None, authority=head_after_py)
    record("python-read-has-no-receipt", len(lp) == 4 and lp[2].get("ok") and "command" not in lp[2] and authority() == head_after_py, line=lp[2] if len(lp) > 2 else None)
    err = lp[3].get("error", {}) if len(lp) == 4 else {}
    record("python-error-structured", err.get("code") == "not_found" and err.get("exitCode") == 3 and isinstance(err.get("details"), dict), error=err)
    cl = env.cli("--store", f"ladybug:{s4}", "--namespace", "w4", "node", "create", "--kind", "task", "--prop-str", "title=cli-receipt", actor="c4")
    cc = cl.get("command") if cl.get("ok") else None
    head_after_cli = authority()
    record("cli-receipt-names-authority-head", bool(cc) and bool(pc) and cc["head"]["id"] == head_after_cli and cc["head"]["sequence"] == pc["head"]["sequence"] + 1, envelope=cl, authority=head_after_cli)
    lr = finish(env.node({"store": f"ladybug:{s4}", "ns": "w4", "opts": {"actor": "n4", "replica": "n4"}, "ops": [{"op": "verb", "name": "node_show", "args": {"id": "f" * 64}}]}))
    nerr = lr[-1].get("error", {}) if lr else {}
    record("node-error-structured", nerr.get("code") == "not_found" and nerr.get("exitCode") == 3 and isinstance(nerr.get("details"), dict), error=nerr)
    return {"store": str(s4), "owner_pid": owner_pid(env, s4)}


def legacy_sqlite(env: Env) -> None:
    db = env.base / "legacy.db"
    # A pre-retirement SQLite journal (header magic). SQLite is retired:
    # no shipped package can create one, and every locator form refuses it.
    db.write_bytes(b"SQLite format 3\x00" + b"\x5a" * 4080)
    before = sha256(db)
    ls = finish(env.py({"low": {"path": f"sqlite:{db}"}, "ops": []}))
    ok = ls[0].get("error", {}).get("code") == "unsupported"
    ln = finish(env.node({"low": {"path": str(db)}, "ops": []}))
    lp = finish(env.py({"low": {"path": str(db)}, "ops": []}))
    lc = env.cli("--store", f"ladybug:{db}", "node", "list")
    lq = env.cli("--store", f"sqlite:{db}", "node", "list")
    codes = [
        ln[0].get("error", {}).get("code"),
        lp[0].get("error", {}).get("code"),
        (lc.get("error") or {}).get("code"),
        (lq.get("error") or {}).get("code"),
    ]
    record(
        "legacy-sqlite-refused-unchanged",
        ok and codes == ["unsupported"] * 4 and sha256(db) == before and "SQLite" in json.dumps([ln, lp, ls]),
        codes=codes,
        node=ln,
        python=lp,
        cli=lc,
    )


def broken_owner_variants(env: Env, node_pkg: Path, py_pkg: Path, live_store: Path) -> dict:
    """Copies of the installed environments with a missing / tampered /
    older owner, and an old manifest."""
    out = {}
    expected = env.manifest["owner_identity"]
    variants = {
        "missing": (["owner_unavailable", "missing"]),
        "no-manifest": (["owner_unavailable", "manifest"]),
        "tampered": (["owner_mismatch", "checksum"]),
        "older-owner": (["owner_mismatch", "owner version mismatch", "0.0.9"]),
        "old-manifest": (["owner_mismatch", "owner protocol"]),
    }
    for lang in ("node", "python"):
        for v, want in variants.items():
            if lang == "node":
                d = env.base / f"node-{v}"
                shutil.copytree(env.node_env, d, symlinks=True)
                pkgdir = d / "node_modules" / "@dixson3" / "pim-node"
            else:
                d = env.base / f"py-{v}"
                shutil.copytree(env.py_env, d, symlinks=True)
                rel = py_pkg.relative_to(env.py_env)
                pkgdir = d / rel
            exe, man = pkgdir / "pim-owner", pkgdir / "pim-owner.manifest.json"
            if v == "missing":
                exe.unlink()
            elif v == "no-manifest":
                man.unlink()
            elif v == "tampered":
                with exe.open("ab") as f:
                    f.write(b"\0tampered")
            elif v == "older-owner":
                old = dict(expected, pim_version="0.0.9")
                exe.write_text("#!/bin/sh\necho '" + json.dumps({"ok": True, "data": old}) + "'\n")
                exe.chmod(0o755)
                m = json.loads(man.read_text())
                m["sha256"] = sha256(exe)
                man.write_text(json.dumps(m))
            elif v == "old-manifest":
                m = json.loads(man.read_text())
                m["identity"]["protocol"] += 1
                man.write_text(json.dumps(m))
            fresh = env.base / f"never-{lang}-{v}"
            res = []
            for st, create in ((fresh, True), (live_store, False)):
                spec = {"store": f"ladybug:{st}", "ns": "work", "opts": {"actor": "x", "replica": "x", "create": create}, "ops": []}
                lines = finish(env.node(spec, d) if lang == "node" else env.py(spec, d))
                res.append(lines[0] if lines else {})
            msgs = [json.dumps(r) for r in res]
            good = all(not r.get("ok") for r in res) and all(all(w in m for w in want) for m in msgs) and not fresh.exists()
            record(f"bundled-owner-{v}:{lang}", good, results=res, want=want, created=fresh.exists())
            out[f"{lang}:{v}"] = res
    return out


def lifecycle(env: Env, stores: list[Path], pids: list[int]) -> dict:
    out = {}
    record("owners-outlive-their-clients", all(alive(p) for p in pids), pids=pids)
    for s, p in zip(stores, pids):
        r = env.cli("owner", "stop", "--store-dir", str(s))
        dead = wait_dead(p)
        st = owner_status(env, s)
        no_owner = st.get("ok") and not (st.get("data") or {}).get("owner")
        record(f"orderly-stop:{s.name}", r.get("ok") and r["data"].get("was_running") is True and dead and no_owner, stop=r, status=st, pid=p)
        out[s.name] = {"stop": r, "status_after": st}
    ps = sh(["ps", "-axo", "pid=,args="]).stdout
    left = [ln for ln in ps.splitlines() if str(env.base) in ln and "ps -axo" not in ln]
    record("no-leftover-owner-processes", not left, left=left)
    record("decoy-path-executables-never-run", not env.mark.exists(), marker=env.mark.read_text() if env.mark.exists() else None)
    return out


def emergency_stop(env: Env) -> None:
    ps = sh(["ps", "-axo", "pid=,args="]).stdout
    for ln in ps.splitlines():
        if str(env.base) in ln and " serve " in ln:
            pid = int(ln.split(None, 1)[0])
            try:
                os.kill(pid, signal.SIGTERM)
            except ProcessLookupError:
                pass


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--skip-build", action="store_true")
    ap.add_argument("--packages", type=Path)
    ap.add_argument("--evidence", type=Path)
    ap.add_argument("--keep", action="store_true", help="keep the temporary environment")
    a = ap.parse_args()

    target = host_target()
    pkgs = (a.packages or ROOT / "target" / "pim-packages" / target).resolve()
    evidence = (a.evidence or pkgs.parent / f"{target}-evidence").resolve()
    evidence.mkdir(parents=True, exist_ok=True)

    check_refusals_before_build(target)
    if not a.skip_build:
        r = subprocess.run(["uv", "run", "--no-project", str(HERE / "package.py"), "--out", str(pkgs)], cwd=ROOT, text=True, capture_output=True)
        (evidence / "package.log").write_text(r.stderr + r.stdout)
        if not record("build-packages", r.returncode == 0, tail=r.stderr[-1500:]):
            write(evidence, target, {})
            raise SystemExit(1)

    # Stores must live on a filesystem the durable command journal qualifies
    # (ext4/xfs/btrfs on Linux, apfs on macOS): a container's overlayfs /tmp
    # is refused by design, so the container recipe points this at a volume.
    base = Path(tempfile.mkdtemp(prefix="pim-pk-", dir=os.environ.get("PIM_CHECK_TMPDIR", "/tmp")))
    env = Env(base, pkgs, target)
    details: dict = {"tmp": str(base), "host": {"system": platform.system(), "machine": platform.machine(), "release": platform.release()}}
    try:
        node_pkg = env.install_node(env.node_env)
        py_pkg = env.install_py(env.py_env)
        env.pim = env.install_cli()
        details["installed"] = {"node": str(node_pkg), "python": str(py_pkg), "cli": str(env.pim)}
        details["versions"] = {
            "node": sh(["node", "--version"]).stdout.strip(),
            "npm": sh(["npm", "--version"]).stdout.strip(),
            "python": sh([str(env.py_env / "bin" / "python"), "--version"]).stdout.strip(),
        }
        details["identity"] = check_identity(env, node_pkg, py_pkg)
        check_platform_refusal(env, node_pkg)
        one = check_one_store(env, node_pkg)
        details["one_store"] = one
        ind = check_independent_stores(env, one["owner_pid"])
        details["independent"] = ind
        jr = check_journal_receipts(env)
        details["journal_receipts"] = jr
        legacy_sqlite(env)
        details["broken_owner"] = broken_owner_variants(env, node_pkg, py_pkg, env.base / "s1")
        stores = [env.base / "s1", env.base / "s2", env.base / "s3", env.base / "s4"]
        details["lifecycle"] = lifecycle(env, stores, [one["owner_pid"], *ind["owner_pids"], jr["owner_pid"]])
    except Exception as e:  # noqa: BLE001
        record("harness", False, error=repr(e))
    finally:
        emergency_stop(env)
        if not a.keep:
            shutil.rmtree(base, ignore_errors=True)
    write(evidence, target, details)
    shutil.copy2(pkgs / "platform-native-manifest.json", evidence / "platform-native-manifest.json")
    failed = [r["check"] for r in RESULTS if not r["pass"]]
    log(f"{len(RESULTS) - len(failed)}/{len(RESULTS)} checks passed; evidence: {evidence}")
    if failed:
        log("FAILED: " + ", ".join(failed))
        raise SystemExit(1)


def write(evidence: Path, target: str, details: dict) -> None:
    doc = {
        "schema": "pim-installed-package-evidence/1",
        "target": target,
        "time": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "passed": sum(r["pass"] for r in RESULTS),
        "failed": sum(not r["pass"] for r in RESULTS),
        "checks": RESULTS,
        "details": details,
    }
    (evidence / "installed-package-evidence.json").write_text(json.dumps(doc, indent=2, default=str) + "\n")


if __name__ == "__main__":
    main()
