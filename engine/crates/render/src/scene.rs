//! What gets drawn: cluster meshes, instances of them, materials, the
//! textures they sample and the sky. Built on the CPU, uploaded once.

use crate::cluster::{ClusterMesh, GpuCluster, Vertex};
use bytemuck::{Pod, Zeroable};
use glam::{Affine3A, Vec3};
use std::collections::HashMap;

/// Material flags.
pub const ALPHA_TEST: u32 = 1;
/// An opaque untextured proxy carries its ordinary negative material layer
/// offset by this amount. This preserves the procedural surface number and
/// all material flags without an additional WebGPU binding.
/// Far below any game's own negative layers: Spellstorm packs aux offsets
/// into them (`-2 - (kind | aux << 3)`), which passed -65536 and made its
/// walls, floors and wizards dithered-away "proxies".
pub const LOD_PROXY_LAYER_BIAS: i32 = -(1 << 30);
pub const TERRAIN: u32 = 2;
pub const ROAD: u32 = 4;
pub const TWO_SIDED: u32 = 8;
/// Albedo projected from world space along the dominant normal axis.
pub const TRIPLANAR: u32 = 16;
/// A glossy clear coat over the base (car paint).
pub const CLEARCOAT: u32 = 32;
/// Photographed low grass cards: upward lighting normal and root occlusion.
pub const GRASS: u32 = 64;
/// Glass/blended surfaces must not become opaque ambient-light occluders.
/// This flag does not change the material's rasterization or albedo.
pub const NO_AMBIENT_OCCLUSION: u32 = 128;
/// Drawn by the sorted forward pass, never the opaque or shadow raster pass.
pub const BLEND: u32 = 256;
/// Leaf or needle material with diffuse transmission. May also use alpha-tested coverage.
/// `metal` is its breadth: 0 needles, 1 broad leaves, which pass more light.
/// With an alpha-tested texture it says what the card is instead: 1 for a spray
/// painted on a flat card, which dissolves when the camera looks along it.
pub const THIN_FOLIAGE: u32 = 512;
/// Self-lit surface (lava, lamps, tracers): adds `tint * scale` nits of
/// radiance; `scale` is the emission, not a repeat. With a texture `layer`
/// (uv-mapped) the textured colour glows instead: screens and signs.
/// A negative `scale` emits `-scale` and marks a light's face
/// (`light_face::LightFace::material`): screen-space reflections leave it to
/// that light's own specular instead of counting its light twice.
pub const EMISSIVE: u32 = 1024;
/// Procedural rock (Growing Guns' rock_surface): world-space pits, cracks
/// and moss on a block's faces, tinted by `tint`; `scale` 0..1 is damage
/// (more and darker cracks). Meant for unit-cube blocks (hewn bricks).
/// With a texture layer, samples a shared mipmapped stone surface instead:
/// RGB albedo, normal XY, normal B signed 32 mm height, and normal alpha
/// roughness multiplier. Height 1 disables parallax for custom rock maps. The repeat
/// is `stone_surface::REPEAT_METRES`; `scale` still carries damage.
pub const ROCK: u32 = 2048;
/// Procedural flowing lava (Growing Guns' lava_flow), unlit: an animated
/// emissive surface in world XZ; `tint * scale` is the radiance in nits of a
/// white pixel. Follows `Lighting::time`. Reads its noise from
/// `Scene::noise` (Godot's 256 px lava texture) when the scene has one,
/// else from a built-in gradient noise of the same statistics.
pub const LAVA: u32 = 4096;

/// Pixel art: sample the albedo's top mip (the sharp source pixels, like
/// Godot's nearest filter without mipmaps) for colour and alpha test. Upload
/// the image nearest-upscaled so linear filtering keeps hard pixel edges.
pub const PIXEL_ART: u32 = 8192;

/// Live display layer: only mip 2 (512 square) and below contain video.
/// Use with EMISSIVE and `Scene::add_live_screen_texture`.
pub const LIVE_SCREEN: u32 = 16384;

/// A game's own surface shader: `render::set_game_surface` supplies
/// `game_surface` (see shaders/game_surface.wgsl), which sets albedo,
/// normal, roughness, metalness and emission. `layer` holds -2 - kind.
pub const SURFACE: u32 = 32768;

/// Material flags 16..29 hold 1 + an index into `Scene::car_materials`: a
/// procedural car surface (car_material.wgsl). Read them with [`car_tag`].
pub const CAR_SHIFT: u32 = 16;
pub const CAR_MASK: u32 = 0x3fff << CAR_SHIFT;

/// Skin: wrapped, red-shifted diffuse (light scattering under the skin),
/// sunlight shining through thin parts such as ears and fingers (thickness
/// from the sun shadow map), and a two-lobe skin specular. With HAIR as
/// well, the albedo texture's alpha says per texel: 0 hair, 0.5 skin, 1
/// neither (the material's plain lighting), linear between. See
/// docs/skin-and-hair.md.
pub const SKIN: u32 = 1 << 30;
/// Hair: two shifted highlights along the strands (Kajiya-Kay/Marschner
/// style) and light scattered through the hair. Strands run along the
/// instance's up axis over the surface. Alone, the whole material is hair.
pub const HAIR: u32 = 1 << 31;

/// Which car surface material `flags` select: 0 none, else 1 + index.
pub const fn car_tag(flags: u32) -> u32 { (flags & CAR_MASK) >> CAR_SHIFT }

/// Material layer of procedural bark (shade.wgsl bark_surface) on wood that
/// has no texture: `scale` is the plate size in metres, `tint` the plates'
/// and furrows' mean (what voxels of the wood take), `metal` the kind of
/// bark (plant_growth_assembly::Look::bark); the wood itself is never metal.
pub const BARK_LAYER: i32 = -3;

/// One procedural car surface: paint, or another part of a car, with its
/// wear and grime. The meaning of each field is in car_material.wgsl; the
/// CLI fills these from engine/data/car_materials.toml.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct GpuCarMaterial {
    /// rgb paint or part colour (linear), w: kind.
    pub colour: [f32; 4],
    /// rgb pearl shift / candy flake colour, w: paint finish.
    pub second: [f32; 4],
    /// Base roughness, metalness, clear coat, coat roughness.
    pub surface: [f32; 4],
    /// Flake amount, flake size (m), flake spread, orange peel.
    pub flake: [f32; 4],
    /// Chips, scratches, polish swirls, sun fade.
    pub wear: [f32; 4],
    /// Dust, mud, rust, seed.
    pub grime: [f32; 4],
    /// rgb dust colour, w: mud wetness.
    pub dirt: [f32; 4],
    /// Object-space bounds: min y, max y, min z, max z.
    pub body: [f32; 4],
    /// Front axle z, rear axle z, wheel radius, half track (negative: a wheel).
    pub axles: [f32; 4],
}

/// Forward blend data, separate from the fixed GPU material layout.
#[derive(Clone, Copy, Debug)]
pub struct BlendMaterial {
    pub alpha: f32,
    pub double_sided: bool,
    /// Water vertices provide signed depth in metres and bank coverage in UV.
    pub water: bool,
    /// Add source radiance without attenuating the destination.
    pub additive: bool,
    /// Sort by the instance origin instead of per triangle (like Godot):
    /// nested shells at one centre draw in instance order.
    pub object_sort: bool,
    /// Bend the opaque scene seen through this surface (screen-space
    /// refraction). Drawn only when the renderer has refraction enabled.
    pub refraction: Option<Refraction>,
}

/// Screen-space refraction of a blended surface. The background is the
/// opaque scene behind it (layers of glass behind keep their unbent light).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Refraction {
    /// Index of refraction, 1..3 (window glass 1.5, water 1.33).
    pub ior: f32,
    /// Metres light travels inside before leaving parallel to where it came
    /// in (a pane, 0..6.5 m). [`Refraction::SOLID`] (or more) treats the
    /// surface as the front of a solid that reaches the background.
    pub thickness: f32,
}

impl Refraction {
    pub const SOLID: f32 = f32::INFINITY;
    /// 4 mm window glass.
    pub const WINDOW: Refraction = Refraction { ior: 1.5, thickness: 0.004 };
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, serde::Serialize, serde::Deserialize)]
pub struct Material {
    /// Albedo tint (linear), multiplied with the texture.
    pub tint: [f32; 3],
    /// Texture array layer, or -1 for none. LAVA with -2 uses mesh UVs for small molten chambers.
    pub layer: i32,
    pub roughness: f32,
    pub flags: u32,
    /// World-space metres per texture repeat (triplanar/planar materials).
    pub scale: f32,
    /// Metalness 0..1.
    pub metal: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct GpuInstance {
    /// Rows of the 3x4 object-to-world transform.
    pub rows: [[f32; 4]; 3],
    /// World-space bounding sphere.
    pub sphere: [f32; 4],
    pub first_cluster: u32,
    pub cluster_count: u32,
    /// Largest axis scale: errors and radii grow with it.
    pub scale: f32,
    /// Instance flags (FOLIAGE: fills the canopy volume for GI).
    pub flags: u32,
}

pub const FOLIAGE: u32 = 1;
/// An instance whose opaque geometry supplies near-field ambient occluders.
pub const SOLID: u32 = 2;
/// Small ground cover receives shadows but does not fill the sun shadow map.
pub const NO_SHADOW: u32 = 4;
/// Fixed-pool grass with per-view opaque/transparent transition selection.
pub const LIVE_GRASS: u32 = 8;
/// Ground-cover wind response without enabling a live distance transition.
pub const WIND_GRASS: u32 = 16;
/// A rigid vegetation part driven by the shared hierarchical GPU pose pass.
pub const PART_WIND: u32 = 32;
/// Weighted vertices are updated by the shared skinning pass. Dynamic shadow
/// caster; temporal history is rejected until deformation vectors are supplied.
pub const SKINNED: u32 = 64;
/// GPU debris touching lava: use the shared molten surface shading. Every
/// bit is taken, so this shares bit 7 with `part_wind::HISTORY_EPOCH`, which
/// only PART_WIND instances carry: it means molten only without PART_WIND
/// (see [`is_molten`]; wind-woken trees glowed red when shade read bit 7 alone).
pub const MOLTEN_DEBRIS: u32 = 128;

/// Whether instance `flags` ask for molten shading (shade.wgsl tests the same).
pub const fn is_molten(flags: u32) -> bool { flags & (MOLTEN_DEBRIS | PART_WIND) == MOLTEN_DEBRIS }

// Bit 7 is reserved for part_wind::HISTORY_EPOCH. The GPU toggles it when a
// sleeping assembly wakes, so motion history rejects the old pose once while
// ordinary foliage/material and per-camera visibility flags remain unchanged.

/// Bits 8..15: hidden from camera view 0..7 (still casts shadows and shows in
/// other views). Set with [`GpuInstance::hide_in_views`].
pub const HIDE_IN_VIEW_SHIFT: u32 = 8;
pub const HIDE_IN_VIEW_MASK: u32 = 0xff << HIDE_IN_VIEW_SHIFT;

/// Explicit source provenance for render diagnostics. These bits are in
/// `GpuInstance::flags`, not material flags, and do not select rendering policy.
pub const INSTANCE_CATEGORY_SHIFT: u32 = 24;
pub const INSTANCE_CATEGORY_MASK: u32 = 7 << INSTANCE_CATEGORY_SHIFT;

/// Bits 16..23: a hit flash, 0..255 (the body glows white for a moment,
/// strongest at its edges). Set with [`GpuInstance::set_hit_flash`].
pub const HIT_FLASH_SHIFT: u32 = 16;
pub const HIT_FLASH_MASK: u32 = 0xff << HIT_FLASH_SHIFT;
/// Bits 27..31: wounds, 0..31 (wet blood stains spreading over the
/// surface). Set with [`GpuInstance::set_wounds`].
pub const WOUNDS_SHIFT: u32 = 27;
pub const WOUNDS_MASK: u32 = 0x1f << WOUNDS_SHIFT;

#[repr(u32)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum GeometryCategory {
    #[default]
    Other = 0,
    Terrain = 1,
    Trees = 2,
    Grass = 3,
    Cars = 4,
    /// Buildings, walls and other built things. A label for diagnostics and
    /// games: any rigid opaque geometry outside Trees and Grass hides foliage
    /// behind it before selection, whatever its category.
    Structures = 5,
}

