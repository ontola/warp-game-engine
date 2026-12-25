//! F12 flight inspector. The same seeds grow through three ages, so a change
//! of species or age only rebinds the resident meshes at stable planting sites.
#[path = "arboretum/grass.rs"]
mod grass;
#[path = "arboretum/stones.rs"]
mod stones;
#[path = "arboretum/understory.rs"]
mod understory;
use super::{Fly, Frame, Scene, Vec2, Vec3, terrain_field};
use app::editor::{SceneControl, SceneTuning};
use assets::woodland;
use glam::{Affine3A, Quat};
use render::{
    cluster::{ClusterMesh, Part},
    foliage_population::WorldRoot,
    foliage_runtime::RootPlacement,
    forest_field, placement, procedural_terrain,
    scene::THIN_FOLIAGE,
    slots::{SlotId, Slots},
    tree_impostor::{CrownProjection, Mode, attach, crown_projection},
    vegetation_asset::{CookedPlant, woodland_source_key},
};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::mpsc::{Receiver, TryRecvError, channel},
};

const SPECIES: usize = 0;
const AGE: usize = 1;
const LAYOUT: usize = 2;
const DETAIL: usize = 3;
const DENSITY: usize = 4;
const WINTER: usize = 5;
const WIND: usize = 6;
const HEADING: usize = 7;
const SPEED: usize = 8;
const FOLLOW: usize = 9;
const HEIGHT: usize = 10;
const FOV: usize = 11;
const RANGE: usize = 12;
const GRASS: usize = 13;
const PLANTS: usize = 14;
const TREES: [&str; 5] = [
    "Soortenmix",
    "Zomereik",
    "Zilverberk",
    "Fijnspar",
    "Jeffreyden",
];
const STAGES: [&str; 4] = ["Alle leeftijden", "Jong", "Volwassen", "Oud"];
const LODS: [&str; 5] = [
    "Automatisch",
    "Mesh dichtbij",
    "Stroken",
    "Volle vlakken",
    "Takkaarten",
];
const STRIPS: usize = 2;
const BARE: usize = 5;

const fn control(label: &'static str, default: f64, min: f64, max: f64, step: f64) -> SceneControl {
    SceneControl {
        label,
        default,
        min,
        max,
        step,
    }
}
const CONTROLS: &[SceneControl] = &controls(4.);
const LOW_CONTROLS: &[SceneControl] = &controls(3.);
const fn controls(max_lod: f64) -> [SceneControl; 15] {
    [
        control("Boomsoort", 0., 0., 4., 1.),
        control("Leeftijd", 0., 0., 3., 1.),
        control("Opstelling", 0., 0., 2., 1.),
        control("Boom-LOD", 0., 0., max_lod, 1.),
        control("Bosdichtheid (%)", 62., 0., 100., 1.),
        control("Winter (%)", 0., 0., 100., 1.),
        control("Wind (%)", 40., 0., 100., 1.),
        control("Windrichting (°)", 20., 0., 360., 5.),
        control("Snelheid (m/s)", 7., 1., 120., 1.),
        control("Vliegen", 0., 0., 1., 1.),
        control("Volghoogte (m)", 3., 1.7, 40., 0.1),
        control("Beeldhoek (°)", 60., 30., 100., 1.),
        control(
            "Bosbereik (m)",
            DEFAULT_RANGE as f64,
            600.,
            MAX_RANGE as f64,
            100.,
        ),
        control("Gras (%)", 68., 0., 100., 1.),
        control("Struiken en bloemen (%)", 70., 0., 100., 1.),
    ]
}

fn low_profile() -> bool {
    std::env::args()
        .collect::<Vec<_>>()
        .windows(2)
        .any(|a| a == ["--profile", "low"])
}

pub fn enabled() -> bool {
    std::env::args().any(|a| a == "--arboretum")
        || std::env::current_exe()
            .ok()
            .and_then(|p| p.file_stem().map(|s| s == "arboretum"))
            .unwrap_or(false)
}

pub fn data() -> PathBuf {
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|p| p.join("arboretum")))
        .filter(|dir| dir.is_dir())
    {
        return dir;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../build/arboretum")
}

pub struct Inspector {
    pub panel: SceneTuning,
    stand: Option<(Stand, Scene)>,
    stones: stones::Throws,
    layout: usize,
}
impl Inspector {
    pub fn new(wind: f32) -> Self {
        let low = low_profile();
        let mut panel = SceneTuning::new(
            "arboretum",
            "Bomen",
            if low { LOW_CONTROLS } else { CONTROLS },
        );
        panel.set_choices(SPECIES, &TREES);
        panel.set_choices(AGE, &STAGES);
        panel.set_choices(LAYOUT, &["Bos", "Eén boom", "Drie leeftijden"]);
        if low {
            panel.set_choices(
                DETAIL,
                &["Automatisch", "Takkaarten", "Stroken", "Volle vlakken"],
            );
        } else {
            panel.set_choices(DETAIL, &LODS);
        }
        panel.set_choices(FOLLOW, &["Vrij", "Volg grond"]);
        panel.set_action("Terug naar startpunt");
        panel.set_value(WIND, (wind * 100.).round() as f64);
        Self {
            panel,
            stand: None,
            stones: stones::Throws::default(),
            layout: 0,
        }
    }

