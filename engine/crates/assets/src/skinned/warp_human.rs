//! Fit a seeded Warp Human to an animated humanoid's bind pose once at load.
use super::*;
use glam::{IVec3, Mat3, Quat};
use render::humans::{APPEARANCE_ATLAS, BodyVertex, Instance};
use std::collections::BTreeMap;
use std::sync::OnceLock;

mod face_style;
mod fingers;
mod mouth;
pub(super) use fingers::Fingers;
mod portrait;
mod contour;
mod riding;
pub use riding::Riding;
mod sleeve;
mod suit;

/// Optional details on an ordinary anatomical Warp Human. Colours are sRGB.
/// A suit selects the long-sleeve jacket and matching trousers. The shirt
/// and tie dyes are optional overrides for that outfit. The abdomen,
/// sunglasses and moustache also work with the person's usual clothes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tailoring {
    /// Resolved once per shared body, independent of animated instances.
    pub anatomy: Option<render::humans::Anatomy>,
    /// Colours of a close-up face, and how its skin and eyes are.
    pub look: Option<super::Look>,
    /// The shape of a close-up face.
    pub features: Option<super::Features>,
    pub suit: Option<[f32; 3]>,
    pub shirt: Option<[f32; 3]>,
    pub tie: Option<[f32; 3]>,
    /// Fullness from the original profile (0) to a rounded belly (1).
    pub belly: f32,
    /// Square chin and crooked smile, from the seeded face (0) to full exaggeration (255).
    pub caricature: u8,
    pub shades: Option<[f32; 3]>,
    pub moustache: bool,
    /// What a close-up face wears; from the seed unless given.
    pub beard: Option<Beard>,
    /// Pigment in the shared facial bake, independent of body shape.
    pub makeup: bool,
    /// A named strand cut for close-up faces. Overrides the seeded groom.
    pub haircut: Option<Haircut>,
    /// The game puts a helmet or a closed hat on this head: no strands grow
    /// from the scalp. Brows, lashes and beard stay, up close.
    pub helmet: bool,
    /// Gloves, sleeves and knee pads of a cyclist over the usual clothes.
    pub riding: Option<Riding>,
}

/// A fitted street actor owns only its material records. All actors continue
/// to sample the same image layers and use the same weighted vertex buffers.
pub struct StreetMaterials {
    start: usize,
    tags: Vec<u32>,
}

