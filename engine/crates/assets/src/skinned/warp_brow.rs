//! Eyebrows and eyelashes: single hairs like those of a beard (warp_beard).
//! Brows ride the brow of an expression and lashes the lid of a blink.
use super::warp_hair::{BROW, GREY, GREYS, LASH, POINTS};
use super::warp_skin::{hash, noise, smooth, unit, Brows, FACE, METRES};
use glam::Vec3;
use render::humans::BodyVertex;

/// Hairs in one brow, before its shape thins them.
const BROW_HAIRS: usize = 1500;
/// Lashes on one upper lid and one lower lid.
const UPPER: usize = 100;
const LOWER: usize = 40;
/// The most strands `strands` returns.
#[cfg(test)]
pub(super) const STRANDS: usize = 2 * (BROW_HAIRS + UPPER + LOWER);

/// What the hairs of a person's brows and lids look like.
#[derive(Clone, Copy)]
pub(super) struct Look {
    pub seed: u32,
    /// How dark a brow is next to the hair of the head, and a lash.
    pub brow: f32,
    pub lash: f32,
    /// How grey the brows are, 0 to 1.
    pub grey: f32,
}

/// One edge of an eyelid from the nose outward: where it is and how far it
/// travels when the eye closes, metres.
fn rim(body: &[BodyVertex], eyes: Vec3, left: bool, upper: bool) -> Vec<(Vec3, Vec3)> {
    let lids: Vec<(Vec3, Vec3, Vec3)> = body
        .iter()
        .filter(|v| v.material == FACE && (v.position.x > eyes.x) == left)
        .map(|v| ((v.position - eyes) * METRES, v.lid_closure * METRES, v.normal))
        .collect();
    let (mut lo, mut hi) = (f32::MAX, 0f32);
    for (p, lid, _) in &lids {
        if lid.y < -0.0035 {
            (lo, hi) = (lo.min(p.x.abs()), hi.max(p.x.abs()));
        }
    }
    if lo >= hi {
        return Vec::new();
    }
    const BINS: usize = 9;
    let mut best = [None::<(f32, Vec3, Vec3)>; BINS];
    for &(p, lid, n) in &lids {
        let bin = (p.x.abs() - lo) / (hi - lo) * BINS as f32;
        // The front of the rim: the back of it lies against the eye.
        let score = if upper {
            if n.z < 0.1 || lid.y > -0.002 { continue }
            // What travels furthest, and ends lowest: at the corners all of a
            // lid travels alike.
            -lid.y - (p.y + lid.y)
        } else {
            if lid != Vec3::ZERO || n.y < 0.45 || n.z < 0.1 || p.y > 0.001 || p.y < -0.012 { continue }
            n.y * 0.01 + p.z
        };
        if (0. ..=BINS as f32).contains(&bin) {
            let slot = &mut best[(bin as usize).min(BINS - 1)];
            if slot.is_none_or(|b| score > b.0) {
                *slot = Some((score, p, lid));
            }
        }
    }
    let line: Vec<_> = best.into_iter().flatten().map(|(_, p, lid)| (p, lid)).collect();
    // The mesh is coarse there: ease its corners.
    (0..line.len())
        .map(|i| {
            let (a, b, c) = (line[i.saturating_sub(1)], line[i], line[(i + 1).min(line.len() - 1)]);
            if i == 0 || i + 1 == line.len() { b } else { ((a.0 + b.0 * 2. + c.0) * 0.25, (a.1 + b.1 * 2. + c.1) * 0.25) }
        })
        .collect()
}

/// Where the upper lashes stand on the right and the left lid, from the nose
/// outward, metres from between the eyes.
/// And how far they travel when it closes.
pub(super) fn lash_lines(body: &[BodyVertex], eyes: Vec3) -> [Vec<(Vec3, Vec3)>; 2] {
    [false, true].map(|left| rim(body, eyes, left, true))
}

