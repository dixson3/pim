#!/usr/bin/env bash
# Check that a Rust crate outside this repository can build and run pim-embed
# without the LadybugDB engine (issue #91), and, with --full-engine, what a
# consumer outside the repository sees when it builds the full engine.
#
#   scripts/check-edn-only-consumer.sh [--full-engine] [--time-limit SECONDS] [--keep]
#
# Author: James Dixson (dixson3). License: MIT.
#
# The EDN-only check creates a temporary crate in a new directory under the
# system temporary directory (never inside this repository or one of its
# parents). The crate depends on crates/pim-embed by absolute path with
# `default-features = false`, has its own empty `[workspace]` table, its own
# target directory and a copy of the workspace Cargo.lock, so dependency
# versions match the workspace. Cargo reads .cargo/config.toml from its
# working directory and that directory's ancestors, not from
# --manifest-path, so cargo runs with the temporary crate as its working
# directory, where this repository's engine pin does not apply.
# LBUG_VERSION and LBUG_LINUX_VARIANT are removed from the environment, and
# the script refuses to run when the Cargo home's config (or a config in an
# ancestor of the temporary directory) sets either one, because `env -u`
# does not remove an `[env]` entry. The binary opens a new `edn:` store in
# a directory under the temporary directory, initialises the issue app, creates a task, reads `ready`, claims the task
# and closes it. The script then asserts that lbug, cmake and cxx are not
# compiled (build log and `cargo tree -e normal,build`), that the binary has
# no dynamic OpenSSL dependency, and prints the binary's size.
#
# Network: on a cold Cargo cache the build downloads pim-embed's crates.io
# dependencies (clap, serde, serde_json, toml, blake2, tabled, getrandom and
# their dependencies); with those cached it needs no network. It needs no
# native engine and downloads none.
#
# --full-engine adds a second temporary crate, also outside the repository,
# that depends on pim-embed with default features. It is built twice:
#   1. with LBUG_VERSION, LBUG_LINUX_VARIANT and LBUG_PREBUILT_CACHE_DIR
#      unset. This reports whether pim-ladybug's instruction appears and
#      whether it comes before, after or instead of lbug's download attempt.
#      Cargo does not order the two build scripts, and with the variables
#      unset lbug downloads the mutable `latest` release and falls back to a
#      CMake source build of LadybugDB `main` when that fails. Its download
#      script writes .cache/lbug-prebuilt.env and a source build writes
#      lbug-src into lbug's Cargo registry checkout. lbug's build script
#      never reads the .env file and reuses lbug-src only for a later source
#      build, which a pinned build does not reach. Expect network access and
#      possibly a long run.
#   2. with both variables set to the pinned values. LBUG_PREBUILT_CACHE_DIR
#      is passed through when the caller sets it, so a cached pinned archive
#      is reused; otherwise the pinned archive is downloaded.
# Each build runs in its own process group and is killed as a group
# (cargo, the build scripts, curl, cmake) when it exceeds --time-limit
# seconds (default 900). An interrupt (INT) or TERM exits with status 130;
# on any exit the running build's group is stopped before the temporary
# directory is removed.
#
# Exit status: 0 when the EDN-only check passes (and, with --full-engine,
# when the pinned build passes); the full-engine observations are reported,
# not judged, except that a pinned build that does not build fails.

set -euo pipefail

full_engine=0
time_limit=900
keep=0
while [ $# -gt 0 ]; do
  case "$1" in
    --full-engine) full_engine=1 ;;
    --time-limit) time_limit="$2"; shift ;;
    --keep) keep=1 ;;
    -h|--help) sed -n '2,57p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
  shift
done
case "$time_limit" in ''|*[!0-9]*) echo "--time-limit takes whole seconds" >&2; exit 2 ;; esac

fail() { echo "FAIL: $*" >&2; exit 1; }
note() { echo "--- $*"; }

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
tmp_root=$(cd "${TMPDIR:-/tmp}" && pwd -P)
work=$(mktemp -d "$tmp_root/pim-edn-consumer.XXXXXX")
work=$(cd "$work" && pwd -P)

# Process group of the build run_limited is waiting for, or empty.
bg_pgid=""

# Stop process group $1, whose leader is a child of this shell: TERM, then
# KILL after 5 seconds. Returns when no member of the group is left (bash
# reaps the leader), or warns after 10 seconds.
stop_group() {
  local pgid="$1" i=0
  kill -TERM -- "-$pgid" 2>/dev/null || true
  while kill -0 -- "-$pgid" 2>/dev/null; do
    if [ "$i" -ge 10 ]; then
      echo "warning: process group $pgid is still running" >&2
      break
    fi
    [ "$i" -eq 5 ] && { kill -KILL -- "-$pgid" 2>/dev/null || true; }
    sleep 1
    i=$((i + 1))
  done
  wait "$pgid" 2>/dev/null || true
}

