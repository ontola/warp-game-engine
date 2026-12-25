//! One set of race signals per TV. World effects follow the closest cockpit.
use super::{Race, Weapon};
use audio::sfx::{self, Clip, Play, SfxSender};
use audio::synth::spatial::Ear;
use spaceracer::handling::DT;

/// A cockpit's ears. A ship's frame has x to its left (y up, z ahead), so
/// what the driver sees on the right of the screen is at -x.
pub(super) fn ear(race: &Race, seat: usize) -> Ear {
    let pose = race.pose(seat);
    Ear {
        pos: pose.origin.to_array(),
        forward: pose.basis.z_axis.to_array(),
        right: (-pose.basis.x_axis).to_array(),
    }
}

macro_rules! bank {
    ($($name:ident),+) => {
        struct Bank { $($name: Clip),+ }
        impl Bank {
            fn new() -> Self {
                Self { $($name: sfx::decode_wav(include_bytes!(concat!("../sounds/cues/",stringify!($name),".wav"))).expect(stringify!($name))),+ }
            }
        }
    };
}
bank!(
    startup, three, two, one, go, lap, finish, pickup, hit, land, crash, explosion, missile,
    glidebomb, rail, sentry, burst, emp, warp
);

#[derive(Default, Copy, Clone)]
struct Pilot {
    lap: u32,
    finished: bool,
    crashed: bool,
    air: bool,
    item: Option<Weapon>,
    active: Option<Weapon>,
}

#[derive(Default)]
struct History {
    tick: Option<u64>,
    count: u32,
    pilots: Vec<Pilot>,
    finish_at: Option<u64>,
    hit_at: Option<f64>,
    over: bool,
    paused: bool,
}

pub(super) struct Cues {
    bank: Bank,
    tx: SfxSender,
    last: History,
}

impl Cues {
    pub fn new(rate: f32) -> (Self, sfx::SfxMixer) {
        let (tx, mix) = sfx::sfx(32, rate);
        (
            Self {
                bank: Bank::new(),
                tx,
                last: History::default(),
            },
            mix,
        )
    }

    pub fn reset(&mut self) {
        self.tx.stop_all();
        self.last = History::default();
    }

