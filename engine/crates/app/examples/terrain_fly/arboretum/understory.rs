//! Low plants around the flight camera. Keep cell identity across moves
//! so overlapping patches retain their slots, poses and wind history.
use app::Frame;
use glam::{Affine3A, Quat, Vec2};
use render::{
    Scene,
    biome::Biome,
    forest_field::handover,
    placement::{self, Instance, TerrainWorld},
    plant_recipe::{BuildOptions, FoliageKind},
    plant_species,
    scene::GeometryCategory,
    slots::{SlotId, Slots},
    terrain_field::Style,
    understory::{add_flower_patch, add_shrub},
};
use std::collections::BTreeMap;

const RANGE: f32 = 30.;
const MARGIN: f32 = 6.;

pub struct Understory {
    shrubs: [[usize; 2]; 2],
    flowers: [usize; 3],
    slots: Slots,
    sites: Vec<(Instance, Option<SlotId>)>,
    patch: Option<(u32, Style, Vec2)>,
    shown: Option<(Vec2, f32, f32)>,
}

fn shrub(scene: &mut Scene, name: &str) -> Result<[usize; 2], String> {
    let mut recipe = plant_species::named(name).ok_or("Missing understory recipe")?;
    // Short, young specimens with fewer tiers around the flight path.
    recipe.tiers = 3;
    recipe.branches_per_tier = 4;
    recipe.sprays_per_branch = recipe.sprays_per_branch.min(20);
    let meshes = add_shrub(scene, &recipe, BuildOptions::new(37))?;
    let dormant = if recipe.foliage == FoliageKind::Needle {
        meshes.leafy
    } else {
        meshes.wood
    };
    Ok([meshes.leafy, dormant])
}

fn sites(seed: u32, mut style: Style, centre: Vec2) -> Vec<Instance> {
    style.forest_slopes = super::SLOPES;
    let land = TerrainWorld {
        seed,
        style: &style,
        constraints: None,
    };
    let mut biome = Biome::named("temperate").unwrap();
    // Use the woodland edge rule with shrub variants numbered from zero.
    biome.flora.trees.fill(("", 0.));
    biome.flora.shrub_density = 0.38;
    let mut rules = biome.rules();
    rules.insert(0, placement::tree_rule(1.));
    let mut flowers = placement::flower_rule();
    flowers.cell = 2.5;
    rules.push(flowers);
    let mut plants = placement::place(&rules, &land, centre, RANGE + MARGIN);
    plants.retain(|p| {
        let across = p.pos.x.powi(2) + (p.pos.z - p.pos.z.clamp(0., 20.)).powi(2);
        p.rule != placement::TREE && (p.rule == placement::FLOWERS || across > 9.)
    });
    plants
}

impl Understory {
    pub fn load(scene: &mut Scene) -> Result<Self, String> {
        let shrubs = [shrub(scene, "shrub")?, shrub(scene, "juniper")?];
        let flowers = [[0.86, 0.81, 0.66], [0.92, 0.59, 0.04], [0.34, 0.20, 0.61]]
            .map(|tint| add_flower_patch(scene, tint));
        // At most one shrub and one patch per cell, including the margin.
        let side = (2. * (RANGE + MARGIN) / 2.5).ceil() as usize + 1;
        let slots = Slots::reserve(scene, 2 * side * side);
        scene.set_instance_categories(
            slots.first..slots.first + slots.capacity(),
            GeometryCategory::Trees,
        );
        Ok(Self {
            shrubs,
            flowers,
            slots,
            sites: Vec::new(),
            patch: None,
            shown: None,
        })
    }

    pub fn update(
        &mut self,
        frame: &Frame,
        scene: &mut Scene,
        seed: u32,
        style: Style,
        centre: Vec2,
        density: f32,
        winter: f32,
    ) -> Result<(), String> {
        self.bind(scene, seed, style, centre, density, winter)?;
        self.slots.flush(
            frame.gpu,
            frame.renderer().ok_or("Missing arboretum renderer")?,
            scene,
        )
    }

