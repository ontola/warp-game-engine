//! The houses of the village on the valley road: chalets with a balcony, small
//! plastered houses, barns and a chapel, each from a few hundred to a few
//! thousand triangles. Sizes come from `rotorwash::village`, so that what is
//! drawn is what is hit. The floor is y = 0, the front looks towards -Z, and a
//! plinth goes down into the slope.
use crate::kit::{at, bar, lathe, rod, turned};
use glam::{Affine3A, Quat, Vec3};
use render::cluster::Vertex;
use render::primitives::Primitive;
use rotorwash::village::{HouseKind, TOWER};

fn v(x: f32, y: f32, z: f32) -> Vec3 { Vec3::new(x, y, z) }

/// Material indices.
#[derive(Clone, Copy)]
pub struct Look { pub plaster: u32, pub stone: u32, pub timber: u32, pub roof: u32, pub glass: u32, pub frame: u32, pub shutter: u32, pub flowers: u32, pub metal: u32 }

/// How deep the plinth goes.
const DEEP: f32 = 4.5;

/// A flat polygon, seen from the side it turns anticlockwise on.
fn flat(material: u32, points: &[Vec3]) -> Primitive {
    let normal = (points[1] - points[0]).cross(points[2] - points[0]).normalize_or(Vec3::Y);
    let along = (points[1] - points[0]).normalize_or(Vec3::X);
    let up = normal.cross(along);
    Primitive { material, vertices: points.iter().map(|p| Vertex { pos: p.to_array(), normal: normal.to_array(), uv: [p.dot(along) * 0.5, p.dot(up) * 0.5] }).collect(),
        indices: (1..points.len() as u32 - 1).flat_map(|i| [0, i, i + 1]).collect(), ..Default::default() }
}

/// A box with sharp edges: a house has hundreds.
fn block(material: u32, xf: Affine3A, size: Vec3) -> Primitive {
    let mut out = Primitive { material, ..Default::default() };
    for n in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z] {
        let a = if n.y == 0.0 { Vec3::Y } else { Vec3::X };
        let b = n.cross(a);
        let corner = |s: f32, t: f32| xf.transform_point3((n + a * s + b * t) * size * 0.5);
        let side = flat(material, &[corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)]);
        let base = out.vertices.len() as u32;
        out.indices.extend(side.indices.iter().map(|i| i + base));
        out.vertices.extend(side.vertices);
    }
    out
}

/// A window in a wall that looks along `out`: glass, a frame with a cross,
/// a sill, and shutters beside it.
fn window(o: &mut Vec<Primitive>, m: &Look, c: Vec3, out: Vec3, w: f32, h: f32, shutters: bool, flowers: bool) {
    let q = Quat::from_rotation_arc(Vec3::NEG_Z, out);
    let put = |x: f32, y: f32, z: f32| turned(q, c + q * v(x, y, -z));
    o.push(block(m.glass, put(0.0, 0.0, 0.0), v(w, h, 0.05)));
    for (x, y, sx, sy) in [(-w * 0.5, 0.0, 0.09, h + 0.09), (w * 0.5, 0.0, 0.09, h + 0.09), (0.0, h * 0.5, w, 0.09), (0.0, -h * 0.5, w, 0.09), (0.0, 0.0, 0.05, h), (0.0, h * 0.12, w, 0.05)] {
        o.push(block(m.frame, put(x, y, 0.03), v(sx, sy, 0.09)));
    }
    if shutters { for s in [-1.0f32, 1.0] { o.push(block(m.shutter, put(s * (w * 0.76 + 0.07), 0.0, 0.03), v(w * 0.5, h + 0.08, 0.05))); } }
    if flowers {
        o.push(block(m.timber, put(0.0, -h * 0.5 - 0.17, 0.17), v(w + 0.2, 0.18, 0.22)));
        o.push(block(m.flowers, put(0.0, -h * 0.5 - 0.03, 0.19), v(w + 0.16, 0.16, 0.25)));
    }
}

