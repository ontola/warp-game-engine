//! Warp Humans for Luau games (`humans.spawn`, `humans.set`, `humans.remove`).
//!
//! game.toml reserves pools (`[humans.zombie] count = 40`). Each pool fits a
//! few seeded people (`variety`) to the shared animation rig once, then adds
//! `count` skinned actors to the scene before the renderer is built, so
//! spawning never rebuilds it: an unused actor waits far below the world.
//!
//! The game moves a human by setting its feet position and facing each tick;
//! the legs follow from how far it moved (the `body` crate's walk, jog and
//! idle captures, the cycle fitted to the rig's stride). A `pose` lays an
//! action over that: attacks, hits, falls, arms reaching or raised. The
//! "zombie" style stoops, drags its steps and holds its arms out.
//!
//! Simulation stays GPU-free: without a renderer nothing is fitted and only
//! the positions are kept (`warp check`, tests).
use assets::skinned::{ActorHandle, Character, FaceMood};
use body::{Bone, Bound, Layer, Library, BONES};
use glam::{Affine3A, Mat4, Quat, Vec2, Vec3};
use render::Scene;
use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

mod board;
mod climb;
pub(crate) mod cycle;
mod hands;
mod motion;

/// Share (per mille) of each pool's optional slots on phones; see `attach`.
pub const PHONE_SHARE: usize = 250;

/// The most different people a pool fits in a browser.
const BROWSER_VARIETY: usize = 2;

use crate::config::HumanPool;
use crate::online::{self, CrowdUpdate, WDoll, WHuman};

const RIG_JSON: &[u8] = include_bytes!("../../../assets/humans/rig/player-rig.json");
const RIG_ANIM: &[u8] = include_bytes!("../../../assets/humans/rig/player.anim.bin");

/// Where unused actors wait.
const HIDDEN: Vec3 = Vec3::new(0.0, -500.0, 0.0);
/// Sample each aligned cycle at the speed where its weight is one.
pub(crate) const STREET_FRAMES: usize = 16;
pub(crate) const STREET_SPEEDS: [f32; 3] = [1.3, 4.7, 6.2];
pub(crate) const STANDING: usize = STREET_FRAMES * STREET_SPEEDS.len();
/// Triangles of a distant resident: its own fitted body, simplified.
pub(crate) const STREET_TRIANGLES: usize = 900;

/// The distant residents' colour channels (shirt, trousers, shoes, skin,
/// hair) of each fitted surface tag (`StreetMaterials::dress`).
fn street_channel(tag: u32) -> Option<u8> {
    Some(match tag {
        12 | 15 | 16 | 30..=35 => 0,
        14 => 1,
        3 | 17 => 2,
        20..=22 | 40..=44 => 4,
        _ => 3,
    })
}


/// The capture skeleton's bones and the rig's joint names.
const JOINTS: [(Bone, &str); BONES] = [
    (Bone::Pelvis, "Hips"),
    (Bone::Spine1, "Spine"),
    (Bone::Spine2, "Spine1"),
    (Bone::Spine3, "Spine2"),
    (Bone::Neck, "Neck"),
    (Bone::Head, "Head"),
    (Bone::ClavicleL, "LeftShoulder"),
    (Bone::UpperArmL, "LeftArm"),
    (Bone::LowerArmL, "LeftForeArm"),
    (Bone::HandL, "LeftHand"),
    (Bone::ClavicleR, "RightShoulder"),
    (Bone::UpperArmR, "RightArm"),
    (Bone::LowerArmR, "RightForeArm"),
    (Bone::HandR, "RightHand"),
    (Bone::ThighL, "LeftUpLeg"),
    (Bone::CalfL, "LeftLeg"),
    (Bone::FootL, "LeftFoot"),
    (Bone::BallL, "LeftToeBase"),
    (Bone::ThighR, "RightUpLeg"),
    (Bone::CalfR, "RightLeg"),
    (Bone::FootR, "RightFoot"),
    (Bone::BallR, "RightToeBase"),
];

const UAL: &str = include_str!("../../body/assets/ual.json");
/// The library's bone names, in `Bone` order.
const UAL_NAMES: [&str; BONES] = ["pelvis", "spine_01", "spine_02", "spine_03", "neck_01", "Head", "clavicle_l", "upperarm_l", "lowerarm_l", "hand_l", "clavicle_r", "upperarm_r", "lowerarm_r", "hand_r", "thigh_l", "calf_l", "foot_l", "ball_l", "thigh_r", "calf_r", "foot_r", "ball_r"];

/// The next bone down a chain (None at a hand, foot tip or the head).
fn child(b: Bone) -> Option<Bone> {
    use Bone::*;
    Some(match b {
        Pelvis => Spine1, Spine1 => Spine2, Spine2 => Spine3, Spine3 => Neck, Neck => Head,
        ClavicleL => UpperArmL, UpperArmL => LowerArmL, LowerArmL => HandL,
        ClavicleR => UpperArmR, UpperArmR => LowerArmR, LowerArmR => HandR,
        ThighL => CalfL, CalfL => FootL, FootL => BallL,
        ThighR => CalfR, CalfR => FootR, FootR => BallR,
        Head | HandL | HandR | BallL | BallR => return None,
    })
}

/// `#rrggbb` to sRGB 0..1.
pub fn parse_rgb(text: &str) -> Option<[f32; 3]> {
    let h = text.strip_prefix('#')?;
    if h.len() != 6 { return None; }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0])
}

/// One walking loop, aligned so phase 0 is the left foot's midstance.
struct Cycle { clip: usize, length: f32, contact: f32, metres: f32 }

impl Cycle {
    fn fit(lib: &Library, rig: &Bound, clip: usize) -> Result<Self, String> {
        let length = lib.get(clip).length;
        let toe = Bone::BallL as usize;
        let pelvis = Bone::Pelvis as usize;
        let foot = |phase: f32| {
            let pose = rig.pose(lib, &[Layer { clip, t: phase * length, looped: true, w: 1.0 }]);
            pose[toe].transform_point3(rig.rest[toe].unwrap()).z - pose[pelvis].transform_point3(rig.rest[pelvis].unwrap()).z
        };
        let mut prev = foot(0.0);
        for i in 1..=96 {
            let next = foot(i as f32 / 96.0);
            if prev >= 0.0 && next < 0.0 {
                let contact = ((i - 1) as f32 + prev / (prev - next)) / 96.0;
                let width = 1.0 / 48.0;
                let metres = (foot(contact - width) - foot(contact + width)) / (2.0 * width);
                if metres > 0.1 { return Ok(Self { clip, length, contact, metres }); }
            }
            prev = next;
        }
        Err("no support stroke in a walking capture".into())
    }
    // A toe's peak speed at midstance is not a full cycle distance.
    // Slow the capture around both planted feet and recover time in flight.
    // This leaves the shared distance phase and the two contacts aligned.
    fn running(&self, phase: f32, weight: f32, stride: f32) -> Layer {
        let local = phase - (phase * 2.).round() * 0.5;
        let ratio = stride / self.metres;
        self.layer(phase + local * (ratio - 1.) * (1. - ramp(0.075, 0.25, local.abs())), weight)
    }

    fn layer(&self, phase: f32, w: f32) -> Layer { Layer { clip: self.clip, t: (self.contact + phase) * self.length, looped: true, w } }
}

fn ramp(lo: f32, hi: f32, v: f32) -> f32 {
    let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The skeleton and captures every human shares.
pub struct Rig {
    pub character: Character,
    lib: Library,
    /// Rig joint index of each capture bone.
    joint: [usize; BONES],
    /// The rig's own skeleton (a broad-shouldered T-pose): the legs every
    /// person shares, and the cycles fitted to them.
    skeleton: Skeleton,
    /// Bind-space palm orientations for gripping a forward-facing prop.
    palms: [Quat; 2],
    /// The captures' rest pose, from the library's own skeleton.
    capture: [Vec3; BONES],
    walk: Cycle,
    jog: Cycle,
    /// Flat out: above jogging speed the legs and arms pump.
    sprint: Cycle,
    idle: usize,
    /// Crouched: walking low, and waiting low (kneeling by someone).
    crouch: Cycle,
    crouch_idle: usize,
    clips: BTreeMap<&'static str, usize>,
}

impl Rig {
    pub fn shared() -> Result<&'static Rig, String> {
        static RIG: OnceLock<Result<Rig, String>> = OnceLock::new();
        RIG.get_or_init(Rig::load).as_ref().map_err(|e| e.clone())
    }

    fn load() -> Result<Rig, String> {
        let character = Character::animation_rig_from_bytes(RIG_JSON, RIG_ANIM)?;
        let lib = Library::builtin()?;
        let mut joint = [0; BONES];
        let mut bind = [Vec3::ZERO; BONES];
        for (bone, name) in JOINTS {
            let (i, (_, m)) = character.joints().enumerate().find(|(_, (n, _))| *n == name).ok_or_else(|| format!("humans: the rig has no joint {name}"))?;
            joint[bone as usize] = i;
            bind[bone as usize] = m.w_axis.truncate();
        }
        // The captures' rest pose, from the library's own skeleton.
        let ual: serde_json::Value = serde_json::from_str(UAL).map_err(|e| format!("humans: ual.json: {e}"))?;
        let rest_of = |b: Bone| -> Result<Vec3, String> {
            let name = UAL_NAMES[b as usize];
            let a = ual["joints"][name].as_array().ok_or_else(|| format!("humans: ual.json has no joint {name}"))?;
            Ok(Vec3::new(a[0].as_f64().unwrap_or(0.0) as f32, a[1].as_f64().unwrap_or(0.0) as f32, a[2].as_f64().unwrap_or(0.0) as f32))
        };
        let mut capture = [Vec3::ZERO; BONES];
        for (bone, _) in JOINTS { capture[bone as usize] = rest_of(bone)?; }
        let arms = body::reach::TwoHandHold::bind(character.joints()).ok_or("humans: incomplete arm rig")?;
        let skeleton = Skeleton::new(bind, &capture, arms);
        let palms = [false, true].map(|left| {
            let back = if left { Vec3::X } else { Vec3::NEG_X };
            let grip = Quat::from_mat3(&glam::Mat3::from_cols(Vec3::Z, back, Vec3::Z.cross(back)));
            grip * render::humans::hand_frame(left).inverse()
        });
        let bound = &skeleton.bound;
        let find = |n: &str| lib.clip(n).ok_or_else(|| format!("humans: no capture {n}"));
        let walk = Cycle::fit(&lib, bound, find("Walk_Loop")?)?;
        let jog = Cycle::fit(&lib, bound, find("Jog_Fwd_Loop")?)?;
        let sprint = Cycle::fit(&lib, bound, find("Sprint_Loop")?)?;
        let idle = find("Idle_Loop")?;
        let crouch = Cycle::fit(&lib, bound, find("Crouch_Fwd_Loop")?)?;
        let crouch_idle = find("Crouch_Idle_Loop")?;
        let mut clips = BTreeMap::new();
        for (pose, clip) in [("attack", "Sword_Attack"), ("punch", "Punch_Cross"), ("jab", "Punch_Jab"), ("hit", "Hit_Chest"), ("hit_head", "Hit_Head"), ("dead", "Death01"), ("down", "Death01"), ("cast", "Spell_Simple_Shoot"), ("roll", "Roll")] {
            clips.insert(pose, find(clip)?);
        }
        Ok(Rig { character, lib, joint, skeleton, palms, capture, walk, jog, sprint, idle, crouch, crouch_idle, clips })
    }

    /// A person's skeleton: the rig's with the spine, head and arms where
    /// that person's body has them (`Character::warp_human_joints`).
    fn skeleton_of(&self, person: &render::humans::Instance) -> Result<Skeleton, String> {
        let joints = self.character.warp_human_joints(person)?;
        let arms = body::reach::TwoHandHold::bind(joints.iter().map(|(name, bind)| (name.as_str(), *bind)))
            .ok_or("humans: incomplete fitted arm rig")?;
        Ok(Skeleton::new(std::array::from_fn(|b| joints[self.joint[b]].1.w_axis.truncate()), &self.capture, arms))
    }
}

/// One body's joints under the shared captures.
struct Skeleton {
    /// Each bone's bind position (what the palette moves), and the move from
    /// the bind (arms out or half down) to the captures' rest (arms down)
    /// that the poses start from.
    bind: [Vec3; BONES],
    to_rest: [Mat4; BONES],
    bound: Bound,
    arms: body::reach::TwoHandHold,
    /// Extra outward angle for relaxed arms, shared by this body's poses.
    arm_clearance: f32,
    /// Where this person's own chin lies from the rig's (metres).
    chin: Vec3,
}

impl Skeleton {
    fn new(bind: [Vec3; BONES], capture: &[Vec3; BONES], arms: body::reach::TwoHandHold) -> Self {
        // Turn each arm and leg segment onto the capture's direction, keeping
        // its length. The trunk, neck and collarbones stand as the body has
        // them: both rests are upright, and where one skeleton puts a joint
        // along the spine or how its collarbone points says nothing about
        // the pose (turning them hunched the back and raised the shoulders).
        let limb = |b: Bone| !matches!(b, Bone::Pelvis | Bone::Spine1 | Bone::Spine2 | Bone::Spine3 | Bone::Neck | Bone::Head | Bone::ClavicleL | Bone::ClavicleR);
        let mut turn = [Quat::IDENTITY; BONES];
        for (bone, _) in JOINTS {
            let b = bone as usize;
            turn[b] = match child(bone) {
                _ if !limb(bone) => Quat::IDENTITY,
                Some(c) => {
                    let rig = (bind[c as usize] - bind[b]).normalize_or_zero();
                    let cap = (capture[c as usize] - capture[b]).normalize_or_zero();
                    if rig == Vec3::ZERO || cap == Vec3::ZERO { Quat::IDENTITY } else { Quat::from_rotation_arc(rig, cap) }
                }
                _ => bone.parent().map_or(Quat::IDENTITY, |p| turn[p as usize]),
            };
        }
        let mut rest = [Vec3::ZERO; BONES];
        for (bone, _) in JOINTS {
            let b = bone as usize;
            rest[b] = match bone.parent() {
                Some(p) => rest[p as usize] + turn[p as usize] * (bind[b] - bind[p as usize]),
                None => bind[b],
            };
        }
        let to_rest: [Mat4; BONES] = std::array::from_fn(|b| Mat4::from_translation(rest[b]) * Mat4::from_quat(turn[b]) * Mat4::from_translation(-bind[b]));
        let spots: Vec<(Bone, [f32; 3])> = JOINTS.iter().map(|(bone, _)| (*bone, rest[*bone as usize].to_array())).collect();
        Skeleton { bind, to_rest, bound: Bound::from_joints(&spots), arms, arm_clearance: 0., chin: Vec3::ZERO }
    }

    fn rest(&self, b: Bone) -> Vec3 { self.bind[b as usize] }

    fn stature(&self) -> f32 {
        // The anatomical fitter scales arms uniformly about the shoulder.
        self.rest(Bone::HandL).distance(self.rest(Bone::LowerArmL))
            / Vec3::new(0.0712, -0.0624, 0.0972).length()
    }
}

/// The joints a game can ask where they are (`humans.joint`).
pub const JOINT_NAMES: &[(&str, Bone)] = &[("head", Bone::Head), ("neck", Bone::Neck), ("chest", Bone::Spine3), ("hips", Bone::Pelvis),
    ("shoulder_l", Bone::UpperArmL), ("shoulder_r", Bone::UpperArmR), ("elbow_l", Bone::LowerArmL), ("elbow_r", Bone::LowerArmR),
    ("hand_l", Bone::HandL), ("hand_r", Bone::HandR), ("knee_l", Bone::CalfL), ("knee_r", Bone::CalfR), ("foot_l", Bone::FootL), ("foot_r", Bone::FootR)];

/// The poses a game can ask for (`humans.set(id, {pose = ...})`).
pub const POSES: &[&str] = &["walk", "idle", "sit", "crouch", "feed", "rise", "wave", "reach", "raise", "strike", "aim", "hold", "shove", "attack", "punch", "jab", "hit", "hit_head", "dead", "down", "cast", "roll", "grab", "climb", "climb_up", "vault", "mount", "board", "pat", "push", "cycle", "balance"];

pub(crate) fn is_traversal(name: &str) -> bool {
    matches!(name, "grab" | "climb" | "climb_up" | "vault" | "mount" | "board" | "cycle")
}

// Metres per left-to-left cycle on the reference skeleton.
const JOG_STRIDE: f32 = 3.14;
const SPRINT_STRIDE: f32 = 3.92;

/// A person's gait between two ticks.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Gait { pub phase: f32, pub speed: f32 }

impl Gait {
    /// Wrap only the start so interpolation crosses midstance without reversing.
    pub fn wrapped(self) -> Self { Self { phase: self.phase.rem_euclid(1.), ..self } }

    pub fn advance(self, rig: &Rig, travel: f32, dt: f32, height: f32, zombie: bool, low: bool) -> Self {
        let speed = self.speed + (travel.abs() / dt.max(1e-4) - self.speed) * (1. - (-dt / 0.08).exp());
        if travel.abs() <= 1e-5 { return Self { speed, ..self }; }
        let [w, j, r] = pose_blend(speed, zombie);
        let metres = if low { rig.crouch.metres }
            else if zombie { rig.walk.metres * w + rig.jog.metres * j + rig.sprint.metres * r }
            else { rig.walk.metres * w + JOG_STRIDE * j + SPRINT_STRIDE * r };
        let stride = metres * (if zombie { 0.7 } else { 1. }) * height * (speed / 0.85).clamp(0.2, 1.).sqrt();
        Self { phase: self.phase + travel / stride.max(0.05), speed }
    }

    pub fn lerp(self, to: Self, alpha: f32) -> Self {
        Self { phase: self.phase + (to.phase - self.phase) * alpha, speed: self.speed + (to.speed - self.speed) * alpha }
    }

    pub fn moving(self) -> f32 { (self.speed / 0.6).clamp(0., 1.) }
}

/// Two wrist contacts for a held prop. Grip and support are expressed in
/// metres, relative to the right shoulder and the primary wrist respectively.
#[derive(Clone, Copy, Debug)]
pub struct Hold {
    pub grip: Vec3,
    pub support: Vec3,
    pub pitch: f32,
}

