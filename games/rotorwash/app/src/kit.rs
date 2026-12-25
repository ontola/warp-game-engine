//! Small modelling kit for hard-surface parts: boxes with rounded edges,
//! turned (lathe) parts, tubes along a path and lofted grips, all with
//! smooth normals and texture coordinates in metres over `TILE`, so the
//! baked paint (bake.rs) keeps its real size on every part.
use glam::{Affine3A, Mat3, Quat, Vec2, Vec3};
use render::cluster::Vertex;
use render::primitives::Primitive;

/// Metres one repeat of a surface texture covers.
pub const TILE: f32 = 0.35;

fn vertex(pos: Vec3, normal: Vec3, uv: Vec2) -> Vertex { Vertex { pos: pos.to_array(), normal: normal.to_array(), uv: uv.to_array() } }

pub fn place(mut p: Primitive, xf: Affine3A) -> Primitive {
    let normal = xf.matrix3.inverse().transpose();
    for v in &mut p.vertices {
        v.pos = xf.transform_point3(Vec3::from(v.pos)).to_array();
        v.normal = (normal * Vec3::from(v.normal)).normalize_or(Vec3::Y).to_array();
    }
    p
}

pub fn at(c: Vec3) -> Affine3A { Affine3A::from_translation(c) }
pub fn turned(rot: Quat, c: Vec3) -> Affine3A { Affine3A::from_rotation_translation(rot, c) }

/// A frame whose +Y is `up` and whose +X stays as close to body +X as it can:
/// what sits on a panel face with its label upright.
pub fn face(c: Vec3, up: Vec3) -> Affine3A {
    let y = up.normalize();
    let x = (Vec3::X - y * y.x).try_normalize().unwrap_or(Vec3::Z);
    Affine3A::from_mat3_translation(Mat3::from_cols(x, y, x.cross(y)), c)
}

/// A box of `size` whose edges and corners are rounded with radius `r` in
/// at most `seg` steps (1 is a chamfer with smooth shading); edges too fine
/// to see round get fewer.
pub fn rbox(material: u32, xf: Affine3A, size: Vec3, r: f32, seg: usize) -> Primitive {
    let h = size * 0.5;
    let r = r.min(h.min_element() * 0.98).max(1e-5);
    let seg = seg.min(if r < 0.006 { 1 } else if r < 0.025 { 2 } else { 3 });
    let mut p = Primitive { material, ..Default::default() };
    // Parameter along one axis: two flat ends, each with `seg` steps of arc
    // up to the 45 degree line it shares with the next face.
    let steps = |half: f32| -> Vec<f32> {
        let arc: Vec<f32> = (0..=seg).map(|k| r * (std::f32::consts::FRAC_PI_4 * k as f32 / seg as f32).tan()).collect();
        let inner = half - r;
        arc.iter().rev().map(|a| -inner - a).chain(arc.iter().map(|a| inner + a)).collect()
    };
    let shift = Vec3::from(xf.translation);
    for i in 0..3 {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        let (us, vs) = (steps(h[j]), steps(h[k]));
        for s in [-1.0f32, 1.0] {
            let base = p.vertices.len() as u32;
            for &v in &vs {
                for &u in &us {
                    let mut q = Vec3::ZERO;
                    q[i] = h[i] * s;
                    q[j] = u;
                    q[k] = v;
                    let core = q.clamp(-(h - Vec3::splat(r)), h - Vec3::splat(r));
                    let n = (q - core).normalize();
                    let uv = Vec2::new(u + shift[j] * 1.7 + shift[i] * 3.1, v + shift[k] * 1.3) / TILE;
                    p.vertices.push(vertex(core + n * r, n, uv));
                }
            }
            grid(&mut p, base, us.len() as u32, vs.len() as u32);
        }
    }
    place(p.along_normals(), xf)
}

/// Two triangles for every cell of a `w` by `h` block of vertices.
fn grid(p: &mut Primitive, base: u32, w: u32, h: u32) {
    for y in 0..h - 1 {
        for x in 0..w - 1 {
            let a = base + y * w + x;
            p.indices.extend([a, a + 1, a + w + 1, a, a + w + 1, a + w]);
        }
    }
}