    pub fn describe(&self, state: &mut serde_json::Value) {
        use serde_json::json;
        state["arboretum"] = self.panel.snapshot();
        state["vegetation_backend"] = json!(if low_profile() || self.panel.value(DETAIL) > 1. {
            "woodland"
        } else {
            "gpu"
        });
        state["grass"] = json!(
            self.panel.value(GRASS) > 0. && self.panel.value(LAYOUT) == 0. && self.winter() < 1.
        );
        state["tree_density"] = json!(self.panel.value(DENSITY) / 100.);
        state["tree_radius_m"] = json!(self.panel.value(RANGE));
        state["gpu_tree_roots"] = json!(self.stand.as_ref().map(|(s, _)| s.roots.len()));
        state["branch_slots"] = json!(self.stand.as_ref().map(|(s, _)| s.poses));
        state["trees_drawn"] = json!(
            self.stand
                .as_ref()
                .map(|(s, _)| s.trees.pool.len() + s.roots.len())
        );
    }

    pub fn restore(&mut self, state: &serde_json::Value) {
        if let Some(rows) = state["arboretum"]["controls"].as_array() {
            for (i, c) in CONTROLS.iter().enumerate() {
                if let Some(v) = rows
                    .iter()
                    .find(|r| r["label"] == c.label)
                    .and_then(|r| r["value"].as_f64())
                {
                    self.panel.set_value(i, v);
                }
            }
        }
        if state.get("pos").is_some() {
            self.layout = self.panel.value(LAYOUT) as usize;
            self.detail_labels(self.layout);
        }
    }

    fn detail_labels(&mut self, layout: usize) {
        if !low_profile() {
            let mut labels = LODS;
            if layout != 0 {
                labels[1] = "Volle mesh";
            }
            self.panel.set_choices(DETAIL, &labels);
        }
    }

    pub fn install(&mut self, stand: Stand, mut scene: Scene) {
        // Keep only slot bindings and material data for seasonal edits.
        let bindings = Scene {
            materials: std::mem::take(&mut scene.materials),
            instances: std::mem::take(&mut scene.instances),
            meshes: std::mem::take(&mut scene.meshes),
            ..Default::default()
        };
        self.stand = Some((stand, bindings));
    }

    pub fn update(&mut self, frame: &mut Frame, pos: Vec3, time: f32) -> Result<(), String> {
        let Some((stand, scene)) = &mut self.stand else {
            return Ok(());
        };
        self.stones.draw(frame, scene, &mut stand.stones, time)?;
        let centre = Vec2::new(pos.x, pos.z);
        let state = Selection::read(&self.panel);
        let density = |index| {
            if state.layout == 0 {
                self.panel.value(index) as f32 * 0.01
            } else {
                0.
            }
        };
        let winter = state.winter as f32 * 0.01;
        stand.grass.update(
            frame,
            scene,
            stand.ground,
            stand.seed,
            stand.env.biome.terrain,
            centre,
            density(GRASS) * (1. - winter),
        )?;
        let Some(renderer) = frame.renderer() else {
            return Ok(());
        };
        stand.understory.update(
            frame,
            scene,
            stand.seed,
            stand.env.biome.terrain,
            centre,
            density(PLANTS),
            winter,
        )?;
        if !stand.low {
            if let Some(runtime) = renderer.gpu_forest_runtime() {
                let range = state.range as f32;
                runtime.set_handover(state.live_gpu(stand.low).then_some(procedural_terrain::ForestBand {
                    centre: centre.to_array(),
                    start: HANDOVER * range,
                    end: range,
                    density: state.density as f32 / 100.,
                }));
            }
        }
        let moved = state.layout == 0 && stand.stream(centre)?;
        let changed = moved || Some(state) != stand.state;
        if changed {
            stand.update_ground(scene, state, centre);
            renderer.update_materials(frame.gpu, 0, &scene.materials)?;
            stand.bind(scene, state)?;
            if !stand.low {
                let roots = renderer
                    .gpu_forest_population_seed()?
                    .prepare(&stand.roots)?;
                renderer.commit_gpu_forest_roots(frame.gpu, roots)?;
                if let Some(runtime) = renderer.gpu_forest_runtime() {
                    runtime.set_error_pixels(state.error_pixels())?;
                }
            }
            stand.trees.pool.flush(frame.gpu, renderer, scene)?;
            renderer.invalidate_shadow();
        } else if state.live_strips() || state.live_gpu(stand.low) {
            if let Some(i) = stand.strip_handover.move_to(scene, centre.to_array()) {
                renderer.update_materials(frame.gpu, i, &scene.materials[i..=i])?;
            }
        }
        Ok(())
    }

    pub fn fov(&self) -> f32 {
        (self.panel.value(FOV) as f32).to_radians()
    }
    pub fn winter(&self) -> f32 {
        self.panel.value(WINTER) as f32 / 100.
    }
    pub fn direction(&self) -> Vec2 {
        Vec2::from_angle((self.panel.value(HEADING) as f32).to_radians())
    }
    pub fn hud(&self, hud: &mut render::hud::HudDrawList, water_views: bool) {
        use render::hud::{FontFace, TextAlign, TextRun};
        let p = &self.panel;
        if p.is_open() {
            return;
        }
        let [w, h] = hud.size.map(|v| v as f32);
        let unit = (h / 1080.).clamp(0.75, 2.);
        hud.text.push(TextRun {
            id: 1,
            text: if water_views {
                "F1  Menu     F7  Rivier     F8  Meer     R  Steen gooien"
            } else {
                "F1  Menu"
            }
            .into(),
            position: [18. * unit, 16. * unit],
            bounds: [0., 0., w, h],
            font_size: 17. * unit,
            color: [250, 250, 245, 220],
            font: FontFace::Body,
            align: TextAlign::Left,
            width: (w - 36. * unit).max(0.),
        });
    }
}

// Same poses as --at (x, z, metres above the surface, yaw, pitch).
const RIVER: [f32; 5] = [472., 1760., 3.8, 2.39, -0.16];
const LAKE: [f32; 5] = [-772., 208., 2.3, -0.376, -0.095];

