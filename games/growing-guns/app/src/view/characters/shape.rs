//! What the body cards do to the drawn character: BIG HEAD, SLENDERMAN,
//! FLATFISH, CHONKY, the mushroom and the co-op archetypes. Applied to the
//! palette and the model transform every frame, so nothing is rebuilt.
use assets::skinned::Character;
use glam::{Affine3A, Mat4, Quat, Vec3};
use growing_guns::{Weapon, EYE, HALF_HEIGHT};
use std::f32::consts::PI;

/// Scale of the whole body around the point between its feet.
///
/// The simulation scales the hit ellipsoids and the eye around the middle of
/// the capsule, which keeps its size. The drawn body stands on the floor, so
/// its height is the one that puts its eyes at the player's camera. That also
/// keeps head and torso inside their hit ellipsoids.
pub(crate) fn body_scale(w: &Weapon) -> Vec3 {
    let around = w.body_scale.max(0.1) * w.body_scale_axes.max(Vec3::splat(0.1));
    around.with_y((HALF_HEIGHT + EYE * around.y) / (HALF_HEIGHT + EYE))
}

/// Model space (feet at the origin, +Z forward) to the world for a body
/// whose capsule is centred on `pos`.
pub(crate) fn body_transform(pos: Vec3, yaw: f32, w: &Weapon) -> Affine3A {
    Affine3A::from_scale_rotation_translation(body_scale(w), Quat::from_rotation_y(yaw + PI), pos - Vec3::Y * HALF_HEIGHT)
}

/// Top of the drawn head above the capsule's centre (name plates).
pub(crate) fn head_top(w: &Weapon) -> f32 {
    const NECK: f32 = 1.53;
    const CROWN: f32 = 1.83;
    let s = body_scale(w).y;
    s * (NECK + (CROWN - NECK) * w.head_scale.max(0.1)) - HALF_HEIGHT
}

fn warp(w: &Weapon, bone: &str) -> Vec3 {
    w.bone_warps.iter().find(|(name, _)| name == bone).map_or(Vec3::ONE, |(_, by)| by.max(Vec3::splat(0.1)))
}

/// A bone in the bind pose: its palette entry, its joint and its direction.
#[derive(Clone, Copy)]
struct Bone { index: usize, at: Vec3, along: Vec3 }

impl Bone {
    /// Bone scales have Y along the bone, as in the Godot rig.
    fn scaled(&self, along: f32, across: f32) -> Mat4 {
        let turn = Quat::from_rotation_arc(Vec3::Y, self.along);
        Mat4::from_translation(self.at) * Mat4::from_quat(turn)
            * Mat4::from_scale(Vec3::new(across, along, across))
            * Mat4::from_quat(turn.inverse()) * Mat4::from_translation(-self.at)
    }
}

pub(super) struct Shaper { neck: Bone, head: Bone, arms: [[Bone; 2]; 2] }

impl Shaper {
    pub fn bind(model: &Character) -> Result<Self, String> {
        let joint = |name: &str| model.joints().enumerate().find(|(_, (n, _))| *n == name)
            .map(|(i, (_, bind))| (i, bind.w_axis.truncate())).ok_or_else(|| format!("missing {name}"));
        let bone = |name: &str, child: &str| -> Result<Bone, String> {
            let (index, at) = joint(name)?;
            Ok(Bone { index, at, along: (joint(child)?.1 - at).normalize_or(Vec3::Y) })
        };
        let arm = |side: &str| -> Result<[Bone; 2], String> {
            Ok([bone(&format!("{side}Arm"), &format!("{side}ForeArm"))?, bone(&format!("{side}ForeArm"), &format!("{side}Hand"))?])
        };
        let (index, at) = joint("Head")?;
        Ok(Self { neck: bone("Neck", "Head")?, head: Bone { index, at, along: Vec3::Y }, arms: [arm("Left")?, arm("Right")?] })
    }

    /// Head size, neck length and arm thickness, on a posed palette. Call
    /// before `pose_face`, which hangs the face on the head.
    pub fn apply(&self, palette: &mut [Mat4], w: &Weapon) {
        let neck = warp(w, "Neck");
        if neck != Vec3::ONE {
            let before = palette[self.neck.index].transform_point3(self.head.at);
            palette[self.neck.index] *= self.neck.scaled(neck.y, (neck.x + neck.z) * 0.5);
            let after = palette[self.neck.index].transform_point3(self.head.at);
            palette[self.head.index] = Mat4::from_translation(after - before) * palette[self.head.index];
        }
        let head = w.head_scale.max(0.1);
        if head != 1.0 { palette[self.head.index] *= self.head.scaled(head, head); }
        for (arm, name) in self.arms.iter().zip(["LeftArm", "RightArm"]) {
            let by = warp(w, name);
            if by == Vec3::ONE { continue; }
            for bone in arm { palette[bone.index] *= bone.scaled(1.0, (by.x + by.z) * 0.5); }
        }
    }

