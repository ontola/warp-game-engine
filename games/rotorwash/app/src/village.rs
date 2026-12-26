//! The houses of the village on the valley road: chalets with a balcony, small
//! plastered houses, barns and a chapel, and the resort's tower blocks, each
//! from a few hundred to some twenty thousand triangles. Sizes come from `rotorwash::village`, so that what is
//! drawn is what is hit. The floor is y = 0, the front looks towards -Z, and a
//! plinth goes down into the slope.
use crate::kit::{at, bar, lathe, rod, turned};
use glam::{Affine3A, Quat, Vec3};
use render::cluster::{ClusterMesh, Vertex};
use render::primitives::{joined, Primitive};
use rotorwash::village::{DOME, HouseKind, BRIDGE, GROUND_FLOOR, PARAPET, STOREY, TOWER};

fn v(x: f32, y: f32, z: f32) -> Vec3 { Vec3::new(x, y, z) }

/// Material indices.
#[derive(Clone, Copy)]
pub struct Look { pub plaster: u32, pub stone: u32, pub timber: u32, pub roof: u32, pub glass: u32, pub frame: u32, pub shutter: u32, pub flowers: u32, pub metal: u32 }

impl Look {
    /// Each of its materials with the one `other` has for it.
    pub fn to(&self, other: &Look) -> Vec<(u32, u32)> { vec![(self.plaster, other.plaster), (self.stone, other.stone), (self.timber, other.timber), (self.roof, other.roof), (self.glass, other.glass), (self.frame, other.frame), (self.shutter, other.shutter), (self.flowers, other.flowers), (self.metal, other.metal)] }
}

/// How deep the plinth goes.
const DEEP: f32 = 4.5;

/// A flat polygon, seen from the side it turns anticlockwise on.
pub fn flat(material: u32, points: &[Vec3]) -> Primitive {
    let normal = (points[1] - points[0]).cross(points[2] - points[0]).normalize_or(Vec3::Y);
    let along = (points[1] - points[0]).normalize_or(Vec3::X);
    let up = normal.cross(along);
    Primitive { material, vertices: points.iter().map(|p| Vertex { pos: p.to_array(), normal: normal.to_array(), uv: [p.dot(along) * 0.5, p.dot(up) * 0.5] }).collect(),
        indices: (1..points.len() as u32 - 1).flat_map(|i| [0, i, i + 1]).collect(), ..Default::default() }
}

