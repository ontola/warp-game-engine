//! Seeded Warp Human players with the shared locomotion rig. Simulation still uses its capsule;
//! only small skin palettes are uploaded, once per actor rather than per view.
use assets::skinned::{ActorHandle, Character};
use glam::{Affine3A, Mat4, Quat, Vec3};
use growing_guns::{Event, World, DT};
use render::{Gpu, Renderer, Scene};
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
use std::path::PathBuf;
mod locomotion;
pub(crate) mod shape;
use locomotion::{Locomotion, Stride};
use super::character_ragdoll::Corpse;
use physics::Physics;

#[derive(Default)]
struct Motion { idle: f32, stride: Stride }

impl Motion {
    fn sample(&self, rig: &Locomotion, alpha: f32, palette: &mut [Mat4]) -> Mat4 {
        let alpha = alpha.clamp(0., 1.);
        rig.pose(&self.stride, alpha, (self.idle + (alpha - 1.) * DT).max(0.), palette)
    }
}

/// The shared CC0 standing idle on one model, for tools and pose snapshots
/// that do not run the simulation (gore chunks, gun review, animation window).
pub(crate) struct Standing(Locomotion);

impl Standing {
    pub(crate) fn bind(model: &Character) -> Result<Self, String> { Ok(Self(Locomotion::bind(model)?)) }
    /// Poses `palette` at `idle` seconds into the idle and returns the grip
    /// socket (right hand) in model space.
    pub(crate) fn pose(&self, idle: f32, palette: &mut [Mat4]) -> Vec3 {
        Motion { idle, ..Default::default() }.sample(&self.0, 1., palette).w_axis.truncate()
    }
}

/// One standing pose and its grip socket.
pub(crate) fn standing_pose(model: &Character, idle: f32) -> Result<(Vec<Mat4>, Vec3), String> {
    let mut palette = vec![Mat4::IDENTITY; model.joint_count];
    let hand = Standing::bind(model)?.pose(idle, &mut palette);
    Ok((palette, hand))
}

struct Actor { arms: Option<body::reach::TwoHandHold>, handle: ActorHandle, palette: Vec<Mat4>, motion: Motion,
    corpse: Option<Corpse>, corpse_transform: Option<Affine3A>, velocity: Vec3 }

/// A player's body turned to lava (Godot `_apply_lava_body`): the same
/// character drawn in the lava material, posed like the corpse.
struct LavaTwin { handle: ActorHandle, palette: Vec<Mat4> }

/// Merge distance for the rigid pieces, metres.
const RIGID_CELL: f32 = 0.035;

pub struct Characters {
    locomotion: Locomotion,
    shaper: shape::Shaper,
    animation: crate::hand_animation::HandAnimation,
    models: Vec<Character>,
    actors: Vec<Actor>,
    /// Each actor's `Scene::rigid_models` index, when drawn as rigid pieces.
    pieces: Vec<usize>,
    /// Each model's index there, built once.
    rigid_meshes: Vec<Option<usize>>,
    /// This frame's characters for the renderer.
    rigid_frame: Vec<render::scene::RigidActor>,
    lava: Vec<Option<LavaTwin>>,
    pub hands: Vec<Option<Affine3A>>,
}

#[cfg(test)]
mod tests {
    #[test]
    fn warp_players_keep_their_identity_and_animation_rig() {
        use render::humans::{Constraints, Instance};
        let rig = load_rig().unwrap();
        let (pose, _) = standing_pose(&rig, 0.18).unwrap();
        let geometry = |seed| {
            let person = Instance::person(seed, Vec3::ZERO, 0., &Constraints { height_m: Some(1.8), shirt: None });
            let model = rig.warp_human(&person).unwrap();
            let mut scene = Scene::default();
            model.add_actor(&mut scene, Affine3A::IDENTITY).unwrap();
            for influence in &scene.skinning.actors[0].influences {
                assert!((influence.weights.iter().sum::<f32>() - 1.).abs() < 0.0001);
                assert!(influence.weights.iter().all(|&w| w >= 0.));
            }
            let vertices: Vec<_> = model.posed_surfaces(&mut scene, &pose, Affine3A::IDENTITY)
                .into_iter().flat_map(|(_, vertices, _, _)| vertices.into_iter().map(|v| v.pos)).collect();
            assert!(vertices.iter().all(|p| Vec3::from(*p).is_finite()));
            vertices
        };
        let first = geometry(600);
        assert_eq!(first, geometry(600));
        assert!(first != geometry(601));
    }