impl GeometryCategory {
    pub const ALL: [Self; 6] = [Self::Other, Self::Terrain, Self::Trees, Self::Grass, Self::Cars, Self::Structures];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Other => "other", Self::Terrain => "terrain", Self::Trees => "trees",
            Self::Grass => "grass", Self::Cars => "cars", Self::Structures => "structures",
        }
    }

    pub const fn exclusion_bit(self) -> u32 { 1 << self as u32 }
}

/// Camera views belonging to one player, including both eyes in stereo.
#[derive(Clone, Copy)]
pub struct PlayerViews(u8);

impl PlayerViews {
    pub fn for_player(view_players: &[usize], player: usize) -> Self {
        let mut mask = 0;
        for (view, &owner) in view_players.iter().take(u8::BITS as usize).enumerate() {
            if owner == player {
                mask |= 1 << view;
            }
        }
        Self(mask)
    }

    /// Hidden views for first-person geometry.
    pub fn hide_from_others(self) -> u8 { !self.0 }

    /// Hidden views for the owner's world model.
    pub fn hide_from_owner(self) -> u8 { self.0 }
}

impl GpuInstance {
    pub const fn category(&self) -> GeometryCategory {
        match (self.flags & INSTANCE_CATEGORY_MASK) >> INSTANCE_CATEGORY_SHIFT {
            1 => GeometryCategory::Terrain, 2 => GeometryCategory::Trees,
            3 => GeometryCategory::Grass, 4 => GeometryCategory::Cars, 5 => GeometryCategory::Structures,
            _ => GeometryCategory::Other,
        }
    }

    /// Changes diagnostic provenance only; wind, shadows and occlusion flags stay intact.
    /// Hide this instance from the camera views in `mask` (bit i: view i),
    /// e.g. a first-person player's own body. Shadows are unaffected.
    pub fn hide_in_views(&mut self, mask: u8) {
        self.flags = (self.flags & !HIDE_IN_VIEW_MASK) | (u32::from(mask) << HIDE_IN_VIEW_SHIFT);
    }

    /// How white the body flashes this frame, 0 (not) to 1.
    pub fn set_hit_flash(&mut self, k: f32) {
        let v = (k.clamp(0.0, 1.0) * 255.0).round() as u32;
        self.flags = (self.flags & !HIT_FLASH_MASK) | (v << HIT_FLASH_SHIFT);
    }

    /// How bloodied the body is, 0 (clean) to 1 (covered).
    pub fn set_wounds(&mut self, k: f32) {
        let v = (k.clamp(0.0, 1.0) * 31.0).round() as u32;
        self.flags = (self.flags & !WOUNDS_MASK) | (v << WOUNDS_SHIFT);
    }

    pub fn set_category(&mut self, category: GeometryCategory) {
        self.flags = (self.flags & !INSTANCE_CATEGORY_MASK) | ((category as u32) << INSTANCE_CATEGORY_SHIFT);
    }
}

/// CPU source counts, not selected GPU work. Empty reserved pool slots count
/// toward `instances` only; referenced clusters include every available LOD.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GeometryCategoryCounts {
    pub instances: u64,
    pub active_instances: u64,
    pub referenced_clusters: u64,
}

pub const MAX_SOLID_SEGMENTS: usize = 6;

/// Static object-space proxy. Shaders fetch the current transform from the
/// existing instance buffer, so moving/rotating cars need no proxy re-upload.
/// WGSL layout: center:vec4f, half_extent:vec4f, meta:vec4u (48 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct GpuSolidOccluder {
    /// Object-space box center; w is reserved (zero).
    pub center: [f32; 4],
    /// Object-space half-extents; w is their bounding-sphere radius.
    pub half_extent: [f32; 4],
    /// x: owner instance index, y/z/w reserved (zero).
    pub meta: [u32; 4],
}

fn clip_axis(polygon: &[Vec3], axis: usize, plane: f32, keep_greater: bool) -> Vec<Vec3> {
    let mut out=Vec::with_capacity(polygon.len()+1);
    let Some(mut previous)=polygon.last().copied() else{return out;};
    let inside=|point:Vec3|if keep_greater{point[axis]>=plane}else{point[axis]<=plane};
    let mut was_inside=inside(previous);
    for &point in polygon {
        let is_inside=inside(point);
        if is_inside!=was_inside {
            let t=(plane-previous[axis])/(point[axis]-previous[axis]);
            let mut intersection=previous.lerp(point,t.clamp(0.0,1.0));
            intersection[axis]=plane;
            out.push(intersection);
        }
        if is_inside{out.push(point);}
        previous=point;was_inside=is_inside;
    }
    out
}

/// Fit a small number of local boxes from actual opaque triangle coverage.
/// Slicing along the body's longest horizontal axis prevents one tall cabin
/// box from extending over both the bonnet and boot. It is a bounded proxy,
/// not a claim to reconstruct every wheel arch or cavity from the mesh.
fn solid_segments(triangles: &[[Vec3;3]]) -> Vec<(Vec3,Vec3)> {
    let mut lo=Vec3::splat(f32::INFINITY);let mut hi=Vec3::splat(f32::NEG_INFINITY);
    for triangle in triangles {for &point in triangle {lo=lo.min(point);hi=hi.max(point);}}
    if !lo.is_finite() || !hi.is_finite(){return Vec::new();}
    let extent=hi-lo;let axis=if extent.z>=extent.x{2}else{0};
    if extent[axis]<=0.001{return Vec::new();}
    let step=extent[axis]/MAX_SOLID_SEGMENTS as f32;
    let mut boxes=Vec::with_capacity(MAX_SOLID_SEGMENTS);
    for segment in 0..MAX_SOLID_SEGMENTS {
        let lower=lo[axis]+step*segment as f32;
        let upper=if segment+1==MAX_SOLID_SEGMENTS{hi[axis]}else{lo[axis]+step*(segment+1) as f32};
        let mut part_lo=Vec3::splat(f32::INFINITY);let mut part_hi=Vec3::splat(f32::NEG_INFINITY);
        for triangle in triangles {
            let tri_lo=triangle[0][axis].min(triangle[1][axis]).min(triangle[2][axis]);
            let tri_hi=triangle[0][axis].max(triangle[1][axis]).max(triangle[2][axis]);
            if tri_hi<lower || tri_lo>upper{continue;}
            let clipped=clip_axis(&clip_axis(triangle,axis,lower,true),axis,upper,false);
            for point in clipped{part_lo=part_lo.min(point);part_hi=part_hi.max(point);}
        }
        if !part_lo.is_finite() || !part_hi.is_finite(){continue;}
        let half=(part_hi-part_lo)*0.5;
        // Do not inflate isolated open sheets into a fictitious solid volume.
        if half.min_element()<=0.001{continue;}
        let inset=half*0.08;
        let inset=inset.min(Vec3::splat(0.04));
        for dimension in 0..3 {
            if dimension!=axis || segment==0{part_lo[dimension]+=inset[dimension];}
            if dimension!=axis || segment+1==MAX_SOLID_SEGMENTS{part_hi[dimension]-=inset[dimension];}
        }
        // Adjacent longitudinal slices meet exactly: no artificial slit every
        // segment. Only the exterior shell is inset to reduce self-occlusion.
        boxes.push(((part_lo+part_hi)*0.5,(part_hi-part_lo)*0.5));
    }
    boxes
}

/// Terrain heights on a regular grid, for GI occlusion (and later grass).
#[derive(Default, Clone)]
pub struct Heightfield {
    pub origin: [f32; 2],
    pub cell: f32,
    pub w: u32,
    pub h: u32,
    pub heights: Vec<f32>,
}

pub struct MeshRef {
    pub first_cluster: u32,
    pub cluster_count: u32,
    pub sphere: [f32; 4],
}

/// Encoding of the RGB normal components in a source image. This must be
/// supplied by the asset caller, never inferred from colour/profile metadata.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NormalEncoding {
    /// Ordinary normal-map data: RGB already holds linear UNORM components.
    #[default]
    LinearUnorm,
    /// The file applied the IEC sRGB transfer function to its UNORM components.
    SrgbTransferred,
}

impl NormalEncoding {
    fn decode(self, image: &mut image::RgbaImage) {
        if self == Self::LinearUnorm { return; }
        // Decode at source resolution, before any resize/mip filtering. The
        // texture array remains linear RGBA8 UNORM; alpha is coverage/data.
        let table: [u8; 256] = std::array::from_fn(|byte| {
            let encoded = byte as f64 / 255.0;
            let linear = if encoded <= 0.04045 { encoded / 12.92 }
                else { ((encoded + 0.055) / 1.055).powf(2.4) };
            (linear * 255.0).round() as u8
        });
        for pixel in image.pixels_mut() {
            for channel in &mut pixel.0[..3] { *channel = table[*channel as usize]; }
        }
    }
}

/// Rebuild the full albedo and tangent-space normal of one texture layer.
pub type GeneratedTexture = std::sync::Arc<dyn Fn() -> (image::RgbaImage, image::RgbaImage) + Send + Sync>;

/// Textures to put in the albedo array (all resized to one size).
pub struct TextureSource {
    pub name: String,
    pub rgba: image::RgbaImage,
    /// Tangent-space normal map in linear UNORM (OpenGL convention), if any.
    /// Source transfer encoding has already been removed before GPU mipmaps.
    pub normal: Option<image::RgbaImage>,
    /// Material map in linear UNORM, glTF's packing: R ambient occlusion,
    /// G roughness, B metalness. Each multiplies the material's value
    /// (`Material::roughness`, `Material::metal`), so 255 keeps it. Sampled
    /// with the albedo's uv by uv-mapped and TRIPLANAR materials.
    pub orm: Option<image::RgbaImage>,
}

