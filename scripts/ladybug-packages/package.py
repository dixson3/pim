# /// script
# requires-python = ">=3.10"
# dependencies = []
# ///
"""Build installable local PIM binding packages (plan `ladybugdb-option-b`,
step `bindings-packages`). Nothing is published.

    uv run --no-project scripts/ladybug-packages/package.py [--out DIR] [--target TRIPLE]

Outputs, under `--out` (default `target/pim-packages/<target>/`):

* `dixson3-pim-node-<ver>.tgz` — the npm package (`npm pack`): the napi
  loader/typings, `pim.<platform>.node`, the bundled `pim-owner` and its
  `pim-owner.manifest.json`, `native-manifest.json`; `os`/`cpu` restrict it
  to the build platform.
* `pim-<ver>-cp310-abi3-<plat>.whl` — the Python wheel (maturin) with the
  same bundled owner + manifest next to `pim/_native.abi3.so`.
* `pim-cli-<ver>-<target>.tar.gz` — the `pim` CLI (`pim owner serve` is its
  own owner entry point).
* `platform-native-manifest.json` — per-artifact SHA-256, size and native
  linkage, the pinned engine (native lock entry) and the owner identity.

Owner distribution strategy (one for both bindings): the owner executable
ships inside each binding package next to its native library, with a
manifest (SHA-256 + reported identity). The binding finds it from its own
loaded library (never PATH) and verifies manifest identity, checksum and the
executable's own `identity` report before auto-starting it
(`pim_owner::identity`).

macOS: non-system dylibs the artifacts link (the pinned engine's OpenSSL,
found by `lbug`'s build script, e.g. Homebrew `openssl@4`) are copied into
each package next to the artifact and rewritten to `@loader_path/...`
(`install_name_tool`), then ad-hoc re-signed, so an installed package does
not depend on the build machine's Homebrew prefix. Linux: the artifacts'
`NEEDED` sonames are recorded; OpenSSL 3 (`libssl.so.3`, `libcrypto.so.3`)
and the C/C++ runtime are system requirements.

Supported targets: aarch64-apple-darwin, x86_64-unknown-linux-gnu (the native
lock's `owner_support = supported`). Any other target (or a cross target) is
refused with exit code 3 before anything is built.
"""

from __future__ import annotations

import argparse
import base64
import csv
import hashlib
import io
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tarfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
NODE_CRATE = ROOT / "crates" / "pim-node"
PY_CRATE = ROOT / "crates" / "pim-py"
LOCK = ROOT / "crates" / "pim-ladybug" / "native" / "ladybug-native.lock.json"

# target -> (napi platform suffix, npm os, npm cpu)
PLATFORMS = {
    "aarch64-apple-darwin": ("darwin-arm64", "darwin", "arm64"),
    "x86_64-unknown-linux-gnu": ("linux-x64-gnu", "linux", "x64"),
}
EXIT_UNSUPPORTED = 3
# One macOS deployment target for every artifact. maturin otherwise exports
# 11.0, under which the pinned engine's C++ bridge (`lbug` ffi: long-double
# `std::to_chars`, macOS >= 13.3) does not compile; recorded in the manifest.
MACOS_DEPLOYMENT_TARGET = "14.0"
if sys.platform == "darwin":
    os.environ["MACOSX_DEPLOYMENT_TARGET"] = MACOS_DEPLOYMENT_TARGET


def log(msg: str) -> None:
    print(f"package: {msg}", file=sys.stderr, flush=True)


def run(cmd: list[str], cwd: Path = ROOT, env: dict[str, str] | None = None, capture: bool = False) -> str:
    log("$ " + " ".join(str(c) for c in cmd))
    r = subprocess.run(
        [str(c) for c in cmd],
        cwd=cwd,
        env=env,
        check=False,
        text=True,
        stdout=subprocess.PIPE if capture else sys.stderr,
        stderr=sys.stderr,
    )
    if r.returncode != 0:
        raise SystemExit(f"package: command failed ({r.returncode}): {' '.join(map(str, cmd))}")
    return r.stdout if capture else ""


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


