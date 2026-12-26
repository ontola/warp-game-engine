//! How the men hold themselves while they live: one skin over the whole body,
//! bent at the waist, neck, arms and knees from a handful of numbers that
//! [`crate::soldiers::Bodies`] eases from tick to tick.
use assets::skinned::{cut, Character};
use body::reach::{LimbPart, Reach, TwoHandHold};
use glam::{Mat3, Mat4, Quat, Vec3};

/// A posture, all of it safe to blend: angles in radians.
#[derive(Clone, Copy, Debug)]
pub struct Act {
    /// How far he has turned on his feet from where the simulation has him,
    /// his chest on his hips (right positive), and his head on his chest.
    pub turn: f32,
    pub chest: f32,
    pub head: f32,
    /// How far up he looks, and how far up his weapon points.
    pub up: f32,
    pub weapon: f32,
    /// 0 at ease, the rifle low across his front, to 1 aiming.
    pub ready: f32,
    /// How far his left hand has left the rifle to talk, and where it moves.
    pub talk: f32,
    pub hand: Vec3,
    /// His weight over one leg (-1 to 1), and how high each foot is, metres.
    pub sway: f32,
    /// How far his knees give, 0 to 1, and how far he leans forward, radians.
    pub low: f32,
    pub lean: f32,
    pub feet: [f32; 2],
}

impl Default for Act {
    fn default() -> Self { Self { turn: 0.0, chest: 0.0, head: 0.0, up: 0.0, weapon: 0.0, ready: 1.0, talk: 0.0, hand: Vec3::ZERO, sway: 0.0, low: 0.0, lean: 0.0, feet: [0.0; 2] } }
}

impl Act {
    pub fn between(&self, b: &Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self { turn: mix(self.turn, b.turn), chest: mix(self.chest, b.chest), head: mix(self.head, b.head), up: mix(self.up, b.up), weapon: mix(self.weapon, b.weapon), ready: mix(self.ready, b.ready),
            talk: mix(self.talk, b.talk), hand: self.hand.lerp(b.hand, t), sway: mix(self.sway, b.sway), low: mix(self.low, b.low), lean: mix(self.lean, b.lean), feet: [mix(self.feet[0], b.feet[0]), mix(self.feet[1], b.feet[1])] }
    }
}

/// What his hands are on.
#[derive(Clone, Copy, Debug)]
pub enum Hands {
    Rifle,
    /// Something that stands on a truck: wrists, right and left, in the
    /// model's space, and whether the left one holds from below.
    Fixed([Vec3; 2], bool),
}

/// What a joint moves with.
#[derive(Clone, Copy, PartialEq)]
enum Goes { Hips, Spine(usize), Neck, Head, Arm }

/// How deep his knees are bent when he aims: his feet were lifted this far
/// in the pose his pieces were cut in.
pub const CROUCH: f32 = 0.055;

/// One man's joints and how he holds his rifle, in the model's own space:
/// feet on the origin, his front towards +Z, his left at +X.
pub struct Frame {
    goes: Vec<Goes>,
    /// Lower, middle and upper spine, neck and head.
    pivots: [Vec3; 5],
    shoulders: Vec3,
    legs: [Reach; 2],
    feet: [Vec3; 2],
    /// Where his feet are when he aims, from where they are when he stands straight.
    stance: [Vec3; 2],
    arms: [Reach; 2],
    hold: TwoHandHold,
    /// His wrist behind the rifle when he aims straight ahead, and the way it points.
    grip: Vec3,
    along: Quat,
}

/// How much higher he holds the rifle than when his pieces were cut, metres.
const CHEEK: f32 = 0.05;

