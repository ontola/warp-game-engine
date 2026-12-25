//! What stands round the vehicles at the objective: tents, stores under a
//! net, sandbags round the guns, drums and a radio mast. Scenery only: the
//! simulation neither hits nor aims at it. Placed by `scenery` in
//! `data/mission.luau`; every shape stands on y = 0 with its front to -Z.
use crate::kit::{at, bar, lathe, rbox, rod, turned};
use glam::{Quat, Vec3};
use render::cluster::Vertex;
use render::primitives::Primitive;
use rotorwash::mission::SceneryKind;
use std::f32::consts::{PI, TAU};

fn v(x: f32, y: f32, z: f32) -> Vec3 { Vec3::new(x, y, z) }

/// Material indices.
pub struct Look { pub canvas: u32, pub net: u32, pub sand: u32, pub wood: u32, pub drum: u32, pub metal: u32, pub dark: u32 }

pub fn shape(kind: SceneryKind, m: &Look) -> Vec<Primitive> {
    match kind {
        SceneryKind::Tent => tent(m),
        SceneryKind::Stores => stores(m),
        SceneryKind::Sandbags => sandbags(m),
        SceneryKind::Drums => drums(m),
        SceneryKind::Mast => mast(m),
    }
}

/// A cloth over `n` by `k` squares: `f` gives the point at (0..1, 0..1).
fn cloth(material: u32, n: u32, k: u32, f: impl Fn(f32, f32) -> Vec3) -> Primitive {
    let mut p = Primitive { material, ..Default::default() };
    for j in 0..=k {
        for i in 0..=n {
            let (s, t) = (i as f32 / n as f32, j as f32 / k as f32);
            let e = 0.004;
            let normal = (f(s, t + e) - f(s, t - e)).cross(f(s + e, t) - f(s - e, t)).normalize_or(Vec3::Y);
            let q = f(s, t);
            p.vertices.push(Vertex { pos: q.to_array(), normal: normal.to_array(), uv: [(q.x + q.y) * 0.8, (q.z + q.y * 0.3) * 0.8] });
        }
    }
    for j in 0..k { for i in 0..n {
        let a = j * (n + 1) + i;
        p.indices.extend([a, a + n + 1, a + 1, a + 1, a + n + 1, a + n + 2]);
    } }
    p.along_normals()
}

const TENT: [f32; 3] = [2.6, 1.55, 3.0];
const TENT_LONG: f32 = 9.0;

/// A ridge tent for a squad: canvas hanging a little between its poles, door
/// flaps tied back, guy ropes to pegs.
fn tent(m: &Look) -> Vec<Primitive> {
    let [half, wall, ridge] = TENT;
    let sag = |t: f32| 0.10 * (t * 4.0 * PI).sin().powi(2);
    let z = |t: f32| (t - 0.5) * TENT_LONG;
    let mut out = Vec::new();
    for s in [-1.0f32, 1.0] {
        // From outside both roofs face up: mirrored, their grid runs back.
        out.push(cloth(m.canvas, 8, 24, |a, t| {
            let a = if s < 0.0 { 1.0 - a } else { a };
            let hang = sag(t) * (a * PI).sin() + sag(t) * 0.5 * (1.0 - a);
            v(s * a * (half + 0.18), ridge + (wall - ridge) * a - hang, z(t))
        }));
        out.push(cloth(m.canvas, 5, 24, |a, t| {
            let a = if s < 0.0 { 1.0 - a } else { a };
            v(s * (half - 0.10 * (a * PI).sin() * sag(t) * 8.0), wall - 0.02 - a * (wall - 0.02), z(t))
        }));
        // The gables, each in two halves beside the door.
        for end in [-1.0f32, 1.0] {
            let turn = s * end > 0.0;
            out.push(cloth(m.canvas, 6, 8, |a, t| {
                let a = if turn { a } else { 1.0 - a };
                let x = 0.55 + a * (half - 0.55);
                let top = ridge + (wall - ridge) * x / (half + 0.18) - 0.03;
                v(s * x, t * top, end * (TENT_LONG * 0.5 - 0.08 + 0.05 * (a * TAU * 1.5).sin() * (1.0 - t)))
            }));
        }
        for t in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
            let eave = v(s * (half + 0.18), wall, z(t));
            let peg = v(s * (half + 1.7), 0.02, z(t));
            out.push(rod(m.sand, eave, peg, 0.012));
            out.push(rod(m.wood, peg - Vec3::Y * 0.05, peg + v(s * 0.05, 0.18, 0.0), 0.02));
        }
    }
    for end in [-1.0f32, 1.0] {
        out.push(rod(m.wood, v(0.0, 0.0, end * (TENT_LONG * 0.5 - 0.05)), v(0.0, ridge + 0.14, end * (TENT_LONG * 0.5 - 0.05)), 0.035));
        // The dark inside, seen between the flaps.
        out.push(cloth(m.dark, 8, 1, |a, t| {
            let x = (a - 0.5) * 2.0 * 1.2 * end;
            v(x, t * (ridge + (wall - ridge) * x.abs() / (half + 0.18) - 0.05), end * (TENT_LONG * 0.5 - 0.22))
        }));
    }
    out
}

