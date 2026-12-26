//! The men on foot: Warp Humans in fatigues with helmet, vest and rifle, and
//! what a shell does to them. Each body is cut into pieces once, at loading.
//! Knocked over or thrown, the pieces hang together as a ragdoll; a shell that
//! bursts on someone tears them apart, and one close by takes a limb. A
//! thermal sight sees everything warm at first, cooling to the ground's own.
//! Looks only; the simulation knows who stands and nothing of this.
use crate::posture::{leg, palm, Act, Frame, Hands, CROUCH};
use crate::kit::{at, bar, curve, lathe, loft, rbox, ring, rod, tube, turned};
use assets::skinned::{cut, Beard, Character, Riding, Tailoring};
use body::reach::TwoHandHold;
use glam::{Affine3A, Mat4, Quat, Vec3};
use physics::ragdoll::{human, Ragdoll, Segment};
use physics::{Physics, Static};
use render::cluster::{ClusterMesh, Part};
use render::primitives::Primitive;
use render::scene::{Material, EMISSIVE};
use render::skinning::Influence;
use render::Scene;
use rotorwash::mission::{Target, TargetKind};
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
/// Seconds a body is left to fall and roll at most before it lies for good.
const SETTLES: f32 = 9.0;
/// What moves less than this (m, rad) in this long, s, lies for good. By
/// place and not by speed: a hand on the ground trembles and goes nowhere.
const STILL: (f32, f32, f32) = (0.015, 0.05, 0.5);
/// This violent and nothing hangs together; and enough to lose a limb.
const BURSTS: f32 = 0.72;
const MAIMS: f32 = 0.45;
/// From this near they have heard the aircraft and aim at it, metres.
const WARY: f32 = 650.0;
/// Different splashes of blood.
pub const SPLASHES: usize = 3;
/// Who of them stands at the gun on a pick-up, and who with a rocket launcher.
const GUNNER: usize = 0;
const ROCKETS: usize = 2;
/// Different men, and after them different people of the town.
pub const MEN: usize = 3;
const FOLK: usize = 3;
/// How many of the town's people can lie there as bodies of their own at once.
pub const CIVILIANS: usize = 24;
/// The colours of the people's shirts, sRGB: a body wears the one it had on its feet.
pub const SHIRTS: [[f32; 3]; 8] = [[0.62, 0.13, 0.11], [0.15, 0.27, 0.47], [0.76, 0.73, 0.66], [0.20, 0.36, 0.23], [0.74, 0.54, 0.18], [0.18, 0.18, 0.20], [0.46, 0.22, 0.42], [0.42, 0.57, 0.66]];

/// One of the men as built: his meshes (materials still numbers), and where
/// his joints are, feet on the origin, his front towards -Z.
struct Man {
    model: Character,
    /// Him alive, for one of the enemy: the town's people walk as Warp Humans.
    living: Option<Living>,
    /// From the model's space to the game's: soles on the ground, front to -Z.
    stand: Affine3A,
    pieces: Vec<(ClusterMesh, Vec3)>,
    /// The same pieces for a thermal sight, which sees an even glow: far
    /// fewer vertices, because each step of cooling is a mesh of its own.
    warm: Vec<ClusterMesh>,
    segments: Vec<Segment>,
    /// How each segment's bone is turned in the pose he stands in.
    bones: [Quat; SEGMENTS],
}

/// A living man under one skin.
struct Living {
    frame: Frame,
    /// His body and gear as modelled, and what moves each vertex.
    parts: Vec<Primitive>,
    influences: Vec<Influence>,
    /// The joint of each segment, and the skin matrices of the pose his pieces were cut in.
    joints: [usize; SEGMENTS],
    cut: Vec<Mat4>,
}

/// How far each segment, and last his rifle, is from the pose he was cut in.
type Stance = [Affine3A; SEGMENTS + 1];

impl Living {
    fn mesh(&self) -> (ClusterMesh, &[Influence]) {
        let parts: Vec<Part> = self.parts.iter().map(Primitive::part).collect();
        let mesh = ClusterMesh::build_fixed_levels(&parts, [0.0, 1.0, 0.1, 1.35], &[0.004, 0.011, 0.03, 0.08]);
        (mesh, &self.influences)
    }
}

/// What the man on target `kind` has in his hands.
fn hands(man: &Man, kind: TargetKind) -> Hands {
    let on = |p: [Vec3; 2], below| Hands::Fixed(p.map(|p| man.stand.inverse().transform_point3(p)), below);
    match kind {
        TargetKind::Rocket => on([Vec3::new(0.15, 1.47, -0.30), Vec3::new(0.10, 1.50, -0.56)], true),
        TargetKind::Pickup => on([Vec3::new(0.075, 1.22, -0.37), Vec3::new(-0.075, 1.22, -0.37)], false),
        TargetKind::Aa => on([Vec3::new(0.10, 1.21, -0.38), Vec3::new(-0.10, 1.21, -0.38)], false),
        TargetKind::Man | TargetKind::Truck | TargetKind::Car | TargetKind::Guard | TargetKind::Armour => Hands::Rifle,
    }
}

/// Somebody stands at a gun on it.
pub fn manned(kind: TargetKind) -> bool { matches!(kind, TargetKind::Pickup | TargetKind::Rocket | TargetKind::Aa) }

/// The joint each segment of the ragdoll moves with.
const BONES: [&str; SEGMENTS] = ["Hips", "Spine2", "Head", "LeftArm", "LeftForeArm", "RightArm", "RightForeArm", "LeftUpLeg", "LeftLeg", "RightUpLeg", "RightLeg"];

/// Material numbers past his own surfaces: cuts, then his gear.
const GEAR: u32 = 1000;

fn men() -> &'static [Man] {
    static ALL: OnceLock<Vec<Man>> = OnceLock::new();
    ALL.get_or_init(|| (0..MEN + FOLK).map(|k| build(k).unwrap_or_else(|e| panic!("soldier {k}: {e}"))).collect())
}

/// The segment a piece belongs to.
fn segment_of(piece: usize) -> usize {
    match piece { 0 => 0, 1 | 2 | VEST => 1, 11..=13 | HELMET => 2, RIFLE => 6, k => k }
}

