#![cfg_attr(windows, windows_subsystem = "windows")]
//! Spellstorm on Warp.
//!
//!   spellstorm play [--players 1] [--bots 0] [--seed 7] [--fullscreen]
//!   spellstorm shot --out-dir DIR [--from T] [--every N] [--count C]   (a PNG sequence; SPELLSTORM_NO_HUD=1 hides the HUD)
//!   spellstorm shot --out frame.png [--portrait | --bestiary] [--seed 7] [--bots 3] [--ticks 240] [--size 1920x1080] [--menu]
//!                   [--fall-at T (a revive, with --humans 2)] [--cast fire,fire [--cast-at T]] [--bolts frost] [--lua CODE [--lua-at TICK]] [--beat BPM] [--walk]
//!
//! The sim is games/spellstorm/sim (hecs, the Godot game's rules); the look
//! comes from the Godot game's own models and materials (assets/kits).
//!   spellstorm audio [--scenario calm,fight,boss] [--out-dir DIR] [--mix mix.json] [--seconds 20] [--check] [--sounds]
//!                   (the mix lab: docs/audio-mix-judge.md)
//!
//! SPELLSTORM_EVENTS=1 makes a shot count the sim's events.
use spellstorm_app::{kits, live, party, play};

use render::Gpu;

fn main() {
    app::startup::init("Spellstorm", Some(include_bytes!("../assets/branding/logo.png")));
    match run() {
        Ok(()) => app::startup::note_exit("ended"),
        Err(e) => {
            app::startup::note_exit(&format!("error: {e}"));
            std::process::exit(1);
        }
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let arg = |k: &str| args.windows(2).find(|w| w[0] == k).map(|w| w[1].clone());
    let numf = |k: &str, d: f32| arg(k).and_then(|v| v.parse().ok()).unwrap_or(d);
    let flag = |k: &str| args.iter().any(|a| a == k);
    let seed = numf("--seed", 7.0) as u64;
    match args.get(1).map(String::as_str).unwrap_or("play") {
        "play" => {
            let humans = (numf("--players", 1.0) as usize).max(1);
            let party = party::Party::connect();
            let mut game = play::Spellstorm::with_party(kits::Kits::load(None)?, humans, numf("--bots", 0.0) as usize, seed, party);
            game.live = live::start(&game, &args, live::game_dir().as_deref())?.map(Box::new);
            if !flag("--mute") { game.start_sound(); }
            game.beat.listen();
            let cfg = app::Config { title: "Spellstorm".into(), size: [1920, 1080], tick_hz: 60.0, fullscreen: !flag("--windowed"), keyboard: true, pointer: false, frames: numf("--frames", 0.0) as u64, max_render_height: None, target_fps: None };
            app::run(cfg, &mut game)
        }
        "shot" => {
            let out = arg("--out").or_else(|| arg("--out-dir").map(|_| String::new())).ok_or("--out FILE (or --out-dir DIR) required")?;
            let (w, h) = arg("--size").and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap_or(1920), b.parse().unwrap_or(1080)))).unwrap_or((1920u32, 1080u32));
            // --humans N: seats nobody drives (they stand where they start).
            let mut game = play::Spellstorm::new(kits::Kits::load(None)?, numf("--humans", 0.0) as usize, numf("--bots", 3.0) as usize, seed);
            game.view.portrait = flag("--portrait");
            game.view.steady_camera = flag("--steady-camera");
            game.view.bestiary = flag("--bestiary");
            game.view.bestiary_phase = arg("--bestiary-phase").map(|_| numf("--bestiary-phase", 0.).clamp(0., 1.));
            // --beat BPM: everyone moves to a metronome (beat.rs).
            if let Some(bpm) = arg("--beat").and_then(|v| v.parse().ok()) { game.beat.metronome(bpm); }
            // Seats nobody drives would sit in the start menu.
            game.menu.open = false;
            // --biome N: start at level N+1 (0 chapel .. 5 pit).
            if let Some(b) = arg("--biome").and_then(|v| v.parse::<usize>().ok()) {
                game.world.run.biome_index = b;
                game.world.enter_level();
            }
            if flag("--practice") {
                // The practice strip, as for players who know nothing yet.
                game.world.settings.force_practice = true;
                game.world.new_run();
            }
            // --at M: the wizards M metres along the level, packs and walls
            // before it left out (a look at a wall, a clearing).
            if let Some(m) = arg("--at").and_then(|v| v.parse::<f32>().ok()) {
                game.step(&[]);
                game.world.skip_to(m);
            }
            // --spawn a,b,c: those monsters in a row 5 m ahead of the first
            // wizard (a look at each body).
            if let Some(list) = arg("--spawn") {
                game.step(&[]);
                let at = game.world.pos(game.world.wizards[0]);
                let keys: Vec<&str> = list.split(',').collect();
                for (i, k) in keys.iter().enumerate() {
                    let kind = spellstorm::enemy::kinds().iter().position(|c| c.key == *k).ok_or(format!("no monster {k}"))?;
                    let x = (i as f32 - (keys.len() as f32 - 1.0) * 0.5) * 2.2;
                    game.world.spawn_enemy(kind, at + glam::Vec3::new(x, 0.0, -5.0), false, -1);
                }
            }
            // --burn 10,60,120 / --poison 10,60,150: that much of it on each
            // spawned monster in turn (a look at how heavy it shows).
            for (flag, fire) in [("--burn", true), ("--poison", false)] {
                let Some(list) = arg(flag) else { continue };
                let from = game.world.enemies.len().saturating_sub(arg("--spawn").map_or(0, |l| l.split(',').count()));
                for (v, &id) in list.split(',').zip(&game.world.enemies.clone()[from..]) {
                    let v: f64 = v.parse().map_err(|_| format!("{flag}: {v} is no number"))?;
                    let mut a = game.world.am(id);
                    a.hp = 1e5;
                    *(if fire { &mut a.burn } else { &mut a.poison }) = v;
                }
            }
            // --enchant fire,fire,...: the first wizard's sword enchanted with
            // that queue (a look at the blade).
            if let Some(list) = arg("--enchant") {
                game.step(&[]);
                let els: Vec<spellstorm::El> = list.split(',').filter_map(|k| spellstorm::el::ALL.iter().copied().find(|e| format!("{e:?}").eq_ignore_ascii_case(k))).collect();
                let id = game.world.wizards[0];
                let mods = game.world.a(id).mods.clone();
                let s = spellstorm::compose(&els, spellstorm::Form::Enchant, &mods);
                let mut wz = game.world.wiz_mut(id);
                wz.enchant_time = s.n.duration.max(30.0);
                wz.enchant = Some(Box::new(s));
            }
            // --cast poison,fire,air: the first wizard's spray or beam of
            // that queue, running (a look at a stream).
            // --cast poison,fire,air [--cast-at TICK]: the first wizard's
            // spray, beam, strike or throw of that queue (a look at a stream),
            // at the start or at that tick.
            let cast_at = arg("--cast-at").and_then(|v| v.parse::<u32>().ok());
            let cast = |game: &mut play::Spellstorm, list: &str| {
                let els: Vec<spellstorm::El> = list.split(',').filter_map(|k| spellstorm::el::ALL.iter().copied().find(|e| format!("{e:?}").eq_ignore_ascii_case(k))).collect();
                let id = game.world.wizards[0];
                let mods = game.world.a(id).mods.clone();
                let s = spellstorm::compose(&els, spellstorm::Form::Cast, &mods);
                let at = game.world.pos(id) + glam::Vec3::new(0.0, 1.2, 0.0);
                eprintln!("cast: {} {:?}", s.name, s.shape);
                match s.shape {
                    spellstorm::Shape::Spray => {
                        let c = game.world.start_spray(id, &s, at);
                        game.world.wiz_mut(id).channel = Some(c);
                    }
                    spellstorm::Shape::Beam => {
                        let c = game.world.start_beam(id, &s, at);
                        game.world.wiz_mut(id).channel = Some(c);
                    }
                    spellstorm::Shape::Projectile => {
                        let dir = glam::Vec3::NEG_Z;
                        game.world.throw(id, &s, dir, at + dir * 0.4);
                    }
                    spellstorm::Shape::Strike => {
                        let p = game.world.pos(id) + glam::Vec3::new(0.0, 0.0, -5.0);
                        game.world.thunder(id, &s, p);
                    }
                    // A cataclysm (three of a kind and a rider): a few
                    // metres ahead, where the camera sees it.
                    spellstorm::Shape::Overload => {
                        let p = game.world.pos(id) + glam::Vec3::new(0.0, 0.0, -5.0);
                        game.world.overload(id, &s, p);
                    }
                    _ => {}
                }
            };
            // --plant fire,fire,fire/frost,frost,frost: those queues planted
            // side by side before the first wizard (traps and sentries).
            if let Some(lists) = arg("--plant") {
                game.step(&[]);
                let id = game.world.wizards[0];
                let mods = game.world.a(id).mods.clone();
                let n = lists.split('/').count();
                for (i, list) in lists.split('/').enumerate() {
                    let els: Vec<spellstorm::El> = list.split(',').filter_map(|k| spellstorm::el::ALL.iter().copied().find(|e| format!("{e:?}").eq_ignore_ascii_case(k))).collect();
                    let s = spellstorm::compose(&els, spellstorm::Form::Plant, &mods);
                    let at = game.world.pos(id) + glam::Vec3::new((i as f32 - (n as f32 - 1.0) * 0.5) * 2.6, 0.0, -2.2);
                    eprintln!("plant: {} {:?}", s.name, s.shape);
                    if s.shape == spellstorm::Shape::Sentry {
                        game.world.plant_sentry(id, &s, at);
                    }
                }
            }
            if let Some(list) = arg("--cast").filter(|_| cast_at.is_none()) {
                game.step(&[]);
                cast(&mut game, &list);
            }
            // --bolts fire,fire: the first wizard's staff bolts of that queue,
            // one every 8 ticks over the last 48 ticks, straight ahead (a
            // look at bolts in flight and where they land).
            let bolts: Option<Vec<spellstorm::El>> = arg("--bolts").map(|list| list.split(',').filter_map(|k| spellstorm::el::ALL.iter().copied().find(|e| format!("{e:?}").eq_ignore_ascii_case(k))).collect());
            let ticks = numf("--ticks", 240.0) as u32;
            // --skip: past this level's fights to its last shrine and portal.
            if flag("--skip") {
                game.step(&[]);
                game.world.skip_level();
            }
            let gpu = Gpu::new()?;
            let started = std::time::Instant::now();
            let mut shot = app::Headless::new(&gpu, [w, h], 60.0)?;
            // The first frame builds the scene; after it the view is posed
            // every 4 ticks, so the bodies' motion runs as in play.
            shot.frame(&mut game)?;
            let v = &game.view;
            eprintln!("scene: {} instances, {} meshes, {} materials, {} lamps in {:.2}s", v.scene.instances.len(), v.scene.meshes.len(), v.scene.materials.len(), v.lamps.len(), started.elapsed().as_secs_f32());
            let mut counts = std::collections::BTreeMap::new();
            // --until-swing: run on past --ticks until a sword is mid-swing.
            let until_swing = flag("--until-swing");
            // --lua CODE [--lua-at TICK]: a Luau line against the world, at
            // that tick or else just before the picture.
            let lua_at = arg("--lua-at").and_then(|v| v.parse::<u32>().ok());
            // --out-dir D [--from T] [--every N] [--count C]: a sequence, one
            // PNG (D/00000.png, ...) every N ticks from tick T, C of them, in
            // one run (the scene is built once). --ticks is raised to fit.
            let out_dir = arg("--out-dir");
            let seq_from = numf("--from", 0.0) as u32;
            let seq_every = (numf("--every", 2.0) as u32).max(1);
            let seq_count = numf("--count", 300.0) as u32;
            let ticks = if out_dir.is_some() { ticks.max(seq_from + seq_every * seq_count) } else { ticks };
            if let Some(d) = &out_dir {
                std::fs::create_dir_all(d).map_err(|e| format!("{d}: {e}"))?;
            }
            let walkers = if flag("--walk") { numf("--humans", 1.0) as usize } else { 0 };
            // --swing [--swing-after N]: the first wizard swings its sword
            // at the nearest monster once one is in reach (from N ticks
            // on, default --ticks), and the picture is taken
            // SPELLSTORM_SWING_TICKS (default 3) ticks after the cut.
            let swing = flag("--swing");
            let swing_after = numf("--swing-after", ticks as f32) as u32;
            let swing_ticks: u32 = std::env::var("SPELLSTORM_SWING_TICKS").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
            let mut swung_at: Option<u32> = None;
            let ticks = if swing { swing_after + 600 } else { ticks };
            let mut seq_n = 0u32;
            let mut cameras = Vec::new();
            for t in 0..ticks * if until_swing { 20 } else { 1 } {
                if cast_at == Some(t) && let Some(list) = arg("--cast") {
                    cast(&mut game, &list);
                    game.view.fx.absorb(&game.world);
                }
                // --join-at TICK: a player picks up a controller mid-run.
                if arg("--join-at").and_then(|v| v.parse::<u32>().ok()) == Some(t) {
                    eprintln!("join: {}", game.try_join_player(None, None));
                }
                // --fall-at TICK: the first wizard falls and the second goes
                // to stand by the body (a look at a revive).
                if arg("--fall-at").and_then(|v| v.parse::<u32>().ok()) == Some(t) {
                    let w = &mut game.world;
                    let (a, b) = (w.wizards[0], *w.wizards.get(1).ok_or("--fall-at needs --humans 2")?);
                    let hp = w.a(a).hp;
                    w.am(a).last_dir = glam::Vec3::X;
                    w.take(a, hp + 1.0);
                    let at = w.pos(a) + glam::Vec3::new(-1.6, 0.0, 0.3);
                    w.am(b).pos = at;
                }
                if lua_at == Some(t) && let Some(code) = arg("--lua") {
                    eprintln!("lua: {}", spellstorm::rules::console(&mut game.world, &code)?);
                    // Its events (a nova, a burst) show: the next tick clears them.
                    game.view.fx.absorb(&game.world);
                }
                if let Some(els) = bolts.as_ref().filter(|e| !e.is_empty())
                    && t + 48 >= ticks
                    && t % 8 == 0
                {
                    let id = game.world.wizards[0];
                    let mut counts: Vec<(spellstorm::El, u8)> = Vec::new();
                    for &e in els {
                        match counts.iter_mut().find(|c| c.0 == e) {
                            Some(c) => c.1 += 1,
                            None => counts.push((e, 1)),
                        }
                    }
                    let scales = spellstorm::balance::bolt_scales(&counts, els[0], 1.0);
                    let bs = spellstorm::spells::BoltSpell { counts, primary: Some(els[0]), scales };
                    let dir = glam::Vec3::NEG_Z;
                    let at = game.world.staff_tip(id) + dir * 0.1;
                    game.world.fire_bolt(spellstorm::spells::Bolt::new(id, bs, dir, at, Vec::new(), 1.0, true));
                }
                if swing {
                    let w = &mut game.world;
                    let id = w.wizards[0];
                    if swung_at.is_some_and(|s| t == s + 1) {
                        w.wiz_mut(id).input.held = 0;
                    }
                    if swung_at.is_some_and(|s| t >= s + 1 + swing_ticks) {
                        break;
                    }
                    if swung_at.is_none() && t >= swing_after {
                        let me = w.pos(id);
                        let near = w.enemies.iter().copied().filter(|&e| w.alive(e)).map(|e| (e, w.pos(e))).min_by(|a, b| a.1.distance(me).total_cmp(&b.1.distance(me)));
                        if let Some((e, p)) = near && p.distance(me) < spellstorm::wizard::swing_reach() + w.a(e).radius - 0.2 {
                            let d = p - me;
                            let mut wz = w.wiz_mut(id);
                            wz.input.aim = glam::Vec2::new(d.x, d.z).normalize_or_zero();
                            wz.input.held = 1 << spellstorm::wizard::Pad::RB;
                            swung_at = Some(t);
                        }
                    }
                }
                // --walk: the first wizards stroll in a circle (a look at the gait).
                if walkers > 0 {
                    let k = t as f32 / 60.0;
                    game.step(&vec![app::Controls { mv: [k.cos() * 0.8, k.sin() * 0.8], ..Default::default() }; walkers]);
                } else {
                    game.step(&[]);
                }
                if until_swing && t >= ticks && game.world.wizards.iter().any(|&id| { let s = game.world.wiz(id).swing_t; let at: f64 = std::env::var("SPELLSTORM_SWING").ok().and_then(|v| v.parse().ok()).unwrap_or(0.15); s > at - 0.017 && s <= at }) {
                    break;
                }
                if std::env::var_os("SPELLSTORM_EVENTS").is_some() {
                    for e in &game.world.events {
                        let d = format!("{e:?}");
                        *counts.entry(d.split([' ', '(', '{']).next().unwrap_or("").to_string()).or_insert(0u32) += 1;
                    }
                }
                if let Some(d) = &out_dir {
                    if t >= seq_from && (t - seq_from) % seq_every == 0 && seq_n < seq_count {
                        let rgba = shot.frame(&mut game)?;
                        if game.view.steady_camera {
                            let cam = game.view.camera;
                            cameras.push((t, cam.pos.to_array(), cam.target.to_array(), cam.fov_y));
                        }
                        let path = format!("{d}/{seq_n:05}.png");
                        image::save_buffer(&path, &rgba, w, h, image::ColorType::Rgba8).map_err(|e| e.to_string())?;
                        seq_n += 1;
                        if seq_n == seq_count {
                            if !cameras.is_empty() {
                                std::fs::write(format!("{d}/camera.json"), serde_json::to_vec(&cameras).unwrap())
                                    .map_err(|e| e.to_string())?;
                            }
                            eprintln!("sequence: {seq_n} frames in {d} ({:.1}s)", started.elapsed().as_secs_f32());
                            return Ok(());
                        }
                    } else if game.view.stale(&game.world) {
                        shot.frame(&mut game)?;
                    } else {
                        // Every tick moves the bodies one tick on; a captured
                        // frame poses its own.
                        let r = shot.renderer().ok_or("no renderer")?;
                        game.view.pose(&gpu, r, &game.world, 1.0 / 60.0, [w, h])?;
                    }
                    continue;
                }
                if t % 4 == 0 && (until_swing || t + 1 < ticks) {
                    if game.view.stale(&game.world) {
                        shot.frame(&mut game)?;
                    } else {
                        let r = shot.renderer().ok_or("no renderer")?;
                        game.view.pose(&gpu, r, &game.world, 4.0 / 60.0, [w, h])?;
                    }
                }
            }
            if !counts.is_empty() {
                eprintln!("events: {counts:?}");
            }
            if let Some(code) = arg("--lua").filter(|_| lua_at.is_none()) {
                eprintln!("lua: {}", spellstorm::rules::console(&mut game.world, &code)?);
                game.view.fx.absorb(&game.world);
                game.step(&[]);
            }
            if flag("--menu") {
                game.menu.show(false, &game.world);
            }
            let mut rgba = vec![];
            for _ in 0..numf("--frames", if until_swing { 1.0 } else { 4.0 }) as u32 {
                rgba = shot.frame(&mut game)?;
            }
            image::save_buffer(&out, &rgba, w, h, image::ColorType::Rgba8).map_err(|e| e.to_string())
        }
        "audio" => {
            // The mix lab (mixlab.rs, docs/audio-mix-judge.md): bots play
            // each scenario with no screen; its sound, stems, spectrograms
            // and metrics.json go to DIR/<scenario>/.
            let dir = std::path::PathBuf::from(arg("--out-dir").unwrap_or_else(|| "target/spellstorm-mix".into()));
            let mix = match arg("--mix") {
                Some(p) => spellstorm_app::sound::MixCfg::parse(&std::fs::read_to_string(&p).map_err(|e| format!("{p}: {e}"))?)?,
                None => spellstorm_app::sound::MixCfg::shipped(),
            };
            // --sounds: each sound alone at fader 0 (what mix.json adds to).
            if flag("--sounds") {
                let levels = spellstorm_app::mixlab::sound_levels()?;
                for (n, l, p, s) in &levels { println!("{n:14} {l:6.1} LUFS (loudest 400 ms)  peak {p:6.1} dBFS  {s:.2} s"); }
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let j: serde_json::Value = levels.iter().map(|(n, l, p, s)| (n.clone(), serde_json::json!({ "momentary_max_lufs": l, "peak_db": p, "seconds": s }))).collect::<serde_json::Map<_, _>>().into();
                std::fs::write(dir.join("sounds.json"), serde_json::to_string_pretty(&j).unwrap_or_default()).map_err(|e| e.to_string())?;
                return Ok(());
            }
            let seconds = numf("--seconds", 20.0);
            let list: Vec<String> = arg("--scenario").map(|s| s.split(',').map(String::from).collect()).unwrap_or_else(|| spellstorm_app::mixlab::SCENARIOS.iter().map(|s| s.to_string()).collect());
            let mut bad = Vec::new();
            for s in &list {
                let t = std::time::Instant::now();
                let m = spellstorm_app::mixlab::write(s, &mix, seconds, &dir)?;
                eprintln!("{s}: master {} LUFS, peak {} dB, {:.1}s -> {}", m["master"]["lufs"], m["master"]["peak_db"], t.elapsed().as_secs_f32(), dir.join(s).display());
                bad.extend(spellstorm_app::mixlab::check(&m));
            }
            for b in &bad { eprintln!("out of bounds: {b}"); }
            if bad.is_empty() || !flag("--check") { Ok(()) } else { Err(format!("{} mix bounds broken", bad.len())) }
        }
        _ => Err("usage: spellstorm play [--players N] [--bots N] [--live [PORT]] | shot --out frame.png [--seed 7] [--bots 3] [--ticks 240]".into()),
    }
}
