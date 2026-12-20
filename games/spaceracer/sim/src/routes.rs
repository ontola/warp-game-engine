//! Race overlays on the generated ribbon. Hard keeps its mandatory jumps; easy
//! and normal drive over the same rise on a closed road. The first recharge
//! strip stays intact, with its original approach and recovery space.
use crate::generation::Generated;

fn choice(side: f64) -> &'static str {
    if side > 0. {
        "choice_right"
    } else {
        "choice_left"
    }
}

impl crate::track::Track {
    /// Find a decision before the divider commits the ship to a lane.
    /// Borrow the node directly because the HUD and every bot ask each frame.
    pub fn route_ahead(&self, distance: f64, reach: f64) -> Option<(f64, &crate::track::Node)> {
        let start = (distance.rem_euclid(self.length) / self.step) as usize;
        for offset in 0..=(reach / self.step).ceil() as usize {
            let n = &self.nodes[(start + offset) % self.nodes.len()];
            if let crate::handling::Zone::Choice(side) = n.surface().zone {
                return Some((side, n));
            }
            if n.dead_gap {
                break;
            }
        }
        None
    }
}

impl Generated {
    pub(crate) fn install_routes(&mut self) {
        let track = &mut self.track;
        let hard = track.difficulty == "hard";
        let parity = if track.seed % 2 == 0 { 1. } else { -1. };
        let step = track.step;

        // Joep (20 December 2026): flying belongs to Hard only. Elsewhere the
        // road carries on across the gap, between rails.
        if !hard {
            for n in track.nodes.iter_mut().filter(|n| n.feature == "jump") {
                n.feature = "ribbon".into();
                n.section.clear();
                n.air_gap = false;
                n.rails = true;
            }
            self.jump_distances.clear();
        }

        // Put speed on the inside of the upcoming bend, repair on the wider line.
        // Leave an uncontested strip on easy and at the start of every lap.
        if track.difficulty != "easy" {
            for [from, to, _] in self.recharge.iter().copied().skip(1) {
                let start = (from / step).round() as usize;
                let end = (to / step).round() as usize;
                // Keep a full approach clear so a strip cannot mask a fork warning.
                if track.nodes[end..].iter().take((320. / step).ceil() as usize).any(|n| n.feature == "split") {
                    continue;
                }
                let bend: f64 = track.nodes[end..].iter().take(18).map(|n| n.curve).sum();
                let side = if bend.abs() < 0.002 {
                    parity
                } else {
                    bend.signum()
                };
                for n in &mut track.nodes[start..end] {
                    n.zone = choice(side).into();
                }
            }
        }

        let mut i = 0;
        while i < track.nodes.len() {
            if track.nodes[i].feature != "split" {
                i += 1;
                continue;
            }
            let start = i;
            while i < track.nodes.len() && track.nodes[i].feature == "split" {
                i += 1;
            }
            let fork = &track.nodes[start..i];
            let len = fork.len();
            // The middle of a fork has two full-width lanes. Reserve a straight
            // runout for a flight, otherwise keep both decks continuous.
            let gap = (42. / step).ceil() as usize;
            let runout = (135. / step).ceil() as usize;
            let lip = if hard && len >= 2 * runout + gap {
                (len / 3..=len * 2 / 3 - runout.min(len / 5))
                    .filter(|&j| {
                        j + runout < len
                            && fork[j..=j + runout].iter().all(|n| {
                                n.split_gap > 12.
                                    && !n.tunnel
                                    && n.curve.abs() < 0.0016
                                    && n.crest.abs() < 0.0007
                            })
                    })
                    .min_by(|&a, &b| {
                        let bend = |j| {
                            fork[j..=j + runout]
                                .iter()
                                .map(|n| n.curve.abs() + n.crest.abs())
                                .sum::<f64>()
                        };
                        bend(a).total_cmp(&bend(b))
                    })
            } else {
                None
            };
            let lip = lip.filter(|&j| {
                let at = start + j;
                for n in &mut track.nodes[start..i] {
                    n.dead_gap = false;
                    n.dead_side = parity;
                }
                for n in &mut track.nodes[at..at + gap] {
                    n.dead_gap = true;
                }
                clear_flight(track, at, gap, parity)
            });
            for (j, n) in track.nodes[start..i].iter_mut().enumerate() {
                n.dead_side = if lip.is_some_and(|k| j < k + gap) {
                    parity
                } else {
                    0.
                };
                n.dead_gap = lip.is_some_and(|k| (k..k + gap).contains(&j));
                n.preferred_route = if lip.is_some() { -parity } else { 0. };
                n.section = if lip.is_some() {
                    "JUMP FORK"
                } else {
                    "SPLIT ROUTE"
                }
                .into();
                n.zone.clear();
                if j >= len / 6 && j < len * 5 / 6 {
                    n.zone = if lip.is_some_and(|k| j >= k && j < k + gap) {
                        "bridge"
                    } else {
                        choice(parity)
                    }
                    .into();
                }
            }
        }
    }
}