    #[test]
    fn blink_and_gaze_follow_the_fitted_head() {
        let person = render::humans::Instance::person(73, Vec3::ZERO, 0., &Default::default());
        let rig = load_rig().unwrap();
        let model = rig.warp_human_player(&person, None).unwrap();
        let (mut pose, _) = standing_pose(&model, 0.5).unwrap();
        let joint = |name| model.joints().position(|(n, _)| n == name).unwrap();
        let head = Mat4::from_rotation_translation(Quat::from_rotation_y(0.4), Vec3::new(2., 1., 3.));
        pose[joint("Head")] = head;
        // The blink schedule is the engine's (assets warp_human `expression`):
        // find the most open and the most closed lids over eight seconds.
        let lid = |pose: &mut Vec<Mat4>, t: f32| { model.pose_face(pose, t); (head.inverse() * pose[joint("LidYn")]).w_axis.y };
        let times: Vec<f32> = (0..8 * 240).map(|k| k as f32 / 240.).collect();
        let heights: Vec<f32> = times.iter().map(|&t| lid(&mut pose, t)).collect();
        let at = |best: fn(f32, f32) -> bool| times[(0..times.len()).fold(0, |b, k| if best(heights[k], heights[b]) { k } else { b })];
        let open = at(|a, b| a > b);
        let closed = at(|a, b| a < b);
        model.pose_face(&mut pose, open);
        // Open lids rest a little past the cooked neutral (assets warp_human
        // LID_OPEN): the lower-lid joint moves up, without turning.
        let rest = head.inverse() * pose[joint("LidYn")];
        assert!(rest.w_axis.y > 0. && rest.w_axis.truncate().length() < 0.02, "{rest}");
        assert!(glam::Mat3::from_mat4(rest).abs_diff_eq(glam::Mat3::IDENTITY, 1e-5));
        model.pose_face(&mut pose, closed);
        let travel = head.inverse() * pose[joint("LidYn")];
        assert!(travel.w_axis.y < -0.02, "{travel}");
        for eye in ["LeftEye","RightEye"] {
            let i = joint(eye);
            let pivot = model.joints().nth(i).unwrap().1.w_axis.truncate();
            assert!(pose[i].transform_point3(pivot).distance(head.transform_point3(pivot)) < 1e-5);
            assert!(!pose[i].abs_diff_eq(head, 1e-3));
        }
        let mut scene = Scene::default();
        model.add_actor(&mut scene, Affine3A::IDENTITY).unwrap();
        let influences = &scene.skinning.actors[0].influences;
        assert!(influences.iter().any(|v| v.joints.iter().zip(v.weights).any(|(&j,w)| j as usize == joint("LidYn") && w > 0.2)));
        for v in influences {
            assert!((v.weights.iter().sum::<f32>() - 1.).abs() < 1e-4);
            assert!(v.weights.iter().all(|&w| w >= 0.));
        }
    }

