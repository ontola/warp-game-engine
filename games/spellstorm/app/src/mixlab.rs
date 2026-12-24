//! The mix lab: Spellstorm played by bots with no screen, its sound
//! rendered offline (deterministic: same seed, same mix, same samples), and
//! the measurements the AI mix judge reads (docs/audio-mix-judge.md):
//! loudness per bus and master (approximate BS.1770 LUFS), peaks and
//! limiting, each bus's share, masking between buses, and how often each
//! sound starts.
use crate::sound::{MixCfg, Sounds, BUSES};
use audio::analysis::{downmix, fft};
use serde_json::{json, Value};
use spellstorm::{Seat, Settings, World};

pub const SCENARIOS: [&str; 3] = ["calm", "fight", "boss"];
const SR: f32 = audio::SAMPLE_RATE;
const TICK_FRAMES: usize = (SR as usize) / 60;

/// A rendered scenario: master and stems (stereo interleaved) and the log.
pub struct Capture {
    pub name: String,
    pub master: Vec<f32>,
    pub stems: Vec<Vec<f32>>,
    pub pre_peak: f32,
    pub limited: usize,
    pub comp_max: f32,
    pub duck_max: f32,
    pub starts: Vec<crate::sound::Start>,
    pub dropped: std::collections::BTreeMap<String, u32>,
    /// The most voices playing at once, per bus.
    pub voices: Vec<usize>,
    pub seconds: f32,
}

/// Play `name` with bots for `seconds` and record it with `mix`.
pub fn render(name: &str, mix: &MixCfg, seconds: f32) -> Result<Capture, String> {
    // The scenarios are fixed fights the mix is judged on: blood as it was
    // when they were chosen, and no knockback from damage
    // (hit_knockback) or from the sword (sword_knockback), or the bots end up in other fights with other spells
    // (calm went from under 70% to 81% spells by that alone).
    spellstorm::knobs::set("blood_share", 0.0);
    spellstorm::knobs::set("hit_knockback", 0.0);
    spellstorm::knobs::set("sword_knockback", 0.0);
    let seats: Vec<Seat> = (0..3).map(Seat::bot).collect();
    let mut w = World::new(&seats, 7, Settings::default());
    // Where each scenario starts listening.
    let warm = match name {
        // The first steps into the chapel: a few bolts, the first pack.
        "calm" => 60,
        // The Sunken Isles, deep in: packs of monsters and every spell.
        "fight" => {
            w.run.biome_index = 2;
            w.enter_level();
            1500
        }
        // The Gravekeeper right in front of the party.
        "boss" => 30,
        _ => return Err(format!("no scenario {name} (has {})", SCENARIOS.join(", "))),
    };
    for _ in 0..warm { w.step(); }
    if name == "boss" {
        let at = w.pos(w.wizards[0]) + glam::Vec3::new(0.0, 0.0, -9.0);
        w.spawn_enemy(spellstorm::enemy::kind("gravekeeper"), at, false, -1);
    }
    let (mut s, mut desk) = Sounds::offline(mix.clone())?;
    let ticks = (seconds * 60.0) as usize;
    let mut master = Vec::with_capacity(ticks * TICK_FRAMES * 2);
    let mut block = vec![0.0f32; TICK_FRAMES * 2];
    let mut voices = vec![0usize; BUSES.len()];
    for _ in 0..ticks {
        w.step();
        s.hear(&w);
        audio::Source::render(&mut desk, &mut block, 2);
        master.extend_from_slice(&block);
        for (b, v) in voices.iter_mut().enumerate() { *v = (*v).max(desk.active(b)); }
    }
    let t = desk.taps.take().unwrap_or_default();
    let (starts, dropped) = s.log.take().unwrap_or_default();
    Ok(Capture { name: name.into(), master, stems: t.stems, pre_peak: t.pre_peak, limited: t.limited, comp_max: t.comp_max, duck_max: t.duck_max, starts, dropped, voices, seconds })
}