    fn bind(
        &mut self,
        scene: &mut Scene,
        seed: u32,
        style: Style,
        centre: Vec2,
        density: f32,
        winter: f32,
    ) -> Result<(), String> {
        if density == 0. {
            if self.slots.is_empty() {
                return Ok(());
            }
            self.slots.clear(scene);
            self.sites.clear();
            self.patch = None;
        } else {
            if self
                .patch
                .is_none_or(|(s, st, p)| s != seed || st != style || p.distance(centre) > MARGIN)
            {
                let mut old: BTreeMap<_, _> = self
                    .sites
                    .drain(..)
                    .filter_map(|(p, slot)| slot.map(|s| (p.id, s)))
                    .collect();
                self.sites = sites(seed, style, centre)
                    .into_iter()
                    .map(|p| (p, old.remove(&p.id)))
                    .collect();
                for slot in old.into_values() {
                    self.slots.remove(scene, slot);
                }
                self.patch = Some((seed, style, centre));
            } else if self.shown.is_some_and(|(p, d, w)| {
                p.distance_squared(centre) < 0.04 && d == density && w == winter
            }) {
                return Ok(());
            }
            for (p, slot) in &mut self.sites {
                let hash = super::site_hash(p.id);
                let distance = Vec2::new(p.pos.x, p.pos.z).distance(centre);
                let mut size = handover(distance, 17., RANGE);
                let mesh = if p.rule == placement::FLOWERS {
                    size *= handover(winter, 0.12, 0.56);
                    self.flowers[p.variant as usize]
                } else {
                    size *= 0.45;
                    let bare = winter > 0.45 + 0.5 * (hash >> 16) as f32 / 65536.;
                    self.shrubs[p.variant as usize][usize::from(bare)]
                };
                if size < 0.035 || (hash & 65535) as f32 >= density * 65536. {
                    if let Some(id) = slot.take() {
                        self.slots.remove(scene, id);
                    }
                    continue;
                }
                let xf = Affine3A::from_scale_rotation_translation(
                    p.scale * size,
                    Quat::from_rotation_y(p.yaw),
                    p.pos,
                );
                if let Some(id) = *slot {
                    self.slots.set(scene, id, mesh, xf);
                } else {
                    *slot = Some(
                        self.slots
                            .add(scene, mesh, xf)
                            .ok_or("No understory slot")?,
                    );
                }
            }
        }
        self.shown = Some((centre, density, winter));
        Ok(())
    }
}

#[test]
fn understory_is_present_in_the_swiss_opening_and_clears_for_inspection() {
    let mut scene = Scene::default();
    let mut plants = Understory::load(&mut scene).unwrap();
    let centre = Vec2::new(0., 15.);
    let style = Style::swiss();
    plants
        .bind(&mut scene, 115, style, centre, 0.70, 0.)
        .unwrap();
    let shrubs = plants
        .sites
        .iter()
        .filter(|(p, slot)| p.rule == render::biome::SHRUB && slot.is_some())
        .count();
    eprintln!(
        "Swiss opening, 70% understory: {shrubs} shrubs, {} flower patches",
        plants.slots.len() - shrubs
    );
    assert!(shrubs > 0);
    let occupied = plants.slots.len();
    let capacity = scene.instances.len();
    plants
        .bind(&mut scene, 115, style, centre, 0.70, 1.)
        .unwrap();
    assert_eq!(plants.slots.len(), shrubs);
    plants.bind(&mut scene, 115, style, centre, 0., 0.).unwrap();
    assert!(plants.slots.is_empty());
    plants
        .bind(&mut scene, 115, style, centre, 0.70, 0.)
        .unwrap();
    assert_eq!(plants.slots.len(), occupied);
    assert_eq!(scene.instances.len(), capacity);
}
