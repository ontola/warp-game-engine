#!/bin/bash
# Far grass blades: A = KERN_MEADOW_FAR_BLADES=0, B = default. fb-run.sh time | cap
W=/c/dev/wt/sun-turns; X=$W/target/release/sideways-far.exe; P=C:/dev/perf/2026-12-25-sun-turns; R=$P/fb; cd $W || exit 1
busy() { tasklist | grep -iE '^(terrain_fly|vrserver|rotorwash|spaceracer|growing)' && { echo "card in use, stop"; exit 9; }; }
e() { [ $1 = A ] && echo KERN_MEADOW_FAR_BLADES=0 || echo X=1; }
m() { busy; env $(e $2) $X play --smoke-render 900 --scenario $P/side-move-$1v.toml --gpu-warmup 300 --gpu-profile $R/$1v-$2.$3.gpu.jsonl --state-out $R/$1v-$2.$3.state.json > $R/$1v-$2.$3.log 2>&1; echo "$(date +%T) $1v $2 $3 exit $?"; }
if [ "$1" = time ]; then m 4 A warm; m 4 B warm; m 4 A r1; m 4 B r1; m 4 B r2; m 4 A r2; m 1 A warm; m 1 B warm; m 1 A r1; m 1 B r1
else for f in 850 851 852 853 854 855 856 857; do for v in A B; do busy; sed "s/^capture_frames.*/capture_frames = [$f]/" $P/side-cap-4v.toml > $P/side-cap-tmp.toml
 env $(e $v) $X play --smoke-render 900 --scenario $P/side-cap-tmp.toml --scenario-output $R/cap-$v > $R/cap-$v.$f.log 2>&1; ls $R/cap-$v/frame-000$f.png || tail -1 $R/cap-$v.$f.log; done; done; fi
