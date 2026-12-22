//! How the bodies move: Wizard._visuals and _limbs, Enemy._animate,
//! _windup_pose and _flinch. Only looks: the sim keeps everything that
//! plays (where the staff points, which way the body faces).
use crate::kits::Kit;
use glam::{EulerRot, Mat3, Mat4, Quat, Vec3};
use spellstorm::actor::{Actor, HURT_TIME};
use spellstorm::enemy::Enemy;
use spellstorm::fx::Death;
use spellstorm::wizard::{swing_reach, Wizard, ROLL_TIME, SWING_COOLDOWN};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

const SWORD_HAND: f32 = 0.62;

/// Godot's Node3D rotation (Euler YXZ) as a basis.
pub fn euler(r: Vec3) -> Mat3 {
    Mat3::from_euler(EulerRot::YXZ, r.y, r.x, r.z)
}

/// A node's local transform as Godot builds it from position, rotation, scale.
pub fn trs(pos: Vec3, rot: Mat3, scale: Vec3) -> Mat4 {
    Mat4::from_cols((rot.x_axis * scale.x).extend(0.0), (rot.y_axis * scale.y).extend(0.0), (rot.z_axis * scale.z).extend(0.0), pos.extend(1.0))
}

/// Per-node overrides of a kit's rest transforms.
pub type Pose = HashMap<usize, Mat4>;

/// Node `i`'s transform in the kit's space under `pose`.
pub fn posed(kit: &Kit, pose: &Pose, i: usize) -> Mat4 {
    let local = |j: usize| pose.get(&j).copied().unwrap_or(kit.nodes[j].xf);
    kit.tree.model_transform(i, local)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp_angle(from: f32, to: f32, w: f32) -> f32 {
    let d = (to - from).rem_euclid(TAU);
    let d = (2.0 * d).rem_euclid(TAU) - d;
    from + d * w
}

/// Short compression away from the contact, followed by a smaller return
/// through neutral. Damage and mass have already been applied in Actor::hurt.
fn recoil_local(a: &Actor, yaw: f32) -> Vec3 {
    if !a.alive || a.hurt_t <= 0.0 { return Vec3::ZERO; }
    let t = (1.0 - a.hurt_t / HURT_TIME) as f32;
    let kick = smoothstep(0.0, 0.21, t) * (1.0 - smoothstep(0.21, 0.74, t));
    let settle = smoothstep(0.54, 0.8, t) * (1.0 - smoothstep(0.8, 1.0, t));
    Quat::from_rotation_y(-yaw) * a.hurt_dir.with_y(0.0) * (a.hurt_k as f32 * (kick - 0.17 * settle))
}

/// The music's beat as the bodies move to it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Dance {
    /// Beats so far, whole on a beat.
    pub beats: f32,
    /// Seconds from one beat to the next.
    pub period: f32,
    /// How much of the dance there is: eased in as music is heard, 0 without.
    pub amount: f32,
}

impl Dance {
    /// (down, side): how deep the knees bend, 1 on the beat and easing up
    /// between; and which hip the weight is on, -1 to 1, changing every beat.
    pub fn step(&self) -> (f32, f32) {
        let on = self.beats.fract();
        // Down fast onto the beat, slower back up.
        let down = if on < 0.72 { 1.0 - smoothstep(0.0, 0.72, on) } else { smoothstep(0.72, 1.0, on) };
        (down * self.amount, (self.beats * PI + 0.5 * PI).sin() * self.amount)
    }

    /// The beat for things that repeat by themselves (body::on_beat).
    pub fn beat(&self) -> Option<(f32, f32)> {
        (self.amount > 0.0 && self.period > 0.0).then_some((self.beats, self.period))
    }

    /// A walk, an angle whose sine is the step (a foot lands at each end of
    /// it), `rate` radians a second: to the beat when there is one.
    fn walk(&self, walk: f32, rate: f32, dt: f32) -> f32 {
        let Some(beat) = self.beat() else { return (walk + dt * rate) % TAU };
        (body::on_beat(walk / PI - 0.5, rate / PI, beat, dt) + 0.5).rem_euclid(2.0) * PI
    }
}

/// The staff's lower end under its grip.
pub const STAFF_FOOT: Vec3 = Vec3::new(0.0, -0.78, 0.0);

/// The bits of a wizard's look that build up over frames.
#[derive(Clone, Debug)]
pub struct WizardAnim {
    walk: f32,
    stride: f32,
    travel: Vec3,
    inertia: Vec3,
    cloth: Vec3,
    cast_follow: f32,
    turn: f32,
    sword_pos: Vec3,
    sword_rot: Vec3,
    body_scale: Vec3,
    body_yaw: f32,
    /// How firmly the staff ticks the ground on the beat (0: it does not).
    pub ticks: f32,
    /// Seconds of breathing: the idle sway's clock (Joep, 11 December:
    /// standing still the wizard looked like a statue).
    idle: f32,
}

impl Default for WizardAnim {
    fn default() -> Self {
        WizardAnim { walk: 0.0, stride: 0.0, travel: Vec3::ZERO, inertia: Vec3::ZERO, cloth: Vec3::ZERO, cast_follow: 0., turn: 0.0, sword_pos: Vec3::new(-0.36, 0.78, 0.24), sword_rot: Vec3::ZERO, body_scale: Vec3::ONE, body_yaw: 0.0, ticks: 0.0, idle: 0.0 }
    }
}

