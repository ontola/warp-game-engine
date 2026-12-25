//! Every ship's turbine and boost. The players' own ships play in front, the
//! others from where they are around the nearest cockpit, with Doppler. The
//! callback never waits on the game.
use audio::Source;
use audio::sfx::{Clip, Play, decode_wav, surround};
use audio::synth::spatial::{Layout, MAX_SPEAKERS};
use spaceracer::{handling::DT, race::MAX_RACERS};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Default)]
struct Load {
    /// Which cockpit on this TV flies it.
    seat: Option<usize>,
    /// Another racer: where it is for the nearest cockpit.
    place: Option<Play>,
    alive: bool,
    speed: f32,
    power: f32,
    boost: bool,
}

type Loads = [Load; MAX_RACERS];

#[derive(Default)]
pub(super) struct Cockpit {
    loads: Arc<Mutex<Loads>>,
    /// Per ship: tick, distance to the nearest cockpit, closing speed (m/s).
    near: [Option<(u64, f32, f32)>; MAX_RACERS],
}

/// The boost shows (jets.rs: lightning and the long flame) and sounds.
pub(super) fn boosting(race: &super::Race, i: usize) -> bool {
    let p = &race.pilots[i];
    (p.boost > 0. || p.on_pad)
        && race.countdown <= 0.
        && !p.airborne
        && !p.crashed
        && p.recovery <= 0.
        && p.emp_time <= 0.
        && race.drivers[i].input.drive.brake < 0.05
}

/// Within this many metres another ship is at full level.
const NEAR: f32 = 38.;

impl Cockpit {
    pub fn update(&mut self, race: &super::Race, seats: &[usize]) {
        let mut loads = Loads::default();
        let ears: Vec<_> = seats.iter().map(|&i| super::race_audio::ear(race, i)).collect();
        for (i, (p, load)) in race.pilots.iter().zip(&mut loads).enumerate() {
            if seats.is_empty() {
                self.near[i] = None;
                continue;
            }
            let seat = seats.iter().position(|&s| s == i);
            let drive = race.drivers[i].input.drive;
            let alive = !p.crashed && !p.finished && p.recovery <= 0. && p.emp_time <= 0.;
            *load = Load {
                seat,
                place: seat.is_none().then(|| {
                    let at = race.pose(i).origin.to_array();
                    let mut play = surround(at, &ears, NEAR);
                    play.pitch = self.doppler(i, race.tick, at, &ears);
                    play
                }),
                alive,
                speed: (p.speed as f32 / 390.).clamp(0., 1.3),
                power: (drive.throttle * (1. - drive.brake)) as f32,
                boost: alive && boosting(race, i),
            };
        }
        *self.loads.lock().unwrap() = loads;
    }

    /// Pitch from how fast ship `i` closes in on the nearest cockpit.
    fn doppler(&mut self, i: usize, tick: u64, at: [f32; 3], ears: &[audio::synth::spatial::Ear]) -> f32 {
        let d = ears
            .iter()
            .map(|e| glam::Vec3::from(at).distance(e.pos.into()))
            .fold(f32::INFINITY, f32::min);
        let closing = match self.near[i] {
            Some((t, _, v)) if t == tick => v,
            Some((t, was, v)) if tick > t => {
                let now = (was - d) / ((tick - t) as f32 * DT as f32);
                // A respawn or another nearest cockpit is a jump, not a speed.
                if now.abs() > 700. { v } else { v + (now.clamp(-110., 110.) - v) * 0.12 }
            }
            _ => 0.,
        };
        self.near[i] = Some((tick, d, closing));
        343. / (343. - closing)
    }

    pub fn mixer(&self, rate: f32) -> Box<dyn Source> {
        Box::new(Mix {
            controls: self.loads.clone(),
            loads: Default::default(),
            voices: std::array::from_fn(Jet::new),
            bank: Bank::new(),
            dt: rate.recip(),
            layout: (2, Layout::stereo()),
        })
    }
}