// Probe with the same flight integrator and swept road used in a race.
// This runs once on the track builder, never during the racing tick.
fn clear_flight(track: &crate::track::Track, lip: usize, gap: usize, side: f64) -> bool {
    use crate::{
        handling::{DT, Input, Pilot},
        motion::{AirEvent, Motion},
    };
    let n = &track.nodes[lip];
    let x = side * (n.split_gap + 0.625 * (n.geometry.width - n.split_gap));
    [315., 440., 540., 650.].into_iter().all(|speed| {
        let mut p = Pilot {
            speed,
            x,
            distance: lip as f64 * track.step,
            ..Default::default()
        };
        let mut m = Motion::default();
        let pose = m.pose(&p, track, 0.);
        m.ground_velocity = pose.basis.z_axis * speed as f32;
        m.launch(&mut p, pose);
        m.fork_launch(pose.basis.y_axis);
        for _ in 0..36 {
            match m.step_air(
                &mut p,
                track,
                Input {
                    throttle: 1.,
                    ..Default::default()
                },
                DT,
                "city",
                -180.,
                |_, _| None,
            ) {
                AirEvent::None => (),
                AirEvent::Landed { .. } => {
                    let landing = track.sample(p.distance);
                    return p.distance > (lip + gap + 1) as f64 * track.step
                        && p.distance < (lip + gap) as f64 * track.step + 100.
                        && p.x * side > 0.
                        && landing.supported(p.x, p.half_span());
                }
                _ => return false,
            }
        }
        false
    })
}

#[cfg(test)]
mod tests {
    use crate::{
        handling::{DT, Input, Pilot, Zone},
        race::{Controls, Race},
    };

    #[test]
    fn fork_flights_rejoin_the_deck() {
        let mut flights = vec![];
        for seed in 31..55 {
            let rules = crate::rules::Rules::new(None).unwrap();
            let mut r = Race::with_rules(seed, "hard", "city", 1, 1, 3, rules).unwrap();
            let track = &r.world.track;
            let Some(lip) = track.nodes.iter().position(|n| n.dead_gap) else {
                continue;
            };
            flights.push(seed);
            let n = &track.nodes[lip];
            let x = n.dead_side * (n.split_gap + 0.625 * (n.geometry.width - n.split_gap));
            let distance = lip as f64 * track.step;
            assert!(!n.supported(x, 0.) && n.supported(-x, 0.));
            assert!(
                track
                    .route_ahead(distance - 160., 280.)
                    .unwrap()
                    .1
                    .dead_side
                    != 0.
            );
            r.countdown = 0.;
            for speed in [315., 440., 540.] {
                // Cross the lip in Race::step so the actual approach velocity,
                // launch trigger, contact sweep and return to driving all run.
                r.pilots[0] = Pilot {
                    speed,
                    x,
                    distance: distance - 1.,
                    ..Default::default()
                };
                r.drivers[0].motion = Default::default();
                let input = Controls {
                    drive: Input {
                        throttle: 1.,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                r.step(&[input]);
                assert!(r.pilots[0].airborne);
                for _ in 0..55 {
                    r.step(&[input]);
                    if !r.pilots[0].airborne {
                        break;
                    }
                }
                let p = &r.pilots[0];
                assert!(
                    !p.airborne && !p.crashed && p.distance > distance + 42.,
                    "seed {seed}, speed {speed}, lift {}, crashed {}",
                    p.lift,
                    p.crashed
                );
                assert!(r.world.track.sample(p.distance).supported(p.x, 0.));
            }
        }
        println!("jump seeds: {flights:?}");
        assert!(!flights.is_empty());
    }

    #[test]
    fn opposite_lines_give_distinct_rewards() {
        for seed in 31..37 {
            let r = Race::new(seed, "normal", "city", 1, 3);
            let mut found = false;
            for n in &r.world.track.nodes {
                let s = n.surface();
                let Zone::Choice(_) = s.zone else { continue };
                found = true;
                for (band, fast) in [
                    (s.boost_band().unwrap(), true),
                    (s.repair_band().unwrap(), false),
                ] {
                    let x = (band[0] + band[1]) / 2.;
                    assert!(n.supported(x, 4.9));
                    let mut p = Pilot {
                        x,
                        energy: 50.,
                        ..Default::default()
                    };
                    p.ground_step(Input::default(), s, DT);
                    assert_eq!((p.on_pad, p.charging), (fast, !fast));
                }
            }
            assert!(found, "seed {seed}");
        }
    }
}
