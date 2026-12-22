//! The four-player profiling scenario still drives, shoots and explodes.
use std::path::Path;
use warp::{LuaGame, Overrides};

#[test]
fn the_profiling_tour_plays_every_phase() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut game = LuaGame::load(&dir, &Overrides { players: Some(4), seed: Some(1948), ..Default::default() }, None).unwrap();
    game.echo = false;
    let tour: app::tour::Tour = serde_json::from_slice(&std::fs::read(dir.join("profile/four-players.json")).unwrap()).unwrap();
    for phase in &tour.phases {
        for frame in 0..phase.warmup + phase.frames {
            let controls = phase.drive(&mut game, frame).unwrap();
            app::Game::tick(&mut game, &controls);
        }
        phase.finish(&mut game).unwrap();
        assert!(game.errors().is_empty(), "{}: {:?}", phase.name, game.errors());
    }
}
