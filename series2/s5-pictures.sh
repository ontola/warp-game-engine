#!/bin/bash
# Step 3 captures (repeat1 = A, default = B, repeat1 again = noise) and the scout run that logs redraws and the driven line
Q=/c/dev/perf/2026-12-25-render-refactor-2; P='C:\dev\perf\2026-12-25-render-refactor-2'; cd $Q
for v in 1 4; do
  bash s5-cap.sh $v A 320 KERN_SUN_REPEAT_LEVELS=1; bash s5-cap.sh $v B 320 X=1; bash s5-cap.sh $v A2 320 KERN_SUN_REPEAT_LEVELS=1
  sed "/^capture_frames/d; /^\[capture\]/d; /^format/d; /^max_width/d; s/^start_tick.*/start_tick = 5800/; s/^frames.*/frames = 700/" side-cap-${v}v.toml > s5-scout-${v}v.toml
  rm -f s5-scout-${v}v.gpu.jsonl
  (cd /c/dev/wt/render-costs; target/release/sideways.exe play --smoke-render 700 --scenario "$P\\s5-scout-${v}v.toml" --gpu-warmup 300 --gpu-profile "$P\\s5-scout-${v}v.gpu.jsonl" > $Q/s5-scout-${v}v.log 2>&1); echo "scout ${v}v exit $?"
done
