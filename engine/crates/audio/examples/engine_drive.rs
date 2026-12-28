//! Hear and measure engine voices on one short drive: idle, two blips, a
//! full pull through four gears, the limiter, lifting off and a stop.
//!
//!     cargo run --release -p audio --features luau --example engine_drive -- \
//!         SOUNDS.luau out.wav NAME[:LIMIT_RPM[:IDLE_RPM]]...
//!
//! SOUNDS.luau is a patch file (`games/warp-theft-auto/sounds/motor.luau`)
//! or a preset file that returns `sounds` (`games/sideways/data/sounds.luau`).
//! Prints the level at idle and on the pull, and the cost of one voice.
use audio::{Controls, EngineVoice, SAMPLE_RATE, Sounds, analysis, synth};

const SECONDS: f32 = 15.0;
/// Engine turns per second for each metre per second, in gears 1 to 4.
const GEARS: [f32; 4] = [7.0, 4.6, 3.4, 2.7];

/// The drive as the voice sees it, in 64-sample blocks.
fn drive(limit: f32, idle: f32) -> Vec<Controls> {
    let dt = 64.0 / SAMPLE_RATE;
    let (mut rpm, mut speed, mut gear, mut cut) = (idle, 0.0f32, 0usize, 0.0f32);
    (0..(SECONDS / dt) as usize).map(|i| {
        let t = i as f32 * dt;
        let throttle = if (2.0..2.35).contains(&t) || (2.9..3.4).contains(&t) || (4.2..11.5).contains(&t) { 1.0 } else { 0.0 };
        let coupled = (4.2..14.3).contains(&t);
        cut = (cut - dt).max(0.0);
        if coupled {
            let load = if cut > 0.0 { 0.0 } else { throttle - 0.18 * rpm / limit };
            let turn = GEARS[gear] * limit / 7000.0;
            speed = (speed + load * 11.0 * GEARS[gear] / GEARS[0] * dt - if t > 12.8 { 9.0 * dt } else { 0.0 }).max(0.0);
            let wheels = (speed * turn * 60.0).max(idle);
            rpm += (wheels.max(if throttle > 0.0 && speed < 6.0 { limit * 0.45 } else { idle }) - rpm) * (dt / 0.05).min(1.0);
            // The last gear but one is held on the limiter.
            if rpm > limit * 0.94 && gear < 2 && cut == 0.0 { gear += 1; cut = 0.12; }
            if rpm > limit { rpm = limit; speed = speed.min(limit / turn / 60.0); }
            if throttle == 0.0 && rpm < limit * 0.35 && gear > 0 { gear -= 1; }
        } else {
            rpm += if throttle > 0.0 { limit * 2.2 * dt } else { (idle - rpm) * (dt / 0.35) };
            rpm = rpm.min(limit);
        }
        Controls { rpm, throttle, load: throttle * 0.9 - 0.1, cut: cut > 0.0 || rpm >= limit, gear: if coupled { gear as i32 + 1 } else { 0 }, speed }
    }).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [file, out, cars @ ..] = args.as_slice() else { panic!("usage: engine_drive SOUNDS.luau out.wav NAME[:LIMIT[:IDLE]]...") };
    let text = std::fs::read_to_string(file).unwrap_or_else(|e| panic!("{file}: {e}"));
    let presets = Sounds::parse_luau(file, &text);
    let mut all = Vec::new();
    for car in cars {
        let mut parts = car.split(':');
        let name = parts.next().unwrap();
        let mut number = |or: f32| parts.next().map_or(or, |v| v.parse().expect("a number of rpm"));
        let controls = drive(number(7000.0), number(900.0));
        let mut wav = vec![0.0f32; controls.len() * 64];
        let t0 = std::time::Instant::now();
        if let Ok(presets) = &presets {
            let mut voice = EngineVoice::new(presets.for_car(name).unwrap(), SAMPLE_RATE, 1);
            for (c, block) in controls.iter().zip(wav.chunks_mut(64)) {
                voice.set(*c);
                voice.render_add(block, 1.0);
            }
        } else {
            let patches = synth::lua::load(std::path::Path::new(file).file_stem().unwrap().to_str().unwrap(), &text).unwrap();
            let patch = patches.iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no patch {name}"));
            let (tx, mut mix) = synth::mixer(synth::Layout::mono(), 1, SAMPLE_RATE);
            let h = tx.play(&std::sync::Arc::new(patch.clone()), &[("rpm", controls[0].rpm)], synth::Play::default());
            for (c, block) in controls.iter().zip(wav.chunks_mut(64)) {
                for (k, v) in [("rpm", c.rpm), ("throttle", c.throttle), ("load", c.load), ("cut", c.cut as u8 as f32), ("gear", c.gear as f32), ("speed", c.speed)] { tx.set(&h, k, v); }
                mix.render(block, 1);
            }
        }
        let took = t0.elapsed().as_secs_f32();
        let db = |a: f32, b: f32| 20.0 * analysis::rms(&wav[(a * SAMPLE_RATE) as usize..(b * SAMPLE_RATE) as usize]).max(1e-6).log10();
        println!("{name:20} idle {:6.1} dB  pull {:6.1} dB  overrun {:6.1} dB  peak {:.2}  {:.1} % of a core",
            db(1.0, 2.0), db(5.0, 9.0), db(11.8, 12.6), wav.iter().fold(0.0f32, |m, v| m.max(v.abs())), took / SECONDS * 100.0);
        all.extend(wav);
        all.extend(vec![0.0; SAMPLE_RATE as usize / 2]);
    }
    analysis::write_wav(std::path::Path::new(out), SAMPLE_RATE as u32, 1, &all).unwrap();
}
