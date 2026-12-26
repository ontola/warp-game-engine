//! The ground the base and the camp stand on: a level plot under the grass, a
//! worn patch of dirt and gravel with a ragged rim on it, and a dirt road that
//! leaves it the easy way.
use glam::{Vec2, Vec3};
use render::world_constraints::{Footprint, Track};
use std::f32::consts::TAU;

/// Metres between two points of a road, and how many it has.
const STRIDE: f32 = 14.0;
const STRIDES: usize = 26;
/// Half the width of the road.
const HALF: f32 = 2.0;
/// Over how many points it narrows at its end.
const FADE: usize = 6;

/// A level plot `size` across at `centre`, turned by `yaw`, `height` up: grass,
/// and the worn patch that covers most of it.
pub fn plot(centre: Vec2, size: Vec2, yaw: f32, feather: f32, height: f32, seed: u32) -> [Footprint; 2] {
    let phase = |k: u32| (seed.wrapping_mul(0x9e37_79b9) >> (k * 5)) as f32 * 0.37 % TAU;
    let turn = Vec2::from_angle(yaw);
    let worn = (0..28).map(|k| {
        let a = k as f32 / 28.0 * TAU;
        let d = Vec2::from_angle(a);
        // Between an ellipse and the plot's rectangle, so what stands in the
        // corners still stands on dirt; the waves make its rim.
        let r = (d.x.powi(4) + d.y.powi(4)).powf(-0.25)
            * (0.93 + 0.055 * (2.0 * a + phase(0)).sin() + 0.05 * (3.0 * a + phase(1)).sin() + 0.045 * (7.0 * a + phase(2)).sin());
        centre + turn.rotate(d * r * size * 0.5)
    }).collect();
    [
        Footprint::rect(centre, size, yaw, feather, Some(height)),
        // Not quite bare: grass comes through in places.
        Footprint { outline: worn, feather, height: Some(height), bare: 0.0 }.bare(0.62),
    ]
}

/// A road from the plot at `centre` out over `land` (height, or
/// none where a road can't go), along the gentlest way it finds.
pub fn road(centre: Vec2, size: Vec2, height: f32, land: impl Fn(Vec2) -> Option<f32>) -> Track {
    let within = |p: Vec2| p.distance(centre) < 0.5 * size.length() + 10.0;
    let rise = |a: Vec2, b: Vec2| {
        let at = |p| if within(p) { Some(height) } else { land(p) };
        match (at(a), at(b)) { (Some(a), Some(b)) => (b - a).abs(), _ => 1e3 }
    };
    let walk = |start: f32| {
        let (mut heading, mut cost) = (start, 0.0);
        let mut way = vec![centre];
        for _ in 0..STRIDES {
            let here = *way.last().unwrap();
            let (c, a) = [-0.3f32, -0.15, 0.0, 0.15, 0.3].iter().map(|bend| {
                let d = Vec2::from_angle(heading + bend);
                // Look a stretch ahead as well, to bend before a slope.
                (rise(here, here + d * STRIDE) + 0.5 * rise(here + d * STRIDE, here + d * 3.0 * STRIDE) + 2.0 * bend.abs(), heading + bend)
            }).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
            heading = a;
            cost += c;
            way.push(here + Vec2::from_angle(a) * STRIDE);
        }
        (cost, way)
    };
    let (_, way) = (0..16).map(|k| walk(k as f32 / 16.0 * TAU)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    // It ends where no road can go.
    let end = way.iter().position(|p| !within(*p) && land(*p).is_none()).unwrap_or(way.len());
    // The yard itself is all wheel tracks: the road starts near its rim.
    let first = way[..end].iter().position(|p| ((*p - centre).abs() * 2.0 / size).max_element() > 0.7).unwrap_or(0);
    let way = &way[first..end];
    // Its last stretch narrows to a path that the grass has closed over.
    let half = (0..way.len()).map(|i| HALF * ((way.len() - i) as f32 / FADE as f32).min(1.0)).collect();
    let mut track = Track { points: way.iter().map(|p| Vec3::new(p.x, height, p.y)).collect(), half, closed: false };
    track.fit_heights(|x, z| { let p = Vec2::new(x, z); if within(p) { height } else { land(p).unwrap_or(height) } }, 0.18, 40.0);
    for p in &mut track.points { if within(Vec2::new(p.x, p.z)) { p.y = height; } }
    track
}

/// Metres a base's road keeps from another one.
const APART: f32 = 60.0;

/// End `road` before it comes near `other`, narrowing out as it does anyway.
pub fn stop_short(road: &mut Track, other: &[Vec3]) {
    let near = |p: &Vec3| other.iter().any(|o| Vec2::new(o.x - p.x, o.z - p.z).length() < APART);
    let Some(end) = road.points.iter().position(near) else { return };
    road.points.truncate(end);
    road.half.truncate(end);
    for (i, h) in road.half.iter_mut().enumerate() { *h = h.min(HALF * ((end - i) as f32 / FADE as f32).min(1.0)); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_road_stops_short_of_another() {
        let mut t = Track { points: (0..40).map(|k| Vec3::new(k as f32 * 10.0, 0.0, 0.0)).collect(), half: vec![HALF; 40], closed: false };
        stop_short(&mut t, &[Vec3::new(300.0, 50.0, -20.0), Vec3::new(300.0, 50.0, 0.0)]);
        assert_eq!((t.points.len(), t.half.len()), (25, 25));
        assert!(t.half[24] < HALF && t.half[0] == HALF);
    }

    #[test]
    fn a_road_leaves_its_plot_level_and_keeps_out_of_the_water() {
        // A slope to the east, a lake to the west.
        let land = |p: Vec2| (p.x > -120.0).then_some(5.0 + p.x.max(0.0) * 0.3);
        let t = road(Vec2::ZERO, Vec2::new(100.0, 60.0), 5.0, land);
        assert!(t.points.len() > 6 && t.points.len() == t.half.len());
        assert_eq!(t.points[0].y, 5.0);
        assert!(t.points.iter().all(|p| p.x > -120.0));
        assert!(t.points.windows(2).all(|w| (w[1].y - w[0].y).abs() < 0.25 * STRIDE), "{:?}", t.points);
    }

    #[test]
    fn a_worn_patch_fills_its_plot_without_leaving_it() {
        for seed in 0..20 {
            let [flat, worn] = plot(Vec2::ZERO, Vec2::new(100.0, 60.0), 0.0, 30.0, 0.0, seed);
            assert_eq!((flat.outline.len(), flat.bare), (4, 0.0));
            assert!(worn.outline.iter().all(|p| p.x.abs() < 55.0 && p.y.abs() < 33.0));
            assert!(worn.outline.iter().all(|p| (p.x / 50.0).abs().max((p.y / 30.0).abs()) > 0.6));
        }
    }
}
