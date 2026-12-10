//! Unskinned pedestrians share a handful of meshes per fitted appearance. A
//! low-frequency snapshot carries both ends of the next walking interval.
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

#[derive(Default)]
pub(crate) struct Distant {
    residents: Vec<Sample>,
    phases: Vec<f32>,
    /// Per look: the walking frames, then the standing frame.
    poses: Vec<Vec<usize>>,
    /// Metres per walking cycle, as the fitted people walk.
    cycle: f32,
    sizes: Vec<Vec3>,
    first: usize,
    capacity: usize,
    duration: f32,
    age: f32,
    dt: f32,
    fresh: bool,
    revision: CrowdRevision,
    // Built on demand and shared by followers. Offline games only keep samples.
    network_paths: OnceLock<Arc<[WResident]>>,
    network_visibility: OnceLock<Arc<[ResidentVisibility]>>,
}

impl Distant {
    pub fn attach(&mut self, scene: &mut Scene, capacity: usize, looks: &[Instance], sizes: Vec<Vec3>, bodies: usize, skin: Option<[f32; 3]>, frames: &[(assets::skinned::FarMesh, Vec<(Vec<Vec3>, Vec<Vec3>)>)], cycle: f32) {
        self.capacity = capacity;
        self.cycle = cycle.max(0.1);
        self.first = scene.instances.len();
        self.poses.clear();
        self.sizes = sizes;
        if capacity == 0 { return; }
        let mut base_materials: Vec<[u32; 5]> = Vec::new();
        let mut palette = std::collections::BTreeMap::new();
        for (k, person) in looks.iter().enumerate() {
            let skin = skin.map(Vec3::from).unwrap_or_else(|| person.skin_color());
            let hair = person.hair_and_brows(skin).0;
            let colors = [person.shirt_color(), person.trouser_color(), person.shoe_color(), skin.into(), hair.into()];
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
                posed.iter().map(|(positions, normals)| scene.add_mesh(&far_frame(far, positions, normals, materials))).collect()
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
        self.phases.clear();
        self.age = 0.;
    }

    pub fn revision(&self) -> CrowdRevision { self.revision }

    /// Metres per walking cycle. Residents walk before the scene is built
    /// (headless runs, loading): until then the rig's walk is not attached.
    fn cycle(&self) -> f32 { if self.cycle > 0. { self.cycle } else { 1.4 } }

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
        let fraction = self.fraction(1.);
        let cycle = self.cycle();
        self.phases.resize_with(residents.len(), Default::default);
        for (i, phase) in self.phases.iter_mut().enumerate() {
            if let Some(last) = self.residents.get(i) {
                *phase = (*phase + last.pos.distance(last.next) * fraction / cycle).fract();
            } else {
                *phase = ((i * 37) % 101) as f32 / 101.;
            }
        }
        self.residents = residents;
        self.duration = duration;
        self.age = 0.;
        self.fresh = true;
    }

    pub fn gait(&self, resident: usize) -> Option<(f32, f32)> {
        let i = resident.checked_sub(1)?;
        let sample = self.residents.get(i)?;
        let distance = sample.pos.distance(sample.next);
        Some(((self.phases[i] + distance * self.fraction(1.) / self.cycle()).fract(), distance / self.duration.max(0.001)))
    }

