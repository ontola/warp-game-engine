//! Engines computed as moving gas, by Glasspack's core (`vendor/glasspack`):
//! cylinders, valves, headers, mufflers and tailpipe are integrated at 96 kHz
//! and the sound is what leaves them. The best sounding model here and about
//! a tenth of a processor core per car, so for the cars people listen to.
//!
//! The game's physics turns the crank. This adds what physics leaves out:
//! idle air, the fuel cut on the overrun and how limiter and shifts cut.

use crate::dsp::smoothstep;
use crate::engine::Controls;
use glasspack::{Drive, Engine, Recipe};
use serde::{Deserialize, Serialize};

/// Warp's own engines, in Glasspack's format. `audio`'s ignored test
/// `measure_own_engines` prints their `levels` after a change.
const OWN: &[(&str, &str)] = &[("inline-5", include_str!("engines/inline-5.json")), ("inline-5-rally", include_str!("engines/inline-5-rally.json"))];

/// Which engine a car has.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GasEngine {
    /// An engine of Glasspack (`vendor/glasspack/cars`) or of Warp
    /// (`src/engines`), by file name.
    pub gas: String,
    /// Where the car's own limiter cuts (rpm); the engine's redline if absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redline: Option<f32>,
    /// Level standing still (closed throttle, low revs) against driving.
    /// Glasspack evens out idle and full throttle to some 6 to 10 dB apart,
    /// as a recording would; from a chase camera that idles too loud.
    #[serde(default = "idle_gain")]
    pub idle_gain: f32,
    /// Level beside the game's other sounds. Peaks bend towards full scale.
    #[serde(default = "gain")]
    pub gain: f32,
}

fn idle_gain() -> f32 { 0.5 }
fn gain() -> f32 { 1.0 }

/// An engine by name.
fn recipe(id: &str) -> Option<Recipe> {
    match OWN.iter().find(|(name, _)| *name == id) {
        Some((_, text)) => Some(Recipe::parse(text).unwrap_or_else(|e| panic!("engine {id}: {e}"))),
        None => Recipe::named(id),
    }
}

/// Every engine name.
pub fn names() -> impl Iterator<Item = &'static str> { OWN.iter().map(|o| o.0).chain(glasspack::names()) }

impl GasEngine {
    pub fn validate(&self) -> Result<(), String> {
        if !names().any(|n| n == self.gas) {
            return Err(format!("no gas engine '{}' (there are: {})", self.gas, names().collect::<Vec<_>>().join(", ")));
        }
        if !(0.0..=1.0).contains(&self.idle_gain) { return Err(format!("idle_gain is {}, it must be from 0 to 1", self.idle_gain)); }
        if !(0.0..=16.0).contains(&self.gain) { return Err(format!("gain is {}, it must be from 0 to 16", self.gain)); }
        match self.redline {
            Some(r) if !(2000.0..=20_000.0).contains(&r) => Err(format!("redline is {r}, it must be from 2000 to 20000 rpm")),
            _ => Ok(()),
        }
    }
}

/// Samples per step of the engine management. Fixed, so the sound does not
/// depend on the caller's block size.
const STEP: usize = 128;
/// A new voice fades in while its cold pipes fill and its level settles.
const FADE_IN: f32 = 0.12;
/// Below this crank speed (rpm) an engine that is off is silent.
const STILL: f32 = 80.0;

pub(crate) struct GasVoice {
    engine: Engine,
    recipe: Recipe,
    redline: f32,
    idle_gain: f32,
    gain: f32,
    /// Level at the end of the previous step.
    level: f32,
    /// The core's rate: it runs at 44.1 or 48 kHz only.
    rate: f32,
    /// Core samples per output sample.
    ratio: f32,
    /// The last three samples of the previous step, then this step's.
    buf: [f32; STEP + 3],
    /// Read position in `buf`, between samples 1 and 2 at 1.0.
    pos: f32,
    rpm: f32,
    started: bool,
    age: f32,
    air: f32,
    /// How long and hard the engine pulled: only then it crackles.
    worked: f32,
    coast: f32,
    beat: f32,
}

impl GasVoice {
    /// None for a name [`GasEngine::validate`] refuses.
    pub(crate) fn new(which: &GasEngine, sr: f32, seed: u32) -> Option<GasVoice> {
        let recipe = recipe(&which.gas)?;
        let rate = if sr == 44_100.0 { 44_100 } else { 48_000 };
        Some(GasVoice {
            engine: Engine::new(&recipe, rate, seed)?,
            redline: which.redline.unwrap_or(recipe.redline_rpm),
            recipe,
            idle_gain: which.idle_gain,
            gain: which.gain,
            level: 0.0,
            rate: rate as f32,
            ratio: rate as f32 / sr,
            buf: [0.0; STEP + 3],
            pos: (STEP + 1) as f32,
            rpm: 0.0,
            started: false,
            age: 0.0,
            air: 0.02,
            worked: 0.0,
            coast: 0.0,
            beat: 0.0,
        })
    }

