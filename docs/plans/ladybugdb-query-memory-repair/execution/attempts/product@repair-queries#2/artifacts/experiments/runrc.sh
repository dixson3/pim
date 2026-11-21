#!/bin/bash
# usage: runrc.sh <copy> <label> <seconds> [test filter args...]
# Runs the copy's recovery_contract binary serially until <seconds> elapse;
# prints one line per run and a summary. Disposable diagnostic only.
S=/private/tmp/claude-501/-Users-james-workspace-dixson3-pim-ladybugdb-option-b/cc53e946-a181-45a6-ab9c-11ef9a510a70/scratchpad
c=$1; label=$2; secs=$3; shift 3
bin=$(ls $S/$c/target/debug/build/pim-ladybug/*/out/recovery_contract-* | grep -v '\.d$' | head -1)
out=$S/rc-$label.log; : > $out
end=$(( $(date +%s) + secs )); n=0; f=0; wal=0
cd $S/$c/crates/pim-ladybug
while [ $(date +%s) -lt $end ]; do
  n=$((n+1))
  "$bin" "$@" > $S/rc-$label-run.log 2>&1; rc=$?
  if [ $rc -ne 0 ]; then f=$((f+1)); cp $S/rc-$label-run.log $S/rc-$label-fail-$n.log; fi
  grep -q "WAL file is corrupted" $S/rc-$label-run.log && wal=$((wal+1))
  echo "run $n exit=$rc" >> $out
done
echo "SUMMARY $label runs=$n failed=$f wal_corrupted=$wal" | tee -a $out
