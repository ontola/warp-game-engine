//! Which optional parts of the shade shader a scene can reach. The main
//! shade pipeline is specialised with these as WGSL override constants, so a
//! scene without cars, terrain, grass, tracks or foliage never compiles that
//! code (about half the shade pipeline's compile time for a plain scene).
//!
//! Every feature is derived from data that is fixed for the renderer's life:
//! the scene's materials and the experimental resources chosen at
//! construction. A disabled feature is exactly the path the shader would
//! have taken anyway, so images do not change. `KERN_SHADE_FEATURES=all`
//! restores the unspecialised pipeline for comparisons.
use crate::scene::{Scene, ALPHA_TEST, CAR_MASK, GRASS, HAIR, SKIN, LAVA, ROAD, ROCK, SURFACE, TERRAIN, THIN_FOLIAGE, TRIPLANAR, BARK_LAYER};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShadeFeatures {
    /// Quality requested by the scene for game-authored materials.
    pub low_surface_detail: bool,
    /// Procedural car surfaces and lamp emission (`Scene::car_materials`).
    pub cars: bool,
    /// Grass lighting (GRASS materials).
    pub grass: bool,
    /// The far grass field's sun transmittance onto GRASS, TERRAIN and ROAD
    /// receivers (its optics are empty without the field).
    pub grass_shade: bool,
    /// Tyre tracks on TERRAIN or ROAD materials.
    pub tracks: bool,
    /// Experimental world terrain sun visibility.
    pub world_terrain: bool,
    /// Experimental paged foliage sun visibility.
    pub foliage_pages: bool,
    /// Procedural meadow substrate tint.
    pub meadow: bool,
    /// Terrain layer shading (TERRAIN materials).
    pub terrain: bool,
    /// Needle and leaf lighting (THIN_FOLIAGE or ALPHA_TEST materials).
    pub foliage: bool,
    /// Procedural rock and lava surfaces (ROCK or LAVA materials).
    pub procedural: bool,
    /// The indoor irradiance volume (`Scene::reserve_irradiance_volume`).
    pub irradiance: bool,
    /// Ground colours per region in the procedural terrain's style blocks
    /// (procedural_terrain::region_ground).
    pub field_regions: bool,
    /// Roads drawn into the procedural terrain's pixels
    /// (procedural_terrain::road_surface).
    pub field_roads: bool,
    /// Skin and hair lighting (SKIN or HAIR materials).
    pub skin_hair: bool,
    /// The dirt and asphalt road surface (ROAD materials).
    pub road: bool,
    /// Procedural bark (`BARK_LAYER` materials).
    pub bark: bool,
    /// Textures projected along the world axes (TRIPLANAR materials).
    pub triplanar: bool,
}

/// The style blocks of the procedural terrain materials (TERRAIN | SURFACE
/// with a negative scale, terrain_surface.wgsl field_ground and road_at).
pub fn field_style_blocks(scene: &Scene) -> Vec<usize> {
    let mut blocks: Vec<usize> = scene.materials.iter()
        .filter(|m| m.flags & (TERRAIN | SURFACE) == TERRAIN | SURFACE && m.scale < 0.0)
        .map(|m| (-m.scale - 1.0).round() as usize).collect();
    blocks.sort_unstable();
    blocks.dedup();
    blocks
}

/// Region ground pointer of a style block (its GroundStyle's reserved.x).
pub const REGION_WORD: usize = 6;
/// Road data pointer of a style block (its far forest params' metal).
pub const ROAD_WORD: usize = 2;

/// How many features [`ShadeFeatures::roundable`] lists: foliage,
/// irradiance, skin_hair, cars, tracks, terrain, grass.
pub const ROUNDABLE: usize = 7;

/// The fixed feature profiles, smallest first, each holding the one before
/// (KERN_SHADE_PROFILES; shared-shade-plan.md step 4), over the roundable
/// features in [`ShadeFeatures::roundable`] order. Every profile is a set of
/// shade kernels the room may have to warm, so the list stays short.
/// - `base`: foliage, the irradiance volume, skin and hair. The room's own
///   scene (foliage, irradiance) and every Luau game without vehicles or
///   terrain land here.
///
/// A scene with a feature no profile has (cars, tyre tracks, terrain,
/// grass: Sideways) keeps its exact features. A `vehicles` profile with
/// everything on had one game in it, so it shared nothing, and its bigger
/// kernels made Sideways' first frame in Chromium on an RTX 5070 Ti about
/// 40 s slower (100 to 108 s before, 138 to 151 s with it, 10 December
/// 2026).
pub const PROFILES: [(&str, [bool; ROUNDABLE]); 1] = [
    ("base", [true, true, true, false, false, false, false]),
];

