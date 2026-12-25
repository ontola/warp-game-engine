//! The men on foot: Warp Humans in fatigues with helmet, vest and rifle, and
//! what a shell does to them. Each body is cut into pieces once, at loading.
//! Knocked over or thrown, the pieces hang together as a ragdoll; a shell that
//! bursts on someone tears them apart, and one close by takes a limb. A
//! thermal sight sees everything warm at first, cooling to the ground's own.
//! Looks only; the simulation knows who stands and nothing of this.
use crate::kit::{at, lathe, rbox, rod};
use assets::skinned::{cut, Character, Tailoring};
use body::reach::{LimbPart, Reach, TwoHandHold};
use glam::{Affine3A, Mat4, Quat, Vec3};
use physics::ragdoll::{human, Ragdoll, Segment};
use physics::{Physics, Static};
use render::cluster::{ClusterMesh, Part, Vertex};
use render::primitives::Primitive;
use render::scene::{Material, EMISSIVE};
use render::Scene;
use rotorwash::mission::Target;
use rotorwash::TICK_HZ;
use std::sync::OnceLock;

/// Capsules of the ragdoll.
const SEGMENTS: usize = 11;
/// Pieces of one man: fourteen of himself, helmet, vest and rifle.
pub const PIECES: usize = 17;
const HELMET: usize = 14;
const VEST: usize = 15;
const RIFLE: usize = 16;
/// Steps of cooling a thermal sight tells apart; colder is as cold as the ground.
pub const HEAT: usize = 4;
/// Seconds until a body or a piece of it is a step cooler, and the same for blood.
const COOLS: [f32; HEAT] = [8.0, 30.0, 70.0, 130.0];
const DRIES: [f32; HEAT] = [4.0, 12.0, 22.0, 36.0];
/// Seconds a body is left to fall and roll before it lies for good.
const SETTLES: f32 = 9.0;
/// This violent and nothing hangs together; and enough to lose a limb.
const BURSTS: f32 = 0.72;
const MAIMS: f32 = 0.45;
/// Different men.
pub const MEN: usize = 3;

/// One of the men as built: his meshes (materials still numbers), and where
/// his joints are, feet on the origin, his front towards -Z.
struct Man {
    model: Character,
    whole: ClusterMesh,
    pieces: Vec<(ClusterMesh, Vec3)>,
    /// The same pieces for a thermal sight, which sees an even glow: far
    /// fewer vertices, because each step of cooling is a mesh of its own.
    warm: Vec<ClusterMesh>,
    segments: Vec<Segment>,
    /// How each segment's bone is turned in the pose he stands in.
    bones: [Quat; SEGMENTS],
}

/// Material numbers past his own surfaces: cuts, then his gear.
const GEAR: u32 = 1000;

fn men() -> &'static [Man] {
    static ALL: OnceLock<Vec<Man>> = OnceLock::new();
    ALL.get_or_init(|| (0..MEN).map(|k| build(k).unwrap_or_else(|e| panic!("soldier {k}: {e}"))).collect())
}

/// The segment a piece belongs to.
fn segment_of(piece: usize) -> usize {
    match piece { 0 => 0, 1 | 2 | VEST => 1, 11..=13 | HELMET => 2, RIFLE => 6, k => k }
}

