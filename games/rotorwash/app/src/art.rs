//! The two cockpits, modelled after photographs of a tandem attack
//! helicopter: riveted dark tubs, printed switch plates with fasteners,
//! display housings ringed with keys, armoured seats with harnesses and a
//! heavy canopy frame. The fixed parts merge into one mesh in the body
//! frame; switches, levers and sticks are meshes of their own that the rig
//! (rig.rs) moves. Panel labels come from `data/cockpit.luau`.
use crate::bake::{Align, Canvas, Press, Printed, AMBER, RED, WHITE};
use crate::kit::*;
use glam::{Affine3A, Quat, Vec3};
use render::primitives::Primitive;
use render::scene::{Material, Scene};
use rotorwash::cockpit::{Cockpit, Kind, Panel, Seat, Switch};

/// The cockpits' materials.
pub struct Paints {
    /// Tub walls and consoles; display housings and panels; edges and frames.
    pub shell: u32,
    pub panel: u32,
    pub trim: u32,
    /// The airframe's outside paint, on sills and canopy frames.
    pub olive: u32,
    pub floor: u32,
    pub cushion: u32,
    pub strap: u32,
    pub rubber: u32,
    /// The canopy's beams, nearly black so that the eye looks past them.
    pub frame: u32,
    pub metal: u32,
    pub red: u32,
    pub yellow: u32,
}

impl Paints {
    pub fn new(scene: &mut Scene) -> Self {
        let coat = crate::bake::paint(scene);
        let cloth = crate::bake::webbing(scene);
        let tread = crate::bake::tread(scene);
        let mut add = |layer: i32, tint: [f32; 3], roughness: f32, metal: f32| scene.add_material(Material { tint, layer, roughness, flags: 0, scale: 1.0, metal });
        Self {
            shell: add(coat, [0.185, 0.175, 0.150], 0.80, 0.0),
            panel: add(coat, [0.105, 0.098, 0.082], 0.62, 0.0),
            trim: add(coat, [0.215, 0.205, 0.175], 0.62, 0.0),
            olive: add(coat, [0.190, 0.190, 0.130], 0.85, 0.0),
            floor: add(tread, [0.175, 0.162, 0.132], 0.70, 0.0),
            cushion: add(cloth, [0.120, 0.110, 0.088], 0.96, 0.0),
            strap: add(cloth, [0.300, 0.285, 0.205], 0.92, 0.0),
            rubber: add(coat, [0.050, 0.046, 0.039], 0.55, 0.0),
            frame: add(coat, [0.060, 0.057, 0.050], 0.60, 0.0),
            metal: add(coat, [0.72, 0.72, 0.70], 0.34, 1.0),
            red: add(coat, [0.55, 0.035, 0.022], 0.50, 0.0),
            yellow: add(coat, [0.70, 0.46, 0.035], 0.55, 0.0),
        }
    }
}

/// The material of the glass the up-front display and the standby gauges share.
pub struct Glass { pub aux: u32 }

/// Regions of the shared layer (left, top, right, bottom).
pub const UFD: [f32; 4] = [0.0, 0.0, 1.0, 0.19];
pub const STANDBY: [f32; 4] = [0.0, 0.25, 0.5, 0.75];
pub const SPEEDO: [f32; 4] = [0.5, 0.25, 1.0, 0.75];
/// The gunner's display is 4:3 in a square layer.
pub const TEDAC_UV: [f32; 4] = [0.0, 0.0, 1.0, 0.75];
pub const TEDAC_GLASS: [f32; 2] = [0.186, 0.1395];

/// What the rig needs to pose: fixed parts, and per switch its moving part
/// unlit and lit.
pub struct Art {
    pub tub: Vec<Primitive>,
    pub caps: Vec<(Vec<Primitive>, Option<Vec<Primitive>>)>,
}

fn out_of(tilt: f32) -> Vec3 { let t = tilt.to_radians(); Vec3::new(0.0, t.sin(), t.cos()) }

/// The frame on a panel's front: +X right, +Y out towards the crew, +Z down.
pub fn panel_front(p: &Panel) -> Affine3A {
    let out = out_of(p.tilt);
    let deep = if p.style == "plate" { 0.0 } else { p.size[2] * 0.5 };
    face(Vec3::from(p.at) + out * deep, out)
}

fn local(f: &Affine3A, x: f32, y: f32, z: f32) -> Affine3A { *f * at(Vec3::new(x, y, z)) }

fn v(x: f32, y: f32, z: f32) -> Vec3 { Vec3::new(x, y, z) }

/// Printed faces are a warm dark grey: under the open sky, whose light is
/// blue, a neutral grey would read as navy.
const FACE: Vec3 = Vec3::new(0.215, 0.200, 0.172);

pub fn cockpit(scene: &mut Scene, m: &Paints, glass: &Glass, cockpit: &Cockpit) -> Art {
    let mut tub = Vec::new();
    let mut press = Press::new();
    for seat in [Seat::Pilot, Seat::Gunner] {
        let e = cockpit.eye(seat);
        let front = seat == Seat::Gunner;
        shell(scene, &mut press, m, &mut tub, e, front);
        crew_seat(m, &mut tub, e, front);
    }
    canopy(scene, &mut press, m, &mut tub, cockpit.eye(Seat::Pilot), cockpit.eye(Seat::Gunner));
    for p in &cockpit.panels {
        let f = panel_front(p);
        let [w, h, d] = p.size;
        match p.style.as_str() {
            "console" => console(m, &mut tub, p),
            "shield" => shield(m, &mut tub, p),
            "plate" => {
                tub.push(rbox(m.panel, local(&f, 0.0, 0.002, 0.0), v(w, 0.006, h), 0.0015, 2));
                let art = press.plate(scene, w - 0.003, h - 0.003, |c| plate_art(c, p, cockpit));
                tub.push(plate(art.material, local(&f, 0.0, 0.0056, 0.0), w - 0.003, h - 0.003, art.uv));
            }
            "notes" => clipboard(m, &mut tub, p),
            "tedac" => tedac(scene, &mut press, m, &mut tub, p),
            _ => {
                tub.push(rbox(m.panel, local(&f, 0.0, -d * 0.5, 0.0), v(w, d, h), 0.014, 3));
                let art = press.plate(scene, w - 0.024, h - 0.024, |c| { c.ground(FACE); c.fasteners(0.012); });
                tub.push(plate(art.material, local(&f, 0.0, 0.0006, 0.0), w - 0.024, h - 0.024, art.uv));
                if w > 0.5 { instruments(scene, &mut press, m, glass, &mut tub, &f); }
            }
        }
    }
    for d in &cockpit.displays { housing(m, &mut tub, face(Vec3::from(d.at), out_of(d.tilt)), d.size); }
    let mut caps = Vec::new();
    for sw in &cockpit.switches {
        let on_plate = cockpit.panels.iter().any(|p| p.style == "plate" && p.seat == sw.seat && within(p, sw).is_some());
        fixed_part(scene, &mut press, m, &mut tub, sw, on_plate);
        caps.push(moving_part(scene, &mut press, m, sw));
    }
    press.finish(scene);
    Art { tub, caps }
}

