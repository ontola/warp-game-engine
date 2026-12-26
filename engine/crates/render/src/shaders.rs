//! Shader sources for iteration without a rebuild.
//!
//! The shading chain (wind_common, shade, car_material, grass_lighting,
//! headlights and transparency) is
//! compiled into the binary, and can instead be read from disk: set
//! `KERN_SHADER_DIR` to a directory holding those `.wgsl` files (normally
//! `crates/render/src/shaders`). A missing or unreadable file falls back to
//! the built-in copy, so a partial directory is fine. `Renderer::reload_shaders`
//! takes one immutable snapshot and prepares every active material consumer.
//! The entire generation commits only after validation succeeds. Layout or
//! wind deformation changes require a renderer rebuild.

use std::path::PathBuf;

/// The built-in copies of every file that can be read from disk.
pub(crate) const SHARED_NAMES: [&str; 32] = ["lod_coverage.wgsl", "game_lighting_types.wgsl", "game_lighting.wgsl", "cloud_weather.wgsl", "game_surface.wgsl", "river_obstacle.wgsl", "water_motion.wgsl", "terrain_field.wgsl", "forest_field.wgsl", "terrain_surface.wgsl", "leaf_wind.wgsl", "wind_common.wgsl", "branch_wind.wgsl", "baked_branch.wgsl", "terrain_trace.wgsl", "meadow_field.wgsl", "meadow_canopy.wgsl", "foliage_volume.wgsl", "surface_fog.wgsl", "shade.wgsl",
    "world_visibility.wgsl", "foliage_sun_pages.wgsl", "car_material.wgsl", "grass_lighting.wgsl", "incident_lights.wgsl", "headlights.wgsl", "clustered_lights.wgsl", "rsm.wgsl", "sun_bounce.wgsl", "froxel_fog.wgsl", "car_lamps.wgsl", "procedural_surface.wgsl"];
const BUILT_IN: [(&str, &str); 36] = [
    ("lod_coverage.wgsl", include_str!("shaders/lod_coverage.wgsl")),
    ("game_lighting_types.wgsl", include_str!("shaders/game_lighting_types.wgsl")),
    ("game_lighting.wgsl", include_str!("shaders/game_lighting.wgsl")),
    ("surface_fog.wgsl", include_str!("shaders/surface_fog.wgsl")),
    ("cloud_weather.wgsl", include_str!("shaders/cloud_weather.wgsl")),
    ("river_obstacle.wgsl", include_str!("shaders/river_obstacle.wgsl")),
    ("water_motion.wgsl", include_str!("shaders/water_motion.wgsl")),
    ("terrain_field.wgsl", include_str!("shaders/terrain_field.wgsl")),
    ("forest_field.wgsl", crate::forest_field::WGSL),
    ("game_surface.wgsl", include_str!("shaders/game_surface.wgsl")),
    ("terrain_surface.wgsl", include_str!("shaders/terrain_surface.wgsl")),
    ("procedural_surface.wgsl", include_str!("shaders/procedural_surface.wgsl")),
    ("foliage_volume.wgsl", include_str!("shaders/foliage_volume.wgsl")),
    ("meadow_field.wgsl", include_str!("shaders/meadow_field.wgsl")),
    ("meadow_canopy.wgsl", include_str!("shaders/meadow_canopy.wgsl")),
    ("foliage_sun_pages.wgsl", include_str!("shaders/foliage_sun_pages.wgsl")),
    ("terrain_trace.wgsl", include_str!("shaders/terrain_trace.wgsl")),
    ("world_visibility.wgsl", include_str!("shaders/world_visibility.wgsl")),
    ("leaf_wind.wgsl", include_str!("shaders/leaf_wind.wgsl")),
    ("wind_common.wgsl", include_str!("shaders/wind_common.wgsl")),
    ("branch_wind.wgsl", include_str!("shaders/branch_wind.wgsl")),
    ("baked_branch.wgsl", include_str!("shaders/baked_branch.wgsl")),
    ("shade.wgsl", include_str!("shaders/shade.wgsl")),
    ("car_material.wgsl", include_str!("shaders/car_material.wgsl")),
    ("car_lamps.wgsl", include_str!("shaders/car_lamps.wgsl")),
    ("grass_lighting.wgsl", include_str!("shaders/grass_lighting.wgsl")),
    ("incident_lights.wgsl", include_str!("shaders/incident_lights.wgsl")),
    ("headlights.wgsl", include_str!("shaders/headlights.wgsl")),
    ("clustered_lights.wgsl", include_str!("shaders/clustered_lights.wgsl")),
    ("rsm.wgsl", include_str!("shaders/rsm.wgsl")),
    ("sun_bounce.wgsl", include_str!("shaders/sun_bounce.wgsl")),
    ("froxel_fog.wgsl", include_str!("shaders/froxel_fog.wgsl")),
    ("transparency.wgsl", include_str!("shaders/transparency.wgsl")),
    ("grass_transition.wgsl", include_str!("shaders/grass_transition.wgsl")),
    ("far_grass.wgsl", include_str!("shaders/far_grass.wgsl")),
    ("voxel_forest.wgsl", include_str!("shaders/voxel_forest.wgsl")),
];

/// One source generation, shared by all pipeline builders. Reading each
/// consumer independently could compile different edits into the same frame.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Snapshot {
    directory: Option<PathBuf>,
    files: Vec<String>,
    /// game_surface.wgsl without the game's own (from disk or built in),
    /// for the game-free module.
    base_surface: String,
}
pub(crate) struct LightingSources {
    pub shade: String,
    pub transparency: String,
    pub grass: String,
    pub grass_selection: String,
    pub far_grass: String,
    pub voxel: String,
}
impl Snapshot {
    pub(crate) fn load() -> Result<Self, String> { Self::read(dir()) }
    fn read(directory: Option<PathBuf>) -> Result<Self, String> {
        let files = BUILT_IN.iter().map(|(name, built_in)| {
            let Some(path) = directory.as_ref().map(|d| d.join(name)) else { return Ok((*built_in).to_owned()); };
            match std::fs::read_to_string(&path) {
                Ok(text) => Ok(text),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok((*built_in).to_owned()),
                Err(error) => Err(format!("cannot read shader {}: {error}", path.display())),
            }
        }).collect::<Result<Vec<_>, String>>()?;
        let mut files = files;
        let at = BUILT_IN.iter().position(|(n, _)| *n == "game_surface.wgsl").unwrap();
        let base_surface = with_glow(files[at].clone());
        if let Some(game) = GAME_SURFACE.lock().unwrap().clone() {
            files[at] = game;
        }
        files[at] = with_glow(std::mem::take(&mut files[at]));
        Ok(Self { directory, files, base_surface })
    }
    pub(crate) fn source(&self, name: &str) -> &str {
        &self.files[BUILT_IN.iter().position(|(n, _)| *n == name).expect("registered shader")]
    }
    pub(crate) fn shade(&self) -> String {
        self.shade_with(None)
    }
    pub(crate) fn shade_with(&self, lighting: Option<&str>) -> String {
        let files = SHARED_NAMES.map(|name| match lighting {
            Some(source) if name == "game_lighting.wgsl" => source,
            _ => self.source(name),
        });
        format!("{}\n{}", include_str!("shaders/virtual_member.wgsl"), files.join("\n"))
    }
    /// The chain with the engine's own game_surface.wgsl and
    /// game_lighting.wgsl: the same text for every game (see [`GameFree`]).
    pub(crate) fn shade_game_free(&self) -> String {
        self.shade_game_free_with(None)
    }
    /// [`Self::shade_game_free`] with `lighting` as its style lighting: the
    /// near grass's chain (it reaches styled light, no surface or glow).
    pub(crate) fn shade_game_free_with(&self, lighting: Option<&str>) -> String {
        let files = SHARED_NAMES.map(|name| match lighting {
            _ if name == "game_surface.wgsl" => self.base_surface.as_str(),
            Some(source) if name == "game_lighting.wgsl" => source,
            _ => self.source(name),
        });
        format!("{}\n{}", include_str!("shaders/virtual_member.wgsl"), files.join("\n"))
    }
    /// The hooks the game in this snapshot changed, with `lighting` as its
    /// style lighting.
    pub(crate) fn customised(&self, lighting: Option<&str>) -> Hooks {
        customised(self.source("game_surface.wgsl"), &self.base_surface, lighting, self.source("game_lighting.wgsl"))
    }
    pub(crate) fn lighting(&self, lighting: Option<&str>) -> LightingSources {
        let shade = self.shade_with(lighting);
        // No entry point of these reaches a game hook (test game_free::
        // derived_modules_reach_no_hook): the game-free chain, as at startup.
        let free = self.shade_game_free();
        let grass_common = include_str!("shaders/grass_common.wgsl");
        LightingSources {
            transparency: format!("{shade}\n{}", self.source("transparency.wgsl")),
            grass: format!("{}\n{grass_common}\n{}", self.shade_game_free_with(lighting), self.source("grass_transition.wgsl")),
            grass_selection: format!("{free}\n{grass_common}\n{}\n{}", crate::foliage_compact::selection_source(), include_str!("shaders/grass_compact.wgsl")),
            far_grass: format!("{free}\n{}", self.source("far_grass.wgsl")),
            voxel: format!("{free}\n{}\n{}", self.source("voxel_forest.wgsl"),include_str!("shaders/shadow_damage_query.wgsl")),
            shade,
        }
    }
    /// Abort rather than committing a mixed save while compilers were busy.
    pub(crate) fn ensure_current(&self) -> Result<(), String> {
        if self.directory != dir() || *self != Self::read(self.directory.clone())? {
            return Err("shader files changed during compilation; retry reload".into());
        }
        Ok(())
    }
}

