//! The short, irregular strip between a road or river and the tall meadow.
//! Shared by the native terrain field and the browser's photographed tufts.
use glam::Vec2;
use sideways::stage::{GRID, Stage};

const MARGIN: f32 = 8.0;

/// Fraction of normal growth removed. The patch and the width of the strip
/// follow two different noise scales, independent of the camera or race RNG.
pub(super) fn cutback(stage: &Stage, p: Vec2, clearance: f32) -> f32 {
    if clearance >= MARGIN {
        return 0.0;
    }
    let wide = stage.detail.get_2d(p.x * 5.0, p.y * 5.0).clamp(-1.0, 1.0);
    let tuft = stage.detail.get_2d(p.x * 17.0 + 34.0, p.y * 17.0).clamp(-1.0, 1.0);
    // At the first viable roots the grass is about ankle high. Allow
    // occasional tongues of taller growth well into the mown strip.
    let t = ((clearance - 1.2) / (4.5 + 1.5 * wide + 0.8 * tuft)).clamp(0.0, 1.0);
    (0.79 + 0.085 * tuft) * (1.0 - t * t * (3.0 - 2.0 * t))
}

/// Update only cells within reach of a wet segment. Include both ends of
/// every bank triangle regardless of elevation. Skipping the high vertex
/// would interpolate dry-land clearance into the water at the foot of a bank.
pub(super) fn banks(stage: &Stage, origin: Vec2, width: u32, height: u32, mut visit: impl FnMut(usize, f32)) {
    let cell = GRID as f32;
    for r in &stage.rivers {
        let half = r.half as f32;
        let pad = Vec2::splat((half + MARGIN) / cell);
        for (i, pair) in r.pts.windows(2).enumerate() {
            if r.wet[i] == 0 || r.wet[i + 1] == 0 {
                continue;
            }
            let a = (Vec2::new(pair[0].x, pair[0].y) - origin) / cell;
            let b = (Vec2::new(pair[1].x, pair[1].y) - origin) / cell;
            let delta = b - a;
            let min = (a.min(b) - pad).floor().max(Vec2::ZERO).as_uvec2();
            let max = (a.max(b) + pad).ceil().min(Vec2::new(width as f32 - 1.0, height as f32 - 1.0));
            if max.x < min.x as f32 || max.y < min.y as f32 {
                continue;
            }
            for z in min.y..=max.y as u32 {
                for x in min.x..=max.x as u32 {
                    let q = Vec2::new(x as f32, z as f32) - a;
                    let t = (q.dot(delta) / delta.length_squared().max(1e-6)).clamp(0.0, 1.0);
                    let edge = (q - delta * t).length() * cell - half;
                    if edge < MARGIN {
                        visit((z * width + x) as usize, edge);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gdcompat::Pcg;

    fn course() -> Stage {
        let mut rng = Pcg::new(1);
        rng.next_u32(); // The first race draws weather before the layout.
        Stage::generate(&mut rng, 1000.0 + sideways::stage::RUNOUT)
    }

    #[test]
    fn mown_strip_varies_spatially_and_grows_to_the_full_meadow() {
        let stage = course();
        let mut min = 1.0f32;
        let mut max = 0.0f32;
        for i in -50..50 {
            let p = Vec2::new(i as f32 * 2.0, -30.0);
            let cuts = [1.0, 2.0, 3.5, 5.0, 8.0, 20.0].map(|d| cutback(&stage, p, d));
            assert!((0.7..0.9).contains(&cuts[0]));
            assert!(cuts.windows(2).all(|pair| pair[0] >= pair[1]));
            assert_eq!(cuts[4..], [0.0, 0.0]);
            assert_eq!(cuts[2], cutback(&stage, p, 3.5));
            min = min.min(cuts[2]);
            max = max.max(cuts[2]);
        }
        assert!(max - min > 0.1);
    }

    #[test]
    fn bank_clearance_excludes_the_ford_and_matches_between_tiles() {
        let mut stage = course();
        let ford = stage.rivers.iter().find(|r| r.ford).unwrap();
        let p = ford.pts[ford.pts.len() / 2];
        let center = Vec2::new(p.x, p.y).round();
        let tile = |stage: &Stage, origin| {
            let mut field = [100.0f32; 17 * 17];
            banks(stage, origin, 17, 17, |i, edge| field[i] = field[i].min(edge));
            field
        };
        let origin = center - Vec2::splat(16.0);
        let whole = tile(&stage, origin);
        let right = tile(&stage, origin + Vec2::X * 16.0);
        assert!(whole[8 * 17 + 8] < 0.0);
        for row in 0..17 {
            assert!((whole[row * 17 + 8] - right[row * 17]).abs() < 1e-4);
        }
        for river in &mut stage.rivers {
            river.wet.fill(0);
        }
        assert!(tile(&stage, origin).iter().all(|d| *d == 100.0));
    }
}
