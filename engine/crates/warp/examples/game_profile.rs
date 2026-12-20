//! Native CPU and GPU cost per pass of any Luau game (engine/docs/native-profiling.md).
//! cargo run --release --locked -p warp --example game_profile -- GAME_DIR PLAYERS WIDTH HEIGHT OUT.json
use warp::{LuaGame, Overrides};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, players, width, height, out] = args.as_slice() else {
        return Err("GAME_DIR PLAYERS WIDTH HEIGHT OUT.json".into());
    };
    let number = |s: &String| s.parse::<u32>().map_err(|e| format!("{s}: {e}"));
    let options = Overrides {
        players: Some(number(players)? as _),
        seed: Some(1948),
        ..Default::default()
    };
    let mut game = LuaGame::load(std::path::Path::new(dir), &options, None)?;
    let gpu = render::Gpu::new()?;
    let hz = game.cfg.tick_rate;
    let report = app::profile::bench(&mut game, &gpu, [number(width)?, number(height)?], 240, 180, hz)?;
    std::fs::write(out, report.to_string()).map_err(|e| e.to_string())
}