fn build(k: usize) -> Result<Man, String> {
    use render::humans::{Constraints, Fabric, Fit, Garment, Instance, Top};
    let rig = Character::animation_rig_from_bytes(include_bytes!("../../../../engine/assets/humans/rig/player-rig.json"), include_bytes!("../../../../engine/assets/humans/rig/player.anim.bin"))?;
    // Somebody of the town has clothes of their own and nothing in their hands.
    let armed = k < MEN;
    let (n, k) = (k, k % MEN);
    let cloth = if armed { DYES[k] } else { SHIRTS[k] };
    let person = Instance::person([73, 211, 508, 1021, 77, 340][n], Vec3::ZERO, 0.0, &Constraints { height_m: Some([1.80, 1.74, 1.86, 1.76, 1.67, 1.71][n]), shirt: Some(cloth) })
        .with_garment(Garment { top: if n == 4 { Top::TShirt } else { Top::Pullover }, fit: if armed { Fit::Loose } else { Fit::Regular }, fabric: Fabric::Cotton });
    // Gloves, knee pads and boots over fatigues.
    let kit = Riding { gloves: [0.17, 0.16, 0.13], sleeves: cloth, trousers: cloth, pads: [0.20, 0.19, 0.15], shoes: [[0.24, 0.17, 0.11], [0.36, 0.27, 0.17], [0.13, 0.12, 0.10]][k] };
    let style = if armed { Tailoring { riding: Some(kit), helmet: true, shades: (k == 1).then_some([0.03; 3]), beard: Some([Beard::Full, Beard::Stubble, Beard::Full][k]), ..Default::default() } } else { Tailoring::default() };
    let mut model = rig.warp_human_styled(&person, None, Some([27.0, 38.0, 31.0, 34.0, 25.0, 52.0][n]), true, false, Some(&style))?;
    model.simplify(0.25, 0.006);

    // He stands with one foot ahead and his knees bent, the rifle to his shoulder.
    let mut pose = vec![Mat4::IDENTITY; model.joint_count];
    let stance = [Vec3::new(0.03, 0.0, [0.17, -0.13, 0.20][k]), Vec3::new(-0.04, 0.0, [-0.15, 0.15, -0.09][k])];
    for (side, off) in ["Left", "Right"].into_iter().zip(stance) {
        let leg = leg(&model, side).ok_or("no legs")?;
        let foot = model.joint_position(&format!("{side}Foot"), &pose).ok_or("no foot")?;
        leg.bend(&mut pose, foot + off + Vec3::Y * CROUCH, Vec3::Z);
    }
    let chest = model.joint_position("Neck", &pose).ok_or("no neck")?;
    let ahead = Vec3::new(0.05, -0.04, 1.0).normalize();
    let hold = TwoHandHold::bind(model.joints()).ok_or("no arms")?;
    // The stock in his right shoulder, his cheek nearly on it.
    let grip = {
        let right = chest + Vec3::new(-0.115, -0.13 - 0.02 * k as f32, 0.20);
        if !armed { hold.apply(&mut pose, chest + Vec3::new(-0.27, -0.50, 0.10), chest + Vec3::new(0.27, -0.46, 0.16)) } else {
        // The other hand holds the guard from below.
        hold.apply(&mut pose, right, right + ahead * 0.275 + Vec3::new(0.012, -0.012, 0.0))
        }
    };
    let along = Quat::from_rotation_arc(Vec3::Z, ahead);
    if armed { hold.orient_primary(&mut pose, along * palm(false)); }
    if armed { hold.orient_support(&mut pose, along * Quat::from_rotation_z(-1.35) * palm(true)); }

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
    for (bone, name) in bones.iter_mut().zip(BONES) {
        let j = model.joints().position(|(n, _)| n.rsplit([':', '_']).next() == Some(name)).ok_or(format!("no {name}"))?;
        *bone = (turn * pose[j].to_scale_rotation_translation().1).normalize();
    }

    // His gear, cut to his own head and chest, and in his hands.
    let of: Vec<usize> = model.joints().map(|(name, _)| cut::segment(name)).collect();
    let posed = model.posed_surfaces(&mut Scene::default(), &pose, stand);
    let part = |segment: usize| -> Vec<Vec3> { posed.iter().flat_map(|(_, v, _, joints)| v.iter().zip(joints)).filter(|(_, j)| of[**j] == segment).map(|(v, _)| v.pos.into()).collect() };
    let gear = if !armed { Default::default() } else { [helmet(&part(2), k), vest(&part(1), hips.y, neck, k), rifle(stand.transform_point3(grip), stand.transform_vector3(ahead))] };
    let cut_up = |model: &Character| -> Result<Vec<(ClusterMesh, Vec3)>, String> {
        let (body, face) = model.cut(&pose, stand);
        let mut pieces = Vec::new();
        for (n, (at, mesh, middle, _)) in body.into_iter().chain(face.into_iter().map(|(n, m, c, h)| (11 + n, m, c, h))).enumerate() {
            if n != at { return Err(format!("piece {n} of his body is missing")); }
            pieces.push((mesh, middle));
        }
        if pieces.len() == HELMET { Ok(pieces) } else { Err(format!("cut into {} pieces", pieces.len())) }
    };
    let living = if !armed { None } else {
        let frame = Frame::new(&model, stance, grip, ahead).ok_or("no frame")?;
        let mut parts = Vec::new();
        let mut influences = Vec::new();
        for (number, (vertices, indices, skin)) in model.bound_surfaces().enumerate() {
            parts.push(Primitive { material: number as u32, vertices: vertices.to_vec(), indices: indices.to_vec() });
            influences.extend_from_slice(skin);
        }
        let find = |joint: &str| model.joints().position(|(n, _)| n.rsplit([':', '_']).next() == Some(joint)).ok_or(format!("no {joint}"));
        for (n, joint) in [find("Head")?, find("Spine2")?, model.joint_count].into_iter().enumerate() {
            // Back to where the joint has it before anything moves.
            let bind = (Affine3A::from_mat4(pose.get(joint).copied().unwrap_or_default()).inverse()) * stand.inverse();
            for p in &gear[n] {
                let p = &plain(p);
                let vertices: Vec<_> = p.vertices.iter().map(|v| render::cluster::Vertex { pos: bind.transform_point3(v.pos.into()).to_array(), normal: bind.transform_vector3(v.normal.into()).normalize_or(Vec3::Y).to_array(), uv: v.uv }).collect();
                influences.extend(vertices.iter().map(|_| Influence { joints: [joint as u32; 8], weights: [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] }));
                parts.push(Primitive { material: p.material, vertices, indices: p.indices.clone() });
            }
        }
        let mut joints = [0; SEGMENTS];
        for (j, name) in joints.iter_mut().zip(BONES) { *j = find(name)?; }
        let mut cut = pose.clone();
        cut.push(Mat4::IDENTITY);
        Some(Living { frame, parts, influences, joints, cut })
    };
    // In pieces he lies still, and further off; and the eye has all it needs
    // of him: thin him out further for the warm ones.
    model.simplify(0.6, 0.008);
    let mut pieces = cut_up(&model)?;
    model.simplify(0.5, 0.012);
    model.simplify(0.4, 0.03);
    let mut warm: Vec<ClusterMesh> = cut_up(&model)?.into_iter().zip(&pieces).map(|((mesh, middle), p)| moved(mesh, middle - p.1)).collect();
    for mut prims in gear.into_iter().filter(|g| !g.is_empty()) {
        let (lo, hi) = prims.iter().flat_map(|p| &p.vertices).fold((Vec3::MAX, Vec3::MIN), |(lo, hi), v| (lo.min(v.pos.into()), hi.max(v.pos.into())));
        let middle = (lo + hi) * 0.5;
        for v in prims.iter_mut().flat_map(|p| &mut p.vertices) { v.pos = (Vec3::from(v.pos) - middle).to_array(); }
        let mesh = ClusterMesh::build(&prims.iter().map(Primitive::part).collect::<Vec<_>>());
        warm.push(copy(&mesh));
        pieces.push((mesh, middle));
    }
    Ok(Man { model, living, stand, pieces, warm, segments, bones })
}

/// A small box with its edges chamfered finer than anyone gets to see, as a
/// plain one: a quarter of the vertices. Anything else as it is.
fn plain(p: &Primitive) -> Primitive {
    let mut out = Primitive { material: p.material, ..Default::default() };
    let (lo, hi) = extent(&p.vertices.iter().map(|v| v.pos.into()).collect::<Vec<_>>(), f32::MIN, f32::MAX);
    if p.vertices.len() != 96 || (hi - lo).max_element() > 0.2 { return Primitive { vertices: p.vertices.clone(), indices: p.indices.clone(), ..out }; }
    // Its six faces are the largest triangles that look the same way.
    let corner = |i: u32| Vec3::from(p.vertices[i as usize].pos);
    let mut faces: Vec<(Vec3, f32)> = Vec::new();
    for t in p.indices.chunks_exact(3) {
        let n = (corner(t[1]) - corner(t[0])).cross(corner(t[2]) - corner(t[0]));
        let (area, n) = (n.length(), n.normalize_or(Vec3::Y));
        match faces.iter_mut().find(|f| f.0.dot(n) > 0.999) { Some(f) => f.1 += area, None => faces.push((n, area)) }
    }
    faces.sort_by(|a, b| b.1.total_cmp(&a.1));
    faces.truncate(6);
    if faces.len() < 6 { return Primitive { vertices: p.vertices.clone(), indices: p.indices.clone(), ..out }; }
    let reach = |n: Vec3| p.vertices.iter().map(|v| Vec3::from(v.pos).dot(n)).fold(f32::MIN, f32::max);
    for &(n, _) in &faces {
        // Two of the other faces are across this one.
        let u = faces.iter().map(|f| f.0).find(|f| f.dot(n).abs() < 0.1).unwrap_or(n.any_orthonormal_vector());
        let w = n.cross(u);
        let first = out.vertices.len() as u32;
        for (a, b) in [(1.0f32, 1.0f32), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
            let (a, b) = (if a > 0.0 { reach(u) } else { -reach(-u) }, if b > 0.0 { reach(w) } else { -reach(-w) });
            out.vertices.push(render::cluster::Vertex { pos: (n * reach(n) + u * a + w * b).to_array(), normal: n.to_array(), uv: [a / crate::kit::TILE, b / crate::kit::TILE] });
        }
        out.indices.extend([first, first + 1, first + 2, first, first + 2, first + 3]);
    }
    out
}

