//! The beat of the music people play on the host, for games that move to it.
//!
//! Splitscreen Club hears the music once for everybody and tells every game
//! and lobby (`music_beat`, engine/docs/beat.md). `splitscreen_club` keeps
//! what it said; [`Source`] picks between that and a metronome, and a
//! [`Follower`] makes a smooth count of beats of it. Simulations never read
//! a clock themselves: the app hands the count in like a controller's stick,
//! so replays stay exact.
//!
//! `WARP_BEAT=120` is a metronome at that tempo (also without a host, for
//! tests and tuning); `WARP_BEAT=off` moves to nothing.
use std::time::Instant;

/// Where the music is at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beat {
    pub bpm: f64,
    /// Beats so far, whole on a beat.
    pub beats: f64,
}

impl Beat {
    /// Seconds from one beat to the next.
    pub fn period(&self) -> f64 { 60.0 / self.bpm }
    /// How far into the beat, 0 to 1.
    pub fn phase(&self) -> f64 { self.beats.rem_euclid(1.0) }
    /// The beat `seconds` later (or earlier, below 0).
    pub fn later(&self, seconds: f64) -> Beat { Beat { beats: self.beats + seconds / self.period(), ..*self } }
}

/// What the environment says instead of the host.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Override { Metronome(f64), Off }

impl Override {
    /// `WARP_BEAT`: a tempo from 30 to 300, or `off`.
    pub fn from_env() -> Option<Override> { Self::parse(&std::env::var("WARP_BEAT").ok()?) }

    fn parse(set: &str) -> Option<Override> {
        if set == "off" { return Some(Override::Off); }
        set.parse().ok().filter(|b| (30.0..=300.0).contains(b)).map(Override::Metronome)
    }

    /// The beat at `seconds` on the game's own clock.
    pub fn beat(&self, seconds: f64) -> Option<Beat> {
        match *self { Override::Off => None, Override::Metronome(bpm) => Some(Beat { bpm, beats: seconds * bpm / 60.0 }) }
    }
}

/// The beat a running game moves to: the host's, unless the environment says else.
#[derive(Default)]
pub struct Source(Option<(Override, Instant)>);

impl Source {
    pub fn from_env() -> Source { Source(Override::from_env().map(|o| (o, Instant::now()))) }

    pub fn beat(&self, host: Option<Beat>) -> Option<Beat> {
        match &self.0 { Some((o, start)) => o.beat(start.elapsed().as_secs_f64()), None => host }
    }
}

/// A count of beats that only ever runs forward: corrections of the heard
/// phase are eased in instead of jumping.
#[derive(Clone, Copy, Debug, Default)]
pub struct Follower {
    /// Beats so far, whole on a beat, and the seconds between them.
    pub now: Option<(f64, f64)>,
}

impl Follower {
    /// `dt` seconds on; `target` is the beat now.
    pub fn step(&mut self, dt: f64, target: Option<Beat>) -> Option<(f64, f64)> {
        self.now = target.map(|target| {
            let (beats, period) = (target.beats, target.period());
            let Some((at, _)) = self.now else { return (beats.rem_euclid(1.0), period) };
            let run = dt / period;
            let off = beats - (at + run);
            let off = off - off.round();
            // At most half as fast or slow again while it catches up.
            (at + run + (off * (1.0 - (-4.0 * dt).exp())).clamp(-0.5 * run, 0.5 * run), period)
        });
        self.now
    }
}

/// A dance to the music: it swells in when a beat is found, only runs
/// forward, and counts on while it fades out after the music stopped.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Groove {
    /// Beats so far, whole on a beat.
    pub beats: f64,
    /// Seconds from one beat to the next.
    pub period: f64,
    /// How much of it there is, 0 to 1. At 0 nothing may move.
    pub amount: f64,
}

impl Groove {
    /// `dt` seconds on; `target` is the beat now.
    pub fn step(&mut self, dt: f64, target: Option<Beat>) {
        let mut f = Follower { now: (self.amount > 0.0).then_some((self.beats, self.period)) };
        // Without music it goes on at the tempo it had.
        let run = if self.period > 0.0 { dt / self.period } else { 0.0 };
        (self.beats, self.period) = f.step(dt, target).unwrap_or((self.beats + run, self.period));
        let want = if target.is_some() { 1.0 } else { 0.0 };
        self.amount += (want - self.amount) * (1.0 - (-3.0 * dt).exp());
        if want == 0.0 && self.amount < 0.004 { *self = Groove::default(); }
    }

    /// The same dance `seconds` later, for a frame between two ticks.
    pub fn later(&self, seconds: f64) -> Groove {
        Groove { beats: self.beats + if self.period > 0.0 { seconds / self.period } else { 0.0 }, ..*self }
    }

    pub fn phase(&self) -> f64 { self.beats.rem_euclid(1.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_follower_runs_forward_and_ends_up_on_the_beat() {
        let mut f = Follower::default();
        let mut last = f.step(0.0, Some(Beat { bpm: 120.0, beats: 3.25 })).unwrap().0;
        // The music's phase turns out to be 0.4 of a beat further on.
        for i in 1..=240 {
            let t = i as f64 / 60.0;
            let (b, _) = f.step(1.0 / 60.0, Some(Beat { bpm: 120.0, beats: 3.65 + t / 0.5 })).unwrap();
            assert!(b > last, "never backwards");
            last = b;
        }
        let off = last - (3.65 + 4.0 / 0.5);
        assert!((off - off.round()).abs() < 0.01, "{off}");
        assert_eq!(f.step(0.1, None), None);
    }

    #[test]
    fn a_groove_swells_in_and_fades_out_without_a_jump() {
        let mut g = Groove::default();
        g.step(0.1, None);
        assert_eq!(g, Groove::default());
        let mut last = g;
        for i in 0..600 {
            let t = i as f64 / 60.0;
            g.step(1.0 / 60.0, (i < 240).then_some(Beat { bpm: 120.0, beats: 7.0 + t / 0.5 }));
            assert!(i == 0 || g.amount == 0.0 || g.beats > last.beats, "forward at {i}");
            assert!((g.amount - last.amount).abs() < 0.06);
            if i == 239 { assert!(g.amount > 0.99 && { let off = g.beats - (7.0 + t / 0.5); (off - off.round()).abs() < 1e-6 }); }
            last = g;
        }
        assert_eq!(g, Groove::default(), "it ends");
    }

    #[test]
    fn the_environment_wins_from_the_host() {
        let host = Some(Beat { bpm: 90.0, beats: 7.5 });
        assert_eq!(Source::default().beat(host), host);
        assert_eq!(Source(Some((Override::Off, Instant::now()))).beat(host), None);
        assert_eq!(Override::parse("120").unwrap().beat(2.0), Some(Beat { bpm: 120.0, beats: 4.0 }));
        assert_eq!((Override::parse("off"), Override::parse(""), Override::parse("9000")), (Some(Override::Off), None, None));
        let b = host.unwrap();
        assert_eq!((b.phase(), b.later(b.period()).beats), (0.5, 8.5));
    }
}
