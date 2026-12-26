//! The people and the enemy: a crew member in helmet and flight suit, the
//! gloved hand of a player in a headset, the objective's lorries and guns.
use crate::kit::*;
use glam::{Affine3A, Quat, Vec3};
use render::primitives::Primitive;

fn v(x: f32, y: f32, z: f32) -> Vec3 { Vec3::new(x, y, z) }

/// The crew's materials.
#[derive(Clone, Copy)]
pub struct Kit { pub suit: u32, pub vest: u32, pub glove: u32, pub helmet: u32, pub visor: u32, pub rubber: u32, pub skin: u32, pub tape: u32 }

/// A limb of circular sections through `pts` with the radii `r`.
fn limb(material: u32, pts: &[Vec3], r: &[f32]) -> Primitive {
    let path = curve(pts, 8);
    let mut p = tube(material, &path, 1.0, 14);
    // `tube` gives one radius; scale each ring about its centre.
    for (i, ring) in p.vertices.chunks_mut(15).enumerate() {
        let t = i as f32 / (path.len() - 1) as f32 * (r.len() - 1) as f32;
        let k = (t as usize).min(r.len() - 2);
        let rad = r[k] + (r[k + 1] - r[k]) * (t - k as f32);
        for q in ring { q.pos = (path[i] + (Vec3::from(q.pos) - path[i]) * rad).to_array(); }
    }
    p
}

/// A seated crew member without the head, in the seat's frame (the eye at
/// the origin); the hands rest at `left` and `right`.
pub fn crew_body(m: &Kit, left: Vec3, right: Vec3) -> Vec<Primitive> {
    let mut out = vec![
        loft(m.suit, &[ring(0.0, -0.80, 0.13, 0.17, 0.13, 2.6), ring(0.0, -0.70, 0.14, 0.18, 0.13, 2.6), ring(0.0, -0.50, 0.15, 0.17, 0.12, 2.5), ring(0.0, -0.34, 0.15, 0.20, 0.125, 2.5),
            ring(0.0, -0.24, 0.15, 0.195, 0.11, 2.3), ring(0.0, -0.18, 0.14, 0.12, 0.085, 2.1), ring(0.0, -0.13, 0.12, 0.062, 0.062, 2.0), ring(0.0, -0.06, 0.09, 0.058, 0.060, 2.0)], 28, Affine3A::IDENTITY),
        // The survival vest over it.
        loft(m.vest, &[ring(0.0, -0.66, 0.135, 0.186, 0.142, 2.8), ring(0.0, -0.50, 0.145, 0.182, 0.140, 2.8), ring(0.0, -0.34, 0.145, 0.196, 0.146, 2.8), ring(0.0, -0.27, 0.145, 0.160, 0.128, 2.6)], 28, Affine3A::IDENTITY),
    ];
    for s in [-1.0f32, 1.0] {
        let hand = if s < 0.0 { left } else { right };
        let shoulder = v(s * 0.185, -0.255, 0.15);
        let elbow = shoulder.lerp(hand, 0.5) + v(s * 0.075, -0.115, 0.05);
        out.push(limb(m.suit, &[shoulder - Vec3::X * s * 0.05, shoulder, elbow, hand - (hand - elbow).normalize() * 0.05], &[0.060, 0.070, 0.050, 0.036]));
        out.push(limb(m.glove, &[hand - (hand - elbow).normalize() * 0.075, hand - (hand - elbow).normalize() * 0.03, hand + v(0.0, 0.0, -0.012)], &[0.040, 0.038, 0.034]));
        out.push(loft(m.glove, &[ring(0.0, -0.045, 0.0, 0.026, 0.032, 2.6), ring(0.0, 0.0, 0.0, 0.033, 0.040, 2.8), ring(0.0, 0.040, 0.0, 0.028, 0.034, 2.6)], 16, at(hand)));
        out.push(limb(m.suit, &[v(s * 0.09, -0.76, 0.10), v(s * 0.13, -0.70, -0.12), v(s * 0.15, -0.69, -0.36), v(s * 0.15, -0.84, -0.52), v(s * 0.15, -0.99, -0.62)], &[0.085, 0.088, 0.072, 0.060, 0.050]));
        out.push(rbox(m.rubber, at(v(s * 0.15, -1.03, -0.68)), v(0.095, 0.085, 0.26), 0.032, 4));
        // Vest pouches.
        out.push(rbox(m.vest, at(v(s * 0.10, -0.44, -0.012)), v(0.105, 0.125, 0.045), 0.014, 3));
        out.push(rbox(m.vest, at(v(s * 0.095, -0.585, -0.010)), v(0.115, 0.095, 0.050), 0.014, 3));
    }
    out
}