fn db(x: f32) -> f32 { if x > 1e-10 { 20.0 * x.log10() } else { -200.0 } }
fn round1(x: f32) -> f64 { (x as f64 * 10.0).round() / 10.0 }
fn round3(x: f32) -> f64 { (x as f64 * 1000.0).round() / 1000.0 }

/// Loudness by BS.1770 (K-weighting at 48 kHz, 400 ms blocks, gated):
/// integrated, the loudest short-term (3 s) and the loudness range.
pub struct Loudness { pub integrated: f32, pub short_max: f32, pub range: f32, /// The loudest 400 ms.
    pub momentary_max: f32 }

pub fn loudness(x: &[f32], ch: usize) -> Loudness {
    // The two K-weighting biquads for 48 kHz.
    let stages = [
        ([1.535_124_9, -2.691_696_2, 1.198_392_8], [-1.690_659_3, 0.732_480_8]),
        ([1.0, -2.0, 1.0], [-1.990_047_5, 0.990_072_25]),
    ];
    let frames = x.len() / ch;
    let mut ms = vec![0.0f64; frames];
    for c in 0..ch {
        let mut y: Vec<f32> = x.iter().skip(c).step_by(ch).copied().collect();
        for (b, a) in stages {
            let (mut x1, mut x2, mut y1, mut y2) = (0.0f32, 0.0, 0.0, 0.0);
            for v in y.iter_mut() {
                let o = b[0] * *v + b[1] * x1 + b[2] * x2 - a[0] * y1 - a[1] * y2;
                x2 = x1; x1 = *v; y2 = y1; y1 = o;
                *v = o;
            }
        }
        for (m, v) in ms.iter_mut().zip(&y) { *m += (*v as f64) * (*v as f64); }
    }
    let blocks = |len: f32, hop: f32| -> Vec<f64> {
        let (n, h) = ((len * SR) as usize, (hop * SR) as usize);
        if frames < n { return vec![ms.iter().sum::<f64>() / frames.max(1) as f64]; }
        (0..=(frames - n) / h).map(|k| ms[k * h..k * h + n].iter().sum::<f64>() / n as f64).collect()
    };
    let l = |z: f64| -0.691 + 10.0 * z.max(1e-20).log10();
    let gated = |zs: &[f64], rel: f64| -> Vec<f64> {
        let abs: Vec<f64> = zs.iter().copied().filter(|&z| l(z) > -70.0).collect();
        if abs.is_empty() { return abs; }
        let mean = abs.iter().sum::<f64>() / abs.len() as f64;
        abs.into_iter().filter(|&z| l(z) > l(mean) + rel).collect()
    };
    let mb = blocks(0.4, 0.1);
    let momentary_max = mb.iter().copied().map(l).fold(-70.0, f64::max);
    let m = gated(&mb, -10.0);
    let integrated = if m.is_empty() { -70.0 } else { l(m.iter().sum::<f64>() / m.len() as f64) };
    let st = blocks(3.0, 1.0);
    let short_max = st.iter().copied().map(l).fold(-70.0, f64::max);
    let mut sg: Vec<f64> = gated(&st, -20.0).into_iter().map(l).collect();
    sg.sort_by(f64::total_cmp);
    let range = if sg.len() < 2 { 0.0 } else { sg[((sg.len() - 1) as f64 * 0.95) as usize] - sg[((sg.len() - 1) as f64 * 0.1) as usize] };
    Loudness { integrated: integrated as f32, short_max: short_max as f32, range: range as f32, momentary_max: momentary_max as f32 }
}