/// Strands of POINTS points as `warp_hair::strands` returns them, and for
/// every point how it rides the face: of a brow the share of its lift, of a
/// lash its root's travel when the eye closes (metres).
pub(super) fn strands(body: &[BodyVertex], indices: &[u32], eyes: Vec3, skull: f32, brows: &Brows, look: Look) -> (Vec<[f32; 4]>, Vec<Vec3>) {
    let (mut out, mut rides) = (Vec::new(), Vec::new());
    let mut push = |points: [Vec3; POINTS], shade: f32, ride: Vec3| {
        for p in points {
            let q = p / METRES + eyes;
            out.push([q.x / skull, q.y, q.z / skull, shade]);
            rides.push(ride);
        }
    };
    let metres = |p: Vec3| (p - eyes) * METRES;
    let triangles: Vec<([&BodyVertex; 3], f32)> = indices
        .chunks_exact(3)
        .map(|t| [0, 1, 2].map(|k| &body[t[k] as usize]))
        .filter(|t| t[0].material == FACE)
        .filter_map(|t| {
            let p = t.map(|v| metres(v.position));
            let c = (p[0] + p[1] + p[2]) / 3.;
            let near = brows.spans.iter().any(|(lo, hi)| {
                c.x > lo.x - 0.008 && c.x < hi.x + 0.008 && c.y > lo.y - 0.008 && c.y < hi.y + 0.008 && c.z > lo.z - 0.015
            });
            near.then(|| (t, 0.5 * (p[1] - p[0]).cross(p[2] - p[0]).length()))
        })
        .collect();
    let area: f32 = triangles.iter().map(|t| t.1).sum();
    let per_area = 2. * BROW_HAIRS as f32 / area.max(1e-6);
    let (mut owed, mut id) = (0., look.seed ^ 0xb20c);
    for (t, area) in &triangles {
        owed += area * per_area;
        while owed >= 1. {
            owed -= 1.;
            id = hash(id.wrapping_add(0x9e37_79b9));
            let roll = |k: u32| unit(hash(id ^ k.wrapping_mul(0x85eb_ca6b)));
            let (mut u, mut v) = (roll(1), roll(2));
            if u + v > 1. {
                (u, v) = (1. - u, 1. - v);
            }
            let w = 1. - u - v;
            let root = metres(t[0].position * w + t[1].position * u + t[2].position * v);
            let Some((along, off, body)) = brows.place(root) else { continue };
            if body < roll(3).max(0.04) {
                continue;
            }
            let normal = (t[0].normal * w + t[1].normal * u + t[2].normal * v).normalize_or(Vec3::Z);
            let ride = t[0].expression[1] * w + t[1].expression[1] * u + t[2].expression[1] * v;
            let side = root.x.signum();
            // Up at the nose, outward along the arch, a little down at the
            // tail; the upper and lower hairs lean towards the middle.
            let tuft = noise(root, 0.004, look.seed ^ 0xb22);
            let angle = Brows::angle(along) - 0.45 * off + 0.5 * (roll(4) - 0.5) + 0.25 * tuft;
            let comb = Vec3::new(side * angle.cos(), angle.sin(), 0.);
            let lie = (comb - normal * comb.dot(normal)).normalize_or(Vec3::X * side);
            let length = (0.0052 + 0.0026 * smooth(0., 0.3, along) - 0.0030 * smooth(0.6, 1., along)) * (0.65 + 0.5 * roll(5)) * (0.6 + 0.4 * body);
            let step = length / (POINTS - 1) as f32;
            let mut dir = (lie + normal * (0.18 + 0.22 * roll(6))).normalize();
            let bend = lie * -side * angle.sin() * 10. + Vec3::new(roll(7) - 0.5, roll(8) - 0.5, 0.) * 50.;
            let mut p = root - normal * 0.0003;
            let mut points = [p; POINTS];
            for point in &mut points[1..] {
                p += dir * step;
                *point = p;
                dir = (dir + bend * step - normal * 45. * step).normalize();
                dir = (dir + normal * (0.05 - dir.dot(normal)).max(0.)).normalize();
            }
            let grey = (look.grey * (1. + 1.4 * (roll(9) - 0.5))).clamp(0., 1.);
            push(points, look.brow * (0.75 + 0.5 * roll(10)) + GREY * (grey * GREYS).round() + BROW, Vec3::X * ride);
        }
    }
    for (left, side) in [(false, -1.), (true, 1.)] {
        for (upper, count) in [(true, UPPER), (false, LOWER)] {
            let line = rim(body, eyes, left, upper);
            if line.len() < 4 {
                continue;
            }
            for k in 0..count {
                id = hash(id.wrapping_add(0x9e37_79b9));
                let roll = |k: u32| unit(hash(id ^ k.wrapping_mul(0x85eb_ca6b)));
                let u = (k as f32 + 0.2 + 0.6 * roll(1)) / count as f32;
                let at = u * (line.len() - 1) as f32;
                let i = (at as usize).min(line.len() - 2);
                let (root, travel) = (line[i].0.lerp(line[i + 1].0, at - i as f32), line[i].1.lerp(line[i + 1].1, at - i as f32));
                // They fan out from the eye, stand in little groups and are
                // longest towards the outer corner.
                let fan = side * (1.15 * (u - 0.38)) + 0.22 * noise(Vec3::splat(u), 0.055, look.seed ^ 0x1a5) + 0.16 * (roll(2) - 0.5);
                let ends = smooth(0., 0.18, u) * smooth(1., 0.90, u);
                let (length, start, curl) = if upper {
                    (0.0062 + 0.0030 * u, -0.28, 1.25 + 0.3 * roll(3))
                } else {
                    (0.0028 + 0.0012 * u, -0.45, -0.45)
                };
                let length = length * (0.45 + 0.55 * ends) * (0.55 + 0.5 * roll(4));
                let step = length / (POINTS - 1) as f32;
                let mut p = root + if upper { Vec3::Z * 0.0006 * (roll(5) - 0.8) } else { Vec3::ZERO };
                let mut points = [p; POINTS];
                for (k, point) in points.iter_mut().enumerate().skip(1) {
                    let t = k as f32 / (POINTS - 1) as f32;
                    p += Vec3::new(fan, start + curl * t, 1.).normalize() * step;
                    *point = p;
                }
                push(points, look.lash * (0.85 + 0.3 * roll(6)) + LASH, travel);
            }
        }
    }
    (out, rides)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brows_stand_over_the_eyes_and_lashes_on_the_lids() {
        for seed in 0..12 {
            let person = render::humans::Instance::person(seed, Vec3::ZERO, 0., &Default::default());
            let (body, indices) = person.fitted_mesh(false);
            let eyes = super::super::warp_human::eye_midpoint(&body);
            let brows = Brows::of(&body, eyes, Vec3::splat(0.1), 0.5);
            let look = Look { seed: seed as u32, brow: 0.8, lash: 0.3, grey: 0. };
            let (points, rides) = strands(&body, &indices, eyes, 1., &brows, look);
            assert_eq!(points.len(), rides.len());
            assert!(points.len() / POINTS <= STRANDS, "{}", points.len() / POINTS);
            let (mut brow, mut upper, mut lower) = ([0; 2], [0; 2], [0; 2]);
            for (strand, ride) in points.chunks_exact(POINTS).zip(rides.chunks_exact(POINTS)) {
                let p = (Vec3::new(strand[0][0], strand[0][1], strand[0][2]) - eyes) * METRES;
                let side = usize::from(p.x > 0.);
                if strand[0][3] < LASH {
                    brow[side] += 1;
                    assert!(p.y > 0.002 && ride[0].x > 0., "{seed}: brow at {p}, riding {}", ride[0].x);
                } else if ride[0].y < 0. {
                    upper[side] += 1;
                } else {
                    lower[side] += 1;
                    assert!(p.y < 0.002 && p.y > -0.012, "{seed}: lower lash at {p}");
                }
            }
            assert!(brow.iter().all(|n| (150..=BROW_HAIRS).contains(n)), "{seed}: {brow:?}");
            assert_eq!((upper, lower), ([UPPER; 2], [LOWER; 2]), "{seed}");
        }
    }
}