    /// How much longer the arms are; the two-handed hold does the stretching.
    pub fn arm_length(w: &Weapon) -> f32 { (warp(w, "LeftArm").y + warp(w, "RightArm").y) * 0.5 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::{characters::Characters, guns::Guns};
    use growing_guns::{Player, World, DT};
    use render::Scene;

    /// `skin`: the middle and the area of every triangle of the head.
    struct Drawn { body: Vec<Vec3>, head: Vec<Vec3>, skin: Vec<(Vec3, f32)>, wrist_to_gun: [f32; 2], arm: f32, neck: f32 }

    impl Drawn {
        /// Reach from the feet's centre along x (side), y (up) and z.
        fn reach(points: &[Vec3]) -> Vec3 { points.iter().fold(Vec3::ZERO, |m, p| m.max(p.abs())) }
    }

    /// The vertices a card's owner is drawn with, about the capsule's centre,
    /// from the palette and transform of a real frame.
    fn draw(cards: &[&str], change: impl Fn(&mut Player)) -> (Drawn, Player) {
        let mut world = World::new_with(3, &[false, false], |w| w.modifier_chance = 0.0);
        let _scripts = crate::scripts::attach(&mut world).unwrap();
        world.release_cage();
        for id in cards { let card = world.cards.find(id).unwrap(); world.give(0, card); }
        change(&mut world.players[0]);
        let p = &mut world.players[0];
        (p.pos, p.yaw, p.pitch) = (Vec3::Y * HALF_HEIGHT, 0.0, 0.0);
        let mut scene = Scene::default();
        let mut c = Characters::load_roster(3, 2, &[]).unwrap();
        let mut guns = Guns::reserve(&mut scene, 2);
        for i in 0..2 { c.reserve_actor(&mut scene, i).unwrap(); }
        guns.tick(&world, DT);
        c.pose(&world, &[], 1.0, Some(&guns));
        let p = world.players[0].clone();
        let (model, palette) = (&c.models[0], &c.actors[0].palette);
        let xf = body_transform(p.pos, p.yaw, &p.weapon);
        let at = |name| xf.transform_point3(model.joint_position(name, palette).unwrap());
        let on_head: Vec<bool> = model.joints().map(|(n, _)| super::super::super::character_ragdoll::part(n) == 2 && n != "Neck").collect();
        let (mut body, mut head, mut skin) = (Vec::new(), Vec::new(), Vec::new());
        for (_, vertices, indices, dominant) in model.posed_surfaces(&mut scene, palette, xf) {
            for (v, &joint) in vertices.iter().zip(&dominant) {
                let v = Vec3::from(v.pos) - p.pos;
                body.push(v);
                if on_head[joint] { head.push(v); }
            }
            for t in indices.chunks_exact(3).filter(|t| t.iter().all(|&i| on_head[dominant[i as usize]])) {
                let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(vertices[t[k] as usize].pos) - p.pos);
                skin.push(((a + b + c) / 3.0, (b - a).cross(c - a).length() * 0.5));
            }
        }
        let gun = c.hands[0].unwrap();
        let grips = guns.contacts(0, 1.0).unwrap();
        let wrist_to_gun = [at("RightHand").distance(gun.transform_point3(grips.primary)), at("LeftHand").distance(gun.transform_point3(grips.magazine.lerp(grips.foregrip, grips.extension)))];
        (Drawn { wrist_to_gun, arm: at("LeftArm").distance(at("LeftForeArm")), neck: at("Neck").distance(at("Head")), body, head, skin }, p)
    }

    #[test]
    fn every_body_upgrade_changes_the_drawn_body() {
        let (normal, _) = draw(&[], |_| {});
        let size = |d: &Drawn| {
            let (lo, hi) = d.head.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
            (Drawn::reach(&d.body), hi.y, hi - lo)
        };
        let (_, top, head) = size(&normal);
        let (_, big_top, big_head) = size(&draw(&["big_head"], |_| {}).0);
        // The skin under the chin is shared with the neck, which stays: how
        // much of the height that is depends on the face.
        assert!((big_head / head - Vec3::splat(1.8)).abs().cmplt(Vec3::new(0.03, 0.13, 0.03)).all(), "BIG HEAD draws a head {:?} times as big", big_head / head);
        assert!(big_top > top + 0.1);

        let (slender, _) = draw(&["slenderman"], |_| {});
        let (_, tall, thin) = size(&slender);
        assert!(tall + HALF_HEIGHT > 1.3 * (top + HALF_HEIGHT), "SLENDERMAN stands {:.2} m tall", tall + HALF_HEIGHT);
        assert!((thin.x / head.x - 0.72).abs() < 0.01);
        assert!(slender.neck > 1.9 * normal.neck && slender.arm > 1.05 * normal.arm, "neck {} arm {}", slender.neck / normal.neck, slender.arm / normal.arm);

        let (_, flat_top, flat) = size(&draw(&["flatfish"], |_| {}).0);
        assert!((flat.x / head.x - 0.65).abs() < 0.01 && (flat.z / head.z - 1.45).abs() < 0.01, "FLATFISH {:?}", flat / head);
        assert!((flat_top - top).abs() < 0.001);

        let (_, chonky_top, chonky) = size(&draw(&["chonky"], |_| {}).0);
        assert!((chonky.x / head.x - 1.5).abs() < 0.01 && chonky_top > top + 0.35);
    }

