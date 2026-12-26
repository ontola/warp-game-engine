//! What the city stands on and what stands about in it: streets with their
//! lines, pavements, lamps, parked cars, the market's stalls and fountain. The
//! houses are drawn by `village.rs`, the people by `render::crowd`; where all
//! of it goes follows from `rotorwash::city`.
use crate::village::flat;
use crate::kit::{at, lathe, place, rod, turned};
use crate::village::block;
use glam::{Affine3A, Quat, Vec2, Vec3};
use render::primitives::Primitive;
use render::cluster::{ClusterMesh, SimplificationPolicy, Vertex};
use render::crowd::{Crowd, Seat};
use render::scene::{Material, Scene};
use rotorwash::city::{blocks, dice, district, District, Site, BLOCKS, KERB, PAVED, PITCH, SIZE, SQUARES, STREET};
use std::f32::consts::{PI, TAU};

fn v(x: f32, y: f32, z: f32) -> Vec3 { Vec3::new(x, y, z) }

/// A flat spot for the town, no water on it or beside it, clear of `taken`
/// (places and how far from the streets) and in the sun: where it lies and how much the land there differs.
pub fn site(from: Vec2, taken: &[(Vec2, f32)], sun: Vec3, land: impl Fn(Vec2) -> Option<f32>) -> Option<(Site, f32)> {
    let mut best: Option<(f32, Site, f32)> = None;
    for k in 0..900 {
        let p = from + Vec2::from_angle(k as f32 * 2.399) * 130.0 * (k as f32).sqrt();
        for turn in 0..8 {
            let heading = turn as f32 * PI / 8.0;
            let right = Vec2::from_angle(heading);
            let off = |q: Vec2| { let d = q - p; (Vec2::new(d.dot(right), d.dot(right.perp())).abs() - SIZE * 0.5).max(Vec2::ZERO).length() };
            if taken.iter().any(|(q, r)| off(*q) < *r) { continue; }
            let mut heights = Vec::with_capacity(35);
            for j in -2..=2 { for i in -3..=3 {
                let q = Vec2::new(i as f32 / 3.0, j as f32 / 2.0) * SIZE * 0.54;
                heights.extend(land(p + right * q.x + right.perp() * q.y));
            } }
            if heights.len() < 35 { continue; }
            let mean = heights.iter().sum::<f32>() / 35.0;
            let worst = heights.iter().map(|h| (h - mean).abs()).fold(0.0, f32::max);
            let price = worst + p.distance(from) * 0.02;
            if best.as_ref().is_some_and(|b| price >= b.0) { continue; }
            // A mountain between it and the sun costs as much as a bad slope.
            let shaded = [Vec2::ZERO, SIZE * 0.4, SIZE * -0.4].iter().filter(|q| {
                let foot = p + right * q.x + right.perp() * q.y;
                (1..90).any(|s| { let a = Vec3::new(foot.x, mean + 5.0, foot.y) + sun * (s as f32 * 60.0); land(Vec2::new(a.x, a.z)).is_some_and(|h| h > a.y) })
            }).count();
            let price = price + shaded as f32 * 25.0;
            if best.as_ref().is_none_or(|b| price < b.0) { best = Some((price, Site { at: Vec3::new(p.x, mean, p.y), heading }, worst)); }
        }
    }
    best.map(|(_, site, worst)| (site, worst))
}

/// The flattest spot for a gun within 110 m of `at`; `land` has no height
/// where nothing can stand.
pub fn level(at: Vec3, land: impl Fn(Vec2) -> Option<f32>) -> Vec3 {
    let from = Vec2::new(at.x, at.z);
    let mut best = (f32::INFINITY, at.with_y(land(from).unwrap_or(at.y)));
    for k in 0..120 {
        let p = from + Vec2::from_angle(k as f32 * 2.399) * 10.0 * (k as f32).sqrt();
        let Some(h) = land(p) else { continue };
        let Some(off) = (0..8).map(|k| land(p + Vec2::from_angle(k as f32 * PI / 4.0) * 11.0).map(|o| (o - h).abs())).try_fold(0.0f32, |a, b| b.map(|b| a.max(b))) else { continue };
        let price = off + p.distance(from) * 0.015;
        if price < best.0 { best = (price, Vec3::new(p.x, h, p.y)); }
    }
    best.1
}

