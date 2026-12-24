//! The cockpits' moulded parts, after photographs of a tandem attack
//! helicopter: matt dark-grey tubs with bevelled panels, display bezels
//! ringed with keys, consoles with inset switch plates, an armoured seat,
//! heavy canopy framing, and in the front seat the sight unit (ORT) with
//! its handgrips. Everything here is static in the body frame and merged
//! into one mesh; the backlit legends are a second mesh lit with the DC bus.
use glam::{Affine3A, Quat, Vec3};
use render::cluster::Vertex;
use render::primitives::{self, Primitive};
use rotorwash::cockpit::{Cockpit, Kind, Seat};

/// The cockpit's materials.
pub struct Paints {
    /// Tub walls and floor.
    pub interior: u32,
    /// Panel faces, bezels.
    pub panel: u32,
    /// Raised trim, frames inside the canopy.
    pub trim: u32,
    /// Seat shell and cushions.
    pub seat: u32,
    pub cushion: u32,
    /// Outside paint on the canopy frame and sills.
    pub paint: u32,
    pub black: u32,
    pub metal: u32,
    /// Backlit legends (emissive).
    pub legend: u32,
    pub glass: u32,
}

pub struct Art {
    pub tub: Vec<Primitive>,
    pub legends: Vec<Primitive>,
}

fn push_quad(p: &mut Primitive, q: [Vec3; 4], n: Vec3) {
    let base = p.vertices.len() as u32;
    for (k, v) in q.iter().enumerate() {
        p.vertices.push(Vertex { pos: v.to_array(), normal: n.to_array(), uv: [(k & 1) as f32, (k >> 1) as f32] });
    }
    p.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
}

fn push_tri(p: &mut Primitive, t: [Vec3; 3], n: Vec3) {
    let base = p.vertices.len() as u32;
    for v in t { p.vertices.push(Vertex { pos: v.to_array(), normal: n.to_array(), uv: [0.0, 0.0] }); }
    p.indices.extend([base, base + 1, base + 2]);
}

/// A box with its edges and corners chamfered by `bevel`: flat faces, edge
/// strips and corner triangles, so the light picks out every edge.
pub fn bevel_box(material: u32, xf: Affine3A, size: Vec3, bevel: f32) -> Primitive {
    let h = size * 0.5;
    let b = bevel.min(h.min_element() * 0.9);
    let mut p = Primitive { material, ..Default::default() };
    let axes = [Vec3::X, Vec3::Y, Vec3::Z];
    let comp = |v: Vec3, i: usize| v[i];
    // Faces.
    for i in 0..3 {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        for s in [-1.0f32, 1.0] {
            let n = axes[i] * s;
            let c = |a: f32, bb: f32| axes[i] * comp(h, i) * s + axes[j] * (comp(h, j) - b) * a + axes[k] * (comp(h, k) - b) * bb;
            push_quad(&mut p, [c(-1.0, -1.0), c(1.0, -1.0), c(1.0, 1.0), c(-1.0, 1.0)], n);
        }
    }
    // Edges between faces i and j.
    for i in 0..3 {
        for j in (i + 1)..3 {
            let k = 3 - i - j;
            for si in [-1.0f32, 1.0] {
                for sj in [-1.0f32, 1.0] {
                    let n = (axes[i] * si + axes[j] * sj).normalize();
                    let on_i = |t: f32| axes[i] * comp(h, i) * si + axes[j] * (comp(h, j) - b) * sj + axes[k] * (comp(h, k) - b) * t;
                    let on_j = |t: f32| axes[i] * (comp(h, i) - b) * si + axes[j] * comp(h, j) * sj + axes[k] * (comp(h, k) - b) * t;
                    push_quad(&mut p, [on_i(-1.0), on_i(1.0), on_j(1.0), on_j(-1.0)], n);
                }
            }
        }
    }
    // Corners.
    for sx in [-1.0f32, 1.0] {
        for sy in [-1.0f32, 1.0] {
            for sz in [-1.0f32, 1.0] {
                let s = Vec3::new(sx, sy, sz);
                let n = s.normalize();
                let a = Vec3::new(h.x, h.y - b, h.z - b) * s;
                let bb = Vec3::new(h.x - b, h.y, h.z - b) * s;
                let c = Vec3::new(h.x - b, h.y - b, h.z) * s;
                push_tri(&mut p, [a, bb, c], n);
            }
        }
    }
    transform(p, xf).along_normals()
}