    pub fn resume_gait(&mut self, resident: usize, phase: f32) {
        if let Some((shown, _)) = self.gait(resident) {
            let base = &mut self.phases[resident - 1];
            *base = (*base + phase - shown).rem_euclid(1.);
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
        self.at(resident.checked_sub(1)?, self.fraction(alpha)).map(|(pos, _, look, _)| (pos, look))
    }

    pub fn tick(&mut self, dt: f32) {
        self.dt = dt;
        if !self.fresh { self.age += dt; }
        self.fresh = false;
    }

    fn fraction(&self, alpha: f32) -> f32 {
        ((self.age - (1. - alpha) * self.dt) / self.duration.max(0.001)).clamp(0., 1.)
    }

    fn at(&self, index: usize, fraction: f32) -> Option<(Vec3, f32, usize, usize)> {
        let s = self.residents.get(index)?;
        if !s.active || s.fitted { return None; }
        let travel = s.pos.distance(s.next);
        // The frames are the fitted people's own walking capture at the same
        // phase, so a resident keeps its step when it changes detail.
        let frames = self.poses.get(s.look).map_or(1, |p| p.len().saturating_sub(1).max(1));
        let phase = (self.phases[index] + travel * fraction / self.cycle()).rem_euclid(1.);
        let pose = if travel > 0.005 { (phase * frames as f32).round() as usize % frames } else { frames };
        let turn = (s.next_yaw - s.yaw + PI).rem_euclid(TAU) - PI;
        Some((s.pos.lerp(s.next, fraction), s.yaw + turn * fraction, s.look, pose))
    }

    pub fn draw(&self, gpu: &render::Gpu, renderer: &render::Renderer, scene: &mut Scene, alpha: f32) -> Result<(), String> {
        if self.capacity == 0 { return Ok(()); }
        self.place(scene, alpha);
        renderer.update_instances(gpu, self.first, &scene.instances[self.first..self.first + self.capacity])
    }

    fn place(&self, scene: &mut Scene, alpha: f32) {
        let fraction = self.fraction(alpha);
        for i in 0..self.capacity {
            if let Some((pos, yaw, look, pose)) = self.at(i, fraction) {
                let transform = Affine3A::from_scale_rotation_translation(self.sizes[look], Quat::from_rotation_y(yaw), pos);
                scene.update_instance(self.first + i, self.poses[look][pose], transform);
            } else {
                scene.instances[self.first + i].cluster_count = 0;
            }
        }
    }
}
/// One baked pose of a distant resident as a fixed mesh, one part per colour channel.
fn far_frame(far: &assets::skinned::FarMesh, positions: &[Vec3], normals: &[Vec3], materials: [u32; 5]) -> ClusterMesh {
    let mut groups: [(Vec<Vertex>, Vec<u32>, Vec<u32>); 5] = Default::default();
    for v in &mut groups { v.2 = vec![u32::MAX; positions.len()]; }
    for (tri, &g) in far.indices.chunks_exact(3).zip(&far.groups) {
        let (vertices, indices, remap) = &mut groups[g as usize];
        for &i in tri {
            let i = i as usize;
            if remap[i] == u32::MAX {
                remap[i] = vertices.len() as u32;
                vertices.push(Vertex { pos: positions[i].into(), normal: normals[i].into(), uv: [0.; 2] });
            }
            indices.push(remap[i]);
        }
    }
    let (lo, hi) = positions.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), &p| (lo.min(p), hi.max(p)));
    let centre = (lo + hi) * 0.5;
    let radius = positions.iter().map(|p| p.distance(centre)).fold(0., f32::max);
    let parts: Vec<_> = groups.iter().zip(materials).filter(|((_, i, _), _)| !i.is_empty())
        .map(|((vertices, indices, _), material)| Part { vertices, indices, material }).collect();
    ClusterMesh::build_fixed(&parts, [centre.x, centre.y, centre.z, radius])
}

#[cfg(test)]
mod tests {
    #[test]
    fn residents_walk_with_finite_phases_before_the_scene_exists() {
        // Headless runs and loading move the crowd before `attach`: a gait
        // handed to a fitted person must never be NaN (its palette fails).
        let mut d = super::Distant::default();
        let walk = |x: f32| super::Sample { pos: glam::Vec3::ZERO, next: glam::Vec3::new(x, 0., 0.), active: true, ..Default::default() };
        d.replace(vec![walk(1.)], 0.4);
        d.tick(0.1);
        d.replace(vec![walk(2.)], 0.4);
        d.tick(0.1);
        let (phase, speed) = d.gait(1).unwrap();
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
        assert_eq!(frames.len(), crate::humans::STREET_FRAMES + 1);
        assert!((300..=crate::humans::STREET_TRIANGLES + 50).contains(&far.triangles()), "{} triangles", far.triangles());
        assert!((0..5).all(|g| far.groups.contains(&g)), "every colour channel keeps triangles");
        let mut stride = (f32::MAX, f32::MIN);
        for (positions, _) in &frames {
            let low = positions.iter().map(|p| p.y).fold(f32::MAX, f32::min);
            let high = positions.iter().map(|p| p.y).fold(f32::MIN, f32::max);
            assert!(low.abs() < 0.08 && (1.4..2.1).contains(&high), "frame from {low} to {high}");
            let z = positions.iter().filter(|p| p.y < 0.12).map(|p| p.z);
            let (lo, hi) = z.fold((f32::MAX, f32::MIN), |(a, b), z| (a.min(z), b.max(z)));
            stride = (stride.0.min(hi - lo), stride.1.max(hi - lo));
        }
        // Feet together when standing or passing, far apart mid-stride.
        assert!(stride.1 > stride.0 + 0.3, "{stride:?}");
        eprintln!("distant resident: {} triangles, feet span {:.2}..{:.2} m, baked in {baked:?}", far.triangles(), stride.0, stride.1);
    }
}