/// The helmeted head, turning about the origin (the neck's top is below).
pub fn crew_head(m: &Kit) -> Vec<Primitive> {
    let c = v(0.0, 0.02, 0.06);
    // Shell, lower at the back and over the ears.
    let shell = [ring(0.0, -0.105, 0.030, 0.105, 0.085, 2.4), ring(0.0, -0.09, 0.026, 0.123, 0.104, 2.4), ring(0.0, -0.05, 0.018, 0.133, 0.126, 2.4), ring(0.0, 0.0, 0.005, 0.135, 0.142, 2.3),
        ring(0.0, 0.05, 0.0, 0.128, 0.142, 2.2), ring(0.0, 0.09, 0.0, 0.108, 0.124, 2.1), ring(0.0, 0.118, 0.003, 0.075, 0.090, 2.0), ring(0.0, 0.132, 0.005, 0.034, 0.042, 2.0)];
    // What the crew member behind looks at all flight: the back of it.
    let back = |degrees: f32| (90.0 + degrees).to_radians();
    let on = |material: u32, from: f32, to: f32, y: [f32; 2], thick: f32| {
        let cells = [((to - from).abs() / 5.0).ceil() as u32 + 2, 6];
        place(patch(material, &shell, [back(from), back(to)], y, thick, cells), at(c))
    };
    let rim: Vec<Vec3> = (0..=28).map(|k| c + ring(0.0, -0.100, 0.028, 0.114, 0.096, 2.4).point(back(-95.0 + 190.0 * k as f32 / 28.0))).collect();
    let mut out = vec![
        loft(m.helmet, &shell, 36, at(c)),
        // The rolled rubber along its lower rim and the pad in the nape.
        tube(m.rubber, &rim, 0.0075, 10),
        on(m.vest, -48.0, 48.0, [-0.098, -0.066], 0.007),
        // The strap that holds the visor and its buckles, all the way round the back.
        on(m.vest, -78.0, 78.0, [-0.014, 0.010], 0.0028),
        on(m.rubber, -40.0, -33.0, [-0.018, 0.014], 0.006),
        on(m.rubber, 33.0, 40.0, [-0.018, 0.014], 0.006),
        // The night goggles' battery, a counterweight on its hook tape.
        on(m.vest, -23.0, 23.0, [0.018, 0.070], 0.002),
        rbox(m.rubber, turned(Quat::from_rotation_x(-0.14), c + v(0.0, 0.043, 0.150)), v(0.074, 0.036, 0.026), 0.006, 3),
        lathe(m.vest, &[(0.0105, 0.0), (0.0105, 0.006), (0.009, 0.008), (0.0, 0.008)], 16, turned(Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2), c + v(0.037, 0.043, 0.150))),
        tube(m.rubber, &curve(&[c + v(-0.034, 0.046, 0.152), c + v(-0.056, 0.060, 0.136), c + v(-0.070, 0.090, 0.090), c + v(-0.050, 0.118, 0.020)], 8), 0.003, 6),
        // Reflecting tape, so that a crew that came down is found.
        on(m.tape, -66.0, -46.0, [0.030, 0.056], 0.0012),
        on(m.tape, 46.0, 66.0, [0.030, 0.056], 0.0012),
        // The radio's cord, from under the left ear down the back.
        tube(m.rubber, &curve(&[c + v(-0.100, -0.082, 0.050), c + v(-0.094, -0.125, 0.086), c + v(-0.070, -0.175, 0.112), c + v(-0.062, -0.230, 0.120)], 8), 0.0052, 8),
        // Face and the dark visor in front of it.
        loft(m.skin, &[ring(0.0, -0.135, -0.055, 0.040, 0.035, 2.2), ring(0.0, -0.110, -0.058, 0.058, 0.055, 2.2), ring(0.0, -0.05, -0.060, 0.066, 0.066, 2.2)], 20, at(c)),
        loft(m.visor, &[ring(0.0, -0.062, -0.050, 0.094, 0.102, 2.3), ring(0.0, -0.050, -0.048, 0.106, 0.112, 2.3), ring(0.0, -0.010, -0.040, 0.116, 0.117, 2.3), ring(0.0, 0.040, -0.028, 0.114, 0.119, 2.3), ring(0.0, 0.050, -0.022, 0.102, 0.112, 2.3)], 32, at(c)),
        // The visor's cover over the brow and its centre track.
        loft(m.helmet, &[ring(0.0, 0.034, -0.024, 0.120, 0.125, 2.3), ring(0.0, 0.046, -0.022, 0.124, 0.127, 2.3), ring(0.0, 0.080, -0.012, 0.112, 0.122, 2.2), ring(0.0, 0.108, -0.004, 0.082, 0.098, 2.1)], 32, at(c)),
        tube(m.rubber, &curve(&[c + v(0.0, 0.052, -0.150), c + v(0.0, 0.100, -0.112), c + v(0.0, 0.128, 0.0), c + v(0.0, 0.106, 0.085)], 8), 0.009, 8),
        // The boom microphone.
        tube(m.rubber, &curve(&[c + v(-0.118, -0.070, -0.02), c + v(-0.100, -0.105, -0.085), c + v(-0.040, -0.112, -0.128), c + v(-0.012, -0.108, -0.130)], 8), 0.0045, 8),
        // The monocle on its arm at the right eye.
        rod(m.rubber, c + v(0.112, -0.055, -0.045), c + v(0.090, -0.045, -0.150), 0.011),
        rbox(m.visor, turned(Quat::from_rotation_y(0.25), c + v(0.052, -0.038, -0.168)), v(0.046, 0.040, 0.005), 0.002, 1),
        rod(m.rubber, c + v(0.090, -0.045, -0.150), c + v(0.050, -0.040, -0.164), 0.0065),
    ];
    for s in [-1.0f32, 1.0] {
        out.push(lathe(m.helmet, &[(0.046, 0.0), (0.044, 0.012), (0.034, 0.018), (0.0, 0.019)], 24, turned(Quat::from_rotation_arc(Vec3::Y, Vec3::X * s), c + v(s * 0.122, -0.045, 0.012))));
    }
    out
}