    /// Add this voice into `out`, `gain` times.
    pub(crate) fn render_add(&mut self, out: &mut [f32], gain: f32, c: Controls) {
        for o in out {
            if self.pos >= (STEP + 1) as f32 {
                self.pos -= STEP as f32;
                self.buf.copy_within(STEP.., 0);
                self.step(c);
            }
            let k = self.pos as usize;
            let t = self.pos - k as f32;
            *o += gain * if t == 0.0 { self.buf[k] } else { cubic(&self.buf[k - 1..k + 3], t) };
            self.pos += self.ratio;
        }
    }

    /// The next `STEP` samples. After Glasspack's `follow` (web/player.js),
    /// with the limiter and the shifts as Warp's cars report them.
    fn step(&mut self, c: Controls) {
        let (r, dt, idle) = (&self.recipe, STEP as f32 / self.rate, self.recipe.idle_rpm);
        let on = c.rpm > 200.0;
        if !on && self.rpm < STILL {
            self.buf[3..].fill(0.0);
            (self.rpm, self.started) = (0.0, false);
            return;
        }
        if !self.started {
            (self.started, self.age, self.rpm, self.level) = (true, 0.0, c.rpm, 0.0);
        } else if on {
            self.rpm += (c.rpm.max(idle * 0.6) - self.rpm) * (1.0 - (-dt / 0.018).exp());
        } else {
            // Switched off: friction stops the crank.
            self.rpm = (self.rpm - idle.max(self.rpm) * dt / 0.6).max(0.0);
        }
        self.age += dt;

        let rpm = self.rpm;
        // In reverse some games hold the throttle on the brake pedal; the
        // torque still tells.
        let mut throttle = c.throttle.max(c.load).clamp(0.0, 1.0);
        let (mut spark, mut fuel) = (1.0, on);
        let (mut dropped, mut unburnt) = (0.0, false);
        self.worked = if throttle > 0.6 && rpm > 0.55 * self.redline { (self.worked + dt * 2.0).min(1.0) } else { (self.worked - dt / 4.0).max(0.0) };
        self.coast = if throttle < 0.03 && rpm > idle * 1.6 { self.coast + dt } else { 0.0 };
        if rpm > 0.985 * self.redline && throttle > 0.3 {
            // The limiter flutters by itself, however the game cuts.
            self.beat = (self.beat + dt) % 0.09;
            if self.beat < 0.055 { (dropped, spark) = (r.limiter_share, r.limiter_spark); }
        } else if c.cut {
            // A gear change: the driver lifts and the engine pumps air.
            (throttle, fuel) = (0.0, false);
        }
        if self.coast > 0.12 {
            if self.coast < r.crackle_seconds * self.worked {
                throttle = throttle.max(r.crackle_throttle);
                (dropped, unburnt, spark) = (r.crackle_share, true, spark * r.crackle_spark);
            } else {
                fuel = false;
            }
        }
        if rpm < idle * 1.4 {
            // Idle air: what it takes to make a tenth of the engine's torque,
            // which is what turning itself over needs.
            if throttle < 0.03 && self.age > 0.3 { self.air = (self.air + (0.1 - self.engine.torque()) * dt * 0.06).clamp(0.002, 0.15); }
            throttle = throttle.max(self.air);
        }
        if !on { spark = 0.0; }
        self.engine.cut(dropped, unburnt);
        let out = &mut self.buf[3..];
        self.engine.render(out, Drive { rpm, throttle, spark, fuel });
        // Full level from 60 % throttle. Revs alone, on the overrun, bring it
        // less than half way: lifting off should not sound louder than pulling.
        let driving = smoothstep(0.0, 0.6, c.throttle.max(c.load)).max(0.4 * smoothstep(1.2 * idle, 3.0 * idle, rpm));
        let want = (self.idle_gain + (1.0 - self.idle_gain) * driving) * (self.age / FADE_IN).min(1.0);
        let next = self.level + (want - self.level) * (dt / 0.03).min(1.0);
        for (i, s) in out.iter_mut().enumerate() { *s = bend(*s * self.gain * (self.level + (next - self.level) * i as f32 / STEP as f32)); }
        self.level = next;
    }
}

/// Exact below 0.6, then bending towards 1.
fn bend(x: f32) -> f32 {
    let over = (x.abs() - 0.6) / 0.4;
    if over <= 0.0 { x } else { (0.6 + 0.4 * over / (1.0 + over)).copysign(x) }
}