/// Where a switch sits on a plate (right, down), if it does.
fn within(p: &Panel, sw: &Switch) -> Option<(f32, f32)> {
    let q = panel_front(p).inverse().transform_point3(Vec3::from(sw.at));
    (q.x.abs() < p.size[0] * 0.5 && q.z.abs() < p.size[1] * 0.5 && q.y.abs() < 0.12).then_some((q.x, q.z))
}

/// A switch plate's artwork: border, title, and labels for what is on it.
fn plate_art(c: &mut Canvas, p: &Panel, cockpit: &Cockpit) {
    let (w, h) = c.size();
    c.ground(FACE);
    c.frame(0.0, 0.0, w - 0.007, h - 0.007, 0.004, 0.0009, WHITE * 0.55);
    // The title breaks the border's top line.
    let title = 0.0070;
    let wide = Canvas::measure(&p.title, title) + 0.008;
    c.block(0.0, -h * 0.5 + 0.0065, wide, 0.010, 0.001, FACE);
    c.text(&p.title, 0.0, -h * 0.5 + 0.0068, title, Align::Centre, WHITE);
    c.fasteners(0.0105);
    for sw in cockpit.switches.iter().filter(|s| s.seat == p.seat) {
        let Some((x, z)) = within(p, sw) else { continue };
        match sw.kind {
            Kind::Toggle => {
                c.text("ON", x, z - 0.029, 0.0055, Align::Centre, WHITE * 0.85);
                c.fitted(&sw.label, x, z + 0.0335, 0.0080, 0.075, WHITE);
            }
            Kind::Guarded => {
                c.hazard(x, z, 0.058, 0.064);
                c.block(x, z, 0.044, 0.050, 0.002, FACE);
                c.fitted(&sw.label, x, z + 0.0410, 0.0080, 0.084, WHITE);
            }
            Kind::Button => {
                c.frame(x, z, 0.046, 0.046, 0.004, 0.0009, WHITE * 0.55);
                c.fitted(&sw.label, x, z + 0.0320, 0.0078, 0.075, WHITE);
            }
            Kind::Lever => {
                // The quadrant: a slot with its three gates.
                c.block(x, z, 0.014, 0.150, 0.007, Vec3::splat(0.012));
                c.relief(x, z, 0.014, 0.150, 0.007, -1.6);
                for (k, name) in ["OFF", "IDLE", "FLY"].iter().enumerate() {
                    let y = z + 0.058 - k as f32 * 0.058;
                    let side = x.signum();
                    c.line([x - side * 0.008, y], [x - side * 0.016, y], 0.0012, WHITE);
                    c.text(name, x - side * 0.018, y, 0.0068, if side > 0.0 { Align::Right } else { Align::Left }, WHITE);
                }
                c.fitted(&sw.label, x, z + 0.0865, 0.0080, 0.075, WHITE);
            }
            _ => {}
        }
    }
}

/// The tub: tread floor, ribbed and riveted walls, sills, bulkhead, footwell.
fn shell(scene: &mut Scene, press: &mut Press, m: &Paints, tub: &mut Vec<Primitive>, e: Vec3, front: bool) {
    let (half, fz, bz, floor, sill) = dims(e, front);
    let (len, mid) = (bz - fz, (fz + bz) * 0.5);
    tub.push(rbox(m.floor, at(v(0.0, floor, mid)), v(half * 2.0, 0.04, len), 0.004, 1));
    for s in [-1.0f32, 1.0] {
        let x = s * half;
        tub.push(rbox(m.shell, at(v(x + s * 0.02, (floor + sill) * 0.5, mid)), v(0.04, sill - floor, len), 0.004, 1));
        // Frames and stringers with their rivet lines.
        let n = 5;
        for k in 0..=n {
            let z = fz + 0.06 + (len - 0.12) * k as f32 / n as f32;
            tub.push(rbox(m.trim, at(v(x - s * 0.010, (floor + sill) * 0.5, z)), v(0.024, sill - floor - 0.02, 0.030), 0.004, 2));
            rivets(tub, m.trim, v(x - s * 0.022, floor + 0.05, z), v(x - s * 0.022, sill - 0.05, z), Vec3::X * -s, 0.11, 0.0045);
        }
        for y in [floor + 0.30, floor + 0.56] {
            tub.push(rbox(m.trim, at(v(x - s * 0.007, y, mid)), v(0.016, 0.036, len - 0.04), 0.004, 2));
        }
        // The sill: painted like the outside, with a rubber seal inside.
        tub.push(rbox(m.olive, at(v(x + s * 0.045, sill, mid)), v(0.15, 0.075, len + 0.06), 0.022, 4));
        rivets(tub, m.olive, v(x + s * 0.02, sill + 0.0375, fz), v(x + s * 0.02, sill + 0.0375, bz), Vec3::Y, 0.075, 0.0048);
        rivets(tub, m.olive, v(x + s * 0.09, sill + 0.0375, fz), v(x + s * 0.09, sill + 0.0375, bz), Vec3::Y, 0.075, 0.0048);
        tub.push(tube(m.rubber, &[v(x - s * 0.022, sill + 0.022, fz), v(x - s * 0.022, sill + 0.022, mid), v(x - s * 0.022, sill + 0.022, bz)], 0.012, 8));
        // Wiring looms clipped along the wall.
        for k in 0..3 {
            let y = sill - 0.075 - k as f32 * 0.016;
            let wave = |t: f32| v(x - s * (0.026 + 0.004 * (t * 9.0 + k as f32).sin()), y + 0.005 * (t * 7.0 + k as f32 * 2.0).sin(), fz + 0.05 + (len - 0.1) * t);
            let path: Vec<Vec3> = (0..=24).map(|i| wave(i as f32 / 24.0)).collect();
            tub.push(tube(if k == 1 { m.strap } else { m.rubber }, &path, 0.0055, 7));
        }
        for k in 0..6 { tub.push(rbox(m.metal, at(v(x - s * 0.030, sill - 0.091, fz + 0.15 + (len - 0.3) * k as f32 / 5.0)), v(0.014, 0.056, 0.010), 0.003, 1)); }
    }
    let top = sill + 0.14;
    tub.push(rbox(m.shell, at(v(0.0, (floor + top) * 0.5, bz + 0.02)), v(half * 2.0, top - floor, 0.04), 0.004, 1));
    // The footwell's front wall and its sloping toe board.
    tub.push(rbox(m.shell, at(v(0.0, floor + 0.30, fz + 0.02)), v(half * 2.0, 0.62, 0.05), 0.006, 1));
    tub.push(rbox(m.floor, turned(Quat::from_rotation_x(0.75), v(0.0, floor + 0.09, fz + 0.12)), v(half * 2.0 - 0.08, 0.02, 0.28), 0.004, 1));
    // Placards on the walls.
    let notes: [(&str, &str); 2] = if front { [("DO NOT GRAB", "HAND HOLD ABOVE"), ("CANOPY JETTISON", "TURN 90 AND PUSH")] } else { [("NO STEP", "INSTRUMENT DUCT"), ("CANOPY JETTISON", "TURN 90 AND PUSH")] };
    for (s, (a, b)) in [-1.0f32, 1.0].into_iter().zip(notes) {
        let art = press.plate(scene, 0.12, 0.045, |c| {
            c.ground(if s > 0.0 { AMBER } else { FACE });
            let ink = if s > 0.0 { Vec3::splat(0.03) } else { WHITE };
            c.fitted(a, 0.0, -0.008, 0.0105, 0.105, ink);
            c.fitted(b, 0.0, 0.010, 0.0062, 0.105, ink);
        });
        let place = Affine3A::from_mat3_translation(glam::Mat3::from_cols(v(0.0, 0.0, s), v(-s, 0.0, 0.0), v(0.0, -1.0, 0.0)), v(s * (half - 0.0262), sill - 0.165, e.z - 0.52));
        tub.push(plate(art.material, place, 0.12, 0.045, art.uv));
        tub.push(rbox(m.panel, place * at(v(0.0, -0.0032, 0.0)), v(0.126, 0.006, 0.051), 0.002, 1));
    }
}

