//! The room's sound effects: a few short recordings (`sounds/`, chosen with
//! `tools/pick_sounds.py`) for the sim's events and for using a station,
//! panned by where they happen. Levels are in `sounds/mix.json`. Few on
//! purpose (Joep, 22 December 2026: the synthesised set that covered every
//! action was awful): what has no really good recording stays silent.
//!
//! The room is silent whenever it is not being drawn (a game is on screen,
//! the page is hidden), so it never plays over a game.
//!
//! Tuning on the couch: start the room with `GAME_ROOM_SOUNDS=<this
//! folder's sounds/>` and it plays the files there, and again whenever
//! `mix.json` or `sounds.json` is saved.
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use audio::synth::{self, CompiledPatch, Layout, Mixer, Node, Patch, Place, Play, SoundSender, Unit};
use game_room_sim::world::{Ev, Event, Kind};
use serde::Deserialize;

const MANIFEST: &str = include_str!("../sounds/sounds.json");
const MIX: &str = include_str!("../sounds/mix.json");
/// Every file in `sounds.json` (a test checks that none is missing).
const FILES: &[(&str, &[u8])] = &[
    ("blaster-1.ogg", include_bytes!("../sounds/blaster-1.ogg")),
    ("blaster-2.ogg", include_bytes!("../sounds/blaster-2.ogg")),
    ("boom-1.ogg", include_bytes!("../sounds/boom-1.ogg")),
    ("bounce-1.ogg", include_bytes!("../sounds/bounce-1.ogg")),
    ("bounce-2.ogg", include_bytes!("../sounds/bounce-2.ogg")),
    ("bounce-3.ogg", include_bytes!("../sounds/bounce-3.ogg")),
    ("confirm-1.ogg", include_bytes!("../sounds/confirm-1.ogg")),
    ("hit-1.ogg", include_bytes!("../sounds/hit-1.ogg")),
    ("hit-2.ogg", include_bytes!("../sounds/hit-2.ogg")),
    ("hit-3.ogg", include_bytes!("../sounds/hit-3.ogg")),
    ("land-1.ogg", include_bytes!("../sounds/land-1.ogg")),
    ("land-2.ogg", include_bytes!("../sounds/land-2.ogg")),
    ("popcorn-1.ogg", include_bytes!("../sounds/popcorn-1.ogg")),
    ("popcorn-2.ogg", include_bytes!("../sounds/popcorn-2.ogg")),
    ("popcorn-3.ogg", include_bytes!("../sounds/popcorn-3.ogg")),
    ("slash-1.ogg", include_bytes!("../sounds/slash-1.ogg")),
];

/// Half the room's width: x / this is the pan.
const HALF_WIDTH: f32 = 12.0;

/// Bumped by every drawn room frame; the speaker goes quiet once it stops.
static DRAWN: AtomicU64 = AtomicU64::new(0);

#[derive(Deserialize, Clone)]
struct Variant {
    file: String,
    /// Brings the file's loudest moment to -20 LUFS; mix.json sets the level from there.
    #[serde(default)]
    gain_db: f32,
}

#[derive(Deserialize, Clone, Copy, Default)]
#[serde(default)]
struct Level {
    db: f32,
    /// Random pitch spread (0.05: 5 % up or down).
    jitter: f32,
    /// Seconds before the same sound may start again.
    gap: f32,
}

type Manifest = BTreeMap<String, Vec<Variant>>;
type MixCfg = BTreeMap<String, Level>;

fn parse<T: serde::de::DeserializeOwned>(name: &str, text: &str) -> Result<T, String> { serde_json::from_str(text).map_err(|e| format!("{name}: {e}")) }

/// The sounds, from the binary or from a folder being tuned.
enum Bank { Built, Folder(std::path::PathBuf) }

