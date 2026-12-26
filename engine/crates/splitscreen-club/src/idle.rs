//! How long nobody has touched anything, so a TV left on does not keep the
//! graphics card busy all night (Joep, 26 December 2026: he walked away with
//! a game open).
//!
//! One clock per process. Whoever receives input tells it: the
//! [`crate::Client`] and [`crate::lobby::Lobby`] for the host's controllers
//! and phones, the shell for its own window's keys, mouse and pads. After
//! [`limit`] without any, a game asks its host for the lobby, exactly as Back
//! does (the match waits there), and the lobby stops drawing.
//!
//! A controller counts when it changes, not when it is off centre: a stick
//! that drifts, or a pad left under a cushion, is nobody playing.
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;
use web_time::Instant;

/// Minutes without input when `SPLITSCREEN_IDLE_MINUTES` says nothing.
const MINUTES: f32 = 10.0;
/// An axis (-1..1) that moved this far since it last counted is a hand.
const MOVED: f32 = 0.2;

struct Clock {
    heard: Instant,
    pads: BTreeMap<String, (u32, [f32; 6])>,
    phones: BTreeMap<String, Value>,
}

impl Clock {
    fn new(now: Instant) -> Self { Clock { heard: now, pads: BTreeMap::new(), phones: BTreeMap::new() } }

    fn pad(&mut self, token: &str, buttons: u32, axes: [f32; 6], now: Instant) {
        let same = self.pads.get(token).is_some_and(|(b, a)| *b == buttons && a.iter().zip(&axes).all(|(a, b)| (a - b).abs() < MOVED));
        if same { return; }
        self.pads.insert(token.to_owned(), (buttons, axes));
        self.heard = now;
    }

    fn phone(&mut self, player: &str, data: &Value, now: Instant) {
        if self.phones.get(player) == Some(data) { return; }
        self.phones.insert(player.to_owned(), data.clone());
        self.heard = now;
    }
}

static CLOCK: Mutex<Option<Clock>> = Mutex::new(None);
static LIMIT: Mutex<Option<f32>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Clock, Instant) -> R) -> R {
    let now = Instant::now();
    let mut slot = CLOCK.lock().unwrap_or_else(|e| e.into_inner());
    f(slot.get_or_insert_with(|| Clock::new(now)), now)
}

/// Somebody did something.
pub fn heard() { with(|c, now| c.heard = now); }

/// A controller as it is now: buttons held, and its axes in -1..1.
pub fn pad(token: &str, buttons: u32, axes: [f32; 6]) { with(|c, now| c.pad(token, buttons, axes, now)); }

/// The `controllers` of a host's `controller_frame`.
pub fn controllers(frames: &[Value]) {
    for f in frames {
        let axes = std::array::from_fn(|i| f["axes"][i].as_f64().map_or(0.0, |v| (v / 32767.0) as f32));
        pad(f["controller"].as_str().unwrap_or_default(), f["buttons"].as_f64().unwrap_or(0.0) as u32, axes);
    }
}

/// What a player's phone page sent; the same message again is no news.
pub fn phone(player: &str, data: &Value) { with(|c, now| c.phone(player, data, now)); }

/// Since the last input.
pub fn quiet() -> Duration { with(|c, now| now.saturating_duration_since(c.heard)) }

/// How long without input counts as gone: `SPLITSCREEN_IDLE_MINUTES`, or
/// what [`set_minutes`] said, or ten minutes. None: never.
pub fn limit() -> Option<Duration> {
    let mut slot = LIMIT.lock().unwrap_or_else(|e| e.into_inner());
    let minutes = *slot.get_or_insert_with(|| std::env::var("SPLITSCREEN_IDLE_MINUTES").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(MINUTES));
    (minutes.is_finite() && minutes > 0.0).then(|| Duration::from_secs_f32(minutes.min(1e6) * 60.0))
}

/// Another limit, in minutes (a page's `?idle=`); 0 turns it off.
pub fn set_minutes(minutes: f32) { *LIMIT.lock().unwrap_or_else(|e| e.into_inner()) = Some(minutes); }

/// Nobody has been here for [`limit`].
pub fn gone() -> bool { limit().is_some_and(|l| quiet() >= l) }

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_change_counts_and_a_drifting_or_wedged_pad_does_not() {
        let start = Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        let mut c = Clock::new(start);
        c.pad("a", 1, [0.3, 0.0, 0.0, 0.0, 0.0, 0.0], at(1));
        assert_eq!(c.heard, at(1), "a pad that shows up");
        for s in 2..900 { c.pad("a", 1, [0.3 + (s % 3) as f32 * 0.05, 0.0, 0.0, 0.0, 0.0, 0.0], at(s)); }
        assert_eq!(c.heard, at(1), "A held by a cushion and a drifting stick");
        c.pad("a", 0, [0.3, 0.0, 0.0, 0.0, 0.0, 0.0], at(901));
        assert_eq!(c.heard, at(901));
        c.pad("a", 0, [0.3, 0.0, 0.0, 0.0, 0.0, 1.0], at(902));
        assert_eq!(c.heard, at(902));
    }

    #[test]
    fn a_phone_counts_when_it_says_something_new() {
        let start = Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        let mut c = Clock::new(start);
        c.phone("p1", &json!({"b": 1}), at(5));
        c.phone("p1", &json!({"b": 1}), at(9));
        assert_eq!(c.heard, at(5));
        c.phone("p1", &json!({"b": 0}), at(12));
        assert_eq!(c.heard, at(12));
    }
}