/// Half width, front, back, floor and sill of a cockpit round eye `e`.
fn dims(e: Vec3, front: bool) -> (f32, f32, f32, f32, f32) {
    (if front { 0.49 } else { 0.51 }, e.z - 1.02, e.z + 0.60, e.y - 1.10, e.y - 0.33)
}

/// An armoured seat: bucket and wings, quilted cushions, five-point harness.
fn crew_seat(m: &Paints, tub: &mut Vec<Primitive>, e: Vec3, front: bool) {
    let pan = e.y - 0.80;
    let back = e.z + 0.30;
    let w = 0.48;
    tub.push(rbox(m.shell, at(v(0.0, pan - 0.13, e.z + 0.12)), v(w, 0.17, 0.46), 0.035, 4));
    // Energy absorbing rails down to the floor.
    for s in [-1.0f32, 1.0] { tub.push(rod(m.metal, v(s * 0.17, e.y - 1.08, back + 0.12), v(s * 0.17, pan + 0.55, back + 0.20), 0.016)); }
    // The seat pan's quilting: three bolsters across.
    for k in 0..3 { tub.push(rbox(m.cushion, at(v((k as f32 - 1.0) * 0.137, pan - 0.015, e.z + 0.09)), v(0.137, 0.085, 0.43), 0.032, 4)); }
    let lean = Quat::from_rotation_x(0.14);
    let spine = turned(lean, v(0.0, pan + 0.34, back + 0.05));
    tub.push(rbox(m.shell, spine * at(v(0.0, 0.03, 0.03)), v(w + 0.02, 0.80, 0.055), 0.022, 4));
    for k in 0..5 { tub.push(rbox(m.cushion, spine * at(v(0.0, -0.27 + k as f32 * 0.128, -0.025)), v(w - 0.10, 0.130, 0.070), 0.030, 4)); }
    for s in [-1.0f32, 1.0] {
        let wing = spine * at(v(s * (w * 0.5 + 0.012), 0.02, -0.07)) * Affine3A::from_quat(Quat::from_rotation_y(-s * 0.16));
        tub.push(rbox(m.shell, wing, v(0.028, 0.70, 0.22), 0.010, 3));
        for y in [-0.28f32, 0.0, 0.28] { tub.push(place(rivet(m.metal, Affine3A::IDENTITY, 0.008), wing * turned(Quat::from_rotation_arc(Vec3::Y, Vec3::X * s), v(s * 0.014, y, 0.06)))); }
        // Shoulder strap over the bolsters, lap strap to the buckle.
        let strap = |pts: &[Vec3], tub: &mut Vec<Primitive>| {
            for p in curve(pts, 5).windows(2) { tub.push(bar(m.strap, p[0], p[1], 0.046, 0.005, Vec3::Z)); }
        };
        strap(&[v(s * 0.085, pan + 0.72, back + 0.075), v(s * 0.082, pan + 0.60, back - 0.050), v(s * 0.072, pan + 0.36, back - 0.082), v(s * 0.045, pan + 0.12, back - 0.115), v(s * 0.015, pan + 0.055, back - 0.17)], tub);
        for p in curve(&[v(s * 0.22, pan + 0.03, back - 0.05), v(s * 0.14, pan + 0.062, back - 0.13), v(s * 0.02, pan + 0.050, back - 0.18)], 5).windows(2) { tub.push(bar(m.strap, p[0], p[1], 0.005, 0.046, Vec3::Y)); }
        tub.push(rbox(m.metal, turned(lean, v(s * 0.074, pan + 0.42, back - 0.086)), v(0.056, 0.030, 0.008), 0.003, 2));
    }
    tub.push(lathe(m.metal, &[(0.0, 0.0), (0.034, 0.0), (0.036, 0.008), (0.030, 0.016), (0.0, 0.018)], 24, turned(Quat::from_rotation_x(0.25), v(0.0, pan + 0.048, back - 0.185))));
    // The pilot looks over the front seat: it ends at the shoulders.
    if front { return; }
    // Headrest between two struts.
    tub.push(rbox(m.cushion, turned(lean, v(0.0, pan + 0.86, back + 0.125)), v(0.25, 0.17, 0.085), 0.034, 5));
    for s in [-1.0f32, 1.0] { tub.push(rod(m.metal, v(s * 0.08, pan + 0.70, back + 0.115), v(s * 0.08, pan + 0.82, back + 0.135), 0.008)); }
}