/// A glove pointing along -Z with its fingertip at the origin, `side` 1 for
/// the right hand and -1 for the left.
pub fn glove(m: &Kit, side: f32) -> Vec<Primitive> {
    let v = |x: f32, y: f32, z: f32| v(side * x, y, z);
    let knuckle = v(-0.006, -0.012, 0.088);
    let mut out = vec![
        limb(m.glove, &[v(0.0, 0.0, 0.006), v(0.0, 0.001, 0.030), v(-0.002, -0.003, 0.060), knuckle], &[0.0066, 0.0085, 0.0098, 0.0115]),
        loft(m.glove, &[ring(0.0, 0.0, 0.0, 0.030, 0.012, 2.6), ring(0.0, 0.020, 0.0, 0.040, 0.0165, 2.8), ring(0.0, 0.055, 0.002, 0.040, 0.019, 2.8), ring(0.0, 0.090, 0.002, 0.030, 0.021, 2.4), ring(0.0, 0.105, 0.002, 0.028, 0.022, 2.2)], 24,
            turned(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), v(0.020, -0.018, 0.075))),
        // The cuff and a bit of sleeve.
        loft(m.suit, &[ring(0.0, 0.0, 0.0, 0.033, 0.028, 2.0), ring(0.0, 0.02, 0.0, 0.040, 0.036, 2.0), ring(0.0, 0.13, 0.004, 0.047, 0.044, 2.0), ring(0.0, 0.14, 0.004, 0.036, 0.034, 2.0)], 22,
            turned(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), v(0.020, -0.022, 0.172))),
        rbox(m.vest, at(v(0.020, 0.0035, 0.165)), v(0.050, 0.006, 0.020), 0.002, 2),
        // The thumb lies along the side.
        limb(m.glove, &[v(-0.016, -0.026, 0.125), v(-0.030, -0.030, 0.095), v(-0.024, -0.034, 0.062), v(-0.012, -0.036, 0.048)], &[0.014, 0.0135, 0.0110, 0.0085]),
    ];
    // Three curled fingers.
    for k in 0..3 {
        let x = 0.015 + k as f32 * 0.0185;
        let l = [1.0, 0.95, 0.82][k];
        out.push(limb(m.glove, &[v(x, -0.012, 0.088), v(x, -0.008, 0.088 - 0.036 * l), v(x - 0.001, -0.030, 0.088 - 0.046 * l), v(x - 0.003, -0.046, 0.088 - 0.022 * l), v(x - 0.004, -0.040, 0.088)], &[0.0115, 0.0105, 0.0098, 0.0092, 0.0080]));
    }
    out
}

/// A gloved hand closed round an upright handle at the origin, `side` 1 for
/// the right hand; the sleeve runs along `arm` from the wrist.
pub fn fist(m: &Kit, side: f32, arm: [Vec3; 3]) -> Vec<Primitive> {
    let s = side;
    let mut out = vec![
        // The palm against the handle's side, and the ball of the thumb.
        loft(m.glove, &[ring(s * 0.030, -0.050, 0.016, 0.012, 0.020, 2.4), ring(s * 0.032, -0.036, 0.014, 0.017, 0.030, 2.6), ring(s * 0.032, 0.0, 0.012, 0.018, 0.034, 2.7), ring(s * 0.030, 0.032, 0.012, 0.017, 0.032, 2.6), ring(s * 0.028, 0.044, 0.014, 0.011, 0.022, 2.4)], 22, Affine3A::IDENTITY),
        limb(m.glove, &[v(s * 0.030, 0.004, 0.034), v(s * 0.014, 0.030, 0.040), v(s * -0.010, 0.044, 0.032), v(s * -0.026, 0.050, 0.012)], &[0.0165, 0.0145, 0.0118, 0.0088]),
        limb(m.glove, &[v(s * 0.031, -0.006, 0.026), arm[0], arm[0].lerp(arm[1], 0.4)], &[0.027, 0.027, 0.029]),
        limb(m.suit, &[arm[0].lerp(arm[1], 0.22), arm[1], arm[2]], &[0.036, 0.043, 0.047]),
    ];
    for k in 0..4 {
        let y = 0.029 - k as f32 * 0.0205;
        let l = [0.96, 1.0, 0.97, 0.86][k];
        out.push(limb(m.glove, &[v(s * 0.038, y, 0.000), v(s * 0.032, y, -0.026 * l), v(s * 0.004, y - 0.001, -0.037 * l), v(s * -0.024 * l, y - 0.002, -0.022), v(s * -0.027 * l, y - 0.002, 0.004)], &[0.0118, 0.0120, 0.0112, 0.0104, 0.0086]));
    }
    out
}

/// What a vehicle is painted with; the thermal sight's copy has the same
/// shape with glowing materials: engine and tyres hot, canvas cool.
#[derive(Clone, Copy)]
pub struct Livery { pub body: u32, pub canvas: u32, pub glass: u32, pub tyre: u32, pub metal: u32, pub engine: u32 }

impl Livery {
    pub fn materials(&self) -> [u32; 6] { [self.body, self.canvas, self.glass, self.tyre, self.metal, self.engine] }
}

fn wheel(m: &Livery, out: &mut Vec<Primitive>, c: Vec3, r: f32, w: f32) {
    let side = c.x.signum();
    let xf = turned(Quat::from_rotation_arc(Vec3::Y, Vec3::X * side), c - Vec3::X * side * w * 0.5);
    out.push(lathe(m.tyre, &[(r * 0.55, 0.0), (r * 0.92, 0.0), (r, w * 0.18), (r, w * 0.82), (r * 0.92, w), (r * 0.60, w), (r * 0.56, w * 0.85)], 24, xf));
    out.push(lathe(m.body, &[(r * 0.57, w * 0.80), (r * 0.45, w * 0.70), (r * 0.25, w * 0.72), (r * 0.20, w * 0.95), (0.0, w * 0.97)], 18, xf));
    // Tread blocks.
    for k in 0..18 {
        out.push(rbox(m.tyre, at(c) * turned(Quat::from_rotation_x(k as f32 / 18.0 * std::f32::consts::TAU), Vec3::ZERO) * at(v(if k % 2 == 0 { w * 0.2 } else { -w * 0.2 }, r, 0.0)), v(w * 0.5, 0.045, 0.09), 0.01, 1));
    }
}

/// The parts a vehicle comes apart in; the first is what stays standing.
pub const TRUCK_PARTS: usize = 13;
pub const GUN_PARTS: usize = 8;