/// Between `p[1]` and `p[2]` (Catmull-Rom).
fn cubic(p: &[f32], t: f32) -> f32 {
    p[1] + 0.5 * t * (p[2] - p[0] + t * (2.0 * p[0] - 5.0 * p[1] + 4.0 * p[2] - p[3] + t * (3.0 * (p[1] - p[2]) + p[3] - p[0])))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{rms, spectrum};

    const SR: f32 = 48_000.0;

    fn voice(id: &str, sr: f32) -> GasVoice { GasVoice::new(&GasEngine { gas: id.into(), redline: None, idle_gain: idle_gain(), gain: 1.0 }, sr, 7).unwrap() }

    fn play(v: &mut GasVoice, sr: f32, secs: f32, block: usize, c: Controls) -> Vec<f32> {
        let mut out = vec![0.0; (sr * secs) as usize];
        for b in out.chunks_mut(block) { v.render_add(b, 1.0, c); }
        out
    }

    fn driving(rpm: f32, throttle: f32) -> Controls { Controls { rpm, throttle, load: throttle * 0.9, gear: 3, speed: 20.0, cut: false } }

    #[test]
    #[ignore = "a tool: prints the levels for src/engines/*.json"]
    fn measure_own_engines() {
        for (id, text) in OWN {
            // A file that has no levels yet still needs a place for them.
            let mut car: serde_json::Value = serde_json::from_str(text).unwrap();
            for rate in ["44100", "48000"] { car["levels"][rate] = serde_json::json!({"exhaust": 1, "intake": 1, "block": 1, "air": 1, "torque": 1}); }
            let r = Recipe::parse(&car.to_string()).unwrap();
            for rate in [44_100, 48_000] {
                let [exhaust, intake, block, air, torque] = r.measure(rate).unwrap();
                println!("{id} \"{rate}\": {{ \"exhaust\": {exhaust}, \"intake\": {intake}, \"block\": {block}, \"air\": {air}, \"torque\": {torque} }}");
            }
        }
    }

    #[test]
    fn stored_levels_of_own_engines_are_measured() {
        for (id, text) in OWN {
            let (r, car) = (recipe(id).unwrap(), serde_json::from_str::<serde_json::Value>(text).unwrap());
            for (m, name) in r.measure(48_000).unwrap().iter().zip(["exhaust", "intake", "block", "air", "torque"]) {
                let stored = car["levels"]["48000"][name].as_f64().unwrap() as f32;
                assert!((m / stored - 1.0).abs() < 1e-3, "{id} {name}: {m}, stored {stored}");
            }
        }
    }

    #[test]
    fn block_size_changes_nothing_and_other_device_rates_keep_the_pitch() {
        let c = driving(3000.0, 1.0);
        let whole = play(&mut voice("inline-4", SR), SR, 0.5, 480, c);
        assert_eq!(whole, play(&mut voice("inline-4", SR), SR, 0.5, 64, c));
        assert!(whole.iter().all(|s| s.is_finite() && s.abs() <= 1.0) && rms(&whole) > 0.01);
        for sr in [44_100.0, 96_000.0, 192_000.0] {
            let x = play(&mut voice("inline-4", sr), sr, 1.5, 512, c);
            let n = if sr > 100_000.0 { 131_072 } else if sr > 50_000.0 { 65_536 } else { 32_768 };
            let s = spectrum(&x[x.len() - n..], n);
            let at = |hz: f32| { let k = (hz * n as f32 / sr).round() as usize; s[k - 1..=k + 1].iter().fold(0.0f32, |m, v| m.max(*v)) };
            // Two firings a turn at 3000 rpm.
            assert!(at(100.0) > 4.0 * at(85.0) && at(100.0) > 4.0 * at(115.0), "{sr} Hz");
        }
    }

    #[test]
    fn idles_quieter_than_it_pulls_and_goes_silent_when_switched_off() {
        for id in ["inline-4", "boxer-4", "inline-5", "inline-6", "v6-sport", "v8"] {
            let mut v = voice(id, SR);
            let (idle, fast) = (v.recipe.idle_rpm, v.redline * 0.7);
            let still = play(&mut v, SR, 1.5, 480, driving(idle, 0.0));
            // Over some of the rev range: pipes resonate, so one speed can be quiet.
            let pull: Vec<f32> = [0.7, 0.9].iter().flat_map(|part| play(&mut v, SR, 1.0, 480, driving(fast * part / 0.7, 1.0))).collect();
            let (a, b) = (rms(&still[48_000..]), rms(&pull[24_000..]));
            assert!(a > 1e-3 && b > 1.5 * a, "{id}: idle {a}, pull {b}");
            play(&mut v, SR, 2.0, 480, Controls::default());
            assert!(play(&mut v, SR, 0.1, 480, Controls::default()).iter().all(|s| *s == 0.0), "{id}: off");
        }
    }
}
