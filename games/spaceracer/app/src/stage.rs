//! Source-based stage composition. Luau owns placement; Rust handles shared
//! geometry, spatial clearance, instancing and per-frame analytic transforms.
use super::{
    stage_mesh, stage_terrain,
    visuals::{material, quad, surface},
};
use assets::woodland;
use render::slowly::pause;
use glam::{Affine3A, Mat3, Quat, Vec3};
use render::{
    Scene,
    cluster::{ClusterMesh, Part},
    headlights::LocalLight,
    primitives::Primitive,
    scene::{EMISSIVE, Material},
    slots::{SlotId, Slots},
};
use script::{
    Host, Limits,
    mlua::{self, LuaSerdeExt},
};
use spaceracer::{
    environment::{Landscape, Obstacle},
    race::Race,
    track::Node,
};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex},
};
#[derive(Clone)]
struct Request {
    mesh: String,
    mat: String,
    xf: Affine3A,
    solid: bool,
    motion: Option<(String, f32, f32, f32)>,
}
#[derive(Clone, Copy)]
struct Bounds {
    lo: Vec3,
    hi: Vec3,
}
// Shared planting probes from the rendered geometry, including overhanging bulbs
// and broad leaves. Evaluated only during generation, never during a frame.
struct PlantShape {
    bounds: Bounds,
    probes: Vec<Vec3>,
}
#[derive(Clone, Copy, serde::Deserialize)]
struct PlantClearance {
    root_band: f32,
    max_slope_degrees: f32,
    clearance: f32,
    road_margin: f32,
}
impl PlantClearance {
    fn valid(self) -> bool {
        (0.0..=0.1).contains(&self.root_band)
            && (0.0..=80.).contains(&self.max_slope_degrees)
            && (0.0..=5.).contains(&self.clearance)
            && (0.0..=100.).contains(&self.road_margin)
    }
}
impl PlantShape {
    fn new(name: &str) -> Self {
        let mut scratch = Scene::default();
        let mut probes = Vec::new();
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for part in stage_mesh::geometry(&mut scratch, name, 0) {
            for v in &part.vertices {
                let p = Vec3::from(v.pos);
                lo = lo.min(p);
                hi = hi.max(p);
            }
            for triangle in part.indices.chunks_exact(3) {
                let a = Vec3::from(part.vertices[triangle[0] as usize].pos);
                let b = Vec3::from(part.vertices[triangle[1] as usize].pos);
                let c = Vec3::from(part.vertices[triangle[2] as usize].pos);
                let steps = (a.distance(b).max(b.distance(c)).max(c.distance(a)) / 0.035)
                    .ceil()
                    .max(1.) as usize;
                for i in 0..=steps {
                    for j in 0..=steps - i {
                        probes.push(
                            a + (b - a) * (i as f32 / steps as f32)
                                + (c - a) * (j as f32 / steps as f32),
                        );
                    }
                }
            }
        }
        Self {
            bounds: Bounds { lo, hi },
            probes,
        }
    }
    fn clears_ground(
        &self,
        terrain: &Landscape,
        transform: Affine3A,
        rules: PlantClearance,
    ) -> bool {
        let root = transform.translation;
        // Do not plant upright stalks into a cliff face. The small buried root
        // band anchors them naturally; the rest of the geometry must be exposed.
        if terrain.normal(root.x, root.z).y < rules.max_slope_degrees.to_radians().cos() {
            return false;
        }
        self.probes
            .iter()
            .filter(|p| p.y > rules.root_band)
            .all(|&p| {
                let p = transform.transform_point3(p);
                p.y > terrain.height(p.x, p.z) + rules.clearance
            })
    }
}
impl Bounds {
    fn center(c: Vec3, h: Vec3) -> Self {
        Self {
            lo: c - h,
            hi: c + h,
        }
    }
    fn intersects(self, b: Self) -> bool {
        self.lo.cmple(b.hi).all() && self.hi.cmpge(b.lo).all()
    }
    fn transformed(self, xf: Affine3A) -> Self {
        let center = xf.transform_point3((self.lo + self.hi) * 0.5);
        let h = Mat3::from(xf.matrix3).abs() * ((self.hi - self.lo) * 0.5);
        Self::center(center, h)
    }
}
#[derive(Clone)]
struct Animated {
    mesh: usize,
    slot: SlotId,
    xf: Affine3A,
    kind: String,
    phase: f32,
    speed: f32,
    length: f32,
}
struct Walker {
    center: Vec3,
    size: f32,
    phase: f32,
    parts: Vec<(usize, SlotId)>,
}
pub struct Stage {
    pub landscape: Arc<Landscape>,
    /// Height of the forest lake's surface (none in other worlds).
    pub lake: Option<f32>,
    pub obstacles: Vec<Obstacle>,
    pub lamps: Vec<LocalLight>,
    dynamic: Vec<(usize, Request)>,
    animated: Vec<Animated>,
    walkers: Vec<Walker>,
    walker_data: Vec<(Vec3, f32, f32)>,
    walker_meshes: [usize; 3],
    pub counts: HashMap<String, usize>,
    octopuses: Vec<super::ocean_life::Octopus>,
    /// Spectators in the grandstands (rules/stages.luau `spectator`): Warp
    /// Humans posed and drawn on the GPU (render::crowd), none on the
    /// minimum renderer.
    crowd: Option<render::crowd::Crowd>,
    /// Spectators a crash or blast killed burst into pieces: Growing Guns'
    /// stadium gore (render::crowd_gibs) on a GPU debris pool. Only with a
    /// crowd (high graphics).
    gore: Option<(render::crowd_gibs::GibMeshes, render::debris::Debris)>,
    /// What the forest's grown trees are (`grown_forest`), for state dumps.
    pub tree_report: Option<serde_json::Value>,
    time: f32,
    /// 0..1, how hard the grandstands cheer (Visuals sets it from the race).
    pub excitement: f32,
    /// Elite viewing spots (rules/stages.luau `viewing_spot`): centre and the
    /// road point beside it, for the `spot-view` review camera.
    pub spots: Vec<(Vec3, Vec3)>,
}
/// The grandstands seat at most this many Warp Humans (Growing Guns' bowl
/// holds 15,000).
pub const SPECTATOR_MAX: usize = 30_000;
fn vec(v: mlua::Vector) -> Vec3 {
    Vec3::new(v.x(), v.y(), v.z())
}
fn lv(v: Vec3) -> mlua::Vector {
    mlua::Vector::new(v.x, v.y, v.z)
}
/// Metres kept free between a tree's crown and the road's padded bounds.
const TREE_ROAD_GAP: f32 = 30.;
/// Species order in rules/stages.luau, each with its own set of light-grown forms.
const TREE_MODELS: [&str; 4] = ["spruce-a", "birch-a", "pine-a", "broadleaf-a"];

struct TreeForm {
    mesh: usize,
    to_unit: Affine3A,
    bounds: Bounds,
}

fn tree_forms(scene: &mut Scene, root: &Path) -> Result<Vec<TreeForm>, String> {
    let tier = if crate::phone() { "-low" } else { "" };
    let mut forms = Vec::with_capacity(TREE_MODELS.len() * woodland::VARIANTS);
    let first_material = scene.materials.len();
    for name in TREE_MODELS {
        let path = root.join(format!("trees/{name}{tier}.glb"));
        let trees = woodland::read(scene, &path)?;
        let terminals = woodland::terminal_lods(scene, &trees, app::graphics::tree_impostors());
        for (prims, terminal) in trees.into_iter().zip(terminals) {
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = Vec3::splat(f32::NEG_INFINITY);
            for v in prims.iter().flat_map(|p| &p.vertices) {
                let pos = Vec3::from(v.pos);
                lo = lo.min(pos);
                hi = hi.max(pos);
            }
            if !hi.y.is_finite() || hi.y <= 0.0 {
                return Err(format!("{}: no tree geometry above the root", path.display()));
            }
            let parts: Vec<_> = prims.iter().map(|p| Part {
                vertices: &p.vertices,
                indices: &p.indices,
                material: p.material,
            }).collect();
            let mut mesh = ClusterMesh::build(&parts);
            if let Some(last) = terminal {
                mesh = render::tree_impostor::attach(mesh, &[last], |_| true);
            }
            // The authored root stays under the platform, even for lopsided crowns.
            forms.push(TreeForm {
                mesh: scene.add_mesh(&mesh),
                to_unit: Affine3A::from_scale(Vec3::splat(1.0 / hi.y)),
                bounds: Bounds { lo, hi },
            });
        }
    }
    // Bark plates are sized in metres for trees of some 25 m. These stand
    // 80 to 650 m tall: scale their plates along, or a trunk is a blank wall.
    for m in &mut scene.materials[first_material..] {
        if m.layer == render::scene::BARK_LAYER { m.scale *= 28.; }
    }
    Ok(forms)
}

/// The tallest trees emerge above the canopy. The outer two rows of the
/// 125 m grid also face open sky. Only use XZ and height, shared by the
/// clearance probe and the final, slightly buried root.
fn tree_form_index(species: usize, placement: Affine3A) -> usize {
    let p = placement.translation;
    let height = placement.matrix3.y_axis.length();
    let canopy = (height - 190.0) / (650.0 - 190.0);
    let edge = (p.x.abs().max(p.z.abs()) - 2250.0) / 250.0;
    let exposure = canopy.max(edge).clamp(0.0, 1.0);
    species * woodland::VARIANTS + woodland::variant(p.x, p.z, exposure)
}

