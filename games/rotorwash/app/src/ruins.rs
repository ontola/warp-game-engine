//! Buildings that come apart. The mesh of each kind is made hollow, gets floors
//! and rooms inside, and is cut into the pieces of `rotorwash::ruin::grid`:
//! bodies round jittered points, so that what breaks breaks askew. While a
//! building is whole its one mesh is drawn; from the first piece that goes, the
//! pieces are. Those that nothing holds up fall, and lie where they land.
use crate::craters::hash;
use crate::village::{self, Look};
use glam::{Affine3A, Quat, Vec2, Vec3};
use render::cluster::{ClusterMesh, Vertex};
use render::primitives::Primitive;
use rotorwash::ruin::{grid, Grid, Loose};
use rotorwash::village::{House, HouseKind, GROUND_FLOOR, PARAPET, STOREY};
use std::collections::BTreeMap;

/// How thick a hollowed wall is.
const WALL: f32 = 0.35;

#[derive(Clone)]
struct Poly { material: u32, points: Vec<Vertex>, /// Seen from afar too.
    far: bool }

/// Something to cut: closed and convex, or a loose surface.
struct Solid { polys: Vec<Poly>, core: Option<u32>, low: Vec3, high: Vec3 }

fn lerp(a: &Vertex, b: &Vertex, t: f32) -> Vertex {
    let mix = |a: &[f32], b: &[f32], k: usize| a[k] + (b[k] - a[k]) * t;
    Vertex { pos: std::array::from_fn(|k| mix(&a.pos, &b.pos, k)), normal: std::array::from_fn(|k| mix(&a.normal, &b.normal, k)), uv: std::array::from_fn(|k| mix(&a.uv, &b.uv, k)) }
}

/// What of it is where `n . p <= d`.
fn clip(points: &[Vertex], n: Vec3, d: f32) -> Vec<Vertex> {
    let off = |v: &Vertex| n.dot(Vec3::from(v.pos)) - d;
    let mut out = Vec::with_capacity(points.len() + 1);
    for (k, a) in points.iter().enumerate() {
        let b = &points[(k + 1) % points.len()];
        let (p, q) = (off(a), off(b));
        if p <= 0.0 { out.push(*a); }
        if (p <= 0.0) != (q <= 0.0) { out.push(lerp(a, b, p / (p - q))); }
    }
    out
}

impl Solid {
    fn of(part: &Primitive, core: Option<u32>) -> Self {
        let at = |i: u32| part.vertices[i as usize];
        let closed = part.vertices.len() == 24 && part.indices.len() == 36;
        let polys = if closed {
            part.indices.chunks(6).map(|f| {
                let points = vec![at(f[0]), at(f[1]), at(f[2]), at(f[5])];
                let side = |a: usize, b: usize| Vec3::from(points[a].pos).distance(points[b].pos.into());
                let (narrow, long) = (side(0, 1).min(side(1, 2)), side(0, 1).max(side(1, 2)));
                Poly { material: part.material, points, far: narrow >= 0.3 || narrow >= 0.15 && long >= 6.0 }
            }).collect()
        } else {
            part.indices.chunks(3).map(|t| Poly { material: part.material, points: t.iter().map(|i| at(*i)).collect(), far: true }).collect()
        };
        let mut s = Self { polys, core: core.filter(|_| closed), low: Vec3::MAX, high: Vec3::MIN };
        for v in &part.vertices { s.low = s.low.min(v.pos.into()); s.high = s.high.max(v.pos.into()); }
        s
    }
    /// The part of it in `planes`, with its new sides closed.
    fn within(&self, planes: &[(Vec3, f32)]) -> Vec<Poly> {
        let mut polys = self.polys.clone();
        for &(n, d) in planes {
            if polys.iter().flat_map(|p| &p.points).all(|v| n.dot(v.pos.into()) <= d) { continue; }
            let mut rim: Vec<Vec3> = Vec::new();
            for p in &mut polys {
                p.points = clip(&p.points, n, d);
                for v in &p.points { let v = Vec3::from(v.pos); if (n.dot(v) - d).abs() < 1e-3 && !rim.iter().any(|r| r.distance_squared(v) < 1e-6) { rim.push(v); } }
            }
            polys.retain(|p| p.points.len() >= 3);
            if polys.is_empty() { return polys; }
            let Some(core) = self.core.filter(|_| rim.len() >= 3) else { continue };
            let middle = rim.iter().sum::<Vec3>() / rim.len() as f32;
            let a = (rim[0] - middle).normalize_or(n.any_orthonormal_vector());
            let b = n.cross(a);
            let turn = |v: Vec3| (v - middle).dot(b).atan2((v - middle).dot(a));
            rim.sort_by(|p, q| turn(*p).total_cmp(&turn(*q)));
            polys.push(Poly { material: core, far: false, points: rim.iter().map(|v| Vertex { pos: v.to_array(), normal: n.to_array(), uv: [v.dot(a) * 0.5, v.dot(b) * 0.5] }).collect() });
        }
        polys
    }
}

