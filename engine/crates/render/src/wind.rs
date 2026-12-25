//! Bounded affine plant wind, evaluated once per instance on the GPU.
//!
//! All views, cluster LODs, depth shadows and deferred reconstruction consume
//! one coefficient buffer. Card geometry follows the wood. Each projected
//! blade has its own pivot in the mask. Canopy and far-grass
//! density remain mean rest-pose fields; experimental volume-tree owners stay
//! static until their density sampling supports the identical deformation.
use crate::Gpu;
use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};
use std::sync::Mutex;
use wgpu::util::DeviceExt;

mod baked_rig;

const PERIOD: f64 = 120.0;
pub(crate) const STORM_PERIOD: f64 = 1920.0;

/// Keep branch harmonics in their original units. Wrap the storm in f64 before
/// narrowing so replay and large clocks retain precise, spatially stable events.
pub(crate) fn phase(state: &WindState) -> f32 {
    let period = if state.strength <= 0.65 { PERIOD } else { STORM_PERIOD };
    (state.time_seconds.rem_euclid(period) * std::f64::consts::TAU / PERIOD) as f32
}
/// Wind fronts travel downwind together. Adjacent crowns see
/// the same front with a delay given by their separation along the wind.
pub const GUST_SPEED_MPS: f32 = 12.0;
pub(crate) const SHADER: &str = concat!(include_str!("shaders/wind_field.wgsl"), "\n", include_str!("shaders/wind.wgsl"));

/// Largest shear a tree (and a grass) part can get from any valid wind
/// state: wind.wgsl scales the amplitude by at most 1. The cull refines by
/// 1 + |shear| (cluster_traversal.wgsl), so budgets bound it with these.
pub const MAX_TREE_SHEAR: f32 = 0.32;
pub const MAX_GRASS_SHEAR: f32 = 0.6;

/// World-space wind direction is X/Z. Shear is horizontal metres per vertical
/// metre above the instance root. Strength zero preserves legacy rendering.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindState {
    pub time_seconds: f64,
    pub direction: Vec2,
    pub strength: f32,
    /// Base tree shear. In storms the amplitude rises smoothly to three
    /// times this value, capped at MAX_TREE_SHEAR.
    pub tree_shear: f32,
    pub grass_shear: f32,
}
impl Default for WindState {
    fn default() -> Self {
        Self { time_seconds: 0.0, direction: Vec2::new(1.0, 0.35).normalize(),
            strength: 0.0, tree_shear: 0.025, grass_shear: 0.4 }
    }
}
// CPU counterpart of branch_wind.wgsl for picking and pose diagnostics.
pub(crate) fn branch_cycles(angle: f32, reach: f32, phase: f32, planting: Vec2) -> ([u32; 2], Vec2) {
    // Keep both rates and offsets stable across pose evaluation, cameras and
    // frames. The world position belongs to the planting, never the bent wood.
    let cell = (planting * 4. + Vec2::splat(0.5)).floor().as_ivec2();
    let key = phase.to_bits() ^ (cell.x as u32).wrapping_mul(0x9e3779b9)
        ^ (cell.y as u32).wrapping_mul(0x85ebca6b);
    let h = (key ^ (key >> 16)).wrapping_mul(0x7feb352d);
    let seed = h ^ (h >> 15);
    let flex = (angle / 0.6).clamp(0., 1.);
    let band = ((18. + 48. * flex) / reach.max(0.10).sqrt() + 0.5).floor().clamp(12., 60.) as u32;
    let fast = (band * (17 + (seed & 15)) + 10) / 20;
    let slow = 7 + (fast - 8) * (4 + ((seed >> 4) & 7)) / 16;
    let offset = Vec2::new(((seed >> 8) & 4095) as f32, (seed >> 20) as f32)
        * (std::f32::consts::TAU / 4096.);
    ([fast, slow], offset)
}

pub(crate) fn branch_angle(reach: f32, max_angle: f32, phase: f32, local: f32, strength: f32, planting: Vec2) -> f32 {
    let ([fast, slow], offset) = branch_cycles(max_angle, reach, phase, planting);
    let wave = 0.62 * (fast as f32 * local + offset.x).sin() + 0.38 * (slow as f32 * local + offset.y).sin();
    max_angle * strength * (1. + 0.75 * (1. - strength)) * wave
}
impl WindState {
    pub fn validated(&self) -> Result<Self, String> {
        if !self.time_seconds.is_finite() || !self.direction.is_finite()
            || self.direction.length_squared() < 1e-12
            || !self.direction.length_squared().is_finite()
            || !self.strength.is_finite() || !(0.0..=1.0).contains(&self.strength)
            || !self.tree_shear.is_finite() || !(0.0..=MAX_TREE_SHEAR).contains(&self.tree_shear)
            || !self.grass_shear.is_finite() || !(0.0..=MAX_GRASS_SHEAR).contains(&self.grass_shear) {
            return Err("wind requires finite time, a nonzero direction, strength 0..1, tree shear 0..0.32 and grass shear 0..0.6".into());
        }
        Ok(Self { direction: self.direction.normalize(), ..*self })
    }

    // Scale tree motion before upload so culling, batched stands, shadows
    // and picking all use the same limit. Strength still drives leaf flutter.
    pub(crate) fn tree_amplitude(&self) -> f32 {
        let peak = (3. * self.tree_shear).min(MAX_TREE_SHEAR);
        self.tree_shear + (peak - self.tree_shear) * storm_mix(self.strength)
    }

    /// Signed horizontal canopy sway at a world position, including strength.
    /// Magnitude is at most one. The spatial field is independent of camera,
    /// root height, plant type, and how a crown is represented. During a
    /// storm it includes the free motion after an impulse has passed.
    pub fn sample_gust(&self, position: Vec3) -> Vec2 {
        let Ok(state) = self.validated() else { return Vec2::ZERO; };
        if !position.is_finite() || state.strength == 0.0 { return Vec2::ZERO; }
        let field = Uniform::from_state(state).field;
        gust_at::<false>(Vec2::new(position.x, position.z), state.direction, field[3], state.strength).load * state.strength
    }

    /// CPU counterpart of the GPU coefficient before the optional camera fade.
    pub fn sample_shear(&self, root: Vec3, grass: bool) -> Vec2 {
        self.shear_at(root, grass, false)
    }

    // Match update_wind when a moving slot swaps meshes or a static owner
    // references the same tree. The pair selects grass and baked tree wind.
    fn wind_kind(scene: &crate::Scene, owner: usize) -> Option<(bool, bool)> {
        use crate::scene::{FOLIAGE, LIVE_GRASS, PART_WIND, WIND_GRASS};
        let inst = scene.instances.get(owner)?;
        if inst.cluster_count == 0 || inst.flags & PART_WIND != 0 { return None; }
        let grass = inst.flags & (LIVE_GRASS | WIND_GRASS) != 0;
        let tree = inst.flags & FOLIAGE != 0 || scene.tree_wind_ranges.iter().any(|r| r.contains(&owner));
        let cards = !grass && (tree || scene.dynamic_instances.iter().any(|r| r.contains(&owner)))
            && scene.tree_wind_meshes.iter().any(|&mesh| scene.meshes.get(mesh)
                .is_some_and(|m| m.first_cluster == inst.first_cluster));
        (grass || tree || cards).then_some((grass, cards))
    }

