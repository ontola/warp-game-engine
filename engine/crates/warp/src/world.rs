//! The entities a Luau game spawns, their collision boxes and the scene that
//! shows them. Simulation data only: no GPU here, so it runs in tests and
//! `warp check`. The scene is uploaded by the game's `draw`.
//!
//! Every entity sits in a [`Slots`] block reserved up front, so spawning,
//! moving and removing never rebuild the renderer. A shape and look (colour,
//! emissive, roughness, metal) seen for the first time adds a material and a
//! mesh, which needs a new renderer on the next frame (`rebuild`): free
//! during `init`, a short stall later.
mod blast;
mod debris;
mod vehicle_grass;
mod dents;
mod near;
mod separate;
pub use separate::Walker;
pub(crate) mod geometry;
pub(crate) mod faces;
use glam::{Affine3A, EulerRot, Quat, Vec3};
use kern::collide::{Mover, YawBox};
use render::primitives;
use render::scene::{Material, Scene, EMISSIVE, SURFACE};
use render::slots::{SlotId, Slots};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};

/// Emissive 1 means this many nits: a clear glow in daylight.
pub const EMISSIVE_NITS: f32 = 4000.0;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Shape {
    Cube,
    /// A single XY quad facing +Z, for two-sided panes.
    Pane,
    Sphere,
    Capsule,
    /// A hollow regular polygon in the XZ plane (`outline6`, `outline4:0.05`):
    /// corners on a 1 m circle, the edge `width` thousandths of a metre at size 1.
    Outline { sides: u32, width: u32 },
    /// A glTF file inside the game folder (`assets/crate.glb`).
    Model(String),
    /// Indexed triangles authored by a script and owned by a single entity.
    Generated(u32),
    /// Glowing edges between points (the entity's `wire`): one thin box per
    /// edge, moved by the engine whenever the entity or its points move.
    Wire,
}

/// A wire frame in the entity's own space (scaled by its size, turned by
/// its rotation): points, edges between them (0-based), and the edge width
/// in metres at size 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Wire {
    pub points: Vec<Vec3>,
    pub edges: Vec<[u16; 2]>,
    pub width: f32,
}

impl Wire {
    /// The box around the points, as a centre and half extents.
    fn bounds(&self) -> (Vec3, Vec3) {
        if self.points.is_empty() { return (Vec3::ZERO, Vec3::splat(0.5)); }
        let (lo, hi) = self.points.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        ((lo + hi) * 0.5, ((hi - lo) * 0.5 + self.width * 0.5).max(Vec3::splat(1e-3)))
    }
}

impl Shape {
    pub fn name(&self) -> String {
        match self { Shape::Cube => "cube".into(), Shape::Pane => "pane".into(), Shape::Sphere => "sphere".into(), Shape::Capsule => "capsule".into(), Shape::Outline { sides, width } => format!("outline{sides}:{}", *width as f32 / 1000.0), Shape::Model(p) => p.clone(), Shape::Generated(_) => "mesh".into(), Shape::Wire => "wire".into() }
    }
}

/// Surface: colour in sRGB 0..1 (as a colour picker shows it), emissive
/// glow (0 off, 1 bright in daylight), roughness and metalness 0..1.
/// `surface` picks one of the game's own surfaces in `surface.wgsl`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub color: [f32; 3],
    pub emissive: f32,
    pub roughness: f32,
    pub metal: f32,
    pub surface: Option<u8>,
    /// Scattering opacity of 4 mm architectural glass; None is opaque.
    pub glass: Option<f32>,
    /// Opaque screen-door coverage on a visual LOD proxy; the value lives in the instance.
    pub coverage: Option<u8>,
    /// Shows picture slot 0..16 (world/faces.rs); only parts of world.mesh.
    pub face: Option<u8>,
}

impl Default for Look {
    fn default() -> Self { Look { color: [0.8, 0.8, 0.8], emissive: 0.0, roughness: 0.7, metal: 0.0, surface: None, glass: None, coverage: None, face: None } }
}

impl Look {
    fn key(&self) -> [i32; 9] {
        let q = |v: f32| (v.clamp(0.0, 1000.0) * 1000.0).round() as i32;
        [q(self.color[0]), q(self.color[1]), q(self.color[2]), q(self.emissive), q(self.roughness), q(self.metal), self.surface.map_or(-1, i32::from), self.glass.map_or(-1, q), i32::from(self.coverage.is_some())]
    }
}

#[derive(Clone, Debug)]
pub struct Entity {
    pub shape: Shape,
    terrain: Option<std::sync::Arc<physics::terrain::HeightGrid>>,
    pub look: Look,
    pub pos: Vec3,
    /// Euler angles in radians: x pitch, y yaw, z roll (applied yaw, pitch, roll).
    pub rot: Vec3,
    /// Size in metres along each axis. Every shape fills a 1 m box at size 1,
    /// except the capsule, which is 2 m tall.
    pub size: Vec3,
    /// Solid entities block `world.move` and are hit by `world.raycast`.
    pub solid: bool,
    pub visible: bool,
    /// Drawn into shadows only, never seen by a camera: a ceiling that keeps
    /// the moon out of a roofless room the camera looks into.
    pub shadow_only: bool,
    /// Bit i hides it from camera view i (shadows stay).
    pub hide_views: u8,
    pub tag: String,
    /// Shape::Wire: its points and edges.
    pub wire: Option<Wire>,
    parent: Option<u32>,
    children: Vec<u32>,
    // The parent's resolved rotation and position. Size is a mesh dimension in metres.
    frame: Option<(Quat, Vec3)>,
    slot: Option<SlotId>,
    /// A wire's slots, one per edge.
    edge_slots: Vec<SlotId>,
    mesh: usize,
    /// A crush panel bends upward around the same inner faces as its compression.
    crush_hinge: Vec3,
    /// Collision box at size 1: centre offset and half extents.
    local: (Vec3, Vec3),
}

impl Entity {
    pub(crate) fn terrain(&self) -> Option<physics::terrain::PlacedGrid> {
        let grid = self.terrain.as_ref()?;
        let (rotation,position) = self.world_pose();
        Some(physics::terrain::PlacedGrid::new(grid.clone(),rotation,position))
    }

    // Model-space Y shear. It vanishes on each hinge, so adjacent panel edges
    // stay welded even when front and side compression happen together.
    fn crush_slope(&self) -> Vec3 {
        kern::crush::slope(self.crush_hinge, self.size)
    }

    /// A sphere that holds the collision box, from fields alone (no
    /// rotation): None for terrain, parented and crushed entities, which
    /// queries test in full. Ray casts and moves skip far entities with it;
    /// WTA's ~2,900 entities made every query a long scan of box math.
    fn reach(&self) -> Option<(Vec3, f32)> {
        if self.frame.is_some() || self.crush_hinge != Vec3::ZERO || self.terrain.is_some() { return None; }
        let (offset, half) = self.local;
        Some((self.pos, (offset * self.size).length() + (half * self.size.abs()).length()))
    }

    /// A sphere that holds the collision box wherever the entity is mounted;
    /// None for terrain and crushed entities.
    fn sphere(&self) -> Option<(Vec3, f32)> {
        if self.crush_hinge != Vec3::ZERO || self.terrain.is_some() { return None; }
        let (offset, half) = self.local;
        let pos = self.frame.map_or(self.pos, |(rot, pos)| pos + rot * self.pos);
        Some((pos, (offset * self.size).length() + (half * self.size.abs()).length()))
    }

    /// The collision box: rotated about Y only (pitch and roll are ignored).
    pub fn bounds(&self) -> YawBox {
        let (offset, half) = self.local;
        let (pos, yaw) = match self.frame {
            None => (self.pos, self.rot.y),
            Some(_) => {
                let (rot, pos) = self.world_pose();
                (pos, rot.to_euler(EulerRot::YXZ).0)
            }
        };
        let mut scaled = offset * self.size;
        let mut extents = half * self.size.abs();
        if self.crush_hinge != Vec3::ZERO {
            let slope = self.crush_slope();
            scaled.y += slope.dot(offset - self.crush_hinge);
            extents.y += slope.abs().dot(half);
        }
        let center = pos + Quat::from_rotation_y(yaw) * scaled;
        YawBox { center, half: extents, yaw }
    }

    pub fn parent(&self) -> Option<u32> { self.parent }

    pub fn world_pose(&self) -> (Quat, Vec3) {
        let local = Quat::from_euler(EulerRot::YXZ, self.rot.y, self.rot.x, self.rot.z);
        match self.frame {
            Some((rot, pos)) => ((rot * local).normalize(), pos + rot * self.pos),
            None => (local, self.pos),
        }
    }

    pub(crate) fn mount_has_rigid_axes(&self) -> bool {
        self.crush_hinge == Vec3::ZERO && self.size.min_element() > 1e-6
    }