/// Material indices.
#[derive(Clone, Copy)]
pub struct Look { pub asphalt: u32, pub paving: u32, pub kerb: u32, pub line: u32, pub stripes: u32, pub grass: u32, pub metal: u32, pub lamp: u32, pub wood: u32, pub water: u32, pub cloth: [u32; 4], pub fruit: [u32; 3] }

impl Look {
    pub fn new(scene: &mut Scene, coat: i32, cloth: i32, metal: u32) -> Self {
        let stripes = crate::bake::stripes(scene, 0.5 / STRIPE, 0.72, 0.075);
        let stripes = scene.add_material(Material { tint: [1.0; 3], layer: stripes, roughness: 1.0, flags: 0, scale: 1.0, metal: 0.0 });
        let mut add = |tint: [f32; 3], layer: i32, roughness: f32| scene.add_material(Material { tint, layer, roughness, flags: 0, scale: 1.0, metal: 0.0 });
        Look { asphalt: add([0.075, 0.075, 0.08], coat, 0.92), paving: add([0.36, 0.34, 0.31], coat, 0.9), kerb: add([0.44, 0.43, 0.41], coat, 0.9), line: add([0.72, 0.72, 0.70], -1, 0.8), grass: add([0.10, 0.17, 0.045], coat, 0.97), stripes, metal,
            lamp: add([0.75, 0.74, 0.68], -1, 0.4), wood: add([0.24, 0.15, 0.08], cloth, 0.85), water: add([0.03, 0.09, 0.11], -1, 0.05),
            cloth: [[0.62, 0.06, 0.04], [0.70, 0.66, 0.56], [0.05, 0.22, 0.32], [0.72, 0.42, 0.06]].map(|c| add(c, cloth, 0.9)),
            fruit: [[0.62, 0.20, 0.02], [0.45, 0.03, 0.03], [0.12, 0.30, 0.04]].map(|c| add(c, -1, 0.7)) }
    }
}

/// From one stripe of a crossing to the next, metres.
const STRIPE: f32 = 1.1;
/// How far paint lies above what it is on, metres: enough at the far end of town.
const PAINT: f32 = 0.02;

/// The streets as rectangles that touch and never overlap, from corner to
/// corner; a crossing (with the way its stripes follow each other) is one of
/// them. One sheet over all of the town with the crossings 2 cm above it hid
/// them at some zooms: across a triangle of a kilometre depth is not that exact.
fn streets() -> Vec<(Vec2, Vec2, Option<Vec2>)> {
    let half = (BLOCKS - 1).as_vec2() * 0.5;
    let wide = (PITCH - PAVED) * 0.5;
    let mut out = Vec::new();
    let mut rect = |c: Vec2, h: Vec2, along: Option<Vec2>| out.push((c - h, c + h, along));
    // The stripes begin this far from the end of the pavement.
    let (off, deep) = (0.9, 1.5);
    for i in 0..=BLOCKS.x { for j in 0..=BLOCKS.y {
        let c = Vec2::new((i as f32 - half.x - 0.5) * PITCH.x, (j as f32 - half.y - 0.5) * PITCH.y);
        // The corner, and the bits of the other street up to its crossings.
        rect(c, Vec2::new(wide.x, wide.y + off), None);
        for s in [-1.0f32, 1.0] { rect(c + Vec2::X * s * (wide.x + off * 0.5), Vec2::new(off * 0.5, wide.y), None); }
        for (on, middle, long, side, inner) in [(j < BLOCKS.y, c + Vec2::Y * PITCH.y * 0.5, Vec2::Y * PAVED.y * 0.5, Vec2::X * wide.x, (1..BLOCKS.x).contains(&i)), (i < BLOCKS.x, c + Vec2::X * PITCH.x * 0.5, Vec2::X * PAVED.x * 0.5, Vec2::Y * wide.y, (1..BLOCKS.y).contains(&j))] {
            if !on { continue; }
            let d = long.normalize();
            for s in [-1.0f32, 1.0] { rect(middle + s * (long - d * (off + deep)), side + d * deep, inner.then(|| side.normalize())); }
            rect(middle, side + long - d * (off + 2.0 * deep), None);
        }
    } }
    out
}

