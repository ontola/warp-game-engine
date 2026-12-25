#!/bin/bash
# Sideways 4 views 4K moving race. usage: sw-run.sh 1 | 2 . Only after the go.
W=/c/dev/wt/sun-turns; X=$W/target/release/sideways-main.exe; P=C:/dev/perf/2026-12-25-sun-turns; R=$P/sw; B=$W/games/sideways/data/render-baseline.toml
cd $W || exit 1
busy() { tasklist | grep -iE '^(terrain_fly|vrserver|rotorwash|spaceracer|growing)' && { echo "card in use, stop"; exit 9; }; }
m() { n=$1; sc=$2; shift 2; busy; if [ -e $R/$n.gpu.jsonl ]; then mv $R/$n.gpu.jsonl $R/$n.gpu.jsonl.old; fi
  env $ENVV $X play --smoke-render 900 --scenario $P/$sc.toml --gpu-warmup 300 --gpu-profile $R/$n.gpu.jsonl --state-out $R/$n.state.json "$@" > $R/$n.log 2>&1; echo "$(date +%T) $n exit $?"; }
c() { n=$1; f=$2; shift 2; busy; sed "s/^capture_frames.*/capture_frames = [$f]/; s/^hud = false/hud = false\nupscale = \"${U:-native}\"/" $P/side-cap-4v.toml > $P/side-cap-tmp.toml
  env $ENVV $X play --smoke-render 900 --scenario $P/side-cap-tmp.toml --scenario-output $R/cap/$n "$@" > $R/cap-$n.$f.log 2>&1; ls $R/cap/$n/frame-*$f.png; }
grass() { git show HEAD:games/sideways/data/render-baseline.toml | awk -v k="$1" -v v="$2" '/^\[/{s=$0} {if(s=="[grass]" && $1==k) print k" = "v; else print}' > $B; }
if [ "$1" = 1 ]; then
  for r in warm r1 r2; do for u in native temporal-quality dlss-quality; do m up-$u.$r up-$u; done; done
  for u in native temporal-quality dlss-quality; do for f in 480 850; do U=$u c up-$u $f; done; done
else
  m gr-base side-move-4v; m gr-halfsize side-move-4v-half
  for kv in "distance_scale 0.5" "distance_scale 0.25" "density 0.275" "lod_pixels 8.0" "size_scale 1.0"; do set -- $kv; grass $1 $2; t=gr-$1-$2; m $t side-move-4v; c $t 850; done
  git checkout -q -- games/sideways/data/render-baseline.toml
  ENVV="SIDEWAYS_MEADOW_BLADE_BUDGET=360"; m gr-budget360 side-move-4v; c gr-budget360 850
  ENVV="SIDEWAYS_MEADOW_WINDSWEPT_RADIUS=100"; m gr-radius100 side-move-4v; c gr-radius100 850
  ENVV="SIDEWAYS_GRASS_DETAIL=extended"; m gr-detail-extended side-move-4v; tail -2 $R/gr-detail-extended.log
fi
