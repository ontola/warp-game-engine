#!/bin/bash
# s5-cap.sh VIEWS NAME FRAME [ENV=..]: forest road from tick 5800, one full PNG at FRAME (1-based). One frame a run: the capture stops the run.
Q=/c/dev/perf/2026-12-25-render-refactor-2; P='C:\dev\perf\2026-12-25-render-refactor-2'; V=$1 N=$2 F=$3; shift 3
sed "s/^capture_frames.*/capture_frames = [$F]/; s/^start_tick.*/start_tick = 5800/; s/^frames.*/frames = 700/" $Q/side-cap-${V}v.toml > $Q/side-cap-tmp.toml
cd /c/dev/wt/render-costs; env "$@" target/release/sideways.exe play --smoke-render 700 --scenario "$P\\side-cap-tmp.toml" --scenario-output "$P\\s5-${V}v-$N" > $Q/s5-${V}v-$N.f$F.log 2>&1
f=$Q/s5-${V}v-$N/frame-$(printf %06d $F).png; [ -f "$f" ] && echo "ok ${V}v $N $F" || { echo "MISSING ${V}v $N $F"; tail -2 $Q/s5-${V}v-$N.f$F.log; }