fn build(k: usize) -> Result<Man, String> {
    let rig = Character::animation_rig_from_bytes(include_bytes!("../../../../engine/assets/humans/rig/player-rig.json"), include_bytes!("../../../../engine/assets/humans/rig/player.anim.bin"))?;
    let person = render::humans::Instance::person([73, 211, 508][k], Vec3::ZERO, 0.0, &render::humans::Constraints { height_m: Some([1.80, 1.74, 1.86][k]), shirt: None });
    let cloth = [[0.33, 0.33, 0.24], [0.40, 0.36, 0.27], [0.27, 0.30, 0.22]][k];
    let style = Tailoring { suit: Some(cloth), shirt: Some(cloth), tie: Some(cloth), helmet: true, ..Default::default() };
    let mut model = rig.warp_human_styled(&person, None, Some([27.0, 38.0, 31.0][k]), true, false, Some(&style))?;
    model.simplify(0.35, 0.01);

    // He stands with one foot ahead, the rifle to his shoulder.
    let mut pose = vec![Mat4::IDENTITY; model.joint_count];
    for (side, x, z) in [("Left", 0.05, [0.20, -0.16, 0.24][k]), ("Right", -0.06, [-0.18, 0.18, -0.10][k])] {
        let leg = Reach::bind(model.joints(), |name| {
            Some(match name.rsplit([':', '_']).next()?.strip_prefix(side)? { "UpLeg" => (LimbPart::Upper, true), "Leg" => (LimbPart::Lower, true), "Foot" => (LimbPart::End, true), "ToeBase" => (LimbPart::End, false), _ => return None })
        }).ok_or("no legs")?;
        let foot = model.joint_position(&format!("{side}Foot"), &pose).ok_or("no foot")?;
        leg.apply(&mut pose, foot + Vec3::new(x, 0.05, z), Vec3::Z, 1.0);
    }
    let chest = model.joint_position("Neck", &pose).ok_or("no neck")?;
    let grip = chest + Vec3::new(-0.13, -0.16 - 0.05 * k as f32, 0.24);
    let ahead = Vec3::new(0.05, -0.04, 1.0).normalize();
    let hold = TwoHandHold::bind(model.joints()).ok_or("no arms")?;
    let grip = hold.apply(&mut pose, grip, grip + ahead * 0.33 + Vec3::new(0.03, -0.02, 0.0));

    // Turn him to the game's front, soles on the ground.
    let turned = Affine3A::from_rotation_y(std::f32::consts::PI);
    let low = model.posed_surfaces(&mut Scene::default(), &pose, turned).iter().flat_map(|s| &s.1).fold(f32::MAX, |y, v| y.min(v.pos[1]));
    let stand = Affine3A::from_translation(Vec3::Y * -low) * turned;

    let joint = |name: &str| model.joint_position(name, &pose).map(|p| stand.transform_point3(p)).ok_or(format!("no {name}"));
    let (hips, spine, neck, head) = (joint("Hips")?, joint("Spine2")?, joint("Neck")?, joint("Head")?);
    let up = (neck - hips).normalize_or(Vec3::Y);
    let seg = |start, end, radius, parent, anchor| Segment { start, end, radius, parent, anchor };
    let mut segments = vec![seg(hips - up * 0.09, hips + up * 0.09, 0.14, None, hips), seg(hips, spine + up * 0.04, 0.16, Some(0), hips), seg(neck, head + up * 0.16, 0.105, Some(1), neck)];
    for (i, side) in ["Left", "Right"].into_iter().enumerate() {
        let [a, b, c] = [joint(&format!("{side}Arm"))?, joint(&format!("{side}ForeArm"))?, joint(&format!("{side}Hand"))?];
        segments.push(seg(a, b, 0.065, Some(1), a));
        segments.push(seg(b, c, 0.055, Some(3 + i * 2), b));
    }
    for (i, side) in ["Left", "Right"].into_iter().enumerate() {
        let [a, b, c] = [joint(&format!("{side}UpLeg"))?, joint(&format!("{side}Leg"))?, joint(&format!("{side}Foot"))?];
        segments.push(seg(a, b, 0.09, Some(0), a));
        segments.push(seg(b, c, 0.075, Some(7 + i * 2), b));
    }
    let turn = Quat::from_mat3a(&turned.matrix3);
    let mut bones = [Quat::IDENTITY; SEGMENTS];
    for (bone, name) in bones.iter_mut().zip(["Hips", "Spine2", "Head", "LeftArm", "LeftForeArm", "RightArm", "RightForeArm", "LeftUpLeg", "LeftLeg", "RightUpLeg", "RightLeg"]) {
        let j = model.joints().position(|(n, _)| n.rsplit([':', '_']).next() == Some(name)).ok_or(format!("no {name}"))?;
        *bone = (turn * pose[j].to_scale_rotation_translation().1).normalize();
    }

    // His gear, over head and chest and in his hands.
    let crown = segments[2].end;
    let gear = [helmet(crown, k), vest(spine, up), rifle(stand.transform_point3(grip), stand.transform_vector3(ahead))];
    let cut_up = |model: &Character| -> Result<Vec<(ClusterMesh, Vec3)>, String> {
        let (body, face) = model.cut(&pose, stand);
        let mut pieces = Vec::new();
        for (n, (at, mesh, middle, _)) in body.into_iter().chain(face.into_iter().map(|(n, m, c, h)| (11 + n, m, c, h))).enumerate() {
            if n != at { return Err(format!("piece {n} of his body is missing")); }
            pieces.push((mesh, middle));
        }
        if pieces.len() == HELMET { Ok(pieces) } else { Err(format!("cut into {} pieces", pieces.len())) }
    };
    let mut pieces = cut_up(&model)?;
    let mut surfaces = model.posed_surfaces(&mut Scene::default(), &pose, stand);
    for (number, s) in surfaces.iter_mut().enumerate() { s.0 = number as u32; }
    let parts: Vec<Part> = surfaces.iter().filter(|s| !s.2.is_empty()).map(|(m, v, i, _)| Part { vertices: v, indices: i, material: *m }).chain(gear.iter().flatten().map(Primitive::part)).collect();
    let whole = ClusterMesh::build(&parts);
    // The eye has all it needs of him: thin him out for the warm pieces.
    model.simplify(0.4, 0.03);
    let mut warm: Vec<ClusterMesh> = cut_up(&model)?.into_iter().zip(&pieces).map(|((mesh, middle), p)| moved(mesh, middle - p.1)).collect();
    for mut prims in gear {
        let (lo, hi) = prims.iter().flat_map(|p| &p.vertices).fold((Vec3::MAX, Vec3::MIN), |(lo, hi), v| (lo.min(v.pos.into()), hi.max(v.pos.into())));
        let middle = (lo + hi) * 0.5;
        for v in prims.iter_mut().flat_map(|p| &mut p.vertices) { v.pos = (Vec3::from(v.pos) - middle).to_array(); }
        let mesh = ClusterMesh::build(&prims.iter().map(Primitive::part).collect::<Vec<_>>());
        warm.push(copy(&mesh));
        pieces.push((mesh, middle));
    }
    Ok(Man { model, whole, pieces, warm, segments, bones })
}

