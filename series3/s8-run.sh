#!/bin/bash
# Chopper Duo, 2 split-screen views on the sun clipmap, 4K
cd /c/dev/wt/sun-turns; O=C:/dev/perf/2026-12-25-sun-turns/s8
for r in warm r1 r2 r3; do for v in before after; do
 ./target/release/rw-$v.exe --players 2 --at-objective --hot --size 3840x2160 --do "autocrew; frames 600; time 400 $O/$v-$r; shot $O/$v-$r.png" > $O/$v-$r.log 2>&1; echo "$(date +%T) $v $r exit $?"; done; done