    pub fn update(&mut self, race: &Race, seats: &[usize]) {
        let h = &mut self.last;
        if seats.is_empty() {
            if !h.paused {
                self.tx.stop_all();
            }
            h.paused = true;
            return;
        }
        h.paused = false;
        if h.tick == Some(race.tick) {
            return;
        }
        let first = h.tick.is_none();
        h.tick = Some(race.tick);
        let b = &self.bank;
        let signal = |clip: &Clip, db: f32| self.tx.play(clip, Play::default().db(db));
        let count = race.countdown.ceil() as u32;
        if first && count > 0 {
            signal(&b.startup, -6.5);
        }
        if count != h.count {
            match count {
                3 => signal(&b.three, -2.),
                2 => signal(&b.two, -2.),
                1 => signal(&b.one, -2.),
                0 => signal(&b.go, -1.),
                _ => {}
            }
            h.count = count;
        }
        let mut finish = race.over && !h.over && h.finish_at.is_none();
        h.over = race.over;
        let mut lap = false;
        h.pilots.resize(race.pilots.len(), Pilot::default());
        let local = |i| seats.contains(&i);
        // Only compute poses on ticks with a world sound.
        let mut listeners = None;
        let mut world = |clip: &Clip, at: glam::Vec3, db: f32, pitch: f32| {
            let ears = listeners.get_or_insert_with(|| {
                seats.iter().map(|&i| ear(race, i)).collect::<Vec<_>>()
            });
            let play = sfx::surround(at.to_array(), ears, 38.);
            if play.gain > 0.065 {
                self.tx.play(clip, play.db(db).pitch(pitch));
            }
        };
        for (i, (p, d)) in race.pilots.iter().zip(&race.drivers).enumerate() {
            let prev = h.pilots[i];
            h.pilots[i] = Pilot {
                lap: p.lap,
                finished: p.finished,
                crashed: p.crashed,
                air: p.airborne,
                item: d.item,
                active: d.active,
            };
            if local(i) {
                finish |= p.finished && !prev.finished;
                lap |= prev.lap > 0 && p.lap > prev.lap && !p.finished;
                if d.item.is_some() && d.item != prev.item {
                    signal(&b.pickup, -10.);
                }
                if prev.air && !p.airborne && !p.crashed && p.recovery <= 0. {
                    signal(&b.land, -7.);
                }
            }
            if race.over {
                continue;
            }
            if p.crashed && !prev.crashed {
                world(&b.crash, race.pose(i).origin, -3., 1.);
            }
            if d.active != prev.active {
                let clip = match d.active {
                    Some(Weapon::Warp) => Some(&b.warp),
                    Some(Weapon::Sentry) => Some(&b.sentry),
                    _ => None,
                };
                if let Some(clip) = clip {
                    world(clip, race.pose(i).origin, -5., 1.);
                }
            }
        }
        if finish
            && h.finish_at
                .is_none_or(|t| race.tick.saturating_sub(t) > 240)
        {
            signal(&b.finish, -3.);
            h.finish_at = Some(race.tick);
        } else if lap || finish {
            signal(&b.lap, -6.);
        }
        if race.over || count > 0 {
            return;
        }
        for shot in race.projectiles.iter().filter(|s| s.time <= DT) {
            let clip = if shot.kind == Weapon::Missile {
                &b.missile
            } else {
                &b.glidebomb
            };
            world(clip, shot.launch.origin, -4., 1.);
        }
        for beam in race.beams.iter().filter(|s| s.age == 0.) {
            if beam.rail {
                world(&b.rail, beam.from, -4., 1.);
            } else {
                world(
                    &b.burst,
                    beam.from,
                    -10.,
                    0.93 + (beam.serial % 5) as f32 * 0.035,
                );
            }
        }
        for blast in race.blasts.iter().filter(|s| s.age == 0.) {
            let clip = if blast.kind == Weapon::Emp {
                &b.emp
            } else {
                &b.explosion
            };
            world(clip, blast.position, -4., 1.);
        }
        if let Some((owner, target, at)) = race.hit {
            if h.hit_at != Some(at) && (local(owner) || local(target)) {
                signal(&b.hit, -10.);
            }
            h.hit_at = Some(at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spaceracer::race::Controls;

    #[test]
    fn one_grid_one_finish_and_no_replay_after_pause() {
        let mut race = Race::new(35, "normal", "city", 2, 3);
        let (mut cues, mut fx) = Cues::new(48000.);
        let seats = &[0, 1];
        cues.update(&race, seats);
        cues.update(&race, seats);
        fx.render_stereo(0.01);
        assert_eq!(
            fx.active(),
            2,
            "one startup and one spoken count for both players"
        );
        cues.update(&race, &[]);
        assert!(fx.render_stereo(0.1).iter().all(|&x| x == 0.));
        cues.update(&race, seats);
        assert!(fx.render_stereo(0.1).iter().all(|&x| x == 0.));
        for count in [2., 1., 0.] {
            race.tick += 120;
            race.countdown = count;
            cues.update(&race, seats);
            assert!(fx.render_stereo(1.).iter().any(|v| v.abs() > 0.05));
        }
        // Let the GO reverb decay before counting finish voices.
        fx.render_stereo(cues.bank.go.seconds());
        assert_eq!(fx.active(), 0);
        race.tick += 1;
        race.over = true;
        race.begin_victory(0);
        race.begin_victory(1);
        cues.update(&race, seats);
        fx.render_stereo(0.01);
        assert_eq!(fx.active(), 1);
        fx.render_stereo(cues.bank.finish.seconds());
        race.tick += 1;
        cues.update(&race, seats);
        assert!(fx.render_stereo(0.1).iter().all(|&x| x == 0.));
        cues.reset();
        race = Race::new(35, "normal", "city", 2, 3);
        cues.update(&race, seats);
        fx.render_stereo(0.01);
        assert_eq!(fx.active(), 2);
    }

    #[test]
    fn the_right_ear_is_on_the_right_of_the_screen() {
        let race = Race::new(35, "normal", "city", 1, 3);
        let pose = race.pose(0);
        let mut camera = spaceracer::chase::Chase::default();
        camera.update(pose, 0., false, 0., 0.01, true, false, 16. / 9.);
        let ear = ear(&race, 0);
        assert!(camera.frame.x_axis.dot(ear.right.into()) > 0.9);
        assert!(camera.forward().dot(ear.forward.into()) > 0.9);
    }

    #[test]
    fn all_six_activations_reach_the_mixer_once() {
        for weapon in [
            Weapon::Missile,
            Weapon::GlideBomb,
            Weapon::Emp,
            Weapon::Railgun,
            Weapon::Warp,
            Weapon::Sentry,
        ] {
            let mut race = Race::new(35, "normal", "city", 1, 3);
            race.countdown = 0.;
            let (mut cues, mut fx) = Cues::new(48000.);
            cues.update(&race, &[0]);
            race.drivers[0].item = Some(weapon);
            race.step(&[Controls {
                fire: true,
                ..Default::default()
            }]);
            assert_eq!(race.drivers[0].item, None);
            cues.update(&race, &[0]);
            let block = fx.render_stereo(0.025);
            assert!(block.iter().any(|s| s.abs() > 0.002), "{weapon:?}");
            let n = fx.active();
            cues.update(&race, &[0]);
            fx.render_stereo(0.001);
            assert_eq!(fx.active(), n, "duplicate {weapon:?}");
        }
    }
}
