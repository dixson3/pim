#!/usr/bin/env bash
# Pre-retirement baseline driver. Usage: run-bench.sh <repo> <out-dir>
# Uses only scratch stores under a fresh temp dir; removes them afterwards.
set -euo pipefail
REPO="$1"; OUT="$2"; HERE="$(cd "$(dirname "$0")" && pwd)"
BIN="$HERE/target/release/pim-baseline-bench"; ISSUE="$REPO/apps/compat/issue.toml"
T="$(mktemp -d "${TMPDIR:-/tmp}/pim-baseline.XXXXXX")"; trap 'rm -rf "$T"' EXIT
mkdir -p "$OUT"
timed() { local name="$1"; shift; /usr/bin/time -l "$@" > "$OUT/$name.json" 2> "$OUT/$name.time"; }
{ echo "host=$(hostname -s) $(uname -mrs)"; sysctl -n machdep.cpu.brand_string hw.memsize 2>/dev/null; rustc --version; date -u +%FT%TZ; } > "$OUT/environment.txt"
for s in a b c; do timed "generate-$s" "$BIN" generate "$T/$s.db" "$ISSUE"; done
for s in a b c; do shasum -a 256 "$T/$s.db" | awk '{print $1}' > "$OUT/store-$s.sha256"; ls -l "$T/$s.db" | awk '{print $5}' > "$OUT/store-$s.bytes"; done
timed measure-a "$BIN" measure "$T/a.db" "$ISSUE"
timed measure-a-repeat "$BIN" measure "$T/a.db" "$ISSUE"
timed memory-a "$BIN" memory "$T/a.db" "$ISSUE"
# Idle per-store and three-store aggregate RSS (each holder opens its own store).
pids=()
for s in a b c; do "$BIN" hold "$T/$s.db" "$ISSUE" "$T/$s.ready" 6 > "$OUT/hold-$s.json" & pids+=($!); done
for s in a b c; do for _ in $(seq 1 300); do [ -f "$T/$s.ready" ] && break; sleep 0.1; done; done
sleep 1
: > "$OUT/idle-rss.txt"; total=0
for i in 0 1 2; do kb=$(ps -o rss= -p "${pids[$i]}" | tr -d ' '); echo "store-$i pid=${pids[$i]} rss_kb=$kb" >> "$OUT/idle-rss.txt"; total=$((total+kb)); done
echo "aggregate_rss_kb=$total" >> "$OUT/idle-rss.txt"
wait