impl StreetMaterials {
    pub fn dress(&self, scene: &mut Scene, person: &Instance, skin: Option<[f32; 3]>) -> std::ops::Range<usize> {
        let skin = skin.map(Vec3::from).unwrap_or_else(|| person.skin_color());
        let (hair, brows) = person.hair_and_brows(skin);
        let shirt = Vec3::from(person.shirt_color());
        for (i, tag) in self.tags.iter().copied().enumerate() {
            let color = match tag {
                12 => shirt,
                14 => Vec3::from(person.trouser_color()),
                15 | 16 => Vec3::splat(if shirt.dot(Vec3::new(0.3, 0.6, 0.1)) > 0.58 { 0.14 } else { 0.88 }),
                3 => Vec3::from(person.shoe_color()),
                17 => Vec3::from(person.shoe_color()) * 0.48,
                4 => skin,
                11 => over(skin, CHEEKS[person.face_tile()]),
                13 => brows,
                20..=22 => hair,
                _ => continue,
            };
            scene.materials[self.start + i].tint = color.to_array().map(srgb_to_linear);
        }
        self.start..self.start + self.tags.len()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BindPose {
    Donor,
    AnatomicalUpperBody,
    AnatomicalBody,
}

struct Bone {
    joint: usize,
    transform: Affine3A,
    normal: Mat3,
}

// Two eye pivots and six signed translation axes reproduce the sparse lid
// target through ordinary GPU skinning. Four more joints lift the cheeks
// and brows independently. The jaw follows speech under the same animated head.
pub(super) struct FaceRig {
    /// Grown hair (warp_hair), empty for the crowd's fitted grooms.
    pub(super) strands: std::sync::Arc<Vec<[u32; 4]>>,
    first: usize,
    pub(super) head: usize,
    eyes: [Vec3; 2],
    scale: Vec3,
    phase: f32,
    caricature: u8,
    pub(super) groom: render::humans::Groom,
    /// Only brows, lashes and beard grow: under a helmet.
    pub(super) covered: bool,
    pub(super) jaw: usize,
    /// How wide the grown strands are drawn, in strand widths.
    pub(super) width: f32,
}

// Fitted street actors share their skin and groom. Two translations
// suffice for speech at conversational distances, without a face bake.
pub(super) struct StreetFace {
    head: usize,
    jaw: usize,
    brow: usize,
}

pub(super) const LID_RANGE: f32 = 0.016;
const JAW_TRAVEL: Vec3 = Vec3::new(0., -0.011, -0.0015);
// Keep the timing and amplitudes in sync with expression() and gaze_at()
// in humans.wgsl. All channels are functions of presentation time so
// seeking, replay and split-screen views agree.
struct Expression {
    gaze: Quat,
    closure: f32,
    corners: [Vec3; 2],
    brows: [Vec3; 2],
}

/// Normalized presentation weights over a person's resting expression.
#[derive(Clone, Copy, Default, Debug)]
pub struct FaceMood {
    /// Eye yaw, downward pitch in the head's frame (radians), and influence.
    pub focus: Vec3,
    /// Signed asymmetric brow lift, -1..1.
    pub brow: f32,
    /// Additional lid closure and signed one-sided mouth lift.
    pub lids: f32,
    pub smirk: f32,
    pub greeting: f32,
    pub strain: f32,
    pub flinch: f32,
    pub asleep: f32,
    pub voice: f32,
    pub emphasis: f32,
}

impl FaceMood {
    pub fn lerp(self, to: Self, alpha: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * alpha;
        Self {
            focus: self.focus.lerp(to.focus, alpha),
            brow: mix(self.brow, to.brow),
            lids: mix(self.lids, to.lids),
            smirk: mix(self.smirk, to.smirk),
            greeting: mix(self.greeting, to.greeting),
            strain: mix(self.strain, to.strain),
            flinch: mix(self.flinch, to.flinch),
            asleep: mix(self.asleep, to.asleep),
            voice: mix(self.voice, to.voice),
            emphasis: mix(self.emphasis, to.emphasis),
        }
    }
}

impl Expression {
    fn react(mut self, mood: FaceMood, seed: f32) -> Self {
        let asleep = mood.asleep.clamp(0., 1.);
        let flinch = mood.flinch.clamp(0., 1.);
        let strain = mood.strain.clamp(0., 1.).max(flinch);
        let joy = mood.greeting.clamp(0., 1.) * (1. - strain);
        let voice = mood.voice.clamp(0., 1.);
        let intensity = 0.78 + 0.22 * (seed * 17.).fract();
        for (i, side) in [-1., 1.].into_iter().enumerate() {
            let smile = Vec3::new(0.003 * side, 0.0045, -0.0014) * intensity;
            let grimace = Vec3::new(0.0007 * side, -0.0017, 0.);
            // Draw the corners in slightly as the jaw drops, keeping the smile.
            let speech = Vec3::new(-0.0014 * side, 0., 0.0007) * voice;
            self.corners[i] = (self.corners[i].lerp(smile, joy).lerp(grimace, strain) + speech) * (1. - asleep);
            let curl = (side * mood.smirk).clamp(0., 1.) * (1. - asleep) * (1. - strain);
            self.corners[i] += Vec3::new(side * 0.0016, 0.0032, -0.0007) * curl;
            let lift = (side * mood.brow).clamp(-1., 1.);
            let arch = 0.004 * lift.max(0.) + 0.001 * lift.min(0.);
            self.brows[i] = (self.brows[i] + Vec3::Y * (0.0015 * joy - 0.0019 * strain + arch)) * (1. - asleep);
        }
        let squeeze = (0.08 * joy + 0.18 * strain + 0.74 * flinch).min(1.);
        self.closure += (1. - self.closure) * (squeeze + (1. - squeeze) * asleep);
        // A held squint still leaves the entire remaining blink travel.
        self.closure += (1. - self.closure) * mood.lids.clamp(0., 1.);
        self.gaze = self.gaze.slerp(Quat::IDENTITY, asleep.max(flinch).max(0.8 * joy));
        if mood.focus.z > 0. {
            let weight = mood.focus.z.min(1.) * (1. - asleep.max(flinch));
            let down = mood.focus.y.clamp(-0.25, 0.36);
            let aim = Quat::from_rotation_y(mood.focus.x.clamp(-0.44, 0.44)) * Quat::from_rotation_x(down);
            self.gaze = self.gaze.slerp(aim, weight);
            // The upper lid follows a downward glance without interrupting blinks.
            self.closure += (1. - self.closure) * down.max(0.) * 0.75 * weight;
        }
        self
    }
}

fn expression(seed: f32, seconds: f32) -> Expression {
    let clock = seconds + 17. * seed;
    let warmth = (13. * seed).fract();
    let reaction = ramp(0.22, 0.96, (clock * (0.83 + 0.41 * (seed * 11.).fract())).sin());
    let smile = (-0.09 + 0.92 * warmth * warmth + 0.27 * reaction).clamp(-0.09, 1.);
    let skew = ((seed * 29.).fract() - 0.5) * 0.32;
    let corners = [-1., 1.].map(|side| {
        Vec3::new(0.0024 * side, 0.00355, -0.0012) * (smile + side * skew)
    });
    let brows = [-1., 1.].map(|side| {
        let raise = ramp(0.65, 0.99, (clock * 1.73 + side * 0.19).sin());
        Vec3::Y * (0.0007 + 0.002 * ((seed * 37.).fract() - 0.5) + 0.0023 * raise)
    });
    let phase = (seconds / (2.85 + 1.6 * seed) + seed
        + 0.065 * (seconds * 1.11 + seed * 9.).sin()).rem_euclid(1.);
    let blink = ramp(0., 0.019, phase) * (1. - ramp(0.026, 0.066, phase));
    let opening = 0.31 + 0.19 * (seed * 23.).fract() - 0.08 * smile + 0.025 * (clock * 1.73).sin();
    let closure = blink * (1. + opening) - opening;
    let cycle = seconds / (1.32 + 0.91 * (seed * 17.).fract()) + seed * 8.;
    let aim = |salt: f32, step: f32| {
        let base = seed * salt + cycle.floor() * step;
        let t = ramp(0., 0.065, cycle.rem_euclid(1.));
        (1. - t) * base.rem_euclid(1.) + t * (base + step).rem_euclid(1.) - 0.5
    };
    let gaze = Quat::from_rotation_y(0.34 * aim(19., 0.381966))
        * Quat::from_rotation_x(-0.16 * aim(31., 0.732051));
    Expression { gaze, closure, corners, brows }
}

// Normalized hm08 joint positions (unit body height), each chain with the
// point its last joint's segment ends at.
const CORE_NAMES: [&str; 6] = ["Hips", "Spine", "Spine1", "Spine2", "Neck", "Head"];
const CORE_POINTS: [[f32; 3]; 7] = [
    [0., 0.534, -0.012],
    [0., 0.602, -0.012],
    [0., 0.658, -0.005],
    [0., 0.750, -0.025],
    [0., 0.843, -0.017],
    [0., 0.909, -0.011],
    [0., 1., -0.011],
];
const ARM_NAMES: [&str; 3] = ["Arm", "ForeArm", "Hand"];
const ARM_POINTS: [[f32; 3]; 4] = [
    [0.1008, 0.805, -0.012],
    [0.1878, 0.6994, -0.0132],
    [0.259, 0.637, 0.084],
    [0.295, 0.565, 0.14],
];
const LEG_NAMES: [&str; 3] = ["UpLeg", "Leg", "Foot"];
const LEG_POINTS: [[f32; 3]; 4] = [
    [0.0662, 0.5192, -0.0136],
    [0.0949, 0.2683, -0.0018],
    [0.1318, 0.0431, -0.0215],
    [0.1319, 0.0039, 0.0515], // ball of the foot
];
// Lowest vertex of the common hm08 shoe (material 3) in person.bin.
// Its outsole extends below the anatomical model's zero plane.
const SOLE_Y: f32 = -0.01146275;
// Scale reach with stature around the fitted shoulder. The arm is
// diagonal in bind space, so scaling its X/Z by frame width shortens it.
fn standing_arm(body: Affine3A, sign: f32, height: f32) -> Affine3A {
    let [x, y, z] = ARM_POINTS[0];
    let shoulder = Vec3::new(x * sign, y, z);
    Affine3A::from_scale_rotation_translation(
        Vec3::splat(height), Quat::IDENTITY,
        body.transform_point3(shoulder) - shoulder * height,
    )
}

fn standing_body(person: &Instance) -> Affine3A {
    let scale = person.body_scale();
    Affine3A::from_scale_rotation_translation(scale, Quat::IDENTITY, Vec3::Y * (-SOLE_Y * scale.y))
}
const SIDES: [(&str, f32); 2] = [("Right", -1.), ("Left", 1.)];

impl Character {
    /// Apply after the head pose, using the interpolated presentation clock.
    pub fn pose_face(&self, palette: &mut [Mat4], seconds: f32) {
        self.pose_face_mood(palette, seconds, FaceMood::default());
    }

    pub fn pose_face_mood(&self, palette: &mut [Mat4], seconds: f32, mood: FaceMood) {
        let jaw = Mat4::from_translation(JAW_TRAVEL * mood.voice.clamp(0., 1.) * (1. - mood.asleep.clamp(0., 1.)));
        if let Some(face) = &self.street_face {
            let head = palette[face.head];
            palette[face.jaw] = head * jaw;
            palette[face.brow] = head * Mat4::from_translation(Vec3::Y * (0.004 * mood.emphasis.clamp(0., 1.)));
            return;
        }
        let Some(face) = &self.face else { return };
        let head = palette[face.head];
        palette[face.first + 12] = head * jaw;
        let Expression { gaze, closure, corners, brows } = expression(face.phase, seconds).react(mood, face.phase);
        // A self-satisfied squint that still allows a complete blink.
        let squint = f32::from(face.caricature) / 255. * (0.08 + 0.21 * mood.greeting.clamp(0., 1.));
        let closure = closure + (1. - closure) * squint;
        // A close-up head has its eyes open as it stands (warp_lid).
        let closure = (closure + super::warp_lid::OPEN) / (1. + super::warp_lid::OPEN);
        for (i, pivot) in face.eyes.into_iter().enumerate() {
            palette[face.first+i] = head * Mat4::from_rotation_translation(gaze, pivot - gaze*pivot);
        }
        for (i, axis) in [Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::Z].into_iter().enumerate() {
            palette[face.first+2+i] = head * Mat4::from_translation(face.scale * axis * (LID_RANGE * closure));
        }
        for (i, delta) in corners.into_iter().chain(brows).enumerate() {
            palette[face.first + 8 + i] = head * Mat4::from_translation(face.scale * delta * 2.);
        }
    }

    /// Reuse this character's clips, sockets and joint names with a Warp Human skin.
    pub fn warp_human(&self, person: &Instance) -> Result<Self, String> {
        self.warp_human_with_skin(person, None)
    }

    /// Override base skin in sRGB while retaining the seeded face texture.
    /// The body is stretched onto this rig's own joints, shoulders included.
    pub fn warp_human_with_skin(
        &self,
        person: &Instance,
        skin: Option<[f32; 3]>,
    ) -> Result<Self, String> {
        self.fit_human(person, skin, None, BindPose::Donor, false, false, None)
    }

    /// Keep the hm08 upper body in its native relaxed pose for a live two-hand
    /// solver. The legs use the donor bind for the shared locomotion clips.
    pub fn warp_human_player(
        &self,
        person: &Instance,
        skin: Option<[f32; 3]>,
    ) -> Result<Self, String> {
        self.fit_human(person, skin, None, BindPose::AnatomicalUpperBody, true, true, None)
    }

    /// A person with their own anatomy: the full resting skeleton uses hm08
    /// landmarks scaled to the sampled height and breadth, from sole to crown.
    /// The mesh and the capture retargeter share those same bind coordinates.
    /// Open hands, blinking eyes and close-up hair strands. The caller poses
    /// the joints this returns, not the donor's.
    /// `age` in years; defaults to the instance DNA.
    pub fn warp_human_person(
        &self,
        person: &Instance,
        skin: Option<[f32; 3]>,
        age: Option<f32>,
    ) -> Result<Self, String> {
        self.warp_human_anatomical(person, skin, age, false, true)
    }

    /// Full anatomical body on its own rig, with the shared cloth, eye,
    /// face and groom atlas. No private face bake or strand pool per pedestrian.
    pub fn warp_human_street(&self, person: &Instance, skin: Option<[f32; 3]>) -> Result<Self, String> {
        self.warp_human_anatomical(person, skin, None, false, false)
    }

    /// Fit to the person's own joints, with optional curled fingers and close-up face detail.
    pub fn warp_human_anatomical(
        &self, person: &Instance, skin: Option<[f32; 3]>, age: Option<f32>, gripping: bool, close_face: bool,
    ) -> Result<Self, String> {
        self.warp_human_styled(person, skin, age, gripping, close_face, None)
    }

    /// Apply tailoring once in the same anatomical bind pose as the body.
    pub fn warp_human_styled(
        &self, person: &Instance, skin: Option<[f32; 3]>, age: Option<f32>, gripping: bool,
        close_face: bool, style: Option<&Tailoring>,
    ) -> Result<Self, String> {
        self.fit_human(person, skin, age, BindPose::AnatomicalBody, gripping, close_face, style)
    }

    /// Give each surface its own material record while preserving its atlas
    /// layer and flags. Fixed clusters carry vertex indices from a single surface.
    pub fn street_materials(&self, scene: &mut Scene, actor: ActorHandle) -> StreetMaterials {
        let originals = self.surface_materials(scene);
        let start = scene.materials.len();
        let mut tags = Vec::with_capacity(originals.len());
        let mut ends = Vec::with_capacity(originals.len());
        let suited = self.surfaces.iter().any(|s| s.material.name == "warp-human-30");
        let riding = riding::worn(self.surfaces.iter().filter_map(|s| s.material.name.strip_prefix("warp-human-")?.parse().ok()));
        let mut end = scene.skinning.actors[actor.actor].first_vertex;
        for (surface, original) in self.surfaces.iter().zip(originals) {
            let material = scene.materials[original as usize];
            scene.add_material(material);
            let tag = surface.material.name.strip_prefix("warp-human-").and_then(|t| t.parse().ok()).unwrap_or(0);
            // Pooled street actors can still change their skin and hair. Keep
            // the fitted suit, matching trousers and dress shoes together.
            let fixed = suited && matches!(tag, 3 | 12 | 14 | 17) || riding && matches!(tag, 3 | 14 | 17);
            tags.push(if fixed { 0 } else { tag });
            end += surface.vertices.len() as u32;
            ends.push(end);
        }
        let mesh = &scene.meshes[actor.mesh];
        let first = mesh.first_cluster as usize;
        for cluster in &mut scene.clusters[first..first + mesh.cluster_count as usize] {
            let vertex = scene.cluster_verts[cluster.first_vert as usize];
            cluster.material = (start + ends.partition_point(|&end| end <= vertex)) as u32;
        }
        StreetMaterials { start, tags }
    }

    /// How far this person's chin lies from where the skeleton has it
    /// (metres), for a hand that rests on it.
    pub fn warp_human_chin(person: &Instance, features: &super::Features) -> Vec3 {
        let seed = shape_seed(person);
        let sculpted = Instance::shaped_point(&features.shape(seed, person.androgen(), true), Vec3::new(-0.012, -0.110, 0.012) / warp_skin::METRES);
        (warp_skin::own_chin(seed, features) + sculpted) * person.body_scale()
    }

    /// Rest joints for `warp_human_person`, without fitting a mesh.
    /// The combat-specific `warp_human_player` keeps its authored lower rig.
    pub fn warp_human_joints(&self, person: &Instance) -> Result<Vec<(String, Mat4)>, String> {
        let mut joints = self.joints.clone();
        let standing = standing_body(person);
        let mut place = |name: &str, point: Vec3, fit: Affine3A| -> Result<(), String> {
            let joint = joints
                .iter_mut()
                .find(|(n, _)| n == name)
                .ok_or_else(|| format!("Warp Human rig missing {name}"))?;
            joint.1.w_axis = fit.transform_point3(point).extend(1.);
            Ok(())
        };
        for (name, point) in CORE_NAMES.iter().zip(CORE_POINTS) {
            place(name, Vec3::from_array(point), standing)?;
        }
        for (side, sign) in SIDES {
            let arm = standing_arm(standing, sign, person.body_scale().y);
            for (names, points, fit) in [(&ARM_NAMES, &ARM_POINTS, arm), (&LEG_NAMES, &LEG_POINTS, standing)] {
                for (name, &[x, y, z]) in names.iter().zip(points) {
                    place(&format!("{side}{name}"), Vec3::new(x * sign, y, z), fit)?;
                }
            }
            // These landmarks anchor the capture's collarbone and foot roll.
            // Some donor rigs supply neither auxiliary joint.
            for (name, [x, y, z]) in [("Shoulder", [0.037, 0.815, -0.016]), ("ToeBase", LEG_POINTS[3])] {
                let name = format!("{side}{name}");
                if self.joints.iter().any(|(n, _)| *n == name) {
                    place(&name, Vec3::new(x * sign, y, z), standing)?;
                }
            }
        }
        Ok(joints)
    }

    // hm08's unit-height space onto this rig, meeting at the hips.
    fn upper_body(&self, person: &Instance) -> Result<Affine3A, String> {
        let hips = self
            .joints
            .iter()
            .find(|(n, _)| n == "Hips")
            .ok_or("missing Hips")?
            .1
            .w_axis
            .truncate();
        let scale = person.body_scale();
        Ok(Affine3A::from_scale_rotation_translation(
            scale,
            Quat::IDENTITY,
            hips - scale * Vec3::from_array(CORE_POINTS[0]),
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn fit_human(
        &self,
        person: &Instance,
        skin: Option<[f32; 3]>,
        age: Option<f32>,
        bind_pose: BindPose,
        gripping: bool,
        close_face: bool,
        style: Option<&Tailoring>,
    ) -> Result<Self, String> {
        let suited = style.is_some_and(|s| s.suit.is_some());
        let dressed = suited.then(|| suit::dress(person));
        let person = dressed.as_ref().unwrap_or(person);
        // A person's limbs are turned from this rig's bind onto the captures
        // (the `warp` crate's humans); a player's legs play the rig's own clips.
        let retargeted = bind_pose == BindPose::AnatomicalBody;
        let scale = person.body_scale();
        let mut fitted_joints = if retargeted { self.warp_human_joints(person)? } else { self.joints.clone() };
        // Ground standing people at the shoe sole. Combat and donor
        // clips still require the pelvis of their original bind as the anchor.
        let upper_body = if retargeted { standing_body(person) } else { self.upper_body(person)? };
        // Normalized hm08 joint positions, in the same space as the crowd rig.
        let mut chain =
            |names: &[&str], points: &[Vec3], keep_upper: bool, fit: Affine3A| -> Result<Vec<Bone>, String> {
                let joints = names
                    .iter()
                    .map(|name| {
                        self.joints
                            .iter()
                            .enumerate()
                            .find(|(_, (n, _))| n == name)
                            .map(|(i, (_, bind))| (i, bind.w_axis.truncate()))
                            .ok_or_else(|| format!("Warp Human rig missing {name}"))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                if retargeted || (bind_pose == BindPose::AnatomicalUpperBody && keep_upper) {
                    let normal = Mat3::from(fit.matrix3).inverse().transpose();
                    return Ok(joints
                        .iter()
                        .zip(points)
                        .map(|(&(joint, _), &point)| {
                            fitted_joints[joint].1.w_axis =
                                fit.transform_point3(point).extend(1.);
                            Bone {
                                joint,
                                transform: fit,
                                normal,
                            }
                        })
                        .collect());
                }
                let mut result = Vec::new();
                let mut previous_rotation = Quat::IDENTITY;
                for (i, &(joint, at)) in joints.iter().enumerate() {
                    let mut rotation = Quat::IDENTITY;
                    let mut stretch = 1.0;
                    let source = (points[i + 1] - points[i]).normalize();
                    if let Some(&(_, end)) = joints.get(i + 1) {
                        rotation = Quat::from_rotation_arc(source, (end - at).normalize());
                        stretch = at.distance(end) / (points[i].distance(points[i + 1]) * scale.y);
                    } else if names[i].ends_with("Hand") {
                        rotation = previous_rotation;
                    }
                    previous_rotation = rotation;
                    let along =
                        Mat3::from_cols(source * source.x, source * source.y, source * source.z);
                    let linear = Mat3::from_quat(rotation)
                        * (Mat3::IDENTITY * scale.x + along * (scale.y * stretch - scale.x));
                    let transform =
                        Affine3A::from_mat3_translation(linear, at - linear * points[i]);
                    result.push(Bone {
                        joint,
                        transform,
                        normal: linear.inverse().transpose(),
                    });
                }
                Ok(result)
            };
        let core = chain(&CORE_NAMES, &CORE_POINTS.map(Vec3::from_array), true, upper_body)?;
        let mut limbs = Vec::new();
        for (side, sign) in SIDES {
            let mut limb = |names: &[&str], points: &[[f32; 3]], keep_upper| {
                let names: Vec<_> = names.iter().map(|name| format!("{side}{name}")).collect();
                let points: Vec<_> = points
                    .iter()
                    .map(|&[x, y, z]| Vec3::new(x * sign, y, z))
                    .collect();
                chain(
                    &names.iter().map(String::as_str).collect::<Vec<_>>(),
                    &points,
                    keep_upper,
                    if retargeted && keep_upper { standing_arm(upper_body, sign, scale.y) } else { upper_body },
                )
            };
            let arm = limb(&ARM_NAMES, &ARM_POINTS, true)?;
            let leg = limb(&LEG_NAMES, &LEG_POINTS, false)?;
            limbs.push((arm, leg));
        }
        let skin_color = skin.map(Vec3::from).unwrap_or_else(|| person.skin_color());
        let look = style.and_then(|s| s.look).unwrap_or_default();
        let features = style.and_then(|s| s.features).unwrap_or_default();
        let dyed = look.hair_and_brows();
        let (hair, brows) = dyed.unwrap_or_else(|| person.hair_and_brows(skin_color));
        // What the seed makes of this person's skin and hair, at their age.
        let seed = shape_seed(person);
        let fair = skin_color.dot(Vec3::new(0.3, 0.6, 0.1));
        let mut traits = warp_skin::Traits::new(seed, fair);
        traits.makeup = style.is_some_and(|s| s.makeup);
        let mut traits = traits.aged(age.unwrap_or_else(|| person.age_years())).asked(&look);
        let mut cut = warp_hair::Cut::new(seed, fair, traits.years());
        let haircut = style.and_then(|s| s.haircut).filter(|_| close_face);
        // The crowd's afro, locs and straight cuts are drawn from formulas
        // round an average head. Up close the same choice grows from this
        // person's own scalp, with their hairline and their years.
        let choice = haircut.or(match person.hair_style() {
            4 if close_face => Some(Haircut::Afro),
            5 if close_face => Some(Haircut::Locs),
            6 if close_face => Some(Haircut::Long),
            _ => None,
        });
        if let Some(choice) = choice {
            cut = cut.restyled(choice);
        }
        if close_face {
            cut = cut.asked(&look);
        }
        let waves = haircut == Some(Haircut::Waves);
        let straight = waves.then(|| person.with_hair(render::humans::HairStyle::Straight));
        let person = straight.as_ref().unwrap_or(person);
        cut.head_scale = scale.x / scale.y;
        // Coiled hair is dark: light shades of it are rare.
        let (hair, brows) = if dyed.is_none() && (cut.coil > 0.5 || cut.locs) { (hair * 0.75, brows * 0.7) } else { (hair, brows) };
        // Painted hair (a moustache) has the strands' mean colour.
        let groom_hair = hair.lerp(Vec3::splat(0.65), cut.grey);
        // Brows grey later and less than the head.
        let brows = brows.lerp(Vec3::splat(0.62), 0.6 * cut.grey * cut.grey);
        let anatomy = style.and_then(|s| s.anatomy);
        let composition = anatomy.map_or((0., 0.), |p| p.composition(person));
        let caricature = style.map_or(0, |s| s.caricature);
        // Without a face asked for, the seed draws one: four blended heads
        // alone all look like family.
        let face_traits = anatomy.map_or_else(|| {
            let roll = |k: u32| warp_skin::unit(warp_skin::hash(seed ^ k.wrapping_mul(0x9e37_79b9)));
            std::array::from_fn(|i| if caricature == 0 { 1.7 * roll(700 + i as u32) - 0.85 } else { 0. })
        }, |p| p.face());
        let face_traits = features.traits(face_traits);
        let own = close_face.then(|| features.shape(seed, person.androgen(), caricature == 0));
        let (mut body, mut indices) = person.fitted_mesh_shaped(gripping, anatomy, own.as_ref());
        portrait::sculpt(&mut body, face_traits, composition.0, caricature);
        if let Some(p) = anatomy {
            contour::fit(&mut body, p.contour(), composition);
        }
        // The face comes down with the years.
        if close_face {
            let eyes = eye_midpoint(&body);
            warp_skin::settle(&mut body, &indices, eyes, traits.sag, traits.lines, seed, &features);
            super::warp_round::head(&mut body, &mut indices);
        }
        // A comic or made-up face has a beard only when asked for.
        let wanted = style.and_then(|s| {
            s.beard.or(s.moustache.then_some(Beard::Moustache)).or((s.caricature != 0 || s.makeup).then_some(Beard::None))
        });
        let mut whiskers = warp_beard::Whiskers::new(
            seed, person.androgen(), traits.years(), &cut, &body, eye_midpoint(&body), wanted,
        );
        let face_tint = over(skin_color, CHEEKS[person.face_tile()]);
        // The texture only darkens its tint: a pigment lighter than the skin
        // needs a lighter one.
        let paint = &mut traits.paint;
        let pigments = [&mut paint.lips, &mut paint.lids, &mut paint.cheeks];
        let painted_tint = pigments.iter().filter_map(|p| **p).fold(face_tint, Vec3::max);
        for pigment in pigments.into_iter().flatten() {
            *pigment = over(*pigment, painted_tint);
        }
        if painted_tint != face_tint {
            paint.lift = Some(over(painted_tint, face_tint));
        }
        whiskers.asked(&look);
        whiskers.color = over(hair.lerp(Vec3::splat(0.62), whiskers.grey) * 0.62, face_tint).min(Vec3::ONE);
        let brow_hairs = warp_skin::Brows::of(&body, eye_midpoint(&body),
            over(brows * Vec3::new(0.84, 0.78, 0.73), face_tint).min(Vec3::ONE), traits.brows);
        let mut mouth = if close_face { mouth::Mouth::of(&body, &indices, caricature) } else { None };
        if let Some(parted) = mouth.take_if(|_| caricature == 0) {
            parted.close(&mut body);
            mouth = mouth::Mouth::of(&body, &indices, caricature);
        }
        if let Some(mouth) = &mouth {
            mouth.clear(&body, &mut indices);
        }
        let jaw_at = |p: Vec3| mouth.as_ref().map_or_else(|| jaw_weight(p, caricature), |m| m.jaw(p));
        let face = close_face.then(|| {
            let first = fitted_joints.len();
            let eyes = [false, true].map(|positive| {
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = Vec3::splat(f32::NEG_INFINITY);
                for v in body.iter().filter(|v| v.material == 6 && (v.position.x > 0.) == positive) {
                    lo = lo.min(v.position);
                    hi = hi.max(v.position);
                }
                upper_body.transform_point3((lo + hi) * 0.5)
            });
            for (name, pivot) in ["RightEye", "LeftEye"].into_iter().zip(eyes) {
                fitted_joints.push((name.into(), Mat4::from_translation(pivot)));
            }
            let head = core[5].joint;
            let bind = fitted_joints[head].1;
            for axis in ["Xp","Xn","Yp","Yn","Zp","Zn"] {
                fitted_joints.push((format!("Lid{axis}"), bind));
            }
            for name in ["RightSmile", "LeftSmile", "RightBrow", "LeftBrow", "Jaw"] {
                fitted_joints.push((name.into(), bind));
            }
            let skull = scale.y / scale.x;
            let fit = Mat4::from(upper_body) * Mat4::from_scale(Vec3::new(skull,1.,skull));
            let groom = render::humans::Groom {
                fit: fit.to_cols_array_2d(),
                weights: anatomy.map_or_else(|| person.head_weights(), |p| p.weights(person.head_weights())),
                tint: Vec3::from_array(hair.to_array().map(srgb_to_linear)).extend(1.).to_array(),
                info: [0,0,3,(person.face_phase()*16777216.) as u32],
            };
            // Hair grown from the seed out of this person's own scalp.
            let covered = style.is_some_and(|s| s.helmet);
            let eyes_at = eye_midpoint(&body);
            let (mut grown, mut cords): (Vec<[f32; 4]>, Vec<Vec3>) = if covered { Default::default() } else {
                render::precook::step(&format!("hair {} {}", body.len(), indices.len()), || warp_hair::strands(&body, &indices, eyes_at, skull, cut))
            };
            grown.extend(whiskers.strands(&body, &indices, eyes_at, skull, |[u, v]| {
                warp_skin::lip(u, v)
            }));
            // A beard has no cords, also under locs.
            if !cords.is_empty() {
                cords.resize(grown.len(), Vec3::INFINITY);
            }
            let level = |c: Vec3| Vec3::from_array(c.to_array().map(srgb_to_linear)).dot(Vec3::new(0.3, 0.59, 0.11));
            let (fine, mut rides) = warp_brow::strands(&body, &indices, eyes_at, skull, &brow_hairs, warp_brow::Look {
                seed,
                brow: (level(brows * 0.8) / level(hair).max(1e-4)).clamp(0.3, 1.3),
                lash: (0.004 / level(hair).max(1e-4)).clamp(0.12, 1.),
                grey: 0.45 * cut.grey * cut.grey,
            });
            rides.splice(0..0, std::iter::repeat_n(Vec3::ZERO, grown.len()));
            grown.extend(fine);
            if !cords.is_empty() {
                cords.resize(grown.len(), Vec3::INFINITY);
            }
            let (grown, cords, rides) = (warp_hair::scattered(&grown), warp_hair::scattered(&cords), warp_hair::scattered(&rides));
            let strands = std::sync::Arc::new(render::precook::step_pod(&format!("packed hair {} {}", grown.len(), cords.len()), || warp_hair::packed(&grown, &cords, &rides, jaw_at, eyes_at, skull, &warp_hair::head_triangles(&body, &indices, eyes_at), &cut)));
            FaceRig { strands, first, head, eyes, scale, phase: person.face_phase(), caricature, groom, width: cut.width(), covered, jaw: first + 12 }
        });
        let street_face = (retargeted && !close_face).then(|| {
            let head = core[5].joint;
            let bind = fitted_joints[head].1;
            let jaw = fitted_joints.len();
            fitted_joints.push(("Jaw".into(), bind));
            fitted_joints.push(("Brows".into(), bind));
            StreetFace { head, jaw, brow: jaw + 1 }
        });
        let jaw = face.as_ref().map(|f| (f.head, f.first + 12))
            .or_else(|| street_face.as_ref().map(|f| (f.head, f.jaw)));
        // Keep accessories out of the texture generator and strand roots.
        let base_len = (body.len(), indices.len());
        let inner = mouth.as_ref().map_or(Vec::new(), |m| m.build(&mut body, &mut indices));
        if let Some(style) = style {
            suit::build(&mut body, &mut indices, style);
            if style.shades.is_some() || style.moustache {
                // Up close a moustache is hairs (warp_beard).
                let mut worn = *style;
                worn.moustache &= !close_face;
                face_style::build(&mut body, &mut indices, &worn);
            }
        }
        // From here on: the flesh in the inner corners of the eyes.
        let flesh = if close_face { round_eyes(&mut body, &mut indices, base_len, scale.x / scale.y) } else { usize::MAX };
        if person.garment().top == render::humans::Top::Pullover {
            sleeve::ease(&mut body[..base_len.0], &indices[..base_len.1], suited);
        }
        // The face bake below reads the uncut triangles.
        let kit = style.and_then(|s| s.riding).filter(|_| !suited);
        let (worn, seams) = if kit.is_some() { riding::cut(&mut body, &indices) } else { (indices.clone(), vec![None; indices.len() / 3]) };
        let skin = |i: usize, v: &BodyVertex| {
            let inner = i.checked_sub(base_len.0).and_then(|i| inner.get(i)).copied();
            let p = v.position;
            let (arm, leg) = &limbs[usize::from(p.x > 0.)];
            let [upper, fore, thigh, shin] = v.limb_weights;
            let wrist = fore * ramp(0.245, 0.265, p.x.abs()).max(ramp(0.085, 0.115, p.z));
            let ankle = shin * (1. - ramp(0.042, 0.084, p.y));
            let rest = (1. - upper - thigh).max(0.);
            let heights = [0.534, 0.602, 0.658, 0.750, 0.843, 0.909];
            let k = heights
                .partition_point(|&y| y < p.y)
                .saturating_sub(1)
                .min(4);
            // Keep the jaw and facial muscles with the skull when aiming.
            // Only the actual neck transition blends these two bones.
            let (k, next) = if k == 4 || v.head_weight > 0. {
                (4, v.head_weight)
            } else {
                (k, ramp(heights[k], heights[k + 1], p.y))
            };
            let weights = [
                (&core[k], rest * (1. - next)),
                (&core[k + 1], rest * next),
                (&arm[0], upper - fore),
                (&arm[1], fore - wrist),
                (&arm[2], wrist),
                (&leg[0], thigh - shin),
                (&leg[1], shin - ankle),
                (&leg[2], ankle),
            ];
            let mut inf = Influence {
                joints: [0; 8],
                weights: [0.; 8],
            };
            let mut pos = Vec3::ZERO;
            let mut normal = Vec3::ZERO;
            // A groom is a few sheets laid over each other: lit by their own
            // facing, each sheet takes the light differently and the parting
            // shows as a hard edge. Light them mostly as one rounded head of
            // hair instead, as the mass of strands they stand for would be.
            let shading = if (20..=22).contains(&v.material) {
                let round = (p - Vec3::new(0., 0.925, -0.008)).normalize_or(Vec3::Y);
                v.normal.normalize_or(round).lerp(round, 0.75)
            } else {
                v.normal
            };
            for (i, (bone, w)) in weights.into_iter().enumerate() {
                inf.joints[i] = bone.joint as u32;
                inf.weights[i] = w;
                pos += bone.transform.transform_point3(p) * w;
                normal += (bone.normal * shading) * w;
            }
            if let Some(face) = &face {
                if v.material == 6 {
                    inf = Influence { joints: [0;8], weights: [0.;8] };
                    // That flesh does not turn with the eye.
                    inf.joints[0] = if i < flesh { face.first + usize::from(p.x > 0.) } else { face.head } as u32;
                    inf.weights[0] = 1.;
                } else if v.lid_closure != Vec3::ZERO || v.expression != [0.; 2] {
                    inf = Influence { joints: [0;8], weights: [0.;8] };
                    for (axis, delta) in v.lid_closure.to_array().into_iter().enumerate() {
                        inf.joints[axis+1] = (face.first+2+2*axis+usize::from(delta < 0.)) as u32;
                        inf.weights[axis+1] = delta.abs() / LID_RANGE;
                    }
                    // Half weights leave room for the overlapping lid morph.
                    // The matching translations in pose_face have twice the range.
                    for (i, weight) in v.expression.into_iter().enumerate() {
                        inf.joints[4 + i] = (face.first + 8 + 2 * i + usize::from(p.x > 0.)) as u32;
                        inf.weights[4 + i] = 0.5 * weight;
                    }
                    inf.joints[0] = face.head as u32;
                    inf.weights[0] = 1. - inf.weights.iter().sum::<f32>();
                    debug_assert!(inf.weights[0] >= 0.);
                }
            }
            if let Some((head, joint)) = jaw
                && (inner.is_some() || matches!(v.material, warp_skin::FACE | 13) || (close_face && warp_skin::neck_vertex(v)))
                && let Some(skull) = inf.joints[..2].iter().position(|&j| j as usize == head)
            {
                // In the normalized hm08 mesh the lip line lies at .887.
                // Ease into the chin, holding the nose and temples still.
                // Both copies of the split vertices under the chin must move together.
                let jaw = inner.unwrap_or_else(|| jaw_at(p));
                // Close-up expression vertices hold their skull weight in slot
                // zero, plain vertices in slot one. Preserve all other morphs.
                debug_assert!(inf.weights[6] == 0. && inf.weights[7] == 0.);
                inf.joints[6] = joint as u32;
                inf.weights[6] = inf.weights[skull] * jaw;
                if let Some(face) = &street_face {
                    let brow = if v.material == 13 { 1. } else { v.expression[1] };
                    inf.joints[7] = face.brow as u32;
                    inf.weights[7] = inf.weights[skull] * brow;
                }
                inf.weights[skull] -= inf.weights[6] + inf.weights[7];
            }
            let uv = if v.material == 6 && i >= flesh {
                let ([cu, cv], half) = warp_skin::EYE_PATCH[usize::from(v.position.x > 0.)];
                let [x, y] = [v.normal.x, -v.normal.y].map(|n| warp_skin::EYE_FLESH + 0.03 * n);
                [cu + x * half, cv + y * half]
            } else if v.material == 6 {
                // A fitted person's eyes are drawn into a free patch of
                // their own face texture; others share the eye tile.
                let ([cu, cv], half) = if close_face { warp_skin::EYE_PATCH[usize::from(v.position.x > 0.)] } else { ([0.5; 2], 1.) };
                let span = if close_face { warp_skin::EYE_SPAN } else { 0.46 };
                [
                    cu + (v.normal.x * span).clamp(-0.99, 0.99) * half,
                    cv - (v.normal.y * span).clamp(-0.99, 0.99) * half,
                ]
            } else if suited {
                suit::cloth_uv(v)
            } else {
                v.uv
            };
            (
                Vertex {
                    pos: pos.into(),
                    normal: normal.normalize_or(Vec3::Y).into(),
                    uv,
                },
                inf,
            )
        };
        let mut groups = BTreeMap::<u32, Vec<u32>>::new();
        for (tri, seam) in worn.chunks_exact(3).zip(seams) {
            let a = &body[tri[0] as usize];
            // The street hair shell catches unoccluded highlights. Close
            // heads use the shaded scalp under both CPU and GPU strands.
            if close_face && matches!(a.material, 13 | 20..=22) {
                continue;
            }
            // round_eyes stands in for the body's own.
            if close_face && a.material == 6 && (tri[0] as usize) < base_len.0 {
                continue;
            }
            let tag = if let Some(piece) = seam {
                piece
            } else if close_face && a.material == 4 && warp_skin::neck([0, 1, 2].map(|i| &body[tri[i] as usize])) {
                warp_skin::FACE
            } else if a.material == 3
                && tri
                    .iter()
                    .map(|&i| body[i as usize].position.y)
                    .sum::<f32>()
                    < 3. * 0.012
            {
                17 // rubber outsole, sharing the shoe geometry
            } else {
                a.material
            };
            groups.entry(tag).or_default().extend(tri);
            // Reuse the shirt's skin weights for the small area carrying the print.
            if !suited && kit.is_none() && a.material == 12 && person.chest_print() != 0 {
                let points = [0, 1, 2].map(|k| body[tri[k] as usize].position);
                let lo = points[0].min(points[1]).min(points[2]);
                let hi = points[0].max(points[1]).max(points[2]);
                if hi.x > -0.095 && lo.x < 0.095 && hi.y > 0.668 && lo.y < 0.808 && lo.z > 0.02 {
                    let number = person.chest_print() <= 100;
                    if !number || lo.x < 0. {
                        groups.entry(15).or_default().extend(tri);
                    }
                    if number && hi.x > 0. {
                        groups.entry(16).or_default().extend(tri);
                    }
                }
            }
        }
        let skinned: Vec<_> = body.iter().enumerate().map(|(i, v)| skin(i, v)).collect();
        // A fitted person is seen up close: their own skin and eyes, grown
        // from the seed over the painted face they share.
        let own_skin = close_face.then(|| {
            let (body, indices) = (&body[..base_len.0], &indices[..base_len.1]);
            let tile = person.face_tile();
            let eyes = eye_midpoint(body);
            let under_hair = over(hair.lerp(Vec3::splat(0.6), cut.grey) * 0.7, face_tint).min(Vec3::ONE);
            let shade = 0.6 * (1. - hair.lerp(Vec3::splat(0.6), cut.grey).max_element()).powi(2);
            let bake = move |body: &[BodyVertex], indices: &[u32], size| warp_skin::face(
                body, indices, eyes, &shared_tiles()[tile], CHEEKS[tile], traits,
                under_hair, shade, &cut, brow_hairs, &whiskers, size,
            );
            // CPU consumers (e.g. rigid-part colours) and the streaming tail
            // use this small painted face. The recipe holds only parameters.
            let preview = bake(body, indices, 64);
            #[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
            let person = *person;
            // A browser bakes on the page's one thread, a face a frame: refitting
            // and settling the body took ~1.6 s a face there (M5 Pro), so it
            // paints the body it already has at 128 texels (no age settling).
            #[cfg(target_arch = "wasm32")]
            let generate: render::scene::GeneratedTexture = {
                let (body, indices) = (body.to_vec(), indices.to_vec());
                std::sync::Arc::new(move || { let maps = bake(&body, &indices, 128); (maps.albedo, maps.normal) })
            };
            #[cfg(not(target_arch = "wasm32"))]
            let generate: render::scene::GeneratedTexture = std::sync::Arc::new(move || {
                let (mut body, indices) = person.fitted_mesh_shaped(gripping, anatomy, own.as_ref());
                portrait::sculpt(&mut body, face_traits, composition.0, caricature);
                if let Some(p) = anatomy {
                    contour::fit(&mut body, p.contour(), composition);
                }
                let rest_eyes = eye_midpoint(&body);
                warp_skin::settle(&mut body, &indices, rest_eyes, traits.sag, traits.lines, seed, &features);
                let size = render::frame::TEXTURE_SIZE;
                let maps = bake(&body, &indices, size as usize);
                (maps.albedo, maps.normal)
            });
            // The face bake includes the hairline and scalp under the strands.
            let mut name = format!("warp-human-skin-{tile}-{seed:06x}-{:08x}", cut.head_scale.to_bits());
            // The same seed can have a different build or GPU hairstyle.
            // Key the actual cheek weight, including the effect of muscle.
            if let Some(p) = anatomy {
                name.push_str(&format!("-{:08x}-{:08x}", p.bits() & 0xf00f_ffff, composition.0.to_bits()));
            }
            if choice.is_some() && !waves { name.push_str(&format!("-groom{}", person.hair_style())); }
            if let Some(choice) = haircut { name.push_str(&format!("-{choice:?}")); }
            if wanted.is_some() { name.push_str(&format!("-{:?}", whiskers.kind)); }
            if caricature != 0 { name.push_str(&format!("-caricature{caricature}")); }
            if traits.makeup { name.push_str("-makeup"); }
            if look != Default::default() { name.push_str(&format!("-look{}", look.key())); }
            if features != Default::default() { name.push_str(&format!("-features{}", features.key())); }
            (
                name,
                std::sync::Arc::new(preview.albedo), preview.normal, generate,
            )
        });
        let surfaces = groups
            .into_iter()
            .map(|(tag, mut indices)| {
                let mut surface = surface(person, tag, skin_color, groom_hair, brows);
                mouth::finish(&mut surface, tag, traits.age, look.teeth.map(Vec3::from));
                if let Some(style) = style {
                    if (40..45).contains(&tag) {
                        face_style::finish(&mut surface, tag, style, groom_hair);
                    } else if suited {
                        suit::finish(&mut surface, tag, style, person);
                    } else if let Some(kit) = &kit {
                        riding::finish(&mut surface, tag, kit);
                    }
                }
                if let (Some((name, albedo, normal, generate)), warp_skin::FACE | 6) = (&own_skin, tag) {
                    surface.texture = Some((name.clone(), albedo.clone()));
                    // Both surfaces name the one texture; whichever is added first
                    // brings its normal map (flat over the eyes).
                    surface.normal = Some(normal.clone());
                    surface.generated = Some(generate.clone());
                    // Neither skin nor hair (the texture's alpha is 1 there),
                    // but the shader knows an eye by this and its place in
                    // the texture.
                    surface.skin_hair = Some(SkinHair::PackedMask);
                    if tag == warp_skin::FACE {
                        surface.material.albedo = painted_tint.extend(1.).into();
                    }
                }
                let mut remap = vec![u32::MAX; body.len()];
                for index in &mut indices {
                    let source = *index as usize;
                    if remap[source] == u32::MAX {
                        remap[source] = surface.vertices.len() as u32;
                        let mut vertex = skinned[source].0;
                        if tag == warp_skin::FACE && body[source].material == 4 {
                            vertex.uv = warp_skin::neck_uv(body[source].uv);
                        }
                        if matches!(tag, 15 | 16) {
                            let p = body[source].position;
                            let print = person.chest_print();
                            let x = 0.5 + p.x / 0.19;
                            let (slot, u) = if print > 100 {
                                (print - 91, x)
                            } else if tag == 15 {
                                ((print - 1) / 10, x * 2.)
                            } else {
                                ((print - 1) % 10, x * 2. - 1.)
                            };
                            let u = u.clamp(0.01, 0.99);
                            let v = (0.5 + (0.738 - p.y) / 0.14).clamp(0.01, 0.99);
                            vertex.uv = [
                                (slot as f32 % 4. + u) * 0.25,
                                ((slot / 4) as f32 + v) * 0.25,
                            ];
                            vertex.pos = (Vec3::from(vertex.pos)
                                + Vec3::from(vertex.normal) * 0.0015)
                                .into();
                        }
                        surface.vertices.push(vertex);
                        surface.influences.push(skinned[source].1);
                    }
                    *index = remap[source];
                }
                surface.indices = indices;
                surface
            })
            .collect();
        Ok(Self {
            // Grip corrections are authored for the donor rig by name.
            name: self.name.clone(),
            joint_count: fitted_joints.len(),
            face,
            street_face,
            fingers: None,
            clips: self.clips.clone(),
            joints: fitted_joints,
            min: self.min.min(Vec3::splat(-1.0)),
            max: self.max.max(Vec3::new(1., 2.2, 1.)),
            triangles: indices.len() / 3,
            surfaces,
        })
    }
}

/// The cheek colour of each painted face tile (sRGB).
const CHEEKS: [Vec3; 3] = [
    Vec3::new(0.855, 0.659, 0.541),
    Vec3::new(0.894, 0.741, 0.639),
    Vec3::new(0.353, 0.224, 0.149),
];

fn shape_seed(person: &Instance) -> u32 {
    (person.face_phase() * 16777216.) as u32
}

/// The sRGB tint that turns `under` into `color`. Light multiplies linear
/// values: the plain ratio of two sRGB colours made a light person on the
/// dark painting chalk white and blue.
pub(super) fn over(color: Vec3, under: Vec3) -> Vec3 {
    let linear = |c: Vec3| c.to_array().map(srgb_to_linear);
    let (color, under) = (linear(color), linear(under.max(Vec3::splat(0.02))));
    Vec3::from(std::array::from_fn(|i| {
        let c = color[i] / under[i];
        if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1. / 2.4) - 0.055 }
    }))
}

/// The point between a body's eyes, in its normalized units.
pub(super) fn eye_midpoint(body: &[BodyVertex]) -> Vec3 {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for v in body.iter().filter(|v| v.material == 6) {
        lo = lo.min(v.position);
        hi = hi.max(v.position);
    }
    (lo + hi) * 0.5
}

/// Round eyeballs over the first `of` vertices and indices of a body. Its own
/// have some thirty vertices in view whose normals lie up to twelve degrees
/// off: the iris and what mirrors in the eye came out with corners. `wide`:
/// how much wider than high the skeleton makes a head (1: as modelled), which
/// would draw the iris out to an oval. Returns where the vertices of the
/// flesh in the inner corners begin (`caruncle`).
fn round_eyes(body: &mut Vec<BodyVertex>, indices: &mut Vec<u32>, of: (usize, usize), wide: f32) -> usize {
    let wide = Vec3::new(wide, 1., wide);
    const RINGS: u32 = 10;
    const SPOKES: u32 = 28;
    for left in [false, true] {
        let own: Vec<BodyVertex> = body[..of.0].iter().filter(|v| v.material == 6 && (v.position.x > 0.) == left).copied().collect();
        if own.is_empty() {
            continue;
        }
        let (lo, hi) = own.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), v| (lo.min(v.position), hi.max(v.position)));
        let centre = (lo + hi) * 0.5;
        let mut reach: Vec<f32> = own.iter().map(|v| (v.position - centre) * wide).filter(|p| p.z > 0.).map(Vec3::length).collect();
        reach.sort_by(f32::total_cmp);
        let radius = reach[reach.len() / 2];
        // As far out as the body's own surface that way, on which its lids
        // rest: a true ball comes through the bags under old eyes.
        let faces: Vec<[Vec3; 3]> = indices[..of.1].chunks_exact(3).map(|t| [0, 1, 2].map(|k| body[t[k] as usize]))
            .filter(|t| t.iter().all(|v| v.material == 6 && (v.position.x > 0.) == left))
            .map(|t| t.map(|v| (v.position - centre) * wide)).collect();
        let out = |way: Vec3| faces.iter().filter_map(|&[a, b, c]| {
            let sides = [a.cross(b).dot(way), b.cross(c).dot(way), c.cross(a).dot(way)];
            let across = (b - a).cross(c - a);
            (sides.iter().all(|s| *s >= 0.) || sides.iter().all(|s| *s <= 0.)).then(|| a.dot(across) / way.dot(across))
                .filter(|r| r.is_finite() && *r > radius * 0.7)
        }).fold(None, |far: Option<f32>, r| Some(far.map_or(r, |f| f.max(r)))).unwrap_or(radius);
        let first = body.len() as u32;
        for ring in 0..=RINGS {
            // From where it looks to a little past its middle.
            let (s, c) = (ring as f32 / RINGS as f32 * 1.7).sin_cos();
            for spoke in 0..SPOKES {
                let (y, x) = (spoke as f32 / SPOKES as f32 * std::f32::consts::TAU).sin_cos();
                let normal = Vec3::new(x * s, y * s, c);
                body.push(BodyVertex { position: normal * out(normal), normal, ..own[0] });
            }
        }
        // Without the corners of that surface.
        let rough: Vec<(Vec3, f32)> = body[first as usize..].iter().map(|v| (v.normal, v.position.length())).collect();
        for v in &mut body[first as usize..] {
            let (sum, weight) = rough.iter().fold((0., 0.), |(sum, weight), (n, r)| {
                let w = (-n.distance_squared(v.normal) / (2. * 0.12 * 0.12)).exp();
                (sum + w * r, weight + w)
            });
            v.position = centre + v.normal * (sum / weight) / wide;
        }
        for ring in 0..RINGS {
            for spoke in 0..SPOKES {
                let [a, b] = [spoke, (spoke + 1) % SPOKES].map(|k| first + ring * SPOKES + k);
                let (c, d) = (a + SPOKES, b + SPOKES);
                if ring > 0 {
                    indices.extend([a, d, b]);
                }
                indices.extend([a, c, d]);
            }
        }
    }
    let flesh = body.len();
    caruncle(body, indices, of.0);
    flesh
}

/// The pink flesh in the inner corner of each eye. The body leaves a hollow
/// there, five millimetres deep between the eyeball and the corner of the
/// lids, and an eye that ends at its white looks cut off.
fn caruncle(body: &mut Vec<BodyVertex>, indices: &mut Vec<u32>, of: usize) {
    const RINGS: u32 = 6;
    const SPOKES: u32 = 12;
    let mm = 0.001 / warp_skin::METRES;
    for side in [-1., 1.] {
        let own: Vec<Vec3> = body[..of].iter().filter(|v| v.material == 6 && v.position.x * side > 0.).map(|v| v.position).collect();
        let Some(&eye) = own.first() else { continue };
        let (lo, hi) = own.iter().fold((eye, eye), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let middle = (lo + hi) * 0.5;
        // The corner: the innermost point of the lower lid's rim, which
        // looks up and does not move in a blink.
        let corner = body[..of].iter().filter(|v| v.material == warp_skin::FACE && v.lid_closure == Vec3::ZERO && v.normal.y > 0.5)
            .map(|v| v.position)
            .filter(|p| {
                let d = (*p - middle) * Vec3::new(side, 1., 1.) / mm;
                d.x > -17. && d.x < -10. && d.y > -7.5 && d.y < -1.5 && d.z > 8.
            })
            .min_by(|a, b| (a.x * side).total_cmp(&(b.x * side)));
        let Some(corner) = corner else { continue };
        let centre = corner + Vec3::new(2.4 * side, 0.5, -2.7) * mm;
        let size = Vec3::new(3.6, 2.6, 1.9) * mm;
        let like = body[..of].iter().find(|v| v.material == 6).copied().expect("an eye");
        let first = body.len() as u32;
        for ring in 0..=RINGS {
            let (s, c) = (ring as f32 / RINGS as f32 * 1.75).sin_cos();
            for spoke in 0..SPOKES {
                let (y, x) = (spoke as f32 / SPOKES as f32 * std::f32::consts::TAU).sin_cos();
                let way = Vec3::new(x * s, y * s, c);
                body.push(BodyVertex { position: centre + way * size, normal: (way / size).normalize(), ..like });
            }
        }
        for ring in 0..RINGS {
            for spoke in 0..SPOKES {
                let [a, b] = [spoke, (spoke + 1) % SPOKES].map(|k| first + ring * SPOKES + k);
                let (c, d) = (a + SPOKES, b + SPOKES);
                if ring > 0 {
                    indices.extend([a, d, b]);
                }
                indices.extend([a, c, d]);
            }
        }
    }
}

/// How far the skin at `p` (normalized units) goes with the jaw in speech.
fn jaw_weight(p: Vec3, caricature: u8) -> f32 {
    let drop = f32::from(caricature) / 255. * portrait::CHIN_DROP_MM / (1000. * warp_skin::METRES);
    ramp(0.890, 0.882, p.y) * ramp(0.852 - drop, 0.871 - drop, p.y)
        * ramp(0.015, 0.046, p.z) * ramp(0.037, 0.014, p.x.abs())
}

fn ramp(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn surface(person: &Instance, tag: u32, skin: Vec3, hair: Vec3, brows: Vec3) -> Surface {
    let face = person.face_tile();
    let cheek = CHEEKS[face];
    let (tint, tile) = match tag {
        12 => (Vec3::from(person.shirt_color()), Some(8 + person.outfit())),
        14 => (
            Vec3::from(person.trouser_color()),
            Some(8 + usize::from(person.outfit() != 0)),
        ),
        15 | 16 => {
            let light = Vec3::from(person.shirt_color()).dot(Vec3::new(0.3, 0.6, 0.1));
            (Vec3::splat(if light > 0.58 { 0.14 } else { 0.88 }), Some(6))
        }
        3 => (Vec3::from(person.shoe_color()), None),
        17 => (Vec3::from(person.shoe_color()) * 0.48, None),
        4 => (skin, None),
        11 => (over(skin, cheek), Some(face)),
        13 => (brows, Some(7)),
        20..=22 => (hair, Some((tag - 20 + 3) as usize)),
        _ => (Vec3::ONE, None),
    };
    // Three neutral fabrics, one shared print sheet and the eye texture follow the atlas tiles.
    let slot = match tag {
        6 => Some(11),
        _ => tile,
    };
    let texture = slot.map(|i| (format!("warp-human-tile-{i}"), shared_tiles()[i].clone()));
    let cutout = matches!(tag, 13 | 15 | 16 | 20..=22);
    Surface {
        vertices: Vec::new(),
        indices: Vec::new(),
        influences: Vec::new(),
        texture,
        normal: None,
        generated: None,
        skin_hair: match tag {
            4 => Some(SkinHair::Skin),
            11 => Some(SkinHair::PackedMask),
            20..=22 => Some(SkinHair::Hair),
            _ => None,
        },
        material: MaterialFile {
            name: format!("warp-human-{tag}"),
            albedo_texture: None,
            albedo: tint.extend(1.).into(),
            albedo_color_space: "sRGB".into(),
            roughness: match tag { 6 => 0.23, 11 => 0.46, 4 => 0.61, 12 | 14 => 0.90, 20..=22 => 0.70, _ => 0.82 },
            metallic: 0.,
            normal_texture: None,
            normal_scale: 1.,
            two_sided: cutout,
            alpha_mode: if cutout { "MASK".into() } else { String::new() },
        },
    }
}

/// One tile of the shared appearance atlas.
pub(super) fn tile(i: usize) -> std::sync::Arc<image::RgbaImage> {
    shared_tiles()[i].clone()
}

fn shared_tiles() -> &'static [std::sync::Arc<image::RgbaImage>; 12] {
    static TILES: OnceLock<[std::sync::Arc<image::RgbaImage>; 12]> = OnceLock::new();
    TILES.get_or_init(|| {
        let atlas = image::load_from_memory(APPEARANCE_ATLAS)
            .expect("Warp Humans atlas")
            .into_rgba8();
        let (w, h) = (atlas.width() / 4, atlas.height() / 2);
        std::array::from_fn(|i| {
            if i == 11 {
                return image::RgbaImage::from_fn(64, 64, |x, y| {
                    let dx = x as f32 - 31.5;
                    let dy = y as f32 - 31.5;
                    let r = dx.hypot(dy);
                    let grain = (dx.atan2(dy) * 33.).sin() * 4.;
                    let iris = Vec3::new(82. + grain, 66. + grain, 49.);
                    let iris = iris.lerp(Vec3::splat(22.), ramp(10., 13.5, r));
                    let color = Vec3::splat(18.)
                        .lerp(iris, ramp(4.5, 6., r))
                        .lerp(Vec3::new(187., 176., 165.), ramp(13., 14.5, r));
                    let shade = 0.60 + 0.40 * ramp(15., 34., y as f32);
                    let [r, g, b] = (color * shade).to_array().map(|v| v as u8);
                    image::Rgba([r, g, b, 255])
                })
                .into();
            }
            let tile = if i >= 8 { 6 } else { i as u32 };
            let mut image =
                image::imageops::crop_imm(&atlas, tile % 4 * w, tile / 4 * h, w, h).to_image();
            if (8..=10).contains(&i) {
                // Extract one monochrome fabric for the standard skinned material.
                image = image::imageops::resize(
                    &image,
                    256,
                    256,
                    image::imageops::FilterType::Triangle,
                );
                for p in image.pixels_mut() {
                    let light = p[i - 8];
                    *p = image::Rgba([light, light, light, 255]);
                }
            } else if i == 6 {
                image = image::imageops::resize(
                    &image,
                    256,
                    256,
                    image::imageops::FilterType::Triangle,
                );
                for p in image.pixels_mut() {
                    *p = image::Rgba([255, 255, 255, p[3]]);
                }
            } else if matches!(i, 3..=5 | 7) {
                for p in image.pixels_mut() {
                    // Reference highlights from the three source grooms and brows.
                    // A single exposure clips nearly the entire light bob texture.
                    let highlight = match i {
                        3 => 45.,
                        4 => 222.,
                        5 => 27.,
                        _ => 24.,
                    };
                    let luma = 0.3 * p[0] as f32 + 0.5 * p[1] as f32 + 0.2 * p[2] as f32;
                    let strand = 0.22 + 0.72 * (luma / highlight).clamp(0., 1.1).sqrt();
                    p.0[..3].fill((255. * strand) as u8);
                }
            }
            image.into()
        })
    })
}

#[cfg(test)]
mod fit_tests {
    use super::*;
    use render::humans::Constraints;

    #[test]
    fn shaped_heads_reuse_skinning_under_grown_hair() {
        let rig = Character::animation_rig_from_bytes(
            include_bytes!("../../../../assets/humans/rig/player-rig.json"),
            include_bytes!("../../../../assets/humans/rig/player.anim.bin")).unwrap();
        let person = Instance::person(42, Vec3::ZERO, 0., &Constraints::default());
        let fit = |bits: Option<u32>| rig.warp_human_styled(&person, None, None, false, true, Some(&Tailoring {
            haircut: Some(Haircut::Waves), anatomy: bits.map(render::humans::Anatomy::from_bits),
            ..Default::default()
        })).unwrap();
        let base = fit(None);
        let shaped = fit(Some(0x5bcf_8a53));
        assert_eq!(base.joint_count, shaped.joint_count);
        assert_eq!(base.surfaces.len(), shaped.surfaces.len());
        let mut vertices = 0;
        for (a, b) in base.surfaces.iter().zip(&shaped.surfaces) {
            assert_eq!(a.indices, b.indices);
            assert_eq!(a.vertices.len(), b.vertices.len());
            vertices += a.vertices.len();
        }
        let face = shaped.face.as_ref().unwrap();
        assert!(!face.strands.is_empty());
        assert_eq!(face.groom.info[2], 3);
        eprintln!("waves: {vertices} fitted vertices, {} joints, {} strand points", shaped.joint_count, face.strands.len());
    }

    #[test]
    fn caricature_shares_topology_and_keeps_a_distinct_skin_bake() {
        let rig = Character::animation_rig_from_bytes(
            include_bytes!("../../../../assets/humans/rig/player-rig.json"),
            include_bytes!("../../../../assets/humans/rig/player.anim.bin")).unwrap();
        let person = Instance::person(42, Vec3::ZERO, 0., &Constraints::default());
        for close in [false, true] {
            let fit = |caricature| rig.warp_human_styled(&person, None, None, false, close, Some(&Tailoring {
                caricature, haircut: Some(Haircut::Waves), ..Default::default()
            })).unwrap();
            let plain = fit(0);
            let stylized = fit(255);
            assert_eq!(plain.joint_count, stylized.joint_count);
            assert_eq!(plain.surfaces.len(), stylized.surfaces.len());
            for (a, b) in plain.surfaces.iter().zip(&stylized.surfaces) {
                assert_eq!(a.indices, b.indices);
                assert_eq!(a.vertices.len(), b.vertices.len());
                if a.material.name == "warp-human-11" {
                    assert!(a.vertices.iter().zip(&b.vertices).any(|(x, y)| x.pos[1] - y.pos[1] > 0.03));
                    if close {
                        assert_ne!(a.texture.as_ref().unwrap().0, b.texture.as_ref().unwrap().0);
                    }
                }
            }
        }
    }

    #[test]
    fn close_eyes_are_round_where_the_skeleton_leaves_a_head_narrow() {
        let person = Instance::person(6, Vec3::ZERO, 0., &Default::default());
        let (mut body, mut indices) = person.fitted_mesh(false);
        let of = (body.len(), indices.len());
        let wide = Vec3::new(0.85, 1., 0.85);
        let flesh = round_eyes(&mut body, &mut indices, of, wide.x);
        assert_eq!(body.len() - flesh, 2 * 7 * 12, "flesh in both inner corners");
        for left in [false, true] {
            let eye: Vec<_> = body[of.0..flesh].iter().filter(|v| (v.position.x > 0.) == left).collect();
            assert_eq!(eye.len(), 11 * 28);
            let centre = eye[0].position - Vec3::Z * eye.iter().map(|v| v.position.x - eye[0].position.x).fold(0., f32::max);
            // The iris reaches as far to the side as up, as drawn.
            let rim = |way: Vec3| eye.iter().filter(|v| v.normal.z > 0.88 && v.normal.z < 0.96 && v.normal.dot(way) > 0.25)
                .map(|v| ((v.position - centre) * wide).dot(way) / v.normal.dot(way)).fold(0., f32::max);
            let (side, up) = (rim(Vec3::X), rim(Vec3::Y));
            assert!((side / up - 1.).abs() < 0.07, "{side} {up}");
        }
        for t in indices[of.1..].chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|k| &body[t[k] as usize]);
            let across = (b.position - a.position).cross(c.position - a.position);
            assert!(across.dot(a.normal + b.normal + c.normal) > 0.);
        }
    }

    #[test]
    fn close_grooms_use_the_shaded_scalp_and_street_heads_keep_their_shell() {
        use render::humans::{Anatomy, Dna, HairStyle};
        let rig = Character::animation_rig_from_bytes(
            include_bytes!("../../../../assets/humans/rig/player-rig.json"),
            include_bytes!("../../../../assets/humans/rig/player.anim.bin")).unwrap();
        let base = Dna { weight_kg: 91., muscle: 0.35, ..Dna::population(25, [1.62; 2]) };
        let style = Tailoring { anatomy: Some(Anatomy::from_bits(0x8e88_8888)), ..Default::default() };
        let shell = |c: &Character| c.surfaces.iter().any(|s| matches!(s.skin_hair, Some(SkinHair::Hair)));
        let mut keys = std::collections::BTreeSet::new();
        for hair in [HairStyle::Afro, HairStyle::Locs, HairStyle::Straight] {
            for muscle in [0.35, 0.95] {
                let person = Instance::from_dna(25, Vec3::ZERO, 0., Dna { muscle, ..base }, None).with_hair(hair);
                let fit = |close| rig.warp_human_styled(&person, None, None, false, close, Some(&style)).unwrap();
                let close = fit(true);
                let face = close.face.as_ref().unwrap();
                // Grown from this scalp, not the crowd's formula.
                assert!(!face.strands.is_empty());
                assert_eq!(face.groom.info[2], 3);
                assert!(!shell(&close));
                assert!(shell(&fit(false)));
                let skin = close.surfaces.iter().find(|s| s.material.name == "warp-human-11").unwrap();
                assert!(keys.insert(skin.texture.as_ref().unwrap().0.clone()));
            }
        }
    }

    #[test]
    fn street_speech_keeps_the_resting_head_and_moves_the_jaw_and_brows() {
        let rig = Character::animation_rig_from_bytes(
            include_bytes!("../../../../assets/humans/rig/player-rig.json"),
            include_bytes!("../../../../assets/humans/rig/player.anim.bin")).unwrap();
        for seed in [11, 42, 91] {
            let person = Instance::person(seed, Vec3::ZERO, 0., &Constraints::default());
            let model = rig.warp_human_street(&person, None).unwrap();
            let face = model.street_face.as_ref().unwrap();
            assert_eq!(model.joint_count, rig.joint_count + 2);
            assert!(model.joint_count <= skinning::MAX_JOINTS);
            assert!(model.face.is_none());
            let mut rest = vec![Mat4::IDENTITY; model.joint_count];
            rest[face.head] = Mat4::from_rotation_y(0.52);
            model.pose_face(&mut rest, 0.);
            assert_eq!(rest[face.jaw], rest[face.head]);
            assert_eq!(rest[face.brow], rest[face.head]);
            let mut speech = rest.clone();
            model.pose_face_mood(&mut speech, 0., FaceMood { voice: 1., emphasis: 1., ..Default::default() });
            let (mut low, mut high) = (0f32, 0f32);
            for surface in &model.surfaces {
                for (vertex, skin) in surface.vertices.iter().zip(&surface.influences) {
                    assert!(skin.weights.iter().all(|&w| w >= 0.));
                    assert!((skin.weights.iter().sum::<f32>() - 1.).abs() < 1e-5);
                    let at = |palette: &[Mat4]| skinning::skin_position(vertex.pos.into(), skin, palette);
                    let delta = at(&speech) - at(&rest);
                    if !matches!(surface.material.name.as_str(), "warp-human-11" | "warp-human-13") {
                        assert_eq!(delta, Vec3::ZERO);
                    }
                    low = low.min(delta.y);
                    high = high.max(delta.y);
                }
            }
            assert!((-0.0111..-0.007).contains(&low) && (0.002..0.0041).contains(&high), "{low}..{high}");
            model.pose_face(&mut speech, 1.);
            assert_eq!(speech, rest);
        }
    }

    #[test]
    fn close_speech_moves_the_jaw_under_the_pat_smile_and_releases() {
        let rig = Character::animation_rig_from_bytes(
            include_bytes!("../../../../assets/humans/rig/player-rig.json"),
            include_bytes!("../../../../assets/humans/rig/player.anim.bin")).unwrap();
        let person = Instance::person(841, Vec3::ZERO, 0., &Constraints::default());
        let style = Tailoring { caricature: 255, ..Default::default() };
        let model = rig.warp_human_styled(&person, None, None, false, true, Some(&style)).unwrap();
        let face = model.face.as_ref().unwrap();
        assert!(model.joint_count <= skinning::MAX_JOINTS);
        let pat = |palette: &mut [Mat4], voice| {
            model.pose_face_mood(palette, 2., FaceMood { greeting: 0.85, voice, ..Default::default() });
        };
        let mut quiet = vec![Mat4::IDENTITY; model.joint_count];
        quiet[face.head] = Mat4::from_rotation_y(0.52);
        pat(&mut quiet, 0.);
        let mut half = quiet.clone();
        pat(&mut half, 0.5);
        let mut loud = half.clone();
        pat(&mut loud, 1.);
        // The hand, gaze and eyelids stay in place through a syllable.
        assert_eq!(loud[..face.first + 8], quiet[..face.first + 8]);
        for i in face.first + 8..face.first + 10 {
            assert_ne!(loud[i], quiet[i]);
            assert!(loud[i].w_axis.y > 0.);
        }
        let mut drop = 0f32;
        let mut positions = std::collections::HashMap::new();
        let mut seam = 0;
        for surface in &model.surfaces {
            for (vertex, skin) in surface.vertices.iter().zip(&surface.influences) {
                assert!(skin.weights.iter().all(|&w| w >= 0.));
                assert!((skin.weights.iter().sum::<f32>() - 1.).abs() < 1e-5);
                let at = |palette: &[Mat4]| skinning::skin_position(vertex.pos.into(), skin, palette);
                let delta = at(&loud) - at(&quiet);
                assert!((at(&half) - at(&quiet)).distance(delta * 0.5) < 1e-5);
                let inner = ["warp-human-45", "warp-human-46", "warp-human-47", "warp-human-48"];
                if inner.contains(&surface.material.name.as_str()) {
                    // The inside of the mouth goes along with the lips.
                } else if surface.material.name != "warp-human-11" {
                    assert_eq!(delta, Vec3::ZERO);
                } else {
                    // A speaking chin must stay joined to the throat across
                    // the UV split even at the full caricature setting.
                    let point = (Vec3::from(vertex.pos) * 20000.).round().as_ivec3();
                    let neck = vertex.uv[0] < 0.28 && vertex.uv[1] < 0.122;
                    if let Some((other, motion)) = positions.insert(point, (neck, delta))
                        && other != neck
                    {
                        assert!(delta.distance(motion) < 1e-5);
                        seam += 1;
                    }
                }
                drop = drop.max(-delta.y);
            }
        }
        assert!(seam >= 48, "{seam}");
        assert!((0.007..0.0111).contains(&drop), "{drop}");
        pat(&mut loud, 0.);
        assert_eq!(loud, quiet);
    }

    #[test]
    fn a_half_smile_lifts_one_corner_and_a_squint_still_blinks() {
        let seed = 0.37;
        let mut blink = false;
        for i in 0..360 {
            let t = i as f32 / 60.;
            let pose = |smirk, lids| expression(seed, t).react(FaceMood {
                smirk, lids, ..Default::default()
            }, seed);
            let rest = pose(0., 0.);
            for (index, side) in [(0, -1.), (1, 1.)] {
                let look = pose(side, 0.25);
                assert!(look.corners[index].y > rest.corners[index].y + 0.003);
                assert_eq!(look.corners[1 - index], rest.corners[1 - index]);
                assert!((look.closure - (0.25 + 0.75 * rest.closure)).abs() < 1e-5);
                blink |= look.closure > 0.99;
            }
        }
        assert!(blink);
    }

    #[test]
    fn directed_gaze_keeps_blinks_and_lifts_one_brow() {
        let mood = FaceMood { focus: Vec3::new(0.28, 0.22, 1.), brow: 1., ..Default::default() };
        let mut blink = false;
        for i in 0..360 {
            let t = i as f32 / 60.;
            let rest = expression(0.37, t);
            let aimed = expression(0.37, t).react(mood, 0.37);
            let direction = aimed.gaze * Vec3::Z;
            assert!(direction.x > 0.25 && direction.y < -0.2);
            assert!(aimed.brows[1].y > rest.brows[1].y && aimed.brows[0].y < rest.brows[0].y);
            assert!(aimed.closure >= rest.closure);
            blink |= aimed.closure > 0.99;
        }
        assert!(blink);
    }

    #[test]
    fn expression_overlays_preserve_blinks_and_release_resting_smiles() {
        for i in 1..64 {
            let seed = i as f32 / 64.;
            let pose = |m| expression(seed, 0.5).react(m, seed);
            let rest = pose(FaceMood::default());
            let joy = pose(FaceMood { greeting: 1., ..Default::default() });
            let pain = pose(FaceMood { greeting: 1., flinch: 1., ..Default::default() });
            let asleep = pose(FaceMood { asleep: 1., ..Default::default() });
            assert!(joy.corners[0].y > 0.003 && pain.corners[0].y < 0.);
            assert!(pain.closure >= rest.closure && pain.closure <= 1.001);
            assert!((asleep.closure - 1.).abs() < 1e-5);
            assert_eq!(asleep.corners, [Vec3::ZERO; 2]);
        }
    }

    #[test]
    fn resting_faces_vary_and_blink_without_losing_their_smile() {
        let mut neutral = 0;
        let mut smiling = 0;
        for i in 0..64 {
            let seed = (i as f32 + 0.5) / 64.;
            let first = expression(seed, 0.);
            let mut closed = false;
            let mut opened = false;
            let mut shifted = false;
            let mut lowest = f32::INFINITY;
            let mut highest = f32::NEG_INFINITY;
            for frame in 0..360 {
                let pose = expression(seed, frame as f32 / 60.);
                closed |= pose.closure > 0.98;
                opened |= pose.closure < -0.19;
                shifted |= pose.gaze.dot(first.gaze).abs() < 0.999;
                let lift = (pose.corners[0].y + pose.corners[1].y) * 0.5;
                lowest = lowest.min(lift);
                highest = highest.max(lift);
                assert!((-0.55..=1.001).contains(&pose.closure));
            }
            assert!(opened && closed && shifted);
            assert!(highest > lowest);
            neutral += usize::from(lowest <= 0.);
            smiling += usize::from(lowest > 0.0015);
        }
        assert!(neutral > 8 && smiling > 8);
    }

    #[test]
    fn fitted_stature_reaches_the_soles_and_matches_retarget_joints() {
        let rig = Character::animation_rig_from_bytes(
            include_bytes!("../../../../assets/humans/rig/player-rig.json"),
            include_bytes!("../../../../assets/humans/rig/player.anim.bin")).unwrap();
        let at = |c: &Character, name: &str| c.joints.iter().find(|(n, _)| n == name).unwrap().1.w_axis.truncate();
        let mut legs = Vec::new();
        for height in [1.53, 1.75, 1.98] {
            let person = Instance::person(91, Vec3::ZERO, 0.0, &Constraints { height_m: Some(height), ..Default::default() });
            let binds = rig.warp_human_joints(&person).unwrap();
            let fitted = rig.warp_human_person(&person, None, Some(34.)).unwrap();
            for ((name, m), (fit_name, fit)) in binds.iter().zip(&fitted.joints) {
                assert_eq!(name, fit_name);
                assert!(m.w_axis.distance(fit.w_axis) < 1e-5, "{name} at {height}");
            }
            let face = fitted.face.as_ref().unwrap();
            let mut palette = vec![Mat4::IDENTITY; fitted.joint_count];
            fitted.pose_face(&mut palette, 0.);
            for joint in face.first + 8..face.first + 12 {
                assert!(fitted.surfaces.iter().flat_map(|s| &s.influences).any(|inf|
                    inf.joints.iter().zip(inf.weights).any(|(&j, w)| j as usize == joint && w > 0.)));
                assert!(palette[joint].is_finite());
            }
            let points = fitted.surfaces.iter().flat_map(|s| s.vertices.iter().map(|v| v.pos[1]));
            let (sole, crown) = points.fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), y| (lo.min(y), hi.max(y)));
            assert!(sole.abs() < 0.001 && (crown - height).abs() < 0.045, "height {height}, sole {sole}, crown {crown}");
            let knee = at(&fitted, "LeftLeg");
            legs.push((knee.distance(at(&fitted, "LeftUpLeg")), knee.distance(at(&fitted, "LeftFoot"))));
            assert!((at(&fitted, "Hips").y - height * (CORE_POINTS[0][1] - SOLE_Y)).abs() < 1e-5);
            assert!((at(&fitted, "LeftToeBase").y - height * (LEG_POINTS[3][1] - SOLE_Y)).abs() < 1e-5);
        }
        assert!(legs.windows(2).all(|p| p[1].0 > p[0].0 + 0.04 && p[1].1 > p[0].1 + 0.035));

        let person = Instance::person(91, Vec3::ZERO, 0.0, &Constraints { height_m: Some(1.53), ..Default::default() });
        let open = rig.warp_human_street(&person, None).unwrap();
        let held = rig.warp_human_anatomical(&person, None, None, true, false).unwrap();
        assert_eq!(open.joints, held.joints, "curling the fingers changed the bind pose");
        assert_eq!(open.surfaces.len(), held.surfaces.len());
        let mut curled = false;
        for (a, b) in open.surfaces.iter().zip(&held.surfaces) {
            assert_eq!(a.indices, b.indices);
            assert_eq!(a.vertices.len(), b.vertices.len());
            curled |= a.vertices.iter().zip(&b.vertices).any(|(a, b)| a.pos != b.pos);
        }
        assert!(curled, "the fitted grip produced the open-hand mesh");

        let combat = rig.warp_human_player(&person, None).unwrap();
        for name in ["Hips", "LeftUpLeg", "LeftLeg", "LeftFoot", "LeftToeBase"] {
            assert!(at(&combat, name).distance(at(&rig, name)) < 1e-5, "{name} no longer matches the authored clip");
        }
    }
}