impl WizardAnim {
    /// The wizard's pose this frame (Wizard._visuals and _limbs).
    pub fn pose(&mut self, kit: &Kit, a: &Actor, w: &Wizard, dance: Dance, dt: f32) -> Pose {
        let node = |k: &str| kit.tree.node(k);
        let mut pose = Pose::new();
        let velocity = a.vel.with_y(0.0);
        let speed = if w.roll_t > 0.0 { 0.0 } else { velocity.length().min(7.0) };
        self.stride = lerp(self.stride, smoothstep(0.08, 2.45, speed), 1.0 - (-12.0 * dt).exp());
        // Each supporting leg moves back at the pace of travel. Slow steps
        // shorten before they quicken. Ease the final half-step into rest.
        self.walk = dance.walk(self.walk, 3.4 * self.stride + 1.85 * speed, dt);
        let step = self.walk.sin() * self.stride;
        let target_yaw = w.aim_dir.x.atan2(w.aim_dir.z);
        // The sim turns the body (it aims the staff); between ticks it is
        // smoothed the same way here.
        if self.idle == 0.0 { self.body_yaw = w.body_yaw; }
        self.body_yaw = lerp_angle(self.body_yaw, w.body_yaw, 1.0 - (-36.0 * dt).exp());
        // Idle: slow breathing and a little sway, fading out as the
        // stride comes in; each wizard on their own phase.
        self.idle += dt;
        let still = 1.0 - self.stride;
        let t = self.idle + w.seat as f32 * 1.7;
        let breath = (t * 2.1).sin() * still;
        let sway = (t * 0.8).sin() * still;
        let upright = if w.roll_t > 0.0 { 0.0 } else { 1.0 };
        // To the music: knees, hips and shoulders, fully where they stand, a
        // bounce in the step on the move. The staff stays where the sim
        // aims it. Neighbours lean opposite ways.
        let (down, side) = dance.step();
        let groove = if a.alive { upright * (0.4 + 0.6 * still) } else { 0.0 };
        // Between beats they are up on their toes: the camera is high and far.
        let up = dance.amount * groove - down * groove;
        let (down, side) = (down * groove, side * groove * if w.seat % 2 == 0 { 1.0 } else { -1.0 });
        let inv = Quat::from_rotation_y(-self.body_yaw);
        let direction = inv * velocity.normalize_or_zero();
        let push = velocity.clamp_length_max(5.0) * (0.2 * upright);
        self.inertia = self.inertia.lerp(push, 1.0 - (-7.5 * dt).exp());
        let brake = inv * (self.inertia - push).clamp_length_max(1.0);
        self.travel = self.travel.lerp(direction * self.stride, 1.0 - (-16.0 * dt).exp());
        let delta = lerp_angle(self.body_yaw, target_yaw, 1.0) - self.body_yaw;
        self.turn = lerp(self.turn, delta.clamp(-0.65, 0.65), 1.0 - (-10.0 * dt).exp());
        let cast = smoothstep(0.19, 0.42, w.staff_z);
        let recoil = w.bloom.clamp(0.0, 1.0);
        let swing = self.walk.cos() * self.stride;
        self.cast_follow = lerp(self.cast_follow, recoil, 1.0 - (-9.0 * dt).exp());
        let hit = recoil_local(a, self.body_yaw);
        let prepare = if w.charging.is_some() { 1. } else { (w.rb_t as f32 * 2.5).clamp(0., 1.) };
        let sweep = if w.swing_t > 0.0 { 1.0 - (w.swing_t / SWING_COOLDOWN) as f32 } else { -1.0 };
        let cut = smoothstep(0.0, 0.23, sweep) * (1.0 - smoothstep(0.34, 1.0, sweep));
        let shift = -0.062 * swing;
        let mut body_pos = Vec3::Y * (0.014 * breath - 0.061 * step * step - 0.034 * cast
            - 0.04 * brake.length() - 0.036 * prepare - 0.052 * cut + 0.1 * up - 0.05 * down)
            + inv.inverse() * (Vec3::new(shift + 0.11 * side, 0., 0.085 * cut) + 0.058 * brake + 0.043 * hit);
        let mut body_rot = Vec3::new(0.016 * breath, self.body_yaw, 0.025 * sway - 0.1 * side);
        // Keep the feet under the hips while the chest drives the opposite
        // shoulder forward. Aim and spell origins stay in body space.
        let pivot = |y: f32, angles: Vec3| {
            let at = Vec3::Y * y;
            let r = Quat::from_mat3(&euler(angles * upright));
            Mat4::from_rotation_translation(r, at - r * at)
        };
        // Reverse the arm swing when backing up. Keep a smaller twist
        // while strafing, with the forearms balancing sideways travel.
        let reach_step = self.walk.sin() * (self.travel.z + 0.45 * self.travel.x);
        let twist = 0.29 * reach_step - 0.24 * cast + 0.17 * recoil + 0.46 * self.turn
            - 0.18 * prepare + 0.32 * cut + 0.21 * hit.x + 0.36 * side;
        let lean = 0.19 * self.travel.z + 0.16 * cast - 0.29 * recoil + 0.026 * breath
            + 0.32 * hit.z - 0.17 * brake.z + 0.15 * cut - 0.09 * prepare + 0.11 * self.cast_follow + 0.16 * down;
        let bank = -0.15 * self.travel.x + 0.087 * swing - 0.16 * self.turn - 0.34 * hit.x + 0.17 * brake.x + 0.2 * side;
        let chest = pivot(0.76, Vec3::new(lean, twist, bank));
        let head = chest * pivot(1.23, Vec3::new(-0.55 * lean + 0.035 * swing + 0.26 * down, -0.77 * twist + self.turn, -0.56 * bank));
        let hips = pivot(0.66, Vec3::new(0.0, -0.16 * reach_step - 0.28 * self.turn - 0.16 * side, -0.045 * swing - 0.1 * side));
        let trailing = self.stride * (self.walk - 1.12).sin();
        let cloth_target = Vec3::new(self.travel.z, self.turn, -self.travel.x)
            + Vec3::new(0.42 * hit.z, 0.2 * twist, -0.42 * hit.x);
        self.cloth = self.cloth.lerp(cloth_target, 1.0 - (-6.5 * dt).exp());
        // The leading knee lifts the front of the robe. Shorten it about
        // the belt, keeping the seam attached while the ankle swings out.
        let lift = self.stride * upright * (0.055 + 0.042 * swing.abs());
        let hem = hips * pivot(0.73, Vec3::new(0.074 * self.cloth.x - 0.076 * swing.abs() - 0.11 * brake.z,
            -0.19 * trailing - self.cloth.y * 0.46, 0.12 * self.cloth.z + 0.08 * trailing + 0.14 * brake.x))
            * Mat4::from_translation(Vec3::Y * (0.73 * lift))
            * Mat4::from_scale(Vec3::new(1. + 0.4 * lift, 1. - lift, 1. + 0.85 * lift));
        let mantle = chest * pivot(1.14, Vec3::new(0.18 * self.cloth.x - 0.12 * lean + 0.05 * trailing,
            -0.15 * swing - 0.42 * self.cloth.y, 0.11 * trailing + 0.16 * self.cloth.z - 0.22 * bank));
        for (xf, names) in [
            (chest, &["chest", "collar", "clasp"][..]),
            (head, &["hat", "face", "nose", "beard"]),
            (hips, &["belt", "pouch", "buckle"]),
            (hem, &["hem"]),
            (mantle, &["mantle", "edging"]),
        ] {
            for name in names {
                if let Some(i) = node(name) { pose.insert(i, xf * kit.nodes[i].xf); }
            }
        }
        // Staff: the sim's pitch and reach.
        if let Some(s) = node("staff") {
            let rest = kit.nodes[s].xf.w_axis.truncate();
            // Shaken (R3): it rattles side to side as well.
            let k = (w.shake_t / spellstorm::wizard::SHAKE_TIME) as f32;
            let roll = if k > 0.0 { ((1.0 - k) * 3.0 * std::f32::consts::TAU).sin() * 0.18 * (k * std::f32::consts::PI).sin() } else { 0.0 };
            // At rest the staff drifts a little with the breath.
            let drift = Vec3::new(0.0, 0.012 * (t * 2.1 + 0.7).sin(), 0.0) * still;
            let lean = Vec3::new(0.03 * (t * 1.3).sin(), 0.0, 0.04 * (t * 0.9 + 1.1).sin()) * still;
            let free = upright * (1.0 - cast);
            let carry = (Vec3::new(0.062 * swing, 0.062 * swing + 0.075 * prepare, -0.18 * reach_step)
                + 0.095 * hit + 0.06 * brake) * free;
            let mut tilt = Vec3::new(-0.13 * reach_step, 0.0, -0.09 * swing) * free;
            // On the walk it ticks the ground on the beat (Joep): lifted and
            // swung forward between beats, down upright on it. Standing it
            // only hops along with the body.
            let tick = self.stride * free;
            let lifted = (dance.amount - dance.step().0).max(0.0) * tick;
            let drift = drift + Vec3::Y * ((0.05 + 0.16 * self.stride) * down * free + 0.2 * lifted) + Vec3::Z * 0.1 * lifted;
            tilt += Vec3::new(-0.38 * lifted, 0.0, 0.2 * side * tick);
            self.ticks = tick * dance.amount;
            pose.insert(s, trs(Vec3::new(rest.x, rest.y, w.staff_z) + drift + carry, euler(Vec3::new(w.staff_rx, 0.0, roll) + lean + tilt), Vec3::ONE));
        }
        let k12 = 1.0 - (-12.0 * dt).exp();
        if sweep >= 0.0 {
            let e = 1.0 - (1.0 - (sweep * 1.6).min(1.0)).powi(3);
            let relax = smoothstep(0.48, 1.0, sweep);
            self.sword_pos = self.sword_pos.lerp(Vec3::new(-0.32 + 0.2 * cut, 0.88 + 0.095 * cut, 0.32 + 0.19 * cut), 1.0 - (-34.0 * dt).exp());
            self.sword_rot = Vec3::new(PI * 0.5 + 0.38 * relax, lerp(-1.9, 1.9, e) * (1. - 0.85 * relax), -0.28 * cut);
            body_rot.y = target_yaw + lerp(-0.6, 0.6, e);
            self.body_yaw = body_rot.y;
        } else {
            let rest = Vec3::new(-0.4, 0.74 + 0.015 * (t * 2.1 + 1.4).sin() * still, 0.14 + reach_step * 0.16 - 0.12 * cast);
            let length = w.enchant_reach().max(swing_reach()) - SWORD_HAND + 0.05;
            let dip = ((rest.y - 0.12) / length).clamp(0.0, 1.0).asin() * 0.9;
            self.sword_pos = self.sword_pos.lerp(rest + Vec3::new(-0.055 * prepare, 0.04 * trailing, -0.09 * self.turn) + 0.11 * hit, k12);
            self.sword_rot = self.sword_rot.lerp(Vec3::new(PI * 0.5 + dip + 0.04 * (t * 1.1).sin() * still, 0.0, 0.32 + swing * 0.17 + cast * 0.28), k12);
        }
        let sword = node("sword");
        if let Some(s) = sword {
            pose.insert(s, trs(self.sword_pos, euler(self.sword_rot), Vec3::ONE));
        }
        // The roll: a tucked somersault round the middle of the body.
        if w.roll_t > 0.0 {
            let k = 1.0 - (w.roll_t / ROLL_TIME) as f32;
            let ang = TAU * (1.0 - (1.0 - k).powi(2));
            let mid = 0.61;
            let tuck = (k * PI).sin();
            body_rot = Vec3::new(ang, w.roll_dir.x.atan2(w.roll_dir.z), 0.0);
            let off = Vec3::new(0.0, mid * (1.0 - ang.cos()), -mid * ang.sin());
            body_pos = Quat::from_rotation_y(body_rot.y) * off + Vec3::Y * 0.5 * (ang * 0.5).sin();
            self.body_scale = Vec3::new(1.0, 1.0 - 0.18 * tuck, 1.0);
        } else {
            self.body_scale = self.body_scale.lerp(Vec3::ONE, (14.0 * dt).min(1.0));
        }
        if let Some(b) = node("body") {
            pose.insert(b, trs(body_pos, euler(body_rot), self.body_scale));
        }
        // Aiming is independent of travel. Lift the knee on the return
        // stroke and carry the boot sideways when strafing.
        let local = self.travel.clamp_length_max(self.stride);
        let tuck = if w.roll_t > 0.0 { ((1.0 - (w.roll_t / ROLL_TIME) as f32) * PI).sin() } else { 0.0 };
        for (leg, knee, side) in [("leg_l", "knee_l", -1.0), ("leg_r", "knee_r", 1.0)] {
            let bend = (self.walk.cos() * side).max(0.0) * self.stride * 0.84 + brake.length() * 0.24 + 0.55 * down;
            if let Some(l) = node(leg) {
                let rot = Vec3::new(-self.walk.sin() * side * local.z * 0.49 - bend * 0.53 - tuck * 1.35, 0.0, self.walk.sin() * side * local.x * 0.35);
                pose.insert(l, hips * kit.nodes[l].xf * Mat4::from_mat3(euler(rot)));
            }
            if let Some(k) = node(knee) {
                pose.insert(k, kit.nodes[k].xf * Mat4::from_rotation_x(bend + tuck * 1.55));
            }
        }
        for (arm, fore, held, side) in [("arm_r", "fore_r", "staff", 1.0), ("arm_l", "fore_l", "sword", -1.0)] {
            let (Some(a), Some(f), Some(h)) = (node(arm), node(fore), node(held)) else { continue };
            let shoulder = chest.transform_point3(kit.nodes[a].xf.w_axis.truncate());
            let hand = pose[&h].w_axis.truncate();
            let (upper, lower) = reach(shoulder, hand, side);
            pose.insert(a, upper);
            pose.insert(f, lower);
        }
        pose
    }
}