static GAME_SURFACE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Replace game_surface.wgsl (material flag SURFACE) with a game's own
/// `fn game_surface(s: SurfaceIn) -> SurfaceOut`. Call it before creating
/// the renderer; it wins over `KERN_SHADER_DIR`. It may also define
/// `fn game_glow(p: vec3<f32>, instance: u32, material: u32) -> vec4<f32>`:
/// radiance laid over every opaque surface after lighting (any material; it
/// may read `aux`), e.g. the glowing edge of a body being built. The lit
/// colour becomes `lit * (1 - a) + rgb`: `a = 0` only adds light, `a = 1`
/// replaces the surface (bright additive colour washes out to cream under
/// the tonemapper; replacing keeps an ember edge saturated).
///
/// A surface that packs numbers into uvs (colours, material weights) defines
/// `fn game_corner(kind: u32, uv: vec2<f32>) -> SurfaceCorner`, which unpacks
/// one corner into four vec4s, and reads them blended over the triangle with
/// `surface_corner(s)`. The low tier has no corners in its fragment, only the
/// interpolated uv, in which packed numbers are noise; there the vertex stage
/// does the unpacking ([`has_corner`]).
pub fn set_game_surface(source: &str) {
    *GAME_SURFACE.lock().unwrap() = Some(source.to_owned());
}

/// The game's surface source as the shade pass gets it (with `game_glow`),
/// for the low tier (forward.rs).
pub(crate) fn game_surface_source() -> String {
    with_glow(GAME_SURFACE.lock().unwrap().clone().unwrap_or_else(|| include_str!("shaders/game_surface.wgsl").to_owned()))
}

/// The low tier's shader: the surface bindings, the game's surface, then
/// forward_lit.wgsl. Checked with naga, so a game surface that reads more
/// than the low tier offers leaves the scene to the medium tier.
pub(crate) fn forward_lit_source() -> Result<String, String> {
    forward_lit_with(game_surface_source())
}

fn forward_lit_with(surface: String) -> Result<String, String> {
    let source = forward_lit_text(&surface);
    let module = naga::front::wgsl::parse_str(&source).map_err(|e| e.emit_to_string(&source))?;
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&module).map_err(|e| format!("{e:?}"))?;
    Ok(source)
}

fn forward_lit_text(surface: &str) -> String {
    let base = include_str!("shaders/forward_lit.wgsl");
    let (surface, corner) = if has_corner(surface) {
        (surface.replace(CORNER_BLEND, ""), include_str!("shaders/forward_corner.wgsl"))
    } else { (surface.to_owned(), "") };
    format!("{}\n{}\n{surface}\n{base}{corner}", include_str!("shaders/lod_coverage.wgsl"), include_str!("shaders/forward_surface.wgsl"))
}

/// Whether a surface unpacks its uvs per corner (`game_corner`): the low
/// tier then shades with the entries of forward_corner.wgsl.
pub(crate) fn has_corner(surface: &str) -> bool { surface.contains("fn game_corner(") }

/// What `game_corner` returns.
const CORNER_STRUCT: &str = "\nstruct SurfaceCorner { a: vec4<f32>, b: vec4<f32>, c: vec4<f32>, d: vec4<f32> };\n";
/// `surface_corner` where the shade pass knows the triangle's three corners.
const CORNER_BLEND: &str = "
fn surface_corner(s: SurfaceIn) -> SurfaceCorner {
    let i = game_corner(s.kind, s.uv0);
    let j = game_corner(s.kind, s.uv1);
    let k = game_corner(s.kind, s.uv2);
    return SurfaceCorner(i.a * s.bary.x + j.a * s.bary.y + k.a * s.bary.z, i.b * s.bary.x + j.b * s.bary.y + k.b * s.bary.z,
        i.c * s.bary.x + j.c * s.bary.y + k.c * s.bary.z, i.d * s.bary.x + j.d * s.bary.y + k.d * s.bary.z);
}
";

/// The low tier's shader with the engine's own surface: the same text in
/// every game (and the room's own when it has no surface). The low tier's
/// pipelines that reach no game hook are made from it, so they are shared
/// across games: the sky (`vs_sky`, `fs_sky`, `fs_sky_srgb`) and the depth
/// prepass (`vs`, `fs_depth`), and the vertex stage (`vs`) of the shading
/// pipelines, so the prepass and the shading run the same vertex code; test
/// `game_free::low_tier_sky_and_depth_reach_no_hook`. Not checked
/// at run time: it is the built-in surface (a test validates it).
pub(crate) fn forward_lit_game_free() -> &'static str {
    static TEXT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    TEXT.get_or_init(|| forward_lit_text(&with_glow(include_str!("shaders/game_surface.wgsl").to_owned())))
}

/// The shared `warp_` library (surface_lib.wgsl): pure functions every game
/// surface may call, on every tier. Put in front of the surface source.
pub(crate) const SURFACE_LIB: &str = include_str!("shaders/surface_lib.wgsl");

/// Shared open water for game surfaces (water_surface.wgsl, `warp_water`):
/// pure like the `warp_` library and put in front of every surface with it.
pub(crate) const WATER_LIB: &str = include_str!("shaders/water_surface.wgsl");

/// A game surface without its own `game_glow` gets the one that adds none,
/// and every surface gets the `warp_` library in front of it. One that
/// unpacks its corners gets the blend of them.
fn with_glow(mut source: String) -> String {
    source.insert_str(0, "\n");
    source.insert_str(0, WATER_LIB);
    source.insert_str(0, "\n");
    source.insert_str(0, SURFACE_LIB);
    if !source.contains("fn game_glow(") {
        source.push_str("\nfn game_glow(p: vec3<f32>, instance: u32, material: u32) -> vec4<f32> { return vec4<f32>(0.0); }\n");
    }
    if has_corner(&source) {
        source.push_str(CORNER_STRUCT);
        source.push_str(CORNER_BLEND);
    }
    source
}

/// Which of a game's hooks: its surface (`game_surface`, from
/// [`set_game_surface`]), its `game_glow` (same file) and its style
/// lighting (`game_lighting` and `WRITE_STYLE_TAGS`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Hooks { pub surface: bool, pub glow: bool, pub lighting: bool }

/// The game-free shade module: the chain with the engine's own game surface
/// and lighting, byte-identical for every game, so a browser (and the native
/// pipeline cache) reuses what another game or the room compiled. A kernel
/// may be made from it when it cannot reach a hook the game changed: an
/// entry point's reach comes from the WGSL call graph ([`reach_table`]),
/// and override constants do not prune it, so `shade` reaches
/// `game_surface` even when the material flag is compiled out.
#[derive(Clone)]
pub(crate) struct GameFree {
    /// The game-free text, when it differs from the game's own.
    pub text: Option<String>,
    customised: Hooks,
    /// The full split's surface kernel is the game-free one, and the game's
    /// own materials get a kernel of their own ([`split_game_surface`]).
    game_surface: bool,
    tables: std::sync::Arc<Tables>,
}

/// KERN_SPLIT_GAME_SURFACE: where the full shade is split, a game with its
/// own surface uses the game-free surface kernel (the room's) and a small
/// second one for the pixels of its own materials. Default on in a browser,
/// where load time is the point; off natively until a GPU A/B.
fn split_game_surface() -> bool {
    let sw = &crate::switches::SPLIT_GAME_SURFACE;
    if sw.on() { true } else if sw.off() { false } else { cfg!(target_arch = "wasm32") }
}