    /// Reconstruct the wind of a single, non-batched owner for picking.
    /// Like sample_shear, this is before the optional camera fade. Match
    /// update_wind's mesh check even when a dynamic slot changes contents.
    pub fn sample_instance_shear(&self, scene: &crate::scene::Scene, owner: usize) -> Vec2 {
        let Some((grass, cards)) = Self::wind_kind(scene, owner) else { return Vec2::ZERO; };
        let inst = &scene.instances[owner];
        let root = Vec3::new(inst.rows[0][3], inst.rows[1][3], inst.rows[2][3]);
        self.shear_at(root, grass, cards)
    }

    /// Branch in model space for a triangle on an ordinary baked tree.
    /// Apply this before the owner transform and root sway. An empty camera
    /// list samples the unfaded near pose. See baked_branch.wgsl.
    pub fn sample_tree_branch(&self, scene: &crate::Scene, owner: usize, cluster: usize,
        triangle: u32, cameras: &[Vec3]) -> glam::Affine3A {
        use glam::{Affine3A, Quat};
        use std::f32::consts::TAU;
        let rest = Affine3A::IDENTITY;
        let Some(inst) = scene.instances.get(owner) else { return rest; };
        let Some(cl) = scene.clusters.get(cluster) else { return rest; };
        if self.strength <= 0. || self.tree_shear <= 0.
            || cluster < inst.first_cluster as usize || cluster - inst.first_cluster as usize >= inst.cluster_count as usize {
            return rest;
        }
        let id = scene.tree_branch_id(cl, triangle);
        if id == 0 || !matches!(Self::wind_kind(scene, owner), Some((_, true))) { return rest; }
        let Ok(state) = self.validated() else { return rest; };
        let root = Vec3::new(inst.rows[0][3], inst.rows[1][3], inst.rows[2][3]);
        let xz = Vec2::new(root.x, root.z);
        let mut fade = 1.;
        if !cameras.is_empty() {
            if let Some(freeze) = WindFreeze::configured(crate::switches::WIND_FREEZE.get().as_deref()) {
                let [x, _, z, r] = inst.sphere;
                let near = cameras.iter().map(|p| Vec2::new(x-p.x, z-p.z).length() - r).fold(f32::INFINITY, f32::min);
                fade = freeze.factor(root, cameras) * (1. - smooth((near - 12.) / 24.));
            }
        }
        let t = phase(&state);
        let gust = gust_at::<false>(xz, state.direction, t, state.strength).load.length();
        let drive = state.strength * fade * (0.72 + 0.28 * gust);
        let strength = ((drive * 1.65).min(1.) * 63.).round() / (63. * 1.65);
        if strength == 0. { return rest; }
        let wave = t - xz.dot(state.direction) * (TAU / (PERIOD as f32 * GUST_SPEED_MPS));
        let local = ((wave / TAU).rem_euclid(1.) * 262144.).floor() * (TAU / 262144.);
        let joint = |id: u32| {
            let [x, y, z, offset] = scene.tree_rig[id as usize - 1].map(f32::from_bits);
            let [reach, max_angle, _, heading] = scene.tree_rig[id as usize].map(f32::from_bits);
            let angle = branch_angle(reach * inst.scale, max_angle, offset, local, strength, xz);
            let axis = Vec3::new(-heading.sin(), 0., heading.cos());
            let rot = Quat::from_axis_angle(axis, angle);
            let pivot = Vec3::new(x, y, z);
            Affine3A::from_rotation_translation(rot, pivot - rot * pivot)
        };
        let parent = scene.tree_rig[id as usize][2];
        if parent == 0 { joint(id) } else { joint(parent) * joint(id) }
    }

    fn shear_at(&self, root: Vec3, grass: bool, cards: bool) -> Vec2 {
        // Keep invalid amplitudes (including NaN) out of this multiply.
        let Ok(state) = self.validated() else { return Vec2::ZERO; };
        if !root.is_finite() || state.strength == 0.0 { return Vec2::ZERO; }
        let uniform = Uniform::from_state(state);
        let field = uniform.field;
        let amplitude = uniform.amplitudes[grass as usize];
        let xz = Vec2::new(root.x, root.z);
        let gust = gust_at::<false>(xz, state.direction, field[3], state.strength);
        let limit = state.strength * amplitude;
        let shear = gust.load * limit;
        if !cards || limit == 0. { return shear; }
        // Keep in step with the baked crown flex in wind.wgsl.
        let side = state.direction.perp();
        let across = xz.dot(side);
        let phase = field[3] - xz.dot(state.direction) * (std::f32::consts::TAU / (PERIOD as f32 * GUST_SPEED_MPS));
        let flex = state.direction * (0.34 * (43. * phase + 0.31 * across).sin())
            + side * (0.27 * (67. * phase - 0.23 * across).sin());
        (shear + flex * (limit * (1. - gust.storm_mix))).clamp_length_max(limit)
    }
}

#[derive(Default)]
pub(crate) struct Gust {
    pub load: Vec2,
    pub breeze_age: f32,
    pub storm_mix: f32,
}

pub(crate) fn storm_mix(strength: f32) -> f32 {
    smooth((strength - 0.65) / 0.35)
}

pub(crate) fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// One spatial wind impulse, sampled in closed form from its arrival time.
/// A compact shove bends a crown into the wind. At maximum displacement its
/// along-wind velocity is zero; it then rings freely around the local mean.
/// A smaller sideways component traces an arc instead of stopping at the crest.
/// The pressure itself has ended when the crown is still swinging.
fn crown_impulse<const PRESSURE: bool>(base: Vec2, heading: Vec2, peak: f32, age: f32, rise: f32,
    omega: f32, decay: f32, side_gain: f32, tail: f32) -> Vec2 {
    if age <= 0. || (PRESSURE && age >= rise) { return base; }
    let (along, side) = if age < rise {
        let (sin, cos) = (std::f32::consts::PI * age / rise).sin_cos();
        if PRESSURE { return base.lerp(heading * peak, sin * sin); }
        let bend = 0.5 - 0.5 * cos;
        (bend, sin * bend)
    } else {
        let t = age - rise;
        let (sin, cos) = (omega * t).sin_cos();
        let envelope = (-decay * t).exp() * tail;
        (envelope * (cos + decay / omega * sin),
            -envelope * sin * (std::f32::consts::PI / (rise * omega)))
    };
    let offset = heading * along + Vec2::new(-heading.y, heading.x) * (side_gain * side);
    // Relative to the moving equilibrium. Each new shove can recharge a crown
    // still ringing from the preceding one, without exceeding its culling bound.
    base * (1. - offset.length()) + peak * offset
}