fn helmet(crown: Vec3, k: usize) -> Vec<Primitive> {
    let c = crown + Vec3::new(0.0, -0.115, 0.0);
    vec![lathe(GEAR, &[(0.128, 0.0), (0.136, 0.012), (0.132, 0.06), (0.112, 0.105), (0.066, 0.138), (0.0, 0.148)], 20, at(c)),
        rbox(GEAR + 1, at(c + Vec3::new(0.0, 0.035, -0.125)), Vec3::new(0.18, 0.045, 0.03), 0.01, if k == 1 { 2 } else { 1 })]
}

fn vest(spine: Vec3, up: Vec3) -> Vec<Primitive> {
    let c = spine + up * 0.01;
    let mut out = vec![rbox(GEAR + 1, at(c), Vec3::new(0.38, 0.40, 0.29), 0.07, 3)];
    for s in [-0.115f32, 0.0, 0.115] { out.push(rbox(GEAR, at(c + Vec3::new(s, -0.10, -0.155)), Vec3::new(0.095, 0.15, 0.05), 0.015, 1)); }
    out.push(rbox(GEAR, at(c + Vec3::new(0.0, 0.02, 0.19)), Vec3::new(0.27, 0.33, 0.14), 0.05, 2));
    out
}

fn rifle(grip: Vec3, dir: Vec3) -> Vec<Primitive> {
    let across = dir.cross(Vec3::Y).normalize_or(Vec3::X);
    let turned = |o: Vec3| Affine3A::from_rotation_translation(Quat::from_rotation_arc(Vec3::NEG_Z, dir), grip + dir * o.z + across.cross(dir) * o.y);
    let v = Vec3::new;
    vec![rod(GEAR + 2, grip + dir * 0.10 + Vec3::Y * 0.05, grip + dir * 0.62 + Vec3::Y * 0.05, 0.013),
        rbox(GEAR + 2, turned(v(0.0, 0.045, 0.06)), v(0.045, 0.075, 0.40), 0.012, 1), rbox(GEAR + 2, turned(v(0.0, 0.03, -0.24)), v(0.038, 0.10, 0.22), 0.012, 1),
        rbox(GEAR + 2, turned(v(0.0, -0.06, 0.12)), v(0.028, 0.16, 0.06), 0.008, 1), rbox(GEAR + 2, turned(v(0.0, 0.105, 0.05)), v(0.03, 0.035, 0.13), 0.01, 1)]
}