    #[test]
    fn profile_tints_and_reload_follow_the_rendered_player() {
        use crate::party::PlayerColors;
        use super::super::guns::Guns;
        let shirt = [0.12, 0.76, 0.22];
        let skin = [0.56, 0.32, 0.18];
        let profiles = [PlayerColors { shirt: Some(shirt), skin: Some(skin) }];
        let mut c = Characters::load_roster(52, 2, &profiles).unwrap();
        let model = &c.models[0];
        let rest = vec![Mat4::IDENTITY; model.joint_count];
        let point = |n| model.joint_position(n, &rest).unwrap();
        let shoulder_width = point("LeftArm").distance(point("RightArm"));
        assert!((0.30..0.44).contains(&shoulder_width), "shoulders {shoulder_width:.3} m");
        let arm = point("LeftArm").distance(point("LeftForeArm"));
        let forearm = point("LeftForeArm").distance(point("LeftHand"));
        let mut scene = Scene::default();
        let materials = c.models[0].surface_materials(&mut scene);
        let other = c.models[1].surface_materials(&mut scene);
        let has_color = |ids: &[u32], rgb: [f32; 3]| {
            let linear = Vec3::from(rgb.map(|x| ((x + 0.055) / 1.055).powf(2.4)));
            ids.iter().any(|&i| Vec3::from(scene.materials[i as usize].tint).distance(linear) < 0.005)
        };
        assert!(has_color(&materials, shirt) && has_color(&materials, skin));
        // Hair and brows are not profile tints: since 18 November the hair is
        // strands with its own groom tint and the brows grey with age
        // (assets warp_human), so they are no longer surface materials to
        // compare here.
        assert!(!has_color(&other, skin));
        c.reserve_actor(&mut scene, 0).unwrap();
        let mut world = World::new(52, &[false, true]);
        let mut guns = Guns::reserve(&mut scene, 2);
        c.pose(&world, &[], 1., Some(&guns));
        assert!(c.hands[0].is_none(), "the spectator is not gripping a rifle");
        world.release_cage();
        guns.tick(&world, DT);
        for duration_scale in [1., 2.] {
            let p = &mut world.players[0];
            p.reloading = true;
            p.weapon.reload_mult = duration_scale;
            p.rifle_cd = p.weapon.reload_time() * 0.6;
            let reload = crate::gun::Reload::sample(p, 1.);
            assert!((reload.hand_drop - 0.228).abs() < 0.001);
            let xf = model_transform(p.pos, p.yaw);
            c.pose(&world, &[], 1., Some(&guns));
            let posed = |name| c.models[0].joint_position(name, &c.actors[0].palette).unwrap();
            let wrist = posed("LeftHand");
            assert!((posed("LeftArm").distance(posed("LeftForeArm")) - arm).abs() < 0.001);
            assert!((posed("LeftForeArm").distance(wrist) - forearm).abs() < 0.001);
            let mag = guns.contacts(0, 1.).unwrap().magazine - Vec3::Y * reload.hand_drop;
            let error = xf.transform_point3(wrist).distance(c.hands[0].unwrap().transform_point3(mag));
            assert!(error < 0.02, "reload wrist missed magazine by {error:.3} m");
        }
        world.players[0].reloading = false;
        assert_eq!(crate::gun::Reload::sample(&world.players[0], 0.5).hand_drop, 0.);
    }

    #[test]
    fn simplified_humans_keep_their_skin_and_cost_less() {
        for (keep, error) in [(0.5, 0.004), (0.25, 0.006), (0.15, 0.01), (0.1, 0.02)] {
            let mut model = preview_model(3).unwrap();
            let full = model.triangles;
            let left = model.simplify(keep, error);
            println!("keep {keep} error {error}: {left} of {full} triangles");
            assert!(left * 10 > full / 10 && left < full);
        }
    }

    #[test]
    fn rigid_pieces_are_a_fraction_of_the_model_and_follow_real_joints() {
        for name in [3, 52] {
            let model = preview_model(name).unwrap();
            let parts = model.rigid_parts(super::RIGID_CELL);
            let triangles: usize = parts.iter().map(|p| p.indices.len() / 3).sum();
            println!("{name}: {} parts, {triangles} of {} triangles", parts.len(), model.triangles);
            assert!(triangles > 500 && triangles * 2 < model.triangles, "{name}: {triangles} of {}", model.triangles);
            assert!(parts.iter().all(|p| p.joint < model.joint_count && p.indices.iter().all(|i| (*i as usize) < p.positions.len())));
        }
    }

    use super::*;

    #[test]
    fn reused_enemy_and_round_reset_release_the_old_skin_rig() {
        let mut c = Characters::load_roster(3, 1, &[]).unwrap();
        let mut scene = Scene::default();
        c.reserve_actor(&mut scene, 0).unwrap();
        let mut world = World::new(3, &[false, true, true]);
        world.release_cage();
        let mut physics = Physics::new(Vec3::new(0.0, -20.0, 0.0), 60.0);
        world.players[0].alive = false;
        c.kill(&mut physics, 0, &world.players[0], Vec3::X, false).unwrap();
        physics.step(); c.follow_physics(&physics);
        c.pose(&world, &[], 1.0, None);
        assert!(c.corpse_transform(0).is_some());
        assert_eq!(physics.body_count(), 11);
        world.players[0].alive = true;
        c.tick(&world, &mut physics);
        c.pose(&world, &[], 1.0, None);
        assert_eq!(physics.body_count(), 0);
        assert!(c.corpse_transform(0).is_none() && c.hands[0].is_some());
        world.players[0].alive = false;
        c.kill(&mut physics, 0, &world.players[0], Vec3::X, true).unwrap();
        c.reset(&mut physics);
        assert_eq!(physics.body_count(), 0);
        assert_eq!(physics.world.impulse_joints.len(), 0);
        assert_eq!(scene.skinning.actors.len(), 1, "reusing a player never aliases or allocates another skin");
    }
}