/// CPU counterpart of plant_gust in wind_field.wgsl. The gust timetable is in
/// advected world coordinates, so a distant stand, branch and shadow all meet the
/// same front. A stable slot hash varies each impulse and its free decay.
pub(crate) fn gust_at<const PRESSURE: bool>(root: Vec2, direction: Vec2, phase: f32, strength: f32) -> Gust {
    let cross = Vec2::new(-direction.y, direction.x);
    let across = root.dot(cross);
    let advected = root.dot(direction) * (std::f32::consts::TAU / (PERIOD as f32 * GUST_SPEED_MPS)) - phase;
    let storm_mix = storm_mix(strength);
    let mut gust = Gust { storm_mix, ..Default::default() };
    if storm_mix < 1.0 {
        let leading = 9.0 * advected + 0.012 * across;
        let following = 17.0 * advected - 0.017 * across;
        let lateral = 11.0 * advected + 0.026 * across;
        let load = 0.49 + 0.36 * leading.sin() + 0.14 * following.sin();
        let cycles = -leading / std::f32::consts::TAU;
        gust.breeze_age = (cycles - cycles.floor()) * (PERIOD as f32 / 9.0);
        gust.load = direction * load + cross * (0.09 * lateral.sin());
    }
    if storm_mix == 0.0 { return gust; }

    let time = -advected * (PERIOD as f32 / std::f32::consts::TAU)
        + 1.5 * (0.018 * across).sin() + 0.6 * (0.041 * across).sin();
    // Unequal intervals tile each period exactly, including negative world coordinates.
    let block = (time / 30.).floor();
    let block_id = block.rem_euclid((STORM_PERIOD / 30.) as f32) as u32;
    let block_t = time - block * 30.;
    let split = 10.5 + (9. / 63.) * ((13 * block_id + 21) % 64) as f32;
    let (slot, local, duration) = if block_t < split {
        (block_id * 2, block_t, split)
    } else {
        (block_id * 2 + 1, block_t - split, 30. - split)
    };
    let mut bits = (slot + 1).wrapping_mul(0x9e3779b9);
    bits = (bits ^ (bits >> 16)).wrapping_mul(0x85ebca6b);
    bits ^= bits >> 13;
    let unit = |shift: u32| ((bits >> shift) & 15) as f32 / 15.;
    let start = (0.02 + 0.10 * unit(0)) * duration;
    let rise = 0.97 + 0.52 * unit(4);
    let omega = (2.56 + 0.56 * unit(8)) / rise;
    let decay = 0.46 + 0.30 * unit(12);
    let breadth = 0.94 + 0.06 * (0.031 * across + std::f32::consts::TAU * unit(24)).cos();
    let peak = (0.79 + 0.20 * unit(16)) * breadth;
    let heading = (direction + cross * (1.30 * unit(20) - 0.65)).normalize();
    let side = if bits & 0x8000_0000 == 0 { 0.28 } else { -0.28 };
    let background = direction * (0.14 + 0.046 * (17. * advected - 0.016 * across).sin())
        + cross * (0.046 * (23. * advected + 0.022 * across).sin());
    let tail = smooth((duration - local) / 1.3);
    let first = crown_impulse::<PRESSURE>(background, heading, peak, local - start,
        rise, omega, decay, side, tail);

    // A narrower eddy inside the same front re-excites the spring from a
    // slightly different heading. Its arrival, energy and width vary by front.
    let second = (0.42 + 0.20 * unit(28)) * duration;
    let side_heading = (heading + cross * (0.92 * unit(8) - 0.46)).normalize();
    let side_peak = (0.41 + 0.44 * unit(24)) * breadth;
    let response = crown_impulse::<PRESSURE>(first, side_heading, side_peak, local - second,
        rise * 0.79, omega * 1.15, decay * 1.12, -side, tail);
    gust.load = gust.load.lerp(response, storm_mix);
    gust
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Pod, Zeroable)]
struct Uniform {
    field: [f32; 4], // normalized X/Z direction, strength, bounded time phase
    amplitudes: [f32; 4], // tree shear, grass shear, reserved
}
impl Uniform {
    fn from_state(state: WindState) -> Self {
        if state.strength == 0.0 { return Self::zeroed(); }
        // Integer temporal harmonics make the wrapped phase continuous. Do the
        // modulo in f64 before narrowing so long sessions retain time precision.
        let phase = phase(&state);
        Self { field: [state.direction.x, state.direction.y, state.strength, phase],
            amplitudes: [state.tree_amplitude(), state.grass_shear, 0.0, 0.0] }
    }
}
/// Tree wind stops beyond a distance from every camera (Nanite's animation
/// min screen size, as a view-independent radius). Trees in rest pose are
/// static shadow casters; see static_sun::StaticSun::pin_frozen_trees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindFreeze {
    /// Sway fades out from here (m, horizontal distance to the nearest camera).
    pub fade_start: f32,
    /// Beyond this a tree is exactly at rest.
    pub frozen_beyond: f32,
}

impl WindFreeze {
    /// On by default: past ~90 m sway is a pixel or less, and trees at rest
    /// match the rest-pose foliage sun pages and can be cached shadow
    /// casters. Only the near shadow map still sees moving trees.
    pub const DEFAULT: Self = Self { fade_start: 60.0, frozen_beyond: 90.0 };

    /// `KERN_WIND_FREEZE`: unset gives [`Self::DEFAULT`], `0` or `off` turns
    /// freezing off, `start,end` in metres sets it.
    pub fn configured(value: Option<&str>) -> Option<Self> {
        match value.map(str::trim) {
            None | Some("") => Some(Self::DEFAULT),
            Some("0") | Some("off") => None,
            other => Self::parse(other),
        }
    }

    /// `start,end` in metres, e.g. `50,70`. Unset or invalid: off.
    pub fn parse(value: Option<&str>) -> Option<Self> {
        let (a, b) = value?.split_once(',')?;
        let (a, b) = (a.trim().parse::<f32>().ok()?, b.trim().parse::<f32>().ok()?);
        (a.is_finite() && b.is_finite() && a >= 0.0 && b > a && b <= 2000.0)
            .then_some(Self { fade_start: a, frozen_beyond: b })
    }

    /// CPU counterpart of the shader's amplitude factor.
    pub fn factor(&self, root: Vec3, cameras: &[Vec3]) -> f32 {
        let nearest = cameras.iter().take(MAX_FREEZE_CAMERAS)
            .map(|c| Vec2::new(root.x - c.x, root.z - c.z).length()).fold(f32::INFINITY, f32::min);
        if nearest >= self.frozen_beyond { return 0.0; }
        let t = ((nearest - self.fade_start) / (self.frozen_beyond - self.fade_start)).clamp(0.0, 1.0);
        1.0 - t * t * (3.0 - 2.0 * t)
    }
}

pub const MAX_FREEZE_CAMERAS: usize = 4;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Pod, Zeroable)]
struct FreezeUniform {
    params: [f32; 4],
    cameras: [[f32; 4]; MAX_FREEZE_CAMERAS],
}

impl FreezeUniform {
    fn new(freeze: Option<WindFreeze>, cameras: &[Vec3]) -> Self {
        let mut uniform = Self::zeroed();
        if let Some(freeze) = freeze {
            let count = cameras.len().min(MAX_FREEZE_CAMERAS);
            uniform.params = [freeze.fade_start, freeze.frozen_beyond, count as f32,
                if count > 0 { 1.0 } else { 0.0 }];
            // wind.wgsl reads cameras[k].xz. Keep actual XYZ coordinates;
            // packing XZ into XY would make every GPU camera's Z zero.
            for (slot, camera) in uniform.cameras.iter_mut().zip(cameras) {
                *slot = [camera.x, camera.y, camera.z, 0.0];
            }
        }
        uniform
    }
}