/// Each sound alone at fader 0 (no limiter, the plain element timbre):
/// its loudest 400 ms (LUFS), peak (dBFS) and length. What mix.json's
/// dB is added to.
pub fn sound_levels() -> Result<Vec<(String, f32, f32, f32)>, String> {
    let patches = crate::sound::patches()?;
    let mut names: Vec<&String> = patches.keys().collect();
    names.sort();
    let mut out = Vec::new();
    for n in names {
        let (tx, mut m) = audio::synth::mixer(audio::synth::Layout::stereo(), 4, SR);
        tx.master(audio::synth::Master { compressors: Vec::new(), ceiling: 24.0 });
        let t = crate::sound::timbre(None);
        let params = [("tone", t[0]), ("bright", t[1]), ("grit", t[2]), ("wet", t[3]), ("airy", t[4])];
        tx.play(&patches[n], &params, audio::synth::Play::default());
        let x = m.render_seconds(if patches[n].max_length > 0.0 { patches[n].max_length } else { 2.0 } + 0.3);
        let peak = x.iter().fold(0.0f32, |a, v| a.max(v.abs()));
        let l = loudness(&x, 2);
        out.push((n.clone(), round1(l.momentary_max) as f32, round1(db(peak)) as f32, x.len() as f32 / 2.0 / SR));
    }
    Ok(out)
}

/// Band energies over time: frames × bands (log-spaced 60 Hz to 16 kHz).
pub const BANDS: usize = 24;
const N: usize = 2048;
const HOP: usize = 1024;

pub fn band_frames(mono: &[f32]) -> Vec<[f32; BANDS]> {
    let edges: Vec<f32> = (0..=BANDS).map(|k| 60.0 * (16_000.0f32 / 60.0).powf(k as f32 / BANDS as f32)).collect();
    let bin = |f: f32| ((f / SR * N as f32) as usize).clamp(1, N / 2);
    let win: Vec<f32> = (0..N).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos()).collect();
    let mut out = Vec::new();
    let mut k = 0;
    while k + N <= mono.len() {
        let mut re: Vec<f32> = mono[k..k + N].iter().zip(&win).map(|(a, b)| a * b).collect();
        let mut im = vec![0.0; N];
        fft(&mut re, &mut im);
        let mut row = [0.0f32; BANDS];
        for (b, r) in row.iter_mut().enumerate() {
            *r = (bin(edges[b])..bin(edges[b + 1]).max(bin(edges[b]) + 1)).map(|i| re[i] * re[i] + im[i] * im[i]).sum();
        }
        out.push(row);
        k += HOP;
    }
    out
}