/// Both sleeves are authored downwards in body space. Keep the elbow
/// behind the wrist and out of the torso. At full extension allow a
/// little stretch along the sleeve so the sim's grip stays exact.
fn reach(shoulder: Vec3, hand: Vec3, side: f32) -> (Mat4, Mat4) {
    const LENGTH: f32 = 0.25;
    let delta = hand - shoulder;
    let dir = delta.normalize_or(Vec3::NEG_Y);
    let pole = Vec3::new(side * 0.55, -0.8, -1.0);
    let bend = (pole - dir * pole.dot(dir)).normalize_or_zero();
    let height = (LENGTH * LENGTH - 0.25 * delta.length_squared()).max(0.0).sqrt();
    let elbow = shoulder + delta * 0.5 + bend * height;
    let segment = |a: Vec3, b: Vec3| {
        let v = b - a;
        let rot = Quat::from_rotation_arc(Vec3::NEG_Y, v.normalize_or(Vec3::NEG_Y));
        Mat4::from_scale_rotation_translation(Vec3::new(1.0, v.length() / LENGTH, 1.0), rot, a)
    };
    (segment(shoulder, elbow), segment(elbow, hand))
}

/// A monster's frame-to-frame look.
#[derive(Clone, Debug, Default)]
pub struct EnemyAnim {
    heading: Option<f32>,
    momentum: Vec3,
    pub(crate) deflection: Vec3,
    stride: f32,
    flap: f32,
    walk: f32,
    /// How much of the dance shows: less while it winds up a blow.
    groove: f32,
    pub(crate) attack: crate::attacks::Beat,
    spin: f32,
    /// Seconds since it died.
    pub dead_t: Option<f32>,
    /// Thrown apart into pieces (the view's debris has them now).
    pub scattered: bool,
    /// Gone limp: its slot among the view's fallen monsters (ragdoll.rs).
    pub doll: Option<usize>,
    /// Its fall was decided (a ragdoll, or its own way when none was free).
    pub fell: bool,
    /// How far a burrower's body is sunk into the floor (0 up, 1 under).
    sunk: f32,
    /// Until the next puff of dust over a burrower.
    pub dust: f32,
    /// Its motion-captured body (rig.rs), and the hurt_t it last saw.
    pub body: body::Gait,
    pub hurt_seen: f64,
    /// Seconds since it came into the world: it is made before your eyes
    /// for the first MATERIALIZE of them.
    pub born: f32,
}

