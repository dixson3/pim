#!/usr/bin/env bash
# Linux x86_64 packages and installed-package check in containers
# (plan `ladybugdb-option-b`, step `bindings-packages`).
#
#   bash scripts/ladybug-packages/linux-container.sh OUT_DIR [build|test|all]
#
# On an x86_64 Linux host, run scripts/check-ladybug-packages.sh directly
# instead. This recipe is for an arm64 host whose container VM can only
# emulate x86_64 with qemu-user, under which `rustc` itself crashes
# (SIGSEGV; Rust-built programs, Node and CPython run fine). So:
#
# 1. build (native linux/arm64 container, rust:1-trixie: GCC 14, as the engine header needs <format>): cross-compile
#    the x86_64-unknown-linux-gnu packages with Debian's x86_64 cross
#    toolchain and the target's OpenSSL 3 (multiarch `libssl-dev:amd64`):
#    `package.py --target x86_64-unknown-linux-gnu --cross`. The `lbug`
#    download script selects the engine archive by `uname -m` (the build
#    host), so the pinned x86_64 archive is placed in `LBUG_PREBUILT_CACHE_DIR`
#    first and verified against the native lock (archive and liblbug.a
#    SHA-256). The owner manifest is produced by running the x86_64
#    `pim-owner` (binfmt qemu).
# 2. test (linux/amd64 container, emulated): install the packages into an
#    npm project, a venv (system Python 3.13 + pip; uv, like rustc, crashes
#    under this qemu) and an extracted CLI and run
#    `PIM_CHECK_NO_UV=1 check-ladybug-packages.sh --skip-build` (no compiler).
#
# The working tree is copied into the container (excluding target/,
# node_modules and .git); the host checkout and its build dir are never
# written. Caches live in the named volume `pim-lbpkg-cache`. Output:
# OUT_DIR/packages (packages + platform-native-manifest.json) and
# OUT_DIR/evidence. Nothing is published.
#
# MIT, James Dixson.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
out="${1:?usage: linux-container.sh OUT_DIR [build|test|all]}"
phase="${2:-all}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
engine="$(command -v podman || command -v docker)"
image="docker.io/library/rust:1-trixie"
node_version="v22.21.1"

"$engine" volume create pim-lbpkg-cache >/dev/null 2>&1 || true

# Shared prelude: Node (per arch) and uv in the cache, copy of the tree.
prelude='
  set -x
  uname -a
  arch="$(uname -m)"; narch=$([ "$arch" = x86_64 ] && echo x64 || echo arm64)
  nd=/cache/node-$narch
  if [ ! -x $nd/bin/node ]; then
    curl -fsSL "https://nodejs.org/dist/'"$node_version"'/node-'"$node_version"'-linux-$narch.tar.xz" -o /tmp/node.tar.xz
    mkdir -p $nd && tar -xJf /tmp/node.tar.xz -C $nd --strip-components=1
  fi
  ud=/cache/uv-$arch
  if [ ! -x $ud/uv ]; then
    curl -LsSf https://astral.sh/uv/install.sh | env UV_INSTALL_DIR=$ud UV_NO_MODIFY_PATH=1 sh
  fi
  export PATH=$nd/bin:$ud:/usr/local/cargo/bin:$PATH
  export UV_CACHE_DIR=/cache/uv-cache-$arch npm_config_cache=/cache/npm-$arch
  mkdir -p /work
  tar -C /src --exclude=./target --exclude="*/node_modules" --exclude=./.git -cf - . | tar -C /work -xf -
  cd /work
  node --version; npm --version; uv --version || echo "uv unusable here (qemu); test phase uses system python"
'

run_build() {
  "$engine" run --rm --platform linux/arm64 \
    -v "$root:/src:ro" -v "$out:/out:z" -v pim-lbpkg-cache:/cache:z \
    -e CARGO_HOME=/cache/cargo-arm64 -e CARGO_TARGET_DIR=/cache/target-cross \
    -e RUSTUP_HOME=/cache/rustup-arm64 \
    "$image" bash -euo pipefail -c "
      if [ ! -d /cache/rustup-arm64/toolchains ]; then mkdir -p /cache/rustup-arm64 && cp -a /usr/local/rustup/. /cache/rustup-arm64/; fi
      $prelude
      dpkg --add-architecture amd64
      apt-get update -qq
      apt-get install -y -qq g++-x86-64-linux-gnu libssl-dev:amd64 libstdc++6:amd64 libgcc-s1:amd64 pkg-config >/dev/null
      rustup target add x86_64-unknown-linux-gnu
      rustc -vV
      export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc
      export CC_x86_64_unknown_linux_gnu=x86_64-linux-gnu-gcc CXX_x86_64_unknown_linux_gnu=x86_64-linux-gnu-g++
      export AR_x86_64_unknown_linux_gnu=x86_64-linux-gnu-ar
      export PKG_CONFIG_ALLOW_CROSS=1 PKG_CONFIG_LIBDIR=/usr/lib/x86_64-linux-gnu/pkgconfig:/usr/share/pkgconfig
      lock=crates/pim-ladybug/native/ladybug-native.lock.json
      tag=\$(node -p \"require('./'+process.argv[1]).release_tag\" \$lock)
      field() { node -p \"require('./'+process.argv[1]).targets['x86_64-unknown-linux-gnu'][process.argv[2]]\" \$lock \$1; }
      export LBUG_PREBUILT_CACHE_DIR=/cache/lbug-prebuilt-x86_64
      lbdir=\$LBUG_PREBUILT_CACHE_DIR/version-\${tag#v}-compat/lib
      if [ ! -f \$lbdir/liblbug.a ]; then
        curl -fsSL https://github.com/LadybugDB/ladybug/releases/download/\$tag/\$(field archive) -o /tmp/lbug.tgz
        echo \"\$(field archive_sha256)  /tmp/lbug.tgz\" | sha256sum -c -
        mkdir -p \$lbdir && tar xzf /tmp/lbug.tgz -C \$lbdir
      fi
      echo \"\$(field liblbug_a_sha256)  \$lbdir/liblbug.a\" | sha256sum -c -
      (cd crates/pim-node && npm ci --no-audit --no-fund)
      uv run --no-project scripts/ladybug-packages/package.py --target x86_64-unknown-linux-gnu --cross --out /out/packages
    "
}

run_test() {
  "$engine" run --rm --platform linux/amd64 \
    -v "$root:/src:ro" -v "$out:/out:z" -v pim-lbpkg-cache:/cache:z \
    -v pim-lbpkg-stores:/pimtmp:z -e PIM_CHECK_TMPDIR=/pimtmp \
    "$image" bash -euo pipefail -c "
      $prelude
      # Stores on an XFS named volume: overlayfs /tmp is not a qualified
      # filesystem for the durable command journal (refused by design).
      stat -f -c 'store filesystem: %T' /pimtmp
      apt-get update -qq && apt-get install -y -qq python3-venv python3-pip procps >/dev/null
      grep PRETTY_NAME /etc/os-release; ldd --version > /tmp/ldd.txt; sed -n 1p /tmp/ldd.txt; python3 --version
      PIM_CHECK_NO_UV=1 bash scripts/check-ladybug-packages.sh --skip-build --packages /out/packages --evidence /out/evidence
    "
}

case "$phase" in
  build) run_build ;;
  test) run_test ;;
  all) run_build && run_test ;;
  *) echo "phase must be build, test or all" >&2; exit 2 ;;
esac
