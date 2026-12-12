//! The ending's room (Joep, 11 Dec): the wizards who crushed the demon
//! rebellion behind the desk of a simplified, recognisable Oval Office,
//! signing papers. An oval room in cream with tall windows and gold
//! curtains behind a heavy desk, two flags, a navy rug with a gold seal (a
//! made-up one), two sofas and a low table. Built once with the last
//! level's scene, far past its end (spellstorm::run::office_at); the near
//! half of the wall is low so the camera sees in.
use crate::kits::Light;
use crate::view::{omni, Lamp};
use glam::{Affine3A, Quat, Vec2, Vec3};
use render::cluster::{ClusterMesh, Part, Vertex};
use render::scene::{Material, EMISSIVE};
use render::Scene;
use spellstorm::run::{desk_seat, DESK_AT, DESK_HALF, OFFICE_DEMONS, OFFICE_R};
use std::f32::consts::{PI, TAU};

pub(crate) fn plain(scene: &mut Scene, c: [f32; 3], rough: f32) -> u32 {
    scene.add_material(Material { tint: c, layer: -1, roughness: rough, flags: 0, scale: 1.0, metal: 0.0 }) as u32
}

fn glow(scene: &mut Scene, c: [f32; 3], k: f32) -> u32 {
    scene.add_material(Material { tint: c, layer: -1, roughness: 1.0, flags: EMISSIVE, scale: k, metal: 0.0 }) as u32
}

fn pcube(scene: &mut Scene, c: [f32; 3], rough: f32) -> usize {
    let m = plain(scene, c, rough);
    cube(scene, m)
}

fn poval(scene: &mut Scene, c: [f32; 3], rough: f32, r: Vec2, inner: f32) -> usize {
    let m = plain(scene, c, rough);
    oval(scene, m, r, inner)
}

/// A unit cube (-0.5..0.5) in `mat`.
pub(crate) fn cube(scene: &mut Scene, mat: u32) -> usize {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    let faces = [
        (Vec3::X, Vec3::Y, Vec3::Z),
        (Vec3::NEG_X, Vec3::Y, Vec3::NEG_Z),
        (Vec3::Y, Vec3::Z, Vec3::X),
        (Vec3::NEG_Y, Vec3::NEG_Z, Vec3::X),
        (Vec3::Z, Vec3::Y, Vec3::NEG_X),
        (Vec3::NEG_Z, Vec3::Y, Vec3::X),
    ];
    for (n, u, w) in faces {
        let b = v.len() as u32;
        for (a, c) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = n * 0.5 + w * (0.5 * a) + u * (0.5 * c);
            v.push(Vertex { pos: p.to_array(), normal: n.to_array(), uv: [0.0, 0.0] });
        }
        // Wound so the face looks out along n.
        let (p0, p1, p2) = (Vec3::from(v[b as usize].pos), Vec3::from(v[b as usize + 1].pos), Vec3::from(v[b as usize + 2].pos));
        if (p1 - p0).cross(p2 - p0).dot(n) > 0.0 {
            idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
        } else {
            idx.extend([b, b + 2, b + 1, b, b + 3, b + 2]);
        }
    }
    scene.add_mesh(&ClusterMesh::build(&[Part { vertices: &v, indices: &idx, material: mat }]))
}

/// A flat oval (rx, rz) facing up, or a ring of it from `inner` (0..1).
fn oval(scene: &mut Scene, mat: u32, r: Vec2, inner: f32) -> usize {
    let n = 64;
    let mut v = Vec::new();
    let mut idx = Vec::new();
    let up = [0.0, 1.0, 0.0];
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU;
        let (s, c) = a.sin_cos();
        v.push(Vertex { pos: [c * r.x, 0.0, s * r.y], normal: up, uv: [0.0, 0.0] });
        v.push(Vertex { pos: [c * r.x * inner, 0.0, s * r.y * inner], normal: up, uv: [0.0, 0.0] });
    }
    for i in 0..n as u32 {
        let j = (i + 1) % n as u32;
        let (o0, i0, o1, i1) = (i * 2, i * 2 + 1, j * 2, j * 2 + 1);
        // Up-facing with +z down the screen: counter-clockwise from above.
        idx.extend([o0, i0, o1, o1, i0, i1]);
    }
    // Which way the first triangle faces: flip all if it looks down.
    let (p0, p1, p2) = (Vec3::from(v[0].pos), Vec3::from(v[1].pos), Vec3::from(v[2].pos));
    if (p1 - p0).cross(p2 - p0).y < 0.0 {
        for t in idx.chunks_mut(3) {
            t.swap(1, 2);
        }
    }
    scene.add_mesh(&ClusterMesh::build(&[Part { vertices: &v, indices: &idx, material: mat }]))
}

