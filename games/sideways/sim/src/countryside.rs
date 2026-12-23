//! Road construction and the land along it. Everything here is decided once,
//! before building the collision chunks, without consuming the race RNG.
use crate::{
    builder::{Block, terrain_triangle_height},
    stage::{GRID, STEP, Stage},
    surfaces::Surface,
};
use gdcompat::math::{V3, v3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Barn,
    Hay,
    Timber,
}

impl Kind {
    /// Width along the road, wall height and depth perpendicular to the road.
    pub fn size(self) -> V3 {
        match self {
            Self::Barn => v3(9.0, 4.2, 6.0),
            Self::Hay => v3(1.6, 1.6, 1.8),
            Self::Timber => v3(5.2, 1.65, 2.3),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landmark {
    pub kind: Kind,
    pub base: V3,
    /// Local -Z from the road towards the back of the building or pile.
    pub back: V3,
}

impl Landmark {
    pub fn collider(&self) -> Block {
        let half = self.kind.size() * 0.5;
        // The barn's foundation extends to the lowest corner of its site.
        let foundation = if self.kind == Kind::Barn { 0.68 } else { 0.0 };
        Block {
            centre: self.base + V3::UP * (half.y - foundation),
            half: half + V3::UP * foundation,
            along: self.back,
        }
    }

    pub fn occupies(&self, x: f32, z: f32, margin: f32) -> bool {
        let d = v3(x, 0.0, z) - self.base;
        let size = self.kind.size();
        d.dot(self.back).abs() < 0.5 * size.z + margin
            && (d.z * self.back.x - d.x * self.back.z).abs() < 0.5 * size.x + margin
    }
}

// Prefer a clear view of the new surface before committing to a corner.
// Moving a join by at most 1/5 of a section leaves long stretches to drive.
fn join(stage: &Stage, at: usize, reach: usize) -> usize {
    let cost = |i: usize| {
        let bends = stage.curvature[i - 6..=i + 6]
            .iter()
            .map(|k| k.abs())
            .fold(0., f32::max);
        let crossing = stage.rivers.iter().any(|r| r.cross.abs_diff(i) < 38);
        bends * 180.0
            + i.abs_diff(at) as f32 / reach as f32
            + stage.ledges[i].abs() * 0.6
            + if crossing { 20.0 } else { 0.0 }
    };
    (at - reach..=at + reach)
        .min_by(|&a, &b| cost(a).total_cmp(&cost(b)))
        .unwrap()
}

/// Pave the more open valley route. Keep the steeper, twistier logging
/// road unsealed. A ford strongly favours dirt, a bridge the paved route.
fn paving_cost(s: &Stage, start: usize, end: usize) -> f32 {
    let mut cost = 0.0;
    for i in start..end {
        cost += s.ledges[i].abs() * 2.0
            + 50.0 * s.curvature[i].abs()
            + (s.points[i + 1].y - s.points[i].y).abs() * 4.0;
    }
    cost /= (end - start) as f32;
    for r in &s.rivers {
        if (start..end).contains(&r.cross) {
            cost += if r.ford { 8.0 } else { -1.0 };
        }
    }
    cost
}

pub(crate) fn build(s: &mut Stage) {
    use Surface::{Asphalt, Dirt, Gravel, Mud};
    s.road_surfaces = vec![Gravel as u8; s.points.len()];
    let finish = (s.finish / STEP) as usize;
    if finish < 240 {
        return;
    }
    // A gravel start, then a country lane and a forest trail per valley.
    let valleys = ((s.finish / 1000.0).round() as usize).max(1);
    let reach = finish / (15 * valleys);
    let mut start = 0;
    for v in 0..valleys {
        let end = if v + 1 == valleys {
            finish
        } else {
            join(s, (v + 1) * finish / valleys, reach)
        };
        let a = join(s, start + (end - start) / 3, reach);
        let b = join(s, start + 2 * (end - start) / 3, reach);
        let (first, second) = if paving_cost(s, a, b) < paving_cost(s, b, end) {
            (Asphalt, Dirt)
        } else {
            (Dirt, Asphalt)
        };
        s.road_surfaces[a..b].fill(first as u8);
        s.road_surfaces[b..end].fill(second as u8);
        start = end;
    }
    let last = s.road_surfaces[finish - 1];
    s.road_surfaces[finish..].fill(last);
    for r in s.rivers.iter().filter(|r| r.ford) {
        let banks = ((r.half + 17.0) / STEP).ceil() as usize;
        s.road_surfaces[r.cross - banks..=r.cross + banks].fill(Mud as u8);
    }

    // Ease the change of shoulder position over 32 m centred on
    // transitions shared by the road mesh, terrain, grip queries and rails.
    for (i, w) in s.widths.iter_mut().enumerate() {
        let rows = &s.road_surfaces[i.saturating_sub(8)..(i + 9).min(s.points.len())];
        let extra: f32 = rows
            .iter()
            .map(|&id| match Surface::from_u8(id) {
                Asphalt => 0.45,
                Dirt => -0.2,
                _ => 0.0,
            })
            .sum();
        *w += extra / rows.len() as f32;
    }
    place_landmarks(s, finish);
}

fn site(s: &Stage, row: usize, side: f32, edge: f32, kind: Kind) -> Option<Landmark> {
    let forward = s.dirs[row];
    let back = v3(-forward.z, 0., forward.x) * side;
    let centre = s.points[row] + back * (s.widths[row] + edge);
    let half = kind.size() * 0.5;
    let radius = half.x.hypot(half.z);
    if s.ledges[row].abs() > 0.05
        || s.landmarks
            .iter()
            .any(|item| item.occupies(centre.x, centre.z, radius + 1.1))
    {
        return None;
    }
    let mut lo = f32::INFINITY;
    let mut hi = f32::NEG_INFINITY;
    for dx in [-half.x, 0.0, half.x] {
        for dz in [-half.z, 0.0, half.z] {
            let p = centre + forward * dx + back * dz;
            let near = s.locate(p, -1);
            if near.index < 0 || near.offset.abs() < s.width_at(near.along) + 9.0 {
                return None;
            }
            let y = terrain_triangle_height(p.x, p.z, &mut |i, j| {
                s.height(i as f64 * GRID, j as f64 * GRID) as f32
            });
            if s.water_level(p.x as f64, p.z as f64) > y as f64 - 0.4 {
                return None;
            }
            lo = lo.min(y);
            hi = hi.max(y);
        }
    }
    let (tolerance, sink) = match kind {
        Kind::Barn => (1.3, 0.08),
        Kind::Hay => (0.32, 0.04),
        Kind::Timber => (0.55, 0.06),
    };
    if hi - lo > tolerance || (lo - centre.y).abs() > 3.0 {
        return None;
    }
    let y = if kind == Kind::Barn {
        hi
    } else {
        (hi + lo) * 0.5
    };
    Some(Landmark {
        kind,
        base: v3(centre.x, y - sink, centre.z),
        back,
    })
}

fn place_landmarks(s: &mut Stage, finish: usize) {
    let mut start = 0;
    while start < finish {
        let id = s.road_surfaces[start];
        let end = (start + 1..finish)
            .find(|&i| s.road_surfaces[i] != id)
            .unwrap_or(finish);
        let side = if (start as i32 ^ s.detail_seed) & 1 == 0 {
            1.0
        } else {
            -1.0
        };
        match Surface::from_u8(id) {
            Surface::Asphalt if end - start >= 45 => {
                // Seek level ground. Break the skyline with one red barn,
                // leave the rest of the meadow open for scattered bales.
                let middle = (start + end) / 2;
                'barn: for delta in (0..(end - start) / 2 - 6).step_by(3) {
                    for row in [middle + delta, middle - delta] {
                        for sign in [side, -side] {
                            for edge in [16.0, 23.0, 13.0, 30.0] {
                                if let Some(item) = site(s, row, sign, edge, Kind::Barn) {
                                    s.landmarks.push(item);
                                    break 'barn;
                                }
                            }
                        }
                    }
                }
                for (n, row) in (start + 11..end - 6).step_by(19).enumerate() {
                    let sign = if n % 3 == 0 { side } else { -side };
                    for (dr, d) in [(0, 11.0), (2, 17.5), (5, 24.0)] {
                        let at = row + dr;
                        let edge = d + (row % 5) as f32;
                        if let Some(item) = [sign, -sign].into_iter().find_map(|side| {
                            [at, at - 3, at - 6]
                                .into_iter()
                                .find_map(|i| site(s, i, side, edge, Kind::Hay))
                        }) {
                            s.landmarks.push(item);
                        }
                    }
                }
            }
            Surface::Dirt => {
                for row in (start + 10..end.saturating_sub(6)).step_by(30) {
                    for sign in [side, -side] {
                        if let Some(item) = (0..6).find_map(|i| {
                            site(s, row + i, sign, 11.0, Kind::Timber)
                                .or_else(|| site(s, row + i, sign, 14.0, Kind::Timber))
                        }) {
                            s.landmarks.push(item);
                            break;
                        }
                    }
                }
            }
            _ => {}
        }
        start = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::RUNOUT;
    use gdcompat::Pcg;

    fn sprint(seed: u64) -> Stage {
        let mut rng = Pcg::new(seed);
        rng.next_u32(); // Race chooses weather before generating a stage.
        Stage::generate(&mut rng, 1000.0 + RUNOUT)
    }

    #[test]
    fn sprints_have_long_drivable_sections_and_clear_landmarks() {
        let mut barns = 0;
        let mut fords = 0;
        for seed in 1..=32 {
            let s = sprint(seed);
            let copy = sprint(seed);
            assert_eq!(copy.landmarks, s.landmarks);
            assert_eq!(copy.road_surfaces, s.road_surfaces);
            let drive = &s.road_surfaces[..(s.finish / STEP) as usize];
            for kind in [Surface::Gravel, Surface::Dirt, Surface::Asphalt] {
                assert!(
                    drive.split(|&v| v != kind as u8).any(|run| run.len() >= 40),
                    "no 80 m run of {kind:?} for seed {seed}"
                );
            }
            for r in &s.rivers {
                if r.ford {
                    fords += 1;
                    assert_eq!(s.road_surface_at(r.cross as f64 * STEP), Surface::Mud);
                }
            }
            for item in &s.landmarks {
                let loc = s.locate(item.base, -1);
                assert!(loc.offset.abs() >= s.width_at(loc.along) + 9.0);
                assert!(item.collider().half.y > 0.0);
                assert!(item.base.y.is_finite());
                if item.kind == Kind::Barn {
                    barns += 1;
                }
            }
            assert!(!s.landmarks.is_empty(), "empty countryside for seed {seed}");
        }
        assert!(barns >= 24 && fords > 0, "barns={barns} fords={fords}");
    }
}
