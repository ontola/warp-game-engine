//! How much of its surroundings each point of a fitted head sees: little in
//! the corners of the eyes, the nostrils, between the lips and under the
//! chin. Baked with the skin, since a head's shape does not change.
use super::warp_skin::{FACE, METRES};
use glam::{Vec2, Vec3};
use render::humans::BodyVertex;

/// Directions looked at, evenly over the sphere.
const WAYS: usize = 160;
/// Texel of the depth pictures, metres.
const CELL: f32 = 0.0011;
/// What stands less far in front of a point than this is its own surface.
const SLACK: f32 = 0.0008;

/// One value per vertex of `body`, 1 in the open; 1 as well for all that is
/// not skin of the face or neck. `eyes`: the eye midpoint.
pub(super) fn openness(body: &[BodyVertex], indices: &[u32], eyes: Vec3) -> Vec<f32> {
    let at: Vec<Vec3> = body.iter().map(|v| (v.position - eyes) * METRES).collect();
    let near = |i: usize| at[i].y > -0.24;
    let solid: Vec<[usize; 3]> = indices.chunks_exact(3).map(|t| [0, 1, 2].map(|k| t[k] as usize))
        .filter(|t| matches!(body[t[0]].material, FACE | 4 | 6 | 12) && t.iter().all(|&i| near(i))).collect();
    let mut seen = vec![None; body.len()];
    for &i in solid.iter().flatten() {
        if matches!(body[i].material, FACE | 4) {
            seen[i] = Some(());
        }
    }
    let points: Vec<usize> = (0..body.len()).filter(|&i| seen[i].is_some()).collect();
    if points.is_empty() {
        return vec![1.; body.len()];
    }
    let ways: Vec<Vec3> = (0..WAYS).map(|i| {
        let y = 1. - 2. * (i as f32 + 0.5) / WAYS as f32;
        let (s, c) = (i as f32 * 2.399_963_2).sin_cos();
        let r = (1. - y * y).sqrt();
        Vec3::new(r * c, y, r * s)
    }).collect();
    let share = WAYS.div_ceil(render::par::workers().max(1));
    let mut sums = vec![vec![[0f32; 2]; points.len()]; ways.chunks(share).len()];
    render::par::scope(|scope| {
        for (ways, sums) in ways.chunks(share).zip(&mut sums) {
            let (at, solid, points) = (&at, &solid, &points);
            scope.spawn(move || for &way in ways {
                look(way, body, at, solid, points, sums);
            });
        }
    });
    let mut open = vec![1.; body.len()];
    for (k, &i) in points.iter().enumerate() {
        let [free, all] = sums.iter().fold([0f32; 2], |[a, b], s| [a + s[k][0], b + s[k][1]]);
        if all > 0. {
            open[i] = free / all;
        }
    }
    open
}

/// Add what `points` see towards `way`: free share and weight.
fn look(way: Vec3, body: &[BodyVertex], at: &[Vec3], solid: &[[usize; 3]], points: &[usize], sums: &mut [[f32; 2]]) {
    let (right, up) = way.any_orthonormal_pair();
    let flat = |p: Vec3| Vec2::new(p.dot(right), p.dot(up)) / CELL;
    let (lo, hi) = solid.iter().flatten().fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(lo, hi), &i| (lo.min(flat(at[i])), hi.max(flat(at[i]))));
    let lo = lo.floor() - 2.;
    let (w, h) = ((hi.x - lo.x) as usize + 4, (hi.y - lo.y) as usize + 4);
    let mut far = vec![f32::NEG_INFINITY; w * h];
    for t in solid {
        let [a, b, c] = t.map(|i| flat(at[i]) - lo);
        let [da, db, dc] = t.map(|i| at[i].dot(way));
        let area = (b - a).perp_dot(c - a);
        if area.abs() < 1e-6 {
            continue;
        }
        let (from, to) = (a.min(b).min(c).floor(), a.max(b).max(c).ceil());
        for y in from.y as usize..=to.y as usize {
            for x in from.x as usize..=to.x as usize {
                let q = Vec2::new(x as f32, y as f32);
                let u = (b - q).perp_dot(c - q) / area;
                let v = (c - q).perp_dot(a - q) / area;
                let s = 1. - u - v;
                if u >= -1e-4 && v >= -1e-4 && s >= -1e-4 {
                    let cell = &mut far[y * w + x];
                    *cell = cell.max(da * u + db * v + dc * s);
                }
            }
        }
    }
    for (sum, &i) in sums.iter_mut().zip(points) {
        let facing = body[i].normal.dot(way);
        if facing <= 0.02 {
            continue;
        }
        // Off the surface, so that a slope is not in its own way.
        let p = at[i] + body[i].normal * 0.0012;
        let q = flat(p) - lo;
        let (base, f) = (q.floor(), q.fract());
        let depth = p.dot(way) + SLACK;
        let free = |dx: usize, dy: usize| f32::from(u8::from(far[(base.y as usize + dy) * w + base.x as usize + dx] <= depth));
        let open = (free(0, 0) * (1. - f.x) + free(1, 0) * f.x) * (1. - f.y) + (free(0, 1) * (1. - f.x) + free(1, 1) * f.x) * f.y;
        sum[0] += facing * open;
        sum[1] += facing;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_face_is_open_and_its_hollows_are_not() {
        let person = render::humans::Instance::person(3, Vec3::ZERO, 0., &Default::default());
        let (body, indices) = person.fitted_mesh(false);
        let eyes = super::super::warp_human::eye_midpoint(&body);
        let open = openness(&body, &indices, eyes);
        let around = |at: Vec3, reach: f32| {
            let near: Vec<f32> = body.iter().zip(&open)
                .filter(|(v, _)| v.material == FACE && ((v.position - eyes) * METRES).distance(at) < reach).map(|(_, o)| *o).collect();
            assert!(!near.is_empty());
            near.iter().sum::<f32>() / near.len() as f32
        };
        let forehead = body.iter().zip(&open).filter(|(v, _)| {
            let p = (v.position - eyes) * METRES;
            v.material == FACE && p.y > 0.03 && p.y < 0.06 && p.x.abs() < 0.03 && p.z > 0.
        }).map(|(_, o)| *o).fold(1., f32::min);
        assert!(forehead > 0.85, "{forehead}");
        // Where the eye meets the nose.
        let corner = around(Vec3::new(0.017, -0.002, 0.002), 0.010);
        assert!(corner < 0.75, "{corner}");
        assert!(open.iter().all(|o| (0. ..=1.).contains(o)));
    }
}