/// Primitives, each in the part it belongs to.
struct Parts { all: Vec<Vec<Primitive>>, into: usize }
impl Parts {
    fn new(n: usize) -> Self { Self { all: vec![Vec::new(); n], into: 0 } }
    /// What follows belongs to part `n`.
    fn part(&mut self, n: usize) -> &mut Self { self.into = n; self }
    fn push(&mut self, p: Primitive) { self.all[self.into].push(p); }
}

/// A six-wheeled army lorry, cab towards -Z, wheels on y = 0: the chassis
/// with its cab, bonnet, roof, canvas, both sides, tailgate, six wheels.
pub fn truck(m: &Livery) -> Vec<Vec<Primitive>> {
    let mut out = Parts::new(TRUCK_PARTS);
    for x in [-0.42f32, 0.42] { out.push(rbox(m.metal, at(v(x, 0.82, 0.1)), v(0.12, 0.20, 6.6), 0.02, 1)); }
    for (k, z) in [-2.35f32, 1.25, 2.45].into_iter().enumerate() {
        for (j, x) in [-0.98f32, 0.98].into_iter().enumerate() { wheel(m, &mut out.all[7 + k * 2 + j], v(x, 0.56, z), 0.56, 0.36); }
        out.push(rod(m.metal, v(-0.9, 0.56, z), v(0.9, 0.56, z), 0.09));
        out.push(lathe(m.metal, &[(0.0, -0.20), (0.17, -0.14), (0.20, 0.0), (0.17, 0.14), (0.0, 0.20)], 16, at(v(0.0, 0.56, z))));
    }
    // Bonnet, grille, wings, bumper, lamps.
    out.part(1);
    out.push(loft(m.engine, &[ring(0.0, 0.0, 0.0, 0.60, 0.38, 5.0), ring(0.0, 0.2, 0.0, 0.62, 0.42, 5.0), ring(0.0, 1.05, 0.0, 0.70, 0.46, 5.0)], 28, turned(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), v(0.0, 1.30, -3.32))));
    for k in 0..9 { out.push(rbox(m.metal, at(v(-0.44 + k as f32 * 0.11, 1.28, -3.34)), v(0.035, 0.52, 0.05), 0.01, 1)); }
    for s in [-1.0f32, 1.0] {
        out.push(rbox(m.body, at(v(s * 0.92, 1.20, -2.45)), v(0.50, 0.08, 1.35), 0.035, 1));
        out.push(rbox(m.body, turned(Quat::from_rotation_x(-0.95), v(s * 0.92, 1.04, -3.22)), v(0.50, 0.06, 0.45), 0.025, 1));
        out.push(lathe(m.glass, &[(0.13, 0.0), (0.13, 0.05), (0.0, 0.07)], 18, turned(Quat::from_rotation_arc(Vec3::Y, Vec3::NEG_Z), v(s * 0.82, 1.08, -3.42))));
        out.part(0);
        out.push(rbox(m.body, at(v(s * 1.0, 0.72, -1.40)), v(0.36, 0.06, 0.60), 0.02, 1));
        out.push(rbox(m.metal, at(v(s * 1.02, 0.78, 0.0)), v(0.40, 0.50, 0.85), 0.06, 1));
        // Mirrors.
        out.push(rod(m.metal, v(s * 1.06, 1.75, -2.12), v(s * 1.34, 1.95, -2.18), 0.016));
        out.push(rbox(m.metal, at(v(s * 1.36, 1.92, -2.18)), v(0.05, 0.34, 0.20), 0.02, 1));
        out.part(1);
    }
    out.push(rbox(m.metal, at(v(0.0, 0.72, -3.52)), v(2.25, 0.24, 0.14), 0.04, 1));
    // The cab with its split windscreen, doors and roof.
    out.part(0);
    out.push(rbox(m.body, at(v(0.0, 1.38, -1.52)), v(2.14, 0.98, 1.30), 0.08, 1));
    out.part(2);
    out.push(rbox(m.glass, turned(Quat::from_rotation_x(0.10), v(0.0, 2.10, -1.52)), v(1.94, 0.56, 1.14), 0.06, 1));
    out.push(rbox(m.body, at(v(0.0, 2.44, -1.48)), v(2.10, 0.13, 1.34), 0.055, 1));
    for (x, z) in [(-0.98f32, -2.10f32), (0.0, -2.12), (0.98, -2.10), (-0.99, -1.32), (0.99, -1.32), (-0.98, -0.92), (0.98, -0.92)] { out.push(rbox(m.body, at(v(x, 2.12, z)), v(0.085, 0.60, 0.085), 0.02, 1)); }
    out.part(0);
    out.push(tube(m.metal, &curve(&[v(1.02, 0.85, -0.80), v(1.12, 1.4, -0.72), v(1.12, 2.55, -0.72), v(1.12, 2.72, -0.62)], 6), 0.065, 12));
    // The bed: planked sides, bows under the canvas, tailgate.
    out.push(rbox(m.body, at(v(0.0, 1.10, 1.55)), v(2.34, 0.14, 4.35), 0.03, 1));
    for (j, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        out.part(4 + j);
        for k in 0..3 { out.push(rbox(m.body, at(v(s * 1.15, 1.28 + k as f32 * 0.20, 1.55)), v(0.05, 0.175, 4.32), 0.015, 1)); }
        for k in 0..6 { out.push(rbox(m.metal, at(v(s * 1.185, 1.48, -0.45 + k as f32 * 0.80)), v(0.05, 0.66, 0.07), 0.015, 1)); }
    }
    out.part(6);
    out.push(rbox(m.body, at(v(0.0, 1.48, 3.72)), v(2.30, 0.62, 0.06), 0.02, 1));
    // Canvas sagging between five bows.
    let bed: Vec<Ring> = (0..=24).map(|k| { let t = k as f32 / 24.0; let sag = 0.045 * (t * 5.0 * std::f32::consts::PI).sin().powi(2); ring(0.0, t * 4.22, 0.0, 1.17 - sag * 0.6, 0.72 - sag, 5.0) }).collect();
    out.part(3);
    out.push(loft(m.canvas, &bed, 36, turned(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), v(0.0, 2.28, -0.56))));
    out.part(6);
    out.push(lathe(m.tyre, &[(0.28, 0.0), (0.50, 0.0), (0.54, 0.07), (0.54, 0.24), (0.50, 0.32), (0.28, 0.32)], 20, turned(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2), v(0.0, 1.55, -0.55))));
    out.all
}