impl Bank {
    fn text(&self, name: &str) -> Result<String, String> {
        match self {
            Bank::Built => Ok(if name == "mix.json" { MIX } else { MANIFEST }.into()),
            Bank::Folder(d) => std::fs::read_to_string(d.join(name)).map_err(|e| format!("{name}: {e}")),
        }
    }
    fn clip(&self, file: &str) -> Result<Arc<CompiledPatch>, String> {
        let read;
        let bytes = match self {
            Bank::Built => FILES.iter().find(|f| f.0 == file).ok_or_else(|| format!("{file}: not built in"))?.1,
            Bank::Folder(d) => { read = std::fs::read(d.join(file)).map_err(|e| format!("{file}: {e}"))?; &read[..] }
        };
        let clip = audio::sfx::decode_any(bytes).map_err(|e| format!("{file}: {e}"))?;
        let unit = Unit::Clip { name: file.into(), samples: clip.0, looping: false };
        let patch = Patch { name: file.into(), nodes: vec![Node { unit, inputs: vec![] }], out: 0, looping: false, ..Default::default() };
        Ok(Arc::new(patch.compile()?))
    }
    /// When a folder's levels or list last changed.
    fn stamp(&self) -> Option<std::time::SystemTime> {
        let Bank::Folder(d) = self else { return None };
        ["mix.json", "sounds.json"].iter().filter_map(|f| std::fs::metadata(d.join(f)).ok()?.modified().ok()).max()
    }
}

/// The mixer, silent while the room is not drawn.
struct RoomOut { mix: Mixer, seen: u64, idle: usize, rate: usize }

impl audio::Source for RoomOut {
    fn render(&mut self, out: &mut [f32], channels: usize) {
        self.mix.render(out, channels);
        let now = DRAWN.load(Ordering::Relaxed);
        if now != self.seen { self.seen = now; self.idle = 0; } else { self.idle += out.len() / channels.max(1); }
        if self.idle > self.rate / 4 { out.fill(0.0); }
    }
}

pub struct RoomSound {
    tx: SoundSender,
    bank: Bank,
    stamp: Option<std::time::SystemTime>,
    checked: f32,
    mix: MixCfg,
    /// Still to decode: one a frame, so opening the room never stalls it.
    pending: Vec<(String, Variant)>,
    clips: HashMap<String, Vec<(Arc<CompiledPatch>, f32)>>,
    /// Per sound: when it may play again (room clock) and its last variant.
    next: HashMap<&'static str, (f32, usize)>,
    seed: u32,
    _speaker: Option<app::sound::Speaker>,
}

impl RoomSound {
    /// The device's speakers. Off with `GAME_ROOM_SOUND=off`.
    pub fn open() -> Result<RoomSound, String> {
        let mut bank = Bank::Built;
        if !cfg!(target_arch = "wasm32") {
            if std::env::var("GAME_ROOM_SOUND").is_ok_and(|v| v == "off" || v == "0") { return Err("off".into()); }
            if let Some(d) = std::env::var_os("GAME_ROOM_SOUNDS") { bank = Bank::Folder(d.into()); }
        }
        let mut tx = None;
        let speaker = app::sound::open(|rate, channels| {
            let (t, mix) = synth::mixer(Layout::for_channels(channels), 32, rate);
            tx = Some(t);
            Box::new(RoomOut { mix, seen: u64::MAX, idle: 0, rate: rate as usize })
        })?;
        Self::with(tx.ok_or("no sound device")?, bank, Some(speaker))
    }

    fn with(tx: SoundSender, bank: Bank, speaker: Option<app::sound::Speaker>) -> Result<RoomSound, String> {
        let mut s = RoomSound { tx, bank, stamp: None, checked: 0.0, mix: MixCfg::new(), pending: vec![], clips: HashMap::new(), next: HashMap::new(), seed: 1, _speaker: speaker };
        s.load()?;
        Ok(s)
    }

    fn load(&mut self) -> Result<(), String> {
        self.stamp = self.bank.stamp();
        self.mix = parse("mix.json", &self.bank.text("mix.json")?)?;
        let list: Manifest = parse("sounds.json", &self.bank.text("sounds.json")?)?;
        self.pending = list.into_iter().flat_map(|(k, vs)| vs.into_iter().map(move |v| (k.clone(), v))).collect();
        self.clips.clear();
        Ok(())
    }