/// Whether the shade constants use [`ShadeFeatures::profile`] instead of
/// the scene's exact features: `KERN_SHADE_PROFILES=1`/`0` forces it; by
/// default on in a browser (wasm32) and with the compact shade, where a
/// kernel shared with the room or another game saves a cold compile, and
/// off for the native full shade, which wants the leanest kernel and has a
/// disk pipeline cache.
pub fn profiles_on(compact_shade: bool) -> bool {
    if crate::switches::SHADE_PROFILES.on() { return true; }
    if crate::switches::SHADE_PROFILES.off() { return false; }
    cfg!(target_arch = "wasm32") || compact_shade
}

impl ShadeFeatures {
    pub const ALL: Self = Self { low_surface_detail: false, cars: true, grass: true, grass_shade: true, tracks: true, world_terrain: true, foliage_pages: true, meadow: true, terrain: true, foliage: true, procedural: true, irradiance: true, field_regions: true, field_roads: true, skin_hair: true, road: true, bark: true, triplanar: true };

    pub fn for_scene(scene: &Scene, world_terrain: bool, foliage_pages: bool, meadow: bool) -> Self {
        let low_surface_detail = scene.graphics.low_surface_detail;
        if crate::switches::SHADE_FEATURES.is("all") { return Self { low_surface_detail, ..Self::ALL }; }
        let any = |mask: u32| scene.materials.iter().any(|m| m.flags & mask != 0);
        // KERN_SHADE_FEATURES=-foliage,-procedural,...: compile those out even
        // where the scene has such materials (to time what each one costs).
        let off = crate::switches::SHADE_FEATURES.get().unwrap_or_default();
        let off = |name: &str| off.split(',').any(|f| f.trim() == format!("-{name}"));
        let mut features = Self {
            low_surface_detail,
            cars: !scene.car_materials.is_empty() || any(CAR_MASK),
            grass: any(GRASS),
            grass_shade: any(GRASS | TERRAIN | ROAD) && scene.far_grass.is_some(),
            tracks: any(TERRAIN | ROAD),
            world_terrain,
            foliage_pages,
            meadow,
            terrain: any(TERRAIN),
            foliage: any(THIN_FOLIAGE | ALPHA_TEST),
            procedural: any(ROCK | LAVA),
            irradiance: scene.irradiance_volume.is_some() || scene.irradiance_atlas.is_some(),
            field_regions: field_style_blocks(scene).iter().any(|&b| scene.materials.get(b + REGION_WORD).is_some_and(|m| m.roughness >= 0.5)),
            field_roads: field_style_blocks(scene).iter().any(|&b| scene.materials.get(b + ROAD_WORD).is_some_and(|m| m.metal >= 0.5)),
            skin_hair: any(SKIN | HAIR),
            road: any(ROAD),
            bark: scene.materials.iter().any(|m| m.layer == BARK_LAYER),
            triplanar: any(TRIPLANAR),
        };
        if off("cars") { features.cars = false; }
        if off("foliage") { features.foliage = false; }
        if off("procedural") { features.procedural = false; }
        if off("skin_hair") { features.skin_hair = false; }
        if off("irradiance") { features.irradiance = false; }
        features
    }

    /// For the constants only: `KERN_SHADE_FEATURES=+cars,+terrain,...`
    /// compiles those paths in although the scene cannot reach them, while
    /// the renderer keeps deciding passes from the scene's exact features
    /// (as with a profile), to check that a feature is image neutral.
    pub fn with_forced(mut self) -> Self {
        let on = crate::switches::SHADE_FEATURES.get().unwrap_or_default();
        for name in on.split(',').filter_map(|f| f.trim().strip_prefix('+')) {
            match name {
                "cars" => self.cars = true, "grass" => self.grass = true, "grass_shade" => self.grass_shade = true,
                "tracks" => self.tracks = true, "world_terrain" => self.world_terrain = true,
                "foliage_pages" => self.foliage_pages = true, "meadow" => self.meadow = true,
                "terrain" => self.terrain = true, "foliage" => self.foliage = true, "procedural" => self.procedural = true,
                "irradiance" => self.irradiance = true, "field_regions" => self.field_regions = true,
                "field_roads" => self.field_roads = true, "skin_hair" => self.skin_hair = true,
                "road" => self.road = true, "bark" => self.bark = true, "triplanar" => self.triplanar = true,
                _ => {}
            }
        }
        self
    }