/// Turn `profile` (radius, height) round the Y axis. Corners sharper than
/// about 35 degrees stay crisp.
pub fn lathe(material: u32, profile: &[(f32, f32)], sides: u32, xf: Affine3A) -> Primitive {
    let mut p = Primitive { material, ..Default::default() };
    let normals: Vec<Vec2> = profile.windows(2).map(|w| {
        let d = Vec2::new(w[1].0 - w[0].0, w[1].1 - w[0].1);
        Vec2::new(d.y, -d.x).normalize_or(Vec2::Y)
    }).collect();
    let mut length = 0.0;
    for (k, w) in profile.windows(2).enumerate() {
        let n = normals[k];
        let soft = |other: Option<&Vec2>| other.filter(|o| o.dot(n) > 0.82).map_or(n, |o| (*o + n).normalize());
        let (na, nb) = (soft(k.checked_sub(1).and_then(|i| normals.get(i))), soft(normals.get(k + 1)));
        let step = Vec2::new(w[1].0 - w[0].0, w[1].1 - w[0].1).length();
        let base = p.vertices.len() as u32;
        for (q, n, along) in [(w[0], na, length), (w[1], nb, length + step)] {
            for i in 0..=sides {
                let (s, c) = (i as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
                let around = i as f32 / sides as f32 * std::f32::consts::TAU * q.0.max(0.004);
                p.vertices.push(vertex(Vec3::new(c * q.0, q.1, s * q.0), Vec3::new(c * n.x, n.y, s * n.x), Vec2::new(around, along) / TILE));
            }
        }
        grid(&mut p, base, sides + 1, 2);
        length += step;
    }
    place(p.along_normals(), xf)
}

/// A round rod between two points with slightly rounded ends.
pub fn rod(material: u32, a: Vec3, b: Vec3, r: f32) -> Primitive {
    let d = b - a;
    let l = d.length();
    let e = (r * 0.35).min(l * 0.3);
    lathe(material, &[(0.0, 0.0), (r - e, 0.0), (r, e), (r, l - e), (r - e, l), (0.0, l)], 14,
        turned(Quat::from_rotation_arc(Vec3::Y, d.normalize()), a))
}

/// A bar of `w` by `h` section from `a` to `b`; `up` says where its height
/// points, so bars that meet line up.
pub fn bar(material: u32, a: Vec3, b: Vec3, w: f32, h: f32, up: Vec3) -> Primitive {
    let z = (b - a).normalize();
    let x = up.cross(z).try_normalize().unwrap_or(Vec3::X);
    let xf = Affine3A::from_mat3_translation(Mat3::from_cols(x, z.cross(x), z), (a + b) * 0.5);
    rbox(material, xf, Vec3::new(w, h, (b - a).length() + w.min(h) * 0.7), w.min(h) * 0.22, 2)
}

/// Smooth points along a curve through `pts`.
pub fn curve(pts: &[Vec3], per: usize) -> Vec<Vec3> {
    let mut out = Vec::new();
    for i in 0..pts.len() - 1 {
        let (p0, p1, p2, p3) = (pts[i.saturating_sub(1)], pts[i], pts[i + 1], pts[(i + 2).min(pts.len() - 1)]);
        for k in 0..per {
            let t = k as f32 / per as f32;
            let (t2, t3) = (t * t, t * t * t);
            out.push(0.5 * (2.0 * p1 + (p2 - p0) * t + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2 + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t3));
        }
    }
    out.push(pts[pts.len() - 1]);
    out
}

/// A tube of radius `r` along `path` (cables, handles).
pub fn tube(material: u32, path: &[Vec3], r: f32, sides: u32) -> Primitive {
    let mut p = Primitive { material, ..Default::default() };
    let tangent = |i: usize| (path[(i + 1).min(path.len() - 1)] - path[i.saturating_sub(1)]).normalize_or(Vec3::Y);
    let mut x = tangent(0).any_orthonormal_vector();
    let mut along = 0.0;
    for (i, &c) in path.iter().enumerate() {
        let t = tangent(i);
        x = (x - t * x.dot(t)).normalize_or(t.any_orthonormal_vector());
        let y = t.cross(x);
        if i > 0 { along += (c - path[i - 1]).length(); }
        for k in 0..=sides {
            let (s, co) = (k as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
            let n = x * co + y * s;
            p.vertices.push(vertex(c + n * r, n, Vec2::new(k as f32 / sides as f32 * std::f32::consts::TAU * r, along) / TILE));
        }
    }
    grid(&mut p, 0, sides + 1, path.len() as u32);
    p.along_normals()
}

/// One section of a loft: centre, half widths across x and z, and how square
/// it is (2 an ellipse, 4 and up a rounded box).
#[derive(Clone, Copy)]
pub struct Ring { pub c: Vec3, pub rx: f32, pub rz: f32, pub square: f32 }
pub fn ring(x: f32, y: f32, z: f32, rx: f32, rz: f32, square: f32) -> Ring { Ring { c: Vec3::new(x, y, z), rx, rz, square } }

impl Ring {
    /// The point of its outline at `angle` (0 along X, a quarter turn along Z).
    pub fn point(&self, angle: f32) -> Vec3 {
        let (s, c) = angle.sin_cos();
        let e = 2.0 / self.square;
        self.c + Vec3::new(c.abs().powf(e) * c.signum() * self.rx, 0.0, s.abs().powf(e) * s.signum() * self.rz)
    }
}

/// A patch lying on a loft through `rings`: between two angles and two
/// heights, `thick` at its middle and down on the skin at its rim. `cells`
/// across and up. Tape, straps, pads.
pub fn patch(material: u32, rings: &[Ring], angle: [f32; 2], y: [f32; 2], thick: f32, cells: [u32; 2]) -> Primitive {
    let skin = |a: f32, y: f32| {
        let k = rings.iter().rposition(|r| r.c.y <= y).unwrap_or(0).min(rings.len() - 2);
        let (p, q) = (rings[k].point(a), rings[k + 1].point(a));
        p.lerp(q, ((y - p.y) / (q.y - p.y)).clamp(0.0, 1.0))
    };
    let mut p = Primitive { material, ..Default::default() };
    // Its outermost cells stand up from the skin, the rest lies level.
    let share = |i: u32, n: u32| if i == 0 { 0.0 } else if i == n { 1.0 } else { 0.03 + 0.94 * (i - 1) as f32 / (n - 2).max(1) as f32 };
    for j in 0..=cells[1] {
        for i in 0..=cells[0] {
            let (a, h) = (angle[0] + (angle[1] - angle[0]) * share(i, cells[0]), y[0] + (y[1] - y[0]) * share(j, cells[1]));
            let n = (skin(a + 0.02, h) - skin(a - 0.02, h)).cross(skin(a, h + 0.004) - skin(a, h - 0.004)).normalize_or(Vec3::Y);
            let here = skin(a, h);
            let n = if n.dot(here - rings[0].c.with_y(h)) < 0.0 { -n } else { n };
            let rim = i == 0 || j == 0 || i == cells[0] || j == cells[1];
            p.vertices.push(vertex(here + n * if rim { -0.001 } else { thick }, n, Vec2::new(a * 0.13, h) / TILE));
        }
    }
    grid(&mut p, 0, cells[0] + 1, cells[1] + 1);
    p.along_normals()
}

/// A closed skin over sections stacked along Y: grips, helmets, limbs.
pub fn loft(material: u32, rings: &[Ring], sides: u32, xf: Affine3A) -> Primitive {
    let mut p = Primitive { material, ..Default::default() };
    let at = |r: &Ring, k: u32| r.point(k as f32 / sides as f32 * std::f32::consts::TAU);
    let w = sides + 1;
    let mut along = 0.0;
    for (i, r) in rings.iter().enumerate() {
        if i > 0 { along += (r.c - rings[i - 1].c).length().max((r.rx - rings[i - 1].rx).abs()); }
        for k in 0..w {
            let (before, after) = (&rings[i.saturating_sub(1)], &rings[(i + 1).min(rings.len() - 1)]);
            let round = at(r, k + 1) - at(r, (k + sides - 1) % sides);
            let n = (at(after, k) - at(before, k)).cross(round).normalize_or(if i == 0 { Vec3::NEG_Y } else { Vec3::Y });
            let q = at(r, k);
            let n = if n.dot(q - r.c) < 0.0 { -n } else { n };
            p.vertices.push(vertex(q, n, Vec2::new(k as f32 / sides as f32 * std::f32::consts::PI * (r.rx + r.rz), along) / TILE));
        }
    }
    grid(&mut p, 0, w, rings.len() as u32);
    for (r, n) in [(&rings[0], Vec3::NEG_Y), (&rings[rings.len() - 1], Vec3::Y)] {
        let base = p.vertices.len() as u32;
        p.vertices.push(vertex(r.c, n, Vec2::ZERO));
        for k in 0..w { let q = at(r, k); p.vertices.push(vertex(q, n, Vec2::new(q.x, q.z) / TILE)); }
        for k in 0..sides { p.indices.extend([base, base + 1 + k, base + 2 + k]); }
    }
    place(p.along_normals(), xf)
}

/// A flat rectangle `w` by `h` in the frame's XZ plane facing +Y, showing the
/// texture rectangle `uv` (left, top, right, bottom; the top is -Z).
pub fn plate(material: u32, xf: Affine3A, w: f32, h: f32, uv: [f32; 4]) -> Primitive {
    let corner = |x: f32, z: f32, u: f32, v: f32| vertex(Vec3::new(x * w * 0.5, 0.0, z * h * 0.5), Vec3::Y, Vec2::new(u, v));
    let vertices = vec![corner(-1.0, -1.0, uv[0], uv[1]), corner(1.0, -1.0, uv[2], uv[1]), corner(1.0, 1.0, uv[2], uv[3]), corner(-1.0, 1.0, uv[0], uv[3])];
    place(Primitive { vertices, indices: vec![0, 1, 2, 0, 2, 3], material }.along_normals(), xf)
}

/// A domed rivet standing on +Y.
pub fn rivet(material: u32, xf: Affine3A, r: f32) -> Primitive {
    lathe(material, &[(r, 0.0), (r * 0.72, r * 0.42), (0.0, r * 0.55)], 6, xf)
}

/// Rivets every `step` metres from `a` to `b` on a surface facing `up`.
pub fn rivets(out: &mut Vec<Primitive>, material: u32, a: Vec3, b: Vec3, up: Vec3, step: f32, r: f32) {
    let n = ((b - a).length() / step).floor().max(1.0) as usize;
    let rot = Quat::from_rotation_arc(Vec3::Y, up.normalize());
    for k in 0..n { out.push(rivet(material, turned(rot, a.lerp(b, (k as f32 + 0.5) / n as f32)), r)); }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sound(p: &Primitive, name: &str) {
        for v in &p.vertices {
            assert!(v.pos.iter().chain(&v.uv).all(|x| x.is_finite()), "{name}: not finite");
            assert!((Vec3::from(v.normal).length() - 1.0).abs() < 1e-3, "{name}: normal {:?}", v.normal);
        }
        for t in p.indices.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|k| Vec3::from(p.vertices[k as usize].pos));
            let n = (b - a).cross(c - a);
            let m: Vec3 = t.iter().map(|&k| Vec3::from(p.vertices[k as usize].normal)).sum();
            assert!(n.length() < 1e-9 || n.dot(m) >= 0.0, "{name}: a triangle faces inwards");
        }
    }

    #[test]
    fn parts_are_finite_and_face_outwards() {
        let b = rbox(0, Affine3A::IDENTITY, Vec3::new(0.4, 0.2, 0.1), 0.03, 3);
        sound(&b, "rbox");
        for v in &b.vertices { assert!(Vec3::from(v.pos).abs().cmple(Vec3::new(0.2001, 0.1001, 0.0501)).all()); }
        sound(&lathe(0, &[(0.0, 0.0), (0.02, 0.0), (0.02, 0.05), (0.0, 0.06)], 12, Affine3A::IDENTITY), "lathe");
        sound(&tube(0, &curve(&[Vec3::ZERO, Vec3::Y, Vec3::new(1.0, 1.0, 0.0)], 6), 0.02, 8), "tube");
        sound(&loft(0, &[ring(0.0, 0.0, 0.0, 0.02, 0.03, 2.0), ring(0.0, 0.1, 0.01, 0.03, 0.03, 4.0)], 12, Affine3A::IDENTITY), "loft");
        sound(&bar(0, Vec3::ZERO, Vec3::new(0.2, 1.0, 0.3), 0.04, 0.06, Vec3::X), "bar");
    }

    #[test]
    fn a_face_frame_is_right_handed_and_upright() {
        for up in [Vec3::Y, Vec3::new(0.0, 0.3, 0.95), Vec3::Z] {
            let f = face(Vec3::ZERO, up);
            assert!(f.matrix3.determinant() > 0.99);
            assert!(f.transform_vector3(Vec3::X).x > 0.99, "labels read left to right");
        }
    }
}
