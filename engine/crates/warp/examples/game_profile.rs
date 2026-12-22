//! Native CPU and GPU cost per pass of any Luau game (engine/docs/native-profiling.md).
//! cargo run --release --locked -p warp --example game_profile -- GAME_DIR PLAYERS WIDTH HEIGHT OUT.json [TOUR.json]
use warp::{LuaGame, Overrides};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let ([dir, players, width, height, out], tour) = match args.as_slice() {
        [a, b, c, d, e] => ([a, b, c, d, e], None),
        [a, b, c, d, e, tour] => ([a, b, c, d, e], Some(tour)),
        _ => return Err("GAME_DIR PLAYERS WIDTH HEIGHT OUT.json [TOUR.json]".into()),
    };
    let tour: Option<app::tour::Tour> = tour
        .map(|path| {
            let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
            serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))
        })
        .transpose()?;
    let number = |s: &String| s.parse::<u32>().map_err(|e| format!("{s}: {e}"));
    let options = Overrides {
        players: Some(number(players)? as _),
        seed: Some(1948),
        ..Default::default()
    };
    let mut game = LuaGame::load(std::path::Path::new(dir), &options, None)?;
    let gpu = render::Gpu::new()?;
    let hz = game.cfg.tick_rate;
    let size = [number(width)?, number(height)?];
    let report = match &tour {
        Some(tour) => app::tour::profile(&mut game, &gpu, size, hz, tour)?,
        None => app::profile::bench(&mut game, &gpu, size, 240, 180, hz)?,
    };
    std::fs::write(out, report.to_string()).map_err(|e| e.to_string())
}
