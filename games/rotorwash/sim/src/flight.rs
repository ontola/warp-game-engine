//! A two-engine attack helicopter in the air and on its wheels.
//!
//! Body frame: x right, y up, -z forward (the glTF and Warp convention).
//! Rotations follow the right hand: +x pitches the nose up, +y yaws it
//! left, +z rolls the right side up. The model is built for play on a
//! keyboard, a pad or VR controllers, not for certification: thrust along
//! the mast, control moments as angular accelerations, quadratic drag per
//! body axis, ground effect and translational lift, three sprung wheels.
use glam::{Quat, Vec2, Vec3};

pub const GRAVITY: f32 = 9.81;
/// Metres per unit of the airframe model (assets/apache).
pub const MODEL_SCALE: f32 = 1.95;
pub const AIR_DENSITY: f32 = 1.225;

/// Fixed numbers of the airframe. Distances in metres, body frame.
#[derive(Clone, Debug)]
pub struct Airframe {
    pub mass: f32,
    /// Moments of inertia about x (pitch), y (yaw), z (roll), kg m².
    pub inertia: Vec3,
    pub rotor_radius: f32,
    /// Rotor hub above the body origin.
    pub hub: Vec3,
    /// Collective at which the aircraft hovers out of ground effect at 100 % Nr.
    pub hover_collective: f32,
    /// Drag area (Cd times area) seen along body x, y and z, m².
    pub drag_area: Vec3,
    /// Wheel contact points: left main, right main, tail.
    pub wheels: [Vec3; 3],
    /// Points that must never touch the ground (nose, belly, tail, rotor tips).
    pub hard_points: Vec<Vec3>,
    /// Main rotor turns at this many revolutions per second at 100 % Nr.
    pub rotor_hz: f32,
}

impl Default for Airframe {
    fn default() -> Self {
        // The Apache model from Donut Patrol at 1.95 times its file size
        // (MODEL_SCALE): 15.6 m nose to tail, 7.1 m blades, two seats in tandem.
        let s = MODEL_SCALE;
        Self {
            mass: 8000.0,
            inertia: Vec3::new(52_000.0, 48_000.0, 14_000.0),
            rotor_radius: 3.64 * s,
            hub: Vec3::new(0.0, 1.25 * s, -0.46 * s),
            hover_collective: 0.55,
            drag_area: Vec3::new(26.0, 36.0, 4.5),
            wheels: [Vec3::new(-0.62 * s, -s, -1.05 * s), Vec3::new(0.62 * s, -s, -1.05 * s), Vec3::new(0.0, -0.86 * s, 3.9 * s)],
            hard_points: vec![
                Vec3::new(0.0, -0.55 * s, -3.15 * s), // nose sensor
                Vec3::new(0.0, -0.80 * s, 0.6 * s),   // belly
                Vec3::new(0.0, 0.2 * s, 4.75 * s),    // tail fin
                Vec3::new(-1.4 * s, -0.25 * s, -0.4 * s), // stub wing tips
                Vec3::new(1.4 * s, -0.25 * s, -0.4 * s),
            ],
            rotor_hz: 4.8,
        }
    }
}

/// Where the flight controls are, as the crew left them.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct Controls {
    /// Cyclic: x right, y forward, each -1..1.
    pub cyclic: Vec2,
    /// Collective lever, 0 (full down) to 1.
    pub collective: f32,
    /// Pedals: -1 left, 1 right.
    pub pedals: f32,
}

/// Rigid body state of the aircraft.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Body {
    pub pos: Vec3,
    pub vel: Vec3,
    pub rot: Quat,
    /// Angular velocity in the body frame, rad/s.
    pub omega: Vec3,
}

