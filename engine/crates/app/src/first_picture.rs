//! A game waits for its player: behind the loading screen its clock stands
//! still, and what its scene costs can be measured there. Growing Guns in
//! Zen ran its match for eight seconds behind "Preparing graphics"; the bots
//! had shot the player before the first picture (30 December 2026).

/// Whether the game on this page may run yet.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Hold {
    /// The game drew nothing without ticks (it waits for data, say): its
    /// clock runs, or its first picture never comes.
    needs_ticks: bool,
}

impl Hold {
    /// Another presentation starts.
    pub(crate) fn restart(&mut self) { *self = Self::default(); }

    /// A frame of the game left no scene to show.
    pub(crate) fn drew_nothing(&mut self) { self.needs_ticks = true; }

    /// `shown`: its first picture is on screen. `by_page`: the page shows
    /// the game itself (an HTML game), with no first picture of ours.
    pub(crate) fn holds(&self, in_game: bool, shown: bool, by_page: bool) -> bool {
        in_game && !shown && !by_page && !self.needs_ticks
    }
}

/// Frame times of the held scene, behind the loading screen.
#[derive(Debug, Default)]
pub(crate) struct Trial { ms: Vec<f64>, seen: u32, total: f64, last: f64 }

impl Trial {
    /// The first intervals hold the wait for the first frame and what the
    /// next ones still make.
    const SETTLE: u32 = 3;
    const FRAMES: usize = 40;
    /// A slow device answers with fewer frames: nobody waits longer behind
    /// the loading screen for a scene that will not fit anyway.
    const LIMIT_MS: f64 = 1500.0;
    /// Enough that one hitch does not decide.
    const FEWEST: usize = 3;
    /// Two of these in a row are no hitch: a software renderer takes a
    /// minute for a full frame.
    const HOPELESS_MS: f64 = 1000.0;

    /// The median once enough frames were seen.
    pub(crate) fn frame(&mut self, ms: f64) -> Option<f64> {
        self.seen += 1;
        let before = std::mem::replace(&mut self.last, ms);
        if ms.min(before) >= Self::HOPELESS_MS {
            self.ms.push(ms);
            return Some(ms);
        }
        if self.seen <= Self::SETTLE || !ms.is_finite() { return None; }
        self.ms.push(ms);
        self.total += ms;
        if self.ms.len() < Self::FRAMES && (self.total < Self::LIMIT_MS || self.ms.len() < Self::FEWEST) { return None; }
        self.ms.sort_by(f64::total_cmp);
        Some(self.ms[self.ms.len() / 2])
    }

    pub(crate) fn frames(&self) -> usize { self.ms.len() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_stands_still_until_its_first_picture() {
        let mut hold = Hold::default();
        assert!(hold.holds(true, false, false));
        assert!(!hold.holds(true, true, false), "on screen: it runs");
        assert!(!hold.holds(false, false, false), "the room always runs");
        assert!(!hold.holds(true, false, true), "an HTML game shows itself");
        hold.drew_nothing();
        assert!(!hold.holds(true, false, false), "never wait for a picture that needs ticks");
        hold.restart();
        assert!(hold.holds(true, false, false));
    }

    #[test]
    fn a_trial_ignores_the_first_frames_and_single_spikes() {
        let mut t = Trial::default();
        for _ in 0..Trial::SETTLE { assert_eq!(t.frame(400.0), None); }
        for i in 1..Trial::FRAMES { assert_eq!(t.frame(if i % 10 == 0 { 100.0 } else { 8.3 }), None); }
        assert_eq!(t.frame(8.3), Some(8.3));
        let mut hitch = Trial::default();
        for _ in 0..Trial::SETTLE { hitch.frame(8.3); }
        assert_eq!([2000.0, 8.3, 8.3].map(|ms| hitch.frame(ms)), [None, None, Some(8.3)]);
    }

    #[test]
    fn a_slow_device_answers_within_seconds() {
        for (ms, most) in [(100.0, 18), (600.0, 6), (9000.0, 2)] {
            let mut t = Trial::default();
            let frames = (1..).find(|_| t.frame(ms).is_some_and(|m| m == ms)).unwrap();
            assert!(frames <= most, "{ms} ms: {frames}");
        }
    }
}