struct Cache {
    uniform: Uniform,
    freeze: FreezeUniform,
    clear_pending: bool,
}

impl Cache {
    fn set_freeze(&mut self, freeze: FreezeUniform) -> bool {
        if self.freeze == freeze { return false; }
        self.freeze = freeze;
        true
    }
}

// Both halves of a folded spray share the long UV diagonal. Hash its
// rest-space midpoint too: different sprays reuse the same atlas rectangle.
// The order of the corners and the cluster split do not enter the phase.
fn spray_tag(corners: [(Vec2, Vec3); 3]) -> u32 {
    let (a, b) = [(0, 1), (1, 2), (2, 0)].into_iter().max_by_key(|&(a, b)| {
        corners[a].0.distance_squared(corners[b].0).to_bits()
    }).unwrap();
    let uv = corners[a].0 + corners[b].0;
    let p = corners[a].1 + corners[b].1;
    let phase = uv.dot(Vec2::new(8.5, 15.5)) + p.dot(Vec3::new(0.71, 0.53, 1.13));
    // Reserve zero for wood.
    (1 + (phase.rem_euclid(1.) * 255.) as u32).min(255) << 24
}

impl crate::scene::Scene {
    /// Shared baked joint for a cluster-local triangle. Zero follows only
    /// the root. The same id on wood and foliage means they move together.
    pub fn tree_branch_id(&self, cluster: &crate::cluster::GpuCluster, triangle: u32) -> u32 {
        let base = cluster.order >> 2;
        if base == 0 || triangle >= cluster.tri_count { return 0; }
        self.tree_rig.get((base - 1 + triangle / 4) as usize)
            .map_or(0, |row| row[(triangle % 4) as usize])
    }

    /// Enable sway, branch joints and local flutter on a baked tree. Only trees
    /// with bark and leaf cards qualify. Terminal stand batches already use
    /// the upper triangle byte for member addresses and keep their own wind.
    pub fn register_tree_wind(&mut self, mesh: usize) {
        use crate::scene::{ALPHA_TEST, BARK_LAYER, THIN_FOLIAGE};
        let m = &self.meshes[mesh];
        let first = m.first_cluster as usize;
        let clusters = &self.clusters[first..first + m.cluster_count as usize];
        if !clusters.iter().any(|c| self.materials[c.material as usize].layer == BARK_LAYER) {
            return;
        }
        let leaves = ALPHA_TEST | THIN_FOLIAGE;
        let mut tagged = false;
        for c in clusters {
            // The terminal atlas holds still images of complete trees. The
            // crossed planes share root sway but never a blade phase.
            if self.materials[c.material as usize].flags & leaves != leaves
                || crate::tree_impostor::is_material(self, c.material) { continue; }
            let start = c.first_tri as usize;
            for packed in &mut self.tris[start..start + c.tri_count as usize] {
                let corners = [0, 8, 16].map(|shift| {
                    let local = (*packed >> shift) & 255u32;
                    let v = self.cluster_verts[(c.first_vert + local) as usize];
                    let v = &self.vertices[v as usize];
                    (Vec2::from(v.uv), Vec3::from(v.pos))
                });
                *packed = (*packed & 0x00ff_ffff) | spray_tag(corners);
                tagged = true;
            }
        }
        if tagged && !self.tree_wind_meshes.contains(&mesh) {
            let travel = baked_rig::register(self, mesh);
            if self.tree_wind_bounds.len() <= mesh { self.tree_wind_bounds.resize(mesh + 1, 0.); }
            self.tree_wind_bounds[mesh] = travel;
            self.tree_wind_meshes.push(mesh);
        }
    }
}

/// Store only the words up to the last opted-in root. Other scenes need one zero word.
fn tree_slot_mask(count: usize, ranges: &[std::ops::Range<usize>]) -> Result<Vec<u32>, String> {
    if ranges.iter().any(|r| r.start > r.end || r.end > count) {
        return Err("tree wind range outside scene instance pool".into());
    }
    let end = ranges.iter().filter(|r| !r.is_empty()).map(|r| r.end).max().unwrap_or(0);
    let mut mask = vec![0; end.div_ceil(32).max(1)];
    for slot in ranges.iter().cloned().flatten() {
        mask[slot / 32] |= 1u32 << (slot % 32);
    }
    Ok(mask)
}

// Mixed pools can reuse a tree slot for any other asset between frames.
// After the unconditional slot bits, store eligible dynamic slots and mesh
// starts. The GPU already has each live instance's first cluster. Checking
// both keeps static shadow casters at rest even if they share the mesh.
fn tree_mask(scene: &crate::scene::Scene) -> Result<Vec<u32>, String> {
    let count = scene.instances.len();
    let mut mask = tree_slot_mask(count, &scene.tree_wind_ranges)?;
    if scene.tree_wind_meshes.is_empty() { return Ok(mask); }
    let mut mark = |bit: usize| {
        if bit / 32 >= mask.len() { mask.resize(bit / 32 + 1, 0); }
        mask[bit / 32] |= 1 << (bit % 32);
    };
    for slot in scene.dynamic_instances.iter().cloned().flatten() {
        if slot >= count { return Err("dynamic slot outside wind instance pool".into()); }
        mark(count + slot);
    }
    // Mesh starts follow the two slot bitsets. The sign bit opts in even
    // when there's only one stem and no additional travel to reserve.
    let starts = (2 * count).div_ceil(32);
    for &id in &scene.tree_wind_meshes {
        let mesh = scene.meshes.get(id).ok_or("tree wind mesh outside scene")?;
        if mesh.cluster_count == 0 { continue; }
        let at = starts + mesh.first_cluster as usize;
        if at >= mask.len() { mask.resize(at + 1, 0); }
        let bound = scene.tree_wind_bounds.get(id).copied().unwrap_or_default();
        mask[at] = bound.to_bits() | 0x8000_0000;
    }
    Ok(mask)
}

/// Up to 256 world-space roots shared by static stand meshes. Each triangle's
/// high byte is its root index. Colour and shadow owners may share one palette.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeWindBatch {
    pub owners: Vec<usize>,
    pub roots: Vec<Vec3>,
}

