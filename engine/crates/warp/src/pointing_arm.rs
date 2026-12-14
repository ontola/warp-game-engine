//! An opt-in, panel-local pose of the player's fitted right arm. This builds
//! one ordinary generated mesh without reserving or posing another actor.
use crate::world::{Look, Spawn, World, geometry::MeshPart};
use glam::{Mat3, Quat, Vec3};
use render::{cluster::Vertex, humans::{BodyVertex, Instance, hand_frame}};

// hm08's right side is negative X. These are the same normalized anatomical
// landmarks as ARM_POINTS and the knuckle line in render::humans::geometry.
const SHOULDER: Vec3 = Vec3::new(-0.1008, 0.805, -0.012);
const ELBOW: Vec3 = Vec3::new(-0.1878, 0.6994, -0.0132);
const WRIST: Vec3 = Vec3::new(-0.259, 0.637, 0.084);
const KNUCKLE: Vec3 = Vec3::new(-0.276, 0.603, 0.128);

fn frame(along: Vec3, back: Vec3) -> Quat {
    let x = along.normalize();
    let z = x.cross(back).normalize();
    Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z))
}

fn ease(a: f32, b: f32, value: f32) -> f32 {
    let t = ((value - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Palm space: +X along the fingers, +Y out of the back of the hand, -Z
// towards the thumb. Keep the index extended, with a slight bend at its
// last joint. The three other fingers roll around the inside of the palm.
fn fingers(p: Vec3) -> (Vec3, Quat) {
    if p.z < -0.019 && p.y < -0.009 && p.x > -0.036 {
        let thumb = Vec3::new(-0.034, -0.016, p.z);
        let lift = 0.51 * ease(-0.036, -0.018, p.x) * ease(0.019, 0.027, -p.z)
            * ease(0.009, 0.015, -p.y);
        let q = Quat::from_rotation_z(lift);
        return (thumb + q * (p - thumb), q);
    }
    if p.x <= -0.018 { return (p, Quat::IDENTITY); }
    if p.z < -0.010 {
        let joint = Vec3::new(0.025, 0., p.z);
        let q = Quat::from_rotation_z(-0.12 * ease(0.023, 0.029, p.x));
        return (joint + q * (p - joint), q);
    }
    // The knuckle line recedes towards the little finger. Starting each
    // bend there leaves the index clear and folds the tips towards the
    // wrist. Cup the outer edge inwards instead of splaying it sideways.
    let outer = ease(0.003, 0.031, p.z);
    let crease = -0.013 - 0.005 * outer;
    let distance = p.x - crease;
    if distance <= 0. { return (p, Quat::IDENTITY); }
    let radius = 0.0125;
    let angle = (distance * ease(-0.010, -0.005, p.z) / radius).min(3.23);
    let q = Quat::from_rotation_z(-angle);
    let across = p.z - 0.008 * outer * ease(-0.009, 0.030, p.x);
    let axis = Vec3::new(crease, -radius, across);
    (axis + q * Vec3::new(distance - radius * angle, p.y + radius, 0.), q)
}

struct Pose {
    palm: Quat,
    hand: Quat,
    forearm: Quat,
    upper: Quat,
}

impl Pose {
    fn new() -> Self {
        let palm = hand_frame(false);
        let index = KNUCKLE + palm * Vec3::new(0.040, -0.002, -0.022);
        // Panel coordinates: the camera is on +Z, the elbow leaves the
        // frame at bottom right. Transport the wrist's twist up the arm.
        let hand = frame(Vec3::new(-0.051, 0.138, -0.102), Vec3::new(-0.18, 0.23, 0.88))
            * frame(index - WRIST, palm * Vec3::Y).inverse();
        let aim = |q: Quat, bone: Vec3, target: Vec3| {
            Quat::from_rotation_arc((q * bone).normalize(), target.normalize()) * q
        };
        let forearm = aim(hand, ELBOW - WRIST, Vec3::new(0.105, -0.165, 0.15));
        let upper = aim(forearm, SHOULDER - ELBOW, Vec3::new(0.14, -0.10, 0.17));
        Self { palm, hand, forearm, upper }
    }

    fn vertex(&self, v: &BodyVertex) -> Vertex {
        let p = v.position;
        let local = self.palm.inverse() * (p - KNUCKLE);
        let wrist = ease(-0.075, -0.046, local.x);
        let (point, bend) = fingers(local);
        let hand = self.hand * (KNUCKLE - WRIST + self.palm * point);
        let forearm = self.forearm * (p - WRIST);
        let upper = self.forearm * (ELBOW - WRIST) + self.upper * (p - ELBOW);
        let fore = v.limb_weights[1];
        let pos = upper.lerp(forearm, fore).lerp(hand, fore * wrist);
        let n = v.normal;
        let palm_normal = self.hand * self.palm * bend * self.palm.inverse() * n;
        let normal = (self.upper * n).lerp(self.forearm * n, fore)
            .lerp(palm_normal, fore * wrist).normalize_or(n);
        Vertex { pos: pos.into(), normal: normal.into(), uv: v.uv }
    }
}

fn parts(person: &Instance, skin: [f32; 3]) -> Vec<MeshPart> {
    let (body, faces) = person.fitted_mesh(false);
    let pose = Pose::new();
    let mut parts = Vec::new();
    let mut remap = vec![u32::MAX; body.len()];
    let mut tip = Vec3::splat(f32::INFINITY);
    for (tag, color, roughness) in [(4, skin, 0.54), (12, person.shirt_color(), 0.83)] {
        let mut part = MeshPart {
            look: Look { color, roughness, ..Default::default() },
            vertices: Vec::new(), indices: Vec::new(),
        };
        for tri in faces.chunks_exact(3) {
            let ids = [tri[0], tri[1], tri[2]].map(|i| i as usize);
            if !ids.iter().all(|&i| {
                let v = &body[i];
                v.material == tag && v.position.x < -0.10 && v.limb_weights[0] > 0.25
            }) { continue; }
            for i in ids {
                if remap[i] == u32::MAX {
                    let vertex = pose.vertex(&body[i]);
                    let local = pose.palm.inverse() * (body[i].position - KNUCKLE);
                    if tag == 4 && local.x > 0.030 && local.z < -0.010 && vertex.pos[2] < tip.z {
                        tip = vertex.pos.into();
                    }
                    remap[i] = part.vertices.len() as u32;
                    part.vertices.push(vertex);
                }
                part.indices.push(remap[i]);
            }
        }
        if !part.indices.is_empty() { parts.push(part); }
    }
    // Scale uniformly with stature, as in standing_arm. The actual contact
    // point of the fitted fingertip stays at the origin through rotations.
    if !tip.is_finite() { return Vec::new(); }
    for part in &mut parts {
        for v in &mut part.vertices {
            v.pos = ((Vec3::from(v.pos) - tip) * person.body_scale().y).into();
        }
    }
    parts
}

pub(crate) fn spawn(world: &mut World, person: &Instance, skin: [f32; 3]) -> Result<u32, String> {
    let source = parts(person, skin);
    if source.is_empty() { return Err("humans.pointing_arm: missing fitted index finger".into()); }
    world.add_geometry_with(source, Spawn {
        solid: false, visible: false, tag: "pointing_arm".into(), ..Default::default()
    }, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::HumanPool, humans::Humans};
    use std::{collections::BTreeMap, path::Path};

    #[test]
    fn pointing_arm_tracks_the_player_and_contacts_the_panel_at_the_index() {
        let pool = HumanPool {
            seed: 45, count: 4, variety: 4, height: [1.63, 1.87], gripping: true,
            ..Default::default()
        };
        let people = Humans::new(&BTreeMap::from([("local".into(), pool)]));
        assert!(people.fitted_profile("local", 4).is_err());
        assert!(people.fitted_profile("unknown", 0).is_err());
        for i in 0..4 {
            let (profile, skin) = people.fitted_profile("local", i).unwrap();
            let mesh = parts(&profile, skin);
            assert_eq!(mesh.len(), 2);
            assert_eq!(mesh[0].look.color, profile.skin_color().to_array());
            assert_eq!(mesh[1].look.color, profile.shirt_color());
            assert!(mesh[0].vertices.iter().any(|v| v.pos == [0.; 3]));
            for part in &mesh {
                assert!(part.indices.len() > 300 && part.indices.len() % 3 == 0);
                assert!(part.indices.iter().all(|&id| (id as usize) < part.vertices.len()));
                for v in &part.vertices {
                    let p = Vec3::from(v.pos);
                    assert!(p.is_finite() && p.z >= -0.001, "look {i} clips the panel at {p:?}");
                    assert!((Vec3::from(v.normal).length() - 1.).abs() < 0.001);
                    if p.y > -0.014 {
                        assert!(p.x.abs() < 0.022, "another digit crosses the fingertip");
                    }
                }
            }
            assert!(mesh[1].vertices.iter().any(|v| v.pos[0] > 0.17 && v.pos[1] < -0.24));
        }
        assert!(people.people.is_empty(), "building the panel view must not take human slots");
    }

    #[test]
    fn pointing_arm_is_hidden_and_nonsolid_until_the_game_uses_it() {
        let pool = HumanPool { skin: Some("#995533".into()), ..Default::default() };
        let people = Humans::new(&BTreeMap::from([("local".into(), pool)]));
        let (person, skin) = people.fitted_profile("local", 0).unwrap();
        assert_eq!(skin, [153. / 255., 85. / 255., 51. / 255.]);
        let mut world = World::new(Path::new("."), 8);
        let id = spawn(&mut world, &person, skin).unwrap();
        let arm = world.get(id).unwrap();
        assert!(!arm.solid && !arm.visible);
        assert!(world.remove(id));
    }
}