impl Default for Hold {
    fn default() -> Self {
        Self { grip: Vec3::new(0.08, -0.22, 0.24), support: Vec3::new(0.075, 0.02, 0.16), pitch: 0.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SeatedActivity { Rest, Chat, Phone, Type, Cat, Hold, Ride, Table }

/// Continuous controls for sitting at a desk or table. Head and eyes are
/// separate so the eyes can acquire a target before the body turns.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TablePose {
    pub head: Vec3,
    pub eyes: Vec3,
    pub lean: f32,
    pub lift: f32,
    pub reach: f32,
    pub push: f32,
    pub pinch: f32,
    pub curve: f32,
    pub chin: f32,
    pub stroke: f32,
    pub smile: f32,
    pub brow: f32,
    pub lids: f32,
    pub smirk: f32,
    pub tension: f32,
}

impl TablePose {
    // Both hands drape over the same rounded edge. Open the thumb and
    // adjust for the differing lengths and radii of the four pads.
    fn fingers(self, t: f32, stature: f32) -> [[Vec3; 5]; 2] {
        let dh = stature - 1.75;
        let flat = 1. - self.curve;
        let rest = [
            Vec3::new(-0.54 - 0.15 * dh, 0.05, 0.12),
            Vec3::new(0.27, 0.47, 0.155),
            Vec3::new(0.30 + 0.014 * flat + 0.05 * dh, 0.56, 0.026),
            Vec3::new(0.285 + 0.026 * flat + 0.03 * dh, 0.58, -0.058),
            Vec3::new(0.17 + 0.031 * flat - 0.10 * dh, 0.58, -0.16),
        ];
        let mut hands = [rest; 2];
        let pinch = self.pinch;
        let grip = [
            Vec3::new(-0.18 + 0.11 * pinch, 0.16, 0.43),
            Vec3::new(0.42 - 0.23 * pinch, 0.50 - 0.23 * pinch, 0.18),
            Vec3::new(0.42 - 0.25 * pinch, 0.43 - 0.16 * pinch, 0.02),
            Vec3::new(0.45 - 0.22 * pinch, 0.49 - 0.18 * pinch, -0.03),
            Vec3::new(0.53 - 0.24 * pinch, 0.54 - 0.18 * pinch, -0.07),
        ];
        let push = ramp(0., 0.48, self.push);
        for (i, finger) in rest.into_iter().enumerate() {
            // Stagger the release of the pads. Keep the two centre
            // fingers straighter behind a stack while pushing.
            let delay = 0.04 * i as f32;
            let press = if i == 0 {
                Vec3::new(-0.20, 0.12, 0.30)
            } else {
                Vec3::new(0.32 + delay, 0.34 + delay, finger.z * 0.8)
            };
            hands[0][i] = finger
                .lerp(press, ramp(delay, 1., push))
                .lerp(Vec3::new(0.48, 0.73, finger.z), self.lift);
            hands[1][i] = finger.lerp(grip[i], ramp(delay, 1., self.reach));
        }
        // Brief, uneven index taps with the wrist and other pads planted.
        let beat = (t + 0.35 * (t * 0.63).sin()).rem_euclid(9.7);
        let tap = |at| ramp(at, at + 0.15, beat) * (1. - ramp(at + 0.15, at + 0.24, beat));
        hands[0][1].x -= (0.105 * tap(1.0) + 0.058 * tap(1.33)) * (1. - push.max(self.lift));
        hands[1][1].x -= 0.065 * tap(6.7) * (1. - self.reach);
        // The pad of the index traces the jaw. Keep the thumb open
        // underneath it and fold the remaining fingers progressively.
        if self.chin > 0. {
            let curl = [
                Vec3::new(-0.22, 0.15, 0.21),
                Vec3::new(0.23 + self.stroke * 0.025, 0.28, 0.16),
                Vec3::new(0.49, 0.65, 0.035),
                Vec3::new(0.69, 0.86, -0.045),
                Vec3::new(0.74, 0.95, -0.11),
            ];
            for (digit, to) in hands[0].iter_mut().zip(curl) {
                *digit = digit.lerp(to, ramp(0.04, 0.85, self.chin));
            }
        }
        hands
    }

    fn lerp(self, to: Self, alpha: f32) -> Self {
        let mix = |x: f32, y: f32| x + (y - x) * alpha;
        Self {
            head: self.head.lerp(to.head, alpha),
            eyes: self.eyes.lerp(to.eyes, alpha),
            lean: mix(self.lean, to.lean), lift: mix(self.lift, to.lift),
            reach: mix(self.reach, to.reach), smile: mix(self.smile, to.smile),
            push: mix(self.push, to.push),
            pinch: mix(self.pinch, to.pinch),
            curve: mix(self.curve, to.curve),
            chin: mix(self.chin, to.chin),
            stroke: mix(self.stroke, to.stroke),
            brow: mix(self.brow, to.brow),
            lids: mix(self.lids, to.lids),
            smirk: mix(self.smirk, to.smirk),
            tension: mix(self.tension, to.tension),
        }
    }
}

/// Authored chair height in metres. The game supplies the resident's clock,
/// independent of which actor slot a returning visitor sees.
#[derive(Clone, Copy, Debug)]
struct Seated {
    table: TablePose,
    activity: SeatedActivity,
    seconds: f32,
    gaze: f32,
    speaking: f32,
    height: f32,
}

impl Seated {
    fn sample(self, previous: Option<Self>, alpha: f32) -> Self {
        let Some(p) = previous else { return self };
        if self.activity != p.activity || (self.seconds-p.seconds).abs() > 0.5 { return self; }
        Self {
            table: p.table.lerp(self.table, alpha),
            seconds: p.seconds + (self.seconds - p.seconds) * alpha,
            gaze: p.gaze + (self.gaze - p.gaze) * alpha,
            speaking: p.speaking + (self.speaking - p.speaking) * alpha,
            ..self
        }
    }
}

/// A person's own shirt and skin colour (sRGB), over their look's, in a
/// pool with `dye = true`.
pub type Dye = [Option<[f32; 3]>; 2];

#[derive(Clone, Debug)]
pub struct Person {
    /// Shirt and skin colour over the look ([`Dye`]).
    pub dye: Dye,
    pub pool: String,
    slot: usize,
    pub look: usize,
    /// Relative to the slot's shared fitted body. Also scales joints and physics.
    size: Vec3,
    resident: Option<usize>,
    pub pos: Vec3,
    pub yaw: f32,
    visible: bool,
    prev_pos: Vec3,
    prev_yaw: f32,
    /// The legs' turn from the facing towards where they walk (radians):
    /// strafing walks the legs sideways under a body that keeps aiming.
    legs: f32,
    prev_legs: f32,
    pub(crate) motion: bool,
    pub(crate) grounded: bool,
    /// World velocity of what the feet stand on (a car's roof): moving
    /// with it is not walking.
    pub(crate) floor: Vec3,
    response: motion::Response,
    from: Gait,
    to: Gait,
    pub pose: String,
    pub hold: Hold,
    prev_hold: Hold,
    /// Where a cyclist's hips, chest, hands and feet go (`pose = "cycle"`).
    pub ride: cycle::Ride,
    prev_ride: cycle::Ride,
    seated: Option<Seated>,
    prev_seated: Option<Seated>,
    /// Progress through the pose, 0..1 (an attack's swing, a fall).
    pub t: f32,
    prev_t: f32,
    /// Out of breath, 0..1, over any pose: bent over, the chest heaving,
    /// the arms hanging (`humans.set(id, {tired = ...})`).
    pub tired: f32,
    prev_tired: f32,
    /// Wound up for a heavy blow, -1..1: the chest turns the right shoulder
    /// back and leans away (1), or follows through past the front (< 0)
    /// (`humans.set(id, {coil = ...})`).
    pub coil: f32,
    prev_coil: f32,
    /// A blow's jolt on the upper body (pitch, roll in radians) and its
    /// spring's speed: `humans.hit` kicks it, it swings back by itself.
    jolt: Vec2,
    prev_jolt: Vec2,
    jolt_v: Vec2,
    /// Optional dialogue envelope, consumed by react in this simulation tick.
    pub(crate) voice: Option<f32>,
    prev_mood: FaceMood,
    prev_gaze: Gaze,
    pub(crate) gaze: Gaze,
    mood: FaceMood,
    prev_age: f32,
    /// Seconds alive (idle sway, the zombie lurch).
    age: f32,
    /// Moved since the last tick.
    fresh: bool,
}

/// Metres from the feet to the eyes of someone of average height: enough to
/// say where the head turns, the eyes are aimed from where they are.
const EYES: f32 = 1.65;

/// What someone watches. The eyes jump to it, the head follows more slowly
/// and only part of the way.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Gaze {
    /// The point in the world a game asks them to look at.
    pub wanted: Option<Vec3>,
    /// Where the eyes are on their way to it.
    target: Vec3,
    /// How much of the gaze is on it, 0 to 1.
    weight: f32,
    /// The head's turn to the left and down, radians.
    head: Vec2,
}

impl Gaze {
    fn lerp(self, to: Self, alpha: f32) -> Self {
        // Before anything was watched there is no point to come from.
        let from = if self.weight > 0. { self.target } else { to.target };
        Self { wanted: to.wanted, target: from.lerp(to.target, alpha), weight: self.weight + (to.weight - self.weight) * alpha, head: self.head.lerp(to.head, alpha) }
    }

    fn step(&mut self, eyes: Vec3, yaw: f32, dt: f32) {
        let ease = |tau: f32| 1. - (-dt / tau).exp();
        if let Some(wanted) = self.wanted {
            self.target = if self.weight > 0. { self.target.lerp(wanted, ease(0.03)) } else { wanted };
        }
        let to = Quat::from_rotation_y(-yaw) * (self.target - eyes);
        let side = to.x.atan2(to.z);
        let down = -to.y.atan2(to.x.hypot(to.z));
        // Nobody looks at what is behind them without turning round.
        let seen = if self.wanted.is_some() { 1. - ramp(1.5, 2.1, side.abs()) } else { 0. };
        self.weight += (seen - self.weight) * ease(0.07);
        // Small turns are left to the eyes.
        let turn = |angle: f32, share: f32, most: f32| angle.signum() * ((angle.abs() - 0.10).max(0.) * share).min(most);
        let head = Vec2::new(turn(side, 0.8, 1.05), turn(down, 0.6, 0.45)) * seen;
        self.head = self.head.lerp(head, ease(0.16));
        if self.wanted.is_none() && self.weight < 1e-3 && self.head.length() < 1e-3 {
            *self = Self::default();
        }
    }

    /// `FaceMood::focus` for a target in the body's own space, from where the
    /// posed head has the eyes.
    fn eyes(self, target: Vec3, rig: &Rig, body: &Skeleton, palette: &[Mat4]) -> Vec3 {
        let head = palette[rig.joint[Bone::Head as usize]];
        let h = body.stature();
        let from = head.transform_point3(body.rest(Bone::Head) + Vec3::new(0., 0.026, 0.050) * h);
        let to = head.to_scale_rotation_translation().1.normalize().inverse() * (target - from);
        // A little of the restless wandering of the eyes stays.
        Vec3::new(to.x.atan2(to.z), -to.y.atan2(to.x.hypot(to.z)), 0.94 * self.weight)
    }
}

impl Person {
    // The previous pose's progress and hand target have a different meaning.
    pub(crate) fn start_traversal(&mut self) {
        self.prev_t = self.t;
        self.prev_hold = self.hold;
    }

    pub(crate) fn set_pose(&mut self, name: String) {
        if name != "sit" { self.seated = None; }
        self.pose = name;
    }

    fn face_mood(&self, alpha: f32) -> FaceMood {
        let mut mood = self.prev_mood.lerp(self.mood, alpha);
        if let Some(s) = self.seated.filter(|s| s.activity == SeatedActivity::Table) {
            let a = s.sample(self.prev_seated, alpha).table;
            mood.greeting = a.smile;
            mood.brow = a.brow;
            mood.lids = a.lids;
            mood.smirk = a.smirk;
            mood.strain = mood.strain.max(a.tension);
            mood.focus = Vec3::new(a.eyes.x, a.eyes.y, 1.);
        }
        if self.pose == "pat" {
            // Borrow the smile and narrower lids, without the body sway
            // or residual arm wave that a full greeting would trigger.
            mood.greeting = 0.85 * ramp(0., 1., self.prev_t + (self.t - self.prev_t) * alpha);
        }
        mood
    }

    pub(crate) fn seated(&mut self, mode: &str, seconds: f32, gaze: f32, speaking: f32, height: f32) -> Result<bool, String> {
        let activity = match mode {
            "rest" => SeatedActivity::Rest,
            "chat" => SeatedActivity::Chat,
            "phone" => SeatedActivity::Phone,
            "type" => SeatedActivity::Type,
            "cat" => SeatedActivity::Cat,
            "hold" => SeatedActivity::Hold,
            "ride" => SeatedActivity::Ride,
            _ => return Err("humans.seated expects rest, chat, phone, type, cat, hold or ride".into()),
        };
        if ![seconds, gaze, speaking, height].iter().all(|v| v.is_finite()) || !(0.25..=0.85).contains(&height) {
            return Err("humans.seated needs finite motion values and a seat height of 0.25..0.85 metres".into());
        }
        if self.pose != "sit" { return Ok(false); }
        self.seated = Some(Seated {activity, table: TablePose::default(), seconds, gaze:gaze.clamp(-1.35,1.35),
            speaking:speaking.clamp(0.,1.), height});
        Ok(true)
    }

    pub(crate) fn at_table(
        &mut self,
        seconds: f32,
        height: f32,
        mut a: TablePose,
    ) -> Result<bool, String> {
        if !a.head.is_finite()
            || !a.eyes.is_finite()
            || ![
                seconds, height, a.lean, a.lift, a.reach, a.push, a.pinch, a.curve, a.smile, a.brow,
                a.chin, a.stroke, a.lids, a.smirk, a.tension,
            ]
            .into_iter()
            .all(f32::is_finite)
            || !(0.25..=0.85).contains(&height)
        {
            return Err("humans.at_table needs finite values and seat height 0.25..0.85 m".into());
        }
        if self.pose != "sit" { return Ok(false); }
        a.head = a.head.clamp(Vec3::new(-1.35, -0.5, -0.35), Vec3::new(1.35, 0.85, 0.35));
        a.lean = a.lean.clamp(-0.16, 0.4);
        a.lift = a.lift.clamp(0., 1.);
        a.reach = a.reach.clamp(0., 1.);
        a.push = a.push.clamp(0., 1.);
        a.pinch = a.pinch.clamp(0., 1.);
        a.curve = a.curve.clamp(0., 1.);
        a.smile = a.smile.clamp(0., 1.);
        a.brow = a.brow.clamp(-1., 1.);
        a.chin = a.chin.clamp(0., 1.);
        a.stroke = a.stroke.clamp(-1., 1.);
        a.lids = a.lids.clamp(0., 1.);
        a.smirk = a.smirk.clamp(-1., 1.);
        a.tension = a.tension.clamp(0., 1.);
        self.seated = Some(Seated {activity: SeatedActivity::Table, table: a,
            seconds, gaze: a.head.x, speaking: 0., height});
        Ok(true)
    }

    fn react(&mut self, dt: f32) {
        self.prev_mood = self.mood;
        let flinch = match self.pose.as_str() {
            "hit" | "hit_head" => 1. - ramp(0.1, 0.8, self.t),
            _ => 0.,
        }.max((self.jolt.length() * 3.).min(1.));
        // A recorded line can overlay any pose. Ordinary seated conversations
        // use their speaking channel for turn taking, not recorded dialogue.
        let line = self.voice.take().or_else(|| {
            self.seated.filter(|s| s.activity == SeatedActivity::Cat).map(|s| s.speaking)
        });
        let voice = line.unwrap_or(0.);
        let target = FaceMood {
            focus: Vec3::ZERO,
            brow: 0.,
            lids: 0.,
            smirk: 0.,
            greeting: f32::from(self.pose == "wave"),
            voice,
            emphasis: (voice * 1.6).min(1.),
            strain: self.tired.clamp(0., 1.),
            flinch,
            asleep: match self.pose.as_str() {
                "down" => 1.,
                "dead" => ramp(0., 0.45, self.t),
                "rise" => 1. - ramp(0., 0.25, self.t),
                _ => 0.,
            },
        };
        // A startle closes the lids quickly. The face relaxes more slowly.
        let tau = if flinch > self.mood.flinch { 0.035 } else { 0.17 };
        self.mood = self.mood.lerp(target, 1. - (-dt / tau).exp());
        // The jaw follows syllables, the brows and free hand follow phrases.
        self.mood.voice = voice;
        if line.is_none() {
            self.mood.emphasis = 0.;
        }
    }

    /// A hidden actor keeps its model and slot, e.g. while riding in a vehicle.
    pub fn set_visible(&mut self, visible: bool) {
        self.fresh |= visible && !self.visible;
        self.visible = visible;
    }
}

struct Pool {
    cfg: HumanPool,
    zombie: bool,
    /// Fitted people (empty without a renderer).
    models: Vec<Character>,
    /// Each of the pool's people's skeleton, made when first asked (the
    /// simulation poses the same bodies with or without a renderer).
    skeletons: OnceLock<Vec<Skeleton>>,
    /// One actor per slot, in the scene's skinning order.
    actors: Vec<ActorHandle>,
    used: Vec<bool>,
    /// Slots that have an actor: all of them, unless the device could not
    /// hold that many (then the first `cap`).
    cap: usize,
    distant: crate::distant_humans::Distant,
    /// Each actor's own materials and the look and dye they are dressed in now.
    wardrobe: Vec<(assets::skinned::StreetMaterials, Option<(usize, Dye)>)>,
    looks: Vec<render::humans::Instance>,
}

/// A distant resident: its mesh and, per frame, its positions and normals.
type StreetFrames = (assets::skinned::FarMesh, Vec<(Vec<Vec3>, Vec<Vec3>)>);

/// How many different people a pool really fits. A browser fitted each one on
/// its one page thread before the first frame (25 people took 150 s in Dead
/// Miles): fewer there.
pub(crate) fn fitted_variety(c: &HumanPool) -> usize {
    if cfg!(target_arch = "wasm32") && c.distant == 0 { c.variety.min(BROWSER_VARIETY) } else { c.variety }.max(1)
}

/// Fit person `k` of `cfg`'s pool `name`, for a recording
/// ([`crate::ahead`]).
pub(crate) fn fit_ahead(cfg: &HumanPool, name: &str, k: usize) -> Result<(), String> {
    let mut people = Humans::new(&BTreeMap::from([(name.to_string(), cfg.clone())]));
    let pool = people.pools.get_mut(name).ok_or("no such pool")?;
    let model = pool.fit(name, k)?;
    if cfg.distant > 0 {
        // Only this body's own model is needed.
        render::precook::scope(&pool.key("street", name, k), || {
            render::precook::step(&format!("street frames {}", model.vertex_count()), || Rig::shared().map(|rig| pool.street_frames(rig, &model, name, k)).expect("the shared rig"));
        });
    }
    Ok(())
}

/// People halfway into the scene.
struct Attaching {
    first_instance: usize,
    palettes: Vec<Vec<Mat4>>,
    /// Every actor is in.
    standing: bool,
    /// Pools whose crowd is in, and the street bodies of the next one.
    crowds: usize,
    bodies: Vec<StreetFrames>,
}

#[derive(Default)]
pub struct Humans {
    pools: BTreeMap<String, Pool>,
    pub people: BTreeMap<u32, Person>,
    next: u32,
    /// Actors are in the scene (fitted and added once a renderer is wanted).
    attached: bool,
    /// Between two pieces of joining the scene ([`Humans::attach_next`]).
    attaching: Option<Attaching>,
    /// What [`Humans::attach`] has to say.
    note: Option<String>,
    palettes: Vec<Vec<Mat4>>,
    /// The first actor's skinning index (0 unless the scene had others).
    first_actor: usize,
    error: Option<String>,
    /// The limp (`humans.ragdoll`), by person.
    dolls: crate::ragdoll::Dolls,
    /// An online follower's limp people: the host's posed joints (model
    /// space, `JOINTS` order) and the centre under the hips.
    mirrored_dolls: BTreeMap<u32, (Vec<Mat4>, Vec3)>,
}

/// The facing of a human with `yaw`: 0 faces +z, a quarter turn faces +x.
fn model_transform(pos: Vec3, yaw: f32) -> Affine3A { Affine3A::from_rotation_translation(Quat::from_rotation_y(yaw), pos) }

fn hash(a: u64, b: u64) -> u64 {
    let mut x = a.wrapping_mul(0x9e3779b97f4a7c15) ^ b.wrapping_add(0x632be59bd9b4e019);
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51afd7ed558ccd);
    x ^ (x >> 29)
}

impl Pool {
    fn dna(&self, name: &str, k: usize) -> (u64, render::humans::Dna) {
        // An authored anatomy can travel from a portrait pool to a game
        // under a different name. Preserve the legacy pool salt otherwise.
        let family = if self.cfg.anatomy.is_some() {
            self.cfg.seed
        } else {
            hash(self.cfg.seed, name.bytes().fold(0u64, |a, b| a.wrapping_mul(31).wrapping_add(b as u64)))
        };
        let seed = hash(family, k as u64);
        let mut dna = if self.cfg.anatomy.is_some() {
            render::humans::Dna::population(seed, self.cfg.height)
        } else {
            render::humans::Dna::seeded(seed, self.cfg.height)
        };
        let sample = |[lo, hi]: [f32; 2], channel| {
            if self.cfg.anatomy.is_some() {
                return render::humans::seeded_height(hash(seed, channel), [lo, hi]);
            }
            lo + (hi - lo) * (hash(seed, channel) % 10000) as f32 / 9999.
        };
        if let Some(range) = self.cfg.weight { dna.weight_kg = sample(range, 1); }
        if let Some(range) = self.cfg.muscle { dna.muscle = sample(range, 2); }
        if let Some(range) = self.cfg.shape { dna.shape = sample(range, 3); }
        if let Some(range) = self.cfg.androgen { dna.androgen = sample(range, 4); }
        if let Some(range) = self.cfg.frame { dna.frame = sample(range, 5); }
        if let Some(range) = self.cfg.fat_distribution { dna.fat_distribution = sample(range, 6); }
        if let Some(range) = self.cfg.angularity { dna.angularity = sample(range, 7); }
        if let Some([lo, hi]) = self.cfg.age {
            dna.age_years = lo + (hi - lo) * (hash(self.cfg.seed ^ 0xa9e, k as u64) % 1000) as f32 / 999.;
        }
        (seed, dna)
    }

    /// The pool's `k`th person, from its seed and name.
    fn person(&self, name: &str, k: usize) -> render::humans::Instance {
        let (seed, dna) = self.dna(name, k);
        let shirt = self.cfg.shirt.as_deref().and_then(parse_rgb);
        let person = render::humans::Instance::from_dna(seed, Vec3::ZERO, 0.0, dna, shirt);
        let person = self.cfg.garment.map_or(person, |g| person.with_garment(g));
        self.cfg.hair.map_or(person, |style| person.with_hair(style))
    }

    fn anatomy(&self, name: &str, k: usize) -> Option<render::humans::Anatomy> {
        self.cfg.anatomy.map(|factors| {
            let (seed, dna) = self.dna(name, k);
            factors.resolve(seed, dna)
        })
    }

    fn look_count(&self) -> usize { self.cfg.variety.max(1) * if self.cfg.distant > 0 { 8 } else { 1 } }

    fn street_look(&self, name: &str, k: usize) -> render::humans::Instance {
        let body = k % self.cfg.variety.max(1);
        let person = self.person(name, body).street_body(body);
        let person = match (&self.cfg.tailoring, self.cfg.hair) {
            (Some(_), Some(style)) => person.with_hair(style),
            _ => person,
        };
        self.cfg.garment.map_or(person, |g| person.with_garment(g)).street_palette(&self.person(name, k + 257), self.cfg.shirt.is_none().then_some(k))
    }

    fn street_size(&self, name: &str, k: usize) -> Vec3 {
        let source = self.person(name, k % self.cfg.variety.max(1)).body_scale();
        self.person(name, k + 733).body_scale() / source
    }

    /// Person `k` fitted. Its heavy steps may have been made ahead
    /// ([`crate::ahead`]).
    fn fit(&self, name: &str, k: usize) -> Result<Character, String> {
        let rig = Rig::shared()?;
        let skin = self.cfg.skin.as_deref().and_then(parse_rgb);
        let street = self.cfg.distant > 0;
        let person = if street { self.street_look(name, k) } else { self.person(name, k) };
        let mut style = self.cfg.tailoring.as_ref().map(|p| p.resolve()).transpose()?;
        if let Some(profile) = self.anatomy(name, k) {
            style.get_or_insert_with(Default::default).anatomy = Some(profile);
        }
        if self.cfg.look.is_some() { style.get_or_insert_with(Default::default).look = self.cfg.look; }
        if self.cfg.features.is_some() { style.get_or_insert_with(Default::default).features = self.cfg.features; }
        let fingers = self.cfg.fingers && !street;
        let mut model = render::precook::scope(&self.key("person", name, k), || {
            rig.character.warp_human_styled(&person, skin, None, self.cfg.gripping && !fingers, !street, style.as_ref())
        })?;
        if fingers { model.articulate_fingers(person.body_scale().y)?; }
        Ok(model)
    }

