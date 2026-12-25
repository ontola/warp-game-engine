# cap2.sh VIEWS NAME START : start at race tick START, capture frame 320 of 330 as a full PNG
Q=/c/dev/perf/2026-12-25-render-refactor-2; P='C:\dev\perf\2026-12-25-render-refactor-2'
sed "s/^capture_frames.*/capture_frames = [320]/; s/^start_tick.*/start_tick = $3/; s/^frames.*/frames = 330/" $Q/side-cap-$1v.toml > $Q/side-cap-tmp.toml
cd /c/dev/wt/render-costs; target/release/sideways.exe play --smoke-render 330 --scenario "$P\\side-cap-tmp.toml" --scenario-output "$P\\cap-$1v-$2-s$3" > $Q/cap-$1v-$2-s$3.log 2>&1; ls $Q/cap-$1v-$2-s$3
