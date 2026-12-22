//! The room's sound effects: short procedural patches (`sounds/room.luau`)
//! played for the sim's events and a few UI moments, panned by where they
//! happen. The room is silent whenever it is not being drawn (a game is on
//! screen, the page is hidden), so it never plays over a game.
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use audio::synth::{self, CompiledPatch, Layout, Mixer, Place, Play, SoundSender};
use game_room_sim::world::{Ev, Event, Kind};

const PATCHES: &str = include_str!("../sounds/room.luau");

/// Half the room's width: x / this is the pan.
const HALF_WIDTH: f32 = 12.0;

/// Bumped by every drawn room frame; the speaker goes quiet once it stops.
static DRAWN: AtomicU64 = AtomicU64::new(0);

/// The room was drawn (call once a frame).
pub fn drawn() { DRAWN.fetch_add(1, Ordering::Relaxed); }

/// Compile the room's patches (also checked by a test).
pub fn patches() -> Result<HashMap<String, Arc<CompiledPatch>>, String> {
    let mut out = HashMap::new();
    for p in synth::lua::load("room.luau", PATCHES)? {
        let c = p.compile()?;
        out.insert(c.name.clone(), Arc::new(c));
    }
    Ok(out)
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
    patches: HashMap<String, Arc<CompiledPatch>>,
    /// Per sound: when it may play again (room clock), so a minigun or a
    /// crowd of jumps stays a texture, not a wall.
    next: HashMap<&'static str, f32>,
    seed: u32,
    _speaker: Option<app::sound::Speaker>,
}

impl RoomSound {
    /// The device's speakers. Off with `GAME_ROOM_SOUND=off`.
    pub fn open() -> Result<RoomSound, String> {
        #[cfg(not(target_arch = "wasm32"))]
        if std::env::var("GAME_ROOM_SOUND").is_ok_and(|v| v == "off" || v == "0") { return Err("off".into()); }
        let patches = patches()?;
        let mut tx = None;
        let speaker = app::sound::open(|rate, channels| {
            let (t, mix) = synth::mixer(Layout::for_channels(channels), 32, rate);
            tx = Some(t);
            Box::new(RoomOut { mix, seen: u64::MAX, idle: 0, rate: rate as usize })
        })?;
        Ok(RoomSound { tx: tx.ok_or("no sound device")?, patches, next: HashMap::new(), seed: 1, _speaker: Some(speaker) })
    }

    /// Play `name` at room x, `db` louder, unless it played within `gap` s.
    pub fn play(&mut self, name: &'static str, x: f32, db: f32, gap: f32, time: f32, params: &[(&str, f32)]) {
        if self.next.get(name).is_some_and(|&t| time < t) { return; }
        let Some(p) = self.patches.get(name) else { return };
        self.next.insert(name, time + gap);
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let pitch = 1.0 + ((self.seed >> 16) as f32 / 65_535.0 - 0.5) * 0.08;
        let play = Play { place: Place::Pan((x / HALF_WIDTH).clamp(-1.0, 1.0) * 0.7), ..Play::default() }.db(db).pitch(pitch).seed(self.seed);
        self.tx.play(p, params, play);
    }