/// `core` is what walls are of inside; the rest are the looks of its rooms.
#[derive(Clone, Copy)]
pub struct Inside { pub core: u32, pub slab: u32, pub papers: [u32; 4] }

/// A block that is really a room's or a building's worth of air: its walls.
fn hollow(o: &mut Vec<Primitive>, material: u32, low: Vec3, high: Vec3) {
    let (c, s) = ((low + high) * 0.5, high - low);
    let mut wall = |at: Vec3, size: Vec3| o.push(village::block(material, Affine3A::from_translation(at), size));
    for k in [-1.0f32, 1.0] {
        wall(Vec3::new(c.x, c.y, c.z + k * (s.z - WALL) * 0.5), Vec3::new(s.x, s.y, WALL));
        wall(Vec3::new(c.x + k * (s.x - WALL) * 0.5, c.y, c.z), Vec3::new(WALL, s.y, s.z - WALL * 2.0));
    }
    wall(Vec3::new(c.x, high.y - WALL * 0.5, c.z), Vec3::new(s.x - WALL * 2.0, WALL, s.z - WALL * 2.0));
}

/// Floors and the walls between rooms.
fn rooms(kind: HouseKind, m: &Inside) -> Vec<Primitive> {
    let (half, eaves, _) = kind.size();
    let mut o = Vec::new();
    let (floors, top): (Vec<f32>, f32) = match kind {
        _ if kind.tall() => ((0..kind.storeys()).map(|f| GROUND_FLOOR + STOREY * f as f32).collect(), eaves - PARAPET),
        HouseKind::Ministry => (vec![6.4, 11.8], 15.0),
        HouseKind::Chalet | HouseKind::Stone => (vec![2.75, eaves], eaves),
        _ => return o,
    };
    let inset = match kind { HouseKind::Hotel | HouseKind::Flats | HouseKind::Tower => Vec2::new(0.7, 1.45 + WALL + 0.02), HouseKind::Ministry => Vec2::new(0.8, 3.9), _ => Vec2::splat(0.55) };
    let h = half - inset;
    let middle = if kind == HouseKind::Ministry { 1.7 } else { 0.0 };
    let mut put = |material: u32, at: Vec3, size: Vec3| o.push(village::block(material, Affine3A::from_translation(at + Vec3::Z * middle), size));
    let h = if kind == HouseKind::Ministry { Vec2::new(h.x, half.y - 1.7 - 0.8) } else { h };
    for &y in &floors { put(m.slab, Vec3::new(0.0, y - 0.13, 0.0), Vec3::new(h.x * 2.0, 0.24, h.y * 2.0)); }
    for (f, &low) in std::iter::once(&0.4).chain(&floors).enumerate() {
        let high = floors.get(f).copied().unwrap_or(top) - 0.26;
        if high - low < 1.5 { continue; }
        let dice = |n: u32| hash(f as u32 * 101 + n + kind as u32 * 13);
        let (y, tall) = ((low + high) * 0.5, high - low);
        // A corridor along the middle, rooms on both sides of it.
        let long = m.papers[f % 4];
        for s in [-1.0f32, 1.0] { if h.y > 4.0 { put(long, Vec3::new(0.0, y, s * 0.9), Vec3::new(h.x * 2.0, tall, 0.12)); } }
        let count = (h.x * 2.0 / 4.6).round().max(1.0) as u32;
        for s in [-1.0f32, 1.0] { for k in 1..count {
            let x = (k as f32 / count as f32 * 2.0 - 1.0) * h.x + (dice(k * 2 + (s > 0.0) as u32) - 0.5) * 1.6;
            let (a, b) = (if h.y > 4.0 { 0.96 } else { 0.0 }, h.y);
            put(m.papers[(f + k as usize) % 4], Vec3::new(x, y, s * (a + b) * 0.5), Vec3::new(0.12, tall, b - a));
            // Somebody's cupboard or bed.
            let (wide, up) = if dice(k + 40) < 0.5 { (0.6, 1.9) } else { (1.7, 0.55) };
            put(m.papers[(f + k as usize + 2) % 4], Vec3::new(x + 0.1 + wide * 0.5, low + up * 0.5, s * (a + 0.4 + (b - a - 1.6) * dice(k + 50))), Vec3::new(wide, up, 1.1));
        } }
    }
    o
}