/// Walls with a gable at either end, from `low` up.
fn walls(o: &mut Vec<Primitive>, material: u32, w: f32, d: f32, low: f32, eaves: f32, ridge: f32) {
    for s in [-1.0f32, 1.0] {
        let p = |x: f32, y: f32| v(-s * x, y, s * d);
        let gable = [p(w, low), p(-w, low), p(-w, eaves), p(0.0, ridge), p(w, eaves)];
        o.push(flat(material, &gable));
        let q = |z: f32, y: f32| v(s * w, y, s * z);
        o.push(flat(material, &[q(d, low), q(-d, low), q(-d, eaves), q(d, eaves)]));
    }
}

/// Two slabs that meet at the ridge, over the walls by `over`, on rafters.
fn roof(o: &mut Vec<Primitive>, m: &Look, w: f32, d: f32, eaves: f32, ridge: f32, over: f32) {
    let rise = (ridge - eaves) / w;
    let slope = rise.atan();
    let long = (w + over) / slope.cos();
    for s in [-1.0f32, 1.0] {
        let turn = Quat::from_rotation_z(-s * slope);
        let mid = |x: f32| v(s * x, ridge - rise * x, 0.0);
        o.push(block(m.roof, turned(turn, mid((w + over) * 0.5) + turn * Vec3::Y * 0.13), v(long, 0.16, (d + over) * 2.0)));
        // The purlins' ends and the board along the gable.
        for z in [-1.0f32, 1.0] {
            o.push(block(m.timber, turned(turn, mid((w + over) * 0.5) + v(0.0, 0.0, z * (d + over - 0.05))), v(long, 0.26, 0.08)));
            for x in [0.02, 0.5, 0.97] { let p = mid(w * x); o.push(bar(m.timber, p + v(0.0, -0.14, z * (d - 0.2)), p + v(0.0, -0.14, z * (d + over - 0.1)), 0.18, 0.22, Vec3::Y)); }
        }
        let gutter = mid(w + over - 0.02);
        o.push(rod(m.metal, gutter + v(0.0, 0.0, -(d + over)), gutter + v(0.0, 0.0, d + over), 0.07));
    }
    o.push(block(m.roof, at(v(0.0, ridge + 0.2, 0.0)), v(0.34, 0.12, (d + over) * 2.0)));
}

fn door(o: &mut Vec<Primitive>, m: &Look, c: Vec3, w: f32, h: f32) {
    o.push(block(m.shutter, at(c + v(0.0, h * 0.5, -0.02)), v(w, h, 0.08)));
    for s in [-1.0f32, 1.0] { o.push(block(m.frame, at(c + v(s * (w * 0.5 + 0.06), h * 0.5, -0.04)), v(0.12, h + 0.1, 0.12))); }
    o.push(block(m.frame, at(c + v(0.0, h + 0.06, -0.04)), v(w + 0.24, 0.12, 0.12)));
    o.push(block(m.stone, at(c + v(0.0, -0.08, -0.55)), v(w + 0.6, 0.18, 1.0)));
}

fn chimney(o: &mut Vec<Primitive>, m: &Look, x: f32, z: f32, low: f32, top: f32) {
    o.push(block(m.plaster, at(v(x, (low + top) * 0.5, z)), v(0.7, top - low, 0.7)));
    o.push(block(m.stone, at(v(x, top + 0.05, z)), v(0.9, 0.12, 0.9)));
    o.push(block(m.metal, at(v(x, top + 0.3, z)), v(0.3, 0.4, 0.3)));
}

fn sides(o: &mut Vec<Primitive>, m: &Look, w: f32, d: f32, y: f32, flowers: bool) {
    for s in [-1.0f32, 1.0] { for z in [-0.55f32, 0.05, 0.6] { window(o, m, v(s * (w + 0.02), y, z * d), v(s, 0.0, 0.0), 0.85, 1.1, true, flowers); } }
}

