#!/usr/bin/env bash
# LadybugDB measurements vs the captured pre-retirement SQLite baseline
# (plan ladybugdb-option-b, step defaults-retirement).
#
# Replays the identical deterministic 10k-node / 20k-edge issue-app history
# (same seed, generator, batches, edge mix, labels, closes) that the
# baseline harness used, on the final LadybugDB paths, and reports:
#   * history build phases (create / edges / labels / closes), store a;
#   * stores b and c: a's original events imported in one native
#     transaction each (identical history, never re-stamped), verified;
#   * cold open, verified rebuild from the journal, verify, point /
#     adjacency / readiness queries, incremental appends (in-process native);
#   * owner path: cold start + connect, warm connect, RPC round trip, the
#     same queries and appends through the owner, owner RSS idle/active;
#   * three independent stores: one owner each, idle/active RSS per store
#     and aggregate, concurrent workload; in-process idle RSS per store;
#   * store bytes, process max RSS (/usr/bin/time -l).
# The captured SQLite numbers are read from
# scripts/bench-ladybug/baseline-sqlite.json (copied verbatim from the
# baseline artifact; SQLite no longer exists in this tree, so it is not
# re-measured). Fixture parity (iotas, nodes, live edges, ready/blocked
# counts) with the baseline is CHECKED: a mismatch fails the run.
# No speedup is claimed; regressions are reported, not hidden.
#
# Budget: the native write/read path is far slower than the baseline (see
# the summary), so to finish inside the 30-minute check budget the query
# samples are smaller than the baseline's 10,000 ids (per-op values stay
# comparable; the sizes are recorded in each JSON as `knobs`). Override:
#   BENCH_SAMPLE (default 1000)  BENCH_READINESS_RUNS (2)  BENCH_REBUILDS (1)
#   BENCH_OWNER_SAMPLE (300)  BENCH_OWNER_READINESS_RUNS (1)
#   BENCH_OWNERS3_SAMPLE (100)  BENCH_OWNERS3_READINESS_RUNS (0)
#
# Usage: scripts/bench-ladybug.sh [OUT_DIR]
#   OUT_DIR defaults to $BENCH_OUT, else target/bench-ladybug/<UTC stamp>.
# Every store lives under one private temp root (removed at exit, owners
# stopped first). Exit: 0 measured and parity held; 1 a step or the parity
# check failed; 2 usage/infrastructure.
#
# MIT, James Dixson.
set -euo pipefail

[ "$#" -le 1 ] || { echo "usage: $0 [OUT_DIR]" >&2; exit 2; }
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
OUT="${1:-${BENCH_OUT:-$ROOT/target/bench-ladybug/$(date -u +%Y%m%dT%H%M%SZ)}}"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
ISSUE="$ROOT/apps/compat/issue.toml"
BASELINE="$ROOT/scripts/bench-ladybug/baseline-sqlite.json"
for f in "$ISSUE" "$BASELINE"; do [ -f "$f" ] || { echo "missing $f" >&2; exit 2; }; done
command -v uv >/dev/null 2>&1 || { echo "uv is required (comparison helper)" >&2; exit 2; }

# Ambient store/owner/Git selection never leaks in.
for v in $(env | sed -n 's/^\(PIM_[A-Z_]*\)=.*/\1/p'); do unset "$v"; done
# The product's default engine configuration is what is measured.
unset BENCH_BUFFER_POOL_BYTES
export BENCH_SAMPLE="${BENCH_SAMPLE:-1000}" BENCH_READINESS_RUNS="${BENCH_READINESS_RUNS:-2}" \
  BENCH_REBUILDS="${BENCH_REBUILDS:-1}" BENCH_OWNER_SAMPLE="${BENCH_OWNER_SAMPLE:-300}" \
  BENCH_OWNER_READINESS_RUNS="${BENCH_OWNER_READINESS_RUNS:-1}" \
  BENCH_OWNERS3_SAMPLE="${BENCH_OWNERS3_SAMPLE:-100}" \
  BENCH_OWNERS3_READINESS_RUNS="${BENCH_OWNERS3_READINESS_RUNS:-0}"

echo "== build (release, --locked): pim, pim-ladybug-bench"
if ! cargo build --release --locked -q -p pim-cli -p pim-regression --bin pim --bin pim-ladybug-bench \
  >"$OUT/build.log" 2>&1; then
  cat "$OUT/build.log" >&2
  exit 2