pub(crate) use shape::body_transform;

pub fn model_transform(pos: Vec3, yaw: f32) -> Affine3A {
    Affine3A::from_rotation_translation(
        Quat::from_rotation_y(yaw + std::f32::consts::PI), pos - Vec3::Y * 0.9)
}

// Roster bind pose: left fingers extend along +X, the back of the
// hand faces +Y. Turn the palm inward against the side of the attachment.
pub(crate) fn grip_rotation(pitch: f32) -> Quat {
    Quat::from_rotation_x(-pitch) * Quat::from_mat3(&glam::Mat3::from_cols(Vec3::Z, Vec3::X, Vec3::Y))
}

fn load_rig() -> Result<Character, String> {
    let file = "player-rig.json";
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    return Character::load_animation_rig(&std::path::Path::new(crate::web::ROOT).join("assets/characters").join(file));
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
    let dir = if let Some(dir) = std::env::var_os("GG_CHARACTERS") {
        if dir == "off" { return Err("primitive roster selected".into()); }
        PathBuf::from(dir)
    } else {
        let packaged = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.join("assets/characters")));
        packaged.filter(|p| p.join(file).is_file())
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/characters"))
    };
    Character::load_animation_rig(&dir.join(file))
    }
}

/// Fit the review model to the clip bind pose used by the animation tools.
pub(crate) fn preview_model(seed: u64) -> Result<Character, String> {
    let person = super::pov_arms::roster_person(seed, 0, Default::default());
    load_rig()?.warp_human(&person)
}

/// The seeded person of one seat, fitted to the player rig.
fn fit_player(rig: &Character, seed: u64, slot: usize, profile: crate::party::PlayerColors) -> Result<Character, String> {
    render::precook::scope(&crate::precook::player_key("body", seed, slot, profile), || {
        let person = super::pov_arms::roster_person(seed, slot, profile);
        let mut model = rig.warp_human_player(&person, profile.skin)?;
        let g = crate::graphics::get();
        if g.character_keep < 1.0 { model.simplify(g.character_keep, g.character_error); }
        Ok(model)
    })
}

/// The roster's models, `pause`d between people: in a browser the page draws then.
#[cfg(target_arch = "wasm32")]
pub(super) async fn fit_roster_slowly(seed: u64, count: usize, colors: &[crate::party::PlayerColors], pause: impl AsyncFn()) -> Result<Vec<Character>, String> {
    let rig = load_rig()?;
    let mut models = Vec::with_capacity(count);
    for slot in 0..count {
        models.push(fit_player(&rig, seed, slot, colors.get(slot).copied().unwrap_or_default())?);
        pause().await;
    }
    Ok(models)
}

/// [`fit_player`] alone, for a job made ahead (crate::precook).
pub(super) fn cook_player(seed: u64, slot: usize, profile: crate::party::PlayerColors) -> Result<Character, String> {
    fit_player(&load_rig()?, seed, slot, profile)
}

impl Characters {
    pub(crate) fn load_roster(seed: u64, count: usize, colors: &[crate::party::PlayerColors]) -> Result<Self, String> {
        let rig = load_rig()?;
        let models = (0..count).map(|slot| fit_player(&rig, seed, slot, colors.get(slot).copied().unwrap_or_default())).collect::<Result<Vec<_>, _>>()?;
        Self::with_models(seed, models)
    }

    /// The roster of players already fitted ([`fit_roster_slowly`]).
    pub(super) fn with_models(seed: u64, models: Vec<Character>) -> Result<Self, String> {
        let count = models.len();
        let locomotion = Locomotion::bind(models.first().ok_or("empty player roster")?)?;
        let shaper = shape::Shaper::bind(&models[0])?;
        crate::say(&format!("characters: {count} seeded Warp Humans, roster seed {seed}, {} triangles each", models[0].triangles));
        Ok(Self { locomotion, shaper, animation: crate::hand_animation::HandAnimation::load()?, rigid_meshes: vec![None; count], pieces: Vec::new(), rigid_frame: Vec::new(), models, actors: Vec::new(), lava: Vec::new(), hands: Vec::new() })
    }

    pub fn models(&self) -> &[Character] { &self.models }