    /// Not placed (the screen's own sounds).
    pub fn ui(&mut self, name: &'static str, db: f32, time: f32) { self.play(name, 0.0, db, 0.05, time, &[]); }

    /// A sim event's sound.
    pub fn event(&mut self, e: &Event, time: f32) {
        let x = e.x as f32;
        match e.ev {
            Ev::Spawn => self.play("spawn", x, -4.0, 0.1, time, &[]),
            Ev::Jump => self.play("jump", x, -8.0, 0.04, time, &[]),
            Ev::WallJump => self.play("walljump", x, -6.0, 0.04, time, &[]),
            Ev::Land => {
                let speed = e.value as f32;
                if speed > 6.0 {
                    let hard = ((speed - 6.0) / 18.0).clamp(0.0, 1.0);
                    self.play("land", x, -9.0 + hard * 4.0, 0.05, time, &[("hard", hard)]);
                }
            }
            Ev::Grab => self.play("grab", x, -6.0, 0.05, time, &[]),
            Ev::Throw => self.play("throw", x, -5.0, 0.05, time, &[]),
            Ev::Drop => self.play("drop", x, -8.0, 0.05, time, &[]),
            Ev::Punch | Ev::Kick => self.play("punch", x, -5.0, 0.04, time, &[]),
            Ev::Hit => self.play("hit", x, -3.0, 0.04, time, &[]),
            Ev::Fire => match e.kind {
                Some(Kind::Popcorn) => self.play("popcorn", x, -6.0, 0.03, time, &[]),
                Some(Kind::Minigun) => self.play("minigun", x, -9.0, 0.05, time, &[]),
                Some(Kind::Bazooka) => self.play("bazooka", x, -2.0, 0.1, time, &[]),
                _ => self.play("blaster", x, -5.0, 0.05, time, &[]),
            },
            Ev::Laser => self.play("laser", x, -3.0, 0.1, time, &[]),
            Ev::Slash => self.play("slash", x, -4.0, 0.06, time, &[]),
            Ev::Bounce => self.play("bounce", x, -8.0, 0.06, time, &[]),
            Ev::Explode => self.play("boom", x, 0.0, 0.08, time, &[]),
            Ev::Ejected => self.play("ejected", x, -6.0, 0.2, time, &[]),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn room_patches_compile() {
        let p = super::patches().unwrap();
        for name in ["jump", "walljump", "land", "grab", "throw", "drop", "punch", "hit", "blaster", "popcorn", "minigun", "bazooka", "laser", "slash", "bounce", "boom", "ejected", "spawn", "confirm", "toast"] {
            assert!(p.contains_key(name), "{name}");
        }
    }

    /// Every sound is audible, finite and below clipping.
    #[test]
    fn room_sounds_have_sane_levels() {
        use audio::synth::{mixer, Layout, Play};
        for (name, patch) in super::patches().unwrap() {
            let (tx, mut m) = mixer(Layout::stereo(), 4, 48_000.0);
            tx.play(&patch, &[], Play::default());
            let mut out = vec![0.0f32; 48_000 * 2 * 2];
            for chunk in out.chunks_mut(512) { m.render(chunk, 2); }
            let peak = out.iter().fold(0.0f32, |a, v| a.max(v.abs()));
            println!("{name}: peak {peak:.3}");
            assert!(peak.is_finite() && peak > 0.02 && peak < 1.0, "{name}: peak {peak}");
        }
    }

    /// `ROOM_SFX_WAV=out.wav cargo test -p game-room room_sfx_reel -- --ignored`:
    /// every sound in a row, at the room's levels, to listen to.
    #[test]
    #[ignore]
    fn room_sfx_reel() {
        use game_room_sim::world::{Ev, Event, Kind};
        let path = std::env::var("ROOM_SFX_WAV").unwrap_or_else(|_| "room-sfx.wav".into());
        let (tx, mut m) = audio::synth::mixer(audio::synth::Layout::stereo(), 32, 48_000.0);
        let mut s = super::RoomSound { tx, patches: super::patches().unwrap(), next: Default::default(), seed: 1, _speaker: None };
        let ev = |ev, x: f64, kind, value| Event { ev, x, y: 0.0, player: None, kind, value };
        let script: Vec<(f32, Event)> = vec![
            (0.2, ev(Ev::Spawn, -6.0, None, 0.0)), (1.2, ev(Ev::Jump, -6.0, None, 0.0)), (1.7, ev(Ev::Land, -5.0, None, 12.0)),
            (2.2, ev(Ev::WallJump, -10.0, None, 0.0)), (2.8, ev(Ev::Land, -9.0, None, 24.0)), (3.4, ev(Ev::Grab, 0.0, None, 0.0)),
            (3.9, ev(Ev::Throw, 0.0, None, 0.0)), (4.4, ev(Ev::Bounce, 4.0, None, 0.0)), (4.9, ev(Ev::Punch, 2.0, None, 0.0)),
            (5.1, ev(Ev::Hit, 3.0, None, 0.0)), (5.8, ev(Ev::Fire, -3.0, Some(Kind::Blaster), 0.0)), (6.1, ev(Ev::Fire, -3.0, Some(Kind::Blaster), 0.0)),
            (6.8, ev(Ev::Fire, 5.0, Some(Kind::Popcorn), 0.0)), (6.95, ev(Ev::Fire, 5.0, Some(Kind::Popcorn), 0.0)), (7.1, ev(Ev::Fire, 5.0, Some(Kind::Popcorn), 0.0)),
            (8.0, ev(Ev::Laser, 0.0, None, 8.0)), (8.9, ev(Ev::Slash, -2.0, None, 1.0)), (9.6, ev(Ev::Fire, 6.0, Some(Kind::Bazooka), 0.0)),
            (10.3, ev(Ev::Explode, 8.0, None, 0.0)), (12.0, ev(Ev::Ejected, 10.0, None, 0.0)),
        ];
        let mut script = script.into_iter().peekable();
        let mut out = Vec::new();
        let mut block = vec![0.0f32; 480 * 2];
        let mut t = 0.0f32;
        while t < 13.5 {
            while script.peek().is_some_and(|(at, _)| *at <= t) { let (_, e) = script.next().unwrap(); s.event(&e, t); }
            if (13.0..13.01).contains(&t) { s.play("confirm", 0.0, -4.0, 0.1, t, &[]); }
            for (i, at) in [(0, 6.4f32), (1, 6.45), (2, 6.5), (3, 6.55), (4, 6.6)] { let _ = i; if (at..at + 0.01).contains(&t) { s.event(&ev(Ev::Fire, -1.0, Some(Kind::Minigun), 0.0), t); } }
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