pub fn shape(kind: HouseKind, m: &Look) -> Vec<Primitive> {
    let (half, eaves, ridge) = kind.size();
    let (w, d) = (half.x, half.y);
    let front = -d;
    let mut o = Vec::new();
    o.push(block(m.stone, at(v(0.0, (0.35 - DEEP) * 0.5, 0.0)), v(w * 2.0 + 0.3, 0.35 + DEEP, d * 2.0 + 0.3)));
    match kind {
        HouseKind::Chalet => {
            // Plaster below, dark timber above that stands out a little.
            walls(&mut o, m.plaster, w - 0.12, d - 0.12, 0.2, 2.75, 2.8);
            o.push(block(m.timber, at(v(0.0, 2.75, 0.0)), v(w * 2.0 + 0.06, 0.22, d * 2.0 + 0.06)));
            walls(&mut o, m.timber, w, d, 2.75, eaves, ridge);
            // The logs' ends at the corners.
            for x in [-1.0f32, 1.0] { for z in [-1.0f32, 1.0] { for k in 0..6 { o.push(block(m.timber, at(v(x * (w + 0.02), 3.05 + k as f32 * 0.4, z * (d + 0.02))), v(0.42, 0.22, 0.42))); } } }
            roof(&mut o, m, w, d, eaves, ridge, 1.15);
            door(&mut o, m, v(-1.2, 0.3, front + 0.1), 1.05, 2.05);
            for x in [1.2f32, 3.4] { window(&mut o, m, v(x, 1.65, front + 0.1), Vec3::NEG_Z, 0.95, 1.15, true, true); }
            window(&mut o, m, v(-3.5, 1.65, front + 0.1), Vec3::NEG_Z, 0.95, 1.15, true, true);
            // The balcony right across the front.
            let (y, out) = (2.95, 1.25);
            o.push(block(m.timber, at(v(0.0, y, front - out * 0.5)), v(w * 2.0, 0.12, out)));
            for x in [-0.98f32, -0.33, 0.33, 0.98] {
                o.push(bar(m.timber, v(x * w, y, front - out + 0.1), v(x * w, y - 0.95, front + 0.05), 0.13, 0.13, Vec3::Z));
                o.push(block(m.timber, at(v(x * w, y + 0.5, front - out + 0.06)), v(0.12, 1.0, 0.12)));
            }
            for k in 0..3 { o.push(block(m.timber, at(v(0.0, y + 0.28 + k as f32 * 0.27, front - out + 0.04)), v(w * 2.0, 0.19, 0.05))); }
            o.push(block(m.flowers, at(v(0.0, y + 1.05, front - out - 0.08)), v(w * 1.7, 0.2, 0.26)));
            for x in [-3.0f32, -1.0, 1.0, 3.0] { window(&mut o, m, v(x, 4.15, front - 0.02), Vec3::NEG_Z, 0.9, if x.abs() < 2.0 { 1.5 } else { 1.1 }, false, false); }
            window(&mut o, m, v(0.0, 6.4, front - 0.02), Vec3::NEG_Z, 0.8, 0.8, true, false);
            for x in [-2.6f32, 0.2, 2.8] { window(&mut o, m, v(x, 4.15, d + 0.02), Vec3::Z, 0.9, 1.1, true, false); }
            sides(&mut o, m, w, d, 4.0, false);
            sides(&mut o, m, w - 0.12, d, 1.6, false);
            chimney(&mut o, m, w * 0.42, d * 0.35, eaves, ridge + 0.7);
        }
        HouseKind::Stone => {
            walls(&mut o, m.plaster, w, d, 0.2, eaves, ridge);
            roof(&mut o, m, w, d, eaves, ridge, 0.55);
            door(&mut o, m, v(0.0, 0.3, front), 1.1, 2.1);
            for x in [-2.5f32, 2.5] { for y in [1.65f32, 4.0] { window(&mut o, m, v(x, y, front - 0.02), Vec3::NEG_Z, 0.95, 1.25, true, y > 2.0); window(&mut o, m, v(x, y, d + 0.02), Vec3::Z, 0.95, 1.25, true, false); } }
            window(&mut o, m, v(0.0, 4.0, front - 0.02), Vec3::NEG_Z, 0.95, 1.25, true, true);
            window(&mut o, m, v(0.0, 6.0, front - 0.02), Vec3::NEG_Z, 0.6, 0.7, false, false);
            sides(&mut o, m, w, d, 1.65, false);
            sides(&mut o, m, w, d, 3.9, false);
            // Corner stones.
            for x in [-1.0f32, 1.0] { for z in [-1.0f32, 1.0] { for k in 0..8 { let long = if k % 2 == 0 { 0.62 } else { 0.4 }; o.push(block(m.stone, at(v(x * (w - long * 0.5 + 0.04), 0.6 + k as f32 * 0.55, z * (d - 0.2 + 0.04))), v(long, 0.42, 0.44))); } } }
            chimney(&mut o, m, -w * 0.4, d * 0.5, eaves, ridge + 0.6);
        }
        HouseKind::Barn => {
            walls(&mut o, m.timber, w, d, 0.2, eaves, ridge);
            roof(&mut o, m, w, d, eaves, ridge, 0.8);
            // Boards, a pair of doors braced with a cross, a hatch for hay.
            for k in 0..=12 { let x = (k as f32 / 6.0 - 1.0) * w; let top = ridge + (eaves - ridge) * x.abs() / w; for s in [-1.0f32, 1.0] { o.push(block(m.timber, at(v(x, (0.3 + top) * 0.5, s * (d + 0.03))), v(0.1, top - 0.5, 0.07))); } }
            for k in 0..=14 { let z = (k as f32 / 7.0 - 1.0) * d; for s in [-1.0f32, 1.0] { o.push(block(m.timber, at(v(s * (w + 0.03), (0.3 + eaves) * 0.5, z)), v(0.07, eaves - 0.3, 0.1))); } }
            for s in [-1.0f32, 1.0] {
                o.push(block(m.shutter, at(v(s * 1.05, 1.75, front - 0.1)), v(2.04, 3.1, 0.1)));
                o.push(bar(m.frame, v(s * 0.1, 0.3, front - 0.18), v(s * 2.0, 3.2, front - 0.18), 0.16, 0.05, Vec3::Z));
                for y in [0.35f32, 3.2] { o.push(block(m.frame, at(v(s * 1.05, y, front - 0.18)), v(2.0, 0.16, 0.05))); }
            }
            o.push(block(m.shutter, at(v(0.0, 5.2, front - 0.1)), v(1.4, 1.5, 0.1)));
        }
        HouseKind::Chapel => {
            walls(&mut o, m.plaster, w, d, 0.2, eaves, ridge);
            roof(&mut o, m, w, d, eaves, ridge, 0.35);
            for s in [-1.0f32, 1.0] { for z in [-0.35f32, 0.15, 0.65] { window(&mut o, m, v(s * (w + 0.02), 3.2, z * d), v(s, 0.0, 0.0), 0.75, 2.3, false, false); } }
            let (t, ahead, top) = TOWER;
            let f = -ahead;
            o.push(block(m.plaster, at(v(0.0, (top - DEEP) * 0.5, f)), v(t * 2.0, top + DEEP, t * 2.0)));
            for y in [4.4f32, 7.6, top] { o.push(block(m.stone, at(v(0.0, y, f)), v(t * 2.0 + 0.25, 0.22, t * 2.0 + 0.25))); }
            door(&mut o, m, v(0.0, 0.3, f - t), 1.3, 2.5);
            for (x, z) in [(0.0f32, -1.0f32), (0.0, 1.0), (1.0, 0.0), (-1.0, 0.0)] {
                // The bells' openings, and a clock below them.
                let n = v(x, 0.0, z);
                let c = v(0.0, 0.0, f) + n * (t + 0.02);
                window(&mut o, m, c + Vec3::Y * 9.6, n, 0.9, 1.7, false, false);
                if z < 0.5 {
                    let q = Quat::from_rotation_arc(Vec3::Y, n);
                    o.push(lathe(m.metal, &[(0.72, 0.0), (0.80, 0.0), (0.80, 0.10), (0.72, 0.10)], 24, turned(q, c + Vec3::Y * 6.2)));
                    o.push(flat(m.frame, &(0..24).map(|k| { let a = -(k as f32) / 24.0 * std::f32::consts::TAU; c + Vec3::Y * 6.2 + n * 0.06 + q * v(a.cos() * 0.74, 0.0, a.sin() * 0.74) }).collect::<Vec<_>>()));
                    let side = Vec3::Y.cross(n);
                    o.push(bar(m.metal, c + Vec3::Y * 6.2 + n * 0.1, c + Vec3::Y * 6.75 + n * 0.1, 0.05, 0.03, n));
                    o.push(bar(m.metal, c + Vec3::Y * 6.2 + n * 0.1, c + Vec3::Y * 6.05 + n * 0.1 + side * 0.36, 0.06, 0.03, n));
                }
            }
            let peak = v(0.0, top + 6.2, f);
            for (a, b) in [((-1.0f32, -1.0f32), (1.0f32, -1.0f32)), ((1.0, -1.0), (1.0, 1.0)), ((1.0, 1.0), (-1.0, 1.0)), ((-1.0, 1.0), (-1.0, -1.0))] {
                let p = |c: (f32, f32)| v(c.0 * (t + 0.3), top + 0.1, f + c.1 * (t + 0.3));
                o.push(flat(m.roof, &[p(b), p(a), peak]));
            }
            o.push(rod(m.metal, peak - Vec3::Y * 0.2, peak + Vec3::Y * 1.5, 0.05));
            o.push(rod(m.metal, peak + v(-0.4, 1.0, 0.0), peak + v(0.4, 1.0, 0.0), 0.05));
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is drawn fits what the simulation holds for solid, and faces out.
    #[test]
    fn houses_are_as_big_as_they_block() {
        let m = Look { plaster: 0, stone: 1, timber: 2, roof: 3, glass: 4, frame: 5, shutter: 6, flowers: 7, metal: 8 };
        for kind in [HouseKind::Chalet, HouseKind::Stone, HouseKind::Barn, HouseKind::Chapel] {
            let parts = shape(kind, &m);
            let (half, _, ridge) = kind.size();
            let all = || parts.iter().flat_map(|p| p.vertices.iter());
            let wide = all().map(|q| q.pos[0].abs()).fold(0.0, f32::max);
            assert!(wide >= half.x && wide < half.x + 1.6, "{kind:?} {wide}");
            assert!(all().any(|q| (q.pos[1] - ridge).abs() < 0.4));
            let faces: usize = parts.iter().map(|p| p.indices.len() / 3).sum();
            eprintln!("{kind:?}: {faces} triangles");
            assert!(faces < 12_000, "{kind:?}: {faces} triangles");
            for p in &parts { for t in p.indices.chunks(3) {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(p.vertices[i as usize].pos));
                let n = (b - a).cross(c - a);
                assert!(n.dot(Vec3::from(p.vertices[t[0] as usize].normal)) >= -1e-5);
            } }
            // The gables' own faces look away from the middle.
            for p in parts.iter().filter(|p| p.vertices.len() == 5) { let q = &p.vertices[0]; assert!(q.normal[2] * q.pos[2] > 0.0, "{kind:?} gable"); }
            for p in parts.iter().filter(|p| p.vertices.len() == 4) { let q = &p.vertices[0]; assert!(q.normal[0] * q.pos[0] > 0.0, "{kind:?} wall"); }
        }
    }
}
