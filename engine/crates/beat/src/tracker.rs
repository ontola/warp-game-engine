//! Tempo and phase from sound: how much louder each band just became (the
//! onsets), the spacing at which onsets repeat, then where in that spacing
//! they fall, bass first. An answer counts once several looks agree, and a
//! beat once found is held through fills and quiet bars.
use crate::Beat;
use std::collections::VecDeque;
use std::f64::consts::TAU;

const FFT: usize = 1024;
const HOP: usize = 512;
const BANDS: usize = 24;
/// Bands below this frequency are the bass (kick drum, bass line).
const BASS_HZ: f64 = 160.0;
/// Seconds of onsets looked at, and the least needed for a first look.
const WINDOW: f64 = 10.0;
const FIRST: f64 = 4.0;
/// Seconds between two looks.
const LOOK: f64 = 0.4;
const BPM: (f64, f64) = (70.0, 180.0);
/// Looks in a row that must agree before a beat is believed or replaced.
const AGREE: u32 = 4;
/// Looks without a clear beat before it is let go: a break of some bars.
const LOSE: u32 = 30;
/// Seconds of silence after which the music has stopped.
const SILENCE: f64 = 0.7;
/// Below this, onsets do not repeat clearly enough to dance to (0 to 1).
const CLEAR: f64 = 0.22;
/// A beat already held needs less than a new one.
const STILL_CLEAR: f64 = 0.14;
/// Slots a beat is folded into to find its phase.
const SLOTS: usize = 48;
/// From the middle of the window to the hit whose onset it shows strongest
/// (measured on a kick drum, `it_finds_tempo_and_phase`).
const LEAD: f64 = -0.006;

pub struct Tracker {
    rate: f64,
    window: Vec<f64>,
    /// Samples waiting for the next window, and when the first was played.
    pending: Vec<f32>,
    clock: Option<f64>,
    level: [f64; BANDS],
    before: VecDeque<[f64; BANDS]>,
    /// Onset strength per hop, all bands and bass alone, and when the last was.
    full: VecDeque<f64>,
    bass: VecDeque<f64>,
    last: f64,
    look_at: f64,
    loud_at: f64,
    beat: Option<Beat>,
    /// The latest answer that is not the held beat, and how often in a row.
    rival: Option<(Beat, u32)>,
    unclear: u32,
    lost: &'static str,
}

impl Tracker {
    pub fn new(rate: f64) -> Tracker {
        Tracker {
            rate,
            window: (0..FFT).map(|i| 0.5 - 0.5 * (TAU * i as f64 / FFT as f64).cos()).collect(),
            pending: vec![], clock: None, level: [0.0; BANDS], before: VecDeque::new(),
            full: VecDeque::new(), bass: VecDeque::new(), last: 0.0, look_at: 0.0, loud_at: f64::MIN,
            beat: None, rival: None, unclear: 0, lost: "nothing heard yet",
        }
    }

    pub fn beat(&self) -> Option<Beat> { self.beat }

    /// Why there is no beat, for a log.
    pub fn lost(&self) -> &'static str { self.lost }

    /// `mono` was heard up to `now` (seconds). Call it with nothing in
    /// silence too, so that the beat stops.
    pub fn push(&mut self, now: f64, mono: &[f32]) {
        let length = mono.len() as f64 / self.rate;
        if !mono.is_empty() {
            let from = now - length;
            // Packets arrive late, never early: the earliest arrival is the
            // truest. A gap longer than any delay is a gap in the sound.
            let expect = self.clock.map(|c| c + self.pending.len() as f64 / self.rate);
            match expect {
                Some(e) if (from - e).abs() < 0.15 => {
                    let nudge = if from < e { (from - e) * 0.2 } else { (from - e) * 0.0005 };
                    self.clock = self.clock.map(|c| c + nudge);
                }
                _ => { self.forget_sound(); self.clock = Some(from); }
            }
            self.pending.extend_from_slice(mono);
            if mono.iter().any(|s| s.abs() > 1e-4) { self.loud_at = now; }
            self.hops();
        }
        if now - self.loud_at > SILENCE {
            self.beat = None;
            self.rival = None;
            self.lost = "silence";
            self.full.clear();
            self.bass.clear();
        }
    }

