# Host tick cost for 768 street residents

On 9 December 2026 we compared the Luau host at `715611a4` with shared crowd snapshots at `81757bfb`. The host ran on an Apple M1 Pro with macOS 27.0.1 and Rust 1.100.1, using the repository's Cargo test profile.

A headless game held one street pool with 768 residents walking one metre along X. Luau replaced the pool's walking paths every 12 ticks. At 30 Hz every host tick produced a network frame. Each follower occupied one seat at a logical 1280 × 720. An in-memory host link serialized each message with postcard. The timing includes simulation, pool replacement, per-couch differencing, HUD preparation and encoding.

| Followers | CPU time per host tick before | CPU time per host tick after |
| --- | ---: | ---: |
| 1 | 151.4 µs | 150.2 µs |
| 3 | 219.0 µs | 206.3 µs |

Each process warmed up for 120 ticks, then took eleven samples of 600 ticks using the host thread's CPU clock. We ran each binary four times in the order A B B A B A A B. The table gives the median of the four process medians. At three followers every new run (203.9–209.3 µs) was faster than every baseline run (213.6–220.8 µs). At one follower the ranges overlapped.
