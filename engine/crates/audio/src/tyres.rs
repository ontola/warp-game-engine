//! Rolling roar, rubber stick-slip, loose stones and spray.

use crate::dsp::{Biquad, Kind, Noise, OnePole, approach, smoothstep};
use std::f32::consts::TAU;

/// What the wheels are doing, summed over the wheels in contact.
#[derive(Clone, Copy, Debug, Default)]
pub struct TyreControls {
    /// Road speed (m/s).
    pub speed: f32,
    /// Sliding speed at the contact patches (m/s), summed.
    pub slip: f32,
    /// Fraction of wheels in contact, 0..1.
    pub contact: f32,
    /// Share of loose ground (gravel, loose, dirt, mud) vs. firm (asphalt).
    pub loose: f32,
    /// Share of grass and water.
    pub soft: f32,
    /// Water on the surface, 0 dry .. 1 soaked.
    pub wet: f32,
}

/// Tyres' level in the mix next to an engine whose leveler aims at 0.9:
/// rolling sits about 20 dB under full throttle, a slide about 15 dB.
pub const MIX_LEVEL: f32 = 0.25;

/// Two patches of rubber break traction at slightly different pitches.
/// Slow wandering load bends both notes, faster tread chatter splits them
/// apart. On loose ground they rattle lower and break up between grains.
struct Rubber {
    phase: [f32; 2],
    load: OnePole,
    chatter: OnePole,
    texture: Biquad,
    noise_scale: f32,
}

impl Rubber {
    fn new(sr: f32) -> Self {
        Self {
            phase: [0.0; 2],
            load: OnePole::new(8.0, sr),
            chatter: OnePole::new(130.0, sr),
            texture: Biquad::new(Kind::LowPass, 660., 0.8, sr),
            // Low-passed white noise loses power as the sample rate rises.
            noise_scale: (sr / 48_000.0).sqrt(),
        }
    }

    fn sample(&mut self, c: TyreControls, grain: f32, noise: &mut Noise, dt: f32) -> f32 {
        let load = (self.load.run(noise.white()) * self.noise_scale * 70.0).clamp(-2.0, 2.0);
        let chatter = (self.chatter.run(noise.white()) * self.noise_scale * 20.0).clamp(-2.0, 2.0);
        let strain = c.slip / (14.0 + c.slip);
        let pitch = (485.0 + 365.0 * strain + 6.5 * c.speed.min(48.0)) * (1.0 - 0.40 * c.loose);
        let flutter = (0.058 + 0.085 * c.loose) * chatter;
        let step = pitch.min(0.13 / dt) * dt;
        self.phase[0] = (self.phase[0] + step * (1.0 + 0.025 * load + flutter)).fract();
        self.phase[1] = (self.phase[1] + step * (1.095 - 0.027 * load - 0.7 * flutter)).fract();

        // A sharp release on each cycle adds an overtone. Opposing pitch
        // excursions and intermittent contact keep a long drift uneven.
        let (s, cos) = (TAU * self.phase[0]).sin_cos();
        let second = (TAU * self.phase[1]).sin();
        // High-frequency tread flex spreads the harmonics, especially when
        // contact patches alternate between grip and release.
        let scrape = (self.texture.run(noise.white()) * self.noise_scale * 9.0).clamp(-1.7, 1.7);
        let tone = s * (0.72 + 0.31 * scrape) + (0.37 + 0.52 * strain) * s * cos
            + 0.49 * second + 0.25 * scrape * second;
        let pressure = (1.0 + 0.13 * load + 0.12 * chatter) * (1.0 - c.loose * (0.67 - 0.68 * grain));
        tone * pressure * 0.30
    }
}

pub struct TyreVoice {
    sr: f32,
    target: TyreControls,
    c: TyreControls,
    noise: Noise,
    roar: Biquad,
    crunch: Biquad,
    gravel_lp: Biquad,
    stones: Biquad,
    crush: OnePole,
    rumble: OnePole,
    rubber: Rubber,
    splash: Biquad,
    body: OnePole,
    stone: f32,
    grain: f32,
}