    /// The features a profile may turn on although the scene lacks them:
    /// those the shader reaches only through a material flag of that
    /// feature (or an irradiance volume), so with no such material (or no
    /// volume) the enabled path is never taken and the picture is the same.
    /// The rest stay exactly as the scene has them: `grass_shade`,
    /// `world_terrain`, `foliage_pages` and `meadow` read resources made for
    /// the scene, the field features read the terrain's style blocks,
    /// `low_surface_detail` is a quality choice, and `procedural` also lights
    /// molten debris by an instance flag (shade.wgsl, MOLTEN_DEBRIS) that no
    /// material announces.
    pub fn roundable(&self) -> [bool; ROUNDABLE] {
        [self.foliage, self.irradiance, self.skin_hair, self.cars, self.tracks, self.terrain, self.grass]
    }
    fn with_roundable(self, r: [bool; ROUNDABLE]) -> Self {
        let [foliage, irradiance, skin_hair, cars, tracks, terrain, grass] = r;
        Self { foliage, irradiance, skin_hair, cars, tracks, terrain, grass, ..self }
    }

    /// The smallest profile ([`PROFILES`]) that holds this scene's roundable
    /// features, and the features with those turned on as the profile has
    /// them (the others unchanged). Two scenes in one profile give the same
    /// constants for every shade kernel unless a non-roundable feature or a
    /// non-feature constant differs.
    pub fn profile(&self) -> (&'static str, Self) {
        let need = self.roundable();
        match PROFILES.iter().find(|(_, has)| need.iter().zip(has).all(|(n, h)| !n || *h)) {
            // Bark and triplanar textures are behind a material's own layer or
            // flag, so a profile compiles them for all its scenes. A road
            // brings tyre tracks, which no profile has.
            Some((name, has)) => (name, Self { bark: true, triplanar: true, ..self.with_roundable(*has) }),
            // No profile holds it: the scene's own features.
            None => ("exact", *self),
        }
    }

    /// Pipeline constants for the shade module, with the two existing ones.
    pub fn constants(&self, rock_variation: bool, skip_hidden_meadow: bool) -> Vec<(&'static str, f64)> {
        let b = |v: bool| if v { 1.0 } else { 0.0 };
        vec![
            ("SURFACE_LOW_DETAIL", b(self.low_surface_detail)),
            ("ROCK_VARIATION", b(rock_variation)),
            ("SKIP_HIDDEN_MEADOW", b(skip_hidden_meadow)),
            ("FEATURE_CARS", b(self.cars)),
            ("FEATURE_GRASS", b(self.grass)),
            ("FEATURE_GRASS_SHADE", b(self.grass_shade)),
            ("FEATURE_TRACKS", b(self.tracks)),
            ("FEATURE_WORLD_TERRAIN", b(self.world_terrain)),
            ("FEATURE_FOLIAGE_PAGES", b(self.foliage_pages)),
            ("FEATURE_MEADOW", b(self.meadow)),
            ("FEATURE_TERRAIN", b(self.terrain)),
            ("FEATURE_FOLIAGE", b(self.foliage)),
            ("FEATURE_PROCEDURAL", b(self.procedural)),
            ("FEATURE_IRRADIANCE", b(self.irradiance)),
            ("FEATURE_FIELD_REGIONS", b(self.field_regions)),
            ("FEATURE_FIELD_ROADS", b(self.field_roads)),
            ("FEATURE_SKIN_HAIR", b(self.skin_hair)),
            ("FEATURE_ROAD", b(self.road)),
            ("FEATURE_BARK", b(self.bark)),
            ("FEATURE_TRIPLANAR", b(self.triplanar)),
        ]
    }
}