/// What the barrels of the anti-aircraft gun tip about, and where the gunner
/// on its turning platform has his feet.
pub const TRUNNION: Vec3 = Vec3::new(0.0, 1.66, -0.05);
pub const GUN_POST: Vec3 = Vec3::new(0.0, 0.50, 1.08);

/// A twin anti-aircraft gun, dug in, muzzles level towards -Z. The carriage
/// stands; the mount with its platform and both shields turn on it, and both
/// barrels tip as well; both wheels are off and lean on the sandbags.
pub fn gun(m: &Livery) -> Vec<Vec<Primitive>> {
    let mut out = Parts::new(GUN_PARTS);
    out.all[0] = vec![
        rbox(m.body, at(v(0.0, 0.20, 0.0)), v(1.05, 0.20, 1.5), 0.06, 3),
        lathe(m.body, &[(0.0, 0.0), (0.62, 0.0), (0.62, 0.08), (0.44, 0.16), (0.42, 0.20), (0.0, 0.20)], 28, at(v(0.0, 0.26, 0.0))),
    ];
    out.all[1] = vec![
        lathe(m.engine, &[(0.0, 0.0), (0.40, 0.0), (0.36, 0.16), (0.20, 0.30), (0.17, 0.80), (0.0, 0.80)], 24, at(v(0.0, 0.46, 0.0))),
        rbox(m.engine, at(v(0.0, 1.50, 0.12)), v(0.26, 0.50, 0.66), 0.05, 3),
        // The platform he stands on, and the arm that carries it round.
        rbox(m.metal, at(v(0.0, 0.47, 1.05)), v(0.95, 0.05, 0.80), 0.015, 1),
        bar(m.body, v(0.0, 0.52, 0.2), v(0.0, 0.42, 1.2), 0.20, 0.08, Vec3::Y),
        // Two handles behind the breech, and the ring he looks through.
        rod(m.metal, v(0.0, 1.62, 0.44), v(0.0, 1.70, 0.66), 0.028),
        rod(m.metal, v(-0.17, 1.72, 0.68), v(0.17, 1.72, 0.68), 0.020),
        rod(m.metal, v(0.0, 1.74, 0.10), v(0.0, 2.06, 0.02), 0.018),
        lathe(m.metal, &[(0.11, 0.0), (0.13, 0.0), (0.13, 0.02), (0.11, 0.02)], 20, turned(Quat::from_rotation_x(-1.4), v(0.0, 2.16, 0.0))),
    ];
    for (j, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        // A stepped barrel with a cooling jacket and flash hider, and its box of rounds.
        out.part(2 + j);
        out.push(lathe(m.metal, &[(0.0, 0.0), (0.085, 0.0), (0.085, 0.55), (0.055, 0.62), (0.048, 1.75), (0.042, 1.78), (0.042, 1.95), (0.075, 2.12), (0.060, 2.12), (0.0, 2.05)], 18,
            turned(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2), v(s * 0.24, 1.66, 0.12))));
        out.push(rbox(m.engine, at(v(s * 0.24, 1.66, 0.12)), v(0.20, 0.24, 0.72), 0.04, 2));
        out.push(rbox(m.body, at(v(s * 0.48, 1.66, 0.08)), v(0.26, 0.38, 0.46), 0.03, 1));
        out.part(4 + j);
        out.push(rbox(m.body, turned(Quat::from_rotation_y(s * 0.28) * Quat::from_rotation_x(0.12), v(s * 0.80, 1.52, -0.42)), v(0.62, 0.95, 0.03), 0.012, 1));
        out.push(bar(m.metal, v(s * 0.16, 1.40, 0.0), v(s * 0.72, 1.42, -0.38), 0.05, 0.05, Vec3::Y));
        let mut off = Vec::new();
        wheel(m, &mut off, v(0.42 * s, 0.0, 0.0), 0.42, 0.24);
        let lean = turned(Quat::from_rotation_y(0.75 * s) * Quat::from_rotation_z(-0.22 * s), v(s * 1.75, 0.41, 1.35));
        out.all[6 + j] = off.into_iter().map(|p| super::kit::place(p, lean * at(v(-0.42 * s, 0.0, 0.0)))).collect();
        // Outriggers down on their pads.
        out.part(0);
        for z in [-1.0f32, 1.0] {
            out.push(bar(m.body, v(s * 0.35, 0.22, z * 0.45), v(s * 1.25, 0.10, z * 1.25), 0.10, 0.10, Vec3::Y));
            out.push(lathe(m.metal, &[(0.0, 0.0), (0.20, 0.0), (0.20, 0.04), (0.05, 0.08), (0.05, 0.16), (0.0, 0.16)], 18, at(v(s * 1.25, 0.0, z * 1.25))));
        }
        // Rounds in crates for the next minute.
        out.push(rbox(m.canvas, turned(Quat::from_rotation_y(0.3 * s), v(s * 1.55, 0.16, 0.35)), v(0.42, 0.32, 0.72), 0.02, 1));
    }
    // Sandbags all round but for the way in at the back.
    for row in 0..3 {
        for k in 0..20 {
            let a = -2.5 + (k as f32 + (row % 2) as f32 * 0.5) * 0.25;
            out.push(rbox(m.canvas, turned(Quat::from_rotation_y(-a), v(a.sin() * 2.35, 0.11 + row as f32 * 0.19, -a.cos() * 2.35)), v(0.58, 0.21, 0.34), 0.10, 1));
        }
    }
    out.all
}

