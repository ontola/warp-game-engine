//! How much of its surroundings each point of a fitted head sees: little in
//! the corners of the eyes, the nostrils, between the lips and under the
//! chin. Baked with the skin, since a head's shape does not change.
use super::warp_skin::{FACE, METRES, smooth};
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
    let mut open = seen(body, indices, &at, |i| at[i].y > -0.24, |_| true);
    // What is folded away over an open eye only shows when that is shut.
    let shut: Vec<Vec3> = body.iter().zip(&at).map(|(v, p)| *p + v.lid_closure * METRES).collect();
    let lids = seen(body, indices, &shut, |i| shut[i].length() < 0.075, |i| body[i].lid_closure != Vec3::ZERO);
    for ((o, lid), _) in open.iter_mut().zip(lids).zip(body).filter(|(_, v)| v.lid_closure != Vec3::ZERO) {
        *o += (lid - *o).max(0.) * smooth(0.85, 0.45, *o);
    }
    open
}

/// `openness` of the points `wanted` with the body's vertices `at`, among
/// what is `near`.
fn seen(body: &[BodyVertex], indices: &[u32], at: &[Vec3], near: impl Fn(usize) -> bool, wanted: impl Fn(usize) -> bool) -> Vec<f32> {
    let solid: Vec<[usize; 3]> = indices.chunks_exact(3).map(|t| [0, 1, 2].map(|k| t[k] as usize))
        .filter(|t| matches!(body[t[0]].material, FACE | 4 | 6 | 12) && t.iter().all(|&i| near(i))).collect();
    let mut seen = vec![None; body.len()];
    for &i in solid.iter().flatten() {
        if matches!(body[i].material, FACE | 4) && wanted(i) {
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
            let (solid, points) = (&solid, &points);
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
    let far = Picture::of(solid.iter().map(|t| t.map(|i| flat(at[i]).extend(at[i].dot(way)))));
    for (sum, &i) in sums.iter_mut().zip(points) {
        let facing = body[i].normal.dot(way);
        if facing <= 0.02 {
            continue;
        }
        // Off the surface, so that a slope is not in its own way.
        let p = at[i] + body[i].normal * 0.0012;
        let open = 1. - far.covers(flat(p), p.dot(way) + SLACK);
        sum[0] += facing * open;
        sum[1] += facing;
    }
}

/// How much of `skin` stands before each of `points` on each side (+x, -x,
/// +y, -y, +z, -z), as an optical depth: that of the share of a wide cone
/// it covers, up to `deepest` where it covers all.
pub(super) fn behind_skin(points: &[Vec3], skin: &[[Vec3; 3]], deepest: f32) -> Vec<[f32; 6]> {
    /// Texel of the depth pictures, metres.
    const COARSE: f32 = 0.0015;
    let share = |side: usize| {
        let axis = Vec3::AXES[side / 2] * if side.is_multiple_of(2) { 1. } else { -1. };
        let (a, b) = axis.any_orthonormal_pair();
        let mut hidden = vec![0f32; points.len()];
        let ways: Vec<Vec3> = std::iter::once(axis).chain((0..8).map(|i| {
            let (s, c) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            (axis + (a * c + b * s) * if i % 2 == 0 { 0.45 } else { 0.95 }).normalize()
        })).collect();
        for &way in &ways {
            let (right, up) = way.any_orthonormal_pair();
            let flat = |p: Vec3| Vec2::new(p.dot(right), p.dot(up)) / COARSE;
            let far = Picture::of(skin.iter().map(|t| t.map(|p| flat(p).extend(p.dot(way)))));
            for (h, &p) in hidden.iter_mut().zip(points) {
                *h += far.covers(flat(p), p.dot(way) + 0.002) / ways.len() as f32;
            }
        }
        hidden
    };
    let mut sides: Vec<Vec<f32>> = vec![Vec::new(); 6];
    render::par::scope(|scope| {
        for (side, out) in sides.iter_mut().enumerate() {
            let share = &share;
            scope.spawn(move || *out = share(side));
        }
    });
    (0..points.len()).map(|i| std::array::from_fn(|side| (-2.5 * (1. - sides[side][i]).max(1e-9).ln()).clamp(0., deepest))).collect()
}

/// The farthest of a set of triangles, seen along one direction.
struct Picture { lo: Vec2, w: usize, h: usize, far: Vec<f32> }

impl Picture {
    /// Corners in texels, with their distance along the direction.
    fn of(triangles: impl Iterator<Item = [Vec3; 3]> + Clone) -> Self {
        let (lo, hi) = triangles.clone().flatten().fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(lo, hi), p| (lo.min(p.truncate()), hi.max(p.truncate())));
        if lo.x > hi.x {
            return Self { lo: Vec2::ZERO, w: 0, h: 0, far: Vec::new() };
        }
        let lo = lo.floor() - 2.;
        let (w, h) = ((hi.x - lo.x) as usize + 4, (hi.y - lo.y) as usize + 4);
        let mut far = vec![f32::NEG_INFINITY; w * h];
        for t in triangles {
            let [a, b, c] = t.map(|p| p.truncate() - lo);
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
                        *cell = cell.max(t[0].z * u + t[1].z * v + t[2].z * s);
                    }
                }
            }
        }
        Self { lo, w, h, far }
    }

    /// How much of the texel around `at` lies farther than `depth`.
    fn covers(&self, at: Vec2, depth: f32) -> f32 {
        let q = at - self.lo;
        let (base, f) = (q.floor(), q - q.floor());
        if base.min_element() < 0. || base.x as usize + 1 >= self.w || base.y as usize + 1 >= self.h {
            return 0.;
        }
        let hit = |dx: usize, dy: usize| f32::from(u8::from(self.far[(base.y as usize + dy) * self.w + base.x as usize + dx] > depth));
        (hit(0, 0) * (1. - f.x) + hit(1, 0) * f.x) * (1. - f.y) + (hit(0, 1) * (1. - f.x) + hit(1, 1) * f.x) * f.y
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

    #[test]
    fn a_nose_stands_over_the_upper_lip_and_a_head_before_what_is_behind_it() {
        let person = render::humans::Instance::person(3, Vec3::ZERO, 0., &Default::default());
        let (body, indices) = person.fitted_mesh(false);
        let eyes = super::super::warp_human::eye_midpoint(&body);
        let skin = super::super::warp_hair::head_triangles(&body, &indices, eyes);
        // The tip of the nose, a point under it and one on the forehead.
        let nose = skin.iter().flatten().filter(|p| p.x.abs() < 0.01 && p.y < -0.02 && p.y > -0.06).copied().reduce(|a, b| if b.z > a.z { b } else { a }).unwrap();
        let before = |x: f32, y: f32| {
            let z = skin.iter().flatten().filter(|p| (p.x - x).abs() < 0.006 && (p.y - y).abs() < 0.006).map(|p| p.z).fold(f32::MIN, f32::max);
            Vec3::new(x, y, z + 0.004)
        };
        let points = [before(0., nose.y - 0.018), before(0., 0.045), Vec3::new(0., nose.y, nose.z + 0.05)];
        let [lip, brow, free] = <[[f32; 6]; 3]>::try_from(behind_skin(&points, &skin, 64.)).unwrap();
        assert!(lip[2] > 1.5 && lip[2] > 2. * brow[2], "up from the lip {} and the forehead {}", lip[2], brow[2]);
        assert!(lip[4] < 0.2, "ahead of the lip {}", lip[4]);
        for p in [lip, brow] {
            assert!(p[5] > 8., "behind it all: {}", p[5]);
        }
        assert!(free[..5].iter().all(|&d| d < 0.5), "{free:?}");
    }
}