HOSTS = {
    ("Darwin", "arm64"): "aarch64-apple-darwin",
    ("Linux", "x86_64"): "x86_64-unknown-linux-gnu",
    ("Linux", "aarch64"): "aarch64-unknown-linux-gnu",
}


def host_target() -> str:
    """The host triple (from the platform; rustc only as a fallback)."""
    known = HOSTS.get((platform.system(), platform.machine()))
    if known:
        return known
    out = subprocess.run(["rustc", "-vV"], cwd=ROOT, check=True, text=True, capture_output=True).stdout
    return next(line.split(": ", 1)[1] for line in out.splitlines() if line.startswith("host: "))


def supported_targets() -> list[str]:
    lock = json.loads(LOCK.read_text())
    return sorted(t for t, e in lock["targets"].items() if e.get("owner_support") == "supported" and t in PLATFORMS)


def refuse_unsupported(target: str, host: str, cross: bool = False) -> None:
    sup = supported_targets()
    if target not in sup:
        print(
            json.dumps(
                {
                    "ok": False,
                    "error": {
                        "code": "unsupported",
                        "message": f"unsupported platform {target}: PIM binding packages are built for {', '.join(sup)} only "
                        "(no fallback engine artifact is selected)",
                    },
                }
            )
        )
        raise SystemExit(EXIT_UNSUPPORTED)
    # Explicit cross packaging is supported only Linux -> Linux (a cross C/C++
    # toolchain and the target's OpenSSL must be configured by the caller,
    # see linux-container.sh); macOS artifacts are built on macOS.
    if target != host and not (cross and "linux" in host and "linux" in target):
        print(
            json.dumps(
                {
                    "ok": False,
                    "error": {
                        "code": "unsupported",
                        "message": f"cross packaging {host} -> {target} is not supported; build on a {target} host",
                    },
                }
            )
        )
        raise SystemExit(EXIT_UNSUPPORTED)


# ---- native linkage ------------------------------------------------------------------------


def is_macho(p: Path) -> bool:
    with p.open("rb") as f:
        magic = f.read(4)
    return magic in (b"\xcf\xfa\xed\xfe", b"\xfe\xed\xfa\xcf", b"\xca\xfe\xba\xbe")


def macho_deps(p: Path) -> list[str]:
    out = subprocess.run(["otool", "-L", str(p)], check=True, text=True, capture_output=True).stdout
    deps = []
    for line in out.splitlines()[1:]:
        line = line.strip()
        if line:
            deps.append(line.split(" (", 1)[0])
    # A dylib lists its own install id first.
    ident = macho_id(p)
    return [d for d in deps if d != ident]


def macho_id(p: Path) -> str | None:
    out = subprocess.run(["otool", "-D", str(p)], check=True, text=True, capture_output=True).stdout
    lines = [ln.strip() for ln in out.splitlines()[1:] if ln.strip()]
    return lines[0] if lines else None


def system_macho(dep: str) -> bool:
    return dep.startswith("/usr/lib/") or dep.startswith("/System/") or dep.startswith("@")


def elf_needed(p: Path) -> list[str]:
    out = subprocess.run(["readelf", "-d", str(p)], check=True, text=True, capture_output=True).stdout
    return re.findall(r"\(NEEDED\)\s+Shared library: \[([^\]]+)\]", out)


def elf_resolved(p: Path) -> dict[str, str]:
    r = subprocess.run(["ldd", str(p)], check=False, text=True, capture_output=True)
    res = {}
    for line in r.stdout.splitlines():
        m = re.match(r"\s*(\S+) => (\S+)", line)
        if m:
            res[m.group(1)] = m.group(2)
    return res


CROSS = False