/// Four wheels as parts `first`.. : front left, front right, rear left, rear right.
fn axles(m: &Livery, out: &mut Parts, first: usize, x: f32, front: f32, rear: f32, r: f32) {
    for (k, z) in [front, rear].into_iter().enumerate() {
        for (j, s) in [-1.0f32, 1.0].into_iter().enumerate() { wheel(m, &mut out.all[first + k * 2 + j], v(s * x, r, z), r, 0.24); }
        out.part(0).push(rod(m.metal, v(-x, r, z), v(x, r, z), 0.06));
    }
}

/// Where the man on the bed of a pick-up has his feet ([`crate::soldiers::aboard`]).
pub fn on_bed(rockets: bool) -> Vec3 { if rockets { v(0.05, 0.78, 1.45) } else { v(0.0, 0.78, 1.60) } }

/// A pick-up with a machine gun and its gunner on the bed, wheels on y = 0,
/// driving towards -Z: the body, bonnet, roof, both sides of the bed, the
/// tailgate, gun, gunner and four wheels.
pub fn pickup(m: &Livery) -> Vec<Vec<Primitive>> { bed(m, false) }

/// The same with a man on the bed who carries a rocket launcher.
pub fn rocketeer(m: &Livery) -> Vec<Vec<Primitive>> { bed(m, true) }

fn bed(m: &Livery, rockets: bool) -> Vec<Vec<Primitive>> {
    let mut out = Parts::new(12);
    let at = super::kit::at;
    axles(m, &mut out, 8, 0.78, -1.62, 1.55, 0.40);
    out.part(0).push(rbox(m.metal, at(v(0.0, 0.52, 0.0)), v(1.35, 0.18, 4.9), 0.04, 1));
    out.push(rbox(m.body, at(v(0.0, 0.88, -0.45)), v(1.80, 0.62, 1.65), 0.09, 3));
    out.push(rbox(m.body, at(v(0.0, 0.72, 1.50)), v(1.74, 0.12, 2.15), 0.03, 1));
    for s in [-1.0f32, 1.0] {
        // Wings over the front wheels, a step, the lamps.
        out.push(rbox(m.body, at(v(s * 0.74, 0.86, -1.72)), v(0.36, 0.34, 1.55), 0.12, 3));
        out.push(rbox(m.metal, at(v(s * 0.92, 0.46, -0.35)), v(0.14, 0.05, 1.5), 0.02, 1));
        out.push(rbox(m.glass, at(v(s * 0.66, 0.92, -2.50)), v(0.30, 0.16, 0.05), 0.02, 1));
        out.push(rbox(m.metal, at(v(s * 1.02, 1.28, -1.02)), v(0.16, 0.14, 0.05), 0.02, 1));
    }
    out.push(rbox(m.metal, at(v(0.0, 0.62, -2.54)), v(1.78, 0.22, 0.14), 0.05, 1));
    out.part(1).push(rbox(m.body, turned(Quat::from_rotation_x(-0.05), v(0.0, 1.06, -1.80)), v(1.36, 0.22, 1.36), 0.09, 3));
    out.part(2);
    out.push(loft(m.glass, &[ring(0.0, 0.0, 0.0, 0.84, 0.86, 7.0), ring(0.0, 0.30, 0.06, 0.78, 0.72, 7.0), ring(0.0, 0.50, 0.10, 0.70, 0.60, 7.0)], 28, at(v(0.0, 1.17, -0.48))));
    out.push(rbox(m.body, at(v(0.0, 1.69, -0.38)), v(1.42, 0.07, 1.22), 0.035, 2));
    for (x, z) in [(-0.76f32, 0.25f32), (0.76, 0.25), (-0.78, -0.40), (0.78, -0.40)] { out.push(bar(m.body, v(x, 1.17, z), v(x * 0.92, 1.68, z * 0.9), 0.07, 0.09, Vec3::Z)); }
    for (j, s) in [-1.0f32, 1.0].into_iter().enumerate() { out.part(3 + j).push(rbox(m.body, at(v(s * 0.86, 0.98, 1.50)), v(0.08, 0.46, 2.15), 0.03, 1)); }
    out.part(5).push(rbox(m.body, at(v(0.0, 0.98, 2.56)), v(1.70, 0.46, 0.07), 0.025, 1));
    if rockets {
        // Spare rounds in a rack; the tube lies on the man's shoulder, its
        // head out in front.
        out.part(6);
        out.push(rbox(m.canvas, at(v(-0.45, 0.95, 1.0)), v(0.5, 0.30, 0.9), 0.03, 1));
        for x in [-0.58f32, -0.45, -0.32] { out.push(rod(m.engine, v(x, 1.14, 0.6), v(x, 1.14, 1.4), 0.045)); }
        out.part(7);
        let tube = |z: f32| v(0.22, 2.36 - 0.05 * z, 1.35 + z);
        out.push(rod(m.metal, tube(0.65), tube(-0.75), 0.055));
        out.push(rod(m.metal, tube(0.85), tube(0.65), 0.085));
        out.push(rod(m.body, tube(-0.70), tube(-1.05), 0.085));
        out.push(rod(m.body, tube(-1.05), tube(-1.25), 0.045));
        return out.all;
    }
    // The gun on its post, a shield, a box of rounds; it looks over the roof.
    out.part(6);
    out.push(rod(m.metal, v(0.0, 0.76, 0.95), v(0.0, 1.98, 0.95), 0.05));
    out.push(rbox(m.metal, at(v(0.0, 2.05, 0.85)), v(0.14, 0.18, 0.75), 0.02, 1));
    out.push(rod(m.metal, v(0.0, 2.07, 0.5), v(0.0, 2.09, -0.95), 0.032));
    out.push(rbox(m.canvas, at(v(0.20, 2.02, 0.90)), v(0.22, 0.20, 0.30), 0.02, 1));
    out.push(rbox(m.body, turned(Quat::from_rotation_x(0.12), v(-0.34, 2.05, 0.35)), v(0.46, 0.55, 0.03), 0.01, 1));
    out.push(rbox(m.body, turned(Quat::from_rotation_x(0.12), v(0.34, 2.05, 0.35)), v(0.46, 0.55, 0.03), 0.01, 1));
    // Its grips, for the man behind it.
    out.part(7);
    out.push(rod(m.metal, v(0.0, 2.05, 1.18), v(0.0, 2.05, 1.24), 0.022));
    for s in [-1.0f32, 1.0] { out.push(rod(m.metal, v(s * 0.055, 2.06, 1.23), v(s * 0.075, 1.94, 1.25), 0.014)); }
    out.all
}

