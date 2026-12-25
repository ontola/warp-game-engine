#!/bin/bash
# v4-run.sh sideways | gg : version check (old new new old) and the Growing Guns 8-frame rhythm
cd /c/dev/wt/sun-turns || exit 1; P=C:/dev/perf/2026-12-25-sun-turns; R=$P/v4
busy() { tasklist | grep -iE '^(GameNight|vrserver|vrcompositor|rotorwash|spaceracer|terrain_fly|sideways|growing-guns|gg-)' && { echo "card in use, stop"; exit 9; }; tasklist | grep -iE '^(cargo|rustc)' | head -2; }
s() { busy; nvidia-smi --query-gpu=timestamp,clocks.gr,clocks.mem,temperature.gpu,power.draw,utilization.gpu --format=csv,noheader -lms 500 > $R/$2.smi.txt & S=$!
 KERN_MEADOW_FAR_BLADES=0 $P/bin/sideways-$1.exe play --smoke-render 900 --scenario $P/side-move-4v.toml --gpu-warmup 300 --gpu-profile $R/$2.gpu.jsonl > $R/$2.log 2>&1; echo "$(date +%T) $2 exit $?"; kill $S; }
g() { n=$1; shift; busy; env "$@" $P/bin/gg-6f4d1035.exe bench --seed 52 --graphics full --warp-humans --frames 300 --size 3840x2160 --views ${V:-4} --csv $R/$n > $R/$n.log 2>&1; echo "$(date +%T) $n exit $?"; }
if [ "$1" = sideways ]; then s ccc36218 sw-old.warm; s 6f4d1035 sw-new.warm; sleep 60; s ccc36218 sw-old.r1; sleep 60; s 6f4d1035 sw-new.r1; sleep 60; s 6f4d1035 sw-new.r2; sleep 60; s ccc36218 sw-old.r2
else g gg-default.warm X=1; g gg-default.r1 X=1; g gg-nostagger KERN_SUN_STAGGER=0; g gg-repeat KERN_SUN_REPEAT_LEVELS=1; g gg-levels1 KERN_SUN_LEVELS=1; V=1 g gg-1view X=1; g gg-default.r2 X=1; fi