/// The colour each man's fatigues are dyed in, sRGB.
const DYES: [[f32; 3]; MEN] = [[0.44, 0.44, 0.31], [0.60, 0.52, 0.38], [0.36, 0.40, 0.31]];

/// The box round `points` between two heights.
fn extent(points: &[Vec3], low: f32, high: f32) -> (Vec3, Vec3) {
    points.iter().filter(|p| (low..high).contains(&p.y)).fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)))
}

/// A cloth-covered shell over the skull: high over the brow, down over the
/// ears and the back of the head.
fn helmet(head: &[Vec3], k: usize) -> Vec<Primitive> {
    let top = head.iter().fold(f32::MIN, |y, p| y.max(p.y));
    let (lo, hi) = extent(head, top - 0.10, top + 0.01);
    let c = ((lo + hi) * 0.5).with_y(top - 0.105);
    let r = Vec3::new((hi.x - lo.x) * 0.5 + 0.021, 0.105 + 0.020, (hi.z - lo.z) * 0.5 + 0.021);
    // How far down it comes, by the angle from straight ahead (-Z).
    let rim = |a: f32| { let (side, back) = (a.sin().abs(), (1.0 - a.cos()) * 0.5); 0.034 - 0.075 * ramp(0.55, 0.95, side.max(back)) - 0.022 * ramp(0.6, 1.0, back) };
    const AROUND: u32 = 32;
    const UP: u32 = 9;
    let mut shell = Primitive { material: GEAR, ..Default::default() };
    for j in 0..=UP + 1 {
        for i in 0..=AROUND {
            let a = i as f32 / AROUND as f32 * std::f32::consts::TAU;
            let low = (rim(a) / r.y).asin();
            // The first row is its edge, turned inward.
            let e = low + (std::f32::consts::FRAC_PI_2 - low) * j.saturating_sub(1) as f32 / UP as f32;
            let out = Vec3::new(a.sin() * e.cos(), e.sin(), -a.cos() * e.cos());
            let p = c + out * r * if j == 0 { Vec3::new(0.88, 1.0, 0.88) } else { Vec3::ONE };
            let n = if j == 0 { Vec3::NEG_Y } else { (out / r).normalize() };
            shell.vertices.push(render::cluster::Vertex { pos: p.to_array(), normal: n.to_array(), uv: [a * 0.12 / crate::kit::TILE, e * 0.12 / crate::kit::TILE] });
        }
    }
    let w = AROUND + 1;
    for j in 0..=UP { for i in 0..AROUND { let a = j * w + i; shell.indices.extend([a, a + 1, a + w + 1, a, a + w + 1, a + w]); } }
    let on = |a: f32, e: f32, out: f32| { let d = Vec3::new(a.sin() * e.cos(), e.sin(), -a.cos() * e.cos()); c + d * (r + Vec3::splat(out)) };
    let mut all = vec![shell.along_normals()];
    // The band, the bracket for a night sight, and rails over the ears.
    let band: Vec<Vec3> = (0..=24).map(|i| { let a = i as f32 / 24.0 * std::f32::consts::TAU; on(a, ((rim(a) + 0.018) / r.y).asin(), 0.001) }).collect();
    all.push(tube(GEAR + 1, &band, 0.006, 6));
    all.push(rbox(GEAR + 2, turned(Quat::from_rotation_x(0.45), on(0.0, 0.55, 0.004)), Vec3::new(0.036, 0.042, 0.014), 0.004, 1));
    for s in [-1.0f32, 1.0] { all.push(rbox(GEAR + 2, turned(Quat::from_rotation_z(-0.12 * s), on(s * 1.65, 0.05, 0.003)), Vec3::new(0.010, 0.020, 0.095), 0.004, 1)); }
    // The straps meet under the chin.
    let jaw = extent(head, top - 0.25, top - 0.17);
    let chin = Vec3::new(c.x, (top - 0.235).max(jaw.0.y), jaw.0.z + 0.030);
    for s in [-1.0f32, 1.0] {
        let side = Vec3::new(c.x + s * (r.x - 0.012), c.y - 0.035, c.z - 0.012);
        let cheek = Vec3::new(c.x + s * (r.x - 0.024), c.y - 0.085, c.z - 0.030);
        all.push(tube(GEAR + 1, &curve(&[side, cheek, chin + Vec3::X * s * 0.022, chin], 4), 0.0045, 5));
    }
    if k == 2 {
        // Goggles pushed up on the brow, their band round the back.
        let round: Vec<Vec3> = (0..=24).map(|i| on(i as f32 / 24.0 * std::f32::consts::TAU, 0.42, 0.003)).collect();
        all.push(tube(GEAR + 1, &round, 0.009, 6));
        for s in [-0.30f32, 0.0, 0.30] { all.push(rbox(GEAR + 2, turned(Quat::from_rotation_y(-s) * Quat::from_rotation_x(0.35), on(s, 0.40, 0.012)), Vec3::new(0.052, 0.052, 0.034), 0.014, 2)); }
    }
    all
}

fn ramp(lo: f32, hi: f32, v: f32) -> f32 { let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

/// A plate carrier round his own chest: plates before and behind, a band
/// round the sides, straps over the shoulders, pouches, a pack, and a scarf.
fn vest(chest: &[Vec3], waist: f32, neck: Vec3, k: usize) -> Vec<Primitive> {
    let v = Vec3::new;
    let (low, high) = (waist + 0.10, neck.y - 0.13);
    // The shoulders are wider than what goes round the ribs.
    let ribs = |y: f32| { let (lo, hi) = extent(chest, y - 0.02, y + 0.02); ((lo + hi) * 0.5, ((hi.x - lo.x) * 0.5).min(0.190) + 0.018, (hi.z - lo.z) * 0.5 + 0.020) };
    let rings: Vec<crate::kit::Ring> = (0..=6).map(|i| { let y = low + (high - low) * i as f32 / 6.0; let (c, rx, rz) = ribs(y); ring(c.x, y, c.z, rx, rz, 2.7) }).collect();
    let mut out = vec![loft(GEAR + 1, &rings, 28, Affine3A::IDENTITY)];
    let (mid, _, deep) = ribs((low + high) * 0.5);
    let (front, back) = (mid.z - deep, mid.z + deep);
    let y = |t: f32| low + (high - low) * t;
    let tall = high - low;
    out.push(rbox(GEAR + 1, at(v(mid.x, y(0.58), front + 0.005)), v(0.25, tall * 0.95, 0.045), 0.02, 2));
    out.push(rbox(GEAR + 1, at(v(mid.x, y(0.58), back - 0.005)), v(0.26, tall * 0.95, 0.045), 0.02, 2));
    for s in [-0.088f32, 0.0, 0.088] {
        out.push(rbox(GEAR, at(v(mid.x + s, y(0.20), front - 0.030)), v(0.078, 0.145, 0.042), 0.010, 1));
        out.push(rbox(GEAR, at(v(mid.x + s, y(0.20) + 0.060, front - 0.034)), v(0.082, 0.045, 0.044), 0.010, 1));
    }
    // A radio with its aerial on one side, a round pouch on the other.
    out.push(rbox(GEAR + 2, at(v(mid.x + 0.085, y(0.72), front - 0.025)), v(0.055, 0.10, 0.032), 0.008, 1));
    out.push(rod(GEAR + 2, v(mid.x + 0.104, y(0.72) + 0.04, front - 0.025), v(mid.x + 0.125, y(0.72) + 0.24, front + 0.01), 0.0035));
    out.push(rbox(GEAR, at(v(mid.x - 0.075, y(0.74), front - 0.022)), v(0.10, 0.065, 0.028), 0.010, 1));
    for s in [-1.0f32, 1.0] {
        let (a, b) = (v(mid.x + s * 0.098, high - 0.01, front + 0.012), v(mid.x + s * 0.098, high - 0.01, back - 0.012));
        let over = v(mid.x + s * 0.100, neck.y - 0.012, (front + back) * 0.5 + 0.01);
        let way = curve(&[a, a.lerp(over, 0.62) + Vec3::Y * 0.03, over, b.lerp(over, 0.62) + Vec3::Y * 0.03, b], 3);
        for w in way.windows(2) { out.push(bar(GEAR + 1, w[0], w[1], 0.055, 0.016, Vec3::Y)); }
    }
    let tall = [0.36, 0.30, 0.40][k];
    out.push(rbox(GEAR, at(v(mid.x, y(0.52), back + 0.075)), v(0.27, tall, 0.13), 0.045, 2));
    out.push(rbox(GEAR, at(v(mid.x, y(0.34), back + 0.150)), v(0.20, tall * 0.42, 0.05), 0.022, 2));
    if k != 1 { out.push(lathe(GEAR + 1, &[(0.0, 0.0), (0.05, 0.0), (0.056, 0.01), (0.056, 0.29), (0.05, 0.30), (0.0, 0.30)], 14, turned(Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2), v(mid.x - 0.15, y(0.52) + tall * 0.5 + 0.03, back + 0.075)))); }
    // The scarf, in loose rolls about his neck.
    for (n, (dy, r, thick)) in [(0.004f32, 0.092f32, 0.024f32), (0.034, 0.084, 0.021)].into_iter().enumerate() {
        let loop_: Vec<Vec3> = (0..=20).map(|i| { let a = i as f32 / 20.0 * std::f32::consts::TAU; neck + v(a.sin() * r, dy + 0.010 * (a * 2.0 + n as f32 * 2.0).sin() - 0.020 * a.cos(), -a.cos() * (r + 0.008) - 0.008) }).collect();
        out.push(tube(GEAR + 4, &loop_, thick, 9));
    }
    out.push(rbox(GEAR + 4, turned(Quat::from_rotation_z(0.25), neck + v(0.03, -0.055, -0.105)), v(0.085, 0.10, 0.026), 0.012, 2));
    out
}