fn transform(p: Primitive, xf: Affine3A) -> Primitive {
    let normal = xf.matrix3.inverse().transpose();
    let vertices = p.vertices.iter().map(|v| Vertex {
        pos: xf.transform_point3(Vec3::from(v.pos)).to_array(),
        normal: (normal * Vec3::from(v.normal)).normalize_or_zero().to_array(), uv: v.uv }).collect();
    Primitive { vertices, indices: p.indices, material: p.material }
}

fn at(c: Vec3) -> Affine3A { Affine3A::from_translation(c) }
fn tilted(c: Vec3, deg: f32) -> Affine3A { Affine3A::from_rotation_translation(Quat::from_rotation_x(-deg.to_radians()), c) }

/// A bar of square section `t` from `a` to `b`, edges bevelled.
pub fn bar(material: u32, a: Vec3, b: Vec3, t: f32) -> Primitive {
    let d = b - a;
    let rot = Quat::from_rotation_arc(Vec3::Z, d.normalize());
    bevel_box(material, Affine3A::from_rotation_translation(rot, (a + b) * 0.5), Vec3::new(t, t, d.length() + t * 0.6), t * 0.25)
}

/// A round rod of radius `r` from `a` to `b`.
pub fn rod(material: u32, a: Vec3, b: Vec3, r: f32) -> Primitive {
    let d = b - a;
    let rot = Quat::from_rotation_arc(Vec3::Y, d.normalize());
    transform(primitives::cylinder(material, r, r, 10), Affine3A::from_scale_rotation_translation(Vec3::new(1.0, d.length(), 1.0), rot, (a + b) * 0.5))
}

/// The display's face: its centre, the up and outward directions.
fn face_frame(at: Vec3, tilt: f32) -> (Vec3, Vec3, Vec3) {
    let t = tilt.to_radians();
    let up = Vec3::new(0.0, t.cos(), -t.sin());
    let out = Vec3::new(0.0, t.sin(), t.cos());
    (at, up, out)
}