/// What the turret of the armoured car turns on.
pub const TURRET_RING: Vec3 = Vec3::new(0.0, 0.0, 0.35);

/// An eight-wheeled armoured car, driving towards -Z, wheels on y = 0: the
/// hull, the turret with its cannon ([`TURRET_RING`]), the bow plate, a box of
/// kit on either side, the rear door, eight wheels.
pub fn armour(m: &Livery) -> Vec<Vec<Primitive>> {
    let mut out = Parts::new(14);
    let r = 0.55;
    for (k, z) in [-2.45f32, -1.12, 0.62, 1.95].into_iter().enumerate() {
        for (j, s) in [-1.0f32, 1.0].into_iter().enumerate() { wheel(m, &mut out.all[6 + k * 2 + j], v(s * 1.12, r, z), r, 0.34); }
        out.part(0).push(rod(m.metal, v(-1.0, r, z), v(1.0, r, z), 0.09));
    }
    // The hull: a boat below, sides that lean in above, a sloping bow and a
    // flat stern. Rings run from bow to stern.
    let along = turned(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), v(0.0, 0.0, 0.0));
    let hull = |z: f32, y: f32, w: f32, h: f32| ring(0.0, z, -y, w, h, 9.0);
    out.push(loft(m.body, &[hull(-3.55, 1.12, 0.0, 0.0), hull(-3.55, 1.12, 0.92, 0.10), hull(-2.75, 1.16, 1.06, 0.50), hull(-1.9, 1.24, 1.10, 0.66), hull(3.05, 1.26, 1.10, 0.68), hull(3.45, 1.24, 1.02, 0.56), hull(3.45, 1.24, 0.0, 0.0)], 40, along));
    // A shelf over the wheels, its rail, and the steps between them.
    for s in [-1.0f32, 1.0] {
        out.push(rbox(m.body, at(v(s * 1.20, 1.24, -0.2)), v(0.34, 0.07, 6.1), 0.02, 1));
        out.push(rod(m.metal, v(s * 1.02, 1.98, -0.9), v(s * 1.02, 1.98, 2.9), 0.018));
        for z in [-0.9f32, 0.4, 1.7, 2.9] { out.push(rod(m.metal, v(s * 1.02, 1.84, z), v(s * 1.02, 1.98, z), 0.016)); }
        out.push(rbox(m.metal, at(v(s * 1.18, 0.86, -0.25)), v(0.16, 0.05, 0.42), 0.02, 1));
        // Lamps behind a guard, a tow eye.
        out.push(lathe(m.glass, &[(0.10, 0.0), (0.10, 0.05), (0.0, 0.07)], 16, turned(Quat::from_rotation_arc(Vec3::Y, Vec3::NEG_Z), v(s * 0.72, 1.46, -3.02))));
        out.push(rbox(m.metal, at(v(s * 0.72, 1.46, -3.08)), v(0.28, 0.03, 0.10), 0.01, 1));
        out.push(rod(m.metal, v(s * 0.55, 0.82, -3.50), v(s * 0.55, 0.82, -3.66), 0.045));
        // Vision blocks along the edge of the roof, and the driver's hatch.
        out.push(rbox(m.glass, turned(Quat::from_rotation_x(-0.45), v(s * 0.42, 1.80, -2.18)), v(0.30, 0.13, 0.06), 0.02, 1));
        out.push(lathe(m.engine, &[(0.0, 0.0), (0.27, 0.0), (0.27, 0.05), (0.22, 0.08), (0.0, 0.08)], 20, at(v(s * 0.45, 1.90, -1.55))));
        // Exhausts on the shelf behind.
        out.push(rod(m.metal, v(s * 1.18, 1.52, 1.9), v(s * 1.18, 1.52, 3.1), 0.10));
    }
    // Louvres over the engine, and an aerial that whips back.
    for k in 0..7 { out.push(rbox(m.metal, at(v(0.0, 1.94, 1.95 + k as f32 * 0.16)), v(1.30, 0.03, 0.09), 0.01, 1)); }
    out.push(rod(m.metal, v(-0.85, 1.9, 2.8), v(-0.88, 3.9, 3.2), 0.012));
    // The turret, a low cone with its cannon, sight and smoke pots.
    out.part(1);
    let c = TURRET_RING;
    out.push(lathe(m.body, &[(0.0, 0.0), (0.92, 0.0), (0.94, 0.06), (0.62, 0.46), (0.50, 0.52), (0.0, 0.54)], 32, at(c + v(0.0, 1.90, 0.0))));
    out.push(rbox(m.engine, at(c + v(0.0, 2.17, -0.78)), v(0.34, 0.26, 0.44), 0.06, 2));
    out.push(rod(m.metal, c + v(0.0, 2.19, -0.9), c + v(0.0, 2.25, -3.05), 0.042));
    out.push(rod(m.metal, c + v(0.0, 2.245, -2.80), c + v(0.0, 2.255, -3.12), 0.068));
    out.push(rod(m.metal, c + v(0.17, 2.17, -0.9), c + v(0.17, 2.20, -1.65), 0.022));
    out.push(rbox(m.engine, at(c + v(-0.36, 2.44, -0.18)), v(0.20, 0.20, 0.28), 0.04, 2));
    out.push(rbox(m.glass, at(c + v(-0.36, 2.45, -0.33)), v(0.13, 0.11, 0.03), 0.01, 1));
    out.push(lathe(m.engine, &[(0.0, 0.0), (0.25, 0.0), (0.25, 0.06), (0.19, 0.09), (0.0, 0.09)], 20, at(c + v(0.22, 2.42, 0.18))));
    for s in [-1.0f32, 1.0] { for k in 0..3 { let p = c + v(s * 0.72, 2.12, 0.05 + k as f32 * 0.15); out.push(rod(m.metal, p, p + v(s * 0.16, 0.13, -0.10), 0.042)); } }
    // The trim vane on the bow, kit in boxes and rolls, the rear doors.
    out.part(2).push(rbox(m.body, turned(Quat::from_rotation_x(-0.62), v(0.0, 1.55, -2.92)), v(1.55, 0.05, 0.72), 0.02, 1));
    for (j, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        out.part(3 + j);
        out.push(rbox(m.canvas, at(v(s * 1.18, 1.46, -0.75)), v(0.30, 0.34, 0.95), 0.05, 2));
        out.push(rod(m.canvas, v(s * 1.18, 1.42, 0.15), v(s * 1.18, 1.42, 1.35), 0.14));
    }
    out.part(5);
    for s in [-1.0f32, 1.0] { out.push(rbox(m.body, at(v(s * 0.42, 1.28, 3.47)), v(0.74, 0.82, 0.07), 0.03, 1)); out.push(rod(m.metal, v(s * 0.12, 1.20, 3.53), v(s * 0.12, 1.42, 3.53), 0.02)); }
    out.push(rbox(m.canvas, at(v(0.0, 1.98, 1.45)), v(1.1, 0.16, 0.5), 0.06, 2));
    out.all
}