fi
TD="${CARGO_TARGET_DIR:-$ROOT/target}/release"
PIM="$TD/pim"
BENCH="$TD/pim-ladybug-bench"
for b in "$PIM" "$BENCH"; do [ -x "$b" ] || { echo "missing $b" >&2; exit 2; }; done

# Short private root (owner socket paths), owners stopped at exit.
T="$(mktemp -d /tmp/pimbench.XXXXXX)"
export PIM_OWNER_RUNTIME_DIR="$T/rt" PIM_OWNER_STATE_DIR="$T/st" PIM_OWNER_IDLE_TIMEOUT_MS=120000
cleanup() {
  local rc=$?
  for s in a b c; do
    [ -d "$T/$s" ] && "$PIM" --json owner stop --store-dir "$T/$s" >/dev/null 2>&1 || true
  done
  rm -rf "$T"
  exit "$rc"
}
trap cleanup EXIT

FAIL=0
# timed NAME CMD... : JSON on stdout -> $OUT/NAME.json, `time -l` -> NAME.time
timed() {
  local name="$1"; shift
  echo "== $name"
  if ! /usr/bin/time -l "$@" >"$OUT/$name.json" 2>"$OUT/$name.time"; then
    echo "   FAIL $name"; tail -20 "$OUT/$name.time" >&2; FAIL=1; return 1
  fi
}

{
  echo "host=$(hostname -s) $(uname -mrs)"
  sysctl -n machdep.cpu.brand_string hw.memsize 2>/dev/null || true
  rustc --version
  echo "native_lock_sha256=$(shasum -a 256 crates/pim-ladybug/native/ladybug-native.lock.json | awk '{print $1}')"
  git rev-parse HEAD 2>/dev/null || true
  date -u +%FT%TZ
} >"$OUT/environment.txt"

timed generate-a "$BENCH" generate "$T/a" "$ISSUE" || true
for s in b c; do timed "import-$s" "$BENCH" import "$T/a" "$T/$s" || true; done
for s in a b c; do du -sk "$T/$s" | awk '{print $1*1024}' >"$OUT/store-$s.bytes" 2>/dev/null || true; done
timed measure-a "$BENCH" measure "$T/a" "$ISSUE" || true
timed owner-a "$BENCH" owner "$T/a" "$ISSUE" "$PIM" || true
"$PIM" --json owner stop --store-dir "$T/a" >/dev/null 2>&1 || true
timed owners3 "$BENCH" owners3 "$T/a" "$T/b" "$T/c" "$ISSUE" "$PIM" || true
for s in a b c; do "$PIM" --json owner stop --store-dir "$T/$s" >/dev/null 2>&1 || true; done

# In-process idle RSS: three processes, each holding its own opened store.
echo "== hold (in-process idle RSS, three stores)"
pids=()
for s in a b c; do "$BENCH" hold "$T/$s" "$ISSUE" "$T/$s.ready" 6 >"$OUT/hold-$s.json" & pids+=($!); done
for s in a b c; do for _ in $(seq 1 600); do [ -f "$T/$s.ready" ] && break; sleep 0.1; done; done
sleep 1
: >"$OUT/idle-rss.txt"; total=0
for i in 0 1 2; do
  kb=$(ps -o rss= -p "${pids[$i]}" | tr -d ' ' || echo 0)
  echo "store-$i pid=${pids[$i]} rss_kb=$kb" >>"$OUT/idle-rss.txt"; total=$((total + kb))
done
echo "aggregate_rss_kb=$total" >>"$OUT/idle-rss.txt"
for p in "${pids[@]}"; do wait "$p" || FAIL=1; done

echo "== compare with the captured SQLite baseline"
if ! uv run -q --no-project python "$ROOT/scripts/bench-ladybug/compare.py" \
  --baseline "$BASELINE" --run "$OUT" --out "$OUT/comparison.json" --md "$OUT/summary.md"; then
  FAIL=1
fi
[ -f "$OUT/summary.md" ] && cat "$OUT/summary.md"
if [ "$FAIL" -ne 0 ]; then echo "bench-ladybug: FAIL ($OUT)"; exit 1; fi
echo "bench-ladybug: PASS ($OUT)"
