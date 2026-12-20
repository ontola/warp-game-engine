//! Per-seat turbine and ion exhaust. The callback never waits on the game.
use audio::Source;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Default)]
struct Load {
    seated: bool,
    alive: bool,
    speed: f32,
    power: f32,
    boost: bool,
}

#[derive(Default, Clone)]
pub(super) struct Cockpit(Arc<Mutex<[Load; 4]>>);

impl Cockpit {
    pub fn update(&self, race: &super::Race, pilots: &[usize]) {
        let mut loads = [Load::default(); 4];
        for (&i, load) in pilots.iter().zip(&mut loads) {
            let p = &race.pilots[i];
            let drive = race.drivers[i].input.drive;
            let alive = !p.crashed && !p.finished && p.recovery <= 0. && p.emp_time <= 0.;
            *load = Load {
                seated: true,
                alive,
                speed: (p.speed as f32 / 390.).clamp(0., 1.3),
                power: (drive.throttle * (1. - drive.brake)) as f32,
                boost: alive
                    && race.countdown <= 0.
                    && (p.boost > 0. || p.on_pad)
                    && drive.brake < 0.05,
            };
        }
        *self.0.lock().unwrap() = loads;
    }

    pub fn mixer(&self, rate: f32) -> Box<dyn Source> {
        Box::new(Mix {
            controls: self.clone(),
            loads: Default::default(),
            voices: std::array::from_fn(|i| Jet::new(i)),
            bank: Bank::new(),
            dt: rate.recip(),
        })
    }
}

struct Mix {
    controls: Cockpit,
    loads: [Load; 4],
    voices: [Jet; 4],
    bank: Bank,
    dt: f32,
}

use audio::sfx::{Clip, decode_wav};

struct Bank {
    fan: Clip,
    compressor: Clip,
    blades: Clip,
    exhaust: Clip,
    burner: Clip,
    ignition: Clip,
    vent: Clip,
}

impl Bank {
    fn new() -> Self {
        macro_rules! stem {
            ($name:literal) => {
                decode_wav(include_bytes!(concat!("../sounds/", $name, ".wav"))).expect($name)
            };
        }
        Self {
            fan: stem!("fan"),
            compressor: stem!("compressor"),
            blades: stem!("blades"),
            exhaust: stem!("exhaust"),
            burner: stem!("afterburner"),
            ignition: stem!("ignition"),
            vent: stem!("vent"),
        }
    }
}

// Fractional playback positions let the two shafts spool independently.
// Keep the read heads moving even when a layer is faded out.
struct Head(f64);

impl Head {
    fn read(&mut self, clip: &Clip, step: f32, repeat: bool) -> f32 {
        let data = &clip.0;
        let i = self.0 as usize;
        if i >= data.len() {
            return 0.;
        }
        let a = data[i];
        let b = data
            .get(i + 1)
            .copied()
            .unwrap_or(if repeat { data[0] } else { 0. });
        let sample = a + (b - a) * self.0.fract() as f32;
        self.0 += step as f64;
        if repeat && self.0 >= data.len() as f64 {
            self.0 -= data.len() as f64;
        }
        sample
    }
}

struct Jet {
    fan: Head,
    compressor: Head,
    blades: Head,
    exhaust: Head,
    side: Head,
    burner: Head,
    ignition: Head,
    vent: Head,
    gain: f32,
    speed: f32,
    spool: f32,
    power: f32,
    boost: f32,
    firing: bool,
    vent_gain: f32,
    duck: f32,
}

/// Level of everything that keeps running. Joep (20 December 2026): the jets
/// were a little too loud and the boost lacked punch.
const ENGINE: f32 = 0.66;

