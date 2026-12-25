#!/bin/bash
# After the go only: s6-run.sh HEAD. Build, 14 captures (cache on / off), nothing else.
Q=/c/dev/perf/2026-12-25-render-refactor-2; cd $Q
[ -f /c/dev/wt/render-costs/target/release/sideways-aed9ac24.exe ] || { echo "no aed9 exe"; exit 1; }
bash s5-build.sh $1 || exit 1; rm -rf s5-?v-s6-on s5-?v-s6-off
for x in "4 343" "4 344" "4 345" "4 372" "4 373" "4 374" "1 347"; do set -- $x; bash s5-cap.sh $1 s6-on $2 X=1; bash s5-cap.sh $1 s6-off $2 KERN_STATIC_SUN_CACHE=0; done
