#![cfg_attr(windows, windows_subsystem = "windows")]
//! Sideways: native play, deterministic simulation, captures and sound tools.

mod drive_capture;
mod audio_out;
mod biome_land;
mod sound;
mod car_look;
mod car_model;
mod car_headlights;
mod car_lamps;
mod exhaust_fx;
mod wheel_effects;
mod chase_camera;
mod distant_forest;
mod gpu_run;
mod ground_cover;
mod grass_voxel_asset;
mod grass_field;
mod live_ground_cover;
mod nature;
mod upscale;
mod adaptive_quality;
mod far_ground_cover;
mod input;
mod hud;
mod play;
mod engine_debug;
mod debug_environment;
mod tree_tuning;
mod render_baseline;
mod procedural_rocks;
mod procedural_sky;
mod roadside_crowds;
mod roadside_hits;
mod splitscreen_club;
mod shot;
mod visuals;
mod tree_assets;
mod plant_species;
mod plant_population;
mod voxel_tree_patch;

fn main() {
    app::startup::init("Sideways", None);
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |name: &str, default: &str| -> String {
        args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned().unwrap_or(default.to_string())
    };
    let code = match args.first().map(|s| s.as_str()) {
        Some("play") | None => play::run(&args),
        Some(arg) if arg.starts_with("--") && arg!="--help" && arg!="--version" => play::run(&args),
        Some("replay-drive") => match drive_capture::run(&args[1..]) { Ok(()) => 0, Err(e) => { eprintln!("replay-drive: {e}"); 1 } },
        Some("sound") => sound::run(&args),
        Some("bench") => bench(&opt("--car", "rally2"), args.iter().position(|a| a == "--cars").map(|i| args[i + 1].as_str())),
        Some("sim") => sim(&args),
        Some("shot") => {
            let nature = match nature::Nature::parse(&args) { Ok(n)=>n, Err(e)=>{eprintln!("shot: {e}");std::process::exit(2);} };
            let upscale = match upscale::parse(&args) { Ok(n)=>n, Err(e)=>{eprintln!("shot: {e}");std::process::exit(2);} };
            let size: Vec<u32> = opt("--size", "960x540").split('x').map(|x| x.parse().unwrap()).collect();
            shot::run(&shot::ShotArgs {
                nature,
                upscale,
                out: args.get(1).cloned().unwrap_or("shot.png".into()),
                seed: opt("--seed", "1").parse().unwrap(),
                km: opt("--km", "2").parse().unwrap(),
                at: opt("--at", "300").parse().unwrap(),
                frames: opt("--frames", "400").parse().unwrap(),
                size: (size[0], size[1]),
                weather: args.iter().position(|a| a == "--weather").map(|i| args[i + 1].clone()),
                land: match args.iter().position(|a| a == "--biome").map(|i| args[i + 1].clone()).or_else(|| std::env::var("SIDEWAYS_BIOME").ok()) {
                    Some(b) => match biome_land::land(&b) { Ok(l) => Some(l), Err(e) => { eprintln!("shot: {e}"); std::process::exit(2); } },
                    None => None,
                },
                lod_pixels: opt("--lod", &crate::engine_debug::DEFAULT_LOD_PIXELS.to_string()).parse().unwrap(),
                picks: args
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| *a == "--pick")
                    .map(|(i, _)| {
                        let v: Vec<u32> = args[i + 1].split(',').map(|x| x.parse().unwrap()).collect();
                        (v[0], v[1])
                    })
                    .collect(),
                sets: args.iter().enumerate().filter(|(_, a)| *a == "--set").map(|(i, _)| args[i + 1].clone()).collect(),
                views: opt("--views", "1").parse().unwrap(),
                taa_frames: opt("--taa", "16").parse().unwrap(),
                ground_cover: opt("--ground-cover", "on") != "off",
                cam: args.iter().position(|a| a == "--cam").map(|i| args[i + 1].clone()),
                lineup: opt("--lineup", "0").parse().unwrap(),
                car_materials: args.iter().position(|a| a == "--car-materials").map(|i| args[i + 1].clone()),
                car_sets: args.iter().enumerate().filter(|(_, a)| *a == "--car-set").map(|(i, _)| args[i + 1].clone()).collect(),
                watch: args.iter().any(|a| a == "--watch"),
            })
        }
        Some("gpu-run") => {
            let jobs = sideways::game_assets::root().join("gpu-jobs.toml");
            gpu_run::run(&opt("--out", "gpu-out"), &opt("--jobs", &jobs.to_string_lossy()))
        },
        _ => {
            eprintln!("usage: sideways play [--views 1..4] [--shared-keyboard] [--scenario case.toml]\n       sideways bench [--car ID] [--cars data/cars.luau]\n       sideways sim [--ticks 45000] [--seed 1] [--km 2] [--trace players.0.kmh,players.0.along] [--events]\n       sideways shot out.png [--seed N] [--km K]\n       sideways sound out.wav [--car ID]");
            2
        }
    };
    std::process::exit(code);
}