/// Everything measured, as the judge reads it.
pub fn metrics(c: &Capture, mix: &MixCfg) -> Value {
    let master_l = loudness(&c.master, 2);
    let peak = c.master.iter().fold(0.0f32, |a, v| a.max(v.abs()));
    let clipped = c.master.iter().filter(|v| v.abs() >= 0.999).count();
    let bands: Vec<Vec<[f32; BANDS]>> = c.stems.iter().map(|s| band_frames(&downmix(s, 2))).collect();
    let energy: Vec<f32> = bands.iter().map(|f| f.iter().flat_map(|r| r.iter()).sum()).collect();
    let total: f32 = energy.iter().sum::<f32>().max(1e-20);
    let frames = bands.iter().map(Vec::len).min().unwrap_or(0);
    // Masking: the share of a bus's energy in (frame, band) cells where the
    // other buses together are louder than it; and by whom, most first.
    let mut buses = serde_json::Map::new();
    for (b, name) in BUSES.iter().enumerate() {
        let l = loudness(&c.stems[b], 2);
        let p = c.stems[b].iter().fold(0.0f32, |a, v| a.max(v.abs()));
        let (mut masked, mut by) = (0.0f32, vec![0.0f32; BUSES.len()]);
        for f in 0..frames {
            for k in 0..BANDS {
                let mine = bands[b][f][k];
                if mine <= 1e-12 { continue; }
                let others: f32 = (0..BUSES.len()).filter(|&o| o != b).map(|o| bands[o][f][k]).sum();
                if others > mine {
                    masked += mine;
                    for o in 0..BUSES.len() { if o != b && bands[o][f][k] > mine * 0.5 { by[o] += mine; } }
                }
            }
        }
        let mut who: Vec<(usize, f32)> = by.iter().copied().enumerate().filter(|x| x.1 > 0.0).collect();
        who.sort_by(|a, b| b.1.total_cmp(&a.1));
        let e = energy[b].max(1e-20);
        let starts = c.starts.iter().filter(|s| s.bus == b).count();
        // Where the bus sits: its energy-weighted band centre (Hz).
        let mut wsum = [0.0f32; BANDS];
        for f in 0..frames { for k in 0..BANDS { wsum[k] += bands[b][f][k]; } }
        let cen = wsum.iter().enumerate().map(|(k, v)| v * (k as f32 + 0.5)).sum::<f32>() / wsum.iter().sum::<f32>().max(1e-20);
        let centre_hz = 60.0 * (16_000.0f32 / 60.0).powf(cen / BANDS as f32);
        buses.insert(name.to_string(), json!({
            "fader_db": mix.buses.get(*name).copied().unwrap_or(0.0),
            "lufs": round1(l.integrated), "short_max_lufs": round1(l.short_max), "peak_db": round1(db(p)),
            "share": round3(energy[b] / total),
            "masked": round3(masked / e),
            "masked_by": who.iter().take(2).map(|(o, v)| json!({ "bus": BUSES[*o], "share": round3(v / e) })).collect::<Vec<_>>(),
            "centre_hz": centre_hz.round() as f64,
            "starts_per_s": round1(starts as f32 / c.seconds),
            "max_voices": c.voices[b],
        }));
    }
    let mut sounds = serde_json::Map::new();
    let mut keys: Vec<&str> = c.starts.iter().map(|s| s.key.as_str()).collect();
    keys.extend(c.dropped.keys().map(String::as_str));
    keys.sort();
    keys.dedup();
    for k in keys {
        let st: Vec<&crate::sound::Start> = c.starts.iter().filter(|s| s.key == k).collect();
        let loudest = st.iter().map(|s| s.db).fold(-200.0f32, f32::max);
        sounds.insert(k.into(), json!({
            "bus": mix.sounds.get(k).map(|s| s.bus.clone()).unwrap_or_default(),
            "db": mix.sounds.get(k).map_or(0.0, |s| s.db),
            "starts": st.len(), "per_s": round1(st.len() as f32 / c.seconds),
            "dropped_by_cooldown": c.dropped.get(k).copied().unwrap_or(0),
            "loudest_start_db": round1(loudest),
        }));
    }
    json!({
        "scenario": c.name, "seconds": c.seconds,
        "master": {
            "lufs": round1(master_l.integrated), "short_max_lufs": round1(master_l.short_max), "lra_lu": round1(master_l.range),
            "peak_db": round1(db(peak)), "pre_limiter_peak_db": round1(db(c.pre_peak)),
            "limited_ms": (c.limited as f64 / SR as f64 * 1000.0).round(), "clipped_samples": clipped,
            "compressor_max_db": round1(c.comp_max), "ambience_duck_max_db": round1(c.duck_max),
        },
        "buses": buses, "sounds": sounds,
    })
}

/// The hard bounds CI holds every scenario to (docs/audio-mix-judge.md):
/// what no judge round may break. Returns what is wrong.
pub fn check(m: &Value) -> Vec<String> {
    let mut bad = Vec::new();
    let f = |v: &Value| v.as_f64().unwrap_or(f64::NAN);
    let s = m["scenario"].as_str().unwrap_or("?");
    let lufs = f(&m["master"]["lufs"]);
    if !(-30.0..=-12.0).contains(&lufs) { bad.push(format!("{s}: master at {lufs} LUFS (want -30..-12)")); }
    if f(&m["master"]["clipped_samples"]) > 0.0 { bad.push(format!("{s}: {} clipped samples", m["master"]["clipped_samples"])); }
    let lim = f(&m["master"]["limited_ms"]) / (f(&m["seconds"]) * 1000.0);
    if lim > 0.05 { bad.push(format!("{s}: the limiter works {:.0}% of the time (want under 5%)", lim * 100.0)); }
    for (name, b) in m["buses"].as_object().into_iter().flatten() {
        let share = f(&b["share"]);
        if share > 0.7 { bad.push(format!("{s}: {name} is {:.0}% of everything (want under 70%)", share * 100.0)); }
        if f(&b["max_voices"]) >= 48.0 { bad.push(format!("{s}: {name} ran out of voices")); }
    }
    for (k, v) in m["sounds"].as_object().into_iter().flatten() {
        if f(&v["per_s"]) > 15.0 { bad.push(format!("{s}: {k} starts {} times a second (want 15 at most)", v["per_s"])); }
    }
    bad
}

