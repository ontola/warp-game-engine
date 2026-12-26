#![cfg_attr(windows, windows_subsystem = "windows")]
//! The Splitscreen Club Game Room lobby on Warp.
//!
//!   game-room shot [--dump DIR] --out room.png [--size 1280x720]
//!   game-room play [--players 1] [--bots 3] [--fullscreen]
//!   game-room bake-light --out room-light.bin
//!   game-room loading-shot --out loading.png [--size 2400x1080] [--css 2.75] [--pads N] [--ready N] [--code K7MQ2X] [--fraction 0.4] [--no-poster] [--nod 0.5]
//!   game-room live-shot --out room.png [--ticks 180] [--bots 3] [--items] [--fx [--fx-ticks 8]] [--mouse X,Y] [--mouse-menu] [--pending NAME] [--queue TITLE] [--loading TITLE] [--keys] [--catalog] [--back-menu] [--keyboard] [--shelf] [--crossfade] [--beat BPM [--at-beat N]] [--bug] [--resting]
//!
//! For now the room comes from the Godot lobby's export (tools/
//! warp_export.gd in gamenight/lobbies/game-room), so both engines draw the
//! same meshes, materials and textures while the look is matched.
use game_room::dump::{linear, Room};
use game_room::stage::{godot_ev, Stage};
use glam::Vec3;
use render::{Gpu, Lighting, Renderer, Scene};
use std::path::PathBuf;


