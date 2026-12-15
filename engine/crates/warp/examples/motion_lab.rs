//! Headless Warp Motion tour. Run from the repository root.
//! Pass a directory as the sole argument to export a 30 fps PNG sequence.
//! With no argument, report steady-state CPU and GPU samples without readback.
use app::{Controls, Game, Headless};
use std::path::PathBuf;
use std::time::Instant;

fn median(values: &mut [f64]) -> f64 {
    values.sort_unstable_by(f64::total_cmp);
    values[values.len() / 2]
}

fn main() -> Result<(), String> {
    let output = std::env::args_os().nth(1).map(PathBuf::from);
    if let Some(dir) = &output {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/motion-lab");
    let mut game = warp::LuaGame::load(&path, &Default::default(), None)?;
    let gpu = render::Gpu::new()?;
    let size = [1280, 720];
    let mut screen = Headless::new(&gpu, size, game.cfg.tick_rate)?;
    println!(
        "{} {:?}, {}x{}, one view",
        gpu.info.name, gpu.info.backend, size[0], size[1]
    );
    let input = [Controls::default()];
    let mut frame = 0;
    for (view, close, seconds) in [
        (1, false, 4),
        (2, false, 4),
        (3, false, 4),
        (4, true, 2),
        (4, false, 3),
    ] {
        game.command_line(&format!("lua state.view = {view}"))?;
        game.tick(&input);
        game.command_line(&format!("lua state.detail = {close}"))?;
        // Populate histories and compile render pipelines before timing.
        for _ in 0..12 {
            game.tick(&input);
            screen.render_at(&mut game, 1.)?;
        }
        gpu.wait();
        let mut tick = vec![];
        let mut total = vec![];
        let mut swarm = vec![];
        if output.is_none() {
            let renderer = screen.renderer().unwrap();
            renderer.set_async_gpu_profiling(&gpu, true)?;
            renderer.drain_gpu_profiles(&gpu);
        }
        for _ in 0..if output.is_some() { seconds * 30 } else { 90 } {
            let start = Instant::now();
            game.tick(&input);
            tick.push(start.elapsed().as_secs_f64() * 1000.);
            if let Some(dir) = &output {
                game.tick(&input);
                let rgba = screen.frame(&mut game)?;
                image::save_buffer(
                    dir.join(format!("{frame:04}.png")),
                    &rgba,
                    size[0],
                    size[1],
                    image::ColorType::Rgba8,
                )
                .map_err(|e| e.to_string())?;
                frame += 1;
            } else {
                for alpha in [0.5, 1.] {
                    screen.render_at(&mut game, alpha)?;
                    let samples = screen.renderer().unwrap().drain_gpu_profiles(&gpu).samples;
                    for sample in samples {
                        total.push(sample.covered_union_ms);
                        for pass in sample.intervals {
                            if pass.name.contains("swarm") {
                                swarm.push(pass.end_ms - pass.start_ms);
                            }
                        }
                    }
                }
            }
        }
        if !game.errors().is_empty() {
            return Err(format!("{:?} {:?}", game.errors(), game.logs()));
        }
        if output.is_none() {
            if total.is_empty() {
                return Err("No GPU timestamp samples".into());
            }
            println!(
                "view {view} close {close} / {} samples / median CPU tick {:.3} ms / GPU coverage {:.3} ms / swarm pass {:?} ms",
                total.len(),
                median(&mut tick),
                median(&mut total),
                (!swarm.is_empty()).then(|| median(&mut swarm))
            );
            screen
                .renderer()
                .unwrap()
                .set_async_gpu_profiling(&gpu, false)?;
        }
    }
    Ok(())
}