/// Build both cockpits' static parts.
pub fn cockpit(m: &Paints, cockpit: &Cockpit) -> Art {
    let mut tub = Vec::new();
    let mut legends = Vec::new();
    for seat in [Seat::Pilot, Seat::Gunner] {
        let e = cockpit.eye(seat);
        let front = seat == Seat::Gunner;
        // The tub: floor, side walls up to the sill, bulkhead behind the seat.
        let half = if front { 0.47 } else { 0.50 };
        let (fz, bz) = (e.z - 1.05, e.z + 0.58);
        let (floor, sill) = (e.y - 1.10, e.y - if front { 0.32 } else { 0.30 });
        let len = bz - fz;
        let mid = (fz + bz) * 0.5;
        tub.push(bevel_box(m.interior, at(Vec3::new(0.0, floor, mid)), Vec3::new(half * 2.0, 0.04, len), 0.01));
        for s in [-1.0f32, 1.0] {
            let x = s * half;
            tub.push(bevel_box(m.interior, at(Vec3::new(x, (floor + sill) * 0.5, mid)), Vec3::new(0.035, sill - floor, len), 0.01));
            // Stringers and a padded strip along the wall.
            for k in 0..3 {
                let y = floor + 0.18 + k as f32 * 0.2;
                if y < sill - 0.1 { tub.push(bevel_box(m.trim, at(Vec3::new(x - s * 0.022, y, mid)), Vec3::new(0.012, 0.025, len * 0.96), 0.004)); }
            }
            // The sill: a deep rail with its outside lip.
            tub.push(bevel_box(m.paint, at(Vec3::new(x + s * 0.02, sill, mid)), Vec3::new(0.11, 0.07, len + 0.05), 0.02));
            tub.push(bevel_box(m.trim, at(Vec3::new(x - s * 0.035, sill - 0.05, mid)), Vec3::new(0.025, 0.05, len * 0.98), 0.008));
        }
        tub.push(bevel_box(m.interior, at(Vec3::new(0.0, (floor + sill + 0.12) * 0.5, bz)), Vec3::new(half * 2.0, sill + 0.12 - floor, 0.04), 0.01));
        // The front: a footwell box under the panel.
        tub.push(bevel_box(m.interior, at(Vec3::new(0.0, floor + 0.2, fz + 0.12)), Vec3::new(half * 2.0, 0.4, 0.24), 0.02));

        seat_shell(m, &mut tub, e, front);
        canopy(m, &mut tub, e, half, sill, fz, bz, front);
    }
    // Panels from the data, shaped by style.
    for p in &cockpit.panels {
        let c = Vec3::from(p.at);
        let size = Vec3::from(p.size);
        match p.style.as_str() {
            "console" => {
                tub.push(bevel_box(m.interior, at(c), size, 0.025));
                // Inset switch plates across the top, each with a border.
                let top = c.y + size.y * 0.5;
                let n = 4;
                for k in 0..n {
                    let len = size.z / n as f32;
                    let z = c.z - size.z * 0.5 + len * (k as f32 + 0.5);
                    tub.push(bevel_box(m.panel, at(Vec3::new(c.x, top + 0.002, z)), Vec3::new(size.x - 0.03, 0.008, len - 0.012), 0.003));
                }
            }
            "shield" => {
                // The glareshield hood with a rounded front lip.
                tub.push(bevel_box(m.panel, tilted(c, p.tilt), size, 0.015));
                let lip = c + Vec3::new(0.0, -0.025, size.z * 0.5 - 0.01);
                tub.push(bevel_box(m.panel, tilted(lip, 30.0), Vec3::new(size.x * 0.96, 0.05, 0.05), 0.018));
            }
            "ort" => ort(m, &mut tub, c, size, p.tilt),
            _ => {
                tub.push(bevel_box(m.panel, tilted(c, p.tilt), size, 0.02));
                // A raised frame round the panel's face.
                let (o, up, out) = face_frame(c, p.tilt);
                let f = o + out * (size.z * 0.5 + 0.004);
                for s in [-1.0f32, 1.0] {
                    tub.push(bar(m.trim, f + up * size.y * 0.5 * s - Vec3::X * size.x * 0.5, f + up * size.y * 0.5 * s + Vec3::X * size.x * 0.5, 0.012));
                }
            }
        }
    }
    // Display bezels: a frame round the glass ringed with keys, brightness knobs.
    for d in &cockpit.displays {
        let (o, up, out) = face_frame(Vec3::from(d.at), d.tilt);
        let right = Vec3::X;
        let s = d.size;
        let rot = Quat::from_rotation_x(-d.tilt.to_radians());
        let frame = s + 0.085;
        let behind = o - out * 0.012;
        // Four bezel sides (leaving the glass open).
        for (dx, dy, w, h) in [(0.0, 1.0, frame, 0.042), (0.0, -1.0, frame, 0.042), (1.0, 0.0, 0.042, frame), (-1.0, 0.0, 0.042, frame)] {
            let c = behind + right * dx * (frame - 0.042) * 0.5 + up * dy * (frame - 0.042) * 0.5;
            tub.push(bevel_box(m.panel, Affine3A::from_rotation_translation(rot, c), Vec3::new(w, h, 0.03), 0.008));
        }
        // Keys along the top and bottom (the side keys that do something
        // are the switches; the rest are dummies with backlit tops).
        for row in [-1.0f32, 1.0] {
            for k in 0..6 {
                let x = (k as f32 - 2.5) / 2.5 * (s * 0.42);
                let c = o + right * x + up * row * (s * 0.5 + 0.021) + out * 0.006;
                tub.push(bevel_box(m.black, Affine3A::from_rotation_translation(rot, c), Vec3::new(0.02, 0.014, 0.012), 0.003));
                legends.push(bevel_box(m.legend, Affine3A::from_rotation_translation(rot, c + out * 0.0065), Vec3::new(0.012, 0.003, 0.001), 0.0));
            }
        }
        for side in [-1.0f32, 1.0] {
            for k in [-1.5f32, 1.5] {
                let c = o + right * side * (s * 0.5 + 0.021) + up * k * s * 0.17 + out * 0.006;
                tub.push(bevel_box(m.black, Affine3A::from_rotation_translation(rot, c), Vec3::new(0.014, 0.02, 0.012), 0.003));
            }
            // Brightness and contrast knobs at the top corners.
            let knob = o + right * side * (frame * 0.5 + 0.006) + up * (frame * 0.5 + 0.004) + out * 0.01;
            tub.push(rod(m.black, knob - out * 0.01, knob + out * 0.012, 0.011));
        }
    }
    // Switch surrounds and backlit legends.
    for sw in &cockpit.switches {
        let c = Vec3::from(sw.at);
        let face = Vec3::from(sw.face).normalize();
        let rot = Quat::from_rotation_arc(Vec3::Y, face);
        let place = |off: Vec3| Affine3A::from_rotation_translation(rot, c + rot * off);
        match sw.kind {
            Kind::Toggle | Kind::Guarded => {
                tub.push(bevel_box(m.black, place(Vec3::new(0.0, -0.004, 0.0)), Vec3::new(0.034, 0.008, 0.044), 0.004));
                tub.push(rod(m.metal, c - face * 0.002, c + face * 0.008, 0.007));
                legends.push(bevel_box(m.legend, place(Vec3::new(0.0, 0.001, 0.032)), Vec3::new(0.028, 0.001, 0.006), 0.0));
            }
            Kind::Button => {
                tub.push(bevel_box(m.black, place(Vec3::new(0.0, -0.004, 0.0)), Vec3::new(0.044, 0.01, 0.044), 0.005));
            }
            Kind::Lever => {
                // A slotted quadrant for the power lever.
                tub.push(bevel_box(m.black, place(Vec3::new(0.0, -0.03, 0.0)), Vec3::new(0.036, 0.02, 0.17), 0.006));
                for k in 0..3 { legends.push(bevel_box(m.legend, place(Vec3::new(0.022, -0.019, 0.06 - k as f32 * 0.06)), Vec3::new(0.008, 0.001, 0.004), 0.0)); }
            }
            Kind::Key => {
                tub.push(bevel_box(m.black, place(Vec3::new(0.0, -0.006, 0.0)), Vec3::new(0.03, 0.008, 0.024), 0.003));
            }
            Kind::Grip => {}
        }
    }
    Art { tub, legends }
}

