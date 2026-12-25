//! Exact static/dynamic partition of the shared source-geometry sun shadow.
//!
//! Static depth is rendered with the SAME light projection, source LOD,
//! alpha test and raster bias as the ordinary sun pass. A texture copy seeds
//! the final depth target; dynamic casters then render with Load and Less.
//! This is min(static, dynamic), not a blurred or rest-pose shadow proxy.
//! No camera visibility list may be used to construct either caster list.
//!
//! One additional Depth32Float map costs 64 MiB at 4096 square, two with the
//! next map drawn ahead. There is no second dynamic map or fullscreen merge. The caller times the GPU copy and
//! both caster passes separately, and commits the cache only after submit.
//!
//! Moving cameras leave the guard every second or so, and drawing the whole
//! map in that frame was a hitch (3.4 ms in Sideways with four players). So
//! the next map is drawn ahead (`Ahead`): when the cameras come near the edge
//! of the guard, one strip of it a frame in a second depth map with its own
//! owner list, and both are swapped in once it is whole. A camera cut, or
//! anything that changes the casters, still draws the map at once.

use crate::{Gpu, scene::{Scene, GpuInstance, GeometryCategory, FOLIAGE, NO_SHADOW,
    LIVE_GRASS, WIND_GRASS, PART_WIND}};
use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

pub const SKIPPED: u32 = 0;
pub const STATIC: u32 = 1;
pub const DYNAMIC: u32 = 2;

/// Optional shared-map guard, independent of the split-cache switch. Invalid
/// settings retain the existing projection. Near shadows never use this.
pub fn configured_guard(value: Option<&str>) -> f32 {
    value.and_then(|v|v.parse::<f32>().ok()).filter(|v|v.is_finite() && (0.0..=128.0).contains(v)).unwrap_or(0.0)
}

pub const FULL_COVERAGE_NDC: f32 = 0.75;

/// Stateful light-space anchor only; scene caster Z bounds remain the caller's
/// responsibility and may expand independently without losing offscreen depth.
#[derive(Default)]
pub struct GuardedAnchor { previous: Option<(Vec3, [u32;3], u32)> }

impl GuardedAnchor {
    /// Keep each receiver's spherical support inside the fully weighted XY
    /// portion of the map. This includes a texel and floating-point allowance.
    /// A sun/extent change or teleport recentres immediately, never gradually.
    pub fn update(&mut self, receivers: &[Vec3], sun: Vec3, extent: f32,
        support_m: f32, resolution: u32) -> Result<(Vec3,bool),String> {
        if receivers.is_empty() || receivers.iter().any(|v|!v.is_finite()) || !sun.is_finite()
            || sun.length_squared()<1e-12 || !extent.is_finite() || extent<=0.0
            || !support_m.is_finite() || support_m<0.0 || resolution==0 {
            return Err("invalid guarded sun receiver/projection state".into());
        }
        let z=sun.normalize(); let up=if z.y.abs()>0.99{Vec3::Z}else{Vec3::Y};
        let x=up.cross(z).normalize(); let y=z.cross(x);
        let sun_key=sun.to_array().map(f32::to_bits);
        let texel=2.0*extent/resolution as f32;
        let covers=|anchor:Vec3| {
            let cx=(x.dot(anchor)/texel).round()*texel;
            let cy=(y.dot(anchor)/texel).round()*texel;
            let roundoff=16.0*f32::EPSILON*(cx.abs()+cy.abs()+extent+1.0);
            receivers.iter().all(|p| (x.dot(*p)-cx).abs().max((y.dot(*p)-cy).abs())
                +support_m+texel+roundoff <= FULL_COVERAGE_NDC*extent)
        };
        if let Some((anchor,previous_sun,previous_extent))=self.previous {
            if sun_key==previous_sun && extent.to_bits()==previous_extent && covers(anchor) {
                return Ok((anchor,false));
            }
        }
        // Average in f64 so large coordinates do not overflow during summation.
        let centre=receivers.iter().fold(glam::DVec3::ZERO,|sum,p|sum+p.as_dvec3())/receivers.len() as f64;
        let anchor=centre.as_vec3();
        if !anchor.is_finite() || !covers(anchor) {
            return Err("guarded sun extent does not conservatively cover every receiver".into());
        }
        self.previous=Some((anchor,sun_key,extent.to_bits()));
        Ok((anchor,true))
    }

    /// Metres the receivers can still move, in any direction, before `update`
    /// recentres. Negative: it recentres now. None before the first update.
    pub fn slack(&self, receivers: &[Vec3], sun: Vec3, extent: f32, support_m: f32) -> Option<f32> {
        let (anchor,sun_key,previous_extent)=self.previous?;
        if sun.to_array().map(f32::to_bits)!=sun_key || extent.to_bits()!=previous_extent {return None;}
        let z=sun.normalize(); let up=if z.y.abs()>0.99{Vec3::Z}else{Vec3::Y};
        let x=up.cross(z).normalize(); let y=z.cross(x);
        let far=receivers.iter().map(|p|x.dot(*p-anchor).abs().max(y.dot(*p-anchor).abs())).fold(0.0f32,f32::max);
        Some(FULL_COVERAGE_NDC*extent-support_m-far)
    }