    pub fn local_delta(&self, world: Vec3) -> Vec3 {
        self.frame.map_or(world, |(rot, _)| rot.conjugate() * world)
    }

    fn transform(&self) -> Affine3A {
        let (rotation, position) = self.world_pose();
        let mut xf = Affine3A::from_scale_rotation_translation(self.size, rotation, position);
        if self.crush_hinge != Vec3::ZERO {
            let slope = self.crush_slope();
            let up = glam::Vec3A::from(rotation * Vec3::Y);
            xf.matrix3.x_axis += up * slope.x;
            xf.matrix3.z_axis += up * slope.z;
            xf.translation -= up * slope.dot(self.crush_hinge);
        }
        xf
    }
}

/// What `world.spawn` asks for.
#[derive(Clone, Debug)]
pub struct Spawn {
    pub parent: Option<u32>,
    pub shape: Shape,
    pub look: Look,
    pub pos: Vec3,
    pub rot: Vec3,
    pub size: Vec3,
    pub solid: bool,
    pub visible: bool,
    pub shadow_only: bool,
    /// Bit i hides it from camera view i (shadows stay).
    pub hide_views: u8,
    pub tag: String,
    pub wire: Option<Wire>,
}

impl Default for Spawn {
    fn default() -> Self { Spawn { parent: None, shape: Shape::Cube, look: Look::default(), pos: Vec3::ZERO, rot: Vec3::ZERO, size: Vec3::ONE, solid: true, visible: true, shadow_only: false, hide_views: 0, tag: String::new(), wire: None } }
}

/// Put an entity's slots where it is: one for a shape, one per edge for a
/// wire (as many as fit), none while hidden.
fn show(slots: &mut Slots, scene: &mut Scene, e: &mut Entity) {
    let mask = if e.shadow_only { 0xff } else { e.hide_views };
    let drawable = e.visible && e.look.coverage != Some(0);
    let Some(w) = &e.wire else {
        match (drawable, e.slot) {
            (true, Some(slot)) => slots.set(scene, slot, e.mesh, e.transform()),
            (true, None) => e.slot = slots.add(scene, e.mesh, e.transform()),
            (false, Some(slot)) => { slots.remove(scene, slot); e.slot = None; }
            (false, None) => {}
        }
        // Every time: a reused slot keeps the flags of whatever had it before.
        if let Some(slot) = e.slot {
            slots.hide_in_views(scene, slot, mask);
            slots.set_proxy_coverage(scene, slot, e.look.coverage);
        }
        return;
    };
    let want = if drawable { w.edges.len() } else { 0 };
    while e.edge_slots.len() > want { slots.remove(scene, e.edge_slots.pop().unwrap()); }
    let xf = e.transform();
    let width = w.width * e.size.abs().max_element();
    // Where two or more edges meet, each runs on half its width past the
    // point, so a bend closes into a full square corner instead of leaving
    // a notch on its outside (Neon Trails' 90 degree turns). Free ends stay
    // exactly at their points.
    let mut joined = vec![0u8; w.points.len()];
    for [a, b] in w.edges.iter().take(want) {
        for p in [*a, *b] { if let Some(n) = joined.get_mut(p as usize) { *n = n.saturating_add(1); } }
    }
    for (i, [ia, ib]) in w.edges.iter().take(want).enumerate() {
        let (Some(a), Some(b)) = (w.points.get(*ia as usize), w.points.get(*ib as usize)) else { continue };
        let (a, b) = (xf.transform_point3(*a), xf.transform_point3(*b));
        let d = b - a;
        let length = d.length();
        let dir = if length > 1e-6 { d / length } else { Vec3::Z };
        let reach = |p: u16| if length > 1e-6 && joined[p as usize] > 1 { width * 0.5 } else { 0.0 };
        let (a, b) = (a - dir * reach(*ia), b + dir * reach(*ib));
        let length = (b - a).length();
        let turn = Quat::from_rotation_arc(Vec3::Z, dir);
        let edge = Affine3A::from_scale_rotation_translation(Vec3::new(width, width, length.max(1e-4)), turn, (a + b) * 0.5);
        match e.edge_slots.get(i) {
            Some(&slot) => slots.set(scene, slot, e.mesh, edge),
            None => match slots.add(scene, e.mesh, edge) { Some(slot) => e.edge_slots.push(slot), None => break },
        }
        slots.hide_in_views(scene, e.edge_slots[i], mask);
        slots.set_proxy_coverage(scene, e.edge_slots[i], e.look.coverage);
    }
}

/// A ray's first hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit { pub id: u32, pub distance: f32, pub point: Vec3, pub normal: Vec3 }

/// Keep `best` the nearest hit of a unit ray against one entity.
fn ray_entity(id: u32, e: &Entity, origin: Vec3, dir: Vec3, max: f32, best: &mut Option<Hit>) {
    let limit = best.map_or(max, |h| h.distance);
    if let Some((center, radius)) = e.reach() {
        // The segment's closest point to the sphere's centre.
        let along = (center - origin).dot(dir).clamp(0., limit);
        if (origin + dir * along).distance_squared(center) > radius * radius { return; }
    }
    let hit = match e.terrain() {
        Some(grid) => grid.ray(origin,dir,limit),
        None => e.bounds().ray(origin,dir,limit),
    };
    if let Some((t, n)) = hit {
        if best.is_none_or(|h| t < h.distance) { *best = Some(Hit { id, distance: t, point: origin + dir * t, normal: n }); }
    }
}

/// Which entities a query sees.
#[derive(Clone, Debug, Default)]
pub struct Filter {
    pub tag: Option<String>,
    pub ignore: Vec<u32>,
    /// Include entities that are not solid.
    pub all: bool,
    /// Only used by world.move. Ground support is rechecked by the mover.
    pub step_height: f32,
    pub grounded: bool,
}

impl Filter {
    fn wants(&self, id: u32, e: &Entity, solid_only: bool) -> bool {
        (!solid_only || self.all || e.solid) && !self.ignore.contains(&id) && self.tag.as_ref().is_none_or(|t| &e.tag == t)
    }
}

struct ModelInfo { mesh: usize, min: Vec3, max: Vec3, crush_hinge: Vec3, rest: std::ops::Range<usize>, vertex_parts: Vec<u8>, part_center: Vec3, levels: Vec<Level> }

/// An authored detail level of a model (from `NAME.lods.json` beside
/// `NAME.glb`): its mesh, drawn while the model's bounding sphere is at most
/// `below_px` pixels across on screen. Coarser levels come later.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Level { mesh: usize, below_px: f32 }

/// `NAME.lods.json`: `{"levels": [{"model": "NAME_lod1.glb", "below_px": 160}, ..]}`,
/// model paths relative to the manifest, sizes falling (what `lod_gate` reports).
#[derive(serde::Deserialize)]
struct LevelsFile { levels: Vec<LevelEntry> }
#[derive(serde::Deserialize)]
struct LevelEntry { model: String, below_px: f32 }

/// A camera for [`World::choose_levels`]: where it is, and pixels per unit of
/// size at unit distance (view height / (2 tan(fov_y / 2))).
#[derive(Clone, Copy, Debug)]
pub struct LevelView { pub pos: Vec3, pub pixels: f32 }

/// The level to draw at `px` on-screen pixels, staying on `current` within
/// a 10% band around each switch size so a prop at the edge does not flicker.
fn pick_level(levels: &[Level], current: usize, px: f32) -> usize {
    let coarser = levels.iter().take_while(|l| px <= l.below_px * 0.95).count();
    let finer = levels.iter().take_while(|l| px <= l.below_px * 1.05).count();
    current.clamp(coarser, finer)
}

pub struct World {
    pub(crate) fleet: Option<physics::vehicle::fleet::Fleet>,
    /// Breakable props (`props`), knocked by the fleet's cars and blasts.
    pub(crate) props: crate::props::Props,
    pub entities: BTreeMap<u32, Entity>,
    /// Where each of them can be touched; kept with every change.
    near: near::Near,
    next: u32,
    pub scene: Scene,
    slots: Slots,
    materials: HashMap<[i32; 9], u32>,
    meshes: HashMap<(usize, u32), usize>,
    models: HashMap<String, ModelInfo>,
    /// The first model loaded per `assets::gltf::geometry_key`: later files
    /// with the same geometry (other paints) reuse its vertices.
    shared_geometry: HashMap<String, assets::gltf::Model>,
    dents: dents::Pool,
    geometry: geometry::Pool,
    /// Player portraits on world.mesh parts.
    pub(crate) faces: faces::Faces,
    /// Explicitly preloaded looks survive scene replacement even with no live instances.
    warmed: BTreeMap<(Shape, [i32; 9]), Look>,
    /// Meshes or materials were added since the renderer was made.
    pub rebuild: bool,
    /// The shapes and looks that caused it (for the log).
    pub added: Vec<String>,
    dir: PathBuf,
    fx: Fx,
    /// Once the scene uses fx.water, its surface clock also runs between contacts.
    pub(crate) water_active: bool,
    pub(crate) water_wakes: render::water::Wakes,
    /// Survives world.clear() so the next draw can remove the last visible wake.
    water_drawn: bool,
    /// Renderer-owned particle drawing, shared by every seat, outside entity slots.
    pub explosions: Option<render::fx::Effects>,
    pub(crate) baked_explosion_smoke: bool,
    /// The renderer profile's explosion budget (low until a renderer exists).
    explosion_budget: render::fx::ExplosionBudget,
    /// Blast sparks, embers, burning chunks and grit (`KERN_GPU_PARTICLES=1`).
    pub sparks: Option<render::gpu_particles::GpuParticles>,
    draws_gpu_particles: bool,
    /// None uses lazy loading; Some records whether the requested warmup ran on this renderer.
    pub(crate) explosions_prepared: Option<bool>,
    /// `camera.warm_lens()`: compile depth of field before the first cutscene.
    pub(crate) lens_prepared: Option<bool>,
    /// The renderer holds wheel debris from a fleet (reset it when the fleet goes).
    debris_live: bool,
}