/// How long a monster takes to be made as it comes in (Joep: its mesh
/// built up, not a purple ball).
pub const MATERIALIZE: f32 = 1.1;

/// How high up a monster being made is built (0 its toes, 1 the top of its
/// head), `made` 0..1 through MATERIALIZE: from toe to head (Joep), a little
/// past either end so the first and last parts form too.
pub fn build_front(made: f32) -> f32 {
    let m = made.clamp(0.0, 1.0);
    let e = m * m * (3.0 - 2.0 * m);
    e * 1.3 - 0.12
}

/// How far a part at height `at` (0..1 of the body) is formed when the
/// build is at `front`: 0 not yet, 1 whole.
pub fn built(front: f32, at: f32) -> f32 {
    let t = ((front - at) / 0.14).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How hot (glowing) a part at height `at` is: bright as it forms, cooling
/// as the build goes on past it.
pub fn forming_glow(front: f32, at: f32) -> f32 {
    if front < at {
        return 0.0;
    }
    (1.0 - (front - at) / 0.22).clamp(0.0, 1.0)
}

/// How a monster's body goes (Enemy._death), by its model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fall {
    /// Falls apart into pieces flung `power` sideways and `up` upward,
    /// lying `life` seconds before they sink.
    Scatter { power: f32, up: f32, life: f32 },
    /// Swells for its fuse, then bursts into pieces.
    BlowUp,
    /// Slumps flat into the floor (burnt robes, an emptied necromancer).
    Slump { time: f32 },
    /// Unravels upward into mist.
    Unravel,
    /// Topples like a felled tree, lies, then sinks.
    Topple,
}