impl Fly {
    pub(super) fn throw_stone(&mut self) {
        if self.shown != (self.seed, self.style) {
            return;
        }
        let (style, seed, forward) = (self.style(), self.seed, self.forward());
        let world = self.current_track().cloned();
        if let Some(inspector) = &mut self.inspector
            && !inspector.panel.is_open()
        {
            let time = self.ticks.saturating_sub(1) as f32 / super::TICK_HZ;
            inspector
                .stones
                .throw(self.pos, forward, time, |p| match &world {
                    Some(w) => w.eval(p.x, p.z, 0.02, seed, &style),
                    None => terrain_field::eval(p.x, p.z, 0.02, seed, &style),
                });
        }
    }

    pub(super) fn has_water_views(&self) -> bool {
        self.seed == 115
            && super::STYLES[self.style] == "swiss"
            && self.shown == (self.seed, self.style)
    }

    pub(super) fn water_view(&self, key: u8) -> Option<(&'static str, [f32; 5])> {
        if !self.has_water_views() {
            return None;
        }
        match key {
            7 => Some(("Rivier", RIVER)),
            8 => Some(("Meer", LAKE)),
            _ => None,
        }
    }

    pub(super) fn jump_to_water(&mut self, key: u8) -> bool {
        let Some((_, pose)) = self.water_view(key) else {
            return false;
        };
        let Some(t) = &mut self.inspector else {
            return false;
        };
        // The comparison layouts only draw trees at home. Ground tracking
        // would replace the viewpoint's height again on the next tick.
        t.panel.set_value(LAYOUT, 0.);
        t.panel.set_value(FOLLOW, 0.);
        self.tree_controls();
        self.place_camera(pose);
        true
    }