impl TextureSource {
    pub fn new(name: impl Into<String>, rgba: image::RgbaImage) -> Self {
        TextureSource { name: name.into(), rgba, normal: None, orm: None }
    }
}

/// A texture's sibling map: `x_albedo.jpg` has `x_KIND.jpg` (or .png),
/// and Poly Haven's `x_diff_1k.jpg` has `x_KIND_1k.jpg`. The first of
/// `kinds` that exists.
pub fn sibling_map(albedo: &std::path::Path, kinds: &[&str]) -> Option<std::path::PathBuf> {
    let stem = albedo.file_stem()?.to_str()?;
    let (prefix, suffix) = ["_albedo", "_diff", "_diffuse", "_basecolor", "_color"].iter().find_map(|token| {
        let at = stem.rfind(token)?;
        let rest = &stem[at + token.len()..];
        (rest.is_empty() || rest.starts_with('_')).then(|| (&stem[..at], rest))
    })?;
    kinds.iter().flat_map(|k| ["jpg", "png"].map(|e| albedo.with_file_name(format!("{prefix}_{k}{suffix}.{e}")))).find(|p| crate::files::exists(p))
}

/// The files [`Scene::add_texture`] reads for `albedo`: itself and the maps
/// beside it.
pub fn texture_files(albedo: &std::path::Path) -> Vec<std::path::PathBuf> {
    std::iter::once(albedo.to_path_buf()).chain(["normal", "nor_gl", "orm", "arm", "ao", "occlusion", "rough", "roughness", "metal", "metallic", "metalness"]
        .iter().filter_map(|kind| sibling_map(albedo, &[kind]))).collect()
}

/// Decode an albedo with its sibling normal and material maps, or take them
/// from [`crate::precook`] where [`decode_texture_ahead`] ran.
fn decode_texture(path: &std::path::Path, encoding: NormalEncoding) -> Result<TextureSource, String> {
    crate::precook::scope(&format!("texture/{}/{encoding:?}", path.display()), || {
        let mut maps = crate::precook::step_pictures("maps", || decode_maps(path, encoding).map(|t| vec![Some(t.rgba), t.normal, t.orm]))?.into_iter();
        let mut next = || maps.next().flatten();
        Ok(TextureSource { name: path.display().to_string(), rgba: next().ok_or("a texture without colour")?, normal: next(), orm: next() })
    })
}

/// Inside [`crate::precook::record`]: what [`Scene::add_texture_with_normal_encoding`]
/// will decode for `path`.
pub fn decode_texture_ahead(path: &std::path::Path, encoding: NormalEncoding) { let _ = decode_texture(path, encoding); }

fn decode_maps(path: &std::path::Path, encoding: NormalEncoding) -> Result<TextureSource, String> {
    // The normal map sits beside the albedo: x_albedo.jpg, x_normal.jpg
    // (or .png), or Poly Haven's x_diff_1k.jpg, x_nor_gl_1k.jpg.
    let normal_path = sibling_map(path, &["normal", "nor_gl"]);
    let (img, normal, orm) = crate::par::scope(|s| {
        let n = s.spawn(|| normal_path.and_then(|p| crate::files::open_image(p).ok()).map(|i| {
            let mut normal = i.to_rgba8();
            encoding.decode(&mut normal);
            normal
        }));
        let orm = s.spawn(|| material_map_beside(path));
        (crate::files::open_image(path), n.join().unwrap(), orm.join().unwrap())
    });
    let img = img.map_err(|e| format!("{}: {e}", path.display()))?.to_rgba8();
    Ok(TextureSource { name: path.display().to_string(), rgba: img, normal, orm: orm? })
}

/// The material map beside an albedo (`sibling_map`): `orm` or `arm`
/// (packed occlusion, roughness, metalness), else whichever of `ao`,
/// `rough` and `metal` exist, packed into one (a missing one is white,
/// keeping the material's own value). Poly Haven ships `arm` and `rough`.
pub fn material_map_beside(albedo: &std::path::Path) -> Result<Option<image::RgbaImage>, String> {
    let open = |p: &std::path::Path| crate::files::open_image(p).map_err(|e| format!("{}: {e}", p.display()));
    if let Some(packed) = sibling_map(albedo, &["orm", "arm"]) { return Ok(Some(open(&packed)?.to_rgba8())); }
    let channels = [sibling_map(albedo, &["ao", "occlusion"]), sibling_map(albedo, &["rough", "roughness"]),
        sibling_map(albedo, &["metal", "metallic", "metalness"])];
    if channels.iter().all(Option::is_none) { return Ok(None); }
    let images = channels.iter().map(|c| c.as_ref().map(|p| open(p).map(|i| i.to_luma8())).transpose()).collect::<Result<Vec<_>, _>>()?;
    Ok(Some(pack_material_map(images)))
}

/// Pack separate occlusion, roughness and metalness images (any sizes; a
/// missing one is white) into one RGB material map of the largest size.
pub fn pack_material_map(images: Vec<Option<image::GrayImage>>) -> image::RgbaImage {
    let (w, h) = images.iter().flatten().map(|i| i.dimensions()).max().unwrap_or((1, 1));
    let images: Vec<Option<image::GrayImage>> = images.into_iter().map(|i| i.map(|i| if i.dimensions() == (w, h) { i }
        else { image::imageops::resize(&i, w, h, image::imageops::FilterType::Triangle) })).collect();
    image::RgbaImage::from_fn(w, h, |x, y| {
        let c = |k: usize| images.get(k).and_then(|i| i.as_ref()).map_or(255, |i| i.get_pixel(x, y)[0]);
        image::Rgba([c(0), c(1), c(2), 255])
    })
}

/// A character for the minimum renderer: one draw, each vertex following one
/// joint. `uv` holds the joint index and the material index.
#[derive(Clone, Debug, Default)]
pub struct RigidModel { pub vertices: Vec<crate::cluster::Vertex>, pub indices: Vec<u32> }

/// One character this frame: `palette` has a matrix per joint.
#[derive(Clone, Debug)]
pub struct RigidActor { pub model: usize, pub transform: glam::Affine3A, pub palette: Vec<glam::Mat4>, pub hidden_views: u8 }

/// Startup graphics modifiers, independent of windowing or XR presentation.
#[derive(Clone, Copy, Debug, Default)]
pub struct Graphics {
    /// Redraw a staggered sun shadow level on any frame a caster moved in
    /// it, so the shadow of a moving thing never trails behind it (the
    /// outer levels otherwise refresh every second to eighth frame). For
    /// scenes without the GPU forest, whose clipmap redraws changed tiles
    /// only. The `warp` runtime turns it on for every Luau game.
    pub shadows_follow_movers: bool,
    /// Omit this many top texture mips from the GPU arrays. Each level halves
    /// their side and quarters their resident bytes. Renderable screen layers
    /// retain the screen API's albedo dimensions.
    pub texture_mip_bias: u8,
    /// Compose sprites after world motion blur. Useful for single-frame arcs,
    /// tracers and screen-facing labels that must not inherit background motion.
    pub sharp_sprites: bool,
    /// Draw the blasts (render::fx smoke, fire, heat) after the sprites and
    /// GPU particles instead of before, so smoke hides what is behind it.
    /// Sprites in front of smoke are then dimmed by it too: for games whose
    /// effects mostly sit inside or under their clouds.
    pub fx_over_sprites: bool,
    /// Coarsest mesh LOD, indexed instancing and vertex-lit colour. Requires
    /// plain CPU-owned meshes; no skinning, GPU debris or procedural animation.
    pub minimal_forward: bool,
    /// The low tier (the forward renderer with per-pixel light, as
    /// `KERN_FORWARD=1`), with every mesh at its finest detail: a game that
    /// knows its scene suits it asks for it where the full tier is too dear
    /// (Spellstorm on a Mac in the browser). `KERN_FORWARD=0` overrides.
    pub forward_lit: bool,
    /// With `forward_lit`: how far (metres) the finest cut of every mesh may
    /// stray from the mesh as made. 0: every triangle of it.
    pub forward_error_m: f32,
    /// In that renderer: how many pixels a mesh's coarser cuts may be off.
    /// 0 is the usual one; a headset with its many pixels hides two. Above 0
    /// meshes also get cuts of 1 m and 3 m.
    pub forward_error_px: f32,
    /// In that renderer: one world-mapped stone detail read on ROCK materials.
    pub stone_detail: bool,
    /// Textured diffuse sun/sky lighting, without procedural relief, GI or shadows.
    pub simple_lighting: bool,
    /// The compact shade pass (simple lighting plus game surfaces and sun
    /// shadows), also where the GPU could bind the full one: the full kernel's
    /// size costs about three times as much on Apple and Adreno GPUs
    /// (graphics-tiers.md). `KERN_COMPACT_SHADE` (1 or 0) overrides.
    pub compact_shade: bool,
    /// Compile game-authored materials with their inexpensive detail path.
    pub low_surface_detail: bool,
    /// One lane per mesh owner. For plain mesh scenes without wind, vegetation
    /// replacement, spatial aggregation, cluster traversal or cached sun pages.
    pub simple_mesh_culling: bool,
    /// Minimum renderer: skip owners whose bounding sphere starts beyond this
    /// many metres from the camera (0: no limit). For large worlds on Quest.
    pub minimal_draw_distance: f32,
    /// Minimum renderer: skip owners whose bounding sphere spans less than this
    /// angle in radians as seen from the camera (0: draw all). Drops distant
    /// small detail that covers a pixel or two.
    pub minimal_min_angle: f32,
    /// Screen-space refraction for materials given a [`Refraction`]
    /// (`KERN_REFRACTION=1` also turns it on). Off: they blend as before.
    pub refraction: bool,
    /// Clustered local lights (`Renderer::set_clustered_lights`): hundreds
    /// per frame, some shadowed. Off by default; `KERN_CLUSTERED_LIGHTS`
    /// (1 or 0) overrides.
    pub clustered_lights: bool,
    /// Hierarchical instance-group culling (cull_groups) for the camera, sun
    /// and headlight passes: groups are tested before their instances.
    /// `KERN_INSTANCE_GROUPS`, `KERN_SUN_INSTANCE_GROUPS` and
    /// `KERN_HEADLIGHT_INSTANCE_GROUPS` (1 or 0) override per pass.
    pub instance_groups: bool,
    /// Above 0: keep the shared sun map's still casters (everything outside
    /// `dynamic_instances`, wind and skinning) from frame to frame and draw
    /// only what moves over a copy of them. The value is how many metres the
    /// cameras may travel before the still casters are drawn again (0 to 128);
    /// the map covers that much more ground, so its texels grow with it. For
    /// scenes whose sun map is mostly still, without a GPU forest: a fixed
    /// stage with large trees or buildings. `KERN_STATIC_SUN_CACHE` (1 or 0)
    /// and `KERN_SUN_CACHE_GUARD_METRES` override.
    pub still_sun_guard_m: f32,
}