/// The streets and pavements, in the town's directions round its middle.
pub fn ground(m: &Look) -> Vec<Primitive> {
    // What the streets lie on; seen only at the town's edge.
    let mut o = vec![block(m.asphalt, at(v(0.0, STREET - 1.0, 0.0)), v(SIZE.x, 1.6, SIZE.y))];
    o.extend(streets().into_iter().filter(|s| s.2.is_none()).map(|(a, b, _)| flat(m.asphalt, &[v(a.x, STREET, a.y), v(a.x, STREET, b.y), v(b.x, STREET, b.y), v(b.x, STREET, a.y)])));
    for b in blocks() {
        let c = Site::block(b);
        o.push(block(m.kerb, at(v(c.x, KERB * 0.5 - 0.03, c.y)), v(PAVED.x + 0.3, KERB, PAVED.y + 0.3)));
        o.push(block(m.paving, at(v(c.x, KERB * 0.5, c.y)), v(PAVED.x, KERB, PAVED.y)));
        // Gardens and parks: grass within the pavement, with paths across a park.
        match district(b) {
            District::Homes => o.push(block(m.grass, at(v(c.x, KERB * 0.5 + 0.03, c.y)), v(PAVED.x - 9.0, KERB, PAVED.y - 9.0))),
            District::Park => for l in LAWNS { o.push(block(m.grass, at(v(c.x + l.x, KERB * 0.5 + 0.03, c.y + l.y)), v(LAWN.x, KERB, LAWN.y))); },
            _ => {}
        }
    }
    o
}

/// What is painted on the streets and laid into the squares: flat, and a mesh
/// of its own. As thin blocks in the ground's mesh its coarser levels sank
/// into the asphalt, and stripes came and went with the view. A crossing is one
/// sheet with its stripes in the texture and takes the asphalt's place
/// ([`streets`]).
pub fn markings(m: &Look) -> Vec<Primitive> {
    let mut o = Vec::new();
    let mut lay = |material: u32, c: Vec2, y: f32, size: Vec2| {
        let h = size * 0.5;
        o.push(flat(material, &[v(c.x - h.x, y, c.y - h.y), v(c.x - h.x, y, c.y + h.y), v(c.x + h.x, y, c.y + h.y), v(c.x + h.x, y, c.y - h.y)]));
    };
    let mut line = |c: Vec2, size: Vec2| lay(m.line, c, STREET + PAINT, size);
    // Thirteen stripes next to each other, in the street itself.
    let crossings: Vec<Primitive> = streets().into_iter().filter_map(|(a, b, along)| {
        let (along, c) = (along?, (a + b) * 0.5);
        let corner = |p: Vec2| { let q = p - c; Vertex { pos: [p.x, STREET, p.y], normal: [0.0, 1.0, 0.0], uv: [(q.dot(along) / STRIPE + 6.5) / 8.0, (q.dot(along.perp()) + 1.5) / (8.0 * STRIPE)] } };
        Some(Primitive { material: m.stripes, vertices: vec![corner(a), corner(Vec2::new(a.x, b.y)), corner(b), corner(Vec2::new(b.x, a.y))], indices: vec![0, 1, 2, 0, 2, 3], ..Default::default() })
    }).collect();
    let half = (BLOCKS - 1).as_vec2() * 0.5;
    // A dashed line down every street, and a crossing at every corner.
    for i in 0..=BLOCKS.x { for j in 0..BLOCKS.y {
        let (x, y) = ((i as f32 - half.x - 0.5) * PITCH.x, (j as f32 - half.y) * PITCH.y);
        for k in -3..=3 { line(Vec2::new(x, y + k as f32 * 7.0), Vec2::new(0.14, 3.0)); }
    } }
    for j in 0..=BLOCKS.y { for i in 0..BLOCKS.x {
        let (x, y) = ((i as f32 - half.x) * PITCH.x, (j as f32 - half.y - 0.5) * PITCH.y);
        for k in -4..=4 { line(Vec2::new(x + k as f32 * 7.0, y), Vec2::new(3.0, 0.14)); }
    } }
    // Bands of lighter stone over the squares.
    for b in SQUARES {
        let c = Site::block(b);
        for k in -4i32..=4 {
            lay(m.kerb, c + Vec2::X * k as f32 * 8.0, KERB + PAINT, Vec2::new(0.5, PAVED.y));
            if k.abs() < 4 { lay(m.kerb, c + Vec2::Y * k as f32 * 8.0, KERB + PAINT * 0.8, Vec2::new(PAVED.x, 0.5)); }
        }
    }
    o.extend(crossings);
    o
}

/// The lawns of a park, from its middle: where and how large.
const LAWNS: [Vec2; 4] = [Vec2::new(-15.5, -12.5), Vec2::new(15.5, -12.5), Vec2::new(15.5, 12.5), Vec2::new(-15.5, 12.5)];
const LAWN: Vec2 = Vec2::new(28.0, 22.0);