/// A spectrogram picture: log frequency (60 Hz .. 16 kHz, high at the top)
/// against time, 60 dB of range below `top` (so stems share one scale).
pub fn spectrogram_png(x: &[f32], top_db: f32, path: &std::path::Path) -> Result<(), String> {
    let mono = downmix(x, 2);
    let rows = 160usize;
    let n = 2048usize;
    let hop = 1200usize;
    let win: Vec<f32> = (0..n).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos()).collect();
    let cols = mono.len().saturating_sub(n) / hop;
    if cols == 0 { return Err("too short".into()); }
    let mut img = image::RgbImage::new(cols as u32, rows as u32);
    for c in 0..cols {
        let mut re: Vec<f32> = mono[c * hop..c * hop + n].iter().zip(&win).map(|(a, b)| a * b).collect();
        let mut im = vec![0.0; n];
        fft(&mut re, &mut im);
        for r in 0..rows {
            let f0 = 60.0 * (16_000.0f32 / 60.0).powf(r as f32 / rows as f32);
            let f1 = 60.0 * (16_000.0f32 / 60.0).powf((r + 1) as f32 / rows as f32);
            let (a, b) = (((f0 / SR) * n as f32) as usize, (((f1 / SR) * n as f32) as usize).max(((f0 / SR) * n as f32) as usize + 1));
            let e: f32 = (a..b.min(n / 2)).map(|i| (re[i] * re[i] + im[i] * im[i]) / (b - a) as f32).sum::<f32>();
            let d = 10.0 * e.max(1e-20).log10() - 2.0 * db(n as f32 / 4.0);
            let v = ((d - (top_db - 60.0)) / 60.0).clamp(0.0, 1.0);
            // Dark blue, purple, orange, pale yellow.
            let px = [(v * 3.0).min(1.0).powf(0.8), (v * 1.6 - 0.6).clamp(0.0, 1.0), (0.25 + v * 1.2 - (v * 2.5 - 1.2).clamp(0.0, 1.0)).clamp(0.0, 1.0) * (1.0 - v * 0.3)];
            img.put_pixel(c as u32, (rows - 1 - r) as u32, image::Rgb(px.map(|p| (p * 255.0) as u8)));
        }
    }
    img.save(path).map_err(|e| e.to_string())
}

/// Render `scenario` and write `dir/<scenario>/`: master.wav, one WAV per
/// bus, metrics.json, master.png and a PNG per bus (one colour scale).
pub fn write(scenario: &str, mix: &MixCfg, seconds: f32, dir: &std::path::Path) -> Result<Value, String> {
    let c = render(scenario, mix, seconds)?;
    let d = dir.join(scenario);
    std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    let wav = |name: &str, x: &[f32]| audio::analysis::write_wav(&d.join(format!("{name}.wav")), SR as u32, 2, x).map_err(|e| e.to_string());
    wav("master", &c.master)?;
    let top = db(c.master.iter().fold(0.0f32, |a, v| a.max(v.abs()))).max(-30.0);
    spectrogram_png(&c.master, top, &d.join("master.png"))?;
    for (b, s) in c.stems.iter().enumerate() {
        wav(BUSES[b], s)?;
        spectrogram_png(s, top, &d.join(format!("{}.png", BUSES[b])))?;
    }
    let m = metrics(&c, mix);
    std::fs::write(d.join("metrics.json"), serde_json::to_string_pretty(&m).unwrap_or_default()).map_err(|e| e.to_string())?;
    Ok(m)
}