/// Optional game-authored WGSL, installed with this scene.
#[derive(Clone, Debug, Default)]
pub struct GameStyle {
    pub lighting: Option<String>,
    pub finish: Option<String>,
}
impl GameStyle {
    /// Check a game's shader contracts without opening a window or a GPU.
    pub fn validate(&self) -> Result<(), String> {
        fn validate(name: &str, source: &str) -> Result<(), String> {
            use naga::valid::{Capabilities, ValidationFlags, Validator};
            let module = naga::front::wgsl::parse_str(source)
                .map_err(|e| format!("{name}: {}", e.emit_to_string(source)))?;
            Validator::new(ValidationFlags::all(), Capabilities::default()).validate(&module)
                .map_err(|e| format!("{name}: {}", e.emit_to_string(source)))?;
            Ok(())
        }
        if let Some(source) = self.lighting_module() {
            let types = include_str!("shaders/game_lighting_types.wgsl");
            let probe = "fn check_hook(s: LightingSample) -> StyledLight { return game_lighting(s); }";
            validate("lighting.wgsl", &format!("{types}\n{source}\n{probe}"))?;
        }
        if let Some(source) = &self.finish {
            let entry = include_str!("shaders/game_finish.wgsl");
            validate("finish.wgsl", &format!("{entry}\n{source}"))?;
        }
        Ok(())
    }

    pub(crate) fn lighting_module(&self) -> Option<String> {
        self.lighting.as_ref().map(|source| {
            format!("const WRITE_STYLE_TAGS = {};
{source}", self.finish.is_some())
        })
    }
}

/// Paint a distant landscape into the uploaded HDR panorama. Receives width,
/// height, linear RGBA, azimuth offset in radians, horizon RGB and world sun.
/// Write composited RGB and the fraction of open sky in alpha (1 = clear).
/// Applied after light integration. The source sky remains unmodified.
pub type SkyBackdrop = Box<dyn Fn(u32, u32, &mut [[f32; 4]], f32, Vec3, Vec3) + Send + Sync>;

#[derive(Default)]
pub struct Scene {
    pub style: GameStyle,
    /// Characters for the minimum renderer (see [`RigidModel`]).
    pub rigid_models: Vec<RigidModel>,
    pub graphics: Graphics,
    pub vertices: Vec<Vertex>,
    pub cluster_verts: Vec<u32>,
    pub tris: Vec<u32>,
    pub clusters: Vec<GpuCluster>,
    pub meshes: Vec<MeshRef>,
    pub instances: Vec<GpuInstance>,
    /// Camera-independent source-geometry sun map, baked once per assembled
    /// level and sunlight state. Dynamic slots stay in the live shadow maps.
    /// One shared 4096-square Depth32Float map adds 64 MiB, independent of views.
    pub stage_sun: bool,
    /// Sun shadows from cached levels, 24 m to 3 km, that redraw only the
    /// tiles whose casters changed. Streamed GPU-forest worlds always have
    /// them; this asks for them in an open world of ordinary instances.
    pub sun_clipmap: bool,
    /// Live transform pools excluded from stage-static shadow ownership.
    /// Slots::reserve registers these, including currently empty slots.
    pub dynamic_instances: Vec<std::ops::Range<usize>>,
    /// Pooled roots for whole-tree wind without static canopy GI. These ranges
    /// also count as dynamic shadow casters, including temporarily empty slots.
    pub tree_wind_ranges: Vec<std::ops::Range<usize>>,
    /// Baked meshes tagged by register_tree_wind. Foliage instances and
    /// mixed dynamic slots holding these meshes receive branch and leaf motion.
    /// The minimum and forward tiers draw their rest pose.
    pub tree_wind_meshes: Vec<usize>,
    /// Triangle attachments and local joint records shared by all instances
    /// of the same baked tree. See wind::baked_rig and baked_branch.wgsl.
    pub tree_rig: Vec<[u32; 4]>,
    /// Maximum joint travel in model metres, indexed by mesh.
    pub tree_wind_bounds: Vec<f32>,
    /// Root-indexed triangles in immutable planted stand instances.
    pub tree_wind_batches: Vec<crate::wind::TreeWindBatch>,
    pub materials: Vec<Material>,
    /// Procedural car surfaces, referenced through `CAR_SHIFT` flag bits.
    /// `Renderer::set_car_materials` replaces them without a rebuild.
    pub car_materials: Vec<GpuCarMaterial>,
    pub blended_materials: HashMap<u32, BlendMaterial>,
    /// Fixed waterline centres (xyz) and radii in metres. See add_water_obstacle.
    pub water_obstacles: Vec<[f32; 4]>,
    pub grass_ranges: Vec<crate::grass::GrassRange>,
    /// GPU-generated ground cover: terrain/settings/recipes once, no CPU tuft stream.
    pub meadow: Option<crate::meadow_data::MeadowField>,
    /// Native views without temporal reconstruction can multisample the
    /// windswept meadow, use a full pixel footprint for leaf cutouts and
    /// filter pixels touching visible voxel forest branches.
    pub spatial_vegetation_aa: bool,
    /// Optional bounds enclosing authored meadow coverage in world metres.
    /// Each rectangle is [min_x, min_z, max_x, max_z]. An empty list uses the full field.
    pub meadow_footprints: Vec<[f32; 4]>,
    /// Shared CPU residency / per-view GPU fade policy for source grass.
    pub grass_detail: crate::vegetation_detail::DistanceProfile,
    /// Optional world-fixed terrain-following grass density field.
    pub far_grass: Option<crate::far_grass::FarGrassField>,
    /// Maximum vertical displacement of TERRAIN source geometry from the
    /// native ground field. Zero keeps strict solid-ground receiver tests.
    /// Only ascending escape within one native-cell diagonal of the receiver
    /// is permitted, independent of its position relative to grid boundaries;
    /// subsequent terrain, grass and road occluders remain unchanged.
    pub terrain_visual_offset_m: f32,
    /// Optional bounded validation forest; absent in normal live scenes.
    pub voxel_forest: Option<crate::foliage_volume_data::GpuForest>,
    pub gpu_forest: Option<crate::foliage_runtime::Spec>,
    /// Shared source-derived whole-plant volumes and a world-grid index.
    /// Experimental native renderer; source is retained unless explicitly enabled.
    pub foliage_world: Option<crate::foliage_world::WorldField>,
    pub foliage_world_experimental: bool,
    /// Output-pixel spatial support budget; optics require separate validation.
    pub foliage_world_error_pixels: f32,
    /// Explicit projected voxel LOD experiment; zero keeps finest-level mode.
    pub voxel_lod_pixels: f32,
    /// Far trees (far_trees::attach): past this camera distance every
    /// voxel_forest owner is drawn as rasterized voxels instead of its
    /// mesh, and the shared sun map takes voxels for all of them. Zero
    /// keeps per-group selection.
    pub voxel_far_distance_m: f32,
    /// The last this many voxel_forest trees are whole-plant proxies
    /// (vegetation_asset::SceneVegetation::append_proxy): no source, no
    /// selection, drawn and casting sun at any distance.
    pub voxel_proxies: u32,
    /// A proxy uses the coarsest level whose cell stays under this many pixels.
    pub voxel_proxy_pixels: f32,
    /// Past this camera distance (m) the proxy pixel error grows with
    /// sqrt(distance / voxel_proxy_pixels_from); zero keeps it constant.
    pub voxel_proxy_pixels_from: f32,
    /// Experimental GPU worklist: integrate only tiles with volume candidates.
    /// Defaults to the full-screen reference until image/timing validation.
    pub voxel_active_tiles: bool,
    /// Optional exact source/volume pairs, selected independently for each
    /// camera. Empty preserves static validation-forest replacement.
    pub foliage_representations: Vec<crate::foliage_representation::Binding>,
    /// A branch proxy may own many shared primitive instances. All members
    /// switch with its single source/voxel decision; shadows retain members.
    pub foliage_source_groups: Vec<crate::foliage_representation::SourceGroup>,
    /// Optical evidence is required unless the caller explicitly opts into
    /// the bounded procedural foliage experiment.
    pub foliage_representation_policy: crate::foliage_representation::Policy,
    /// Optional bounded shared branch poses for both source and voxel parts.
    pub part_wind: Vec<crate::part_wind::PartWind>,
    /// Reused primitive meshes following shared branch poses on the GPU.
    /// Empty preserves the original one-source-instance-per-branch path.
    pub part_attachments: Vec<crate::part_wind::PartAttachment>,
    /// Optional GPU source/aggregate error selection; absent preserves legacy planning.
    pub aggregate_lod: Option<crate::aggregate_lod::Selection>,
    /// GPU all-consumer visibility and projected-motion scheduling for rigid branches.
    pub part_wind_lod: bool,
    /// Shared baked rigid-part clips. Optional, with bounded actor/part pools.
    pub baked_animations: Option<crate::baked_animation::BakedAnimations>,
    /// Independent weighted character meshes, with caller-sampled palettes.
    pub skinning: crate::skinning::Skinning,
    /// Skinned actor, head joint and fitted procedural strand descriptor.
    pub hair_grooms: Vec<(usize, usize, crate::humans::Groom)>,
    /// Points of grown hair strands (position in the groom's fit space,
    /// colour and depth in the hair, packed; ten per strand), for grooms of
    /// style 3 (humans/player_strands.wgsl `grown_point`).
    pub hair_strands: Vec<[u32; 4]>,
    /// Indoor irradiance probes in `aux` (`reserve_irradiance_volume`): the
    /// word offset of their header and the grid.
    pub irradiance_volume: Option<(usize, crate::irradiance_volume::Grid)>,
    /// Spatially separate, streamed room grids in the same aux buffer.
    pub irradiance_atlas: Option<crate::irradiance_volume::Atlas>,
    /// Per-probe visibility maps in `aux` (`reserve_probe_visibility`): the
    /// offset of `room_bake::VISIBILITY_SIDE`^2 words per probe.
    pub probe_visibility: Option<usize>,
    /// The surface voxels a light's live bounce is tested against
    /// (`reserve_bounce_voxels`, `rsm`): word offset in `aux` and bounds.
    pub bounce_voxels: Option<(usize, crate::rsm::VoxelBounds)>,
    /// Bullet dents in ROCK surfaces (`reserve_dents`): word offset and capacity.
    pub dents: Option<(usize, usize)>,
    /// 3D unsigned Euclidean distance field for DFAO (`reserve_dfao`): word offset and grid.
    pub dfao: Option<(usize, crate::dfao::Grid)>,
    /// A procedural terrain patch pool (`procedural_terrain::reserve`).
    pub procedural_terrain: Option<crate::procedural_terrain::TerrainSpec>,
    /// A GPU-simulated debris pool (`debris::Debris::reserve`).
    pub debris: Option<crate::debris::DebrisSpec>,
    /// A GPU-posed crowd (`crowd::Crowd::reserve`).
    pub crowd: Option<crate::crowd::CrowdSpec>,
    /// Eight-legged walkers posed once per frame by the GPU.
    pub swarm: Option<crate::swarm::Spec>,
    pub textures: Vec<TextureSource>,
    /// Layers sampled as continuous coverage, without alpha-test mip rescaling.
    pub continuous_alpha_layers: Vec<i32>,
    /// Alpha-tested layers of needles, leaves or hair finer than a texel in
    /// the distance. Their mips stay a loose texture of whole texels with the
    /// cover of each spot, where the usual balancing closes a spray up into
    /// one smooth leaf.
    pub halftone_layers: Vec<i32>,
    /// Full-resolution sources generated at upload time. The corresponding
    /// entries in `textures` hold small previews for CPU sampling and mip tails.
    pub generated_textures: std::collections::BTreeMap<u32, GeneratedTexture>,
    /// Albedo layers drawn at runtime (`add_screen_texture`): they keep the
    /// albedo array uncompressed, since a compressed one cannot be drawn to.
    pub screen_layers: Vec<u32>,
    /// Albedo layers whose picture arrives later (`add_picture_texture`):
    /// never streamed, so no older bake can land on top of a newer picture.
    pub picture_layers: Vec<u32>,
    /// Weathering per material index (`set_material_layers`); materials
    /// past its end take `MaterialLayers::default()`.
    pub material_layers: Vec<crate::material_maps::MaterialLayers>,
    /// Stream textures (texture_stream.rs): the renderer starts with each
    /// layer's small mips and uploads the full chains as worker threads make
    /// them, without blocking frames. Off: every mip is ready at creation,
    /// as headless captures and tests expect.
    pub texture_streaming: bool,
    pub live_screen_feeds: Vec<crate::screen_feed::Feed>,
    pub heightfield: Heightfield,
    /// Explicit declaration that heightfield sentinel holes and outside its
    /// bounds contain no loaded TERRAIN geometry. Does not cover meshes or
    /// future streamed terrain. False keeps strict unknown-outside tracing.
    pub terrain_visibility_complete: bool,
    /// Trace the sun through `heightfield` for terrain shadows past the
    /// shadow maps (as `KERN_WORLD_TERRAIN_VISIBILITY=1`; `=0` still wins).
    pub world_terrain_visibility: bool,
    /// Sun visibility 0..1 baked per `heightfield` sample (same grid). When
    /// present, terrain visibility reads it instead of tracing per pixel.
    pub terrain_sun: Vec<f32>,
    /// Persistent sun-shadow casters, fitted to these static instance bounds.
    /// Camera motion reuses the map; source transforms and sun changes rebake it.
    /// Keep moving/destructible actors out. Empty preserves the default policy.
    pub static_sun_instances: Vec<usize>,
    /// Game data for materials (Sideways: road surface per 2 m row).
    pub aux: Vec<u32>,
    /// A tiling scalar field procedural materials sample (`noise_field`):
    /// LAVA reads it as Godot's lava noise texture when it is there.
    pub noise: Option<crate::noise_field::NoiseField>,
    /// Equirectangular HDR sky, linear RGB.
    pub sky: Option<(u32, u32, Vec<[f32; 4]>)>,
    /// Optional visual horizon for HDR panoramas and baked atmospheres.
    /// Pass this to Renderer::update_sky_with_backdrop for live changes.
    pub sky_backdrop: Option<SkyBackdrop>,
    /// Absolute, sun-disc-free radiance with its solar state supplied by the
    /// atmosphere bake. Bypass HDRI brightest-pixel rotation and lux rescaling.
    pub sky_physical: bool,
    /// The baked atmosphere's GPU tables (`BakedSky::apply`), for aerial
    /// perspective and clouds (`Lighting::sky_volume`). Without them those
    /// passes bake the default atmosphere once.
    pub atmosphere: Option<std::sync::Arc<crate::atmosphere::AtmosphereTables>>,
}

impl Scene {
    /// What the scene holds, by name, as plain bytes: for a test that two
    /// ways to build one give the same scene.
    pub fn contents(&self) -> Vec<(String, Vec<u8>)> {
        let mut all: Vec<(String, Vec<u8>)> = vec![
            ("vertices".into(), bytemuck::cast_slice(&self.vertices).to_vec()),
            ("cluster verts".into(), bytemuck::cast_slice(&self.cluster_verts).to_vec()),
            ("tris".into(), bytemuck::cast_slice(&self.tris).to_vec()),
            ("clusters".into(), bytemuck::cast_slice(&self.clusters).to_vec()),
            ("materials".into(), bytemuck::cast_slice(&self.materials).to_vec()),
            ("instances".into(), bytemuck::cast_slice(&self.instances).to_vec()),
            ("aux".into(), bytemuck::cast_slice(&self.aux).to_vec()),
            ("sky".into(), self.sky.as_ref().map(|s| bytemuck::cast_slice(&s.2).to_vec()).unwrap_or_default()),
        ];
        for t in &self.textures {
            let maps = [Some(&t.rgba), t.normal.as_ref(), t.orm.as_ref()];
            all.push((t.name.clone(), maps.into_iter().flat_map(|i| i.map(|i| i.as_raw().clone()).unwrap_or_default()).collect()));
        }
        all.extend(self.skinning.actors.iter().enumerate().map(|(i, a)| (format!("actor {i}"), format!("{:?}", a.influences).into_bytes())));
        all
    }