/// An assault rifle: `grip` is his wrist behind it, `dir` the way it points.
fn rifle(grip: Vec3, dir: Vec3) -> Vec<Primitive> {
    let across = dir.cross(Vec3::Y).normalize_or(Vec3::X);
    let up = across.cross(dir);
    // `o`: right, up and ahead of the top of its grip.
    let hand = grip + dir * 0.075 + up * 0.035;
    let p = |x: f32, y: f32, z: f32| hand + across * x + up * y + dir * z;
    let level = Quat::from_mat3(&glam::Mat3::from_cols(across, up, -dir));
    let block = |m: u32, x: f32, y: f32, z: f32, size: Vec3, r: f32, tilt: f32| rbox(GEAR + m, turned(level * Quat::from_rotation_x(tilt), p(x, y, z)), size, r, 1);
    let v = Vec3::new;
    let mut out = vec![
        // Receiver, its rounded cover, grip, guard and stock.
        block(2, 0.0, 0.012, 0.055, v(0.034, 0.052, 0.27), 0.006, 0.0), block(2, 0.0, 0.043, 0.045, v(0.030, 0.026, 0.25), 0.012, 0.0),
        block(3, 0.0, -0.052, -0.005, v(0.030, 0.095, 0.040), 0.010, -0.30), block(2, 0.0, -0.028, 0.045, v(0.010, 0.006, 0.07), 0.002, 0.0),
        block(3, 0.0, 0.005, -0.150, v(0.036, 0.050, 0.15), 0.012, 0.06), block(3, 0.0, -0.012, -0.262, v(0.038, 0.105, 0.10), 0.012, 0.06),
        block(3, 0.0, 0.010, 0.275, v(0.042, 0.040, 0.17), 0.014, 0.0), block(3, 0.0, 0.044, 0.265, v(0.030, 0.026, 0.15), 0.011, 0.0),
        rod(GEAR + 2, p(0.0, 0.016, 0.34), p(0.0, 0.016, 0.62), 0.0095), rod(GEAR + 2, p(0.0, 0.044, 0.33), p(0.0, 0.044, 0.46), 0.008), rod(GEAR + 2, p(0.0, 0.016, 0.60), p(0.0, 0.016, 0.66), 0.014),
        block(2, 0.0, 0.050, 0.575, v(0.008, 0.060, 0.012), 0.002, 0.0), block(2, 0.0, 0.066, 0.180, v(0.022, 0.018, 0.030), 0.004, 0.0),
        block(2, 0.022, 0.036, 0.07, v(0.022, 0.009, 0.012), 0.003, 0.0),
    ];
    // The curved magazine.
    for (n, tilt) in [0.10f32, 0.26, 0.42, 0.58].into_iter().enumerate() {
        let t = n as f32 * 0.046;
        out.push(block(2, 0.0, -0.034 - t, 0.125 + t * t * 1.9 + t * 0.12, v(0.026, 0.056, 0.060 - 0.004 * n as f32), 0.005, tilt));
    }
    out
}

/// Woven fatigues in four blotched tones, seamless.
fn camouflage() -> image::RgbaImage {
    const SIDE: usize = 512;
    let hash = |x: i32, y: i32, wrap: i32, seed: u32| {
        let (x, y) = (x.rem_euclid(wrap) as u32, y.rem_euclid(wrap) as u32);
        let mut h = x.wrapping_mul(0x9e37_79b9) ^ y.wrapping_mul(0x85eb_ca6b) ^ seed.wrapping_mul(0xc2b2_ae35);
        h = (h ^ h >> 15).wrapping_mul(0x2c1b_3c6d);
        ((h ^ h >> 13) & 0xffff) as f32 / 65535.0
    };
    let noise = |x: f32, y: f32, cells: i32, seed: u32| {
        let (fx, fy) = (x * cells as f32, y * cells as f32);
        let (ix, iy) = (fx.floor(), fy.floor());
        let (u, w) = (ramp(0.0, 1.0, fx - ix), ramp(0.0, 1.0, fy - iy));
        let g = |a: i32, b: i32| hash(ix as i32 + a, iy as i32 + b, cells, seed);
        (g(0, 0) * (1.0 - u) + g(1, 0) * u) * (1.0 - w) + (g(0, 1) * (1.0 - u) + g(1, 1) * u) * w
    };
    let blotch = |x: f32, y: f32, seed: u32| noise(x, y, 9, seed) * 0.62 + noise(x, y, 21, seed + 7) * 0.26 + noise(x, y, 47, seed + 13) * 0.12;
    image::RgbaImage::from_fn(SIDE as u32, SIDE as u32, |px, py| {
        let (x, y) = (px as f32 / SIDE as f32, py as f32 / SIDE as f32);
        let tone = if blotch(x, y, 3) > 0.605 { [0.30, 0.27, 0.25] } else if blotch(x, y, 41) > 0.555 { [0.62, 0.50, 0.40] } else if blotch(x, y, 91) > 0.54 { [0.62, 0.70, 0.52] } else { [0.95, 0.93, 0.86] };
        let thread = 0.93 + 0.07 * (((px / 2 + py / 2) % 2) as f32) + 0.05 * (hash(px as i32, py as i32, SIDE as i32, 5) - 0.5);
        image::Rgba([0, 1, 2, 3].map(|c| if c == 3 { 255 } else { (tone[c] * thread * 255.0).clamp(0.0, 255.0) as u8 }))
    })
}

/// Scene meshes of one man, as an eye and as a thermal sight sees them.
#[derive(Clone)]
pub struct Meshes {
    /// The materials he wears by number, as an eye and as a thermal sight see them.
    wears: Vec<(u32, [u32; 2])>,
    pub pieces: Vec<[usize; 1 + HEAT]>,
    /// The town's people: the same pieces for every shirt.
    pub shirts: Vec<Vec<[usize; 1 + HEAT]>>,
}

/// Blood on the ground: cold, and warm in each step.
pub type Stain = [usize; 1 + HEAT];

