#!/bin/bash
# Step 4: frames N-1, N, N+1 round the first redraw of a kind after frame 305, default (on) and cache off. KIND recentred (12 runs) or repinned (12 more)
Q=/c/dev/perf/2026-12-25-render-refactor-2; cd $Q; K=${1:-recentred}
for v in 1 4; do n=$(python s5-look.py find $v $K) || exit 1; echo "${v}v $K redraw at frame $n"; echo $n > s5-redraw-$v-$K.txt
  for f in $((n-1)) $n $((n+1)); do bash s5-cap.sh $v $K-on $f X=1; bash s5-cap.sh $v $K-off $f KERN_STATIC_SUN_CACHE=0; done; done