    /// A precook scope: everything person `k` is made from.
    fn key(&self, what: &str, name: &str, k: usize) -> String { format!("{what}/{name}/{k}/{:?}", self.cfg) }

    /// [`Pool::street_frames`], perhaps made ahead.
    fn street(&self, rig: &Rig, name: &str, body: usize) -> StreetFrames {
        render::precook::scope(&self.key("street", name, body), || {
            let model = &self.models[body % self.models.len()];
            render::precook::step(&format!("street frames {}", model.vertex_count()), || self.street_frames(rig, model, name, body))
        })
    }

    /// The distant resident of `body`: that body's own fitted model cut to
    /// about `STREET_TRIANGLES`, posed on its own skeleton by the same
    /// walking, jogging and sprinting captures as its fitted counterpart.
    fn street_frames(&self, rig: &Rig, model: &Character, name: &str, body: usize) -> StreetFrames {
        let far = model.far_mesh(STREET_TRIANGLES, street_channel, Some((3, &[0, 1, 2])));
        let skeleton = self.skeleton(rig, name, body);
        let mut palette = vec![Mat4::IDENTITY; model.joint_count];
        let frames = (0..=STANDING).map(|k| {
            let speed = STREET_SPEEDS.get(k / STREET_FRAMES).copied().unwrap_or(0.);
            let gait = Gait { phase: (k % STREET_FRAMES) as f32 / STREET_FRAMES as f32, speed };
            let p = Person::posed(name, body, gait);
            pose(rig, skeleton, &p, self.zombie, 1.0, &mut palette);
            model.pose_face(&mut palette, 0.);
            far.pose(&palette)
        }).collect();
        (far, frames)
    }

    /// The skeleton of the person in `slot`.
    fn skeleton<'a>(&'a self, rig: &'a Rig, name: &str, slot: usize) -> &'a Skeleton {
        let all = self.skeletons.get_or_init(|| (0..self.cfg.variety.max(1)).filter_map(|k| {
            let person = self.person(name, k);
            let mut skeleton = rig.skeleton_of(&person).ok()?;
            skeleton.chin = Character::warp_human_chin(&person, &self.cfg.features.unwrap_or_default());
            if let Some(profile) = self.anatomy(name, k) {
                let (soft, muscle) = profile.composition(&person);
                let [waist, hips, ..] = profile.contour();
                skeleton.arm_clearance = (0.075 * soft + 0.045 * muscle + 0.024 * waist.max(hips)).max(0.);
            }
            Some(skeleton)
        }).collect());
        all.get(slot % self.cfg.variety.max(1)).unwrap_or(&rig.skeleton)
    }
}

impl Person {
    /// A person standing at the origin in `gait`, for baking poses.
    fn posed(pool: &str, slot: usize, gait: Gait) -> Self {
        Person { dye: [None; 2], pool: pool.to_string(), slot, look: slot, size: Vec3::ONE, resident: None, pos: Vec3::ZERO, yaw: 0.0, visible: true, prev_pos: Vec3::ZERO, prev_yaw: 0.0, legs: 0.0, prev_legs: 0.0, motion: false, grounded: true, floor: Vec3::ZERO, response: Default::default(), from: gait, to: gait, pose: "walk".into(), hold: Hold::default(), prev_hold: Hold::default(), ride: cycle::Ride::default(), prev_ride: cycle::Ride::default(), seated: None, prev_seated: None, t: 0.0, prev_t: 0.0, tired: 0.0, prev_tired: 0.0, coil: 0.0, prev_coil: 0.0, jolt: Vec2::ZERO, prev_jolt: Vec2::ZERO, jolt_v: Vec2::ZERO, voice: None, prev_mood: FaceMood::default(), prev_gaze: Gaze::default(), gaze: Gaze::default(), mood: FaceMood::default(), prev_age: 0., age: 0.0, fresh: false }
    }
}

impl Humans {
    /// The skeleton `p` is posed on.
    fn skeleton<'a>(&'a self, rig: &'a Rig, p: &Person) -> &'a Skeleton {
        self.pools.get(&p.pool).map_or(&rig.skeleton, |pool| pool.skeleton(rig, &p.pool, p.slot))
    }

    pub fn new(cfg: &BTreeMap<String, HumanPool>) -> Self {
        let fitted = |c: &HumanPool| HumanPool { variety: fitted_variety(c), ..c.clone() };
        let pools = cfg.iter().map(|(name, c)| (name.clone(), Pool { zombie: c.style == "zombie", cfg: fitted(c), models: Vec::new(), skeletons: OnceLock::new(), actors: Vec::new(), used: vec![false; c.count], cap: c.count, distant: Default::default(), wardrobe: Vec::new(), looks: Vec::new() })).collect();
        let mut humans = Self { pools, next: 1, ..Default::default() };
        for (name, pool) in &mut humans.pools {
            if pool.cfg.distant > 0 {
                // Stride length depends on stature even before a scene is attached.
                pool.distant = crate::distant_humans::Distant::new((0..pool.look_count()).map(|i| pool.street_size(name, i)).collect());
            }
        }
        humans
    }

    pub fn is_empty(&self) -> bool { self.pools.is_empty() }

    /// Resolve a roster look without occupying an actor slot.
    pub(crate) fn fitted_profile(&self, name: &str, look: usize) -> Result<(render::humans::Instance, [f32; 3]), String> {
        let pool = self.pools.get(name).ok_or_else(|| format!("unknown human pool {name:?}"))?;
        if look >= pool.look_count() { return Err(format!("look outside 0..{}", pool.look_count())); }
        let person = if pool.cfg.distant > 0 { pool.street_look(name, look) } else { pool.person(name, look) };
        let skin = pool.cfg.skin.as_deref().and_then(parse_rgb).unwrap_or_else(|| person.skin_color().into());
        Ok((person, skin))
    }

    pub fn spawn(&mut self, pool: &str, pos: Vec3, yaw: f32) -> Result<Option<u32>, String> {
        self.spawn_with_look(pool, pos, yaw, None, None)
    }

    pub fn spawn_with_look(&mut self, pool: &str, pos: Vec3, yaw: f32, look: Option<usize>, resident: Option<usize>) -> Result<Option<u32>, String> {
        if !self.pools.contains_key(pool) {
            let names: Vec<_> = self.pools.keys().cloned().collect();
            return Err(format!("humans.spawn: no pool {pool:?} (game.toml has {})", if names.is_empty() { "none: add [humans.NAME]".into() } else { names.join(", ") }));
        }
        let p = self.pools.get_mut(pool).unwrap();
        let variety = p.cfg.variety.max(1);
        if look.is_some_and(|i| i >= p.look_count()) { return Err(format!("humans.spawn: look outside 0..{}", p.look_count())); }
        let Some(slot) = (0..p.cap).find(|&i| !p.used[i] && look.is_none_or(|k| i % variety == k % variety)) else { return Ok(None) };
        p.used[slot] = true;
        let gait = resident.and_then(|key| p.distant.last(key)).map_or(Gait::default(), |last| last.gait);
        if let Some(key) = resident { p.distant.set_fitted(key, true); }
        let look = look.unwrap_or(slot % variety);
        let size = p.distant.size(look);
        let id = self.next;
        self.next += 1;
        let age = (hash(id as u64, 7) % 1000) as f32 * 0.01;
        self.people.insert(id, Person { dye: [None; 2], pool: pool.to_string(), slot, look, size, resident, pos, yaw, visible: true, prev_pos: pos, prev_yaw: yaw, legs: 0.0, prev_legs: 0.0, motion: false, grounded: true, floor: Vec3::ZERO, response: Default::default(), from: gait, to: gait, pose: "walk".into(), hold: Hold::default(), prev_hold: Hold::default(), ride: cycle::Ride::default(), prev_ride: cycle::Ride::default(), seated: None, prev_seated: None, t: 0.0, prev_t: 0.0, tired: 0.0, prev_tired: 0.0, coil: 0.0, prev_coil: 0.0, jolt: Vec2::ZERO, prev_jolt: Vec2::ZERO, jolt_v: Vec2::ZERO, voice: None, prev_mood: FaceMood::default(), prev_gaze: Gaze::default(), gaze: Gaze::default(), mood: FaceMood::default(), prev_age: age, age, fresh: true });
        Ok(Some(id))
    }

    /// Draw a person larger or smaller than their fitted body (joints and
    /// limp physics follow): a game whose figures are bigger than life.
    pub fn scale(&mut self, id: u32, k: f32) {
        if let Some(p) = self.people.get_mut(&id) { p.size *= k; }
    }

    pub fn remove(&mut self, id: u32) -> bool {
        self.dolls.remove(id);
        self.mirrored_dolls.remove(&id);
        let Some(p) = self.people.remove(&id) else { return false };
        if let Some(pool) = self.pools.get_mut(&p.pool) {
            pool.used[p.slot] = false;
            if let Some(key) = p.resident {
                if !p.fresh { pool.distant.resume(key, p.pos, p.yaw, p.to); }
                pool.distant.set_fitted(key, false);
            }
        }
        true
    }

    pub fn clear(&mut self) {
        for p in self.pools.values_mut() { p.used.fill(false); p.distant.clear(); }
        self.people.clear();
        self.dolls.clear();
        self.mirrored_dolls.clear();
    }

    /// Free and total slots of a pool.
    pub fn room(&self, pool: &str) -> Option<(usize, usize)> {
        self.pools.get(pool).map(|p| (p.used[..p.cap].iter().filter(|u| !**u).count(), p.cap))
    }

    pub(crate) fn body_room(&self, name: &str, body: usize) -> Option<(usize, usize)> {
        let p = self.pools.get(name)?;
        let step = p.cfg.variety.max(1);
        if body >= step { return None; }
        let slots = (body..p.cap).step_by(step);
        Some((slots.clone().filter(|&i| !p.used[i]).count(), slots.count()))
    }

    pub(crate) fn distant_limits(&self, name: &str) -> Option<(usize, usize, usize)> {
        self.pools.get(name).map(|p| (p.cfg.distant, p.cfg.variety.max(1), p.look_count()))
    }

    /// Dimensions of the presented look, independent of an actor slot or pose.
    pub(crate) fn measure(&self, name: &str, look: usize) -> Result<[f32; 4], String> {
        let pool = self.pools.get(name).ok_or_else(|| format!("unknown human pool {name:?}"))?;
        if look >= pool.look_count() { return Err(format!("look outside 0..{}", pool.look_count())); }
        let body = pool.person(name, look % pool.cfg.variety.max(1));
        // Distant and fitted residents apply the same per-look transform.
        let size = body.body_scale() * pool.distant.size(look);
        Ok([size.y, size.x / size.y, body.age_years(), body.muscle()])
    }

    /// Interpolated feet and appearance of a visible low-detail resident (one-based ID).
    pub fn distant_pose(&self, pool: &str, resident: usize, alpha: f32) -> Option<(Vec3, usize)> {
        self.pools.get(pool)?.distant.visible_pose(resident, alpha)
    }

    pub(crate) fn hide_distant(&mut self, pool: &str, resident: usize) -> bool {
        self.pools.get_mut(pool).is_some_and(|p| p.distant.hide(resident))
    }

    pub(crate) fn set_distant(&mut self, pool: &str, samples: Vec<crate::distant_humans::Sample>, seconds: f32) {
        self.pools.get_mut(pool).unwrap().distant.replace(samples, seconds);
    }

    /// Save the previous tick before game scripts change positions and poses.
    pub fn tick_start(&mut self) {
        for p in self.people.values_mut() {
            p.prev_pos = p.pos;
            p.prev_yaw = p.yaw;
            p.prev_t = p.t;
            p.prev_hold = p.hold;
            p.prev_ride = p.ride;
            p.prev_seated = p.seated;
            p.prev_tired = p.tired;
            p.prev_coil = p.coil;
        }
    }

    /// A simulation tick has run: the legs advance by how far each person moved.
    pub fn tick(&mut self, dt: f32) {
        let Ok(rig) = Rig::shared() else { return };
        for p in self.people.values_mut() {
            let zombie = self.pools.get(&p.pool).is_some_and(|pool| pool.zombie);
            if p.fresh && let Some(last) = p.resident.and_then(|id| self.pools[&p.pool].distant.last(id)) {
                // This person's previous tick was drawn by the crowd.
                p.prev_pos = last.pos;
                p.prev_yaw = last.yaw;
                p.to = last.gait;
                p.fresh = false;
            }
            let carried = p.floor * dt;
            let moved = (p.pos - p.prev_pos - carried).with_y(0.0);
            let teleport = p.fresh || (p.pos - p.prev_pos - carried).length_squared() > 9.0;
            if teleport {
                p.prev_pos = p.pos;
                p.prev_yaw = p.yaw;
            }
            p.from = p.to.wrapped();
            let distance = if teleport { 0.0 } else { moved.length() };
            let speed = distance / dt.max(1e-4);
            // Where the legs go, against where the body faces: sideways turns
            // the hips and legs that way (up to 75 degrees), further round
            // walks backwards with the legs turned the other way.
            let ahead = Vec3::new(p.yaw.sin(), 0.0, p.yaw.cos());
            let right = Vec3::new(p.yaw.cos(), 0.0, -p.yaw.sin());
            let a = if distance > 1e-4 && speed > 0.3 { moved.dot(right).atan2(moved.dot(ahead)) } else { 0.0 };
            let back = a.abs() > 1.75;
            let want = if back { a - PI * a.signum() } else { a }.clamp(-1.3, 1.3);
            p.prev_legs = p.legs;
            p.legs += (want - p.legs) * (1.0 - (-dt / 0.12).exp());
            p.to = p.from.advance(rig, if back { -distance } else { distance }, dt, p.size.y, zombie, matches!(p.pose.as_str(), "crouch" | "feed"));
            if p.motion && !teleport && matches!(p.pose.as_str(), "walk" | "idle" | "balance") {
                if !p.grounded { p.to.phase = p.from.phase; }
                p.response.step((p.pos - p.prev_pos - carried) / dt.max(1e-4), p.grounded, dt);
                // While the stride is fully hidden, prepare the closer foot
                // for contact a fraction of a cycle before midstance.
                if p.response.extending() && speed > 0.3 {
                    let stance = (p.from.phase * 2.).round() * 0.5;
                    p.from.phase = stance + if back { 0.055 } else { -0.055 };
                    p.to.phase = p.from.phase;
                }
            } else {
                p.response = Default::default();
            }
            // The jolt springs back, overshooting once: a sway, not a snap.
            p.prev_jolt = p.jolt;
            p.jolt_v += (-p.jolt * 140.0 - p.jolt_v * 11.0) * dt;
            p.jolt = (p.jolt + p.jolt_v * dt).clamp(Vec2::splat(-0.9), Vec2::splat(0.9));
            p.react(dt);
            p.prev_gaze = p.gaze;
            p.gaze.step(p.pos + Vec3::Y * EYES * p.size.y, p.yaw, dt);
            p.prev_age = p.age;
            p.age += dt;
            p.fresh = false;
        }
        for pool in self.pools.values_mut() { pool.distant.tick(dt, rig, pool.zombie); }
        self.dolls.tick(dt);
    }

    /// Person `id` goes limp as it stands, thrown by `push` (world, m/s):
    /// a ragdoll until it gets up (any pose but `dead` or `down`) or goes.
    pub fn ragdoll(&mut self, id: u32, push: Vec3) -> Result<bool, String> {
        self.ragdoll_with_motion(id, push, None)
    }

    pub fn ragdoll_raycast(&self, id: u32, origin: Vec3, dir: Vec3, limit: f32) -> Option<f32> {
        self.dolls.raycast(id, origin, dir, limit)
    }

    pub fn ragdoll_closest(&self, id: u32, point: Vec3) -> Option<Vec3> {
        self.dolls.closest(id, point).map(|(_, surface)| surface)
    }

    pub fn ragdoll_hit(&mut self, id: u32, point: Vec3, velocity: Vec3) -> Result<bool, String> {
        self.dolls.hit(id, point, velocity)
    }

    /// Release a moving character into physics, then change the velocity of the struck limb.
    /// A second hit adds to the existing rig, including when it has settled.
    pub(crate) fn ragdoll_impact(&mut self, id: u32, point: Vec3, kick: Vec3, carried: Option<Vec3>, tick_rate: f32) -> Result<bool, String> {
        if !point.is_finite() || !kick.length_squared().is_finite() || carried.is_some_and(|v| !v.length_squared().is_finite()) {
            return Err("ragdoll impact needs finite motion and contact".into());
        }
        if !self.dolls.has(id) {
            let Some(p) = self.people.get(&id) else { return Ok(false); };
            let delta = p.pos - p.prev_pos;
            // A spawn or scripted warp has no continuous motion to hand off.
            let velocity = carried.unwrap_or_else(|| if p.fresh || delta.length_squared() > 9.0 { Vec3::ZERO } else { delta * tick_rate });
            self.ragdoll_with_motion(id, velocity, Some(Vec3::ZERO))?;
        }
        self.dolls.hit(id, point, kick)
    }

    pub(crate) fn ragdoll_with_motion(&mut self, id: u32, push: Vec3, spin: Option<Vec3>) -> Result<bool, String> {
        let Some(p) = self.people.get(&id) else { return Ok(false) };
        let rig = Rig::shared()?;
        let zombie = self.pools.get(&p.pool).is_some_and(|pool| pool.zombie);
        let mut palette = vec![Mat4::IDENTITY; rig.character.joint_count];
        let bind = self.skeleton(rig, p).bind;
        pose(rig, self.skeleton(rig, p), p, zombie, 1.0, &mut palette);
        self.dolls.fall(id, &rig.joint, &bind, &palette, model_transform(p.pos, p.yaw) * Affine3A::from_scale(p.size), push, spin)?;
        Ok(true)
    }

    /// Up again: the ragdoll goes, the poses take over.
    pub fn stand(&mut self, id: u32) { self.dolls.remove(id); }

    /// Put the feet under the landed hips and start the authored rise clip.
    /// A moving ragdoll (or a blocked recovery space) stays down.
    pub fn recover(&mut self, id: u32) -> Option<Vec3> {
        if !self.dolls.settled(id) { return None; }
        let hips = self.joint(id, "hips")?;
        let feet = self.dolls.standing_space(hips.with_y(self.people.get(&id)?.pos.y))?;
        self.stand(id);
        let person = self.people.get_mut(&id)?;
        person.pos = feet;
        person.prev_pos = feet;
        person.pose = "rise".into();
        person.t = 0.;
        person.prev_t = 0.;
        person.from = Gait::default();
        person.to = Gait::default();
        person.fresh = true;
        Some(feet)
    }

    pub fn set_obstacles(&mut self, obstacles: BTreeMap<u32, crate::ragdoll::Obstacle>) {
        self.dolls.obstacles = obstacles;
    }

    /// Ragdolls still moving.
    pub fn falling(&self) -> usize { self.dolls.active() }

    /// One identity at a time so a browser can return to input between fits.
    /// The fitted prefix belongs to this pool even if preparation is paused.
    pub(crate) fn fit_next(&mut self) -> Result<bool, String> {
        for (name, pool) in &mut self.pools {
            let k = pool.models.len();
            if k >= pool.cfg.variety.max(1) { continue; }
            let model = pool.fit(name, k)?;
            pool.models.push(model);
            return Ok(true);
        }
        Ok(false)
    }

    /// Everyone not fitted yet, on the machine's threads.
    fn fit_all(&mut self) -> Result<(), String> {
        let missing: Vec<(&String, usize)> = self.pools.iter()
            .flat_map(|(name, pool)| (pool.models.len()..pool.cfg.variety.max(1)).map(move |k| (name, k))).collect();
        let fitted = render::par::map(missing.len(), |i| { let (name, k) = missing[i]; (name.clone(), self.pools[name].fit(name, k)) });
        for (name, model) in fitted { self.pools.get_mut(&name).expect("a pool").models.push(model?); }
        Ok(())
    }

    /// Fit the people and add every actor to `scene` (once; again after the
    /// scene is rebuilt from scratch). `budget` is the most skinned-vertex
    /// bytes the device binds at once; pools shrink evenly to fit it, and the
    /// answer then says so.
    pub fn attach(&mut self, scene: &mut Scene, budget: u64) -> Result<Option<String>, String> {
        if self.pools.is_empty() { return Ok(None); }
        self.fit_all()?;
        while self.attach_next(scene, budget)? {}
        Ok(self.note.take())
    }

    /// The next piece of [`Humans::attach`] (one person fitted, one actor
    /// added, one street body), so a page can draw in between; false once
    /// everyone is in `scene`. Call with the same scene until then.
    pub(crate) fn attach_next(&mut self, scene: &mut Scene, budget: u64) -> Result<bool, String> {
        if self.pools.is_empty() || self.attached || self.fit_next()? { return Ok(!self.pools.is_empty() && !self.attached); }
        let mut now = match self.attaching.take() {
            Some(now) => now,
            None => self.start_attaching(scene, budget)?,
        };
        let more = self.attach_piece(scene, &mut now)?;
        if more { self.attaching = Some(now); } else {
            self.palettes = now.palettes;
            self.attached = true;
        }
        Ok(more)
    }

