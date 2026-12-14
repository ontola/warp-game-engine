//! Spellstorm's sound: procedural Luau patches (`games/spellstorm/sounds/*.luau`)
//! started from the sim's events, through one synth mixer per bus (player,
//! spells, enemies, world, ui, ambience) and a small master desk: bus gains,
//! ambience ducking, a compressor and a limiter. Every level is in
//! `sounds/mix.json`, which the AI mix judge (tools/mix_judge.py,
//! docs/audio-mix-judge.md) tunes from offline renders (crate::mixlab).
//!
//! Sounds come only from events and never touch the sim's random numbers, so
//! rollback and replays stay exact. A tick that is simulated again after a
//! rollback is not heard again (only the events after `advance` are).
use audio::synth::{self, CompiledPatch, Handle, Layout, Master, Mixer, Node, Patch, Place, Play, SoundSender, Unit};
use glam::Vec3;
use serde::Deserialize;
use spellstorm::fx::{Death, Ev};
use spellstorm::{El, World};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

/// The buses, in desk order (stems are written in this order too).
pub const BUSES: [&str; 6] = ["player", "spells", "enemies", "world", "ui", "ambience"];
const AMBIENCE: usize = 5;

/// The patch files, built in (the browser has no files to read).
pub const PATCHES: [(&str, &str); 5] = [
    ("player.luau", include_str!("../../sounds/player.luau")),
    ("spells.luau", include_str!("../../sounds/spells.luau")),
    ("enemies.luau", include_str!("../../sounds/enemies.luau")),
    ("world.luau", include_str!("../../sounds/world.luau")),
    ("ui.luau", include_str!("../../sounds/ui.luau")),
];

/// The shipped mix.
pub const MIX_JSON: &str = include_str!("../../sounds/mix.json");

/// mix.json: what you hear, by bus and by sound.
#[derive(Deserialize, Clone, Debug)]
pub struct MixCfg {
    pub master: MasterCfg,
    /// dB per bus.
    pub buses: BTreeMap<String, f32>,
    pub sounds: BTreeMap<String, SoundCfg>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct MasterCfg {
    /// Gain before the compressor (dB).
    pub db: f32,
    /// Compressor threshold (dBFS), ratio, attack and release (s).
    pub threshold: f32,
    pub ratio: f32,
    pub attack: f32,
    pub release: f32,
    /// Limiter ceiling (dBFS).
    pub ceiling: f32,
    /// The ambience bus dips by up to this (dB) while the other buses play
    /// above `duck_threshold` (dBFS peak).
    pub duck_db: f32,
    pub duck_threshold: f32,
    /// Room reverb on the placed buses: decay (s), damping, return level.
    pub room: [f32; 3],
}

impl Default for MasterCfg {
    fn default() -> Self {
        MasterCfg { db: 0.0, threshold: -12.0, ratio: 2.5, attack: 0.005, release: 0.25, ceiling: -1.0, duck_db: 6.0, duck_threshold: -24.0, room: [1.6, 0.5, 0.5] }
    }
}

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct SoundCfg {
    pub bus: String,
    pub db: f32,
    /// Random pitch spread (0.05: ±5 %).
    pub jitter: f32,
    /// Seconds before the same sound starts again; events in between are
    /// dropped (a ring of twelve bullets is one sound, a little louder).
    pub cooldown: f32,
    /// Room reverb send (0..1).
    pub reverb: f32,
    /// Fixed playback rate (1 as written).
    pub pitch: f32,
}

impl Default for SoundCfg {
    fn default() -> Self { SoundCfg { bus: "world".into(), db: 0.0, jitter: 0.0, cooldown: 0.0, reverb: 0.0, pitch: 1.0 } }
}

impl MixCfg {
    pub fn parse(json: &str) -> Result<MixCfg, String> { serde_json::from_str(json).map_err(|e| format!("mix.json: {e}")) }
    /// The shipped mix, or the file in `SPELLSTORM_MIX` (native).
    pub fn shipped() -> MixCfg {
        #[cfg(not(target_arch = "wasm32"))]
        if let Ok(p) = std::env::var("SPELLSTORM_MIX") {
            match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| MixCfg::parse(&s)) {
                Ok(m) => return m,
                Err(e) => eprintln!("sound: {p}: {e} (using the shipped mix)"),
            }
        }
        MixCfg::parse(MIX_JSON).expect("the shipped mix.json parses")
    }
    fn bus_db(&self, k: usize) -> f32 { self.buses.get(BUSES[k]).copied().unwrap_or(0.0) }
}

/// Every patch, compiled (from the built-in files, or `SPELLSTORM_SOUNDS`
/// natively while tuning).
pub fn patches() -> Result<HashMap<String, Arc<CompiledPatch>>, String> {
    let mut out = HashMap::new();
    for (name, src) in PATCHES {
        #[cfg(not(target_arch = "wasm32"))]
        let src: String = std::env::var("SPELLSTORM_SOUNDS").ok().and_then(|d| std::fs::read_to_string(std::path::Path::new(&d).join(name)).ok()).unwrap_or_else(|| src.to_string());
        for p in synth::lua::load(name, &src)? {
            let c = p.compile()?;
            out.insert(c.name.clone(), Arc::new(c));
        }
    }
    Ok(out)
}