    /// Exact immutable mesh buffers and reserved array sizes, for rewinding
    /// runtime state on the same renderer. This does not compare textures or
    /// dynamic instance/material/auxiliary values; those still need restoring.
    pub fn same_reserved_geometry(&self, other: &Self) -> bool {
        self.graphics.sharp_sprites == other.graphics.sharp_sprites && self.graphics.instance_groups == other.graphics.instance_groups
            && self.stage_sun == other.stage_sun && self.sun_clipmap == other.sun_clipmap && self.dynamic_instances == other.dynamic_instances
            && self.swarm == other.swarm
            && self.tree_rig == other.tree_rig && self.tree_wind_bounds == other.tree_wind_bounds
            && self.tree_wind_meshes == other.tree_wind_meshes
            && self.tree_wind_ranges == other.tree_wind_ranges && self.tree_wind_batches == other.tree_wind_batches
            && self.instances.len() == other.instances.len() && self.materials.len() == other.materials.len()
            && self.aux.len() == other.aux.len() && self.meshes.len() == other.meshes.len()
            && self.skinning.actors.len() == other.skinning.actors.len()
            && self.cluster_verts == other.cluster_verts && self.tris == other.tris
            && bytemuck::cast_slice::<_, u8>(&self.vertices) == bytemuck::cast_slice::<_, u8>(&other.vertices)
            && bytemuck::cast_slice::<_, u8>(&self.clusters) == bytemuck::cast_slice::<_, u8>(&other.clusters)
    }

    /// At most six opaque local boxes per SOLID instance. Build once after
    /// scene assembly; each descriptor's owner points at the live instance
    /// transform. Alpha-tested and explicitly non-occluding materials are
    /// excluded before fitting, so transparent geometry cannot enlarge boxes.
    ///
    /// Shaders should test a nearby owner bound before its boxes, bias the
    /// sample from the real surface, and ignore a containing proxy belonging
    /// to the shaded owner. These are conservative interior approximations,
    /// not replacements for the sun shadow map or a full mesh ray tracer.
    pub fn solid_occluders(&self) -> Vec<GpuSolidOccluder> {
        let mut meshes:HashMap<(u32,u32),Vec<(Vec3,Vec3)>>=HashMap::new();
        let mut result=Vec::new();
        for (owner,instance) in self.instances.iter().enumerate() {
            if instance.flags & SOLID==0{continue;}
            let boxes=meshes.entry((instance.first_cluster,instance.cluster_count)).or_insert_with(||{
                let mut triangles=Vec::new();
                let start=instance.first_cluster as usize;
                let end=start.saturating_add(instance.cluster_count as usize).min(self.clusters.len());
                for cluster in self.clusters.get(start..end).unwrap_or_default() {
                    if cluster.own_error!=0.0{continue;}
                    let Some(material)=self.materials.get(cluster.material as usize) else{continue;};
                    if material.flags & (ALPHA_TEST|NO_AMBIENT_OCCLUSION)!=0{continue;}
                    for triangle in cluster.first_tri..cluster.first_tri.saturating_add(cluster.tri_count) {
                        let Some(&packed)=self.tris.get(triangle as usize) else{continue;};
                        let mut points=[Vec3::ZERO;3];let mut valid=true;
                        for (corner,point) in points.iter_mut().enumerate() {
                            let local=(packed>>(corner*8))&255;
                            let index=self.cluster_verts.get(cluster.first_vert as usize+local as usize).and_then(|i|self.vertices.get(*i as usize));
                            match index {Some(vertex)=>{*point=Vec3::from(vertex.pos);valid&=point.is_finite();},None=>valid=false}
                        }
                        if valid{triangles.push(points);}
                    }
                }
                solid_segments(&triangles)
            });
            for (index,&(center,half)) in boxes.iter().enumerate() {
                result.push(GpuSolidOccluder{center:[center.x,center.y,center.z,0.0],half_extent:[half.x,half.y,half.z,half.length()],meta:[owner as u32,(boxes.len()-index) as u32,0,0]});
            }
        }
        result
    }

    /// Add a mesh; returns its id for instancing.
    pub fn add_mesh(&mut self, m: &ClusterMesh) -> usize {
        let vbase = self.vertices.len() as u32;
        let cvbase = self.cluster_verts.len() as u32;
        let tbase = self.tris.len() as u32;
        let first_cluster = self.clusters.len() as u32;
        self.vertices.extend_from_slice(&m.vertices);
        self.cluster_verts.extend(m.cluster_verts.iter().map(|v| v + vbase));
        self.tris.extend_from_slice(&m.tris);
        for c in &m.clusters {
            let mut c = *c;
            c.first_vert += cvbase;
            c.first_tri += tbase;
            self.clusters.push(c);
        }
        self.meshes.push(MeshRef { first_cluster, cluster_count: m.clusters.len() as u32, sphere: m.sphere });
        self.meshes.len() - 1
    }