    fn start_attaching(&mut self, scene: &Scene, budget: u64) -> Result<Attaching, String> {
        self.first_actor = scene.skinning.actors.len();
        // What every slot would cost, against what the device holds.
        let bytes = |n: usize| (n * render::skinning::VERTEX_BYTES) as u64;
        let taken: u64 = scene.skinning.actors.iter().map(|a| bytes(a.influences.len())).sum();
        let room = (budget / 100 * 95).saturating_sub(taken);
        let actors_free = render::skinning::MAX_ACTORS.saturating_sub(scene.skinning.actors.len());
        let bytes_free = room.min(bytes(render::skinning::MAX_VERTICES).saturating_sub(taken));
        // Reserve player avatars first, then fit the same share of every pool's
        // optional slots using the actual vertex count of each fitted identity.
        let capacity = |cfg: &HumanPool, share: usize| {
            let floor = cfg.reserved.max(1);
            floor + (cfg.count - floor) * share / 1000
        };
        let fits = |share| {
            let mut slots = 0;
            let mut size = 0;
            for pool in self.pools.values() {
                let count = capacity(&pool.cfg, share);
                slots += count;
                size += (0..count).map(|i| bytes(pool.models[i % pool.models.len()].vertex_count())).sum::<u64>();
            }
            slots <= actors_free && size <= bytes_free
        };
        if !fits(0) { return Err("the device cannot fit the reserved Warp Human slots".into()); }
        // Phones and tablets keep a quarter of each pool's optional slots: a
        // Warp Human is ~40k triangles with no coarser level, drawn into
        // every sun map, and skinned every frame (Warp Theft Auto on a Tab
        // S9+, 25 November: 58 actors were 2.3 M of the sun map's 2.5 M
        // triangles, 78 ms, plus 9.6 ms skinning). The cheap street
        // silhouettes (`distant`) fill the crowd as before.
        let mut share = if crate::phone() { PHONE_SHARE } else { 1000 };
        if !fits(share) {
            let (mut lo, mut hi) = (0, share);
            while hi - lo > 1 {
                let mid = (lo + hi) / 2;
                if fits(mid) { lo = mid; } else { hi = mid; }
            }
            share = lo;
        }
        let mut note = None;
        for (name, pool) in &mut self.pools {
            pool.cap = capacity(&pool.cfg, share);
            if pool.cap < pool.cfg.count {
                note = Some(format!("humans: {name} cut to {} of {} slots to fit {} MB and {actors_free} actors", pool.cap, pool.cfg.count, room >> 20));
            }
        }
        self.note = note;
        for pool in self.pools.values_mut() {
            pool.actors.clear();
            pool.wardrobe.clear();
        }
        Ok(Attaching { first_instance: scene.instances.len(), palettes: Vec::new(), standing: false, crowds: 0, bodies: Vec::new() })
    }

    fn attach_piece(&mut self, scene: &mut Scene, now: &mut Attaching) -> Result<bool, String> {
        let rig = Rig::shared()?;
        if let Some(pool) = self.pools.values_mut().find(|p| p.actors.len() < p.cap) {
            let model = &pool.models[pool.actors.len() % pool.models.len()];
            // Falls and reaches go outside the walking bounds.
            let handle = model.add_actor_with_bounds(scene, model_transform(HIDDEN, 0.0), model.min.min(Vec3::new(-2.2, -0.3, -2.2)), model.max.max(Vec3::new(2.2, 2.4, 2.2)))?;
            if pool.cfg.distant > 0 || pool.cfg.dye { pool.wardrobe.push((model.street_materials(scene, handle), None)); }
            pool.actors.push(handle);
            now.palettes.push(vec![Mat4::IDENTITY; model.joint_count]);
            return Ok(true);
        }
        if !now.standing {
            now.standing = true;
            let end = scene.instances.len();
            if end > now.first_instance { scene.dynamic_instances.push(now.first_instance..end); }
        }
        let Some((name, pool)) = self.pools.iter_mut().nth(now.crowds) else { return Ok(false) };
        if pool.cfg.distant == 0 {
            // Dyed people keep their fitted look; only the colours change.
            if pool.cfg.dye { pool.looks = (0..pool.look_count()).map(|i| pool.person(name, i)).collect(); }
        } else if now.bodies.len() < pool.cfg.variety.max(1) {
            now.bodies.push(pool.street(rig, name, now.bodies.len()));
            return Ok(true);
        } else {
            pool.looks = (0..pool.look_count()).map(|i| pool.street_look(name, i)).collect();
            let style = pool.cfg.tailoring.as_ref().map(|p| p.resolve()).transpose()?.unwrap_or_default();
            pool.distant.attach(scene, pool.cfg.distant, &pool.looks, &style, pool.cfg.skin.as_deref().and_then(parse_rgb), &std::mem::take(&mut now.bodies));
        }
        now.crowds += 1;
        Ok(true)
    }

    #[cfg(test)]
    pub(crate) fn street_frames_for_test(&self, pool: &str, body: usize) -> (assets::skinned::FarMesh, Vec<(Vec<Vec3>, Vec<Vec3>)>) {
        self.pools[pool].street(Rig::shared().unwrap(), pool, body)
    }

    pub fn attached(&self) -> bool { self.attached }

    /// Why the people could not join the scene, if they could not.
    pub fn error(&self) -> Option<&str> { self.error.as_deref() }

    pub fn set_error(&mut self, e: Option<String>) { self.error = e; }

    /// The scene was rebuilt without the actors: add them again.
    pub fn detach(&mut self) { self.attached = false; self.attaching = None; self.error = None; }

    /// Pose everyone `alpha` of the way from the last tick to this one and
    /// move their actors; then the palettes go to the renderer.
    pub fn draw(&mut self, gpu: &render::Gpu, renderer: &render::Renderer, scene: &mut Scene, alpha: f32) -> Result<(), String> {
        self.draw_for_views(gpu, renderer, scene, alpha, &[])
    }

    pub(crate) fn draw_for_views(&mut self, gpu: &render::Gpu, renderer: &render::Renderer, scene: &mut Scene, alpha: f32, views: &[crate::world::LevelView]) -> Result<(), String> {
        if !self.attached { return Ok(()); }
        let rig = Rig::shared()?;
        let mut shown = vec![false; self.palettes.len()];
        let mut index = BTreeMap::new();
        let mut at = 0;
        for (name, pool) in &self.pools {
            index.insert(name.clone(), at);
            at += pool.actors.len();
        }
        for (id, p) in &self.people {
            if !p.visible { continue; }
            let Some(pool) = self.pools.get_mut(&p.pool) else { continue };
            if p.slot >= pool.actors.len() { continue; }
            let k = index[&p.pool] + p.slot;
            if let Some((materials, previous)) = pool.wardrobe.get_mut(p.slot) {
                if *previous != Some((p.look, p.dye)) && let Some(look) = pool.looks.get(p.look) {
                    let look = p.dye[0].map_or(*look, |shirt| look.with_shirt(shirt));
                    let range = materials.dress(scene, &look, p.dye[1].or_else(|| pool.cfg.skin.as_deref().and_then(parse_rgb)));
                    renderer.update_materials(gpu, range.start, &scene.materials[range])?;
                    *previous = Some((p.look, p.dye));
                }
            }
            let model = &pool.models[p.slot % pool.models.len()];
            let pos = p.prev_pos.lerp(p.pos, alpha);
            let turn = (p.yaw - p.prev_yaw + PI).rem_euclid(TAU) - PI;
            let yaw = p.prev_yaw + turn * alpha;
            let limp = doll_pose(rig, &self.dolls, &self.mirrored_dolls, *id, alpha, &mut self.palettes[k]);
            if limp.is_none() { pose(rig, pool.skeleton(rig, &p.pool, p.slot), p, pool.zombie, alpha, &mut self.palettes[k]); }
            let age = p.prev_age + (p.age - p.prev_age) * alpha;
            let mut mood = p.face_mood(alpha);
            let gaze = p.prev_gaze.lerp(p.gaze, alpha);
            if mood.focus.z == 0. && gaze.weight > 0. && limp.is_none() {
                let place = model_transform(pos, yaw) * Affine3A::from_scale(p.size);
                mood.focus = gaze.eyes(place.inverse().transform_point3(gaze.target), rig, pool.skeleton(rig, &p.pool, p.slot), &self.palettes[k]);
            }
            model.pose_face_mood(&mut self.palettes[k], age, mood);
            if pool.cfg.fingers && pool.cfg.distant == 0 {
                let seat = p
                    .seated
                    .filter(|s| s.activity == SeatedActivity::Table && limp.is_none());
                let angles = if limp.is_some() {
                    hands::limp()
                } else {
                    let door = if p.pose == "board" {
                        board::grip(rig, pool.skeleton(rig, &p.pool, p.slot), &self.palettes[k], p.hold.pitch, board_door(p, alpha))
                    } else { 0. };
                    seat.map_or_else(|| hands::shape(p, alpha, door), |s| {
                        let s = s.sample(p.prev_seated, alpha);
                        s.table
                            .fingers(s.seconds, pool.skeleton(rig, &p.pool, p.slot).stature())
                    })
                };
                model.pose_fingers(&mut self.palettes[k], angles);
            }
            let h = pool.actors[p.slot];
            let at = model_transform(pos, yaw) * Affine3A::from_scale(p.size) * Affine3A::from_translation(limp.unwrap_or(Vec3::ZERO));
            scene.update_instance(h.instance, h.mesh, at);
            shown[k] = true;
        }
        // Unused actors wait below the world.
        for (pool, first) in self.pools.values().zip(index.values()) {
            for (slot, h) in pool.actors.iter().enumerate() {
                if !shown[first + slot] {
                    scene.update_instance(h.instance, h.mesh, model_transform(HIDDEN, 0.0));
                    self.palettes[first + slot].fill(Mat4::IDENTITY);
                }
            }
        }
        let instances: Vec<usize> = self.pools.values().flat_map(|p| p.actors.iter().map(|h| h.instance)).collect();
        if let (Some(&a), Some(&b)) = (instances.iter().min(), instances.iter().max()) {
            renderer.update_instances(gpu, a, &scene.instances[a..=b])?;
        }
        for pool in self.pools.values() { pool.distant.draw(gpu, renderer, scene, alpha, views)?; }
        if self.first_actor == 0 && scene.skinning.actors.len() == self.palettes.len() {
            renderer.set_skinning_palettes(gpu, self.palettes.iter().map(|p| p.as_slice()).collect::<Vec<_>>().into_iter())?;
        } else {
            for (i, p) in self.palettes.iter().enumerate() { renderer.set_skinning_palette(gpu, self.first_actor + i, p)?; }
        }
        Ok(())
    }

    /// A blow from `dir` (world, its length the strength, ~1 a heavy hit):
    /// the upper body jolts that way and swings back.
    pub fn hit(&mut self, id: u32, dir: Vec3) -> bool {
        let Some(p) = self.people.get_mut(&id) else { return false };
        let ahead = Vec3::new(p.yaw.sin(), 0.0, p.yaw.cos());
        let right = Vec3::new(p.yaw.cos(), 0.0, -p.yaw.sin());
        // Pushed ahead tips the chest forward (+pitch); pushed right rolls it right (-z).
        p.jolt_v += Vec2::new(dir.dot(ahead), -dir.dot(right)) * 9.0;
        true
    }

    pub(crate) fn distant_crowds(&self) -> impl Iterator<Item = (&str, &crate::distant_humans::Distant)> {
        self.pools.iter().filter(|(_, pool)| pool.cfg.distant > 0)
            .map(|(name, pool)| (name.as_str(), &pool.distant))
    }

    /// The fitted people as an online follower sees them.
    pub(crate) fn mirror_people(&self) -> BTreeMap<u32, WHuman> {
        let rig = Rig::shared().ok();
        self.people.iter().map(|(&id, p)| {
            let doll = rig.and_then(|rig| {
                let mut palette = vec![Mat4::IDENTITY; rig.character.joint_count];
                let centre = doll_pose(rig, &self.dolls, &self.mirrored_dolls, id, 1.0, &mut palette)?;
                let joints = JOINTS.iter().map(|(b, _)| { let c = palette[rig.joint[*b as usize]].to_cols_array(); [c[0], c[1], c[2], c[4], c[5], c[6], c[8], c[9], c[10], c[12], c[13], c[14]] }).collect();
                Some(WDoll { centre: online::mm(centre), joints })
            });
            (id, WHuman {
                pool: p.pool.clone(), slot: p.slot as u16, look: p.look as u16, size: online::mm(p.size), resident: p.resident.map(|r| r as u32),
                pos: online::mm(p.pos), yaw: online::angle(p.yaw), visible: p.visible, pose: p.pose.clone(),
                t: (p.t.clamp(0.0, 1.0) * 65535.0).round() as u16, tired: (p.tired.clamp(0.0, 1.0) * 255.0).round() as u8,
                coil: (p.coil.clamp(-1.0, 1.0) * 10000.0).round() as i16,
                hold: [online::mm(p.hold.grip), online::mm(p.hold.support)], pitch: online::angle(p.hold.pitch), doll,
            })
        }).collect()
    }

    /// An online follower: show these people as the host has them (and
    /// forget `gone`), and the street crowds' new batches.
    pub(crate) fn mirror_in(&mut self, people: &[(u32, WHuman)], gone: &[u32], crowds: &[(String, CrowdUpdate)]) {
        for id in gone { self.remove(*id); }
        for (id, w) in people {
            let Some(pool) = self.pools.get_mut(&w.pool) else { continue };
            let slot = w.slot as usize;
            if slot >= pool.used.len() { continue; }
            let same = self.people.get(id).is_some_and(|p| p.pool == w.pool && p.slot == slot);
            if !same {
                if let Some(old) = self.people.remove(id) && let Some(op) = self.pools.get_mut(&old.pool) { op.used[old.slot] = false; }
                let pool = self.pools.get_mut(&w.pool).unwrap();
                // Whoever the follower still had in that slot gives it up.
                if pool.used[slot] && let Some(other) = self.people.iter().find(|(_, p)| p.pool == w.pool && p.slot == slot).map(|(k, _)| *k) { self.people.remove(&other); self.mirrored_dolls.remove(&other); }
                pool.used[slot] = true;
                let pos = online::unmm(w.pos);
                let yaw = online::unangle(w.yaw);
                let age = (hash(*id as u64, 7) % 1000) as f32 * 0.01;
                self.people.insert(*id, Person { dye: [None; 2], pool: w.pool.clone(), slot, look: 0, size: Vec3::ONE, resident: None, pos, yaw, visible: true, prev_pos: pos, prev_yaw: yaw, legs: 0.0, prev_legs: 0.0, motion: false, grounded: true, floor: Vec3::ZERO, response: Default::default(), from: Gait::default(), to: Gait::default(), pose: String::new(), hold: Hold::default(), prev_hold: Hold::default(), ride: cycle::Ride::default(), prev_ride: cycle::Ride::default(), seated: None, prev_seated: None, t: 0.0, prev_t: 0.0, tired: 0.0, prev_tired: 0.0, coil: 0.0, prev_coil: 0.0, jolt: Vec2::ZERO, prev_jolt: Vec2::ZERO, jolt_v: Vec2::ZERO, voice: None, prev_mood: FaceMood::default(), prev_gaze: Gaze::default(), gaze: Gaze::default(), mood: FaceMood::default(), prev_age: age, age, fresh: true });
                self.next = self.next.max(id + 1);
            }
            let p = self.people.get_mut(id).unwrap();
            p.look = w.look as usize;
            p.size = online::unmm(w.size);
            p.resident = w.resident.map(|r| r as usize);
            p.pos = online::unmm(w.pos);
            p.yaw = online::unangle(w.yaw);
            p.set_visible(w.visible);
            let reset_phase = p.pose != w.pose && is_traversal(&w.pose);
            p.pose.clone_from(&w.pose);
            p.t = w.t as f32 / 65535.0;
            p.tired = w.tired as f32 / 255.0;
            p.coil = w.coil as f32 / 10000.0;
            p.hold = Hold { grip: online::unmm(w.hold[0]), support: online::unmm(w.hold[1]), pitch: online::unangle(w.pitch) };
            if reset_phase { p.start_traversal(); }
            match &w.doll {
                Some(d) => {
                    let joints = d.joints.iter().map(|c| Mat4::from_cols_array(&[c[0], c[1], c[2], 0.0, c[3], c[4], c[5], 0.0, c[6], c[7], c[8], 0.0, c[9], c[10], c[11], 1.0])).collect();
                    self.mirrored_dolls.insert(*id, (joints, online::unmm(d.centre)));
                }
                None => { self.mirrored_dolls.remove(id); }
            }
        }
        // Removal can return a fitted resident to its street slot. The host's
        // final visibility for that slot takes precedence.
        for (pool, update) in crowds {
            if let Some(pool) = self.pools.get_mut(pool) { pool.distant.apply_update(update); }
        }
    }

    /// Where a person's head is now, from the rig alone (no renderer needed).
    pub fn head(&self, id: u32) -> Option<Vec3> { self.joint(id, "head") }

    /// Where one of a person's joints is now (`JOINT_NAMES`), in the world.
    pub fn joint(&self, id: u32, name: &str) -> Option<Vec3> {
        let bone = JOINT_NAMES.iter().find(|(n, _)| *n == name)?.1;
        if bone == Bone::Pelvis && !self.mirrored_dolls.contains_key(&id) && let Some(hips) = self.dolls.hips(id) { return Some(hips); }
        let p = self.people.get(&id)?;
        let rig = Rig::shared().ok()?;
        let zombie = self.pools.get(&p.pool).is_some_and(|pool| pool.zombie);
        let mut palette = vec![Mat4::IDENTITY; rig.character.joint_count];
        let limp = doll_pose(rig, &self.dolls, &self.mirrored_dolls, id, 1.0, &mut palette);
        let skeleton = self.skeleton(rig, p);
        if limp.is_none() { pose(rig, skeleton, p, zombie, 1.0, &mut palette); }
        let j = rig.joint[bone as usize];
        let lift = if bone == Bone::Head { 0.08 } else { 0.0 };
        let local = palette[j].transform_point3(skeleton.rest(bone) + Vec3::new(0.0, lift, 0.0)) + limp.unwrap_or(Vec3::ZERO);
        Some(model_transform(p.pos, p.yaw).transform_point3(p.size * local))
    }
}

/// A ragdoll's palette, centred under its hips (for the culling bounds):
/// the answer is that centre, in model space. None when standing.
fn doll_pose(rig: &Rig, dolls: &crate::ragdoll::Dolls, mirrored: &BTreeMap<u32, (Vec<Mat4>, Vec3)>, id: u32, alpha: f32, palette: &mut [Mat4]) -> Option<Vec3> {
    if let Some((joints, centre)) = mirrored.get(&id) {
        for ((bone, _), m) in JOINTS.iter().zip(joints) { palette[rig.joint[*bone as usize]] = *m; }
        return Some(*centre);
    }
    let deltas = dolls.deltas(id, alpha)?;
    let doll = dolls.dolls.get(&id)?;
    let hips = rig.joint[Bone::Pelvis as usize];
    let centre = (deltas[0] * doll.palette[hips]).transform_point3(rig.skeleton.rest(Bone::Pelvis)).with_y(0.0);
    let back = Mat4::from_translation(-centre);
    for (bone, _) in JOINTS {
        let j = rig.joint[bone as usize];
        palette[j] = back * deltas[crate::ragdoll::part(bone)] * doll.palette[j];
    }
    Some(centre)
}

/// Walk, jog and sprint weights for a speed in m/s.
pub(crate) fn blend(speed: f32) -> [f32; 3] {
    // Linear distance between the same three anchors as the street bake.
    // Easing these weights makes cadence fall as the runner accelerates.
    let [walk, jog, run] = STREET_SPEEDS;
    let j = ((speed - walk) / (jog - walk)).clamp(0., 1.);
    let r = ((speed - jog) / (run - jog)).clamp(0., 1.);
    [1. - j, j - r, r]
}

fn pose_blend(speed: f32, zombie: bool) -> [f32; 3] {
    if !zombie { return blend(speed); }
    let jog = ramp(1.6, 4.6, speed);
    let sprint = ramp(4.8, 6.2, speed);
    [1.0 - jog, jog * (1.0 - sprint), sprint]
}

/// Turn `joints` of `palette` by `q` about `at` (model space).
fn turn(palette: &mut [Mat4], joints: &[usize], at: Vec3, q: Quat) {
    let m = Mat4::from_rotation_translation(q, at - q * at);
    for &j in joints { palette[j] = m * palette[j]; }
}

/// Seat the fitted skeleton on a chair. Each knee follows its own thigh
/// length, with the shoes level and supported by the floor under the chair.
fn sit(rig: &Rig, body: &Skeleton, palette: &mut [Mat4], seat: Option<f32>) {
    let mut lower_body = 0.0;
    for [hip, knee, ankle, toe] in [
        [Bone::ThighL, Bone::CalfL, Bone::FootL, Bone::BallL],
        [Bone::ThighR, Bone::CalfR, Bone::FootR, Bone::BallR],
    ] {
        let joints = [hip, knee, ankle, toe].map(|bone| rig.joint[bone as usize]);
        let at = |bone: Bone, p: &[Mat4]| p[rig.joint[bone as usize]].transform_point3(body.rest(bone));
        let foot_height = at(ankle, palette).y;
        let thigh = at(knee, palette) - at(hip, palette);
        // Solve the thigh slope for this cushion. Leave the ankle at its
        // standing height and account for flesh below the hip joint.
        let direction = if let Some(y) = seat {
            let shin = at(knee, palette).distance(at(ankle, palette));
            let slope = ((foot_height + shin * 0.995 - (y + 0.095)) / thigh.length()).clamp(-0.74, 0.35);
            Vec3::new(0., slope, (1. - slope * slope).sqrt())
        } else {
            Vec3::new(0.0, -0.22, 0.98).normalize()
        };
        let forward = Quat::from_rotation_arc(thigh.normalize(), direction);
        turn(palette, &joints, at(hip, palette), forward);
        let shin = (at(ankle, palette) - at(knee, palette)).normalize();
        let down = Quat::from_rotation_arc(shin, Vec3::new(0.0, -0.99, 0.10).normalize());
        turn(palette, &joints[1..], at(knee, palette), down);
        turn(palette, &joints[2..], at(ankle, palette), (down * forward).inverse());
        lower_body += (foot_height - at(ankle, palette).y) * 0.5;
    }
    let drop = Mat4::from_translation(Vec3::Y * lower_body);
    for &joint in &rig.joint { palette[joint] = drop * palette[joint]; }
}