    fn forget_sound(&mut self) {
        self.pending.clear();
        self.before.clear();
        self.full.clear();
        self.bass.clear();
        self.look_at = 0.0;
    }

    fn hops(&mut self) {
        while self.pending.len() >= FFT {
            let start = self.clock.unwrap_or(0.0);
            let bands = self.bands();
            self.pending.drain(..HOP);
            self.clock = Some(start + HOP as f64 / self.rate);
            self.last = start + (FFT / 2) as f64 / self.rate + LEAD;
            // Against two hops back: a hit rises over more than one.
            let old = if self.before.len() == 2 { self.before.pop_front() } else { None };
            self.before.push_back(bands);
            let Some(old) = old else { continue };
            let (mut full, mut bass) = (0.0, 0.0);
            for b in 0..BANDS {
                let up = (bands[b] - old[b]).max(0.0);
                full += up;
                if self.band_hz(b) < BASS_HZ { bass += up; }
            }
            self.full.push_back(full);
            self.bass.push_back(bass);
            let keep = (WINDOW * self.hop_rate()) as usize;
            while self.full.len() > keep { self.full.pop_front(); self.bass.pop_front(); }
            if self.full.len() as f64 >= FIRST * self.hop_rate() && self.last >= self.look_at {
                self.look_at = self.last + LOOK;
                self.look();
            }
        }
    }

    fn hop_rate(&self) -> f64 { self.rate / HOP as f64 }

    /// Where band `b` starts: evenly spaced by ear from 30 Hz to 10 kHz.
    fn band_hz(&self, b: usize) -> f64 { 30.0 * (10_000.0f64 / 30.0).powf(b as f64 / BANDS as f64) }

    /// Loudness per band against its own recent level, so quiet music and
    /// quiet instruments count the same.
    fn bands(&mut self) -> [f64; BANDS] {
        let mut re: Vec<f64> = self.pending[..FFT].iter().zip(&self.window).map(|(s, w)| *s as f64 * w).collect();
        let mut im = vec![0.0; FFT];
        fft(&mut re, &mut im);
        let bin = self.rate / FFT as f64;
        let mut out = [0.0; BANDS];
        for (b, out) in out.iter_mut().enumerate() {
            let from = ((self.band_hz(b) / bin).round() as usize).max(1);
            let to = ((self.band_hz(b + 1) / bin).round() as usize).clamp(from + 1, FFT / 2);
            let e = (from..to).map(|i| (re[i] * re[i] + im[i] * im[i]).sqrt()).sum::<f64>() / (to - from) as f64;
            let seconds = HOP as f64 / self.rate;
            let k = if self.level[b] == 0.0 { 1.0 } else { seconds / 4.0 };
            self.level[b] += (e - self.level[b]) * k;
            *out = (4.0 * e / (self.level[b] + 1e-6)).ln_1p();
        }
        out
    }

    /// One look at the last seconds.
    fn look(&mut self) {
        let Some((beat, clear)) = self.estimate() else { return };
        // Half or double the held tempo is the same music counted otherwise.
        let beat = self.beat.map_or(beat, |held| octave(&held, beat, self.last));
        let known = self.beat.and_then(|held| same(&held, &beat, self.last));
        if clear < if known.is_some() { STILL_CLEAR } else { CLEAR } {
            self.unclear += 1;
            self.rival = None;
            if self.unclear >= LOSE || self.beat.is_none() { self.beat = None; self.lost = "no steady beat"; }
            return;
        }
        self.unclear = 0;
        if let Some(held) = self.beat && let Some(off) = known {
            let bpm = held.bpm + (beat.bpm - held.bpm) * 0.3;
            // Turn about now, not about a beat long ago.
            let phase = held.beats(self.last) + off * 0.3;
            self.beat = Some(Beat { bpm, at: self.last - phase * 60.0 / bpm });
            self.rival = None;
            return;
        }
        let times = match self.rival {
            Some((r, n)) if same(&r, &beat, self.last).is_some() => n + 1,
            _ => 1,
        };
        self.rival = Some((beat, times));
        // Letting go of a beat people move to needs more proof than finding one.
        if times >= if self.beat.is_some() { 2 * AGREE } else { AGREE } {
            self.beat = Some(beat);
            self.rival = None;
        }
    }