fn main() {
    app::startup::init("Splitscreen Club", Some(include_bytes!("../assets/splitscreen-club-icon.png"))); if let Err(e) = run() { eprintln!("game-room: {e}"); std::process::exit(1); } }

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let arg = |k: &str| args.windows(2).find(|w| w[0] == k).map(|w| w[1].clone());
    let flag = |k: &str| args.iter().any(|a| a == k);
    let numf = |k: &str, d: f32| arg(k).and_then(|v| v.parse().ok()).unwrap_or(d);
    if args.get(1).map(String::as_str) == Some("listing") {
        // The comparable listing of a Godot export, or of the Rust-built room.
        let text = match arg("--dump") {
            Some(dir) => { let r = Room::load(std::path::Path::new(&dir))?; game_room::fixture::listing(&r.dump, &r.bin, &[]) }
            None => { let mut b = game_room::room::build(); b.pose(numf("--time", 0.0), 0.0, &Default::default()); game_room::fixture::listing(&b.dump, &b.bin, &b.hidden) }
        };
        print!("{text}");
        return Ok(());
    }
    // Started by the Splitscreen Club host (bundled or registered lobby): the env
    // carries GAMENIGHT_LOBBY_API, so no subcommand means "be the lobby".
    let hosted = args.len() == 1 && std::env::var("GAMENIGHT_LOBBY_API").is_ok_and(|v| v == "1");
    if hosted || args.get(1).map(String::as_str) == Some("lobby") {
        // The Splitscreen Club lobby: connects to the host from GAMENIGHT_ADDR,
        // fullscreen unless --windowed.
        let options = game_room::stage::Options::from_args(numf, flag, |k| arg(k).is_some());
        let mut lobby = game_room::live::Lobby::connect(options)?;
        lobby.remember_view();
        // Controllers come from the host as frames; the mouse points and clicks but is nobody.
        let cfg = app::Config { title: "Splitscreen Club Game Room".into(), size: [1600, 900], fullscreen: !flag("--windowed"), keyboard: false, pointer: true, frames: numf("--frames", 0.0) as u64,
            // From native resolution: the room is text and pixel art, soft when
            // upscaled from 1440p. Adaptive quality still chases the display's
            // rate (a fixed 4K ran at 20-40 fps on the Mancave), down to 2/3.
            max_render_height: Some(0), ..Default::default() };
        return app::run(cfg, &mut lobby);
    }
    if matches!(args.get(1).map(String::as_str), Some("play") | Some("live-shot")) {
        // The live lobby: `play` in a window, `live-shot` headless after
        // --ticks; with --host it joins the Splitscreen Club host instead of a demo.
        let options = game_room::stage::Options::from_args(numf, flag, |k| arg(k).is_some());
        let local = numf("--players", 1.0) as usize;
        let bots = numf("--bots", 3.0) as usize;
        let mut lobby = if flag("--host") { game_room::live::Lobby::connect(options)? } else { game_room::live::Lobby::new(options, local, bots)? };
        if args[1] == "play" {
            let cfg = app::Config { title: "Splitscreen Club Game Room".into(), size: [1600, 900], fullscreen: !flag("--windowed"), frames: numf("--frames", 0.0) as u64, ..Default::default() };
            return app::run(cfg, &mut lobby);
        }
        let out = arg("--out").ok_or("--out FILE required")?;
        let (w, h) = arg("--size").and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap_or(1280), b.parse().unwrap_or(720)))).unwrap_or((1280u32, 720u32));
        let gpu = Gpu::new()?;
        let mut headless = app::Headless::new(&gpu, [w, h], 60.0)?;
        if flag("--items") {
            // One of every item along the floor, for a look at the props.
            use game_room_sim::world::Kind::*;
            for (i, k) in [Bomb, Blaster, Popcorn, Minigun, Bazooka, Laser, Saber, Ball].into_iter().enumerate() {
                lobby.world.spawn_item(k, -7.0 + i as f64 * 2.0, 3.0);
            }
        }
        // `--pending NAME`: a profile someone scanned in, waiting at a door.
        if let Some(name) = arg("--pending") {
            lobby.set_links(serde_json::json!({"room": {"pending": [{"id": "shot", "profile": {"display_name": name}}]}}));
        }
        // `--no-pending`: nobody waiting at the doors.
        if flag("--no-pending") { lobby.set_links(serde_json::json!({"room": {"pending": []}})); }
        // `--bug`: a bug just reported at the table, its describe link's QR code.
        if flag("--bug") {
            let url = "https://splitscreen.club/b/k7mq2xz9pw";
            let svg = qrcode::QrCode::new(url.as_bytes()).map(|q| q.render::<qrcode::render::svg::Color>().quiet_zone(true).min_dimensions(256, 256).build()).unwrap_or_default();
            lobby.set_links(serde_json::json!({"room": {"pending": []}, "bug": {"id": "shot", "title": "What went wrong in Dead Miles?", "line": "Scan the code with any phone, or tap the screen to type it here · no account needed", "link": "splitscreen.club/b/k7mq2xz9pw", "qr_svg": svg}}));
        }
        // `--loading TITLE`: that game loading for the table (the room's
        // card says how to come back from it).
        if let Some(title) = arg("--loading") {
            let mut party = lobby.host.party.clone();
            party["library"] = serde_json::json!([{"id": "loading", "title": title}]);
            party["active_session"] = serde_json::json!({"game": "loading", "phase": "preparing", "progress": 0.4, "progress_label": "41 of 50 shaders"});
            lobby.set_party(party);
        }
        // `--queue TITLE`: a game waiting in the queue, so the TV offers Play.
        if let Some(title) = arg("--queue") {
            let mut party = lobby.host.party.clone();
            party["library"] = serde_json::json!([{"id": "queued", "title": title}]);
            party["playlist"] = serde_json::json!({"entries": [{"game": "queued", "title": title}], "current": null});
            lobby.set_party(party);
        }
        // `--catalog`: the full-screen catalog over a shelf of games, with the
        // covers games in this repo ship (games/*/assets/gamenight/cover.png).
        if flag("--catalog") || flag("--shelf") {
            let mut party = lobby.host.party.clone();
            let games = [("dead-miles", "Dead Miles", "#b5482f"), ("relay-keepers", "Relay Keepers", "#3fb6a8"), ("neon-siege", "Neon Siege", "#ff3df0"), ("spellstorm", "Spellstorm", "#7c5cff"), ("sideways", "Sideways", "#f2a93b"),
                ("space-racer", "Space Racer", "#3d8bff"), ("ball-kickers", "Ball Kickers", "#47c26b"), ("hexstead", "Hexstead", "#c9a227"), ("bombing-bugs", "Bombing Bugs", "#e2574c"),
                ("stack-together", "Stack Together", "#ff8fb8"), ("pocket-aces", "Pocket Aces", "#2fa36b"), ("growing-guns", "Growing Guns", "#8a5cff"), ("hello-warp", "Hello Warp", "#3fb6a8")];
            party["library"] = serde_json::Value::Array(games.iter().map(|(id, title, color)| serde_json::json!({"id": id, "title": title, "color": color})).collect());
            // As in its catalog entry: exactly two players.
            party["library"][1]["min_players"] = serde_json::json!(2);
            party["library"][1]["max_players"] = serde_json::json!(2);
            party["playlist"] = serde_json::json!({"entries": [{"game": "dead-miles", "title": "Dead Miles"}, {"game": "relay-keepers", "title": "Relay Keepers"}, {"game": "spellstorm", "title": "Spellstorm"}], "current": null});
            party["warm_session"] = serde_json::json!({"game": "dead-miles", "phase": "preparing", "progress": 0.6});
            party["active_session"] = serde_json::Value::Null;
            lobby.set_party(party);
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../games");
            for (id, ..) in games {
                if let Ok(png) = std::fs::read(root.join(id).join("assets/gamenight/cover.png")) { lobby.set_cover(id, &png); }
                if let Ok(png) = std::fs::read(root.join(id).join("assets/gamenight/gameplay.png")) { lobby.set_screenshot(id, &png); }
            }
            lobby.host.shelf_offset = 1;
            if flag("--catalog") { lobby.open_catalog(); }
            // `--catalog-menu`: a player's Start menu open over it.
            if flag("--catalog-menu") { if let Some(id) = lobby.world.players.first().map(|p| p.id.clone()) { lobby.open_menu(&id); } }
        }
        // `--back-menu`: the host's Back panel for the first player, leave armed.
        if flag("--back-menu") {
            let mut party = lobby.host.party.clone();
            let player = lobby.world.players.first().map(|p| p.id.clone()).unwrap_or_default();
            party["back_menu"] = serde_json::json!({"player": player, "confirm_leave": true, "chords": [
                {"button": "rb", "action": "next", "label": "Play next game"},
                {"button": "lb", "action": "previous", "label": "Play previous game"},
                {"button": "b", "action": "leave", "label": "Leave the party"}]});
            lobby.set_party(party);
        }
        // `--keyboard`: the first player plays on the keyboard, at the game shelf.
        if flag("--keyboard") {
            let mut party = lobby.host.party.clone();
            party["seats"][0]["controller"] = serde_json::json!("web:keyboard");
            // Games that take the keyboard, so the TV has one to start.
            if let Some(games) = party["library"].as_array_mut() { for g in games { g["keyboard"] = serde_json::json!(true); } }
            party["warm_session"] = serde_json::Value::Null;
            lobby.set_party(party);
            lobby.started_once = false;
        }
        // `--ui-dp N`: the overlay as on a screen N dp high (a phone: 400).
        if let Some(dp) = arg("--ui-dp").and_then(|v| v.parse::<f32>().ok()) { game_room::hud::set_ui_scale(game_room::hud::ui_for_dp(dp)); }
        // `--resting`: dark, as after a while without input (rest.rs).
        if flag("--resting") { splitscreen_club::idle::set_minutes(1e-4); lobby.go_dark(); }
        // `--no-pads`: no controller connected (a browser on a laptop).
        if flag("--no-pads") { lobby.join_with = game_room::live::JoinWith::Key("ENTER"); }
        // `--no-jukebox`: the room as the browser host shows it (the online
        // switch on Public, or `--private`).
        if flag("--no-jukebox") { lobby.host.no_jukebox = true; lobby.host.public = !(flag("--private") || flag("--friends-only")); lobby.host.public_confirmed = true; }
        // `--visit CODE`: the visit field over the QR code open, CODE typed
        // so far; `--visit-pad`: a pad spelling it (on the letter after).
        if let Some(code) = arg("--visit") {
            let pad = flag("--visit-pad").then(|| lobby.world.players.first().map(|p| p.id.clone())).flatten();
            lobby.open_visit(pad);
            lobby.visit.code = code.to_ascii_uppercase();
            lobby.visit.pick = 7;
            lobby.sync_visit();
        }
        // `--break N`: a host that knows breaks, the last N players on one.
        if let Some(n) = arg("--break").and_then(|v| v.parse::<usize>().ok()) {
            let mut party = lobby.host.party.clone();
            let ids: Vec<String> = lobby.world.players.iter().rev().take(n).map(|p| p.id.clone()).collect();
            party["on_break"] = serde_json::json!(ids);
            lobby.set_party(party);
        }
        let ticks = numf("--ticks", 180.0) as u32;
        // `--beat BPM`: music plays, everyone dances (`--at-beat N`: the shot
        // is N beats in, after `--ticks`).
        if let Some(bpm) = arg("--beat").and_then(|v| v.parse::<f64>().ok()) {
            lobby.music.metronome(bpm);
            let ahead = (numf("--at-beat", 16.0) as f64 * 60.0 / bpm - ticks as f64 / 60.0).max(0.0);
            for _ in 0..(ahead * 60.0) as u32 { lobby.music.frame(1.0 / 60.0); }
        }
        let mut rgba = headless.frame(&mut lobby)?;
        for t in 0..ticks {
            if flag("--fx") && t + numf("--fx-ticks", 8.0) as u32 == ticks {
                // An explosion, a laser and a spawn, caught mid-effect.
                use game_room_sim::world::{Ev, Event};
                let e = |ev, x, y, value| Event { ev, x, y, player: None, kind: None, value };
                for ev in [e(Ev::Explode, 3.0, 1.5, 0.0), e(Ev::Laser, -8.0, 3.0, -2.0), e(Ev::Spawn, -5.0, 0.0, 0.0), e(Ev::Hit, 6.0, 2.0, 0.0)] { lobby.event(ev); }
            }
            // `--mouse X,Y`: the cursor over that point of the furniture plane.
            if let Some((x, y)) = arg("--mouse").and_then(|v| v.split_once(',').and_then(|(a, b)| Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?)))) {
                let at = lobby.screen_point(Vec3::new(x, y, game_room_sim::layout::OBJECTS_Z as f32), [w, h]);
                app::Game::pointer(&mut lobby, app::Pointer { position: at, moved: true, ..Default::default() }, [w, h]);
            }
            // `--keyboard-players NAME`: NAME plays on the keyboard (the card's nudge).
            if let Some(who) = arg("--keyboard-players") { lobby.set_keyboard_players(Some(who), false); }
            // `--hover plaque|visit`: the cursor over the middle of that wall screen.
            if let Some(r) = arg("--hover").and_then(|v| if v == "plaque" { lobby.plaque_rect([w, h]) } else { lobby.visit_rect([w, h]) }) {
                let at = Some([r[0] + r[2] / 2.0, r[1] + r[3] / 2.0]);
                app::Game::pointer(&mut lobby, app::Pointer { position: at, moved: true, ..Default::default() }, [w, h]);
            }
            // `--table A,B`: A controllers on the coffee table, then B
            // connected `--drop` ticks (12) before the shot: mid-fall.
            if let Some((a, b)) = arg("--table").and_then(|v| v.split_once(',').and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)))) {
                if t == 0 { lobby.set_idle_controllers(a); }
                if t + numf("--drop", 12.0) as u32 == ticks { lobby.set_idle_controllers(b); }
            }
            if flag("--mouse-menu") && t == 0 { app::Game::escape(&mut lobby); }
            // `--shelf`: the first player stands at the game shelf.
            if flag("--shelf") && t < 3 {
                for x in (0..40).map(|k| -10.5 + k as f64 * 0.1) {
                    if let Some(p) = lobby.world.players.first_mut() { p.x = x; p.y = 0.0; }
                    let id = lobby.world.players[0].id.clone();
                    if lobby.station_for(&id).is_some_and(|s| s.kind == "shelf") { break; }
                }
            }
            // `--stand X`: the first player stands in front of furniture at X
            // (the plaque: 10.1).
            if let Some(x) = arg("--stand").and_then(|v| v.parse::<f64>().ok()) && t < 3 {
                if let Some(p) = lobby.world.players.first_mut() { p.x = game_room_sim::layout::stand_x(x); p.y = 0.0; }
            }
            if flag("--keyboard") && t < 3 {
                if let Some(p) = lobby.world.players.first_mut() { p.x = -9.6; p.y = 0.0; }
            }
            // `--walk-off N`: the first player stands at the TV, then walks
            // off N ticks before the shot (a tucking nudge, mid-animation).
            if let Some(n) = arg("--walk-off").and_then(|v| v.parse::<u32>().ok()) {
                let x = if t + n < ticks { 0.0 } else { -9.0 };
                if let Some(p) = lobby.world.players.first_mut() { p.x = x; p.y = 0.0; }
            }
            // `--keys`: someone typing, caught mid-keystroke.
            if flag("--keys") && t + 4 == ticks { lobby.key_pressed(t); }
            let mut controls = vec![app::Controls::default(); local];
            // `--crossfade`: the first player (`--stand 3.6`) holds X at the
            // jukebox and pushes the stick towards the music.
            if flag("--crossfade") && t + 10 >= ticks && let Some(c) = controls.first_mut() {
                c.held.0 |= app::Buttons::WEST;
                c.mv = [-1.0, 0.0];
            }
            app::Game::tick(&mut lobby, &controls);
            // A real host answers in real time.
            if flag("--host") { std::thread::sleep(std::time::Duration::from_millis(16)); }
            rgba = headless.frame(&mut lobby)?;
        }
        return image::save_buffer(&out, &rgba, w, h, image::ColorType::Rgba8).map_err(|e| e.to_string());
    }
    if args.get(1).map(String::as_str) == Some("loading-shot") {
        // The native hosts' loading screen (game_room::loading), headless:
        // the Android host draws exactly this.
        let out = arg("--out").ok_or("--out FILE required")?;
        let (w, h) = arg("--size").and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap_or(2400), b.parse().unwrap_or(1080)))).unwrap_or((2400u32, 1080u32));
        let join = arg("--code").map(|code| {
            let url = format!("https://splitscreen.club/?r={code}");
            let qr_svg = qrcode::QrCode::new(url.as_bytes()).map(|q| q.render::<qrcode::render::svg::Color>().quiet_zone(true).min_dimensions(256, 256).build()).unwrap_or_default();
            game_room::loading::Join { host: "splitscreen.club".into(), code, qr_svg }
        });
        let step = arg("--step").unwrap_or_else(|| "Building the Game Room".into());
        let screen = game_room::loading::Screen { size: [w, h], css: numf("--css", 2.75), fraction: Some(numf("--fraction", 0.4)), step: &step,
            pads: numf("--pads", 0.0) as usize, ready: numf("--ready", 0.0) as usize, keyboard: flag("--keyboard"), join: join.as_ref(),
            poster: !flag("--no-poster"), nod: arg("--nod").and_then(|v| v.parse().ok()), time: 0.0 };
        let gpu = Gpu::new()?;
        let mut canvas = render::sprites::Canvas::new(&gpu, [w, h])?;
        let mut list = render::hud::HudDrawList::new([w, h]);
        game_room::loading::draw(&mut list, &screen);
        canvas.draw(&gpu, &list)?;
        let rgba = gpu.read_rgba8(canvas.texture());
        return image::save_buffer(&out, &rgba, w, h, image::ColorType::Rgba8).map_err(|e| e.to_string());
    }
    if args.get(1).map(String::as_str) == Some("bake-light") {
        // The live room's light bake as a file, for builds that should not
        // bake at start (the browser build: engine/tools/build-web.py --warp).
        let options = game_room::stage::Options::from_args(numf, flag, |k| arg(k).is_some());
        let lobby = game_room::live::Lobby::new(options, 0, 0)?;
        return std::fs::write(arg("--out").ok_or("--out FILE required")?, lobby.light_cache()).map_err(|e| e.to_string());
    }
    if args.get(1).map(String::as_str) == Some("tone") { return tone(&arg("--out").ok_or("--out FILE")?, numf("--ev", godot_ev(1.05))); }
    if args.get(1).map(String::as_str) != Some("shot") { return Err("usage: game-room shot [--dump DIR] --out room.png [--size WxH]".into()); }
    let out = arg("--out").ok_or("--out FILE required")?;
    let (w, h) = arg("--size").and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap_or(1280), b.parse().unwrap_or(720)))).unwrap_or((1280u32, 720u32));
    let options = game_room::stage::Options::from_args(numf, flag, |k| arg(k).is_some());
    let started = std::time::Instant::now();

    // A Godot export with --dump, otherwise the room built in Rust.
    let room = match arg("--dump") {
        Some(dir) => Room::load(&PathBuf::from(dir))?,
        None => { let mut b = game_room::room::build(); b.pose(numf("--time", 0.0), 0.0, &Default::default()); Room::from_build(b) }
    };
    let stage = Stage::new(room, options, |_, _| {})?;
    let gpu = Gpu::new()?;
    let renderer = Renderer::new(&gpu, &stage.scene, &stage.light);
    let mut screen = render::screen::Screen::new(&gpu)?;
    stage.upload(&gpu, &renderer, &mut screen)?;
    let show = game_room::paint::Show { time: numf("--time", 0.0), ..Default::default() };
    stage.paint(&gpu, &renderer, &mut screen, &show, &Default::default(), None)?;
    let setup = started.elapsed();

    let frames_start = std::time::Instant::now();
    let mut rgba = vec![];
    for _ in 0..numf("--frames", 8.0) as u32 { rgba = renderer.render(&gpu, &stage.room.camera, &stage.light, w, h).0; }
    image::save_buffer(&out, &rgba, w, h, image::ColorType::Rgba8).map_err(|e| e.to_string())?;
    let room = &stage.room;
    println!("{} instances, {} local + {} shadowed lights, {} sprites, {} probes; setup {:.2}s (bake {:.2}s), frames {:.2}s",
        room.dump.instances.len(), room.locals.len(), room.spots.len(), room.dump.sprites.len() + room.dump.labels.len(), stage.probes.len(), setup.as_secs_f32(), stage.bake_seconds, frames_start.elapsed().as_secs_f32());
    Ok(())
}

