//! Native throughput and GPU timestamps on two identical deterministic runs.
//! `spellstorm_bench OUT.json [WIDTHxHEIGHT]`; the graphics level follows the
//! machine (`app::graphics::native_level`) unless SPELLSTORM_* or WARP_GRAPHICS say.
use kern::{Digest, Sim};
use spellstorm_app::{kits::Kits, live, play::Spellstorm};
use std::time::Instant;

fn digest(game: &Spellstorm) -> String {
    let mut d = Digest::default();
    game.world.digest(&mut d);
    d.hex16()
}

fn main() -> Result<(), String> {
    let path = std::env::args().nth(1).ok_or("output JSON path required")?;
    let gpu = render::Gpu::new()?;
    // An optional WIDTHxHEIGHT after the path, such as the rungs adaptive
    // quality picks on a Retina screen (2365x1440 down to 1583x964).
    let size = match std::env::args().nth(2) {
        Some(s) => {
            let (w, h) = s.split_once('x').ok_or("size is WIDTHxHEIGHT")?;
            [w.parse().map_err(|_| "bad width")?, h.parse().map_err(|_| "bad height")?]
        }
        None => [1920, 1080],
    };
    let (warmup, n) = (180, 600);
    let mut reports = vec![];
    for (biome, seed, boss) in [(0, 11, false), (5, 3, true)] {
        let start = || -> Result<_, String> {
            let mut g = Spellstorm::new(Kits::load(None)?, 0, 4, seed);
            g.menu.open = false;
            g.world.run.biome_index = biome;
            g.world.enter_level();
            if boss {
                g.step(&[]);
                g.world.skip_to(-1.);
            }
            Ok(g)
        };
        // Throughput includes the final queue drain. Per-frame intervals are
        // tick + draw + submission (and backpressure), without a fence per frame.
        let (wall_ms, times, state) = {
            let mut game = start()?;
            let mut h = app::Headless::new(&gpu, size, 60.)?;
            for _ in 0..warmup {
                game.step(&[]);
                h.render_at(&mut game, 1.)?;
            }
            let status = h.renderer().unwrap().upscale_status();
            assert_eq!(status.mode, render::upscale::UpscaleMode::Native);
            assert!(status.views.iter().all(|v| v.input == v.output));
            let mut times = Vec::with_capacity(n as usize);
            gpu.wait();
            let start = Instant::now();
            let mut last = start;
            for _ in 0..n {
                game.step(&[]);
                h.render_at(&mut game, 1.)?;
                let now = Instant::now();
                times.push((now - last).as_secs_f64() * 1000.);
                last = now;
            }
            gpu.wait();
            (
                start.elapsed().as_secs_f64() * 1000. / n as f64,
                times,
                digest(&game),
            )
        };
        // The low tier records no timestamps: keep its wall time, without GPU.
        let mut game = start()?;
        let report = match app::profile::bench(&mut game, &gpu, size, warmup, n, 60.) {
            Ok(r) => { assert_eq!(state, digest(&game)); r }
            Err(e) if e.contains("timestamp") => serde_json::json!({"summary": {}, "gpu_samples": 0, "errors": [e], "dropped": 0}),
            Err(e) => return Err(e),
        };
        let mut sorted = times.clone();
        sorted.sort_unstable_by(f64::total_cmp);
        let tail = &sorted[sorted.len() - sorted.len().div_ceil(100)..];
        let low = 1000. * tail.len() as f64 / tail.iter().sum::<f64>();
        let r = serde_json::json!({
            "gpu":gpu.info.name, "backend":format!("{:?}",gpu.info.backend), "lite":live::lite(),
            "forward":live::forward(), "size":size, "bots":4, "seed":seed, "biome":biome,
            "boss":boss, "digest":state, "frames":n, "warmup":warmup, "wall_ms":wall_ms,
            "slowest_percent_fps":low, "submit_intervals_ms":times,
            "gpu_ms":report["summary"]["gpu.covered_interval_ms"], "gpu_samples":report["gpu_samples"],
            "errors":report["errors"], "dropped":report["dropped"], "summary":report["summary"]
        });
        eprintln!(
            "biome {biome}, {state}: {wall_ms:.3} ms, 1% {low:.1}, GPU {}",
            r["gpu_ms"]
        );
        reports.push(r);
    }
    std::fs::write(path, serde_json::to_string_pretty(&reports).unwrap()).map_err(|e| e.to_string())
}