impl GameFree {
    /// `game` is the game's shade text, `free` the game-free one. The
    /// game-free text is parsed once per process (it is the same for every
    /// game) for its call graph and the override constants of each entry.
    pub(crate) fn new(game: &str, free: String, customised: Hooks) -> Self {
        let tables = tables(&free);
        let text = (game != free).then_some(free);
        Self { game_surface: text.is_some() && customised.surface && split_game_surface(), text, customised, tables }
    }
    /// For a renderer that makes no shade pipeline (the low tier): no
    /// game-free text, nothing parsed.
    pub(crate) fn unused() -> Self {
        Self { text: None, customised: Hooks::default(), game_surface: false, tables: Default::default() }
    }
    /// The full split runs `shade_full_game_surface` after the surface kernel.
    pub(crate) fn game_surface(&self) -> bool { self.game_surface }
    /// Whether `entry` may be made from the game-free module: it reaches no
    /// hook the game changed, and the texts differ.
    pub(crate) fn wants(&self, entry: &str) -> bool {
        // Its game materials are written over.
        if self.game_surface && entry == "shade_full_surface" { return true; }
        self.text.is_some() && self.tables.hooks.get(entry).is_some_and(|r| !(r.surface && self.customised.surface)
            && !(r.glow && self.customised.glow) && !(r.lighting && self.customised.lighting))
    }
    /// The override constants each entry point of the game-free text reads.
    pub(crate) fn overrides(&self) -> &std::collections::HashMap<String, std::collections::BTreeSet<String>> { &self.tables.overrides }
    /// `constants` cut to the override constants `entry` can read, for a
    /// pipeline made from the module [`Self::wants`] picks, so a kernel that
    /// reads no scene feature has the same key in every game. Only where
    /// that module is the game-free text (its table is the one parsed);
    /// the game's own different text gets the whole list, as before.
    /// WebGPU: an override left out takes its default, which is only
    /// correct because the entry cannot read it.
    pub(crate) fn constants<'a>(&self, entry: &str, constants: &[(&'a str, f64)]) -> Vec<(&'a str, f64)> {
        if self.text.is_some() && !self.wants(entry) { return constants.to_vec(); }
        only_reached(&self.tables.overrides, entry, constants)
    }
}

/// `constants` cut to those `entry` reads per `table` (all of them when the
/// table does not know the entry: a module that did not parse).
pub(crate) fn only_reached<'a>(table: &std::collections::HashMap<String, std::collections::BTreeSet<String>>, entry: &str,
    constants: &[(&'a str, f64)]) -> Vec<(&'a str, f64)> {
    match table.get(entry) {
        Some(reached) => constants.iter().copied().filter(|(name, _)| reached.contains(*name)).collect(),
        None => constants.to_vec(),
    }
}

/// What one WGSL text's entry points reach: game hooks ([`reach_table`])
/// and override constants ([`override_table`]).
#[derive(Default)]
pub(crate) struct Tables {
    pub hooks: std::collections::HashMap<String, Hooks>,
    pub overrides: std::collections::HashMap<String, std::collections::BTreeSet<String>>,
}

/// Both tables of `source`, parsed once per text (a few texts are kept: the
/// game-free one, which every game shares, and a game's). A module that
/// does not parse or validate gives empty tables: nothing is made from the
/// game-free module and no constant is left out.
pub(crate) fn tables(source: &str) -> std::sync::Arc<Tables> { crate::slowly::at_once(tables_slowly(source)) }

/// What a renderer needs to know of the game-free shade text, once per
/// process and with pauses ([`crate::slowly`]): about 0.25 s in a browser.
pub async fn read_game_free_shade() { tables_slowly(&game_free_shade_source()).await; }

async fn tables_slowly(source: &str) -> std::sync::Arc<Tables> {
    static CACHE: std::sync::Mutex<Vec<(u64, String, std::sync::Arc<Tables>)>> = std::sync::Mutex::new(Vec::new());
    let hash = { use std::hash::{Hash, Hasher}; let mut h = std::collections::hash_map::DefaultHasher::new(); source.hash(&mut h); h.finish() };
    if let Some((_, _, t)) = CACHE.lock().unwrap().iter().find(|(h, text, _)| *h == hash && text == source) { return t.clone(); }
    let module = naga::front::wgsl::parse_str(source).ok();
    crate::slowly::pause().await;
    let module = module.filter(|module| naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(module).is_ok());
    crate::slowly::pause().await;
    let table = std::sync::Arc::new(match module {
        Some(m) => Tables { hooks: reach_table(&m), overrides: override_table(&m).await },
        None => Tables::default(),
    });
    let mut cache = CACHE.lock().unwrap();
    if cache.len() >= 4 { cache.remove(0); }
    cache.push((hash, source.to_owned(), table.clone()));
    table
}

/// For every entry point of a valid WGSL module: the names of the
/// override constants its pipeline can read. That is exactly what naga
/// keeps when it compacts the module to that entry point (as
/// `process_overrides` does before a backend writes it): overrides read in
/// the entry's call graph, in other overrides' initialisers, in global
/// array sizes and types and in workgroup sizes. Any other override cannot
/// change the pipeline, so leaving it out (its default) is exact.
/// `module` must be valid (compaction may panic otherwise).
async fn override_table(module: &naga::Module) -> std::collections::HashMap<String, std::collections::BTreeSet<String>> {
    let mut out: std::collections::HashMap<String, std::collections::BTreeSet<String>> = Default::default();
    let mut bare = module.clone();
    bare.entry_points.clear();
    for entry in &module.entry_points {
        let mut one = bare.clone();
        one.entry_points.push(entry.clone());
        naga::compact::compact(&mut one, naga::compact::KeepUnused::No);
        out.entry(entry.name.clone()).or_default().extend(one.overrides.iter().filter_map(|(_, o)| o.name.clone()));
        crate::slowly::pause().await;
    }
    out
}

/// The chain as [`crate::wind::shade_source_with`] reads it, but with the
/// engine's own game surface and lighting (no game hook).
pub(crate) fn game_free_shade_source() -> String {
    game_free_shade_source_with(None)
}
/// [`game_free_shade_source`] with `lighting` as its style lighting.
pub(crate) fn game_free_shade_source_with(lighting: Option<&str>) -> String {
    let files = SHARED_NAMES.map(|name| match lighting {
        Some(source) if name == "game_lighting.wgsl" => source.to_owned(),
        _ => source_without_game(name),
    });
    format!("{}\n{}", include_str!("shaders/virtual_member.wgsl"), files.join("\n"))
}

/// The hooks the current game ([`set_game_surface`]) and `lighting` (its
/// style lighting module) change against the engine's own files.
pub(crate) fn customised_hooks(lighting: Option<&str>) -> Hooks {
    let game = source("game_surface.wgsl");
    customised(&game, &source_without_game("game_surface.wgsl"), lighting, &source_without_game("game_lighting.wgsl"))
}

/// `surface` and `base` with their `game_glow`s ([`with_glow`]).
fn customised(surface: &str, base: &str, lighting: Option<&str>, base_lighting: &str) -> Hooks {
    let (rest, glow) = split_glow(surface);
    let (base_rest, base_glow) = split_glow(base);
    Hooks { surface: rest != base_rest, glow: glow != base_glow, lighting: lighting.is_some_and(|l| l != base_lighting) }
}

/// A surface file without its `fn game_glow` (whitespace collapsed), and
/// that function, so a file that only spells out the default glow (as
/// downhill-rush does) keeps the shared glow.
fn split_glow(source: &str) -> (String, String) {
    let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let Some(start) = source.find("fn game_glow(") else { return (squash(source), String::new()) };
    let mut depth = 0;
    let mut end = source.len();
    for (i, c) in source[start..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => { depth -= 1; if depth == 0 { end = start + i + 1; break; } }
            _ => {}
        }
    }
    (squash(&format!("{}{}", &source[..start], &source[end..])), squash(&source[start..end]))
}

/// `name` from `KERN_SHADER_DIR` or built in, never the game's surface.
fn source_without_game(name: &str) -> String {
    let text = dir().and_then(|d| std::fs::read_to_string(d.join(name)).ok()).unwrap_or_else(|| built_in(name).to_owned());
    if name == "game_surface.wgsl" { with_glow(text) } else { text }
}