    pub(super) fn tree_home(&mut self) {
        let Some(t) = &self.inspector else { return };
        let s = Selection::read(&t.panel);
        let zoom = 30f32.to_radians().tan() / (t.fov() * 0.5).tan();
        let (x, distance, height, aim) = match s.layout {
            1 => {
                let stage = (s.model(REFERENCE).0 % woodland::VARIANTS) / 2;
                let top = [4., 12., 18.][stage];
                (
                    0.,
                    (top * 1.25 * zoom).max(5.),
                    (top * 0.35).max(1.7),
                    top * 0.46,
                )
            }
            2 => (4., 29. * zoom, 5., 7.),
            _ => (0., 15., 3.4, 4.),
        };
        self.pos = Vec3::new(x, self.ground(x, distance) + height, distance);
        self.prev = self.pos;
        self.yaw = 0.;
        self.pitch = ((self.ground(0., 0.) + aim - self.pos.y) / distance).atan();
        self.turn = (0., 0.);
    }
    pub(super) fn tree_controls(&mut self) {
        if let Some(t) = &mut self.inspector {
            let layout = t.panel.value(LAYOUT) as usize;
            let focus = t.panel.take_action() || (t.layout != layout && layout != 0);
            if t.layout != layout {
                t.detail_labels(layout);
            }
            t.layout = layout;
            self.speed = t.panel.value(SPEED) as f32;
            self.wind = t.panel.value(WIND) as f32 / 100.;
            self.hug = (t.panel.value(FOLLOW) > 0.).then(|| t.panel.value(HEIGHT) as f32);
            if focus {
                self.tree_home();
            }
        }
    }
    pub(super) fn tree_speed(&mut self, speed: f32) {
        if let Some(t) = &mut self.inspector {
            t.panel.set_value(SPEED, speed as f64);
            self.speed = t.panel.value(SPEED) as f32;
        } else {
            self.speed = speed;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
struct Selection {
    species: usize,
    age: usize,
    layout: usize,
    lod: usize,
    density: u32,
    winter: u32,
    range: u32,
}
impl Selection {
    fn live_strips(self) -> bool {
        self.layout == 0 && self.lod == STRIPS
    }

    fn live_gpu(self, low: bool) -> bool {
        !low && self.layout == 0 && self.lod <= 1
    }

    fn keep(self, pos: Vec3, hash: u32, centre: Vec2, low: bool) -> bool {
        let range = self.range as f32;
        let lod = self.model(hash).1;
        if (self.live_strips() && lod == STRIPS) || (self.live_gpu(low) && lod <= 1) {
            Vec2::new(pos.x, pos.z).distance_squared(centre) <= (range + STREAM_MARGIN).powi(2)
        } else {
            forest_field::handover_keep(pos, centre, range * HANDOVER, range)
        }
    }

    fn read(p: &SceneTuning) -> Self {
        Self {
            species: p.value(SPECIES) as usize,
            age: p.value(AGE) as usize,
            layout: p.value(LAYOUT) as usize,
            lod: p.value(DETAIL) as usize,
            density: p.value(DENSITY) as u32,
            winter: p.value(WINTER) as u32,
            range: p.value(RANGE) as u32,
        }
    }
    // An isolated specimen can request source geometry even when very
    // small on screen. Keep a finite target and the actual GPU safety caps.
    fn error_pixels(self) -> f32 {
        match (self.layout, self.lod) {
            (0, 0) => 1.,
            (0, _) => 0.5,
            (_, 1) => 0.0001,
            _ => 0.25,
        }
    }

    // Independent bits of one stable site hash. Height, heading and which of
    // the two seedlings grew here survive every edit to age, density and LOD.
    fn model(self, hash: u32) -> (usize, usize) {
        let species = self.species.checked_sub(1).unwrap_or((hash & 3) as usize);
        let age = self
            .age
            .checked_sub(1)
            .unwrap_or(((hash >> 2) % 3) as usize);
        let form = species * woodland::VARIANTS + age * 2 + ((hash >> 4) & 1) as usize;
        // Deciduous trees shed at different points as winter deepens. A bare
        // tree keeps its original wood, including in the shadow pass.
        let bare = species < 2 && self.winter >= 45 + (hash >> 16) % 51;
        (form, if bare { BARE } else { self.lod })
    }
}

// The last cut has the same 8 m planting field as the canopy drawn on
// distant terrain. Give the lowland a forest biome too (the Swiss default
// specifically reserves the flat valleys for pasture).
const DEFAULT_RANGE: f32 = 1100.;
const MAX_RANGE: f32 = 1200.;
const STREAM_STEP: f32 = 32.;
// Keep one step for movement before requesting the next disc and one
// for the background job. At the outer edge the strips are already gone.
const STREAM_MARGIN: f32 = 2. * STREAM_STEP;
const POPULATION_RADIUS: f32 = MAX_RANGE + STREAM_MARGIN;
const GROVE_CELL: f32 = 5.5;
const SLOPES: f32 = 0.;
const HANDOVER: f32 = 0.62;
pub(super) fn band(centre: Vec2) -> procedural_terrain::ForestBand {
    procedural_terrain::ForestBand {
        centre: centre.to_array(),
        start: HANDOVER * DEFAULT_RANGE,
        end: DEFAULT_RANGE,
        density: 0.62,
    }
}

// Separate ID spaces for the natural and planted grids, which use the
// same placement rule and can have the same cell coordinates.
const GROVE_BIT: u64 = 1 << 63;

// Motion vectors and temporal history follow the instance slot. Preserve
// overlapping sites and recycle only the slots of trees that left the disc.
pub(super) struct TreeSlots {
    pub(super) pool: Slots,
    /// Slot, whether the planting under way has it, and mesh.
    owners: BTreeMap<u64, (SlotId, bool, usize)>,
    arrivals: Vec<(u64, usize, Affine3A)>,
}

impl TreeSlots {
    pub(super) fn new(scene: &mut Scene, capacity: usize) -> Self {
        Self {
            pool: Slots::reserve(scene, capacity),
            owners: BTreeMap::new(),
            arrivals: Vec::new(),
        }
    }

    pub(super) fn plant(
        &mut self,
        scene: &mut Scene,
        id: u64,
        mesh: usize,
        changed: bool,
        pose: impl FnOnce() -> Affine3A,
    ) {
        if let Some((slot, seen, shown)) = self.owners.get_mut(&id) {
            *seen = true;
            if changed {
                *shown = mesh;
                self.pool.set(scene, *slot, mesh, pose());
            }
        } else {
            self.arrivals.push((id, mesh, pose()));
        }
    }

    pub(super) fn finish(&mut self, scene: &mut Scene) -> Result<(), String> {
        // Release before allocating so a full pool can move in any direction.
        self.owners.retain(|_, (slot, seen, _)| {
            if std::mem::take(seen) {
                return true;
            }
            self.pool.remove(scene, *slot);
            false
        });
        for (id, mesh, xf) in self.arrivals.drain(..) {
            let slot = self
                .pool
                .add(scene, mesh, xf)
                .ok_or("Tree capacity exceeded")?;
            self.owners.insert(id, (slot, false, mesh));
        }
        Ok(())
    }

    /// Move a planted tree. False when it is not here.
    pub(super) fn pose(&mut self, scene: &mut Scene, id: u64, xf: Affine3A) -> bool {
        let Some(&(slot, _, mesh)) = self.owners.get(&id) else { return false };
        self.pool.set(scene, slot, mesh, xf);
        true
    }
}

pub struct Stand {
    stones: stones::Meshes,
    grass: grass::Grass,
    understory: understory::Understory,
    low: bool,
    models: Vec<[usize; 6]>,
    roots: Vec<WorldRoot>,
    poses: usize,
    forest_styles: Vec<forest_field::ForestStyle>,
    crowns: Vec<(CrownProjection, Option<Vec3>)>,
    strip_handover: procedural_terrain::StripHandover,
    trees: TreeSlots,
    seed: u32,
    env: render::biome::Environment,
    ground: u32,
    centre: Vec2,
    grove: Vec<placement::Instance>,
    sites: Vec<placement::Instance>,
    pending: Option<Receiver<(Vec2, Vec<placement::Instance>)>>,
    state: Option<Selection>,
}
// A mature silver birch when both selectors are mixed.
const REFERENCE: u32 = 0x2345_0009;
fn site_hash(id: u64) -> u32 {
    (id.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 32) as u32
}
impl Stand {
    pub fn form_count(&self) -> usize {
        self.models.len()
    }
    pub fn load(
        scene: &mut Scene,
        seed: u32,
        env: render::biome::Environment,
        ground: u32,
        centre: Vec2,
        branch_slots: u32,
    ) -> Result<Self, String> {
        let mut models = Vec::new();
        let mut plants = Vec::new();
        let mut crowns = Vec::new();
        let dir = data();
        let low = low_profile();
        for name in ["broadleaf", "birch", "spruce", "pine"] {
            let suffix = if low { "-low" } else { "" };
            let path = dir.join(format!("{name}-ages-a{suffix}.glb"));
            if !path.is_file() {
                return Err(format!(
                    "Missing {}. Run python engine/tools/woodland.py --arboretum --out build/arboretum",
                    path.display()
                ));
            }
            let forms = woodland::read(scene, &path)?;
            if !low {
                for i in 0..forms.len() {
                    let file = dir.join(format!("{name}-ages-a-{i}.cook"));
                    plants.push(CookedPlant::load(&file, woodland_source_key(name, i))
                    .map_err(|e| format!("{}: {e}. Rebuild with python engine/tools/woodland.py --arboretum --out build/arboretum",file.display()))?);
                }
            }
            let strips = woodland::terminal_lods(scene, &forms, Some(Mode::Strips));
            let boxes = woodland::terminal_lods(scene, &forms, Some(Mode::Rectangles));
            for ((form, strips), rect) in forms.iter().zip(strips).zip(boxes) {
                let (Some(strips), Some(rect)) = (strips, rect) else {
                    return Err(format!("Could not project {name}"));
                };
                let mut parts: Vec<_> = form
                    .iter()
                    .map(|p| Part {
                        vertices: &p.vertices,
                        indices: &p.indices,
                        material: p.material,
                    })
                    .collect();
                let full: Vec<_> = form.iter()
                    .filter(|p| !p.detached_only)
                    .map(|p| Part {
                        vertices: &p.vertices,
                        indices: &p.indices,
                        material: p.material,
                    })
                    .collect();
                let index = crowns.len() % forms.len();
                let mask = crown_projection(scene, &full, &strips, index, forms.len())
                    .ok_or_else(|| format!("Missing crown masks for {name}"))?;
                // Keep each mask paired with its own plant, including when
                // the inspector filters the stand to one age or species.
                let albedo = plants.get(crowns.len()).and_then(CookedPlant::proxy).map(|proxy| {
                    let [r, g, b, _] = env.vegetation().forest.measured(&[proxy]).needles;
                    Vec3::new(r, g, b)
                });
                crowns.push((mask, albedo));
                let sphere = strips.sphere;
                let near = ClusterMesh::build_fixed(&parts, sphere);
                let cards = scene.add_mesh(&near);
                scene.register_tree_wind(cards);
                let auto = scene.add_mesh(&attach(near, std::slice::from_ref(&strips), |_| true));
                scene.register_tree_wind(auto);
                parts.retain(|p| scene.materials[p.material as usize].flags & THIN_FOLIAGE == 0);
                let bare = scene.add_mesh(&ClusterMesh::build_fixed(&parts, sphere));
                let strips = scene.add_mesh(&strips);
                let rect = scene.add_mesh(&rect);
                // These cuts have no animated blades, but retain root sway
                // and take part in the same far-sun cache as full trees.
                scene.tree_wind_meshes.extend([strips, rect, bare]);
                // The low profile uses cards for its closest inspection cut.
                // Desktop mode routes both of the first choices to GPU roots.
                models.push([
                    auto,
                    if low { cards } else { auto },
                    strips,
                    rect,
                    cards,
                    bare,
                ]);
            }
        }
        // Every intersected cell fits in the disc plus one cell diagonal.
        let cells = POPULATION_RADIUS / forest_field::CELL + std::f32::consts::SQRT_2;
        let capacity = (std::f32::consts::PI * cells * cells).ceil() as usize;
        let grove = Self::grove(seed, env.biome.terrain);
        let capacity = capacity + grove.len() + 3;
        let mut forest_styles = Vec::new();
        let poses = if low {
            0
        } else {
            let forest = env.vegetation().forest;
            for species in 0..=4 {
                for age in 0..=3 {
                    let proxies: Vec<_> = plants
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| {
                            (species == 0 || i / woodland::VARIANTS + 1 == species)
                                && (age == 0 || i % woodland::VARIANTS / 2 + 1 == age)
                        })
                        .filter_map(|(_, p)| p.proxy())
                        .collect();
                    // The proxy measures opaque area straight down. Open
                    // tips widen the silhouette when viewed from the side.
                    let mut style = forest.measured(&proxies);
                    let width = 1.25;
                    style.crown[0] *= width;
                    style.crown[1] *= width * width;
                    forest_styles.push(style);
                }
            }
            render::foliage_runtime::plant_population(
                scene,
                &plants,
                &[],
                capacity,
                branch_slots,
                super::vegetation_quality_policy(),
            )?;
            branch_slots as usize
        };
        // Reserve the mask references before the renderer uploads scene tables.
        procedural_terrain::forest_projections_with_albedo(scene, ground, crowns.as_slice().try_into()
            .map_err(|_| "Expected six forms of each of four woodland species")?);
        let trees = TreeSlots::new(scene, capacity);
        let strip_handover = procedural_terrain::StripHandover::new(scene, ground);
        Ok(Self {
            stones: stones::Meshes::load(scene, ground),
            low,
            forest_styles,
            crowns,
            strip_handover,
            roots: Vec::new(),
            understory: understory::Understory::load(scene)?,
            grass: grass::Grass::load(
                scene,
                seed,
                env.biome.terrain,
                centre,
                env.vegetation().meadow_dry_season,
            )?,
            models,
            poses,
            trees,
            seed,
            env,
            ground,
            centre,
            grove,
            sites: Self::populate(seed, env.biome.terrain, centre),
            state: None,
            pending: None,
        })
    }

    pub(super) fn reserve_projections(&mut self, scene: &mut Scene) -> Option<procedural_terrain::RecipeSites> {
        if self.low { return None; }
        let style = terrain_field::Style { forest_slopes: SLOPES, ..self.env.biome.terrain };
        Some(self.strip_handover.reserve_root_grids(
            scene, self.centre, self.seed, style, GROVE_CELL, DEFAULT_RANGE, &self.grove,
        ))
    }

    // Sample the next disc off the frame thread. While in flight the
    // renderer keeps the complete previous population until the swap.
    fn stream(&mut self, centre: Vec2) -> Result<bool, String> {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok((at, sites)) => {
                    self.centre = at;
                    self.sites = sites;
                    self.pending = None;
                    return Ok(true);
                }
                Err(TryRecvError::Disconnected) => return Err("Tree placement stopped".into()),
                Err(TryRecvError::Empty) => return Ok(false),
            }
        }
        if centre.distance_squared(self.centre) > STREAM_STEP * STREAM_STEP {
            let (tx, rx) = channel();
            let (seed, style) = (self.seed, self.env.biome.terrain);
            super::background(move || {
                let _ = tx.send((centre, Self::populate(seed, style, centre)));
            });
            self.pending = Some(rx);
        }
        Ok(false)
    }