fn about(p: Vec3, q: Quat) -> Mat4 { Mat4::from_rotation_translation(q, p - q * p) }
fn ease(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

/// Turns the hand as modelled so that its fingers lie along +Z, its back outward.
pub fn palm(left: bool) -> Quat {
    let back = if left { Vec3::X } else { Vec3::NEG_X };
    Quat::from_mat3(&Mat3::from_cols(Vec3::Z, back, Vec3::Z.cross(back))) * render::humans::hand_frame(left).inverse()
}

/// The rotation that points +Z along `dir` and keeps +Y up.
fn pointing(dir: Vec3) -> Quat {
    let x = Vec3::Y.cross(dir).normalize_or(Vec3::X);
    Quat::from_mat3(&Mat3::from_cols(x, dir.cross(x), dir)).normalize()
}

pub fn leg(model: &Character, side: &str) -> Option<Reach> {
    Reach::bind(model.joints(), |name| {
        Some(match name.rsplit([':', '_']).next()?.strip_prefix(side)? { "UpLeg" => (LimbPart::Upper, true), "Leg" => (LimbPart::Lower, true), "Foot" => (LimbPart::End, true), "ToeBase" => (LimbPart::End, false), _ => return None })
    })
}

impl Frame {
    pub fn new(model: &Character, stance: [Vec3; 2], grip: Vec3, ahead: Vec3) -> Option<Self> {
        let short = |name: &str| name.rsplit([':', '_']).next().unwrap_or("").to_owned();
        let place = |joint: &str| model.joints().find(|(n, _)| short(n) == joint).map(|(_, m)| m.w_axis.truncate());
        let goes = model.joints().map(|(name, _)| match (short(name).as_str(), cut::segment(name)) {
            ("Spine", _) => Goes::Spine(0),
            ("Spine1", _) => Goes::Spine(1),
            ("Neck", _) => Goes::Neck,
            (_, 0 | 7..=10) => Goes::Hips,
            (_, 2) => Goes::Head,
            (_, 3..=6) => Goes::Arm,
            _ => Goes::Spine(2),
        }).collect();
        Some(Self {
            goes,
            pivots: [place("Spine")?, place("Spine1")?, place("Spine2")?, place("Neck")?, place("Head")?],
            shoulders: (place("LeftArm")? + place("RightArm")?) * 0.5,
            legs: [leg(model, "Left")?, leg(model, "Right")?],
            feet: [place("LeftFoot")?, place("RightFoot")?],
            stance,
            arms: [Reach::arm(model.joints(), true)?, Reach::arm(model.joints(), false)?],
            hold: TwoHandHold::bind(model.joints())?,
            grip,
            along: Quat::from_rotation_arc(Vec3::Z, ahead),
        })
    }

    /// The skin matrices for a posture, and after them the rifle's: how far it
    /// moved from where it is when he aims straight ahead.
    pub fn pose(&self, a: &Act, hands: Hands) -> Vec<Mat4> {
        let ready = if matches!(hands, Hands::Rifle) { ease(a.ready) } else { 0.6 };
        let mix = |low: f32, high: f32| low + (high - low) * ready;
        let sway = a.sway * mix(0.050, 0.022);
        let hips = Mat4::from_translation(Vec3::new(sway, mix(CROUCH - 0.012 - 0.010 * a.sway.abs(), 0.0) - 0.16 * a.low, 0.0));
        // He leans back for some of the height, his neck and shoulders do the rest.
        let lean = (a.up * 0.30).clamp(-0.10, 0.20) - a.lean;
        let bend = Quat::from_rotation_y(-a.chest) * Quat::from_rotation_z(sway * mix(1.6, 0.0)) * Quat::from_rotation_x(-lean);
        let third = Quat::IDENTITY.slerp(bend, 1.0 / 3.0);
        let mut spine = [hips; 3];
        for n in 0..3 { spine[n] = if n == 0 { hips } else { spine[n - 1] } * about(self.pivots[n], third); }
        let chest = spine[2];
        // Aiming, his cheek comes down on the stock.
        let nod = Quat::from_rotation_y(-a.head) * Quat::from_rotation_z(mix(0.0, 0.16)) * Quat::from_rotation_x(-(a.up - lean).clamp(-0.55, 0.6));
        let half = Quat::IDENTITY.slerp(nod, 0.5);
        let neck = chest * about(self.pivots[3], half);
        let head = neck * about(self.pivots[4], half);
        let mut pose: Vec<Mat4> = self.goes.iter().map(|g| match g { Goes::Hips => hips, Goes::Spine(n) => spine[*n], Goes::Neck => neck, Goes::Head => head, Goes::Arm => chest }).collect();
        for side in 0..2 {
            let straight = Vec3::new(if side == 0 { -0.045 } else { 0.045 }, 0.0, self.stance[side].z * 0.35);
            let foot = self.feet[side] + straight.lerp(self.stance[side], ready) + Vec3::Y * (CROUCH + a.feet[side]);
            self.legs[side].bend(&mut pose, foot, Vec3::new(if side == 0 { 0.12 } else { -0.12 }, 0.0, 1.0));
        }
        // His elbows hang when he is at ease and stand out when he aims.
        let elbow = |left: bool, out: f32| chest.transform_vector3(Vec3::new(if left { out } else { -out }, -0.8, -0.35));
        let right = |pose: &mut [Mat4], at: Vec3, out: f32| self.arms[1].bend(pose, at, elbow(false, out));
        let left = |pose: &mut [Mat4], at: Vec3, out: f32| self.arms[0].bend(pose, at, elbow(true, out));
        if let Hands::Fixed([r, l], below) = hands {
            right(&mut pose, r, 0.9);
            left(&mut pose, l, 0.9);
            self.hold.orient_primary(&mut pose, palm(false));
            self.hold.orient_support(&mut pose, if below { Quat::from_rotation_z(-1.35) } else { Quat::IDENTITY } * palm(true));
            // His rifle is out of sight.
            pose.push(Mat4::from_scale_rotation_translation(Vec3::splat(1e-4), Quat::IDENTITY, Vec3::Y));
            return pose;
        }
        let facing = Quat::from_mat4(&chest).normalize();
        let aimed = chest * about(self.shoulders, Quat::from_rotation_x(-(a.weapon - lean)));
        // At ease it hangs across his front, the muzzle to his left and down.
        let low = self.pivots[3] + Vec3::new(-0.150, -0.395, 0.185);
        let grip = chest.transform_point3(low).lerp(aimed.transform_point3(self.grip + Vec3::Y * CHEEK), ready);
        let along = (facing * pointing(Vec3::new(0.70, -0.60, 0.36).normalize())).slerp(Quat::from_mat4(&aimed).normalize() * self.along, ready);
        let out = mix(0.35, 0.75);
        right(&mut pose, grip, out);
        // The other hand holds the guard from below, or talks along.
        let free = a.talk * (1.0 - ready);
        let guard = grip + along * Vec3::new(0.012, -0.012, 0.275);
        let speaks = chest.transform_point3(self.pivots[3] + Vec3::new(0.235, -0.30, 0.27) + a.hand);
        left(&mut pose, guard.lerp(speaks, ease(free)), out);
        self.hold.orient_primary(&mut pose, along * palm(false));
        let open = facing * Quat::from_rotation_y(-0.35 + a.hand.x * 2.0) * Quat::from_rotation_x(-0.55 - a.hand.y * 2.5) * Quat::from_rotation_z(0.9);
        self.hold.orient_support(&mut pose, (along * Quat::from_rotation_z(-1.35)).slerp(open, ease(free)) * palm(true));
        let turned = along * self.along.inverse();
        pose.push(Mat4::from_rotation_translation(turned, grip - turned * self.grip));
        pose
    }
}