/// Scene meshes of one man, as an eye and as a thermal sight sees them.
#[derive(Clone)]
pub struct Meshes { pub whole: [usize; 2], pub pieces: Vec<[usize; 1 + HEAT]> }

/// Blood on the ground: cold, and warm in each step.
pub type Stain = [usize; 1 + HEAT];

pub fn add(scene: &mut Scene, coat: i32, cloth: i32) -> (Vec<Meshes>, Stain) {
    let mut plain = |tint: [f32; 3], layer: i32, roughness: f32| scene.add_material(Material { tint, layer, roughness, flags: 0, scale: 1.0, metal: 0.0 });
    let flesh = plain([0.15, 0.009, 0.006], -1, 0.6);
    let blood = plain([0.075, 0.004, 0.003], -1, 0.35);
    let gear = [plain([0.10, 0.11, 0.065], coat, 0.85), plain([0.13, 0.115, 0.07], cloth, 0.95), plain([0.022, 0.022, 0.024], -1, 0.5)];
    // Clothes keep some of the heat in; faces, hands and open flesh do not.
    let mut warm = |nits: f32| scene.add_material(Material { tint: [1.0; 3], layer: -1, roughness: nits, flags: EMISSIVE, scale: 1.0, metal: 0.0 });
    let steps = [1.0f32, 0.62, 0.42, 0.32];
    let bare: [u32; HEAT] = steps.map(|s| warm(24_000.0 * s));
    let dressed: [u32; HEAT] = steps.map(|s| warm(13_000.0 * s));
    let steel = warm(5_000.0);
    let all = men().iter().map(|man| {
        let own = man.model.surface_materials(scene);
        let day = |m: u32| match m { cut::CAP => flesh, m if m >= GEAR => gear[(m - GEAR) as usize], m => own[m as usize] };
        let hot = |m: u32, step: usize| match m { cut::CAP => bare[step], m if m == GEAR + 2 => steel, _ => dressed[step] };
        let mut add = |mesh: &ClusterMesh, f: &dyn Fn(u32) -> u32| scene.add_mesh(&copy(mesh).with_materials(f));
        Meshes { whole: [add(&man.whole, &day), add(&man.whole, &|m| hot(m, 0))],
            pieces: man.pieces.iter().zip(&man.warm).map(|((mesh, _), warm)| std::array::from_fn(|n| if n == 0 { add(mesh, &day) } else { add(warm, &|m| hot(m, n - 1)) })).collect() }
    }).collect();
    let stain = std::array::from_fn(|n| { let p = splash(if n == 0 { blood } else { bare[n - 1] }); scene.add_mesh(&p.mesh()) });
    (all, stain)
}

/// The mesh shifted: a warm piece is drawn where the other one is.
fn moved(mut m: ClusterMesh, by: Vec3) -> ClusterMesh {
    let shift = |s: &mut [f32]| for (v, d) in s.iter_mut().zip(by.to_array()) { *v += d; };
    m.vertices.iter_mut().for_each(|v| shift(&mut v.pos));
    m.clusters.iter_mut().for_each(|c| [&mut c.cull, &mut c.parent, &mut c.own].into_iter().for_each(|s| shift(s)));
    shift(&mut m.sphere);
    m
}

fn copy(m: &ClusterMesh) -> ClusterMesh {
    ClusterMesh { vertices: m.vertices.clone(), cluster_verts: m.cluster_verts.clone(), tris: m.tris.clone(), clusters: m.clusters.clone(), sphere: m.sphere, levels: m.levels }
}