    /// Once a drawn frame: keeps the speaker on, decodes, follows a folder.
    pub fn frame(&mut self, time: f32) {
        DRAWN.fetch_add(1, Ordering::Relaxed);
        if let Some((key, v)) = self.pending.pop() {
            match self.bank.clip(&v.file) {
                Ok(clip) => self.clips.entry(key).or_default().push((clip, v.gain_db)),
                Err(e) => eprintln!("room sound: {e}"),
            }
        }
        if matches!(self.bank, Bank::Folder(_)) && time - self.checked > 0.5 {
            self.checked = time;
            if self.bank.stamp() != self.stamp {
                match self.load() { Ok(()) => eprintln!("room sound: reloaded"), Err(e) => eprintln!("room sound: {e}") }
            }
        }
    }

    /// Play `name` at room x, `db` louder than its level in the mix.
    pub fn play(&mut self, name: &'static str, x: f32, db: f32, time: f32) {
        let last = self.next.get(name).copied();
        if last.is_some_and(|(t, _)| time < t) { return; }
        let Some(clips) = self.clips.get(name) else { return };
        let level = self.mix.get(name).copied().unwrap_or_default();
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let (a, b) = ((self.seed >> 16) as f32 / 65_535.0, (self.seed >> 8) as usize & 0xff);
        // Another take than last time.
        let k = match last { Some((_, k)) if clips.len() > 1 => (k + 1 + b % (clips.len() - 1)) % clips.len(), _ => b % clips.len() };
        self.next.insert(name, (time + level.gap, k));
        let (clip, gain) = &clips[k];
        let place = Place::Pan((x / HALF_WIDTH).clamp(-1.0, 1.0) * 0.5);
        self.tx.play(clip, &[], Play { place, ..Play::default() }.db(gain + level.db + db).pitch(1.0 + (a * 2.0 - 1.0) * level.jitter).seed(self.seed));
    }