fn batch_roots(count: usize, batches: &[TreeWindBatch]) -> Result<Vec<[f32; 4]>, String> {
    if batches.is_empty() { return Ok(Vec::new()); }
    let mut table = vec![[0.; 4]; count];
    for batch in batches {
        if batch.owners.is_empty() || batch.roots.is_empty() || batch.roots.len() > 256
            || batch.roots.iter().any(|r| !r.is_finite()) {
            return Err("a wind batch needs owners and 1..256 finite world roots".into());
        }
        // A header before each palette stores a conservative horizontal root
        // circle and the member count. The root circle can extend outside the
        // mesh sphere for leaning trees or a shadow cut containing only tips.
        let center = batch.roots.iter().map(|p| Vec2::new(p.x,p.z)).sum::<Vec2>() / batch.roots.len() as f32;
        let radius = batch.roots.iter().map(|p| center.distance(Vec2::new(p.x,p.z))).fold(0., f32::max);
        table.push([center.x, center.y, radius, -(batch.roots.len() as f32)]);
        let first = table.len();
        if first + batch.roots.len() >= 1 << 24 { return Err("wind root index exceeds exact f32 range".into()); }
        let min_y = batch.roots.iter().map(|r| r.y).fold(f32::INFINITY, f32::min);
        let max_y = batch.roots.iter().map(|r| r.y).fold(f32::NEG_INFINITY, f32::max);
        for &owner in &batch.owners {
            if owner >= count || table[owner][3] != 0. { return Err("wind batch owner out of range or repeated".into()); }
            table[owner] = [min_y, max_y, 0., first as f32];
        }
        table.extend(batch.roots.iter().map(|r| r.extend(0.).to_array()));
    }
    Ok(table)
}

pub struct WindRenderer {
    pipeline: wgpu::ComputePipeline,
    bind: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    coefficients: wgpu::Buffer,
    freeze: wgpu::Buffer,
    count: u32,
    cache: Mutex<Cache>,
}
impl WindRenderer {
    /// Instances and replacement masks are the live scene buffers. Streaming
    /// changes therefore need no CPU wind upload or allocation. Buffer records
    /// are vec4(shear_x, shear_z, conservative world displacement, reserved).
    pub fn new(gpu: &Gpu, instances: &wgpu::Buffer, replacements: &wgpu::Buffer,
        instance_count: usize) -> Result<Self, String> {
        Self::with_tree_slots(gpu, instances, replacements, instance_count, &[0], &[])
    }

    pub(crate) fn for_scene(gpu: &Gpu, instances: &wgpu::Buffer, replacements: &wgpu::Buffer,
        scene: &crate::scene::Scene) -> Result<Self, String> {
        Self::with_tree_slots(gpu, instances, replacements, scene.instances.len(), &tree_mask(scene)?, &scene.tree_wind_batches)
    }

    fn with_tree_slots(gpu: &Gpu, instances: &wgpu::Buffer, replacements: &wgpu::Buffer,
        instance_count: usize, mask: &[u32], batches: &[TreeWindBatch]) -> Result<Self, String> {
        let roots = batch_roots(instance_count, batches)?;
        let count = u32::try_from(instance_count.max(roots.len())).map_err(|_| "wind instance count exceeds u32")?;
        let bytes = u64::from(count.max(1)) * 16;
        if bytes > u64::from(gpu.limits.max_storage_buffer_binding_size)
            || count.div_ceil(64) > gpu.limits.max_compute_workgroups_per_dimension {
            return Err("wind coefficient buffer/workgroup count exceeds this GPU's limits".into());
        }
        let tree_slots = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("tree wind slot and mesh masks"), contents: bytemuck::cast_slice(mask),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let batch_roots = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("batched wind roots and owner offsets"),
            contents: if roots.is_empty() { &[0; 16] } else { bytemuck::cast_slice(&roots) },
            usage: wgpu::BufferUsages::STORAGE,
        });
        let initial = Uniform::zeroed();
        let uniform = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("wind state"), contents: bytemuck::bytes_of(&initial),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let coefficients = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("plant wind coefficients"), size: bytes,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let freeze = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("wind freeze"), contents: bytemuck::bytes_of(&FreezeUniform::zeroed()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let module = crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor {
            label: Some("plant wind"), source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("plant wind"), layout: None, module: &module,
            entry_point: Some("update_wind"), compilation_options: Default::default(), cache: gpu.pipeline_cache(),
        });
        let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("plant wind"), layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: instances.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: replacements.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: coefficients.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: freeze.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 5, resource: tree_slots.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 6, resource: batch_roots.as_entire_binding() },
            ],
        });
        Ok(Self { pipeline, bind, uniform, coefficients, freeze, count,
            cache: Mutex::new(Cache { uniform: initial, freeze: FreezeUniform::zeroed(), clear_pending: false }) })
    }

    pub fn buffer(&self) -> &wgpu::Buffer { &self.coefficients }

    /// Returns true only when the actual GPU field changes. Invalidate cached
    /// sun shadows on true, including active -> disabled. Disabled time changes
    /// are inert. No structural canopy invalidation is necessary.
    pub fn update(&self, gpu: &Gpu, state: &WindState) -> Result<bool, String> {
        let uniform = Uniform::from_state(state.validated()?);
        let mut cache = self.cache.lock().unwrap();
        if cache.uniform == uniform { return Ok(false); }
        cache.clear_pending |= cache.uniform.field[2] != 0.0 && uniform.field[2] == 0.0;
        cache.uniform = uniform;
        gpu.queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
        Ok(true)
    }

    /// This frame's cameras for the freeze radius (at most four are used).
    /// None disables freezing. Returns true when the uploaded field changes,
    /// including camera movement with fixed wind time. The caller must then
    /// invalidate combined sun depth; the pinned static partition stays valid.
    pub fn set_freeze(&self, gpu: &Gpu, freeze: Option<WindFreeze>, cameras: &[Vec3]) -> bool {
        let u = FreezeUniform::new(freeze, cameras);
        let mut cache = self.cache.lock().unwrap();
        if !cache.set_freeze(u) { return false; }
        gpu.queue.write_buffer(&self.freeze, 0, bytemuck::bytes_of(&u));
        true
    }

    /// Encode once BEFORE any cull/raster/shadow pass. Active fixed-time fields
    /// still dispatch each frame because streaming can repurpose instance slots.
    /// A disabled field dispatches once to clear previously animated slots.
    pub fn encode(&self, encoder: &mut wgpu::CommandEncoder,
        timestamp: Option<(&wgpu::QuerySet, u32)>) -> bool {
        let mut cache = self.cache.lock().unwrap();
        if self.count == 0 || (cache.uniform.field[2] == 0.0 && !cache.clear_pending) { return false; }
        cache.clear_pending = false;
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("plant wind"),
            timestamp_writes: timestamp.map(|(query_set, start)| wgpu::ComputePassTimestampWrites {
                query_set, beginning_of_pass_write_index: Some(start), end_of_pass_write_index: Some(start + 1),
            }),
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        pass.dispatch_workgroups(self.count.div_ceil(64), 1, 1);
        true
    }
}

pub(crate) fn branch_source() -> String {
    format!("{}\n{}", crate::shaders::source("branch_wind.wgsl"), crate::shaders::source("baked_branch.wgsl"))
}

pub(crate) fn wind_sources(source: impl Fn(&str) -> String) -> String {
    ["leaf_wind.wgsl", "wind_common.wgsl", "branch_wind.wgsl", "baked_branch.wgsl"].map(source).join("\n")
}