/// A lamp whose arm reaches out to -Z.
pub fn lamp(m: &Look) -> Vec<Primitive> {
    vec![lathe(m.metal, &[(0.0, 0.0), (0.17, 0.0), (0.15, 0.5), (0.07, 0.7), (0.05, 7.4), (0.0, 7.4)], 10, Affine3A::IDENTITY), rod(m.metal, v(0.0, 7.3, 0.0), v(0.0, 7.7, -1.9), 0.04), block(m.lamp, at(v(0.0, 7.66, -2.1)), v(0.32, 0.12, 0.8))]
}

/// A market stall under a striped awning: crates of fruit on a table.
pub fn stall(m: &Look, k: usize) -> Vec<Primitive> {
    let mut o = Vec::new();
    let (a, b) = (m.cloth[k % 4], m.cloth[1]);
    for x in [-1.45f32, 1.45] { for z in [-1.0f32, 1.0] { o.push(rod(m.metal, v(x, 0.0, z), v(x, if z < 0.0 { 2.3 } else { 2.8 }, z), 0.03)); } }
    for s in 0..6 { o.push(block(if s % 2 == 0 { a } else { b }, at(v(-1.375 + s as f32 * 0.55, 2.55, -0.15)) * turned(Quat::from_rotation_x(-0.22), Vec3::ZERO), v(0.55, 0.05, 2.9))); }
    for s in 0..6 { o.push(block(if s % 2 == 0 { a } else { b }, at(v(-1.375 + s as f32 * 0.55, 2.08, -1.56)), v(0.55, 0.32, 0.03))); }
    o.push(block(m.wood, at(v(0.0, 0.8, -0.3)), v(2.8, 0.08, 1.3)));
    o.push(block(a, at(v(0.0, 0.42, -0.93)), v(2.8, 0.76, 0.03)));
    for i in 0..5 { for j in 0..2 {
        let c = v(-1.1 + i as f32 * 0.55, 0.92, -0.62 + j as f32 * 0.6);
        o.push(block(m.wood, at(c), v(0.5, 0.17, 0.5)));
        for (x, z) in [(-0.12f32, -0.12f32), (0.12, -0.12), (0.0, 0.1)] { o.push(lathe(m.fruit[(i + j * 2 + k) % 3], &[(0.0, -0.1), (0.1, -0.05), (0.13, 0.02), (0.08, 0.1), (0.0, 0.12)], 8, at(c + v(x, 0.12, z)))); }
    } }
    o
}

/// A round table under a parasol, a chair on either side.
pub fn terrace(m: &Look, k: usize) -> Vec<Primitive> {
    let mut o = vec![rod(m.metal, Vec3::ZERO, v(0.0, 2.6, 0.0), 0.025), lathe(m.wood, &[(0.0, 0.72), (0.45, 0.72), (0.45, 0.76), (0.0, 0.76)], 14, Affine3A::IDENTITY),
        lathe(m.cloth[k % 4], &[(0.0, 2.2), (1.45, 2.12), (1.5, 2.12), (0.0, 2.68)], 8, Affine3A::IDENTITY)];
    for s in [-1.0f32, 1.0] { o.push(block(m.wood, at(v(s * 0.85, 0.45, 0.0)), v(0.42, 0.05, 0.42))); o.push(block(m.wood, at(v(s * 1.05, 0.72, 0.0)), v(0.04, 0.5, 0.42))); for z in [-0.18f32, 0.18] { o.push(rod(m.metal, v(s * 1.03, 0.0, z), v(s * 1.03, 0.47, z), 0.015)); o.push(rod(m.metal, v(s * 0.68, 0.0, z), v(s * 0.68, 0.45, z), 0.015)); } }
    o
}

/// The market's fountain: a basin, a column and a bowl.
pub fn fountain(m: &Look) -> Vec<Primitive> {
    vec![lathe(m.kerb, &[(0.0, 0.0), (4.2, 0.0), (4.2, 0.2), (3.9, 0.22), (3.9, 0.78), (4.05, 0.84), (3.5, 0.84), (3.5, 0.3), (0.0, 0.3)], 32, Affine3A::IDENTITY), lathe(m.water, &[(3.55, 0.62), (0.0, 0.62)], 32, Affine3A::IDENTITY),
        lathe(m.kerb, &[(0.7, 0.3), (0.45, 0.9), (0.35, 2.3), (0.9, 2.6), (1.7, 3.0), (1.75, 3.12), (1.5, 3.05), (0.3, 2.9), (0.25, 4.0), (0.4, 4.3), (0.2, 4.9), (0.0, 5.2)], 24, Affine3A::IDENTITY)]
}

