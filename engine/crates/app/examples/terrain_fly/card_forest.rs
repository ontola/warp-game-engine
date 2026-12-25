//! The biome's forest as baked card trees (KERN_FOREST_CARDS=1): the same
//! trees on the same spots as the GPU forest, drawn as ordinary instances of
//! Sideways' woodland models. A tree is 680 to 1800 triangles, then the phone
//! model (109 to 190), then strips (24 at most), which dissolve into the
//! painted forest. Shrubs are at most 96 triangles, then strips. No voxels, branch selection or paging run at all.
use super::arboretum::TreeSlots;
use assets::{gltf::Primitive, woodland};
use glam::{Affine3A, IVec2, Quat, Vec2, Vec3};
use render::biome::Lands;
use render::cluster::{ClusterMesh, Part};
use render::foliage_population::WorldRoot;
use render::procedural_terrain::StripFade;
use render::scene::THIN_FOLIAGE;
use render::tree_impostor::{self, Canopy, Mode};
use render::{Gpu, Renderer, Scene};
use std::collections::HashMap;
use std::path::Path;

/// Beyond this the terrain paints the forest. A painted tree ends at the ridge
/// it stands on, so the skyline within this distance needs drawn ones. A 12 m
/// tree is then about 8 pixels tall at 1440p.
pub(super) const RADIUS: f32 = 2400.0;
/// Error of the phone model as a share of the tree's height.
const HANDOFF: f32 = 0.02;
/// Trees within this distance shelter each other.
const NEIGHBOUR: f32 = 8.0;

pub(super) fn wanted() -> bool { render::switches::FOREST_CARDS.on() }

/// The shrubs of `engine/assets/shrubs`: one light model each, then strips.
fn shrub(species: &str) -> bool { matches!(species, "juniper" | "shrub" | "dwarf_birch" | "desert_shrub") }

fn shrub_dir() -> std::path::PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../engine/assets/shrubs") }

/// The tree model that stands in for a species.
fn model(species: &str) -> Option<&'static str> {
    Some(match species {
        "spruce" => "spruce-a",
        "pine" => "pine-a",
        "birch" => "birch-a",
        "broadleaf" | "willow" => "broadleaf-a",
        _ => return None,
    })
}

struct Model { meshes: Vec<usize>, canopy: Canopy }

pub(super) struct CardForest {
    /// Per placement variant (`Lands::species`).
    species: Vec<Option<usize>>,
    /// The variants that shelter their neighbours: trees, not shrubs.
    shelters: Vec<bool>,
    models: Vec<Model>,
    trees: TreeSlots,
    /// What the slots need of the scene once the renderer owns the rest.
    scene: Scene,
}

fn parts(form: &[Primitive]) -> Vec<Part<'_>> {
    form.iter().map(|p| Part { vertices: &p.vertices, indices: &p.indices, material: p.material }).collect()
}

/// Each form as tall as the species' recipe, which the placement counts on.
fn forms(scene: &mut Scene, path: &Path, height: f32) -> Result<Vec<Vec<Primitive>>, String> {
    let mut forms = woodland::read(scene, path)?;
    for form in &mut forms {
        let top = form.iter().flat_map(|p| &p.vertices).map(|v| v.pos[1]).fold(0.0, f32::max);
        if !top.is_finite() || top <= 0.0 { return Err(format!("{}: nothing above the root", path.display())); }
        for v in form.iter_mut().flat_map(|p| &mut p.vertices) { v.pos = v.pos.map(|x| x * height / top); }
    }
    Ok(forms)
}

/// Mean linear colour of what these parts cover, by area.
fn colour<'a>(scene: &Scene, parts: impl Iterator<Item = Part<'a>>) -> Vec3 {
    const STEPS: usize = 12;
    let linear = |v: u8| (f32::from(v) / 255.0).powf(2.2);
    let (mut sum, mut area) = (Vec3::ZERO, 0.0);
    for part in parts {
        let m = &scene.materials[part.material as usize];
        let texture = usize::try_from(m.layer).ok().map(|l| &scene.textures[l].rgba);
        for t in part.indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|k| &part.vertices[t[k] as usize]);
            let [p, q, r] = [a, b, c].map(|v| Vec3::from_array(v.pos));
            let share = (q - p).cross(r - p).length() / (STEPS * (STEPS + 1) / 2) as f32;
            for (i, j) in (0..STEPS).flat_map(|i| (0..STEPS - i).map(move |j| (i, j))) {
                let [u, v] = [i, j].map(|k| (k as f32 + 1.0 / 3.0) / STEPS as f32);
                let texel = texture.map_or([255; 4], |t| {
                    let at = [0, 1].map(|k| (a.uv[k] + u * (b.uv[k] - a.uv[k]) + v * (c.uv[k] - a.uv[k])).clamp(0.0, 1.0));
                    let [x, y] = [(at[0], t.width()), (at[1], t.height())].map(|(f, n)| ((f * n as f32) as u32).min(n - 1));
                    t.get_pixel(x, y).0
                });
                if texel[3] < 128 { continue; }
                sum += share * Vec3::from_array(m.tint) * Vec3::new(linear(texel[0]), linear(texel[1]), linear(texel[2]));
                area += share;
            }
        }
    }
    sum / f32::max(area, 1e-9)
}