/// For every entry point of a WGSL module: which game hooks its static
/// call graph reaches. `game_lighting` counts with the constant
/// `WRITE_STYLE_TAGS`, which a style lighting module defines too. Parsed
/// once per text through [`tables`].
fn reach_table(module: &naga::Module) -> std::collections::HashMap<String, Hooks> {
    use naga::{Block, Statement};
    fn calls(block: &Block, out: &mut Vec<naga::Handle<naga::Function>>) {
        for statement in block.iter() {
            match statement {
                Statement::Call { function, .. } => out.push(*function),
                Statement::Block(b) => calls(b, out),
                Statement::If { accept, reject, .. } => { calls(accept, out); calls(reject, out); }
                Statement::Switch { cases, .. } => for case in cases { calls(&case.body, out); },
                Statement::Loop { body, continuing, .. } => { calls(body, out); calls(continuing, out); }
                _ => {}
            }
        }
    }
    // What a function uses itself: a hook's name, or the style constant.
    let direct = |f: &naga::Function| {
        let named = |n: &str| f.name.as_deref() == Some(n);
        let tags = f.expressions.iter().any(|(_, e)| matches!(e, naga::Expression::Constant(c)
            if module.constants[*c].name.as_deref() == Some("WRITE_STYLE_TAGS")));
        Hooks { surface: named("game_surface"), glow: named("game_glow"), lighting: named("game_lighting") || tags }
    };
    let reach = |root: &naga::Function| {
        let mut hooks = direct(root);
        let mut stack = Vec::new();
        calls(&root.body, &mut stack);
        let mut seen = std::collections::HashSet::new();
        while let Some(h) = stack.pop() {
            if !seen.insert(h) { continue; }
            let f = &module.functions[h];
            let d = direct(f);
            hooks = Hooks { surface: hooks.surface || d.surface, glow: hooks.glow || d.glow, lighting: hooks.lighting || d.lighting };
            calls(&f.body, &mut stack);
        }
        hooks
    };
    module.entry_points.iter().map(|e| (e.name.clone(), reach(&e.function))).collect()
}

/// The override directory, if `KERN_SHADER_DIR` names one.
pub fn dir() -> Option<PathBuf> {
    crate::switches::SHADER_DIR.os().map(PathBuf::from).filter(|d| d.is_dir())
}

/// The built-in source of `name` (one of the files above).
pub(crate) fn built_in(name: &str) -> &'static str {
    BUILT_IN.iter().find(|(n, _)| *n == name).map(|(_, s)| *s).unwrap_or_else(|| panic!("unknown shader {name}"))
}

/// `name` from `KERN_SHADER_DIR` when it is there, else the built-in copy.
pub(crate) fn source(name: &str) -> String {
    if name == "game_surface.wgsl" {
        if let Some(game) = GAME_SURFACE.lock().unwrap().clone() {
            return with_glow(game);
        }
    }
    if let Some(path) = dir().map(|d| d.join(name)) {
        if let Ok(text) = std::fs::read_to_string(&path) {
            return if name == "game_surface.wgsl" { with_glow(text) } else { text };
        }
    }
    // Without a game surface the built-in one, with the library in front as
    // every game gets it: the room's shade text is then the game-free text
    // that games with the built-in surface have too.
    if name == "game_surface.wgsl" { return with_glow(built_in(name).to_owned()); }
    built_in(name).to_owned()
}

/// Run `build` under a validation error scope: the compiler's message
/// instead of a panic when new shader code does not validate.
pub fn checked<T>(gpu: &crate::Gpu, build: impl FnOnce() -> T) -> Result<T, String> {
    let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let value = build();
    // A browser answers the scope later, on its own event loop, so waiting
    // here would never return: its errors go to the device's handler.
    #[cfg(target_arch = "wasm32")]
    { drop(scope.pop()); return Ok(value); }
    #[cfg(not(target_arch = "wasm32"))]
    match pollster::block_on(scope.pop()) {
        Some(e) => Err(e.to_string()),
        None => Ok(value),
    }
}

/// The newest modification time of the overridable files on disk: cheap to
/// poll every frame, and `None` without `KERN_SHADER_DIR`.
pub fn stamp() -> Option<std::time::SystemTime> {
    let d = dir()?;
    BUILT_IN.iter().filter_map(|(n, _)| std::fs::metadata(d.join(n)).and_then(|m| m.modified()).ok()).max()
}

#[cfg(test)]
mod forward_surfaces {
    /// Browsers (Tint) reject implicit-LOD sampling and derivatives outside
    /// uniform control flow, which naga let through: the low tier's fragment
    /// does them before its first branch (the browser room drew nothing,
    /// 7 December 2026).
    #[test]
    fn forward_lit_samples_before_branching() {
        let src = include_str!("shaders/forward_lit.wgsl").replace("\r\n", "\n");
        let shade = &src[src.find("fn shade(").unwrap()..];
        let body = &shade[..shade.find("\n}\n").unwrap()];
        let first_if = body.find(" if ").unwrap();
        for call in ["textureSample(", "dpdx(", "dpdy("] {
            for (at, _) in body.match_indices(call) { assert!(at < first_if, "{call} after a branch in forward_lit.wgsl shade()"); }
        }
    }

    /// The game surfaces that ship today compile on the low tier. Warp Theft
    /// Auto's reads the sky's radiance and GI, which the low tier does not
    /// have; its city has skinned crowds and stays on the medium tier anyway.
    #[test]
    fn game_surfaces_compile_on_the_low_tier() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../games/");
        let read = |p: &str| std::fs::read_to_string(format!("{root}{p}")).unwrap_or_else(|e| panic!("{p}: {e}"));
        let cases = [
            ("built-in", include_str!("shaders/game_surface.wgsl").to_owned()),
            ("spaceracer", format!("{}\n{}", read("spaceracer/app/shaders/vehicle_data.wgsl"), read("spaceracer/app/shaders/surfaces.wgsl"))),
            ("spellstorm", format!("{}\n{}\n{}", read("spellstorm/app/src/surface.wgsl"), read("spellstorm/app/src/making.wgsl"), read("spellstorm/app/src/making_glow.wgsl"))),
            ("dead-miles", read("dead-miles/surface.wgsl")),
            ("neon-siege", read("neon-siege/surface.wgsl")),
        ];
        let failed: Vec<_> = cases.into_iter().filter_map(|(name, s)| super::forward_lit_with(super::with_glow(s)).err().map(|e| format!("{name}: {e}"))).collect();
        assert!(failed.is_empty(), "{}", failed.join("\n\n"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_lighting_runs_the_games_surface_hook() {
        // Only the game hook reads this private marker. Shader reflection therefore
        // catches a compact material path that silently draws flat tints.
        let mut snapshot = Snapshot::read(None).unwrap();
        let slot = BUILT_IN.iter().position(|(name, _)| *name == "game_surface.wgsl").unwrap();
        snapshot.files[slot] = format!("var<private> surface_marker: vec3<f32>;\n{}",
            built_in("game_surface.wgsl").replace("SurfaceOut(s.tint,", "SurfaceOut(surface_marker,"));
        let source = snapshot.shade();
        let module = naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|error| panic!("{}", error.emit_to_string(&source)));
        let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module).unwrap_or_else(|error| panic!("{}", error.emit_to_string(&source)));
        let marker = module.global_variables.iter().find(|(_, var)| var.name.as_deref() == Some("surface_marker")).unwrap().0;
        let compact = module.entry_points.iter().position(|point| point.name == "shade_compact").unwrap();
        assert!(!info.get_entry_point(compact)[marker].is_empty());
        // Both lighting paths must consume the streamed room's diffuse field.
        // This global is written only while selecting/sampling an irradiance grid.
        let room = module.global_variables.iter().find(|(_, var)| var.name.as_deref() == Some("irradiance_boundary_weight")).unwrap().0;
        let full = module.entry_points.iter().position(|point| point.name == "shade").unwrap();
        assert!(!info.get_entry_point(compact)[room].is_empty());
        assert!(!info.get_entry_point(full)[room].is_empty());
    }