/// What stands about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Thing { Lamp, Stall(usize), Table(usize), Fountain, Car(usize) }

/// All of it: where in the town, and which way it looks (0: to -Z).
pub fn things() -> Vec<(Thing, Vec2, f32)> {
    let mut o = Vec::new();
    for (n, b) in blocks().enumerate() {
        let c = Site::block(b);
        let h = PAVED * 0.5;
        for x in [-22.0f32, 0.0, 22.0] { for s in [-1.0f32, 1.0] { o.push((Thing::Lamp, c + Vec2::new(x, s * (h.y - 0.6)), if s < 0.0 { 0.0 } else { PI })); } }
        for y in [-14.0f32, 14.0] { for s in [-1.0f32, 1.0] { o.push((Thing::Lamp, c + Vec2::new(s * (h.x - 0.6), y), s * PI * 0.5)); } }
        // Cars at the kerb, here and there a gap.
        for (side, k) in (0..4).flat_map(|s| (0..if s < 2 { 7 } else { 5 }).map(move |k| (s, k))) {
            let i = n * 32 + side * 8 + k;
            if dice(i, 20) < 0.42 { continue; }
            let paint = (dice(i, 21) * 5.0) as usize;
            let along = (k as f32 - if side < 2 { 3.0 } else { 2.0 }) * 6.6;
            // The VIP walks to their car there.
            if side == 0 && (c + Vec2::new(along, -h.y)).distance(rotorwash::city::FRONT_DOOR) < 7.0 { continue; }
            // The march fills the streets along its square.
            let kerb = c + match side { 0 | 1 => Vec2::new(along, 0.0), 2 => Vec2::new(-h.x - 1.4, along), _ => Vec2::new(h.x + 1.4, along) } - Site::block(SQUARES[2]);
            if side > 1 && kerb.x.abs() < 52.0 && kerb.y.abs() < 32.0 { continue; }
            let flip = if dice(i, 22) < 0.12 { PI } else { 0.0 };
            o.push(match side { 0 => (Thing::Car(paint), c + Vec2::new(along, -h.y - 1.4), PI * 0.5 + flip), 1 => (Thing::Car(paint), c + Vec2::new(along, h.y + 1.4), -PI * 0.5 + flip),
                2 => (Thing::Car(paint), c + Vec2::new(-h.x - 1.4, along), flip), _ => (Thing::Car(paint), c + Vec2::new(h.x + 1.4, along), PI + flip) });
        }
    }
    let market = Site::block(SQUARES[0]);
    o.push((Thing::Fountain, market, 0.0));
    let mut k = 0;
    for (row, t) in rotorwash::city::STALLS.into_iter().enumerate() {
        let half = PAVED * 0.5 * t;
        let along = [3, 5][row];
        for (side, n) in [(0, along), (1, along), (2, along - 1), (3, along - 1)] { for j in 0..n {
            let q = (j as f32 - (n - 1) as f32 * 0.5) * 7.0;
            // The inner ones look in, the outer ones out: a lane with their backs to it.
            let (p, look) = match side { 0 => (Vec2::new(q, -half.y), 0.0), 1 => (Vec2::new(q, half.y), PI), 2 => (Vec2::new(-half.x, q), -PI * 0.5), _ => (Vec2::new(half.x, q), PI * 0.5) };
            o.push((Thing::Stall(k), market + p, look + if row == 0 { PI } else { 0.0 }));
            k += 1;
        } }
    }
    let small = Site::block(SQUARES[1]);
    o.push((Thing::Fountain, small + Vec2::new(-16.0, 0.0), 0.0));
    for k in 0..30 { o.push((Thing::Table(k / 6), small + Vec2::new(4.0 + (k % 6) as f32 * 4.6, ((k / 6) as f32 - 2.0) * 6.4), dice(k, 23) * 3.0)); }
    o
}