/// The light leaves of this colour send back, by area and from all sides, in a
/// sun `sun` degrees up: `thin_foliage_lighting`, which reflects three quarters
/// and passes the rest, deeper in colour.
fn light_on<'a>(scene: &Scene, parts: impl Iterator<Item = Part<'a>>, colour: Vec3, sun: f32) -> f32 {
    /// Irradiance from the whole sky as a share of the direct beam's.
    const SKY: f32 = 0.2;
    const ROUND: usize = 16;
    let deep = colour.length_squared() / (colour.max_element() * colour.element_sum()).max(1e-9);
    let (y, r) = sun.to_radians().sin_cos();
    let (mut sum, mut area) = (0.0, 0.0);
    for part in parts.filter(|p| scene.materials[p.material as usize].layer >= 0) {
        for t in part.indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|k| &part.vertices[t[k] as usize]);
            let [p, q, s] = [a, b, c].map(|v| Vec3::from_array(v.pos));
            let share = (q - p).cross(s - p).length();
            let n = [a, b, c].map(|v| Vec3::from_array(v.normal)).iter().sum::<Vec3>().normalize_or_zero();
            let beam = (0..ROUND).map(|i| {
                let (sin, cos) = (i as f32 / ROUND as f32 * std::f32::consts::TAU).sin_cos();
                let d = n.dot(Vec3::new(r * cos, y, r * sin));
                0.75 * d.max(0.0) + 0.25 * deep * (-d).max(0.0)
            }).sum::<f32>() / ROUND as f32;
            sum += share * (beam + SKY * (0.75 * (0.5 + 0.5 * n.y) + 0.25 * (0.5 - 0.5 * n.y)));
            area += share;
        }
    }
    sum / f32::max(area, 1e-9)
}

fn load(scene: &mut Scene, name: &str, height: f32, dir: &Path, sun: f32) -> Result<Model, String> {
    let far;
    let near = if shrub(name) {
        far = forms(scene, &shrub_dir().join(format!("{name}.glb")), height)?;
        None
    } else {
        let near = forms(scene, &dir.join(format!("{name}.glb")), height)?;
        far = forms(scene, &dir.join(format!("{name}-low.glb")), height)?;
        Some(near)
    };
    for p in near.iter().flatten().chain(&far).flatten() {
        let m = &mut scene.materials[p.material as usize];
        if m.flags & THIN_FOLIAGE == 0 { continue; }
        m.metal = 1.0;
        let layer = m.layer;
        if !scene.halftone_layers.contains(&layer) { scene.halftone_layers.push(layer); }
    }
    let strips = woodland::terminal_lods(scene, &far, Some(Mode::Strips));
    // The strips shade a leaf by how far it hangs below the tip, in crown
    // widths: right for a round crown, but it leaves a slim conifer half as
    // bright as the model it follows. Keep that gradient and the model's mean
    // colour.
    let strip = strips.iter().flatten().next().ok_or_else(|| format!("{name}: no strips"))?.clusters[0].material as usize;
    let drawn = strips.iter().flatten().flat_map(|m| m.clusters.iter().map(move |c| (m, c))).map(|(m, c)| {
        let indices: Vec<u32> = m.tris[c.first_tri as usize..(c.first_tri + c.tri_count) as usize].iter()
            .flat_map(|t| [0, 8, 16].map(|s| m.cluster_verts[(c.first_vert + ((t >> s) & 255)) as usize])).collect();
        (m, indices)
    }).collect::<Vec<_>>();
    let strip_parts = || drawn.iter().map(|(m, indices)| Part { vertices: &m.vertices, indices, material: strip as u32 });
    let model_parts = || far.iter().flat_map(|form| parts(form));
    let (after, before) = (colour(scene, strip_parts()), colour(scene, model_parts()));
    // A strip's normals all look up, a model's leaves every way: of the same
    // colour in the same sun the strip is half as bright again.
    let light = light_on(scene, model_parts(), before, sun) / light_on(scene, strip_parts(), before, sun).max(1e-6);
    let gain = before.element_sum() / after.element_sum().max(1e-6) * light;
    scene.materials[strip].tint = [gain; 3];
    let mut canopy = None;
    let mut meshes = Vec::new();
    for (i, (far, strips)) in far.iter().zip(strips).enumerate() {
        let near = near.as_ref().map(|n| &n[i]);
        let strips = strips.ok_or_else(|| format!("{name}: no strips"))?;
        let atlas = scene.materials[strips.clusters[0].material as usize].layer;
        if !scene.halftone_layers.contains(&atlas) { scene.halftone_layers.push(atlas); }
        if canopy.is_none() { 
            canopy = tree_impostor::canopy(scene, &parts(far), &strips, i, woodland::VARIANTS)
                .map(|c| Canopy { colour: c.colour * gain, ..c });
        }
        let points: Vec<_> = near.into_iter().flatten().chain(far).flat_map(|p| &p.vertices).copied().collect();
        let sphere = render::cluster::bounding_sphere(&points);
        let light = ClusterMesh::build_fixed(&parts(far), sphere);
        let mesh = match near {
            Some(near) => ClusterMesh::build_fixed(&parts(near), sphere).with_coarse(light, height * HANDOFF),
            None => light,
        };
        let id = scene.add_mesh(&tree_impostor::attach(mesh, &[strips], |_| true));
        scene.register_tree_wind(id);
        meshes.push(id);
    }
    Ok(Model { meshes, canopy: canopy.ok_or_else(|| format!("{name}: no crown masks"))? })
}

