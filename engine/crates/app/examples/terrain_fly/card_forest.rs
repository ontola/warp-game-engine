//! The biome's forest as baked card trees (KERN_FOREST_CARDS=1): the same
//! trees on the same spots as the GPU forest, drawn as ordinary instances of
//! Sideways' woodland models. A tree is 680 to 1800 triangles, then the phone
//! model (109 to 190), then strips (24 at most), which dissolve into the
//! painted forest. No voxels, branch selection or paging run at all.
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

/// Beyond this the terrain paints the forest. A 12 m tree is then about 15
/// pixels tall at 1440p.
pub(super) const RADIUS: f32 = 1200.0;
/// Error of the phone model as a share of the tree's height.
const HANDOFF: f32 = 0.02;
/// Trees within this distance shelter each other.
const NEIGHBOUR: f32 = 8.0;

pub(super) fn wanted() -> bool { render::switches::FOREST_CARDS.on() }

/// The model that stands in for a species. Shrubs have none yet.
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

fn load(scene: &mut Scene, name: &str, height: f32, dir: &Path) -> Result<Model, String> {
    let near = forms(scene, &dir.join(format!("{name}.glb")), height)?;
    let far = forms(scene, &dir.join(format!("{name}-low.glb")), height)?;
    for p in near.iter().chain(&far).flatten() {
        let m = scene.materials[p.material as usize];
        if m.flags & THIN_FOLIAGE != 0 && !scene.halftone_layers.contains(&m.layer) { scene.halftone_layers.push(m.layer); }
    }
    let strips = woodland::terminal_lods(scene, &far, Some(Mode::Strips));
    let mut canopy = None;
    let mut meshes = Vec::new();
    for (i, ((near, far), strips)) in near.iter().zip(&far).zip(strips).enumerate() {
        let strips = strips.ok_or_else(|| format!("{name}: no strips"))?;
        let atlas = scene.materials[strips.clusters[0].material as usize].layer;
        if !scene.halftone_layers.contains(&atlas) { scene.halftone_layers.push(atlas); }
        if canopy.is_none() { canopy = tree_impostor::canopy(scene, &parts(far), &strips, i, woodland::VARIANTS); }
        let points: Vec<_> = near.iter().chain(far).flat_map(|p| &p.vertices).copied().collect();
        let sphere = render::cluster::bounding_sphere(&points);
        let mesh = ClusterMesh::build_fixed(&parts(near), sphere).with_coarse(ClusterMesh::build_fixed(&parts(far), sphere), height * HANDOFF);
        let id = scene.add_mesh(&tree_impostor::attach(mesh, &[strips], |_| true));
        scene.register_tree_wind(id);
        meshes.push(id);
    }
    Ok(Model { meshes, canopy: canopy.ok_or_else(|| format!("{name}: no crown masks"))? })
}

impl CardForest {
    /// Load the models of these biomes and plant `roots`, before the renderer.
    pub(super) fn load(scene: &mut Scene, lands: &Lands, roots: &[WorldRoot], dir: &Path) -> Result<Self, String> {
        let mut names = Vec::new();
        let mut models = Vec::new();
        let mut species = Vec::new();
        for (name, recipe) in lands.species() {
            species.push(match model(name) {
                None => None,
                Some(file) => Some(match names.iter().position(|n| *n == (file, recipe.height)) {
                    Some(i) => i,
                    None => {
                        names.push((file, recipe.height));
                        models.push(load(scene, file, recipe.height, dir)?);
                        models.len() - 1
                    }
                }),
            });
        }
        if models.is_empty() { return Err("no card trees grow in this biome".into()); }
        // Room to fly from thin forest into dense: a full pool costs a rebuild.
        let planted = roots.iter().filter(|r| species.get(r.placement.variant).is_some_and(Option::is_some)).count();
        let trees = TreeSlots::new(scene, (planted * 2).max(16384));
        let mut forest = Self { species, models, trees, scene: Scene::default() };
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
        for r in roots { *crowd.entry(cell(r.placement.pos)).or_default() += 1; }
        for r in roots {
            let p = &r.placement;
            let Some(Some(model)) = self.species.get(p.variant) else { continue };
            let near: u32 = (-1..=1).flat_map(|x| (-1..=1).map(move |y| IVec2::new(x, y)))
                .filter_map(|d| crowd.get(&(cell(p.pos) + d))).sum();
            let exposure = 1.0 - (near - 1) as f32 / 8.0;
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
        let shrub = lands.species().iter().position(|(n, _)| model(n).is_none()).unwrap();
        let root = |i: u64| WorldRoot { id: i, placement: RootPlacement {
            pos: Vec3::new(i as f32 * 9.0, 0.0, 0.0), scale: 1.0, yaw: 0.0, up: Vec3::Y, variant: if i == 3 { shrub } else { 0 } } };
        let mut scene = Scene::default();
        let mut forest = CardForest::load(&mut scene, &lands, &(0..10).map(root).collect::<Vec<_>>(), &dir).unwrap();
        assert!(!scene.halftone_layers.is_empty());
        assert_eq!(forest.trees.pool.len(), 9, "a shrub without a model takes no slot");
        let at = |s: &Scene, x: f32| s.instances.iter().position(|i| i.cluster_count > 0 && i.rows[0][3] == x);
        let before: Vec<_> = (5..10).map(|i| at(&scene, i as f32 * 9.0).unwrap()).collect();
        forest.install(&mut scene);
        forest.replant(&(5..15).map(root).collect::<Vec<_>>()).unwrap();
        assert_eq!(forest.trees.pool.len(), 10);
        assert_eq!((5..10).map(|i| at(&forest.scene, i as f32 * 9.0).unwrap()).collect::<Vec<_>>(), before);
        assert_eq!(at(&forest.scene, 0.0), None);
        // Crowns for the terrain, one per placed species.
        let canopy = forest.canopy(&[1.0]).unwrap()[0].0;
        assert!((canopy.height / lands.species()[0].1.height - 1.0).abs() < 0.1 && canopy.area > 2.0, "{} m, {} m2", canopy.height, canopy.area);
        assert!(canopy.colour.y > canopy.colour.x && canopy.colour.y > canopy.colour.z);
    }
}