/// A seated idle follows the resident's clock across rig assignments.
/// Solve contact after the torso turns, with the pelvis planted.
fn seated_idle(rig: &Rig, body: &Skeleton, p: &Person, s: Seated, palette: &mut [Mat4]) {
    use Bone::*;
    let t = s.seconds * (1. + 0.085 * (p.look as f32 * 2.399).sin());
    let sway = (0.62*t).sin();
    let breath = (1.44*t + 0.21*sway).sin();
    let mut gaze = s.gaze + 0.075 * sway;
    let mut pitch = 0.04;
    let mut tilt = 0.;
    let mut lean = 0.065 + 0.035*(t*0.41).sin() + 0.011*breath;
    let mut right = Vec3::new(-0.145, 0.235, 0.22);
    let mut left = Vec3::new(0.15, 0.235, 0.22);
    // Both palms rest over the thighs, fingers pointing forwards.
    let mut palm = Quat::from_rotation_z(-PI*0.5);
    let mut support = Quat::from_rotation_z(PI*0.5);
    match s.activity {
        SeatedActivity::Chat => {
            // Shift weight before gesturing, and give the listener an
            // occasional double nod in the other half of the exchange.
            let beat = 0.5 + 0.5*(t*3.1 + 0.44*breath).sin();
            let gesture = s.speaking * beat;
            let nod = ramp(0.48, 0.95, (1.34*t).sin()) * (0.5 + 0.5*(t*10.4).cos());
            pitch += 0.145*nod*(1. - s.speaking) - 0.055*gesture;
            lean += 0.083*s.speaking;
            right += Vec3::new(-0.09, 0.17, 0.16)*gesture;
            left += Vec3::new(0.03, 0.07, 0.09)*s.speaking*(1. - beat);
            palm = Quat::from_rotation_x(-0.5*gesture) * Quat::from_rotation_z(-PI*(0.5-gesture));
        }
        SeatedActivity::Phone => {
            // Lower the phone to look up, pause, then return to the screen.
            let reading = 1. - ramp(0.42, 0.87, (0.67*t+0.18*breath).sin());
            gaze = -0.16*reading + 0.32*sway*(1. - reading);
            pitch += 0.54*reading;
            lean += 0.11*reading;
            right += Vec3::new(0.06, 0.245 + 0.008*breath, 0.135)*reading;
            palm = Quat::from_rotation_x(-0.65 - 0.26*reading);
        }
        SeatedActivity::Type => {
            // Stagger the hands in short bursts, then scan the monitor.
            let keys = ramp(-0.75, -0.08, (0.83*t + 0.31*breath).sin());
            let row = (1.7*t).sin();
            gaze = 0.09*sway;
            pitch += 0.05 + 0.27*keys*ramp(0.25, 0.96, (1.63*t).sin());
            lean += 0.12 + 0.05*keys;
            right = Vec3::new(-0.09 + 0.022*row, 0.345 + 0.014*keys*(17.4*t).sin(), 0.424 + 0.019*row);
            left = Vec3::new(0.08 + 0.017*sway, 0.345 + 0.013*keys*(19.1*t + 1.4).sin(), 0.418 - 0.015*row);
            palm = Quat::from_rotation_x(0.15) * palm;
            support = Quat::from_rotation_x(0.15) * support;
        }
        SeatedActivity::Cat => {
            let stroke = 2.32*t + 0.31*breath;
            let pet = ramp(-0.85, -0.2, (0.59*t).sin());
            // A broad sitter holds the animal nearer the knees. Derive
            // the room needed for the forearms from the fitted shoulders.
            let shoulders = (body.rest(UpperArmL).x - body.rest(UpperArmR).x) * p.size.x;
            let broad = ramp(0.325, 0.366, shoulders);
            // Look up to address the visitor to the right, and down
            // toward the animal on the opposite knee when it answers.
            let focus = ramp(0., 0.19, s.gaze.abs());
            let accent = p.mood.emphasis * (0.74 + 0.26*(3.25*t + breath).sin());
            pitch += 0.42*pet*(1. - focus) + focus*(if s.gaze > 0. { 0.52 } else { -0.13 })
                + 0.078*accent;
            lean += 0.10 - 0.15*broad;
            // Stroke across the lap. Lift the palm on the return stroke.
            right = Vec3::new(-0.044 + 0.106*pet*stroke.sin(), 0.40 + 0.051*pet*stroke.cos().max(0.), 0.174);
            // A restrained gesture over the thigh, with the palm kept
            // turned in. The other hand remains in contact with the pet.
            left = Vec3::new(0.248, 0.195, 0.218) + Vec3::new(0.030, 0.082, 0.035)*accent;
            // On the lower part of the lap the back is 31.6 cm above
            // the seat and 41.6 cm ahead. Stroke diagonally with a flat
            // palm, keeping the fingertips clear of the ears.
            let lift = pet * stroke.cos().max(0.).powi(2);
            right = right.lerp(Vec3::new(-0.142 + 0.064*pet*stroke.sin(),
                0.337 + 0.042*lift, 0.330 + 0.005*breath), broad);
            palm = Quat::from_rotation_y(0.55*broad)
                * Quat::from_rotation_x((0.18 - 0.10*lift)*broad) * palm;
            left += Vec3::new(0.032, 0.020, 0.052)*broad;
            // Bias the natural elbow bend outwards before the wrist
            // solve. The hands stay on their contacts through head turns.
            for (side, bones) in [(-1., [UpperArmR, LowerArmR, HandR]), (1., [UpperArmL, LowerArmL, HandL])] {
                let joints = bones.map(|b| rig.joint[b as usize]);
                let shoulder = palette[joints[0]].transform_point3(body.rest(bones[0]));
                turn(palette, &joints, shoulder, Quat::from_rotation_z(side * 0.27 * broad));
            }
            support = Quat::from_rotation_y(-0.44) * Quat::from_rotation_x(0.27 - 0.30*accent)
                * Quat::from_rotation_z(0.65 - 0.27*accent);
        }
        SeatedActivity::Table => {
            let a = s.table;
            gaze = a.head.x;
            // Bring the shoulder forward so even shorter arms can follow
            // through without stretching the forearm past its IK limit.
            lean = (a.lean + 0.012 * breath + 0.09 * a.reach).max(0.44 * a.push);
            pitch = a.head.y - 0.4 * lean;
            tilt = a.head.z;
            // Plant the knuckles over the crown, taking hand length and
            // the bend of the rail into account. Breathing stays above
            // the elbow. Neither wrist drifts when the other hand moves.
            let h = body.stature();
            let z = 0.390 + 0.016 * a.curve - 0.058 * h * p.size.z;
            let angle = 0.10 + 0.135 * a.curve;
            right = Vec3::new(-0.18, 0.395, z)
                .lerp(Vec3::new(-0.082, 0.535 + 0.008 * breath, 0.302), a.lift);
            left = Vec3::new(0.18, 0.395, z).lerp(
                Vec3::new(0.135, 0.392, 0.610 - 0.079 * h + 0.018 * a.pinch),
                a.reach,
            );
            left.y += 0.058 * (PI * a.reach).sin();
            palm = (Quat::from_rotation_y(angle) * palm).slerp(
                Quat::from_rotation_y(0.24)
                    * Quat::from_rotation_x(-0.88)
                    * Quat::from_rotation_z(-0.32),
                a.lift,
            );
            support = Quat::from_rotation_y(-angle + (angle - 0.06) * a.reach)
                * Quat::from_rotation_x((0.335 - 0.315 * a.pinch) * a.reach)
                * support;
            // Reach over the rail, bring the palm down behind the object,
            // then extend the forearm along the table as it slides away.
            if a.push > 0. {
                let contact = ramp(0., 0.48, a.push);
                let slide = ramp(0.42, 1., a.push);
                let pick = Vec3::new(-0.20, 0.397, 0.43);
                right = right
                    .lerp(pick, contact)
                    .lerp(Vec3::new(-0.116, 0.368, 0.588), slide);
                right.y += 0.052 * (PI * contact).sin();
                let press = Quat::from_rotation_y(0.21)
                    * Quat::from_rotation_x(0.20)
                    * Quat::from_rotation_z(-PI * 0.5);
                palm = palm.slerp(press, contact);
            }
        }
        SeatedActivity::Rest => { gaze += 0.21*(0.38*t).sin(); }
        SeatedActivity::Hold | SeatedActivity::Ride => { gaze = s.gaze; }
    }

    let joint = |b: Bone| rig.joint[b as usize];
    let upper = [Spine1, Spine2, Spine3, Neck, Head, ClavicleL, UpperArmL, LowerArmL, HandL,
        ClavicleR, UpperArmR, LowerArmR, HandR].map(joint);
    let waist = palette[joint(Spine1)].transform_point3(body.rest(Spine1));
    turn(palette, &upper, waist, Quat::from_rotation_y(gaze*0.28)
        * Quat::from_rotation_x(lean) * Quat::from_rotation_z(0.031*sway));
    let neck = palette[joint(Neck)].transform_point3(body.rest(Neck));
    turn(
        palette,
        &[joint(Neck), joint(Head)],
        neck,
        Quat::from_rotation_y(gaze * 0.72)
            * Quat::from_rotation_x(pitch - lean * 0.6)
            * Quat::from_rotation_z(tilt),
    );
    if matches!(s.activity, SeatedActivity::Hold | SeatedActivity::Ride) {
        return;
    }
    let wrist = |v: Vec3| (v + Vec3::Y * s.height) / p.size;
    if s.activity == SeatedActivity::Table {
        let mut target = wrist(right);
        let a = s.table;
        if a.chin > 0. {
            // Work in the posed head frame so the fingers stay on the jaw
            // through a nod. Approach in an arc, clear of the chest and lip.
            let head = palette[joint(Head)];
            let rot = head.to_scale_rotation_translation().1.normalize();
            let h = body.stature();
            let jaw = Vec3::new(
                -0.032 + 0.004 * a.stroke,
                -0.128 + 0.006 * a.stroke,
                0.102 + 0.004 * a.stroke + 0.001 * a.stroke.min(0.),
            );
            let at = head.transform_point3(body.rest(Head) + h * jaw + body.chin);
            let arc = (PI * a.chin).sin();
            target = target.lerp(at, a.chin) + Vec3::new(-0.016, 0.012, 0.095) * arc;
            let along = Vec3::new(0.40, 0.92, 0.).normalize();
            let side = Vec3::new(-0.52, 0.23, 0.83);
            let back = (side - along * side.dot(along)).normalize();
            let pose = Quat::from_mat3(&glam::Mat3::from_cols(-back, along.cross(-back), along));
            palm = palm.slerp(rot * pose, ramp(0.05, 0.97, a.chin));
        }
        body.arms.reach_primary(palette, target);
        body.arms.reach_support(palette, wrist(left));
    } else {
        body.arms.apply(palette, wrist(right), wrist(left));
    }
    body.arms.orient_primary(palette, palm * rig.palms[0]);
    body.arms.orient_support(palette, support * rig.palms[1]);
}

/// The door handle and hold the game supplies with the boarding pose.
fn board_door(p: &Person, alpha: f32) -> board::Door {
    board::Door {
        handle: p.prev_hold.grip.lerp(p.hold.grip, alpha) / p.size,
        weight: (p.prev_hold.support.x + (p.hold.support.x - p.prev_hold.support.x) * alpha).clamp(0., 1.),
    }
}