/// Native handling benchmark and its acceptance limits.
fn bench(car: &str, cars_path: Option<&str>) -> i32 {
    let cars = match sideways::spec::Cars::load(cars_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let t0 = std::time::Instant::now();
    let r = match sideways::bench::run(&cars, car) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("bench: {e}");
            return 1;
        }
    };
    let ms = t0.elapsed().as_secs_f64() * 1e3;
    println!("{:<18} {:>9}", "", "sideways");
    for (k, v) in &r.results {
        println!("{k:<18} {:>9}", num(v));
    }
    println!("{} ticks ({:.0} s simulated) in {ms:.0} ms", r.ticks, r.ticks as f64 / 120.0);
    for f in &r.failures {
        println!("FAIL {f}");
    }
    println!("bench: {}", if r.failures.is_empty() { "ok" } else { "FAILED" });
    if r.failures.is_empty() { 0 } else { 1 }
}

fn num(v: &serde_json::Value) -> String {
    match v.as_f64() {
        Some(x) => {
            let s = format!("{x:.3}");
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        }
        None => v.to_string(),
    }
}

/// Bots race stages deterministically at the game's fixed simulation rate.
fn sim(args: &[String]) -> i32 {
    use kern::Sim;
    let opt = |name: &str, default: &str| -> String {
        args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned().unwrap_or(default.to_string())
    };
    let ticks: u64 = opt("--ticks", "45000").parse().unwrap();
    let seed: u64 = opt("--seed", "1").parse().unwrap();
    let mut settings = sideways::race::Settings::default();
    settings.vegetation = match nature::Nature::parse(args) {Ok(n)=>n.vegetation,Err(e)=>{eprintln!("sim: {e}");return 2;}};
    settings.stage_km = opt("--km", "3").parse().unwrap();
    settings.rivals = opt("--rivals", "1").parse().unwrap();
    settings.bots = opt("--bots", "1").parse().unwrap();
    if args.iter().any(|a| a == "--weather") {
        settings.weather = Some(opt("--weather", "clear"));
    }
    if args.iter().any(|a| a == "--biome") {
        settings.land = match biome_land::land(&opt("--biome", "temperate")) { Ok(l) => Some(l), Err(e) => { eprintln!("sim: {e}"); return 2; } };
    }
    let cars = match sideways::spec::Cars::load(args.iter().position(|a| a == "--cars").map(|i| args[i + 1].as_str())) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let paths: Vec<String> = args.iter().position(|a| a == "--trace").map(|i| args[i + 1].split(',').map(String::from).collect()).unwrap_or_default();
    let every: u64 = opt("--every", "120").parse().unwrap();
    let from: u64 = opt("--from", "0").parse().unwrap();
    let to: u64 = opt("--to", &u64::MAX.to_string()).parse().unwrap();
    let t0 = std::time::Instant::now();
    let mut timings = kern::Timings::default();
    let mut race = timings.span("first stage", || sideways::race::Race::new(seed, settings, cars));
    let mut trace = kern::Trace::new(&paths);
    for _ in 1..ticks {
        race.step(&mut timings);
        if !paths.is_empty() && race.tick() % every == 0 && race.tick() >= from && race.tick() <= to {
            trace.sample(&race);
        }
    }
    let secs = t0.elapsed().as_secs_f64();
    if args.iter().any(|a| a == "--events") {
        for e in &race.events {
            println!("{e}");
        }
    }
    if !paths.is_empty() {
        print!("{}", trace.table(opt("--rows", "30").parse().unwrap()));
    }
    if let Some(i) = args.iter().position(|a| a == "--probe") {
        let v: Vec<f32> = args[i + 1].split(',').map(|x| x.parse().unwrap()).collect();
        for line in race.probe(v[0], v[1], v.get(2).copied().unwrap_or(2.0)) {
            println!("probe {line}");
        }
    }
    let (stats, hash) = race.summary();
    println!("sim: {} hash {hash}", serde_json::to_string(&stats).unwrap());
    println!("{ticks} ticks ({:.0} s simulated) in {secs:.2} s, {:.0}x realtime", ticks as f64 / 120.0, ticks as f64 / 120.0 / secs);
    print!("{}", timings.table());
    let missing: Vec<&str> = [("stages", stats.stages as f64), ("finishes", stats.finishes as f64), ("shifts", stats.shifts as f64), ("slides", stats.slides)]
        .iter()
        .filter(|(_, v)| *v <= 0.0)
        .map(|(k, _)| *k)
        .collect();
    if missing.is_empty() {
        println!("sim: ok");
        0
    } else {
        println!("sim: never happened: {missing:?}");
        1
    }
}
