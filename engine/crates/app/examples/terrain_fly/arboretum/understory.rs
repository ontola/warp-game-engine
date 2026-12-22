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
use std::{
    collections::BTreeMap,
    sync::mpsc::{Receiver, TryRecvError, channel},
};

const SHRUB_RANGE: f32 = 76.;
const FLOWER_RANGE: f32 = 58.;
const STEP: f32 = 8.;
const MARGIN: f32 = 2. * STEP;
const FLOWER_CELL: f32 = 2.5;
const SHRUB_SCALE: f32 = 0.45;
const MIN_SCALE: f32 = 0.005;

// Keep even the smallest plants at full size through the last live
// grass (36 m). Spread the outer taper by site so it does not trace
// a ring around the camera. The two hash halves also drive density
// and winter foliage, so use a separate mix for the distance.
fn visibility(distance: f32, flower: bool, hash: u32) -> f32 {
    let spread = (hash.wrapping_mul(0x85eb_ca6b) >> 16) as f32 / 65536.;
    let (end, width) = if flower {
        (FLOWER_RANGE - 6. * spread, 16.)
    } else {
        (SHRUB_RANGE - 8. * spread, 26.)
    };
    handover(distance, end - width, end)
}

pub struct Understory {
    shrubs: [[usize; 2]; 2],
    flowers: [usize; 3],
    slots: Slots,
    sites: Vec<(Instance, Option<SlotId>)>,
    patch: Option<(u32, Style, Vec2)>,
    pending: Option<Receiver<(Vec2, Vec<Instance>)>>,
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
    flowers.cell = FLOWER_CELL;
    rules.push(flowers);
    let mut plants = placement::place(&rules, &land, centre, SHRUB_RANGE + MARGIN);
    plants.retain(|p| match p.rule {
        placement::TREE => false,
        placement::FLOWERS => {
            Vec2::new(p.pos.x, p.pos.z).distance_squared(centre) <= (FLOWER_RANGE + MARGIN).powi(2)
        }
        _ => p.pos.x.powi(2) + (p.pos.z - p.pos.z.clamp(0., 20.)).powi(2) > 9.,
    });
    plants
}