/// The one canopy over both seats, as on the Apache: from the bow behind the
/// pilot heavy roof rails run forward over a bow ahead of the pilot and on,
/// falling, to the gunner's windscreen. Between the seats stands nothing but
/// the posts at the sides, so the pilot sees the gunner's helmet and out over
/// it. All riveted, with the hand holds the crew pulls itself up by.
fn canopy(scene: &mut Scene, press: &mut Press, m: &Paints, tub: &mut Vec<Primitive>, p: Vec3, g: Vec3) {
    let (half, _, bz, _, sill) = dims(p, false);
    let (g_half, g_front, g_back, g_floor, g_sill) = dims(g, true);
    let side = |x: f32, s: f32, y: f32, z: f32| v(s * x, y, z);
    let beam = |tub: &mut Vec<Primitive>, a: Vec3, b: Vec3, w: f32, h: f32, inside: Vec3| {
        let z = (b - a).normalize();
        let up = (inside - z * inside.dot(z)).normalize();
        tub.push(bar(m.frame, a, b, w, h, up));
        // An inner flange with its rivets.
        let f = up * (h * 0.5 + 0.003);
        tub.push(bar(m.panel, a + f, b + f, w * 0.62, 0.006, up));
        rivets(tub, m.frame, a + f * 1.0 + up * 0.003, b + f * 1.0 + up * 0.003, up, 0.080, 0.0042);
    };
    let hold = |tub: &mut Vec<Primitive>, a: Vec3, b: Vec3, off: Vec3| {
        tub.push(tube(m.rubber, &curve(&[a + off * 0.2, a + off * 0.9, a.lerp(b, 0.2) + off, a.lerp(b, 0.8) + off, b + off * 0.9, b + off * 0.2], 6), 0.0095, 10));
    };
    // The bows: behind the pilot, ahead of the pilot, over the gunner's windscreen.
    let aft = (0.36, p.y + 0.42, bz - 0.06);
    let mid = (0.37, p.y + 0.25, p.z - 0.92);
    let fore = (0.29, g.y + 0.31, g.z - 0.46);
    for s in [-1.0f32, 1.0] {
        let corner = |(x, y, z): (f32, f32, f32)| side(x, s, y, z);
        let inward = v(-s, 0.0, 0.0);
        let roof = v(-s, -0.7, 0.0);
        // Along the roof, front to back in one line.
        beam(tub, corner(mid), corner(aft), 0.075, 0.050, roof);
        beam(tub, corner(fore), corner(mid), 0.046, 0.034, roof);
        // Down to the sills.
        beam(tub, side(half, s, sill + 0.03, bz - 0.04), corner(aft), 0.060, 0.040, inward);
        let foot = side(half, s, sill + 0.03, p.z - 0.72);
        beam(tub, foot, corner(mid), 0.066, 0.046, v(-s, 0.0, 0.35));
        let screen = side(g_half, s, g_sill + 0.03, g_front + 0.09);
        beam(tub, screen, corner(fore), 0.044, 0.034, v(-s, 0.0, 0.25));
        // The step down from the pilot's sill to the gunner's, closed below.
        let (high, low) = (side(half + 0.03, s, sill, p.z - 1.0), side(g_half + 0.03, s, g_sill, g_back - 0.02));
        tub.push(bar(m.olive, low, high, 0.13, 0.075, Vec3::Y));
        let depth = p.z - 1.0 - g_back + 0.10;
        tub.push(rbox(m.shell, at(v(s * (half + 0.02), (g_floor + g_sill) * 0.5, g_back + depth * 0.5 - 0.05)), v(0.04, g_sill - g_floor + 0.06, depth), 0.004, 1));
        // Hand holds on the pilot's roof rail and the gunner's screen post, and the door latches.
        let (a, b) = (corner(mid), corner(aft));
        hold(tub, a.lerp(b, 0.22), a.lerp(b, 0.46), v(-s * 0.050, -0.050, 0.0));
        hold(tub, screen.lerp(corner(fore), 0.50), screen.lerp(corner(fore), 0.80), v(-s * 0.055, -0.01, 0.045));
        for (x, y, z) in [(half, sill, p.z - 0.10), (g_half, g_sill, g.z - 0.10)] {
            tub.push(rbox(m.metal, at(v(s * (x - 0.028), y + 0.082, z)), v(0.018, 0.028, 0.12), 0.007, 3));
            tub.push(tube(if s > 0.0 { m.yellow } else { m.rubber }, &curve(&[v(s * (x - 0.035), y + 0.082, z - 0.04), v(s * (x - 0.066), y + 0.088, z - 0.03), v(s * (x - 0.070), y + 0.090, z + 0.07)], 6), 0.008, 10));
        }
    }
    for ((x, y, z), w, inside) in [(aft, 0.060, v(0.0, -1.0, -0.3)), (mid, 0.062, v(0.0, -1.0, 0.3)), (fore, 0.044, v(0.0, -1.0, 0.3))] { beam(tub, v(-x, y, z), v(x, y, z), w, 0.040, inside); }
    beam(tub, v(-g_half, g_sill + 0.03, g_front + 0.09), v(g_half, g_sill + 0.03, g_front + 0.09), 0.050, 0.036, v(0.0, 1.0, 0.4));
    // A mirror at the left of the bow, and whose seat it is.
    let (x, y, z) = mid;
    let mirror = turned(Quat::from_rotation_y(0.35) * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2 - 0.12), v(-x + 0.075, y - 0.070, z + 0.045));
    tub.push(rbox(m.rubber, mirror, v(0.105, 0.014, 0.050), 0.006, 3));
    let shine = scene.add_material(Material { tint: [0.86, 0.88, 0.90], layer: -1, roughness: 0.06, flags: 0, scale: 1.0, metal: 1.0 });
    tub.push(plate(shine, mirror * at(v(0.0, 0.0075, 0.0)), 0.092, 0.038, [0.0, 0.0, 1.0, 1.0]));
    // Beside the middle, where the compass hangs before it.
    for ((x, y, z), name) in [(mid, "SEAT 2  PLT"), (fore, "SEAT 1  CPG")] {
        let art = press.plate(scene, 0.10, 0.026, |c| { c.ground(FACE); c.fitted(name, 0.0, 0.0, 0.011, 0.088, WHITE); });
        tub.push(plate(art.material, face(v(x - 0.09, y + 0.004, z + 0.0345), v(0.0, -0.3, 1.0)), 0.10, 0.026, art.uv));
    }
}

/// The box a console's plates sit on: rolled edges, a lit rail either side.
fn console(m: &Paints, tub: &mut Vec<Primitive>, p: &Panel) {
    let c = Vec3::from(p.at);
    let [w, h, len] = p.size;
    let top = c.y + h * 0.5;
    tub.push(rbox(m.shell, at(c - Vec3::Y * 0.004), v(w, h, len), 0.012, 3));
    for s in [-1.0f32, 1.0] {
        // The rails the plates are screwed to (Dzus rails).
        tub.push(rbox(m.trim, at(v(c.x + s * (w * 0.5 - 0.005), top + 0.001, c.z)), v(0.010, 0.012, len - 0.01), 0.003, 2));
    }
    // An arm rest pad behind the plates.
    tub.push(rbox(m.cushion, at(v(c.x, top + 0.014, c.z + len * 0.5 - 0.085)), v(w - 0.05, 0.036, 0.150), 0.016, 4));
}