    // Retain the arboretum's planted trees in the gaps of the natural
    // forest. The grove is fixed to the world, not a disc following the
    // pilot. Its edge thins tree by tree into the wider landscape.
    fn grove(seed: u32, mut style: terrain_field::Style) -> Vec<placement::Instance> {
        style.forest_slopes = SLOPES;
        let land = placement::TerrainWorld {
            seed,
            style: &style,
            constraints: None,
        };
        let mut planted = placement::tree_rule(1.);
        planted.cell = GROVE_CELL;
        let mut natural = placement::check_tree_footing(placement::tree_rule(1.));
        natural.id = placement::TREE | (1 << 8);
        planted.avoid.push((natural.id, 3.5));
        planted.density = Box::new(|s| {
            let p = s.ground.pos;
            if s.ground.water > 0.01
                || s.ground.up < 0.72
                || p.x.powi(2) + (p.z - p.z.clamp(0., 20.)).powi(2) < 90.
            {
                return 0.;
            }
            (0.62 + 0.38 * s.field("forest"))
                * forest_field::handover(Vec2::new(p.x, p.z).length(), 800., DEFAULT_RANGE)
        });
        let mut grove = placement::place(&[natural, placement::check_tree_footing(planted)], &land, Vec2::ZERO, DEFAULT_RANGE);
        grove.retain(|t| t.rule == placement::TREE);
        for t in &mut grove {
            t.variant = (site_hash(t.id) >> 8) % 100;
        }
        grove
    }