pub fn add(scene: &mut Scene, coat: i32, cloth: i32) -> (Vec<Meshes>, Vec<Stain>) {
    let dyed = |scene: &mut Scene, tint: [f32; 3], layer: i32, roughness: f32, scale: f32| scene.add_material(Material { tint: tint.map(|c| c.powf(2.2)), layer, roughness, flags: 0, scale, metal: 0.0 });
    let mut plain = |tint: [f32; 3], layer: i32, roughness: f32| scene.add_material(Material { tint, layer, roughness, flags: 0, scale: 1.0, metal: 0.0 });
    let flesh = plain([0.15, 0.009, 0.006], -1, 0.6);
    // A film dries brownish, the pool is nearly black and wet.
    let blood = [([0.085, 0.026, 0.009], 0.95), ([0.090, 0.011, 0.004], 0.85), ([0.065, 0.0045, 0.002], 0.65), ([0.036, 0.002, 0.001], 0.5), ([0.014, 0.0008, 0.0005], 0.32)].map(|(tint, roughness)| plain(tint, -1, roughness));
    let steel_blue = plain([0.022, 0.022, 0.024], -1, 0.5);
    let wood = plain([0.20, 0.085, 0.035], coat, 0.6);
    let camo = scene.add_image("fatigues-camouflage", camouflage());
    // Clothes keep some of the heat in; faces, hands and open flesh do not.
    // `sheen` is how much daylight still shapes them on top of the glow.
    let mut warm = |nits: f32, sheen: f32| scene.add_material(Material { tint: [sheen; 3], layer: -1, roughness: 0.9, flags: EMISSIVE, scale: nits / sheen, metal: 0.0 });
    let steps = [1.0f32, 0.62, 0.42, 0.32];
    let bare: [u32; HEAT] = steps.map(|s| warm(24_000.0 * s, 0.25));
    let dressed: [u32; HEAT] = steps.map(|s| warm(9_000.0 * s, 0.25));
    // Helmet and vest shield it, the rifle is hardly warmer than the grass.
    let kit: [u32; HEAT] = steps.map(|s| warm(5_500.0 * s, 0.25));
    let steel = warm(1_800.0, 0.25);
    let all = men().iter().enumerate().map(|(n, man)| {
        let (armed, k) = (n < MEN, n % MEN);
        let dye = DYES[k].map(|c| c * 1.25);
        let fatigues = dyed(scene, dye, camo, 0.92, 1.0);
        let gear = [dyed(scene, dye, camo, 0.92, 0.35), dyed(scene, [[0.40, 0.36, 0.27], [0.50, 0.42, 0.30], [0.29, 0.30, 0.23]][k], cloth, 0.95, 1.0), steel_blue, wood,
            dyed(scene, [[0.62, 0.55, 0.42], [0.34, 0.36, 0.28], [0.58, 0.55, 0.50]][k], cloth, 0.95, 1.0)];
        let mut own = man.model.surface_materials(scene);
        // Top, sleeves and trousers.
        for (m, tag) in own.iter_mut().zip(man.model.surface_tags()) { match tag { 12 | 14 | 61 if armed => *m = fatigues, 17 if armed => *m = steel_blue, _ => {} } }
        let shirt: Vec<u32> = own.iter().zip(man.model.surface_tags()).filter(|(_, tag)| matches!(tag, 12 | 14)).map(|(m, _)| *m).collect();
        let day = |m: u32| match m { cut::CAP => flesh, m if m >= GEAR => gear[(m - GEAR) as usize], m => own[m as usize] };
        let hot = |m: u32, step: usize| match m { cut::CAP => bare[step], m if m == GEAR + 2 || m == GEAR + 3 => steel, m if m == GEAR => kit[step], _ => dressed[step] };
        let wears = man.living.iter().flat_map(|l| &l.parts).map(|p| (p.material, [day(p.material), hot(p.material, 0)])).collect();
        let mut add = |mesh: &ClusterMesh, f: &dyn Fn(u32) -> u32| scene.add_mesh(&copy(mesh).with_materials(f));
        let pieces: Vec<[usize; 2]> = man.pieces.iter().zip(&man.warm).map(|((mesh, _), warm)| [add(mesh, &day), add(warm, &|m| hot(m, 0))]).collect();
        // Colder is the same shape in another material.
        let pieces: Vec<[usize; 1 + HEAT]> = pieces.into_iter().map(|[day, warm]| std::array::from_fn(|n| match n {
            0 => day,
            1 => warm,
            n => scene.mesh_with_materials(warm, &[(bare[0], bare[n - 1]), (dressed[0], dressed[n - 1]), (kit[0], kit[n - 1])]),
        })).collect();
        let shirts = if armed { Vec::new() } else { SHIRTS.iter().map(|c| {
            let dye = scene.add_material(Material { tint: c.map(|c| c.powf(2.2)), layer: cloth, roughness: 0.92, flags: 0, scale: 1.0, metal: 0.0 });
            let swap: Vec<(u32, u32)> = shirt.iter().map(|m| (*m, dye)).collect();
            pieces.iter().map(|p: &[usize; 1 + HEAT]| { let mut p = *p; p[0] = scene.mesh_with_materials(p[0], &swap); p }).collect()
        }).collect() };
        Meshes { wears, pieces, shirts }
    }).collect();
    // A thin film is as cold as the grass almost at once, the pool stays warm.
    let glow: [[u32; crate::blood::SHADES]; HEAT] = steps.map(|s| [0.12, 0.19, 0.30, 0.50, 0.90].map(|thick| scene.add_material(Material { tint: [0.05; 3], layer: -1, roughness: 0.95, flags: EMISSIVE, scale: 24_000.0 * s * thick / 0.05, metal: 0.0 })));
    let stains = (0..SPLASHES as u32).map(|k| {
        let day = scene.add_mesh(&crate::blood::splash(k + 1, blood));
        std::array::from_fn(|n| if n == 0 { day } else { scene.mesh_with_materials(day, &std::array::from_fn::<_, { crate::blood::SHADES }, _>(|i| (blood[i], glow[n - 1][i]))) })
    }).collect();
    (all, stains)
}