pub fn fall(model: &str, big: f32) -> Fall {
    match model {
        "skeleton" => Fall::Scatter { power: 1.8 * big, up: 3.0, life: 5.0 },
        "ghoul" => Fall::Scatter { power: 2.6, up: 4.0, life: 3.0 },
        "frost_brute" => Fall::Scatter { power: 3.5 * big, up: 5.0, life: 3.0 },
        "lurker" => Fall::Scatter { power: 2.4, up: 3.0, life: 3.0 },
        // A bat drops out of the air; crystal shells crack apart; a
        // toadstool goes to pulp in its own spore cloud.
        "bat" => Fall::Scatter { power: 1.2, up: 1.0, life: 2.0 },
        "crawler" => Fall::Scatter { power: 2.8 * big, up: 3.5, life: 3.0 },
        "shambler" => Fall::Scatter { power: 2.0, up: 2.5, life: 2.0 },
        "drowned" | "toad" => Fall::Scatter { power: 1.5 * big, up: 2.0, life: 0.6 },
        "bile" => Fall::Scatter { power: 5.0 * big, up: 5.0, life: 2.0 },
        "imp" | "sprite" | "watcher" | "demon" => Fall::BlowUp,
        "necromancer" => Fall::Slump { time: 0.7 },
        "cultist" | "hellhound" => Fall::Slump { time: 0.9 },
        "wraith" => Fall::Unravel,
        _ => Fall::Topple,
    }
}

/// The blow-up's pieces (Enemy._blow_up's scatter).
pub const BLOWN: Fall = Fall::Scatter { power: 6.0, up: 6.0, life: 1.5 };

fn ease_in(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0);
    k * k
}

impl EnemyAnim {
    /// Rigid creatures outside the humanoid clip set. Each pair of wing
    /// bones and membranes shares one pivot. Diagonal paws step together.
    pub fn pieces(&self, kind: &'static str, seed: u32) -> impl Fn(usize, Mat4) -> Mat4 + use<> {
        let stride = self.walk.sin() * self.stride;
        let flap = self.flap + (seed % 97) as f32;
        let attack = self.attack;
        move |node, rest| {
            let p = rest.w_axis.truncate();
            let side = p.x.signum();
            let step = side * stride;
            let motion = attack.creature(kind, node, p, stride);
            let (pivot, rotation) = match kind {
                "bat" if p.x.abs() > 0.25 => {
                    let t = flap;
                    (Vec3::new(side * 0.1, 1.33, 0.0), Quat::from_rotation_z(side * 0.65 * (t.sin() + 0.12 * (2.0 * t).sin())))
                }
                "hellhound" if p.y < 0.48 && p.z.abs() > 0.2 => {
                    let front = p.z > 0.0;
                    let hip = if front { Vec3::new(side * 0.12, 0.66, 0.34) } else { Vec3::new(side * 0.1, 0.64, -0.36) };
                    (hip, Quat::from_rotation_x(if front { -0.46 * step } else { 0.46 * step }))
                }
                "shambler" if p.y < 0.32 => (Vec3::new(side * 0.1, 0.36, 0.0), Quat::from_rotation_x(0.28 * step)),
                "bile" | "abbot" if matches!(node, 13 | 14) => (
                    Vec3::new(side * 0.27, 0.52, 0.0), Quat::from_rotation_x(-0.43 * step)),
                "toad" if matches!(node, 9..=12) => (
                    Vec3::new(side * 0.32, 0.38, p.z), Quat::from_rotation_x(if node < 11 { -0.5 * step } else { 0.46 * step })),
                "crawler" | "crystal_mother" if matches!(node, 5 | 6) => (
                    Vec3::new(side * 0.32, 0.48, -0.03), Quat::from_rotation_y(step * 0.28) * Quat::from_rotation_z(side * 0.18 * step.max(0.))),
                _ => return motion * rest,
            };
            motion * Mat4::from_rotation_translation(rotation, pivot - rotation * pivot) * rest
        }
    }

    /// The dance as this monster does it now: (down, side), as [`Dance::step`].
    pub fn moves(&self, dance: Dance, seed: u32) -> (f32, f32) {
        let (down, side) = dance.step();
        let side = side * ((self.groove - 0.45) / 0.55).clamp(0.0, 1.0);
        (down * self.groove, if seed % 2 == 0 { side } else { -side })
    }

