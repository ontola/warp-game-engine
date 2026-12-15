//! cargo run --locked -p warp --example human_portraits -- <output-directory>
//! One head-and-shoulders study per adult in the game's normal fitted roster.
use app::{Controls, Game, Headless};
use std::path::{Path, PathBuf};
use warp::{LuaGame, Overrides};

const SIZE: [u32; 2] = [768, 960];

fn main() -> Result<(), String> {
    let output = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .ok_or("Pass a directory for the portrait PNGs")?;
    std::fs::create_dir_all(&output).map_err(|e| e.to_string())?;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/human-portraits");
    let mut game = LuaGame::load(&path, &Overrides::default(), None)?;
    let count = game
        .luau("state.capture=true; return #state.actors")?
        .parse::<usize>()
        .map_err(|e| format!("human-portraits roster: {e}"))?;
    if count == 0 {
        return Err("human-portraits has no actors".into());
    }
    let gpu = render::Gpu::new()?;
    let mut screen = Headless::new(&gpu, SIZE, game.cfg.tick_rate)?;
    // Let the opening blinks finish. Keep a single continuous clock
    // across the cast, with the same interval for every portrait.
    for _ in 0..32 {
        game.tick(&[Controls::default()]);
    }
    for index in 1..=count.min(12) {
        // Keep the lens, light and stance identical, independently of stature.
        // The Luau head anchor sits just above the eye line. Frame a little
        // lower so the shoulders fill the foreground with room for the hair.
        let stage = format!(
            r#"
            for i,id in state.actors do
                humans.set(id, {{visible=i=={index}}})
            end
            local head=place_subject({index},0,0,.24)
            local v=vector.create
            camera.set(1,{{pos=head+v(0,-.015,1.38),target=head+v(0,-.10,0),fov=23}})
            "#
        );
        // Cut the previous subject's temporal history, then let shadows,
        // exposure, hair motion and antialiasing settle before readback.
        for tick in 0..12 {
            game.tick(&[Controls::default()]);
            game.luau(&stage)?;
            if tick == 0 {
                game.luau("camera.cut(1)")?;
            }
            screen.render_at(&mut game, 1.)?;
        }
        let rgba = screen.frame(&mut game)?;
        if !game.errors().is_empty() {
            return Err(format!("portrait {index}: {:?}", game.errors()));
        }
        let file = output.join(format!("{index:02}.png"));
        image::save_buffer(&file, &rgba, SIZE[0], SIZE[1], image::ColorType::Rgba8)
            .map_err(|e| e.to_string())?;
        println!("{}", file.display());
    }
    if count >= 4 {
        game.luau(
            "state.capture=false; state.clean=true; state.view=3; state.yaw=0; camera.cut(1)",
        )?;
        let mut wide = Headless::new(&gpu, [1600, 900], game.cfg.tick_rate)?;
        for _ in 0..12 {
            game.tick(&[Controls::default()]);
            wide.render_at(&mut game, 1.)?;
        }
        let rgba = wide.frame(&mut game)?;
        image::save_buffer(
            output.join("lineup.png"),
            &rgba,
            1600,
            900,
            image::ColorType::Rgba8,
        )
        .map_err(|e| e.to_string())?;
    }
    if !game.errors().is_empty() {
        return Err(format!("{:?}", game.errors()));
    }
    Ok(())
}