/// The glareshield: a padded hood that rolls down over the panel.
fn shield(m: &Paints, tub: &mut Vec<Primitive>, p: &Panel) {
    let c = Vec3::from(p.at);
    let [w, _, d] = p.size;
    let mut skin = Primitive { material: m.cushion, ..Default::default() };
    // A gently crowned sheet, thick at the lip.
    let (nx, nz) = (32u32, 14u32);
    for k in 0..=nz {
        for i in 0..=nx {
            let (s, t) = (i as f32 / nx as f32 * 2.0 - 1.0, k as f32 / nz as f32);
            let a = t * std::f32::consts::PI * 1.15;
            // Front to back along the top, then round the lip and under it.
            let (y, z) = if t < 0.5 { (0.0, d * (t * 2.0 - 0.5)) } else { let a = (a - 0.575 * std::f32::consts::PI) / 0.575; (-0.020 + 0.020 * a.cos(), d * 0.5 + 0.020 * a.sin()) };
            let crown = 0.045 * (1.0 - s.abs().powf(3.0)) - 0.02;
            let pos = c + v(s * w * 0.5, y + crown, z);
            skin.vertices.push(render::cluster::Vertex { pos: pos.to_array(), normal: [0.0, 1.0, 0.0], uv: [s * w * 0.5 / TILE, (z + if t < 0.5 { 0.0 } else { (t - 0.5) * 0.1 }) / TILE] });
        }
    }
    let row = nx + 1;
    for k in 0..nz { for i in 0..nx { let a = k * row + i; skin.indices.extend([a, a + row, a + 1, a + 1, a + row, a + row + 1]); } }
    // Smooth normals from the faces.
    let mut sum = vec![Vec3::ZERO; skin.vertices.len()];
    for t in skin.indices.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|k| Vec3::from(skin.vertices[k as usize].pos));
        for &k in t { sum[k as usize] += (b - a).cross(c - a); }
    }
    for (q, n) in skin.vertices.iter_mut().zip(sum) { q.normal = n.normalize_or(Vec3::Y).to_array(); }
    // Seen from below too: the same sheet turned over.
    let mut under = skin.clone();
    for q in &mut under.vertices { q.normal = (-Vec3::from(q.normal)).to_array(); q.pos[1] -= 0.004; }
    for t in under.indices.chunks_exact_mut(3) { t.swap(1, 2); }
    under.material = m.panel;
    tub.push(skin);
    tub.push(under);
}

/// A display's housing round the glass centred on `f`.
fn housing(m: &Paints, tub: &mut Vec<Primitive>, f: Affine3A, size: f32) {
    let rim = 0.034;
    let outer = size + rim * 2.0;
    tub.push(rbox(m.panel, local(&f, 0.0, -0.034, 0.0), v(outer, 0.062, outer), 0.008, 3));
    for s in [-1.0f32, 1.0] {
        let side = s * (size * 0.5 + rim * 0.5);
        tub.push(rbox(m.panel, local(&f, side, 0.0, 0.0), v(rim, 0.012, outer), 0.0045, 3));
        tub.push(rbox(m.panel, local(&f, 0.0, 0.0, side), v(outer, 0.012, rim), 0.0045, 3));
        // The inner edge steps down to the glass.
        let edge = s * (size * 0.5 + 0.001);
        tub.push(rbox(m.rubber, local(&f, edge, 0.002, 0.0), v(0.004, 0.011, size + 0.004), 0.0015, 1));
        tub.push(rbox(m.rubber, local(&f, 0.0, 0.002, edge), v(size + 0.004, 0.011, 0.004), 0.0015, 1));
        // Soft keys along the top and bottom.
        for k in 0..6 {
            let x = (k as f32 - 2.5) * size * 0.155;
            tub.push(rbox(m.rubber, local(&f, x, 0.0075, side), v(0.0185, 0.008, 0.0125), 0.0025, 2));
            if k < 5 { tub.push(rbox(m.trim, local(&f, x + size * 0.0775, 0.0065, side), v(0.0022, 0.006, 0.014), 0.0008, 1)); }
        }
        for t in [-1.0f32, 1.0] {
            // Corner screws.
            let q = size * 0.5 + rim * 0.5;
            tub.push(place(lathe(m.metal, &[(0.0045, 0.0), (0.0045, 0.0012), (0.0035, 0.0020), (0.0, 0.0020)], 12, Affine3A::IDENTITY), local(&f, s * (q + 0.006), 0.0056, t * (q + 0.006))));
        }
    }
    // Brightness and contrast knobs on the right side.
    for z in [0.02f32, 0.32] { knob(m, tub, local(&f, size * 0.5 + rim * 0.5, 0.006, size * z), 0.0105, 0.015); }
}

/// A fluted knob with an index mark.
fn knob(m: &Paints, tub: &mut Vec<Primitive>, f: Affine3A, r: f32, h: f32) {
    tub.push(lathe(m.rubber, &[(r * 1.18, 0.0), (r * 1.18, h * 0.18), (r, h * 0.26), (r * 0.92, h * 0.90), (r * 0.80, h), (0.0, h)], 24, f));
    for k in 0..12 {
        let (s, c) = (k as f32 / 12.0 * std::f32::consts::TAU).sin_cos();
        tub.push(rod(m.rubber, f.transform_point3(v(c * r, h * 0.2, s * r)), f.transform_point3(v(c * r * 0.95, h * 0.88, s * r)), r * 0.12));
    }
    tub.push(rbox(m.metal, f * at(v(0.0, h, -r * 0.4)), v(r * 0.16, 0.0008, r * 0.7), 0.0003, 1));
}

/// The pilot's up-front display and standby instruments.
fn instruments(scene: &mut Scene, press: &mut Press, m: &Paints, glass: &Glass, tub: &mut Vec<Primitive>, f: &Affine3A) {
    let (w, h) = (0.300, 0.057);
    let g = local(f, 0.0, 0.012, -0.170);
    tub.push(rbox(m.panel, g * at(v(0.0, -0.010, 0.0)), v(w + 0.030, 0.026, h + 0.014), 0.005, 3));
    tub.push(plate(glass.aux, g * at(v(0.0, 0.0035, 0.0)), w, h, UFD));
    for s in [-1.0f32, 1.0] { tub.push(rbox(m.rubber, g * at(v(0.0, 0.005, s * (h * 0.5 + 0.002))), v(w + 0.008, 0.008, 0.004), 0.0015, 1)); }
    // Attitude above, airspeed below, on the right.
    for (z, uv) in [(-0.128, STANDBY), (-0.022, SPEEDO)] {
        let g = local(f, 0.325, 0.0, z);
        let r = 0.040;
        tub.push(rbox(m.rubber, g * at(v(0.0, 0.003, 0.0)), v(0.094, 0.008, 0.094), 0.003, 2));
        tub.push(lathe(m.trim, &[(r + 0.005, 0.006), (r + 0.004, 0.013), (r + 0.001, 0.014), (r - 0.001, 0.009)], 40, g));
        // The dial: a disc showing its part of the shared screen.
        let (cu, cv, ru, rv) = ((uv[0] + uv[2]) * 0.5, (uv[1] + uv[3]) * 0.5, (uv[2] - uv[0]) * 0.5, (uv[3] - uv[1]) * 0.5);
        let mut dial = Primitive { material: glass.aux, ..Default::default() };
        let mut point = |x: f32, z: f32| dial.vertices.push(render::cluster::Vertex { pos: [x * r, 0.0092, z * r], normal: [0.0, 1.0, 0.0], uv: [cu + x * ru, cv + z * rv] });
        point(0.0, 0.0);
        for k in 0..=40 { let (s, c) = (k as f32 / 40.0 * std::f32::consts::TAU).sin_cos(); point(c, s); }
        for k in 0..40 { dial.indices.extend([0, k + 1, k + 2]); }
        tub.push(place(dial.along_normals(), g));
        for (x, z) in [(-0.040, -0.040), (0.040, -0.040), (-0.040, 0.040), (0.040, 0.040)] {
            tub.push(place(rivet(m.metal, Affine3A::IDENTITY, 0.0035), g * at(v(x, 0.007, z))));
        }
    }
    let art = press.plate(scene, 0.092, 0.062, |c| {
        c.ground(FACE);
        c.frame(0.0, 0.0, 0.086, 0.056, 0.003, 0.0008, WHITE * 0.55);
        for (k, line) in ["VNE  197 KT", "NR  96-104 %", "TQ  MAX 110 %", "TGT MAX 870 C"].iter().enumerate() {
            c.text(line, -0.037, -0.0185 + k as f32 * 0.0123, 0.0066, Align::Left, if k == 0 { AMBER } else { WHITE });
        }
    });
    tub.push(plate(art.material, local(f, 0.325, 0.0012, 0.075), 0.092, 0.062, art.uv));
    let art = press.plate(scene, 0.092, 0.062, |c| {
        c.ground(FACE);
        c.fitted("RW-64", 0.0, -0.012, 0.016, 0.08, WHITE);
        c.fitted("TAIL 04 117", 0.0, 0.012, 0.0085, 0.08, WHITE * 0.8);
    });
    tub.push(plate(art.material, local(f, -0.325, 0.0012, 0.075), 0.092, 0.062, art.uv));
}