struct Mix {
    controls: Arc<Mutex<Loads>>,
    loads: Loads,
    voices: [Jet; MAX_RACERS],
    bank: Bank,
    dt: f32,
    /// The speakers of the output, by its channel count.
    layout: (usize, Layout),
}

struct Bank {
    fan: Clip,
    compressor: Clip,
    blades: Clip,
    exhaust: Clip,
    arc: Clip,
    roar: Clip,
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
            arc: stem!("boost-arc"),
            roar: stem!("boost-roar"),
        }
    }
}

// Fractional playback positions let the two shafts spool independently.
// Keep the read heads moving even when a layer is faded out.
struct Head(f64);

impl Head {
    fn read(&mut self, clip: &Clip, step: f32) -> f32 {
        let data = &clip.0;
        let i = self.0 as usize % data.len();
        let (a, b) = (data[i], data[(i + 1) % data.len()]);
        let sample = a + (b - a) * self.0.fract() as f32;
        self.0 = (self.0 + step as f64) % data.len() as f64;
        sample
    }
}

struct Jet {
    fan: Head,
    compressor: Head,
    blades: Head,
    exhaust: Head,
    side: Head,
    arc: Head,
    roar: Head,
    roar_side: Head,
    gain: f32,
    speed: f32,
    spool: f32,
    power: f32,
    boost: f32,
    /// 1 as a boost starts, falling with the first big lightning strikes.
    strike: f32,
    firing: bool,
    /// Where another ship is: gains per speaker, gliding, and its low-pass.
    around: [f32; MAX_SPEAKERS],
    lowpass: f32,
}

/// Level of everything that keeps running. Joep (20 December 2026): the jets
/// were a little too loud; on the 25th the engine still was.
const ENGINE: f32 = 0.52;
/// The boost on top: a steady roar and electricity for as long as it shows,
/// without a hit at the start (Joep, 25 December 2026: "too boomy, as if
/// there is a kick, and too short").
const ROAR: f32 = 0.66;
const ARC: f32 = 0.50;
/// Other ships against your own.
const OTHERS: f32 = 1.2;

impl Jet {
    fn new(ship: usize) -> Self {
        let offset = ship as f64 * 48179.;
        Self {
            fan: Head(offset),
            compressor: Head(offset),
            blades: Head(offset),
            exhaust: Head(offset),
            side: Head(offset + 72039.),
            arc: Head(offset),
            roar: Head(offset),
            roar_side: Head(offset + 61403.),
            gain: 0.,
            speed: 0.,
            spool: 0.,
            power: 0.,
            boost: 0.,
            strike: 0.,
            firing: false,
            around: [0.; MAX_SPEAKERS],
            lowpass: 0.,
        }
    }