/// The car to protect: a heavy white estate, wheels on y = 0, driving towards
/// -Z, with an orange panel on the roof so that friends know it from above:
/// the body, roof, bonnet, tailgate and four wheels.
pub fn estate(m: &Livery) -> Vec<Vec<Primitive>> {
    let mut out = Parts::new(8);
    let at = super::kit::at;
    axles(m, &mut out, 4, 0.82, -1.48, 1.46, 0.41);
    out.part(0).push(rbox(m.body, at(v(0.0, 0.86, 0.10)), v(1.92, 0.68, 4.55), 0.12, 3));
    out.push(rbox(m.metal, at(v(0.0, 0.50, 0.0)), v(1.80, 0.20, 4.3), 0.05, 1));
    for z in [-2.28f32, 2.40] { out.push(rbox(m.tyre, at(v(0.0, 0.62, z)), v(1.86, 0.24, 0.16), 0.06, 2)); }
    for s in [-1.0f32, 1.0] {
        out.push(rbox(m.glass, at(v(s * 0.70, 0.95, -2.18)), v(0.36, 0.18, 0.06), 0.02, 1));
        out.push(rbox(m.engine, at(v(s * 0.82, 1.02, 2.37)), v(0.14, 0.34, 0.05), 0.02, 1));
        out.push(rbox(m.body, at(v(s * 1.08, 1.30, -0.92)), v(0.18, 0.15, 0.09), 0.04, 1));
        out.push(rbox(m.tyre, at(v(s * 0.97, 0.66, 0.05)), v(0.03, 0.10, 2.3), 0.01, 1));
    }
    out.part(1);
    out.push(loft(m.glass, &[ring(0.0, 0.0, 0.0, 0.90, 1.52, 8.0), ring(0.0, 0.32, 0.08, 0.82, 1.36, 8.0), ring(0.0, 0.56, 0.12, 0.75, 1.24, 8.0)], 32, at(v(0.0, 1.17, 0.68))));
    out.push(rbox(m.body, at(v(0.0, 1.76, 0.80)), v(1.54, 0.09, 2.50), 0.045, 2));
    for (x, z) in [(-0.84f32, -0.62f32), (0.84, -0.62), (-0.88, 0.45), (0.88, 0.45), (-0.88, 1.35), (0.88, 1.35), (-0.80, 2.10), (0.80, 2.10)] { out.push(bar(m.body, v(x, 1.17, z), v(x * 0.88, 1.75, 0.80 + (z - 0.80) * 0.86), 0.08, 0.10, Vec3::Z)); }
    // The panel.
    out.push(rbox(m.canvas, at(v(0.0, 1.815, 0.80)), v(1.10, 0.03, 1.50), 0.01, 1));
    out.part(2).push(rbox(m.body, turned(Quat::from_rotation_x(-0.05), v(0.0, 1.17, -1.55)), v(1.66, 0.16, 1.38), 0.07, 3));
    out.part(3).push(rbox(m.body, at(v(0.0, 1.05, 2.36)), v(1.50, 0.52, 0.08), 0.03, 2));
    out.all
}
