#!/bin/bash
# series 7: Growing Guns split-screen sun level turns. usage: s7-run.sh time|shots
cd /c/dev/wt/sun-turns; O=C:/dev/perf/2026-12-25-sun-turns/s7
b() { exe=$1; name=$2; shift 2; env $ENVV ./target/release/gg-$exe.exe bench --seed 52 --graphics full --warp-humans --frames 300 --size 3840x2160 "$@" > $O/$name.log 2>&1; echo "$(date +%T) $name exit $?"; }
if [ "$1" = time ]; then
 b before warm --views 4 --csv $O/warm; rm -f $O/warm*
 for r in 1 2 3; do for v in before after; do b $v 4v-$v-r$r --views 4 --csv $O/4v-$v-r$r; done; done
 ENVV=KERN_SUN_STAGGER=0 b after 4v-after-nostagger --views 4 --csv $O/4v-after-nostagger
 ENVV=KERN_SUN_LEVELS=1 b after 4v-after-levels1 --views 4 --csv $O/4v-after-levels1
else
 for v in before after; do for n in 4 1; do mkdir -p $O/shots-${n}v-$v; b $v shots-${n}v-$v --views $n --shots ${SHOTS:-240,245,246,247,248,253,261} --shot-dir $O/shots-${n}v-$v; done; done
fi