    /// The ship itself, and what makes it wide on its own TV.
    fn sample(&mut self, bank: &Bank, load: &Load, dt: f32, tuning: f32) -> (f32, f32) {
        if load.boost && !self.firing {
            self.strike = 1.;
        }
        self.firing = load.boost;
        self.gain += (load.alive as u8 as f32 - self.gain) * dt * 55.;
        if !load.alive && self.gain < 0.0001 {
            self.boost = 0.;
            return (0., 0.);
        }
        self.speed += (load.speed - self.speed) * dt * 9.;
        // In within a tenth of a second, out with the flame (boost_release).
        self.boost +=
            (load.boost as u8 as f32 - self.boost) * dt * if load.boost { 22. } else { 4.5 };
        self.strike -= self.strike * dt * 3.;
        let b = self.boost;
        let demand = load.power.max(b);
        self.power += (demand - self.power) * dt * 8.;
        self.spool += (demand - self.spool) * dt * if demand > self.spool { 1.85 } else { 0.9 };
        let v = self.speed;
        let p = self.power;
        let rpm = self.spool;
        let step = dt * audio::SAMPLE_RATE * load.place.map_or(1., |p| p.pitch);
        let fan = self
            .fan
            .read(&bank.fan, step * tuning * (0.66 + 0.32 * rpm + 0.22 * v + 0.07 * b));
        let whine = self.compressor.read(
            &bank.compressor,
            step * tuning * (0.52 + 0.51 * rpm + 0.23 * v + 0.16 * b),
        );
        // Blade passage climbs with shaft RPM and hangs in the air as the
        // engine winds down. Keep it audible over the boost.
        let blades = self.blades.read(
            &bank.blades,
            step * tuning * (0.50 + 0.53 * rpm + 0.21 * v + 0.1 * b),
        );
        let rush = step * (0.78 + 0.24 * v + 0.10 * p);
        let jet = self.exhaust.read(&bank.exhaust, rush);
        let width = self.side.read(&bank.exhaust, rush * 1.013);
        let body = fan * (0.108 + 0.134 * rpm)
            + whine * (0.032 + 0.10 * rpm + 0.038 * p)
            + jet * (0.045 + 0.17 * p + 0.09 * v * v)
            + blades * (0.029 + 0.092 * rpm + 0.024 * v + 0.071 * b);
        // The thrust builds up instead of falling away after a hit.
        let burn = step * tuning * (0.98 + 0.1 * v - 0.16 * self.strike);
        let roar = self.roar.read(&bank.roar, burn);
        let roar_side = self.roar_side.read(&bank.roar, burn * 0.991);
        let arc = self.arc.read(&bank.arc, step * tuning);
        let fire = b * (ROAR * roar + ARC * (0.6 + 0.4 * self.strike) * arc);
        let center = self.gain * (ENGINE * body + fire);
        let spread = self.gain
            * (ENGINE * width * (0.022 + 0.058 * p + 0.064 * v) + 0.4 * ROAR * b * roar_side);
        (center, spread)
    }
}