    /// The model's transform under the monster's root (Enemy._animate).
    /// `rigged`: its clips move the body, so the whole-body bob, wind-up lean
    /// and toppling are left to them.
    pub fn model(&mut self, base: f32, a: &Actor, e: &Enemy, time: f32, seed: u32, dance: Dance, dt: f32, rigged: bool) -> Mat4 {
        let cfg = e.cfg();

        self.born += dt;
        let active = a.alive && a.frozen <= 0.0 && a.stun <= 0.0;
        let speed = if active { a.vel.with_y(0.0).length().min(a.speed as f32 * 1.25) } else { 0.0 };
        self.stride = lerp(self.stride, smoothstep(0.1, 1.2, speed), 1.0 - (-11.0 * dt).exp());
        self.walk = dance.walk(self.walk, 3.0 * self.stride + 2.6 * speed / base.max(0.1), dt);
        if active {
            self.flap = match dance.beat() {
                Some(beat) => body::on_beat(self.flap / TAU, 18.0 / TAU, beat, dt).rem_euclid(1.0) * TAU,
                None => (self.flap + dt * 18.0) % TAU,
            };
        }
        if !a.alive {
            *self.dead_t.get_or_insert(0.0) += dt;
        }
        let bob = if rigged { 0.0 } else { self.stride };
        let mut pos = Vec3::new(0.0, -self.walk.sin().powi(2) * 0.026 * bob, 0.0);
        let mut rot = Vec3::new(0.0, 0.0, self.walk.sin() * 0.028 * bob);
        let mut scale = Vec3::splat(base);
        let phase = e.winding().then(|| e.wind_k() as f32);
        self.attack.step(cfg.key, phase, active, dt);
        let model = cfg.model.unwrap_or(cfg.key);
        let jitter = (seed % 97) as f32;
        if cfg.key == "sprite" {
            pos.y = ((time + (seed % 53) as f32) * 3.3).sin() * 0.15;
            // Half a turn a beat, to the music.
            self.spin += dt * dance.beat().map_or(6.0, |(_, period)| PI / period);
            rot.y = self.spin;
        } else if cfg.key == "wraith" || model == "wraith" {
            pos.y = 0.3 + (time * 1000.0 / 400.0).sin() * 0.1;
        } else if cfg.key == "bat" {
            // Flutters: bobs and rocks as it hangs in the air.
            pos.y = 0.14 - (self.flap + jitter - 0.6).sin() * 0.065;
            rot.z = (self.flap * 0.25 + jitter).sin() * 0.06;
        } else if cfg.key == "watcher" {
            let tt = time + jitter;
            pos.y = 0.25 + (tt * 2.1).sin() * 0.15;
            rot.z = (tt * 1.3).sin() * 0.08;
        }
        // What hovers rises between beats and drops onto them.
        if active && let hover @ 0.01.. = match model { "sprite" | "watcher" => 0.2, "wraith" => 0.18, "bat" => 0.14, _ => 0.0 } {
            pos.y += hover * (dance.amount - 2.0 * dance.step().0);
        }
        // Only the drawn heading trails a turn. Settle before a locked
        // strike and before a corpse is handed to physics.
        let heading = self.heading.get_or_insert(a.yaw);
        let rate = if phase.is_some() { 36. } else if cfg.boss { 10. } else { 18. };
        *heading = lerp_angle(*heading, a.yaw, 1. - (-rate * dt).exp());
        let turn = (lerp_angle(a.yaw, *heading, 1.) - a.yaw).clamp(-0.65, 0.65);
        let vel = a.vel.with_y(0.0).clamp_length_max(6.0);
        self.momentum = self.momentum.lerp(vel, 1. - (-9. * dt).exp());
        let check = Quat::from_rotation_y(-a.yaw) * (self.momentum - vel).clamp_length_max(4.);
        let (drive, brace) = self.attack.transfer();
        self.deflection = recoil_local(a, a.yaw);
        if active && !e.under {
            rot.y += turn;
            rot.z += 0.085 * turn * self.stride + 0.022 * check.x;
            rot.x += 0.10 * drive - 0.026 * check.z;
            pos.z += 0.078 * drive * base.min(1.8);
            pos.y -= (0.05 * brace + 0.009 * check.length()) * base.min(1.8);
        }
        // To the music: a bounce and a rock from side to side, neighbours
        // opposite. Winding up a blow it only keeps a small bounce, turned
        // nowhere: where it aims is its warning. Thrown back by a blow it
        // flies first, so that the blow is seen.
        let want = if !active || e.under || a.push.length() > 2.0 { 0.0 } else if phase.is_some() { 0.45 } else { 1.0 };
        self.groove = lerp(self.groove, want, 1.0 - (-10.0 * dt).exp());
        let (down, side) = self.moves(dance, seed);
        scale.y *= 1.0 + 0.05 * dance.amount * self.groove - 0.16 * down;
        scale.x *= 1.0 + 0.06 * down;
        scale.z *= 1.0 + 0.06 * down;
        rot.z += 0.15 * side;
        rot.y += 0.2 * side;
        if a.alive {
            let local = self.deflection;
            pos += local * 0.077;
            let tilt = if rigged { 0.13 } else { 0.36 };
            rot.x += local.z * tilt;
            rot.z -= local.x * tilt;
            rot.y -= local.x * 0.14;
        }
        // Dying by an element goes that element's way (remains.gd, Joep: by
        // the element): lightning jolts it before it drops, void lifts it,
        // stretches it thin and swallows it, wind throws it tumbling away,
        // frost holds it still until it shatters (the view's debris), and a
        // huge blow bursts it (the same). Fire and plain blows keep the
        // model's own fall.
        if let (Some(t), Some(how)) = (self.dead_t, e.how) {
            let b = Vec3::splat(base);
            let mut away = Quat::from_rotation_y(-a.yaw) * a.last_dir;
            away.y = 0.0;
            let away = away.normalize_or(Vec3::Z);
            let sink = -1.95 * ((t - 2.6) / 1.4).clamp(0.0, 1.0);
            match how {
                Death::Shock => {
                    let j = (1.0 - t / 0.8).max(0.0);
                    pos = Vec3::new((t * 97.0).sin() * 0.07 * j, 0.0, (t * 83.0).cos() * 0.07 * j);
                    rot = Vec3::new(0.0, (t * 61.0).sin() * 0.2 * j, (t * 71.0).sin() * 0.35 * j);
                    let k = ease_in((t - 0.8) / 0.45);
                    rot.x = -PI / 2.0 * k;
                    pos.y += 0.15 * k + sink;
                    return trs(pos, euler(rot), b);
                }
                Death::Void => {
                    let k1 = smoothstep(0.0, 0.35, t);
                    let k2 = ease_in((t - 0.35) / 0.4);
                    let s = Vec3::ONE.lerp(Vec3::new(0.45, 1.5, 0.45), k1) * (1.0 - 0.98 * k2);
                    let s = if t >= 0.8 { Vec3::ZERO } else { b * s };
                    return trs(Vec3::Y * (0.5 * k1 + 1.2 * k2), euler(Vec3::new(0.0, 9.0 * k2, 0.0)), s);
                }
                Death::Blown => {
                    let f = t.min(0.5);
                    let up = (5.0 * f - 10.0 * f * f).max(0.0);
                    let slide = 7.0 * f + 1.5 * (1.0 - (-(t - 0.5).max(0.0) * 4.0).exp());
                    // Tumbles one and a quarter turns, landing on its back.
                    let turn = -(PI / 2.0 + TAU) * (t / 0.5).min(1.0);
                    let pos = away * slide + Vec3::Y * (up + 0.15 * (t / 0.5).min(1.0) + sink);
                    let tilt = Quat::from_axis_angle(Vec3::Y.cross(away).normalize_or(Vec3::X), -turn);
                    return Mat4::from_translation(pos) * Mat4::from_quat(tilt) * Mat4::from_scale(b);
                }
                Death::Freeze => return trs(Vec3::ZERO, euler(Vec3::ZERO), b),
                Death::Gore => return trs(Vec3::ZERO, euler(Vec3::ZERO), b),
                _ => {}
            }
        }
        if let Some(t) = self.dead_t {
            let big = if cfg.model.is_some() { cfg.size as f32 } else { 1.0 };
            let b = Vec3::splat(base);
            match fall(model, big) {
                Fall::Scatter { .. } => {}
                Fall::BlowUp => scale = b * (1.0 + 0.45 * ease_in(t / e.fuse.max(0.05) as f32)),
                Fall::Slump { .. } if rigged => pos.y = -0.4 * ((t - 3.0) / 1.0).clamp(0.0, 1.0),
                Fall::Slump { time } => {
                    scale = b.lerp(b * Vec3::new(1.25, 0.08, 1.25), ease_in(t / time));
                    pos.y = -0.4 * ((t - time - 1.5) / 1.0).clamp(0.0, 1.0);
                }
                Fall::Unravel => {
                    let k = ease_in(t / 0.6);
                    scale = b.lerp(b * Vec3::new(0.1, 2.2, 0.1), k);
                    pos.y = 1.5 * k;
                    if t >= 0.6 {
                        scale = Vec3::ZERO;
                    }
                }
                Fall::Topple if rigged => {
                    pos.y = -1.95 * ((t - 2.6) / 1.4).clamp(0.0, 1.0);
                    scale = b;
                }
                Fall::Topple => {
                    let k = ease_in(t / 0.5);
                    rot = Vec3::new(-PI / 2.0 * k, rot.y, 0.0);
                    pos.y = 0.15 * k - 1.95 * ((t - 2.0) / 1.4).clamp(0.0, 1.0);
                    scale = b;
                }
            }
        }
        // A burrower under the floor: only the ridge of its back breaks the
        // ground (Godot's dirt mound), heaving up as it winds up to burst
        // out; it bursts up from deep down (Enemy._erupt).
        if a.alive {
            if e.under {
                self.sunk = (self.sunk + dt / 0.35).min(1.0);
                let ridge = -0.74 + 0.3 * e.heave + ((time * 1000.0 / 90.0).sin()).abs() * 0.04;
                pos.y = lerp(pos.y, ridge, self.sunk * self.sunk);
                rot.x = 0.0;
                rot.z = (time * 37.0).sin() * 0.05 * e.heave;
            } else if e.rise_t > 0.0 {
                self.sunk = 0.0;
                let k = 1.0 - (e.rise_t / 0.22).clamp(0.0, 1.0) as f32;
                // TRANS_BACK, EASE_OUT: overshoots a little at the top.
                let c = 1.70158;
                let back = 1.0 + (c + 1.0) * (k - 1.0).powi(3) + c * (k - 1.0).powi(2);
                pos.y += e.rise_from * (1.0 - back);
            } else {
                self.sunk = 0.0;
            }
        }
        trs(pos, euler(rot), Vec3::new(scale.x, scale.y, scale.z))
    }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn impacts_are_relative_to_facing_and_settle() {
        let mut a = Actor::new(0, Vec3::ZERO, 100., 0.3, 5.);
        a.hurt(40., Vec3::X);
        a.hurt_t *= 0.76;
        assert!(recoil_local(&a, 0.).x > 0.9);
        assert!(recoil_local(&a, PI).x < -0.9);
        assert!(recoil_local(&a, PI * 0.5).z > 0.9);
        a.hurt_t = 0.;
        assert_eq!(recoil_local(&a, PI * 0.5), Vec3::ZERO);
    }