impl Meshes {
    /// Another of `who` alive: his meshes for an eye and for a
    /// thermal sight, over the same vertices. `instance` is the first of the
    /// two instances they are drawn by.
    pub fn alive(&self, scene: &mut Scene, who: usize, instance: usize) -> Option<[usize; 2]> {
        let man = &men()[who];
        let living = man.living.as_ref()?;
        let (mesh, influences) = living.mesh();
        let as_seen = |m: u32, hot: usize| self.wears.iter().find(|w| w.0 == m).map_or(m, |w| w.1[hot]);
        // Two numbers may share a material by day and not in the heat: each
        // has a mesh made from the numbers.
        let own = mesh.vertices.len() as u32;
        let first_vertex = scene.vertices.len() as u32;
        let day = scene.add_mesh(&copy(&mesh).with_materials(|m| as_seen(m, 0)));
        let of = &scene.meshes[day];
        let (from, count) = (of.first_cluster as usize, mesh.clusters.len());
        let start = scene.clusters.len();
        scene.clusters.extend_from_within(from..from + count);
        for (c, m) in scene.clusters[start..].iter_mut().zip(&mesh.clusters) { c.material = as_seen(m.material, 1); }
        scene.meshes.push(render::scene::MeshRef { first_cluster: start as u32, cluster_count: count as u32, sphere: mesh.sphere });
        scene.skinning.actors.push(render::skinning::Actor { first_vertex, vertex_count: own, owner: instance as u32, palette: living.cut.clone(), influences: influences.to_vec() });
        Some([day, scene.meshes.len() - 1])
    }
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

/// A piece on its own.
#[derive(Clone, Copy, Debug)]
struct Loose { pos: Vec3, prev: Vec3, vel: Vec3, rot: Quat, prev_rot: Quat, axis: Vec3, spin: f32 }

/// Where something lay.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Rest(Option<(Vec3, Quat)>);

impl Rest {
    /// Has it stayed there? From now on it is `now`.
    pub fn still(&mut self, now: (Vec3, Quat)) -> bool {
        self.0.replace(now).is_some_and(|was| was.0.distance(now.0) < STILL.0 && was.1.angle_between(now.1) < STILL.1)
    }
}

/// Is this the tick to look whether something of this age lies still?
pub(crate) fn looks(age: f32, dt: f32) -> bool { (age / STILL.2) as u32 != ((age - dt) / STILL.2) as u32 }

struct Corpse {
    man: usize,
    /// Where he stood.
    stood: Affine3A,
    /// How he held himself, from the pose he was cut in.
    stance: Stance,
    rig: Option<(Ragdoll, Static)>,
    /// Where he lay when last looked at, every half second.
    lay: [Rest; SEGMENTS],
    /// How far each segment moved since, last tick and this one.
    moved: [[Mat4; 2]; SEGMENTS],
    loose: [Option<Loose>; PIECES],
    age: f32,
    /// The middle of the blood, the ground's slope there, and how wide.
    stain: (Vec3, Vec3, f32),
    /// The way it was thrown, about the vertical.
    thrown: f32,
}

/// Those who went down, by target, and after those the people of the town.
#[derive(Default)]
pub struct Bodies { corpses: Vec<Option<Corpse>>, targets: usize, aims: Vec<Aim>, clock: f32, phys: Option<Physics>, seed: u32, next: u32 }

/// Which skin the living man of each target wears, and which man each skin
/// is. Those of different sorties wear the same ones, for only
/// one sortie is flown at a time.
pub fn skins(targets: &[Target], sorties: &[usize]) -> (Vec<Option<usize>>, Vec<usize>) {
    let mut skins: Vec<usize> = Vec::new();
    let mut taken = std::collections::HashSet::new();
    let worn = targets.iter().enumerate().map(|(k, t)| {
        if sorties.contains(&k) { taken.clear(); }
        if t.kind != TargetKind::Man && !manned(t.kind) { return None; }
        let man = who(k, t.kind);
        let n = (0..skins.len()).find(|n| skins[*n] == man && !taken.contains(n)).unwrap_or_else(|| { skins.push(man); skins.len() - 1 });
        taken.insert(n);
        Some(n)
    }).collect();
    (worn, skins)
}

/// Which of the men target `k` is.
pub fn who(k: usize, kind: TargetKind) -> usize { match kind { TargetKind::Pickup => GUNNER, TargetKind::Rocket => ROCKETS, _ => k % MEN } }

/// Which of the men the body in the town's place `n` is, and in which shirt.
pub fn citizen(n: usize) -> (usize, usize) { (MEN + n % FOLK, n % SHIRTS.len()) }

/// Where the man on a pick-up or at a gun at `stood` has his feet, `swing` round.
pub fn post(stood: Affine3A, kind: TargetKind, swing: f32) -> Affine3A {
    if kind == TargetKind::Aa { return stood * Affine3A::from_rotation_y(-swing) * at(crate::models::GUN_POST); }
    let rockets = kind == TargetKind::Rocket;
    let about = if rockets { crate::models::on_bed(true) } else { Vec3::Z * 0.95 };
    stood * at(about) * Affine3A::from_rotation_y(-swing) * at(crate::models::on_bed(rockets) - about)
}

/// How somebody holds himself: a tick ago and now.
#[derive(Clone, Copy, Debug)]
struct Aim {
    was: Act,
    now: Act,
    stepping: bool,
    /// How far through a step he is, and which foot goes first.
    step: f32,
    kick: f32,
    /// Who stands near enough to talk to.
    friend: Option<usize>,
}

impl Default for Aim { fn default() -> Self { let ease = Act { ready: 0.0, ..Act::default() }; Self { was: ease, now: ease, stepping: false, step: 0.0, kick: 0.0, friend: None } } }

/// The anti-aircraft guns turn to it from this far.
const GUARDS: f32 = 1900.0;
/// From this near they aim at the aircraft; further off they only watch it.
const RANGE: f32 = 430.0;
/// Men this near to each other talk, metres.
const TALKS: f32 = 6.5;

/// A number from 0 to 1 out of two.
fn dice(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9e37_79b9) ^ b.wrapping_mul(0x85eb_ca6b);
    h = (h ^ h >> 15).wrapping_mul(0x2c1b_3c6d);
    ((h ^ h >> 13) & 0xffff) as f32 / 65535.0
}

