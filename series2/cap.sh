# cap.sh VIEWS NAME FRAME : one hidden run, one full PNG (the capture metadata step fails after the PNG is written, so one frame a run)
Q=/c/dev/perf/2026-12-25-render-refactor-2; P='C:\dev\perf\2026-12-25-render-refactor-2'
sed "s/^capture_frames.*/capture_frames = [$3]/" $Q/side-cap-$1v.toml > $Q/side-cap-tmp.toml
cd /c/dev/wt/render-costs; target/release/sideways.exe play --smoke-render 900 --scenario "$P\\side-cap-tmp.toml" --scenario-output "$P\\cap-$1v-$2" > $Q/cap-$1v-$2.log 2>&1; ls $Q/cap-$1v-$2
