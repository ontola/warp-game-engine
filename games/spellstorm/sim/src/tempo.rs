//! Fast attacks on the beat of the music. The app hands the world a count
//! of beats before each tick, like a controller's stick, so the sim never
//! reads a clock of its own; without one ([`crate::World::beat`] None: no
//! music, no steady beat, online play) everything fires at its
//! own rate, exactly as if this file were not there.
//!
//! A shooter's own gap between shots becomes the nearest straight part of a
//! beat (four beats down to an eighth of one). What a shot is worth, damage,
//! ammo and enchantment alike, follows the gap it waited, so damage a second
//! and damage an element stay what the balance says.

/// The music now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beat {
    /// Beats so far, whole on a beat.
    pub beats: f64,
    /// Seconds from one beat to the next.
    pub period: f64,
}

/// Slower attacks than this (seconds between shots) keep their own time.
pub const SLOWEST: f64 = 1.0;
/// A shot never comes sooner than this part of its own gap.
const SOONEST: f64 = 0.5;

/// The part of a beat, in seconds, nearest to `gap`: at most a factor
/// sqrt(2) away.
pub fn step(gap: f64, period: f64) -> f64 {
    period * 2f64.powf((gap / period).log2().round().clamp(-3.0, 2.0))
}

/// Seconds from now to a shooter's next shot when its own gap is `gap`: the
/// line of its part of the beat nearest to when it would have shot.
pub fn wait(gap: f64, beat: Option<Beat>) -> f64 {
    let Some(b) = beat.filter(|b| gap <= SLOWEST && b.period > 0.1) else { return gap };
    let step = step(gap, b.period);
    let now = b.beats * b.period;
    let line = |t: f64| ((t / step).round() * step) - now;
    let w = line(now + gap);
    if w < SOONEST * gap { w + step } else { w }
}

/// The gap a timer of `gap` seconds really gives when it counts down in
/// ticks: whole ones, rounded up (a bolt every 1/6 s leaves every 11 ticks).
/// The balance people know is this one.
fn ticked(gap: f64, dt: f64) -> f64 {
    let (mut left, mut n) = (gap, 0);
    while left > 0.0 && n < 600 { left -= dt; n += 1; }
    n as f64 * dt
}

/// Times a shooter's shots.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pace {
    /// Seconds to the next shot; below 0 it has been ready for that long.
    left: f64,
    /// What it waits, its own gap then, and whether the beat set the wait.
    waited: f64,
    gap: f64,
    on_beat: bool,
}

impl Pace {
    /// Seconds from the last shot to the next.
    pub fn gap(&self) -> f64 { self.waited }

    /// Seconds since the last shot; None before the first.
    pub fn since(&self) -> Option<f64> { (self.waited > 0.0).then(|| self.waited - self.left) }

    pub fn tick(&mut self, dt: f64) { self.left -= dt; }

    /// Half a tick early is nearer the line than half a tick late, but only
    /// on a line.
    pub fn ready(&self, dt: f64) -> bool {
        self.left <= if self.on_beat { dt * 0.5 } else { 0.0 }
    }

    /// Shoot now, the next one after `gap` (its own time, or the beat's).
    /// Returns what this shot is worth, 1 at its own rate.
    pub fn shoot(&mut self, gap: f64, beat: Option<Beat>, dt: f64) -> f64 {
        // What it really waited, to the tick.
        let since = (self.waited - self.left) / self.gap;
        let worth = if !self.on_beat {
            1.0
        } else if self.left > -2.0 * dt {
            since
        } else {
            // It stood ready for longer: a whole shot at most.
            since.min(1.0)
        };
        let gap = if beat.is_some() { ticked(gap, dt) } else { gap };
        let waited = wait(gap, beat);
        *self = Pace { left: waited, waited, gap, on_beat: beat.is_some() && gap <= SLOWEST };
        worth
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DT: f64 = 1.0 / 60.0;

    /// Shoot for `seconds` at `gap`; the shots' times and worths.
    fn shoot(gap: f64, bpm: Option<f64>, seconds: f64) -> Vec<(f64, f64)> {
        let mut p = Pace::default();
        let mut out = vec![];
        for i in 0..(seconds / DT) as u64 {
            let t = i as f64 * DT + 0.13;
            p.tick(DT);
            if p.ready(DT) {
                let beat = bpm.map(|b| Beat { beats: t * b / 60.0, period: 60.0 / b });
                out.push((t, p.shoot(gap, beat, DT)));
            }
        }
        out
    }

    #[test]
    fn without_music_every_shot_is_whole_and_on_its_own_time() {
        for (_, k) in shoot(1.0 / 6.0, None, 5.0) { assert_eq!(k, 1.0); }
    }

    #[test]
    fn shots_land_on_the_beat_and_the_damage_a_second_stays() {
        for bpm in [70.0, 95.0, 120.0, 128.0, 174.0] {
            for rate in [9.0, 7.0, 6.0, 5.0, 4.0, 3.0, 2.0, 1.5] {
                let gap = ticked(1.0 / rate, DT);
                let shots = shoot(1.0 / rate, Some(bpm), 60.0);
                let part = step(gap, 60.0 / bpm);
                assert!((0.70..1.42).contains(&(part / gap)), "{bpm} {rate}");
                for (t, _) in &shots[1..] {
                    let off = t / part - (t / part).round();
                    assert!(off.abs() * part <= DT * 0.51 + 1e-9, "{bpm} bpm, {rate}/s: {:.1} ms off the beat", off * part * 1000.0);
                }
                let total: f64 = shots.iter().map(|s| s.1).sum();
                let whole = 60.0 / gap;
                assert!((total / whole - 1.0).abs() < 0.02, "{bpm} bpm, {rate}/s: {total:.1} shots' worth for {whole}");
            }
        }
    }

    #[test]
    fn tapping_the_stick_is_no_way_round_the_wait() {
        // Let go and shoot again after any pause: never worth more than the
        // time that passed.
        for pause in 1..80 {
            let mut p = Pace::default();
            let b = |t: f64| Some(Beat { beats: t / 0.5, period: 0.5 });
            let (mut t, mut worth, mut last) = (0.21, 0.0, f64::MIN);
            while t < 60.0 {
                p.tick(DT);
                if p.ready(DT) && t - last >= pause as f64 * DT { worth += p.shoot(0.3, b(t), DT); last = t; }
                t += DT;
            }
            assert!(worth <= 60.0 / 0.3 * 1.03, "{pause} ticks: {worth}");
        }
    }

    #[test]
    fn slow_attacks_keep_their_own_time() {
        assert_eq!(wait(1.6, Some(Beat { beats: 0.3, period: 0.5 })), 1.6);
    }
}
