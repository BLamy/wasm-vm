#!/bin/zsh
# Verifier interleaved run: gen5 (8125) / gen4 (8136), two loads each, sequential.
cd /Users/blamy/Documents/Codex/wasm-vm
V=evidence/e5-t46/verifier
for i in 1 2; do
  for side in "8125 gen5" "8136 gen4"; do
    p=${side%% *}; g=${side##* }
    node tools/perf/desktop-latency.mjs --url http://127.0.0.1:$p --app /app.html --query=\&net=0 --scenarios click,type,node,idle --n 8 --idle-s 30 --label v-$g-$i --out $V/perf-$g-$i.json > $V/perf-$g-$i.log 2>&1
    echo "$g-$i exit $?" >> $V/perf-run.status
  done
done