impl Body {
    pub fn parked(pos: Vec3, yaw: f32) -> Self { Self { pos, vel: Vec3::ZERO, rot: Quat::from_rotation_y(yaw), omega: Vec3::ZERO } }
    /// Within half a millimetre and a thousandth of a degree.
    pub fn same_place(&self, other: &Body) -> bool { self.pos.distance(other.pos) < 5e-4 && (self.rot - other.rot).length() < 1e-5 }
    pub fn up(&self) -> Vec3 { self.rot * Vec3::Y }
    pub fn forward(&self) -> Vec3 { self.rot * Vec3::NEG_Z }
    pub fn right(&self) -> Vec3 { self.rot * Vec3::X }
    /// Heading in radians, 0 = north (-z), clockwise positive.
    pub fn heading(&self) -> f32 { let f = self.forward(); f.x.atan2(-f.z) }
    pub fn pitch(&self) -> f32 { self.forward().y.clamp(-1.0, 1.0).asin() }
    /// Bank, positive with the right side down.
    pub fn bank(&self) -> f32 {
        let r = self.right();
        (-r.y).clamp(-1.0, 1.0).asin()
    }
    pub fn point(&self, local: Vec3) -> Vec3 { self.pos + self.rot * local }
    pub fn point_velocity(&self, local: Vec3) -> Vec3 { self.vel + self.rot * self.omega.cross(local) }
}

/// What the ground under a point is.
pub trait Ground {
    fn height(&self, x: f32, z: f32) -> f32;
    /// The land itself, under any roof: what drives and walks goes by it.
    fn land(&self, x: f32, z: f32) -> f32 { self.height(x, z) }
    /// About as high: cheaper, for the computer crew's look at the land,
    /// which keeps metres clear of it.
    fn about(&self, x: f32, z: f32) -> f32 { self.height(x, z) }
    /// Whether `p` is in it. Sight lines and rounds ask, mostly from high over
    /// it, where a rough height will do.
    fn holds(&self, p: Vec3) -> bool { p.y <= self.height(p.x, p.z) }
    /// The trees that stand within `reach` metres of (x, z).
    fn trees(&self, _x: f32, _z: f32, _reach: f32) -> Vec<crate::trees::Tree> { Vec::new() }
    /// Water surface at (x, z), if any, above the ground.
    fn water(&self, _x: f32, _z: f32) -> Option<f32> { None }
    fn normal(&self, x: f32, z: f32) -> Vec3 {
        let e = 0.5;
        let dx = self.height(x + e, z) - self.height(x - e, z);
        let dz = self.height(x, z + e) - self.height(x, z - e);
        Vec3::new(-dx, 2.0 * e, -dz).normalize()
    }
}

/// Flat ground at a height, for tests.
pub struct Flat(pub f32);
impl Ground for Flat { fn height(&self, _: f32, _: f32) -> f32 { self.0 } }

/// Deeper than this under the ground it is not a floor that something went
/// through but a wall beside it, which has its own rules (`village::scrape`).
const WALL: f32 = 6.0;

/// One substep's outcome.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Contact {
    /// Wheels carrying weight.
    pub wheels_down: u8,
    /// Hardest wheel impact this step, m/s into the ground.
    pub impact: f32,
    /// A part other than a wheel touched the ground or water.
    pub struck: bool,
}

/// How fast full stick turns the aircraft with the SAS on, radians a second.
pub const PITCH_RATE: f32 = 1.0;
pub const ROLL_RATE: f32 = 1.7;

/// Everything the flight model needs from the rest of the aircraft.
#[derive(Clone, Copy, Debug)]
pub struct Drive {
    /// Rotor speed, 1 = 100 % Nr.
    pub nr: f32,
    /// Stability augmentation engaged.
    pub sas: bool,
    pub wheel_brakes: bool,
    /// Its weight is on the wheels.
    pub on_wheels: bool,
}

/// Thrust of the main rotor at collective `c` and rotor speed `nr`, in g.
pub fn thrust_g(frame: &Airframe, c: f32, nr: f32) -> f32 {
    let lift = |c: f32| 0.12 + 0.88 * c;
    nr * nr * lift(c.clamp(0.0, 1.0)) / lift(frame.hover_collective)
}

/// The collective that gives `g` of thrust at rotor speed `nr` ([`thrust_g`]'s inverse).
pub fn collective_for(frame: &Airframe, g: f32, nr: f32) -> f32 {
    let lift = g * (0.12 + 0.88 * frame.hover_collective) / (nr * nr).max(0.05);
    ((lift - 0.12) / 0.88).clamp(0.0, 1.0)
}