impl Understory {
    pub fn load(scene: &mut Scene) -> Result<Self, String> {
        let shrubs = [shrub(scene, "shrub")?, shrub(scene, "juniper")?];
        let flowers = [[0.86, 0.81, 0.66], [0.92, 0.59, 0.04], [0.34, 0.20, 0.61]]
            .map(|tint| add_flower_patch(scene, tint));
        // One plant per jittered cell. Both grids have at least the
        // flower spacing. Allow the two partial cells along each axis.
        let cells = |range: f32| {
            let side = (2. * (range + MARGIN) / FLOWER_CELL).ceil() as usize + 1;
            side * side
        };
        let slots = Slots::reserve(scene, cells(SHRUB_RANGE) + cells(FLOWER_RANGE));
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
            pending: None,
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

    // Start the next disc halfway through the overlap. If the camera
    // teleports, sample immediately so no empty ring is ever drawn.
    fn next_patch(
        &mut self,
        seed: u32,
        style: Style,
        centre: Vec2,
    ) -> Option<(Vec2, Vec<Instance>)> {
        if self.patch.is_none_or(|(s, st, p)| {
            s != seed || st != style || p.distance_squared(centre) > MARGIN * MARGIN
        }) {
            self.pending = None;
            return Some((centre, sites(seed, style, centre)));
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok((at, plants)) if at.distance_squared(centre) <= MARGIN * MARGIN => {
                    self.pending = None;
                    return Some((at, plants));
                }
                Err(TryRecvError::Empty) => return None,
                _ => self.pending = None,
            }
        }
        if self
            .patch
            .is_some_and(|(_, _, p)| p.distance_squared(centre) > STEP * STEP)
        {
            let (tx, rx) = channel();
            super::super::background(move || {
                let _ = tx.send((centre, sites(seed, style, centre)));
            });
            self.pending = Some(rx);
        }
        None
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
            if self.patch.is_none() {
                return Ok(());
            }
            self.slots.clear(scene);
            self.sites.clear();
            self.patch = None;
            self.pending = None;
        } else {
            if let Some((at, plants)) = self.next_patch(seed, style, centre) {
                let mut old: BTreeMap<_, _> = self
                    .sites
                    .drain(..)
                    .filter_map(|(p, slot)| slot.map(|s| (p.id, s)))
                    .collect();
                self.sites = plants.into_iter().map(|p| (p, old.remove(&p.id))).collect();
                for slot in old.into_values() {
                    self.slots.remove(scene, slot);
                }
                self.patch = Some((seed, style, at));
            } else if self.shown.is_some_and(|(p, d, w)| {
                p.distance_squared(centre) < 0.04 && d == density && w == winter
            }) {
                return Ok(());
            }
            for (p, slot) in &mut self.sites {
                let hash = super::site_hash(p.id);
                let distance = Vec2::new(p.pos.x, p.pos.z).distance(centre);
                let flower = p.rule == placement::FLOWERS;
                let mut size = visibility(distance, flower, hash);
                let mesh = if flower {
                    size *= handover(winter, 0.12, 0.56);
                    self.flowers[p.variant as usize]
                } else {
                    size *= SHRUB_SCALE;
                    let bare = winter > 0.45 + 0.5 * (hash >> 16) as f32 / 65536.;
                    self.shrubs[p.variant as usize][usize::from(bare)]
                };
                // Keep the last sliver well into the outer taper.
                // A 0.035 cutoff drops shrubs at 8% of their full size.
                if size < MIN_SCALE || (hash & 65535) as f32 >= density * 65536. {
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

#[test]
fn small_plants_are_full_size_before_the_grass_and_stay_put_on_a_patch_swap() {
    let mut scene = Scene::default();
    let mut plants = Understory::load(&mut scene).unwrap();
    let start = Vec2::new(1393.572, -1549.1415);
    let style = Style::swiss();
    plants
        .bind(&mut scene, 115, style, start, 0.70, 0.)
        .unwrap();

    // Follow the same plants from beyond the old 30 m cutoff. Move
    // towards them so they stay in the full-size part of both discs.
    let mut tracked = BTreeMap::new();
    let mut counts = [0; 2];
    for (p, slot) in &plants.sites {
        let offset = Vec2::new(p.pos.x, p.pos.z) - start;
        if offset.x < 10. || !(30.0..=36.0).contains(&offset.length()) {
            continue;
        }
        let Some(id) = *slot else { continue };
        let flower = p.rule == placement::FLOWERS;
        let instance = scene.instances[plants.slots.instance(id)];
        let scale = if flower { 1. } else { SHRUB_SCALE };
        assert!((instance.rows[1][1] - p.scale.y * scale).abs() < 1e-5);
        tracked.insert(p.id, (id, instance.rows));
        counts[usize::from(flower)] += 1;
    }
    assert!(
        counts.iter().all(|&n| n > 0),
        "shrubs and flowers: {counts:?}"
    );

    // Deliver a ready patch without relying on worker scheduling.
    let next = start + Vec2::X * (STEP + 1.);
    let (tx, rx) = channel();
    tx.send((next, sites(115, style, next))).unwrap();
    plants.pending = Some(rx);
    plants.bind(&mut scene, 115, style, next, 0.70, 0.).unwrap();
    assert_eq!(plants.patch.unwrap().2, next);
    for (p, slot) in &plants.sites {
        if let Some((id, rows)) = tracked.remove(&p.id) {
            assert_eq!(*slot, Some(id));
            assert_eq!(scene.instances[plants.slots.instance(id)].rows, rows);
        }
    }
    assert!(tracked.is_empty());
}

#[test]
fn outer_taper_is_gradual_for_both_plant_sizes() {
    for (flower, full, far) in [(true, 36., 58.), (false, 42., 76.)] {
        let mut distinct = false;
        for hash in (0..64).map(super::site_hash) {
            let at = |d| {
                let fraction = visibility(d, flower, hash);
                let scale = if flower { 1. } else { SHRUB_SCALE };
                if fraction * scale < MIN_SCALE {
                    0.
                } else {
                    fraction
                }
            };
            assert_eq!(at(full), 1.);
            assert_eq!(at(far), 0.);
            let middle = (full + far) * 0.5;
            assert!(at(middle) > 0. && at(middle) < 1.);
            distinct |= at(middle) != visibility(middle, flower, 0);
            // 15 m/s at 60 Hz, including the slot removal threshold.
            for i in (full as i32 * 4)..(far as i32 * 4) {
                let d = i as f32 * 0.25;
                let step = at(d) - at(d + 0.25);
                assert!((0.0..0.025).contains(&step));
            }
        }
        assert!(distinct);
    }
}