    /// The best tempo and phase in the window and how clear it is.
    fn estimate(&self) -> Option<(Beat, f64)> {
        let hz = self.hop_rate();
        let full = peaks(&self.full, hz);
        let bass = peaks(&self.bass, hz);
        let both: Vec<f64> = full.iter().zip(&bass).map(|(f, b)| f + b).collect();
        let auto = autocorrelation(&both, (4.2 * 60.0 / BPM.0 * hz) as usize);
        if auto.first().copied().unwrap_or(0.0) <= 1e-9 { return None; }
        let at = |lag: f64| {
            // The best within a hop: played music and rounding both wander.
            let i = lag.round() as usize;
            (i.saturating_sub(1)..=i + 1).filter_map(|j| auto.get(j)).fold(0.0f64, |a, b| a.max(*b)) / auto[0]
        };
        let (mut best, mut score, mut clear) = (0.0, 0.0, 0.0);
        let mut bpm = BPM.0;
        while bpm <= BPM.1 {
            let lag = 60.0 / bpm * hz;
            // A beat repeats after each of one to four of itself; one and a
            // half beats, say, only after every other of its multiples.
            let c = 0.3 * at(lag) + 0.25 * at(2.0 * lag) + 0.2 * at(3.0 * lag) + 0.25 * at(4.0 * lag);
            // People tap near 120 (within about an octave).
            let near = (-0.5 * ((bpm / 120.0f64).log2() / 0.9).powi(2)).exp();
            // Hold the tempo already found over its half and double.
            let hold = if self.beat.is_some_and(|b| (b.bpm / bpm - 1.0).abs() < 0.03) { 1.15 } else { 1.0 };
            let s = c * near * hold;
            if s > score { (best, score, clear) = (bpm, s, c); }
            bpm *= 1.005;
        }
        if best == 0.0 { return None; }
        // Fold the window at tempos close by: the right one piles the hits up
        // in one slot.
        let n = both.len();
        let mut top = (0.0, best, 0.0);
        for step in -20..=20 {
            let bpm = best * (1.0 + step as f64 * 0.001);
            let period = 60.0 / bpm * hz;
            let mut slots = [0.0; SLOTS];
            for i in 0..n {
                // Counted back from the newest hop, recent ones a bit heavier.
                let back = (n - 1 - i) as f64;
                let phase = (-back / period).rem_euclid(1.0) * SLOTS as f64;
                let w = (-back / (hz * WINDOW)).exp() * (bass[i] * 1.5 + full[i]);
                let (a, f) = (phase as usize % SLOTS, phase.fract());
                slots[a] += w * (1.0 - f);
                slots[(a + 1) % SLOTS] += w * f;
            }
            let smooth = |i: usize| [0.25, 0.7, 1.0, 0.7, 0.25].iter().enumerate().map(|(k, w)| w * slots[(i + SLOTS + k - 2) % SLOTS]).sum::<f64>();
            for i in 0..SLOTS {
                let v = smooth(i);
                if v > top.0 {
                    let (l, r) = (smooth((i + SLOTS - 1) % SLOTS), smooth((i + 1) % SLOTS));
                    let bend = l - 2.0 * v + r;
                    let part = if bend < -1e-12 { (0.5 * (l - r) / bend).clamp(-0.5, 0.5) } else { 0.0 };
                    top = (v, bpm, (i as f64 + part) / SLOTS as f64);
                }
            }
        }
        let (_, bpm, phase) = top;
        Some((Beat { bpm, at: self.last + phase * 60.0 / bpm }, clear))
    }
}

/// `b` counted as `held` is, when it goes at about half or double its tempo.
fn octave(held: &Beat, b: Beat, now: f64) -> Beat {
    let near = |k: f64| (b.bpm * k / held.bpm - 1.0).abs() < 0.03;
    if near(2.0) { return Beat { bpm: b.bpm * 2.0, at: b.at }; }
    if !near(0.5) { return b; }
    // Every other of its beats is one of ours: the ones nearest to them.
    let slow = Beat { bpm: b.bpm * 0.5, at: b.at };
    let off = slow.beats(now) - held.beats(now);
    if (off - off.round()).abs() > 0.25 { Beat { at: slow.at + b.period(), ..slow } } else { slow }
}