def elf_symbol_versions(p: Path) -> dict:
    """Highest GLIBC_ / GLIBCXX_ / CXXABI_ symbol versions required."""
    out = subprocess.run(["readelf", "-V", "-W", str(p)], check=True, text=True, capture_output=True).stdout
    best: dict[str, tuple[int, ...]] = {}
    for name, ver in re.findall(r"Name: (GLIBC|GLIBCXX|CXXABI|OPENSSL)_([0-9.]+)", out):
        v = tuple(int(x) for x in ver.split(".") if x)
        if v > best.get(name, ()):
            best[name] = v
    return {k: ".".join(map(str, v)) for k, v in sorted(best.items())}


def linkage(p: Path) -> dict:
    if sys.platform == "darwin":
        deps = macho_deps(p)
        return {"format": "mach-o", "tool": "otool -L", "dependencies": deps, "install_id": macho_id(p)}
    needed = elf_needed(p)
    versions = elf_symbol_versions(p)
    if CROSS:
        return {
            "format": "elf",
            "tool": "readelf -d -V (cross build: resolution recorded by the installed-package check)",
            "needed": needed,
            "min_symbol_versions": versions,
        }
    return {"format": "elf", "tool": "readelf -d -V / ldd", "needed": needed, "min_symbol_versions": versions, "resolved": elf_resolved(p)}


def delocate(binaries: list[Path], libdir: Path) -> list[str]:
    """macOS: copy non-system dylib dependencies (transitively) into `libdir`
    and rewrite every reference to `@loader_path/<name>`; ad-hoc re-sign.
    Returns the bundled library names."""
    if sys.platform != "darwin":
        return []
    bundled: dict[str, Path] = {}
    todo = list(binaries)
    seen: set[Path] = set()
    while todo:
        b = todo.pop()
        if b in seen:
            continue
        seen.add(b)
        for dep in macho_deps(b):
            if system_macho(dep):
                continue
            name = Path(dep).name
            if name not in bundled:
                src = Path(dep).resolve()
                dst = libdir / name
                shutil.copy2(src, dst)
                os.chmod(dst, 0o755)
                bundled[name] = dst
                todo.append(dst)
    targets = list(binaries) + list(bundled.values())
    for t in targets:
        changes = []
        for dep in macho_deps(t):
            if not system_macho(dep) and Path(dep).name in bundled:
                changes += ["-change", dep, f"@loader_path/{Path(dep).name}"]
        ident = macho_id(t)
        # Libraries (bundled ones, and a cargo cdylib whose install id is
        # its absolute build path) get a relocatable id.
        if t in bundled.values() or (ident and not ident.startswith("@")):
            changes += ["-id", f"@loader_path/{t.name}"]
        if changes:
            run(["install_name_tool", *changes, t], capture=True)
            run(["codesign", "--force", "--sign", "-", t], capture=True)
    for t in targets:
        bad = [d for d in macho_deps(t) if not system_macho(d)]
        if bad:
            raise SystemExit(f"package: {t} still links non-system libraries: {bad}")
    return sorted(bundled)


# ---- owner -------------------------------------------------------------------------------------


def write_owner(dest_dir: Path, owner_src: Path, libs: list[Path]) -> dict:
    """Copy the owner executable (+ the bundled libs it needs) and write its
    manifest (probed from the copy, after any relinking)."""
    exe = dest_dir / "pim-owner"
    shutil.copy2(owner_src, exe)
    os.chmod(exe, 0o755)
    for lib in libs:
        if not (dest_dir / lib.name).exists():
            shutil.copy2(lib, dest_dir / lib.name)
    out = subprocess.run([str(exe), "manifest"], check=True, text=True, capture_output=True).stdout
    env = json.loads(out)
    if not env.get("ok"):
        raise SystemExit(f"package: owner manifest failed: {out}")
    manifest = env["data"]
    if manifest["sha256"] != sha256(exe):
        raise SystemExit("package: owner manifest checksum differs from the copied executable")
    (dest_dir / "pim-owner.manifest.json").write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n")
    return manifest


# ---- wheel ---------------------------------------------------------------------------------------


