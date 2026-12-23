//! A pass links two different sets of bends across a fast valley floor.
//! Each bend is (entry %, exit %, outgoing heading in degrees) in its set.
//! Keeping headings within +/-69 degrees makes progress along -Z strictly
//! monotone, even through the tightest switchback.
use super::{Pcg, RIVER_STEP, RUNOUT, STEP, Stage, V3, smoothstep, v2, v3};

type Bend = (usize, usize, f64);

// Broad opening arcs mix with a quick change of direction or a late apex.
const FLOW: [&[Bend]; 3] = [
    &[(0, 27, 38.), (34, 52, -12.), (56, 70, -44.), (78, 100, 8.)],
    &[(0, 19, 32.), (22, 38, -14.), (43, 62, 33.), (72, 100, -12.)],
    &[(0, 27, 42.), (38, 66, -35.), (71, 84, 6.), (86, 100, -19.)],
];
// A slower series with room to set up a big slide and unwind on the exit.
const TECHNICAL: [&[Bend]; 3] = [
    &[(0, 21, 58.), (30, 50, -64.), (58, 76, 17.), (84, 100, -14.)],
    &[(0, 14, -25.), (18, 38, 56.), (47, 67, -57.), (76, 100, 11.)],
    &[
        (0, 14, 28.),
        (18, 32, 63.),
        (40, 60, -59.),
        (67, 82, 8.),
        (87, 100, 38.),
    ],
];

impl Stage {
    pub(super) fn rally_route(&mut self, rng: &mut Pcg, target_length: f64) -> Option<usize> {
        let steps = (target_length / STEP).ceil() as usize;
        let finish = steps.saturating_sub((RUNOUT / STEP) as usize);
        let mut headings = Vec::with_capacity(steps);
        let mut crossings = Vec::new();
        let mut ridges = Vec::new();
        let passes = ((finish as f64 * STEP / 1000.0).round() as usize).max(1);
        let mut heading = 0.0;
        for pass in 0..passes {
            let from = finish * pass / passes;
            let to = finish * (pass + 1) / passes;
            // Flat-out launch and a clear sprint to the line. Between passes
            // the two short straights join into one overtaking opportunity.
            let start = from + (if from == 0 { 40 } else { 15 }).min((to - from) / 4);
            let end = to - (if to == finish { 33 } else { 15 }).min((to - from) / 5);
            if to - from < 350 {
                // Short test runs get a single flowing series, not eight
                // hairpins squeezed between a start line and a finish line.
                sweep(rng, &mut headings, start, end, &mut heading, &FLOW);
                continue;
            }

            let valley = from + (to - from) * rng.randi_range(45, 55) as usize / 100;
            let half = rng.randi_range(29, 37) as usize;
            let technical_first = rng.randf_global() < 0.5;
            for (a, b, technical) in [
                (start, valley - half, technical_first),
                (valley + half, end, !technical_first),
            ] {
                sweep(
                    rng,
                    &mut headings,
                    a,
                    b,
                    &mut heading,
                    if technical { &TECHNICAL } else { &FLOW },
                );
                if technical {
                    // Put the cut and guardrail through the slow corners,
                    // well clear of the stream crossing and starting grid.
                    let mid = (a + b) / 2;
                    let span = ((b - a) * 3 / 10).min(60);
                    ridges.push((mid - span, mid + span));
                }
            }
            crossings.push(valley);
        }
        headings.resize(steps, heading);
        let mut p = V3::ZERO;
        self.points.push(p);
        for angle in headings {
            p += v3(angle.sin() as f32, 0.0, -angle.cos() as f32) * STEP as f32;
            self.points.push(p);
        }

        let mut heights = self.base_profile();
        for (start, end) in ridges {
            // Carry the road up to a rounded crest and down the other side
            // of the ledge. Ease into natural ground outside the rails.
            let run = end - start;
            let mid = (start + end) / 2;
            let rise = rng.randf_range(3.0, 5.5);
            for (i, h) in heights
                .iter_mut()
                .enumerate()
                .take(mid + run)
                .skip(mid.saturating_sub(run))
            {
                *h += (rise * (1.0 - smoothstep(0.0, run as f64, mid.abs_diff(i) as f64))) as f32;
            }
            self.add_ledge(rng, start, end);
        }
        self.grade_road(heights);
        // A final rise you can launch off at speed, with the entire runout
        // straight and clear to land on. No blind braking zone over the lip.
        let finish_crest = (self.finish >= 500.0).then(|| finish - 8);
        if let Some(crest) = finish_crest {
            let lift = 1.12 + 0.10 * self.detail.get_1d(123.0);
            for i in crest - 8..=crest + 8 {
                self.points[i].y +=
                    lift * (1.0 - smoothstep(0.0, 8.0, crest.abs_diff(i) as f64) as f32);
            }
        }
        self.make_rivers(rng, &crossings);
        self.fit_crossings();
        finish_crest
    }