/// A box with sharp edges: a house has hundreds.
pub fn block(material: u32, xf: Affine3A, size: Vec3) -> Primitive {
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

/// A tower block of the seventies: concrete, a timber balcony along every
/// floor of both long sides, shops below, and on the roof what makes it work.
fn flats(o: &mut Vec<Primitive>, m: &Look, kind: HouseKind) {
    let (half, top, _) = kind.size();
    let (w, d, floors) = (half.x, half.y, kind.storeys());
    // The walls stand back behind the balconies.
    let (out, back) = (1.45, d - 1.45);
    let roof = top - PARAPET;
    o.push(block(m.stone, at(v(0.0, (0.35 - DEEP) * 0.5, 0.0)), v(w * 2.0 + 0.3, 0.35 + DEEP, d * 2.0 + 0.3)));
    o.push(block(m.plaster, at(v(0.0, roof * 0.5, 0.0)), v(w * 2.0 - 0.5, roof, back * 2.0)));
    // The ends stick out past the balconies and over the roof.
    for x in [-1.0f32, 1.0] { o.push(block(m.plaster, at(v(x * (w - 0.17), (top + 0.4) * 0.5, 0.0)), v(0.34, top + 0.4, d * 2.0))); }
    let bays = (w * 2.0 / 3.1).round() as usize;
    let bay = (w * 2.0 - 0.7) / bays as f32;
    let middle = |k: usize| (k as f32 + 0.5) * bay - w + 0.35;
    for s in [-1.0f32, 1.0] {
        let n = v(0.0, 0.0, s);
        // Shop windows under a canopy, a way in at the middle.
        for k in 0..bays {
            o.push(block(m.glass, at(v(middle(k), 1.85, s * (back + 0.03))), v(bay - 0.4, 2.7, 0.06)));
            o.push(block(m.stone, at(v(middle(k) - bay * 0.5, 1.9, s * (d - 0.35))), v(0.4, 3.4, 0.4)));
        }
        o.push(block(m.shutter, at(v(0.0, 3.45, s * (d - 0.55))), v(w * 2.0 - 0.7, 0.5, 1.5)));
        for f in 0..floors {
            let y = GROUND_FLOOR + f as f32 * STOREY;
            o.push(block(m.stone, at(v(0.0, y - 0.1, s * (d - out * 0.5))), v(w * 2.0 - 0.68, 0.2, out)));
            // The front of the balcony, boards with a gap and a rail.
            for (up, high) in [(0.32f32, 0.5f32), (0.78, 0.26)] { o.push(block(m.timber, at(v(0.0, y + up, s * (d - 0.05))), v(w * 2.0 - 0.68, high, 0.07))); }
            o.push(block(m.metal, at(v(0.0, y + 1.02, s * (d - 0.05))), v(w * 2.0 - 0.68, 0.06, 0.1)));
            for k in 0..bays {
                let c = v(middle(k), y + 1.15, s * back);
                o.push(block(m.glass, at(c + n * 0.03), v(bay * 0.72, 2.2, 0.06)));
                o.push(block(m.frame, at(c + n * 0.07 + Vec3::X * bay * 0.05), v(0.1, 2.2, 0.06)));
                o.push(block(m.frame, at(c + n * 0.06 + Vec3::Y * 1.12), v(bay * 0.72 + 0.16, 0.1, 0.1)));
                if k > 0 { o.push(block(m.plaster, at(v(middle(k) - bay * 0.5, y + 1.3, s * (d - out * 0.5 - 0.1))), v(0.12, STOREY - 0.2, out - 0.2))); }
                // Somebody has flowers, somebody an awning down.
                match (k * 7 + f * 5 + (s > 0.0) as usize * 3) % 11 {
                    0 | 4 => o.push(block(m.flowers, at(v(middle(k), y + 1.05, s * (d + 0.08))), v(bay * 0.7, 0.24, 0.24))),
                    2 => o.push(block(m.shutter, turned(Quat::from_rotation_x(s * 0.5), v(middle(k), y + 2.35, s * (d - 0.75))), v(bay * 0.85, 0.05, 1.4))),
                    _ => {}
                }
            }
        }
    }
    // The stairs' window up one end, small ones beside it.
    for x in [-1.0f32, 1.0] {
        o.push(block(m.glass, at(v(x * (w + 0.01), (GROUND_FLOOR + roof) * 0.5, 0.0)), v(0.06, roof - GROUND_FLOOR - 1.5, 1.3)));
        for f in 0..floors {
            let y = GROUND_FLOOR + f as f32 * STOREY;
            o.push(block(m.plaster, at(v(x * (w + 0.02), y, 0.0)), v(0.1, 0.4, 1.4)));
            for z in [-0.5f32, 0.5] { o.push(block(m.glass, at(v(x * (w + 0.01), y + 1.4, z * d)), v(0.06, 1.1, 1.0))); o.push(block(m.frame, at(v(x * (w + 0.03), y + 0.8, z * d)), v(0.12, 0.1, 1.2))); }
        }
    }
    // A band under the roof's edge, the lifts' machine room, ducts, a mast.
    for s in [-1.0f32, 1.0] { o.push(block(m.roof, at(v(0.0, top - 0.6, s * (d - 0.2))), v(w * 2.0 - 0.68, 1.2, 0.4))); }
    o.push(block(m.stone, at(v(0.0, roof - 0.1, 0.0)), v(w * 2.0 - 0.68, 0.3, d * 2.0 - 0.6)));
    o.push(block(m.plaster, at(v(-w * 0.35, roof + 0.95, 0.0)), v(4.2, 1.9, 4.0)));
    o.push(block(m.roof, at(v(-w * 0.35, roof + 1.95, 0.0)), v(4.6, 0.16, 4.4)));
    for (x, z) in [(0.25f32, -0.4f32), (0.45, 0.35), (0.7, -0.1)] { o.push(block(m.metal, at(v(w * x, roof + 0.5, d * z)), v(1.3, 1.0, 0.9))); }
    o.push(rod(m.metal, v(-w * 0.35, roof + 1.9, 1.0), v(-w * 0.35, roof + 6.0, 1.0), 0.05));
}

/// Two old houses in a row, plastered in different colours, shops below.
fn terrace(o: &mut Vec<Primitive>, m: &Look) {
    let kind = HouseKind::Terrace;
    let (half, top, _) = kind.size();
    let (d, floors) = (half.y, kind.storeys());
    o.push(block(m.stone, at(v(0.0, (0.4 - DEEP) * 0.5, 0.0)), v(half.x * 2.0, 0.4 + DEEP, d * 2.0)));
    for (n, (from, to)) in [(-half.x, 0.8f32), (0.8, half.x)].into_iter().enumerate() {
        let (c, w) = ((from + to) * 0.5, to - from);
        let wall = [m.plaster, m.timber][n];
        let bays = (w / 2.7).round() as usize;
        let bay = w / bays as f32;
        o.push(block(wall, at(v(c, (GROUND_FLOOR + top - 0.5) * 0.5, 0.0)), v(w, top - 0.5 - GROUND_FLOOR, d * 2.0 - 0.3)));
        o.push(block(m.stone, at(v(c, GROUND_FLOOR * 0.5, 0.0)), v(w, GROUND_FLOOR, d * 2.0 - 0.3)));
        // Bands between shop and house and under the roof's edge.
        for (y, h, out) in [(GROUND_FLOOR, 0.3f32, 0.0f32), (top - 0.75, 0.25, 0.1), (top - 0.4, 0.3, 0.35)] { o.push(block(m.frame, at(v(c, y, 0.0)), v(w, h, d * 2.0 + out))); }
        o.push(block(m.roof, at(v(c, top - 0.13, 0.0)), v(w, 0.26, d * 2.0 + 0.2)));
        o.push(block(m.plaster, at(v(from + 1.2, top + 0.15, 0.0)), v(0.7, 0.5, 2.6)));
        for s in [-1.0f32, 1.0] {
            let z = s * (d - 0.13);
            for k in 0..bays {
                let x = from + (k as f32 + 0.5) * bay;
                // A shop window, now and then a door; an awning over some.
                let way_in = k == bays / 2;
                o.push(block(if way_in { m.shutter } else { m.glass }, at(v(x, 1.75, z)), v(bay * if way_in { 0.45 } else { 0.78 }, 2.7, 0.08)));
                if (k + n * 3) % 3 == 0 { o.push(block(m.shutter, turned(Quat::from_rotation_x(s * 0.35), v(x, 3.35, s * (d + 0.45))), v(bay * 0.92, 0.05, 1.3))); }
                for f in 0..floors {
                    let y = GROUND_FLOOR + f as f32 * STOREY + 1.6;
                    let high = if f == 0 { 1.95 } else { 1.65 };
                    o.push(block(m.frame, at(v(x, y, z)), v(1.32, high + 0.24, 0.10)));
                    o.push(block(m.glass, at(v(x, y, z + s * 0.03)), v(1.06, high, 0.08)));
                    o.push(block(m.frame, at(v(x, y, z + s * 0.05)), v(0.07, high, 0.07)));
                    o.push(block(m.frame, at(v(x, y - high * 0.5 - 0.14, z + s * 0.08)), v(1.45, 0.09, 0.26)));
                    // The first floor has railings before its windows, some flowers.
                    if f == 0 { for r in 0..3 { o.push(block(m.metal, at(v(x, y - high * 0.5 + 0.12 + r as f32 * 0.3, z + s * 0.2)), v(1.4, 0.04, 0.04))); } }
                    else if (k * 5 + f * 3 + n) % 7 == 0 { o.push(block(m.flowers, at(v(x, y - high * 0.5 + 0.02, z + s * 0.2)), v(1.2, 0.2, 0.2))); }
                }
            }
        }
    }
    for s in [-1.0f32, 1.0] { o.push(block(m.frame, at(v(s * half.x, top * 0.5, 0.0)), v(0.12, top - 0.6, 0.5))); }
}

/// An office tower: glass from the street to the top, a band at every floor.
fn office(o: &mut Vec<Primitive>, m: &Look) {
    let kind = HouseKind::Office;
    let (half, top, _) = kind.size();
    let w = half.x;
    let roof = top - PARAPET;
    o.push(block(m.stone, at(v(0.0, (0.3 - DEEP) * 0.5, 0.0)), v(w * 2.0, 0.3 + DEEP, w * 2.0)));
    o.push(block(m.glass, at(v(0.0, (GROUND_FLOOR + 0.4 + roof) * 0.5, 0.0)), v(w * 2.0 - 0.5, roof - GROUND_FLOOR - 0.4, w * 2.0 - 0.5)));
    // The hall stands back behind its columns.
    o.push(block(m.glass, at(v(0.0, GROUND_FLOOR * 0.5, 0.0)), v(w * 2.0 - 5.0, GROUND_FLOOR, w * 2.0 - 5.0)));
    for f in 0..=kind.storeys() { o.push(block(m.plaster, at(v(0.0, GROUND_FLOOR + 0.2 + f as f32 * STOREY, 0.0)), v(w * 2.0 - 0.3, if f == 0 { 0.9 } else { 0.75 }, w * 2.0 - 0.3))); }
    for k in 0..=8 {
        let x = (k as f32 / 4.0 - 1.0) * (w - 0.17);
        for s in [-1.0f32, 1.0] { for along in [true, false] {
            let wide = if k % 4 == 0 { 0.34 } else { 0.16 };
            let low = if k % 2 == 0 { 0.3 } else { GROUND_FLOOR };
            let c = if along { v(x, (low + top) * 0.5, s * (w - 0.1)) } else { v(s * (w - 0.1), (low + top) * 0.5, x) };
            o.push(block(m.frame, at(c), v(if along { wide } else { 0.2 }, top - low, if along { 0.2 } else { wide })));
        } }
    }
    o.push(block(m.stone, at(v(0.0, roof - 0.05, 0.0)), v(w * 2.0 - 0.4, 0.3, w * 2.0 - 0.4)));
    // Lifts, coolers and a mast on the roof.
    o.push(block(m.plaster, at(v(2.0, roof + 1.5, 1.0)), v(8.0, 3.0, 7.0)));
    for x in [-8.0f32, -5.0] { for z in [-6.0f32, -1.0, 4.0] { o.push(block(m.metal, at(v(x, roof + 0.8, z)), v(2.0, 1.4, 3.0))); } }
    o.push(rod(m.metal, v(4.0, roof + 3.0, 2.0), v(4.0, roof + 12.0, 2.0), 0.09));
}

/// Columns on steps before a long front, a dome on a drum over the middle.
fn ministry(o: &mut Vec<Primitive>, m: &Look) {
    let (half, top, _) = HouseKind::Ministry.size();
    let front = -half.y;
    let face = front + 3.4;
    let deep = half.y - face;
    let c = (half.y + face) * 0.5;
    o.push(block(m.stone, at(v(0.0, (1.2 - DEEP) * 0.5, c)), v(half.x * 2.0, 1.2 + DEEP, deep)));
    for k in 0..4 { o.push(block(m.stone, at(v(0.0, 0.15 + k as f32 * 0.3, (front + k as f32 * 0.5 + face) * 0.5)), v(half.x * 2.0 - 8.0, 0.3, face - front - k as f32 * 0.5))); }
    o.push(block(m.plaster, at(v(0.0, 1.2 + (top - 2.2) * 0.5, c)), v(half.x * 2.0 - 0.8, top - 2.2, deep - 0.8)));
    // Cornices, the parapet and the roof over the columns.
    for (y, h, out) in [(1.2f32, 0.4, 0.2f32), (12.4, 0.7, 0.4), (top - 0.5, 1.0, 0.1)] { o.push(block(m.stone, at(v(0.0, y, c)), v(half.x * 2.0 - 0.8 + out, h, deep - 0.8 + out))); }
    let porch = 15.0;
    o.push(block(m.stone, at(v(0.0, 11.9, (front + 0.5 + face) * 0.5)), v(porch * 2.0, 1.5, face - front + 0.4)));
    o.push(flat(m.plaster, &[v(porch, 12.65, front + 0.4), v(-porch, 12.65, front + 0.4), v(0.0, 17.2, front + 0.4)]));
    o.push(flat(m.roof, &[v(-porch - 0.4, 12.6, front + 0.2), v(-porch - 0.4, 12.6, face + 0.6), v(0.0, 17.4, face + 0.6), v(0.0, 17.4, front + 0.2)]));
    o.push(flat(m.roof, &[v(porch + 0.4, 12.6, front + 0.2), v(0.0, 17.4, front + 0.2), v(0.0, 17.4, face + 0.6), v(porch + 0.4, 12.6, face + 0.6)]));
    for k in 0..8 { let x = (k as f32 / 3.5 - 1.0) * (porch - 1.0); o.push(lathe(m.stone, &[(0.0, 0.0), (0.85, 0.0), (0.85, 0.4), (0.66, 0.6), (0.60, 9.0), (0.82, 9.6), (0.82, 9.95), (0.0, 9.95)], 14, at(v(x, 1.2, front + 1.3)))); }
    // Two rows of high windows; the banner of the president between them.
    for k in 0..11 { let x = (k as f32 - 5.0) * 4.6; for (y, h) in [(4.0f32, 3.2), (9.0, 2.6)] {
        if k == 5 && y < 5.0 { door(o, m, v(0.0, 1.2, face + 0.4), 2.4, 4.0); } else { window(o, m, v(x, y, face + 0.38), Vec3::NEG_Z, 1.6, h, false, false); }
        window(o, m, v(x, y, half.y - 0.38), Vec3::Z, 1.6, h, false, false);
    } }
    for s in [-1.0f32, 1.0] { for z in [-1.0f32, 0.0, 1.0] { for (y, h) in [(4.0f32, 3.2), (9.0, 2.6)] { window(o, m, v(s * (half.x - 0.38), y, c + z * 4.6), v(s, 0.0, 0.0), 1.6, h, false, false); } }
        o.push(block(m.flowers, at(v(s * 18.4, 7.2, face + 0.2)), v(2.4, 8.4, 0.08))); }
    let (r, high) = DOME;
    let middle = at(v(0.0, top - 0.6, 0.0));
    o.push(lathe(m.stone, &[(0.0, 0.0), (r, 0.0), (r, 0.9), (r - 0.7, 1.0), (r - 0.7, 5.2), (r - 0.2, 5.5), (r - 0.2, 6.0), (0.0, 6.0)], 28, middle));
    for k in 0..14 { let a = k as f32 / 14.0 * std::f32::consts::TAU; let n = v(a.sin(), 0.0, a.cos()); o.push(rod(m.plaster, v(0.0, top + 0.4, 0.0) + n * (r - 0.45), v(0.0, top + 4.7, 0.0) + n * (r - 0.45), 0.22)); }
    let shell: Vec<(f32, f32)> = (0..=10).map(|k| { let a = k as f32 / 10.0 * std::f32::consts::FRAC_PI_2; ((r - 0.5) * a.cos(), 6.0 + 6.6 * a.sin()) }).collect();
    o.push(lathe(m.timber, &shell, 28, middle));
    o.push(lathe(m.stone, &[(1.1, 12.2), (1.1, 14.2), (1.3, 14.3), (0.0, 15.4)], 12, middle));
    o.push(rod(m.metal, v(0.0, high - 1.4, 0.0), v(0.0, high + 6.0, 0.0), 0.07));
    o.push(block(m.flowers, at(v(1.3, high + 5.0, 0.0)), v(2.5, 1.5, 0.05)));
}

/// A glazed footbridge `half` metres to either side; its underside is y = 0,
/// it runs along X.
pub fn bridge(half: f32, m: &Look) -> Vec<Primitive> {
    let (w, h, _) = BRIDGE;
    let mut o = vec![block(m.stone, at(v(0.0, 0.25, 0.0)), v(half * 2.0, 0.5, w * 2.0)), block(m.roof, at(v(0.0, h - 0.15, 0.0)), v(half * 2.0, 0.3, w * 2.0 + 0.3)),
        block(m.glass, at(v(0.0, h * 0.5, 0.0)), v(half * 2.0, h - 0.6, w * 2.0 - 0.2))];
    let bays = (half * 2.0 / 2.4).round().max(2.0) as usize;
    let x = |k: usize| (k as f32 / bays as f32 * 2.0 - 1.0) * half;
    for s in [-1.0f32, 1.0] {
        let z = s * (w - 0.05);
        o.push(block(m.shutter, at(v(0.0, 0.85, z)), v(half * 2.0, 0.7, 0.12)));
        for k in 0..=bays { o.push(block(m.frame, at(v(x(k), h * 0.5, z)), v(0.12, h - 0.3, 0.16))); }
        for k in 0..bays { let (a, b) = if k % 2 == 0 { (0.5, h - 0.3) } else { (h - 0.3, 0.5) }; o.push(bar(m.metal, v(x(k), a, z), v(x(k + 1), b, z), 0.1, 0.1, Vec3::Z)); }
    }
    o
}

/// A road bridge over a river along `way`, the middle of its top, from bank to
/// bank: a concrete deck with parapets, on piers, its ends let into the banks.
pub fn viaduct(way: &[Vec3], half: f32, road: u32, m: &Look) -> Vec<Primitive> {
    let mut o = Vec::new();
    let mut since = 0.0;
    for w in way.windows(2) {
        let (c, d) = ((w[0] + w[1]) * 0.5, w[1] - w[0]);
        let long = d.length() + 0.25;
        let turn = Affine3A::from_translation(c) * Affine3A::from_quat(glam::Quat::from_rotation_y((-d.x).atan2(-d.z)) * glam::Quat::from_rotation_x((d.y / d.length().max(0.01)).asin()));
        let on = |x: f32, y: f32| turn * Affine3A::from_translation(v(x, y, 0.0));
        o.push(block(road, on(0.0, -0.05), v(half * 2.0, 0.14, long)));
        o.push(block(m.stone, on(0.0, -0.55), v(half * 2.0 + 1.0, 0.9, long)));
        for s in [-1.0f32, 1.0] {
            o.push(block(m.stone, on(s * (half + 0.35), 0.35), v(0.32, 0.95, long)));
            o.push(block(m.metal, on(s * (half + 0.35), 1.02), v(0.10, 0.08, long)));
            // Two beams carry it.
            o.push(block(m.stone, on(s * half * 0.6, -1.35), v(0.7, 0.9, long)));
        }
        since += d.length();
        if since > 11.0 { since = 0.0; o.push(block(m.stone, Affine3A::from_translation(c - Vec3::Y * 6.6) * Affine3A::from_quat(glam::Quat::from_rotation_y((-d.x).atan2(-d.z))), v(half * 1.7, 10.0, 1.1))); }
    }
    o
}

pub fn shape(kind: HouseKind, m: &Look) -> Vec<Primitive> {
    let (half, eaves, ridge) = kind.size();
    let (w, d) = (half.x, half.y);
    let front = -d;
    let mut o = Vec::new();
    match kind { HouseKind::Terrace => { terrace(&mut o, m); return o; } HouseKind::Office => { office(&mut o, m); return o; } HouseKind::Ministry => { ministry(&mut o, m); return o; } _ if kind.tall() => { flats(&mut o, m, kind); return o; } _ => {} }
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
        HouseKind::Hotel | HouseKind::Flats | HouseKind::Tower | HouseKind::Terrace | HouseKind::Office | HouseKind::Ministry => {}
        HouseKind::Hall => {
            walls(&mut o, m.plaster, w, d, 0.2, eaves, ridge);
            roof(&mut o, m, w, d, eaves, ridge, 0.3);
            // Ribs, a strip of windows under the eaves, and two gates.
            for k in 0..=8 { let z = (k as f32 / 4.0 - 1.0) * (d - 0.1); for s in [-1.0f32, 1.0] { o.push(block(m.metal, at(v(s * (w + 0.04), eaves * 0.5, z)), v(0.12, eaves, 0.18))); } }
            for s in [-1.0f32, 1.0] { o.push(block(m.glass, at(v(s * (w + 0.02), eaves - 1.1, 0.0)), v(0.06, 1.1, d * 1.9))); }
            for x in [-6.0f32, 6.0] {
                o.push(block(m.shutter, at(v(x, 2.3, front - 0.04)), v(4.6, 4.2, 0.1)));
                for y in [0.9f32, 1.9, 2.9, 3.9] { o.push(block(m.metal, at(v(x, y, front - 0.10)), v(4.6, 0.08, 0.04))); }
            }
            for x in [-9.5f32, -2.0, 2.0, 9.5] { window(&mut o, m, v(x, 5.6, front - 0.02), Vec3::NEG_Z, 1.5, 0.9, false, false); }
            door(&mut o, m, v(0.0, 0.3, front), 1.1, 2.1);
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

/// From how many metres to the pixel on the plain version stands in.
pub const PLAIN: f32 = 0.14;

/// What is left of `parts` from where a window's frame is under a pixel: walls and
/// panes, no strips. Of a thin board the edges go too.
pub fn plain(parts: &[Primitive]) -> Vec<Primitive> {
    let mut out = Vec::new();
    for part in parts {
        let at = |i: u32| Vec3::from(part.vertices[i as usize].pos);
        let mut left = Primitive { material: part.material, vertices: part.vertices.clone(), indices: vec![] };
        // A block: six faces of two triangles, four corners each.
        if part.vertices.len() == 24 && part.indices.len() == 36 {
            for face in part.indices.chunks(6) {
                let (a, b) = ((at(face[1]) - at(face[0])).length(), (at(face[2]) - at(face[1])).length());
                let (narrow, long) = (a.min(b), a.max(b));
                if narrow >= 0.3 || (narrow >= 0.15 && long >= 6.0) { left.indices.extend_from_slice(face); }
            }
        } else {
            let (low, high) = part.vertices.iter().fold((Vec3::MAX, Vec3::MIN), |(l, h), q| (l.min(Vec3::from(q.pos)), h.max(Vec3::from(q.pos))));
            let mut size = (high - low).to_array();
            size.sort_by(f32::total_cmp);
            if size[1] >= 0.3 { left.indices.clone_from(&part.indices); }
        }
        if !left.indices.is_empty() { out.push(left); }
    }
    out
}

/// A building's mesh: as it is, and plain from afar.
pub fn mesh(parts: &[Primitive]) -> ClusterMesh {
    let (near, far) = (joined(parts), joined(&plain(parts)));
    let near: Vec<_> = near.iter().map(Primitive::part).collect();
    let far: Vec<_> = far.iter().map(Primitive::part).collect();
    ClusterMesh::build_near_and_far(&near, &far, PLAIN)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Clusters and triangles drawn where a surface may be `error` metres off.
    fn cut(mesh: &ClusterMesh, error: f32) -> (usize, u32) {
        let drawn = || mesh.clusters.iter().filter(|c| c.own_error <= error && error < c.parent_error);
        (drawn().count(), drawn().map(|c| c.tri_count).sum())
    }

    #[test]
    fn a_far_house_takes_few_clusters() {
        let m = Look { plaster: 0, stone: 1, timber: 2, roof: 3, glass: 4, frame: 5, shutter: 6, flowers: 7, metal: 8 };
        for kind in [HouseKind::Chalet, HouseKind::Stone, HouseKind::Barn, HouseKind::Chapel, HouseKind::Hotel, HouseKind::Flats, HouseKind::Tower, HouseKind::Terrace, HouseKind::Office, HouseKind::Hall, HouseKind::Ministry] {
            let mesh = mesh(&shape(kind, &m));
            let (clusters, triangles) = cut(&mesh, PLAIN);
            assert!(clusters <= 50 && triangles < 5_000, "{kind:?}: {clusters} clusters, {triangles} triangles");
        }
    }

    /// What is drawn fits what the simulation holds for solid, and faces out.
    #[test]
    fn houses_are_as_big_as_they_block() {
        let m = Look { plaster: 0, stone: 1, timber: 2, roof: 3, glass: 4, frame: 5, shutter: 6, flowers: 7, metal: 8 };
        for kind in [HouseKind::Chalet, HouseKind::Stone, HouseKind::Barn, HouseKind::Chapel, HouseKind::Hotel, HouseKind::Flats, HouseKind::Tower, HouseKind::Terrace, HouseKind::Office, HouseKind::Hall, HouseKind::Ministry] {
            let parts = shape(kind, &m);
            let (half, _, ridge) = kind.size();
            let all = || parts.iter().flat_map(|p| p.vertices.iter());
            let wide = all().map(|q| q.pos[0].abs()).fold(0.0, f32::max);
            assert!(wide >= half.x && wide < half.x + 1.6, "{kind:?} {wide}");
            assert!(all().any(|q| (q.pos[1] - ridge).abs() < 0.41));
            let faces: usize = parts.iter().map(|p| p.indices.len() / 3).sum();
            assert!(faces < if kind.tall() { 30_000 } else { 12_000 }, "{kind:?}: {faces} triangles");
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