/// How far `b` is ahead of `a` at `now` in beats, when they are the same beat.
fn same(a: &Beat, b: &Beat, now: f64) -> Option<f64> {
    if (a.bpm / b.bpm - 1.0).abs() > 0.03 { return None; }
    let off = b.beats(now) - a.beats(now);
    let off = off - off.round();
    (off.abs() < 0.15).then_some(off)
}

/// Onsets above their surroundings of half a second, with the same average
/// strength whatever the music.
fn peaks(v: &VecDeque<f64>, hz: f64) -> Vec<f64> {
    let v: Vec<f64> = v.iter().copied().collect();
    let half = (0.25 * hz) as usize;
    let mut sums = vec![0.0; v.len() + 1];
    for (i, x) in v.iter().enumerate() { sums[i + 1] = sums[i] + x; }
    let mut out: Vec<f64> = (0..v.len()).map(|i| {
        let (a, b) = (i.saturating_sub(half), (i + half + 1).min(v.len()));
        (v[i] - (sums[b] - sums[a]) / (b - a) as f64).max(0.0)
    }).collect();
    let rms = (out.iter().map(|x| x * x).sum::<f64>() / out.len().max(1) as f64).sqrt().max(1e-9);
    for x in &mut out { *x /= rms; }
    out
}

/// How well `v` matches itself `lag` later, per lag, around its mean.
fn autocorrelation(v: &[f64], lags: usize) -> Vec<f64> {
    let mean = v.iter().sum::<f64>() / v.len().max(1) as f64;
    let d: Vec<f64> = v.iter().map(|x| x - mean).collect();
    (0..lags.min(d.len() / 2)).map(|lag| d[lag..].iter().zip(&d).map(|(a, b)| a * b).sum::<f64>() / (d.len() - lag) as f64).collect()
}