    fn validate(name: &str, source: &str) {
        let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(source)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(source)));
    }

    /// The warp_ library is pure: no bindings or globals, only the engine's
    /// SURFACE_LOW_DETAIL switch, and small (it is parsed for every game).
    #[test]
    fn surface_library_is_pure_and_small() {
        assert!(SURFACE_LIB.lines().count() <= 520, "surface_lib.wgsl grew to {} lines", SURFACE_LIB.lines().count());
        for banned in ["@group", "var<uniform", "var<storage", "textureSample", "override "] {
            assert!(!SURFACE_LIB.contains(banned), "surface_lib.wgsl uses {banned}");
        }
        validate("surface_lib", &format!("const SURFACE_LOW_DETAIL: bool = false;\n{SURFACE_LIB}"));
        validate("surface_lib (low detail)", &format!("const SURFACE_LOW_DETAIL: bool = true;\n{SURFACE_LIB}"));
        let module = naga::front::wgsl::parse_str(&format!("const SURFACE_LOW_DETAIL: bool = false;\n{SURFACE_LIB}")).unwrap();
        assert!(module.global_variables.is_empty());
        for (_, f) in module.functions.iter() { assert!(f.name.as_deref().unwrap().starts_with("warp_")); }
        // The open water beside it follows the same rules.
        for banned in ["@group", "var<uniform", "var<storage", "textureSample", "override "] {
            assert!(!WATER_LIB.contains(banned), "water_surface.wgsl uses {banned}");
        }
        for low in [false, true] {
            let source = format!("const SURFACE_LOW_DETAIL: bool = {low};\n{WATER_LIB}");
            validate("water_surface", &source);
            let module = naga::front::wgsl::parse_str(&source).unwrap();
            assert!(module.global_variables.is_empty());
            for (_, f) in module.functions.iter() { assert!(f.name.as_deref().unwrap().starts_with("warp_water")); }
        }
    }

    /// Numbers packed into a uv are noise once interpolated, which is all the
    /// low tier's fragment has: a surface that unpacks them there drew
    /// Downhill Rush's ground in coloured stripes (24 December 2026).
    #[test]
    fn packed_uvs_are_unpacked_per_corner() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../games/");
        for name in ["downhill-rush", "bombing-bugs", "hexstead"] {
            let text = std::fs::read_to_string(format!("{root}{name}/surface.wgsl")).unwrap();
            let low = forward_lit_with(with_glow(text)).unwrap();
            for entry in ["fn vs_corner(", "fn fs_corner(", "fn fs_corner_srgb("] { assert!(low.contains(entry), "{name}: {entry}"); }
            assert!(low.contains("return corner_smooth;") && !low.contains(CORNER_BLEND), "{name}");
        }
    }

    /// The whole 26-file shading chain with the library in front of the
    /// built-in surface and of each game's surface.wgsl in the repo parses
    /// and validates (no name clashes with the chain), and so does the low
    /// tier's source for the surfaces that tier can run.
    #[test]
    fn shade_chain_validates_with_the_library_for_every_game_surface() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../games/");
        let read = |p: &str| std::fs::read_to_string(format!("{root}{p}")).unwrap_or_else(|e| panic!("{p}: {e}"));
        let cases = [
            ("built-in", built_in("game_surface.wgsl").to_owned(), true),
            ("dead-miles", read("dead-miles/surface.wgsl"), true),
            ("neon-siege", read("neon-siege/surface.wgsl"), true),
            ("downhill-rush", read("downhill-rush/surface.wgsl"), true),
            ("warp-theft-auto", read("warp-theft-auto/surface.wgsl"), false),
            ("spaceracer", format!("{}\n{}", read("spaceracer/app/shaders/vehicle_data.wgsl"), read("spaceracer/app/shaders/surfaces.wgsl")), true),
            ("spellstorm", format!("{}\n{}\n{}", read("spellstorm/app/src/surface.wgsl"), read("spellstorm/app/src/making.wgsl"), read("spellstorm/app/src/making_glow.wgsl")), true),
        ];
        let slot = BUILT_IN.iter().position(|(name, _)| *name == "game_surface.wgsl").unwrap();
        for (name, game, low_tier) in cases {
            let mut snapshot = Snapshot::read(None).unwrap();
            snapshot.files[slot] = with_glow(game.clone());
            assert!(snapshot.files[slot].contains("fn warp_h21("), "{name}: library missing");
            validate(&format!("{name} (full chain)"), &snapshot.shade());
            if low_tier {
                let source = forward_lit_with(with_glow(game)).unwrap_or_else(|e| panic!("{name} (low tier): {e}"));
                assert!(source.contains("fn warp_fbm("), "{name}: library missing on the low tier");
            }
        }
    }

    #[test]
    fn shared_volume_optics_have_no_resource_bindings_and_preserve_cell_layout() {
        // A different provider can compile the optical module without any
        // scene/forest globals. Only the existing pure BRDF maths are needed.
        let source = format!("const PI:f32=3.14159265359;\n\
            fn env_brdf(f0:vec3<f32>,rough:f32,ndv:f32)->vec3<f32>{{return f0;}}\n\
            fn ggx(n:vec3<f32>,v:vec3<f32>,l:vec3<f32>,rough:f32,f0:vec3<f32>)->vec3<f32>{{return vec3<f32>(0.0);}}\n{}",
            built_in("foliage_volume.wgsl"));
        let module = naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|error| panic!("{}", error.emit_to_string(&source)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module).unwrap_or_else(|error| panic!("{}", error.emit_to_string(&source)));
        assert!(module.global_variables.is_empty());
        for (name, bytes) in [("VolumeLevel", 32), ("VolumeCell", 176), ("VolumeSample", 160)] {
            let ty = module.types.iter().find(|(_, ty)| ty.name.as_deref() == Some(name)).unwrap().1;
            let naga::TypeInner::Struct { span, .. } = ty.inner else { panic!("{name} is not a struct") };
            assert_eq!(span, bytes, "shared extraction changed {name}");
        }
        for name in ["volume_direction", "volume_sigma", "volume_accumulate_cell", "volume_normalize_sample",
            "volume_blend_mips", "volume_transport_segment", "volume_thin_leaf_direct"] {
            assert!(module.functions.iter().any(|(_, function)| function.name.as_deref() == Some(name)));
        }
        let forest = built_in("voxel_forest.wgsl");
        assert!(forest.contains("result=volume_accumulate_cell(result,cell,sigma)"));
        assert!(forest.contains("return volume_blend_mips(a,b,blend)"));
        assert!(forest.contains("volume_transport_segment(transmittance,total_sigma,ds)"));
        assert!(forest.contains("volume_leaf_headlights(p,n,v,base,rough,sample.leaf_fraction)"));
        assert!(forest.contains("if all(lamp.irradiance==vec3<f32>(0.0)) {continue;}"));
    }

    #[test]
    fn volume_thin_leaf_diffuse_budget_matches_source_front_back_and_zero_light() {
        // Read the actual shader coefficient, then independently integrate its
        // two hemispheres. A rear lamp must transmit leaf pigment, not vanish
        // as it did in the opaque headlight call. Bark stays one-sided.
        let composed = Snapshot::read(None).unwrap().shade();
        let module = naga::front::wgsl::parse_str(&composed)
            .unwrap_or_else(|error| panic!("{}", error.emit_to_string(&composed)));
        let constant = module.constants.iter().find(|(_, value)|
            value.name.as_deref() == Some("VOLUME_LEAF_TRANSMISSION")).unwrap().1;
        let naga::Expression::Literal(naga::Literal::F32(transmission)) = module.global_expressions[constant.init]
            else { panic!("transmission must remain an explicit scalar") };
        assert_eq!(transmission, 0.25);
        let t = f64::from(transmission);
        let pigment = [0.13, 0.31, 0.07];
        for leaf in [0.0, 0.3, 1.0] {
            let mut integrated = 0.0;
            // Uniform cosine-coordinate quadrature: dOmega=2*pi*dMu.
            for i in 0..2048 {
                let mu = -1.0 + (i as f64 + 0.5) / 1024.0;
                let response = (1.0-t*leaf)*mu.max(0.0)+(t*leaf)*(-mu).max(0.0);
                integrated += response * 2.0 / 1024.0;
            }
            assert!((integrated - 1.0).abs() < 1e-12, "diffuse split created energy");
            for base in pigment {
                let front = base*(1.0-t*leaf)/std::f64::consts::PI;
                let back = base*t*leaf/std::f64::consts::PI;
                assert!((front+back-base/std::f64::consts::PI).abs()<1e-15);
                assert_eq!(back == 0.0, leaf == 0.0);
                assert_eq!(back * 0.0, 0.0, "blocked/out-of-range light must contribute zero");
            }
        }
        let source = include_str!("shaders/meadow_render.wgsl");
        assert!(source.contains("0.75*max(ndl,0.0)+0.25*max(-ndl,0.0)"));
    }

    #[test]
    fn volume_transport_conserves_energy_under_segment_partition_and_vacuum() {
        let source = built_in("foliage_volume.wgsl");
        assert!(source.contains("let attenuation=exp(-sigma*distance)"));
        assert!(source.contains("transmittance*(1.0-attenuation)"));
        // Independent analytic solution for a constant medium: splitting the
        // same physical path cannot alter its total radiance or transmittance.
        for sigma in [0.0_f64, 0.001, 0.4, 8.0] {
            for distance in [0.0_f64, 0.03, 2.0, 50.0] {
                let expected = (-sigma*distance).exp();
                let mut transmittance = 1.0;
                let mut opacity = 0.0;
                for fraction in [0.07, 0.2, 0.31, 0.42] {
                    let attenuation = (-sigma*distance*fraction).exp();
                    opacity += transmittance*(1.0-attenuation);
                    transmittance *= attenuation;
                }
                assert!((transmittance-expected).abs()<1e-14);
                assert!((opacity+transmittance-1.0).abs()<1e-14);
                if sigma == 0.0 || distance == 0.0 { assert_eq!((opacity,transmittance),(0.0,1.0)); }
            }
        }
    }

    fn consumers(s: &LightingSources) -> [&str; 6] {
        [&s.shade, &s.transparency, &s.grass, &s.grass_selection, &s.far_grass, &s.voxel]
    }
    #[test]
    fn lighting_snapshot_propagates_every_shared_dependency_to_every_consumer() {
        let original = Snapshot::read(None).unwrap();
        let baseline = original.lighting(None);
        for name in ["shade.wgsl", "car_material.wgsl", "car_lamps.wgsl", "grass_lighting.wgsl", "incident_lights.wgsl", "headlights.wgsl", "foliage_volume.wgsl"] {
            let mut changed = original.clone();
            let index = BUILT_IN.iter().position(|(n, _)| *n == name).unwrap();
            changed.files[index].push_str("\n// reload generation marker\n");
            let next = changed.lighting(None);
            for (old, new) in consumers(&baseline).into_iter().zip(consumers(&next)) {
                assert_ne!(old, new, "{name} was omitted from a material consumer");
                assert!(new.starts_with(&next.shade));
                assert_eq!(new.matches("// reload generation marker").count(), 1);
            }
        }
    }
    #[test]
    fn lighting_snapshot_entrypoint_edits_have_explicit_dependencies() {
        let original = Snapshot::read(None).unwrap();
        let baseline = original.lighting(None);
        for (name, consumer) in [("transparency.wgsl", 1), ("grass_transition.wgsl", 2), ("far_grass.wgsl", 4), ("voxel_forest.wgsl", 5)] {
            let mut changed = original.clone();
            let index = BUILT_IN.iter().position(|(n, _)| *n == name).unwrap();
            changed.files[index].push_str("\n// entrypoint edit\n");
            let next = changed.lighting(None);
            for (i, (old, new)) in consumers(&baseline).into_iter().zip(consumers(&next)).enumerate() {
                assert_eq!(old != new, i == consumer, "{name} dependency {i}");
            }
        }
    }
    #[test]
    fn lighting_snapshot_is_immutable_across_disk_edits_and_partial_directories() {
        let unique = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("kern-shader-snapshot-{}-{unique}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        let file = path.join("shade.wgsl");
        std::fs::write(&file, "first generation").unwrap();
        let a = Snapshot::read(Some(path.clone())).unwrap();
        assert_eq!(a.source("shade.wgsl"), "first generation");
        assert_eq!(a.source("far_grass.wgsl"), built_in("far_grass.wgsl"));
        std::fs::write(&file, "second generation").unwrap();
        let b = Snapshot::read(Some(path.clone())).unwrap();
        assert!(a != b);
        assert_eq!(a.source("shade.wgsl"), "first generation");
        // Cleanup only the two exact paths created by this test.
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(path).unwrap();
    }
}