/// The pieces of a kind of building, and what stays when all of them are gone.
pub fn pieces(kind: HouseKind, m: &Look, inside: &Inside) -> (Vec<ClusterMesh>, Vec<Primitive>) {
    let mut parts = Vec::new();
    let mut base = Vec::new();
    for part in village::shape(kind, m) {
        let (low, high) = part.vertices.iter().fold((Vec3::MAX, Vec3::MIN), |(l, h), v| (l.min(v.pos.into()), h.max(v.pos.into())));
        if high.y < 1.35 && low.y < 0.0 { base.push(part); continue; }
        let closed = part.vertices.len() == 24 && part.indices.len() == 36;
        if closed && (high - low).min_element() > 2.6 { hollow(&mut parts, part.material, low, high); } else { parts.push(part); }
    }
    parts.extend(rooms(kind, inside));
    let heavy = [m.plaster, m.stone, m.timber, m.roof];
    let solids: Vec<Solid> = parts.iter().map(|p| Solid::of(p, Some(if heavy.contains(&p.material) { inside.core } else { p.material }))).collect();
    let g = grid(kind);
    let n = g.n.map(|v| v as i32);
    let made = (0..g.seeds.len()).map(|c| {
        let me = g.seeds[c];
        let [x, y, z] = g.place(c).map(|v| v as i32);
        let mut planes = Vec::with_capacity(26);
        for (i, j, k) in (-1..=1).flat_map(|i| (-1..=1).flat_map(move |j| (-1..=1).map(move |k| (i, j, k)))) {
            let q = [x + i, y + j, z + k];
            if (i, j, k) == (0, 0, 0) || (0..3).any(|a| q[a] < 0 || q[a] >= n[a]) { continue; }
            let other = g.seeds[g.number(q.map(|v| v as usize))];
            let way = (other - me).normalize();
            planes.push((way, way.dot((me + other) * 0.5)));
        }
        let (low, high) = bounds(g, c);
        let polys: Vec<Poly> = solids.iter().filter(|s| s.low.cmple(high).all() && s.high.cmpge(low).all()).flat_map(|s| s.within(&planes)).collect();
        let join = |far: bool| {
            let mut out: Vec<Primitive> = Vec::new();
            for p in polys.iter().filter(|p| !far || p.far) {
                let k = out.iter().position(|o| o.material == p.material).unwrap_or_else(|| { out.push(Primitive { material: p.material, ..Default::default() }); out.len() - 1 });
                let first = out[k].vertices.len() as u32;
                out[k].vertices.extend_from_slice(&p.points);
                out[k].indices.extend((1..p.points.len() as u32 - 1).flat_map(|i| [first, first + i, first + i + 1]));
            }
            out
        };
        let (mut near, mut far) = (join(false), join(true));
        // Something, so that every piece has a mesh.
        if near.is_empty() { near.push(village::flat(inside.core, &[me, me + Vec3::X * 0.02, me + Vec3::Z * 0.02])); }
        if far.is_empty() { far = near.clone(); }
        let (near, far): (Vec<_>, Vec<_>) = (near.iter().map(Primitive::part).collect(), far.iter().map(Primitive::part).collect());
        ClusterMesh::build_near_and_far(&near, &far, village::PLAIN)
    }).collect();
    (made, base)
}