/// In place, radix two.
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 { j ^= bit; bit >>= 1; }
        j |= bit;
        if i < j { re.swap(i, j); im.swap(i, j); }
    }
    let mut len = 2;
    while len <= n {
        let (wr, wi) = ((TAU / len as f64).cos(), -(TAU / len as f64).sin());
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0, 0.0);
            for k in start..start + len / 2 {
                let o = k + len / 2;
                let (r, i) = (re[o] * cr - im[o] * ci, re[o] * ci + im[o] * cr);
                (re[o], im[o]) = (re[k] - r, im[k] - i);
                re[k] += r;
                im[k] += i;
                (cr, ci) = (cr * wr - ci * wi, cr * wi + ci * wr);
            }
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const RATE: f64 = 48_000.0;

    /// Kick on the beat, snare on two and four, hats on the eighths and a
    /// pad under it: `seconds` of it at `bpm`, the first beat at `first`.
    fn song(bpm: f64, first: f64, seconds: f64) -> Vec<f32> {
        let mut noise = 1u32;
        let mut hiss = || { noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); noise as f64 / u32::MAX as f64 * 2.0 - 1.0 };
        (0..(seconds * RATE) as usize).map(|i| {
            let t = i as f64 / RATE;
            let b = (t - first) * bpm / 60.0;
            let mut s = 0.05 * ((TAU * 220.0 * t).sin() + (TAU * 277.0 * t).sin());
            if b >= 0.0 {
                let since = b.fract() * 60.0 / bpm;
                s += 0.6 * (-since * 18.0).exp() * (TAU * (50.0 * since + 2.5 * (1.0 - (-since * 40.0).exp()))).sin();
                if b as u64 % 2 == 1 { s += 0.3 * (-since * 25.0).exp() * hiss(); }
                let half = (b * 2.0).fract() * 30.0 / bpm;
                s += 0.12 * (-half * 60.0).exp() * hiss();
            }
            s as f32
        }).collect()
    }

    /// Plays `song` in packets that arrive up to 12 ms late.
    fn play(t: &mut Tracker, song: &[f32], from: f64) -> f64 {
        let mut now = from;
        for (i, c) in song.chunks(480).enumerate() {
            now += c.len() as f64 / RATE;
            t.push(now + (i * 7 % 13) as f64 * 0.001, c);
        }
        now
    }

    fn off(b: &Beat, now: f64, bpm: f64, first: f64) -> f64 {
        let d = b.beats(now) - (now - first) * bpm / 60.0;
        (d - d.round()) * 60.0 / bpm
    }

    #[test]
    fn it_finds_tempo_and_phase() {
        for (bpm, first) in [(84.0, 0.31), (100.0, 0.1), (128.0, 0.4), (174.0, 0.05)] {
            let mut t = Tracker::new(RATE);
            let now = play(&mut t, &song(bpm, first, 14.0), 0.0);
            let b = t.beat().unwrap_or_else(|| panic!("no beat at {bpm}"));
            let ms = off(&b, now, bpm, first) * 1000.0;
            println!("{bpm}: {:.2} bpm, {ms:.1} ms", b.bpm);
            assert!((b.bpm - bpm).abs() < 0.5, "{} for {bpm}", b.bpm);
            assert!(ms.abs() < 20.0, "{ms} ms off at {bpm}");
        }
    }

    #[test]
    fn a_new_song_takes_over_and_silence_ends_it() {
        let mut t = Tracker::new(RATE);
        let now = play(&mut t, &song(128.0, 0.0, 12.0), 0.0);
        let now2 = play(&mut t, &song(95.0, 0.2, 20.0), now);
        let b = t.beat().expect("the second song");
        assert!((b.bpm - 95.0).abs() < 0.5, "{}", b.bpm);
        assert!(off(&b, now2, 95.0, now + 0.2).abs() < 0.02);
        t.push(now2 + 1.0, &[]);
        assert_eq!(t.beat(), None, "paused music");
        play(&mut t, &vec![0.0; 48_000 * 3], now2 + 1.0);
        assert_eq!(t.beat(), None);
    }

    #[test]
    fn a_beat_keeps_its_octave_and_outlasts_a_break() {
        let held = Beat { bpm: 140.0, at: 1.0 };
        let half = octave(&held, Beat { bpm: 70.0, at: 1.0 + held.period() }, 9.0);
        assert!(same(&held, &half, 9.0).unwrap().abs() < 1e-6);
        let double = octave(&held, Beat { bpm: 280.0, at: 1.0 + held.period() / 2.0 }, 9.0);
        assert!(same(&held, &double, 9.0).unwrap().abs() < 1e-6);
        assert_eq!(octave(&held, Beat { bpm: 93.0, at: 0.0 }, 9.0).bpm, 93.0);
        // Eight seconds of only the pad, then the drums again.
        let mut t = Tracker::new(RATE);
        let now = play(&mut t, &song(120.0, 0.0, 14.0), 0.0);
        let mut s = song(120.0, 8.0, 14.0);
        for x in &mut s { *x += 1e-3; }
        let mut end = now;
        for c in s.chunks(480) {
            end += 0.01;
            t.push(end, c);
            assert!(t.beat().is_some(), "let go at {end}");
        }
        assert!(off(&t.beat().unwrap(), end, 120.0, 0.0).abs() < 0.02);
    }

    #[test]
    fn talk_and_noise_have_no_beat() {
        let mut t = Tracker::new(RATE);
        let mut noise = 7u32;
        // Bursts of noise at uneven moments, like someone talking.
        let mut s = vec![];
        while s.len() < 48_000 * 20 {
            noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let (n, gap) = (3_000 + noise as usize % 14_000, 1_000 + (noise >> 8) as usize % 17_000);
            for i in 0..n {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                s.push(((i as f64 / n as f64 * 3.1416).sin() * 0.3 * (noise as f64 / u32::MAX as f64 - 0.5)) as f32);
            }
            s.resize(s.len() + gap, 0.0);
        }
        let mut heard = 0;
        let mut now = 0.0;
        for c in s.chunks(480) {
            now += 0.01;
            t.push(now, c);
            heard += t.beat().is_some() as u32;
        }
        assert!(heard < 200, "a beat for {} s of 20", heard as f64 * 0.01);
    }
}
