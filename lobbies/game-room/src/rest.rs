//! The room at rest: it draws nothing while a game covers it, and after a
//! while without any input (`splitscreen_club::idle`) it goes dark and stops
//! drawing until someone touches something. The host, the party and the
//! controllers are heard all along ([`Lobby`]'s tick).

use crate::live::Lobby;
use serde_json::Value;
use splitscreen_club::idle;
use std::time::Duration;
use web_time::Instant;

/// Going dark takes this long; a touch in between only stops it.
const FADE: Duration = Duration::from_millis(1500);
/// The room was just put on screen (Back, or a game nobody played went back
/// by itself): it shows at least this long, however long ago the last input.
const SHOWN: Duration = Duration::from_secs(120);
/// Not asked for this long: another game had the screen (the browser host).
const AWAY: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct Rest {
    /// How dark the room is, 0..1.
    dark: f32,
    /// Since when nobody has touched anything for long enough.
    alone: Option<Instant>,
    /// Nothing is drawn now.
    resting: bool,
    asked: Option<Instant>,
    shown: Option<Instant>,
    woke: Option<Instant>,
}

impl Rest {
    pub fn resting(&self) -> bool { self.resting }
    pub fn dimmed(&self) -> bool { self.dark > 0.0 }
    pub fn dark(&self) -> f32 { self.dark }
    /// The first seconds back say nothing about what the room costs.
    pub fn just_woke(&self) -> bool { self.woke.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) }

    /// `behind`: nobody can see the room. `quiet`: since the last input,
    /// `limit`: how long that may be.
    fn now(&mut self, now: Instant, behind: bool, quiet: Duration, limit: Option<Duration>) -> bool {
        if behind || self.asked.is_none_or(|t| now.saturating_duration_since(t) > AWAY) { self.shown = Some(now); }
        self.asked = Some(now);
        let shown = self.shown.map_or(Duration::ZERO, |t| now.saturating_duration_since(t));
        let alone = !behind && limit.is_some_and(|l| quiet >= l && shown >= SHOWN.min(l));
        self.alone = alone.then(|| self.alone.unwrap_or(now));
        self.dark = self.alone.map_or(0.0, |t| (now.saturating_duration_since(t).as_secs_f32() / FADE.as_secs_f32()).min(1.0));
        self.resting = behind || self.dark >= 1.0;
        self.resting
    }
}

impl Lobby {
    /// [`app::Game::rests`].
    pub(crate) fn rest_now(&mut self, focused: bool, covered: bool) -> bool {
        // A focus that comes or goes: `draw` decides whose it is, now.
        if focused != self.had_focus { self.rest.resting = false; return false; }
        // Only once the game's window is really in front (this one lost the
        // focus): between "Play next" and the game showing, the room is
        // still what everyone looks at.
        let behind = covered || (self.display_active == Some(false) && !focused);
        self.rest.now(Instant::now(), behind, idle::quiet(), idle::limit())
    }

    /// Dark at once, for a picture of it (`live-shot --resting`).
    pub fn go_dark(&mut self) { self.rest.dark = 1.0; }
    pub fn is_dark(&self) -> bool { self.rest.dimmed() }

    /// Someone touched something while the room was dark: light it, and let
    /// that press do nothing else (it was for the room, not for the TV).
    pub(crate) fn wake_if_heard(&mut self) {
        if !self.rest.dimmed() || idle::gone() { return; }
        self.rest = Rest { asked: self.rest.asked, shown: self.rest.shown, woke: Some(Instant::now()), ..Default::default() };
        self.suspend_input();
        self.screens_dirty = true;
    }

    /// News in the party that takes a person: someone new, another queue, a
    /// break. Not a controller that switched itself off, or a game's state.
    pub(crate) fn party_heard(&self, next: &Value) {
        let old = &self.host.party;
        let ids = |p: &Value| -> Vec<String> { p["players"].as_array().into_iter().flatten().filter_map(|p| p["id"].as_str().map(String::from)).collect() };
        let known = ids(old);
        if ids(next).iter().any(|id| !known.contains(id)) || old["playlist"]["entries"] != next["playlist"]["entries"] || old["on_break"] != next["on_break"] { idle::heard(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: Option<Duration> = Some(Duration::from_secs(600));
    fn s(n: u64) -> Duration { Duration::from_secs(n) }

    /// Ask every second from `from` to `to`, input last heard at `heard`.
    fn run(r: &mut Rest, start: Instant, from: u64, to: u64, behind: bool, heard: u64) -> bool {
        let mut last = false;
        for t in from..=to {
            last = r.now(start + s(t), behind, s(t.saturating_sub(heard)), LIMIT);
        }
        last
    }

    #[test]
    fn goes_dark_after_the_limit_and_lights_at_a_touch() {
        let (start, mut r) = (Instant::now(), Rest::default());
        assert!(!run(&mut r, start, 0, 599, false, 0));
        assert!(!r.dimmed());
        assert!(!run(&mut r, start, 600, 600, false, 0), "it fades first");
        assert!(!run(&mut r, start, 601, 601, false, 0) && r.dimmed());
        assert!(run(&mut r, start, 602, 610, false, 0));
        assert!(!run(&mut r, start, 611, 611, false, 611));
        assert!(!r.dimmed());
    }

    #[test]
    fn rests_at_once_behind_a_game_and_shows_a_while_when_it_comes_back() {
        let (start, mut r) = (Instant::now(), Rest::default());
        assert!(run(&mut r, start, 0, 2000, true, 0));
        assert!(!r.dimmed(), "nothing dark to see when the game closes");
        assert!(!run(&mut r, start, 2001, 2100, false, 0), "just back on screen");
        assert!(run(&mut r, start, 2101, 2130, false, 0), "and still nobody");
    }

    #[test]
    fn a_page_that_ran_a_game_shows_the_room_a_while_too() {
        let (start, mut r) = (Instant::now(), Rest::default());
        run(&mut r, start, 0, 10, false, 0);
        assert!(!run(&mut r, start, 5000, 5100, false, 0));
        assert!(run(&mut r, start, 5101, 5130, false, 0));
    }

    #[test]
    fn never_without_a_limit() {
        let mut r = Rest::default();
        let start = Instant::now();
        for t in 0..300 { assert!(!r.now(start + s(t), false, s(100_000), None)); }
    }
}
