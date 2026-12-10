//! Unskinned pedestrians share a handful of meshes per fitted appearance. A
//! low-frequency snapshot carries both ends of the next walking interval.
use crate::online::{CrowdUpdate, ResidentVisibility, WResident, angle, mm, unangle, unmm};
use glam::{Affine3A, Quat, Vec3};
use render::{humans::Instance, scene::Material, Scene};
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
    /// Metres per walking cycle. Before `attach` (no street silhouettes, as
    /// in headless runs) the old 1.4 m stride, so a phase never divides by 0.
    fn cycle(&self) -> f32 { if self.cycle > 0.0 { self.cycle } else { 1.4 } }

    pub fn attach(&mut self, scene: &mut Scene, capacity: usize, looks: &[Instance], sizes: Vec<Vec3>, bodies: usize, skin: Option<[f32; 3]>, frames: &[render::humans::StreetPose], cycle: f32) {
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
                frames.iter().map(|pose| scene.add_mesh(&person.street_silhouette(materials, pose))).collect()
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
        self.phases.resize_with(residents.len(), Default::default);
        let cycle = self.cycle();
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
#[cfg(test)]
mod tests {
    #[test]
    fn street_frames_walk_the_fitted_capture_on_the_ground() {
        let rig = crate::humans::Rig::shared().unwrap();
        let poses = rig.street_poses();
        assert_eq!(poses.len(), crate::humans::STREET_FRAMES + 1);
        let rest = render::humans::StreetPose::REST;
        for pose in &poses {
            let sole = pose.toe.iter().chain(&pose.ankle).map(|p| p.y).fold(f32::MAX, f32::min);
            assert!((sole - 0.02).abs() < 1e-4, "a frame floats or sinks: {sole}");
            assert!((pose.pelvis.y - rest.pelvis.y).abs() < 0.06 && pose.head.y > 0.82);
            // Bones keep the silhouette's own lengths.
            for i in 0..2 {
                assert!(((pose.knee[i] - pose.ankle[i]).length() - (rest.knee[i] - rest.ankle[i]).length()).abs() < 1e-4);
            }
        }
        // Over a cycle each foot passes the other: the legs really walk.
        let reach: Vec<f32> = poses[..crate::humans::STREET_FRAMES].iter().map(|p| p.ankle[0].z - p.ankle[1].z).collect();
        let (lo, hi) = reach.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &r| (lo.min(r), hi.max(r)));
        assert!(lo < -0.12 && hi > 0.12, "stride {lo}..{hi}");
        assert!(rig.walk_metres() > 0.5);
    }
}
