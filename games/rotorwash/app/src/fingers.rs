//! The hands of a player in a headset: those of a Warp Human in thin gloves,
//! with a cuff. The forefinger points until the trigger bends it, the other
//! fingers close with the grip.
use crate::kit::{loft, ring, turned};
use crate::models::Kit;
use assets::skinned::Character;
use glam::{Affine3A, Mat4, Quat, Vec3};
use render::cluster::Vertex;
use render::primitives::Primitive;
use render::humans::{Constraints, Instance};

/// Steps from an open hand to a fist, and from a stretched to a bent forefinger.
pub const STEPS: usize = 7;

/// From a hand closed round an upright handle at the origin to its stretched
/// forefinger, tip and direction (-Z), for hand `side` (0 left).
pub fn pointing(side: usize) -> Affine3A {
    let s = side as f32 * 2.0 - 1.0;
    Affine3A::from_rotation_translation(Quat::from_rotation_z(-s * std::f32::consts::FRAC_PI_2), Vec3::new(s * 0.050, 0.023, -0.090))
}

/// Which mesh shows the hand, or its forefinger, closed so far, 0 to 1.
pub fn step(closed: f32) -> usize { (closed.clamp(0.0, 1.0) * (STEPS - 1) as f32).round() as usize }

/// Knuckle, second joint and spread of thumb to little finger.
fn bent(grip: f32, trigger: f32) -> [Vec3; 5] {
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| Vec3::from(a).lerp(b.into(), t);
    [
        mix([-0.10, 0.15, 0.20], [0.35, 0.65, 0.45], grip),
        mix([0.03, 0.05, 0.0], [0.95, 1.30, 0.02], trigger),
        mix([0.55, 0.75, 0.02], [1.25, 1.50, 0.02], grip),
        mix([0.65, 0.85, -0.02], [1.30, 1.50, -0.03], grip),
        mix([0.70, 0.90, -0.05], [1.35, 1.50, -0.08], grip),
    ]
}

