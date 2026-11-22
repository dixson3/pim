#!/usr/bin/env bash
# Linux x86_64 qualification of the command-journal node targets.
#
# Cross-builds `pim-core --test command_outcome_contract` and
# `pim-ladybug --test command_authority_contract` for x86_64-unknown-linux-gnu in
# an arm64 container, then runs the binaries in a linux/amd64 container whose
# CARGO_TARGET_TMPDIR lies on the podman VM's local filesystem (the
# filesystem durable admission inspects). These are ordinary unit suites
# (deterministic persistence model, process death, barrier ordering, statfs
# admission), not fault campaigns, and are accounted separately from the
# fault ledger. Writes logs only under OUT_DIR.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
out="${1:?usage: linux-qualify.sh OUT_DIR}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
engine="$(command -v podman || command -v docker)"
image="docker.io/library/rust:1-trixie"
"$engine" volume create pim-lbpkg-cache >/dev/null 2>&1 || true

copy='mkdir -p /work && tar -C /src --exclude=./target --exclude="*/target" --exclude="*/node_modules" --exclude=./.git --exclude=./.repair-evidence --exclude=./.authority-evidence -cf - . | tar -C /work -xf - && cd /work'

"$engine" run --rm --platform linux/arm64 \
  -v "$root:/src:ro" -v "$out:/out:z" -v pim-lbpkg-cache:/cache:z \
  -e CARGO_HOME=/cache/cargo-arm64 -e CARGO_TARGET_DIR=/cache/target-cj \
  -e RUSTUP_HOME=/cache/rustup-arm64 \
  "$image" bash -euo pipefail -c "
    if [ ! -d /cache/rustup-arm64/toolchains ]; then mkdir -p /cache/rustup-arm64 && cp -a /usr/local/rustup/. /cache/rustup-arm64/; fi
    export PATH=/usr/local/cargo/bin:\$PATH
    $copy
    dpkg --add-architecture amd64
    apt-get update -qq
    apt-get install -y -qq g++-x86-64-linux-gnu libgcc-s1:amd64 >/dev/null
    rustup target add x86_64-unknown-linux-gnu
    rustc -vV | tee /out/rustc.txt
    export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc
    export CC_x86_64_unknown_linux_gnu=x86_64-linux-gnu-gcc AR_x86_64_unknown_linux_gnu=x86_64-linux-gnu-ar
    rm -f /cache/target-cj/bins.txt
    for spec in 'pim-core command_outcome_contract' 'pim-ladybug command_authority_contract'; do
      set -- \$spec
      cargo test --locked --target x86_64-unknown-linux-gnu -p \$1 --test \$2 --no-run --message-format=json 2>/out/build-\$2.stderr \
        | grep '\"executable\":\"/' | sed 's/.*\"executable\":\"\\([^\"]*\\)\".*/\\1/' | tail -1 > /tmp/exe
      echo \"\$2 \$(cat /tmp/exe)\" >> /cache/target-cj/bins.txt
    done
    cat /cache/target-cj/bins.txt
  "

"$engine" run --rm --platform linux/amd64 \
  -v "$out:/out:z" -v pim-lbpkg-cache:/cache:z \
  "$image" bash -uo pipefail -c "
    uname -a | tee /out/uname.txt
    grep PRETTY_NAME /etc/os-release | tee -a /out/uname.txt
    mkdir -p /cache/target-cj/tmp
    stat -f -c 'fs_type=%T' /cache/target-cj/tmp | tee /out/statfs.txt
    rc=0
    while read -r name exe; do
      \"\$exe\" --test-threads=4 > /out/\$name.log 2>&1; r=\$?
      echo \"\$name exit=\$r\" | tee -a /out/exit.txt
      [ \$r = 0 ] || rc=1
    done < /cache/target-cj/bins.txt
    exit \$rc
  "
