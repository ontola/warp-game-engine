#!/bin/bash
# per view transparency time, triangle count, pass left out, pass without near sun maps
cd /c/dev/wt/sun-turns; O=C:/dev/perf/2026-12-25-sun-turns/s7
g() { n=$1; shift; env "$@" ./target/release/gg-diag.exe bench --seed 52 --graphics full --warp-humans --frames 240 --size 3840x2160 --views ${V:-4} --csv $O/$n > $O/$n.log 2>&1; echo "$(date +%T) $n exit $?"; }
g d-base X=1; g d-count DIAG_COUNT=1; g d-notransp DIAG_NO_TRANSPARENCY=1; g d-nearoff DIAG_NEAR_OFF=1; V=2 g d-base-2v X=1