/// Nothing of piece `c` is outside these, but for what sticks out at the edge
/// of the building.
fn bounds(g: &Grid, c: usize) -> (Vec3, Vec3) {
    let (low, high) = g.cell(c);
    let spare = (high - low) * 0.62;
    let p = g.place(c);
    let past = |a: usize| [p[a] == 0, p[a] + 1 == g.n[a]].map(|e| if e { 40.0 } else { 0.0 });
    let [x, y, z] = [past(0), past(1), past(2)];
    (low - spare - Vec3::new(x[0], y[0], z[0]), high + spare + Vec3::new(x[1], y[1], z[1]))
}

#[derive(Clone, Copy)]
struct Chunk { from: Vec3, pos: Vec3, prev: Vec3, vel: Vec3, rot: Quat, prev_rot: Quat, spin: Vec3, waits: f32, lies: bool }

/// The pieces that are loose: in the air or on the ground. Those that are not
/// in here and don't stand went up in dust.
#[derive(Clone, Default)]
pub struct Falling { all: BTreeMap<(u32, u16), Chunk> }

/// Where a piece landed, how big a noise it makes, 0 to 1.
pub struct Thud { pub at: Vec3, pub fall: f32 }

pub fn stands(h: &House) -> Affine3A { Affine3A::from_rotation_translation(Quat::from_rotation_y(-h.heading), h.at) }