impl CardForest {
    /// Load the models of these biomes and plant `roots`, before the renderer.
    /// `sun`: degrees above the horizon.
    pub(super) fn load(scene: &mut Scene, lands: &Lands, roots: &[WorldRoot], dir: &Path, sun: f32) -> Result<Self, String> {
        let mut names = Vec::new();
        let mut models = Vec::new();
        let mut species = Vec::new();
        for (name, recipe) in lands.species() {
            species.push(match model(name).or(shrub(name).then_some(name)) {
                None => None,
                Some(file) => Some(match names.iter().position(|n| *n == (file, recipe.height)) {
                    Some(i) => i,
                    None => {
                        names.push((file, recipe.height));
                        models.push(load(scene, file, recipe.height, dir, sun)?);
                        models.len() - 1
                    }
                }),
            });
        }
        if models.is_empty() { return Err("no card trees grow in this biome".into()); }
        // Trees on a ridge kilometres off still shade the valley.
        scene.sun_clipmap = true;
        // Room to fly from thin forest into dense: a full pool costs a rebuild.
        let planted = roots.iter().filter(|r| species.get(r.placement.variant).is_some_and(Option::is_some)).count();
        let trees = TreeSlots::new(scene, (planted * 2).max(16384));
        let shelters = lands.species().iter().map(|(name, _)| !shrub(name)).collect();
        let mut forest = Self { species, shelters, models, trees, scene: Scene::default() };
        forest.place(scene, roots)?;
        Ok(forest)
    }

    /// The crowns the terrain paints, for a biome's trees in placement order.
    pub(super) fn canopy(&self, weights: &[f32]) -> Option<Vec<(Canopy, f32)>> {
        weights.iter().enumerate().map(|(i, &w)| Some((self.models[(*self.species.get(i)?)?].canopy, w))).collect()
    }

    /// Keep what later planting needs. Call once the renderer has the scene.
    pub(super) fn install(&mut self, scene: &mut Scene) {
        self.scene.instances = std::mem::take(&mut scene.instances);
        self.scene.meshes = std::mem::take(&mut scene.meshes);
    }

    pub(super) fn fits(&self, roots: &[WorldRoot]) -> bool { roots.len() <= self.trees.pool.capacity() }

    /// Replant on a worker. Trees that stay keep their slot and history.
    pub(super) fn replant(&mut self, roots: &[WorldRoot]) -> Result<(), String> {
        let mut scene = std::mem::take(&mut self.scene);
        let placed = self.place(&mut scene, roots);
        self.scene = scene;
        placed
    }

    fn place(&mut self, scene: &mut Scene, roots: &[WorldRoot]) -> Result<(), String> {
        let cell = |p: Vec3| (Vec2::new(p.x, p.z) / NEIGHBOUR).floor().as_ivec2();
        let mut crowd: HashMap<IVec2, u32> = HashMap::new();
        for r in roots.iter().filter(|r| self.shelters.get(r.placement.variant) == Some(&true)) { *crowd.entry(cell(r.placement.pos)).or_default() += 1; }
        for r in roots {
            let p = &r.placement;
            let Some(Some(model)) = self.species.get(p.variant) else { continue };
            let near: u32 = (-1..=1).flat_map(|x| (-1..=1).map(move |y| IVec2::new(x, y)))
                .filter_map(|d| crowd.get(&(cell(p.pos) + d))).sum();
            let exposure = 1.0 - near.saturating_sub(1) as f32 / 8.0;
            let mesh = self.models[*model].meshes[woodland::variant(p.pos.x, p.pos.z, exposure)];
            self.trees.plant(scene, r.id, mesh, false, || {
                Affine3A::from_scale_rotation_translation(Vec3::splat(p.scale), Quat::from_rotation_y(p.yaw), p.pos)
            });
        }
        self.trees.finish(scene)
    }