    #[test]
    fn the_drawn_body_stands_on_the_floor_inside_its_hitboxes() {
        let mushroom = |p: &mut Player| { p.weapon.body_scale *= 3.0; p.weapon.head_scale *= 3.0; };
        let enemy = |scale: f32, axes: Vec3, head: f32| move |p: &mut Player| (p.weapon.body_scale, p.weapon.body_scale_axes, p.weapon.head_scale) = (scale, axes, head);
        let cases: Vec<(&str, (Drawn, Player))> = vec![
            ("normal", draw(&[], |_| {})),
            ("big_head", draw(&["big_head"], |_| {})),
            ("slenderman", draw(&["slenderman"], |_| {})),
            ("flatfish", draw(&["flatfish"], |_| {})),
            ("chonky", draw(&["chonky"], |_| {})),
            ("all", draw(&["big_head", "slenderman", "flatfish", "chonky"], |_| {})),
            ("mushroom", draw(&[], mushroom)),
            ("grunt", draw(&[], enemy(0.78, Vec3::ONE, 0.9))),
            ("sniper", draw(&[], enemy(0.92, Vec3::new(0.75, 1.6, 0.75), 1.0))),
        ];
        for (name, (drawn, p)) in &cases {
            let floor = drawn.body.iter().map(|v| v.y).fold(f32::MAX, f32::min) + HALF_HEIGHT;
            let (centre, radii, _) = p.hitboxes()[2];
            let centre = centre - p.pos;
            let middle = drawn.head.iter().sum::<Vec3>() / drawn.head.len() as f32;
            // By area: most of a head's vertices are in its ears, eyes and mouth,
            // and how many depends on how finely it is drawn. The least is a
            // grunt's, with 0.77 of the skin inside and the rest close by.
            let area = |grow: f32| drawn.skin.iter().filter(|(at, _)| ((*at - centre) / (radii * grow)).length() <= 1.0).map(|(_, area)| area).sum::<f32>();
            let inside = |grow: f32| area(grow) / area(f32::MAX);
            assert!(floor.abs() < 0.01, "{name}: the soles are {floor:.3} m off the floor");
            assert!(inside(1.0) > 0.75 && inside(1.25) > 0.99, "{name}: {:.2} of the head at {middle:.2} is inside its hitbox at {centre:.2}, {radii:.2}", inside(1.0));
            assert!(drawn.wrist_to_gun.iter().all(|d| *d < 0.03), "{name}: hands {:.3?} m off the gun", drawn.wrist_to_gun);
            let crown = drawn.head.iter().map(|v| v.y).fold(f32::MIN, f32::max);
            assert!((crown - head_top(&p.weapon)).abs() < 0.12 * p.weapon.head_scale.max(1.0) * body_scale(&p.weapon).y, "{name}: crown {crown:.2}, name plate over {:.2}", head_top(&p.weapon));
        }
    }

    /// A body keeps its card shape when it dies, and still comes to rest.
    #[test]
    fn a_reshaped_body_leaves_a_corpse_of_the_same_shape() {
        use physics::Physics;
        for id in ["big_head", "slenderman", "flatfish", "chonky"] {
            let mut world = World::new_with(3, &[false], |w| w.modifier_chance = 0.0);
            let _scripts = crate::scripts::attach(&mut world).unwrap();
            world.release_cage();
            let card = world.cards.find(id).unwrap();
            world.give(0, card);
            world.players[0].pos = Vec3::Y * HALF_HEIGHT;
            let mut c = Characters::load_roster(3, 1, &[]).unwrap();
            c.reserve_actor(&mut Scene::default(), 0).unwrap();
            let mut physics = Physics::new(Vec3::new(0.0, -20.0, 0.0), 60.0);
            physics.add_static(&kern::collide::YawBox::new(Vec3::new(0.0, -0.5, 0.0), Vec3::new(80.0, 1.0, 80.0), 0.0));
            let joints = |c: &Characters, xf: Affine3A| ["Head", "LeftHand", "LeftFoot"].map(|n| xf.transform_point3(c.models[0].joint_position(n, &c.actors[0].palette).unwrap()));
            world.players[0].alive = false;
            c.kill(&mut physics, 0, &world.players[0], Vec3::X, false).unwrap();
            let p = &world.players[0];
            let alive = joints(&c, body_transform(p.pos, p.yaw, &p.weapon));
            c.pose(&world, &[], 1.0, None);
            let dead = joints(&c, c.corpse_transform(0).unwrap());
            for (a, d) in alive.iter().zip(dead) { assert!(a.distance(d) < 0.001, "{id}: the body jumps from {a} to {d} at death"); }
            for _ in 0..600 { physics.step(); c.follow_physics(&physics); }
            c.pose(&world, &[], 1.0, None);
            for at in joints(&c, c.corpse_transform(0).unwrap()) { assert!(at.is_finite() && at.y > -0.4 && at.y < 1.2, "{id}: does not come to rest: {at}"); }
        }
    }
}