/// The meshes of both hands, left first: of each the hand without its
/// forefinger and the forefinger, both by [`step`]. Apart, because every
/// closed hand with every bent finger is seven times the vertices. A stretched forefinger
/// has its tip at the origin and points along -Z, the back of the hand is up.
pub fn hands(m: &Kit) -> Result<[[Vec<Vec<Primitive>>; 2]; 2], String> {
    let rig = Character::animation_rig_from_bytes(include_bytes!("../../../../engine/assets/humans/rig/player-rig.json"), include_bytes!("../../../../engine/assets/humans/rig/player.anim.bin"))?;
    let person = Instance::person(211, Vec3::ZERO, 0.0, &Constraints { height_m: Some(1.78), shirt: None });
    let mut model = rig.warp_human_styled(&person, None, Some(34.0), false, false, None)?;
    model.articulate_fingers(1.78)?;
    let one = |side: usize| -> Result<[Vec<Vec<Primitive>>; 2], String> {
        let name = ["LeftHand", "RightHand"][side];
        let find = |n: &str| model.joints().position(|(j, _)| j.rsplit([':', '_']).next() == Some(n)).ok_or(format!("no {n}"));
        let wrist = find(name)?;
        let thumb = find(if side == 0 { "LeftThumb0" } else { "RightThumb0" })?;
        let ours = |j: usize| j == wrist || (thumb..thumb + 10).contains(&j);
        let index = |j: usize| j == thumb + 2 || j == thumb + 3;
        let origin = model.joint_position(name, &vec![Mat4::IDENTITY; model.joint_count]).ok_or("no wrist")?;
        // Fingers ahead (-Z), the back up.
        let turn = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2) * render::humans::hand_frame(side == 0).inverse();
        let to = Affine3A::from_quat(turn) * Affine3A::from_translation(-origin);
        let shape = |grip: f32, trigger: f32, finger: bool| -> Primitive {
            let mut pose = vec![Mat4::IDENTITY; model.joint_count];
            let angles = bent(grip, trigger);
            model.pose_fingers(&mut pose, [angles; 2]);
            let mut out = Primitive { material: m.glove, ..Default::default() };
            for (_, vertices, indices, joints) in model.posed_surfaces(&mut render::scene::Scene::default(), &pose, to) {
                let mut place = vec![u32::MAX; vertices.len()];
                for t in indices.chunks_exact(3) {
                    // As far as the cuff covers it.
                    if !t.iter().all(|&i| ours(joints[i as usize]) && vertices[i as usize].pos[2] < 0.022) { continue; }
                    // The triangles where the finger begins go with it.
                    let of = t.iter().filter(|&&i| index(joints[i as usize])).count();
                    if if finger { of == 0 } else { of > 0 } { continue; }
                    for &i in t {
                        let i = i as usize;
                        if place[i] == u32::MAX {
                            place[i] = out.vertices.len() as u32;
                            let v = vertices[i];
                            let p = Vec3::from(v.pos) + Vec3::from(v.normal) * 0.0009;
                            out.vertices.push(Vertex { pos: p.to_array(), normal: v.normal, uv: [p.x * 9.0, p.z * 9.0] });
                        }
                        out.indices.push(place[i]);
                    }
                }
            }
            out
        };
        let open = shape(0.0, 0.0, true);
        let tip = open.vertices.iter().map(|v| Vec3::from(v.pos)).min_by(|a, b| a.z.total_cmp(&b.z)).ok_or("an empty hand")?;
        // The tip's own middle, not the top of its nail.
        let tip = tip - Vec3::Y * 0.004;
        let sleeve = || {
            let x = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
            let put = |y: f32, z: f32| turned(x, Vec3::new(0.0, y, z) - tip);
            [
                loft(m.glove, &[ring(0.0, 0.0, 0.0, 0.031, 0.022, 2.2), ring(0.0, 0.012, 0.0, 0.034, 0.026, 2.2), ring(0.0, 0.040, 0.0, 0.037, 0.030, 2.2), ring(0.0, 0.046, 0.0, 0.033, 0.026, 2.2)], 28, put(0.0, 0.000)),
                loft(m.suit, &[ring(0.0, 0.0, 0.0, 0.034, 0.028, 2.0), ring(0.0, 0.006, 0.0, 0.040, 0.034, 2.0), ring(0.0, 0.10, 0.0, 0.045, 0.041, 2.0), ring(0.0, 0.19, 0.0, 0.050, 0.047, 2.0), ring(0.0, 0.20, 0.0, 0.040, 0.038, 2.0)], 28, put(-0.002, 0.034)),
            ]
        };
        Ok([false, true].map(|finger| (0..STEPS).map(|k| {
            let closed = k as f32 / (STEPS - 1) as f32;
            let mut skin = if finger { shape(0.0, closed, true) } else { shape(closed, 0.0, false) };
            for v in &mut skin.vertices { v.pos = (Vec3::from(v.pos) - tip).to_array(); }
            let mut out = vec![skin];
            if !finger { out.extend(sleeve()); }
            out
        }).collect()))
    };
    Ok([one(0)?, one(1)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_forefinger_points_until_the_trigger_bends_it() {
        let m = Kit { suit: 0, vest: 0, glove: 1, helmet: 0, visor: 0, rubber: 0, skin: 0, tape: 0 };
        for (side, hand) in hands(&m).unwrap().iter().enumerate() {
            let glove = |part: usize, k: usize| hand[part][k].iter().find(|p| p.material == 1).unwrap().vertices.iter().map(|v| Vec3::from(v.pos)).collect::<Vec<_>>();
            let front = |k: usize| glove(1, k).iter().fold(f32::MAX, |z, p| z.min(p.z));
            assert!(front(step(0.0)).abs() < 0.002 && front(step(1.0)) > 0.045, "{}", front(step(1.0)));
            let far = |k: usize| glove(0, k).iter().fold(f32::MAX, |z, p| z.min(p.z));
            assert!(far(step(1.0)) > far(step(0.0)) + 0.01, "the others close");
            // Every mesh of it is on the card: keep them few.
            assert!(hand.iter().flatten().flatten().map(|p| p.vertices.len()).sum::<usize>() < 40_000);
            // The thumb is on the inner side, the wrist behind.
            let open = glove(0, step(0.0));
            let inner = 1.0 - side as f32 * 2.0;
            let reach = |way: f32| open.iter().filter(|p| p.z > 0.02 && p.z < 0.12).fold(0.0f32, |x, p| x.max(p.x * way));
            assert!(reach(inner) > 0.02 && reach(-inner) > reach(inner), "{side}: thumb {}, other fingers {}", reach(inner), reach(-inner));
            assert!(open.iter().fold(0.0f32, |z, p| z.max(p.z)) < 0.24);
        }
    }
}