    /// A sim event's sound, if it has one.
    pub fn event(&mut self, e: &Event, time: f32) {
        let x = e.x as f32;
        match e.ev {
            Ev::Explode => self.play("boom", x, 0.0, time),
            Ev::Hit => self.play("hit", x, 0.0, time),
            Ev::Bounce => self.play("bounce", x, 0.0, time),
            Ev::Slash => self.play("slash", x, 0.0, time),
            // Hops stay silent; a real fall lands, harder when higher.
            Ev::Land if e.value > 10.0 => self.play("land", x, ((e.value as f32 - 10.0) * 0.4).min(5.0), time),
            Ev::Fire => match e.kind {
                Some(Kind::Blaster) => self.play("blaster", x, 0.0, time),
                Some(Kind::Popcorn) => self.play("popcorn", x, 0.0, time),
                _ => {}
            },
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offline() -> (RoomSound, Mixer) {
        let (tx, m) = synth::mixer(Layout::stereo(), 32, 48_000.0);
        let mut s = RoomSound::with(tx, Bank::Built, None).unwrap();
        while !s.pending.is_empty() { s.frame(0.0); }
        (s, m)
    }

    /// Every listed recording is built in, decodes, has a level, and is
    /// heard without clipping.
    #[test]
    fn room_sounds_are_complete_and_sane() {
        let list: Manifest = parse("sounds.json", MANIFEST).unwrap();
        let mix: MixCfg = parse("mix.json", MIX).unwrap();
        assert_eq!(list.keys().collect::<Vec<_>>(), mix.keys().collect::<Vec<_>>());
        assert_eq!(list.values().map(Vec::len).sum::<usize>(), FILES.len());
        for name in ["boom", "hit", "bounce", "slash", "land", "blaster", "popcorn", "confirm"] {
            let (mut s, mut m) = offline();
            assert_eq!(s.clips[name].len(), list[name].len(), "{name}");
            s.play(name, 0.0, 0.0, 1.0);
            let mut out = vec![0.0f32; 96_000];
            for c in out.chunks_mut(512) { m.render(c, 2); }
            let peak = out.iter().fold(0.0f32, |a, v| a.max(v.abs()));
            println!("{name}: peak {peak:.3}");
            assert!(peak > 0.02 && peak < 1.0, "{name}: peak {peak}");
        }
    }

    /// `ROOM_SFX_WAV=out.wav cargo test -p game-room room_sfx_reel -- --ignored`:
    /// every sound in a row, at the room's levels, to listen to.
    #[test]
    #[ignore]
    fn room_sfx_reel() {
        let path = std::env::var("ROOM_SFX_WAV").unwrap_or_else(|_| "room-sfx.wav".into());
        let (mut s, mut m) = offline();
        let ev = |ev, x: f64, kind, value| Event { ev, x, y: 0.0, player: None, kind, value };
        let script: Vec<(f32, Event)> = vec![
            (2.0, ev(Ev::Land, -5.0, None, 12.0)), (2.6, ev(Ev::Land, -4.0, None, 22.0)),
            (3.8, ev(Ev::Bounce, 3.0, None, 0.0)), (4.2, ev(Ev::Bounce, 4.0, None, 0.0)), (4.5, ev(Ev::Bounce, 5.0, None, 0.0)),
            (5.2, ev(Ev::Hit, 2.0, None, 0.0)), (5.6, ev(Ev::Hit, 2.0, None, 0.0)), (6.0, ev(Ev::Hit, 2.0, None, 0.0)),
            (6.8, ev(Ev::Fire, -3.0, Some(Kind::Blaster), 0.0)), (7.05, ev(Ev::Fire, -3.0, Some(Kind::Blaster), 0.0)), (7.3, ev(Ev::Fire, -3.0, Some(Kind::Blaster), 0.0)),
            (8.0, ev(Ev::Fire, 5.0, Some(Kind::Popcorn), 0.0)), (8.12, ev(Ev::Fire, 5.0, Some(Kind::Popcorn), 0.0)), (8.24, ev(Ev::Fire, 5.0, Some(Kind::Popcorn), 0.0)), (8.36, ev(Ev::Fire, 5.0, Some(Kind::Popcorn), 0.0)),
            (9.2, ev(Ev::Slash, -2.0, None, 1.0)), (9.7, ev(Ev::Slash, -2.0, None, 1.0)),
            (11.2, ev(Ev::Explode, 7.0, None, 0.0)),
        ];
        let mut script = script.into_iter().peekable();
        let mut out = Vec::new();
        let mut block = vec![0.0f32; 480 * 2];
        let mut t = 0.0f32;
        while t < 14.0 {
            while script.peek().is_some_and(|(at, _)| *at <= t) { let (_, e) = script.next().unwrap(); s.event(&e, t); }
            if (13.0..13.01).contains(&t) { s.play("confirm", 0.0, 0.0, t); }
            m.render(&mut block, 2);
            out.extend_from_slice(&block);
            t += 0.01;
        }
        let mut wav = Vec::new();
        let data = out.len() as u32 * 2;
        wav.extend_from_slice(b"RIFF"); wav.extend_from_slice(&(36 + data).to_le_bytes()); wav.extend_from_slice(b"WAVEfmt ");
        for v in [16u32] { wav.extend_from_slice(&v.to_le_bytes()); }
        for v in [1u16, 2] { wav.extend_from_slice(&v.to_le_bytes()); }
        for v in [48_000u32, 48_000 * 4] { wav.extend_from_slice(&v.to_le_bytes()); }
        for v in [4u16, 16] { wav.extend_from_slice(&v.to_le_bytes()); }
        wav.extend_from_slice(b"data"); wav.extend_from_slice(&data.to_le_bytes());
        for v in out { wav.extend_from_slice(&((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()); }
        std::fs::write(&path, wav).unwrap();
    }
}
