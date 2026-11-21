#!/usr/bin/env bash
# Non-default characterisation: 512 MiB buffer pool (product default 64 MiB fails on this history).
set -u
R=/Users/james/workspace/dixson3/pim-ladybugdb-option-b
BENCH=$R/target/release/pim-ladybug-bench; PIM=$R/target/release/pim; ISSUE=$R/apps/compat/issue.toml
OUT=/tmp/dr-logs/char512; mkdir -p $OUT
T=$(mktemp -d /tmp/pimc.XXXX)
export PIM_OWNER_RUNTIME_DIR=$T/rt PIM_OWNER_STATE_DIR=$T/st PIM_OWNER_IDLE_TIMEOUT_MS=120000
export BENCH_BUFFER_POOL_BYTES=536870912 BENCH_SAMPLE=1000 BENCH_READINESS_RUNS=2 BENCH_REBUILDS=1 BENCH_OWNER_SAMPLE=300 BENCH_OWNER_READINESS_RUNS=1 BENCH_OWNERS3_SAMPLE=100 BENCH_OWNERS3_READINESS_RUNS=0
cp -R /tmp/drx-512 $T/a
cp /tmp/dr-logs/p512-gen.json $OUT/generate-a.json; cp /tmp/dr-logs/p512-gen.err $OUT/generate-a.time
t(){ n=$1; shift; echo "== $n $(date +%T)"; /usr/bin/time -l "$@" > $OUT/$n.json 2> $OUT/$n.time; echo "   rc=$?"; }
for s in b c; do t import-$s $BENCH import $T/a $T/$s; done
for s in a b c; do du -sk $T/$s | awk '{print $1*1024}' > $OUT/store-$s.bytes; done
t measure-a $BENCH measure $T/a $ISSUE
t owner-a $BENCH owner $T/a $ISSUE $PIM
$PIM --json owner stop --store-dir $T/a >/dev/null 2>&1
t owners3 $BENCH owners3 $T/a $T/b $T/c $ISSUE $PIM
for s in a b c; do $PIM --json owner stop --store-dir $T/$s >/dev/null 2>&1; done
pids=(); for s in a b c; do $BENCH hold $T/$s $ISSUE $T/$s.ready 6 > $OUT/hold-$s.json & pids+=($!); done
for s in a b c; do for _ in $(seq 1 900); do [ -f $T/$s.ready ] && break; sleep 0.1; done; done; sleep 1
: > $OUT/idle-rss.txt; tot=0; for i in 0 1 2; do kb=$(ps -o rss= -p ${pids[$i]} | tr -d ' '); echo "store-$i pid=${pids[$i]} rss_kb=$kb" >> $OUT/idle-rss.txt; tot=$((tot+kb)); done; echo "aggregate_rss_kb=$tot" >> $OUT/idle-rss.txt; wait
cp $R/target/../scripts/bench-ladybug/baseline-sqlite.json $OUT/ 2>/dev/null
cd $R && uv run -q --no-project python scripts/bench-ladybug/compare.py --baseline scripts/bench-ladybug/baseline-sqlite.json --run $OUT --out $OUT/comparison.json --md $OUT/summary.md; echo "compare rc=$?"
rm -rf $T
echo CHAR-DONE