    pub fn reserve_actor(&mut self, scene: &mut Scene, player: usize) -> Result<usize, String> {
        let model = &self.models[player % self.models.len()];
        // Articulated poses extend outside the authored locomotion bounds.
        let handle = model.add_actor_with_bounds(scene, model_transform(Vec3::new(0.0, -500.0, 0.0), 0.0),
            model.min.min(Vec3::splat(-4.0)), model.max.max(Vec3::splat(4.0)))?;
        let palette = vec![Mat4::IDENTITY; model.joint_count];
        let mesh = handle.mesh;
        let arms = body::reach::TwoHandHold::bind(model.joints());
        self.actors.push(Actor { arms, handle, palette, motion: Motion::default(),
            corpse: None, corpse_transform: None, velocity: Vec3::ZERO });
        self.hands.push(None);
        Ok(mesh)
    }

    /// Player `player` as rigid pieces, one draw in the minimum renderer.
    pub fn reserve_rigid(&mut self, scene: &mut Scene, player: usize) -> Result<(), String> {
        use render::{cluster::Vertex, scene::RigidModel};
        let k = player % self.models.len();
        let model = &self.models[k];
        if self.rigid_meshes[k].is_none() {
            let mut whole = RigidModel::default();
            for part in model.rigid_parts(RIGID_CELL) {
                let material = scene.add_material(render::scene::Material { tint: part.tint, layer: -1, roughness: 0.7, flags: 0, scale: 1.0, metal: 0.0 });
                let base = whole.vertices.len() as u32;
                whole.vertices.extend(part.positions.iter().zip(&part.normals).map(|(p, n)| Vertex { pos: p.to_array(), normal: n.to_array(), uv: [part.joint as f32, material as f32] }));
                whole.indices.extend(part.indices.iter().map(|i| i + base));
            }
            scene.rigid_models.push(whole);
            self.rigid_meshes[k] = Some(scene.rigid_models.len() - 1);
        }
        let palette = vec![Mat4::IDENTITY; model.joint_count];
        let handle = ActorHandle { actor: 0, instance: 0, mesh: 0 };
        let arms = body::reach::TwoHandHold::bind(model.joints());
        self.actors.push(Actor { arms, handle, palette, motion: Motion::default(), corpse: None, corpse_transform: None, velocity: Vec3::ZERO });
        self.pieces.push(self.rigid_meshes[k].unwrap());
        self.hands.push(None);
        Ok(())
    }

    /// This frame's rigid characters, after `pose`: `hide` holds each player's
    /// views to hide them in (their own body).
    pub fn pose_rigid(&mut self, world: &World, prev: &[crate::view::Pose], alpha: f32, hide: &[u8], guns: &super::guns::Guns) {
        self.rigid_frame.clear();
        for (i, (model, actor)) in self.pieces.iter().zip(&self.actors).enumerate() {
            let body = world.players.get(i).and_then(|p| if p.alive && !p.ghost {
                let drawn = crate::view::pose(world, i, prev, alpha);
                Some(body_transform(drawn.pos + Vec3::Y * guns.crowd_lift(i, world.entrance_flight_at(alpha)), drawn.yaw, &p.weapon))
            } else { actor.corpse_transform });
            let Some(transform) = body else { continue };
            self.rigid_frame.push(render::scene::RigidActor { model: *model, transform, palette: actor.palette.clone(), hidden_views: hide.get(i).copied().unwrap_or(0) });
        }
    }

    /// A lava twin per actor while the renderer has skinning room left
    /// (after every player has its own actor). Their instances start hidden.
    pub fn reserve_lava(&mut self, scene: &mut Scene, material: u32) {
        if !self.pieces.is_empty() { return; }
        self.lava = (0..self.actors.len()).map(|i| {
            let model = &self.models[i % self.models.len()];
            let handle = model.add_actor_with_material(scene, model_transform(Vec3::new(0.0, -500.0, 0.0), 0.0), Some(material)).ok()?;
            scene.instances[handle.instance].cluster_count=0;
            Some(LavaTwin { handle, palette: vec![Mat4::IDENTITY; model.joint_count] })
        }).collect();
    }

    /// Select the lava twin that follows the sinking player.
    /// Returns the twin's instance and mesh (to place), None without room
    /// for one.
    pub fn lava_twin(&mut self, i: usize) -> Option<(usize, usize)> {
        let twin = self.lava.get(i)?.as_ref()?;
        self.hands[i] = None;
        Some((twin.handle.instance, twin.handle.mesh))
    }