/// The room's and the games' scene features (roundable ones and
/// `procedural`) from their pipeline logs, with the profile each lands on.
#[cfg(test)]
pub(crate) const REAL_SCENES: &[(&str, &[&str], &str)] = &[
    ("room", &["foliage", "irradiance"], "base"),
    ("hello-warp", &[], "base"),
    ("neon-siege", &[], "base"),
    ("neon-trails", &[], "base"),
    ("stack-together", &[], "base"),
    ("volley-trouble", &[], "base"),
    ("bubble-buddies", &[], "base"),
    ("downhill-rush", &[], "base"),
    ("relay-keepers", &[], "base"),
    ("dead-miles", &["foliage", "skin_hair"], "base"),
    ("warp-theft-auto", &["foliage", "irradiance", "skin_hair"], "base"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Material;

    #[test]
    fn plain_scene_disables_and_material_flags_enable() {
        let mut scene = Scene::default();
        scene.add_material(Material { tint: [0.5; 3], layer: -1, roughness: 0.8, flags: 0, scale: 1.0, metal: 0.0 });
        let f = ShadeFeatures::for_scene(&scene, false, false, false);
        assert!(!f.cars && !f.grass && !f.tracks && !f.terrain && !f.foliage && !f.irradiance);
        scene.add_material(Material { tint: [0.5; 3], layer: -1, roughness: 0.8, flags: ROAD, scale: 1.0, metal: 0.0 });
        let f = ShadeFeatures::for_scene(&scene, false, false, true);
        // A road alone has no grass to light or to shade it.
        assert!(f.road && !f.bark && !f.triplanar);
        assert!(!f.grass && !f.grass_shade && f.tracks && !f.cars && f.meadow);
        scene.add_material(Material { tint: [0.5; 3], layer: -1, roughness: 0.8, flags: GRASS, scale: 1.0, metal: 0.0 });
        assert!(ShadeFeatures::for_scene(&scene, false, false, true).grass);
        assert!(f.constants(false, false).contains(&("SURFACE_LOW_DETAIL", 0.0)));
        scene.graphics.low_surface_detail = true;
        assert!(ShadeFeatures::for_scene(&scene, false, false, false).constants(false, false).contains(&("SURFACE_LOW_DETAIL", 1.0)));
        assert!(!ShadeFeatures::for_scene(&scene, false, false, true).skin_hair);
        scene.add_material(Material { tint: [0.5; 3], layer: -1, roughness: 0.8, flags: crate::scene::SKIN, scale: 1.0, metal: 0.0 });
        let f = ShadeFeatures::for_scene(&scene, false, false, true);
        // Skin bits sit above the car tag: no car shading is compiled for them.
        assert!(f.skin_hair && !f.cars);
    }

    fn from_roundable(r: [bool; ROUNDABLE]) -> ShadeFeatures {
        ShadeFeatures { low_surface_detail: false, cars: false, grass: false, grass_shade: false, tracks: false, world_terrain: false,
            foliage_pages: false, meadow: false, terrain: false, foliage: false, procedural: false, irradiance: false,
            field_regions: false, field_roads: false, skin_hair: false, road: false, bark: false, triplanar: false }.with_roundable(r)
    }
    fn subset(a: &[bool; ROUNDABLE], b: &[bool; ROUNDABLE]) -> bool { a.iter().zip(b).all(|(x, y)| !x || *y) }

    #[test]
    fn profiles_are_ordered_and_the_last_holds_everything() {
        for pair in PROFILES.windows(2) { assert!(subset(&pair[0].1, &pair[1].1) && pair[0].1 != pair[1].1, "{} then {}", pair[0].0, pair[1].0); }
        assert_eq!(ShadeFeatures::ALL.roundable(), [true; ROUNDABLE]);
    }

    /// Every set of features rounds up to the first profile that holds it,
    /// keeps what is not roundable, and never turns a feature off.
    #[test]
    fn rounding_is_the_smallest_profile_holding_the_scene() {
        for bits in 0u32..(1 << ROUNDABLE) {
            let r: [bool; ROUNDABLE] = std::array::from_fn(|i| bits & (1 << i) != 0);
            for extra in [false, true] {
                let mut f = from_roundable(r);
                f.procedural = extra; f.meadow = extra; f.low_surface_detail = extra; f.field_roads = extra;
                let (name, p) = f.profile();
                match PROFILES.iter().position(|(n, _)| *n == name) {
                    Some(at) => {
                        assert_eq!(p.roundable(), PROFILES[at].1);
                        assert!(PROFILES[..at].iter().all(|(_, has)| !subset(&r, has)), "{bits:b}: an earlier profile holds it");
                    }
                    // No profile holds it: exactly the scene's features.
                    None => {
                        assert_eq!(name, "exact");
                        assert_eq!(p.roundable(), r);
                        assert!(PROFILES.iter().all(|(_, has)| !subset(&r, has)), "{bits:b}: a profile holds it");
                    }
                }
                assert!(subset(&r, &p.roundable()));
                assert_eq!((p.procedural, p.meadow, p.low_surface_detail, p.field_roads, p.grass_shade, p.world_terrain), (extra, extra, extra, extra, false, false));
            }
        }
    }

    /// The feature sets of the room and the games as their pipeline logs
    /// show them (shader-share-report.py, 9 December 2026): each is inside
    /// its profile, and the room and the Luau games without vehicles share
    /// one.
    #[test]
    fn real_scenes_land_on_their_profiles() {
        let set = |names: &[&str]| {
            let mut f = from_roundable([false; ROUNDABLE]);
            for n in names {
                match *n {
                    "foliage" => f.foliage = true, "irradiance" => f.irradiance = true, "skin_hair" => f.skin_hair = true,
                    "cars" => f.cars = true, "tracks" => f.tracks = true, "terrain" => f.terrain = true, "grass" => f.grass = true,
                    "procedural" => f.procedural = true, other => panic!("{other}"),
                }
            }
            f
        };
        for (scene, features, profile) in REAL_SCENES {
            let f = set(features);
            let (name, p) = f.profile();
            assert_eq!(name, *profile, "{scene}");
            assert!(subset(&f.roundable(), &p.roundable()), "{scene}");
        }
        let room = set(REAL_SCENES[0].1).profile();
        let plain = set(&[]).profile();
        assert_eq!(room, plain, "the room and a plain game round to the same features");
        assert_eq!(room.1.constants(false, false), plain.1.constants(false, false));
    }

    /// Two different plain scenes: identical constants with profiles.
    #[test]
    fn different_plain_scenes_give_identical_constants() {
        let plain = Material { tint: [0.5; 3], layer: -1, roughness: 0.8, flags: 0, scale: 1.0, metal: 0.0 };
        let (mut a, mut b) = (Scene::default(), Scene::default());
        a.add_material(plain);
        b.add_material(plain);
        b.add_material(Material { tint: [0.5; 3], layer: -1, roughness: 0.8, flags: crate::scene::SKIN, scale: 1.0, metal: 0.0 });
        b.add_material(Material { tint: [0.5; 3], layer: -1, roughness: 0.8, flags: THIN_FOLIAGE, scale: 1.0, metal: 0.0 });
        let (fa, fb) = (ShadeFeatures::for_scene(&a, false, false, false), ShadeFeatures::for_scene(&b, false, false, false));
        assert_ne!(fa.constants(false, false), fb.constants(false, false));
        assert_eq!(fa.profile().1.constants(false, false), fb.profile().1.constants(false, false));
    }

    #[test]
    fn terrain_regions_and_roads_follow_the_style_block() {
        let mut scene = Scene::default();
        let plain = Material { tint: [0.5; 3], layer: -1, roughness: 0.0, flags: 0, scale: 1.0, metal: 0.0 };
        for _ in 0..8 { scene.add_material(plain); }
        // A procedural terrain material whose style block starts at 0.
        scene.add_material(Material { flags: TERRAIN | SURFACE, scale: -1.0, ..plain });
        let f = ShadeFeatures::for_scene(&scene, false, false, false);
        assert_eq!(field_style_blocks(&scene), vec![0]);
        assert!(f.terrain && !f.field_regions && !f.field_roads);
        scene.materials[ROAD_WORD].metal = 9.0;
        assert!(ShadeFeatures::for_scene(&scene, false, false, false).field_roads);
        scene.materials[REGION_WORD].roughness = 9.0;
        assert!(ShadeFeatures::for_scene(&scene, false, false, false).field_regions);
    }
}