/// The grown trees (render::plant_growth, as terrain_fly's swiss forest and
/// Luau games' plants.grow) that stand in for "tree0".."tree3": the
/// conifers become Norway spruce, the birches Jeffrey pine, two ages each.
fn grown_variants() -> [(render::plant_growth::Species, u32, u64); 4] {
    use render::plant_growth::Species;
    [(Species::norway_spruce(), 55, 1), (Species::jeffrey_pine(), 48, 1), (Species::norway_spruce(), 36, 2), (Species::jeffrey_pine(), 28, 2)]
}
/// GPU forest branch slots (Luau games' plants use the same).
const TREE_BRANCH_SLOTS: u32 = 32768;
/// SPACERACER_GROWN_TREES=1 grows the forest on Warp's GPU forest instead of
/// the card trees. Its budgets are tuned for 10-15 m trees: scaled to 80-650 m
/// they run out and fall back to coarse voxel balls (4 December), so the card
/// trees are the default.
fn live_trees() -> bool {
    !super::visuals::minimum() && !crate::phone() && !cfg!(any(target_os = "android", target_arch = "wasm32"))
        && std::env::var("SPACERACER_GROWN_TREES").is_ok_and(|v| v == "1")
}

fn xf(p: mlua::Vector, s: mlua::Vector, r: mlua::Vector) -> Affine3A {
    let r = vec(r);
    Affine3A::from_scale_rotation_translation(
        vec(s),
        Quat::from_euler(glam::EulerRot::YXZ, r.y, r.x, r.z),
        vec(p),
    )
}
fn link(a: Vec3, b: Vec3, width: f32) -> Affine3A {
    Affine3A::from_scale_rotation_translation(
        Vec3::new(width, a.distance(b), width),
        Quat::from_rotation_arc(Vec3::Y, (b - a).normalize_or_zero()),
        (a + b) * 0.5,
    )
}
fn node_table(lua: &mlua::Lua, n: &Node) -> mlua::Result<mlua::Table> {
    let t = lua.create_table()?;
    t.set("p", lv(n.geometry.p))?;
    t.set("r", lv(n.geometry.basis().x_axis))?;
    t.set("up", lv(n.geometry.basis().y_axis))?;
    t.set("w", n.geometry.width)?;
    t.set("f", lv(n.geometry.basis().z_axis))?;
    t.set("flight", n.air_gap || n.feature == "flight" || n.feature == "jump")?;
    Ok(t)
}
fn palette(hex: &str) -> [f32; 3] {
    let v = u32::from_str_radix(hex, 16).unwrap();
    [
        ((v >> 16) & 255) as f32 / 255.,
        ((v >> 8) & 255) as f32 / 255.,
        (v & 255) as f32 / 255.,
    ]
}
fn mat(scene: &mut Scene, name: &str, cache: &mut HashMap<String, u32>) -> u32 {
    if let Some(&m) = cache.get(name) {
        return m;
    }
    let night = 90.;
    let m = if let Some(n) = name.strip_prefix("facade") {
        let k = n.parse::<u64>().unwrap_or(0);
        let mut rng = gdcompat::Pcg::new(k * 129 + 31);
        surface(scene, 1, [rng.randf(), rng.randf(), rng.randf()], 0.55, 1.)
    } else if let Some(n) = name.strip_prefix("neon") {
        let k = n.parse::<usize>().unwrap_or(0) % 6;
        material(
            scene,
            palette(["b6d4f0", "f89466", "ecd378", "76d6c9", "bd82f2", "699ddd"][k]),
            0.5,
            42.,
        )
    } else if name.starts_with("traffic") {
        let k = name[7..].parse::<usize>().unwrap_or(0) % 6;
        material(
            scene,
            palette(["8996a1", "3d5268", "753b40", "ad9560", "ced3cc", "344641"][k]),
            0.45,
            0.,
        )
    } else if name.starts_with("fish") {
        material(
            scene,
            palette(
                ["bfc6cb", "bfa833", "b76833", "679cc7", "b57eaf"]
                    [name[4..].parse::<usize>().unwrap_or(0) % 5],
            ),
            0.5,
            0.,
        )
    } else {
        match name {
            "membrane" => surface(scene, 9, [0.1, 0.3, 0.26], 1., 1.),
            "linerRed" => material(scene, [0.98, 0.075, 0.016], 0.56, 0.),
            "linerBlue" => material(scene, [0.018, 0.31, 0.95], 0.56, 0.),
            "wood" => material(scene, palette("994b25"), 0.86, 0.),
            "honey" => material(scene, palette("ffae42"), 0.7, 1800.),
            "firefly" => material(scene, palette("dcff58"), 0.7, 6800.),
            // Falling water (surfaces.wgsl kind 30); scale is how white it is.
            "cascade" => surface(scene, 30, [0.10, 0.23, 0.25], 0.4, 0.35),
            "foam" => surface(scene, 30, [0.10, 0.23, 0.25], 0.4, 0.75),
            "dust" => material(scene, palette("d17e46"), 0.95, 0.),
            "ivory" => material(scene, palette("ffe2ac"), 0.85, 0.),
            "charge" => material(scene, palette("58fff4"), 0.6, 480.),
            "metal" => material(scene, [0.035, 0.05, 0.075], 0.55, 0.),
            // Grandstand composite shell, smoked glass and seat decks.
            // The shell is a white composite membrane: matte. At 0.3 its roofs
            // and podiums took traced reflections over much of the screen
            // (+0.8 ms shade, +0.2 ms sssr at 1440p on Mancave, 5 December).
            "shell" => material(scene, [0.78, 0.80, 0.84], 0.65, 0.),
            "glass" => material(scene, [0.02, 0.035, 0.05], 0.08, 0.),
            "deck" => material(scene, [0.10, 0.11, 0.13], 0.7, 0.),
            // Each world's venue in its own material, all rough enough to
            // stay out of traced reflections: graphite composite in the city,
            // glued-laminated timber in the forest, terracotta in the desert,
            // weathered sea-green alloy in the ocean, pale membrane in the cell.
            "shell_city" => material(scene, [0.15, 0.16, 0.19], 0.6, 0.),
            "shell_forest" => material(scene, [0.56, 0.38, 0.22], 0.72, 0.),
            "shell_desert" => material(scene, [0.70, 0.46, 0.31], 0.78, 0.),
            "shell_ocean" => material(scene, [0.30, 0.43, 0.44], 0.62, 0.),
            "shell_cell" => material(scene, [0.76, 0.71, 0.64], 0.66, 0.),
            "deck_city" => material(scene, [0.05, 0.055, 0.07], 0.7, 0.),
            "deck_forest" => material(scene, [0.17, 0.11, 0.07], 0.75, 0.),
            "deck_desert" => material(scene, [0.30, 0.21, 0.15], 0.8, 0.),
            "deck_ocean" => material(scene, [0.06, 0.09, 0.10], 0.7, 0.),
            "deck_cell" => material(scene, [0.22, 0.17, 0.19], 0.72, 0.),
            "checker" => material(scene, [0.9, 0.95, 1.], 0.4, 60.),
            "beacon" => material(scene, [1., 0.06, 0.025], 0.5, night),
            "fern" => material(scene, [0.075, 0.20, 0.035], 0.95, 0.),
            "moss" => surface(scene, 18, [0.12, 0.15, 0.095], 0.9, 1.),
            "bubble" => surface(scene, 22, [0.06, 0.22, 0.25], 0.12, 1.),
            "cactus" => material(scene, palette("6c8a4f"), 0.95, 0.),
            "sandstone" => surface(scene, 4, [0.55, 0.32, 0.15], 0.85, 1.),
            "reef" => surface(scene, 16, [0.16, 0.26, 0.23], 0.85, 1.),
            "kelp" => material(scene, [0.22, 0.26, 0.07], 0.95, 0.),
            "lantern" => material(scene, [0.20, 0.10, 0.24], 0.7, 0.),
            "fan" => material(scene, [0.65, 0.12, 0.22], 0.7, 0.),
            "sponge" => material(scene, [0.65, 0.24, 0.09], 0.8, 0.),
            "jelly" => surface(scene, 5, [0.18, 0.75, 0.92], 0.4, 140.),
            "jelly_rose" => surface(scene, 5, [0.96, 0.18, 0.46], 0.4, 160.),
            "silk_coral" => surface(scene, 24, [0.92, 0.045, 0.08], 0.75, 1.),
            "silk_blue" => surface(scene, 24, [0.025, 0.22, 0.67], 0.75, 1.),
            "manta" => material(scene, [0.10, 0.15, 0.2], 0.6, 0.),
            "tissue0" => surface(scene, 5, palette("d986a2"), 0.48, 1.),
            "tissue1" => surface(scene, 5, palette("d99766"), 0.48, 1.),
            "tissue2" => surface(scene, 5, palette("6cc5b4"), 0.48, 1.),
            "tissue3" => surface(scene, 5, palette("ad8ad1"), 0.48, 1.),
            "nucleus" => surface(scene, 5, palette("8d78ac"), 0.45, 2.),
            "fold" => surface(scene, 5, palette("ffd49a"), 0.5, 2.),
            "microtubule" => surface(scene, 5, palette("61afa8"), 0.5, 1.),
            _ => material(scene, [0.3, 0.4, 0.35], 0.7, 0.),
        }
    };
    if name == "membrane" {
        scene.materials[m as usize].flags |= render::scene::NO_AMBIENT_OCCLUSION;
    }
    cache.insert(name.into(), m);
    m
}
impl Stage {
    /// With pauses (`kern::slowly`).
    pub async fn build(scene: &mut Scene, race: &Race, root: &Path) -> Result<Self, String> {
        // Stable texture slots for the faithful facade and road-reflection shader.
        for name in [
            "office-facade.png",
            "corporate-posters.png",
            "city-billboards.png",
        ] {
            scene.add_texture(&root.join(format!("source/assets/{name}")))?;
            pause().await;
        }
        let landscape = stage_terrain::generate(race);
        let water = race
            .world
            .track
            .nodes
            .iter()
            .map(|n| n.geometry.p.y - 24.)
            .fold(f32::INFINITY, f32::min);
        let ground_mat = match race.biome.as_str() {
            "city" => surface(scene, 7, [0.025, 0.03, 0.04], 0.8, 1.),
            "forest" => surface(scene, 6, [0.13, 0.24, 0.075], 0.95, water),
            "desert" => surface(scene, 8, [0.55, 0.36, 0.18], 0.95, 1.),
            "ocean" => surface(scene, 15, [0.16, 0.29, 0.27], 0.9, 1.),
            _ => surface(scene, 6, [0.04, 0.1, 0.09], 0.8, 1.),
        };
        pause().await;
        let lake = if race.biome == "forest" { water } else { f32::NEG_INFINITY };
        stage_terrain::mesh(scene, &landscape, ground_mat, lake).await;
        if race.biome == "forest" {
            // Metres of water over the lake bed, 0..64 m, for the lake
            // surface (surfaces.wgsl kind 3, engine warp_water). The albedo
            // array is sRGB: encode so the shader samples depth / 64 linearly,
            // which also gives the shallows the finest steps.
            let depth = image::RgbaImage::from_fn(512, 512, |x, z| {
                let h = landscape.height(x as f32 / 511. * 7680. - 3840., z as f32 / 511. * 7680. - 3840.);
                let l = (water - h).clamp(0., 64.) / 64.;
                let e = if l <= 0.0031308 { 12.92 * l } else { 1.055 * l.powf(1. / 2.4) - 0.055 };
                let v = (e * 255.).round() as u8;
                image::Rgba([v, v, v, 255])
            });
            scene.add_image("spaceracer-lake-depth", depth);
            let m = surface(scene, 3, [0.005, 0.026, 0.03], 0.05, 1.);
            let mut p = Primitive { material: m, ..Default::default() };
            quad(
                &mut p,
                [
                    Vec3::new(-6000., water, -6000.),
                    Vec3::new(6000., water, -6000.),
                    Vec3::new(6000., water, 6000.),
                    Vec3::new(-6000., water, 6000.),
                ],
                [Vec3::Y; 4],
                [[0.; 2]; 4],
            );
            let mesh = scene.add_mesh(&p.mesh());
            let first = scene.instances.len();
            scene.add_instance(mesh, Affine3A::IDENTITY);
            // The water casts nothing. As a caster its 12 km stretched the
            // stage's sun map to 5 m texels, and shadow edges on the hills
            // broke into whole triangles.
            for i in &mut scene.instances[first..] { i.flags |= render::scene::NO_SHADOW; }
        }
        let trees = Arc::new(if race.biome == "forest" {
            tree_forms(scene, root)?
        } else {
            Vec::new()
        });
        pause().await;
        let nodes = Arc::new(race.world.track.nodes.clone());
        let road: Arc<Vec<Bounds>> = Arc::new(
            (0..nodes.len())
                .map(|i| {
                    let a = &nodes[i];
                    let b = &nodes[(i + 1) % nodes.len()];
                    let mut pad = Vec3::splat(a.geometry.width.max(b.geometry.width) as f32 + 24.);
                    let mut hi = a.geometry.p.max(b.geometry.p);
                    if a.air_gap || a.feature == "flight" || a.feature == "jump" {
                        pad += Vec3::splat(35.);
                        hi = hi.max(a.geometry.p + Vec3::Y * 140.);
                    }
                    Bounds {
                        lo: a.geometry.p.min(b.geometry.p) - pad,
                        hi: hi + pad,
                    }
                })
                .collect(),
        );
        let requests = Arc::new(Mutex::new(Vec::<Request>::new()));
        let plants: HashMap<_, _> = if race.biome == "ocean" {
            ["kelp", "lantern", "fan", "sponge"]
                .into_iter()
                .map(|name| (name.to_owned(), PlantShape::new(name)))
                .collect()
        } else {
            HashMap::new()
        };
        let occupied = Arc::new(Mutex::new(Vec::<Bounds>::new()));
        // Venue structures (grandstands, gantries) placed first: every later
        // clearance query keeps scenery out of them.
        let venue = Arc::new(Mutex::new(Vec::<Bounds>::new()));
        let spectators = Arc::new(Mutex::new(Vec::<(Vec3, f32, f32)>::new()));
        let spots = Arc::new(Mutex::new(Vec::<(Vec3, Vec3)>::new()));
        let track = Arc::new(race.world.track.clone());
        let lamps = Arc::new(Mutex::new(Vec::<LocalLight>::new()));
        let walkers = Arc::new(Mutex::new(Vec::<(Vec3, f32, f32)>::new()));
        let octopuses = Arc::new(Mutex::new(Vec::<super::ocean_life::Site>::new()));
        let mut host = Host::new(
            Limits {
                memory: 96 << 20,
                steps: 8_000_000,
            },
            |lua, api| {
                let rng = Arc::new(Mutex::new(gdcompat::Pcg::new(1)));
                let r = rng.clone();
                api.set(
                    "seed",
                    lua.create_function(move |_, s: u64| {
                        r.lock().unwrap().seed(s);
                        Ok(())
                    })?,
                )?;
                let r = rng.clone();
                api.set(
                    "random",
                    lua.create_function(move |_, ()| Ok(r.lock().unwrap().randf()))?,
                )?;
                api.set(
                    "integer",
                    lua.create_function(move |_, (a, b): (i32, i32)| {
                        Ok(rng.lock().unwrap().randi_range(a, b))
                    })?,
                )?;
                let r = road.clone();
                let v = venue.clone();
                api.set(
                    "clear",
                    lua.create_function(move |_, (p, h): (mlua::Vector, mlua::Vector)| {
                        let b = Bounds::center(vec(p), vec(h));
                        Ok(!r.iter().any(|x| x.intersects(b))
                            && !v.lock().unwrap().iter().any(|x| x.intersects(b)))
                    })?,
                )?;
                let r = road.clone();
                let o = occupied.clone();
                let v = venue.clone();
                api.set(
                    "free",
                    lua.create_function(move |_, (p, h): (mlua::Vector, mlua::Vector)| {
                        let b = Bounds::center(vec(p), vec(h));
                        Ok(!r.iter().any(|x| x.intersects(b))
                            && !o.lock().unwrap().iter().any(|x| x.intersects(b))
                            && !v.lock().unwrap().iter().any(|x| x.intersects(b)))
                    })?,
                )?;
                let v = venue.clone();
                api.set(
                    "venue",
                    lua.create_function(move |_, (p, h): (mlua::Vector, mlua::Vector)| {
                        v.lock().unwrap().push(Bounds::center(vec(p), vec(h)));
                        Ok(())
                    })?,
                )?;
                let sp = spots.clone();
                api.set(
                    "viewing_spot",
                    lua.create_function(move |_, (c, road): (mlua::Vector, mlua::Vector)| {
                        sp.lock().unwrap().push((vec(c), vec(road)));
                        Ok(())
                    })?,
                )?;
                let s = spectators.clone();
                api.set(
                    "spectator",
                    lua.create_function(move |_, (p, yaw, height): (mlua::Vector, f32, f32)| {
                        let mut list = s.lock().unwrap();
                        if !vec(p).is_finite() || !yaw.is_finite() || !(1.2..=2.2).contains(&height) {
                            return Err(mlua::Error::runtime("invalid spectator"));
                        }
                        // Over the cap the rest of the stand stays empty.
                        if list.len() < SPECTATOR_MAX {
                            list.push((vec(p), yaw, height));
                        }
                        Ok(())
                    })?,
                )?;
                let t = track.clone();
                api.set(
                    "at",
                    lua.create_function(move |lua, d: f64| node_table(lua, &t.sample(d)))?,
                )?;
                let o = occupied.clone();
                api.set(
                    "occupy",
                    lua.create_function(move |_, (p, h): (mlua::Vector, mlua::Vector)| {
                        o.lock().unwrap().push(Bounds::center(vec(p), vec(h)));
                        Ok(())
                    })?,
                )?;
                let n = nodes.clone();
                api.set(
                    "node",
                    lua.create_function(move |lua, i: usize| node_table(lua, &n[i % n.len()]))?,
                )?;
                let n = nodes.clone();
                api.set(
                    "sample",
                    lua.create_function(move |lua, u: f64| {
                        node_table(
                            lua,
                            &n[((u.rem_euclid(1.) * n.len() as f64) as usize) % n.len()],
                        )
                    })?,
                )?;
                let n = nodes.clone();
                api.set(
                    "nearest",
                    lua.create_function(move |lua, p: mlua::Vector| {
                        let p = vec(p);
                        let nearest = n
                            .iter()
                            .min_by(|a, b| {
                                let da = a.geometry.p - p;
                                let db = b.geometry.p - p;
                                (da.x * da.x + da.z * da.z).total_cmp(&(db.x * db.x + db.z * db.z))
                            })
                            .unwrap();
                        node_table(lua, nearest)
                    })?,
                )?;
                let t = landscape.clone();
                api.set(
                    "ground",
                    lua.create_function(move |_, (x, z): (f32, f32)| Ok(t.height(x, z)))?,
                )?;
                let r = road.clone();
                let tv = venue.clone();
                let forms = trees.clone();
                api.set(
                    "tree_clear",
                    lua.create_function(
                        move |_,
                              (model, p, s, rot): (
                            usize,
                            mlua::Vector,
                            mlua::Vector,
                            mlua::Vector,
                        )| {
                            let mut transform = xf(p, s, rot);
                            // Match the half-metre root burial in stages.luau.
                            transform.translation.y -= 0.5;
                            let Some(tree) = forms.get(tree_form_index(model, transform)) else {
                                return Ok(false);
                            };
                            let crown = tree.bounds.transformed(transform * tree.to_unit);
                            let crown = Bounds { lo: crown.lo - Vec3::new(TREE_ROAD_GAP, 0., TREE_ROAD_GAP),
                                hi: crown.hi + Vec3::new(TREE_ROAD_GAP, 0., TREE_ROAD_GAP) };
                            let trunk = Bounds::center(
                                Vec3::new(0., 0.3, 0.),
                                Vec3::new(0.025, 0.3, 0.025),
                            )
                            .transformed(transform);
                            let v = tv.lock().unwrap();
                            Ok(!r.iter().chain(v.iter()).any(|b| b.intersects(crown) || b.intersects(trunk)))
                        },
                    )?,
                )?;
                let r = road.clone();
                let mv = venue.clone();
                let terrain = landscape.clone();
                api.set(
                    "mesh_clear",
                    lua.create_function(
                        move |lua,
                              (name, p, s, rot, options): (
                            String,
                            mlua::Vector,
                            mlua::Vector,
                            mlua::Vector,
                            Option<mlua::Table>,
                        )| {
                            let transform = xf(p, s, rot);
                            if let Some(plant) = plants.get(&name) {
                                let rules: PlantClearance =
                                    lua.from_value(mlua::Value::Table(options.ok_or_else(
                                        || mlua::Error::runtime("plant clearance rules required"),
                                    )?))?;
                                if !rules.valid() {
                                    return Err(mlua::Error::runtime(
                                        "invalid plant clearance rules",
                                    ));
                                }
                                let mut bounds = plant.bounds.transformed(transform);
                                bounds.lo -= Vec3::splat(rules.road_margin);
                                bounds.hi += Vec3::splat(rules.road_margin);
                                return Ok(!r.iter().chain(mv.lock().unwrap().iter()).any(|b| b.intersects(bounds))
                                    && plant.clears_ground(&terrain, transform, rules));
                            }
                            let (c, h) = match name.as_str() {
                                "dna" => (Vec3::ZERO, Vec3::new(0.14, 0.52, 0.14)),
                                "protein" => (Vec3::ZERO, Vec3::new(0.45, 0.3, 0.45)),
                                "reticulum" => (Vec3::ZERO, Vec3::new(0.45, 0.17, 0.45)),
                                "arch" => (Vec3::new(0., 0.55, 0.), Vec3::new(0.6, 0.65, 0.1)),
                                "kelp" | "lantern" | "fan" | "sponge" => {
                                    (Vec3::new(0., 0.5, 0.), Vec3::new(0.3, 0.6, 0.3))
                                }
                                _ if name.starts_with("rock") => {
                                    (Vec3::new(0., 0.5, 0.), Vec3::new(0.4, 0.6, 0.4))
                                }
                                _ => (Vec3::ZERO, Vec3::splat(0.5)),
                            };
                            let mut b = Bounds::center(c, h).transformed(xf(p, s, rot));
                            b.lo -= Vec3::splat(8.);
                            b.hi += Vec3::splat(8.);
                            Ok(!r.iter().chain(mv.lock().unwrap().iter()).any(|x| x.intersects(b)))
                        },
                    )?,
                )?;
                let q = requests.clone();
                api.set(
                    "emit",
                    lua.create_function(
                        move |_,
                              (mesh, mat, p, s, r, solid): (
                            String,
                            String,
                            mlua::Vector,
                            mlua::Vector,
                            mlua::Vector,
                            bool,
                        )| {
                            if q.lock().unwrap().len() > 100_000 {
                                return Err(mlua::Error::runtime("stage instance budget"));
                            }
                            q.lock().unwrap().push(Request {
                                mesh,
                                mat,
                                xf: xf(p, s, r),
                                solid,
                                motion: None,
                            });
                            Ok(())
                        },
                    )?,
                )?;
                let q = requests.clone();
                api.set(
                    "moving",
                    lua.create_function(
                        move |_,
                              (mesh, mat, p, s, r, kind, phase, speed, length): (
                            String,
                            String,
                            mlua::Vector,
                            mlua::Vector,
                            mlua::Vector,
                            String,
                            f32,
                            f32,
                            f32,
                        )| {
                            q.lock().unwrap().push(Request {
                                mesh,
                                mat,
                                xf: xf(p, s, r),
                                solid: false,
                                motion: Some((kind, phase, speed, length)),
                            });
                            Ok(())
                        },
                    )?,
                )?;
                let q = requests.clone();
                api.set(
                    "beam",
                    lua.create_function(
                        move |_, (mat, a, b, width): (String, mlua::Vector, mlua::Vector, f32)| {
                            q.lock().unwrap().push(Request {
                                mesh: "rod".into(),
                                mat,
                                xf: link(vec(a), vec(b), width),
                                solid: true,
                                motion: None,
                            });
                            Ok(())
                        },
                    )?,
                )?;
                let q = requests.clone();
                api.set(
                    "pore",
                    lua.create_function(move |_, (p, n): (mlua::Vector, mlua::Vector)| {
                        q.lock().unwrap().push(Request {
                            mesh: "pore".into(),
                            mat: "tissue0".into(),
                            xf: Affine3A::from_scale_rotation_translation(
                                Vec3::splat(13.),
                                Quat::from_rotation_arc(Vec3::Y, vec(n)),
                                vec(p),
                            ),
                            solid: false,
                            motion: None,
                        });
                        Ok(())
                    })?,
                )?;
                let w = walkers.clone();
                api.set(
                    "walker",
                    lua.create_function(move |_, (p, size, phase): (mlua::Vector, f32, f32)| {
                        w.lock().unwrap().push((vec(p), size, phase));
                        Ok(())
                    })?,
                )?;
                let animals = octopuses.clone();
                api.set(
                    "octopus",
                    lua.create_function(
                        move |_, (p, size, yaw, phase): (mlua::Vector, f32, f32, f32)| {
                            let mut sites = animals.lock().unwrap();
                            if sites.len() >= 4
                                || !(16.0..=40.0).contains(&size)
                                || !vec(p).is_finite()
                                || !yaw.is_finite()
                                || !phase.is_finite()
                            {
                                return Err(mlua::Error::external("invalid octopus site"));
                            }
                            sites.push(super::ocean_life::Site {
                                position: vec(p),
                                size,
                                yaw,
                                phase,
                            });
                            Ok(())
                        },
                    )?,
                )?;
                let l = lamps.clone();
                api.set("lamp",lua.create_function(move|_,(p,color,power,range):(mlua::Vector,mlua::Vector,f32,f32)|{l.lock().unwrap().push(LocalLight{position:vec(p),direction:Vec3::Y,intensity_cd:vec(color)*power,range_m:range,inner_cos:1.,outer_cos:-1.,source_radius_m:1.,falloff:1.8});Ok(())})?)?;
                Ok(())
            },
        )?;
        let source = vfs::read_to_string(root.join("../rules/stages.luau"))
            .map_err(|e| e.to_string())?;
        host.add_source("stages.luau", &source)?;
        let function = host.modules()[0]
            .exports
            .as_ref()
            .unwrap()
            .get::<mlua::Function>("build")
            .map_err(|e| e.to_string())?;
        pause().await;
        let args = serde_json::json!({"seed":race.world.track.seed,"biome":race.biome,"nodes":nodes.len(),"water":water,"length":race.world.track.length,"venue":venue_on()});
        let built = match render::slowly::left() {
            None => host.run(0, "build", |lua| function.call::<()>(lua.to_value(&args)?)),
            Some(left) => {
                let call = host.run(0, "build", |lua| function.bind(lua.to_value(&args)?)).ok_or_else(|| host.drain_log().join("\n"))?;
                host.run_slowly(0, "build", &call, left, async || { pause().await; render::slowly::left().unwrap_or_default() }).await
            }
        };
        built.ok_or_else(|| host.drain_log().join("\n"))?;
        pause().await;
        let requests = std::mem::take(&mut *requests.lock().unwrap());
        let mut materials = HashMap::new();
        let mut liner_palette = None;
        let mut meshes = HashMap::<(String, String), (usize, Vec3, Vec3)>::new();
        let mut obstacles = Vec::new();
        let mut dynamic = Vec::new();
        let mut counts = HashMap::new();
        let mut posters = Vec::new();
        let mut buildings = Vec::new();
        let live = race.biome == "forest" && live_trees();
        let mut recipe_trees = Vec::new();
        for r in &requests {
            pause().await;
            *counts.entry(r.mesh.clone()).or_insert(0) += 1;
            let tree = r.mesh.strip_prefix("tree").map(|id| {
                &trees[tree_form_index(id.parse().unwrap_or(0), r.xf)]
            });
            let (mesh, lo, hi) = if let Some(tree) = tree {
                (
                    tree.mesh,
                    Vec3::new(-0.025, 0., -0.025),
                    Vec3::new(0.025, 0.5, 0.025),
                )
            } else {
                let key = (r.mesh.clone(), r.mat.clone());
                if let Some(v) = meshes.get(&key) {
                    *v
                } else {
                    let v = if let Some(n) = r.mesh.strip_prefix("poster") {
                        let tile = n.parse::<usize>().unwrap();
                        let (layer, u, v, w, h) = if tile < 6 {
                            (
                                1,
                                (tile % 3) as f32 / 3.,
                                (tile / 3) as f32 / 2.,
                                1. / 3.,
                                0.5,
                            )
                        } else {
                            (2, (tile - 6) as f32 / 4., 0., 0.25, 1.)
                        };
                        let m = scene.add_material(Material {
                            tint: [1.; 3],
                            layer,
                            roughness: 0.5,
                            metal: 0.,
                            flags: EMISSIVE,
                            scale: 145.,
                        });
                        let mut p = Primitive {
                            material: m,
                            ..Default::default()
                        };
                        quad(
                            &mut p,
                            [
                                Vec3::new(-0.5, -0.5, 0.),
                                Vec3::new(0.5, -0.5, 0.),
                                Vec3::new(0.5, 0.5, 0.),
                                Vec3::new(-0.5, 0.5, 0.),
                            ],
                            [Vec3::Z; 4],
                            [[u, v + h], [u + w, v + h], [u + w, v], [u, v]],
                        );
                        (
                            scene.add_mesh(&p.mesh()),
                            Vec3::new(-0.5, -0.5, -0.01),
                            Vec3::new(0.5, 0.5, 0.01),
                        )
                    } else {
                        let m = mat(scene, &r.mat, &mut materials);
                        if r.mesh == "observatory" {
                            let ids = ["deck", "glass", "charge", "honey", "metal"].map(|name| {
                                mat(scene, name, &mut materials)
                            });
                            let parts = stage_mesh::observatory::build_parts(scene, ids);
                            stage_mesh::upload_parts(scene, &r.mesh, &parts)
                        } else if r.mesh == "airship" {
                            let palette = liner_palette.get_or_insert_with(|| {
                                stage_mesh::airship::Palette::new(scene)
                            });
                            let parts = palette.build_parts(scene, m);
                            stage_mesh::upload_parts(scene, &r.mesh, &parts)
                        } else {
                            stage_mesh::build(scene, &r.mesh, m)
                        }
                    };
                    meshes.insert(key, v);
                    v
                }
            };
            if r.motion.is_some() {
                dynamic.push((mesh, r.clone()));
                continue;
            }
            if live && r.mesh.starts_with("tree") {
                // Luau scales a unit tree to its height and width; the
                // recipe tree takes the height, foot and turn.
                let (s, q, t) = r.xf.to_scale_rotation_translation();
                let variant = r.mesh[4..].parse::<usize>().unwrap_or(0) % 4;
                recipe_trees.push(render::foliage_runtime::RootPlacement { pos: t, yaw: q.to_euler(glam::EulerRot::YXZ).0,
                    scale: s.y, variant, up: Vec3::Y });
                if r.solid {
                    obstacles.push(Obstacle::oriented(lo,hi,r.xf));
                }
                continue;
            }
            let transform = tree.map_or(r.xf, |tree| r.xf * tree.to_unit);
            let first = scene.instances.len();
            scene.add_instance(mesh, transform);
            if r.mesh == "membrane" {
                for i in &mut scene.instances[first..] {
                    i.flags |= render::scene::NO_SHADOW;
                }
            }
            if r.solid {
                obstacles.push(Obstacle::oriented(lo,hi,r.xf));
            }
            if r.mesh.starts_with("poster") {
                posters.push(r.clone());
            }
            if r.mat.starts_with("facade") && r.mesh == "box" {
                let b = Bounds { lo, hi }.transformed(r.xf);
                buildings.push((b, scene.materials[materials[&r.mat] as usize].tint));
            }
        }
        let tree_report = if recipe_trees.is_empty() { None } else { Some(grown_forest(scene, recipe_trees)?) };
        if race.biome == "city" {
            reflection_data(scene, &posters, &buildings);
        } else {
            scene.aux = vec![0; 8];
        }
        // Source ambient illumination is independent of visible sky brightness.
        // An authored directional ambient cube, not a claim of baked bounce GI.
        if race.environment.ambient > 0. {
            use render::irradiance_volume::{Grid, Probe, pack};
            let grid = Grid {
                origin: Vec3::splat(-8192.),
                cell: 8192.,
                dims: [4, 4, 4],
            };
            scene.reserve_irradiance_volume(grid)?;
            let level = race.environment.ambient;
            let tint = if race.biome == "city" {
                Vec3::new(0.86, 0.92, 1.)
            } else {
                Vec3::new(0.80, 1., 0.91)
            };
            let probe = Probe {
                axes: [
                    tint * level * 0.7,
                    tint * level * 0.7,
                    tint * level,
                    tint * level * 0.22,
                    tint * level * 0.7,
                    tint * level * 0.7,
                ],
            };
            let words = pack(&grid, &vec![probe; grid.count()])?;
            let offset = scene.irradiance_volume.unwrap().0;
            scene.aux[offset..offset + words.len()].copy_from_slice(&words);
        }
        let mut walker_meshes = [0; 3];
        for (i, (shape, material_name)) in [
            ("sphere", "tissue0"),
            ("rod", "fold"),
            ("sphere", "tissue2"),
        ]
        .into_iter()
        .enumerate()
        {
            let m = mat(scene, material_name, &mut materials);
            walker_meshes[i] = stage_mesh::build(scene, shape, m).0;
        }
        println!(
            "stage {}: {} static/dynamic parts ({} solid), {} traffic/creatures, {} walkers",
            race.biome,
            requests.len(),
            obstacles.len(),
            dynamic.len(),
            walkers.lock().unwrap().len()
        );
        // The minimum renderer has no skinning: no octopuses there.
        let animals: Vec<_> = octopuses
            .lock()
            .unwrap()
            .iter()
            .filter(|_| !super::visuals::minimum())
            .map(|&site| {
                let bounds = Bounds {
                    lo: Vec3::new(-1.2, 0., -1.2) * site.size,
                    hi: Vec3::new(1.2, 2.85, 1.4) * site.size,
                }
                .transformed(Affine3A::from_rotation_translation(
                    Quat::from_rotation_y(site.yaw),
                    site.position,
                ));
                obstacles.push(Obstacle::bounds(bounds.lo,bounds.hi));
                super::ocean_life::Octopus::add(scene, site)
            })
            .collect();
        counts.insert("octopus".into(), animals.len());
        let walker_data = walkers.lock().unwrap().clone();
        let lamps = lamps.lock().unwrap().clone();
        pause().await;
        let crowd = spectator_crowd(scene, race, &spectators.lock().unwrap(), &mut materials);
        let gore = crowd.as_ref().map(|_| {
            let meshes = render::crowd_gibs::GibMeshes::new(scene);
            // No voxel ground over a whole track: pieces fly free and expire.
            let ground = render::debris::Occupancy::new(Vec3::splat(-1.), Vec3::splat(1.), 1.);
            let mut debris = render::debris::Debris::reserve(scene, 3072, ground, false);
            debris.set_gradual_recycling();
            (meshes, debris)
        });
        counts.insert("spectators".into(), crowd.as_ref().map_or(0, |c| c.len()));
        // Which graphics tier the venue saw, so a playtest log says why a
        // stage raced without its crowd.
        println!(
            "stage {}: venue {} (graphics {}, phone {}, minimum {}), {} spectators",
            race.biome,
            if venue_on() { "on" } else { "off" },
            app::graphics::chosen().map_or("auto", |l| l.name()),
            crate::phone(),
            super::visuals::minimum(),
            crowd.as_ref().map_or(0, |c| c.len())
        );
        Ok(Self {
            lake: (race.biome == "forest").then_some(water),
            landscape,
            obstacles,
            lamps,
            dynamic,
            animated: Vec::new(),
            walkers: Vec::new(),
            walker_data,
            walker_meshes,
            counts,
            octopuses: animals,
            crowd,
            gore,
            tree_report,
            time: 0.,
            excitement: 0.5,
            spots: spots.lock().unwrap().clone(),
        })
    }
    pub fn capacity(&self) -> usize {
        self.dynamic.len() + self.walker_data.len() * 20
    }
    pub fn reserve(&mut self, scene: &mut Scene, slots: &mut Slots) {
        for (mesh, r) in &self.dynamic {
            let slot = slots.add(scene, *mesh, r.xf).unwrap();
            let (kind, phase, speed, length) = r.motion.as_ref().unwrap();
            self.animated.push(Animated {
                mesh: *mesh,
                slot,
                xf: r.xf,
                kind: kind.clone(),
                phase: *phase,
                speed: *speed,
                length: *length,
            });
        }
        for &(center, size, phase) in &self.walker_data {
            let mut parts = Vec::new();
            for i in 0..20 {
                let mesh = self.walker_meshes[if i < 2 {
                    if i == 0 { 0 } else { 2 }
                } else if i < 14 {
                    1
                } else {
                    2
                }];
                parts.push((mesh, slots.add(scene, mesh, Affine3A::IDENTITY).unwrap()));
            }
            self.walkers.push(Walker {
                center,
                size,
                phase,
                parts,
            });
        }
    }
    pub fn flush(&mut self, gpu: &render::Gpu, renderer: &render::Renderer) -> Result<(), String> {
        for animal in &self.octopuses {
            renderer.set_skinning_palette(gpu, animal.actor, &animal.palette)?;
        }
        if let Some(crowd) = &mut self.crowd {
            crowd.mood(self.excitement, 0.);
            crowd.flush(gpu, renderer, self.time)?;
        }
        if let Some((_, debris)) = &mut self.gore {
            debris.flush(gpu, renderer)?;
        }
        Ok(())
    }
    /// Resolve the review camera once, accounting for variable balcony heights.
    pub fn front_seat(&self, center: Vec3, toward_road: Vec3) -> Option<Vec3> {
        let crowd = self.crowd.as_ref()?;
        let eye = center + toward_road * 20.;
        (0..crowd.len()).map(|i| crowd.position(i))
            .filter(|p| p.distance_squared(center) < 25. * 25.)
            .min_by(|a, b| a.distance_squared(eye).total_cmp(&b.distance_squared(eye)))
    }