/// Spilt blood about a metre round: a pool with arms, and drops beyond it.
fn splash(material: u32) -> Primitive {
    let mut p = Primitive { material, ..Default::default() };
    let mut blot = |c: Vec3, n: u32, radius: &dyn Fn(f32) -> f32| {
        let base = p.vertices.len() as u32;
        let vertex = |pos: Vec3| Vertex { pos: pos.to_array(), normal: [0.0, 1.0, 0.0], uv: [0.0; 2] };
        p.vertices.push(vertex(c));
        for i in 0..n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            p.vertices.push(vertex(c + Vec3::new(a.cos(), 0.0, a.sin()) * radius(a)));
            p.indices.extend([base, base + (i + 1) % n + 1, base + i + 1]);
        }
    };
    blot(Vec3::ZERO, 48, &|a| 0.52 + 0.10 * (a * 3.0).sin() + 0.16 * (a * 7.0 + 1.0).sin().max(0.0).powi(3) * 2.0 + 0.05 * (a * 13.0).cos());
    for k in 0..14 {
        let (a, r) = (k as f32 * 2.4, 0.85 + 0.55 * ((k * 7 % 11) as f32 / 11.0));
        let size = 0.035 + 0.06 * ((k * 5 % 9) as f32 / 9.0);
        blot(Vec3::new(a.cos() * r, 0.0, a.sin() * r), 9, &|b| size * (1.0 + 0.7 * (b - a).cos().max(0.0).powi(4)));
    }
    p
}

/// A piece on its own.
#[derive(Clone, Copy, Debug)]
struct Loose { pos: Vec3, prev: Vec3, vel: Vec3, rot: Quat, prev_rot: Quat, axis: Vec3, spin: f32 }

struct Corpse {
    man: usize,
    /// Where he stood.
    stood: Affine3A,
    rig: Option<(Ragdoll, Static)>,
    /// How far each segment moved since, last tick and this one.
    moved: [[Mat4; 2]; SEGMENTS],
    loose: [Option<Loose>; PIECES],
    age: f32,
    /// The middle of the blood, the ground's slope there, and how wide.
    stain: (Vec3, Vec3, f32),
}

/// Those who went down, by target.
#[derive(Default)]
pub struct Bodies { corpses: Vec<Option<Corpse>>, phys: Option<Physics>, seed: u32, next: u32 }

/// Which of the men target `k` is.
pub fn who(k: usize) -> usize { k % MEN }

/// The ground's height under `p` and which way is up from it.
fn lie(p: Vec3, ground: &impl Fn(f32, f32) -> f32) -> (Vec3, Vec3) {
    let h = |x: f32, z: f32| ground(p.x + x, p.z + z);
    (Vec3::new(p.x, h(0.0, 0.0), p.z), Vec3::new(h(-0.6, 0.0) - h(0.6, 0.0), 1.2, h(0.0, -0.6) - h(0.0, 0.6)).normalize_or(Vec3::Y))
}

impl Bodies {
    pub fn new(count: usize) -> Self { Self { corpses: (0..count).map(|_| None).collect(), phys: None, seed: 0x51f1_5eed, next: 0 } }