fn crate_box(m: &Look, out: &mut Vec<Primitive>, c: Vec3, size: Vec3, turn: f32) {
    let xf = turned(Quat::from_rotation_y(turn), c + Vec3::Y * size.y * 0.5);
    out.push(rbox(m.wood, xf, size, 0.015, 1));
    for s in [-1.0f32, 1.0] {
        for y in [-0.36f32, 0.36] { out.push(rbox(m.wood, xf * at(v(0.0, y * size.y, s * (size.z * 0.5 + 0.012))), v(size.x + 0.03, 0.09, 0.025), 0.006, 1)); }
        for x in [-0.44f32, 0.44] {
            out.push(rbox(m.wood, xf * at(v(x * size.x, 0.0, s * (size.z * 0.5 + 0.026))), v(0.09, size.y, 0.025), 0.006, 1));
            out.push(rbox(m.metal, xf * at(v(x * size.x, s * size.y * 0.5, 0.0)), v(0.05, 0.012, size.z + 0.02), 0.004, 1));
        }
    }
}

/// Crates of ammunition stacked under a camouflage net on poles.
fn stores(m: &Look) -> Vec<Primitive> {
    let mut out = Vec::new();
    for (x, z, n, turn) in [(-2.0f32, -0.9f32, 2, 0.05f32), (-0.4, -1.0, 3, -0.04), (1.2, -0.8, 2, 0.10), (-1.6, 0.9, 1, -0.12), (0.2, 0.9, 2, 0.02), (2.0, 1.0, 1, 0.4)] {
        for k in 0..n { crate_box(m, &mut out, v(x, k as f32 * 0.64 + 0.02, z), v(1.35, 0.62, 0.95), turn + k as f32 * 0.07); }
    }
    let poles = [v(-3.4, 2.7, -2.2), v(3.3, 2.9, -2.3), v(-3.2, 2.6, 2.3), v(3.4, 2.5, 2.2), v(0.0, 3.3, 0.0)];
    for p in poles { out.push(rod(m.wood, v(p.x, 0.0, p.z), p, 0.04)); }
    // Lifted by the nearest pole, hanging between them, down to the ground at two sides.
    out.push(cloth(m.net, 36, 26, |a, t| {
        let (x, z) = ((a - 0.5) * 11.0, (t - 0.5) * 7.6);
        let slack = 1.95 - 0.12 * ((x * 1.3).sin() * (z * 1.7).cos());
        // A soft maximum: hard creases between the peaks shade black.
        let lift = (poles.iter().map(|p| ((p.y - 0.55 * ((x - p.x).powi(2) + (z - p.z).powi(2) + 0.05).sqrt()) * 5.0).exp()).sum::<f32>() + (slack * 5.0).exp()).ln() / 5.0;
        let edge = ((x.abs() - 3.5) / 2.0).clamp(0.0, 1.0);
        let ripple = 0.05 * (x * 3.1 + z * 2.3).sin();
        v(x, (lift * (1.0 - edge * edge) + ripple).max(0.03), z)
    }));
    out
}