cleanup() {
  if [ -n "$bg_pgid" ]; then
    echo "stopping the build (process group $bg_pgid)" >&2
    stop_group "$bg_pgid"
    bg_pgid=""
  fi
  if [ "$keep" = 1 ]; then
    echo "kept $work"
  else
    rm -rf "$work"
  fi
}
trap cleanup EXIT
# The build runs in its own process group, so a terminal interrupt reaches
# only this script; exiting runs cleanup, which stops the build.
trap 'exit 130' INT TERM

case "$work/" in "$repo/"*) fail "the temporary directory $work is inside the repository $repo" ;; esac
case "$repo/" in "$work/"*) fail "the repository is inside the temporary directory" ;; esac
note "repository: $repo"
note "temporary directory: $work"

# Cargo reads `[env]` from the Cargo home and from every ancestor of its
# working directory; `env -u` cannot remove either. Matches a key under
# `[env]` (bare or quoted), the dotted form `env.LBUG_VERSION = ...`, an
# inline table `env = { LBUG_VERSION = ... }` and a `[env.LBUG_VERSION]`
# table, outside comment lines.
pin_set_in() {
  local f="$1" key='"?LBUG_(VERSION|LINUX_VARIANT)"?'
  [ -f "$f" ] || return 1
  grep -Eq "(^|[^[:alnum:]_])${key}[[:space:]]*=|^[[:space:]]*\[[[:space:]]*\"?env\"?[[:space:]]*\.[[:space:]]*${key}[[:space:]]*\]" \
    < <(grep -Ev '^[[:space:]]*#' "$f")
}
cargo_home="${CARGO_HOME:-$HOME/.cargo}"
for f in "$cargo_home/config.toml" "$cargo_home/config"; do
  if pin_set_in "$f"; then
    fail "$f sets LBUG_VERSION or LBUG_LINUX_VARIANT; env -u does not remove an [env] entry"
  fi
done
note "Cargo home $cargo_home: no config sets LBUG_VERSION or LBUG_LINUX_VARIANT"
dir="$work"
while :; do
  for f in "$dir/.cargo/config.toml" "$dir/.cargo/config"; do
    if pin_set_in "$f"; then fail "$f (an ancestor of the temporary crate) sets the engine pin"; fi
  done
  [ "$dir" = / ] && break
  dir=$(dirname "$dir")
done

# A crate under $work: name, pim-embed dependency features, main.rs.
make_crate() {
  local dir="$1" name="$2" embed="$3"
  mkdir -p "$dir/src"
  cat > "$dir/Cargo.toml" <<EOF
[package]
name = "$name"
version = "0.0.0"
edition = "2024"
publish = false

[dependencies]
pim-embed = { path = "$repo/crates/pim-embed"$embed }
serde_json = "1"

# Not a member of any enclosing workspace.
[workspace]
EOF
  # Same dependency versions as the workspace. Cargo rewrites the lock for
  # the new root package, so the build does not pass --locked.
  cp "$repo/Cargo.lock" "$dir/Cargo.lock"
}

# Run "$@" in its own process group with $time_limit; output to $log.
# Sets run_status (exit code, or "timeout").
run_limited() {
  local log="$1"; shift
  set -m
  "$@" > "$log" 2>&1 &
  local pid=$! waited=0
  bg_pgid=$pid
  set +m
  while kill -0 "$pid" 2>/dev/null; do
    if [ "$waited" -ge "$time_limit" ]; then
      stop_group "$pid"
      bg_pgid=""
      run_status="timeout"
      return 0
    fi
    sleep 1
    waited=$((waited + 1))
  done
  run_status=0
  wait "$pid" || run_status=$?
  bg_pgid=""
}

engine_crates='(lbug|cmake|cxx|cxx-build)'

# ---- EDN-only consumer -----------------------------------------------------

edn="$work/edn-only"
make_crate "$edn" pim-edn-consumer ', default-features = false'
cat > "$edn/src/main.rs" <<'EOF'
//! The pim-embed quick start on an `edn:` store, in a build without the
//! LadybugDB engine. Any failure exits non-zero.
use pim_embed::{OpenOpts, Pim, coerce_args};
use serde_json::json;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // A new directory named by the script, under its temporary directory.
    let dir = std::path::PathBuf::from(std::env::args_os().nth(1).ok_or("usage: pim-edn-consumer NEW_DIR")?);
    std::fs::create_dir(&dir)?;
    let result = run(&dir);
    std::fs::remove_dir_all(&dir)?;
    result
}

