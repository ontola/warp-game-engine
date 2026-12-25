# After the go and the build: forest road, 1 and 4 views, cache off (A), default (B), and off again (A2)
Q=/c/dev/perf/2026-12-25-render-refactor-2; cd $Q
for v in 1 4; do KERN_STATIC_SUN_CACHE=0 bash cap2.sh $v fA 5800; bash cap2.sh $v fB 5800; KERN_STATIC_SUN_CACHE=0 bash cap2.sh $v fA2 5800; done