/// The paper checklist's sheet on its board: width, height and where on its
/// texture layer it is drawn (three quarters as wide as high).
pub fn sheet(p: &Panel) -> (Affine3A, f32, f32, [f32; 4]) {
    let [w, h, _] = p.size;
    (local(&panel_front(p), 0.0, 0.0010, 0.006), w - 0.014, h - 0.026, [0.0, 0.0, 0.75, 1.0])
}

/// A clipboard with a spring clip, on a short clamped arm.
fn clipboard(m: &Paints, tub: &mut Vec<Primitive>, p: &Panel) {
    let f = panel_front(p);
    let [w, h, d] = p.size;
    tub.push(rbox(m.panel, local(&f, 0.0, -d * 0.5, 0.0), v(w, d, h), 0.0018, 2));
    let top = -h * 0.5 + 0.012;
    tub.push(rbox(m.metal, local(&f, 0.0, 0.0030, top), v(w * 0.46, 0.005, 0.020), 0.0020, 2));
    tub.push(rod(m.metal, f.transform_point3(v(-w * 0.20, 0.0062, top - 0.004)), f.transform_point3(v(w * 0.20, 0.0062, top - 0.004)), 0.0030));
    // The arm: from the middle of the back down to the console beside it.
    let back = f.transform_point3(v(0.0, -d, 0.02));
    let foot = back + v(0.085, -0.10, 0.0);
    tub.push(tube(m.metal, &curve(&[back, back - f.transform_vector3(Vec3::Y) * 0.035, foot + Vec3::Y * 0.04, foot], 8), 0.0060, 10));
}

/// The gunner's sight display: a deep hooded housing with keys below the
/// glass and an arm to a handgrip either side.
fn tedac(scene: &mut Scene, press: &mut Press, m: &Paints, tub: &mut Vec<Primitive>, p: &Panel) {
    let f = panel_front(p);
    let [w, h, d] = p.size;
    let [gw, gh] = TEDAC_GLASS;
    let up = -0.018;
    tub.push(rbox(m.panel, local(&f, 0.0, -d * 0.5 - 0.004, 0.0), v(w, d, h), 0.016, 4));
    tub.push(rbox(m.shell, local(&f, 0.0, -d - 0.05, 0.02), v(w * 0.62, 0.14, h * 0.66), 0.02, 3));
    // Bezel round the glass.
    for s in [-1.0f32, 1.0] {
        let rx = (w - gw) * 0.5;
        tub.push(rbox(m.panel, local(&f, s * (gw + rx) * 0.5, 0.0, 0.0), v(rx, 0.016, h - 0.006), 0.006, 3));
    }
    let (above, below) = (h * 0.5 + up - gh * 0.5, h * 0.5 - up - gh * 0.5);
    tub.push(rbox(m.panel, local(&f, 0.0, 0.0, up - (gh + above) * 0.5), v(w - 0.01, 0.016, above), 0.006, 3));
    tub.push(rbox(m.panel, local(&f, 0.0, 0.0, up + (gh + below) * 0.5), v(w - 0.01, 0.016, below), 0.006, 3));
    // A hood that keeps the sun off the glass.
    tub.push(rbox(m.rubber, local(&f, 0.0, 0.028, up - gh * 0.5 - 0.012) * Affine3A::from_quat(Quat::from_rotation_x(-0.16)), v(gw + 0.036, 0.060, 0.006), 0.0025, 2));
    for s in [-1.0f32, 1.0] { tub.push(rbox(m.rubber, local(&f, s * (gw * 0.5 + 0.014), 0.018, up - 0.018), v(0.006, 0.036, gh * 0.72), 0.0025, 2)); }
    // Side knobs, screws, name plate.
    for s in [-1.0f32, 1.0] {
        for z in [-0.045f32, 0.0] { knob(m, tub, local(&f, s * (gw * 0.5 + 0.027), 0.008, z), 0.009, 0.013); }
        for z in [-1.0f32, 1.0] { tub.push(place(rivet(m.metal, Affine3A::IDENTITY, 0.005), local(&f, s * (w * 0.5 - 0.012), 0.008, z * (h * 0.5 - 0.014)))); }
    }
    let art = press.plate(scene, 0.15, 0.013, |c| { c.ground(FACE * 0.8); c.fitted("TADS / PNVS  SIGHT DISPLAY", 0.0, 0.0, 0.0062, 0.14, WHITE); });
    tub.push(plate(art.material, local(&f, 0.0, 0.0084, h * 0.5 - 0.0095), 0.15, 0.013, art.uv));
    // The handgrips, both alike; the right one is the switch.
    for s in [-1.0f32, 1.0] {
        let root = f.transform_point3(v(s * w * 0.5, -0.05, 0.045));
        let grip = Vec3::from(p.at) + v(s * 0.180, -0.115, 0.10);
        tub.push(tube(m.panel, &curve(&[root - Vec3::X * s * 0.02, root + Vec3::X * s * 0.03, grip - Vec3::Y * 0.095 - Vec3::Z * 0.03, grip - Vec3::Y * 0.090, grip - Vec3::Y * 0.060], 8), 0.017, 14));
        tub.extend(grip_head(m, s).into_iter().map(|q| place(q, turned(Quat::from_rotation_x(-0.18), grip))));
    }
}