    /// Meshes cut out of `whole`, which is in the scene already: they use its
    /// vertices wherever theirs are the same, and each other's.
    pub fn add_meshes_out_of(&mut self, whole: usize, meshes: &[ClusterMesh]) -> Vec<usize> {
        let key = |v: &Vertex| -> [u32; 8] { bytemuck::cast(*v) };
        let mut known = HashMap::new();
        let m = &self.meshes[whole];
        for c in &self.clusters[m.first_cluster as usize..(m.first_cluster + m.cluster_count) as usize] {
            let tris = &self.tris[c.first_tri as usize..(c.first_tri + c.tri_count) as usize];
            let used = tris.iter().map(|t| (t & 255).max(t >> 8 & 255).max(t >> 16 & 255) + 1).max().unwrap_or(0);
            for &v in &self.cluster_verts[c.first_vert as usize..(c.first_vert + used) as usize] { known.entry(key(&self.vertices[v as usize])).or_insert(v); }
        }
        meshes.iter().map(|m| {
            let to: Vec<u32> = m.vertices.iter().map(|v| *known.entry(key(v)).or_insert_with(|| { self.vertices.push(*v); self.vertices.len() as u32 - 1 })).collect();
            let own = ClusterMesh { vertices: Vec::new(), cluster_verts: Vec::new(), tris: m.tris.clone(), clusters: m.clusters.clone(), ..*m };
            let first = self.cluster_verts.len();
            let mesh = self.add_mesh(&own);
            self.cluster_verts.extend(m.cluster_verts.iter().map(|v| to[*v as usize]));
            debug_assert!(self.clusters.last().is_none_or(|c| c.first_vert as usize >= first));
            mesh
        }).collect()
    }

    /// Reuse all vertices and triangle indices with a new material assignment.
    /// Only the cluster descriptors contain material IDs and need a second copy.
    pub fn mesh_with_materials(&mut self, mesh: usize, replacements: &[(u32, u32)]) -> usize {
        let source = &self.meshes[mesh];
        let first = source.first_cluster as usize;
        let count = source.cluster_count;
        let sphere = source.sphere;
        let start = self.clusters.len();
        self.clusters.extend_from_within(first..first + count as usize);
        for cluster in &mut self.clusters[start..] {
            if let Some((_, to)) = replacements.iter().find(|(from, _)| *from == cluster.material) {
                cluster.material = *to;
            }
        }
        self.meshes.push(MeshRef { first_cluster: start as u32, cluster_count: count, sphere });
        self.meshes.len() - 1
    }

    pub fn add_instance(&mut self, mesh: usize, xf: Affine3A) {
        self.instances.push(Self::instance(&self.meshes[mesh], xf, 0));
    }

    /// Label at the source maker, rather than inferring a category from a
    /// material or behavioral flag (a tree contains bark as well as leaves).
    pub fn add_classified_instance(&mut self, mesh: usize, xf: Affine3A, category: GeometryCategory) {
        self.instances.push(Self::instance(&self.meshes[mesh], xf, (category as u32) << INSTANCE_CATEGORY_SHIFT));
    }

    pub fn set_instance_category(&mut self, index: usize, category: GeometryCategory) {
        self.instances[index].set_category(category);
    }

    pub fn set_instance_categories(&mut self, range: std::ops::Range<usize>, category: GeometryCategory) {
        for instance in &mut self.instances[range] { instance.set_category(category); }
    }

    /// Explicit O(source instances) startup/diagnostic scan; never part of rendering.
    pub fn geometry_category_counts(&self) -> [GeometryCategoryCounts; 6] {
        let mut counts = [GeometryCategoryCounts::default(); 6];
        for instance in &self.instances {
            let count = &mut counts[instance.category() as usize];
            count.instances += 1;
            count.active_instances += u64::from(instance.cluster_count > 0);
            count.referenced_clusters += u64::from(instance.cluster_count);
        }
        counts
    }

    pub fn update_instance(&mut self, index: usize, mesh: usize, xf: Affine3A) {
        let flags = self.instances[index].flags;
        self.instances[index] = Self::instance(&self.meshes[mesh], xf, flags);
    }

    /// Pose consecutive, already allocated child instances under a common parent.
    /// Each pair supplies a mesh and its local transform. Returns the number written.
    /// The caller owns the block and must supply at most its reserved length.
    pub fn update_children(&mut self, first: usize, parent: Affine3A, children: impl IntoIterator<Item = (usize, Affine3A)>) -> usize {
        let mut written = 0;
        for (mesh, local) in children {
            self.update_instance(first + written, mesh, parent * local);
            written += 1;
        }
        written
    }

    /// The instance record that draws mesh `m` at `xf` (dynamic blocks posed by a game).
    pub fn instance(m: &MeshRef, xf: Affine3A, flags: u32) -> GpuInstance {
        let c = xf.transform_point3(Vec3::from_slice(&m.sphere[..3]));
        let cols = xf.matrix3;
        let scale = cols.x_axis.length().max(cols.y_axis.length()).max(cols.z_axis.length());
        let mat = glam::Mat4::from(xf);
        let r = mat.transpose();
        GpuInstance {
            rows: [r.x_axis.to_array(), r.y_axis.to_array(), r.z_axis.to_array()],
            sphere: [c.x, c.y, c.z, m.sphere[3] * scale],
            first_cluster: m.first_cluster,
            cluster_count: m.cluster_count,
            scale,
            flags,
        }
    }

    /// Mark the last instance as a source of opaque near-field proxies.
    pub fn mark_solid(&mut self) {
        if let Some(i) = self.instances.last_mut() {
            i.flags |= SOLID;
        }
    }

    /// Mark the last instance as foliage (a tree crown for the GI volume).
    pub fn mark_foliage(&mut self) {
        if let Some(i) = self.instances.last_mut() {
            i.flags |= FOLIAGE;
        }
    }

    pub fn mark_no_shadow(&mut self) {
        if let Some(i) = self.instances.last_mut() {
            i.flags |= NO_SHADOW;
        }
    }

    /// Set how material `material` takes wet, snow and moss (material_maps.rs).
    pub fn set_material_layers(&mut self, material: u32, layers: crate::material_maps::MaterialLayers) {
        let i = material as usize;
        if self.material_layers.len() <= i { self.material_layers.resize(i + 1, Default::default()); }
        self.material_layers[i] = layers;
    }

    pub fn add_material(&mut self, m: Material) -> u32 {
        self.materials.push(m);
        (self.materials.len() - 1) as u32
    }

    /// Add a procedural car surface; returns the material flag bits that
    /// select it (or them into `Material::flags`).
    pub fn add_car_material(&mut self, c: GpuCarMaterial) -> u32 {
        self.car_materials.push(c);
        assert!(self.car_materials.len() < 1 << 14, "too many car materials");
        (self.car_materials.len() as u32) << CAR_SHIFT
    }

    /// Preserve continuous alpha, including opaque texels of a blended badge.
    /// An EMISSIVE material blends its emission only, unlit (signs, labels).
    /// The same material is excluded from both depth/shadow and solid proxies.
    pub fn set_material_blend(&mut self, material: u32, alpha: f32, double_sided: bool) {
        self.materials[material as usize].flags |= BLEND | NO_AMBIENT_OCCLUSION;
        let refraction = self.blended_materials.get(&material).and_then(|blend| blend.refraction);
        self.blended_materials.insert(material, BlendMaterial { alpha: alpha.clamp(0.0, 1.0), double_sided, water: false, additive: false, object_sort: false, refraction });
    }

    /// A rippled water surface with an untextured tint. Supply depth above
    /// the bed in UV.x and coverage (0 at open edges, 1 inside) in UV.y.
    /// Use [vx, -1, vz] as the raw vertex normal for a current in metres
    /// per second. Horizontal unit normals retain the default 0.7 m/s drift.
    /// Upward normals give stationary open water.
    pub fn set_material_water(&mut self, material: u32, alpha: f32) {
        self.set_material_blend(material, alpha, true);
        let blend = self.blended_materials.get_mut(&material).unwrap();
        blend.water = true;
        blend.refraction = None;
    }

    /// Register one of up to 32 fixed obstacles for blended water at scene construction.
    /// Supply its world-space waterline centre and radius, not the bed contact.
    pub fn add_water_obstacle(&mut self, centre: [f32; 3], radius: f32) {
        assert!(self.water_obstacles.len() < crate::water::MAX_OBSTACLES);
        assert!(centre.iter().all(|v| v.is_finite()) && radius.is_finite() && radius > 0.);
        self.water_obstacles.push([centre[0], centre[1], centre[2], radius]);
    }

    /// Refract the opaque scene behind this blended material (see
    /// [`Refraction`]). Call after [`Scene::set_material_blend`]. Additive
    /// and emissive materials never refract. Opt-in per renderer:
    /// `Graphics::refraction` or `KERN_REFRACTION=1`.
    pub fn set_material_refraction(&mut self, material: u32, refraction: Refraction) {
        if let Some(blend) = self.blended_materials.get_mut(&material) { blend.refraction = Some(refraction); }
    }

    /// Sort this blended material's triangles by their instance origin.
    pub fn set_material_object_sort(&mut self, material: u32) {
        if let Some(blend) = self.blended_materials.get_mut(&material) { blend.object_sort = true; }
    }

    /// Add continuous-alpha radiance without obscuring the scene behind it.
    /// EMISSIVE surfaces use only their emission, attenuated by fog transmission.
    /// Like ordinary blending, this excludes opaque depth, shadows and proxies.
    pub fn set_material_additive(&mut self, material: u32, alpha: f32, double_sided: bool) {
        self.set_material_blend(material, alpha, double_sided);
        self.blended_materials.get_mut(&material).unwrap().additive = true;
    }

    /// Load an image file into the texture array; returns its layer.
    pub fn add_texture(&mut self, path: &std::path::Path) -> Result<i32, String> {
        self.add_texture_with_normal_encoding(path, NormalEncoding::LinearUnorm)
    }

    /// Load an albedo and its sibling normal and material maps
    /// (`sibling_map`, `material_map_beside`) with explicit normal encoding.
    /// Only the normal RGB is decoded; albedo and normal alpha stay untouched.
    pub fn add_texture_with_normal_encoding(&mut self, path: &std::path::Path, encoding: NormalEncoding) -> Result<i32, String> {
        self.textures.push(decode_texture(path, encoding)?);
        Ok((self.textures.len() - 1) as i32)
    }

    /// `add_texture_with_normal_encoding` for several textures, decoded on
    /// parallel threads; layers are consecutive, in the order given.
    pub fn add_textures(&mut self, paths: &[(&std::path::Path, NormalEncoding)]) -> Result<Vec<i32>, String> {
        let decoded = crate::par::scope(|s| {
            let jobs: Vec<_> = paths.iter().map(|&(path, encoding)| s.spawn(move || decode_texture(path, encoding))).collect();
            jobs.into_iter().map(|job| job.join().unwrap()).collect::<Result<Vec<_>, _>>()
        })?;
        Ok(decoded.into_iter().map(|texture| { self.textures.push(texture); (self.textures.len() - 1) as i32 }).collect())
    }

    /// Add an already decoded image to the texture array; returns its layer.
    /// Reserve room in `aux` for `capacity` bullet dents (`dents`), none
    /// until `Renderer::set_dents`. Call after the game's own `aux` data.
    pub fn reserve_dents(&mut self, capacity: usize) -> Result<(), String> {
        if self.dents.is_some() { return Err("the scene already has dents".into()); }
        if self.aux.is_empty() { self.aux.push(0); }
        let words = crate::dents::words(capacity);
        if self.aux.len() + words >= 1 << 24 { return Err("aux too large for a dent offset".into()); }
        self.dents = Some((self.aux.len(), capacity));
        self.aux.extend(crate::dents::pack(capacity, &[]));
        Ok(())
    }