/// What the marchers' signs say.
pub const SIGNS: [&str; 6] = ["LET US VOTE", "NO MORE FEAR", "WE WILL SPEAK", "BREAD AND PEACE", "FREE THEM ALL", "NOT AFRAID"];
/// What stands on the long banners at the front, and where they hang on the square.
pub const BANNERS: [(&str, f32); 3] = [("THE STREET BELONGS TO US", -17.0), ("FREEDOM", 0.0), ("SOLDIERS, GO HOME", 17.0)];
/// How many marchers carry a sign.
pub const CARRIED: usize = 170;

/// A sign on a stick, printed on both sides, held up over the heads; or a
/// banner between two sticks. It reads from +Z.
pub fn sign(m: &Look, print: &crate::bake::Printed, w: f32, h: f32, long: bool) -> Vec<Primitive> {
    let up = if long { 1.95 } else { 2.35 };
    let mut o = Vec::new();
    for x in if long { vec![-w * 0.5, w * 0.5] } else { vec![0.0] } { o.push(rod(m.wood, v(x, 1.0, -0.02), v(x, up + h * 0.4, -0.02), 0.018)); }
    let face = Affine3A::from_rotation_x(PI * 0.5);
    o.push(crate::kit::plate(print.material, at(v(0.0, up, 0.012)) * face, w, h, print.uv));
    o.push(crate::kit::plate(print.material, at(v(0.0, up, -0.045)) * Affine3A::from_rotation_y(PI) * face, w, h, print.uv));
    o
}

/// Where the sign of marcher `n` (`None`: banner `k`) is: over the head of who stands
/// there; it tips over as they run off and stays on the ground.
pub fn held(city: &rotorwash::city::City, n: Option<usize>, k: usize, time: f32) -> Option<Affine3A> {
    let s = city.standoff.as_ref()?;
    let i = n.unwrap_or(k + 500);
    let p = n.map_or(Vec2::new(BANNERS[k].1, 23.6), rotorwash::city::listener);
    let place = city.site.place(Site::block(SQUARES[2]) + p + Vec2::new(0.0, 0.3)) + Vec3::Y * (rotorwash::city::footing(p) + 0.01);
    // How far it has gone over.
    let over = match n {
        Some(n) => {
            if n >= s.marchers.len() { return None; }
            let w = &city.crowd.walks[s.marchers.start + n];
            if w.down { 1.0 } else { let q = w.at(time) - place; (Vec2::new(q.x, q.z).length() - 0.8) / 1.6 }
        }
        // The first salvo in the air is enough for those who hold a banner.
        None => (time - s.warns() - 2.4) / 0.9,
    }.clamp(0.0, 1.0);
    let turn = Quat::from_rotation_y(-city.site.heading + if n.is_some() { (dice(i, 43) - 0.5) * 0.8 } else { 0.0 });
    Some(if over == 0.0 {
        // Hands do not hold still.
        let t = time * (1.6 + dice(i, 44)) + dice(i, 45) * TAU;
        let sway = if n.is_some() { 1.0 } else { 0.25 };
        Affine3A::from_rotation_translation(turn * Quat::from_rotation_z(0.10 * sway * t.sin()), place + Vec3::Y * 0.07 * sway * (t * 1.7).sin().abs())
    } else {
        // Slowly at first, then down flat.
        Affine3A::from_rotation_translation(turn * Quat::from_rotation_y(over * dice(i, 46) * 5.0) * Quat::from_rotation_x(-PI * 0.5 * over * over), place + Vec3::Y * 0.06 * over)
    })
}

/// Which of the shirts person `i` wears.
pub fn shirt(i: usize) -> usize { (dice(i, 33) * crate::soldiers::SHIRTS.len() as f32) as usize }

/// The people's bodies and clothes; where they go comes from the simulation.
pub fn people(scene: &mut Scene, count: usize) -> Crowd {
    // Their mesh is never drawn: they are Warp Humans.
    let none = scene.meshes.len() - 1;
    let mut crowd = Crowd::reserve(scene, count);
    let seats: Vec<Seat> = (0..count).map(|i| Seat { pos: Vec3::ZERO, yaw: 0.0, scale: if i + rotorwash::exfil::PEOPLE >= count { TALL } else { 1.56 + 0.32 * dice(i, 30) }, width: 1.0, phase: dice(i, 31), tempo: dice(i, 32), hop: 0.0, body: none, arms: none }).collect();
    crowd.set_seats(scene, &seats, Vec2::ZERO);
    crowd.set_humans(11, &seats);
    for i in 0..count { crowd.set_human_shirt(i, crate::soldiers::SHIRTS[shirt(i)]); }
    // The leader in white, and the two who guard them in black.
    for (n, c) in [[0.05; 3], [0.92, 0.92, 0.90], [0.05; 3]].into_iter().enumerate() { crowd.set_human_shirt(count - EXTRA + n, c); }
    for n in 0..rotorwash::exfil::PEOPLE { crowd.set_human_shirt(count - rotorwash::exfil::PEOPLE + n, if n == 0 { [0.92, 0.92, 0.90] } else { [0.20, 0.24, 0.15] }); }
    crowd
}