fn run(dir: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let store = format!("edn:{}", dir.join("store.edn").display());
    let mut pim = Pim::open(
        &store,
        Some("work"),
        OpenOpts {
            actor: Some("ann".into()),
            cwd: Some(dir.to_path_buf()),
            create: true,
            ..OpenOpts::default()
        },
    )?;
    pim.init(dir.to_str().ok_or("non-UTF-8 path")?, "issue", json!({}))?;
    let created = pim.run("create", &coerce_args(json!({"title": "Write the guide"}))?, None)?;
    let id = created.data["node"]["id"].as_str().ok_or("no node id")?.to_string();
    let ready = pim.run("ready", &coerce_args(json!({}))?, None)?;
    if ready.data["ready"][0]["id"] != id.as_str() {
        return Err(format!("ready does not list {id}: {}", ready.data).into());
    }
    let claimed = pim.run("claim", &coerce_args(json!({"id": id}))?, None)?;
    if claimed.data["node"]["props"]["status"] != "in_progress" {
        return Err(format!("claim did not start the task: {}", claimed.data).into());
    }
    let closed = pim.run("close", &coerce_args(json!({"id": id, "reason": "done"}))?, None)?;
    if closed.data["node"]["status"] != "closed" {
        return Err(format!("close did not close the task: {}", closed.data).into());
    }
    let caps = pim_embed::capabilities(serde_json::Value::Null)?;
    println!(
        "edn-only consumer: created, listed ready, claimed and closed {id} in {store}; \
         build.features = {}",
        caps["build"]["features"]
    );
    Ok(())
}
EOF

cd "$edn"
note "toolchain (outside the repository's rust-toolchain.toml):"
rustc --version
cargo --version
note "building the EDN-only consumer (cargo build --release, working directory $edn)"
run_limited "$work/edn-build.log" env -u LBUG_VERSION -u LBUG_LINUX_VARIANT -u CARGO_BUILD_TARGET_DIR \
  CARGO_TARGET_DIR="$edn/target" cargo build --release
if [ "$run_status" != 0 ]; then
  cat "$work/edn-build.log"
  fail "the EDN-only consumer did not build (status $run_status)"
fi
grep -E '^[[:space:]]*(Compiling|Finished)' "$work/edn-build.log" | tail -3
grep -q 'Compiling pim-embed' "$work/edn-build.log" || fail "the build log does not show pim-embed being compiled"
if grep -Eq "Compiling $engine_crates v" "$work/edn-build.log"; then
  grep -E "Compiling $engine_crates v" "$work/edn-build.log"
  fail "the build log shows an engine crate being compiled"
fi
echo "build log: $(grep -c 'Compiling ' "$work/edn-build.log") crates compiled, none of lbug, cmake, cxx, cxx-build"
env -u LBUG_VERSION -u LBUG_LINUX_VARIANT CARGO_TARGET_DIR="$edn/target" \
  cargo tree -e normal,build > "$work/edn-tree.txt"
if grep -Eq "(^|[^[:alnum:]_-])$engine_crates v" "$work/edn-tree.txt"; then
  grep -E "(^|[^[:alnum:]_-])$engine_crates v" "$work/edn-tree.txt"
  fail "cargo tree -e normal,build lists an engine crate"
fi
echo "cargo tree -e normal,build: $(wc -l < "$work/edn-tree.txt" | tr -d ' ') lines, none of lbug, cmake, cxx, cxx-build"

bin="$edn/target/release/pim-edn-consumer"
note "running $bin"
"$bin" "$work/edn-store" || fail "the EDN-only consumer exited with status $?"

case "$(uname -s)" in
  Darwin) libs=$(otool -L "$bin"); tool="otool -L" ;;
  Linux) libs=$(ldd "$bin" || true); tool="ldd" ;;
  *) fail "no dynamic-library listing for $(uname -s)" ;;
esac
note "$tool $bin"
echo "$libs"
if grep -Eq 'libssl|libcrypto' <<< "$libs"; then fail "the binary links OpenSSL dynamically"; fi
echo "no libssl or libcrypto"
size=$(wc -c < "$bin" | tr -d ' ')
echo "binary size: $size bytes ($((size / 1024 / 1024)) MiB, release profile)"
note "EDN-only consumer: PASS"

[ "$full_engine" = 1 ] || exit 0

# ---- full-engine consumer --------------------------------------------------

version=$(sed -n 's/^LBUG_VERSION *= *{ *value *= *"\([^"]*\)".*/\1/p' "$repo/.cargo/config.toml")
variant=$(sed -n 's/^LBUG_LINUX_VARIANT *= *{ *value *= *"\([^"]*\)".*/\1/p' "$repo/.cargo/config.toml")
[ -n "$version" ] && [ -n "$variant" ] || fail "cannot read the engine pin from $repo/.cargo/config.toml"