impl Jet {
    fn new(seat: usize) -> Self {
        let offset = seat as f64 * 48179.;
        Self {
            fan: Head(offset),
            compressor: Head(offset),
            blades: Head(offset),
            exhaust: Head(offset),
            side: Head(offset + 72039.),
            burner: Head(offset),
            ignition: Head(f64::INFINITY),
            vent: Head(f64::INFINITY),
            gain: 0.,
            speed: 0.,
            spool: 0.,
            power: 0.,
            boost: 0.,
            firing: false,
            vent_gain: 0.,
            duck: 0.,
        }
    }

    fn sample(&mut self, bank: &Bank, load: Load, dt: f32, tuning: f32) -> (f32, f32) {
        if load.boost != self.firing {
            if load.boost {
                self.ignition.0 = 0.;
                self.duck = 1.;
            } else if load.alive {
                self.vent.0 = 0.;
                self.vent_gain = self.boost;
            }
            self.firing = load.boost;
        }
        self.gain += (load.alive as u8 as f32 - self.gain) * dt * 55.;
        if !load.alive && self.gain < 0.0001 {
            self.boost = 0.;
            self.ignition.0 = f64::INFINITY;
            self.vent.0 = f64::INFINITY;
            return (0., 0.);
        }
        self.speed += (load.speed - self.speed) * dt * 9.;
        self.boost +=
            (load.boost as u8 as f32 - self.boost) * dt * if load.boost { 15. } else { 5. };
        let b = self.boost;
        let demand = load.power.max(b);
        self.power += (demand - self.power) * dt * 8.;
        self.spool += (demand - self.spool) * dt * if demand > self.spool { 1.85 } else { 0.9 };
        let v = self.speed;
        let p = self.power;
        let rpm = self.spool;
        let step = dt * audio::SAMPLE_RATE;
        let fan = self.fan.read(
            &bank.fan,
            step * tuning * (0.66 + 0.32 * rpm + 0.22 * v + 0.07 * b),
            true,
        );
        let whine = self.compressor.read(
            &bank.compressor,
            step * tuning * (0.52 + 0.51 * rpm + 0.23 * v + 0.16 * b),
            true,
        );
        // Blade passage climbs with shaft RPM and hangs in the air as the
        // engine winds down. Keep it audible over the afterburner.
        let blades = self.blades.read(
            &bank.blades,
            step * tuning * (0.50 + 0.53 * rpm + 0.21 * v + 0.1 * b),
            true,
        );
        let rush = step * (0.78 + 0.24 * v + 0.10 * p);
        let jet = self.exhaust.read(&bank.exhaust, rush, true);
        let width = self.side.read(&bank.exhaust, rush * 1.013, true);
        let burn = self
            .burner
            .read(&bank.burner, step * (0.89 + 0.17 * v), true);
        let blast = self.ignition.read(&bank.ignition, step * tuning, false);
        let vent = self.vent.read(&bank.vent, step * tuning, false) * self.vent_gain;
        // The engine steps back for a moment so the ignition hit stands out.
        self.duck -= self.duck * dt * 7.;
        let room = ENGINE * (1. - 0.6 * self.duck);
        let body = fan * (0.108 + 0.134 * rpm)
            + whine * (0.032 + 0.10 * rpm + 0.038 * p)
            + jet * (0.045 + 0.17 * p + 0.09 * v * v)
            + blades * (0.029 + 0.092 * rpm + 0.024 * v + 0.071 * b)
            + burn * 0.49 * b;
        let center = self.gain * (room * body + 0.80 * blast + 0.17 * vent);
        let spread = self.gain * room * width * (0.022 + 0.058 * p + 0.064 * v + 0.10 * b);
        (center, spread)
    }
}