    // A flat strip laid across a grade can end high above the road on the
    // downhill side. Give the ford a shallow basin with two dry approaches.
    // The road mesh, tyres, roadside furniture and AI all see this profile.
    fn fit_crossings(&mut self) {
        for r in &mut self.rivers {
            let c = r.cross;
            let mid = r.pts.len() / 2;
            let side = v2(-self.dirs[c].z, self.dirs[c].x);
            let centre = r.pts[mid];
            if r.ford { r.half = r.half.max(4.5); }
            // Cross the road squarely, then blend back into the meander.
            // A returning bend must not excavate a second, unbridged trench.
            for k in 0..r.pts.len() {
                let offset = k as f32 - mid as f32;
                let straight = centre + side * (offset * RIVER_STEP as f32);
                let t = smoothstep(3., 9., offset.abs() as f64) as f32;
                r.pts[k] = straight.lerp(r.pts[k], t);
                if offset.abs() <= 3. {
                    r.wet[k] = 1;
                } else if self.points.iter().enumerate().any(|(i, p)| {
                    let margin = self.widths[i] + r.half as f32 + 5.;
                    r.pts[k].distance_squared_to(v2(p.x, p.z)) < margin * margin
                }) {
                    r.wet[k] = 0;
                }
            }
            if !r.ford { continue; }
            r.ford_shelf = self.widths[c] as f64 + 0.8;
            let level = r.levels[mid];
            self.points[c].y = level - 0.145;
            for direction in [-1isize, 1] {
                let at = |i: usize| c.checked_add_signed(direction * i as isize).unwrap();
                self.points[at(1)].y = level - 0.055;
                self.points[at(2)].y = level + 0.17;
                // Hermite join to the existing approach at its original
                // grade. Start with a rounded lip beyond the waterline.
                let end = 30;
                let y0 = level + 0.31;
                let y1 = self.points[at(end)].y;
                let slope = self.points[at(end + 1)].y - y1;
                let run = (end - 3) as f32;
                for i in 3..end {
                    let t = (i - 3) as f32 / run;
                    let h = t * t * (3. - 2. * t);
                    self.points[at(i)].y = y0 + (y1 - y0) * h
                        + run * t * (1. - t) * (0.045 * (1. - t) - slope * t);
                }
            }
        }
        self.index_rivers(false);
    }

    fn grade_road(&mut self, mut heights: Vec<f32>) {
        // Keep the grid flat, limit grades to 14% before the shallow ford
        // dips, and round the transitions so tyres stay planted at speed.
        for i in 1..heights.len() {
            let limit = (0.14 * STEP * smoothstep(16.0, 44.0, i as f64 * STEP)) as f32;
            let prev = heights[i - 1];
            heights[i] = heights[i].clamp(prev - limit, prev + limit);
        }
        for i in 0..heights.len() {
            let at = i as f64 * STEP;
            let altitude = &heights[i.saturating_sub(4)..(i + 5).min(heights.len())];
            self.points[i].y =
                (altitude.iter().map(|&h| h as f64).sum::<f64>() / altitude.len() as f64) as f32;

            // Widen on approach to a tight apex, not just at the centre.
            let peak = self.curvature[i.saturating_sub(8)..(i + 9).min(heights.len())]
                .iter()
                .fold(0.0f32, |k, v| k.max(v.abs()));
            let apron = 1.0 - smoothstep(25.0, 82.0, at.min(self.finish - at));
            let room = smoothstep(0.018, 0.040, peak as f64);
            let variation = self.detail.get_1d(i as f32 * 0.7);
            self.widths[i] = 3.4 + 0.28 * variation + (0.7 * apron.max(0.8 * room)) as f32;
        }
    }
}