    /// Reserve a 3D Euclidean distance field (`dfao`) in `aux`, unoccluded
    /// until `Renderer::set_dfao`. Call after the game's own `aux` data.
    pub fn reserve_dfao(&mut self, grid: crate::dfao::Grid) -> Result<(), String> {
        if self.dfao.is_some() { return Err("the scene already has a dfao field".into()); }
        let words = grid.empty_words()?;
        if self.aux.is_empty() { self.aux.push(0); }
        if self.aux.len() + words.len() >= 1 << 24 { return Err("aux too large for a dfao offset".into()); }
        self.dfao = Some((self.aux.len(), grid));
        self.aux.extend(words);
        Ok(())
    }

    /// Reserve indoor irradiance probes (`irradiance_volume`) in `aux`, dark
    /// until `Renderer::set_irradiance_volume`. Call after the game's own
    /// `aux` data is in place; one volume per scene.
    pub fn reserve_irradiance_volume(&mut self, grid: crate::irradiance_volume::Grid) -> Result<(), String> {
        if self.irradiance_volume.is_some() || self.irradiance_atlas.is_some() { return Err("the scene already has an irradiance volume".into()); }
        let mut words = crate::irradiance_volume::pack(&grid, &vec![Default::default(); grid.count()])?;
        // Plain, not UNIFORM: a game may write its probes behind this header.
        words[7] = 0;
        // Offset 0 means "no volume" to the shader.
        if self.aux.is_empty() { self.aux.push(0); }
        if self.aux.len() + words.len() >= 1 << 24 { return Err("aux too large for an irradiance volume offset".into()); }
        self.irradiance_volume = Some((self.aux.len(), grid));
        self.aux.extend(words);
        Ok(())
    }

    /// Reserve independent room-bake slots sharing one shader spatial
    /// lookup. Empty slots leave the outdoor lighting untouched.
    pub fn reserve_irradiance_atlas(&mut self, slots: usize, probes_per_slot: usize) -> Result<(), String> {
        if self.irradiance_volume.is_some() || self.irradiance_atlas.is_some() {
            return Err("the scene already has an irradiance volume".into());
        }
        let offset = self.aux.len().max(1);
        let atlas = crate::irradiance_volume::Atlas::new(offset, slots, probes_per_slot)?;
        if offset + atlas.words() >= 1 << 24 { return Err("aux too large for an irradiance atlas".into()); }
        self.aux.resize(offset + atlas.words(), 0);
        self.aux[offset..offset + crate::irradiance_volume::HEADER_WORDS].copy_from_slice(&atlas.header());
        self.irradiance_atlas = Some(atlas);
        Ok(())
    }

    /// Reserve a voxel grid of the scene's surfaces over `min..max`
    /// (`rsm::SceneVoxels`, kept current by `Renderer::update_bounce_voxels`):
    /// the live bounce of clustered lights (`ClusteredLight::with_bounce`)
    /// only travels through open space, not through walls. The engine picks
    /// the voxel size: the finest that fits `rsm::VOXEL_BUDGET` voxels over
    /// the bounds (`rsm::voxel_size`), since the bounce can pass a wall or
    /// door only within about a voxel of a lit patch.
    pub fn reserve_bounce_voxels(&mut self, min: glam::Vec3, max: glam::Vec3) -> Result<(), String> {
        if self.bounce_voxels.is_some() { return Err("bounce voxels are already reserved".into()); }
        let voxel = crate::rsm::voxel_size(min, max);
        let words = crate::rsm::Voxels::words_for(min, max, voxel);
        if self.aux.is_empty() { self.aux.push(0); }
        if self.aux.len() + words >= 1 << 24 { return Err("aux too large for bounce voxels".into()); }
        self.bounce_voxels = Some((self.aux.len(), crate::rsm::VoxelBounds { min, max, voxel }));
        self.aux.extend(crate::rsm::Voxels::new(min, max, voxel).pack());
        Ok(())
    }

    /// Reserve DDGI-style visibility maps for the irradiance volume's probes
    /// (`room_bake::bake_visibility`, uploaded with
    /// `Renderer::set_probe_visibility`). Shading then weights each probe by
    /// whether it can see the shaded point, smoothly, instead of the
    /// per-cell wall tests. Call after `reserve_irradiance_volume`.
    pub fn reserve_probe_visibility(&mut self) -> Result<(), String> {
        let (_, grid) = self.irradiance_volume.ok_or("reserve the irradiance volume first")?;
        if self.probe_visibility.is_some() { return Err("probe visibility is already reserved".into()); }
        // The maps, then one word per probe: its offset (room_bake::pack_offsets),
        // then its reach (room_bake::bake_reach).
        // Then the probes' gradients (irradiance_volume::pack_gradients).
        let words = grid.count() * (crate::room_bake::VISIBILITY_SIDE * crate::room_bake::VISIBILITY_SIDE + 1 + crate::room_bake::REACH_WORDS)
            + 1 + grid.count() * crate::irradiance_volume::GRADIENT_WORDS;
        if self.aux.len() + words >= 1 << 24 { return Err("aux too large for probe visibility".into()); }
        self.probe_visibility = Some(self.aux.len());
        self.aux.extend(std::iter::repeat_n(0u32, words));
        Ok(())
    }

    /// Reserve an albedo layer that `screen::Screen` draws at runtime (TVs,
    /// signs, covers that arrive later). Black until the first draw. Pair it
    /// with an EMISSIVE material for a glowing screen.
    pub fn add_screen_texture(&mut self, name: &str) -> i32 {
        self.screen_layers.push(self.textures.len() as u32);
        self.add_image(name, image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 255])))
    }

    /// Reserve an albedo layer for pictures that arrive or change at runtime
    /// (player portraits): empty, all transparent, until
    /// `Renderer::upload_picture`. Unlike a screen layer it leaves the array
    /// compressed and at its budgeted size, at the price of a CPU bake per
    /// change (`picture_bake`, safe on any thread).
    pub fn add_picture_texture(&mut self, name: &str) -> i32 {
        self.picture_layers.push(self.textures.len() as u32);
        self.add_image(name, image::RgbaImage::new(1, 1))
    }

    /// Broadcast a completed scene view to this layer at up to 30 Hz, before
    /// HUD, with one frame of latency and no extra scene render. All screens
    /// can share the returned layer. Pair with EMISSIVE | LIVE_SCREEN.
    pub fn add_live_screen_texture(&mut self, name: &str, source_view: usize, aspect: f32) -> Result<i32, String> {
        if !aspect.is_finite() || aspect <= 0.0 || source_view >= 4 { return Err("live screen requires view 0..3 and a positive finite aspect".into()); }
        let layer = self.add_screen_texture(name);
        self.live_screen_feeds.push(crate::screen_feed::Feed { layer: layer as u32, source_view, aspect });
        Ok(layer)
    }

    pub fn add_image(&mut self, name: &str, rgba: image::RgbaImage) -> i32 {
        self.textures.push(TextureSource::new(name, rgba));
        (self.textures.len() - 1) as i32
    }

    pub fn load_sky(&mut self, path: &std::path::Path) -> Result<(), String> {
        let img = crate::files::open_image(path).map_err(|e| format!("{}: {e}", path.display()))?.to_rgba32f();
        let (w, h) = img.dimensions();
        let px = img.pixels().map(|p| [p[0], p[1], p[2], 1.0]).collect();
        self.sky = Some((w, h, px));
        Ok(())
    }

    pub fn stats(&self) -> String {
        let leaf: usize = self.clusters.iter().filter(|c| c.own_error == 0.0).map(|c| c.tri_count as usize).sum();
        format!(
            "{} meshes, {} instances, {} clusters ({} leaf triangles), {} vertices, {} textures",
            self.meshes.len(),
            self.instances.len(),
            self.clusters.len(),
            leaf,
            self.vertices.len(),
            self.textures.len()
        )
    }
}

#[cfg(test)]
mod geometry_category_tests {
    use super::*;

    fn scene() -> Scene {
        let mut scene = Scene::default();
        scene.meshes.push(MeshRef { first_cluster: 12, cluster_count: 7, sphere: [1.0, 2.0, 3.0, 4.0] });
        scene
    }

    #[test]
    fn geometry_category_preserves_abi_geometry_and_behavior_bits() {
        assert_eq!(std::mem::size_of::<GpuInstance>(), 80);
        let behavior = FOLIAGE | SOLID | NO_SHADOW | LIVE_GRASS | WIND_GRASS | PART_WIND;
        assert_eq!(behavior & INSTANCE_CATEGORY_MASK, 0);
        let mut scene = scene();
        scene.add_instance(0, Affine3A::from_translation(Vec3::new(10.0, 5.0, -40.0)));
        scene.instances[0].flags = behavior | (1 << 31);
        let before = scene.instances[0];
        // Being foliage alone never implicitly assigns tree provenance.
        assert_eq!(before.category(), GeometryCategory::Other);
        for category in GeometryCategory::ALL {
            scene.set_instance_category(0, category);
            let after = scene.instances[0];
            assert_eq!(after.category(), category);
            assert_eq!(after.flags & !INSTANCE_CATEGORY_MASK, before.flags);
            assert_eq!(&bytemuck::bytes_of(&after)[..76], &bytemuck::bytes_of(&before)[..76]);
            assert_eq!(category.exclusion_bit(), 1 << category as u32);
        }
    }

    #[test]
    fn geometry_category_survives_transform_and_mesh_updates() {
        let mut scene = scene();
        scene.add_classified_instance(0, Affine3A::IDENTITY, GeometryCategory::Trees);
        scene.mark_foliage();
        scene.meshes.push(MeshRef { first_cluster: 30, cluster_count: 3, sphere: [0.0, 0.0, 0.0, 1.0] });
        scene.update_instance(0, 1, Affine3A::from_translation(Vec3::X * 99.0));
        assert_eq!(scene.instances[0].category(), GeometryCategory::Trees);
        assert_eq!(scene.instances[0].flags & FOLIAGE, FOLIAGE);
        assert_eq!(scene.instances[0].first_cluster, 30);
        assert_eq!(scene.instances[0].sphere[0], 99.0);
    }

    #[test]
    fn geometry_category_counts_distinguish_reserved_slots_and_available_lods() {
        let mut scene = scene();
        for category in [GeometryCategory::Other, GeometryCategory::Grass, GeometryCategory::Grass,
            GeometryCategory::Cars, GeometryCategory::Cars] {
            scene.add_classified_instance(0, Affine3A::IDENTITY, category);
        }
        scene.instances[2].cluster_count = 0;
        scene.set_instance_categories(3..5, GeometryCategory::Trees);
        let counts = scene.geometry_category_counts();
        assert_eq!(counts[GeometryCategory::Other as usize].instances, 1);
        assert_eq!(counts[GeometryCategory::Grass as usize], GeometryCategoryCounts {
            instances: 2, active_instances: 1, referenced_clusters: 7,
        });
        assert_eq!(counts[GeometryCategory::Trees as usize], GeometryCategoryCounts {
            instances: 2, active_instances: 2, referenced_clusters: 14,
        });
        assert_eq!(counts[GeometryCategory::Cars as usize], GeometryCategoryCounts::default());
        assert_eq!(counts.iter().map(|c| c.instances).sum::<u64>(), scene.instances.len() as u64);
    }
}