/// Where the recorded sounds are: `sounds.json` and its files (the
/// browser fetched them into the vfs under this name, web.rs).
pub fn sounds_dir() -> std::path::PathBuf {
    if cfg!(any(target_arch = "wasm32", target_os = "android")) { return "spellstorm/assets/sounds".into(); }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(d) = std::env::var_os("SPELLSTORM_SAMPLES") { return d.into(); }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent().map(|d| d.join("sounds")).filter(|d| d.join("sounds.json").exists()) { return d; }
    }
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/sounds")
}

#[derive(Deserialize)]
struct Manifest { sounds: BTreeMap<String, Vec<Variant>> }

#[derive(Deserialize)]
struct Variant {
    file: String,
    /// Brings the file to -20 LUFS (its loudest 400 ms); mix.json sets the level from there.
    #[serde(default)]
    gain_db: f32,
    #[serde(default)]
    looping: bool,
}

pub(crate) type Samples = HashMap<String, Vec<(Arc<CompiledPatch>, f32)>>;

impl Variant {
    fn compile(&self, clip: audio::sfx::Clip) -> Result<(Arc<CompiledPatch>, f32), String> {
        let unit = Unit::Clip { name: self.file.clone(), samples: clip.0, looping: self.looping };
        let patch = Patch { name: self.file.clone(), nodes: vec![Node { unit, inputs: vec![] }], out: 0, looping: self.looping, ..Default::default() };
        Ok((Arc::new(patch.compile()?), self.gain_db))
    }
}

/// Recorded sounds by key (`bolt`, `bolt.fire`, `ambience.chapel`): each
/// variant as a clip patch and its gain. Chosen by the sound judge
/// (tools/sound_judge.py); a key without one plays its synth patch.
pub fn samples() -> HashMap<String, Vec<(Arc<CompiledPatch>, f32)>> {
    let dir = sounds_dir();
    let mut out = HashMap::new();
    let Ok(text) = vfs::read_to_string(dir.join("sounds.json")) else { return out };
    let m: Manifest = match serde_json::from_str(&text) {
        Ok(m) => m,
        Err(e) => { eprintln!("sound: sounds.json: {e}"); return out; }
    };
    for (key, vs) in m.sounds {
        let mut list = Vec::new();
        for v in vs {
            let clip = vfs::read(dir.join(&v.file)).map_err(|e| e.to_string()).and_then(|b| audio::sfx::decode_any(&b));
            match clip.and_then(|clip| v.compile(clip)) {
                Ok(sample) => list.push(sample),
                Err(e) => eprintln!("sound: {}: {e}", v.file),
            }
        }
        if !list.is_empty() { out.insert(key, list); }
    }
    out
}

/// One clip in flight at a time on the page's shared CPU worker. Do not
/// create an audio context here or retain a second bank after the game ends.
#[cfg(target_arch = "wasm32")]
pub(crate) async fn prepare_samples() -> Result<Samples, String> {
    let dir = sounds_dir();
    let text = vfs::read_to_string(dir.join("sounds.json")).map_err(|e| e.to_string())?;
    let manifest: Manifest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let count = manifest.sounds.values().map(Vec::len).sum::<usize>();
    let mut samples = Samples::new();
    let mut done = 0;
    let mut worker = true;
    let start = web_time::Instant::now();
    for (key, variants) in manifest.sounds {
        for v in variants {
            done += 1;
            app::web::progress(Some(0.63 + 0.13 * done as f32 / count as f32), &format!("Spellstorm: sounds {done}/{count}"));
            let path = dir.join(&v.file);
            let clip = match vfs::read(&path) {
                Ok(input) => crate::web::load_clip(input, &mut worker).await,
                Err(e) => Err(e.to_string()),
            };
            match clip.and_then(|clip| v.compile(clip)) {
                Ok(sample) => samples.entry(key.clone()).or_default().push(sample),
                Err(e) => app::web::log(&format!("Spellstorm sound: {}: {e}", v.file)),
            }
        }
    }
    let loaded = samples.values().map(Vec::len).sum::<usize>();
    app::web::log(&format!("Spellstorm: {loaded}/{count} recordings prepared in {:.0} ms", start.elapsed().as_secs_f32() * 1000.0));
    if loaded == 0 { return Err("no playable recordings".into()); }
    Ok(samples)
}

/// The base element a sample is chosen by (fusions sound like their base).
pub fn el_name(el: Option<El>) -> Option<&'static str> {
    Some(match el? {
        El::Fire | El::Magma => "fire",
        El::Frost | El::Ice => "frost",
        El::Water | El::Steam => "water",
        El::Lightning | El::Storm => "lightning",
        El::Earth | El::Mud => "earth",
        El::Air => "air",
        El::Poison => "poison",
        El::Void => "void",
    })
}

/// Element timbre for the patches: tone (Hz), bright, grit, wet, airy.
pub fn timbre(el: Option<El>) -> [f32; 5] {
    match el {
        None => [700.0, 0.5, 0.1, 0.0, 0.3],
        Some(El::Fire) => [220.0, 0.6, 0.7, 0.0, 0.5],
        Some(El::Frost) => [1400.0, 0.9, 0.1, 0.2, 0.3],
        Some(El::Water) => [420.0, 0.3, 0.0, 1.0, 0.2],
        Some(El::Lightning) => [1800.0, 1.0, 0.9, 0.0, 0.1],
        Some(El::Earth) => [110.0, 0.2, 0.5, 0.0, 0.0],
        Some(El::Air) => [600.0, 0.7, 0.0, 0.0, 1.0],
        Some(El::Poison) => [300.0, 0.4, 0.3, 0.7, 0.1],
        Some(El::Void) => [90.0, 0.15, 0.2, 0.0, 0.3],
        Some(El::Steam) => [500.0, 0.6, 0.1, 0.6, 0.8],
        Some(El::Ice) => [1600.0, 0.95, 0.2, 0.1, 0.2],
        Some(El::Mud) => [150.0, 0.2, 0.4, 0.8, 0.0],
        Some(El::Magma) => [130.0, 0.4, 0.9, 0.2, 0.2],
        Some(El::Storm) => [1200.0, 0.9, 0.8, 0.3, 0.7],
    }
}