impl Falling {
    /// Pieces came loose; `from` is where it was hit.
    pub fn loosen(&mut self, houses: &[House], loose: &[Loose], from: Vec3) {
        // What came to lie on the storeys that go now goes along.
        for l in loose.iter().filter(|l| !l.blown) {
            let foot = houses[l.house as usize].at.y + 5.0;
            for (_, c) in self.all.range_mut((l.house, 0)..=(l.house, u16::MAX)).filter(|(_, c)| c.lies && c.pos.y > foot) { (c.lies, c.vel, c.waits) = (false, Vec3::ZERO, l.after); }
        }
        for l in loose {
            let h = &houses[l.house as usize];
            let seed = grid(h.kind).seeds[l.piece as usize];
            let at = stands(h).transform_point3(seed);
            let dice = |n: u32| hash(l.house * 517 + l.piece as u32 * 31 + n) - 0.5;
            // What is hit mostly goes to bits.
            if l.blown && dice(0) > -0.15 { continue; }
            // Thrown back out of the hole; the rest just lets go.
            let way = ((from - Vec3::new(h.at.x, from.y, h.at.z)) * Vec3::new(1.0, 0.0, 1.0)).normalize_or(Vec3::X);
            let vel = if l.blown { way * (4.0 + 5.0 * (dice(1) + 0.5)) + Vec3::Y * (1.0 + 3.0 * (dice(2) + 0.5)) } else { (at - h.at).with_y(0.0).normalize_or(Vec3::X) * (0.5 + dice(3)) };
            let spin = Vec3::new(dice(4), dice(5) * 0.6, dice(6)) * if l.blown { 5.0 } else { 1.5 };
            self.all.insert((l.house, l.piece), Chunk { from: seed, pos: at, prev: at, vel, rot: Quat::IDENTITY, prev_rot: Quat::IDENTITY, spin, waits: l.after, lies: false });
        }
    }
    /// One tick on; `floor` is how high what is under a point lies.
    pub fn tick(&mut self, dt: f32, floor: impl Fn(Vec3) -> f32) -> Vec<Thud> {
        let mut out = Vec::new();
        let going: Vec<(u32, u16)> = self.all.iter().filter(|(_, c)| !c.lies || c.prev != c.pos).map(|(k, _)| *k).collect();
        for k in going {
            // It comes to lie on those before it.
            let c = self.all[&k];
            let under = if c.lies || c.waits > 0.0 { 0.0 } else { self.all.range((k.0, 0)..=(k.0, u16::MAX)).filter(|(_, o)| o.lies && Vec2::new(o.pos.x - c.pos.x, o.pos.z - c.pos.z).length_squared() < 9.0).count() as f32 };
            let c = self.all.get_mut(&k).unwrap();
            (c.prev, c.prev_rot) = (c.pos, c.rot);
            if c.lies { continue; }
            if c.waits > 0.0 { c.waits -= dt; continue; }
            c.vel.y -= 9.8 * dt;
            c.pos += c.vel * dt;
            c.rot = (Quat::from_scaled_axis(c.spin * dt) * c.rot).normalize();
            let rests = floor(c.pos) + 0.5 + (under * 0.30).min(3.2);
            if c.pos.y > rests { continue; }
            out.push(Thud { at: c.pos.with_y(rests), fall: (-c.vel.y / 20.0).clamp(0.0, 1.0) });
            c.pos.y = rests;
            c.lies = true;
        }
        out
    }
    /// Where piece `piece` of `house`, which no longer stands, is drawn, if it is.
    pub fn place(&self, number: u32, house: &House, piece: usize, alpha: f32) -> Option<Affine3A> {
        let c = self.all.get(&(number, piece as u16))?;
        Some(Affine3A::from_rotation_translation(c.prev_rot.slerp(c.rot, alpha) * Quat::from_rotation_y(-house.heading), c.prev.lerp(c.pos, alpha)) * Affine3A::from_translation(-c.from))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOK: Look = Look { plaster: 0, stone: 1, timber: 2, roof: 3, glass: 4, frame: 5, shutter: 6, flowers: 7, metal: 8 };
    const ROOMS: Inside = Inside { core: 9, slab: 10, papers: [11, 12, 13, 14] };

    #[test]
    fn the_pieces_together_are_the_building() {
        for kind in [HouseKind::Chalet, HouseKind::Terrace, HouseKind::Tower] {
            let (pieces, base) = pieces(kind, &LOOK, &ROOMS);
            assert!(pieces.len() == grid(kind).seeds.len() && !base.is_empty());
            // A closed wall cut up is as large as it was: the outside of the
            // block, of which nothing is lost or there twice.
            let area = |p: &[Vertex], i: &[u32]| i.chunks(3).map(|t| { let q = |k: usize| Vec3::from(p[t[k] as usize].pos); (q(1) - q(0)).cross(q(2) - q(0)).length() * 0.5 }).sum::<f32>();
            let whole: f32 = village::shape(kind, &LOOK).iter().filter(|p| p.material == 4).map(|p| area(&p.vertices, &p.indices)).sum();
            let solids: Vec<Solid> = village::shape(kind, &LOOK).iter().filter(|p| p.material == 4).map(|p| Solid::of(p, None)).collect();
            let g = grid(kind);
            let mut cut = 0.0;
            for c in 0..g.seeds.len() {
                let me = g.seeds[c];
                let planes: Vec<_> = (0..g.seeds.len()).filter(|o| *o != c && g.seeds[*o].distance(me) < 9.0).map(|o| { let w = (g.seeds[o] - me).normalize(); (w, w.dot((me + g.seeds[o]) * 0.5)) }).collect();
                cut += solids.iter().flat_map(|s| s.within(&planes)).map(|p| (1..p.points.len() - 1).map(|i| { let q = |k: usize| Vec3::from(p.points[k].pos); (q(i) - q(0)).cross(q(i + 1) - q(0)).length() * 0.5 }).sum::<f32>()).sum::<f32>();
            }
            assert!((cut / whole - 1.0).abs() < 0.01, "{kind:?}: {cut} of {whole}");
        }
    }

    #[test]
    fn what_falls_comes_to_lie_in_a_heap() {
        let house = House { kind: HouseKind::Tower, at: Vec3::new(10.0, 3.0, 0.0), heading: 0.7, paint: 0 };
        let mut f = Falling::default();
        let loose: Vec<Loose> = (100..180).map(|p| Loose { house: 0, piece: p, blown: false, after: p as f32 * 0.004 }).collect();
        f.loosen(&[house], &loose, Vec3::ZERO);
        // At first each is where it stood.
        let at = f.place(0, &house, 120, 1.0).unwrap();
        assert!(at.abs_diff_eq(stands(&house), 1e-3));
        let mut thuds = 0;
        for _ in 0..900 { thuds += f.tick(1.0 / 60.0, |_| 3.0).len(); }
        assert_eq!(thuds, 80);
        let highest = f.all.values().map(|c| c.pos.y).fold(0.0, f32::max);
        assert!((4.5..7.5).contains(&highest), "{highest}");
    }
}
