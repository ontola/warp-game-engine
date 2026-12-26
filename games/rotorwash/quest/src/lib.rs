//! Chopper Duo on the Quest itself, without a PC.
//!
//! These are the app's own modules (`games/rotorwash/app/src`), compiled here
//! with another `fly`: the same land, roads and sites from the same formula,
//! but built once into plain meshes that the low tier can draw
//! ([`land_mesh`]), instead of the streamed terrain and forest of the full
//! renderer. The simulation, the cockpit, the controls and the story are the
//! same code as on the PC.
#![allow(dead_code)]

mod fly;
mod land_mesh;
mod far;
#[path = "../../app/src/art.rs"]
mod art;
#[path = "../../app/src/bake.rs"]
mod bake;
#[path = "../../app/src/blood.rs"]
mod blood;
#[path = "../../app/src/breaches.rs"]
mod breaches;
#[path = "../../app/src/buttons.rs"]
mod buttons;
#[path = "../../app/src/camp.rs"]
mod camp;
#[path = "../../app/src/city.rs"]
mod city;
#[path = "../../app/src/craters.rs"]
mod craters;
#[path = "../../app/src/displays.rs"]
mod displays;
#[path = "../../app/src/fate.rs"]
mod fate;
#[path = "../../app/src/fingers.rs"]
mod fingers;
#[path = "../../app/src/game.rs"]
mod game;
#[path = "../../app/src/hands.rs"]
mod hands;
#[path = "../../app/src/kit.rs"]
mod kit;
#[path = "../../app/src/land.rs"]
mod land;
#[path = "../../app/src/menu.rs"]
mod menu;
#[path = "../../app/src/models.rs"]
mod models;
#[path = "../../app/src/posture.rs"]
mod posture;
#[path = "../../app/src/radio.rs"]
mod radio;
#[path = "../../app/src/rig.rs"]
mod rig;
#[path = "../../app/src/ruins.rs"]
mod ruins;
#[path = "../../app/src/soldiers.rs"]
mod soldiers;
#[path = "../../app/src/sound.rs"]
mod sound;
#[path = "../../app/src/timing.rs"]
mod timing;
#[path = "../../app/src/village.rs"]
mod village;
#[path = "../../app/src/wake.rs"]
mod wake;
#[path = "../../app/src/wrecks.rs"]
mod wrecks;
#[path = "../../app/src/yard.rs"]
mod yard;

use std::path::Path;

/// Cars that drive about in the town: a tenth of the PC's.
const CARS: usize = 120;

/// The game as the headset plays it, read from the folder with `data`,
/// `assets` and `sounds`.
fn new_game(root: &Path, sortie: Option<menu::Sortie>, hot: bool, remember: bool) -> Result<game::Rotorwash, String> {
    render::shaders::set_game_surface(include_str!("ground.wgsl"));
    game::Rotorwash::new(game::Options {
        seed: 1, players: 1, vr: true, clouds: false, hot, at_objective: false, sortie,
        // The crowd walks on the full renderer's GPU pass.
        people: Some(0),
        cars: CARS, remember, ai: true, data: root.join("data"), assets: root.join("assets"),
    })
}

/// Without a headset, for looking and counting:
/// `rotorwash-quest --do "hot; wait 2" --shot out.png [--eye 720] [--pose "YAW PITCH ROLL STICK GRIP"]`
/// or `--bench 1440x1584 --frames 300` instead of `--shot`.
pub fn headless(args: &[String]) -> Result<(), String> {
    let arg = |k: &str| args.windows(2).find(|w| w[0] == k).map(|w| w[1].clone());
    let has = |k: &str| args.iter().any(|a| a == k);
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let sortie = if has("--escort") { Some(menu::Sortie::Escort) } else if has("--city") { Some(menu::Sortie::City) } else if has("--guns") { Some(menu::Sortie::Guns) } else { None };
    // As the headset's runtime has them.
    render::frame::set_direct_eyes_srgb(true);
    let mut game = new_game(&root, sortie, has("--hot"), false)?;
    for step in arg("--do").unwrap_or_default().split(';').map(str::trim).filter(|s| !s.is_empty()) {
        match step.strip_prefix("wait ") {
            Some(s) => for _ in 0..(s.trim().parse::<f32>().map_err(|_| format!("{step}: wait SECONDS"))? * rotorwash::TICK_HZ) as usize { game.step([None; 2]); },
            None => { let said = app::Game::command(&mut game, step)?; eprintln!("{step}: {said}"); }
        }
    }
    let frames = arg("--frames").and_then(|n| n.parse().ok());
    if let Some(run) = arg("--bench") { return game::xr::bench(game, &run, frames.unwrap_or(300)); }
    let mut pose = [0.0; 5];
    for (to, v) in pose.iter_mut().zip(arg("--pose").unwrap_or_default().split_whitespace()) { *to = v.parse().map_err(|_| "--pose \"YAW PITCH ROLL STICK GRIP\"")?; }
    game::xr::shot(game, &arg("--shot").ok_or("--shot OUT.png or --bench WxH")?, arg("--eye").and_then(|s| s.parse().ok()).unwrap_or(720), frames.unwrap_or(10), pose)
}

#[cfg(target_os = "android")]
mod android;
