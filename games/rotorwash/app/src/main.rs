//! Rotorwash: start up a two-seat attack helicopter by hand, lift off and
//! fly a sortie with a friend over terrain_fly's procedural Alps.
//!
//!   cargo run --release -p rotorwash-app                  # pilot (keyboard) and gunner (pad), split screen
//!   cargo run --release -p rotorwash-app -- --players 1   # alone: Tab swaps seats
//!   cargo run --release -p rotorwash-app -- --hot         # rotor already turning
//!   cargo run --release -p rotorwash-app -- --at-objective --players 2   # in the air at the targets
//!   cargo run --release -p rotorwash-app -- --vr          # in the PC's headset (OpenXR: Virtual Desktop, Link)
//!   cargo run --release -p rotorwash-app -- --studio "pilot 0 -25 a.png; hot; gunner 0 -30 b.png"   # cockpit pictures without the terrain
//!   cargo run --release -p rotorwash-app -- --shot out.png [--frames N] [--script steps.json]
//!
//! The world, its streaming forest and the sky are terrain_fly's
//! (engine/crates/app/examples/terrain_fly.rs, included as a module), with a
//! levelled helipad and this game's aircraft added to every scene it builds.
#[path = "../../../../engine/crates/app/examples/terrain_fly.rs"]
#[allow(dead_code, unused_imports, unused_variables, private_interfaces, clippy::all)]
mod fly;
mod art;
mod bake;
mod displays;
mod game;
mod kit;
mod models;
mod rig;
mod studio;

use std::path::PathBuf;

fn main() -> Result<(), String> {
    // terrain_fly's normal vegetation renderer.
    for name in ["KERN_TREE_OCCLUSION", "KERN_CLUSTER_TRAVERSAL"] {
        if std::env::var_os(name).is_none() { unsafe { std::env::set_var(name, "1"); } }
    }
    let args: Vec<String> = std::env::args().collect();
    let arg = |k: &str| args.windows(2).find(|w| w[0] == k).map(|w| w[1].clone());
    let has = |k: &str| args.iter().any(|a| a == k);
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let opts = game::Options {
        seed: arg("--seed").map(|s| s.parse().map_err(|_| "--seed N")).transpose()?.unwrap_or(1),
        players: arg("--players").map(|s| s.parse().map_err(|_| "--players 1|2")).transpose()?.unwrap_or(1),
        hot: has("--hot"),
        at_objective: has("--at-objective"),
        ai: arg("--ai").is_none_or(|v| v != "off"),
        data: root.join("data"),
        assets: root.join("assets"),
    };
    // The aircraft alone under a plain sky: seconds instead of a minute.
    if let Some(shots) = arg("--studio") { return studio::run(&opts, &shots, arg("--size").as_deref()); }
    let mut game = game::Rotorwash::new(opts)?;
    // A headset on this PC (Virtual Desktop, Quest Link, SteamVR).
    if has("--vr") { return game::xr::run(game); }
    // Headless: `--do "wait 2; press pilot battery; look 0 40 -35; frames 8; shot a.png"`.
    if let Some(steps) = arg("--do") {
        let [w, h] = arg("--size").and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]))).unwrap_or([1280, 720]);
        if let Some(out) = arg("--vr-shot") {
            // Set the scene up with the steps, then two eyes from the seat.
            headless(&mut game, &steps, [w, h])?;
            return game::xr::shot(game, &out, arg("--eye").and_then(|s| s.parse().ok()).unwrap_or(720), 12);
        }
        return headless(&mut game, &steps, [w, h]);
    }
    let frames = arg("--frames").map(|n| n.parse().map_err(|_| "--frames N")).transpose()?.unwrap_or(0);
    app::run(app::Config { title: "Rotorwash".into(), tick_hz: rotorwash::TICK_HZ, fullscreen: has("--fullscreen"), frames,
        max_render_height: Some(1440), ..Default::default() }, &mut game)
}

/// Run `steps` (separated by `;`) without a window: `wait S` ticks idle for
/// S seconds, `frames N` renders N frames (letting streaming and temporal
/// filters settle), `shot PATH` writes the last frame, anything else is a
/// game command (`help` lists them).
fn headless(game: &mut game::Rotorwash, steps: &str, size: [u32; 2]) -> Result<(), String> {
    use app::Game;
    let gpu = render::Gpu::new()?;
    let mut out = app::Headless::new(&gpu, size, rotorwash::TICK_HZ)?;
    let mut last = Vec::new();
    for step in steps.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        let (head, rest) = step.split_once(' ').unwrap_or((step, ""));
        match head {
            "wait" => {
                let s: f32 = rest.trim().parse().map_err(|_| format!("{step}: wait SECONDS"))?;
                for _ in 0..(s * rotorwash::TICK_HZ) as usize { game.tick(&vec![app::Controls::default(); game.local_players()]); }
            }
            "frames" => {
                let n: usize = rest.trim().parse().map_err(|_| format!("{step}: frames N"))?;
                for _ in 0..n { game.tick(&vec![app::Controls::default(); game.local_players()]); last = out.frame(game)?; }
            }
            "shot" => {
                if last.is_empty() { last = out.frame(game)?; }
                render::write_png(std::path::Path::new(rest.trim()), size[0], size[1], &last)?;
                eprintln!("shot {}", rest.trim());
            }
            "state" => println!("{}", game.state().unwrap_or_default()),
            _ => { let r = game.command(step)?; eprintln!("{step}: {r}"); }
        }
    }
    Ok(())
}