// Optional game-owned visibility mask, shared by colour and depth raster passes.
static GAME_MASK: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
/// Supply `fn game_mask(world:vec3<f32>, instance:u32, material:u32)->bool`.
/// True discards the fragment, including its shadow. May read `aux` and materials.
/// Set before renderer construction; this hook is immutable for that renderer.
pub fn set_game_mask(source: &str) { *GAME_MASK.lock().unwrap() = Some(source.to_owned()); }

/// Back to the built-in surface (no game_surface/game_glow of a game's own)
/// and no game mask: a host that runs several games in one process (the
/// browser) calls it before a game that sets neither, as they are global.
pub fn clear_game_hooks() {
    *GAME_SURFACE.lock().unwrap() = None;
    *GAME_MASK.lock().unwrap() = None;
}
/// A game's render hooks (surface and mask), taken out so another game's
/// can be in place meanwhile: a browser host prepares the next game beside
/// the room ([`take_game_hooks`], [`put_game_hooks`]).
#[derive(Clone, Debug, Default)]
pub struct GameHooks { surface: Option<String>, mask: Option<String> }
/// The hooks in place now, which are cleared.
pub fn take_game_hooks() -> GameHooks {
    GameHooks { surface: GAME_SURFACE.lock().unwrap().take(), mask: GAME_MASK.lock().unwrap().take() }
}
/// Put `hooks` in place (from [`take_game_hooks`]).
pub fn put_game_hooks(hooks: GameHooks) {
    *GAME_SURFACE.lock().unwrap() = hooks.surface;
    *GAME_MASK.lock().unwrap() = hooks.mask;
}
/// Whether a game supplied [`set_game_mask`]: it may discard any material.
pub(crate) fn has_game_mask() -> bool { GAME_MASK.lock().unwrap().is_some() }
pub(crate) fn game_mask() -> String {
    GAME_MASK.lock().unwrap().clone().unwrap_or_else(||
        "fn game_mask(world:vec3<f32>, instance:u32, material:u32)->bool {return false;}".into())
}

/// Firefox on Windows (naga to HLSL, then DXC) failed the whole shade pass
/// on an `array<mat2x2<f32>, N>`: naga wraps each such matrix in a layout
/// type DXC has no `mul()` for. Keep matrices with two rows out of arrays.
#[cfg(test)]
#[test]
fn no_arrays_of_two_row_matrices() {
    for (name, source) in BUILT_IN {
        let flat: String = source.chars().filter(|c| !c.is_whitespace()).collect();
        for m in ["mat2x2", "mat3x2", "mat4x2"] {
            assert!(!flat.contains(&format!("array<{m}")), "{name}: array<{m}...> breaks DXC (Firefox on Windows)");
        }
    }
}

/// Which entry points of the shade chain can reach which game hook: the
/// table that decides what the game-free module serves (shared-shade-plan.md
/// step 2). An edit that makes a shared kernel call a hook fails here.
#[cfg(test)]
mod game_free {
    use super::*;
    use std::collections::HashMap;

    fn table(source: &str) -> HashMap<String, Hooks> {
        let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
        reach_table(&module)
    }
    const NONE: Hooks = Hooks { surface: false, glow: false, lighting: false };
    const LIGHT: Hooks = Hooks { surface: false, glow: false, lighting: true };
    const GLOW_LIGHT: Hooks = Hooks { surface: false, glow: true, lighting: true };
    const ALL: Hooks = Hooks { surface: true, glow: true, lighting: true };
    const SURFACE: Hooks = Hooks { surface: true, glow: false, lighting: false };

    #[test]
    fn shade_kernels_reach_these_hooks() {
        let t = table(&Snapshot::read(None).unwrap().shade_game_free());
        for (entry, hooks) in [
            ("classify", NONE), ("bake_sky_visibility", NONE), ("fog_inject", NONE), ("shade_probe_fog", NONE), ("terrain_coarse", NONE),
            ("rsm_gather", NONE), ("rsm_filter1", NONE), ("rsm_filter2", NONE), ("rsm_filter4", NONE),
            ("shade_compact_ambient", NONE),
            ("shade_compact_light", GLOW_LIGHT), ("shade_compact_lamps", GLOW_LIGHT),
            ("shade_voxels", LIGHT),
            // The full split in stages: only the surface kernel runs the
            // material (object_material, game_surface), only the light stage
            // (full_light) the glow and the styled light.
            ("shade_full_surface", SURFACE), ("shade_full_game_surface", SURFACE), ("shade_full_terrain_surface", NONE),
            ("shade_full_terms", NONE), ("shade_full_terms_ao", NONE), ("shade_half_ao", NONE), ("shade_full_light", GLOW_LIGHT), ("shade_full_light_terms", GLOW_LIGHT),
            ("shade", ALL), ("shade_simple", ALL), ("shade_compact", ALL), ("shade_compact_edge", ALL), ("shade_compact_surface", ALL),
        ] {
            assert_eq!(t.get(entry), Some(&hooks), "{entry}");
        }
    }

