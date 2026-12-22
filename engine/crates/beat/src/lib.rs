//! The beat of the music playing on this computer, for games that move to it.
//!
//! No music service tells a game where the beat falls (engine/docs/beat.md),
//! so [`Listener`] hears it: on Windows it records everything the computer
//! plays except this game itself ([`capture`]), and [`Tracker`] finds the
//! tempo and the phase. Sound is analysed in memory and never kept.
//!
//! A game asks [`Listener::beat`] and lets a [`Follower`] turn it into a
//! smooth count of beats. Simulations never read this themselves: the app
//! hands the count in like a controller's stick, so replays stay exact.
//!
//! `WARP_BEAT=120` is a metronome at that tempo instead (tests, shots,
//! computers whose sound cannot be heard); `WARP_BEAT=off` hears nothing.
mod capture;
pub mod tracker;
pub use tracker::Tracker;

use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}};
use std::time::Instant;

/// Music with a steady beat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beat {
    pub bpm: f64,
    /// When one of its beats falls, in seconds on the listener's clock.
    pub at: f64,
}

impl Beat {
    /// Seconds from one beat to the next.
    pub fn period(&self) -> f64 { 60.0 / self.bpm }
    /// Beats since the one at `at`, whole on a beat.
    pub fn beats(&self, now: f64) -> f64 { (now - self.at) / self.period() }
}

/// Listens on a thread of its own until dropped.
pub struct Listener {
    start: Instant,
    heard: Arc<Mutex<Heard>>,
    stop: Arc<AtomicBool>,
    metronome: Option<f64>,
}

#[derive(Default)]
struct Heard {
    beat: Option<Beat>,
    lost: &'static str,
    error: Option<String>,
}

impl Listener {
    pub fn start() -> Listener {
        let set = std::env::var("WARP_BEAT").unwrap_or_default();
        let metronome = set.parse::<f64>().ok().filter(|b| (30.0..=300.0).contains(b));
        let l = Listener { start: Instant::now(), heard: Default::default(), stop: Default::default(), metronome };
        if metronome.is_none() && set != "off" {
            let (start, heard, stop) = (l.start, l.heard.clone(), l.stop.clone());
            let run = move || {
                let mut tracker = Tracker::new(capture::RATE as f64);
                let ended = capture::run(&stop, |mono| {
                    tracker.push(start.elapsed().as_secs_f64(), mono);
                    let mut h = heard.lock().unwrap();
                    (h.beat, h.lost) = (tracker.beat(), tracker.lost());
                });
                let mut h = heard.lock().unwrap();
                h.beat = None;
                h.error = ended.err();
            };
            if let Err(e) = std::thread::Builder::new().name("beat".into()).spawn(run) {
                l.heard.lock().unwrap().error = Some(e.to_string());
            }
        }
        l
    }

    /// Seconds on this listener's clock.
    pub fn now(&self) -> f64 { self.start.elapsed().as_secs_f64() }

    /// The beat of what plays now; None in silence, without a steady beat,
    /// or where the computer's sound cannot be heard.
    pub fn beat(&self) -> Option<Beat> {
        if let Some(bpm) = self.metronome { return Some(Beat { bpm, at: 0.0 }); }
        self.heard.lock().unwrap().beat
    }

    /// Why there is no beat now, for a log.
    pub fn lost(&self) -> &'static str { self.heard.lock().unwrap().lost }

    /// Why nothing can be heard, once.
    pub fn take_error(&self) -> Option<String> { self.heard.lock().unwrap().error.take() }
}

impl Drop for Listener {
    fn drop(&mut self) { self.stop.store(true, Ordering::Relaxed); }
}

/// A count of beats that only ever runs forward: corrections of the heard
/// phase are eased in instead of jumping.
#[derive(Clone, Copy, Debug, Default)]
pub struct Follower {
    /// Beats so far, whole on a beat, and the seconds between them.
    pub now: Option<(f64, f64)>,
}

impl Follower {
    /// `dt` seconds on. `target` is [`Beat::beats`] now with its period.
    pub fn step(&mut self, dt: f64, target: Option<(f64, f64)>) -> Option<(f64, f64)> {
        self.now = target.map(|(beats, period)| {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_follower_runs_forward_and_ends_up_on_the_beat() {
        let mut f = Follower::default();
        let mut last = f.step(0.0, Some((3.25, 0.5))).unwrap().0;
        // The music's phase turns out to be 0.4 of a beat further on.
        for i in 1..=240 {
            let t = i as f64 / 60.0;
            let (b, _) = f.step(1.0 / 60.0, Some((3.65 + t / 0.5, 0.5))).unwrap();
            assert!(b > last, "never backwards");
            last = b;
        }
        let off = last - (3.65 + 4.0 / 0.5);
        assert!((off - off.round()).abs() < 0.01, "{off}");
        assert_eq!(f.step(0.1, None), None);
    }
}