    pub(super) fn pose_lava_twin(&mut self, i: usize, w: &growing_guns::Weapon, [right, left]: [Vec3; 2]) {
        let Some(twin) = self.lava.get_mut(i).and_then(Option::as_mut) else { return };
        let actor = &mut self.actors[i];
        actor.motion.sample(&self.locomotion, 1., &mut twin.palette);
        self.shaper.apply(&mut twin.palette, w);
        if let Some(arms) = &mut actor.arms {
            arms.set_arm_length(shape::Shaper::arm_length(w));
            arms.apply(&mut twin.palette, right, left);
        }
        self.models[i % self.models.len()].pose_face(&mut twin.palette, actor.motion.idle);
    }

    /// Instance and mesh of every lava twin (to hide).
    pub fn lava_instances(&self) -> Vec<(usize, usize)> { self.lava.iter().flatten().map(|t| (t.handle.instance, t.handle.mesh)).collect() }

    pub fn reset(&mut self, physics: &mut Physics) {
        for actor in &mut self.actors {
            if let Some(mut corpse) = actor.corpse.take() { corpse.rig.remove(physics); }
            actor.corpse_transform = None;
            actor.motion = Motion::default();
            actor.velocity = Vec3::ZERO;
        }
        self.hands.fill(None);
    }

    pub fn tick(&mut self, world: &World, physics: &mut Physics) {
        for (i, (actor, p)) in self.actors.iter_mut().zip(&world.players).enumerate() {
            if !p.alive { continue; }
            // A reused co-op enemy seat gets a fresh animated body, not a
            // second instance sharing its old corpse's deforming vertex range.
            if let Some(mut corpse) = actor.corpse.take() {
                corpse.rig.remove(physics);
                actor.corpse_transform = None;
                actor.motion = Motion::default();
            }
            actor.velocity = p.vel;
            let m = &mut actor.motion;
            m.idle += DT;
            let jumped = world.events.iter().any(|e| matches!(e, Event::Jump { player } if *player == i));
            let in_stands = world.awaiting_rifle(i) && world.entrance_flight() == 0.;
            self.locomotion.advance(&mut m.stride, p.pos, p.yaw, p.vel.y, p.on_floor || in_stands, jumped);
        }
    }

    pub fn pose(&mut self, world: &World, prev: &[crate::view::Pose], alpha: f32, guns: Option<&super::guns::Guns>) {
        for (i, actor) in self.actors.iter_mut().enumerate() {
            let Some(p) = world.players.get(i) else {
                actor.corpse_transform = None;
                self.hands[i] = None;
                continue;
            };
            if !p.alive {
                actor.corpse_transform = actor.corpse.as_ref().map(|c| c.pose(alpha, &mut actor.palette));
                self.hands[i] = None;
                continue;
            }
            let model = &self.models[i % self.models.len()];
            let m = &actor.motion;
            let socket = m.sample(&self.locomotion, alpha, &mut actor.palette);
            let drawn = crate::view::pose(world, i, prev, alpha);
            let body = body_transform(drawn.pos, drawn.yaw, &p.weapon);
            if let Some(arms) = &mut actor.arms { arms.set_arm_length(shape::Shaper::arm_length(&p.weapon)); }
            if let Some(pose) = guns.and_then(|guns| guns.spectator(i)) {
                let weight = 1. - super::pov_arms::ease(0., 0.16, world.entrance_flight_at(alpha));
                self.locomotion.cheer(&mut actor.palette, pose, weight);
            }
            self.locomotion.look(&mut actor.palette, drawn.pitch);
            self.shaper.apply(&mut actor.palette, &p.weapon);
            model.pose_face(&mut actor.palette, (m.idle + (alpha - 1.) * DT).max(0.));
            if world.awaiting_rifle(i) {
                if let (Some(arms), Some(guns)) = (&actor.arms, guns) {
                    let wrists = guns.entrance_wrists(i, world.entrance_flight_at(alpha));
                    let [right, left] = wrists.map(|wrist| {
                        let offset = wrist.translation;
                        Vec3::new(-offset.x, growing_guns::EYE + growing_guns::HALF_HEIGHT + offset.y, -offset.z)
                    });
                    arms.apply(&mut actor.palette, right, left);
                }
                self.hands[i] = None;
                continue;
            }
            let hand = body.transform_point3(socket.w_axis.truncate());
            self.hands[i] = Some(if let (Some(arms), Some(contacts)) = (&actor.arms, guns.and_then(|g| g.contacts(i, alpha))) {
                let (support, roll) = self.animation.pose(contacts, (world.tick as f32 + alpha) * DT);
                let reload = crate::gun::Reload::sample(p, alpha);
                let reach = reload.reach;
                let pitch = drawn.pitch + reload.tilt;
                let hand = hand + Quat::from_rotation_y(drawn.yaw) * (reload.lift * 0.55);
                let support = support.lerp(contacts.magazine - Vec3::Y * reload.hand_drop, reach);
                let base = super::guns::Guns::held_transform(hand, drawn.yaw, pitch, contacts.primary);
                // Both contacts go into model space, so a stretched body still
                // reaches the unscaled gun.
                let into = body.inverse();
                let wrist = arms.apply(&mut actor.palette, into.transform_point3(hand), into.transform_point3(base.transform_point3(support)));
                let pitch_rotation = Quat::from_rotation_x(-pitch);
                arms.orient_primary(&mut actor.palette, pitch_rotation * self.locomotion.palms[0]);
                arms.orient_support(&mut actor.palette, pitch_rotation * Quat::from_rotation_z(roll * (1. - reach)) * self.locomotion.palms[1]);
                super::guns::Guns::held_transform(body.transform_point3(wrist), drawn.yaw, pitch, contacts.primary)
            } else { super::guns::Guns::held_transform(hand, drawn.yaw, drawn.pitch, guns.and_then(|g| g.contacts(i, alpha)).map_or(Vec3::ZERO, |c| c.primary)) });
        }
    }