    /// Take over the anchor of a map drawn ahead. `update` still checks that
    /// it covers the receivers.
    pub fn adopt(&mut self, anchor: Vec3, sun: Vec3, extent: f32) {
        self.previous=Some((anchor,sun.to_array().map(f32::to_bits),extent.to_bits()));
    }
}

/// How far ahead of the guard's edge the next map starts: the way the fastest
/// camera goes in the frames its strips take, half as much again and two frames
/// to spare, and at most half the guard.
pub fn ahead_metres(moved_m: f32, strips: u32, guard_m: f32) -> f32 {
    if moved_m.is_finite() {(moved_m*1.5*(strips+2) as f32).min(guard_m*0.5)} else {0.0}
}

/// Cull planes `[left, right]` of strip `index` of `strips` across a sun map,
/// from the map's own left and right planes. A caster that lies across an edge
/// is drawn in both strips, at the same depth.
pub fn strip_planes(view_proj: Mat4, index: u32, strips: u32) -> [[f32;4];2] {
    let m=view_proj.transpose();
    let at=|i:u32|2.0*i as f32/strips as f32-1.0;
    [m.x_axis-m.w_axis*at(index), m.w_axis*at(index+1)-m.x_axis].map(|p|(p/p.truncate().length()).to_array())
}

/// Counts describe source owners, not selected clusters or raster triangles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CasterCounts {
    pub static_casters: u32,
    pub dynamic_casters: u32,
    pub skipped: u32,
}

fn class(instance: &GpuInstance, animated: bool, frozen: bool) -> u32 {
    // Procedural terrain slots fill at runtime; an empty one is still dynamic.
    if instance.flags & crate::procedural_terrain::PROCEDURAL != 0 && instance.flags & NO_SHADOW == 0 { return DYNAMIC; }
    if instance.cluster_count == 0 || instance.flags & NO_SHADOW != 0 { return SKIPPED; }
    // A tree past the wind freeze radius stands exactly at rest (wind.wgsl),
    // so its depth is as static as a rock until the cameras are re-pinned.
    if frozen && !animated && instance.flags & FOLIAGE != 0
        && instance.flags & (LIVE_GRASS | WIND_GRASS | PART_WIND | crate::scene::SKINNED) == 0
        && instance.category() == GeometryCategory::Trees {
        return STATIC;
    }
    // Include provenance as a conservative exclusion even if an asset omitted
    // its wind flag. SOLID alone is not dynamic: buildings/rocks use it too.
    if animated || instance.flags & (FOLIAGE | LIVE_GRASS | WIND_GRASS | PART_WIND | crate::scene::SKINNED | crate::procedural_terrain::PROCEDURAL) != 0
        || matches!(instance.category(), GeometryCategory::Trees | GeometryCategory::Grass | GeometryCategory::Cars) {
        DYNAMIC
    } else { STATIC }
}

/// CPU source ownership plus a fixed-layout GPU list. Original owner IDs never
/// change, so the same live instance/wind buffers serve both shadow passes.
struct Partition {
    gpu_owned:Option<std::ops::Range<usize>>,
    sources: Vec<GpuInstance>,
    animated: Vec<bool>,
    /// Trees beyond the freeze radius of every pinned camera.
    frozen: Vec<bool>,
    /// Header [static count, dynamic count, static offset, dynamic offset],
    /// N class words, N static-owner slots, N dynamic-owner slots. Offsets are
    /// u32 WORD offsets. The unused tail of each list is zero and never read.
    words: Vec<u32>,
    counts: CasterCounts,
}

impl Partition {
    fn new(scene: &Scene) -> Result<Self, String> {
        let n = scene.instances.len();
        let word_count = n.checked_mul(3).and_then(|v| v.checked_add(4))
            .filter(|&v| v <= u32::MAX as usize).ok_or("sun caster list exceeds u32 addressing")?;
        let mut animated = vec![false; n];
        let mut mark = |owner: u32| -> Result<(), String> {
            let slot = animated.get_mut(owner as usize).ok_or("animated sun caster owner is outside scene")?;
            *slot = true;
            Ok(())
        };
        for range in scene.dynamic_instances.iter().chain(&scene.tree_wind_ranges) { for owner in range.clone() {mark(owner as u32)?;} }
        for batch in &scene.tree_wind_batches { for &owner in &batch.owners { mark(owner as u32)?; } }
        for part in &scene.part_wind { if let Some(owner) = part.owner { mark(owner)?; } }
        for attachment in &scene.part_attachments { mark(attachment.owner)?; }
        if let Some(animation) = &scene.baked_animations {
            for part in &animation.parts { mark(part.owner)?; }
        }
        let gpu_owned=scene.gpu_forest.as_ref().map(|f|f.first_owner as usize..f.first_owner as usize+f.slots as usize);
        if gpu_owned.as_ref().is_some_and(|r|r.end>n){return Err("GPU sun caster range outside scene".into());}
        let mut result = Self { gpu_owned,sources: scene.instances.clone(), frozen: vec![false; n], animated,
            words: vec![0; word_count], counts: CasterCounts::default() };
        result.rebuild();
        Ok(result)
    }

    fn kind(&self,owner:usize,source:&GpuInstance,frozen:bool)->u32 {
        // The CPU placeholder is not the current GPU-published caster. Keep
        // every reserved slot eligible; GPU culling handles empty/NO_SHADOW.
        if self.gpu_owned.as_ref().is_some_and(|r|r.contains(&owner)){DYNAMIC}
        else{class(source,self.animated[owner],frozen)}
    }
    fn rebuild(&mut self) {
        let mut words = std::mem::take(&mut self.words);
        self.counts = self.list(&self.frozen, &mut words);
        self.words = words;
    }

