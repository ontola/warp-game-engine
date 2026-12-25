//! Repeatable native-resolution diagnostics shared by all games.
//! No pixel readback, adaptation, or window presentation. CPU and GPU overlap;
//! the serialized completion wait is reported separately, never called FPS.
use crate::{Controls, Game, Headless};
use render::Gpu;
use serde::Serialize;
use std::collections::BTreeMap;
use web_time::Instant;

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct DrawTimings {
    pub game_ms: f64,
    pub render_ms: f64,
    pub hud_ms: f64,
    pub present_ms: f64,
    /// HUD vertices and text runs drawn this frame.
    pub hud_vertices: usize,
    pub hud_text_runs: usize,
}

/// Nearest-rank percentiles, with all individual samples retained in the report.
pub fn distribution(values: &[f64]) -> serde_json::Value {
    if values.is_empty() {
        return serde_json::Value::Null;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let percentile = |p: f64| {
        sorted[((p * sorted.len() as f64).ceil() as usize)
            .saturating_sub(1)
            .min(sorted.len() - 1)]
    };
    serde_json::json!({"samples": sorted.len(), "mean": sorted.iter().sum::<f64>() / sorted.len() as f64,
        "p50": percentile(0.5), "p95": percentile(0.95), "p99": percentile(0.99), "max": sorted.last()})
}

fn require_native(status: &render::upscale::UpscaleStatus) -> Result<(), String> {
    if status.mode != render::upscale::UpscaleMode::Native
        || status.views.iter().any(|v| v.input != v.output)
    {
        return Err("native profiling cannot include reconstructed or scaled views".into());
    }
    Ok(())
}

/// [`bench_driven`] with idle controllers: the game's initial state (e.g. demo
/// AI) is the scenario.
pub fn bench(
    game: &mut dyn Game,
    gpu: &Gpu,
    size: [u32; 2],
    warmup: u32,
    frames: u32,
    tick_hz: f32,
) -> Result<serde_json::Value, String> {
    bench_driven(game, gpu, size, warmup, frames, tick_hz, &mut |game, _| {
        Ok(vec![Controls::default(); game.local_players()])
    })
}

/// One simulation tick per rendered frame, beside the encoding for a game
/// that allows it ([`Game::beside`]), as in the window. `drive` returns every seat's
/// controls for a frame and may set up the scene; it runs outside the timed
/// interval. No screenshot enters the sample set.
pub fn bench_driven(
    game: &mut dyn Game,
    gpu: &Gpu,
    size: [u32; 2],
    warmup: u32,
    frames: u32,
    tick_hz: f32,
    drive: &mut dyn FnMut(&mut dyn Game, u32) -> Result<Vec<Controls>, String>,
) -> Result<serde_json::Value, String> {
    if frames == 0 || warmup == 0 || size.contains(&0) || !tick_hz.is_finite() || tick_hz <= 0. {
        return Err(
            "profiling needs nonzero dimensions, warmup, samples and a positive tick rate".into(),
        );
    }
    let total = warmup
        .checked_add(frames)
        .ok_or("profile frame count overflow")?;
    let mut headless = Headless::new(gpu, size, tick_hz)?;
    let mut cpu = Vec::new();
    let mut gpu_frames = Vec::new();
    let mut columns: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut drops = 0;
    let mut errors = 0;
    let mut pending = 0;
    for id in 0..total {
        if let Some(renderer) = headless.renderer() {
            renderer.set_gpu_profile_frame_id(u64::from(id));
        }
        let controls = drive(game, id)?;
        // The first picture needs a tick before it.
        let beside = id > 0 && crate::beside_enabled() && game.beside().is_some();
        let started = Instant::now();
        let (draw, tick_ms) = if beside {
            let (draw, tick_ms) = headless.render_beside(game, 1., Some(&controls))?;
            (draw, tick_ms.unwrap_or(0.))
        } else {
            game.tick(&controls);
            let tick_ms = started.elapsed().as_secs_f64() * 1000.;
            (headless.render_at(game, 1.)?, tick_ms)
        };
        let cpu_ms = started.elapsed().as_secs_f64() * 1000.;
        let waiting = Instant::now();
        gpu.wait();
        let wait_ms = waiting.elapsed().as_secs_f64() * 1000.;
        let renderer = headless.renderer().unwrap();
        require_native(&renderer.upscale_status())?;
        if let Some((spans, _)) = renderer.cpu_spans() {
            if id >= warmup {
                for (name, ms) in spans {
                    columns
                        .entry(format!("renderer_cpu.{name}_ms"))
                        .or_default()
                        .push(ms);
                }
            }
        }
        // Every frame: a renderer the game put in its place starts with timing off.
        renderer.set_async_gpu_profiling(gpu, true)?;
        let drain = renderer.drain_gpu_profiles(gpu);
        drops = drain.dropped;
        errors = drain.errors;
        pending = drain.pending;
        for sample in drain
            .samples
            .into_iter()
            .filter(|s| s.frame_id >= u64::from(warmup))
        {
            if sample.output_size != size {
                return Err(format!(
                    "native resolution changed: {:?} != {:?}",
                    sample.output_size, size
                ));
            }
            columns
                .entry("gpu.instrumented_ms".into())
                .or_default()
                .push(sample.instrumented_gpu_ms);
            columns
                .entry("gpu.covered_interval_ms".into())
                .or_default()
                .push(sample.covered_interval_ms);
            for (name, ms) in &sample.gpu_ms {
                columns
                    .entry(format!("gpu.{name}_ms"))
                    .or_default()
                    .push(*ms);
            }
            let intervals: Vec<_> = sample.intervals.iter().map(|s| serde_json::json!({"name":s.name,"start_ms":s.start_ms,"end_ms":s.end_ms,"parent":s.parent,"view":s.view_index})).collect();
            gpu_frames.push(serde_json::json!({"frame": sample.frame_id, "size": sample.output_size, "views":sample.views,"intervals":intervals}));
        }
        if id >= warmup {
            for (name, value) in [
                ("tick", tick_ms),
                ("game_draw", draw.game_ms),
                ("render_encode", draw.render_ms),
                ("hud", draw.hud_ms),
                ("present_encode", draw.present_ms),
                ("submit_total", cpu_ms),
                ("completion_wait", wait_ms),
            ] {
                columns
                    .entry(format!("cpu.{name}_ms"))
                    .or_default()
                    .push(value);
            }
            cpu.push(serde_json::json!({"frame":id,"tick_ms":tick_ms,"draw":draw,"submit_total_ms":cpu_ms,"completion_wait_ms":wait_ms}));
        }
    }
    let summary: BTreeMap<_, _> = columns.iter().map(|(k, v)| (k, distribution(v))).collect();
    Ok(
        serde_json::json!({"schema":"warp.native-profile.v1","size":size,"reconstruction":"native","tick_hz":tick_hz,"tick_beside":crate::beside_enabled() && game.beside().is_some(),"warmup":warmup,"frames":frames,
        "gpu_samples":gpu_frames.len(),"dropped":drops,"errors":errors,"pending":pending,"summary":summary,"cpu_frames":cpu,"gpu_frames":gpu_frames,
        "note":"Native output; no dynamic resolution or pixel readback. CPU wall time includes scheduling/driver work. GPU timestamps exclude HUD/presentation. Serialized completion wait is not gameplay FPS; CPU and GPU costs are not additive."}),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn reconstructed_views_cannot_be_reported_as_native() {
        use render::upscale::{UpscaleMode, UpscaleStatus, UpscaleViewStatus};
        let mut s = UpscaleStatus {
            mode: UpscaleMode::Native,
            views: vec![UpscaleViewStatus {
                input: [3840, 2160],
                output: [3840, 2160],
            }],
        };
        assert!(super::require_native(&s).is_ok());
        s.mode = UpscaleMode::DlssQuality;
        assert!(super::require_native(&s).is_err());
        s.mode = UpscaleMode::Native;
        s.views[0].input = [1920, 1080];
        assert!(super::require_native(&s).is_err());
    }
    #[test]
    fn percentiles_keep_outliers_and_handle_empty() {
        assert!(super::distribution(&[]).is_null());
        let d = super::distribution(&[4., 1., 100., 2.]);
        assert_eq!(d["p50"], 2.);
        assert_eq!(d["p95"], 100.);
        assert_eq!(d["mean"], 26.75);
    }
}