/// A horseshoe of sandbags four high round a gun, open at the back.
fn sandbags(m: &Look) -> Vec<Primitive> {
    const RADIUS: f32 = 4.6;
    const BAG: f32 = 0.62;
    let mut out = Vec::new();
    let open = 0.55;
    let n = ((TAU - 2.0 * open) * RADIUS / BAG) as i32;
    for row in 0..4 {
        for k in 0..n - row {
            let a = -PI * 0.5 - (PI - open) + (k as f32 + 0.5 * row as f32 + 0.5) * BAG / RADIUS;
            let wild = ((k * 37 + row * 91) % 17) as f32 / 17.0 - 0.5;
            let r = RADIUS + 0.05 * wild + 0.02 * row as f32;
            let xf = turned(Quat::from_rotation_y(-a - PI * 0.5 + 0.10 * wild), v(a.cos() * r, 0.10 + row as f32 * 0.185, a.sin() * r));
            out.push(rbox(m.sand, xf, v(BAG * 1.02, 0.21, 0.36), 0.095, 2));
        }
    }
    out
}

/// Fuel drums, standing and fallen over, and a stack of jerrycans.
fn drums(m: &Look) -> Vec<Primitive> {
    let drum = |xf| lathe(m.drum, &[(0.0, 0.02), (0.26, 0.02), (0.29, 0.0), (0.29, 0.29), (0.305, 0.30), (0.29, 0.31), (0.29, 0.58), (0.305, 0.59), (0.29, 0.60), (0.29, 0.88), (0.26, 0.86), (0.0, 0.86)], 20, xf);
    let mut out: Vec<Primitive> = [(-0.9f32, 0.0f32), (-0.27, 0.05), (0.36, -0.02), (-0.58, 0.56), (0.07, 0.60), (0.98, 0.15), (0.70, 0.66)].into_iter().map(|(x, z)| drum(at(v(x, 0.0, z)))).collect();
    out.push(drum(turned(Quat::from_rotation_y(0.7) * Quat::from_rotation_z(PI * 0.5), v(2.4, 0.30, 0.3))));
    for k in 0..6 { out.push(rbox(m.drum, at(v(-2.2 + (k % 3) as f32 * 0.21, 0.24, 0.1 + (k / 3) as f32 * 0.42)), v(0.17, 0.47, 0.35), 0.03, 1)); }
    out
}

/// A lattice radio mast of ten metres with its stays and aerials.
fn mast(m: &Look) -> Vec<Primitive> {
    const HIGH: f32 = 10.0;
    const LEG: f32 = 0.24;
    let mut out = Vec::new();
    let foot = |k: usize| { let a = k as f32 / 3.0 * TAU; v(a.cos() * LEG, 0.0, a.sin() * LEG) };
    for k in 0..3 {
        out.push(rod(m.metal, foot(k), foot(k) + Vec3::Y * HIGH, 0.022));
        for s in 0..16 {
            let (a, b) = (s as f32 / 16.0 * HIGH, (s + 1) as f32 / 16.0 * HIGH);
            out.push(rod(m.metal, foot(k) + Vec3::Y * a, foot((k + 1) % 3) + Vec3::Y * b, 0.012));
        }
        let stay = (foot(k) * v(1.0, 0.0, 1.0)).normalize() * 5.2;
        for h in [5.5f32, 9.6] { out.push(rod(m.metal, foot(k) + Vec3::Y * h, stay, 0.010)); }
    }
    out.push(rod(m.metal, Vec3::Y * HIGH, Vec3::Y * (HIGH + 2.4), 0.016));
    for (h, w) in [(HIGH - 0.4, 1.1f32), (HIGH - 0.9, 0.9), (HIGH - 1.4, 0.7)] { out.push(bar(m.metal, v(-w, h, 0.3), v(w, h, 0.3), 0.03, 0.03, Vec3::Y)); }
    // The set and its generator at the foot.
    out.push(rbox(m.drum, at(v(1.3, 0.45, 0.6)), v(1.1, 0.9, 0.8), 0.05, 1));
    out.push(rbox(m.metal, at(v(1.3, 0.93, 0.6)), v(0.9, 0.08, 0.6), 0.02, 1));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_stands_on_the_ground() {
        let m = Look { canvas: 0, net: 0, sand: 0, wood: 0, drum: 0, metal: 0, dark: 0 };
        for kind in [SceneryKind::Tent, SceneryKind::Stores, SceneryKind::Sandbags, SceneryKind::Drums, SceneryKind::Mast] {
            let low = shape(kind, &m).iter().flat_map(|p| p.vertices.iter().map(|v| v.pos[1])).fold(f32::MAX, f32::min);
            assert!((-0.1..0.1).contains(&low), "{kind:?} stands at {low}");
        }
    }
}