/// Effects the engine animates on its own (`fx.burst`, `fx.ring`): plain
/// entities tagged `fx`, moved every tick and removed when spent. Looks
/// only; they never collide. When the world is full, effects are skipped.
#[derive(Default)]
struct Fx { parts: Vec<Part>, rings: Vec<Ring>, rng: u64 }

struct Part { id: u32, vel: Vec3, gravity: f32, age: f32, life: f32, size: Vec3, stretch: f32 }

struct Ring { ids: Vec<u32>, center: Vec3, radius: f32, width: f32, age: f32, life: f32 }

/// A particle burst: `count` pieces flying out from `pos`.
#[derive(Clone, Debug)]
pub struct Burst {
    pub shape: Shape,
    pub look: Look,
    pub count: usize,
    /// Fastest speed in m/s; each piece gets 25 % to 100 % of it.
    pub speed: f32,
    /// Longest life in seconds; each piece lives 50 % to 100 % of it.
    pub life: f32,
    pub size: f32,
    /// Seconds of velocity as extra length along the flight (streaks).
    pub stretch: f32,
    pub gravity: f32,
    /// Fly out in the ground plane only.
    pub flat: bool,
}

impl Default for Burst {
    fn default() -> Self { Burst { shape: Shape::Cube, look: Look { emissive: 0.06, ..Look::default() }, count: 12, speed: 4.0, life: 0.4, size: 0.12, stretch: 0.0, gravity: 0.0, flat: false } }
}

/// A ring that grows to `radius` in the ground plane and thins out.
#[derive(Clone, Debug)]
pub struct RingFx { pub look: Look, pub radius: f32, pub life: f32, pub width: f32, pub segments: usize }

impl Default for RingFx {
    fn default() -> Self { RingFx { look: Look { emissive: 0.06, ..Look::default() }, radius: 2.0, life: 0.35, width: 0.08, segments: 24 } }
}

impl World {
    /// `dir` is the game folder (models load from inside it).
    pub fn new(dir: &Path, max_entities: usize) -> Self {
        let mut scene = Scene::default();
        // A rider's or a car's shadow stays under it at any distance from the camera.
        scene.graphics.shadows_follow_movers = true;
        let m = scene.add_material(material(&Look::default()));
        let cube = scene.add_mesh(&primitives::cube(m).mesh());
        let slots = Slots::reserve(&mut scene, max_entities);
        let mut w = World { fleet: None, props: Default::default(), entities: BTreeMap::new(), near: Default::default(), next: 1, scene, slots, materials: HashMap::new(), meshes: HashMap::new(), models: HashMap::new(), shared_geometry: HashMap::new(), geometry: Default::default(), faces: Default::default(), dents: Default::default(), warmed: BTreeMap::new(), rebuild: true, added: Vec::new(), dir: dir.to_path_buf(), fx: Fx::default(), water_active: false, water_wakes: Default::default(), water_drawn: false, explosions: None, baked_explosion_smoke: false, explosion_budget: render::fx::ExplosionBudget::LOW, sparks: None, draws_gpu_particles: true, explosions_prepared: None, lens_prepared: None, debris_live: false };
        w.materials.insert(Look::default().key(), m);
        w.meshes.insert((0, m), cube);
        w
    }

    /// Effects follow the renderer profile, as in Growing Guns: baked smoke
    /// and the full budget on desktop lighting, low on simple lighting,
    /// minimum (no GPU particles) on the minimal forward path. Headless
    /// games use procedural billows within the low budget.
    pub(crate) fn set_explosion_profile(&mut self, r: &render::Renderer, gpu: &render::Gpu) {
        self.baked_explosion_smoke = r.supports_baked_explosion_smoke(gpu);
        self.explosion_budget = r.explosion_budget();
        self.draws_gpu_particles = r.draws_gpu_particles();
        if let Some(effects) = &mut self.explosions {
            effects.set_baked_smoke(self.baked_explosion_smoke);
            effects.set_explosion_budget(self.explosion_budget);
        }
        // GPU particles live in the renderer: a new one starts empty.
        self.sparks = None;
    }

    pub(crate) fn render_effects(&mut self) -> &mut render::fx::Effects {
        let (baked, budget) = (self.baked_explosion_smoke, self.explosion_budget);
        self.explosions.get_or_insert_with(|| {
            let mut effects = render::fx::Effects::with_explosion_budget(budget);
            effects.set_baked_smoke(baked);
            effects
        })
    }

    /// The blast particle pool, when this profile draws GPU particles and
    /// `KERN_GPU_PARTICLES=1` turns them on.
    pub(crate) fn blast_sparks(&mut self) -> Option<&mut render::gpu_particles::GpuParticles> {
        if !self.draws_gpu_particles || !render::gpu_particles::GpuParticles::switched_on() { return None; }
        let capacity = if self.explosion_budget.compact || self.explosion_budget.dust < 1.0 { 16_384 } else { 65_536 };
        Some(self.sparks.get_or_insert_with(|| render::gpu_particles::GpuParticles::new(capacity)))
    }

    /// The particle pool for a game that emits GPU particles itself
    /// (`fx.particles`): on whenever this renderer profile draws them.
    pub(crate) fn gpu_particles(&mut self) -> Option<&mut render::gpu_particles::GpuParticles> {
        if !self.draws_gpu_particles { return None; }
        let p = self.sparks.get_or_insert_with(|| render::gpu_particles::GpuParticles::forced(65_536, true));
        if !p.enabled() { *p = render::gpu_particles::GpuParticles::forced(65_536, true); }
        Some(p)
    }

    pub fn capacity(&self) -> usize { self.slots.capacity() }

    /// The game folder.
    pub fn dir(&self) -> &Path { &self.dir }

    /// Rebuild the scene from live entities and preloaded looks before reattaching
    /// vegetation, which must be added last. Entity IDs and effects stay live.
    pub fn fresh_scene(&mut self) -> Result<(), String> {
        let mut w = World::new(&self.dir, self.slots.capacity());
        w.scene.style = self.scene.style.clone();
        w.scene.graphics.low_surface_detail = self.scene.graphics.low_surface_detail;
        for (&id, e) in &self.entities {
            if let Shape::Generated(key) = e.shape { self.copy_geometry(key,&mut w); }
            let (mesh, _) = w.mesh(&e.shape, &e.look)?;
            let mut e = e.clone();
            e.mesh = mesh;
            e.crush_hinge = w.crush_hinge(&e.shape);
            e.slot = None;
            e.edge_slots.clear();
            show(&mut w.slots, &mut w.scene, &mut e);
            w.entities.insert(id, e);
        }
        for ((shape, _), look) in &self.warmed {
            w.mesh(shape, look)?;
        }
        self.restore_dents(&mut w)?;
        self.dents = w.dents;
        w.scene.meadow = self.scene.meadow.take();
        w.scene.meadow_footprints = std::mem::take(&mut self.scene.meadow_footprints);
        self.entities = std::mem::take(&mut w.entities);
        self.scene = w.scene;
        self.slots = w.slots;
        self.materials = w.materials;
        self.meshes = w.meshes;
        self.models = w.models;
        self.shared_geometry = w.shared_geometry;
        self.geometry = w.geometry;
        self.faces.layer = w.faces.layer;
        self.rebuild = true;
        Ok(())
    }

    fn material(&mut self, look: &Look) -> u32 {
        if let Some(&m) = self.materials.get(&look.key()) { return m; }
        let m = self.scene.add_material(material(look));
        if let Some(alpha) = look.glass {
            self.scene.set_material_blend(m, alpha, true);
            self.scene.set_material_refraction(m, render::scene::Refraction::WINDOW);
            self.scene.graphics.refraction = true;
        }
        self.materials.insert(look.key(), m);
        self.rebuild = true;
        m
    }