/// Whom the crowd has past the town's own: those who ride with the VIP's car,
/// and the VIP and our team at the stage.
pub const EXTRA: usize = rotorwash::escort::RIDERS + rotorwash::exfil::PEOPLE;
/// How tall our team are, metres; what they wear is built to it.
const TALL: f32 = 1.78;

/// The stage the VIP speaks from, with its loudspeakers and a microphone;
/// the people are along +z.
pub fn stage(m: &Look) -> Vec<Primitive> {
    let (w, d, h) = (rotorwash::exfil::STAGE_HALF.x, rotorwash::exfil::STAGE_HALF.y, rotorwash::exfil::STAGE_HIGH);
    let mut o = vec![block(m.wood, at(v(0.0, h - 0.06, 0.0)), v(w * 2.0, 0.12, d * 2.0))];
    // A skirt of cloth round three sides.
    o.push(block(m.cloth[2], at(v(0.0, h * 0.5 - 0.06, d - 0.03)), v(w * 2.0 - 0.04, h - 0.12, 0.03)));
    for s in [-1.0f32, 1.0] {
        o.push(block(m.cloth[2], at(v(s * (w - 0.03), h * 0.5 - 0.06, 0.0)), v(0.03, h - 0.12, d * 2.0 - 0.04)));
        // Cloth behind it on poles.
        o.push(block(m.cloth[1], at(v(s * 2.75, h + 1.35, -d + 0.10)), v(2.7, 2.3, 0.03)));
        for x in [1.4f32, 4.1] { o.push(rod(m.metal, v(s * x, h, -d + 0.06), v(s * x, h + 2.6, -d + 0.06), 0.035)); }
        for y in [h, h + 0.92] { o.push(block(m.metal, at(v(s * (w - 0.5), y + 0.45, d - 0.55)), v(0.62, 0.88, 0.55))); o.push(lathe(m.line, &[(0.0, 0.0), (0.10, 0.03), (0.20, 0.0)], 16, at(v(s * (w - 0.5), y + 0.45, d - 0.265)) * Affine3A::from_rotation_x(PI * 0.5))); }
    }
    o.push(rod(m.metal, v(-4.1, h + 2.6, -d + 0.06), v(4.1, h + 2.6, -d + 0.06), 0.035));
    // A curtain in the opening, which the team leaves through: against the dark
    // street nobody could see the VIP speak.
    o.push(block(m.cloth[1], at(v(0.0, h + 1.35, -d - 0.02)), v(2.9, 2.3, 0.02)));
    // The microphone stands before the VIP.
    o.push(rod(m.metal, v(0.0, h, 1.36), v(0.0, h + 1.42, 1.36), 0.014));
    o.push(rod(m.metal, v(0.0, h + 1.42, 1.36), v(0.0, h + 1.50, 1.20), 0.022));
    o.push(lathe(m.metal, &[(0.0, 0.0), (0.16, 0.0), (0.16, 0.02), (0.0, 0.03)], 12, at(v(0.0, h, 1.36))));
    o
}

/// What our team wear over their clothes: helmet, vest, pack and a rifle
/// across the chest. Feet on y = 0, looking along -Z.
pub fn gear(green: u32, dark: u32) -> Vec<Primitive> {
    let y = TALL;
    let mut o = vec![lathe(green, &[(0.128, -0.05), (0.137, 0.0), (0.128, 0.06), (0.085, 0.115), (0.0, 0.135)], 14, at(v(0.0, y - 0.105, 0.0)) * Affine3A::from_scale(v(1.0, 1.0, 1.15)))];
    for z in [-0.135f32, 0.135] { o.push(crate::kit::rbox(green, at(v(0.0, y - 0.50, z)), v(0.33, 0.42, 0.07), 0.025, 1)); }
    for s in [-1.0f32, 1.0] {
        o.push(crate::kit::rbox(green, at(v(s * 0.165, y - 0.58, 0.0)), v(0.05, 0.22, 0.26), 0.02, 1));
        o.push(crate::kit::rbox(green, at(v(s * 0.115, y - 0.285, 0.0)), v(0.06, 0.05, 0.28), 0.02, 1));
        o.push(crate::kit::rbox(dark, at(v(s * 0.08, y - 0.60, -0.185)), v(0.08, 0.14, 0.05), 0.012, 1));
    }
    o.push(crate::kit::rbox(green, at(v(0.0, y - 0.50, 0.225)), v(0.28, 0.40, 0.14), 0.04, 1));
    // The rifle hangs across, its barrel down to one side.
    let along = |t: f32| v(0.17, y - 0.42, -0.24).lerp(v(-0.30, y - 0.78, -0.30), t);
    o.push(rod(dark, along(0.05), along(0.62), 0.030));
    o.push(rod(dark, along(0.6), along(1.15), 0.012));
    o.push(rod(dark, along(0.45), along(0.40) - Vec3::Y * 0.17, 0.018));
    o
}

