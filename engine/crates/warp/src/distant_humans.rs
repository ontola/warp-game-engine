//! Unskinned pedestrians share baked poses. Path snapshots arrive less often
//! than simulation ticks. The same stride clock drives every detail level.
use crate::humans::{Gait, Rig, STANDING, STREET_FRAMES, blend};
use crate::world::LevelView;
use crate::online::{CrowdUpdate, ResidentVisibility, WResident, angle, mm, unangle, unmm};
use glam::{Affine3A, Quat, Vec3};
use render::{humans::Instance, scene::Material, Scene};
use render::cluster::{ClusterMesh, Part, Vertex};
use std::f32::consts::{PI, TAU};
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, Default)]
pub(crate) struct Sample {
    pub pos: Vec3,
    pub next: Vec3,
    pub yaw: f32,
    pub next_yaw: f32,
    pub look: usize,
    pub active: bool,
    pub fitted: bool,
}

impl Sample {
    fn visibility(&self) -> ResidentVisibility {
        ResidentVisibility::new(self.active, self.fitted)
    }

    fn set_visibility(&mut self, visibility: ResidentVisibility) {
        self.active = visibility.active();
        self.fitted = visibility.fitted();
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct CrowdRevision {
    paths: u64,
    visibility: u64,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Step {
    pub pos: Vec3,
    pub yaw: f32,
    pub gait: Gait,
}

#[derive(Clone, Copy)]
struct Motion { from: Step, to: Step }

fn turn(a: f32, b: f32, alpha: f32) -> f32 {
    a + ((b-a+PI).rem_euclid(TAU) - PI) * alpha
}

impl Motion {
    fn at(&self, alpha: f32) -> Step {
        Step {
            pos: self.from.pos.lerp(self.to.pos, alpha),
            yaw: turn(self.from.yaw, self.to.yaw, alpha),
            gait: self.from.gait.lerp(self.to.gait, alpha),
        }
    }
}

// A few interpolated poses per fitted body, shared by every split view.
// Other residents reuse a static mesh at the nearest phase of the same gait.
const SMOOTH: usize = 3;
struct BodyFrames { first: usize, vertices: usize }

fn nearest_frame(gait: Gait) -> usize {
    if gait.moving() < 0.5 { return STANDING; }
    let [walk, jog, run] = blend(gait.speed);
    let clip = if run > jog { 2 } else if jog > walk { 1 } else { 0 };
    let frame = (gait.phase.rem_euclid(1.) * STREET_FRAMES as f32).round() as usize;
    clip * STREET_FRAMES + frame % STREET_FRAMES
}

impl BodyFrames {
    fn output(&self) -> usize { self.first + self.vertices * (STANDING + 1) }

    /// All samples share vertex order and topology. Blend between adjacent
    /// frames and across captures without fitting another skinned actor.
    fn interpolate(&self, vertices: &mut [Vertex], slot: usize, gait: Gait) {
        let n = self.vertices;
        let (source, dest) = vertices.split_at_mut(self.output());
        let target = &mut dest[slot*n..(slot+1)*n];
        let f = gait.phase.rem_euclid(1.) * STREET_FRAMES as f32;
        let i = f as usize;
        let mut clear = true;
        let mut add = |frame: usize, weight: f32| {
            if weight <= 0. { return; }
            let start = self.first + frame*n;
            for (out, v) in target.iter_mut().zip(&source[start..start+n]) {
                let p = Vec3::from(v.pos) * weight;
                let normal = Vec3::from(v.normal) * weight;
                out.pos = if clear { p } else { Vec3::from(out.pos) + p }.into();
                out.normal = if clear { normal } else { Vec3::from(out.normal) + normal }.into();
            }
            clear = false;
        };
        let moving = gait.moving();
        for (clip, weight) in blend(gait.speed).into_iter().enumerate() {
            let base = clip * STREET_FRAMES;
            add(base + i % STREET_FRAMES, moving * weight * (1.-f.fract()));
            add(base + (i+1) % STREET_FRAMES, moving * weight * f.fract());
        }
        add(STANDING, 1.-moving);
        for out in target { out.normal = Vec3::from(out.normal).normalize_or_zero().into(); }
    }
}

#[derive(Default)]
pub(crate) struct Distant {
    residents: Vec<Sample>,
    motion: Vec<Option<Motion>>,
    /// Per look: three cycles, an idle pose and the interpolated meshes.
    poses: Vec<Vec<usize>>,
    bodies: Vec<BodyFrames>,
    sizes: Vec<Vec3>,
    first: usize,
    capacity: usize,
    duration: f32,
    age: f32,
    fresh: bool,
    revision: CrowdRevision,
    // Built on demand and shared by followers. Offline games only keep samples.
    network_paths: OnceLock<Arc<[WResident]>>,
    network_visibility: OnceLock<Arc<[ResidentVisibility]>>,
}

impl Distant {
    pub fn new(sizes: Vec<Vec3>) -> Self { Self { sizes, ..Default::default() } }

    pub fn size(&self, look: usize) -> Vec3 { self.sizes.get(look).copied().unwrap_or(Vec3::ONE) }

    pub fn attach(&mut self, scene: &mut Scene, capacity: usize, looks: &[Instance], style: &assets::skinned::Tailoring, skin: Option<[f32; 3]>, frames: &[(assets::skinned::FarMesh, Vec<(Vec<Vec3>, Vec<Vec3>)>)]) {
        let bodies = frames.len();
        self.capacity = capacity;
        self.first = scene.instances.len();
        self.poses.clear();
        self.bodies.clear();
        if capacity == 0 { return; }
        let mut base_materials: Vec<[u32; 5]> = Vec::new();
        let mut palette = std::collections::BTreeMap::new();
        for (k, person) in looks.iter().enumerate() {
            let skin = skin.map(Vec3::from).unwrap_or_else(|| person.skin_color());
            let hair = person.hair_and_brows(skin).0;
            let [shirt, trousers, shoes] = style.clothing_colors(person);
            let colors = [shirt, trousers, shoes, skin.into(), hair.into()];
            let materials = std::array::from_fn(|channel| {
                let color: [f32; 3] = colors[channel];
                *palette.entry((channel, color.map(f32::to_bits))).or_insert_with(|| scene.add_material(Material {
                    tint: color.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }),
                    layer: -1, roughness: 0.85, flags: 0, scale: 1., metal: 0.,
                }))
            });
            let meshes = if k < bodies {
                base_materials.push(materials);
                let (far, posed) = &frames[k];
                let first = scene.vertices.len();
                let (mut mesh, order) = body_mesh(far, posed, materials);
                let mut meshes = Vec::with_capacity(posed.len() + SMOOTH);
                for (positions, normals) in posed {
                    for (v, &i) in mesh.vertices.iter_mut().zip(&order) {
                        v.pos = positions[i].into();
                        v.normal = normals[i].into();
                    }
                    meshes.push(scene.add_mesh(&mesh));
                }
                // Reserve writable copies after the immutable frames.
                let body = BodyFrames { first, vertices: mesh.vertices.len() };
                debug_assert_eq!(body.output(), scene.vertices.len());
                self.bodies.push(body);
                meshes.extend((0..SMOOTH).map(|_| scene.add_mesh(&mesh)));
                meshes
            } else {
                let base = k % bodies;
                let dyes: [(u32,u32); 5] = std::array::from_fn(|i| (base_materials[base][i], materials[i]));
                self.poses[base].iter().map(|&mesh| scene.mesh_with_materials(mesh, &dyes)).collect()
            };
            self.poses.push(meshes);
        }
        // The renderer sizes its shadow list before the first draw. An empty
        // generic slot is budgeted as the largest mesh in the whole city.
        let reserve = *self.poses.iter().flatten().max_by_key(|&&mesh| scene.meshes[mesh].cluster_count).unwrap();
        for _ in 0..capacity { scene.add_instance(reserve, Affine3A::from_translation(Vec3::NEG_Y * 500.)); }
        scene.dynamic_instances.push(self.first..self.first + capacity);
    }

    pub fn clear(&mut self) {
        if !self.residents.is_empty() {
            self.paths_changed();
        }
        self.residents.clear();
        self.motion.clear();
        self.age = 0.;
    }

    pub fn revision(&self) -> CrowdRevision { self.revision }

    fn paths_changed(&mut self) {
        self.revision.paths += 1;
        self.network_paths.take();
        self.network_visibility.take();
    }

    fn visibility_changed(&mut self) {
        self.revision.visibility += 1;
        self.network_paths.take();
        self.network_visibility.take();
    }

    pub fn update_since(&self, previous: Option<CrowdRevision>) -> Option<CrowdUpdate> {
        if previous == Some(self.revision) { return None; }
        if self.residents.is_empty() { return Some(CrowdUpdate::Clear); }
        if previous.is_some_and(|seen| seen.paths == self.revision.paths) {
            let flags = self.network_visibility.get_or_init(|| {
                self.residents.iter().map(Sample::visibility).collect()
            });
            return Some(CrowdUpdate::Visibility(Arc::clone(flags)));
        }
        let residents = self.network_paths.get_or_init(|| self.residents.iter().map(|r| WResident {
            pos: mm(r.pos), next: mm(r.next), yaw: angle(r.yaw), next_yaw: angle(r.next_yaw),
            look: r.look as u16, visibility: r.visibility(),
        }).collect());
        Some(CrowdUpdate::Paths {
            seconds: self.duration, elapsed: self.age.min(self.duration), residents: Arc::clone(residents),
        })
    }

    pub fn apply_update(&mut self, update: &CrowdUpdate) {
        match update {
            CrowdUpdate::Clear => self.clear(),
            CrowdUpdate::Visibility(flags) => {
                for (resident, flag) in self.residents.iter_mut().zip(flags.iter()) {
                    resident.set_visibility(*flag);
                }
                self.visibility_changed();
            }
            CrowdUpdate::Paths { seconds, elapsed, residents } => {
                let samples = residents.iter().map(|r| Sample {
                    pos: unmm(r.pos), next: unmm(r.next), yaw: unangle(r.yaw),
                    next_yaw: unangle(r.next_yaw), look: r.look as usize,
                    active: r.visibility.active(), fitted: r.visibility.fitted(),
                }).collect();
                self.replace(samples, *seconds);
                self.age = *elapsed;
            }
        }
    }

    pub fn replace(&mut self, residents: Vec<Sample>, duration: f32) {
        self.paths_changed();
        self.motion.resize(residents.len(), None);
        for (i, sample) in residents.iter().enumerate() {
            if !sample.active || self.residents.get(i).is_some_and(|s| !s.active || s.look != sample.look) {
                self.motion[i] = None;
            }
        }
        self.residents = residents;
        self.duration = duration;
        self.age = 0.;
        self.fresh = true;
    }

    pub fn last(&self, resident: usize) -> Option<Step> {
        self.motion.get(resident.checked_sub(1)?)?.map(|m| m.to)
    }

    pub fn resume(&mut self, resident: usize, pos: Vec3, yaw: f32, gait: Gait) {
        if let Some(track) = resident.checked_sub(1).and_then(|i| self.motion.get_mut(i)) {
            let to = Step { pos, yaw, gait };
            *track = Some(Motion { from: to, to });
        }
    }

    pub fn set_fitted(&mut self, resident: usize, fitted: bool) {
        if let Some(sample) = resident.checked_sub(1).and_then(|i| self.residents.get_mut(i))
            && sample.fitted != fitted
        {
            sample.fitted = fitted;
            self.visibility_changed();
        }
    }

    pub fn hide(&mut self, resident: usize) -> bool {
        let Some(sample) = resident.checked_sub(1).and_then(|i| self.residents.get_mut(i)) else { return false };
        if sample.active {
            sample.active = false;
            self.visibility_changed();
        }
        true
    }

    pub fn visible_pose(&self, resident: usize, alpha: f32) -> Option<(Vec3, usize)> {
        let i = resident.checked_sub(1)?;
        let s = self.residents.get(i)?;
        if !s.active || s.fitted { return None; }
        // A newly joined follower can read a path before its first tick.
        let pos = if self.fresh { s.pos.lerp(s.next, self.fraction()) } else { self.motion[i]?.at(alpha).pos };
        Some((pos, s.look))
    }

    fn fraction(&self) -> f32 { (self.age / self.duration.max(0.001)).clamp(0., 1.) }

    pub fn tick(&mut self, dt: f32, rig: &Rig, zombie: bool) {
        if !self.fresh { self.age += dt; }
        self.fresh = false;
        let fraction = self.fraction();
        for (i, sample) in self.residents.iter().enumerate() {
            if !sample.active || sample.fitted { continue; }
            let pos = sample.pos.lerp(sample.next, fraction);
            let yaw = turn(sample.yaw, sample.next_yaw, fraction);
            let last = self.motion[i].map(|m| m.to);
            // Keep the previous tick across snapshot boundaries too. The
            // last segment of the previous path still contributes one step.
            self.motion[i] = Some(if let Some(mut from) = last.filter(|p| p.pos.distance_squared(pos) <= 9.) {
                from.gait = from.gait.wrapped();
                let travel = (pos-from.pos).with_y(0.).length();
                let gait = from.gait.advance(rig, travel, dt, self.size(sample.look).y, zombie, false);
                Motion { from, to: Step { pos, yaw, gait } }
            } else {
                let speed = (sample.next-sample.pos).with_y(0.).length() / self.duration.max(0.001);
                let gait = Gait { phase: ((i * 37) % 101) as f32 / 101., speed };
                let to = Step { pos, yaw, gait };
                Motion { from: to, to }
            });
        }
    }

    pub fn draw(&self, gpu: &render::Gpu, renderer: &render::Renderer, scene: &mut Scene, alpha: f32, views: &[LevelView]) -> Result<(), String> {
        if self.capacity == 0 { return Ok(()); }
        let used = self.place(scene, alpha, views);
        for (body, count) in self.bodies.iter().zip(used) {
            if count == 0 { continue; }
            let start = body.output();
            renderer.update_vertices(gpu, start, &scene.vertices[start..start + count*body.vertices])?;
        }
        renderer.update_instances(gpu, self.first, &scene.instances[self.first..self.first + self.capacity])
    }

    fn place(&self, scene: &mut Scene, alpha: f32, views: &[LevelView]) -> Vec<usize> {
        let mut close = Vec::new();
        for i in 0..self.capacity {
            let Some(s) = self.residents.get(i).filter(|s| s.active && !s.fitted) else {
                scene.instances[self.first + i].cluster_count = 0;
                continue;
            };
            let Some(motion) = self.motion[i] else {
                scene.instances[self.first + i].cluster_count = 0;
                continue;
            };
            let step = motion.at(alpha);
            let transform = Affine3A::from_scale_rotation_translation(self.sizes[s.look], Quat::from_rotation_y(step.yaw), step.pos);
            let distance = views.iter().map(|view| view.pos.distance_squared(step.pos)).fold(f32::INFINITY, f32::min);
            if distance < 40.*40. && step.gait.speed > 0.01 {
                close.push((distance, i, s.look, step.gait, transform));
            } else {
                scene.update_instance(self.first+i, self.poses[s.look][nearest_frame(step.gait)], transform);
            }
        }
        close.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut used = vec![0; self.bodies.len()];
        for (_, i, look, gait, transform) in close {
            let body = look % self.bodies.len();
            let slot = used[body];
            let frame = if slot < SMOOTH {
                self.bodies[body].interpolate(&mut scene.vertices, slot, gait);
                used[body] += 1;
                STANDING + 1 + slot
            } else { nearest_frame(gait) };
            scene.update_instance(self.first+i, self.poses[look][frame], transform);
        }
        used
    }
}

/// Build the topology once per body. Each colour channel gets its own part.
/// The returned source indices put every frame in the same vertex order.
fn body_mesh(far: &assets::skinned::FarMesh, poses: &[(Vec<Vec3>, Vec<Vec3>)], materials: [u32; 5]) -> (ClusterMesh, Vec<usize>) {
    let mut groups: [(Vec<usize>, Vec<u32>, Vec<u32>); 5] = Default::default();
    for v in &mut groups { v.2 = vec![u32::MAX; poses[0].0.len()]; }
    for (tri, &g) in far.indices.chunks_exact(3).zip(&far.groups) {
        let (vertices, indices, remap) = &mut groups[g as usize];
        for &i in tri {
            let i = i as usize;
            if remap[i] == u32::MAX {
                remap[i] = vertices.len() as u32;
                vertices.push(i);
            }
            indices.push(remap[i]);
        }
    }
    // One conservative sphere contains every pose and convex interpolation.
    let points = || poses.iter().flat_map(|(positions, _)| positions);
    let (lo, hi) = points().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), &p| (lo.min(p), hi.max(p)));
    let centre = (lo + hi) * 0.5;
    let radius = points().map(|p| p.distance(centre)).fold(0., f32::max);
    let order: Vec<_> = groups.iter().flat_map(|(v, _, _)| v.iter().copied()).collect();
    let blank = vec![Vertex { pos: [0.; 3], normal: [0.; 3], uv: [0.; 2] }; order.len()];
    let parts: Vec<_> = groups.iter().zip(materials).filter(|((_, i, _), _)| !i.is_empty())
        .map(|((v, indices, _), material)| Part { vertices: &blank[..v.len()], indices, material }).collect();
    (ClusterMesh::build_fixed(&parts, [centre.x, centre.y, centre.z, radius]), order)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_and_gait_continue_across_paths_and_both_detail_changes() {
        use crate::{config::HumanPool, humans::Humans};
        let pool = HumanPool { count: 1, variety: 1, distant: 2, seed: 51, ..Default::default() };
        let cfg = std::collections::BTreeMap::from([("street".into(), pool)]);
        let dt = 1. / 60.;
        for (clip, speed) in crate::humans::STREET_SPEEDS.into_iter().enumerate() {
            let mut h = Humans::new(&cfg);
            let mut actor = None;
            // Same height and motion. The first resident temporarily acquires
            // a fitted slot, the other stays instanced as a phase reference.
            let step = Vec3::new(0., 0.1, speed) * dt;
            for tick in 0..=73 {
                let pos = step * tick as f32;
                h.tick_start();
                if tick == 24 {
                    actor = h.spawn_with_look("street", pos, 0., Some(0), Some(1)).unwrap();
                    assert!(actor.is_some());
                }
                if tick == 48 { assert!(h.remove(actor.take().unwrap())); }
                if let Some(id) = actor { h.people.get_mut(&id).unwrap().pos = pos; }
                if tick % 24 == 0 {
                    let path = Sample { pos, next: pos + step*24., active: true, ..Default::default() };
                    h.set_distant("street", vec![Sample { fitted: actor.is_some(), ..path }, path], 24.*dt);
                }
                h.tick(dt);
                if actor.is_some() {
                    assert!(h.distant_pose("street", 1, 1.).is_none());
                    continue;
                }
                let d = h.distant_crowds().next().unwrap().1;
                if tick > 0 {
                    let halfway = d.visible_pose(1, 0.5).unwrap().0;
                    assert!(halfway.distance(pos - step*0.5) < 1e-5, "tick {tick}: {halfway}");
                }
                let gait = d.last(1).unwrap().gait;
                assert_eq!(nearest_frame(gait) / STREET_FRAMES, clip);
                assert!((gait.speed - speed).abs() < 1e-4);
                let difference = d.last(2).unwrap().gait.phase - gait.phase;
                assert!((difference.rem_euclid(1.) - 37./101.).abs() < 1e-4, "tick {tick}: {difference}");
            }
        }
    }

    #[test]
    fn near_vertices_blend_cyclically_across_frames_and_speeds() {
        let body = BodyFrames { first: 0, vertices: 1 };
        let mut vertices: Vec<_> = (0..STANDING + 2).map(|k| Vertex {
            pos: [(k / STREET_FRAMES) as f32, (k % STREET_FRAMES) as f32, 0.],
            normal: [0., 1., 0.], uv: [0.; 2],
        }).collect();
        let mut check = |phase: f32, speed: f32, expected: Vec3| {
            body.interpolate(&mut vertices, 0, Gait { phase, speed });
            let actual = Vec3::from(vertices[body.output()].pos);
            assert!(actual.distance(expected) < 1e-5, "{actual} != {expected}");
        };
        let n = STREET_FRAMES as f32;
        let [walk, jog, run] = crate::humans::STREET_SPEEDS;
        check(1.5/n, walk, Vec3::new(0., 1.5, 0.));
        check(0., (walk + jog) * 0.5, Vec3::new(0.5, 0., 0.));
        check(0., (jog + run) * 0.5, Vec3::new(1.5, 0., 0.));
        check(1.-0.5/n, run, Vec3::new(2., (n-1.)*0.5, 0.));
    }

    #[test]
    fn residents_walk_with_finite_phases_before_the_scene_exists() {
        // Headless runs and loading move the crowd before `attach`: a gait
        // handed to a fitted person must never be NaN (its palette fails).
        let mut d = super::Distant::default();
        let walk = |x: f32| super::Sample { pos: glam::Vec3::ZERO, next: glam::Vec3::new(x, 0., 0.), active: true, ..Default::default() };
        let rig = crate::humans::Rig::shared().unwrap();
        d.replace(vec![walk(1.)], 0.4);
        d.tick(0.1, rig, false);
        d.replace(vec![walk(2.)], 0.4);
        d.tick(0.1, rig, false);
        let crate::humans::Gait { phase, speed } = d.last(1).unwrap().gait;
        assert!(phase.is_finite() && speed.is_finite(), "{phase} {speed}");
    }

    #[test]
    fn distant_residents_are_their_fitted_body_walking_on_the_ground() {
        use crate::config::HumanPool;
        let mut cfg = std::collections::BTreeMap::new();
        cfg.insert("street".to_string(), HumanPool { count: 2, variety: 2, distant: 4, seed: 51, ..Default::default() });
        let mut humans = crate::humans::Humans::new(&cfg);
        let mut scene = render::Scene::default();
        humans.attach(&mut scene, u64::MAX).unwrap();
        let started = std::time::Instant::now();
        let (far, frames) = humans.street_frames_for_test("street", 1);
        let baked = started.elapsed();
        assert_eq!(frames.len(), crate::humans::STANDING + 1);
        assert!((300..=crate::humans::STREET_TRIANGLES + 50).contains(&far.triangles()), "{} triangles", far.triangles());
        assert!((0..5).all(|g| far.groups.contains(&g)), "every colour channel keeps triangles");
        let mut stride = (f32::MAX, f32::MIN);
        for (k, (positions, _)) in frames.iter().enumerate() {
            let low = positions.iter().map(|p| p.y).fold(f32::MAX, f32::min);
            let high = positions.iter().map(|p| p.y).fold(f32::MIN, f32::max);
            if (STREET_FRAMES..STANDING).contains(&k) {
                // Running has a flight phase and more forward lean.
                assert!((-0.15..0.45).contains(&low) && (1.2..2.4).contains(&high));
                continue;
            }
            assert!(low.abs() < 0.08 && (1.4..2.1).contains(&high), "frame from {low} to {high}");
            let z = positions.iter().filter(|p| p.y < 0.12).map(|p| p.z);
            let (lo, hi) = z.fold((f32::MAX, f32::MIN), |(a, b), z| (a.min(z), b.max(z)));
            stride = (stride.0.min(hi - lo), stride.1.max(hi - lo));
        }
        // Feet together when standing or passing, far apart mid-stride.
        assert!(stride.1 > stride.0 + 0.3, "{stride:?}");
        let sample = Sample { active: true, pos: Vec3::ZERO, next: Vec3::Z * 5., ..Default::default() };
        humans.set_distant("street", vec![sample; 4], 1.);
        humans.tick(1./60.);
        let d = humans.distant_crowds().next().unwrap().1;
        let view = |z| LevelView { pos: Vec3::Z * z, pixels: 500. };
        assert_eq!(d.place(&mut scene, 0.5, &[view(90.), view(20.)]), vec![SMOOTH, 0]);
        assert_eq!(d.place(&mut scene, 0.5, &[view(90.)]), vec![0, 0]);
        eprintln!("distant resident: {} triangles, feet span {:.2}..{:.2} m, baked in {baked:?}", far.triangles(), stride.0, stride.1);
    }
}