    #[test]
    fn wizard_kit_stays_connected_through_a_stride_and_roll() {
        let kits = crate::kits::Kits::load(None).unwrap();
        let kit = kits.kit("wizard").unwrap();
        let node = |name| kit.tree.node(name).unwrap();
        let mut anim = WizardAnim::default();
        let mut a = Actor::new(0, Vec3::ZERO, 100.0, 0.3, 5.0);
        let mut w = Wizard::default();
        w.staff_z = 0.18;
        for frame in 0..90 {
            a.vel = if frame < 30 { Vec3::Z * 4.0 } else { Vec3::X * 4.0 };
            if frame >= 60 {
                w.roll_dir = Vec3::X;
                w.roll_t = ROLL_TIME * ((90 - frame) as f64 / 30.0);
            }
            let pose = anim.pose(kit, &a, &w, Dance::default(), 1.0 / 60.0);
            let xf = |key| posed(kit, &pose, node(key));
            for (arm, fore, grip) in [("arm_r", "fore_r", "staff"), ("arm_l", "fore_l", "sword")] {
                let end = Vec3::NEG_Y * 0.25;
                assert!(xf(arm).transform_point3(end).distance(xf(fore).w_axis.truncate()) < 1e-5);
                assert!(xf(fore).transform_point3(end).distance(xf(grip).w_axis.truncate()) < 1e-5);
            }
            for knee in ["knee_l", "knee_r"] {
                assert!(xf(knee).is_finite());
                assert!(pose.contains_key(&node(knee)));
            }
        }
    }