    /// Write the owner lists for these frozen trees into `words`.
    fn list(&self, frozen: &[bool], words: &mut [u32]) -> CasterCounts {
        words.fill(0);
        let mut counts = CasterCounts::default();
        let n = self.sources.len();
        let static_start = 4 + n;
        let dynamic_start = static_start + n;
        words[2] = static_start as u32;
        words[3] = dynamic_start as u32;
        for (owner, source) in self.sources.iter().enumerate() {
            let kind = self.kind(owner,source,frozen[owner]);
            words[4 + owner] = kind;
            match kind {
                STATIC => {
                    words[static_start + counts.static_casters as usize] = owner as u32;
                    counts.static_casters += 1;
                }
                DYNAMIC => {
                    words[dynamic_start + counts.dynamic_casters as usize] = owner as u32;
                    counts.dynamic_casters += 1;
                }
                _ => counts.skipped += 1,
            }
        }
        words[0] = counts.static_casters;
        words[1] = counts.dynamic_casters;
        counts
    }

    fn is_frozen(source: &GpuInstance, cameras: &[Vec3], radius: f32) -> bool {
        let root = glam::Vec2::new(source.rows[0][3], source.rows[2][3]);
        !cameras.is_empty() && cameras.iter().all(|c| root.distance(glam::Vec2::new(c.x, c.z)) >= radius)
    }

    /// Mark trees whose root is at least `radius` (horizontal) from every
    /// camera. Returns whether any tree changed class.
    fn pin_frozen(&mut self, cameras: &[Vec3], radius: f32) -> bool {
        let mut changed = false;
        for (owner, source) in self.sources.iter().enumerate() {
            let frozen = Self::is_frozen(source, cameras, radius);
            if frozen != self.frozen[owner] {
                let before = self.kind(owner,source,self.frozen[owner]);
                self.frozen[owner] = frozen;
                changed |= before != self.kind(owner,source,frozen);
            }
        }
        if changed { self.rebuild(); }
        changed
    }

    /// Validate the complete range before mutating. An instance may cease to
    /// be static (or start casting again), which also invalidates old depth.
    fn update(&mut self, first: usize, instances: &[GpuInstance]) -> Result<(bool, bool), String> {
        let end = first.checked_add(instances.len()).filter(|&v| v <= self.sources.len())
            .ok_or("sun caster update exceeds uploaded scene")?;
        let mut dirty = false;
        let mut membership = false;
        for (offset, (&before, &after)) in self.sources[first..end].iter().zip(instances).enumerate() {
            if bytemuck::bytes_of(&before) == bytemuck::bytes_of(&after) { continue; }
            let owner = first + offset;
            let old = self.kind(owner,&before,self.frozen[owner]);
            // A changed transform invalidates the proof that this root stays
            // outside every pinned camera's wind radius. Keep it dynamic until
            // the next explicit pin certifies its new position.
            if before.rows != after.rows { self.frozen[owner] = false; }
            let new = self.kind(owner,&after,self.frozen[owner]);
            dirty |= old == STATIC || new == STATIC;
            membership |= old != new;
        }
        self.sources[first..end].copy_from_slice(instances);
        if membership { self.rebuild(); }
        Ok((dirty, membership))
    }
}

/// Exact raster key. No epsilon comparison: a reused depth image must have
/// exactly the same projection. `raster_revision` covers any additional caster
/// policy, shader, material/texture, bias or geometry change outside this API.
/// Sun strength and sky radiance do not change depth and are deliberately absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SunRasterKey {
    projection: [u32; 16],
    alpha_cut: u32,
    lod_pixels: u32,
    raster_revision: u64,
}