/// A moulded pistol grip centred on the hand, `side` where the thumb is:
/// a waisted handle, a broad head with a hat switch and buttons, a trigger.
pub fn grip_head(m: &Paints, side: f32) -> Vec<Primitive> {
    let mut out = vec![loft(m.rubber, &[
        ring(0.0, -0.072, 0.004, 0.024, 0.030, 2.4), ring(0.0, -0.064, 0.004, 0.026, 0.032, 2.4), ring(0.0, -0.050, 0.003, 0.019, 0.026, 2.4),
        ring(0.0, -0.028, 0.004, 0.0175, 0.0245, 2.5), ring(0.0, -0.004, 0.001, 0.0185, 0.0235, 2.5), ring(0.0, 0.018, -0.003, 0.0195, 0.025, 2.6),
        ring(0.0, 0.034, -0.006, 0.027, 0.030, 3.0), ring(0.0, 0.046, -0.006, 0.030, 0.032, 3.2), ring(0.0, 0.056, -0.004, 0.028, 0.029, 3.2), ring(0.0, 0.061, -0.003, 0.021, 0.022, 3.0),
    ], 28, Affine3A::IDENTITY)];
    // Finger grooves in front.
    for k in 0..3 { out.push(tube(m.rubber, &curve(&[v(-0.013, -0.040 + k as f32 * 0.020, -0.014), v(0.0, -0.040 + k as f32 * 0.020, -0.0235), v(0.013, -0.040 + k as f32 * 0.020, -0.014)], 5), 0.0035, 7)); }
    let crown = v(0.0, 0.059, -0.002);
    let turned_part = |material: u32, profile: &[(f32, f32)], c: Vec3| lathe(material, profile, 18, turned(Quat::from_rotation_x(0.22), c));
    out.push(turned_part(m.metal, &[(0.0085, 0.0), (0.0085, 0.002), (0.0035, 0.003), (0.0035, 0.007), (0.0075, 0.010), (0.0070, 0.013), (0.0, 0.0125)], crown + v(side * 0.009, 0.0, -0.005)));
    out.push(turned_part(m.red, &[(0.0055, 0.0), (0.0055, 0.005), (0.0045, 0.006), (0.0, 0.006)], crown + v(-side * 0.012, 0.0, -0.009)));
    out.push(turned_part(m.trim, &[(0.0050, 0.0), (0.0050, 0.004), (0.0, 0.0048)], crown + v(-side * 0.010, 0.0, 0.010)));
    // Trigger and its guard.
    out.push(tube(m.metal, &curve(&[v(0.0, 0.030, -0.034), v(0.0, 0.018, -0.040), v(0.0, 0.006, -0.036)], 5), 0.0042, 8));
    out.push(tube(m.rubber, &curve(&[v(0.0, 0.036, -0.034), v(0.0, 0.020, -0.056), v(0.0, -0.002, -0.044), v(0.0, -0.006, -0.022)], 7), 0.0030, 8));
    out
}

/// What stays put under a switch.
fn fixed_part(scene: &mut Scene, press: &mut Press, m: &Paints, tub: &mut Vec<Primitive>, sw: &Switch, on_plate: bool) {
    let f = face(Vec3::from(sw.at), Vec3::from(sw.face));
    let up = if on_plate { 0.0055 } else { 0.0 };
    match sw.kind {
        Kind::Toggle | Kind::Guarded => {
            if !on_plate {
                // Its own little block with a label.
                tub.push(rbox(m.panel, local(&f, 0.0, -0.020, 0.0), v(0.118, 0.040, 0.034), 0.004, 3));
                let art = press.plate(scene, 0.112, 0.029, |c| {
                    c.ground(FACE);
                    let (a, b) = sw.label.split_once(' ').unwrap_or((&sw.label, ""));
                    c.text(a, -0.018, 0.0, 0.0075, Align::Right, WHITE);
                    c.text(b, 0.018, 0.0, 0.0075, Align::Left, WHITE);
                });
                tub.push(plate(art.material, local(&f, 0.0, 0.0006, 0.0), 0.112, 0.029, art.uv));
            }
            // Hex nut, washer and bushing.
            tub.push(lathe(m.metal, &[(0.0115, up), (0.0115, up + 0.0012), (0.0, up + 0.0012)], 24, f));
            tub.push(lathe(m.metal, &[(0.0088, up + 0.001), (0.0088, up + 0.0045), (0.0075, up + 0.0052), (0.0, up + 0.0052)], 6, f));
            tub.push(lathe(m.metal, &[(0.0058, up), (0.0058, up + 0.0085), (0.0040, up + 0.0100), (0.0, up + 0.0090)], 18, f));
        }
        Kind::Button => {
            let w = 0.040;
            for s in [-1.0f32, 1.0] {
                tub.push(rbox(m.rubber, local(&f, s * w * 0.5, up + 0.002, 0.0), v(0.004, 0.012, w + 0.004), 0.0015, 2));
                tub.push(rbox(m.rubber, local(&f, 0.0, up + 0.002, s * w * 0.5), v(w + 0.004, 0.012, 0.004), 0.0015, 2));
            }
        }
        Kind::Key => {
            for s in [-1.0f32, 1.0] { tub.push(rbox(m.trim, local(&f, 0.0, 0.0008, s * 0.0118), v(0.024, 0.006, 0.0020), 0.0008, 1)); }
        }
        Kind::Lever | Kind::Grip => {}
    }
}