/// Tonemapping check against Godot (AgX, exposure 1.05): unshaded squares
/// of the same colours as the calibration scene in Godot.
fn tone(out: &str, ev: f32) -> Result<(), String> {
    let mut scene = Scene::default();
    scene.sky = Some((4, 2, vec![[0.0, 0.0, 0.0, 1.0]; 8]));
    for (i, v) in [0.05f32, 0.2, 0.5, 1.0, 2.0, 4.0, 8.0].iter().enumerate() {
        let c = linear(&serde_json::json!([v, v * 0.5, v * 0.25, 1.0]));
        let peak = c.max_element();
        let m = scene.add_material(render::scene::Material { tint: (c / peak).to_array(), layer: -1, roughness: 1.0, flags: render::scene::EMISSIVE, scale: peak, metal: 0.0 });
        let mesh = scene.add_mesh(&render::primitives::quad(m).mesh());
        scene.add_instance(mesh, glam::Affine3A::from_scale_rotation_translation(Vec3::splat(0.9), glam::Quat::IDENTITY, Vec3::new(i as f32 - 3.0, 0.0, 0.0)));
    }
    let light = Lighting { sun_lux: 0.0, sky_lux: 0.0, ev100: ev, fog_density: 0.0, ..Default::default() };
    let gpu = Gpu::new()?;
    let renderer = Renderer::new(&gpu, &scene, &light);
    let mut options = renderer.debug_options();
    options.bloom_enabled = false;
    renderer.set_debug_options(options)?;
    let cam = render::Camera { pos: Vec3::new(0.0, 0.0, 6.0), target: Vec3::ZERO, fov_y: 75f32.to_radians(), near: 0.05 };
    let mut rgba = vec![];
    for _ in 0..4 { rgba = renderer.render(&gpu, &cam, &light, 640, 200).0; }
    image::save_buffer(out, &rgba, 640, 200, image::ColorType::Rgba8).map_err(|e| e.to_string())
}