impl Source for Mix {
    fn render(&mut self, out: &mut [f32], channels: usize) {
        if let Ok(loads) = self.controls.try_lock() {
            self.loads = *loads;
        }
        if app::sound::hushed() {
            out.fill(0.);
            return;
        }
        if self.layout.0 != channels {
            self.layout = (channels, Layout::for_channels(channels));
        }
        let layout = &self.layout.1;
        let n = layout.channels();
        // Where every other ship plays, once per block; the gains glide.
        let mut aim = [[0.; MAX_SPEAKERS]; MAX_RACERS];
        let mut dull = [1.; MAX_RACERS];
        for ((load, aim), dull) in self.loads.iter().zip(&mut aim).zip(&mut dull) {
            let Some(p) = load.place else { continue };
            if n > 2 {
                layout.gains(p.azimuth.unwrap_or(0.), p.spread, 0., &mut aim[..n]);
            } else if n == 2 {
                (aim[1], aim[0]) = ((p.pan + 1.) * std::f32::consts::FRAC_PI_4).sin_cos();
            } else {
                aim[0] = 1.;
            }
            aim.iter_mut().for_each(|g| *g *= p.gain * OTHERS);
            *dull = 1. - (-std::f32::consts::TAU * p.lowpass_hz * self.dt).exp();
        }
        let glide = self.dt * 40.;
        let seats = self.loads.iter().filter(|l| l.seat.is_some()).count();
        let scale = 0.85 / (seats.max(1) as f32).sqrt();
        out.fill(0.);
        for frame in out.chunks_exact_mut(channels) {
            let mut bus = [0.; MAX_SPEAKERS];
            for (i, jet) in self.voices.iter_mut().enumerate() {
                let load = &self.loads[i];
                let (s, spread) = jet.sample(&self.bank, load, self.dt, 1. + i as f32 * 0.017);
                if load.place.is_some() {
                    jet.lowpass += (s - jet.lowpass) * dull[i];
                    for k in 0..n {
                        jet.around[k] += (aim[i][k] - jet.around[k]) * glide;
                        bus[k] += jet.lowpass * jet.around[k];
                    }
                    continue;
                }
                let pan = match load.seat {
                    Some(k) if seats > 1 => if k % 2 == 0 { -0.33 } else { 0.33 },
                    _ => 0.,
                };
                if n == 1 {
                    bus[0] += s;
                    continue;
                }
                bus[0] += s * (1. - pan) + spread;
                bus[1] += s * (1. + pan) - spread;
                // Your own exhaust streams away behind you: only its air
                // reaches the rear speakers, nothing the centre or subwoofer.
                for (k, speaker) in layout.speakers.iter().enumerate().skip(2) {
                    if !speaker.lfe && speaker.azimuth != 0. {
                        bus[k] += spread * -speaker.azimuth.signum();
                    }
                }
            }
            for (o, x) in frame.iter_mut().zip(&bus[..n]) {
                *o = (x * scale).tanh() * 0.9;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_screen_and_pause() {
        let mut cockpit = Cockpit::default();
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
        assert!(out.chunks_exact(2).any(|s| (s[0] - s[1]).abs() > 0.02));
        assert!(out.iter().all(|x| x.abs() < 0.9));
        cockpit.update(&race, &[]);
        mix.render(&mut out, 1);
        assert!(out[22050..].iter().all(|&x| x == 0.));
    }

    /// SPACERACER_AUDIO_PREVIEW=file.wav: 12 s to listen to. Throttle at 1 s,
    /// a boost at 4 s, and at 8 s a boosting rival overtakes on the right.
    /// SPACERACER_AUDIO_CHANNELS=6 for 5.1.
    #[test]
    fn flyby_preview() {
        let Some(file) = std::env::var_os("SPACERACER_AUDIO_PREVIEW") else {
            return;
        };
        let channels: usize = std::env::var("SPACERACER_AUDIO_CHANNELS")
            .map_or(2, |c| c.parse().unwrap());
        let mut cockpit = Cockpit::default();
        let mut mix = cockpit.mixer(48000.);
        let mut race = duel(14., -120.);
        let start = race.pilots[1].distance;
        let mut out = vec![0.; 48000 * channels * 12];
        for (i, buf) in out.chunks_exact_mut(400 * channels).enumerate() {
            let t = i as f64 / 120.;
            race.tick = 1 + i as u64;
            race.pilots[0].speed = ((t - 1.) * 100.).clamp(0., 300.);
            race.drivers[0].input.drive.throttle = if t > 1. { 1. } else { 0. };
            race.pilots[0].boost = if (4.0..5.25).contains(&t) { 1. } else { 0. };
            race.pilots[1].distance = start + (t - 6.).max(0.) * 60.;
            race.drivers[1].input.drive.throttle = 1.;
            cockpit.update(&race, &[0]);
            mix.render(buf, channels);
        }
        audio::analysis::write_wav(file.as_ref(), 48000, channels as u16, &out).unwrap();
    }

    #[test]
    fn thrust_boost_and_shutdown() {
        let mut cockpit = Cockpit::default();
        let mut mix = cockpit.mixer(48000.);
        let mut race = super::super::Race::new(35, "normal", "city", 1, 3);
        race.countdown = 0.;
        for p in &mut race.pilots[1..] {
            p.crashed = true;
        }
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

    fn levels(mix: &mut dyn Source, channels: usize) -> Vec<f32> {
        let mut out = vec![0.; 48000 * channels];
        mix.render(&mut out, channels);
        (0..channels)
            .map(|c| {
                let half = out.iter().skip(c).step_by(channels).skip(24000);
                (half.map(|x| x * x).sum::<f32>() / 24000.).sqrt()
            })
            .collect()
    }

    /// One player flat out; `rival` moves to the given offset (x right,
    /// z ahead of the player on the screen), the others are out.
    fn duel(x: f64, z: f64) -> super::super::Race {
        let mut race = super::super::Race::new(35, "normal", "city", 1, 3);
        race.countdown = 0.;
        for p in &mut race.pilots[1..] {
            p.crashed = true;
        }
        let me = race.pilots[0].clone();
        let rival = &mut race.pilots[1];
        rival.crashed = false;
        rival.distance = me.distance + z;
        rival.x = me.x + x;
        rival.speed = 300.;
        rival.on_pad = true;
        race
    }

    /// 5.1: L R C LFE Ls Rs. The old mix put the whole engine on the centre,
    /// the subwoofer and both rear speakers (a TV with six channels boomed).
    #[test]
    fn own_engine_leaves_the_subwoofer_and_centre_alone() {
        let mut cockpit = Cockpit::default();
        let mut mix = cockpit.mixer(48000.);
        let mut race = duel(0., 0.);
        race.pilots[1].crashed = true;
        race.pilots[0].speed = 390.;
        race.pilots[0].on_pad = true;
        cockpit.update(&race, &[0]);
        let l = levels(mix.as_mut(), 6);
        eprintln!("{l:?}");
        assert!(l[0] > 0.02 && l[2] == 0. && l[3] == 0. && l[4] < l[0] * 0.5, "{l:?}");
    }

    #[test]
    fn a_rival_is_heard_from_where_it_flies() {
        let heard = |x: f64, z: f64, channels: usize| {
            let mut cockpit = Cockpit::default();
            let mut mix = cockpit.mixer(48000.);
            let race = duel(x, z);
            cockpit.update(&race, &[0]);
            let all = levels(mix.as_mut(), channels);
            let mut alone = duel(x, z);
            alone.pilots[1].crashed = true;
            let mut cockpit = Cockpit::default();
            let mut mix = cockpit.mixer(48000.);
            cockpit.update(&alone, &[0]);
            let own = levels(mix.as_mut(), channels);
            all.iter().zip(own).map(|(a, b)| (a * a - b * b).max(0.).sqrt()).collect::<Vec<_>>()
        };
        let behind = heard(6., -25., 6);
        assert!(behind[4] + behind[5] > 3. * (behind[0] + behind[1]), "{behind:?}");
        let ahead = heard(0., 30., 6);
        assert!(ahead[2] > 3. * (ahead[4] + ahead[5]), "{ahead:?}");
        let right = heard(20., 0., 2);
        assert!(right[1] > 1.5 * right[0], "{right:?}");
        let far = heard(0., 200., 6);
        assert!(far[2] < ahead[2] * 0.4, "{far:?} against {ahead:?}");
    }

    #[test]
    fn a_ship_closing_in_sounds_higher() {
        let mut cockpit = Cockpit::default();
        let mut pitch = |step: f64| {
            let mut last = 1.;
            for k in 0..60 {
                let mut race = duel(5., 60. - step * k as f64);
                race.tick = 1000 + k;
                cockpit.update(&race, &[0]);
                last = cockpit.loads.lock().unwrap()[1].place.unwrap().pitch;
            }
            cockpit.near = Default::default();
            last
        };
        let (closing, leaving) = (pitch(0.5), pitch(-0.5));
        assert!(closing > 1.1 && leaving < 0.93, "{closing} {leaving}");
    }

    /// The boost sounds from its first moments to its last, without a hit
    /// at the start.
    #[test]
    fn boost_lasts_and_has_no_kick() {
        let mut cockpit = Cockpit::default();
        let mut mix = cockpit.mixer(48000.);
        let mut race = duel(0., 0.);
        race.pilots[1].crashed = true;
        race.pilots[0].speed = 300.;
        race.drivers[0].input.drive.throttle = 1.;
        cockpit.update(&race, &[0]);
        let before = levels(mix.as_mut(), 2)[0];
        race.pilots[0].boost = 1.;
        cockpit.update(&race, &[0]);
        // 1.25 s, the length of a boost, in tenths.
        let tenths: Vec<f32> = (0..12)
            .map(|_| {
                let mut out = vec![0.; 9600];
                mix.render(&mut out, 2);
                (out.iter().map(|x| x * x).sum::<f32>() / 9600.).sqrt()
            })
            .collect();
        eprintln!("before {before}, boost {tenths:?}");
        let mean = tenths[2..].iter().sum::<f32>() / 10.;
        assert!(tenths.iter().all(|&x| x < mean * 1.4), "no hit: {tenths:?}");
        assert!(tenths[2..].iter().all(|&x| x > before * 1.2 && x > mean * 0.7), "{tenths:?}");
    }
}