    fn populate(seed: u32, style: terrain_field::Style, centre: Vec2) -> Vec<placement::Instance> {
        let mut style = style;
        style.forest_slopes = SLOPES;
        let land = placement::TerrainWorld {
            seed,
            style: &style,
            constraints: None,
        };
        let mut rule = placement::check_tree_footing(placement::tree_rule(1.));
        let shape = rule.shape;
        rule.shape = Box::new(move |s| {
            // Cache the density threshold of this exact tree. The F12 slider
            // now selects the same sites as tree_rule(density) without a cook.
            let mut item = shape(s);
            item.variant = (100. * s.cell.hash(3) / s.field("forest")).floor() as u32;
            item
        });
        let mut sites = placement::place(&[rule], &land, centre, POPULATION_RADIUS);
        // Keep the approach to the reference tree clear.
        sites.retain(|t| t.pos.x.powi(2) + (t.pos.z - t.pos.z.clamp(0., 20.)).powi(2) >= 90.);
        sites
    }

    fn update_ground(&self, scene: &mut Scene, state: Selection, eye: Vec2) {
        let mut env = self.env;
        let winter = state.winter as f32 / 100.;
        env.season = render::biome::Season(0.3 + winter * 0.5);
        let mut palette = env.vegetation();
        palette.ground.snow[3] = winter;
        procedural_terrain::vegetation_style(scene, self.ground, &palette);
        let range = state.range as f32;
        let mut forest = if self.low {
            let mut style = palette.forest;
            let scale = [0.66, 0.23, 0.65, 1.1][state.age];
            style.far[3] *= scale;
            style.crown[0] *= scale;
            style.crown[1] *= scale * scale;
            style
        } else {
            self.forest_styles[state.species * 4 + state.age]
        };
        forest.far[..3].copy_from_slice(&forest.needles[..3]);
        let density = if state.layout == 0 {
            state.density as f32 / 100.
        } else {
            0.
        };
        let forms = std::array::from_fn(|i| {
            let species = state.species.checked_sub(1).unwrap_or(i / woodland::VARIANTS);
            let age = state.age.checked_sub(1).unwrap_or(i % woodland::VARIANTS / 2);
            self.crowns[species * woodland::VARIANTS + age * 2 + i % 2]
        });
        procedural_terrain::forest_projections_with_albedo(scene, self.ground, &forms);
        self.strip_handover.enable(scene, state.live_strips());
        let origin = if state.live_strips() || state.live_gpu(self.low) {
            eye
        } else {
            self.centre
        };
        procedural_terrain::far_forest_handover(
            scene,
            self.ground,
            origin.to_array(),
            range * HANDOVER,
            range,
            density,
            &forest,
        );
        if state.live_gpu(self.low) {
            self.strip_handover.pair_voxels(scene);
        }
        procedural_terrain::far_forest_site(scene, self.ground, &terrain_field::Style { forest_slopes: SLOPES, ..self.env.biome.terrain });
    }