impl SunRasterKey {
    pub fn new(view_proj: Mat4, alpha_cut: f32, lod_pixels: f32, raster_revision: u64) -> Result<Self, String> {
        if !view_proj.is_finite() || !alpha_cut.is_finite() || !(0.0..=1.0).contains(&alpha_cut)
            || !lod_pixels.is_finite() || lod_pixels < 0.0 {
            return Err("static sun key requires a finite projection, alpha 0..1 and nonnegative LOD".into());
        }
        Ok(Self { projection: view_proj.to_cols_array().map(f32::to_bits),
            alpha_cut: alpha_cut.to_bits(), lod_pixels: lod_pixels.to_bits(), raster_revision })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct StaticSunPlan {
    pub redraw_static: bool,
    key: SunRasterKey,
    revision: u64,
}

#[derive(Default)]
struct Content {
    revision: u64,
    submitted: Option<SunRasterKey>,
}

impl Content {
    fn invalidate(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.submitted = None;
    }
    fn prepare(&self, key: SunRasterKey) -> StaticSunPlan {
        StaticSunPlan { redraw_static: self.submitted != Some(key), key, revision: self.revision }
    }
    fn submitted(&mut self, plan: StaticSunPlan) -> bool {
        if plan.revision != self.revision { return false; }
        self.submitted = Some(plan.key);
        true
    }
}

/// The next still map, drawn a strip a frame while the current one is in use.
pub struct Ahead {
    pub key: SunRasterKey,
    pub anchor: Vec3,
    /// Freeze radius and cameras its still trees are pinned round.
    pub pin: Option<(f32, Vec<Vec3>)>,
    counts: CasterCounts,
    strips: u32,
    drawn: u32,
}

impl Ahead {
    pub fn static_casters(&self) -> u32 { self.counts.static_casters }
    /// The strip to draw now and how many there are; None once it is whole.
    pub fn next_strip(&self) -> Option<(u32, u32)> { (self.drawn < self.strips).then_some((self.drawn, self.strips)) }
}

/// What a map drawn ahead needs besides the map itself, swapped with the
/// current one's when it is whole.
struct Spare { owners: wgpu::Buffer, depth: wgpu::Texture, frozen: Vec<bool>, words: Vec<u32> }

pub struct StaticSun {
    partition: Partition,
    owners: wgpu::Buffer,
    depth: wgpu::Texture,
    content: Content,
    spare: Option<Spare>,
    ahead: Option<Ahead>,
    /// Where the cameras were in the last frame.
    last: Vec<Vec3>,
}

impl StaticSun {
    /// Construct only when the experimental split-cache path is enabled.
    /// Allocation is retained across invalidations; no depth is valid initially.
    /// `ahead`: also keep a second map, to draw the next one ahead in.
    pub fn new(gpu: &Gpu, scene: &Scene, size: u32, ahead: bool) -> Result<Self, String> {
        if size == 0 || size > gpu.limits.max_texture_dimension_2d {
            return Err("static sun size exceeds the device's 2D texture limit".into());
        }
        let partition = Partition::new(scene)?;
        let bytes = partition.words.len() as u64 * 4;
        if bytes > u64::from(gpu.limits.max_storage_buffer_binding_size) || bytes > gpu.limits.max_buffer_size {
            return Err("static sun owner list exceeds device buffer limits".into());
        }
        // The shared culler flattens a 2D dispatch as x + y * 65535.
        if gpu.limits.max_compute_workgroups_per_dimension < 65535
            || partition.sources.len().div_ceil(65535) > gpu.limits.max_compute_workgroups_per_dimension as usize {
            return Err("static sun owner dispatch exceeds device workgroup limits".into());
        }
        let owners = || gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("static/dynamic sun owner lists"), contents: bytemuck::cast_slice(&partition.words),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
        });
        let depth = || gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cached static sun depth"),
            size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let spare = ahead.then(|| Spare { owners: owners(), depth: depth(), frozen: partition.frozen.clone(), words: partition.words.clone() });
        Ok(Self { owners: owners(), depth: depth(), partition, content: Content::default(), spare, ahead: None, last: Vec::new() })
    }

    pub fn owner_buffer(&self) -> &wgpu::Buffer { &self.owners }
    pub fn counts(&self) -> CasterCounts { self.partition.counts }
    pub fn texture(&self) -> &wgpu::Texture { &self.depth }
    /// Additional GPU memory only: cached depth and partition/list buffer.
    pub fn gpu_bytes(&self) -> u64 {
        (u64::from(self.depth.width()) * u64::from(self.depth.height()) * 4 + self.owners.size()) * (1 + u64::from(self.spare.is_some()))
    }

    /// The map being drawn ahead, with its depth and owner list.
    pub fn ahead(&self) -> Option<(&Ahead, &wgpu::Texture, &wgpu::Buffer)> {
        self.ahead.as_ref().zip(self.spare.as_ref()).map(|(a, s)| (a, &s.depth, &s.owners))
    }