/// The part of a switch that moves, in the switch's own frame (+Y out of
/// the panel, +Z towards the reader), and how it looks lit.
fn moving_part(scene: &mut Scene, press: &mut Press, m: &Paints, sw: &Switch) -> (Vec<Primitive>, Option<Vec<Primitive>>) {
    match sw.kind {
        Kind::Toggle | Kind::Guarded => {
            // A bat handle.
            (vec![lathe(m.metal, &[(0.0026, 0.004), (0.0030, 0.012), (0.0050, 0.026), (0.0052, 0.030), (0.0040, 0.034), (0.0, 0.0355)], 18, Affine3A::IDENTITY)], None)
        }
        Kind::Button => {
            let (w, t) = (0.0355, 0.0085);
            let cap = |art: u32, uv: [f32; 4]| vec![rbox(m.rubber, at(v(0.0, t * 0.5, 0.0)), v(w, t, w), 0.002, 2), plate(art, at(v(0.0, t + 0.0004, 0.0)), w - 0.003, w - 0.003, uv)];
            let caution = sw.id == "master_caution";
            let ink = if caution { AMBER } else { Vec3::new(0.35, 0.90, 0.42) };
            let mut print = |lit: bool| -> Printed {
                press.plate(scene, w - 0.003, w - 0.003, |c| {
                    c.ground(if lit { ink } else { Vec3::splat(0.045) });
                    let colour = if lit { Vec3::splat(0.02) } else { ink * 0.75 };
                    let lines: Vec<&str> = sw.label.split(' ').collect();
                    for (k, l) in lines.iter().enumerate() {
                        c.fitted(l, 0.0, (k as f32 - (lines.len() as f32 - 1.0) * 0.5) * 0.0105, 0.0078, 0.028, colour);
                    }
                })
            };
            let (off, on) = (print(false), print(true));
            (cap(off.material, off.uv), Some(cap(on.glow, on.uv)))
        }
        Kind::Key => {
            let (w, h) = (0.0235, 0.0165);
            let mut print = |lit: bool| press.plate(scene, w - 0.003, h - 0.003, |c| {
                c.ground(Vec3::splat(0.05));
                c.fitted(&sw.label, 0.0, 0.0, if sw.label.len() == 1 { 0.0085 } else { 0.0056 }, 0.0185, if lit { Vec3::new(0.35, 1.0, 0.45) } else { WHITE });
            });
            let (off, on) = (print(false), print(true));
            let cap = |art: Printed| vec![rbox(m.rubber, at(v(0.0, 0.0035, 0.0)), v(w, 0.009, h), 0.0025, 3), plate(art.material, at(v(0.0, 0.0083, 0.0)), w - 0.0045, h - 0.0045, art.uv)];
            (cap(off), Some(cap(on)))
        }
        Kind::Lever => {
            // The grip sits at the origin on an arm from the quadrant's axle.
            let mut out = vec![
                bar(m.metal, v(0.0, -LEVER, 0.0), v(0.0, -0.016, 0.0), 0.007, 0.013, Vec3::Z),
                loft(if sw.id == "lever1" { m.rubber } else { m.trim }, &[ring(0.0, -0.022, 0.0, 0.011, 0.013, 3.0), ring(0.0, -0.016, 0.0, 0.015, 0.017, 3.0), ring(0.0, 0.0, 0.0, 0.0165, 0.018, 3.2), ring(0.0, 0.015, 0.0, 0.0155, 0.017, 3.0), ring(0.0, 0.021, 0.0, 0.011, 0.012, 2.6)], 24, Affine3A::IDENTITY),
            ];
            let art = press.plate(scene, 0.018, 0.018, |c| { c.ground(RED); c.text(&sw.label[sw.label.len() - 1..], 0.0, 0.0, 0.012, Align::Centre, WHITE); });
            out.push(plate(art.material, at(v(0.0, 0.0213, 0.0)), 0.016, 0.016, art.uv));
            (out, None)
        }
        Kind::Grip => (Vec::new(), None),
    }
}

/// From a power lever's grip down to its axle.
pub const LEVER: f32 = 0.125;

/// The red cover over a guarded switch, hinged at the origin (its far
/// edge), open at the near end.
pub fn guard(m: &Paints) -> Vec<Primitive> {
    let (w, l, h) = (0.030, 0.050, 0.036);
    let mut out = vec![rbox(m.red, at(v(0.0, h, l * 0.5)), v(w, 0.003, l), 0.0013, 2), rbox(m.red, at(v(0.0, h * 0.5, l)), v(w, h, 0.003), 0.0013, 2)];
    for s in [-1.0f32, 1.0] { out.push(rbox(m.red, at(v(s * (w * 0.5 - 0.0015), h * 0.5 + 0.004, l * 0.5)), v(0.003, h - 0.006, l), 0.0013, 2)); }
    out.push(rod(m.metal, v(-w * 0.6, 0.008, 0.0), v(w * 0.6, 0.008, 0.0), 0.003));
    out
}

/// A cyclic: `length` from its foot to the hand, with a boot at the floor.
pub fn cyclic(m: &Paints, length: f32) -> Vec<Primitive> {
    let mut out: Vec<Primitive> = grip_head(m, -1.0).into_iter().map(|q| place(q, turned(Quat::from_rotation_x(-0.12), v(0.0, length, 0.0)))).collect();
    // Centre sticks sweep forward under the panel, side-sticks stand straight.
    let bend = if length > 0.2 { -0.05 } else { 0.0 };
    out.push(tube(m.panel, &curve(&[v(0.0, 0.0, 0.0), v(0.0, length * 0.35, bend * 0.8), v(0.0, length * 0.7, bend), v(0.0, length - 0.065, 0.004)], 8), if length > 0.2 { 0.0135 } else { 0.017 }, 16));
    let r = if length > 0.2 { 0.065 } else { 0.042 };
    let folds: Vec<(f32, f32)> = (0..=8).map(|k| { let t = k as f32 / 8.0; (r * (1.0 - 0.68 * t) + if k % 2 == 1 { 0.006 } else { 0.0 }, t * r * 0.9 - 0.01) }).collect();
    out.push(lathe(m.rubber, &folds, 24, Affine3A::IDENTITY));
    out
}

/// A collective: the arm runs forward (-Z) from its pivot at the origin.
pub fn collective(m: &Paints) -> Vec<Primitive> {
    let l = 0.46;
    let mut out = vec![
        rod(m.panel, v(0.0, 0.0, 0.0), v(0.0, 0.0, -l * 0.62), 0.0125),
        loft(m.rubber, &[ring(0.0, 0.0, 0.0, 0.016, 0.016, 2.0), ring(0.0, 0.012, 0.0, 0.0185, 0.0185, 2.0), ring(0.0, 0.07, 0.0, 0.0175, 0.0185, 2.0), ring(0.0, 0.13, 0.0, 0.0185, 0.0190, 2.0), ring(0.0, 0.140, 0.0, 0.016, 0.016, 2.0)], 24, turned(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2), v(0.0, 0.0, -l * 0.60))),
        rbox(m.panel, turned(Quat::from_rotation_x(0.30), v(0.0, 0.012, -l - 0.005)), v(0.062, 0.044, 0.070), 0.012, 4),
        lathe(m.rubber, &[(0.055, -0.02), (0.050, 0.0), (0.040, 0.012), (0.020, 0.022), (0.0, 0.022)], 20, Affine3A::IDENTITY),
    ];
    let head = turned(Quat::from_rotation_x(0.30), v(0.0, 0.012, -l - 0.005));
    for (x, z, mat) in [(-0.016, -0.016, m.metal), (0.016, -0.016, m.red), (-0.016, 0.014, m.trim), (0.016, 0.014, m.yellow)] {
        out.push(lathe(mat, &[(0.0062, 0.0), (0.0062, 0.005), (0.0050, 0.0062), (0.0, 0.0062)], 14, head * at(v(x, 0.0215, z))));
    }
    out
}

/// One pedal with its arm.
pub fn pedal(m: &Paints) -> Vec<Primitive> {
    let mut out = vec![rbox(m.metal, turned(Quat::from_rotation_x(0.45), Vec3::ZERO), v(0.10, 0.012, 0.155) , 0.004, 2)];
    out[0] = rbox(m.trim, turned(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2 - 0.35), Vec3::ZERO), v(0.10, 0.012, 0.155), 0.004, 2);
    let f = turned(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2 - 0.35), Vec3::ZERO);
    for k in 0..6 { out.push(rbox(m.rubber, f * at(v(0.0, 0.008, -0.060 + k as f32 * 0.024)), v(0.092, 0.006, 0.010), 0.002, 2)); }
    out.push(rod(m.metal, v(0.0, -0.05, -0.01), v(0.0, -0.13, -0.10), 0.010));
    out
}