    pub fn kill(&mut self, physics: &mut Physics, player: usize, p: &growing_guns::Player, direction: Vec3, headless: bool) -> Result<(), String> {
        let actor = self.actors.get_mut(player).ok_or("missing skinned actor")?;
        if let Some(mut corpse) = actor.corpse.take() { corpse.rig.remove(physics); }
        let model = &self.models[player % self.models.len()];
        // Use the current simulated animation even if no frame was drawn since
        // the last tick (headless runs and multiple simulation ticks per draw).
        actor.motion.sample(&self.locomotion, 1., &mut actor.palette);
        self.locomotion.look(&mut actor.palette, p.pitch);
        self.shaper.apply(&mut actor.palette, &p.weapon);
        model.pose_face(&mut actor.palette, actor.motion.idle);
        actor.corpse = Some(Corpse::spawn(model, &actor.palette, body_transform(p.pos, p.yaw, &p.weapon), actor.velocity, direction, player, headless, physics)?);
        self.hands[player] = None;
        Ok(())
    }

    pub fn follow_physics(&mut self, physics: &Physics) {
        for actor in &mut self.actors { if let Some(c) = &mut actor.corpse { c.rig.update(physics); } }
    }

    pub fn corpse_transform(&self, player: usize) -> Option<Affine3A> {
        self.actors.get(player).and_then(|a| a.corpse_transform)
    }

    pub fn corpse_bodies(&self, bodies: &mut Vec<physics::Body>) {
        for actor in &self.actors {
            if let Some(c) = &actor.corpse {
                bodies.extend((0..c.rig.len()).map(|i| c.rig.body(i)));
            }
        }
    }

    pub fn ragdolls(&self) -> impl Iterator<Item = [f32; 3]> + '_ {
        self.actors.iter().filter_map(|a| a.corpse.as_ref()).map(|c| c.rig.root_position(1.0).to_array())
    }

    pub fn flush(&self, gpu: &Gpu, renderer: &Renderer) -> Result<(), String> {
        if !self.pieces.is_empty() { renderer.set_rigid_actors(gpu, &self.rigid_frame); return Ok(()); }
        // Actors are reserved consecutively into the scene's skinning table:
        // the players', then their lava twins.
        debug_assert!(self.actors.iter().map(|a| a.handle.actor).chain(self.lava.iter().flatten().map(|t| t.handle.actor)).enumerate().all(|(i, actor)| actor == i));
        renderer.set_skinning_palettes(gpu, self.actors.iter().map(|actor| actor.palette.as_slice())
            .chain(self.lava.iter().flatten().map(|twin| twin.palette.as_slice())).collect::<Vec<_>>().into_iter())
    }
}