    fn random(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    /// Target `k`, who stood there until now, is hit by a burst at `from`,
    /// `force` 0 (its edge) to 1 (on him) and more. Gives how much blood flies.
    pub fn fell(&mut self, k: usize, t: &Target, from: Vec3, force: f32, ground: impl Fn(f32, f32) -> f32) -> f32 {
        if self.corpses.get(k).is_none_or(Option::is_some) { return 0.0; }
        let stood = Affine3A::from_rotation_translation(Quat::from_rotation_y(-t.heading), t.pos);
        let away = ((t.centre() - from) * Vec3::new(1.0, 0.0, 1.0)).normalize_or(stood.transform_vector3(Vec3::Z));
        let (at, up) = lie(t.pos + away * if force > MAIMS { 0.5 } else { 0.0 }, &ground);
        self.corpses[k] = Some(Corpse { man: who(k), stood, rig: None, moved: [[Mat4::IDENTITY; 2]; SEGMENTS], loose: [None; PIECES], age: 0.0,
            stain: (at, up, if force >= BURSTS { 1.7 } else if force > MAIMS { 1.1 } else { 0.7 }) });
        if force >= BURSTS { self.tear(k, from, 5.5 + 3.5 * force.min(1.5), 0..PIECES); return 1.0; }
        let speed = 2.0 + 9.0 * force;
        let r: [f32; 4] = std::array::from_fn(|_| self.random());
        let push = (away + Vec3::new(r[0], 0.0, r[1]) * 0.25) * speed + Vec3::Y * (0.6 + 6.5 * force);
        // Blown off his feet: his legs go first, he turns over the way he flies.
        let spin = away.cross(Vec3::Y) * -(1.2 + 6.0 * force) + Vec3::Y * r[2] * 2.5;
        self.hang(k, push, spin, (at, up));
        self.tear(k, from, 3.0 + 4.0 * force, RIFLE..RIFLE + 1);
        if force > 0.25 { self.tear(k, from, 3.0 + 4.0 * force, HELMET..HELMET + 1); }
        if force > MAIMS {
            // The nearest arm or leg goes, now and then a second one.
            let man = &men()[who(k)];
            let mut limbs = [3usize, 5, 7, 9].map(|l| (stood.transform_point3(man.pieces[l].1).distance(from), l));
            limbs.sort_by(|a, b| a.0.total_cmp(&b.0));
            let lost = 1 + usize::from(r[3] > 0.3);
            for (_, l) in limbs.into_iter().take(lost) { self.tear(k, from, 5.0 + 3.0 * force, l..l + 2); }
            return 0.7;
        }
        0.25 + force * 0.5
    }

    /// Let him go limp, moving at `push`.
    fn hang(&mut self, k: usize, push: Vec3, spin: Vec3, (at, up): (Vec3, Vec3)) {
        let phys = self.phys.get_or_insert_with(|| Physics::new(Vec3::Y * -9.81, TICK_HZ));
        let Some(c) = &mut self.corpses[k] else { return };
        let man = &men()[c.man];
        let bit = 1u32 << (self.next % 31);
        self.next += 1;
        let turn = Quat::from_mat3a(&c.stood.matrix3);
        let to = |p: Vec3| c.stood.transform_point3(p);
        let segments: Vec<Segment> = man.segments.iter().map(|s| Segment { start: to(s.start), end: to(s.end), anchor: to(s.anchor), ..*s }).collect();
        let Ok(rig) = Ragdoll::spawn(phys, &segments, push, spin, bit) else { return };
        let frames: Vec<Quat> = (0..SEGMENTS).map(|i| (phys.pose(rig.body(i)).map_or(Quat::IDENTITY, |p| p.1).inverse() * turn * man.bones[i]).normalize()).collect();
        for i in 1..SEGMENTS {
            // Limits only make him look right: without one he still falls.
            let _ = rig.set_angular_profile_with_brace(phys, i, frames[segments[i].parent.unwrap_or(0)], frames[i], human::profile(i), Some(human::fall(i)));
        }
        let slope = phys.add_slope_for(at, up, bit);
        c.rig = Some((rig, slope));
    }

    /// Throw these pieces off him, away from `from` at about `speed`.
    fn tear(&mut self, k: usize, from: Vec3, speed: f32, pieces: std::ops::Range<usize>) {
        for i in pieces {
            let r: [f32; 7] = std::array::from_fn(|_| self.random());
            let Some(c) = &mut self.corpses[k] else { return };
            if c.loose[i].is_some() { continue; }
            let (_, rot, pos) = c.piece(i, 1.0).to_scale_rotation_translation();
            let out = ((pos - from) * Vec3::new(1.0, 0.5, 1.0)).normalize_or(Vec3::Y);
            let vel = (out * (0.75 + 0.45 * r[0]) + Vec3::new(r[1], 0.0, r[2]) * 0.4 + Vec3::Y * (0.55 + 0.45 * r[3])) * speed;
            c.loose[i] = Some(Loose { pos, prev: pos, vel, rot, prev_rot: rot, axis: Vec3::new(r[4], r[5], r[6]).normalize_or(Vec3::X), spin: speed * (0.9 + 0.8 * r[1]) });
        }
    }

    /// A burst among those who are down already: gives where blood flies again.
    pub fn stir(&mut self, from: Vec3, reach: f32) -> Vec<Vec3> {
        let mut hit = Vec::new();
        for k in 0..self.corpses.len() {
            let Some(c) = &self.corpses[k] else { continue };
            // Not by the shell that felled him, and once in pieces, enough.
            if c.age < 0.2 || c.loose[0].is_some() { continue; }
            let middle: Vec3 = c.piece(0, 1.0).translation.into();
            let near = middle.distance(from) / reach;
            if near < 0.35 {
                self.tear(k, from - Vec3::Y * 0.3, 6.5, 0..PIECES);
                hit.push(middle);
            } else if near < 1.0 && let (Some((rig, _)), Some(phys)) = (&self.corpses[k].as_ref().unwrap().rig, &mut self.phys) {
                let push = ((middle - from).normalize_or(Vec3::Y) + Vec3::Y * 0.5) * 4.0 * (1.0 - near);
                for s in 0..SEGMENTS { rig.impulse_at(phys, s, middle, push); }
            }
        }
        hit
    }

    /// One tick; `ground(x, z)` is its height.
    pub fn tick(&mut self, ground: &impl Fn(f32, f32) -> f32) {
        let dt = 1.0 / TICK_HZ;
        let mut any = false;
        if let Some(phys) = &mut self.phys {
            for c in self.corpses.iter().flatten() {
                let Some((_, slope)) = &c.rig else { continue };
                any = true;
                let (at, up) = lie(c.piece(0, 1.0).translation.into(), ground);
                phys.move_slope(*slope, at, up);
            }
            if any { phys.step(); }
        }
        for c in self.corpses.iter_mut().flatten() {
            c.age += dt;
            let man = &men()[c.man];
            for m in &mut c.moved { m[0] = m[1]; }
            if let (Some((rig, slope)), Some(phys)) = (&mut c.rig, &mut self.phys) {
                rig.update(phys);
                for (s, m) in c.moved.iter_mut().enumerate() { m[1] = rig.delta(s, 1.0); }
                if c.age > SETTLES || c.loose[0].is_some() {
                    rig.remove(phys);
                    phys.remove_static(*slope);
                    c.rig = None;
                }
            }
            for (i, l) in c.loose.iter_mut().enumerate().filter_map(|(i, l)| l.as_mut().map(|l| (i, l))) {
                (l.prev, l.prev_rot) = (l.pos, l.rot);
                if l.vel == Vec3::ZERO { continue; }
                l.vel.y -= 9.81 * dt;
                l.vel *= 1.0 - 0.25 * dt;
                l.pos += l.vel * dt;
                l.rot = (Quat::from_axis_angle(l.axis, l.spin * dt) * l.rot).normalize();
                let floor = ground(l.pos.x, l.pos.z) + man.pieces[i].0.sphere[3].min(0.09);
                if l.pos.y < floor {
                    l.pos.y = floor;
                    // It hardly bounces: a thud, a slide, and it lies.
                    l.vel = if l.vel.length() < 1.2 { Vec3::ZERO } else { l.vel * Vec3::new(0.5, -0.14, 0.5) };
                    l.spin *= 0.4;
                }
            }
        }
    }

    pub fn down(&self, k: usize) -> bool { self.corpses.get(k).is_some_and(Option::is_some) }

    /// Where piece `i` of target `k` lies and how far it has cooled
    /// ([`HEAT`]: as cold as the ground).
    pub fn piece(&self, k: usize, i: usize, alpha: f32) -> Option<(Affine3A, usize)> {
        let c = self.corpses.get(k)?.as_ref()?;
        // What hangs together keeps warm for longer.
        let age = if c.loose[i].is_some() { c.age } else { c.age * 0.5 };
        Some((c.piece(i, alpha), step(age, &COOLS)))
    }

    /// The blood under target `k`, and how far it has cooled.
    pub fn stain(&self, k: usize) -> Option<(Affine3A, usize)> {
        let c = self.corpses.get(k)?.as_ref()?;
        let (at, up, wide) = c.stain;
        // It spreads, first at once and then slowly.
        let wide = wide * (0.35 + 0.45 * (c.age * 6.0).min(1.0) + 0.20 * (c.age / 6.0).min(1.0));
        let turn = Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(k as f32 * 2.1);
        Some((Affine3A::from_scale_rotation_translation(Vec3::new(wide, 1.0, wide), turn, at + up * 0.045), step(c.age, &DRIES)))
    }
}

fn step(age: f32, steps: &[f32; HEAT]) -> usize { steps.iter().position(|s| age < *s).unwrap_or(HEAT) }

impl Corpse {
    fn piece(&self, i: usize, alpha: f32) -> Affine3A {
        if let Some(l) = &self.loose[i] { return Affine3A::from_rotation_translation(l.prev_rot.slerp(l.rot, alpha), l.prev.lerp(l.pos, alpha)); }
        let [a, b] = self.moved[segment_of(i)].map(|m| Affine3A::from_mat4(m) * self.stood * Affine3A::from_translation(men()[self.man].pieces[i].1));
        let ((_, qa, pa), (_, qb, pb)) = (a.to_scale_rotation_translation(), b.to_scale_rotation_translation());
        Affine3A::from_rotation_translation(qa.slerp(qb, alpha), pa.lerp(pb, alpha))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rotorwash::mission::TargetKind;

    fn hit(force: f32) -> (Bodies, Target) {
        let t = Target::new(TargetKind::Man, Vec3::new(20.0, 5.0, -8.0), 0.6);
        let mut b = Bodies::new(1);
        b.fell(0, &t, t.pos + Vec3::new(1.5, 0.2, 0.0), force, |_, _| 5.0);
        (b, t)
    }

    /// Whatever hits him, he lies on the ground in the end, near where he
    /// stood, and still.
    #[test]
    fn a_man_goes_down_and_lies_still() {
        for force in [0.05, 0.4, 0.6, 1.1] {
            let (mut b, t) = hit(force);
            for _ in 0..(12.0 * TICK_HZ) as usize { b.tick(&|_, _| 5.0); }
            let apart = b.corpses[0].as_ref().unwrap().loose.iter().flatten().count();
            assert!(if force > BURSTS { apart == PIECES } else if force > MAIMS { (4..=6).contains(&apart) } else { apart <= 2 }, "force {force}: {apart} pieces off");
            for i in 0..PIECES {
                let (xf, _) = b.piece(0, i, 1.0).unwrap();
                let p = Vec3::from(xf.translation);
                assert!((4.95..5.75).contains(&p.y), "force {force}: piece {i} at height {}", p.y - 5.0);
                assert!(p.distance(t.pos) < 22.0, "force {force}: piece {i} {} m off", p.distance(t.pos));
                assert_eq!(xf, b.piece(0, i, 0.0).unwrap().0, "force {force}: piece {i} still moves");
            }
        }
    }

    #[test]
    fn he_falls_from_the_pose_he_stood_in_and_away_from_the_burst() {
        let (b, t) = hit(0.4);
        let c = b.corpses[0].as_ref().unwrap();
        for (i, (_, middle)) in men()[0].pieces.iter().enumerate() {
            assert!(Vec3::from(c.piece(i, 1.0).translation).distance(c.stood.transform_point3(*middle)) < 1e-3, "piece {i} jumps");
        }
        let (mut b, _) = hit(0.4);
        for _ in 0..240 { b.tick(&|_, _| 5.0); }
        assert!(b.piece(0, 0, 1.0).unwrap().0.translation.x < t.pos.x - 0.5);
    }

    #[test]
    fn blood_cools_before_the_body_does() {
        let (mut b, _) = hit(1.0);
        assert_eq!((b.piece(0, 0, 1.0).unwrap().1, b.stain(0).unwrap().1), (0, 0));
        for _ in 0..(40.0 * TICK_HZ) as usize { b.tick(&|_, _| 5.0); }
        assert_eq!((b.piece(0, 0, 1.0).unwrap().1, b.stain(0).unwrap().1), (2, HEAT));
    }
}