def record_hash(data: bytes) -> str:
    return "sha256=" + base64.urlsafe_b64encode(hashlib.sha256(data).digest()).rstrip(b"=").decode()


def add_to_wheel(wheel: Path, out: Path, files: dict[str, Path], replace: dict[str, Path]) -> None:
    """Rewrite `wheel` to `out` with `files` added and `replace` replacing
    members (arcname -> source path), regenerating RECORD."""
    with zipfile.ZipFile(wheel) as zin:
        record_name = next(n for n in zin.namelist() if n.endswith(".dist-info/RECORD"))
        entries: list[tuple[zipfile.ZipInfo, bytes]] = []
        for info in zin.infolist():
            if info.filename == record_name:
                continue
            data = replace[info.filename].read_bytes() if info.filename in replace else zin.read(info)
            entries.append((info, data))
    rows = []
    with zipfile.ZipFile(out, "w", compression=zipfile.ZIP_DEFLATED) as zout:
        for info, data in entries:
            zi = zipfile.ZipInfo(info.filename, date_time=info.date_time)
            zi.external_attr = info.external_attr
            zi.compress_type = zipfile.ZIP_DEFLATED
            zout.writestr(zi, data)
            rows.append((info.filename, record_hash(data), str(len(data))))
        for arc, src in sorted(files.items()):
            data = src.read_bytes()
            zi = zipfile.ZipInfo(arc, date_time=(2026, 1, 1, 0, 0, 0))
            zi.external_attr = (0o100755 if os.access(src, os.X_OK) else 0o100644) << 16
            zi.compress_type = zipfile.ZIP_DEFLATED
            zout.writestr(zi, data)
            rows.append((arc, record_hash(data), str(len(data))))
        buf = io.StringIO()
        w = csv.writer(buf, lineterminator="\n")
        for r in rows:
            w.writerow(r)
        w.writerow((record_name, "", ""))
        zi = zipfile.ZipInfo(record_name, date_time=(2026, 1, 1, 0, 0, 0))
        zi.external_attr = 0o100644 << 16
        zout.writestr(zi, buf.getvalue())