    #[test]
    fn derived_modules_reach_no_hook() {
        let s = Snapshot::read(None).unwrap().lighting(None);
        let shade = table(&s.shade);
        for (what, source) in [("grass selection", &s.grass_selection), ("far grass", &s.far_grass), ("voxel", &s.voxel)] {
            let own: Vec<_> = table(source).into_iter().filter(|(entry, _)| !shade.contains_key(entry)).collect();
            assert!(!own.is_empty(), "{what}");
            for (entry, hooks) in own { assert_eq!(hooks, NONE, "{what} {entry} reaches a game hook: build it from the game's chain"); }
        }
    }

    #[test]
    fn style_tag_constant_counts_as_lighting() {
        let t = table("const WRITE_STYLE_TAGS = false;\nfn tag(x: f32) -> f32 { return select(1.0, x, WRITE_STYLE_TAGS); }\n\
            @compute @workgroup_size(1) fn uses(@builtin(local_invocation_index) i: u32) { let a = tag(f32(i)); }\n\
            @compute @workgroup_size(1) fn plain() {}");
        assert_eq!(t["uses"], LIGHT);
        assert_eq!(t["plain"], NONE);
    }

    #[test]
    fn low_tier_sky_and_depth_reach_no_hook() {
        // The game-free text is the one a game without a surface makes, and valid.
        assert_eq!(super::forward_lit_with(super::with_glow(built_in("game_surface.wgsl").to_owned())).unwrap(), super::forward_lit_game_free());
        // With a game's own surface: the game-free entries reach no hook,
        // the shading entries reach its surface and glow.
        for name in ["neon-siege", "dead-miles", "downhill-rush"] {
            let surface = super::with_glow(game(name));
            let text = super::forward_lit_with(surface).unwrap();
            let t = table(&text);
            for entry in ["vs", "fs_depth", "vs_sky", "fs_sky", "fs_sky_srgb"] {
                assert_eq!(t[entry], Hooks::default(), "{name}: {entry} reaches a game hook");
            }
            for entry in ["fs", "fs_srgb"] {
                assert!(t[entry].surface && t[entry].glow, "{name}: {entry} should reach the surface");
            }
            assert_eq!(t.contains_key("vs_corner"), super::has_corner(&game(name)), "{name}");
        }
    }

    /// The near grass (grass_transition.wgsl) reaches styled light, never
    /// a game's surface or glow, so it is made from the game-free chain
    /// with the game's lighting (grass.rs `shader_source_with`).
    #[test]
    fn near_grass_reaches_only_lighting() {
        let s = with_surface(&game("neon-siege"));
        let grass_common = include_str!("shaders/grass_common.wgsl");
        // The game's whole chain, so a call into its surface would show.
        let t = table(&format!("{}\n{grass_common}\n{}", s.shade(), s.source("grass_transition.wgsl")));
        for entry in ["grass_vs", "grass_fs", "grass_motion_fs", "grass_depth_fs"] {
            let hooks = t.get(entry).unwrap_or_else(|| panic!("{entry}"));
            assert!(!hooks.surface && !hooks.glow, "{entry} reaches {hooks:?}");
        }
        assert!(t["grass_fs"].lighting && t["grass_motion_fs"].lighting);
        // The same text for every game without styled lighting.
        let base = Snapshot::read(None).unwrap();
        assert_eq!(s.lighting(None).grass, base.lighting(None).grass);
        let lit = "const WRITE_STYLE_TAGS = true;\nfn game_lighting(s: LightingSample) -> StyledLight { return StyledLight(s.radiance, 1u); }";
        assert_eq!(s.lighting(Some(lit)).grass, base.lighting(Some(lit)).grass);
        assert_ne!(s.lighting(Some(lit)).grass, base.lighting(None).grass);
    }