full="$work/full-engine"
make_crate "$full" pim-full-consumer ''
cat > "$full/src/main.rs" <<'EOF'
//! A consumer with the LadybugDB engine: reports the linked engine.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let caps = pim_embed::capabilities(serde_json::Value::Null)?;
    println!(
        "full-engine consumer: build.features = {}, native library = {}",
        caps["build"]["features"], caps["build"]["native"]["native_library_source"]
    );
    Ok(())
}
EOF
cd "$full"

guard='pim-ladybug refuses an unpinned LadybugDB native engine'
# The start of lbug's attempt to fetch an engine in the -vv build output:
# try_download_prebuilt_lbug prints LBUG_LOCALIZE_BUNDLED_SYMBOLS last among
# its rerun-if-env-changed lines and then runs the download script; later
# signs are curl's progress table and the install or source-build messages.
lbug_attempt='^\[lbug [^]]*\] (cargo:rerun-if-env-changed=LBUG_LOCALIZE_BUNDLED_SYMBOLS|.*(Fetching|% Total|Installed liblbug|Downloading ladybug source))'

note "full-engine build 1: LBUG_VERSION, LBUG_LINUX_VARIANT and LBUG_PREBUILT_CACHE_DIR unset (limit ${time_limit}s)"
started=$(date +%s)
run_limited "$work/full-unset.log" env -u LBUG_VERSION -u LBUG_LINUX_VARIANT -u LBUG_PREBUILT_CACHE_DIR \
  -u CARGO_BUILD_TARGET_DIR CARGO_TARGET_DIR="$full/target" cargo build -vv
echo "status: $run_status after $(( $(date +%s) - started ))s"
guard_line=$(grep -n -m1 -F "$guard" "$work/full-unset.log" | cut -d: -f1 || true)
attempt_line=$(grep -n -m1 -E "$lbug_attempt" "$work/full-unset.log" | cut -d: -f1 || true)
lbug_failed=$(grep -n -m1 -E 'failed to run custom build command for `lbug' "$work/full-unset.log" | cut -d: -f1 || true)
echo "lines of output: $(wc -l < "$work/full-unset.log" | tr -d ' ')"
echo "first line of the pim-ladybug instruction: ${guard_line:-absent}"
echo "first line of an lbug download or source-build attempt: ${attempt_line:-none}"
echo "lbug build script failure: ${lbug_failed:-none}"
installed=$(grep -m1 -E '^\[lbug [^]]*\] Installed liblbug' "$work/full-unset.log" || true)
echo "lbug installed: ${installed:-nothing}"
from_source=$(grep -m1 -E 'building from source|Downloading ladybug source' "$work/full-unset.log" || true)
echo "lbug source-build fallback: ${from_source:-not started}"
note "lbug build-script lines"
grep -nE '^\[lbug [^]]*\]' "$work/full-unset.log" | head -20 || true
note "pim-ladybug instruction as printed"
if [ -n "$guard_line" ]; then
  sed -n "${guard_line},$((guard_line + 8))p" "$work/full-unset.log"
fi
note "end of the build output"
tail -25 "$work/full-unset.log"
if [ -z "$guard_line" ]; then
  echo "RESULT: the instruction does not appear"
elif [ -z "$attempt_line" ]; then
  echo "RESULT: the instruction appears instead of an lbug download attempt (none in the output)"
elif [ "$guard_line" -lt "$attempt_line" ]; then
  echo "RESULT: the instruction appears before lbug's download attempt (line $guard_line < $attempt_line)"
else
  echo "RESULT: the instruction appears after lbug's download attempt (line $guard_line > $attempt_line); NOT MET"
fi
echo "Cargo does not order the two build scripts, so this order is what this run produced, not a guarantee."

note "full-engine build 2: LBUG_VERSION=$version LBUG_LINUX_VARIANT=$variant (LBUG_PREBUILT_CACHE_DIR: ${LBUG_PREBUILT_CACHE_DIR:-unset})"
started=$(date +%s)
run_limited "$work/full-pinned.log" env -u CARGO_BUILD_TARGET_DIR CARGO_TARGET_DIR="$full/target" \
  LBUG_VERSION="$version" LBUG_LINUX_VARIANT="$variant" cargo build
echo "status: $run_status after $(( $(date +%s) - started ))s"
if [ "$run_status" != 0 ]; then
  tail -40 "$work/full-pinned.log"
  if grep -Eq 'Prebuilt liblbug download failed|Could not run prebuilt liblbug downloader|curl: \(' "$work/full-pinned.log"; then
    fail "the pinned build could not download the pinned engine archive (a download failure, see above)"
  fi
  fail "the pinned full-engine consumer did not build (status $run_status)"
fi
grep -E '^[[:space:]]*Finished' "$work/full-pinned.log" || true
"$full/target/debug/pim-full-consumer" || fail "the pinned full-engine consumer exited with status $?"
note "full-engine consumer with the pin: builds and runs"