    /// Upload the slots the last planting changed.
    pub(super) fn flush(&mut self, gpu: &Gpu, renderer: &Renderer) -> Result<(), String> {
        self.trees.pool.flush(gpu, renderer, &self.scene)?;
        renderer.invalidate_shadow();
        Ok(())
    }
}

impl CardForest {
    /// Move single trees (felling.rs). One write each: their slots lie apart.
    pub(super) fn pose(&mut self, gpu: &Gpu, renderer: &Renderer, trees: &[(u64, Affine3A)]) -> Result<(), String> {
        for &(id, xf) in trees {
            if self.trees.pose(&mut self.scene, id, xf) { self.trees.pool.flush(gpu, renderer, &self.scene)?; }
        }
        Ok(())
    }
}

/// The far edge follows the camera, whatever the worker is doing.
pub(super) fn follow(fade: &mut StripFade, gpu: &Gpu, renderer: &Renderer, eye: Vec3) -> Result<(), String> {
    if let Some((i, material)) = fade.move_to([eye.x, eye.z]) { renderer.update_materials(gpu, i, &[material])?; }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use render::foliage_runtime::RootPlacement;

    #[test]
    fn replanting_keeps_the_slots_of_trees_that_stay() {
        let lands = super::super::Fly::unbuilt(1, super::super::DEFAULT_STYLE, super::super::World::default()).lands();
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/sideways/assets/trees/cards");
        let shrub = lands.species().iter().position(|(n, _)| shrub(n)).unwrap();
        let root = |i: u64| WorldRoot { id: i, placement: RootPlacement {
            pos: Vec3::new(i as f32 * 9.0, 0.0, 0.0), scale: 1.0, yaw: 0.0, up: Vec3::Y, variant: if i == 3 { shrub } else { 0 } } };
        let mut scene = Scene::default();
        let mut forest = CardForest::load(&mut scene, &lands, &(0..10).map(root).collect::<Vec<_>>(), &dir, 28.0).unwrap();
        assert!(!scene.halftone_layers.is_empty());
        assert_eq!(forest.trees.pool.len(), 10, "nine trees and a shrub");
        let at = |s: &Scene, x: f32| s.instances.iter().position(|i| i.cluster_count > 0 && i.rows[0][3] == x);
        let before: Vec<_> = (5..10).map(|i| at(&scene, i as f32 * 9.0).unwrap()).collect();
        forest.install(&mut scene);
        forest.replant(&(5..15).map(root).collect::<Vec<_>>()).unwrap();
        assert_eq!(forest.trees.pool.len(), 10, "the shrub went with its cell");
        assert_eq!((5..10).map(|i| at(&forest.scene, i as f32 * 9.0).unwrap()).collect::<Vec<_>>(), before);
        assert_eq!(at(&forest.scene, 0.0), None);
        // The strips are as light as the model they follow: more tint, for the
        // shade in their atlas, less than their colour alone would ask.
        let dimmed = scene.materials.iter().enumerate().filter(|(i, _)| tree_impostor::is_material(&scene, *i as u32));
        assert!(dimmed.map(|(_, m)| m.tint[0]).all(|gain| (1.0..2.2).contains(&gain)));
        // A felled tree keeps its lie when its neighbours are replanted.
        let lie = Affine3A::from_translation(Vec3::new(1.0, 2.0, 3.0));
        assert!(forest.trees.pose(&mut forest.scene, 7, lie) && !forest.trees.pose(&mut forest.scene, 99, lie));
        forest.replant(&(5..15).map(root).collect::<Vec<_>>()).unwrap();
        assert!(at(&forest.scene, 1.0).is_some() && at(&forest.scene, 63.0).is_none());
        // Crowns for the terrain, one per placed species.
        let canopy = forest.canopy(&[1.0]).unwrap()[0].0;
        assert!((canopy.height / lands.species()[0].1.height - 1.0).abs() < 0.1 && canopy.area > 2.0, "{} m, {} m2", canopy.height, canopy.area);
        assert!(canopy.colour.y > canopy.colour.x && canopy.colour.y > canopy.colour.z);
    }
}