    fn bind(&mut self, scene: &mut Scene, state: Selection) -> Result<(), String> {
        let changed = self.state != Some(state);
        self.roots.clear();
        let mut plant = |id: u64, s: Selection, hash: u32, pos: Vec3, scale: f32, yaw: f32| {
            let (form, lod) = s.model(hash);
            if !self.low && lod <= 1 {
                self.roots.push(WorldRoot {
                    id,
                    placement: RootPlacement {
                        pos,
                        scale,
                        yaw,
                        up: Vec3::Y,
                        variant: form,
                    },
                });
            } else {
                self.trees
                    .plant(scene, id, self.models[form][lod], changed, || {
                        Affine3A::from_scale_rotation_translation(
                            Vec3::splat(scale),
                            Quat::from_rotation_y(yaw),
                            pos,
                        )
                    });
            }
        };
        let row = state.layout == 2;
        if state.layout != 0 || state.keep(Vec3::ZERO, REFERENCE, self.centre, self.low) {
            for i in if row { -1..=1 } else { 0..=0 } {
                let x = i as f32 * if i > 0 { 16. } else { 9. };
                let pos = Vec3::new(
                    x,
                    terrain_field::height(x, 0., self.seed, &self.env.biome.terrain) - 0.07,
                    0.,
                );
                let age = if row { (i + 2) as usize } else { state.age };
                plant(
                    (i + 1) as u64,
                    Selection { age, ..state },
                    REFERENCE,
                    pos,
                    1.,
                    0.,
                );
            }
        }
        if state.layout == 0 {
            for (id, t) in self
                .sites
                .iter()
                .map(|t| (t.id, t))
                .chain(self.grove.iter().map(|t| (t.id | GROVE_BIT, t)))
            {
                let hash = site_hash(t.id);
                if t.variant >= state.density || !state.keep(t.pos, hash, self.centre, self.low) {
                    continue;
                }
                plant(id, state, hash, t.pos, t.scale.y, t.yaw);
            }
        }
        self.trees.finish(scene)?;
        self.state = Some(state);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{DEFAULT_STYLE, World};
    use super::*;
    use app::Game;

    fn demo(seed: u32, style: usize) -> Fly {
        let world = World {
            arboretum: true,
            trees: false,
            ..World::default()
        };
        let mut fly = Fly::unbuilt(seed, style, world);
        fly.inspector = Some(Inspector::new(0.4));
        fly
    }

    #[test]
    fn water_shortcuts_leave_other_worlds_untouched() {
        for (seed, style) in [(114, DEFAULT_STYLE), (115, 2)] {
            let mut fly = demo(seed, style);
            for key in [7, 8] {
                assert_eq!(fly.editor_shortcut(key), None);
                assert!(!fly.function_key(key));
            }
            assert_eq!(fly.pos, Vec3::ZERO);
            assert_eq!((fly.seed, fly.style), (seed, style));
            assert!(fly.building.is_none());
        }
    }

    #[test]
    fn water_shortcuts_frame_a_flowing_river_and_a_still_lake() {
        let mut fly = demo(115, DEFAULT_STYLE);
        assert!(!fly.function_key(4));
        for (key, name) in [(7, "Rivier"), (8, "Meer")] {
            assert_eq!(fly.editor_shortcut(key), Some((name, false)));
            fly.turn = (0.25, 0.1);
            fly.inspector.as_mut().unwrap().panel.set_value(FOLLOW, 1.);
            assert!(fly.function_key(key));
            assert_eq!(fly.prev, fly.pos);
            assert_eq!(fly.turn, (0., 0.));
            assert!(fly.hug.is_none());
            // March the centre ray to the first terrain surface.
            let style = fly.style();
            let hit = (1..=600)
                .find_map(|i| {
                    let p = fly.pos + fly.forward() * (i as f32 * 0.25);
                    let s = terrain_field::eval(p.x, p.z, 0.02, fly.seed, &style);
                    (p.y <= s.pos.y).then_some(s)
                })
                .expect("water in the centre of the frame");
            assert!(hit.water > 0.1, "{name}");
            assert_eq!(hit.current.length() > 0., key == 7, "{name}");
        }
    }

    #[test]
    fn growth_reuses_each_seed_and_detail_changes_only_the_cut() {
        for species in 1..=4 {
            for hash in [0, 16, REFERENCE, u32::MAX] {
                for age in 1..=3 {
                    let s = Selection {
                        species,
                        age,
                        ..Default::default()
                    };
                    let (form, _) = s.model(hash);
                    assert_eq!(form / 6, species - 1);
                    assert_eq!(form % 6 / 2, age - 1);
                    assert_eq!(form % 2, (hash as usize >> 4) & 1);
                    for lod in 0..LODS.len() {
                        assert_eq!(Selection { lod, ..s }.model(hash), (form, lod));
                        let winter = Selection {
                            winter: 100,
                            lod,
                            ..s
                        };
                        assert_eq!(
                            winter.model(hash),
                            (form, if species <= 2 { BARE } else { lod })
                        );
                    }
                }
            }
        }
        let mixed = Selection::default();
        assert_eq!(mixed.model(REFERENCE), (8, 0));
    }

    #[test]
    fn feedback_restores_the_panel_and_keeps_a_comparison_camera() {
        let mut t = Inspector::new(0.4);
        for (i, c) in CONTROLS.iter().enumerate() {
            t.panel.set_value(i, c.max);
        }
        t.detail_labels(2);
        let mut state = serde_json::json!({"pos":[10.,7.,6.]});
        t.describe(&mut state);
        let mut replay = Inspector::new(0.);
        replay.restore(&state);
        assert_eq!(replay.panel.snapshot(), t.panel.snapshot());
        assert_eq!(replay.layout, 2);
        assert_eq!(replay.winter(), 1.);
    }

    #[test]
    fn valley_keeps_real_silhouettes_beyond_the_old_cutoff() {
        let centre = Vec2::new(228.39, -81.47);
        let b = band(centre);
        let mut inner = 0;
        let mut overlap = 0;
        for t in Stand::populate(115, terrain_field::Style::swiss(), centre) {
            if t.variant >= 62 {
                continue;
            }
            let d = Vec2::new(t.pos.x, t.pos.z).distance(centre);
            let kept = forest_field::handover_keep(t.pos, centre, b.start, b.end);
            if d > 240. && d < b.start {
                assert!(kept);
                inner += 1;
            } else if d >= b.start && kept {
                assert!(d < b.end);
                overlap += 1;
            }
        }
        assert!(inner > 1000 && overlap > 100);
    }

    #[test]
    fn closeup_keeps_the_original_grown_spruce() {
        let grove = Stand::grove(115, terrain_field::Style::swiss());
        let target = Vec3::new(640.4284, 64.71627, 402.0781);
        let tree = grove
            .iter()
            .find(|t| t.pos.distance(target) < 0.02)
            .unwrap();
        assert!(tree.variant < 62);
        assert_eq!(Selection::default().model(site_hash(tree.id)), (17, 0));
    }

    #[test]
    fn stream_swap_preserves_motion_for_retained_trees_even_in_a_full_pool() {
        let mut scene = Scene::default();
        let m = scene.add_material(render::scene::Material {
            tint: [1.; 3],
            layer: -1,
            roughness: 1.,
            flags: 0,
            scale: 1.,
            metal: 0.,
        });
        let mesh = scene.add_mesh(&render::primitives::cube(m).mesh());
        let mut trees = TreeSlots::new(&mut scene, 3);
        for id in [1, 2, 3] {
            trees.plant(&mut scene, id, mesh, true, || Affine3A::IDENTITY);
        }
        trees.finish(&mut scene).unwrap();
        let slot = |trees: &TreeSlots, id| trees.owners[&id].0;
        let before = [1, 2, 3].map(|id| slot(&trees, id));
        trees.plant(&mut scene, 4, mesh, false, || Affine3A::IDENTITY);
        for id in [3, 1] {
            trees.plant(&mut scene, id, mesh, false, || {
                panic!("rebound a retained tree")
            });
        }
        trees.finish(&mut scene).unwrap();
        assert_eq!([1, 4, 3].map(|id| slot(&trees, id)), before);
        trees.finish(&mut scene).unwrap();
        assert!(trees.pool.is_empty());
    }

    #[test]
    fn strip_stream_swap_keeps_every_tree_visible_from_the_valley() {
        let start = Vec2::new(2319.6594, -1097.7727);
        let next = start + Vec2::X * (STREAM_STEP + 1.);
        let state = Selection {
            lod: STRIPS,
            density: 62,
            range: DEFAULT_RANGE as u32,
            ..Default::default()
        };
        let mut overlap = 0;
        let mut stepped = 0;
        for t in Stand::populate(115, terrain_field::Style::swiss(), start) {
            let at = Vec2::new(t.pos.x, t.pos.z);
            let d = next.distance(at);
            if t.variant >= state.density || d >= DEFAULT_RANGE {
                continue;
            }
            let hash = site_hash(t.id);
            assert!(state.keep(t.pos, hash, start, true) && state.keep(t.pos, hash, next, true));
            let old =
                |c| forest_field::handover_keep(t.pos, c, HANDOVER * DEFAULT_RANGE, DEFAULT_RANGE);
            if d > HANDOVER * DEFAULT_RANGE {
                overlap += 1;
                stepped += usize::from(old(start) != old(next));
            }
        }
        eprintln!(
            "valley overlap {overlap}, whole trees switching with a stepped centre {stepped}"
        );
        assert!(overlap > 100 && stepped > 0);
        let max = Selection {
            range: MAX_RANGE as u32,
            ..state
        };
        let edge = Vec3::X * (MAX_RANGE + STREAM_MARGIN);
        assert!(max.keep(edge, 0, Vec2::ZERO, true));
        assert!(!max.keep(edge + Vec3::X, 0, Vec2::ZERO, true));
        for s in [
            Selection { lod: 0, ..state },
            Selection {
                winter: 100,
                ..state
            },
        ] {
            let at = Vec3::X * DEFAULT_RANGE;
            assert!(!s.keep(at, 0, Vec2::ZERO, true));
            assert_eq!(s.keep(at, 0, Vec2::ZERO, false), s.lod == 0);
        }
    }

    #[test]
    fn gpu_valley_flight_has_no_whole_tree_switch_at_a_stream_swap() {
        let start = Vec2::new(1420.5067, 2086.7756);
        let forward = Vec2::new(0.68130, 0.59415).normalize();
        let next = start + forward * (STREAM_STEP + 1.);
        let state = Selection {
            density: 62,
            range: DEFAULT_RANGE as u32,
            ..Default::default()
        };
        let mut overlap = 0;
        let mut switched = 0;
        let mut old_switches = 0;
        for t in Stand::populate(115, terrain_field::Style::swiss(), start) {
            let at = Vec2::new(t.pos.x, t.pos.z);
            let d = next.distance(at);
            if t.variant >= state.density || d >= DEFAULT_RANGE || d <= HANDOVER * DEFAULT_RANGE {
                continue;
            }
            overlap += 1;
            let hash = site_hash(t.id);
            let keep = |c| state.keep(t.pos, hash, c, false);
            switched += usize::from(keep(start) != keep(next));
            assert!(keep(start) && keep(next));
            let old = |c| forest_field::handover_keep(t.pos, c, HANDOVER * DEFAULT_RANGE, DEFAULT_RANGE);
            old_switches += usize::from(old(start) != old(next));
        }
        eprintln!("33 m swap: {overlap} band roots, {old_switches} hash changes, {switched} GPU changes");
        assert!(overlap > 100 && old_switches > 0);
        assert_eq!(switched, 0);
    }

    #[test]
    fn streaming_keeps_the_same_planting_in_the_overlap() {
        let sites = |x| {
            Stand::populate(115, terrain_field::Style::swiss(), Vec2::new(x, 0.))
                .into_iter()
                .filter(|s| Vec2::new(s.pos.x, s.pos.z).length() < 150.)
                .collect::<Vec<_>>()
        };
        let origin = sites(0.);
        assert!(!origin.is_empty());
        assert_eq!(origin, sites(55.));
    }
}