#[cfg(test)]
mod normal_encoding_tests {
    use super::NormalEncoding;
    use image::{Rgba, RgbaImage};

    #[test]
    fn normal_encoding_srgb_neutral_and_alpha() {
        let mut image = RgbaImage::from_fn(256, 1, |x, _| Rgba([188, 188, 255, x as u8]));
        NormalEncoding::SrgbTransferred.decode(&mut image);
        for (x, pixel) in image.pixels().enumerate() {
            assert_eq!(pixel.0, [128, 128, 255, x as u8]);
        }
    }

    #[test]
    fn normal_encoding_uses_iec_piecewise_transfer() {
        // Independent reference byte values include both sides of the toe.
        let encoded = [0, 10, 11, 64, 128, 188, 255];
        let expected = [0, 1, 1, 13, 55, 128, 255];
        let mut image = RgbaImage::from_fn(7, 1, |x, _| Rgba([encoded[x as usize]; 4]));
        NormalEncoding::SrgbTransferred.decode(&mut image);
        for (i, pixel) in image.pixels().enumerate() {
            assert_eq!(pixel.0, [expected[i], expected[i], expected[i], encoded[i]]);
        }
    }

    #[test]
    fn normal_encoding_tilted_vectors_round_trip() {
        let vectors = [[0.36f64, 0.48, 0.8], [-0.6, 0.0, 0.8],
            [0.0, -0.8, 0.6], [1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]];
        let forward = |signed: f64| {
            let linear = signed * 0.5 + 0.5;
            let encoded = if linear <= 0.0031308 { linear * 12.92 }
                else { 1.055 * linear.powf(1.0 / 2.4) - 0.055 };
            (encoded * 255.0).round() as u8
        };
        for vector in vectors {
            let mut image = RgbaImage::from_pixel(1, 1,
                Rgba([forward(vector[0]), forward(vector[1]), forward(vector[2]), 73]));
            NormalEncoding::SrgbTransferred.decode(&mut image);
            for (channel, expected) in vector.into_iter().enumerate() {
                let actual = image.get_pixel(0, 0)[channel] as f64 * (2.0 / 255.0) - 1.0;
                // Source transfer quantization plus linear UNORM quantization.
                assert!((actual - expected).abs() <= 0.013, "{vector:?}: {channel} = {actual}");
            }
            assert_eq!(image.get_pixel(0, 0)[3], 73);
        }
    }

    #[test]
    fn normal_encoding_linear_is_byte_identical_including_fallback() {
        assert_eq!(NormalEncoding::default(), NormalEncoding::LinearUnorm);
        let mut image = RgbaImage::from_fn(256, 1, |x, _|
            Rgba([x as u8, (255 - x) as u8, (x * 37) as u8, (x * 71) as u8]));
        let original = image.clone();
        NormalEncoding::LinearUnorm.decode(&mut image);
        assert_eq!(image, original);
        let mut flat = RgbaImage::from_pixel(1, 1, Rgba([128, 128, 255, 255]));
        NormalEncoding::LinearUnorm.decode(&mut flat);
        assert_eq!(flat.get_pixel(0, 0).0, [128, 128, 255, 255]);
    }
}

#[cfg(test)]
mod solid_tests {
    use super::*;

    fn material(flags:u32)->Material {Material{tint:[1.0;3],layer:-1,roughness:0.5,flags,scale:1.0,metal:0.0}}

    fn boxes(parts:&[(Vec3,Vec3,u32)])->ClusterMesh {
        let mut mesh=ClusterMesh::default();
        let indices=[[0u32,2,1],[1,2,3],[4,5,6],[5,7,6],[0,1,4],[1,5,4],[2,6,3],[3,6,7],[0,4,2],[2,4,6],[1,3,5],[3,7,5]];
        for &(lo,hi,material) in parts {
            let first_vert=mesh.cluster_verts.len() as u32;let first_tri=mesh.tris.len() as u32;
            for corner in 0..8 {
                let p=Vec3::new(if corner&1==0{lo.x}else{hi.x},if corner&2==0{lo.y}else{hi.y},if corner&4==0{lo.z}else{hi.z});
                mesh.cluster_verts.push(mesh.vertices.len() as u32);
                mesh.vertices.push(Vertex{pos:p.to_array(),normal:Vec3::Y.to_array(),uv:[0.0;2]});
            }
            for [a,b,c] in indices{mesh.tris.push(a|(b<<8)|(c<<16));}
            let mut cluster=GpuCluster::zeroed();cluster.first_vert=first_vert;cluster.first_tri=first_tri;cluster.tri_count=12;cluster.material=material;
            mesh.clusters.push(cluster);
        }
        mesh.sphere=[0.0,0.0,0.0,10.0];mesh
    }

    fn scene(extra:Option<u32>)->(Scene,usize) {
        let mut scene=Scene::default();scene.add_material(material(0));
        let mut parts=vec![(Vec3::new(-1.0,0.0,-3.0),Vec3::new(1.0,1.0,3.0),0)];
        if let Some(flags)=extra {
            let glass=scene.add_material(material(flags));
            parts.push((Vec3::new(-4.0,3.0,-8.0),Vec3::new(4.0,6.0,8.0),glass));
        }
        let mesh=scene.add_mesh(&boxes(&parts));scene.add_instance(mesh,Affine3A::IDENTITY);scene.mark_solid();(scene,mesh)
    }

    #[test]
    fn local_opaque_segments_fit_geometry_without_transparent_expansion() {
        let (opaque,_)=scene(None);let expected=opaque.solid_occluders();assert_eq!(expected.len(),6);
        for flag in [ALPHA_TEST,NO_AMBIENT_OCCLUSION] {
            let (mixed,_)=scene(Some(flag));let actual=mixed.solid_occluders();
            assert_eq!(bytemuck::cast_slice::<_,u8>(&actual),bytemuck::cast_slice::<_,u8>(&expected));
        }
        for occluder in &expected {
            let center=Vec3::from_slice(&occluder.center);let half=Vec3::from_slice(&occluder.half_extent);
            assert!(half.min_element()>0.0 && half.is_finite());
            assert!((center-half).cmpge(Vec3::new(-1.0,0.0,-3.0)).all());
            assert!((center+half).cmple(Vec3::new(1.0,1.0,3.0)).all());
        }
        for pair in expected.windows(2) {
            assert!((pair[0].center[2]+pair[0].half_extent[2]-(pair[1].center[2]-pair[1].half_extent[2])).abs()<1e-5);
        }
    }

    #[test]
    fn static_descriptor_uses_live_owner_and_does_not_need_pose_reupload() {
        let (mut scene,mesh)=scene(None);let before=scene.solid_occluders();
        scene.update_instance(0,mesh,Affine3A::from_scale_rotation_translation(Vec3::new(1.1,0.9,1.0),glam::Quat::from_rotation_y(1.2),Vec3::new(140.0,4.0,-720.0)));
        let after=scene.solid_occluders();
        assert_eq!(std::mem::size_of::<GpuSolidOccluder>(),48);
        assert_eq!(bytemuck::cast_slice::<_,u8>(&before),bytemuck::cast_slice::<_,u8>(&after));
        for car in 1..4 {scene.add_instance(mesh,Affine3A::from_translation(Vec3::X*car as f32*5.0));scene.mark_solid();}
        let four=scene.solid_occluders();assert_eq!(four.len(),4*MAX_SOLID_SEGMENTS);
        for (owner,group) in four.chunks_exact(MAX_SOLID_SEGMENTS).enumerate(){assert!(group.iter().all(|b|b.meta[0]==owner as u32));}
    }

    #[test]
    fn non_solids_and_fully_transparent_bodies_emit_no_occluders() {
        let (mut scene,_)=scene(None);scene.instances[0].flags=FOLIAGE;assert!(scene.solid_occluders().is_empty());
        scene.instances[0].flags=SOLID;scene.materials[0].flags=NO_AMBIENT_OCCLUSION;assert!(scene.solid_occluders().is_empty());
        let p=Vec3::ZERO;assert!(solid_segments(&[[p,p,p]]).is_empty());
    }
}

#[cfg(test)]
mod molten_tests {
    use super::*;
    #[test]
    fn woken_tree_parts_are_not_molten() {
        // part_wind toggles bit 7 (its history epoch) on PART_WIND instances.
        assert!(!is_molten(PART_WIND | crate::part_wind::HISTORY_EPOCH));
        assert!(!is_molten(PART_WIND | FOLIAGE | crate::part_wind::HISTORY_EPOCH));
        assert!(is_molten(MOLTEN_DEBRIS));
        assert!(is_molten(MOLTEN_DEBRIS | NO_SHADOW));
        assert!(!is_molten(0));
        assert_eq!(MOLTEN_DEBRIS, crate::part_wind::HISTORY_EPOCH, "the shared bit this guards");
        // The shader's test is the same mask.
        assert!(include_str!("shaders/shade.wgsl").contains("(inst.flags & (128u | 32u)) == 128u"));
        assert_eq!(PART_WIND, 32);
    }
}


#[cfg(test)]
mod material_map_tests {
    use super::*;

    #[test]
    fn finds_sibling_maps_in_both_naming_schemes() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/sideways/assets");
        let rock = assets.join("textures/mossy_rock_albedo.jpg");
        assert_eq!(sibling_map(&rock, &["normal", "nor_gl"]), Some(assets.join("textures/mossy_rock_normal.jpg")));
        assert_eq!(sibling_map(&rock, &["rough"]), Some(assets.join("textures/mossy_rock_rough.jpg")));
        let stump = assets.join("props/tree_stump_01/textures/tree_stump_01_diff_1k.jpg");
        assert_eq!(sibling_map(&stump, &["orm", "arm"]), Some(assets.join("props/tree_stump_01/textures/tree_stump_01_arm_1k.jpg")));
        assert_eq!(sibling_map(&stump, &["normal", "nor_gl"]), Some(assets.join("props/tree_stump_01/textures/tree_stump_01_nor_gl_1k.jpg")));
        assert_eq!(sibling_map(&assets.join("textures/stone_wall_04_albedo.jpg"), &["rough"]), None);
        assert_eq!(sibling_map(std::path::Path::new("plain.png"), &["normal"]), None);
    }

    #[test]
    fn packs_missing_channels_white() {
        let rough = image::GrayImage::from_pixel(2, 2, image::Luma([90]));
        let packed = pack_material_map(vec![None, Some(rough), None]);
        assert_eq!(packed.dimensions(), (2, 2));
        assert_eq!(packed.get_pixel(1, 1).0, [255, 90, 255, 255]);
    }
}