impl TyreVoice {
    pub fn new(sr: f32, seed: u32) -> TyreVoice {
        TyreVoice {
            sr,
            target: TyreControls::default(),
            c: TyreControls::default(),
            noise: Noise::new(seed ^ 0x5157),
            roar: Biquad::new(Kind::LowPass, 300.0, 0.7, sr),
            crunch: Biquad::new(Kind::BandPass, 560.0, 1.0, sr),
            gravel_lp: Biquad::new(Kind::LowPass, 930.0, 0.7, sr),
            stones: Biquad::new(Kind::BandPass, 235.0, 1.3, sr),
            crush: OnePole::new(74.0, sr),
            rumble: OnePole::new(32.0, sr),
            rubber: Rubber::new(sr),
            splash: Biquad::new(Kind::BandPass, 750.0, 1.2, sr),
            body: OnePole::new(120.0, sr),
            stone: 0.0,
            grain: 0.0,
        }
    }

    pub fn set(&mut self, c: TyreControls) {
        self.target = c;
        // Start on the supplied surface, even when spawning mid-slide.
        if self.c.contact == 0.0 {
            self.c.loose = c.loose;
            self.c.soft = c.soft;
            self.c.wet = c.wet;
        }
    }

    pub fn render_add(&mut self, out: &mut [f32], gain: f32) {
        let dt = 1.0 / self.sr;
        self.roar.set(Kind::LowPass, 120.0 + self.c.speed * 9.0, 0.7, self.sr);
        for o in out.iter_mut() {
            let t = self.target;
            self.c.speed = approach(self.c.speed, t.speed.abs(), 0.03, dt);
            self.c.slip = approach(self.c.slip, t.slip, 0.03, dt);
            self.c.contact = approach(self.c.contact, t.contact, 0.02, dt);
            self.c.loose = approach(self.c.loose, t.loose, 0.05, dt);
            self.c.soft = approach(self.c.soft, t.soft, 0.05, dt);
            self.c.wet = approach(self.c.wet, t.wet, 0.05, dt);
            let c = self.c;
            let v = smoothstep(0.3, 40.0, c.speed);
            let w = self.noise.white();
            let firm = (1.0 - c.loose - c.soft).max(0.0);
            // Rolling: a low roar on every surface.
            let mut y = self.roar.run(w) * v * (0.6 + 0.6 * firm) * 1.6;
            // Slip sums all contact patches. Allow for ordinary cornering
            // at speed, but let a wheelspin start speak even at low speed.
            let onset = 1.6 + 0.10 * c.speed.min(40.0);
            let slide = smoothstep(onset, onset + 12.0, c.slip);
            // Tread compresses little clusters of gravel over a few ms.
            // Smooth the pressure *before* it modulates either the crunch
            // or the pitched rubber, so neither can jump on a new grain.
            let grit = c.loose * (1.0 - 0.75 * c.wet);
            let grains = grit * (c.speed * 5.0 + slide * 95.0).min(245.0);
            if self.noise.unit() < grains * dt {
                self.grain = (self.grain + 0.3 + 0.5 * self.noise.unit()).min(1.0);
            }
            self.grain *= (-dt / 0.006).exp();
            let grain = self.crush.run(self.grain);
            let crunch = self.crunch.run(w) * grain;
            // Larger stones roll under the tyre with a slower, lower thud.
            let rate = grit * (c.speed * 0.65 + slide * 10.0);
            if self.noise.unit() < rate * dt {
                self.stone = 0.45 + 0.55 * self.noise.unit();
            }
            self.stone *= (-dt / 0.022).exp();
            let rumble = self.stones.run(self.noise.white()) * self.rumble.run(self.stone);
            let motion = smoothstep(0.0, 12.0, c.speed).max(slide);
            y += self.gravel_lp.run(crunch + 0.85 * rumble) * (0.18 + 0.82 * motion);
            let rubber = slide * (1.0 - c.soft) * (1.0 - 0.65 * c.wet);
            if rubber > 0.0 {
                let speed_gain = 0.48 + 0.52 * smoothstep(0.0, 18.0, c.speed);
                y += self.rubber.sample(c, grain, &mut self.noise, dt) * rubber * speed_gain;
            }
            // Grass swish, water splash.
            y += self.splash.run(w) * (c.soft * 0.34 + c.wet * 0.22) * (v + 0.36 * slide);
            // The body: thumps of the road through the shell.
            y += self.body.run(w) * v * 0.6;
            *o += y * c.contact * gain;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{rms, spectrum};

    fn render(c: TyreControls, sr: f32) -> Vec<f32> {
        let mut voice = TyreVoice::new(sr, 7);
        voice.set(c);
        let mut out = vec![0.0; sr as usize];
        for block in out.chunks_mut(240) {
            voice.render_add(block, MIX_LEVEL);
        }
        out.split_off(out.len() / 2)
    }

    // Fraction of power in a band, averaged over a sustained skid. A
    // single-bin pitch test would reward a stationary oscillator.
    fn fraction(x: &[f32], sr: f32, low: f32, high: f32) -> f32 {
        const N: usize = 4096;
        let mut total = 0.0;
        let mut band = 0.0;
        for block in x.chunks_exact(N) {
            for (i, mag) in spectrum(block, N).into_iter().enumerate() {
                let hz = i as f32 * sr / N as f32;
                total += mag * mag;
                if (low..high).contains(&hz) { band += mag * mag; }
            }
        }
        band / total
    }

    #[test]
    fn asphalt_squeals_and_gravel_scrubs_lower() {
        for sr in [44_100.0, 48_000.0, 96_000.0] {
            let drift = TyreControls { speed: 20.0, slip: 24.0, contact: 1.0, ..Default::default() };
            let asphalt = render(drift, sr);
            let gravel = render(TyreControls { loose: 1.0, ..drift }, sr);
            let wet = render(TyreControls { wet: 1.0, ..drift }, sr);
            let squeal = |x: &[f32]| fraction(x, sr, 680.0, 1120.0);
            assert!(squeal(&asphalt) > 0.65, "asphalt lost its pitch at {sr}");
            assert!(squeal(&gravel) < 0.25, "gravel squeals like asphalt at {sr}");
            assert!(fraction(&gravel, sr, 330.0, 650.0) > 0.42, "missing gravel scrub at {sr}");
            assert!(fraction(&asphalt, sr, 3000.0, sr) < 0.01, "broadband hiss at {sr}");
            assert!(rms(&wet) < rms(&asphalt) * 0.7);
            assert!(asphalt.iter().chain(&gravel).all(|s| s.abs() < 0.4));
        }
    }

    #[test]
    fn gravel_crunch_has_soft_attacks_while_rolling_and_sliding() {
        // A single hard jump at the start of a grain can be audible even
        // when the whole clip has very little treble. Check the steepest
        // sample step at a common time scale as well as sustained power.
        for sr in [44_100.0, 48_000.0, 96_000.0] {
            let gravel = TyreControls { speed: 12.0, slip: 0.3, contact: 1.0, loose: 1.0, ..Default::default() };
            let rolling = render(gravel, sr);
            let sliding = render(TyreControls { speed: 20.0, slip: 24.0, ..gravel }, sr);
            let steepest = |x: &[f32]| {
                x.windows(2).map(|p| (p[1] - p[0]).abs()).fold(0., f32::max) * sr / 48_000.
            };
            assert!(steepest(&rolling) < 0.009, "sharp gravel tick at {sr}");
            assert!(steepest(&sliding) < 0.032, "discontinuous rubber pressure at {sr}");
            assert!(fraction(&rolling, sr, 1800., sr) < 0.015, "gravel hiss at {sr}");
            assert!(fraction(&rolling, sr, 300., 1000.) > 0.30, "missing gravel crunch at {sr}");
        }
    }

    #[test]
    fn skid_follows_slip_speed_and_contact() {
        let sr = 48_000.0;
        let tyres = |speed, slip, contact| render(TyreControls { speed, slip, contact, ..Default::default() }, sr);
        let rolling = tyres(20.0, 0.0, 1.0);
        let scrub = tyres(20.0, 10.0, 1.0);
        let drift = tyres(20.0, 24.0, 1.0);
        assert_eq!(rolling, tyres(20.0, 2.0, 1.0), "ordinary cornering");
        assert!(rms(&rolling) * 1.5 < rms(&scrub) && rms(&scrub) * 1.35 < rms(&drift));
        let fast = tyres(38.0, 24.0, 1.0);
        let slow = tyres(8.0, 24.0, 1.0);
        assert!(fraction(&fast, sr, 900.0, 1200.0) > 3.0 * fraction(&slow, sr, 900.0, 1200.0));
        assert_eq!(rms(&tyres(20.0, 24.0, 0.0)), 0.0, "airborne");
        assert_eq!(rms(&tyres(0.0, 0.0, 1.0)), 0.0, "parked");
    }
}