    /// Metres the fastest camera went since the last call; endless after a
    /// change in the number of cameras.
    pub fn moved(&mut self, cameras: &[Vec3]) -> f32 {
        let moved = if self.last.len() == cameras.len() {
            self.last.iter().zip(cameras).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max)
        } else { f32::INFINITY };
        self.last.clear();
        self.last.extend_from_slice(cameras);
        moved
    }

    /// Start the next map. `pin`: the freeze radius, the cameras, and the
    /// guard round them (pin_frozen_trees); None keeps the current trees.
    pub fn begin_ahead(&mut self, gpu: &Gpu, key: SunRasterKey, anchor: Vec3, pin: Option<(f32, Vec<Vec3>)>, guard_m: f32, strips: u32) {
        let Some(spare) = self.spare.as_mut() else { return; };
        match &pin {
            Some((radius, cameras)) => for (frozen, source) in spare.frozen.iter_mut().zip(&self.partition.sources) {
                *frozen = Partition::is_frozen(source, cameras, radius + guard_m);
            },
            None => spare.frozen.copy_from_slice(&self.partition.frozen),
        }
        let counts = self.partition.list(&spare.frozen, &mut spare.words);
        gpu.queue.write_buffer(&spare.owners, 0, bytemuck::cast_slice(&spare.words));
        self.ahead = Some(Ahead { key, anchor, pin, counts, strips: strips.max(1), drawn: 0 });
    }

    pub fn drop_ahead(&mut self) { self.ahead = None; }
    /// The strip was submitted.
    pub fn ahead_submitted(&mut self) { if let Some(a) = &mut self.ahead { a.drawn = (a.drawn + 1).min(a.strips); } }

    /// Swap in the map drawn ahead, whole, as the current one.
    pub fn adopt_ahead(&mut self) -> Option<Ahead> {
        if self.ahead.as_ref()?.next_strip().is_some() { return None; }
        let (ahead, spare) = (self.ahead.take()?, self.spare.as_mut()?);
        std::mem::swap(&mut self.owners, &mut spare.owners);
        std::mem::swap(&mut self.depth, &mut spare.depth);
        std::mem::swap(&mut self.partition.frozen, &mut spare.frozen);
        std::mem::swap(&mut self.partition.words, &mut spare.words);
        self.partition.counts = ahead.counts;
        self.content.submitted = Some(ahead.key);
        Some(ahead)
    }

    pub fn update_instances(&mut self, gpu: &Gpu, first: usize, instances: &[GpuInstance]) -> Result<bool, String> {
        if let (Some(_), Some(spare)) = (&self.ahead, &self.spare) {
            // A caster that is still in the next map only (a tree that moved).
            let p = &self.partition;
            let changed = instances.iter().enumerate().any(|(i, after)| p.sources.get(first + i).is_some_and(|before|
                bytemuck::bytes_of(before) != bytemuck::bytes_of(after)
                    && [before, after].iter().any(|s| p.kind(first + i, s, spare.frozen[first + i]) == STATIC)));
            if changed { self.ahead = None; }
        }
        let (dirty, membership) = self.partition.update(first, instances)?;
        if dirty { self.content.invalidate(); }
        if dirty || membership { self.ahead = None; }
        if membership { gpu.queue.write_buffer(&self.owners, 0, bytemuck::cast_slice(&self.partition.words)); }
        Ok(dirty)
    }

    /// Re-pin wind-frozen trees around `cameras`: trees at least `radius`
    /// from every camera become static casters. Callers choose radius =
    /// freeze distance + guard and re-pin before any camera moves more than
    /// the guard from its pinned position, so every static tree stays at
    /// rest. Invalidates cached depth when membership changes.
    pub fn pin_frozen_trees(&mut self, gpu: &Gpu, cameras: &[Vec3], radius: f32) -> bool {
        self.ahead = None;
        let changed = self.partition.pin_frozen(cameras, radius);
        if changed {
            self.content.invalidate();
            gpu.queue.write_buffer(&self.owners, 0, bytemuck::cast_slice(&self.partition.words));
        }
        changed
    }

    /// Call for geometry/material/shader changes and scene-visibility changes
    /// not expressed by update_instances. Keeping depth while merely changing
    /// sunlight strength or disabling sun rendering is safe; dawn's key and
    /// current source revision must still be checked before reuse.
    pub fn invalidate(&mut self) { self.content.invalidate(); self.ahead = None; }
    pub fn prepare(&self, key: SunRasterKey) -> StaticSunPlan { self.content.prepare(key) }

    /// If plan.redraw_static, the caller must FIRST encode the static-only
    /// raster pass with Clear(1). Then this copy replaces ALL old dynamic depth.
    /// Raster the dynamic list afterward with Load + Less, even when empty.
    /// Call only on the same device that constructed this object.
    pub fn encode_seed(&self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::Texture, plan: &StaticSunPlan) -> Result<(), String> {
        if plan.revision != self.content.revision { return Err("stale static sun plan after source invalidation".into()); }
        if !plan.redraw_static && self.content.submitted != Some(plan.key) {
            return Err("static sun reuse plan no longer matches cached depth".into());
        }
        if target == &self.depth || target.format() != wgpu::TextureFormat::Depth32Float
            || target.size() != self.depth.size() || target.sample_count() != 1
            || target.mip_level_count() != 1 || target.dimension() != wgpu::TextureDimension::D2
            || !target.usage().contains(wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::RENDER_ATTACHMENT) {
            return Err("sun merge target must be a distinct matching single-level Depth32Float render/copy target".into());
        }
        let copy = |texture| wgpu::TexelCopyTextureInfo { texture, mip_level: 0,
            origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::DepthOnly };
        encoder.copy_texture_to_texture(copy(&self.depth), copy(target), self.depth.size());
        Ok(())
    }

    /// Queue submission, not command encoding, establishes valid cached depth.
    /// False means an intervening mutation invalidated this frame's plan.
    pub fn submitted(&mut self, plan: StaticSunPlan) -> bool { self.content.submitted(plan) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytemuck::Zeroable;

    fn source(category: GeometryCategory, flags: u32) -> GpuInstance {
        let mut i = GpuInstance::zeroed();
        i.cluster_count = 3; i.scale = 1.0; i.flags = flags;
        i.rows = [[1.,0.,0.,0.], [0.,1.,0.,0.], [0.,0.,1.,0.]];
        i.sphere = [0.,0.,0.,1.]; i.set_category(category); i
    }

    fn key() -> SunRasterKey { SunRasterKey::new(Mat4::IDENTITY, 0.5, 2.0, 0).unwrap() }

    #[test]
    fn gpu_reserved_owners_stay_in_dynamic_list_while_empty() {
        let mut scene=Scene::default();scene.instances=vec![bytemuck::Zeroable::zeroed();3];
        let mut p=Partition::new(&scene).unwrap();p.gpu_owned=Some(1..3);p.rebuild();
        assert_eq!(ids(&p,DYNAMIC),[1,2]);assert_eq!(p.counts.skipped,1);
        assert!(!p.pin_frozen(&[Vec3::splat(1000.)],1.));
        assert_eq!(ids(&p,DYNAMIC),[1,2]);
    }

    fn ids(p: &Partition, kind: u32) -> &[u32] {
        let index = (kind - 1) as usize;
        let offset = p.words[index + 2] as usize;
        &p.words[offset..offset + p.words[index] as usize]
    }

    #[test]
    fn partition_keeps_all_static_blockers_and_every_animation_dynamic() {
        let mut scene = Scene::default();
        scene.instances = vec![source(GeometryCategory::Terrain, 0), source(GeometryCategory::Other, crate::scene::SOLID),
            source(GeometryCategory::Trees, 0), source(GeometryCategory::Other, FOLIAGE),
            source(GeometryCategory::Cars, 0), source(GeometryCategory::Other, 0),
            source(GeometryCategory::Other, 0), source(GeometryCategory::Other, 0),
            source(GeometryCategory::Other, NO_SHADOW)];
        // Far outside any driving camera: classification cannot remove it.
        scene.instances[1].sphere[0] = 100_000.;
        scene.part_wind.push(crate::part_wind::PartWind { owner: Some(5), ..Default::default() });
        scene.part_attachments.push(crate::part_wind::PartAttachment { owner: 6, pose: 0, rest: Mat4::IDENTITY });
        scene.baked_animations = Some(crate::baked_animation::BakedAnimations { parts: vec![crate::baked_animation::Part {
            owner: 7, actor: 0, bone: 0, local_sphere: [0.,0.,0.,1.] }], ..Default::default() });
        let p = Partition::new(&scene).unwrap();
        assert_eq!(ids(&p, STATIC), &[0,1]);
        assert_eq!(ids(&p, DYNAMIC), &[2,3,4,5,6,7]);
        assert_eq!(p.counts.skipped, 1);
        for flag in [LIVE_GRASS, WIND_GRASS, PART_WIND, crate::scene::SKINNED] {
            assert_eq!(class(&source(GeometryCategory::Other, flag), false, false), DYNAMIC);
            // Freezing never makes grass, part wind or non-trees static.
            assert_eq!(class(&source(GeometryCategory::Trees, flag | FOLIAGE), false, true), DYNAMIC);
        }
        assert_eq!(class(&source(GeometryCategory::Cars, FOLIAGE), false, true), DYNAMIC);
        assert_eq!(class(&source(GeometryCategory::Trees, FOLIAGE), true, true), DYNAMIC);
    }

    #[test]
    fn frozen_trees_become_static_only_beyond_the_pinned_radius() {
        let mut scene = Scene::default();
        let tree = |x: f32| { let mut t = source(GeometryCategory::Trees, FOLIAGE); t.rows[0][3] = x; t };
        scene.instances = vec![source(GeometryCategory::Terrain, 0), tree(10.0), tree(90.0), tree(-200.0)];
        let mut p = Partition::new(&scene).unwrap();
        assert_eq!(ids(&p, DYNAMIC), &[1,2,3]);
        assert!(p.pin_frozen(&[Vec3::ZERO], 80.0));
        assert_eq!(ids(&p, STATIC), &[0,2,3]);
        assert_eq!(ids(&p, DYNAMIC), &[1]);
        assert!(!p.pin_frozen(&[Vec3::ZERO], 80.0), "same pin: no membership change");
        // A second camera near the far tree pulls it back into the wind.
        assert!(p.pin_frozen(&[Vec3::ZERO, Vec3::new(-190.0, 0.0, 0.0)], 80.0));
        assert_eq!(ids(&p, DYNAMIC), &[1,3]);
        // The guarantee the caller relies on: re-pinning before a camera
        // moves more than `guard` keeps every static tree past `freeze`.
        let freeze = crate::wind::WindFreeze { fade_start: 50.0, frozen_beyond: 70.0 };
        let guard = 20.0;
        p.pin_frozen(&[Vec3::ZERO], freeze.frozen_beyond + guard);
        for step in 0..=20 {
            let camera = Vec3::new(step as f32, 0.0, 0.0);
            for owner in ids(&p, STATIC) {
                let i = &p.sources[*owner as usize];
                if i.category() != GeometryCategory::Trees { continue; }
                assert_eq!(freeze.factor(Vec3::new(i.rows[0][3], 0.0, i.rows[2][3]), &[camera]), 0.0);
            }
        }
    }

    #[test]
    fn moving_dynamic_instances_keep_cache_but_static_changes_and_membership_invalidate() {
        let mut scene = Scene::default();
        scene.instances = vec![source(GeometryCategory::Terrain, 0), source(GeometryCategory::Cars, 0)];
        let mut p = Partition::new(&scene).unwrap();
        assert_eq!(p.update(0, &scene.instances).unwrap(), (false, false));
        let words = p.words.clone();
        let mut car = scene.instances[1]; car.rows[0][3] += 1.;
        assert_eq!(p.update(1, &[car]).unwrap(), (false, false));
        assert_eq!(p.words, words);
        let mut terrain = scene.instances[0]; terrain.rows[1][3] += 1.;
        assert_eq!(p.update(0, &[terrain]).unwrap(), (true, false));
        terrain.flags |= NO_SHADOW;
        assert_eq!(p.update(0, &[terrain]).unwrap(), (true, true));
        assert!(ids(&p, STATIC).is_empty());
        terrain.flags &= !NO_SHADOW;
        assert_eq!(p.update(0, &[terrain]).unwrap(), (true, true));
        terrain.flags |= FOLIAGE;
        assert_eq!(p.update(0, &[terrain]).unwrap(), (true, true));
        assert_eq!(ids(&p, DYNAMIC), &[0,1]);
    }

    #[test]
    fn moved_frozen_tree_is_demoted_until_its_new_position_is_certified() {
        let mut scene = Scene::default();
        let camera = Vec3::new(150.0, 12.0, -500.0);
        let mut tree = source(GeometryCategory::Trees, FOLIAGE);
        tree.rows[0][3] = camera.x;
        tree.rows[2][3] = camera.z + 150.0;
        scene.instances.push(tree);
        let mut p = Partition::new(&scene).unwrap();
        assert!(p.pin_frozen(&[camera], 90.0));
        assert_eq!(ids(&p, STATIC), &[0]);
        assert_eq!(p.update(0, &[tree]).unwrap(), (false, false));
        tree.rows[2][3] = camera.z + 10.0;
        assert_eq!(p.update(0, &[tree]).unwrap(), (true, true));
        assert_eq!(ids(&p, DYNAMIC), &[0]);
        assert!(!p.frozen[0]);
        assert!(!p.pin_frozen(&[camera], 90.0));
        tree.rows[2][3] = camera.z + 150.0;
        assert_eq!(p.update(0, &[tree]).unwrap(), (false, false));
        assert_eq!(ids(&p, DYNAMIC), &[0], "moving away is not a fresh pin certificate");
        assert!(p.pin_frozen(&[camera], 90.0));
        assert_eq!(ids(&p, STATIC), &[0]);
        assert!(p.pin_frozen(&[], 0.0), "disabling freeze must clear old static certificates");
        assert_eq!(ids(&p, DYNAMIC), &[0]);
    }

    #[test]
    fn invalid_updates_are_atomic_and_empty_scene_has_valid_header() {
        let mut scene = Scene::default();
        let empty = Partition::new(&scene).unwrap();
        assert_eq!(empty.words, vec![0,0,4,4]);
        scene.instances.push(source(GeometryCategory::Terrain, 0));
        let mut p = Partition::new(&scene).unwrap();
        let words = p.words.clone();
        assert!(p.update(usize::MAX, &scene.instances).is_err());
        assert!(p.update(1, &scene.instances).is_err());
        assert_eq!(p.words, words);
        scene.part_wind.push(crate::part_wind::PartWind {owner: Some(1), ..Default::default()});
        assert!(Partition::new(&scene).is_err());
    }

    #[test]
    fn cache_requires_submit_and_rejects_stale_tickets_and_changed_raster_state() {
        let mut c = Content::default();
        let first = c.prepare(key()); assert!(first.redraw_static);
        assert!(c.prepare(key()).redraw_static); // Encoding/cancelled frame is not submission.
        assert!(c.submitted(first)); assert!(!c.prepare(key()).redraw_static);
        let before_mutation = c.prepare(key()); c.invalidate();
        assert!(!c.submitted(before_mutation)); assert!(c.prepare(key()).redraw_static);
        assert!(c.submitted(c.prepare(key())));
        let mut projection = Mat4::IDENTITY;
        projection.w_axis.x = f32::EPSILON;
        for other in [SunRasterKey::new(projection,0.5,2.0,0).unwrap(),
            SunRasterKey::new(Mat4::IDENTITY,0.6,2.0,0).unwrap(),
            SunRasterKey::new(Mat4::IDENTITY,0.5,1.0,0).unwrap(),
            SunRasterKey::new(Mat4::IDENTITY,0.5,2.0,1).unwrap()] {
            assert!(c.prepare(other).redraw_static);
        }
        // No sun work at night does not mutate correct depth. Dawn at the
        // same projection can reuse it; changed projection above cannot.
        assert!(!c.prepare(key()).redraw_static);
        assert!(SunRasterKey::new(Mat4::IDENTITY,f32::NAN,1.,0).is_err());
        assert!(SunRasterKey::new(Mat4::IDENTITY,0.5,-1.,0).is_err());
    }

    #[test]
    fn copied_static_depth_and_less_dynamic_draw_equal_unsplit_depth() {
        let static_fragments = [[0.7f32,1.,0.4,1.], [0.8,0.2,1.,1.]];
        let moving_a = [0.1f32,0.6,1.,0.3];
        let moving_b = [1.0f32,1.,0.9,1.];
        let mut fixed = [1.0f32;4];
        for fragment in static_fragments { for i in 0..4 { fixed[i] = fixed[i].min(fragment[i]); } }
        for dynamic in [moving_a, moving_b] {
            let mut seeded = fixed; // Copy replaces last frame's car shadow.
            for i in 0..4 { if dynamic[i] < seeded[i] { seeded[i] = dynamic[i]; } }
            let mut unsplit = [1.0f32;4];
            for fragment in [static_fragments[0],dynamic,static_fragments[1]] {
                for i in 0..4 { unsplit[i] = unsplit[i].min(fragment[i]); }
            }
            assert_eq!(seeded, unsplit);
        }
        assert_eq!(fixed[3], 1.0); // Alpha hole stays empty after the car moves.
    }

    #[test]
    fn strips_cover_the_map_and_meet() {
        let vp=crate::stability::stable_shadow_depth(Vec3::new(40.,3.,-70.),Vec3::new(0.4,0.8,-0.2).normalize(),208.,4096,[-512.,512.]);
        let inverse=vp.inverse();
        for n in 0..=200 {
            let x=n as f32/100.-1.;
            let p=inverse.project_point3(Vec3::new(x*0.9999,0.3,0.5)).extend(1.);
            let inside=|i|strip_planes(vp,i,4).iter().all(|q|glam::Vec4::from_array(*q).dot(p)>=0.);
            let holders=(0..4).filter(|i|inside(*i)).count();
            assert!(holders==1 || holders<=2 && (n%50==0),"{x}: {holders}");
            // In metres: the distance to the strip's left edge.
            let left=glam::Vec4::from_array(strip_planes(vp,0,4)[0]).dot(p);
            assert!((left-(x*0.9999+1.)*208.).abs()<0.05,"{left}");
        }
    }

    #[test]
    fn guarded_projection_holds_translation_but_recovers_cuts_sun_and_spread() {
        for sun in [Vec3::new(0.7,0.02,0.4).normalize(),Vec3::new(0.4,0.8,-0.2).normalize(),Vec3::Y] {
            let mut guard=GuardedAnchor::default();
            let start=Vec3::new(2000.,120.,-3000.);
            let extent=crate::stability::quantized_shadow_extent((90.+32.)/FULL_COVERAGE_NDC);
            let (anchor,fresh)=guard.update(&[start],sun,extent,90.,4096).unwrap(); assert!(fresh);
            let baseline=crate::stability::stable_shadow_depth(anchor,sun,extent,4096,[-5000.,5000.]);
            for shift in [Vec3::X*20.,Vec3::Y*15.,Vec3::Z*(-25.)] {
                let (held,rebuilt)=guard.update(&[start+shift],sun,extent,90.,4096).unwrap();
                assert!(!rebuilt);assert_eq!(held,anchor);
                assert_eq!(crate::stability::stable_shadow_depth(held,sun,extent,4096,[-5000.,5000.]),baseline);
                for axis in [Vec3::X,Vec3::Y,Vec3::Z] {for sign in [-1.,1.] {
                    let clip=baseline.project_point3(start+shift+axis*sign*90.);
                    assert!(clip.x.abs().max(clip.y.abs())<FULL_COVERAGE_NDC);
                }}
            }
            let views=[start+Vec3::X*200.,start+Vec3::Z*200.,start-Vec3::X*200.,start-Vec3::Z*200.];
            let larger=crate::stability::quantized_shadow_extent((90.+200.+32.)/FULL_COVERAGE_NDC);
            assert!(guard.update(&views,sun,larger,90.,4096).unwrap().1);
            let moved=views.map(|v|v+Vec3::new(1000.,70.,-800.));
            assert!(guard.update(&moved,sun,larger,90.,4096).unwrap().1);
            assert!(guard.update(&moved,-sun,larger,90.,4096).unwrap().1);
            assert!(guard.update(&moved,-sun,64.,90.,4096).is_err());
        }
        // The renderer's own sizes (frame.rs): full cover of 0.75 of the reach
        // round every view, anywhere within the guard.
        for (reach,spread,guard_m) in [(180.0f32,0.0f32,16.0f32),(180.,300.,48.),(64.,0.,1.)] {
            let extent=crate::stability::stable_shadow_extent_set(reach+(spread+guard_m)/FULL_COVERAGE_NDC+0.5,0.);
            let views=[Vec3::X*spread,-Vec3::X*spread];
            let mut guard=GuardedAnchor::default();
            assert!(guard.update(&views,Vec3::Y,extent,reach*FULL_COVERAGE_NDC,4096).unwrap().1);
            let near=views.map(|v|v+Vec3::X*(guard_m-0.5).max(0.));
            assert!(!guard.update(&near,Vec3::Y,extent,reach*FULL_COVERAGE_NDC,4096).unwrap().1);
        }
        // What is left of the guard shrinks with the cameras' way.
        let extent=crate::stability::stable_shadow_extent_set(180.+16./FULL_COVERAGE_NDC+0.5,0.);
        let mut guard=GuardedAnchor::default();
        assert_eq!(guard.slack(&[Vec3::ZERO],Vec3::Y,extent,135.),None);
        guard.update(&[Vec3::ZERO],Vec3::Y,extent,135.,4096).unwrap();
        let whole=guard.slack(&[Vec3::ZERO],Vec3::Y,extent,135.).unwrap();
        assert!(whole>=16. && (whole-guard.slack(&[Vec3::X*7.],Vec3::Y,extent,135.).unwrap()-7.).abs()<1e-3);
        guard.adopt(Vec3::X*7.,Vec3::Y,extent);
        assert!((guard.slack(&[Vec3::X*7.],Vec3::Y,extent,135.).unwrap()-whole).abs()<1e-3);
        assert!(!guard.update(&[Vec3::X*7.],Vec3::Y,extent,135.,4096).unwrap().1);
        // 50 m/s at 60 frames a second: four strips are done well in time.
        let lead=ahead_metres(50./60.,4,16.);
        assert!(lead>5.*50./60. && lead<8. && ahead_metres(0.,4,16.)==0. && ahead_metres(f32::INFINITY,4,16.)==0.);
        assert_eq!(configured_guard(Some("32")),32.);
        assert_eq!(configured_guard(Some("NaN")),0.);
        assert_eq!(configured_guard(Some("-1")),0.);
    }
}