# ---- main ----------------------------------------------------------------------------------------


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--out", type=Path)
    ap.add_argument("--target", help="target triple (default: host); must equal the host")
    ap.add_argument("--python", default="3.12", help="interpreter for maturin (abi3 wheel)")
    ap.add_argument("--cross", action="store_true", help="allow a Linux -> Linux cross build (toolchain from the environment)")
    args = ap.parse_args()

    host = host_target()
    target = args.target or host
    refuse_unsupported(target, host, args.cross)
    cross = target != host
    global CROSS
    CROSS = cross
    tflag = ["--target", target] if cross else []
    plat, npm_os, npm_cpu = PLATFORMS[target]
    out = (args.out or ROOT / "target" / "pim-packages" / target).resolve()
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    stage = out / "stage"
    stage.mkdir()
    version = re.search(r'^version = "([^"]+)"', (ROOT / "Cargo.toml").read_text(), re.M).group(1)

    # 1. Rust executables (release, locked).
    run(["cargo", "build", "--locked", "--release", *tflag, "-p", "pim-owner", "--bin", "pim-owner"])
    run(["cargo", "build", "--locked", "--release", *tflag, "-p", "pim-cli", "--bin", "pim"])
    tdir = Path(os.environ.get("CARGO_TARGET_DIR") or ROOT / "target")
    rel = (tdir / target / "release") if cross else (tdir / "release")
    owner_built, cli_built = rel / "pim-owner", rel / "pim"

    # 2. Node addon (napi CLI: also regenerates the loader and typings).
    if not (NODE_CRATE / "node_modules" / "@napi-rs" / "cli").exists():
        run(["npm", "ci", "--no-audit", "--no-fund"], cwd=NODE_CRATE)
    for old in NODE_CRATE.glob("pim.*.node"):
        old.unlink()
    # Host build shares cargo's cache; a cross build names its target.
    run(["npx", "napi", "build", "--platform", "--release", *tflag], cwd=NODE_CRATE)
    addon_built = NODE_CRATE / f"pim.{plat}.node"
    if not addon_built.is_file():
        raise SystemExit(f"package: napi build did not produce {addon_built.name}")

    # 3. Python wheel (maturin, abi3).
    wheels = stage / "wheels"
    # abi3: a cross build needs no target interpreter. Linux wheels are
    # tagged `linux_<arch>` (they link the system OpenSSL 3, which manylinux
    # policy excludes); installable locally, never uploaded.
    interp = [] if cross else ["--interpreter", run(["uv", "python", "find", args.python], capture=True).strip()]
    compat = ["--compatibility", "linux"] if "linux" in target else []
    run(
        [
            "uv", "tool", "run", "--from", "maturin>=1.15,<2", "maturin", "build", "--release", "--locked",
            *tflag, *interp, *compat, "--manifest-path", PY_CRATE / "Cargo.toml", "--out", wheels,
        ]
    )
    (raw_wheel,) = wheels.glob("pim-*.whl")

    artifacts = []

    # ---- Node package
    npkg = stage / "node" / "package"
    npkg.mkdir(parents=True)
    for f in ["index.js", "index.d.ts", "README.md"]:
        shutil.copy2(NODE_CRATE / f, npkg / f)
    addon = npkg / addon_built.name
    shutil.copy2(addon_built, addon)
    owner_tmp = stage / "owner-node"
    owner_tmp.mkdir()
    shutil.copy2(owner_built, owner_tmp / "pim-owner")
    node_libs = delocate([addon, owner_tmp / "pim-owner"], npkg)
    owner_manifest = write_owner(npkg, owner_tmp / "pim-owner", [])
    pkg = json.loads((NODE_CRATE / "package.json").read_text())
    pkg.pop("devDependencies", None)
    pkg.pop("scripts", None)
    pkg["os"] = [npm_os]
    pkg["cpu"] = [npm_cpu]
    if npm_os == "linux":
        pkg["libc"] = ["glibc"]
    pkg["files"] = sorted(
        ["index.js", "index.d.ts", "README.md", addon.name, "pim-owner", "pim-owner.manifest.json", "native-manifest.json"]
        + node_libs
    )
    pkg["description"] = "pim agent memory: Node.js binding (napi-rs 3) over LadybugDB with a bundled per-store owner"
    (npkg / "package.json").write_text(json.dumps(pkg, indent="\t") + "\n")
    node_native = {
        "target": target,
        "addon": {"file": addon.name, "sha256": sha256(addon)},
        "owner": {"file": "pim-owner", "sha256": owner_manifest["sha256"]},
        "bundled_libraries": {n: sha256(npkg / n) for n in node_libs},
        "owner_identity": owner_manifest["identity"],
    }
    (npkg / "native-manifest.json").write_text(json.dumps(node_native, indent=2, sort_keys=True) + "\n")
    run(["npm", "pack", "--pack-destination", out], cwd=npkg, capture=True)
    (tgz,) = out.glob("*.tgz")
    for f in [addon, npkg / "pim-owner", *[npkg / n for n in node_libs]]:
        artifacts.append({"package": "node", "member": f.name, "sha256": sha256(f), "size": f.stat().st_size, "linkage": linkage(f)})

    # ---- Python wheel
    wdir = stage / "wheel"
    with zipfile.ZipFile(raw_wheel) as z:
        z.extractall(wdir)
    (ext,) = (wdir / "pim").glob("_native*.so")
    os.chmod(ext, 0o755)
    owner_py = stage / "owner-py"
    owner_py.mkdir()
    shutil.copy2(owner_built, owner_py / "pim-owner")
    py_libs = delocate([ext, owner_py / "pim-owner"], wdir / "pim")
    owner_manifest_py = write_owner(wdir / "pim", owner_py / "pim-owner", [])
    if owner_manifest_py["identity"] != owner_manifest["identity"]:
        raise SystemExit("package: node and python owner identities differ")
    py_native = {
        "target": target,
        "extension": {"file": ext.name, "sha256": sha256(ext)},
        "owner": {"file": "pim-owner", "sha256": owner_manifest_py["sha256"]},
        "bundled_libraries": {n: sha256(wdir / "pim" / n) for n in py_libs},
        "owner_identity": owner_manifest_py["identity"],
    }
    (wdir / "pim" / "native-manifest.json").write_text(json.dumps(py_native, indent=2, sort_keys=True) + "\n")
    added = {f"pim/{n}": wdir / "pim" / n for n in ["pim-owner", "pim-owner.manifest.json", "native-manifest.json", *py_libs]}
    replaced = {f"pim/{ext.name}": ext}
    wheel = out / raw_wheel.name
    add_to_wheel(raw_wheel, wheel, added, replaced)
    for f in [ext, wdir / "pim" / "pim-owner", *[wdir / "pim" / n for n in py_libs]]:
        artifacts.append({"package": "python", "member": f"pim/{f.name}", "sha256": sha256(f), "size": f.stat().st_size, "linkage": linkage(f)})

    # ---- CLI tarball
    cdir = stage / "cli" / "pim-cli" / "bin"
    cdir.mkdir(parents=True)
    shutil.copy2(cli_built, cdir / "pim")
    cli_libs = delocate([cdir / "pim"], cdir)
    cli_tgz = out / f"pim-cli-{version}-{target}.tar.gz"
    with tarfile.open(cli_tgz, "w:gz") as t:
        t.add(cdir.parent, arcname="pim-cli")
    for f in [cdir / "pim", *[cdir / n for n in cli_libs]]:
        artifacts.append({"package": "cli", "member": f"pim-cli/bin/{f.name}", "sha256": sha256(f), "size": f.stat().st_size, "linkage": linkage(f)})

    lock = json.loads(LOCK.read_text())
    rustc = subprocess.run(["rustc", "-vV"], cwd=ROOT, check=True, text=True, capture_output=True).stdout
    manifest = {
        "schema": "pim-platform-native-manifest/1",
        "target": target,
        "host": {"system": platform.system(), "machine": platform.machine(), "release": platform.release()},
        "cross_build": {"from": host, "to": target} if cross else None,
        "rustc": rustc.strip().splitlines(),
        "pim_version": version,
        "native_engine": {
            "library_source": lock["library_source"],
            "release_tag": lock["release_tag"],
            "release_commit": lock["release_commit"],
            "storage_version": lock["storage_version"],
            "link_kind": lock["link_kind"],
            "target_lock": lock["targets"][target],
        },
        "owner_identity": owner_manifest["identity"],
        "owner_distribution": "bundled: pim-owner + pim-owner.manifest.json beside each binding's native library; "
        "verified (platform, manifest identity, SHA-256, executable identity probe) before auto-start; no PATH lookup",
        "supported_targets": supported_targets(),
        "packages": [
            {"kind": k, "file": p.name, "sha256": sha256(p), "size": p.stat().st_size}
            for k, p in [("node", tgz), ("python", wheel), ("cli", cli_tgz)]
        ],
        "artifacts": artifacts,
        "bundled_libraries": {"node": node_libs, "python": py_libs, "cli": cli_libs},
        "macos_deployment_target": MACOS_DEPLOYMENT_TARGET if sys.platform == "darwin" else None,
        "system_requirements": (
            [f"macOS >= {MACOS_DEPLOYMENT_TARGET} arm64; system libraries only (/usr/lib, /System); OpenSSL bundled"]
            if sys.platform == "darwin"
            else ["glibc", "libstdc++", "libgcc_s", "OpenSSL 3 (libssl.so.3, libcrypto.so.3)"]
        ),
    }
    (out / "platform-native-manifest.json").write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n")
    shutil.rmtree(stage)
    print(json.dumps({"ok": True, "out": str(out), "node": tgz.name, "wheel": wheel.name, "cli": cli_tgz.name}))


if __name__ == "__main__":
    main()