/// The ambience patch's params for a biome.
fn ambience(biome: &str) -> [(&'static str, f32); 6] {
    let [wind, drip, rumble, fire, chill, choir] = match biome {
        "chapel" => [0.4, 0.0, 0.2, 0.0, 0.0, 0.6],
        "catacombs" => [0.1, 0.3, 0.5, 0.0, 0.0, 0.4],
        "isles" => [0.8, 0.2, 0.1, 0.0, 0.0, 0.0],
        "caves" => [0.1, 1.0, 0.5, 0.0, 0.0, 0.0],
        "keep" => [0.6, 0.0, 0.2, 0.0, 1.0, 0.0],
        "pit" => [0.2, 0.0, 0.8, 1.0, 0.0, 0.0],
        _ => [0.3, 0.0, 0.3, 0.0, 0.0, 0.0],
    };
    [("wind", wind), ("drip", drip), ("rumble", rumble), ("fire", fire), ("chill", chill), ("choir", choir)]
}

fn f32s(n: usize) -> Arc<Vec<AtomicU32>> { Arc::new((0..n).map(|_| AtomicU32::new(0f32.to_bits())).collect()) }
fn get(a: &AtomicU32) -> f32 { f32::from_bits(a.load(Ordering::Relaxed)) }
fn put(a: &AtomicU32, v: f32) { a.store(v.to_bits(), Ordering::Relaxed) }
fn lin(db: f32) -> f32 { 10f32.powf(db / 20.0) }

/// What the offline render records beside the output.
#[derive(Default)]
pub struct Taps {
    /// Each bus after its gain (interleaved, the desk's channels).
    pub stems: Vec<Vec<f32>>,
    /// The highest peak before the limiter (linear).
    pub pre_peak: f32,
    /// Frames the limiter pulled down by more than 1 dB.
    pub limited: usize,
    /// The most gain the compressor took (dB).
    pub comp_max: f32,
    /// The most the ambience ducked (dB).
    pub duck_max: f32,
}

/// The master desk: bus mixers, bus gains, ducking, compressor, limiter.
/// Live it is the speaker's source; offline it also records stems.
pub struct Desk {
    buses: Vec<Mixer>,
    /// Bus gains (dB) then the master's [db, threshold, ratio, attack,
    /// release, ceiling, duck_db, duck_threshold], set from the game thread.
    knobs: Arc<Vec<AtomicU32>>,
    buf: Vec<f32>,
    env: f32,
    duck_env: f32,
    limiter: f32,
    sr: f32,
    pub taps: Option<Taps>,
}

const KNOBS: usize = BUSES.len() + 8;

impl Desk {
    pub fn active(&self, bus: usize) -> usize { self.buses[bus].active() }
}

impl audio::Source for Desk {
    fn render(&mut self, out: &mut [f32], channels: usize) {
        let ch = channels.max(1);
        out.fill(0.0);
        self.buf.resize(out.len(), 0.0);
        let k = |i: usize| get(&self.knobs[i]);
        let m = BUSES.len();
        let (pre, thr, ratio, attack, release, ceiling, duck_db, duck_thr) = (lin(k(m)), k(m + 1), k(m + 2).max(1.0), k(m + 3), k(m + 4), lin(k(m + 5)), k(m + 6), k(m + 7));
        // Everything but the ambience first: its level drives the duck.
        for b in 0..m {
            if b == AMBIENCE { continue; }
            self.buses[b].render(&mut self.buf, ch);
            let g = lin(k(b));
            for (o, v) in out.iter_mut().zip(&self.buf) { *o += v * g; }
            if let Some(t) = &mut self.taps { t.stems[b].extend(self.buf.iter().map(|v| v * g)); }
        }
        let peak = out.iter().fold(0.0f32, |a, v| a.max(v.abs()));
        let over = (20.0 * peak.max(1e-9).log10() - duck_thr).clamp(0.0, 12.0) / 12.0;
        let block = (out.len() / ch) as f32 / self.sr;
        // Dips in 50 ms, comes back over 600 ms.
        let target = over * duck_db;
        let tau = if target > self.duck_env { 0.05 } else { 0.6 };
        self.duck_env += (target - self.duck_env) * (1.0 - (-block / tau).exp());
        self.buses[AMBIENCE].render(&mut self.buf, ch);
        let g = lin(k(AMBIENCE) - self.duck_env);
        for (o, v) in out.iter_mut().zip(&self.buf) { *o += v * g; }
        if let Some(t) = &mut self.taps {
            t.stems[AMBIENCE].extend(self.buf.iter().map(|v| v * g));
            t.duck_max = t.duck_max.max(self.duck_env);
        }
        // Master: gain, a peak compressor, a peak limiter.
        let att = (-1.0 / (attack.max(1e-4) * self.sr)).exp();
        let rel = (-1.0 / (release.max(1e-3) * self.sr)).exp();
        let lim_rel = (-1.0 / (0.05 * self.sr)).exp();
        for f in out.chunks_mut(ch) {
            // A broken patch is silenced, never passed on to the speakers.
            for v in f.iter_mut() { *v = if v.is_finite() { *v * pre } else { 0.0 }; }
            let p = f.iter().fold(0.0f32, |a, v| a.max(v.abs()));
            self.env = if p > self.env { p + (self.env - p) * att } else { p + (self.env - p) * rel };
            let lvl = 20.0 * self.env.max(1e-9).log10();
            let gr = if lvl > thr { (lvl - thr) * (1.0 - 1.0 / ratio) } else { 0.0 };
            let g = lin(-gr);
            let p = p * g;
            let released = 1.0 + (self.limiter - 1.0) * lim_rel;
            self.limiter = if p > 0.0 { released.min(ceiling / p) } else { released };
            for v in f.iter_mut() { *v *= g * self.limiter; }
            if let Some(t) = &mut self.taps {
                t.pre_peak = t.pre_peak.max(p);
                t.comp_max = t.comp_max.max(gr);
                if self.limiter < 0.891 { t.limited += 1; }
            }
        }
    }
}

/// Build the desk and its senders for `layout` at `sr`.
fn desk(layout: Layout, sr: f32, mix: &MixCfg) -> (Desk, Vec<SoundSender>, Arc<Vec<AtomicU32>>) {
    let knobs = f32s(KNOBS);
    let mut buses = Vec::new();
    let mut txs = Vec::new();
    for b in 0..BUSES.len() {
        #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
        let (tx, mut m) = synth::mixer(layout.clone(), if b == AMBIENCE { 4 } else { 48 }, sr);
        // Finished voices are freed off the audio thread (natively).
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(trash) = m.take_trash() { std::thread::Builder::new().name("sfx-trash".into()).spawn(move || for g in trash { drop(g) }).ok(); }
        // The desk does the limiting; each bus passes through.
        tx.master(Master { compressors: Vec::new(), ceiling: 24.0 });
        buses.push(m);
        txs.push(tx);
    }
    let d = Desk { buses, knobs: knobs.clone(), buf: Vec::new(), env: 0.0, duck_env: 0.0, limiter: 1.0, sr, taps: None };
    let s = (d, txs, knobs);
    set_knobs(&s.2, &s.1, mix);
    s
}

fn set_knobs(knobs: &[AtomicU32], txs: &[SoundSender], mix: &MixCfg) {
    let m = BUSES.len();
    for b in 0..m { put(&knobs[b], mix.bus_db(b)); }
    let c = &mix.master;
    for (i, v) in [c.db, c.threshold, c.ratio, c.attack, c.release, c.ceiling, c.duck_db, c.duck_threshold].into_iter().enumerate() { put(&knobs[m + i], v); }
    for (b, tx) in txs.iter().enumerate() {
        if BUSES[b] == "ui" || b == AMBIENCE { tx.room(0.5, 0.5, 0.0); } else { tx.room(c.room[0], c.room[1], c.room[2]); }
    }
}

/// One started sound, for the metrics.
#[derive(Clone, Debug)]
pub struct Start { pub t: f64, pub key: String, pub bus: usize, pub db: f32 }

/// The game side: events in, voices out.
pub struct Sounds {
    txs: Vec<SoundSender>,
    knobs: Arc<Vec<AtomicU32>>,
    patches: HashMap<String, Arc<CompiledPatch>>,
    samples: Samples,
    /// The last variant played per key (never twice in a row).
    last_variant: HashMap<String, usize>,
    /// A recorded bed playing for this biome.
    bed: Option<(&'static str, Handle)>,
    pub mix: MixCfg,
    last: HashMap<String, f64>,
    hp: Vec<f64>,
    amb_t: f64,
    /// The party fell: everything but the ui bus silent (Joep: only the
    /// dramatic bang, not the monsters fighting on behind it).
    hushed: bool,
    /// Footsteps: per walker, where it was last tick and how far it went
    /// since its last step.
    walk: HashMap<u64, (Vec3, f32)>,
    /// Running sprays (the flamethrower) and the loop each one plays.
    streams: HashMap<u64, (Handle, usize)>,
    /// When the level's next detail plays (detail.<biome>).
    detail_t: f64,
    biome: &'static str,
    rng: u32,
    warned: std::collections::HashSet<String>,
    /// Play the synth patches where a cue has no recording. Off for the
    /// speakers (Joep: the beeps must go; silence beats a synth), on offline
    /// so the mix lab and CI still hear every cue. SPELLSTORM_SYNTH=1 turns
    /// it on live.
    synth: bool,
    /// Offline: every start, and every event the cooldowns dropped.
    pub log: Option<(Vec<Start>, BTreeMap<String, u32>)>,
}

/// The live speakers: keep the speaker alive as long as the sounds.
pub struct Speakers { pub sounds: Sounds, _speaker: app::sound::Speaker }

impl Sounds {
    fn with(txs: Vec<SoundSender>, knobs: Arc<Vec<AtomicU32>>, mix: MixCfg, prepared: Option<Samples>) -> Result<Sounds, String> {
        // The local page plays the recordings only. Do not compile the
        // offline synth patches or decode the files again on the first tick.
        let (patches, samples) = match prepared {
            Some(bank) => (HashMap::new(), bank),
            None => (patches()?, samples()),
        };
        Ok(Sounds { txs, knobs, patches, samples, last_variant: HashMap::new(), bed: None, mix, last: HashMap::new(), hp: Vec::new(), amb_t: -1.0, hushed: false, walk: HashMap::new(), streams: HashMap::new(), detail_t: 0.0, biome: "", rng: 0x9e37_79b9, warned: Default::default(), synth: true, log: None })
    }

    /// Sound through the device's speakers (natively and in a browser).
    pub fn speakers() -> Result<Speakers, String> {
        Self::speakers_with(None)
    }

    pub(crate) fn speakers_with(prepared: Option<Samples>) -> Result<Speakers, String> {
        let mix = MixCfg::shipped();
        let mut made = None;
        let speaker = app::sound::open(|rate, channels| {
            let (d, txs, knobs) = desk(Layout::for_channels(channels), rate, &mix);
            made = Some((txs, knobs));
            let d: Box<dyn audio::Source> = Box::new(d);
            // In a browser the game can wait paused behind the room: silent.
            #[cfg(target_arch = "wasm32")]
            let d: Box<dyn audio::Source> = Box::new(Hushable(d));
            d
        })?;
        let (txs, knobs) = made.ok_or("no sound device")?;
        let mut sounds = Sounds::with(txs, knobs, mix, prepared)?;
        sounds.synth = std::env::var("SPELLSTORM_SYNTH").is_ok_and(|v| v == "1");
        Ok(Speakers { sounds, _speaker: speaker })
    }

    /// The same offline, stereo at 48 kHz, recording stems and starts.
    pub fn offline(mix: MixCfg) -> Result<(Sounds, Desk), String> {
        let (mut d, txs, knobs) = desk(Layout::stereo(), audio::SAMPLE_RATE, &mix);
        d.taps = Some(Taps { stems: vec![Vec::new(); BUSES.len()], ..Default::default() });
        let mut s = Sounds::with(txs, knobs, mix, None)?;
        s.log = Some((Vec::new(), BTreeMap::new()));
        Ok((s, d))
    }

    /// Take a new mix (live tuning, the judge loop).
    pub fn set_mix(&mut self, mix: MixCfg) {
        set_knobs(&self.knobs, &self.txs, &mix);
        self.mix = mix;
    }

    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / (1u32 << 24) as f32
    }

    /// Hear this tick's events.
    pub fn hear(&mut self, w: &World) {
        if w.paused {
            // No flamethrower roaring behind the pause menu.
            for (_, (h, bus)) in self.streams.drain() { self.txs[bus].stop(&h); }
            return;
        }
        let dead = matches!(w.run.state, spellstorm::run::State::Dead);
        if dead != self.hushed {
            self.hushed = dead;
            let ui = BUSES.iter().position(|b| *b == "ui").unwrap_or(4);
            for b in 0..BUSES.len() {
                if b != ui { put(&self.knobs[b], if dead { -120.0 } else { self.mix.bus_db(b) }); }
            }
        }
        if dead {
            for (_, (h, bus)) in self.streams.drain() { self.txs[bus].stop(&h); }
            if let Some((_, h)) = self.bed.take() { self.txs[AMBIENCE].stop(&h); }
            if w.events.iter().any(|e| matches!(e, Ev::YouDied)) {
                let c = w.wizards.first().map(|&id| w.pos(id)).unwrap_or(Vec3::ZERO);
                self.start(w.time, "you_died", None, c, None, &[], 1);
            }
            return;
        }
        // The party's middle: what the shared camera looks at.
        let alive: Vec<Vec3> = w.wizards.iter().filter(|&&id| w.alive(id)).map(|&id| w.pos(id)).collect();
        let centre = if alive.is_empty() { w.wizards.first().map(|&id| w.pos(id)).unwrap_or(Vec3::ZERO) } else { alive.iter().sum::<Vec3>() / alive.len() as f32 };
        // Same key in one tick: one voice, a little louder, at the nearest.
        let mut want: Vec<(&'static str, Option<Vec3>, Option<El>, Vec<(&'static str, f32)>, u32)> = Vec::new();
        let mut add = |key: &'static str, at: Option<Vec3>, el: Option<El>, extra: Vec<(&'static str, f32)>| {
            if let Some(x) = want.iter_mut().find(|x| x.0 == key) {
                x.4 += 1;
                let d = |p: Option<Vec3>| p.map_or(0.0, |p| p.distance(centre));
                if d(at) < d(x.1) { x.1 = at; x.2 = el; x.3 = extra; }
            } else {
                want.push((key, at, el, extra, 1));
            }
        };
        for e in &w.events {
            match e {
                Ev::Sound { at, key, el, power } if *power > 1.01 => {
                    // More behind it: the sound itself lower and louder
                    // (start), its element's impact under it, and from
                    // four elements on a deep thump too (Joep: enchanted
                    // magma sounded lame, three lightning like one).
                    let p = power.min(3.0);
                    add(key, Some(*at), *el, vec![("power", p)]);
                    if p >= 1.5 { add("impact", Some(*at), *el, vec![("size", p.min(2.0)), ("power", p)]); }
                    if p >= 2.4 { add("land", Some(*at), *el, vec![("size", (p * 0.6).min(1.8)), ("power", p - 1.0)]); }
                }
                Ev::Sound { at, key, el, .. } => add(key, Some(*at), *el, vec![]),
                Ev::Impact { at, el, size } => add("impact", Some(*at), *el, vec![("size", size.clamp(0.5, 2.0))]),
                Ev::Boom { at, r, .. } => add("boom", Some(*at), Some(El::Fire), vec![("size", (r / 3.0).clamp(0.6, 1.8))]),
                Ev::Nova { at, el, .. } => add("nova", Some(*at), *el, vec![]),
                Ev::Thunder { at, .. } => add("thunder", Some(*at), Some(El::Lightning), vec![]),
                Ev::Zap { a, .. } => add("zap", Some(*a), Some(El::Lightning), vec![]),
                Ev::Chain { pts, .. } => add("zap", pts.first().copied(), Some(El::Lightning), vec![]),
                Ev::Land { at, r, el, .. } => add("land", Some(*at), *el, vec![("size", (r / 2.5).clamp(0.6, 1.8))]),
                Ev::Splat { at, el, .. } => add("splat", Some(*at), Some(*el), vec![]),
                Ev::Spikes { at, el, .. } => add("spikes", Some(*at), Some(*el), vec![]),
                Ev::Summon { at } => add("summon", Some(*at), None, vec![]),
                Ev::PropBroke { prop, .. } => add("prop_break", w.level.props.get(*prop).map(|p| p.pos), None, vec![]),
                Ev::PropChip { prop } => add("prop_chip", w.level.props.get(*prop).map(|p| p.pos), None, vec![]),
                Ev::WizardDown { seat, .. } => add("wizard_down", w.wizards.get(*seat).map(|&id| w.pos(id)), None, vec![]),
                Ev::WizardUp { seat } => add("revive", w.wizards.get(*seat).map(|&id| w.pos(id)), None, vec![]),
                Ev::MonsterDied { id, kind, how } => {
                    let found = w.corpses.iter().chain(&w.enemies).find(|e| e.to_bits().get() == *id).map(|&e| w.pos(e));
                    let size = spellstorm::enemy::kinds().iter().find(|k| k.key == *kind).map_or(1.0, |k| if k.boss { 2.5 } else { k.size.clamp(0.6, 2.0) });
                    let how = match how { Death::Freeze => 1.0, Death::Gore => 2.0, Death::Burn => 3.0, Death::Shock => 4.0, Death::Void => 5.0, _ => 0.0 };
                    add("monster_die", found, None, vec![("size", size), ("how", how)]);
                }
                Ev::Banner { .. } => add("banner", None, None, vec![]),
                // A spell cast for the first time (the hint under a wizard
                // done) is silent: Joep, "too much, not needed". Unlocks
                // still play theirs (wizard.rs learn).
                Ev::Toast { .. } => add("toast", None, None, vec![]),
                Ev::Level { .. } => {
                    add("level_start", None, None, vec![]);
                    self.amb_t = -1.0;
                }
                Ev::YouDied => add("you_died", None, None, vec![]),
                Ev::RunOver { won: true } => add("victory", None, None, vec![]),
                _ => {}
            }
        }
        // A wizard losing health (any cause) is hurt.
        self.hp.resize(w.wizards.len(), 0.0);
        for (s, &id) in w.wizards.iter().enumerate() {
            let hp = w.actor(id).map_or(0.0, |a| a.hp);
            if hp < self.hp[s] - 0.5 && w.alive(id) { add("hurt", Some(w.pos(id)), None, vec![]); }
            self.hp[s] = hp;
        }
        // Footsteps, soft: a wizard every 0.75 m, a monster every stride of
        // its size. A jump of over 3 m in a tick (a blink, a respawn) is no step.
        let mut seen = Vec::new();
        let walkers = w.wizards.iter().map(|&id| (id, "step", 0.75f32)).chain(w.enemies.iter().filter_map(|&id| {
            let e = w.ecs.get::<&spellstorm::enemy::Enemy>(id).ok()?;
            if e.under { return None; }
            let k = spellstorm::enemy::kinds().get(e.kind)?;
            Some((id, "monster_step", 0.9 * k.size.clamp(0.6, 2.5)))
        }));
        for (id, key, stride) in walkers {
            if !w.alive(id) { continue; }
            let b = id.to_bits().get();
            let p = w.pos(id);
            seen.push(b);
            let (last, went) = self.walk.get(&b).copied().unwrap_or((p, 0.0));
            let d = Vec3::new(p.x - last.x, 0.0, p.z - last.z).length();
            let mut went = if d > 3.0 { 0.0 } else { went + d };
            if went >= stride {
                went = 0.0;
                add(key, Some(p), None, vec![]);
            }
            self.walk.insert(b, (p, went));
        }
        self.walk.retain(|b, _| seen.contains(b));
        for (key, at, el, extra, n) in want { self.start(w.time, key, at, centre, el, &extra, n); }
        // Sprays and beams (flamethrower, water jet): a loop as long as they run.
        let mut running = Vec::new();
        for &id in &w.fx {
            // Beams too (the water jet).
            // A beam hums as a beam, a spray hisses (Joep: the venom beam).
            let (el, at, cue) = if let Ok(sp) = w.ecs.get::<&spellstorm::spells::Spray>(id) {
                (sp.spell.primary, sp.at, "spray")
            } else if let Ok(bm) = w.ecs.get::<&spellstorm::spells::Beam>(id) {
                (bm.spell.primary, bm.from, if self.samples.contains_key("beam") { "beam" } else { "spray" })
            } else {
                continue;
            };
            let b = id.to_bits().get();
            running.push(b);
            if self.streams.contains_key(&b) { continue; }
            let bus = self.mix.sounds.get(cue).and_then(|c| BUSES.iter().position(|x| *x == c.bus)).unwrap_or(1);
            if let Some(h) = self.start(w.time, cue, Some(at), centre, el, &[], 1) { self.streams.insert(b, (h, bus)); }
        }
        // Cataclysms (overloads): a bed for what it is as long as it lasts
        // (blizzard, storm, tidal wave, the boulder rolling...) and a layer
        // per element added to it (a Burning Blizzard: the blizzard and
        // fire's crackle). Joep, 10 December: each sounds like what it is.
        for &id in &w.fx {
            let Ok(o) = w.ecs.get::<&spellstorm::spells::Overload>(id) else { continue };
            let primary = o.spell.primary;
            let on = match primary {
                // The meteor: its fall and boom are one-shots.
                Some(El::Fire) => false,
                // The boulder: its roll, once it has landed.
                Some(El::Earth) => o.t > spellstorm::spells::BOULDER_GROW + spellstorm::spells::BOULDER_THROW,
                Some(El::Lightning) => o.cloud.is_some(),
                _ => true,
            };
            if !on { continue; }
            let at = o.thing.or(o.cloud.map(|c| Vec3::new(c.x, 0.0, c.z))).unwrap_or(o.target);
            let b = id.to_bits().get();
            let mut layers: Vec<(u64, String)> = Vec::new();
            if let Some(e) = el_name(primary) { layers.push((b << 4, format!("cataclysm.{e}"))); }
            for (i, r) in o.riders.iter().enumerate().take(3) {
                if let Some(e) = el_name(Some(*r)) { layers.push(((b << 4) | (i as u64 + 1), format!("layer.{e}"))); }
            }
            drop(o);
            for (k, key) in layers {
                running.push(k);
                if self.streams.contains_key(&k) || !self.samples.contains_key(&key) { continue; }
                let base = key.split('.').next().unwrap_or("layer");
                let bus = self.mix.sounds.get(base).and_then(|c| BUSES.iter().position(|x| *x == c.bus)).unwrap_or(1);
                // The key itself picks the recording: no per-element cooldown clash.
                if let Some(h) = self.start(w.time, &key, Some(at), centre, None, &[], 1) { self.streams.insert(k, (h, bus)); }
            }
        }
        // A wizard winding up a spell (holding RT): a swell that grows until
        // it is let go; an overload (a level 3 spell) its own, bigger one.
        for &id in &w.wizards {
            let Ok(wz) = w.ecs.get::<&spellstorm::wizard::Wizard>(id) else { continue };
            let Some(sp) = wz.charging.as_ref() else { continue };
            let key = if sp.shape == spellstorm::grammar::Shape::Overload && self.samples.contains_key("charge.big") { "charge.big" } else { "charge" };
            drop(wz);
            if !self.samples.contains_key(key) { continue; }
            let k = id.to_bits().get() ^ 0xC4A2_0000_0000_0000;
            running.push(k);
            if self.streams.contains_key(&k) { continue; }
            let bus = self.mix.sounds.get("charge").and_then(|c| BUSES.iter().position(|x| *x == c.bus)).unwrap_or(0);
            if let Some(h) = self.start(w.time, key, Some(w.pos(id)), centre, None, &[], 1) { self.streams.insert(k, (h, bus)); }
        }
        // Something burning (Joep: a soft wood crackle, so a monster or the
        // ground set alight sounds different from the flamethrower), and
        // the ground's other fields (poison, ice, water...) each a quiet
        // loop: one per element, at its nearest field, while any lies.
        let mut near: Vec<(&'static str, Vec3)> = Vec::new();
        let mut note = |key: &'static str, at: Vec3| match near.iter_mut().find(|n| n.0 == key) {
            Some(n) => if at.distance(centre) < n.1.distance(centre) { n.1 = at },
            None => near.push((key, at)),
        };
        for &id in &w.enemies {
            if w.alive(id) && w.actor(id).is_some_and(|a| a.burn > 0.0) { note("burning", w.pos(id)); }
        }
        for &id in &w.fields {
            let Ok(f) = w.ecs.get::<&spellstorm::ground::Field>(id) else { continue };
            if f.fading { continue; }
            let key = match el_name(Some(f.kind)) {
                Some("fire") => "burning",
                Some("frost") => "ground.frost",
                Some("water") => "ground.water",
                Some("poison") => "ground.poison",
                Some("lightning") => "ground.lightning",
                Some("earth") => "ground.earth",
                Some("void") => "ground.void",
                _ => continue,
            };
            note(key, f.pos);
        }
        for (key, at) in near {
            if !self.samples.contains_key(key) { continue; }
            // Fixed stream ids far above any entity's.
            let k = u64::MAX - key.bytes().fold(0u64, |h, b| h.wrapping_mul(31).wrapping_add(u64::from(b))) % 1024;
            running.push(k);
            if self.streams.contains_key(&k) { continue; }
            let base = key.split('.').next().unwrap_or(key);
            let bus = self.mix.sounds.get(base).and_then(|c| BUSES.iter().position(|x| *x == c.bus)).unwrap_or(3);
            if let Some(h) = self.start(w.time, key, Some(at), centre, None, &[], 1) { self.streams.insert(k, (h, bus)); }
        }
        let txs = &self.txs;
        self.streams.retain(|b, (h, bus)| {
            let keep = running.contains(b);
            if !keep { txs[*bus].stop(h); }
            keep
        });
        // The bed: a recorded loop for the biome, else an eight-second
        // patch every six seconds.
        let biome = w.level.biome().id;
        // The level's details now and then (a far bell, a crow, a drip),
        // somewhere left or right of the party, under the fight like the bed.
        let detail = format!("detail.{biome}");
        if self.samples.contains_key(&detail) {
            if self.detail_t <= 0.0 {
                self.detail_t = w.time + 3.0 + 5.0 * f64::from(self.rand());
            } else if w.time >= self.detail_t {
                self.detail_t = w.time + 5.0 + 10.0 * f64::from(self.rand());
                let side = if self.rand() < 0.5 { -1.0 } else { 1.0 };
                let at = centre + Vec3::new(side * (6.0 + 8.0 * self.rand()), 0.0, -4.0 + 8.0 * self.rand());
                self.start(w.time, &detail, Some(at), centre, None, &[], 1);
            }
        }
        let bed_key = format!("ambience.{biome}");
        if self.samples.contains_key(&bed_key) {
            if self.bed.as_ref().is_some_and(|b| b.0 == biome) { return; }
            if let Some((_, h)) = self.bed.take() { self.txs[AMBIENCE].stop(&h); }
            self.biome = biome;
            if let Some(h) = self.start(w.time, &bed_key, None, centre, None, &[], 1) { self.bed = Some((biome, h)); }
            return;
        }
        if let Some((_, h)) = self.bed.take() { self.txs[AMBIENCE].stop(&h); }
        if self.synth && (biome != self.biome || self.amb_t < 0.0 || w.time >= self.amb_t) {
            self.biome = biome;
            self.amb_t = w.time + 6.0;
            let p = ambience(biome);
            self.start(w.time, "ambience", None, centre, None, &p, 1);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn start(&mut self, t: f64, key: &str, at: Option<Vec3>, centre: Vec3, el: Option<El>, extra: &[(&str, f32)], n: u32) -> Option<Handle> {
        // `bolt.fire` is a `bolt` in mix.json.
        let base = key.split('.').next().unwrap_or(key);
        let Some(cfg) = self.mix.sounds.get(base).cloned() else {
            if self.warned.insert(key.into()) { eprintln!("sound: {base} is not in mix.json"); }
            return None;
        };
        if self.last.get(key).is_some_and(|&l| t - l < cfg.cooldown as f64) {
            if let Some((_, dropped)) = &mut self.log { *dropped.entry(key.into()).or_insert(0) += n; }
            return None;
        }
        // A recording for the element, else for the sound, else the synth patch.
        let by_el = el_name(el).map(|e| format!("{key}.{e}"));
        let sample_key = by_el.filter(|k| self.samples.contains_key(k)).or_else(|| self.samples.contains_key(key).then(|| key.to_string()));
        let (patch, gain) = if let Some(sk) = sample_key {
            let r = self.rand();
            let vs = &self.samples[&sk];
            let mut k = (r * vs.len() as f32) as usize % vs.len();
            if vs.len() > 1 && self.last_variant.get(&sk) == Some(&k) { k = (k + 1) % vs.len(); }
            self.last_variant.insert(sk.clone(), k);
            (vs[k].0.clone(), vs[k].1)
        } else if let Some(p) = self.patches.get(base).filter(|_| self.synth).cloned() {
            (p, 0.0)
        } else if !self.synth {
            return None;
        } else {
            if self.warned.insert(key.into()) { eprintln!("sound: no patch or recording for {key}"); }
            return None;
        };
        self.last.insert(key.into(), t);
        let bus = BUSES.iter().position(|b| *b == cfg.bus).unwrap_or(3);
        // Placed: panned across the shared screen, quieter far away.
        let (place, dist_db) = match at {
            Some(p) if BUSES[bus] != "ui" && bus != AMBIENCE => {
                let d = Vec3::new(p.x - centre.x, 0.0, p.z - centre.z).length();
                if d > 50.0 { return None; }
                (Place::Pan(((p.x - centre.x) / 14.0).clamp(-0.8, 0.8)), (-0.6 * (d - 12.0).max(0.0)).max(-24.0))
            }
            _ => (Place::Head, 0.0),
        };
        let many = 3.0 * (n as f32).log2().min(2.0);
        let power = extra.iter().find(|x| x.0 == "power").map_or(1.0, |x| x.1).max(1.0);
        let db = cfg.db + gain + dist_db + many + (2.5 * (power - 1.0)).min(5.0);
        let tb = timbre(el);
        let mut params: Vec<(&str, f32)> = vec![("tone", tb[0]), ("bright", tb[1]), ("grit", tb[2]), ("wet", tb[3]), ("airy", tb[4])];
        params.extend_from_slice(extra);
        let pitch = cfg.pitch * (1.0 + cfg.jitter * (self.rand() * 2.0 - 1.0)) / (1.0 + 0.14 * (power - 1.0));
        let seed = (self.rand() * 1e6) as u32 + 1;
        // The level's bed and details all round the room: an unplaced voice
        // with no spread plays from straight ahead, the centre speaker
        // alone on 5.1/7.1 (Joep: no ambience in the surrounds).
        let spread = if bus == AMBIENCE { 1.0 } else { 0.0 };
        let play = Play { place, reverb: cfg.reverb, spread, ..Default::default() }.db(db).pitch(pitch).seed(seed);
        let h = self.txs[bus].play(&patch, &params, play);
        if let Some((starts, _)) = &mut self.log { starts.push(Start { t, key: key.into(), bus, db }); }
        Some(h)
    }
}

#[cfg(target_arch = "wasm32")]
struct Hushable(Box<dyn audio::Source>);

#[cfg(target_arch = "wasm32")]
impl audio::Source for Hushable {
    fn render(&mut self, out: &mut [f32], channels: usize) {
        // Quit clears the global pause before the next frame drops the game.
        if app::sound::hushed() || !app::web::in_game() { out.fill(0.0); } else { self.0.render(out, channels); }
    }
}