/// An armoured crew seat: shell with side wings, cushions, headrest, harness.
fn seat_shell(m: &Paints, tub: &mut Vec<Primitive>, e: Vec3, front: bool) {
    let pan = e.y - 0.80;
    let back = e.z + 0.30;
    let w = 0.50;
    // Seat bucket and its base.
    tub.push(bevel_box(m.seat, at(Vec3::new(0.0, pan - 0.14, e.z + 0.10)), Vec3::new(w, 0.22, 0.46), 0.03));
    tub.push(bevel_box(m.cushion, at(Vec3::new(0.0, pan + 0.0, e.z + 0.08)), Vec3::new(w - 0.08, 0.07, 0.42), 0.03));
    // The back, leaning a little, with its armour wings either side.
    let lean = Quat::from_rotation_x(0.14);
    tub.push(bevel_box(m.seat, Affine3A::from_rotation_translation(lean, Vec3::new(0.0, pan + 0.36, back + 0.06)), Vec3::new(w, 0.78, 0.07), 0.025));
    tub.push(bevel_box(m.cushion, Affine3A::from_rotation_translation(lean, Vec3::new(0.0, pan + 0.33, back)), Vec3::new(w - 0.1, 0.62, 0.06), 0.025));
    for s in [-1.0f32, 1.0] {
        let wing = Quat::from_rotation_y(s * 0.5) * lean;
        tub.push(bevel_box(m.seat, Affine3A::from_rotation_translation(wing, Vec3::new(s * (w * 0.5 + 0.02), pan + 0.32, back - 0.04)), Vec3::new(0.035, 0.66, 0.16), 0.012));
        // Harness straps over the shoulders.
        tub.push(bar(m.black, Vec3::new(s * 0.09, pan + 0.68, back - 0.02), Vec3::new(s * 0.07, pan + 0.2, back - 0.22), 0.04));
    }
    tub.push(bevel_box(m.cushion, at(Vec3::new(0.0, pan + 0.80, back + 0.12)), Vec3::new(0.24, 0.18, 0.09), 0.035));
    if front {
        // The pilot's seat back carries no instruments; the front seat's
        // bulkhead behind it (the pilot's footwell) is plain.
    }
}