fn wrap(a: f32) -> f32 { (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI }

/// The ground's height under `p` and which way is up from it.
pub(crate) fn lie(p: Vec3, ground: &impl Fn(f32, f32) -> f32) -> (Vec3, Vec3) {
    let h = |x: f32, z: f32| ground(p.x + x, p.z + z);
    (Vec3::new(p.x, h(0.0, 0.0), p.z), Vec3::new(h(-0.6, 0.0) - h(0.6, 0.0), 1.2, h(0.0, -0.6) - h(0.0, 0.6)).normalize_or(Vec3::Y))
}

impl Bodies {
    pub fn new(count: usize) -> Self { Self { corpses: (0..count + CIVILIANS).map(|_| None).collect(), targets: count, aims: vec![Aim::default(); count], clock: 0.0, phys: None, seed: 0x51f1_5eed, next: 0 } }

    fn random(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    /// One tick of the living. `marks` says what somebody aims at other than
    /// the aircraft at `eye`; who knows of neither talks to whoever stands
    /// near, looks round, or does one of the things people do who wait; the
    /// aircraft gets a look now and then, more often once it is not `calm`. Whoever stands on a truck turns with his gun, a
    /// man on foot takes steps.
    pub fn watch(&mut self, targets: &[Target], marks: impl Fn(usize) -> Option<Vec3>, eye: Vec3, calm: bool, shots: impl Iterator<Item = usize>) {
        let dt = 1.0 / TICK_HZ;
        self.clock += dt;
        let time = self.clock;
        for k in shots { if let Some(a) = self.aims.get_mut(k) { a.kick = 0.055; } }
        let marks: Vec<Option<Vec3>> = (0..targets.len()).map(marks).collect();
        let idle = |k: usize| { let t = &targets[k]; t.kind == TargetKind::Man && t.standing() && marks[k].is_none() };
        // Who stands near whom changes slowly: a few of them look each tick.
        let count = (time * TICK_HZ) as usize;
        for (k, (a, t)) in self.aims.iter_mut().zip(targets).enumerate() {
            a.was = a.now;
            let foot = t.kind == TargetKind::Man;
            if !(foot || manned(t.kind)) || !t.standing() { continue; }
            let seed = k as f32 * 1.7;
            let slow = |rate: f32, shift: f32| (time * rate + seed * shift).sin();
            let bearing = |p: Vec3| { let to = p - t.pos - Vec3::Y * 1.5; (wrap(to.x.atan2(-to.z) - t.heading), to.y.atan2(to.with_y(0.0).length()).clamp(-0.6, 0.95)) };
            // The guns are there for the aircraft: they follow it from far off.
            let slot = time / 3.1 + dice(k as u32, 21) * 9.0;
            let looks = !foot || t.pos.distance(eye) < WARY && dice(k as u32, slot as u32 + 40) < if calm { 0.22 } else { 0.60 };
            let mark = marks[k].or((looks && t.pos.distance(eye) < if t.kind == TargetKind::Aa { GUARDS } else { WARY }).then_some(eye));
            // Nobody stands like a statue.
            let breath = 0.011 * slow(1.9, 1.0) + 0.014 * slow(0.7, 1.3);
            let (mut low, mut lean) = (0.02 + 0.02 * slow(0.6, 2.1), 0.015 * slow(0.45, 1.7));
            let (mut talk, mut hand, mut nod) = (0.0f32, Vec3::ZERO, 0.0);
            if (k + count) % 45 == 0 || count < 2 {
                a.friend = if idle(k) { (0..targets.len()).filter(|&o| o != k && idle(o)).map(|o| (targets[o].pos.distance(t.pos), o)).filter(|f| f.0 < TALKS && (targets[f.1].pos.y - t.pos.y).abs() < 1.5).min_by(|a, b| a.0.total_cmp(&b.0)).map(|f| f.1) } else { None };
            }
            let (yaw, up, ready) = if let Some(at) = mark {
                let (yaw, up) = bearing(at);
                // He keeps correcting, and drops behind his sights now and then.
                let hot = marks[k].is_some();
                if hot { low += 0.55 * f32::from(dice(k as u32, (time / 1.9 + seed) as u32 + 80) < 0.28); lean += 0.07 + 0.03 * slow(1.3, 1.1); }
                // The first to see it points it out to the others.
                else if foot && dice(k as u32, slot as u32 + 90) < 0.3 { talk = 1.0; hand = Vec3::new(0.02, 0.36 + 0.02 * slow(3.0, 1.0), 0.24); }
                let yaw = yaw + 0.035 * slow(1.1, 1.9) + 0.02 * slow(2.7, 1.2) + if hot && foot { 0.14 * slow(0.31, 2.3) } else { 0.0 };
                // What is still far he follows with his eyes, his rifle half up.
                (yaw, up.max(-0.3), if marks[k].is_some() || at.distance(t.pos) < RANGE { 1.0 } else { 0.42 + 0.12 * slow(0.4, 2.0) })
            } else {
                let friend = a.friend.filter(|&o| idle(k) && idle(o));
                // They have something to say most of the time, in turns of a few seconds.
                let pair = friend.map(|o| (k.min(o) * 97 + k.max(o)) as u32);
                let chats = pair.filter(|p| dice(*p, (time / 19.0 + dice(*p, 3)) as u32) < 0.8);
                if let (Some(o), Some(pair)) = (friend, chats) {
                    let turn = time / 4.2 + dice(pair, 5) * 7.0;
                    let mine = (dice(pair, turn as u32 + 11) < 0.5) == (k < o);
                    let whole = (turn.fract() * std::f32::consts::PI).sin();
                    if mine {
                        talk = 1.0;
                        // The hand beats along with the words.
                        hand = Vec3::new(0.05 * slow(2.3, 1.0), 0.045 * slow(5.1, 2.0) * whole + 0.05 * whole, 0.05 * slow(3.1, 3.0));
                        nod = 0.05 * slow(4.3, 1.0) * whole;
                    } else { nod = -0.10 * (time * 6.5).sin().max(0.0) * f32::from(dice(k as u32, (time / 1.6) as u32) < 0.3); }
                    let (yaw, up) = bearing(targets[o].pos + Vec3::Y * 1.55);
                    // Now and then a look aside.
                    let aside = f32::from(dice(k as u32, (time / 2.4) as u32) < 0.17) * if dice(k as u32, 9) < 0.5 { 0.6 } else { -0.6 };
                    (yaw + aside + 0.05 * slow(0.9, 1.0), up, 0.0)
                } else {
                    // On his own he looks from one place to the next.
                    let look = (time / 3.3 + dice(k as u32, 1)) as u32;
                    // What he does meanwhile, from one while to the next.
                    let span = time / 5.7 + dice(k as u32, 2) * 11.0;
                    let whole = (span.fract() * std::f32::consts::PI).sin().max(0.0).powf(0.4);
                    let mut rifle = if dice(k as u32, look / 5) < 0.35 { 0.3 } else { 0.0 };
                    match (dice(k as u32, span as u32 + 60) * 8.0) as u32 {
                        // His hand to the radio on his shoulder, his head towards it.
                        0 => { (talk, hand, nod) = (whole, Vec3::new(-0.10, 0.17, -0.10), -0.10 * whole + 0.03 * slow(4.0, 1.0)); }
                        // To his helmet.
                        1 => { (talk, hand, nod) = (whole, Vec3::new(-0.13, 0.42 + 0.02 * slow(5.0, 1.0), -0.12), -0.12 * whole); }
                        // Bends to look at the rifle, and works at it.
                        2 => { (talk, hand, nod, lean) = (0.6 * whole, Vec3::new(-0.16, -0.10, 0.03 * slow(6.0, 1.0)), -0.38 * whole, 0.10 * whole); }
                        // Stretches his back and rolls his shoulders.
                        3 => { (lean, nod) = (-0.13 * whole, 0.16 * whole); low = 0.0; }
                        // Over his sights for a moment.
                        4 => { rifle = 0.30 + 0.55 * whole; lean = 0.05 * whole; }
                        // Down on his haunches a little, and up again.
                        5 => { low = 0.75 * whole; lean = 0.12 * whole; }
                        _ => {}
                    }
                    ((dice(k as u32, look) - 0.5) * 3.4 + 0.5 * slow(0.11, 1.0), 0.12 * (dice(look, k as u32) - 0.6), rifle)
                }
            };
            let ease = |v: &mut f32, to: f32, rate: f32, speed: f32| *v += ((to - *v) * rate * dt).clamp(-speed * dt, speed * dt);
            let n = &mut a.now;
            if foot {
                // He steps round once his waist won't take him there.
                let off = wrap(yaw - n.turn);
                a.stepping = if a.stepping { off.abs() > 0.08 } else { off.abs() > 0.65 };
                if a.stepping { n.turn += (off * 5.0).clamp(-2.4, 2.4) * (0.5 + 0.5 * ready) * dt; a.step += dt * (1.6 + 0.6 * ready); }
                else if a.step.fract() > 0.02 { a.step = (a.step + dt * 2.0).min(a.step.ceil()); }
                let lift = (a.step.fract() * std::f32::consts::PI).sin() * 0.075;
                n.feet = if a.step as u32 % 2 == 0 { [lift, 0.0] } else { [0.0, lift] };
                let off = wrap(yaw - n.turn);
                ease(&mut n.chest, off.clamp(-0.6, 0.6) * (0.35 + 0.65 * ready), 7.0, 2.2);
                let rest = off - n.chest;
                ease(&mut n.head, rest.clamp(-0.8, 0.8), 7.0, 4.0);
            } else {
                // The gun on a truck reaches all but over the driver's head.
                if t.kind == TargetKind::Aa { n.turn += (wrap(yaw - n.turn) * 4.0).clamp(-1.1, 1.1) * dt; }
                else { n.turn += ((yaw.clamp(-2.2, 2.2) - n.turn) * 4.0).clamp(-1.8, 1.8) * dt; }
            }
            a.kick *= 1.0 - 14.0 * dt;
            // He shifts his weight from one leg to the other now and then.
            let leg = dice(k as u32, (time / 4.3 + seed) as u32) * 2.0 - 1.0;
            ease(&mut n.sway, leg.signum() * (0.5 + 0.5 * leg.abs()) + 0.15 * slow(0.8, 1.0), 2.2, 1.4);
            ease(&mut n.up, up + breath + nod, 7.0, 2.0);
            ease(&mut n.weapon, up + breath, 7.0, 2.6);
            ease(&mut n.ready, ready, 5.0, 2.4);
            ease(&mut n.low, low, 5.0, 1.8);
            ease(&mut n.lean, lean, 5.0, 0.8);
            ease(&mut n.talk, talk, 4.0, 2.2);
            n.hand += (hand - n.hand) * (8.0 * dt);
        }
    }

    fn act(&self, k: usize, alpha: f32) -> Act {
        let Some(a) = self.aims.get(k) else { return Act::default() };
        let mut act = a.was.between(&a.now, alpha);
        act.weapon += a.kick;
        act
    }

    /// The skin matrices of the living target `k`.
    pub fn palette(&self, k: usize, kind: TargetKind, alpha: f32) -> Vec<Mat4> {
        let man = &men()[who(k, kind)];
        man.living.as_ref().map(|l| l.frame.pose(&self.act(k, alpha), hands(man, kind))).unwrap_or_default()
    }

    /// Where the skin of the living target `k` stands.
    pub fn stands(&self, k: usize, t: &Target, alpha: f32) -> Affine3A {
        let at = crate::wrecks::between(t, alpha);
        let feet = if t.kind == TargetKind::Man { at * Affine3A::from_rotation_y(-self.swing(k, alpha)) } else { post(at, t.kind, self.swing(k, alpha)) };
        feet * men()[who(k, t.kind)].stand
    }

    /// The skin matrices of `who` when nobody wears his skin.
    pub fn unworn(who: usize) -> Vec<Mat4> { men()[who].living.as_ref().map(|l| l.cut.clone()).unwrap_or_default() }

    /// How far target `k` is from the pose he was cut in.
    fn stance(&self, k: usize, kind: TargetKind) -> Stance {
        let man = &men()[who(k, kind)];
        let Some(l) = &man.living else { return [Affine3A::IDENTITY; SEGMENTS + 1] };
        let now = self.palette(k, kind, 1.0);
        std::array::from_fn(|i| { let j = l.joints.get(i).copied().unwrap_or(now.len() - 1); man.stand * Affine3A::from_mat4(now[j] * l.cut[j].inverse()) * man.stand.inverse() })
    }

    /// How far the man on truck `k`, and his gun, have turned.
    pub fn swing(&self, k: usize, alpha: f32) -> f32 { self.aims.get(k).map_or(0.0, |a| a.was.turn + (a.now.turn - a.was.turn) * alpha) }

    /// How far up the gun of target `k` points.
    pub fn tilt(&self, k: usize, alpha: f32) -> f32 { self.act(k, alpha).weapon.max(-0.12) }

    /// Target `k`, who stood there until now, is hit by a burst at `from`,
    /// `force` 0 (its edge) to 1 (on him) and more. Gives how much blood flies.
    pub fn fell(&mut self, k: usize, t: &Target, from: Vec3, force: f32, ground: impl Fn(f32, f32) -> f32) -> f32 {
        if t.kind != TargetKind::Man && men()[who(k, t.kind)].living.is_none() { return 0.0; }
        let man = who(k, t.kind);
        let stood = self.stands(k, t, 1.0) * men()[man].stand.inverse();
        let stance = self.stance(k, t.kind);
        self.drop(k, man, (stood, stance), from, force, ground)
    }

    /// Somebody of the town at `stood`, in shirt `shirt`, goes down like that.
    /// Gives the place for their body and how much blood flies; none when
    /// everybody there fell only just now.
    pub fn citizen(&mut self, stood: Affine3A, shirt: usize, from: Vec3, force: f32, ground: impl Fn(f32, f32) -> f32) -> Option<(usize, f32)> {
        let places = 0..CIVILIANS;
        let age = |b: &Self, n: usize| b.corpses[b.targets + n].as_ref().map_or(f32::MAX, |c| c.age);
        // One in the right shirt, or any that is free, or the oldest.
        let n = places.clone().find(|&n| citizen(n).1 == shirt && age(self, n) == f32::MAX).or_else(|| places.max_by(|a, b| age(self, *a).total_cmp(&age(self, *b))))?;
        if age(self, n) < SETTLES + 1.0 { return None; }
        let k = self.targets + n;
        self.corpses[k] = None;
        let much = self.drop(k, citizen(n).0, (stood, [Affine3A::IDENTITY; SEGMENTS + 1]), from, force, ground);
        Some((n, much))
    }

    fn drop(&mut self, k: usize, man: usize, (stood, stance): (Affine3A, Stance), from: Vec3, force: f32, ground: impl Fn(f32, f32) -> f32) -> f32 {
        if self.corpses.get(k).is_none_or(Option::is_some) { return 0.0; }
        let feet = Vec3::from(stood.translation);
        let away = ((feet + Vec3::Y - from) * Vec3::new(1.0, 0.0, 1.0)).normalize_or(stood.transform_vector3(Vec3::Z));
        let (at, up) = lie(feet + away * if force > MAIMS { 0.5 } else { 0.0 }, &ground);
        self.corpses[k] = Some(Corpse { man, stood, stance, rig: None, lay: Default::default(), moved: [[Mat4::IDENTITY; 2]; SEGMENTS], loose: [None; PIECES], age: 0.0,
            stain: (at, up, if force >= BURSTS { 1.7 } else if force > MAIMS { 1.1 } else { 0.7 }), thrown: away.x.atan2(away.z) });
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
            let man = &men()[man];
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
        let segments: Vec<Segment> = man.segments.iter().zip(&c.stance).map(|(s, held)| { let to = |p: Vec3| (c.stood * *held).transform_point3(p); Segment { start: to(s.start), end: to(s.end), anchor: to(s.anchor), ..*s } }).collect();
        let Ok(rig) = Ragdoll::spawn(phys, &segments, push, spin, bit) else { return };
        let frames: Vec<Quat> = (0..SEGMENTS).map(|i| (phys.pose(rig.body(i)).map_or(Quat::IDENTITY, |p| p.1).inverse() * turn * Quat::from_mat3a(&c.stance[i].matrix3) * man.bones[i]).normalize()).collect();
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
            if c.loose[i].is_some() || i >= men()[c.man].pieces.len() { continue; }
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
                let still = looks(c.age, dt) && c.lay.iter_mut().enumerate().fold(true, |all, (i, r)| phys.pose(rig.body(i)).is_none_or(|p| r.still(p)) && all);
                if still || c.age > SETTLES || c.loose[0].is_some() {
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
        let turn = Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(c.thrown);
        Some((Affine3A::from_scale_rotation_translation(Vec3::new(wide, 1.0, wide), turn, at + up * 0.045), step(c.age, &DRIES)))
    }
}

/// How far blood spilt `age` seconds ago has cooled, [`HEAT`] when it is cold.
pub fn cooled(age: f32) -> usize { step(age, &DRIES) }

fn step(age: f32, steps: &[f32; HEAT]) -> usize { steps.iter().position(|s| age < *s).unwrap_or(HEAT) }

impl Corpse {
    fn piece(&self, i: usize, alpha: f32) -> Affine3A {
        if let Some(l) = &self.loose[i] { return Affine3A::from_rotation_translation(l.prev_rot.slerp(l.rot, alpha), l.prev.lerp(l.pos, alpha)); }
        let [a, b] = self.moved[segment_of(i)].map(|m| Affine3A::from_mat4(m) * self.stood * self.stance[if i == RIFLE { SEGMENTS } else { segment_of(i) }] * Affine3A::from_translation(men()[self.man].pieces[i].1));
        let ((_, qa, pa), (_, qb, pb)) = (a.to_scale_rotation_translation(), b.to_scale_rotation_translation());
        Affine3A::from_rotation_translation(qa.slerp(qb, alpha), pa.lerp(pb, alpha))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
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

    /// Many of them stand far away: there they cost next to nothing.
    #[test]
    fn far_off_a_living_man_is_drawn_with_few_triangles() {
        for m in &men()[..MEN] {
            let (mesh, influences) = m.living.as_ref().unwrap().mesh();
            assert_eq!(mesh.vertices.len(), influences.len());
            let at = |error: f32| mesh.clusters.iter().filter(|c| c.own_error <= error && error < c.parent_error).map(|c| c.tri_count).sum::<u32>();
            println!("{} vertices, triangles {:?}", influences.len(), [0.0, 0.004, 0.011, 0.03, 0.08].map(at));
            assert!(influences.len() < 20_000 && at(0.03) < 5_000 && at(0.08) < 2_500, "{} vertices, {} and {} triangles", influences.len(), at(0.03), at(0.08));
        }
    }

    #[test]
    fn sorties_share_the_skins() {
        let man = || Target::new(TargetKind::Man, Vec3::ZERO, 0.0);
        let all: Vec<Target> = (0..15).map(|_| man()).collect();
        let (worn, skins) = skins(&all, &[6, 9]);
        assert_eq!(skins.len(), 6);
        for group in [0..6, 6..9, 9..15] {
            let mut own: Vec<_> = group.map(|k| { assert_eq!(skins[worn[k].unwrap()], who(k, TargetKind::Man)); worn[k] }).collect();
            own.sort(); own.dedup();
            assert!(own.len() == 6 || own.len() == 3);
        }
    }

    /// Aimed level he stands about as his pieces were cut.
    #[test]
    fn he_falls_apart_where_he_stood() {
        let t = Target::new(TargetKind::Man, Vec3::ZERO, 0.0);
        let mut b = Bodies::new(1);
        for _ in 0..400 { b.watch(std::slice::from_ref(&t), |_| Some(Vec3::new(0.0, 1.5, -80.0)), Vec3::X * 5e3, false, std::iter::empty()); }
        for (i, s) in b.stance(0, t.kind).iter().enumerate().take(3) {
            assert!(s.translation.length() < 0.35 && s.matrix3.x_axis.x > 0.9, "segment {i}: {s:?}");
        }
        assert!(b.act(0, 1.0).ready > 0.95);
    }

    #[test]
    fn his_knees_bend_forward() {
        for (n, m) in men().iter().enumerate() {
            for leg in [7, 9] {
                let (hip, knee, foot) = (m.segments[leg].start, m.segments[leg].end, m.segments[leg + 1].end);
                let on_line = hip.lerp(foot, (knee.y - hip.y) / (foot.y - hip.y));
                // He looks at -z.
                assert!(on_line.z - knee.z > 0.05, "man {n}, leg {leg}: {}", on_line.z - knee.z);
            }
        }
    }

    #[test]
    fn he_falls_from_the_pose_he_stood_in_and_away_from_the_burst() {
        let (b, t) = hit(0.4);
        let c = b.corpses[0].as_ref().unwrap();
        for (i, (_, middle)) in men()[0].pieces.iter().enumerate() {
            assert!(Vec3::from(c.piece(i, 1.0).translation).distance((c.stood * c.stance[if i == RIFLE { SEGMENTS } else { segment_of(i) }]).transform_point3(*middle)) < 1e-3, "piece {i} jumps");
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
