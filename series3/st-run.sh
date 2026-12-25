#!/bin/bash
# Step 0: still sun map in strips (default) against whole (KERN_STILL_SUN_STRIPS=1). usage: st-run.sh time | cap NAME STRIPS FRAME...
W=/c/dev/wt/sun-turns; X=$W/target/release/sideways-strips.exe; P=C:/dev/perf/2026-12-25-sun-turns; R=$P/st; cd $W || exit 1
busy() { tasklist | grep -iE '^(terrain_fly|vrserver|rotorwash|spaceracer|growing)' && { echo "card in use, stop"; exit 9; }; }
if [ "$1" = time ]; then
 for r in warm r1 r2; do for v in strips whole; do busy; e=X=1; [ $v = whole ] && e=KERN_STILL_SUN_STRIPS=1
  env $e $X play --smoke-render 900 --scenario $P/side-move-4v.toml --gpu-warmup 300 --gpu-profile $R/$v.$r.gpu.jsonl --state-out $R/$v.$r.state.json > $R/$v.$r.log 2>&1; echo "$(date +%T) $v $r exit $?"; done; done
 for r in c1 c2; do for v in strips whole; do busy; e=X=1; [ $v = whole ] && e=KERN_STILL_SUN_STRIPS=1
  env $e $X play --smoke-render 900 --scenario $P/side-move-4v.toml --frame-profile $R/$v.$r.cpu.jsonl > $R/$v.$r.log 2>&1; echo "$(date +%T) cpu $v $r exit $?"; done; done
else
 n=$2 s=$3; shift 3; for f in "$@"; do busy; sed "s/^capture_frames.*/capture_frames = [$f]/" $P/side-cap-4v.toml > $P/side-cap-tmp.toml
  env KERN_STILL_SUN_STRIPS=$s $X play --smoke-render 900 --scenario $P/side-cap-tmp.toml --scenario-output $R/cap-$n > $R/cap-$n.$f.log 2>&1; ls $R/cap-$n/*$(printf %06d $f).png || tail -2 $R/cap-$n.$f.log; done
fi
