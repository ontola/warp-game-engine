//! Moving to the music: the engine hears the beat of what this computer
//! plays (engine/crates/beat), everyone dances to it (anim::Dance) and fast
//! attacks fall on it (spellstorm::tempo). Offline only: online every couch
//! would have to hear the same beat on the same frame.
use crate::anim::Dance;
use ::beat::{Beat, Follower, Listener};

/// The setting's values, the default first.
pub const MODES: [&str; 3] = ["dance and shoot", "dance", "off"];

pub struct Music {
    mode: usize,
    /// Seconds the beat is shown and shot later: a slow TV wants it earlier.
    offset: f64,
    /// Opened when someone plays, never in shots and tests.
    ears: Option<Listener>,
    /// Shots: a metronome at this tempo in the game's own time, and its clock.
    steady: Option<(f64, f64)>,
    follow: Follower,
    amount: f32,
    /// The beat last heard, for the log.
    told: Option<i64>,
}

impl Default for Music {
    fn default() -> Music { Music { mode: 0, offset: 0.0, ears: None, steady: None, follow: Follower::default(), amount: 0.0, told: None } }
}

impl Music {
    /// Start hearing what the computer plays (a game someone plays).
    pub fn listen(&mut self) { if self.ears.is_none() { self.ears = Some(Listener::start()); } }

    /// A metronome instead (`shot --beat 120`).
    pub fn metronome(&mut self, bpm: f64) { self.steady = Some((bpm, 0.0)); }

    pub fn mode(&self) -> &'static str { MODES[self.mode] }

    /// A setting of the menu or the host; false when it is not one of these.
    pub fn set(&mut self, key: &str, value: &str) -> bool {
        match key {
            "music_beat" => self.mode = MODES.iter().position(|m| *m == value).unwrap_or(0),
            "beat_offset" => self.offset = value.parse::<f64>().unwrap_or(0.0).clamp(-200.0, 200.0) / 1000.0,
            _ => return false,
        }
        true
    }

    /// The menu's words: the setting, and the tempo heard now.
    pub fn label(&self) -> String {
        let name = ["Dance and shoot", "Dance", "Off"][self.mode];
        match self.follow.now {
            Some((_, period)) if self.mode != 2 => format!("{name} ({:.0} BPM)", 60.0 / period),
            _ => name.into(),
        }
    }

    /// One tick on; the beat the world's attacks follow.
    pub fn tick(&mut self, dt: f64) -> Option<spellstorm::tempo::Beat> {
        let mut heard = self.ears.as_ref().and_then(|e| e.beat().map(|b| (b, e.now())));
        if let Some((bpm, t)) = &mut self.steady {
            *t += dt;
            heard = Some((Beat { bpm: *bpm, at: 0.0 }, *t));
        }
        let heard = heard.filter(|_| self.mode != 2);
        if let Some(e) = self.ears.as_ref().and_then(|e| e.take_error()) { eprintln!("spellstorm: no beat: {e}"); }
        self.hear(heard, dt);
        let (beats, period) = self.follow.now?;
        (self.mode == 0).then_some(spellstorm::tempo::Beat { beats, period })
    }

    fn hear(&mut self, heard: Option<(Beat, f64)>, dt: f64) {
        let bpm = heard.map(|(b, _)| b.bpm.round() as i64);
        if bpm != self.told {
            // One line per tempo, so a playtest's log tells what was heard.
            if bpm.zip(self.told).is_none_or(|(a, b)| (a - b).abs() > 2) {
                let (at, why) = self.ears.as_ref().map_or((0.0, ""), |e| (e.now(), e.lost()));
                match bpm {
                    Some(b) => eprintln!("spellstorm: {at:.1} s: moving to {b} BPM"),
                    None if self.mode == 2 => eprintln!("spellstorm: {at:.1} s: moving to the music is off"),
                    None => eprintln!("spellstorm: {at:.1} s: no beat to move to ({why})"),
                }
                self.told = bpm;
            }
        }
        self.follow.step(dt, heard.map(|(b, now)| (b.beats(now - self.offset), b.period())));
        let want = if self.follow.now.is_some() { 1.0 } else { 0.0 };
        self.amount += (want - self.amount) * (1.0 - (-3.0 * dt as f32).exp());
        if self.amount < 0.001 { self.amount = 0.0; }
    }

    /// The dance for a frame `alpha` of the way from the tick before to the last.
    pub fn dance(&self, alpha: f32) -> Dance {
        let Some((beats, period)) = self.follow.now else { return Dance::default() };
        let beats = beats - (1.0 - alpha as f64) * spellstorm::world::DT / period;
        // Two beats make a full sway: keep the count small enough for f32.
        Dance { beats: beats.rem_euclid(1024.0) as f32, period: period as f32, amount: self.amount }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setting_decides_who_follows() {
        let mut m = Music::default();
        let b = Beat { bpm: 120.0, at: 0.0 };
        for i in 0..240 { m.hear(Some((b, i as f64 / 60.0)), 1.0 / 60.0); }
        assert_eq!(m.label(), "Dance and shoot (120 BPM)");
        let d = m.dance(1.0);
        assert!(d.amount > 0.99);
        assert!((d.beats - 239.0 / 30.0).abs() < 0.05, "{}", d.beats);
        assert!(m.set("music_beat", "off") && m.set("beat_offset", "-40") && !m.set("difficulty", "hard"));
        assert_eq!(m.tick(1.0 / 60.0), None);
        assert_eq!(m.label(), "Off");
    }
}
