# Warp diagnostics

Run from the repository root. Python tools require Python 3.11+.
Use a fresh output directory for each run and run GPU workloads serially.

- `preflight.py [--fix]`: before a push. Repairs copies that must stay equal, checks docs and
  `INDEX.md`, and prints the compile and test commands CI runs for your changes. Seconds, no build.
- `drive-capture.py inspect` identifies source geometry at a Sideways F12 pixel. `drive-capture.py relight` compares the marked surface with individual lighting controls disabled. `drive-capture.py compare` replays the recorded input against another revision. [Arguments and output files](../docs/warp-cli.md#sideways-feedback).
- `render-suite.py`: one fixed world from fixed cameras: per-pass GPU times, counters,
  memory and pictures, with diffs between runs. See
  [render suite](../docs/render-suite.md).
- `run-frame-scenario.py`: runs an already built game with a declarative scene.
- `frame-budget.py`: GPU passes, CPU phases, cadence and diagnostic-frame filtering.
- `frame-hitches.py`: visible gameplay cadence tails, preceding CPU work and
  frame-ID-matched GPU foliage-page timings; JSON output.
- `render-category-report.py`: controlled colour-geometry omission comparisons.
- `iteration-report.py`: startup, cache, build and frame evidence.
- `profile-report.py`: offline per-frame CPU/GPU graphs and pass-cost comparisons
  from `app::profile::bench`, without full-frame pixel readback. See
  [native profiling](../docs/native-profiling.md) for capture commands and limits.

See [frame-budget.md](frame-budget.md) for contracts and limitations.
Sideways launchers and Splitscreen Club acceptance tools live in
[`games/sideways/tools`](../../games/sideways/tools/).
Scene definitions live in `games/sideways/scenarios/`.

```powershell
python engine/tools/frame-hitches.py path/to/frames.jsonl --out path/to/hitches.json
```

The hitch report excludes loading, pause, warmup, hidden/unpresented frames,
synchronous diagnostics and section/camera transitions. Both cadence endpoints
must qualify, so the interval immediately after capture/readback is excluded.
Use `--skip-frames N` for extra warmup per segment, `--top N` to bound outlier
details, and repeat `--camera-transition-call CALL_ID` for known cuts absent
from the trace metadata. Without `--out`, JSON goes to stdout; `--force` permits
replacing a report. See [the r61 investigation](../docs/log/frame-hitches-r61.md) for
measured examples and the CPU/GPU alignment contract.