/// The canopy frame round one cockpit: windscreen posts, roof rails and
/// bows, the door's centre post.
#[allow(clippy::too_many_arguments)]
fn canopy(m: &Paints, tub: &mut Vec<Primitive>, e: Vec3, half: f32, sill: f32, fz: f32, bz: f32, front: bool) {
    let roof = e.y + if front { 0.40 } else { 0.40 };
    let top = half * 0.62;
    let t = 0.045;
    let wind = if front { e.z - 0.95 } else { e.z - 0.88 };
    let wind_top = wind + 0.42;
    let aft = bz - 0.1;
    for s in [-1.0f32, 1.0] {
        // Windscreen post, door centre post, aft post, roof rail.
        tub.push(bar(m.trim, Vec3::new(s * half, sill + 0.02, wind), Vec3::new(s * top, roof, wind_top), t));
        let mid = (wind_top + aft) * 0.5 - 0.05;
        tub.push(bar(m.trim, Vec3::new(s * half, sill + 0.02, mid + 0.06), Vec3::new(s * top, roof, mid), t * 0.7));
        tub.push(bar(m.trim, Vec3::new(s * half, sill + 0.02, aft + 0.04), Vec3::new(s * top, roof, aft), t));
        tub.push(bar(m.trim, Vec3::new(s * top, roof, wind_top), Vec3::new(s * top, roof, aft), t));
        // The door's lower frame inside the sill.
        tub.push(bar(m.trim, Vec3::new(s * half, sill + 0.035, wind + 0.04), Vec3::new(s * half, sill + 0.035, aft + 0.02), t * 0.6));
    }
    // Front and aft bows, and the centre spine.
    tub.push(bar(m.trim, Vec3::new(-top, roof, wind_top), Vec3::new(top, roof, wind_top), t));
    tub.push(bar(m.trim, Vec3::new(-top, roof, aft), Vec3::new(top, roof, aft), t));
    tub.push(bar(m.trim, Vec3::new(-half, sill + 0.02, wind), Vec3::new(half, sill + 0.02, wind), t));
    tub.push(bar(m.trim, Vec3::new(0.0, roof + 0.01, wind_top), Vec3::new(0.0, roof + 0.01, aft), t * 0.8));
    // Grab handle on the windscreen bow.
    tub.push(rod(m.black, Vec3::new(-0.12, roof - 0.05, wind_top + 0.02), Vec3::new(0.12, roof - 0.05, wind_top + 0.02), 0.009));
    let _ = (fz, m.glass);
}

/// The TADS optical relay tube: a box with a slanted hood, an eyepiece
/// face towards the gunner and two handgrips.
fn ort(m: &Paints, tub: &mut Vec<Primitive>, c: Vec3, size: Vec3, tilt: f32) {
    tub.push(bevel_box(m.panel, tilted(c, tilt), size, 0.03));
    if tilt != 0.0 { return; }
    // Eyepiece surround on the face.
    let face = c + Vec3::new(0.0, 0.06, size.z * 0.5 + 0.01);
    tub.push(bevel_box(m.black, at(face), Vec3::new(0.16, 0.09, 0.03), 0.02));
    for s in [-1.0f32, 1.0] {
        tub.push(rod(m.metal, face + Vec3::new(s * 0.04, 0.0, 0.0), face + Vec3::new(s * 0.04, 0.0, 0.05), 0.022));
    }
    // Handgrips: arms out of the sides, grips towards the gunner.
    for s in [-1.0f32, 1.0] {
        let root = c + Vec3::new(s * size.x * 0.5, 0.0, 0.08);
        let grip = Vec3::new(s * 0.21, c.y - 0.01, c.z + 0.16);
        tub.push(bar(m.panel, root, Vec3::new(grip.x, root.y, grip.z), 0.05));
        tub.push(bevel_box(m.black, Affine3A::from_rotation_translation(Quat::from_rotation_x(-0.25), grip + Vec3::Y * 0.02), Vec3::new(0.045, 0.13, 0.05), 0.018));
        tub.push(bevel_box(m.panel, at(grip + Vec3::new(0.0, 0.085, -0.02)), Vec3::new(0.07, 0.03, 0.06), 0.01));
    }
}