fn sweep(
    rng: &mut Pcg,
    headings: &mut Vec<f64>,
    start: usize,
    end: usize,
    heading: &mut f64,
    choices: &[&[Bend]],
) {
    let pattern = choices[rng.randi_range(0, choices.len() as i32 - 1) as usize];
    let mirror = if rng.randf_global() < 0.5 { 1.0 } else { -1.0 };
    for &(entry, exit, degrees) in pattern {
        let a = start + (end - start) * entry / 100;
        let b = start + (end - start) * exit / 100;
        let target = mirror * (degrees + rng.randf_range(-5.0, 5.0)).to_radians();
        // Smoothstep's maximum turn rate is 1.5 times its average. Reduce
        // the angle on a short leg rather than letting the radius fall below 20m.
        let limit = (b - a) as f64 * STEP / (1.5 * 20.0);
        let delta = (target - *heading).clamp(-limit, limit);
        headings.resize(a, *heading);
        for step in 0..b - a {
            let t = (step as f64 + 0.5) / (b - a) as f64;
            headings.push(*heading + delta * (t * t * (3.0 - 2.0 * t)));
        }
        *heading += delta;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn race_stage(seed: u64, length: f64) -> Stage {
        let mut rng = Pcg::new(seed);
        rng.next_u32(); // The race draws weather before the route.
        Stage::generate(&mut rng, length + RUNOUT)
    }

    #[test]
    fn seeded_sprint_has_fast_and_slow_bends_and_a_clear_crossing() {
        for seed in 1..=24 {
            let s = race_stage(seed, 1000.0);
            let turns: Vec<_> = s.notes.iter().filter(|n| n.kind != "crest").collect();
            assert!(turns.len() >= 7, "seed {seed}");
            assert!(turns.iter().any(|n| n.grade <= 2), "seed {seed}");
            assert!(turns.iter().any(|n| n.grade >= 4), "seed {seed}");
            assert!(
                s.notes
                    .iter()
                    .any(|n| n.kind == "crest" && n.at > s.finish - 32.0),
                "seed {seed}"
            );
            assert!(s.ledges.iter().any(|k| k.abs() == 1.0));
            assert_eq!(s.rivers.len(), 1);
            let c = s.rivers[0].cross;
            assert!(
                s.curvature[c - 20..=c + 20]
                    .iter()
                    .all(|k| k.abs() < 0.0001)
            );
            assert!(s.ledges[c - 40..c + 40].iter().all(|k| *k == 0.0));
        }
    }

    #[test]
    fn bends_keep_the_corridor_open_and_grid_and_finish_straight() {
        for length in [200., 700., 1000., 1500., 3000., 8000.] {
            for seed in [1, 7, 42] {
                let s = race_stage(seed, length);
                assert_eq!(s.finish, length);
                assert_eq!(s.length, length + RUNOUT);
                assert!(s.points[..5].iter().all(|p| p.y == s.points[0].y));
                assert!(s.curvature[..16].iter().all(|k| k.abs() < 0.0001));
                let finish = (s.finish / STEP) as usize;
                assert!(s.curvature[finish - 12..].iter().all(|k| k.abs() < 0.0001));
                for (i, p) in s.points.windows(2).enumerate() {
                    assert!(p[1].z < p[0].z - 0.7);
                    assert!((p[1].y - p[0].y).abs() <= 0.23 * STEP as f32);
                    for side in [-1., 1.] {
                        let edge = |j: usize| {
                            let d = s.dirs[j];
                            s.points[j] + v3(-d.z, 0., d.x) * (s.widths[j] + 0.8) * side
                        };
                        assert!(
                            (edge(i + 1) - edge(i)).dot(s.dirs[i]) > 1.3,
                            "folded shoulder on seed {seed}, row {i}"
                        );
                    }
                }
            }
        }
        let a = race_stage(1, 1000.);
        let b = race_stage(1, 1000.);
        assert_eq!(a.points, b.points);
        assert_eq!(a.widths, b.widths);
    }

    #[test]
    fn fords_have_a_shallow_bed_and_two_dry_banks_before_the_mesh_ends() {
        let mut count = 0;
        for seed in (1..=16).chain([33, 181, 233]) {
            let stage = race_stage(seed, 3000.);
            for r in stage.rivers.iter().filter(|r| r.ford) {
                count += 1;
                let i = r.cross;
                let centre = stage.points[i];
                let level = r.levels[r.pts.len() / 2];
                let depth = level - centre.y;
                assert!((0.08..0.2).contains(&depth), "seed {seed}, depth {depth}");
                for j in i - 2..=i + 2 {
                    let p = stage.points[j];
                    for side in [-1., 0., 1.] {
                        let q = p + v3(-stage.dirs[j].z, 0., stage.dirs[j].x) * side * stage.widths[j];
                        let surface = stage.water_level(q.x as f64, q.z as f64);
                        let ground = stage.height(q.x as f64, q.z as f64);
                        assert!(q.y as f64 - ground < 0.17, "deep trench on ford shoulder, seed {seed}");
                        assert!(surface.is_finite(), "water mesh ends before bank, seed {seed}");
                        if j.abs_diff(i) == 2 {
                            assert!(q.y as f64 > surface + 0.12, "open edge over a submerged road, seed {seed}");
                        } else {
                            assert!((q.y as f64) < surface, "dry bed inside crossing, seed {seed}");
                        }
                    }
                }
                for pair in stage.points[i - 30..=i + 30].windows(2) {
                    assert!((pair[0].y - pair[1].y).abs() <= 0.23 * STEP as f32, "grade, seed {seed}");
                }
            }
        }
        assert!(count > 0);
    }

    #[test]
    fn sprint_is_drivable_with_a_ford_or_bridge() {
        use crate::race::{Race, Settings};
        use crate::spec::Cars;
        use kern::{Sim, Timings};
        for seed in [1, 2] {
            let settings = Settings {
                stage_km: 1.0,
                rivals: 0,
                bots: 1,
                ..Settings::default()
            };
            let mut race = Race::new(seed, settings, Cars::load(None).unwrap());
            let mut timings = Timings::default();
            while race.frame < 120 * 90 && race.stats.finishes == 0 {
                race.step(&mut timings);
            }
            assert_eq!(race.stats.finishes, 1, "seed {seed}: {:?}", race.events);
            assert_eq!(race.stats.recoveries, 0, "seed {seed}: {:?}", race.events);
        }
    }
}