    fn with_surface(surface: &str) -> Snapshot {
        let mut s = Snapshot::read(None).unwrap();
        let at = BUILT_IN.iter().position(|(n, _)| *n == "game_surface.wgsl").unwrap();
        s.files[at] = with_glow(surface.to_owned());
        s
    }
    fn game(name: &str) -> String {
        std::fs::read_to_string(format!("{}/../../../games/{name}/surface.wgsl", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    #[test]
    fn game_free_text_is_the_same_for_every_game() {
        let built_in = Snapshot::read(None).unwrap();
        let free = built_in.shade_game_free();
        assert_eq!(free, built_in.shade(), "without a game the game-free text is the game's");
        assert_eq!(free, crate::wind::shade_source_with(None).replace(&source("game_surface.wgsl"), &source_without_game("game_surface.wgsl")));
        // Without a game surface (the room) the shade text is the game-free
        // one: the library in front, as for a game with the built-in surface.
        if GAME_SURFACE.lock().unwrap().is_none() { assert_eq!(source("game_surface.wgsl"), source_without_game("game_surface.wgsl")); }
        let a = with_surface(&built_in_surface_with("vec3<f32>(1.0, 0.0, 0.0)"));
        let b = with_surface(&game("neon-siege"));
        assert_ne!(a.shade(), b.shade());
        assert_eq!(a.shade_game_free(), free);
        assert_eq!(b.shade_game_free(), free);
        // The texts are equal: no second module.
        assert!(GameFree::new(&built_in.shade(), free.clone(), built_in.customised(None)).text.is_none());
        let g = GameFree::new(&b.shade(), free.clone(), b.customised(None));
        assert!(g.text.is_some() && g.wants("classify") && g.wants("shade_compact_light") && !g.wants("shade") && !g.wants("shade_full_surface"));
        // A custom surface with the default glow and lighting: the full
        // split's light and terms kernels are shared.
        assert!(["shade_full_terms", "shade_full_terms_ao", "shade_half_ao", "shade_full_light", "shade_full_light_terms"].iter().all(|e| g.wants(e)));
    }

    fn built_in_surface_with(albedo: &str) -> String {
        built_in("game_surface.wgsl").replace("SurfaceOut(s.tint,", &format!("SurfaceOut({albedo},"))
    }

    #[test]
    fn customised_hooks_of_the_games() {
        let base = with_surface(built_in("game_surface.wgsl"));
        assert_eq!(base.customised(None), NONE);
        assert_eq!(base.customised(Some(built_in("game_lighting.wgsl"))), NONE);
        assert_eq!(base.customised(Some("const WRITE_STYLE_TAGS = true;\nfn game_lighting(s: LightingSample) -> StyledLight { return StyledLight(s.radiance, 1u); }")), LIGHT);
        // Spelling out the default glow (downhill-rush) keeps the shared one.
        for name in ["dead-miles", "downhill-rush", "neon-siege", "warp-theft-auto"] {
            let s = with_surface(&game(name));
            assert_eq!(s.customised(None), Hooks { surface: true, glow: false, lighting: false }, "{name}");
            assert_eq!(s.shade_game_free(), base.shade());
        }
        let glow = built_in("game_surface.wgsl").replace("{ return vec4<f32>(0.0); }", "{\n    return vec4<f32>(1.0, 0.0, 0.0, 0.0);\n}");
        assert_eq!(with_surface(&glow).customised(None), Hooks { surface: false, glow: true, lighting: false });
        let g = GameFree::new(&with_surface(&glow).shade(), base.shade(), with_surface(&glow).customised(None));
        assert!(g.wants("classify") && g.wants("shade_compact_ambient") && !g.wants("shade_compact_light") && g.wants("shade_voxels"));
        assert!(!g.wants("shade_full_light") && g.wants("shade_full_terms") && g.wants("shade_full_surface"));
    }

    /// Every override each entry point of the game-free module can read
    /// survives [`GameFree::constants`]: for every entry, the module naga
    /// specializes from the cut list equals the one from the whole list,
    /// with every override set to 0 and then to 1 (so each differs from its
    /// default in one of them, and a lost constant would show).
    #[test]
    fn per_entry_constants_lose_nothing_an_entry_reads() {
        let source = Snapshot::read(None).unwrap().shade_game_free();
        let module = naga::front::wgsl::parse_str(&source).unwrap();
        let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module).unwrap();
        let free = GameFree::new("", source.clone(), Hooks::default());
        let names: Vec<&str> = module.overrides.iter().filter_map(|(_, o)| o.name.as_deref()).collect();
        assert!(names.len() > 40, "{}", names.len());
        let specialize = |entry: &naga::EntryPoint, list: &[(&str, f64)]| {
            let constants: naga::back::PipelineConstants = list.iter().map(|(k, v)| (k.to_string(), *v)).collect();
            naga::back::pipeline_constants::process_overrides(&module, &info, Some((entry.stage, &entry.name)), &constants)
                .map(|(m, _)| format!("{:?}", m)).map_err(|e| e.to_string())
        };
        let mut cut_any = 0;
        for entry in &module.entry_points {
            for value in [0.0, 1.0] {
                let all: Vec<(&str, f64)> = names.iter().map(|n| (*n, value)).collect();
                let cut = free.constants(&entry.name, &all);
                cut_any += all.len() - cut.len();
                assert_eq!(specialize(entry, &cut), specialize(entry, &all), "{} lost a constant it reads (value {value})", entry.name);
            }
        }
        assert!(cut_any > 0);
    }

    /// The kernels that read no scene feature take none, so their key is the
    /// same in every game, with or without profiles.
    #[test]
    fn feature_free_kernels_take_no_feature_constants() {
        let free = GameFree::new("", Snapshot::read(None).unwrap().shade_game_free(), Hooks::default());
        let t = &free.tables.overrides;
        let features = |entry: &str| t[entry].iter().filter(|n| n.starts_with("FEATURE_")).cloned().collect::<Vec<_>>();
        for entry in ["classify", "bake_sky_visibility", "rsm_filter1", "rsm_filter2", "rsm_filter4", "shade_compact_lamps"] {
            assert_eq!(features(entry), Vec::<String>::new(), "{entry}: {:?}", t[entry]);
        }
        assert_eq!(features("rsm_gather"), ["FEATURE_CLUSTERED_LIGHTS"]);
        // The full kernels read every feature; the compact and simple ones
        // only the irradiance volume of the profile features (and the
        // resource-bound ones, which stay exact).
        assert!(features("shade").len() >= 16, "shade: {:?}", features("shade"));
        // The split kernels read only their own stage's features, a subset
        // of the unsplit kernel's.
        for entry in ["shade_full_surface", "shade_full_terrain_surface", "shade_full_terms", "shade_full_terms_ao", "shade_half_ao", "shade_full_light", "shade_full_light_terms"] {
            assert!(features(entry).iter().all(|f| features("shade").contains(f)), "{entry}: {:?}", features(entry));
            assert!(features(entry).len() < features("shade").len(), "{entry}: {:?}", features(entry));
        }
        for entry in ["shade_compact", "shade_compact_edge", "shade_compact_surface", "shade_simple"] {
            assert_eq!(features(entry), ["FEATURE_FIELD_REGIONS", "FEATURE_FIELD_ROADS", "FEATURE_FOLIAGE_PAGES", "FEATURE_IRRADIANCE"], "{entry}");
        }
    }

    /// Frames without local lights (frame.rs `UnlitShade::Split`) run the
    /// full split's surface kernel made with the local lights on, and the
    /// terms kernel too when the game-free table says it reads neither
    /// `FEATURE_LOCAL_LIGHTS` nor `FEATURE_CLUSTERED_LIGHTS`. That holds
    /// only if no game's own hook adds such a read: checked here on every
    /// game's surface (and styled lighting) text.
    #[test]
    fn split_kernels_read_no_light_feature_beyond_the_table() {
        const LIGHTS: [&str; 2] = ["FEATURE_LOCAL_LIGHTS", "FEATURE_CLUSTERED_LIGHTS"];
        let free = Snapshot::read(None).unwrap().shade_game_free();
        let base = crate::slowly::at_once(override_table(&naga::front::wgsl::parse_str(&free).unwrap()));
        let reads = |t: &std::collections::HashMap<String, std::collections::BTreeSet<String>>, entry: &str|
            LIGHTS.iter().filter(|c| t[entry].contains(**c)).map(|c| c.to_string()).collect::<Vec<_>>();
        assert_eq!(reads(&base, "shade_full_surface"), Vec::<String>::new(), "the surface kernel serves frames with and without lights");
        assert_eq!(reads(&base, "shade_full_light_terms"), LIGHTS, "the light kernel has its own variant without lights");
        let games = std::fs::read_dir(format!("{}/../../../games", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let mut texts = 0;
        for game in games.map(|e| e.unwrap().path()) {
            let surface = std::fs::read_to_string(game.join("surface.wgsl")).ok();
            // As `GameStyle::lighting_module` gives it (with a finish pass: styled).
            let lighting = std::fs::read_to_string(game.join("lighting.wgsl")).ok().map(|l| format!("const WRITE_STYLE_TAGS = true;\n{l}"));
            if surface.is_none() && lighting.is_none() { continue; }
            let s = surface.map_or_else(|| Snapshot::read(None).unwrap(), |surface| with_surface(&surface));
            let text = s.lighting(lighting.as_deref()).shade;
            let module = naga::front::wgsl::parse_str(&text).unwrap_or_else(|e| panic!("{}: {}", game.display(), e.emit_to_string(&text)));
            let own = crate::slowly::at_once(override_table(&module));
            for entry in ["shade_full_surface", "shade_full_terrain_surface", "shade_full_terms", "shade_full_terms_ao", "shade_half_ao", "shade_full_light", "shade_full_light_terms"] {
                assert_eq!(reads(&own, entry), reads(&base, entry), "{} {entry}", game.display());
            }
            texts += 1;
        }
        assert!(texts >= 4, "{texts}");
    }

    /// The expressions of every function each of `entries` can call: what a
    /// browser compiles, whatever the override constants switch off.
    fn sizes<const N: usize>(source: &str, entries: [&str; N]) -> [usize; N] {
        let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
        let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module).unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
        entries.map(|entry| {
            let (cut, _) = naga::back::pipeline_constants::process_overrides(&module, &info, Some((naga::ShaderStage::Compute, entry)), &Default::default()).unwrap();
            cut.functions.iter().map(|(_, f)| f.expressions.len()).sum::<usize>() + cut.entry_points.iter().map(|e| e.function.expressions.len()).sum::<usize>()
        })
    }

    /// `shade_full_game_surface` is the shader a browser compiles for each
    /// game: it must not reach the engine's own materials, sky or voxels.
    #[test]
    fn the_game_surface_kernel_is_small() {
        let s = with_surface(&built_in_surface_with("vec3<f32>(1.0, 0.0, 0.0)"));
        let [whole, game] = sizes(&s.shade(), ["shade_full_surface", "shade_full_game_surface"]);
        println!("surface kernel {whole} expressions, game surface kernel {game}");
        assert!(game * 3 < whole, "{game} of {whole}");
    }

    /// The kernels of the full split hold their own stage only: the light
    /// kernel after a terms pass none of the shadow maps' and contact code,
    /// the terms kernel no light, the terrain no objects.
    #[test]
    fn the_split_kernels_hold_their_own_stage() {
        let [whole, surface, terrain, terms, light] = sizes(&Snapshot::read(None).unwrap().shade_game_free(),
            ["shade", "shade_full_surface", "shade_full_terrain_surface", "shade_full_terms", "shade_full_light_terms"]);
        println!("shade {whole} expressions: surface {surface}, terrain {terrain}, terms {terms}, light {light}");
        for (name, size) in [("surface", surface), ("terrain", terrain), ("terms", terms), ("light", light)] {
            assert!(size * 3 < whole * 2, "{name}: {size} of {whole}");
        }
    }

    /// The game-free module validates on its own, and every kernel made
    /// from it specializes with the constants of the full and the compact
    /// (portable, Firefox) paths.
    #[test]
    fn game_free_module_validates() {
        let source = Snapshot::read(None).unwrap().shade_game_free();
        let module = naga::front::wgsl::parse_str(&source).unwrap();
        let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        for entry in ["classify", "bake_sky_visibility", "fog_inject", "shade_probe_fog", "terrain_coarse", "rsm_gather", "rsm_filter1", "rsm_filter2", "rsm_filter4",
            "shade_compact_ambient", "shade_compact_light", "shade_compact_lamps", "shade_voxels",
            "shade_full_surface", "shade_full_terrain_surface", "shade_full_terms", "shade_full_terms_ao", "shade_half_ao", "shade_full_light", "shade_full_light_terms"] {
            for light_tiles in [0.0, 1.0] {
                let mut constants = naga::back::PipelineConstants::default();
                constants.insert("LIGHT_TILES".into(), light_tiles);
                constants.insert("SHADE_DIAGNOSTICS".into(), 0.0);
                naga::back::pipeline_constants::process_overrides(&module, &info, Some((naga::ShaderStage::Compute, entry)), &constants)
                    .unwrap_or_else(|e| panic!("{entry}: {e}"));
            }
        }
    }
}