impl Source for Mix {
    fn render(&mut self, out: &mut [f32], channels: usize) {
        if let Ok(loads) = self.controls.0.try_lock() {
            self.loads = *loads;
        }
        if app::sound::hushed() {
            out.fill(0.);
            return;
        }
        let seats = self.loads.iter().filter(|l| l.seated).count();
        let scale = 0.85 / (seats.max(1) as f32).sqrt();
        for frame in out.chunks_exact_mut(channels) {
            let mut left = 0.;
            let mut right = 0.;
            for (i, jet) in self.voices.iter_mut().enumerate() {
                let (s, spread) =
                    jet.sample(&self.bank, self.loads[i], self.dt, 1. + i as f32 * 0.017);
                let pan = if seats <= 1 {
                    0.
                } else if i % 2 == 0 {
                    -0.33
                } else {
                    0.33
                };
                left += s * (1. - pan) + spread;
                right += s * (1. + pan) - spread;
            }
            let limit = |x: f32| (x * scale).tanh() * 0.9;
            frame.fill(limit((left + right) * 0.5));
            if channels >= 2 {
                frame[0] = limit(left);
                frame[1] = limit(right);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_screen_and_pause() {
        let cockpit = Cockpit::default();
        let mut mix = cockpit.mixer(44100.);
        let mut race = super::super::Race::new(35, "normal", "city", 4, 3);
        race.countdown = 0.;
        for p in &mut race.pilots {
            p.speed = 390.;
            p.on_pad = true;
        }
        cockpit.update(&race, &[0, 1, 2, 3]);
        let mut out = vec![0.; 44100];
        mix.render(&mut out, 2);
        assert!(out.chunks_exact(2).any(|s| (s[0] - s[1]).abs() > 0.05));
        assert!(out.iter().all(|x| x.abs() < 0.9));
        cockpit.update(&race, &[]);
        mix.render(&mut out, 1);
        assert!(out[22050..].iter().all(|&x| x == 0.));
    }

    #[test]
    fn flyby_preview() {
        let Some(file) = std::env::var_os("SPACERACER_AUDIO_PREVIEW") else {
            return;
        };
        let cockpit = Cockpit::default();
        let mut mix = cockpit.mixer(48000.);
        let mut race = super::super::Race::new(35, "normal", "city", 1, 3);
        race.countdown = 0.;
        let mut out = vec![0.; 48000 * 2 * 10];
        for (i, buf) in out.chunks_exact_mut(800).enumerate() {
            let t = i as f64 / 120.;
            race.pilots[0].speed = ((t - 1.) * 84.).clamp(0., 300.)
                + ((t - 5.) * 145.).clamp(0., 115.)
                - ((t - 7.) * 135.).max(0.);
            race.drivers[0].input.drive.throttle = if (1.0..7.0).contains(&t) { 1. } else { 0. };
            race.pilots[0].boost = if (5.0..6.6).contains(&t) { 1. } else { 0. };
            cockpit.update(&race, if t < 9.6 { &[0] } else { &[] });
            mix.render(buf, 2);
        }
        audio::analysis::write_wav(file.as_ref(), 48000, 2, &out).unwrap();
    }

    #[test]
    fn thrust_boost_and_shutdown() {
        let cockpit = Cockpit::default();
        let mut mix = cockpit.mixer(48000.);
        let mut race = super::super::Race::new(35, "normal", "city", 1, 3);
        race.countdown = 0.;
        let mut take = |race: &super::super::Race| {
            cockpit.update(race, &[0]);
            let mut out = vec![0.; 48000];
            mix.render(&mut out, 2);
            assert!(out.iter().all(|x| x.abs() <= 0.9));
            (out[24000..].iter().map(|x| x * x).sum::<f32>() / 24000.).sqrt()
        };
        let idle = take(&race);
        race.pilots[0].speed = 290.;
        race.drivers[0].input.drive.throttle = 1.;
        let drive = take(&race);
        race.pilots[0].boost = 1.;
        let boost = take(&race);
        eprintln!("RMS idle {idle}, drive {drive}, boost {boost}");
        assert!(idle > 0.005 && drive > idle * 1.5 && boost > drive * 1.2);
        race.pilots[0].emp_time = 1.;
        assert_eq!(take(&race), 0.);
    }
}