    pub fn part_center(&self,path:&str)->Option<Vec3>{self.models.get(path).map(|p|p.part_center)}

    fn crush_hinge(&self, shape: &Shape) -> Vec3 {
        match shape {
            Shape::Model(path) => self.models.get(path).map_or(Vec3::ZERO, |m| m.crush_hinge),
            _ => Vec3::ZERO,
        }
    }

    /// The mesh and unit collision box for a shape and look.
    fn mesh(&mut self, shape: &Shape, look: &Look) -> Result<(usize, (Vec3, Vec3)), String> {
        if look.coverage.is_some() && (look.glass.is_some() || matches!(shape, Shape::Model(_))) {
            return Err("coverage needs an opaque primitive with a Warp material".into());
        }
        let half = Vec3::splat(0.5);
        let kind = match shape {
            Shape::Cube | Shape::Wire => 0,
            Shape::Sphere => 1,
            Shape::Capsule => 2,
            Shape::Pane => 3,
            Shape::Outline { sides, width } => 3 + (*sides as usize) * 1000 + *width as usize,
            Shape::Generated(key) => return self.geometry.mesh(*key),
            Shape::Model(path) => {
                if !self.models.contains_key(path) {
                    let base = path.split_once('#').map_or(path.as_str(), |(base, _)| base);
                    if !self.models.contains_key(base) {
                        let file = self.asset(base)?;
                        let model = self.load_model(&file)?;
                        for (i, part) in model.crush_sections {
                            self.models.insert(format!("{base}#crush{i}"), ModelInfo { mesh: part.mesh, min: part.min, max: part.max, crush_hinge: part.hinge, rest:0..0, vertex_parts:Vec::new(), part_center:Vec3::ZERO, levels: Vec::new() });
                        }
                        for (name, part) in model.parts {
                            self.models.insert(format!("{base}#part-{name}"), ModelInfo { mesh: part.mesh, min: part.min, max: part.max, crush_hinge: Vec3::ZERO, rest:0..0, vertex_parts:Vec::new(),part_center:part.hinge, levels: Vec::new() });
                        }
                        let rest=model.vertex_start..model.vertex_start+model.vertex_count;
                        let levels = self.load_levels(&file)?;
                        self.models.insert(base.to_owned(), ModelInfo { mesh: model.mesh, min: model.min, max: model.max, crush_hinge: Vec3::ZERO, rest, vertex_parts:model.vertex_parts, part_center:Vec3::ZERO, levels });
                        self.rebuild = true;
                    }
                    if !self.models.contains_key(path) { return Err(format!("model has no section {path}")); }
                }
                let m = &self.models[path];
                return Ok((m.mesh, ((m.min + m.max) * 0.5, ((m.max - m.min) * 0.5).max(Vec3::splat(1e-3)))));
            }
        };
        let local = (Vec3::ZERO, match shape {
            Shape::Capsule => Vec3::new(0.5, 1.0, 0.5),
            Shape::Pane => Vec3::new(0.5, 0.5, 0.002),
            _ => half,
        });
        let m = self.material(look);
        if let Some(&mesh) = self.meshes.get(&(kind, m)) { return Ok((mesh, local)); }
        let c = look.color.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        self.added.push(format!("{} #{:02x}{:02x}{:02x} emissive {}", shape.name(), c[0], c[1], c[2], look.emissive));
        let mut p = match kind {
            0 => primitives::cube(m),
            1 => primitives::sphere(m, 16, 24),
            3 => primitives::quad(m),
            // Radius 1, 2 m straight middle: halved below to 1 m wide, 2 m tall.
            2 => primitives::capsule(m, 2.0, 12, 20),
            _ => match shape {
                Shape::Outline { sides, width } => primitives::outline(m, *sides, *width as f32 / 1000.0),
                _ => unreachable!(),
            },
        };
        if kind == 1 || kind == 2 { for v in &mut p.vertices { v.pos = v.pos.map(|c| c * 0.5); } }
        let mesh = self.scene.add_mesh(&p.mesh());
        self.meshes.insert((kind, m), mesh);
        self.rebuild = true;
        Ok((mesh, local))
    }

    fn load_model(&mut self, file: &Path) -> Result<assets::gltf::Model, String> {
        let mode = app::graphics::tree_impostors();
        let key = assets::gltf::geometry_key(file);
        let ahead = crate::ahead::model_key(file, mode);
        script::breathe();
        let model = match key.as_ref().and_then(|k| self.shared_geometry.get(k)) {
            Some(base) => render::precook::scope(&ahead, || assets::gltf::load_variant(&mut self.scene, file, base))?,
            None => {
                let model = render::precook::scope(&ahead, || assets::gltf::load_with_tree_lod(&mut self.scene, file, mode))?;
                if let Some(k) = key { self.shared_geometry.insert(k, model.clone()); }
                model
            }
        };
        if !crate::phone() {
            self.scene.register_tree_wind(model.mesh);
        }
        Ok(model)
    }