    #[test]
    fn upper_body_is_visible_in_the_walk_cycle_and_cast() {
        let kits = crate::kits::Kits::load(None).unwrap();
        let kit = kits.kit("wizard").unwrap();
        let mut a = Actor::new(0, Vec3::ZERO, 100.0, 0.3, 5.0);
        let mut w = Wizard::default();
        w.staff_z = 0.18;
        w.aim_dir = Vec3::Z;
        let mut anim = WizardAnim::default();
        a.vel = Vec3::Z * 4.0;
        let mut min = f32::INFINITY;
        let mut max = f32::NEG_INFINITY;
        let local = |pose: &Pose, name| pose[&kit.tree.node(name).unwrap()];
        for _ in 0..90 {
            let pose = anim.pose(kit, &a, &w, Dance::default(), 1.0 / 60.0);
            let arm = local(&pose, "arm_r").w_axis.z;
            min = min.min(arm);
            max = max.max(arm);
            assert_ne!(local(&pose, "hem"), local(&pose, "chest"));
        }
        assert!(max - min > 0.09);
        w.staff_z = 0.43;
        w.staff_rx = 0.95;
        let before = anim.pose(kit, &a, &w, Dance::default(), 0.0);
        w.bloom = 1.0;
        let after = anim.pose(kit, &a, &w, Dance::default(), 0.0);
        assert_ne!(local(&before, "chest"), local(&after, "chest"));
        assert_eq!(local(&before, "staff"), local(&after, "staff"));
    }

    #[test]
    fn wrists_track_the_grip_through_full_extension() {
        for side in [-1.0, 1.0] {
            let shoulder = Vec3::new(0.273 * side, 1.06, 0.02);
            for hand in [Vec3::new(0.42 * side, 0.75, 0.18), Vec3::new(0.42 * side, 0.75, 0.43), Vec3::new(0.15 * side, 0.95, 0.5)] {
                let (upper, lower) = reach(shoulder, hand, side);
                let end = Vec3::NEG_Y * 0.25;
                assert!(upper.transform_point3(end).distance(lower.w_axis.truncate()) < 1e-5);
                assert!(lower.transform_point3(end).distance(hand) < 1e-5);
            }
        }
    }

    #[test]
    fn a_walking_staff_ticks_the_ground_on_the_beat() {
        let kits = crate::kits::Kits::load(None).unwrap();
        let kit = kits.kit("wizard").unwrap();
        let staff = kit.tree.node("staff").unwrap();
        let mut a = Actor::new(0, Vec3::ZERO, 100.0, 0.3, 5.0);
        a.vel = Vec3::Z * 4.0;
        let mut w = Wizard::default();
        w.staff_z = 0.18;
        w.aim_dir = Vec3::Z;
        let mut anim = WizardAnim::default();
        let (mut on, mut lift) = (vec![], 0.0f32);
        for frame in 0..240 {
            let beats = frame as f32 / 30.0;
            let pose = anim.pose(kit, &a, &w, Dance { beats, period: 0.5, amount: 1.0 }, 1.0 / 60.0);
            let foot = posed(kit, &pose, staff).transform_point3(STAFF_FOOT).y;
            if frame > 120 && frame % 30 == 0 { on.push(foot); }
            if frame > 120 { lift = lift.max(foot); }
        }
        assert!(on.iter().all(|y| y.abs() < 0.05), "on the ground on the beat: {on:?}");
        assert!(lift > 0.2, "off it in between: {lift}");
    }

    #[test]
    fn a_dance_is_lowest_on_the_beat_and_nothing_without_music() {
        assert_eq!(Dance::default().step(), (0.0, 0.0));
        let at = |beats| Dance { beats, period: 0.5, amount: 1.0 }.step();
        assert!(at(4.0).0 > 0.99 && at(4.6).0 < 0.1);
        assert!(at(4.0).1 > 0.99 && at(5.0).1 < -0.99, "the weight changes hip every beat");
        // No jump where one beat ends and the next begins.
        assert!((at(4.999).0 - at(5.0).0).abs() < 0.01 && (at(4.999).1 - at(5.0).1).abs() < 0.01);
    }
}