/// Rotor load torque (1 = both engines at full torque) for collective `c`.
pub fn rotor_load(c: f32, nr: f32) -> f32 {
    nr * nr * (0.18 + 0.72 * c.clamp(0.0, 1.0).powf(1.5))
}

fn ground_effect(height_above: f32, radius: f32) -> f32 {
    let d = 2.0 * radius;
    let t = (1.0 - height_above / (1.1 * d)).clamp(0.0, 1.0);
    1.0 + 0.22 * t * t
}

pub fn smooth(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

/// Advance the body by `dt` seconds. Returns contact information.
pub fn step(frame: &Airframe, body: &mut Body, c: &Controls, drive: Drive, ground: &dyn Ground, dt: f32) -> Contact {
    let mut contact = Contact::default();
    let nr = drive.nr.max(0.0);
    let authority = (nr * nr).min(1.1);
    let inv_rot = body.rot.inverse();
    let v_body = inv_rot * body.vel;
    let airspeed_h = Vec2::new(v_body.x, v_body.z).length();

    // Thrust along the mast with ground effect and translational lift.
    let hub = body.point(frame.hub);
    let above = hub.y - ground.height(hub.x, hub.z).max(ground.water(hub.x, hub.z).unwrap_or(f32::MIN));
    let etl = 1.0 + 0.11 * smooth(5.0, 17.0, airspeed_h) - 0.05 * smooth(55.0, 85.0, airspeed_h);
    let thrust = thrust_g(frame, c.collective, nr) * ground_effect(above, frame.rotor_radius) * etl * frame.mass * GRAVITY;
    let mut force = body.up() * thrust + Vec3::NEG_Y * frame.mass * GRAVITY;
    let drag_body = -0.5 * AIR_DENSITY * frame.drag_area * v_body * v_body.abs();
    force += body.rot * drag_body;

    // Control moments as angular accelerations in the body frame.
    let mut alpha = Vec3::ZERO;
    let yaw_rate_cmd = -c.pedals * 0.85;
    if drive.sas {
        // The cyclic turns the aircraft about its own axes, and it stays as
        // it is when let go: hold the stick forward and it keeps tilting,
        // through a loop if you like.
        let mut rate = Vec3::new(-c.cyclic.y * PITCH_RATE, yaw_rate_cmd, -c.cyclic.x * ROLL_RATE);
        if drive.on_wheels {
            // On its wheels the stick only leans it a little and lets it sit.
            rate.x = (-c.cyclic.y * 0.12 - body.pitch()) * 1.6;
            rate.z = -(c.cyclic.x * 0.10 - body.bank()) * 1.8;
        }
        // A banked aircraft with speed turns its nose along the curve, about
        // the world's vertical, so pitch and bank stay as they are.
        let fwd = (-v_body.z).max(0.0);
        let up = body.up().y;
        if fwd > 8.0 && up > 0.25 && c.pedals.abs() < 0.2 {
            let turn = -GRAVITY * body.bank().tan() / fwd.max(16.0) * smooth(8.0, 22.0, fwd) * smooth(0.25, 0.5, up);
            rate += inv_rot * Vec3::new(0.0, turn, 0.0);
        }
        alpha = (rate - body.omega) * Vec3::new(5.0, 3.5, 6.0);
    } else {
        // Rate command with light damping: the aircraft wanders if left alone.
        alpha.x = -c.cyclic.y * 1.1 - body.omega.x * 0.9 + 0.004 * (-v_body.z);
        alpha.z = -c.cyclic.x * 1.6 - body.omega.z * 1.1;
        alpha.y = yaw_rate_cmd * 1.6 - body.omega.y * 0.9 - 0.25 * c.collective * nr * nr;
        // Weathervaning: the tail fin turns the nose into the relative wind.
        alpha.y += -0.012 * v_body.x;
    }
    alpha *= authority;

    // Wheels: springs with damping and friction along the ground.
    let mut torque = Vec3::ZERO;
    let add = |force: &mut Vec3, torque: &mut Vec3, at_world: Vec3, f: Vec3| {
        *force += f;
        *torque += (at_world - body.pos).cross(f);
    };
    // Far above the ground nothing can touch it: skip the ground queries.
    let near = above < frame.rotor_radius + 12.0;
    for (i, w) in frame.wheels.iter().enumerate().filter(|_| near) {
        let p = body.point(*w);
        let h = ground.height(p.x, p.z);
        let depth = h - p.y;
        if depth <= 0.0 || depth > WALL { continue; }
        let n = ground.normal(p.x, p.z);
        let v = body.point_velocity(*w);
        let vn = v.dot(n);
        contact.impact = contact.impact.max(-vn);
        contact.wheels_down += 1;
        let share = if i == 2 { 0.25 } else { 1.0 };
        let k = 420_000.0 * share;
        let damp = 52_000.0 * share;
        let normal = (k * depth.min(0.5) - damp * vn).max(0.0);
        let vt = v - n * vn;
        // Wheels roll along the body's forward axis unless braked.
        let along = (body.forward() - n * body.forward().dot(n)).normalize_or_zero();
        let roll = vt.dot(along);
        let side = vt - along * roll;
        let mu = 0.8;
        let roll_grip = if drive.wheel_brakes { 1.0 } else { 0.04 };
        let want = -(side * 30_000.0 * share) - along * roll * 30_000.0 * share * roll_grip;
        let limit = mu * normal;
        let friction = if want.length() > limit { want.normalize_or_zero() * limit } else { want };
        add(&mut force, &mut torque, p, n * normal + friction);
    }
    for hp in frame.hard_points.iter().filter(|_| near) {
        let p = body.point(*hp);
        let floor = ground.height(p.x, p.z).max(ground.water(p.x, p.z).unwrap_or(f32::MIN));
        if p.y < floor - 0.05 && p.y > floor - WALL { contact.struck = true; }
    }
    // Blade tips: the rotor disc must stay clear of the ground.
    if nr > 0.2 && near {
        for k in 0..8 {
            let a = k as f32 / 8.0 * std::f32::consts::TAU;
            let tip = body.point(frame.hub + Vec3::new(a.cos(), 0.0, a.sin()) * frame.rotor_radius);
            let floor = ground.height(tip.x, tip.z);
            if tip.y < floor && tip.y > floor - WALL { contact.struck = true; }
        }
    }

    let alpha_contact = inv_rot * torque;
    let alpha_contact = alpha_contact / frame.inertia;
    body.vel += force / frame.mass * dt;
    body.omega += (alpha + alpha_contact) * dt;
    body.pos += body.vel * dt;
    let w = body.omega;
    if w.length_squared() > 0.0 {
        body.rot = (body.rot * Quat::from_scaled_axis(w * dt)).normalize();
    }
    contact
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(frame: &Airframe, body: &mut Body, c: &Controls, drive: Drive, g: &dyn Ground, seconds: f32) -> Contact {
        let dt = 1.0 / 480.0;
        let mut last = Contact::default();
        for _ in 0..(seconds / dt) as usize { last = step(frame, body, c, drive, g, dt); }
        last
    }

    #[test]
    fn parked_aircraft_rests_on_three_wheels() {
        let frame = Airframe::default();
        let mut body = Body::parked(Vec3::new(0.0, 1.75, 0.0), 0.0);
        let c = settle(&frame, &mut body, &Controls::default(), Drive { nr: 0.0, sas: false, wheel_brakes: true, on_wheels: false }, &Flat(0.0), 6.0);
        assert_eq!(c.wheels_down, 3);
        assert!(!c.struck);
        assert!(body.vel.length() < 0.01, "{:?}", body.vel);
        assert!(body.pitch().abs() < 0.08, "pitch {}", body.pitch());
    }

    #[test]
    fn hover_collective_holds_altitude_out_of_ground_effect() {
        let frame = Airframe::default();
        let mut body = Body::parked(Vec3::new(0.0, 300.0, 0.0), 0.0);
        let c = Controls { collective: frame.hover_collective, ..Default::default() };
        settle(&frame, &mut body, &c, Drive { nr: 1.0, sas: true, wheel_brakes: false, on_wheels: false }, &Flat(0.0), 5.0);
        assert!(body.vel.y.abs() < 0.6, "climb {}", body.vel.y);
        assert!(body.up().y > 0.99);
    }

    #[test]
    fn a_tilt_stays_when_the_stick_is_let_go() {
        let frame = Airframe::default();
        let mut body = Body::parked(Vec3::new(0.0, 900.0, 0.0), 0.0);
        let drive = Drive { nr: 1.0, sas: true, wheel_brakes: false, on_wheels: false };
        let mut c = Controls { collective: 0.65, cyclic: Vec2::new(0.0, 0.8), ..Default::default() };
        settle(&frame, &mut body, &c, drive, &Flat(0.0), 0.5);
        let tilt = body.pitch();
        assert!(tilt < -0.2, "pitch {tilt}");
        c.cyclic = Vec2::ZERO;
        settle(&frame, &mut body, &c, drive, &Flat(0.0), 8.0);
        assert!((body.pitch() - tilt).abs() < 0.15, "{} from {tilt}", body.pitch());
        assert!(body.vel.dot(body.forward().with_y(0.0).normalize()) > 25.0, "{:?}", body.vel);
    }

    #[test]
    fn holding_the_stick_back_flies_a_loop() {
        let frame = Airframe::default();
        let mut body = Body::parked(Vec3::new(0.0, 600.0, 0.0), 0.0);
        body.vel = Vec3::new(0.0, 0.0, -60.0);
        let drive = Drive { nr: 1.0, sas: true, wheel_brakes: false, on_wheels: false };
        let c = Controls { collective: 0.9, cyclic: Vec2::new(0.0, -1.0), ..Default::default() };
        let (mut over, mut round) = (false, false);
        for _ in 0..16 {
            settle(&frame, &mut body, &c, drive, &Flat(0.0), 0.5);
            over |= body.up().y < -0.8;
            round |= over && body.up().y > 0.8;
        }
        assert!(round && body.pos.y > 100.0, "over {over}, {:?}", body.pos);
    }

    #[test]
    fn a_bank_carries_it_round_a_turn() {
        let frame = Airframe::default();
        let mut body = Body::parked(Vec3::new(0.0, 900.0, 0.0), 0.0);
        body.vel = Vec3::new(0.0, 0.0, -40.0);
        body.rot *= Quat::from_rotation_z(-0.7);
        let drive = Drive { nr: 1.0, sas: true, wheel_brakes: false, on_wheels: false };
        let bank = body.bank();
        let c = Controls { collective: collective_for(&frame, 1.0 / 0.76, 1.0), ..Default::default() };
        settle(&frame, &mut body, &c, drive, &Flat(0.0), 4.0);
        assert!((body.bank() - bank).abs() < 0.15, "bank {} from {bank}", body.bank());
        assert!(body.heading() > 0.5, "turned right: {}", body.heading());
        assert!(body.vel.dot(body.forward()) > 0.9 * body.vel.length(), "the nose follows the curve");
    }

    #[test]
    fn no_rotor_means_no_lift() {
        let frame = Airframe::default();
        let mut body = Body::parked(Vec3::new(0.0, 50.0, 0.0), 0.0);
        settle(&frame, &mut body, &Controls { collective: 1.0, ..Default::default() }, Drive { nr: 0.0, sas: true, wheel_brakes: false, on_wheels: false }, &Flat(0.0), 1.0);
        assert!(body.vel.y < -8.0);
    }

    #[test]
    fn rotor_tips_strike_when_rolled_near_the_ground() {
        let frame = Airframe::default();
        let mut body = Body::parked(Vec3::new(0.0, 2.2, 0.0), 0.0);
        body.rot *= Quat::from_rotation_z(0.9);
        let c = step(&frame, &mut body, &Controls::default(), Drive { nr: 1.0, sas: true, wheel_brakes: false, on_wheels: false }, &Flat(0.0), 1.0 / 480.0);
        assert!(c.struck);
    }
}