    /// The detail levels in `NAME.lods.json` beside a model file, if any.
    fn load_levels(&mut self, file: &Path) -> Result<Vec<Level>, String> {
        let manifest = file.with_extension("lods.json");
        if !vfs::exists(&manifest) { return Ok(Vec::new()); }
        let bytes = vfs::read(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
        let list: LevelsFile = serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", manifest.display()))?;
        let dir = manifest.parent().unwrap_or(Path::new(""));
        let mut levels = Vec::new();
        for entry in list.levels {
            let rel = Path::new(&entry.model);
            if rel.components().any(|c| !matches!(c, Component::Normal(_) | Component::CurDir)) {
                return Err(format!("{}: level {}: a path beside the manifest, without '..'", manifest.display(), entry.model));
            }
            if !(entry.below_px > 0.0) || levels.last().is_some_and(|l: &Level| entry.below_px > l.below_px) {
                return Err(format!("{}: below_px must be positive and fall from level to level", manifest.display()));
            }
            let model = self.load_model(&dir.join(rel))?;
            levels.push(Level { mesh: model.mesh, below_px: entry.below_px });
        }
        Ok(levels)
    }

    /// Draw each model that has detail levels at the level its size on
    /// screen calls for: the largest it appears in any view, so a split
    /// screen draws one level for all. Hidden, dented and re-meshed entities
    /// are left alone. Render only: the simulation never sees levels.
    pub fn choose_levels(&mut self, views: &[LevelView]) {
        if views.is_empty() || self.models.values().all(|m| m.levels.is_empty()) { return; }
        for e in self.entities.values_mut() {
            let (Shape::Model(path), Some(slot)) = (&e.shape, e.slot) else { continue };
            let Some(m) = self.models.get(path).filter(|m| !m.levels.is_empty()) else { continue };
            let current = if e.mesh == m.mesh { 0 } else {
                match m.levels.iter().position(|l| l.mesh == e.mesh) { Some(i) => i + 1, None => continue }
            };
            let xf = e.transform();
            let center = xf.transform_point3(e.local.0);
            let radius = (Vec3::from(xf.matrix3.x_axis).abs() * e.local.1.x + Vec3::from(xf.matrix3.y_axis).abs() * e.local.1.y + Vec3::from(xf.matrix3.z_axis).abs() * e.local.1.z).length();
            let px = views.iter().map(|v| 2.0 * radius * v.pixels / v.pos.distance(center).max(1e-3)).fold(0.0, f32::max);
            let want = pick_level(&m.levels, current, px);
            if want == current { continue; }
            e.mesh = if want == 0 { m.mesh } else { m.levels[want - 1].mesh };
            self.slots.set(&mut self.scene, slot, e.mesh, xf);
        }
    }

    /// A path inside the game folder: relative, no `..`.
    fn asset(&self, path: &str) -> Result<PathBuf, String> {
        let rel = Path::new(path);
        if rel.components().any(|c| !matches!(c, Component::Normal(_) | Component::CurDir)) {
            return Err(format!("{path}: model paths are relative to the game folder, without '..'"));
        }
        let file = self.dir.join(rel);
        if !vfs::exists(&file) { return Err(format!("{path}: no such file in the game folder")); }
        Ok(file)
    }

    pub fn spawn(&mut self, s: Spawn) -> Result<u32, String> {
        if self.entities.len() >= self.slots.capacity() { return Err(format!("too many entities: {} at most (max_entities in game.toml)", self.slots.capacity())); }
        if s.shape == Shape::Wire && s.wire.is_none() { return Err("wire: needs points and edges".into()); }
        let frame = s.parent.map(|id| self.entities.get(&id).map(Entity::world_pose)
            .ok_or_else(|| format!("no parent entity {id}"))).transpose()?;
        let (mesh, mut local) = self.mesh(&s.shape, &s.look)?;
        if let Some(w) = &s.wire { local = w.bounds(); }
        let id = self.next;
        self.next += 1;
        let mut e = Entity { terrain: None, crush_hinge: self.crush_hinge(&s.shape), parent: s.parent, frame, children: Vec::new(), shape: s.shape, look: s.look, pos: s.pos, rot: s.rot, size: s.size, solid: s.solid, visible: s.visible, shadow_only: s.shadow_only, hide_views: s.hide_views, tag: s.tag, wire: s.wire, slot: None, edge_slots: Vec::new(), mesh, local };
        show(&mut self.slots, &mut self.scene, &mut e);
        if let Some(parent) = s.parent { self.entities.get_mut(&parent).unwrap().children.push(id); }
        self.near.put(id, &e);
        self.entities.insert(id, e);
        Ok(id)
    }

    /// Spawn under a given id (an online follower mirrors the host's ids).
    pub(crate) fn spawn_as(&mut self, id: u32, s: Spawn) -> Result<(), String> {
        let next = self.next;
        self.next = id;
        let r = self.spawn(s);
        self.next = next.max(id + 1);
        r.map(|_| ())
    }

    /// Set where an entity is, how it is turned and its size (an online follower).
    pub(crate) fn set_pose(&mut self, id: u32, pos: Vec3, rot: Vec3, size: Vec3) -> Result<(), String> {
        self.transform(id, |e| { e.pos = pos; e.rot = rot; e.size = size; })
    }

    pub(crate) fn add_heightfield(&mut self, grid: physics::terrain::HeightGrid, origin: Vec3, tag: String) -> Result<u32,String> {
        let pos = origin + grid.center_offset();
        if !pos.is_finite() { return Err("heightfield origin and extent must be finite".into()); }
        let id = self.spawn(Spawn { pos, visible: false, solid: true, tag, ..Default::default() })?;
        let e = self.entities.get_mut(&id).unwrap();
        e.terrain = Some(std::sync::Arc::new(grid));
        self.near.put(id, e);
        Ok(id)
    }

    pub fn get(&self, id: u32) -> Option<&Entity> { self.entities.get(&id) }

    /// A mounted effect follows the same fractional-tick pose as its owner's
    /// mesh. Hidden pivots and wires have no single mesh slot to sample.
    pub(crate) fn mount_pose(&self, id: u32, alpha: f32, previous: Option<((Quat, Vec3), bool)>) -> Option<(Quat, Vec3)> {
        let entity = self.get(id)?;
        // Mirrored, sheared or collapsed mesh axes cannot identify the
        // authored rigid frame. Such mounts use the logical entity pose.
        if entity.mount_has_rigid_axes() && previous.is_none_or(|(_, rigid_axes)| rigid_axes) {
            if let Some(pose) = entity.slot.and_then(|slot| self.slots.pose_at(&self.scene, slot, alpha)) {
                return Some(pose);
            }
        }
        let (rotation, position) = entity.world_pose();
        if let Some(((prev_rotation, prev_position), _)) = previous {
            if prev_position.distance(position) <= render::slots::INTERPOLATION_SNAP_DISTANCE {
                let alpha = alpha.clamp(0.0, 1.0);
                return Some((prev_rotation.slerp(rotation, alpha), prev_position.lerp(position, alpha)));
            }
        }
        Some((rotation, position))
    }

    /// Opaque render geometry for just these entities at their current world
    /// transforms. Hidden entities have no slots; a wire contributes each edge.
    pub fn room_occluders(&self, ids: &[u32]) -> Result<render::room_bake::Occluders, String> {
        let mut instances = BTreeSet::new();
        for &id in ids {
            let e = self.get(id).ok_or_else(|| format!("no entity {id} (removed, or never spawned)"))?;
            if e.look.coverage.is_some() { continue; }
            for &slot in e.slot.iter().chain(&e.edge_slots) {
                instances.insert(self.slots.instance(slot));
            }
        }
        Ok(render::room_bake::Occluders::from_instances(&self.scene, instances))
    }

    /// Change an entity; `f` edits it, then its mesh and slot follow.
    pub fn update(&mut self, id: u32, f: impl FnOnce(&mut Entity)) -> Result<(), String> {
        self.try_update(id, |e| { f(e); Ok(()) })
    }

    /// Stage fallible edits before publishing a changed transform to its children.
    pub fn try_update(&mut self, id: u32, f: impl FnOnce(&mut Entity) -> Result<(), String>) -> Result<(), String> {
        let old = self.entities.get(&id).ok_or_else(|| format!("no entity {id} (removed, or never spawned)"))?;
        let mut e = old.clone();
        f(&mut e)?;
        if matches!(old.shape, Shape::Generated(_)) && (e.shape != old.shape || e.look != old.look) {
            return Err("a generated mesh keeps its geometry and part materials".into());
        }
        if (e.shape == Shape::Wire) != (old.shape == Shape::Wire) {
            return Err("shape: a wire stays a wire, and other shapes cannot become one (spawn a new entity)".into());
        }
        let moved_children = !e.children.is_empty() && (e.pos != old.pos || e.rot != old.rot);
        if e.shape != old.shape || (e.look != old.look && e.look.key() != old.look.key()) {
            (e.mesh, e.local) = self.mesh(&e.shape, &e.look)?;
            e.crush_hinge = self.crush_hinge(&e.shape);
            self.release_dent(id);
        }
        if let Some(w) = &e.wire { e.local = w.bounds(); }
        show(&mut self.slots, &mut self.scene, &mut e);
        self.near.put(id, &e);
        self.entities.insert(id, e);
        if moved_children { self.refresh_children(id); }
        Ok(())
    }

    /// Keep local position and rotation when changing parent. Pass None to detach.
    pub fn set_parent(&mut self, id: u32, parent: Option<u32>) -> Result<(), String> {
        let old = self.entities.get(&id).ok_or_else(|| format!("no entity {id}"))?.parent;
        if old == parent { return Ok(()); }
        let frame = if let Some(p) = parent {
            let e = self.entities.get(&p).ok_or_else(|| format!("no parent entity {p}"))?;
            if kern::parenting::ancestors(p, |i| self.entities[&i].parent).any(|i| i == id) {
                return Err("an entity cannot parent itself or an ancestor".into());
            }
            Some(e.world_pose())
        } else { None };
        if let Some(p) = old { self.entities.get_mut(&p).unwrap().children.retain(|&i| i != id); }
        if let Some(p) = parent { self.entities.get_mut(&p).unwrap().children.push(id); }
        let e = self.entities.get_mut(&id).unwrap();
        e.parent = parent;
        e.frame = frame;
        show(&mut self.slots, &mut self.scene, e);
        self.near.put(id, e);
        if !e.children.is_empty() { self.refresh_children(id); }
        Ok(())
    }

    fn refresh_children(&mut self, id: u32) {
        let mut pending = vec![id];
        while let Some(i) = pending.pop() {
            let e = &self.entities[&i];
            if e.children.is_empty() { continue; }
            let frame = e.world_pose();
            let start = pending.len();
            pending.extend_from_slice(&e.children);
            for child in &pending[start..] {
                let e = self.entities.get_mut(child).unwrap();
                e.frame = Some(frame);
                show(&mut self.slots, &mut self.scene, e);
                self.near.put(*child, e);
            }
        }
    }

    pub fn remove(&mut self, id: u32) -> bool {
        let Some(root) = self.entities.remove(&id) else { return false };
        self.near.drop(id);
        self.release_dent(id);
        if let Some(p) = root.parent { self.entities.get_mut(&p).unwrap().children.retain(|&i| i != id); }
        let mut pending = Vec::new();
        let mut next = Some(root);
        while let Some(e) = next {
            if let Shape::Generated(key) = e.shape { self.geometry.release(&mut self.scene,key); self.rebuild=true; }
            pending.extend(e.children);
            if let Some(slot) = e.slot { self.slots.remove(&mut self.scene, slot); }
            for slot in e.edge_slots { self.slots.remove(&mut self.scene, slot); }
            next = pending.pop().and_then(|i| { self.release_dent(i); self.near.drop(i); self.entities.remove(&i) });
        }
        true
    }

    pub fn clear(&mut self) {
        if self.scene.meadow.take().is_some() {
            self.scene.meadow_footprints.clear();
            self.rebuild = true;
        }
        self.fleet = None;
        self.props = Default::default();
        let ids: Vec<u32> = self.entities.keys().copied().collect();
        for id in ids { self.remove(id); }
        self.fx = Fx::default();
        self.water_active = false;
        self.water_wakes.clear();
        if let Some(explosions) = &mut self.explosions { explosions.clear(); }
        if let Some(sparks) = &mut self.sparks { sparks.clear(); }
    }

    /// Upload active trails each frame, then one empty header when they end.
    pub(crate) fn water_for_draw(&mut self, time: f64) -> Option<&render::water::Wakes> {
        self.water_wakes.expire(time);
        let active = !self.water_wakes.is_empty();
        let upload = active || self.water_drawn;
        self.water_drawn = active;
        upload.then_some(&self.water_wakes)
    }

    /// Add a shape and look's mesh now (in `init`), so spawning it later
    /// never stalls on a new renderer.
    pub fn warm(&mut self, shape: &Shape, look: &Look) -> Result<(), String> {
        self.mesh(shape, look)?;
        // Imported models carry their own materials and wire edges use the cube mesh.
        let (shape, look) = match shape {
            Shape::Model(_) => (shape.clone(), Look::default()),
            Shape::Wire => (Shape::Cube, *look),
            _ => (shape.clone(), *look),
        };
        self.warmed.entry((shape, look.key())).or_insert(look);
        Ok(())
    }

    /// Move an entity without touching anything else (the hot path).
    pub fn place(&mut self, id: u32, pos: Vec3, yaw: Option<f32>) -> Result<(), String> {
        self.transform(id, |e| { e.pos = pos; if let Some(y) = yaw { e.rot.y = y; } })
    }

    /// Change only where an entity is, how it is turned and its size.
    fn transform(&mut self, id: u32, f: impl FnOnce(&mut Entity)) -> Result<(), String> {
        let e = self.entities.get_mut(&id).ok_or_else(|| format!("no entity {id} (removed, or never spawned)"))?;
        f(e);
        if e.wire.is_some() { show(&mut self.slots, &mut self.scene, e); }
        else if let Some(slot) = e.slot { let (mesh, t) = (e.mesh, e.transform()); self.slots.set(&mut self.scene, slot, mesh, t); }
        self.near.put(id, e);
        if !e.children.is_empty() { self.refresh_children(id); }
        Ok(())
    }

    fn fx_float(&mut self) -> f32 {
        let mut r = crate::api::Rng(self.fx.rng);
        let x = r.float() as f32;
        self.fx.rng = r.0;
        x
    }

    fn room(&self) -> usize { self.slots.capacity().saturating_sub(self.entities.len()) }

    pub fn burst(&mut self, pos: Vec3, b: &Burst) -> Result<(), String> {
        self.warm(&b.shape, &b.look)?;
        for _ in 0..b.count.min(self.room()) {
            let yaw = self.fx_float() * std::f32::consts::TAU;
            let up = if b.flat { 0.0 } else { self.fx_float() * 2.0 - 1.0 };
            let flat = (1.0 - up * up).sqrt();
            let speed = b.speed * (0.25 + 0.75 * self.fx_float());
            let vel = Vec3::new(yaw.cos() * flat, up, yaw.sin() * flat) * speed;
            let life = b.life * (0.5 + 0.5 * self.fx_float());
            let size = Vec3::splat(b.size);
            let id = self.spawn(Spawn { shape: b.shape.clone(), look: b.look, pos, size, solid: false, tag: "fx".into(), ..Default::default() })?;
            self.fx.parts.push(Part { id, vel, gravity: b.gravity, age: 0.0, life, size, stretch: b.stretch });
        }
        Ok(())
    }

    pub fn ring(&mut self, center: Vec3, r: &RingFx) -> Result<(), String> {
        let n = r.segments.clamp(3, 96);
        if self.room() < n { return Ok(()); }
        let mut ids = Vec::with_capacity(n);
        for _ in 0..n { ids.push(self.spawn(Spawn { look: r.look, pos: center, size: Vec3::ZERO, solid: false, tag: "fx".into(), ..Default::default() })?); }
        self.fx.rings.push(Ring { ids, center, radius: r.radius, width: r.width, age: 0.0, life: r.life.max(0.01) });
        self.place_ring(self.fx.rings.len() - 1);
        Ok(())
    }

    /// LÖVE Neon Siege's ring: from an eighth of the radius out to all of it.
    fn place_ring(&mut self, i: usize) {
        let ring = &self.fx.rings[i];
        let k = (ring.age / ring.life).min(1.0);
        let radius = ring.radius * (0.125 + 0.875 * k);
        let n = ring.ids.len();
        let len = std::f32::consts::TAU * radius / n as f32 * 1.08;
        let width = ring.width * (1.0 - k * 0.8);
        let (center, ids) = (ring.center, ring.ids.clone());
        for (j, id) in ids.into_iter().enumerate() {
            let a = j as f32 / n as f32 * std::f32::consts::TAU;
            let pos = center + Vec3::new(a.cos(), 0.0, a.sin()) * radius;
            // A segment's length runs along the tangent (its local X turned by -a).
            let _ = self.transform(id, |e| { e.pos = pos; e.rot.y = -a + std::f32::consts::FRAC_PI_2; e.size = Vec3::new(len, width, width); });
        }
    }

    /// Animate the effects one tick.
    pub fn step_fx(&mut self, dt: f32) {
        let mut parts = std::mem::take(&mut self.fx.parts);
        parts.retain_mut(|p| {
            p.age += dt;
            if p.age >= p.life || !self.entities.contains_key(&p.id) { self.remove(p.id); return false; }
            p.vel.y -= p.gravity * dt;
            let k = 1.0 - p.age / p.life;
            let (vel, size, stretch) = (p.vel, p.size * k, p.stretch);
            let _ = self.transform(p.id, |e| {
                e.pos += vel * dt;
                e.size = size;
                if stretch > 0.0 {
                    let flat = Vec3::new(vel.x, 0.0, vel.z);
                    e.size.z += flat.length() * stretch;
                    e.rot.y = (-vel.x).atan2(-vel.z);
                }
            });
            true
        });
        self.fx.parts = parts;
        let mut i = 0;
        while i < self.fx.rings.len() {
            self.fx.rings[i].age += dt;
            if self.fx.rings[i].age >= self.fx.rings[i].life {
                for id in self.fx.rings.remove(i).ids { self.remove(id); }
            } else {
                self.place_ring(i);
                i += 1;
            }
        }
    }

    /// Effects alive now: (particles, rings).
    pub fn fx_count(&self) -> (usize, usize) { (self.fx.parts.len(), self.fx.rings.len()) }

    /// Entities with this tag, in id order.
    pub fn find(&self, tag: &str) -> Vec<u32> { self.entities.iter().filter(|(_, e)| e.tag == tag).map(|(&id, _)| id).collect() }

    /// The first solid entity along a ray (`dir` need not be unit length).
    pub fn raycast(&self, origin: Vec3, dir: Vec3, max: f32, filter: &Filter) -> Option<Hit> {
        let dir = dir.try_normalize()?;
        let mut best: Option<Hit> = None;
        for id in self.near.along(origin, dir, max, filter.all) {
            let e = &self.entities[&id];
            if !filter.wants(id, e, true) { continue; }
            ray_entity(id, e, origin, dir, max, &mut best);
        }
        best
    }

    /// Entities (solid or not) whose box touches a sphere, in id order.
    pub fn overlap(&self, center: Vec3, radius: f32, filter: &Filter) -> Vec<u32> {
        self.near.around(center, radius, true).into_iter().map(|id| (id, &self.entities[&id])).filter(|&(id, e)| filter.wants(id, e, false) && e.terrain().map_or_else(|| sphere_touches(&e.bounds(), center, radius), |g| g.touches(center, radius))).map(|(id, _)| id).collect()
    }

    /// Move an upright cylinder (`center`, `radius`, `height`) by `vel * dt`,
    /// sliding along solid boxes. Returns the new position and velocity and
    /// whether it stands on something.
    pub fn move_body(&self, center: Vec3, vel: Vec3, dt: f32, radius: f32, height: f32, filter: &Filter) -> (Vec3, Vec3, bool) {
        let mut grids = Vec::new();
        // Nothing beyond the move, the body and a step up can be touched.
        let reach = vel.length() * dt + radius + height + filter.step_height + 1.0;
        let boxes: Vec<YawBox> = self.near.around(center, reach, filter.all).into_iter().map(|id| (id, &self.entities[&id])).filter(|&(id, e)| filter.wants(id, e, true))
            .filter(|(_, e)| e.reach().is_none_or(|(c, r)| c.distance_squared(center) <= (r + reach) * (r + reach)))
            .filter_map(|(_,e)| {
                if let Some(grid) = e.terrain() { grids.push(grid); None } else { Some(e.bounds()) }
            }).collect();
        let (mut pos, mut vel) = (center, vel);
        let mover = Mover { radius: radius.max(0.01), half_height: (height * 0.5).max(0.01) };
        let contact = mover.slide_with_step(&boxes, &mut pos, &mut vel, dt,
            (radius * 0.5).clamp(0.05, 0.5), filter.step_height, filter.grounded);
        let mut grounded = contact.on_floor;
        for grid in grids {
            let Some(floor) = grid.floor(pos.x,pos.z) else { continue };
            let feet = pos.y-mover.half_height;
            // Stay planted down a shallow grade if the last step began on it.
            // A recessed heightfield beneath a solid pavement or stair
            // must not pull a supported walker back below its tread.
            let on_slope = !contact.on_floor && feet-floor < 0.30 && vel.y<=0. &&
                grid.floor(center.x,center.z).is_some_and(|y| (center.y-mover.half_height-y).abs()<0.045);
            if feet<=floor || on_slope {
                pos.y = floor+mover.half_height;
                grounded |= vel.y<=0.;
                vel.y = vel.y.max(0.);
            }
        }
        (pos, vel, grounded)
    }

    /// Upload moved slots to a renderer made from this scene.
    pub fn flush(&mut self, gpu: &render::Gpu, renderer: &render::Renderer) -> Result<(), String> { self.upload_dents(gpu, renderer)?; self.upload_geometry(gpu, renderer)?; self.upload_wheel_debris(gpu, renderer)?; self.slots.flush(gpu, renderer, &self.scene) }

    /// A simulation tick starts (see [`World::flush_at`]).
    pub fn tick_start(&mut self) { self.slots.tick(&self.scene); }

    /// [`World::flush`], with moving entities drawn `alpha` of the way
    /// between their previous and current tick.
    pub fn flush_at(&mut self, gpu: &render::Gpu, renderer: &render::Renderer, alpha: f32) -> Result<(), String> { self.upload_dents(gpu, renderer)?; self.upload_geometry(gpu, renderer)?; self.upload_wheel_debris(gpu, renderer)?; self.slots.flush_at(gpu, renderer, &self.scene, alpha) }
}

fn material(look: &Look) -> Material {
    let tint = look.color.map(|c| c.clamp(0.0, 1.0).powf(2.2));
    let (flags, scale) = if look.emissive > 0.0 { (EMISSIVE, look.emissive * EMISSIVE_NITS) } else { (0, 1.0) };
    // The game's own surface decides its glow itself: `scale` hands it the
    // emissive in nits, and the EMISSIVE flag would add the tint on top.
    let (mut flags, mut layer) = look.surface.map_or((flags, -1), |kind| (SURFACE, -2 - i32::from(kind)));
    if look.coverage.is_some() {
        flags |= render::scene::NO_AMBIENT_OCCLUSION;
        layer += render::scene::LOD_PROXY_LAYER_BIAS;
    }
    Material { tint, layer, roughness: look.roughness.clamp(0.02, 1.0), flags, scale, metal: look.metal.clamp(0.0, 1.0) }
}

/// A sphere against a box rotated about Y.
fn sphere_touches(b: &YawBox, p: Vec3, r: f32) -> bool {
    let d = p - b.center;
    let (s, c) = b.yaw.sin_cos();
    // Into the box's frame (kern's convention: positive yaw turns +X to -Z).
    let local = Vec3::new(c * d.x - s * d.z, d.y, s * d.x + c * d.z);
    let nearest = local.clamp(-b.half, b.half);
    (local - nearest).length_squared() <= r * r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> World { World::new(Path::new("."), 16) }

    #[test]
    fn a_shadow_only_entity_is_hidden_from_every_view_and_a_reused_slot_is_not() {
        let mask = |w: &World| w.scene.instances.iter().map(|i| (i.flags & render::scene::HIDE_IN_VIEW_MASK) >> render::scene::HIDE_IN_VIEW_SHIFT).max().unwrap();
        let mut w = world();
        let id = w.spawn(Spawn { shadow_only: true, solid: false, ..Default::default() }).unwrap();
        assert_eq!(mask(&w), 0xff, "in the shadows only");
        w.update(id, |e| e.shadow_only = false).unwrap();
        assert_eq!(mask(&w), 0, "seen again");
        w.update(id, |e| e.shadow_only = true).unwrap();
        w.remove(id);
        w.spawn(Spawn::default()).unwrap();
        assert_eq!(mask(&w), 0, "the next one in that slot is seen");
    }

    #[test]
    fn warmed_proxy_coverage_reuses_geometry_and_restores_shadow_and_view_flags() {
        use render::scene::{HIDE_IN_VIEW_MASK, HIDE_IN_VIEW_SHIFT, HIT_FLASH_MASK, HIT_FLASH_SHIFT, NO_SHADOW};
        let mut w = world();
        let look = Look { surface: Some(20), coverage: Some(255), ..Default::default() };
        w.warm(&Shape::Cube, &look).unwrap();
        let meshes = w.scene.meshes.len();
        let id = w.spawn(Spawn { look, solid: false, hide_views: 2, ..Default::default() }).unwrap();
        let flags = |w: &World| w.scene.instances[w.slots.instance(w.get(id).unwrap().slot.unwrap())].flags;
        let material = w.scene.materials.last().unwrap();
        assert_eq!(material.layer - render::scene::LOD_PROXY_LAYER_BIAS, -22);
        w.rebuild = false;
        for byte in [176, 23, 1, 255] {
            w.update(id, |e| e.look.coverage = Some(byte)).unwrap();
            assert_eq!((flags(&w) & HIT_FLASH_MASK) >> HIT_FLASH_SHIFT, u32::from(byte));
            assert_eq!((flags(&w) & HIDE_IN_VIEW_MASK) >> HIDE_IN_VIEW_SHIFT, 2);
            assert_ne!(flags(&w) & NO_SHADOW, 0);
        }
        assert_eq!(w.room_occluders(&[id]).unwrap().triangles(), 0);
        w.update(id, |e| e.look.coverage = Some(0)).unwrap();
        assert!(w.get(id).unwrap().slot.is_none());
        assert_eq!(w.scene.meshes.len(), meshes);
        assert!(!w.rebuild, "a change of coverage must not rebuild any renderer");
        w.update(id, |e| e.look.coverage = None).unwrap();
        assert_eq!(flags(&w) & (NO_SHADOW | HIT_FLASH_MASK), 0);
        assert!(w.room_occluders(&[id]).unwrap().triangles() > 0);
    }

    #[test]
    fn a_wire_bend_closes_into_a_full_corner() {
        // An L: the shared point gets half the width more on both edges, the
        // free ends stay put, so the outside of the bend has no notch.
        let mut w = World::new(Path::new("."), 16);
        let wire = Wire { points: vec![Vec3::ZERO, Vec3::X, Vec3::new(1.0, 0.0, 1.0)], edges: vec![[0, 1], [1, 2]], width: 0.2 };
        let id = w.spawn(Spawn { shape: Shape::Wire, wire: Some(wire), solid: false, ..Default::default() }).unwrap();
        let centre = |w: &World, i: usize| {
            let r = w.scene.instances[w.slots.instance(w.entities[&id].edge_slots[i])].rows;
            Vec3::new(r[0][3], r[1][3], r[2][3])
        };
        assert!(centre(&w, 0).distance(Vec3::new(0.55, 0.0, 0.0)) < 1e-5, "{}", centre(&w, 0));
        assert!(centre(&w, 1).distance(Vec3::new(1.0, 0.0, 0.45)) < 1e-5, "{}", centre(&w, 1));
    }

    #[test]
    fn a_wire_takes_one_slot_per_edge_and_follows_its_points() {
        let mut w = World::new(Path::new("."), 16);
        let wire = Wire { points: vec![Vec3::ZERO, Vec3::X, Vec3::Z], edges: vec![[0, 1], [1, 2], [2, 0]], width: 0.1 };
        let id = w.spawn(Spawn { shape: Shape::Wire, wire: Some(wire), solid: false, ..Default::default() }).unwrap();
        assert_eq!(w.slots.len(), 3);
        w.update(id, |e| { e.wire.as_mut().unwrap().edges.pop(); }).unwrap();
        assert_eq!(w.slots.len(), 2);
        w.update(id, |e| e.visible = false).unwrap();
        assert_eq!(w.slots.len(), 0);
        w.update(id, |e| e.visible = true).unwrap();
        w.place(id, Vec3::Y, Some(1.0)).unwrap();
        assert_eq!(w.slots.len(), 2);
        assert!(w.update(id, |e| e.shape = Shape::Cube).is_err(), "a wire stays a wire");
        assert!(w.spawn(Spawn { shape: Shape::Wire, ..Default::default() }).is_err(), "a wire needs points");
        w.remove(id);
        assert_eq!(w.slots.len(), 0);
    }

    #[test]
    fn models_switch_to_authored_levels_by_size_on_screen() {
        let dir = std::env::temp_dir().join(format!("warp-levels-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let glb = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto/assets/street/hydrant.glb");
        for name in ["prop.glb", "prop_lod1.glb", "prop_lod2.glb"] { std::fs::copy(&glb, dir.join(name)).unwrap(); }
        std::fs::write(dir.join("prop.lods.json"), r#"{"levels": [{"model": "prop_lod1.glb", "below_px": 160}, {"model": "prop_lod2.glb", "below_px": 40}]}"#).unwrap();
        let mut w = World::new(&dir, 8);
        let id = w.spawn(Spawn { shape: Shape::Model("prop.glb".into()), ..Default::default() }).unwrap();
        let info = &w.models["prop.glb"];
        let (l0, l1, l2) = (info.mesh, info.levels[0].mesh, info.levels[1].mesh);
        assert!(l0 != l1 && l1 != l2);
        // The hydrant is about 0.85 m across its bounds; 1000 px per unit at 1 m.
        let radius = w.get(id).unwrap().local.1.length();
        let at = |px: f32| [LevelView { pos: Vec3::new(0.0, 0.4, 2.0 * radius * 1000.0 / px), pixels: 1000.0 }];
        let mesh = |w: &World| w.get(id).unwrap().mesh;
        w.choose_levels(&at(400.0)); assert_eq!(mesh(&w), l0);
        w.choose_levels(&at(100.0)); assert_eq!(mesh(&w), l1);
        w.choose_levels(&at(163.0)); assert_eq!(mesh(&w), l1, "inside the band: stays");
        w.choose_levels(&at(20.0)); assert_eq!(mesh(&w), l2);
        w.choose_levels(&at(1000.0)); assert_eq!(mesh(&w), l0);
        // Two views: the closer one decides.
        w.choose_levels(&[at(20.0)[0], at(100.0)[0]]); assert_eq!(mesh(&w), l1);
        std::fs::write(dir.join("prop.lods.json"), r#"{"levels": [{"model": "prop_lod1.glb", "below_px": 40}, {"model": "prop_lod2.glb", "below_px": 160}]}"#).unwrap();
        let mut w = World::new(&dir, 8);
        assert!(w.spawn(Spawn { shape: Shape::Model("prop.glb".into()), ..Default::default() }).unwrap_err().contains("fall"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn spawn_move_remove_and_reuse_meshes() {
        let mut w = world();
        let a = w.spawn(Spawn { pos: Vec3::new(0.0, -0.5, 0.0), size: Vec3::new(10.0, 1.0, 10.0), ..Default::default() }).unwrap();
        let meshes = w.scene.meshes.len();
        let b = w.spawn(Spawn { pos: Vec3::Y * 3.0, ..Default::default() }).unwrap();
        assert_eq!(w.scene.meshes.len(), meshes, "the same shape and look share a mesh");
        w.spawn(Spawn { shape: Shape::Sphere, look: Look { color: [1.0, 0.0, 0.0], emissive: 2.0, ..Default::default() }, ..Default::default() }).unwrap();
        assert_eq!(w.scene.meshes.len(), meshes + 1);
        assert_eq!(w.scene.materials.last().unwrap().flags, EMISSIVE);
        w.update(b, |e| e.pos.x = 2.0).unwrap();
        assert_eq!(w.get(b).unwrap().pos.x, 2.0);
        assert!(w.remove(a) && !w.remove(a));
        assert!(w.update(a, |_| {}).is_err());
        for _ in 0..14 { w.spawn(Spawn::default()).unwrap(); }
        assert!(w.spawn(Spawn::default()).unwrap_err().contains("max_entities"));
        assert!(w.spawn(Spawn { shape: Shape::Model("../x.glb".into()), ..Default::default() }).is_err());
    }

    #[test]
    fn warmed_window_transmits_baked_light_and_keeps_a_thin_solid_pane() {
        let mut w = World::new(Path::new("."), 8);
        let look = Look { glass: Some(0.045), roughness: 0.055, ..Look::default() };
        w.warm(&Shape::Pane, &look).unwrap();
        w.fresh_scene().unwrap();
        w.rebuild = false;
        let id = w.spawn(Spawn { shape: Shape::Pane, look, size: Vec3::new(3.0, 2.0, 1.0), ..Default::default() }).unwrap();
        assert!(!w.rebuild && w.scene.graphics.refraction);
        let blend = &w.scene.blended_materials[&w.materials[&look.key()]];
        assert!(blend.double_sided && blend.refraction == Some(render::scene::Refraction::WINDOW));
        assert!(w.room_occluders(&[id]).unwrap().hit(Vec3::Z, Vec3::NEG_Z).is_none());
        assert!(w.raycast(Vec3::Z, Vec3::NEG_Z, 2.0, &Filter::default()).is_some());
        assert!(w.remove(id));
    }

    #[test]
    fn warmed_look_survives_vegetation_scene_refresh_without_an_instance() {
        let mut w = world();
        let look = Look { color: [0.4, 0.7, 0.9], surface: Some(24), ..Default::default() };
        w.warm(&Shape::Cube, &look).unwrap();
        for _ in 0..2 {
            w.fresh_scene().unwrap();
            assert!(w.entities.is_empty());
            w.rebuild = false;
            w.added.clear();
            let id = w.spawn(Spawn { shape: Shape::Cube, look, ..Default::default() }).unwrap();
            assert!(!w.rebuild && w.added.is_empty(), "first use after refreshing plants must reuse the preloaded mesh");
            w.remove(id);
        }
    }

    #[test]
    fn room_occluders_use_only_selected_visible_transformed_meshes() {
        let mut w = world();
        let root = w.spawn(Spawn { pos: Vec3::X, rot: Vec3::Y * std::f32::consts::FRAC_PI_2, visible: false, ..Default::default() }).unwrap();
        let ball = w.spawn(Spawn { parent: Some(root), pos: Vec3::Z * 2., shape: Shape::Sphere, ..Default::default() }).unwrap();
        let wire = Wire { points: vec![Vec3::ZERO, Vec3::X, Vec3::Y], edges: vec![[0,1],[1,2]], width: 0.1 };
        let frame = w.spawn(Spawn { shape: Shape::Wire, wire: Some(wire), ..Default::default() }).unwrap();
        let ball_mesh = w.room_occluders(&[root, ball, ball]).unwrap();
        let center = Vec3::new(3., 0., 0.);
        assert!(ball_mesh.triangles() > 12);
        assert!(ball_mesh.hit(center + Vec3::Z * 2., Vec3::NEG_Z).is_some());
        assert!(ball_mesh.hit(center + Vec3::new(0.45, 0.45, 2.), Vec3::NEG_Z).is_none(), "a sphere leaves the corners of its collision box empty");
        let meshes = w.room_occluders(&[ball, frame]).unwrap();
        assert_eq!(meshes.triangles(), ball_mesh.triangles() + 24);
        assert_eq!(w.room_occluders(&[root]).unwrap().triangles(), 0);
        w.remove(ball);
        assert!(w.room_occluders(&[ball]).is_err());
    }

    #[test]
    fn rays_overlaps_and_moves() {
        let mut w = world();
        let floor = w.spawn(Spawn { pos: Vec3::new(0.0, -0.5, 0.0), size: Vec3::new(20.0, 1.0, 20.0), ..Default::default() }).unwrap();
        let wall = w.spawn(Spawn { pos: Vec3::new(0.0, 1.0, -5.0), size: Vec3::new(4.0, 2.0, 1.0), tag: "wall".into(), ..Default::default() }).unwrap();
        let orb = w.spawn(Spawn { shape: Shape::Sphere, pos: Vec3::new(2.0, 1.0, 0.0), size: Vec3::splat(0.5), solid: false, tag: "orb".into(), ..Default::default() }).unwrap();
        let hit = w.raycast(Vec3::new(0.0, 1.0, 0.0), Vec3::NEG_Z, 100.0, &Filter::default()).unwrap();
        assert_eq!(hit.id, wall);
        assert!((hit.distance - 4.5).abs() < 1e-4 && hit.normal == Vec3::Z, "{hit:?}");
        assert_eq!(w.raycast(Vec3::Y, Vec3::NEG_Y, 10.0, &Filter::default()).unwrap().id, floor);
        assert!(w.raycast(Vec3::new(0.0, 1.0, 0.0), Vec3::X, 10.0, &Filter::default()).is_none(), "the orb is not solid");
        assert_eq!(w.raycast(Vec3::new(0.0, 1.0, 0.0), Vec3::X, 10.0, &Filter { all: true, ..Default::default() }).unwrap().id, orb);
        assert_eq!(w.overlap(Vec3::new(1.5, 1.0, 0.0), 0.3, &Filter { tag: Some("orb".into()), ..Default::default() }), vec![orb]);
        assert!(w.overlap(Vec3::new(0.5, 1.0, 0.0), 0.3, &Filter { tag: Some("orb".into()), ..Default::default() }).is_empty());
        // A body falls onto the floor and stops at the wall.
        let (mut p, mut v) = (Vec3::new(0.0, 3.0, 0.0), Vec3::ZERO);
        let mut grounded = false;
        for _ in 0..120 { v.y -= 20.0 / 60.0; (p, v, grounded) = w.move_body(p, v, 1.0 / 60.0, 0.4, 1.8, &Filter::default()); }
        assert!(grounded && (p.y - 0.9).abs() < 0.02, "{p}");
        for _ in 0..120 { v = Vec3::new(0.0, v.y - 20.0 / 60.0, -6.0); (p, v, _) = w.move_body(p, v, 1.0 / 60.0, 0.4, 1.8, &Filter::default()); }
        assert!((p.z - (-4.5 + 0.4)).abs() < 0.05, "stopped by the wall: {p}");
    }
}