fn pose(rig: &Rig, body: &Skeleton, p: &Person, zombie: bool, alpha: f32, palette: &mut [Mat4]) {
    let g = p.from.lerp(p.to, alpha);
    let t = (p.prev_t + (p.t - p.prev_t) * alpha).clamp(0.0, 1.0);
    if is_traversal(&p.pose) {
        for (bone, _) in JOINTS { palette[rig.joint[bone as usize]] = body.to_rest[bone as usize]; }
        if p.pose == "board" {
            board::apply(rig, body, palette, t, p.hold.pitch, board_door(p, alpha));
        } else if p.pose == "cycle" {
            cycle::apply(rig, body, palette, p.prev_ride.lerp(p.ride, alpha), p.size);
        } else {
            let edge = p.prev_hold.grip.lerp(p.hold.grip, alpha) / p.size;
            let lip = p.prev_hold.support.lerp(p.hold.support, alpha) / p.size;
            climb::apply(rig, body, palette, &p.pose, t, edge, climb::Lip { depth: lip.x, below: lip.y });
        }
        return;
    }
    let response = p.response.sample(alpha);
    let moving = if p.pose == "sit" { 0.0 } else { g.moving() * (1.0 - response.tuck) };
    let [w, j, r] = pose_blend(g.speed, zombie);
    let mut layers = if matches!(p.pose.as_str(), "crouch" | "feed") {
        vec![Layer { clip: rig.crouch_idle, t: p.age, looped: true, w: 1.0 - moving }, rig.crouch.layer(g.phase, moving)]
    } else if p.pose == "rise" {
        // Getting up off the ground over t 0..1: from where the fall
        // ended, up onto the knees, then upright.
        let fall = rig.clips["dead"];
        let knees = ramp(0.0, 0.6, t);
        let up = ramp(0.45, 1.0, t);
        vec![
            Layer { clip: fall, t: rig.lib.get(fall).length, looped: false, w: 1.0 - knees },
            Layer { clip: rig.crouch_idle, t: p.age, looped: true, w: knees * (1.0 - up) },
            Layer { clip: if zombie { rig.idle } else { body::REST }, t: p.age, looped: true, w: up },
        ]
    } else {
        vec![
            // The capture's idle is a fighter's stance (feet wide, chest low):
            // right for the stooped dead, not for someone standing around.
            Layer { clip: if zombie { rig.idle } else { body::REST }, t: p.age, looped: true, w: 1.0 - moving },
            rig.walk.layer(g.phase, moving * w),
            if zombie { rig.jog.layer(g.phase, moving * j) } else { rig.jog.running(g.phase, moving * j, JOG_STRIDE) },
            if zombie { rig.sprint.layer(g.phase, moving * r) } else { rig.sprint.running(g.phase, moving * r, SPRINT_STRIDE) },
        ]
    };
    // Keeping one's feet on something that moves: the knees give, more
    // the harder the footing works (t), standing more than walking.
    if p.pose == "balance" {
        let sink = 0.45 * t.clamp(0.0, 1.0) * (1.0 - 0.6 * moving);
        for l in &mut layers { l.w *= 1.0 - sink; }
        layers.push(Layer { clip: rig.crouch_idle, t: p.age, looped: true, w: sink });
    }
    // A clip pose takes over the whole body: attacks, hits, falls.
    if let Some(&clip) = rig.clips.get(p.pose.as_str()) {
        let length = rig.lib.get(clip).length;
        let at = if p.pose == "down" { length } else { t * length };
        let weight = if matches!(p.pose.as_str(), "dead" | "down") { 1.0 } else { 0.85 };
        for l in &mut layers { l.w *= 1.0 - weight; }
        layers.push(Layer { clip, t: at, looped: false, w: weight });
    }
    response.jump(rig, &mut layers);
    let pose = body.bound.pose(&rig.lib, &layers);
    for (bone, _) in JOINTS { palette[rig.joint[bone as usize]] = pose[bone as usize] * body.to_rest[bone as usize]; }
    let legs = p.prev_legs + (p.legs - p.prev_legs) * alpha;
    if legs.abs() > 0.01 && !matches!(p.pose.as_str(), "dead" | "down" | "sit") {
        // Strafing: the hips and legs turn towards the walk, the waist
        // takes part of the twist, the chest keeps facing ahead.
        let hips = palette[rig.joint[Bone::Pelvis as usize]].transform_point3(body.rest(Bone::Pelvis));
        let lower: Vec<usize> = [Bone::Pelvis, Bone::ThighL, Bone::CalfL, Bone::FootL, Bone::BallL, Bone::ThighR, Bone::CalfR, Bone::FootR, Bone::BallR].iter().map(|b| rig.joint[*b as usize]).collect();
        turn(palette, &lower, hips, Quat::from_rotation_y(legs));
        let waist = palette[rig.joint[Bone::Spine1 as usize]].transform_point3(body.rest(Bone::Spine1));
        turn(palette, &[rig.joint[Bone::Spine1 as usize]], waist, Quat::from_rotation_y(legs * 0.45));
    }

    let at = |b: Bone, palette: &[Mat4]| palette[rig.joint[b as usize]].transform_point3(body.rest(b));
    let arm = |left: bool| if left { [Bone::UpperArmL, Bone::LowerArmL, Bone::HandL] } else { [Bone::UpperArmR, Bone::LowerArmR, Bone::HandR] }.map(|b| rig.joint[b as usize]);
    let lying = matches!(p.pose.as_str(), "dead" | "down") || (p.pose == "rise" && t < 0.35);

    // Standing relaxed: nobody is a statue. The chest rises with each
    // breath, the weight drifts from one leg to the other, the head looks
    // about, and the arms hang with the elbows a little bent. Each person
    // keeps their own time.
    let age = p.prev_age + (p.age - p.prev_age) * alpha;
    let greeting = p.prev_mood.lerp(p.mood, alpha).greeting;
    let still = (1.0 - moving) * if rig.clips.contains_key(p.pose.as_str()) { 0.15 } else { 1.0 };
    if !zombie && p.seated.is_none() && !matches!(p.pose.as_str(), "crouch" | "feed" | "rise") && still > 0.01 {
        let own = p.slot as f32 * 2.399;
        let breath = (age * (1.25 + 0.2 * own.sin()) + own).sin();
        let drift = (age * 0.31 + own * 1.7).sin();
        let waist = at(Bone::Spine1, palette);
        let upper: Vec<usize> = [Bone::Spine1, Bone::Spine2, Bone::Spine3, Bone::Neck, Bone::Head, Bone::ClavicleL, Bone::UpperArmL, Bone::LowerArmL, Bone::HandL, Bone::ClavicleR, Bone::UpperArmR, Bone::LowerArmR, Bone::HandR].iter().map(|b| rig.joint[*b as usize]).collect();
        turn(palette, &upper, waist, Quat::from_rotation_z(still * (0.02 * drift + 0.037 * greeting)));
        let chest = at(Bone::Spine3, palette);
        let ribs: Vec<usize> = [Bone::Spine3, Bone::Neck, Bone::Head, Bone::ClavicleL, Bone::UpperArmL, Bone::LowerArmL, Bone::HandL, Bone::ClavicleR, Bone::UpperArmR, Bone::LowerArmR, Bone::HandR].iter().map(|b| rig.joint[*b as usize]).collect();
        turn(palette, &ribs, chest, Quat::from_rotation_x(-still * 0.012 * breath));
        let neck = at(Bone::Neck, palette);
        let mut glance = (age * 0.23 + own).sin() * (age * 0.071 + own * 0.6).sin();
        if p.pose == "pat" { glance *= 1. - ramp(0., 1., t); }
        glance *= 1. - p.prev_gaze.lerp(p.gaze, alpha).weight;
        turn(palette, &[rig.joint[Bone::Neck as usize], rig.joint[Bone::Head as usize]], neck, Quat::from_rotation_y(still * 0.22 * glance * (1. - greeting)) * Quat::from_rotation_x(still * (0.012 * breath - 0.064 * greeting)) * Quat::from_rotation_z(-0.09 * greeting));
        for left in [true, false] {
            let side = if left { 1.0 } else { -1.0 };
            let [upper, fore, hand] = arm(left);
            // Let the shoulder girdle settle from the mesh's half-raised bind
            // pose. Rotate about the sternum end of each collarbone so the
            // shoulder and the hanging arm follow together at any stature.
            let clavicle = if left { Bone::ClavicleL } else { Bone::ClavicleR };
            let collar = rig.joint[clavicle as usize];
            turn(palette, &[collar, upper, fore, hand], at(clavicle, palette), Quat::from_rotation_z(-side * still * 0.17));
            let shoulder = at(if left { Bone::UpperArmL } else { Bone::UpperArmR }, palette);
            // Undo the collarbone tilt, then give fuller arms and hips
            // room at rest. The extra rotation fades out into the walk.
            let angle = 0.17 + body.arm_clearance;
            turn(palette, &[upper, fore, hand], shoulder, Quat::from_rotation_z(side * still * angle) * Quat::from_rotation_x(still * 0.04));
            let elbow = at(if left { Bone::LowerArmL } else { Bone::LowerArmR }, palette);
            turn(palette, &[fore, hand], elbow, Quat::from_rotation_x(-still * (0.22 + 0.02 * breath)));
        }
    }

    if zombie && !lying {
        // Stooped: the chest and head pitch forward over the hips, the head
        // lolls to one side and the shoulders lurch with each step.
        let hips = at(Bone::Spine1, palette);
        let lurch = (g.phase * TAU).sin() * 0.12 * moving;
        let upper: Vec<usize> = [Bone::Spine2, Bone::Spine3, Bone::Neck, Bone::Head, Bone::ClavicleL, Bone::UpperArmL, Bone::LowerArmL, Bone::HandL, Bone::ClavicleR, Bone::UpperArmR, Bone::LowerArmR, Bone::HandR].iter().map(|b| rig.joint[*b as usize]).collect();
        turn(palette, &upper, hips, Quat::from_rotation_x(0.28) * Quat::from_rotation_z(lurch));
        let neck = at(Bone::Neck, palette);
        let sway = (p.age * 0.7).sin() * 0.15;
        turn(palette, &[rig.joint[Bone::Neck as usize], rig.joint[Bone::Head as usize]], neck, Quat::from_rotation_z(0.25 + sway) * Quat::from_rotation_x(0.15));
    }

    // Balancing: the arms go out to the sides with the elbows bent and the
    // chest leans a little over the feet, as far as the footing works.
    if p.pose == "balance" && !lying {
        let k = t.clamp(0.0, 1.0);
        let waist = at(Bone::Spine1, palette);
        let upper: Vec<usize> = [Bone::Spine2, Bone::Spine3, Bone::Neck, Bone::Head, Bone::ClavicleL, Bone::UpperArmL, Bone::LowerArmL, Bone::HandL, Bone::ClavicleR, Bone::UpperArmR, Bone::LowerArmR, Bone::HandR].iter().map(|b| rig.joint[*b as usize]).collect();
        turn(palette, &upper, waist, Quat::from_rotation_x(0.22 * k));
        for left in [true, false] {
            let side = if left { 1.0 } else { -1.0 };
            let [upper, fore, hand] = arm(left);
            let shoulder = at(if left { Bone::UpperArmL } else { Bone::UpperArmR }, palette);
            turn(palette, &[upper, fore, hand], shoulder, Quat::from_rotation_z(side * 1.05 * k) * Quat::from_rotation_x(-0.25 * k));
            let elbow = at(if left { Bone::LowerArmL } else { Bone::LowerArmR }, palette);
            turn(palette, &[fore, hand], elbow, Quat::from_rotation_x(-0.45 * k));
        }
        // Blending the crouch into the stance lowers the root further than
        // the bent legs reach: lift the body until the lower ankle is back
        // at its standing height, so the soles stay on the roof.
        let ankle = at(Bone::FootL, palette).y.min(at(Bone::FootR, palette).y);
        let standing = body.rest(Bone::FootL).y.min(body.rest(Bone::FootR).y);
        if ankle < standing {
            let lift = Mat4::from_translation(Vec3::Y * (standing - ankle));
            for (bone, _) in JOINTS { let j = rig.joint[bone as usize]; palette[j] = lift * palette[j]; }
        }
    }

    // Feeding: down on the haunches and doubled over what lies in front,
    // the face in it.
    if p.pose == "feed" {
        let hips = at(Bone::Spine1, palette);
        let upper: Vec<usize> = [Bone::Spine2, Bone::Spine3, Bone::Neck, Bone::Head, Bone::ClavicleL, Bone::UpperArmL, Bone::LowerArmL, Bone::HandL, Bone::ClavicleR, Bone::UpperArmR, Bone::LowerArmR, Bone::HandR].iter().map(|b| rig.joint[*b as usize]).collect();
        turn(palette, &upper, hips, Quat::from_rotation_x(0.95));
        let neck = at(Bone::Neck, palette);
        turn(palette, &[rig.joint[Bone::Neck as usize], rig.joint[Bone::Head as usize]], neck, Quat::from_rotation_x(0.35));
    }

    // Out of breath: bent forward from the waist, the chest heaving with
    // each breath, the head up to see ahead, the arms heavy.
    let tired = (p.prev_tired + (p.tired - p.prev_tired) * alpha).clamp(0.0, 1.0);
    if tired > 0.01 && !lying {
        let waist = at(Bone::Spine1, palette);
        let breath = (p.age * 5.5).sin();
        let upper: Vec<usize> = [Bone::Spine2, Bone::Spine3, Bone::Neck, Bone::Head, Bone::ClavicleL, Bone::UpperArmL, Bone::LowerArmL, Bone::HandL, Bone::ClavicleR, Bone::UpperArmR, Bone::LowerArmR, Bone::HandR].iter().map(|b| rig.joint[*b as usize]).collect();
        turn(palette, &upper, waist, Quat::from_rotation_x(tired * (0.42 + 0.05 * breath)));
        let chest = at(Bone::Spine3, palette);
        let shoulders: Vec<usize> = [Bone::ClavicleL, Bone::UpperArmL, Bone::LowerArmL, Bone::HandL, Bone::ClavicleR, Bone::UpperArmR, Bone::LowerArmR, Bone::HandR].iter().map(|b| rig.joint[*b as usize]).collect();
        turn(palette, &shoulders, chest, Quat::from_rotation_x(-tired * 0.06 * breath));
        let neck = at(Bone::Neck, palette);
        turn(palette, &[rig.joint[Bone::Neck as usize], rig.joint[Bone::Head as usize]], neck, Quat::from_rotation_x(-tired * 0.3));
    }

    // Wound up: the chest turns the right shoulder back about the waist and
    // leans away from the blow to come; negative swings through past front.
    let coil = p.prev_coil + (p.coil - p.prev_coil) * alpha;
    if coil.abs() > 0.01 && !lying {
        let waist = at(Bone::Spine1, palette);
        let upper: Vec<usize> = [Bone::Spine2, Bone::Spine3, Bone::Neck, Bone::Head, Bone::ClavicleL, Bone::UpperArmL, Bone::LowerArmL, Bone::HandL, Bone::ClavicleR, Bone::UpperArmR, Bone::LowerArmR, Bone::HandR].iter().map(|b| rig.joint[*b as usize]).collect();
        turn(palette, &upper, waist, Quat::from_rotation_y(-coil * 0.8) * Quat::from_rotation_x(-coil.max(0.0) * 0.15));
        // The head keeps looking at the target.
        let neck = at(Bone::Neck, palette);
        turn(palette, &[rig.joint[Bone::Neck as usize], rig.joint[Bone::Head as usize]], neck, Quat::from_rotation_y(coil * 0.6));
    }

    let yaw = p.prev_yaw + ((p.yaw - p.prev_yaw + PI).rem_euclid(TAU) - PI) * alpha;
    response.apply(rig, body, palette, yaw, legs);

    // A blow: the upper body jolts along it from the waist, the head
    // whips further, and both swing back.
    let jolt = p.prev_jolt + (p.jolt - p.prev_jolt) * alpha;
    if jolt.length_squared() > 1e-5 && !lying {
        let waist = at(Bone::Spine1, palette);
        let upper: Vec<usize> = [Bone::Spine2, Bone::Spine3, Bone::Neck, Bone::Head, Bone::ClavicleL, Bone::UpperArmL, Bone::LowerArmL, Bone::HandL, Bone::ClavicleR, Bone::UpperArmR, Bone::LowerArmR, Bone::HandR].iter().map(|b| rig.joint[*b as usize]).collect();
        turn(palette, &upper, waist, Quat::from_rotation_x(jolt.x) * Quat::from_rotation_z(jolt.y));
        let neck = at(Bone::Neck, palette);
        turn(palette, &[rig.joint[Bone::Neck as usize], rig.joint[Bone::Head as usize]], neck, Quat::from_rotation_x(jolt.x * 0.6) * Quat::from_rotation_z(jolt.y * 0.6));
    }

    // Arm poses: the arms swing up about the shoulders (model +z is ahead).
    let raise = |palette: &mut [Mat4], left: bool, pitch: f32, spread: f32| {
        let shoulder = at(if left { Bone::UpperArmL } else { Bone::UpperArmR }, palette);
        let side = if left { 1.0 } else { -1.0 };
        turn(palette, &arm(left), shoulder, Quat::from_rotation_z(side * spread) * Quat::from_rotation_x(-pitch));
    };
    let reach = if zombie && !lying && !rig.clips.contains_key(p.pose.as_str()) { 1.25 } else { 0.0 };
    // Plant the hips first. A seated prop uses the same interpolated wrist
    // contacts as a standing one, measured from the new shoulder position.
    let upper_pose = if let ("sit", Some(seat)) = (p.pose.as_str(), p.seated) {
        sit(rig, body, palette, Some(seat.height / p.size.y));
        seated_idle(rig, body, p, seat.sample(p.prev_seated, alpha), palette);
        if seat.activity == SeatedActivity::Ride {
            // A low car seat has a footwell ahead of the knees. Swing the
            // shins forward after fitting the pelvis, then ease the ankles
            // back so that the toes point slightly up toward the pedals.
            for bones in [[Bone::CalfL, Bone::FootL, Bone::BallL], [Bone::CalfR, Bone::FootR, Bone::BallR]] {
                let joints = bones.map(|b| rig.joint[b as usize]);
                let knee = at(bones[0], palette);
                turn(palette, &joints, knee, Quat::from_rotation_x(-1.11));
                let ankle = at(bones[1], palette);
                turn(palette, &joints[1..], ankle, Quat::from_rotation_x(0.82));
            }
        } else if seat.activity != SeatedActivity::Hold { return; }
        "hold"
    } else { p.pose.as_str() };
    match upper_pose {
        // Wind-up: both arms high over the head.
        "raise" => { raise(palette, true, 2.5, 0.1); raise(palette, false, 2.5, 0.1); }
        // The blow: from high to low ahead over t.
        "strike" => { let a = 2.5 - 1.9 * t; raise(palette, true, a, 0.05); raise(palette, false, a, 0.05); }
        "reach" => { raise(palette, true, 1.35, 0.05); raise(palette, false, 1.35, 0.05); }
        "sit" => {
            for left in [true, false] {
                let [_, elbow, hand] = arm(left);
                raise(palette, left, 0.40, 0.05);
                let pivot = at(if left { Bone::LowerArmL } else { Bone::LowerArmR }, palette);
                turn(palette, &[elbow, hand], pivot, Quat::from_rotation_x(-0.75));
            }
            sit(rig, body, palette, None);
        }
        "shove" => { let a = 1.2 + 0.3 * (t * PI).sin(); raise(palette, true, a, -0.1); raise(palette, false, a, -0.1); }
        "aim" => raise(palette, false, 1.45, -0.05),
        "pat" if t > 0. => {
            let weight = ramp(0., 1., t);
            let shoulder = at(Bone::UpperArmR, palette);
            let grip = p.prev_hold.grip.lerp(p.hold.grip, alpha);
            // Clear the other person's shoulder, then settle onto it from above.
            let wrist = at(Bone::HandR, palette).lerp(shoulder + grip / p.size, weight)
                + Vec3::Y * (0.26 * (PI * weight).sin());
            let hand = arm(false)[2];
            let start = palette[hand].to_scale_rotation_translation().1.normalize();
            let drape = Quat::from_rotation_x(0.13) * Quat::from_rotation_z(-PI * 0.5) * rig.palms[0];
            body.arms.reach_primary(palette, wrist);
            // Level the palm during the lift, before the forearm points up.
            body.arms.orient_primary(palette, start.slerp(drape, ramp(0., 0.58, t)));
            let angle = p.prev_hold.pitch + (p.hold.pitch - p.prev_hold.pitch) * alpha;
            let neck = at(Bone::Neck, palette);
            turn(palette, &[rig.joint[Bone::Neck as usize], rig.joint[Bone::Head as usize]],
                neck, Quat::from_rotation_x(-angle * weight));
        }
        "push" if t > 0. => {
            let target = p.prev_hold.grip.lerp(p.hold.grip, alpha) / p.size;
            hands::push(rig, body, palette, target, t);
        }
        "hold" => {
            let angle = p.prev_hold.pitch + (p.hold.pitch - p.prev_hold.pitch) * alpha;
            let grip = p.prev_hold.grip.lerp(p.hold.grip, alpha);
            let support = p.prev_hold.support.lerp(p.hold.support, alpha);
            let tilt = Quat::from_rotation_x(-angle);
            let shoulder = at(Bone::UpperArmR, palette);
            // Offsets follow the prop in metres even on scaled crowd instances.
            let wrist = shoulder + tilt * grip / p.size;
            body.arms.carry(palette, wrist, wrist + tilt * support / p.size);
            body.arms.orient_primary(palette, tilt * rig.palms[0]);
            body.arms.orient_support(palette, tilt * rig.palms[1]);
            let neck = at(Bone::Neck, palette);
            turn(palette, &[rig.joint[Bone::Neck as usize], rig.joint[Bone::Head as usize]],
                neck, Quat::from_rotation_x(-angle * t * 0.62));
        }
        // Over here: the right hand high, waving side to side.
        "wave" | "idle" | "walk" if greeting > 0.001 && reach == 0. => {
            let weight = ramp(0., 0.82, greeting);
            let phase = p.look as f32 * 2.399;
            let wave = (age * (6.6 + 1.2 * phase.cos()) + phase).sin();
            raise(palette, false, weight * (2.54 + 0.09 * phase.sin()), weight * (0.15 + 0.32 * wave));
            let [_, elbow, hand] = arm(false);
            turn(palette, &[elbow, hand], at(Bone::LowerArmR, palette), Quat::from_rotation_z(weight * 0.18 * wave));
        }
        _ if reach > 0.0 => {
            // The zombie's arms hang forward, swaying out of step.
            let s = (g.phase * TAU).sin() * 0.12;
            raise(palette, true, reach + s, 0.08);
            raise(palette, false, reach - s, 0.08);
        }
        _ => {}
    }
    // Watching something: the neck and the head each take half of the turn.
    let gaze = p.prev_gaze.lerp(p.gaze, alpha);
    if gaze.head != Vec2::ZERO && !lying && p.seated.is_none() {
        let half = Quat::from_rotation_y(0.5 * gaze.head.x) * Quat::from_rotation_x(0.5 * gaze.head.y);
        let [neck, head] = [Bone::Neck, Bone::Head].map(|b| rig.joint[b as usize]);
        turn(palette, &[neck, head], at(Bone::Neck, palette), half);
        turn(palette, &[head], at(Bone::Head, palette), half);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anatomy_is_portable_between_pools_and_preserves_a_reduced_street_body() {
        let mut cfg = HumanPool { count: 1, variety: 1, seed: 812, anatomy: Some(Default::default()), ..Default::default() };
        let mut h = Humans::new(&BTreeMap::from([("studio".into(), cfg.clone())]));
        let pool = &h.pools["studio"];
        assert_eq!(pool.dna("studio", 0), pool.dna("local", 0));
        assert_ne!(pool.dna("studio", 0), pool.dna("studio", 1));
        assert!(h.fit_next().unwrap());
        let id = h.spawn("studio", Vec3::ZERO, 0.).unwrap().unwrap();
        let hand = h.joint(id, "hand_r").unwrap();
        cfg.distant = 128;
        let mut street = Humans::new(&BTreeMap::from([("local".into(), cfg)]));
        assert!(street.fit_next().unwrap());
        let pool = &street.pools["local"];
        let (far, frames) = pool.street(Rig::shared().unwrap(), "local", 0);
        assert!(!frames.is_empty() && !far.indices.is_empty());
        assert!(frames.iter().all(|(p, n)| p.len() == far.positions.len() && p.iter().chain(n).all(|v| v.is_finite())));
        eprintln!("{} street triangles, {} cached poses", far.indices.len()/3, frames.len());
        let id = street.spawn("local", Vec3::ZERO, 0.).unwrap().unwrap();
        // The street palette scales the shared skeleton for each resident.
        let expected = hand * street.people[&id].size;
        assert!(expected.distance(street.joint(id,"hand_r").unwrap()) < 1e-5);
    }

    #[test]
    fn interrupted_browser_fit_keeps_the_prefix_and_attaches_each_slot_once() {
        let mut h = Humans::new(&BTreeMap::from([
            ("guest".into(), HumanPool { count: 2, variety: 2, ..Default::default() }),
            ("host".into(), HumanPool { count: 1, variety: 1, ..Default::default() }),
        ]));
        let mut scene = Scene::default();
        assert!(h.fit_next().unwrap());
        assert_eq!(h.pools["guest"].models.len(), 1);
        assert_eq!(h.pools["host"].models.len(), 0);
        assert!(!h.attached());
        // Play or a returning room can finish an interrupted fit.
        h.attach(&mut scene, 1 << 30).unwrap();
        assert!(!h.fit_next().unwrap());
        assert_eq!(h.pools["guest"].models.len(), 2);
        assert_eq!(h.pools["host"].models.len(), 1);
        assert_eq!(scene.skinning.actors.len(), 3);
    }

    #[test]
    fn eyes_reach_a_target_before_the_head_and_let_go_of_it() {
        let eyes = Vec3::new(0., EYES, 0.);
        for (hz, yaw) in [(30, 0.), (120, 0.), (60, 2.5)] {
            // A metre to the left, a metre ahead: 45 degrees.
            let target = eyes + Quat::from_rotation_y(yaw) * Vec3::new(1., 0., 1.);
            let mut gaze = Gaze { wanted: Some(target), ..Default::default() };
            let run = |gaze: &mut Gaze, seconds: f32| for _ in 0..(seconds * hz as f32) as u32 { gaze.step(eyes, yaw, 1. / hz as f32); };
            run(&mut gaze, 0.1);
            assert!(gaze.weight > 0.6 && gaze.head.x < 0.35, "{gaze:?}");
            run(&mut gaze, 2.);
            assert!(gaze.weight > 0.99 && (0.5..0.6).contains(&gaze.head.x) && gaze.head.y.abs() < 1e-3, "{gaze:?}");
            // Behind them there is nothing to see.
            gaze.wanted = Some(eyes - Quat::from_rotation_y(yaw) * Vec3::Z);
            run(&mut gaze, 2.);
            assert!(gaze.weight < 0.01 && gaze.head.length() < 0.01, "{gaze:?}");
            gaze.wanted = None;
            run(&mut gaze, 3.);
            assert_eq!((gaze.weight, gaze.head), (0., Vec2::ZERO));
        }
    }

    #[test]
    fn reactions_follow_pose_and_recover_at_different_tick_rates() {
        let mut results = Vec::new();
        for hz in [30, 60, 120] {
            let mut p = Person::posed("person", 1, Gait::default());
            let dt = 1. / hz as f32;
            p.pose = "wave".into();
            for _ in 0..hz / 2 { p.react(dt); }
            results.push(p.mood.greeting);
            let mid = p.prev_mood.lerp(p.mood, 0.5).greeting;
            assert!(p.prev_mood.greeting < mid && mid < p.mood.greeting);
            p.pose = "hit_head".into();
            for _ in 0..hz / 10 { p.react(dt); }
            assert!(p.mood.flinch > 0.90);
            p.pose = "idle".into();
            p.tired = 0.7;
            for _ in 0..hz { p.react(dt); }
            assert!(p.mood.greeting < 0.01 && p.mood.flinch < 0.01);
            assert!((p.mood.strain - 0.7).abs() < 0.01);
        }
        assert!(results.iter().all(|v| (*v - results[0]).abs() < 1e-5));
    }

    #[test]
    fn city_wardrobes_share_atlas_and_geometry_and_recolor_the_assigned_actor_only() {
        use std::collections::BTreeSet;
        let mut h = Humans::new(&BTreeMap::from([("resident".into(), HumanPool {
            count: 9, variety: 9, distant: 80, seed: 51, ..Default::default()
        })]));
        let mut scene = Scene::default();
        h.attach(&mut scene, 1 << 30).unwrap();
        let p = &h.pools["resident"];
        assert_eq!((p.models.len(), p.looks.len(), scene.skinning.actors.len()), (9, 72, 9));
        assert!(scene.generated_textures.is_empty() && scene.hair_grooms.is_empty());
        let colors = |f: fn(&render::humans::Instance)->[f32;3]| p.looks.iter().map(|look| f(look).map(f32::to_bits)).collect::<BTreeSet<_>>().len();
        assert_eq!(colors(|v| v.shirt_color()), 24);
        assert!(colors(|v| v.skin_color().into()) > 40);
        assert!(colors(|v| v.hair_and_brows(v.skin_color()).0.into()) >= 8);
        let silhouettes: BTreeSet<_> = p.looks.iter().map(|v| (v.outfit(), v.hair_style())).collect();
        assert_eq!(silhouettes.len(), 9);
        let expected = p.looks[9];
        assert_eq!(p.looks[0].body_scale(), expected.body_scale());
        let builds: BTreeSet<_> = p.looks.iter().enumerate().map(|(i,l)|
            (l.body_scale() * p.street_size("resident", i)).to_array().map(f32::to_bits)).collect();
        assert_eq!(builds.len(), 72);
        let old = scene.materials.clone();
        let materials = p.wardrobe[0].0.dress(&mut scene, &expected, None);
        let mut changed = 0;
        for (i, (a, b)) in old.iter().zip(&scene.materials).enumerate() {
            if a.tint != b.tint { assert!(materials.contains(&i)); changed += 1; }
            assert_eq!((a.layer, a.flags), (b.layer, b.flags));
        }
        assert!(changed >= 5);
        let mesh = &scene.meshes[p.actors[0].mesh];
        let first = mesh.first_cluster as usize;
        assert!(scene.clusters[first..first+mesh.cluster_count as usize].iter()
            .all(|c| materials.contains(&(c.material as usize))));
        assert_eq!(scene.instances.len(), 9+80);
        let layers = scene.textures.len();
        eprintln!("72 street looks: 24 shirt dyes, {} skin tints, {} hair tints, {} trousers, {} shoes, {layers} shared texture layers, {} material records",
            colors(|v| v.skin_color().into()), colors(|v| v.hair_and_brows(v.skin_color()).0.into()), colors(|v| v.trouser_color()), colors(|v| v.shoe_color()), scene.materials.len());
    }

    #[test]
    fn a_crowd_fits_the_renderer() {
        // Dead Miles asks for 66; more than the old 64-actor limit.
        let mut cfg = BTreeMap::new();
        cfg.insert("a".to_string(), HumanPool { count: 50, variety: 1, style: "zombie".into(), ..Default::default() });
        cfg.insert("b".to_string(), HumanPool { count: 16, variety: 1, ..Default::default() });
        let mut h = Humans::new(&cfg);
        let mut scene = render::Scene::default();
        assert_eq!(h.attach(&mut scene, 1 << 31).unwrap(), None);
        assert_eq!(scene.skinning.actors.len(), 66);
        // The face and eyes of every instance share one recipe per identity.
        // A CPU scene owns only previews, even after all 66 actors are attached.
        assert_eq!(scene.generated_textures.len(), 2);
        for &layer in scene.generated_textures.keys() {
            let face = &scene.textures[layer as usize];
            assert_eq!(face.rgba.dimensions(), (64, 64));
            assert_eq!(face.normal.as_ref().unwrap().dimensions(), (64, 64));
        }
        // Player slots survive while the larger ambient pool shrinks.
        cfg.get_mut("b").unwrap().reserved = 16;
        let mut h = Humans::new(&cfg);
        let mut scene = render::Scene::default();
        let note = h.attach(&mut scene, 64 << 20).unwrap().expect("a note that pools were cut");
        assert!(note.contains("cut"), "{note}");
        let (free, total) = h.room("a").unwrap();
        assert!(total < 50 && free == total, "{free} of {total}");
        assert!(scene.skinning.actors.len() < 66);
        assert_eq!(h.room("b"), Some((16, 16)));
    }

    #[test]
    fn a_ragdoll_falls_where_it_stood_along_the_blow_and_settles() {
        let mut cfg = BTreeMap::new();
        cfg.insert("z".to_string(), HumanPool { count: 2, style: "zombie".into(), ..Default::default() });
        let mut h = Humans::new(&cfg);
        let a = h.spawn("z", Vec3::new(3.0, 0.0, 2.0), 0.6).unwrap().unwrap();
        h.tick(1.0 / 60.0);
        let names = ["head", "hips", "hand_l", "foot_r", "knee_l"];
        let before: Vec<Vec3> = names.iter().map(|n| h.joint(a, n).unwrap()).collect();
        assert!(h.ragdoll(a, Vec3::new(4.0, 0.0, 0.0)).unwrap());
        // The fall starts from the pose it stood in.
        for (n, b) in names.iter().zip(&before) {
            let now = h.joint(a, n).unwrap();
            assert!(now.distance(*b) < 0.02, "{n} jumped from {b} to {now}");
        }
        for _ in 0..30 { h.tick(1.0 / 60.0); }
        assert!(h.falling() == 1);
        for _ in 0..330 { h.tick(1.0 / 60.0); }
        assert_eq!(h.falling(), 0, "settled and frozen");
        let head = h.joint(a, "head").unwrap();
        let hips = h.joint(a, "hips").unwrap();
        assert!(head.y < 0.5 && head.y > -0.1, "the head lies on the ground: {head}");
        assert!(hips.y < 0.45 && hips.y > -0.1, "hips {hips}");
        assert!(head.x > before[0].x + 0.3, "fell along the blow: {head} from {}", before[0]);
        for n in names { assert!(h.joint(a, n).unwrap().is_finite()); }
        // Getting up (any other pose) ends it; removing frees everything.
        h.stand(a);
        assert!(h.joint(a, "head").unwrap().y > 1.2);
        h.ragdoll(a, Vec3::Z).unwrap();
        assert!(h.remove(a));
        assert_eq!(h.falling(), 0);
    }

    #[test]
    fn settled_ragdoll_queries_and_impulse_preserve_its_exact_pose() {
        let cfg = BTreeMap::from([("resident".to_owned(), HumanPool { count: 1, ..Default::default() })]);
        let mut h = Humans::new(&cfg);
        let id = h.spawn("resident", Vec3::new(4., 0., -7.), 0.8).unwrap().unwrap();
        h.tick(1. / 60.);
        assert!(h.ragdoll_raycast(id, Vec3::ZERO, Vec3::Z, 30.).is_none());
        assert!(h.ragdoll(id, Vec3::new(2., 0., -1.)).unwrap());
        for _ in 0..400 { h.tick(1. / 60.); }
        assert_eq!(h.falling(), 0);
        let point = h.joint(id, "hand_l").unwrap();
        let origin = h.joint(id, "hips").unwrap() + 2. * Vec3::Y;
        let nearest = h.ragdoll_closest(id, origin).unwrap();
        let distance = h.ragdoll_raycast(id, origin, Vec3::NEG_Y, 4.).unwrap();
        assert!((1.4..2.05).contains(&distance), "posed capsule distance {distance}");
        assert!(nearest.distance(origin) <= distance + 0.001);
        assert!(h.ragdoll_raycast(id, origin, Vec3::NEG_Y, distance - 0.01).is_none());
        assert!(h.ragdoll_raycast(id, origin + Vec3::X * 4., Vec3::NEG_Y, 5.).is_none());
        assert!(h.ragdoll_raycast(id, origin, Vec3::ZERO, 5.).is_none());
        let before: Vec<_> = JOINT_NAMES.iter().map(|(name, _)| h.joint(id, name).unwrap()).collect();
        assert!(h.ragdoll_hit(id, point, Vec3::ZERO).unwrap());
        assert_eq!(h.falling(), 0);
        assert!(h.ragdoll_hit(id, point, Vec3::new(3., 5., 0.)).unwrap());
        assert_eq!(h.falling(), 1);
        for ((name, _), before) in JOINT_NAMES.iter().zip(before) {
            assert!(h.joint(id, name).unwrap().distance(before) < 0.001, "{name} snapped on wake");
        }
        assert!(h.ragdoll_closest(id, origin).unwrap().distance(nearest) < 0.001);
        assert!((h.ragdoll_raycast(id, origin, Vec3::NEG_Y, 4.).unwrap() - distance).abs() < 0.001);
        for _ in 0..8 { h.tick(1. / 60.); }
        assert!(h.joint(id, "hand_l").unwrap().distance(point) > 0.025);
        assert!(h.remove(id));
        assert!(h.ragdoll_closest(id, point).is_none());
        assert!(!h.ragdoll_hit(id, point, Vec3::Y).unwrap());
        assert_eq!(h.falling(), 0);
    }

    #[test]
    fn passive_ragdoll_starts_from_inherited_motion_without_a_launch() {
        let cfg = BTreeMap::from([("resident".to_string(), HumanPool { count: 1, ..Default::default() })]);
        let mut people = Humans::new(&cfg);
        let id = people.spawn("resident", Vec3::ZERO, 0.).unwrap().unwrap();
        people.tick(1. / 60.);
        let hips = people.joint(id, "hips").unwrap();
        assert!(people.ragdoll_with_motion(id, Vec3::X * 2., Some(Vec3::ZERO)).unwrap());
        assert!(people.joint(id, "hips").unwrap().distance(hips) < 0.001);
        people.tick(1. / 60.);
        let delta = people.joint(id, "hips").unwrap() - hips;
        assert!(delta.x > 0.018 && delta.x < 0.047, "inherited sideways motion {delta}");
        assert!(delta.y < 0.005, "no upward launch on passive release: {delta}");
        assert!(people.ragdoll_with_motion(id, Vec3::ZERO, Some(Vec3::NAN)).is_err());
    }

    #[test]
    fn point_impact_keeps_walk_motion_and_only_adds_velocity_at_the_contact() {
        let cfg = BTreeMap::from([("resident".to_string(), HumanPool { count: 1, ..Default::default() })]);
        let travel = |step: f32, kick: Vec3| {
            let mut people = Humans::new(&cfg);
            let id = people.spawn("resident", Vec3::ZERO, 0.).unwrap().unwrap();
            people.tick(1. / 60.);
            people.tick_start();
            people.people.get_mut(&id).unwrap().pos.x += step;
            let hand = people.joint(id, "hand_l").unwrap();
            let hips = people.joint(id, "hips").unwrap();
            assert!(people.ragdoll_impact(id, hand, kick, None, 60.).unwrap());
            // A further hit on a moving rig must never reapply carried motion.
            assert!(people.ragdoll_impact(id, hand, Vec3::ZERO, Some(Vec3::splat(35.)), 60.).unwrap());
            people.tick(1. / 60.);
            (people.joint(id, "hips").unwrap() - hips, people.joint(id, "hand_l").unwrap() - hand)
        };
        let stationary = travel(0., Vec3::Z * 6.);
        let walking = travel(3. / 60., Vec3::Z * 6.);
        let unstruck = travel(3. / 60., Vec3::ZERO);
        let teleported = travel(10., Vec3::ZERO);
        assert!((walking.0.x - stationary.0.x - 0.05).abs() < 0.012, "{walking:?} vs {stationary:?}");
        assert!((walking.1.z - unstruck.1.z) > 0.02, "{walking:?} vs {unstruck:?}");
        assert!((walking.0.z - unstruck.0.z).abs() < 0.015, "the hand takes the initial impulse");
        assert!(teleported.0.x.abs() < 0.02, "a scripted placement must not launch the body");
    }

    #[test]
    fn vehicle_ragdoll_travels_lands_and_recovers_beside_a_parked_chassis() {
        use crate::ragdoll::Obstacle;
        use kern::collide::YawBox;
        let cfg = BTreeMap::from([("resident".to_string(), HumanPool { count: 2, ..Default::default() })]);
        let land = |parked: bool| {
            let mut people = Humans::new(&cfg);
            let id = people.spawn("resident", Vec3::ZERO, 0.).unwrap().unwrap();
            let shape = YawBox::new(Vec3::new(3.3, 0.85, 0.), Vec3::new(1.8, 1.7, 4.4), 0.);
            if parked { people.set_obstacles(BTreeMap::from([(7, Obstacle {
                shape, previous: shape.center, previous_yaw: 0., chassis: None,
            })])); }
            assert!(people.ragdoll(id, Vec3::X * 16.).unwrap());
            assert!(people.recover(id).is_none());
            for _ in 0..255 { people.tick(1. / 60.); }
            let hips = people.joint(id, "hips").unwrap();
            let feet = people.recover(id).expect("landed and ready to get up");
            assert!(people.recover(id).is_none(), "the same fall recovers once");
            assert!(feet.is_finite() && feet.y.abs() < 0.001);
            assert_eq!(people.people[&id].pose, "rise");
            assert_eq!(people.people[&id].pos, feet);
            assert!(hips.y > -0.1, "body did not fall through its ground: {hips}");
            if parked {
                assert!(shape.push_out(feet + Vec3::Y * 0.85, 0.33, 0.85).is_none());
                assert!(hips.x < shape.center.x - shape.half.x + 0.15, "hips penetrated parked chassis: {hips}");
            }
            feet
        };
        let open = land(false);
        let parked = land(true);
        assert!(open.x > 5. && parked.x + 2. < open.x, "open {open}, parked {parked}");
    }

    #[test]
    fn an_old_ragdoll_keeps_riding_a_moving_support_and_falls_when_it_leaves() {
        use crate::ragdoll::Obstacle;
        use kern::collide::YawBox;
        let cfg = BTreeMap::from([("resident".into(), HumanPool { count: 1, ..Default::default() })]);
        let mut people = Humans::new(&cfg);
        let id = people.spawn("resident", Vec3::ZERO, 0.).unwrap().unwrap();
        people.tick(1. / 60.);
        people.ragdoll_with_motion(id, Vec3::ZERO, Some(Vec3::ZERO)).unwrap();
        let size = Vec3::new(10., 0.2, 10.);
        let mut previous = Vec3::Y * -0.1;
        let mut at_four = 0.;
        for tick in 1..=360 {
            let center = previous + Vec3::Y * 0.01;
            people.set_obstacles(BTreeMap::from([(1, Obstacle {
                shape: YawBox::new(center, size, 0.), previous, previous_yaw: 0., chassis: None,
            })]));
            people.tick(1. / 60.);
            previous = center;
            if tick == 240 { at_four = people.joint(id, "hips").unwrap().y; }
        }
        let carried = people.joint(id, "hips").unwrap().y;
        assert!(carried > at_four + 1., "support moved 1.2m after four seconds: {at_four} -> {carried}");
        assert!(people.recover(id).is_none(), "cannot get up on moving support");
        people.set_obstacles(BTreeMap::from([(1, Obstacle {
            shape: YawBox::new(previous, size, 0.), previous, previous_yaw: 0., chassis: None,
        })]));
        for _ in 0..180 { people.tick(1. / 60.); }
        assert_eq!(people.falling(), 1, "keep the rig attached to its parked support");
        assert!(people.dolls.settled(id), "can get up while supported and parked");
        people.set_obstacles(BTreeMap::new());
        for _ in 0..15 { people.tick(1. / 60.); }
        let midair = people.joint(id, "hips").unwrap().y;
        assert!(midair > 0.8 && midair < carried - 0.2 && people.falling() == 1, "rig still falls at {midair}");
        for _ in 0..300 { people.tick(1. / 60.); }
        assert_eq!(people.falling(), 0);
        assert!(people.recover(id).is_some());
    }

    #[test]
    fn contact_with_the_compact_rotates_the_doll_over_the_hood() {
        use physics::vehicle::{CarSpec, fleet::{Fleet, Pedals}};
        use kern::collide::YawBox;
        use crate::ragdoll::Obstacle;

        let road = YawBox::new(Vec3::new(0., -0.5, 0.), Vec3::new(40., 1., 200.), 0.);
        let mut fleet = Fleet::new([road].into_iter());
        let car = fleet.spawn(CarSpec::compact(), Vec3::new(0., 0., 18.), 0.);
        fleet.drive(car, Some(Pedals { throttle: 0.85, ..Default::default() }));
        let cfg = BTreeMap::from([("resident".to_string(), HumanPool { count: 1, ..Default::default() })]);
        let mut people = Humans::new(&cfg);
        let id = people.spawn("resident", Vec3::ZERO, 0.).unwrap().unwrap();
        let mut contact_tick = None;
        let mut on_hood = false;
        let mut tilted = false;
        for tick in 0..420 {
            fleet.step(1. / 60.);
            let hull = fleet.chassis_contact(car, None).unwrap();
            let origin = hull.current.0;
            if contact_tick.is_none() && origin.z <= 2.45 {
                assert!(people.ragdoll_with_motion(id, Vec3::ZERO, Some(Vec3::ZERO)).unwrap());
                contact_tick = Some(tick);
            }
            let Some(start) = contact_tick else { people.tick(1. / 60.); continue; };
            let shape = YawBox::new(origin + Vec3::Y * 0.47, Vec3::new(1.96, 1.3, 4.44), 0.);
            people.set_obstacles(BTreeMap::from([(car, Obstacle {
                shape, previous: hull.previous.0 + Vec3::Y * 0.47, previous_yaw: 0., chassis: Some(hull.clone()),
            })]));
            people.tick(1. / 60.);
            let chest = people.joint(id, "chest").unwrap();
            let hips = people.joint(id, "hips").unwrap();
            let head = people.joint(id, "head").unwrap();
            let local = hull.current.1.inverse() * (chest - origin);
            let across = local.z > -2.025 && local.z < -0.86 && local.x.abs() < 0.9 && local.y > 0.58;
            on_hood |= across;
            tilted |= across && (head - hips).normalize_or_zero().y < 0.75;
            if tick - start == 110 { break; }
        }
        assert!(contact_tick.is_some() && on_hood, "torso never crossed above the hood");
        assert!(tilted, "torso remained upright while passing over the hood");
    }

    #[test]
    fn four_nearby_moving_chassis_push_four_ragdolls_and_release_their_colliders() {
        use crate::ragdoll::Obstacle;
        use kern::collide::YawBox;
        let cfg = BTreeMap::from([("resident".to_string(), HumanPool { count: 4, ..Default::default() })]);
        let mut people = Humans::new(&cfg);
        let mut ids = vec![];
        for seat in 0..4 {
            let id = people.spawn("resident", Vec3::Z * (seat as f32 * 25.), 0.).unwrap().unwrap();
            people.ragdoll(id, Vec3::ZERO).unwrap();
            ids.push(id);
        }
        for tick in 0..36 {
            let mut boxes = BTreeMap::new();
            for car in 0..40 {
                let previous = Vec3::new(-2.7 + tick as f32 * 0.14, 0.77, car as f32 * 25.);
                let shape = YawBox::new(previous + Vec3::X * 0.14, Vec3::new(2., 1.54, 4.4), 0.);
                boxes.insert(car, Obstacle { shape, previous, previous_yaw: 0., chassis: None });
            }
            people.set_obstacles(boxes);
            people.tick(1. / 60.);
            assert_eq!(people.dolls.obstacle_count(), 4);
        }
        for id in ids {
            let hips = people.joint(id, "hips").unwrap();
            assert!(hips.x > 1.5, "moving chassis displaced hips: {hips}");
            people.remove(id);
        }
        people.tick(1. / 60.);
        assert_eq!(people.dolls.obstacle_count(), 0);
        assert_eq!(people.falling(), 0);
    }

    #[test]
    fn strafing_turns_the_legs_not_the_body() {
        let mut cfg = BTreeMap::new();
        cfg.insert("p".to_string(), HumanPool { count: 1, ..Default::default() });
        let mut h = Humans::new(&cfg);
        let a = h.spawn("p", Vec3::ZERO, 0.0).unwrap().unwrap();
        let walk = |h: &mut Humans, step: Vec3| for _ in 0..60 { h.tick_start(); let p = h.people.get_mut(&a).unwrap(); p.pos += step / 60.0; h.tick(1.0 / 60.0); };
        // Facing +z, walking +x: the legs turn right, the cycle runs forward.
        walk(&mut h, Vec3::X * 1.3);
        let p = &h.people[&a];
        assert!(p.legs > 1.0, "legs {}", p.legs);
        let phase = p.to.phase;
        // Straight back: no turn, the cycle runs backwards.
        walk(&mut h, -Vec3::Z * 1.3);
        let p = &h.people[&a];
        assert!(p.legs.abs() < 0.1, "legs {}", p.legs);
        assert!(p.to.phase < phase, "backwards: {} after {}", p.to.phase, phase);
        // Standing still: the legs come back under the body.
        walk(&mut h, Vec3::ZERO);
        assert!(h.people[&a].legs.abs() < 0.05);
    }

    #[test]
    fn dialogue_follows_an_avatar_and_stops_without_a_final_sample() {
        let mut p = Person::posed("local", 1, Gait::default());
        p.voice = Some(0.7);
        p.set_pose("walk".into());
        p.react(1. / 60.);
        assert_eq!(p.mood.voice, 0.7);
        assert!(p.mood.emphasis > 0.);
        p.react(1. / 60.);
        assert_eq!((p.mood.voice, p.mood.emphasis), (0., 0.));
        assert_eq!(p.prev_mood.voice, 0.7);
    }

    #[test]
    fn seated_speech_tracks_the_voice_and_releases_when_the_actor_is_reused() {
        let mut p = Person::posed("resident", 1, Gait::default());
        p.set_pose("sit".into());
        for i in 0..30 {
            p.seated("cat", i as f32 / 60., -0.21, 0.8, 0.51).unwrap();
            p.react(1. / 60.);
        }
        assert_eq!(p.mood.voice, 0.8);
        assert!(p.mood.emphasis > 0.90);
        p.seated("cat", 0.5, 0.46, 0., 0.51).unwrap();
        p.react(1. / 60.);
        assert_eq!(p.mood.voice, 0.);
        assert!(p.mood.emphasis > 0.75);
        p.seated("chat", 0.52, 0., 1., 0.51).unwrap();
        p.react(1. / 60.);
        assert_eq!((p.mood.voice, p.mood.emphasis), (0., 0.));
    }

    #[test]
    fn pat_places_the_open_right_hand_and_leaves_the_other_arm_at_rest() {
        let rig = Rig::shared().unwrap();
        // The unfitted capture skeleton has a shorter arm than an adult.
        let person = render::humans::Instance::person(841, Vec3::ZERO, 0., &Default::default());
        let body = &rig.skeleton_of(&person).unwrap();
        let mut p = Person::posed("local", 0, Gait::default());
        let mut idle = vec![Mat4::IDENTITY; rig.character.joint_count];
        pose(rig, body, &p, false, 1., &mut idle);
        let mut palette = idle.clone();
        p.set_pose("pat".into());
        p.hold.grip = Vec3::new(0.06, 0.04, 0.4);
        p.hold.pitch = -0.12;
        p.prev_hold = p.hold;
        p.t = 1.;
        let at = |b: Bone, pose: &[Mat4]| pose[rig.joint[b as usize]].transform_point3(body.rest(b));
        for size in [Vec3::ONE, Vec3::new(1.13, 0.93, 1.08)] {
            p.size = size;
            pose(rig, body, &p, false, 0., &mut palette);
            assert_eq!(palette, idle);
            pose(rig, body, &p, false, 0.005, &mut palette);
            assert!(at(Bone::LowerArmR, &palette).distance(at(Bone::LowerArmR, &idle)) < 0.002);
            pose(rig, body, &p, false, 0.8, &mut palette);
            let lifted = at(Bone::HandR, &palette);
            pose(rig, body, &p, false, 1., &mut palette);
            let wrist = at(Bone::HandR, &palette);
            assert!(lifted.y > wrist.y + 0.01);
            let offset = (wrist - at(Bone::UpperArmR, &palette)) * size;
            assert!(offset.distance(p.hold.grip) < 0.001, "{offset:?}");
            let hand = palette[rig.joint[Bone::HandR as usize]];
            let frame = render::humans::hand_frame(false);
            let fingers = hand.transform_vector3(frame * Vec3::X);
            assert!(fingers.z > 0.98 && fingers.y < -0.05);
            assert!(hand.transform_vector3(frame * Vec3::Y).y > 0.98);
            assert!(palette[rig.joint[Bone::Head as usize]].transform_vector3(Vec3::Z).y < -0.1);
            for b in [Bone::UpperArmL, Bone::LowerArmL, Bone::HandL] {
                let i = rig.joint[b as usize];
                assert_eq!(palette[i], idle[i]);
            }
        }
    }

    #[test]
    fn pat_smiles_without_triggering_a_wave_when_released() {
        let mut p = Person::posed("local", 0, Gait::default());
        p.set_pose("pat".into());
        p.t = 1.;
        p.react(0.25);
        assert_eq!(p.face_mood(0.).greeting, 0.);
        assert_eq!(p.face_mood(1.).greeting, 0.85);
        p.set_pose("idle".into());
        assert_eq!(p.face_mood(1.).greeting, 0.);
    }

    #[test]
    fn seated_pet_contact_follows_a_broad_fitted_sitter() {
        let rig = Rig::shared().unwrap();
        let mut palette = vec![Mat4::IDENTITY; rig.character.joint_count];
        let mut people = Humans::new(&BTreeMap::from([("guest".into(), HumanPool {
            count: 1, variety: 1, height: [1.82; 2], weight: Some([116.; 2]),
            frame: Some([0.87; 2]), muscle: Some([0.43; 2]),
            androgen: Some([0.93; 2]), fat_distribution: Some([0.76; 2]), ..Default::default()
        })]));
        let id = people.spawn("guest", Vec3::ZERO, 0.).unwrap().unwrap();
        people.people.get_mut(&id).unwrap().set_pose("sit".into());
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = -min;
        // Check the underside of the knuckles in the hand's own frame,
        // through a stroke, its lifted return and the speaker's head turns.
        let contact = render::humans::hand_frame(false) * Vec3::new(0.097, -0.003, 0.);
        for i in 0..80 {
            let p = people.people.get_mut(&id).unwrap();
            let (gaze, voice) = if i % 36 < 24 { (-0.55, 0.8) } else { (0.46, 0.) };
            p.seated("cat", i as f32 * 0.125, gaze, voice, 0.51).unwrap();
            p.react(1. / 60.);
            let p = &people.people[&id];
            let body = people.skeleton(rig, p);
            pose(rig, body, p, false, 1., &mut palette);
            let hand = palette[rig.joint[Bone::HandR as usize]];
            let at = p.size * hand.transform_point3(body.rest(Bone::HandR) + contact);
            min = min.min(at);
            max = max.max(at);
        }
        assert!(min.x < -0.120 && max.x > -0.060, "{min:?}..{max:?}");
        assert!((0.81..0.845).contains(&min.y) && max.y - min.y > 0.026, "{min:?}..{max:?}");
        assert!(min.z > 0.38 && max.z < 0.445, "{min:?}..{max:?}");
    }

    #[test]
    fn finger_pads_follow_the_rounded_edge_through_a_head_turn() {
        let cfg = HumanPool {
            count: 6,
            variety: 6,
            seed: 41,
            anatomy: Some(Default::default()),
            fingers: true,
            ..Default::default()
        };
        let mut h = Humans::new(&BTreeMap::from([("player".into(), cfg)]));
        while h.fit_next().unwrap() {}
        let rig = Rig::shared().unwrap();
        let pool = &h.pools["player"];
        for (slot, model) in pool.models.iter().enumerate() {
            let body = pool.skeleton(rig, "player", slot);
            let mesh = model.far_mesh(model.triangles, |tag| (tag == 4).then_some(0), None);
            let mut p = Person::posed("player", 0, Gait::default());
            p.set_pose("sit".into());
            let mut palette = vec![Mat4::IDENTITY; model.joint_count];
            for (curve, yaw) in [(0., -1.), (1., 1.)] {
                let a = TablePose {
                    curve,
                    head: Vec3::X * yaw,
                    lean: 0.13,
                    ..TablePose::default()
                };
                p.at_table(0., 0.47, a).unwrap();
                pose(rig, body, &p, false, 1., &mut palette);
                model.pose_fingers(&mut palette, a.fingers(0., body.stature()));
                let (pos, _) = mesh.pose(&palette);
                // Distance to the elliptical leather rail for each fingertip.
                let mut gap = [f32::INFINITY; 10];
                let base = model.joint_count - 20;
                for (&q, inf) in pos.iter().zip(&mesh.influences) {
                    if inf.weights[6] < 0.9 || inf.joints[6] < base as u32 {
                        continue;
                    }
                    let k = (inf.joints[6] as usize - base) / 2;
                    let d = if curve == 0. {
                        q.z - 0.39
                    } else {
                        q.x.hypot(1.15 - q.z) - 0.76
                    };
                    let leather = 0.79 + 0.05625 * (1. - (d / 0.075).powi(2)).max(0.).sqrt();
                    gap[k] = gap[k].min(q.y - leather);
                }
                let mut worst = 0.;
                for tri in mesh.indices.chunks_exact(3) {
                    for i in 0..3 {
                        let (u, v) = (tri[i] as usize, tri[(i + 1) % 3] as usize);
                        let stretch =
                            pos[u].distance(pos[v]) - mesh.positions[u].distance(mesh.positions[v]);
                        if stretch > worst
                            && (mesh.influences[u].joints[5] as usize >= base
                                || mesh.influences[v].joints[5] as usize >= base)
                        {
                            worst = stretch;
                        }
                    }
                }
                assert!(worst < 0.010, "slot {slot} torn finger seam {worst}");
                assert!(gap.iter().all(|m| (-0.003..0.009).contains(m)), "{gap:?}");
            }
        }
    }

    #[test]
    fn chin_contact_follows_the_posed_head() {
        let cfg = HumanPool {
            count: 6, variety: 6, seed: 41, anatomy: Some(Default::default()), fingers: true,
            ..Default::default()
        };
        let mut h = Humans::new(&BTreeMap::from([("player".into(), cfg)]));
        while h.fit_next().unwrap() {}
        let rig = Rig::shared().unwrap();
        let pool = &h.pools["player"];
        for (slot, model) in pool.models.iter().enumerate() {
            let body = pool.skeleton(rig, "player", slot);
            let mesh = model.far_mesh(model.triangles, |tag| (tag == 4).then_some(0), None);
            let face = model.far_mesh(model.triangles, |tag| (tag == 11).then_some(0), None);
            let mut p = Person::posed("player", 0, Gait::default());
            p.set_pose("sit".into());
            let mut palette = vec![Mat4::IDENTITY; model.joint_count];
            let h = body.stature();
            let origin = body.rest(Bone::Head);
            let surface: Vec<Vec3> = face.positions.iter().map(|q| (*q - origin) / h).collect();
            let mut last_y = f32::NEG_INFINITY;
            for stroke in [-1., 0., 1.] {
                let a = TablePose {
                    head: Vec3::new(0.35 * stroke, 0.18, 0.05), lean: 0.18,
                    chin: 1., stroke, ..TablePose::default()
                };
                p.at_table(0., 0.47, a).unwrap();
                pose(rig, body, &p, false, 1., &mut palette);
                model.pose_fingers(&mut palette, a.fingers(0., h));
                let (pos, _) = mesh.pose(&palette);
                let inv = palette[rig.joint[Bone::Head as usize]].inverse();
                let mut gap = [f32::INFINITY; 5];
                let mut index_y = f32::NEG_INFINITY;
                let start = model.joint_count - 20;
                for (&q, inf) in pos.iter().zip(&mesh.influences) {
                    let joint = inf.joints[6] as usize;
                    if inf.weights[6] < 0.5 || !(start..start + 10).contains(&joint) {
                        continue;
                    }
                    let local = (inv.transform_point3(q) - origin) / h;
                    let digit = (joint - start) / 2;
                    // Compare the finger pad with the nearest patch of skin
                    // in the head's frame. Allow for the mesh sampling interval.
                    let depth = surface.iter()
                        .filter(|v| (v.x - local.x).abs() < 0.003 && (v.y - local.y).abs() < 0.003)
                        .map(|v| v.z).fold(f32::NEG_INFINITY, f32::max);
                    let d = h * (local.z - depth);
                    if d < gap[digit] {
                        gap[digit] = d;
                        if digit == 1 { index_y = local.y; }
                    }
                }
                assert!(gap[1] < 0.009, "seat {slot}, stroke {stroke}: {gap:?}");
                assert!(gap.iter().all(|d| *d > -0.005), "seat {slot}, stroke {stroke}: {gap:?}");
                assert!(index_y > last_y);
                last_y = index_y;
            }
        }
    }

    #[test]
    fn table_gestures_interpolate_and_release_with_the_seat() {
        let cfg = BTreeMap::from([("guest".into(), HumanPool::default())]);
        let mut h = Humans::new(&cfg);
        let id = h.spawn("guest", Vec3::ZERO, 0.).unwrap().unwrap();
        let p = h.people.get_mut(&id).unwrap();
        let rest = TablePose::default();
        assert!(!p.at_table(0., 0.47, rest).unwrap());
        p.set_pose("sit".into());
        assert!(p.at_table(0., 0.47, rest).unwrap());
        let wrist = h.joint(id, "hand_r").unwrap();
        h.tick_start();
        let p = h.people.get_mut(&id).unwrap();
        let lifted = TablePose { lift: 1., lean: 0.15, eyes: Vec3::new(0.24, 0.18, 0.),
            head: Vec3::new(0.4, 0.2, 0.), smile: 0.8, brow: -0.5,
            lids: 0.6, smirk: -0.8, tension: 0.4, ..rest };
        assert!(p.at_table(0.016, 0.47, lifted).unwrap());
        assert_eq!(p.face_mood(0.5).focus, Vec3::new(0.12, 0.09, 1.));
        assert_eq!(p.face_mood(0.5).greeting, 0.4);
        assert_eq!(p.face_mood(0.5).lids, 0.3);
        assert_eq!(p.face_mood(0.5).smirk, -0.4);
        assert_eq!(p.face_mood(0.5).strain, 0.2);
        assert!(p.at_table(0.02, 0.47, TablePose { chin: f32::NAN, ..rest }).is_err());
        assert!(h.joint(id, "hand_r").unwrap().y > wrist.y + 0.11);
        let push = TablePose { push: 1., reach: 0.9, lean: 0.18, ..rest };
        h.people.get_mut(&id).unwrap().at_table(0.032, 0.47, push).unwrap();
        let pressed = h.joint(id, "hand_r").unwrap();
        let support = h.joint(id, "hand_l").unwrap();
        assert!(pressed.z > wrist.z + 0.15, "rest {wrist:?}, pushing {pressed:?}");
        assert!(support.z > 0.45, "left hand {support:?}");
        let p = h.people.get_mut(&id).unwrap();
        assert!(p.at_table(0., 0.47, TablePose { brow: f32::NAN, ..rest }).is_err());
        p.set_pose("walk".into());
        assert_eq!(p.face_mood(1.).focus, Vec3::ZERO);
    }

    #[test]
    fn seated_activities_keep_contact_and_release_the_actor_when_walking() {
        let cfg = BTreeMap::from([("guest".into(), HumanPool::default())]);
        let mut h = Humans::new(&cfg);
        let id = h.spawn("guest", Vec3::ZERO, 0.).unwrap().unwrap();
        let ankle = h.joint(id, "foot_l").unwrap().y;
        h.people.get_mut(&id).unwrap().set_pose("sit".into());
        for (mode, height) in [("cat", 0.51), ("phone", 0.62), ("chat", 0.56), ("type", 0.51)] {
            let mut min = Vec3::splat(f32::INFINITY);
            let mut max = -min;
            let mut hips = None;
            for frame in 0..80 {
                let seconds = frame as f32 * 0.125;
                let p = h.people.get_mut(&id).unwrap();
                assert!(p.seated(mode, seconds, 0.56, 1., height).unwrap());
                let hip = h.joint(id, "hips").unwrap();
                assert!(hip.distance(*hips.get_or_insert(hip)) < 0.001);
                assert!((height+0.06..height+0.24).contains(&hip.y));
                assert!((h.joint(id, "foot_l").unwrap().y - ankle).abs() < 0.03);
                let hand = h.joint(id, "hand_r").unwrap();
                assert!(hand.is_finite() && hand.z > 0.075, "{mode}: {hand:?}");
                min = min.min(hand);
                max = max.max(hand);
            }
            if mode == "cat" {
                assert!(max.x - min.x > 0.1 && min.y > 0.82 && max.y < 1.03, "{min:?}..{max:?}");
            } else if mode == "type" {
                assert!(min.z > 0.35 && min.y > 0.8 && max.y - min.y > 0.01, "{min:?}..{max:?}");
            } else {
                assert!(max.y - min.y > 0.1, "{mode}: {min:?}..{max:?}");
            }
        }
        let p = h.people.get_mut(&id).unwrap();
        p.set_pose("walk".into());
        assert!(p.seated.is_none() && !p.seated("rest", 0., 0., 0., 0.5).unwrap());
        assert!(h.joint(id, "hips").unwrap().y > 0.85);
    }

    #[test]
    fn seated_people_rest_their_feet_on_the_floor_in_front_of_the_chair() {
        let cfg = BTreeMap::from([("guest".into(), HumanPool::default())]);
        let mut people = Humans::new(&cfg);
        let feet = Vec3::new(4.0, 2.0, -3.0);
        let id = people.spawn("guest", feet, 0.0).unwrap().unwrap();
        let standing_ankle = people.joint(id, "foot_l").unwrap().y;
        people.people.get_mut(&id).unwrap().pose = "sit".into();
        let hip = people.joint(id, "hips").unwrap();
        for (knee, foot) in [("knee_l", "foot_l"), ("knee_r", "foot_r")] {
            let knee = people.joint(id, knee).unwrap();
            let foot = people.joint(id, foot).unwrap();
            assert!(knee.z > hip.z + 0.25 && foot.y < knee.y - 0.25);
            assert!((foot.y - standing_ankle).abs() < 0.035);
            assert!((0.45..0.85).contains(&(hip.y - feet.y)));
        }
    }

    #[test]
    fn a_person_stands_upright_on_their_own_shoulders() {
        let rig = Rig::shared().unwrap();
        let mut cfg = BTreeMap::new();
        cfg.insert("p".to_string(), HumanPool { count: 1, variety: 1, height: [1.8, 1.8], ..Default::default() });
        let mut h = Humans::new(&cfg);
        let a = h.spawn("p", Vec3::ZERO, 0.0).unwrap().unwrap();
        for _ in 0..30 { h.tick(1.0 / 60.0); }
        let at = |n: &str| h.joint(a, n).unwrap();
        // The rig's own shoulders are 0.57 m apart; an adult's about 0.36 m.
        let width = at("shoulder_l").distance(at("shoulder_r"));
        assert!(width > 0.30 && width < 0.42, "shoulders {width} m apart");
        // Head over the hips, hands by the thighs, feet under the hips.
        let (head, hips) = (at("head"), at("hips"));
        assert!((head.z - hips.z).abs() < 0.06, "head {head} over hips {hips}");
        for hand in ["hand_l", "hand_r"] {
            let p = at(hand);
            assert!(p.y < hips.y && p.y > 0.6 && p.x.abs() < 0.36, "{hand} hangs by the thigh: {p}");
        }
        assert!(at("foot_l").distance(at("foot_r")) < 0.30, "feet under the hips");
        // Standing still is not a statue: the chest breathes.
        let mut palette = vec![Mat4::IDENTITY; rig.character.joint_count];
        let mut p = h.people[&a].clone();
        let chest = |p: &Person, palette: &mut Vec<Mat4>| { pose(rig, h.skeleton(rig, p), p, false, 1.0, palette); palette[rig.joint[Bone::Spine3 as usize]] };
        let now = chest(&p, &mut palette);
        p.age += 1.3;
        assert!(chest(&p, &mut palette) != now);
    }

    #[test]
    fn local_player_hands_clear_the_shirt_and_hips_at_rest() {
        let cfg = HumanPool { seed: 45, count: 1, variety: 1, height: [1.63, 1.87], ..Default::default() };
        check_resting_hands(cfg);
    }

    #[test]
    fn resting_hands_clear_full_builds_at_different_muscularities() {
        let mut cfg = crate::config::GameToml::parse(r#"
            [humans.local]
            count = 1
            variety = 1
            seed = 25
            height = [1.62, 1.62]
            weight = [91, 91]
            age = [42, 42]
            androgen = [0.32, 0.32]
            garment = { top = "tshirt", fit = "regular", fabric = "cotton" }
            anatomy = { breadth = 0.72, structure = -0.29, relief = -0.43, taper = -0.14, volume = 0.86 }
        "#).unwrap().humans.remove("local").unwrap();
        check_resting_hands(cfg.clone());
        cfg.muscle = Some([0.95; 2]);
        check_resting_hands(cfg);
    }

    fn check_resting_hands(cfg: HumanPool) {
        let rig = Rig::shared().unwrap();
        let mut humans = Humans::new(&BTreeMap::from([("local".into(), cfg)]));
        let id = humans.spawn("local", Vec3::ZERO, 0.).unwrap().unwrap();
        let mut scene = Scene::default();
        humans.attach(&mut scene, 1 << 30).unwrap();
        let actor = &scene.skinning.actors[0];
        let mut palette = actor.palette.clone();
        let mut player = humans.people[&id].clone();
        let body = humans.skeleton(rig, &player);
        let arm_joints = [Bone::UpperArmL, Bone::LowerArmL, Bone::HandL, Bone::UpperArmR, Bone::LowerArmR, Bone::HandR].map(|b| rig.joint[b as usize] as u32);
        for age in [0., 2.5, 6.] {
            player.age = age;
            pose(rig, body, &player, false, 1., &mut palette);
            for (side, hand) in [(1., Bone::HandL), (-1., Bone::HandR)] {
                let hand = rig.joint[hand as usize] as u32;
                let mut palm = Vec::new();
                let mut torso = Vec::new();
                for (v, inf) in scene.vertices.iter().zip(&actor.influences) {
                    let p = render::skinning::skin_position(v.pos.into(), inf, &palette);
                    let mut arm_weight = 0.;
                    let mut hand_weight = 0.;
                    for (joint, weight) in inf.joints.iter().zip(inf.weights) {
                        if arm_joints.contains(joint) { arm_weight += weight; }
                        if *joint == hand { hand_weight += weight; }
                    }
                    if hand_weight > 0.95 { palm.push(p); }
                    if arm_weight < 0.01 { torso.push(p); }
                }
                assert!(!palm.is_empty());
                let lo = palm.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
                let hi = palm.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
                let edge = torso.iter().filter(|p| (lo..=hi).contains(&p.y))
                    .map(|p| side * p.x).reduce(f32::max).unwrap();
                let visible = palm.iter().filter(|p| side * p.x > edge).count();
                assert!(visible * 10 >= palm.len() * 9, "side {side} at {age}s: {visible}/{} hand vertices clear torso edge {edge} m", palm.len());
            }
        }
    }

    #[test]
    fn running_cadence_keeps_increasing_through_both_blends() {
        let rig = Rig::shared().unwrap();
        let mut last = 0.;
        for i in 13..=65 {
            let speed = i as f32 / 10.;
            let start = Gait { phase: 0.99, speed };
            let next = start.advance(rig, speed / 60., 1. / 60., 1., false, false);
            let steps = (next.phase - start.phase) * 7200.;
            assert!(steps >= last - 0.01 && steps < 210., "{speed}: {steps}");
            if i == 38 { assert!((165.0..180.0).contains(&steps)); }
            assert!(start.lerp(next, 0.5).phase > start.phase);
            last = steps;
        }
    }

    #[test]
    fn the_rig_loads_and_walks() {
        let rig = Rig::shared().unwrap();
        assert!(rig.walk.metres > 0.5 && rig.walk.metres < 3.0, "a walk cycle covers {} m", rig.walk.metres);
        let mut cfg = BTreeMap::new();
        cfg.insert("zombie".to_string(), HumanPool { count: 2, style: "zombie".into(), ..Default::default() });
        let mut h = Humans::new(&cfg);
        let a = h.spawn("zombie", Vec3::ZERO, 0.0).unwrap().unwrap();
        let b = h.spawn("zombie", Vec3::X, 0.0).unwrap().unwrap();
        assert_eq!(h.spawn("zombie", Vec3::X, 0.0).unwrap(), None, "the pool is full");
        assert!(h.spawn("nobody", Vec3::X, 0.0).is_err());
        for i in 1..=60 {
            h.tick_start();
            h.people.get_mut(&a).unwrap().pos = Vec3::new(0.0, 0.0, i as f32 * 1.3 / 60.0);
            h.tick(1.0 / 60.0);
        }
        let p = &h.people[&a];
        assert!(p.to.speed > 1.0 && p.to.speed < 1.6, "speed {}", p.to.speed);
        assert!(p.prev_pos.z < p.pos.z, "rendering needs both tick endpoints");
        assert!(p.to.phase > 0.3, "the legs moved: phase {}", p.to.phase);
        let head = h.head(a).unwrap();
        assert!(head.y > 1.2 && head.y < 2.1, "head at {head}");
        assert!(h.remove(b));
        assert_eq!(h.room("zombie"), Some((1, 2)));
        for pose in POSES {
            let mut p = h.people[&a].clone();
            p.pose = pose.to_string();
            p.t = 0.5;
            let mut palette = vec![Mat4::IDENTITY; rig.character.joint_count];
            super::pose(rig, &rig.skeleton, &p, true, 0.5, &mut palette);
            assert!(palette.iter().all(|m| m.is_finite()), "{pose}");
        }
    }
}