/// Where member `n` of the team is, looking the way they go.
pub fn mate(world: &rotorwash::World, n: usize, time: f32) -> Option<Affine3A> {
    let f = world.plan.exfil.as_ref()?.people.get(n).filter(|f| !f.down)?;
    let way = f.walk.way(time);
    Some(Affine3A::from_rotation_translation(Quat::from_rotation_y(f.walk.turned_by(time) - way.x.atan2(-way.y)), f.walk.at(time)))
}

/// A thing's parts turned and put where it stands, on the ground of the town.
pub fn stand(site: &Site, thing: Thing, p: Vec2, turn: f32) -> Affine3A {
    let y = if matches!(thing, Thing::Car(_)) { STREET } else { KERB };
    Affine3A::from_rotation_translation(Quat::from_rotation_y(-site.heading - turn), site.place(p) + Vec3::Y * y)
}

/// A car of one mesh, its wheels on y = 0.
pub fn car(m: &crate::models::Livery) -> Vec<Primitive> { crate::models::estate(m).into_iter().flatten().map(|p| place(p, Affine3A::IDENTITY)).collect() }

/// The mesh of what stands about in hundreds. Up close whole; from where 5 cm is
/// a pixel its parts are joined, or a far one would take a cluster for each.
pub fn many(parts: &[Primitive]) -> ClusterMesh {
    let joined = render::primitives::joined(parts);
    let [near, far] = [parts, &joined].map(|p| p.iter().map(Primitive::part).collect::<Vec<_>>());
    ClusterMesh::build(&near).leaves().with_coarse_hierarchy(ClusterMesh::build_with_policy(&far, |_| SimplificationPolicy::ShadingNormals), 0.05).compact()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_far_car_takes_few_clusters() {
        let m = crate::models::Livery { body: 0, engine: 1, canvas: 2, metal: 3, tyre: 4, glass: 5 };
        let mesh = many(&car(&m));
        let drawn = |error: f32| { let c = || mesh.clusters.iter().filter(|c| c.own_error <= error && error < c.parent_error); (c().count(), c().map(|c| c.tri_count).sum::<u32>()) };
        println!("{:?}", [0.0, 0.05, 0.1, 0.2, 0.4, 1.0].map(drawn));
        assert!(drawn(0.2).0 <= 30, "{:?}", drawn(0.2));
    }

    #[test]
    fn a_town_goes_where_it_is_flat() {
        let land = |p: Vec2| (p.x < 2500.0).then(|| 60.0 * (-(p - Vec2::new(-900.0, 1200.0)).length() / 900.0).exp().min(0.35) + (p.x * 0.01).sin() * (p.distance(Vec2::new(-900.0, 1200.0)) * 0.002));
        let (site, worst) = super::site(Vec2::ZERO, &[(Vec2::ZERO, 300.0)], Vec3::Y, land).unwrap();
        assert!(worst < 8.0 && Vec2::new(site.at.x, site.at.z).length() > 600.0, "{site:?} {worst}");
    }

    #[test]
    fn nothing_stands_in_a_house_or_the_way() {
        let site = Site::default();
        let houses = rotorwash::city::houses(&site);
        let things = things();
        assert!(things.iter().filter(|t| matches!(t.0, Thing::Car(_))).count() > 200);
        for (t, p, _) in &things {
            assert!(rotorwash::village::roofs(&houses, p.x, p.y).is_none(), "{t:?} at {p}");
            assert!((p.abs() - SIZE * 0.5).max_element() < 1.0);
        }
    }
}