struct Kit {
    cream: usize,
    trim: usize,
    wood: usize,
    dark_wood: usize,
    gold: usize,
    window: usize,
    red: usize,
    white: usize,
    navy: usize,
    leather: usize,
    sofa: usize,
    paper: usize,
}

/// One box: `mesh` centred at `c` (from the office's floor middle), half
/// sizes `h`, turned `yaw` about the vertical.
fn put(scene: &mut Scene, at: Vec3, mesh: usize, c: Vec3, h: Vec3, yaw: f32) {
    let xf = Affine3A::from_scale_rotation_translation(h * 2.0, Quat::from_rotation_y(yaw), at + c);
    scene.add_instance(mesh, xf);
}

/// The office at `o` (xz): its instances into `scene`, its lights out.
pub fn build(scene: &mut Scene, o: Vec2) -> Vec<Lamp> {
    let at = Vec3::new(o.x, 0.0, o.y);
    let k = Kit {
        cream: pcube(scene, [0.78, 0.72, 0.58], 0.9),
        trim: pcube(scene, [0.92, 0.9, 0.84], 0.7),
        wood: pcube(scene, [0.32, 0.19, 0.09], 0.6),
        dark_wood: pcube(scene, [0.14, 0.07, 0.03], 0.5),
        gold: pcube(scene, [0.72, 0.52, 0.16], 0.45),
        window: { let m = glow(scene, [0.75, 0.88, 1.0], 2.2); cube(scene, m) },
        red: pcube(scene, [0.55, 0.04, 0.05], 0.85),
        white: pcube(scene, [0.9, 0.9, 0.86], 0.85),
        navy: pcube(scene, [0.04, 0.07, 0.24], 0.85),
        leather: pcube(scene, [0.04, 0.03, 0.03], 0.55),
        sofa: pcube(scene, [0.82, 0.74, 0.52], 0.95),
        paper: pcube(scene, [0.95, 0.94, 0.9], 0.9),
    };
    let r = OFFICE_R;
    // Round the room a dim hall floor, so no black void shows in the
    // picture's corners past the oval.
    let hall = pcube(scene, [0.2, 0.15, 0.11], 0.9);
    put(scene, at, hall, Vec3::new(0.0, -0.02, 0.0), Vec3::new(45.0, 0.01, 40.0), 0.0);

    // The floor: dark parquet, the oval rug in navy, its gold seal.
    let floor = poval(scene, [0.3, 0.18, 0.09], 0.6, r + Vec2::splat(0.4), 0.0);
    scene.add_instance(floor, Affine3A::from_translation(at + Vec3::Y * 0.005));
    let rug = poval(scene, [0.02, 0.05, 0.3], 0.95, r * 0.78, 0.0);
    scene.add_instance(rug, Affine3A::from_translation(at + Vec3::Y * 0.015));
    let border = poval(scene, [0.7, 0.55, 0.22], 0.8, r * 0.78, 0.95);
    scene.add_instance(border, Affine3A::from_translation(at + Vec3::Y * 0.02));
    let seal = poval(scene, [0.72, 0.56, 0.2], 0.6, Vec2::splat(1.9), 0.86);
    scene.add_instance(seal, Affine3A::from_translation(at + Vec3::new(0.0, 0.025, 1.0)));
    let inner = poval(scene, [0.68, 0.6, 0.42], 0.8, Vec2::splat(1.55), 0.0);
    scene.add_instance(inner, Affine3A::from_translation(at + Vec3::new(0.0, 0.022, 1.0)));
    let star = poval(scene, [0.75, 0.58, 0.18], 0.5, Vec2::new(0.9, 0.55), 0.0);
    scene.add_instance(star, Affine3A::from_translation(at + Vec3::new(0.0, 0.03, 1.0)));
    for i in 0..13 {
        // A ring of stars round the seal.
        let a = i as f32 / 13.0 * TAU;
        put(scene, at, k.white, Vec3::new(a.cos() * 1.25, 0.03, 1.0 + a.sin() * 1.25), Vec3::new(0.06, 0.01, 0.06), a);
    }

    // The oval wall: tall where you look in to the desk, low on the near
    // side; white trim along its top and foot.
    let n = 56;
    for i in 0..n {
        let a0 = i as f32 / n as f32 * TAU;
        let a1 = (i + 1) as f32 / n as f32 * TAU;
        let p0 = Vec2::new(a0.cos() * (r.x + 0.45), a0.sin() * (r.y + 0.45));
        let p1 = Vec2::new(a1.cos() * (r.x + 0.45), a1.sin() * (r.y + 0.45));
        let mid = (p0 + p1) * 0.5;
        let along = p1 - p0;
        let yaw = -along.y.atan2(along.x);
        let far = mid.y < -r.y * 0.3;
        let h = if far { 4.6 } else { 0.7 };
        put(scene, at, k.cream, Vec3::new(mid.x, h * 0.5, mid.y), Vec3::new(along.length() * 0.5 + 0.04, h * 0.5, 0.22), yaw);
        put(scene, at, k.trim, Vec3::new(mid.x, h + 0.06, mid.y), Vec3::new(along.length() * 0.5 + 0.05, 0.08, 0.27), yaw);
        put(scene, at, k.trim, Vec3::new(mid.x, 0.12, mid.y), Vec3::new(along.length() * 0.5 + 0.05, 0.12, 0.25), yaw);
    }
    // A point on the far wall's inner face at `x`, and the wall's turn there.
    let on_wall = |x: f32| -> (Vec2, f32) {
        let a = (x / r.x).clamp(-1.0, 1.0).acos();
        let p = Vec2::new(r.x * a.cos(), -r.y * a.sin());
        let along = Vec2::new(-r.x * a.sin(), -r.y * a.cos());
        let inward = Vec2::new(-along.y, along.x).normalize() * if Vec2::new(-along.y, along.x).dot(-p) > 0.0 { 1.0 } else { -1.0 };
        (p + inward * 0.25, -along.y.atan2(along.x))
    };

    // Three tall windows behind the desk, gold curtains either side.
    for x in [-1.75f32, 0.0, 1.75] {
        let (p, yaw) = on_wall(x);
        put(scene, at, k.trim, Vec3::new(p.x, 2.4, p.y), Vec3::new(0.6, 1.62, 0.05), yaw);
        put(scene, at, k.window, Vec3::new(p.x, 2.4, p.y + 0.04), Vec3::new(0.5, 1.5, 0.03), yaw);
        for side in [-1.0f32, 1.0] {
            let (q, yaw) = on_wall(x + side * 0.72);
            put(scene, at, k.gold, Vec3::new(q.x, 2.35, q.y + 0.1), Vec3::new(0.15, 1.95, 0.08), yaw);
        }
    }
    // Two flags on gold poles. The wizards' own (Joep): deep purple, a gold
    // pointed hat with a bent tip under white stars, a gold fringe; and a
    // black one to match.
    let purple = pcube(scene, [0.2, 0.04, 0.3], 0.85);
    for (x, wizard) in [(-2.9f32, true), (2.9, false)] {
        let z = DESK_AT.y - 0.4;
        put(scene, at, k.gold, Vec3::new(x, 1.6, z), Vec3::new(0.04, 1.6, 0.04), 0.0);
        put(scene, at, k.gold, Vec3::new(x, 3.25, z), Vec3::new(0.08, 0.08, 0.08), 0.0);
        let (w, h) = (0.42, 0.75);
        let cx = x + if x < 0.0 { -0.46 } else { 0.46 };
        let cy = 3.05 - h;
        if wizard {
            put(scene, at, purple, Vec3::new(cx, cy, z), Vec3::new(w, h, 0.02), 0.0);
            put(scene, at, k.gold, Vec3::new(cx, cy - h + 0.03, z + 0.01), Vec3::new(w, 0.035, 0.025), 0.0);
            let f = z + 0.03;
            // The brim, then the cone in steps, leaning over at the tip.
            put(scene, at, k.gold, Vec3::new(cx, cy - 0.32, f), Vec3::new(0.3, 0.035, 0.01), 0.0);
            for i in 0..7 {
                let t = i as f32 / 6.0;
                let lean = t * t * 0.14;
                put(scene, at, k.gold, Vec3::new(cx - 0.02 + lean, cy - 0.25 + t * 0.62, f), Vec3::new(0.19 * (1.0 - t) + 0.025, 0.05, 0.01), 0.0);
            }
            for (sx, sy, r) in [(-0.25f32, 0.45f32, 0.06f32), (0.27, 0.12, 0.045), (-0.22, -0.05, 0.035), (0.2, 0.55, 0.035)] {
                put(scene, at, k.white, Vec3::new(cx + sx, cy + sy, f), Vec3::new(r, r, 0.01), PI * 0.25);
            }
        } else {
            // Its match: black, a gold staff under a crescent moon.
            put(scene, at, k.leather, Vec3::new(cx, cy, z), Vec3::new(w, h, 0.02), 0.0);
            put(scene, at, k.gold, Vec3::new(cx, cy - h + 0.03, z + 0.01), Vec3::new(w, 0.035, 0.025), 0.0);
            let f = z + 0.03;
            put(scene, at, k.gold, Vec3::new(cx, cy - 0.2, f), Vec3::new(0.025, 0.36, 0.01), 0.0);
            put(scene, at, k.white, Vec3::new(cx, cy + 0.2, f), Vec3::new(0.06, 0.06, 0.01), PI * 0.25);
            for i in 0..9 {
                let a = (40.0 + i as f32 * 35.0).to_radians();
                put(scene, at, k.gold, Vec3::new(cx + a.cos() * 0.2, cy + 0.38 + a.sin() * 0.2, f), Vec3::new(0.035, 0.035, 0.01), a);
            }
            for (sx, sy) in [(0.25f32, 0.6f32), (-0.27, 0.05), (0.24, -0.3)] {
                put(scene, at, k.white, Vec3::new(cx + sx, cy + sy, f), Vec3::new(0.035, 0.035, 0.01), PI * 0.25);
            }
        }
    }

    // The desk: heavy dark wood, a carved front panel with a gold seal.
    let d = Vec3::new(DESK_AT.x, 0.0, DESK_AT.y);
    let hd = DESK_HALF;
    put(scene, at, k.dark_wood, d + Vec3::new(0.0, 0.42, 0.0), Vec3::new(hd.x, 0.42, hd.y), 0.0);
    put(scene, at, k.dark_wood, d + Vec3::new(0.0, 0.88, 0.0), Vec3::new(hd.x + 0.08, 0.05, hd.y + 0.08), 0.0);
    put(scene, at, k.wood, d + Vec3::new(0.0, 0.42, hd.y + 0.01), Vec3::new(hd.x * 0.42, 0.3, 0.02), 0.0);
    put(scene, at, k.gold, d + Vec3::new(0.0, 0.45, hd.y + 0.035), Vec3::new(0.16, 0.16, 0.01), PI * 0.25);
    for side in [-1.0f32, 1.0] {
        put(scene, at, k.wood, d + Vec3::new(side * (hd.x - 0.45), 0.42, hd.y + 0.01), Vec3::new(0.3, 0.3, 0.02), 0.0);
    }
    // A chair and a stack of papers for every seat a wizard may take.
    for i in 0..4 {
        let s = desk_seat(i, 4);
        put(scene, at, k.paper, Vec3::new(s.x, 0.95, DESK_AT.y - 0.1), Vec3::new(0.2, 0.012 + 0.01 * (i % 2) as f32, 0.27), 0.12 * (i as f32 - 1.5));
        put(scene, at, k.gold, Vec3::new(s.x + 0.28, 0.96, DESK_AT.y - 0.15), Vec3::new(0.012, 0.012, 0.14), 0.4);
    }
    for i in 0..4 {
        let s = desk_seat(i, 4);
        put(scene, at, k.leather, Vec3::new(s.x, 0.95, s.y - 0.55), Vec3::new(0.38, 0.95, 0.1), 0.0);
        put(scene, at, k.leather, Vec3::new(s.x, 0.25, s.y - 0.4), Vec3::new(0.34, 0.25, 0.3), 0.0);
    }
    // Two sofas face each other over a low table, a lamp table by each.
    for side in [-1.0f32, 1.0] {
        let x = side * 2.3;
        put(scene, at, k.sofa, Vec3::new(x, 0.25, 2.0), Vec3::new(0.48, 0.25, 1.35), 0.0);
        put(scene, at, k.sofa, Vec3::new(x + side * 0.4, 0.6, 2.0), Vec3::new(0.12, 0.45, 1.35), 0.0);
        for end in [-1.0f32, 1.0] {
            put(scene, at, k.sofa, Vec3::new(x, 0.42, 2.0 + end * 1.3), Vec3::new(0.48, 0.18, 0.1), 0.0);
        }
    }
    put(scene, at, k.wood, Vec3::new(0.0, 0.22, 2.0), Vec3::new(0.55, 0.22, 1.0), 0.0);
    put(scene, at, k.paper, Vec3::new(0.15, 0.45, 1.7), Vec3::new(0.15, 0.01, 0.2), 0.3);
    // Portraits on the side walls where they stand tall, in gold frames.
    for side in [-1.0f32, 1.0] {
        let z = -3.4;
        let x = side * ((r.x + 0.2) * (1.0 - (z / (r.y + 0.2)).powi(2)).sqrt());
        let yaw = side * 0.35;
        put(scene, at, k.gold, Vec3::new(x, 2.4, z), Vec3::new(0.05, 0.6, 0.45), yaw);
        put(scene, at, k.dark_wood, Vec3::new(x - side * 0.04, 2.4, z), Vec3::new(0.03, 0.5, 0.36), yaw);
    }
    // Chains from rings in the wall to each demon's neck, sagging.
    let iron = pcube(scene, [0.06, 0.06, 0.065], 0.35);
    for (spot, kind) in OFFICE_DEMONS {
        let side = spot.x.signum();
        let z = spot.y;
        let wx = side * ((r.x + 0.2) * (1.0 - (z / (r.y + 0.2)).powi(2)).sqrt());
        let anchor = Vec3::new(wx, 0.55, z);
        let neck = Vec3::new(spot.x, if kind == "imp" { 0.75 } else { 1.15 }, z);
        put(scene, at, iron, anchor, Vec3::new(0.08, 0.12, 0.12), 0.0);
        // One heavy chain, sagging, its links turned in turn.
        let b = neck;
        let a = anchor;
        let n = 11;
        let mut prev = a;
        for l in 1..=n {
            let t = l as f32 / n as f32;
            let p = a.lerp(b, t) - Vec3::Y * (t * (1.0 - t)) * 0.6;
            let dir = (p - prev).normalize_or(Vec3::X);
            let mid = (p + prev) * 0.5;
            let roll = if l % 2 == 0 { 0.0 } else { PI * 0.5 };
            let rot = Quat::from_rotation_arc(Vec3::X, dir) * Quat::from_rotation_x(roll);
            let len = (p - prev).length();
            let xf = Affine3A::from_scale_rotation_translation(Vec3::new(len * 1.05, 0.09, 0.035), rot, at + mid);
            scene.add_instance(iron, xf);
            prev = p;
        }
    }

    // Warm light from above the desk and the room, cool from the windows.
    let warm = Light { color: [1.0, 0.9, 0.75], energy: 3.2, range: 16.0, attenuation: 0.9 };
    let cool = Light { color: [0.75, 0.85, 1.0], energy: 2.0, range: 9.0, attenuation: 1.0 };
    let mut lamps = Vec::new();
    for p in [Vec3::new(0.0, 4.5, -3.0), Vec3::new(-3.2, 4.0, 0.0), Vec3::new(3.2, 4.0, 0.0), Vec3::new(0.0, 4.0, 3.5)] {
        lamps.push(Lamp { pos: at + p, light: omni(at + p, warm), owner: (0, 0) });
    }
    for x in [-1.75f32, 1.75] {
        let p = at + Vec3::new(x, 2.6, -r.y + 1.6);
        lamps.push(Lamp { pos: p, light: omni(p, cool), owner: (0, 0) });
    }
    lamps
}