    /// A crash or blast at `at`: spectators within `radius` die (on the GPU)
    /// and burst into pieces a frame later (Joep, 10 December 2026: a jet
    /// hitting the crowd kills them, as in Growing Guns).
    pub fn crowd_blast(&mut self, at: Vec3, radius: f32) {
        if let Some(crowd) = &mut self.crowd {
            crowd.explosion(at, radius, self.time);
        }
    }
    pub fn update(&mut self, scene: &mut Scene, slots: &mut Slots, time: f32) {
        let dt = (time - self.time).clamp(0., 0.25);
        self.time = time;
        if let (Some(crowd), Some((meshes, debris))) = (&mut self.crowd, &mut self.gore) {
            debris.advance(dt);
            match crowd.take_hits() {
                Ok(hits) => for hit in &hits { render::crowd_gibs::emit(scene, debris, meshes, crowd, hit); },
                Err(e) => eprintln!("crowd hits: {e}"),
            }
        }
        for animal in &mut self.octopuses {
            animal.update(time);
        }
        for a in &self.animated {
            let mut xf = a.xf;
            let t = time * a.speed + a.phase;
            if a.kind == "traffic" {
                xf.translation.x += (t).rem_euclid(a.length);
            } else if a.kind == "metro" {
                xf.translation.x += t.sin() * a.length;
            } else if a.kind == "cascade" {
                xf.translation.y -= t.rem_euclid(a.length);
            } else if a.kind == "pulse" {
                xf.translation.z += t.sin() * a.length;
                xf.matrix3 *= 0.8 + 0.35 * (3. * t).cos();
            } else if a.kind == "vortex" {
                let height = (t * 0.07).rem_euclid(1.);
                let radius = 1. + height * 11.;
                xf.translation += glam::Vec3A::new(
                    radius * t.cos() + 6. * height, height * a.length, radius * t.sin(),
                );
                xf.matrix3 *= 0.3 + height;
            } else if a.kind == "bubble" {
                xf.translation.y += t.rem_euclid(a.length);
                xf.translation.x += (t * 0.13).sin() * 2.;
                xf.translation.z += (t * 0.1).cos() * 2.;
            } else if a.kind == "swim" {
                xf.translation += glam::Vec3A::new(
                    t.cos() * a.length,
                    (t * 1.3).sin() * 4.,
                    t.sin() * a.length * 0.7,
                );
                let q = Quat::from_rotation_y(-t);
                xf.matrix3 = glam::Mat3A::from_quat(q) * xf.matrix3;
            } else {
                xf.translation.y += t.sin() * a.length;
                xf.translation.x += (t * 0.3).sin() * a.length;
            }
            slots.set(scene, a.slot, a.mesh, xf);
        }
        for w in &self.walkers {
            let s = w.size;
            let gait = time * 2.5 + w.phase;
            let base = w.center + Vec3::Z * (time * 0.18 + w.phase).sin() * 38.;
            let belly = base + Vec3::Y * (s * 0.67 + (gait * 2.).sin() * s * 0.035);
            let cargo = belly + Vec3::Y * s * 0.73;
            let poses = [
                Affine3A::from_scale_rotation_translation(
                    Vec3::new(s * 0.9, s * 0.7, s * 1.25),
                    Quat::from_rotation_z(gait.sin() * 0.055),
                    belly,
                ),
                Affine3A::from_scale_rotation_translation(
                    Vec3::new(s * 1.32, s * 1.45, s * 1.25),
                    Quat::IDENTITY,
                    cargo,
                ),
            ];
            for i in 0..2 {
                slots.set(scene, w.parts[i].1, w.parts[i].0, poses[i]);
            }
            for limb in 0..6 {
                let side = if limb % 2 == 0 { 1. } else { -1. };
                let row = (limb / 2) as f32;
                let cycle =
                    gait + if limb % 2 == 0 {
                        std::f32::consts::PI
                    } else {
                        0.
                    } + row * std::f32::consts::PI * 0.7;
                let hip = belly + Vec3::new(side * s * 0.22, -s * 0.06, (row - 1.) * s * 0.34);
                let foot = base
                    + Vec3::new(
                        side * s * 0.68,
                        cycle.sin().max(0.) * s * 0.22,
                        (row - 1.) * s * 0.54 + cycle.cos() * s * 0.25,
                    );
                let knee = (hip + foot) * 0.5 + Vec3::new(side * s * 0.26, s * 0.21, 0.);
                for (i, xf) in [
                    (2 + limb * 2, link(hip, knee, s * 0.095)),
                    (3 + limb * 2, link(knee, foot, s * 0.075)),
                    (
                        14 + limb,
                        Affine3A::from_scale_rotation_translation(
                            Vec3::new(s * 0.19, s * 0.11, s * 0.28),
                            Quat::IDENTITY,
                            foot,
                        ),
                    ),
                ] {
                    slots.set(scene, w.parts[i].1, w.parts[i].0, xf);
                }
            }
        }
    }
}
/// Grow the forest on Warp's GPU forest (render::foliage_runtime), the
/// path terrain_fly and Luau games' plants take: each variant cooked once
/// (cached in build/cook-cache), every tree scaled from its grown height to
/// the stage's 80-650 m.
fn grown_forest(scene: &mut Scene, mut trees: Vec<render::foliage_runtime::RootPlacement>) -> Result<serde_json::Value, String> {
    let started = std::time::Instant::now();
    let cache = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../build/cook-cache");
    let mut plants = Vec::new();
    let mut heights = Vec::new();
    let mut loaded = 0;
    for (k, (species, age, seed)) in grown_variants().into_iter().enumerate() {
        let look = if k % 2 == 0 {
            render::plant_growth_assembly::Look::norway_spruce()
        } else {
            render::plant_growth_assembly::Look::jeffrey_pine()
        };
        let cooked = render::recipe_forest::cook_grown(&[(species, age, seed)], &render::plant_growth_assembly::Parts::for_look(&look), look, Some(&cache))?
            .pop().ok_or("nothing cooked")?;
        loaded += usize::from(cooked.loaded);
        let bounds = cooked.plant.proxy().ok_or("grown tree has no proxy")?.source_bounds;
        heights.push((bounds[1][1] - bounds[0][1]).max(1.));
        plants.push(cooked.plant);
    }
    for t in &mut trees {
        t.scale /= heights[t.variant];
    }
    let roots: Vec<_> = trees.iter().enumerate().map(|(i, &placement)| render::foliage_population::WorldRoot { id: i as u64 + 1, placement }).collect();
    let species: Vec<_> = plants.iter().map(|plant| render::foliage_runtime::Species {
        plant, category: render::scene::GeometryCategory::Trees, deformation: render::foliage_runtime::Deformation::Rigid,
    }).collect();
    // terrain_fly's quality policy: the pixel error never relaxes with distance.
    let policy = render::aggregate_lod::Policy { max_error_pixels: 1.0, allow_sampled_optics: true, measured_source_cuts: false,
        proxy_pixels: 1.0, proxy_pixels_from: 0.0, ..Default::default() };
    render::foliage_runtime::plant_species_population(scene, &species, &roots, (roots.len() * 2).max(64), TREE_BRANCH_SLOTS, policy)?;
    let mut counts = [0usize; 4];
    for t in &trees { counts[t.variant] += 1; }
    Ok(serde_json::json!({"route": "render::foliage_runtime (GPU forest)", "variants": grown_variants().iter().enumerate().map(|(k, (_, age, _))| format!("{} age {age}", if k % 2 == 0 { "norway spruce" } else { "jeffrey pine" })).collect::<Vec<_>>(),
        "grown_heights_m": heights, "counts": counts, "trees": trees.len(), "loaded_from_cache": loaded, "ms": started.elapsed().as_secs_f64() * 1e3}))
}
/// Whether the stage gets its venue (grandstands, crowd, finish portal, light
/// masts), like Growing Guns' stadium: only at Warp's high graphics level
/// including a High scene selected by the browser host. The minimum
/// renderer still cannot draw it.
pub fn venue_on() -> bool {
    use app::graphics::Level;
    #[cfg(target_arch = "wasm32")]
    let level = Some(app::web::device_level());
    #[cfg(not(target_arch = "wasm32"))]
    let level = app::graphics::chosen();
    // Diagnostic only (A/B timing): SPACERACER_VENUE=0 races without it.
    if std::env::var("SPACERACER_VENUE").is_ok_and(|v| v == "0") { return false; }
    if super::visuals::minimum() || level.is_some_and(|l| l < Level::High) { return false; }
    level == Some(Level::High) || !(crate::phone() || cfg!(any(target_os = "android", target_arch = "wasm32")))
}
/// Seat the grandstand spectators as Warp Humans. The block body and arms
/// are only the crowd pass's required stand-in meshes: the humans renderer
/// draws the people. The minimum renderer (phones, Quest) and the browser
/// build keep the empty stands.
fn spectator_crowd(scene: &mut Scene, race: &Race, spots: &[(Vec3, f32, f32)], materials: &mut HashMap<String, u32>)
    -> Option<render::crowd::Crowd> {
    // Diagnostic only (A/B timing): SPACERACER_CROWD=0 keeps the stands empty.
    if spots.is_empty() || !venue_on() || std::env::var("SPACERACER_CROWD").is_ok_and(|v| v == "0") {
        return None;
    }
    let m = mat(scene, "deck", materials);
    let block = |scene: &mut Scene, c: Vec3, h: Vec3| {
        let mut p = render::primitives::cube(m);
        for v in &mut p.vertices { v.pos = (Vec3::from(v.pos) * h + c).to_array(); }
        scene.add_mesh(&p.mesh())
    };
    let body = block(scene, Vec3::new(0., 0.5, 0.), Vec3::new(0.3, 1., 0.2));
    let arms = block(scene, Vec3::new(0., 0.45, 0.), Vec3::new(0.5, 0.3, 0.1));
    let mut crowd = render::crowd::Crowd::reserve(scene, spots.len());
    let hash = |p: Vec3, k: u32| {
        let mut v = (p.x.to_bits() as u64) ^ ((p.y.to_bits() as u64) << 21) ^ ((p.z.to_bits() as u64) << 42) ^ ((k as u64) << 7);
        v = (v ^ (v >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        v = (v ^ (v >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((v ^ (v >> 31)) >> 40) as f32 / 16_777_216.
    };
    let seats: Vec<_> = spots.iter().map(|&(pos, yaw, scale)| render::crowd::Seat {
        pos, yaw, scale, width: 0.72 + 0.26 * hash(pos, 1), phase: hash(pos, 2), tempo: hash(pos, 3),
        hop: if hash(pos, 4) < 0.35 { 0. } else { 0.12 + 0.3 * hash(pos, 5) }, body, arms,
    }).collect();
    crowd.set_seats(scene, &seats, glam::Vec2::ZERO);
    crowd.set_humans(race.world.track.seed as u64, &seats);
    let [helmet, go, heart, flag] = fan_meshes(scene);
    crowd.set_helmet(scene, helmet);
    for (i, seat) in seats.iter().enumerate() {
        let pick = hash(seat.pos, 6);
        if pick < 0.15 {
            let mesh = if pick < 0.05 { go } else if pick < 0.10 { heart } else { flag };
            crowd.set_helmet_with_sign(scene, i, mesh, 0.49);
        }
    }
    // The stands are lit by the authored ambient cube (Stage::build: 0.7 of
    // the level sideways, 1.0 up), not the sky: give the people the same
    // light, as the sky hemisphere that matches it sideways.
    if race.environment.ambient > 0. {
        crowd.set_ambient_lux(Some(race.environment.ambient * 1.4));
    }
    Some(crowd)
}
// Four shared meshes, in body heights relative to the head. +Z faces the track.
fn fan_meshes(scene: &mut Scene) -> [usize; 4] {
    use render::{cluster::ClusterMesh, primitives::{cube, sphere}};
    let white = material(scene, [0.94, 0.97, 1.], 0.52, 0.);
    let glass = material(scene, [0.012, 0.065, 0.12], 0.12, 0.);
    let mut shell = sphere(white, 6, 10);
    for v in &mut shell.vertices {
        v.pos = (Vec3::from(v.pos) * 0.108 + Vec3::Z * 0.01).to_array();
    }
    let mut visor = sphere(glass, 4, 10);
    for v in &mut visor.vertices {
        v.pos = (Vec3::from(v.pos) * Vec3::new(0.103, 0.066, 0.064)
            + Vec3::new(0., 0.002, 0.069)).to_array();
    }
    let helmet = scene.add_mesh(&ClusterMesh::build(&[shell.part(), visor.part()]));
    let mut sign = |color, rows: [&str; 5], ink| {
        let mut board = cube(material(scene, color, 0.65, 0.));
        for v in &mut board.vertices {
            v.pos = (Vec3::from(v.pos) * Vec3::new(0.49, 0.24, 0.021)
                + Vec3::new(0., 0.26, 0.085)).to_array();
        }
        // One quad per horizontal run, no per-fan textures or text layout.
        let mut print = Primitive { material: ink, ..Default::default() };
        for (i, row) in rows.iter().enumerate() {
            for (j, _) in row.match_indices('#') {
                if j > 0 && row.as_bytes()[j-1] == b'#' { continue; }
                let len = row[j..].bytes().take_while(|&b| b == b'#').count();
                let x = (j as f32 - row.len() as f32 * 0.5) * 0.036;
                let y = 0.314 - i as f32 * 0.036;
                let p = Vec3::new(x, y, 0.097);
                let w = Vec3::X * (len as f32 * 0.036);
                let h = Vec3::Y * 0.036;
                quad(&mut print, [p, p+w, p+w+h, p+h], [Vec3::Z; 4], [[0.; 2]; 4]);
            }
        }
        scene.add_mesh(&ClusterMesh::build(&[shell.part(), visor.part(), board.part(), print.part()]))
    };
    [
        helmet,
        sign([0.06, 0.91, 0.79], ["####.###.#", "#....#.#.#", "#.##.#.#.#", "#..#.#.#..", "####.###.#"], glass),
        sign([1., 0.025, 0.13], [".##.##.", "#######", ".#####.", "..###..", "...#..."], white),
        sign([1., 0.74, 0.04], ["##..##..##", "..##..##..", "##..##..##", "..##..##..", "##..##..##"], glass),
    ]
}

fn reflection_data(scene: &mut Scene, posters: &[Request], buildings: &[(Bounds, [f32; 3])]) {
    // Packed screen planes, facade boxes and a shared balanced spatial hierarchy.
    // GPU rays use near-first traversal, independent of receiver tile boundaries.
    let mut data = vec![
        0x53524143,
        posters.len() as u32,
        buildings.len() as u32,
        0,
        0,
        0,
        0,
        0,
    ];
    let sign_start = data.len();
    for p in posters {
        let x = Vec3::from(p.xf.matrix3.x_axis);
        let y = Vec3::from(p.xf.matrix3.y_axis);
        let n = x.cross(y).normalize();
        let tile = p.mesh[6..].parse::<usize>().unwrap();
        for f in [
            p.xf.translation.x,
            p.xf.translation.y,
            p.xf.translation.z,
            x.length(),
            x.normalize().x,
            x.normalize().y,
            x.normalize().z,
            y.length(),
            y.normalize().x,
            y.normalize().y,
            y.normalize().z,
            tile as f32,
            n.x,
            n.y,
            n.z,
            0.,
        ] {
            data.push(f.to_bits());
        }
    }
    let box_start = data.len();
    for (b, tint) in buildings {
        for f in [
            b.lo.x, b.lo.y, b.lo.z, 0., b.hi.x, b.hi.y, b.hi.z, 0., tint[0], tint[1], tint[2], 0.,
        ] {
            data.push(f.to_bits());
        }
    }
    // Trace actual world-space bounds instead of changing a top-six list at
    // every 128 m boundary (which sliced reflections in the middle of a road).
    let mut leaves: Vec<(Bounds, u32)> = posters
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let at = Vec3::from(p.xf.translation);
            let extent = (Vec3::from(p.xf.matrix3.x_axis).abs()
                + Vec3::from(p.xf.matrix3.y_axis).abs())
                * 0.5
                + Vec3::splat(0.03);
            (
                Bounds {
                    lo: at - extent,
                    hi: at + extent,
                },
                0x80000000 | i as u32,
            )
        })
        .chain(
            buildings
                .iter()
                .enumerate()
                .map(|(i, (b, _))| (*b, i as u32)),
        )
        .collect();
    let tree_start = data.len();
    reflection_bvh(&mut data, tree_start, &mut leaves);
    data[3] = sign_start as u32;
    data[4] = box_start as u32;
    data[6] = tree_start as u32;
    data[7] = ((data.len() - tree_start) / 8) as u32;
    scene.aux = data;
}

fn reflection_bvh(data: &mut Vec<u32>, start: usize, leaves: &mut [(Bounds, u32)]) {
    reflection_bvh_at(data, start, leaves, 0);
}

fn reflection_bvh_at(data: &mut Vec<u32>, start: usize, leaves: &mut [(Bounds, u32)], depth: usize) {
    if leaves.is_empty() {
        return;
    }
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for (b, _) in leaves.iter() {
        lo = lo.min(b.lo);
        hi = hi.max(b.hi);
    }
    let node = data.len();
    data.extend_from_slice(&[
        lo.x.to_bits(),
        lo.y.to_bits(),
        lo.z.to_bits(),
        0,
        hi.x.to_bits(),
        hi.y.to_bits(),
        hi.z.to_bits(),
        u32::MAX,
    ]);
    if leaves.len() == 1 {
        data[node + 3] = ((data.len() - start) / 8) as u32;
        data[node + 7] = leaves[0].1;
        return;
    }
    let extent = hi - lo;
    let axis = if extent.x >= extent.y && extent.x >= extent.z {
        0
    } else if extent.y >= extent.z {
        1
    } else {
        2
    };
    // Build once per generated level. Median splits put tall towers and small
    // billboards into heavily overlapping boxes; millions of reflection rays
    // then walk both branches. Minimize child surface area instead, retaining
    // every proxy and the exact same nearest-hit reflection.
    let mut best = (f32::INFINITY, axis, leaves.len() / 2);
    let area = |lo: Vec3, hi: Vec3| { let d = (hi-lo).max(Vec3::ZERO); d.x*d.y+d.x*d.z+d.y*d.z };
    if depth < 16 && leaves.len() > 2 {
        let mut suffix = vec![(Vec3::ZERO, Vec3::ZERO); leaves.len()];
        for axis in 0..3 {
            leaves.sort_unstable_by(|a,b| (a.0.lo[axis]+a.0.hi[axis]).total_cmp(&(b.0.lo[axis]+b.0.hi[axis])).then(a.1.cmp(&b.1)));
            let (mut l,mut h) = (Vec3::splat(f32::INFINITY),Vec3::splat(f32::NEG_INFINITY));
            for i in (0..leaves.len()).rev() { l=l.min(leaves[i].0.lo); h=h.max(leaves[i].0.hi); suffix[i]=(l,h); }
            let (mut l,mut h) = (Vec3::splat(f32::INFINITY),Vec3::splat(f32::NEG_INFINITY));
            for i in 1..leaves.len() {
                l=l.min(leaves[i-1].0.lo); h=h.max(leaves[i-1].0.hi);
                let cost=area(l,h)*i as f32+area(suffix[i].0,suffix[i].1)*(leaves.len()-i) as f32;
                if cost < best.0 { best=(cost,axis,i); }
            }
        }
    }
    leaves.sort_unstable_by(|a,b| (a.0.lo[best.1]+a.0.hi[best.1]).total_cmp(&(b.0.lo[best.1]+b.0.hi[best.1])).then(a.1.cmp(&b.1)));
    let mid = best.2;
    reflection_bvh_at(data, start, &mut leaves[..mid], depth+1);
    reflection_bvh_at(data, start, &mut leaves[mid..], depth+1);
    data[node + 3] = ((data.len() - start) / 8) as u32;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reflection_hierarchy_bounds_depth_for_coincident_proxies() {
        let bounds=Bounds {lo:Vec3::ZERO,hi:Vec3::ONE};
        let mut leaves:Vec<_>=(0..10000).map(|id|(bounds,id)).collect();
        let mut data=Vec::new();
        reflection_bvh(&mut data,0,&mut leaves);
        let mut stack=vec![(0usize,1usize)];
        let mut count=0;
        while let Some((node,depth))=stack.pop() {
            assert!(depth<32,"builder must not degenerate into deep recursion");
            assert!(data[node*8+3] as usize>node && data[node*8+3] as usize<=data.len()/8);
            if data[node*8+7]==u32::MAX {stack.push((node+1,depth+1));stack.push((data[(node+1)*8+3] as usize,depth+1));}
            else {count+=1;}
        }
        assert_eq!(count,10000);
    }
    #[test]
    fn reflection_hierarchy_keeps_all_proxies_and_bounds() {
        let mut leaves: Vec<_> = (0..1500u32)
            .map(|i| {
                let p = Vec3::new(
                    (i % 31) as f32 * 113.,
                    (i % 7) as f32 * 44.,
                    (i / 31) as f32 * 127.,
                );
                (
                    Bounds {
                        lo: p - Vec3::splat(12.),
                        hi: p + Vec3::new(20., 150., 4.),
                    },
                    i,
                )
            })
            .collect();
        let original = leaves.clone();
        let mut data = vec![0; 8];
        reflection_bvh(&mut data, 8, &mut leaves);
        let read = |at: usize| {
            Vec3::new(
                f32::from_bits(data[at]),
                f32::from_bits(data[at + 1]),
                f32::from_bits(data[at + 2]),
            )
        };
        let mut stack = vec![(0usize, 1usize)];
        let mut found = std::collections::HashSet::new();
        while let Some((node, depth)) = stack.pop() {
            assert!(depth < 32);
            let at = 8 + node * 8;
            let lo = read(at);
            let hi = read(at + 4);
            let id = data[at + 7];
            if id == u32::MAX {
                for child in [node + 1, data[8 + (node+1)*8 + 3] as usize] {
                    assert!(child > node);
                    let c = 8 + child * 8;
                    assert!(read(c).cmpge(lo).all() && read(c + 4).cmple(hi).all());
                    stack.push((child, depth + 1));
                }
            } else {
                assert!(found.insert(id));
                assert_eq!(lo, original[id as usize].0.lo);
                assert_eq!(hi, original[id as usize].0.hi);
            }
        }
        assert_eq!(found.len(), original.len());
    }
    #[test]
    fn threaded_reflection_rays_match_exhaustive_bounds() {
        let original:Vec<_>=(0..900u32).map(|i| {
            let p=Vec3::new((i%30) as f32*30.,(i%7) as f32*2.,(i/30) as f32*30.);
            (Bounds {lo:p,hi:p+Vec3::new(14.,20.+(i%17) as f32*5.,18.)},i)
        }).collect();
        let mut leaves=original.clone();let mut data=Vec::new();
        reflection_bvh(&mut data,0,&mut leaves);
        let vec3=|at:usize|Vec3::new(f32::from_bits(data[at]),f32::from_bits(data[at+1]),f32::from_bits(data[at+2]));
        for i in 0..200 {
            let p=Vec3::new(-40.,17.+i as f32*0.47,(i*37%900) as f32);
            let ray=Vec3::new(1.,(i as f32*0.37).sin()*0.07,(i as f32*0.13).cos()*0.8).normalize();
            let inv=Vec3::ONE/ray;
            let distance=|lo:Vec3,hi:Vec3| {let a=(lo-p)*inv;let b=(hi-p)*inv;let near=a.min(b).max_element().max(0.);let far=a.max(b).min_element();if far>=near && near>0. {near}else{f32::INFINITY}};
            let reference=original.iter().map(|(b,id)|(distance(b.lo,b.hi),*id)).filter(|(d,_)|*d<1600.).min_by(|a,b|a.0.total_cmp(&b.0));
            let mut nearest=1600.;let mut hit=None;let mut node=0usize;let mut visits=0;
            while node<data.len()/8 {
                visits+=1;assert!(visits<=data.len()/8);
                let current=node;let at=current*8;node=data[at+3] as usize;
                let enter=distance(vec3(at),vec3(at+4));
                if enter>=nearest {continue;}
                let payload=data[at+7];
                if payload==u32::MAX {node=current+1;}else {nearest=enter;hit=Some((enter,payload));}
            }
            assert_eq!(hit,reference,"ray {i}");
        }
    }
    #[test]
    fn reef_plants_reject_cliffs_and_overhangs_but_keep_clear_ground() {
        let rules = PlantClearance {
            root_band: 0.035,
            max_slope_degrees: 45.,
            clearance: 0.25,
            road_margin: 8.,
        };
        let mut terrain = Landscape {
            heights: vec![0.; 81 * 81],
            cells: 80,
            step: 2.,
            half: 80.,
            outside: 0.,
        };
        let upright = Affine3A::from_scale_rotation_translation(
            Vec3::splat(50.),
            Quat::IDENTITY,
            Vec3::new(0., -0.5, 0.),
        );
        for name in ["kelp", "lantern", "fan", "sponge"] {
            assert!(
                PlantShape::new(name).clears_ground(&terrain, upright, rules),
                "{name} on flat ground"
            );
        }
        let lantern = PlantShape::new("lantern");
        // Root remains on flat ground, but the bent head reaches into a wall.
        for z in 0..=80 {
            for x in 0..=80 {
                if x as f32 * 2. - 80. >= 16. {
                    terrain.heights[z * 81 + x] = 100.;
                }
            }
        }
        assert!(!lantern.clears_ground(&terrain, upright, rules));
        let away = Affine3A::from_scale_rotation_translation(
            Vec3::splat(50.),
            Quat::from_rotation_y(std::f32::consts::PI),
            Vec3::new(0., -0.5, 0.),
        );
        assert!(lantern.clears_ground(&terrain, away, rules));
        for z in 0..=80 {
            for x in 0..=80 {
                terrain.heights[z * 81 + x] = (x as f32 * 2. - 80.) * 2.;
            }
        }
        assert!(!PlantShape::new("kelp").clears_ground(&terrain, upright, rules));
    }
    #[test]
    fn fan_meshes_fit_the_gpu_culling_bounds_and_budget() {
        let mut scene = Scene::default();
        let meshes = fan_meshes(&mut scene);
        assert!(scene.instances.is_empty());
        for (i, id) in meshes.into_iter().enumerate() {
            let mesh = &scene.meshes[id];
            let start = mesh.first_cluster as usize;
            let clusters = &scene.clusters[start..start + mesh.cluster_count as usize];
            let radius = if i == 0 { 0.15 } else { 0.49 };
            let triangles: u32 = clusters.iter().filter(|c| c.own_error == 0.).map(|c| c.tri_count).sum();
            let end = scene.clusters.get(start + clusters.len())
                .map_or(scene.cluster_verts.len(), |c| c.first_vert as usize);
            for &k in &scene.cluster_verts[clusters[0].first_vert as usize..end] {
                assert!(Vec3::from(scene.vertices[k as usize].pos).length() <= radius);
            }
            assert!(triangles > 0 && triangles <= 256);
        }
    }

    #[test]
    fn forest_forms_follow_canopy_height_and_match_the_clearance_probe() {
        for species in 0..TREE_MODELS.len() {
            let mut seen = [false; woodland::VARIANTS];
            for x in -12..=12 {
                for (height, zone) in [(100.0, 0), (420.0, 1), (650.0, 2)] {
                    let mut probe = Affine3A::from_scale_rotation_translation(
                        Vec3::splat(height),
                        Quat::from_rotation_y(1.2),
                        Vec3::new(x as f32 * 125.0, 30.0, 45.0),
                    );
                    let index = tree_form_index(species, probe);
                    probe.translation.y -= 0.5;
                    assert_eq!(tree_form_index(species, probe), index);
                    assert_eq!(index / woodland::VARIANTS, species);
                    assert_eq!((index % woodland::VARIANTS) / 2, zone);
                    seen[index % woodland::VARIANTS] = true;
                }
            }
            assert!(seen.into_iter().all(|v| v));
        }
    }

    #[test]
    fn source_stages_keep_distinct_components_and_road_clearance() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets");
        for biome in ["city", "forest", "cell", "desert", "ocean"] {
            let race = Race::new(31, "normal", biome, 1, 3);
            let mut scene = Scene::default();
            let stage = render::slowly::at_once(Stage::build(&mut scene, &race, &root)).unwrap();
            let count = |name: &str| *stage.counts.get(name).unwrap_or(&0);
            let has_motion = |kind: &str| {
                stage.dynamic.iter().any(|(_, r)| {
                    r.motion.as_ref().is_some_and(|m| m.0 == kind)
                })
            };
            for (world, kind) in [("city", "metro"), ("forest", "cascade"),
                ("cell", "pulse"), ("desert", "vortex")] {
                assert_eq!(has_motion(kind), venue_on() && biome == world, "{biome}: {kind}");
            }
            match biome {
                "city" => {
                    assert!(count("box") > 10000);
                    assert!(stage.dynamic.len() > 300);
                    assert!(count("poster0") > 20);
                    assert_eq!(scene.aux[0], 0x53524143);
                }
                "forest" => {
                    assert!((0..4).map(|k| count(&format!("tree{k}"))).sum::<usize>() > 400);
                    assert!(count("fern") > 500);
                }
                "cell" => {
                    assert!(count("dna") > 5 && count("protein") > 15 && count("cristae") > 10);
                    assert!(stage.walker_data.len() > 10);
                    assert_eq!(count("membrane"), 1);
                }
                "desert" => {
                    assert!(count("cactus") > 200 && count("rock0") + count("rock1") > 100);
                    assert!((1..=24).contains(&count("balloon")));
                }
                "ocean" => {
                    assert!(has_motion("swim"));
                    assert!(count("kelp") > 500 && count("jelly") == 112 && count("manta") == 6);
                    assert!(count("octopus") >= 3);
                    scene
                        .skinning
                        .validate(&scene.vertices, &scene.instances)
                        .unwrap();
                }
                _ => unreachable!(),
            }
            // Elite viewing spots beside the road on every stage (with the
            // venue's graphics level), and no spectator stands on a road.
            if venue_on() {
                let crowd = stage.crowd.as_ref().expect("spectators");
                eprintln!("{biome}: {} spectators", crowd.len());
                if biome == "cell" || biome == "ocean" {
                    assert!(crowd.len() > 150, "{biome} has {} elite spectators", crowd.len());
                }
                for i in 0..crowd.len() {
                    let p = crowd.position(i);
                    let bad = race.world.track.nodes.iter().position(|n| {
                        let d = n.geometry.p - p;
                        (d.x * d.x + d.z * d.z).sqrt() <= n.geometry.width as f32 + 2. && (d.y).abs() <= 40.
                    });
                    assert!(bad.is_none(), "{biome} spectator {i} on the road at {p}, node {bad:?} of {}", race.world.track.nodes.len());
                }
            }
            assert!(stage.landscape.heights.iter().all(|h| h.is_finite()));
            for n in &race.world.track.nodes {
                assert!(
                    stage.landscape.height(n.geometry.p.x, n.geometry.p.z) < n.geometry.p.y - 3.,
                    "{biome} terrain intrudes into track"
                );
                assert!(!stage.obstacles.iter().any(|b| n.geometry.p.cmpge(b.min).all()&&n.geometry.p.cmple(b.max).all()),"{biome} obstacle on track");
            }
        }
    }
}