#[cfg(test)]
pub(crate) fn common_source() -> String {
    format!("{}\n{}", crate::shaders::source("leaf_wind.wgsl"), crate::shaders::source("wind_common.wgsl"))
}
/// The lighting helpers and the shade entry point, with the car materials.
/// Read from `KERN_SHADER_DIR` when it is set (see shaders.rs).
pub(crate) fn shade_source() -> String {
    shade_source_with(None)
}
pub(crate) fn shade_source_with(lighting: Option<&str>) -> String {
    let files = crate::shaders::SHARED_NAMES.map(|name| match lighting {
        Some(source) if name == "game_lighting.wgsl" => source.to_owned(),
        _ => crate::shaders::source(name),
    });
    format!("{}\n{}", include_str!("shaders/virtual_member.wgsl"), files.join("\n"))
}

#[cfg(test)]
#[path = "leaf_wind_tests.rs"]
mod leaf_wind_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batched_compute_shader_validates_for_webgpu() {
        let source = SHADER;
        let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
            .validate(&module).unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
    }

    #[test]
    fn a_stand_shares_only_its_own_root_palette_across_the_two_passes() {
        let a = TreeWindBatch { owners: vec![0,2], roots: vec![Vec3::ZERO, Vec3::ONE] };
        let b = TreeWindBatch { owners: vec![1], roots: vec![Vec3::Y * 3.] };
        let table = batch_roots(4, &[a.clone(), b]).unwrap();
        assert_eq!(table[0], [0., 1., 0., 5.]);
        assert_eq!(table[2], table[0]);
        assert_eq!(table[1], [3., 3., 0., 8.]);
        assert_eq!(table[3], [0.; 4]);
        assert_eq!(table[6], [1.,1.,1.,0.]);
        assert_eq!(table[4][3], -2.);
        assert!(batch_roots(4, &[a.clone(), a]).is_err());
    }

    #[test]
    fn spray_motion_agrees_across_both_halves_and_corner_orders() {
        let mut tags = std::collections::BTreeSet::new();
        for i in 0..20 {
            let x = i as f32 * 0.045;
            let [a,b,c,d] = [[x,0.25], [x+0.04,0.25], [x+0.04,0.5], [x,0.5]]
                .map(|uv| (Vec2::from(uv), Vec3::ZERO));
            let tag = spray_tag([a,b,c]);
            assert_eq!(tag, spray_tag([c,d,a]));
            assert_eq!(tag, spray_tag([b,a,d]));
            assert_eq!(tag, spray_tag([d,c,b]));
            assert_ne!(tag, spray_tag([a,b,c].map(|(uv, p)| (uv, p + Vec3::Y))));
            assert_ne!(tag, 0);
            assert_eq!(tag & 0x00ff_ffff, 0);
            tags.insert(tag);
        }
        assert!(tags.len() >= 12);
    }

    #[test]
    fn streamed_roots_share_one_wind_bit_per_slot() {
        assert_eq!(tree_slot_mask(10_000, &[]).unwrap(), [0]);
        assert_eq!(tree_slot_mask(120, &[30..34, 32..35, 68..69, 119..119]).unwrap(),
            [0xc0000000, 7, 16]);
        assert!(tree_slot_mask(12, &[9..13]).is_err());
    }

    #[test]
    fn mixed_slots_follow_the_current_mesh_and_exclude_static_owners() {
        let mut scene = crate::scene::Scene::default();
        for m in 0..2 {
            scene.add_mesh(&crate::primitives::cube(m).mesh());
        }
        let count = 35;
        for _ in 0..count { scene.add_instance(0, glam::Affine3A::IDENTITY); }
        scene.tree_wind_ranges.push(1..2);
        scene.dynamic_instances.push(29..35);
        scene.tree_wind_meshes.push(1);
        let mask = tree_mask(&scene).unwrap();
        let bit = |i: usize| mask.get(i / 32).is_some_and(|word| word & (1 << (i % 32)) != 0);
        let active = |owner: usize, mesh: usize| bit(owner) ||
            (bit(count + owner) && mask[(2 * count).div_ceil(32) + scene.meshes[mesh].first_cluster as usize] != 0);
        assert!(active(1, 0)); // Dedicated tree slot
        assert!(active(34, 1));
        assert!(!active(34, 0)); // Slot now contains a prop
        assert!(!active(28, 1)); // Same tree mesh, static caster

        let state = WindState { strength: 0.35, time_seconds: 1.5, ..Default::default() };
        assert_eq!(state.sample_instance_shear(&scene, 34), Vec2::ZERO);
        for id in [28, 34] { scene.instances[id].first_cluster = scene.meshes[1].first_cluster; }
        assert_eq!(state.sample_instance_shear(&scene, 28), Vec2::ZERO);
        assert_ne!(state.sample_instance_shear(&scene, 34), state.sample_shear(Vec3::ZERO, false));
    }

    #[test]
    fn storms_raise_only_the_tree_amplitude_and_respect_the_shear_budget() {
        let mut previous = 0.;
        for i in 1..=100 {
            let strength = i as f32 / 100.;
            let wind = WindState { strength, ..Default::default() };
            let u = Uniform::from_state(wind);
            assert_eq!(u.field[2], strength); // blade drive
            assert_eq!(u.amplitudes[1], wind.grass_shear);
            if strength <= 0.65 { assert_eq!(u.amplitudes[0], wind.tree_shear); }
            assert!(u.amplitudes[0] >= previous);
            previous = u.amplitudes[0];
            for tree_shear in [0., 0.045, 0.16, MAX_TREE_SHEAR] {
                let tree = WindState { tree_shear, ..wind };
                assert!((tree_shear..=MAX_TREE_SHEAR).contains(&tree.tree_amplitude()));
            }
        }
        assert!((previous - 0.075).abs() < 1e-6);
        let mut peak = 0f32;
        for i in 0..600 {
            let wind = WindState { strength: 1., time_seconds: i as f64 / 10., ..Default::default() };
            let tip = wind.sample_shear(Vec3::ZERO, false) * 10.;
            peak = peak.max(tip.length());
        }
        assert!((0.6..=0.75).contains(&peak), "10 m tree peak {peak} m");
    }

    #[test]
    fn baked_crown_flex_stays_in_bounds_and_yields_to_storm_rebound() {
        let root = Vec3::new(-92., 0., 79.);
        for strength in [0., 0.35, 0.65, 0.85, 1.] {
            let state = WindState { strength, tree_shear: 0.045, ..Default::default() };
            let at = |t| WindState { time_seconds: t, ..state }.shear_at(root, false, true);
            for tick in 0..480 {
                let t = tick as f64 * 0.25;
                let flex = at(t);
                assert!(flex.length() <= strength * state.tree_amplitude() + 1e-6);
                if strength == 1. || strength == 0. {
                    let plain = WindState { time_seconds: t, ..state }.sample_shear(root, false);
                    assert!(plain.distance(flex) < 1e-6);
                }
            }
            let period = if strength > 0.65 { STORM_PERIOD } else { PERIOD };
            assert!(at(period - 1e-5).distance(at(1e-5)) < 1e-5);
        }
    }

    #[test]
    fn freeze_is_on_by_default_and_can_be_turned_off_or_set() {
        assert_eq!(WindFreeze::configured(None), Some(WindFreeze::DEFAULT));
        assert_eq!(WindFreeze::configured(Some("0")), None);
        assert_eq!(WindFreeze::configured(Some("off")), None);
        assert_eq!(WindFreeze::configured(Some("50,70")), Some(WindFreeze { fade_start: 50.0, frozen_beyond: 70.0 }));
        assert_eq!(WindFreeze::configured(Some("70,50")), None);
    }

    #[test]
    fn freeze_uniform_uses_actual_xz_for_nonzero_z_cameras() {
        let freeze = WindFreeze { fade_start: 50.0, frozen_beyond: 70.0 };
        let cameras = [Vec3::new(-150.0, 12.0, -500.0), Vec3::new(230.0, -20.0, 900.0),
            Vec3::new(710.0, 40.0, -330.0), Vec3::new(-930.0, 85.0, 260.0)];
        assert_eq!(std::mem::size_of::<FreezeUniform>(), 80);
        assert_eq!(std::mem::offset_of!(FreezeUniform, cameras), 16);
        // Decode the exact bytes uploaded to the WGSL vec4 array. This catches
        // the old [x,z,0,0] host packing even though WindFreeze::factor alone
        // (which receives Vec3s directly) was already correct.
        for count in [1, 4] {
            let uniform = FreezeUniform::new(Some(freeze), &cameras[..count]);
            let words: &[f32] = bytemuck::cast_slice(bytemuck::bytes_of(&uniform));
            assert_eq!(words[2], count as f32);
            let decoded: Vec<_> = (0..count).map(|i| Vec3::new(words[4 + i * 4], 0.0, words[6 + i * 4])).collect();
            for (i, &camera) in cameras[..count].iter().enumerate() {
                assert_eq!(decoded[i], Vec3::new(camera.x, 0.0, camera.z));
                for (distance, expected) in [(0.0, 1.0), (60.0, 0.5), (70.0, 0.0), (90.0, 0.0)] {
                    let root = camera + Vec3::Z * distance;
                    assert_eq!(freeze.factor(root, &decoded), expected);
                    assert_eq!(freeze.factor(root, &decoded), freeze.factor(root, &cameras[..count]));
                }
            }
        }
        assert!(include_str!("shaders/wind.wgsl").contains("freeze.cameras[k].xz"));
    }

    #[test]
    fn freeze_uniform_disables_empty_or_absent_camera_fields() {
        let freeze = WindFreeze { fade_start: 50.0, frozen_beyond: 70.0 };
        assert!(FreezeUniform::new(None, &[Vec3::new(100.0, 20.0, -500.0)]) == FreezeUniform::zeroed());
        let empty = FreezeUniform::new(Some(freeze), &[]);
        assert_eq!(empty.params[2..], [0.0, 0.0]);
        assert_eq!(empty.cameras, [[0.0; 4]; MAX_FREEZE_CAMERAS]);
    }

    #[test]
    fn fixed_time_camera_freeze_changes_invalidate_but_identical_uploads_do_not() {
        let freeze = WindFreeze { fade_start: 50.0, frozen_beyond: 70.0 };
        let uniform = Uniform::from_state(WindState { strength: 0.8, time_seconds: 1.9,
            ..Default::default() });
        let mut cache = Cache { uniform, freeze: FreezeUniform::zeroed(), clear_pending: false };
        let camera = Vec3::new(150.0, 12.0, -500.0);
        let first = FreezeUniform::new(Some(freeze), &[camera]);
        assert!(cache.set_freeze(first));
        assert!(!cache.set_freeze(first));
        assert!(cache.set_freeze(FreezeUniform::new(Some(freeze), &[camera + Vec3::Z])));
        assert!(cache.set_freeze(FreezeUniform::new(Some(freeze), &[camera, camera + Vec3::Z * 100.0])));
        assert!(cache.set_freeze(FreezeUniform::new(None, &[camera])));
        assert!(!cache.set_freeze(FreezeUniform::new(None, &[camera + Vec3::Z])));
        assert!(cache.uniform == uniform, "camera invalidation must not advance wind time");
    }

    #[test]
    fn validation_and_disabled_time_are_safe() {
        let valid = WindState { strength: 0.3, ..Default::default() };
        for invalid in [WindState { strength: 1.1, ..valid }, WindState { time_seconds: f64::NAN, ..valid },
            WindState { direction: Vec2::ZERO, ..valid }, WindState { grass_shear: 0.7, ..valid }] {
            assert!(invalid.validated().is_err());
        }
        assert!(WindState { direction: Vec2::new(8.0, 3.0), ..valid }.validated().unwrap().direction.is_normalized());
        assert_eq!(std::mem::size_of::<Uniform>(), 32);
        assert!(Uniform::from_state(WindState::default()) == Uniform::zeroed());
        assert!(Uniform::from_state(WindState { time_seconds: 1e12, ..Default::default() }) == Uniform::zeroed());
    }

    #[test]
    fn phase_is_root_stable_bounded_and_continuous_across_wrap() {
        let root = Vec3::new(-386.3, 120.0, 234.6);
        let state = WindState { strength: 1.0, tree_shear: MAX_TREE_SHEAR, ..Default::default() };
        // Smooth peaks include the oblique velocity of the secondary impulse.
        let rate = 2.;
        let mut previous = Vec2::ZERO;
        for i in 0..480 {
            let state = WindState { time_seconds: i as f64 * 0.25, ..state };
            let tree = state.sample_shear(root, false);
            let grass = state.sample_shear(root, true);
            assert!(tree.length() <= state.tree_shear);
            assert!(grass.length() <= state.grass_shear);
            assert_eq!(tree, state.sample_shear(root + Vec3::Y * 400.0, false));
            assert!((tree - state.sample_shear(root, false)).length() == 0.0);
            if i != 0 { assert!((tree - previous).length() <= rate * 0.25 * state.tree_shear + 1e-5); }
            previous = tree;
        }
        let before = WindState { time_seconds: STORM_PERIOD - 1e-5, ..state }.sample_shear(root, true);
        let after = WindState { time_seconds: STORM_PERIOD + 1e-5, ..state }.sample_shear(root, true);
        assert!((before-after).length() < 1e-4);
    }

    #[test]
    fn storm_fronts_vary_in_strength_spacing_and_heading_with_moving_lulls() {
        let state = WindState { strength: 1., direction: Vec2::X, ..Default::default() };
        let mut arrivals = Vec::new();
        let mut crest = Vec2::ZERO;
        let mut crests = Vec::new();
        let mut quiet = Vec::new();
        for tick in 0..14400 {
            let time = tick as f64 / 60.;
            let load = WindState { time_seconds: time, ..state }.sample_gust(Vec3::ZERO);
            let speed = load.length();
            if speed > 0.58 {
                if crest == Vec2::ZERO { arrivals.push(time); }
                if speed > crest.length() { crest = load; }
            } else if crest != Vec2::ZERO {
                crests.push(crest);
                crest = Vec2::ZERO;
            }
            if speed < 0.25 { quiet.push(load); }
        }
        // A deep trough between two crests and irregular long gaps distinguish
        // compound fronts from a repeated sine or a pulse on a fixed clock.
        let gaps: Vec<_> = arrivals.windows(2).map(|a| a[1] - a[0]).collect();
        assert!(arrivals.len() > 16 && gaps.iter().any(|&gap| gap < 7.) && gaps.iter().any(|&gap| gap > 15.), "{gaps:?}");
        assert!(crests.iter().any(|v| v.length() > 0.85) && crests.iter().any(|v| v.length() < 0.75));
        assert!(crests.iter().any(|v| v.y > 0.2) && crests.iter().any(|v| v.y < -0.2));
        assert!(quiet.len() > 1200 && quiet.iter().any(|v| v.x < 0.14) && quiet.iter().any(|v| v.x > 0.22));
    }

    #[test]
    fn a_passing_shove_leaves_a_free_decaying_crown_spring() {
        let position = |age| crown_impulse::<false>(Vec2::ZERO, Vec2::X,
            0.95, age, 1.25, 2.35, 0.59, 0.28, 1.);
        let pressure = |age| crown_impulse::<true>(Vec2::ZERO, Vec2::X,
            0.95, age, 1.25, 2.35, 0.59, 0.28, 1.);
        assert!(pressure(0.62).x > 0.94);
        let mut peaks = Vec::new();
        let mut previous = position(1.25);
        let mut velocity = 1.0;
        for i in 1..1000 {
            let age = 1.25 + i as f32 / 120.;
            assert_eq!(pressure(age), Vec2::ZERO);
            let p = position(age);
            let next_velocity = p.x - previous.x;
            if next_velocity * velocity < 0. { peaks.push(previous.x); }
            velocity = next_velocity;
            previous = p;
        }
        assert!(peaks.len() >= 6 && peaks[0] > 0.9 && peaks[1] < -0.35);
        for pair in peaks.windows(2) {
            assert!(pair[0] * pair[1] < 0.);
            let ratio = (pair[1] / pair[0]).abs();
            assert!((0.4..0.52).contains(&ratio), "successive free amplitudes {pair:?}");
        }
        // Along-flow velocity reverses continuously while a small sideways
        // velocity carries the crown around the turning point.
        let peak = position(1.25);
        let before = (peak - position(1.249)) * 1000.;
        let after = (position(1.251) - peak) * 1000.;
        assert!((before - after).length() < 0.02 && before.y.abs() > 0.2);
    }

    #[test]
    fn storm_keeps_moving_at_high_deflection_and_recovers_between_impulses() {
        let mut high_frames = 0;
        let mut stalled = 0;
        let mut longest_stall = 0;
        let mut axial_recoils = 0;
        let mut side_reversals = 0;
        let mut peak_speed = 0.0_f32;
        let mut previous = Vec2::ZERO;
        let mut previous_velocity = Vec2::ZERO;
        for tick in 0..36000 {
            let wind = WindState { strength: 1., direction: Vec2::X,
                time_seconds: f64::from(tick) / 60., ..Default::default() };
            let p = wind.sample_gust(Vec3::ZERO);
            assert!(p.length() <= 1.00001);
            let velocity = (p - previous) * 60.;
            if p.x > 0.60 {
                high_frames += 1;
                if velocity.length() < 0.08 { stalled += 1; } else { stalled = 0; }
                longest_stall = longest_stall.max(stalled);
            } else { stalled = 0; }
            if p.x < -0.1 && previous.x >= -0.1 { axial_recoils += 1; }
            if velocity.y * previous_velocity.y < 0. && p.length() > 0.35 { side_reversals += 1; }
            if tick > 0 { peak_speed = peak_speed.max(velocity.length()); }
            previous = p;
            previous_velocity = velocity;
        }
        assert!(high_frames > 1000 && axial_recoils > 30 && side_reversals > 90);
        assert!(longest_stall < 8, "high-deflection stall {longest_stall} frames");
        assert!((1.0..4.0).contains(&peak_speed), "peak speed {peak_speed}");
    }

    #[test]
    fn gusts_cross_neighbouring_crowns_then_arrive_downwind() {
        let origin = Vec3::new(-270.0, 13.0, 61.0);
        let direction = Vec2::new(0.8, -0.6);
        let downwind = Vec3::new(direction.x, 0.0, direction.y);
        let crosswind = Vec3::new(-direction.y, 0.0, direction.x);
        let mut zero_lag_dot = [0.0; 3];
        let mut energy = [0.0; 4];
        for i in 0..480 {
            let state = WindState { direction, strength: 1.0, time_seconds: i as f64 * 0.25, ..Default::default() };
            let at = |p: Vec3| state.sample_gust(p) - direction * 0.49;
            let reference = at(origin);
            energy[0] += reference.length_squared();
            for (j,offset) in [downwind * 6.0, crosswind * 10.0, downwind * 65.0].into_iter().enumerate() {
                let neighbour = at(origin + offset);
                zero_lag_dot[j] += reference.dot(neighbour);
                energy[j+1] += neighbour.length_squared();
            }
            let later = WindState { time_seconds: state.time_seconds + 2.0, ..state };
            assert!((later.sample_gust(origin + downwind * 24.0) - state.sample_gust(origin)).length() < 4e-5);
        }
        let correlation = |j:usize| zero_lag_dot[j] / (energy[0] * energy[j+1]).sqrt();
        // These trees see the same moving front half a second apart. Their
        // signed motion is correlated even at zero lag and equal at its actual delay.
        assert!(correlation(0) > 0.78, "6 m downwind {}", correlation(0));
        assert!(correlation(1) > 0.97, "10 m crosswind {}", correlation(1));
        assert!(correlation(2).abs() < 0.85, "65 m downwind {}", correlation(2));
    }

    #[test]
    fn anchored_shear_preserves_volume_and_normal_tangency_with_safe_bounds() {
        let root = Vec3::new(12.0, 8.0, -30.0);
        let shear = Vec2::new(0.035, -0.027);
        let deform = |p: Vec3| p + Vec3::new(shear.x, 0.0, shear.y) * (p.y-root.y);
        let normal = |n: Vec3| Vec3::new(n.x, n.y-shear.dot(Vec2::new(n.x,n.z)), n.z).normalize();
        assert_eq!(deform(root), root);
        let a = Vec3::new(3.0, 2.0, -1.0);
        let b = Vec3::new(-1.0, 4.0, 2.0);
        let da = deform(root+a)-root;
        let db = deform(root+b)-root;
        assert!(normal(a.cross(b)).dot(da).abs() < 1e-5);
        assert!(normal(a.cross(b)).dot(db).abs() < 1e-5);
        let basis = glam::Mat3::from_cols(Vec3::X, Vec3::new(shear.x,1.0,shear.y), Vec3::Z);
        assert!((basis.determinant()-1.0).abs()<1e-6);
        let centre = root+Vec3::new(1.0,7.0,-2.0);
        let radius = 10.0;
        let padding = ((centre.y-root.y).abs()+radius)*shear.length();
        for i in 0..360 {
            let angle = i as f32 * std::f32::consts::PI/180.0;
            let p = centre+Vec3::new(angle.cos(),angle.sin(),0.0)*radius;
            assert!(deform(p).distance(centre)<=radius+padding+1e-5);
        }
    }
}
