//! The room on the music's beat (Joep, 23 December): everyone dances, the
//! lamps move and pulse, and the disco ball throws its spots of light. The
//! engine hears the beat of what this computer plays (engine/docs/beat.md),
//! so only on Windows. Without a beat the room is exactly as it was.
use beat::{Beat, Listener};
use glam::Vec3;
use std::f32::consts::{PI, TAU};

/// The beat for one frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Groove {
    /// Beats so far, whole on a beat.
    pub beats: f64,
    /// Seconds from one beat to the next.
    pub period: f64,
    /// How much of it there is: eased in once a beat is heard, 0 without.
    pub amount: f32,
}

fn smooth(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

/// Beats a dancer keeps one move for.
const PHRASE: f64 = 8.0;
/// The colours the moving heads take turns in, one step a bar.
const HEADS: [&str; 4] = ["38d6ff", "ff4f8b", "3ddc97", "ffb454"];

impl Groove {
    /// How far into the beat, 0 to 1.
    pub fn part(&self) -> f32 { self.beats.rem_euclid(1.0) as f32 }
    /// Which beat this is.
    pub fn count(&self) -> i64 { self.beats.floor() as i64 }
    /// 1 on the beat and fading until the next, scaled by the amount. It
    /// swells in over a few frames: lamps must not strobe.
    pub fn pulse(&self) -> f32 {
        let t = self.part();
        let fade = 1.0 - smooth(t / 0.85);
        let swell = smooth((t - 0.9) / 0.1);
        fade.max(swell) * self.amount
    }

    /// Radians for `delta` seconds of a sweep that goes `per_beat` a beat,
    /// most of it right on the beat; `free` a second without music.
    pub fn sweep(&self, delta: f32, free: f32, per_beat: f32) -> f32 {
        if self.amount <= 0.0 || self.period <= 0.0 { return free * delta; }
        let ease = |t: f32| 0.3 * t + 0.7 * smooth(t / 0.45);
        // The way since the last frame, over the beat's edge if need be.
        let (now, step) = (self.part(), (delta as f64 / self.period).min(1.0) as f32);
        let was = now - step;
        let way = ease(now) - if was < 0.0 { ease(was + 1.0) - 1.0 } else { ease(was) };
        free * delta * (1.0 - self.amount) + per_beat * way * self.amount
    }

    /// A moving head's colour now.
    pub fn head_color(&self, head: usize) -> crate::godot::Color {
        let bar = self.count().div_euclid(4) as usize + head;
        crate::godot::Color::hex(HEADS[bar % HEADS.len()])
    }

    /// How dancer `seed` moves now. `free`: hands and feet have nothing else
    /// to do (else it only bends its knees); `room` eases with standing still.
    pub fn step(&self, seed: usize, free: bool, room: f32) -> Step {
        let amount = self.amount * room;
        if amount <= 0.001 { return Step::default(); }
        let t = self.part();
        let mut s = Step { squash: 1.0 - 0.11 * self.pulse() * room, ..Default::default() };
        if !free { return s; }
        let phrase = self.beats.div_euclid(PHRASE) as i64;
        // Every fourth phrase the whole room does the same move.
        let who = if phrase % 4 == 3 { 0 } else { seed as i64 * 7 + 1 };
        let pick = (phrase * 3 + who).rem_euclid(5);
        // In and out of a move over half a beat, so none starts with a jump.
        let at = self.beats.rem_euclid(PHRASE) as f32;
        let k = amount * smooth(at / 0.5) * smooth((PHRASE as f32 - at) / 0.5);
        // The weight on one leg, then the other: at an end on every beat.
        let side = (self.beats.rem_euclid(2.0) as f32 * PI + PI * 0.5).sin();
        let on = amount > 0.5;
        s.frame = on.then_some(if t < 0.5 { "idle0" } else { "idle1" });
        match pick {
            // Rocking from hip to hip.
            0 => { s.tilt = -side * 0.12 * k; s.x = side * 0.07 * k; }
            // Two steps to the side and back.
            1 => { s.tilt = side * 0.05 * k; s.x = side * 0.2 * k; s.flip = on && side < 0.0; }
            // Hands in the air.
            2 => { s.tilt = -side * 0.06 * k; if on && t < 0.55 { s.frame = Some("cheer"); } }
            // Hopping: on the ground on the beat.
            3 => { s.y = (PI * t).sin() * 0.26 * k; if on && (0.2..0.8).contains(&t) { s.frame = Some("jump"); } }
            // Turning round, a quarter at a time as sprites do.
            _ => { s.x = side * 0.05 * k; s.flip = on && self.count() % 2 == 1; if on && self.count() % 4 == 3 { s.frame = Some("cheer"); } }
        }
        s
    }
}

/// What the dance does to one sprite.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step { pub squash: f32, pub tilt: f32, pub x: f32, pub y: f32, pub flip: bool, pub frame: Option<&'static str> }

impl Default for Step {
    fn default() -> Self { Step { squash: 1.0, tilt: 0.0, x: 0.0, y: 0.0, flip: false, frame: None } }
}

/// Hears the beat and keeps the room's [`Groove`].
#[derive(Default)]
pub struct Music {
    ears: Option<Listener>,
    /// Shots and tests: a metronome in the room's own time, and its clock.
    steady: Option<(f64, f64)>,
    pub groove: Groove,
    /// The tempo last told to the log.
    told: Option<i64>,
}

impl Music {
    /// A metronome instead of listening (`live-shot --beat 120`).
    pub fn metronome(&mut self, bpm: f64) { self.steady = Some((bpm, 0.0)); }

    /// Listen while the room is on screen; behind a game it costs nothing.
    pub fn listen(&mut self, on: bool) {
        // Other systems cannot hear what plays (WARP_BEAT still works there,
        // but a browser has no threads or clock for it).
        let can = cfg!(windows) || (cfg!(not(target_arch = "wasm32")) && std::env::var_os("WARP_BEAT").is_some());
        if !on { self.ears = None; } else if self.ears.is_none() && can && self.steady.is_none() { self.ears = Some(Listener::start()); }
    }

    /// One frame on.
    pub fn frame(&mut self, dt: f32) {
        let dt = dt as f64;
        let mut heard = self.ears.as_ref().and_then(|e| e.beat().map(|b| (b, e.now())));
        if let Some((bpm, t)) = &mut self.steady {
            *t += dt;
            heard = Some((Beat { bpm: *bpm, at: 0.0 }, *t));
        }
        if let Some(e) = self.ears.as_ref().and_then(|e| e.take_error()) { eprintln!("game-room: no beat: {e}"); }
        self.tell(heard.map(|(b, _)| b.bpm.round() as i64));
        let g = &mut self.groove;
        // It keeps counting while it fades out after the music stopped.
        let run = if g.period > 0.0 { dt / g.period } else { 0.0 };
        g.beats += run;
        if let Some((b, now)) = heard {
            let off = b.beats(now) - g.beats;
            // Eased onto the heard beat, at most half as fast or slow again:
            // never back in time. Nobody sees a jump before it shows.
            let off = off - off.round();
            g.beats += if g.amount <= 0.0 { off } else { (off * (1.0 - (-4.0 * dt).exp())).clamp(-0.5 * run, 0.5 * run) };
            g.period = b.period();
        }
        let want = if heard.is_some() { 1.0 } else { 0.0 };
        g.amount += (want - g.amount) * (1.0 - (-2.5 * dt as f32).exp());
        if want == 0.0 && g.amount < 0.004 { g.amount = 0.0; }
    }

    /// One line per tempo, so a playtest's log tells what was heard.
    fn tell(&mut self, bpm: Option<i64>) {
        if bpm == self.told || bpm.zip(self.told).is_some_and(|(a, b)| (a - b).abs() <= 2) { return; }
        match bpm {
            Some(b) => eprintln!("game-room: moving to {b} BPM"),
            None => eprintln!("game-room: no beat to move to ({})", self.ears.as_ref().map_or("not listening", |e| e.lost())),
        }
        self.told = bpm;
    }
}

/// One spot of light from the mirror ball: where, which way the surface
/// faces, how long it is drawn out along `along`, and how bright.
#[derive(Clone, Copy, Debug)]
pub struct Spot { pub at: Vec3, pub normal: Vec3, pub along: Vec3, pub size: f32, pub stretch: f32, pub color: usize }

/// Mirrors around the ball per row, and how far each row looks down.
const ROWS: [(usize, f32); 8] = [(22, 5.0), (22, 13.0), (21, 21.0), (20, 30.0), (18, 40.0), (16, 50.0), (12, 61.0), (8, 73.0)];
/// One for every mirror, so none ever drops out.
pub const SPOTS: usize = 139;
/// Colours of spots.
pub const SPOT_COLORS: [&str; 4] = ["fff6e0", "9fe8ff", "ff9ec4", "c3b0ff"];

/// Where the ball at `from`, turned by `yaw`, throws its spots: on the back
/// wall, the floor and the side walls. A few planes and no lights, so a 4K
/// room pays only for the spots' own pixels.
pub fn spots(from: Vec3, yaw: f32) -> Vec<Spot> {
    use game_room_sim::layout as l;
    // Just off each surface; the floor's above the rug.
    let planes = [(Vec3::Z, l::BACK as f32 + 0.03), (Vec3::Y, 0.03), (Vec3::X, l::LEFT as f32 + 0.03), (Vec3::NEG_X, -(l::RIGHT as f32) + 0.03)];
    let mut out = vec![];
    for (row, (n, down)) in ROWS.into_iter().enumerate() {
        for i in 0..n {
            let a = yaw + (i as f32 + row as f32 * 0.37) / n as f32 * TAU;
            let (s, c) = down.to_radians().sin_cos();
            let dir = Vec3::new(a.sin() * c, -s, a.cos() * c);
            // The nearest surface ahead.
            let hit = planes.iter().filter_map(|&(normal, d)| {
                let toward = -dir.dot(normal);
                (toward > 1e-3).then(|| ((from.dot(normal) - d) / toward, normal, toward))
            }).min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((far, normal, toward)) = hit else { continue };
            let at = from + dir * far;
            // Behind the camera's view of the floor, or too faint to see.
            if at.z > 9.0 || far > 18.0 { continue; }
            let along = (dir + normal * toward).normalize_or(if normal.x == 0.0 { Vec3::X } else { Vec3::Y });
            out.push(Spot { at, normal, along, size: 0.07 + far * 0.009, stretch: (1.0 / toward).min(2.2), color: (i + row) % SPOT_COLORS.len() });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(beats: f64) -> Groove { Groove { beats, period: 0.5, amount: 1.0 } }

    #[test]
    fn without_a_beat_nothing_moves() {
        let mut m = Music::default();
        for _ in 0..60 { m.frame(1.0 / 60.0); }
        assert_eq!(m.groove, Groove::default());
        assert_eq!(m.groove.step(3, true, 1.0), Step::default());
        assert_eq!(m.groove.pulse(), 0.0);
        assert_eq!(m.groove.sweep(0.1, 0.35, 1.0), 0.035);
    }

    #[test]
    fn the_metronome_brings_the_groove_in_and_it_only_runs_forward() {
        let mut m = Music::default();
        m.metronome(120.0);
        let mut last = -2.0;
        for _ in 0..240 { m.frame(1.0 / 60.0); assert!(m.groove.beats > last); last = m.groove.beats; }
        assert!(m.groove.amount > 0.99);
        assert!((last - last.round()).abs() < 0.02, "4 s at 120 BPM is on a beat: {last}");
        m.steady = None;
        for _ in 0..300 { m.frame(1.0 / 60.0); assert!(m.groove.beats >= last); last = m.groove.beats; }
        assert_eq!(m.groove.amount, 0.0, "it fades out");
    }

    #[test]
    fn dancers_land_on_the_beat_and_never_jump_between_moves() {
        for seed in 0..8 {
            let mut was = at(0.0).step(seed, true, 1.0);
            for i in 1..=(64.0 * 60.0) as usize {
                let g = at(i as f64 / 60.0);
                let s = g.step(seed, true, 1.0);
                assert!((s.x - was.x).abs() < 0.04 && (s.y - was.y).abs() < 0.04 && (s.tilt - was.tilt).abs() < 0.04, "seed {seed} at {}: {was:?} {s:?}", g.beats);
                if i % 60 == 0 { assert!(s.squash < 0.9 && s.y.abs() < 1e-3); }
                was = s;
            }
        }
    }

    #[test]
    fn a_sweep_goes_its_way_every_beat_at_any_frame_rate() {
        for fps in [30.0f64, 60.0, 144.0] {
            let n = (4.0 * 0.5 * fps) as usize;
            let way: f32 = (1..=n).map(|i| at(i as f64 / fps / 0.5).sweep((1.0 / fps) as f32, 9.0, 0.5)).sum();
            assert!((way - 2.0).abs() < 0.02, "{fps} fps: {way}");
        }
    }

    #[test]
    fn spots_lie_on_the_room() {
        use game_room_sim::layout as l;
        for k in 0..32 {
            let s = spots(crate::room::DISCO_ORIGIN, k as f32 * 0.2);
            assert!(s.len() > 20 && s.len() <= SPOTS, "{}", s.len());
            for s in s {
                assert!(s.at.x >= l::LEFT as f32 && s.at.x <= l::RIGHT as f32 && s.at.y >= 0.0 && s.at.z >= l::BACK as f32, "{s:?}");
                assert!(s.along.dot(s.normal).abs() < 1e-3 && (s.along.length() - 1.0).abs() < 1e-3);
            }
        }
    }
}
