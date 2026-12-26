//! Static glTF 2.0 models (.glb or .gltf with external .bin and images)
//! into a scene: every mesh node, with the node hierarchy's transforms,
//! becomes one clustered mesh in model space; materials map to Warp
//! materials (base colour, roughness, metalness, double sided, alpha mask
//! and blend)
//! with base-colour and normal textures. Point and spot lights
//! (`KHR_lights_punctual`) and perspective cameras come along in
//! [`Document::lights`] and [`Document::cameras`]. Skinning and animation
//! are not read. FBX: convert to glTF first (Blender or FBX2glTF).
//!
//! ```ignore
//! let model = assets::gltf::load(&mut scene, Path::new("stump.gltf"))?;
//! scene.add_instance(model.mesh, Affine3A::from_translation(at));
//! ```
use render::cluster::{ClusterMesh, Part, SimplificationPolicy, Vertex};
use render::scene::{Material, Scene, ALPHA_TEST, BARK_LAYER, THIN_FOLIAGE, TWO_SIDED};
use glam::{Mat4, Vec3};
use std::collections::HashSet;
use std::path::Path;

mod crush_grid;
mod named_parts;
#[derive(Clone)]
pub struct ModelPart { pub mesh: usize, pub min: Vec3, pub max: Vec3, pub hinge: Vec3 }

#[derive(Clone)]
pub struct Model {
    /// First vertex of the intact mesh and its optional authored part IDs.
    pub vertex_start: usize,
    pub vertex_count: usize,
    pub vertex_parts: Vec<u8>,
    /// Named meshes in centred coordinates, with their assembly offsets.
    pub parts: Vec<(String, ModelPart)>,
    /// Optional local sections, row-major along Z, then X.
    pub crush_sections: Vec<(u8, ModelPart)>,
    /// The whole model as one scene mesh, in model space.
    pub mesh: usize,
    /// Axis-aligned bounds in model space.
    pub min: Vec3,
    pub max: Vec3,
    pub triangles: usize,
    /// Warp material per glTF material, in glTF order.
    pub materials: Vec<u32>,
}

fn read_uri(base: &Path, uri: &str) -> Result<Vec<u8>, String> {
    if uri.starts_with("data:") {
        let b64 = uri.split_once(";base64,").ok_or("unsupported data URI")?.1;
        return base64_decode(b64);
    }
    let path = base.join(uri.replace("%20", " "));
    vfs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn base64_decode(s: &str) -> Result<Vec<u8>, String> {
    let val = |c: u8| -> Option<u32> { Some(match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' | b'-' => 62, b'/' | b'_' => 63, _ => return None } as u32) };
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for &c in s.as_bytes() {
        if c == b'=' || c.is_ascii_whitespace() { continue; }
        acc = (acc << 6) | val(c).ok_or("bad base64")?;
        bits += 6;
        if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); }
    }
    Ok(out)
}

/// One triangle primitive of a node, in world (model) space.
pub struct Primitive {
    /// Interior trim visible only on the standalone named part.
    pub detached_only: bool,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    /// The Warp material made for its glTF material (or the fallback).
    pub material: u32,
    /// The glTF material's name, if any.
    pub material_name: Option<String>,
}

/// A glTF node with a mesh: name, `extras` as JSON text, primitives.
pub struct Node {
    pub name: Option<String>,
    pub extras: Option<String>,
    pub primitives: Vec<Primitive>,
}

/// A glTF file read node by node: its materials and textures are in the
/// scene, its geometry is not (build meshes from `nodes` as needed).
pub struct Document {
    pub nodes: Vec<Node>,
    woodland: bool,
    /// The file's point and spot lights, in world space.
    pub lights: Vec<Light>,
    /// The file's perspective cameras, in world space.
    pub cameras: Vec<View>,
    /// Materials whose mesh LODs retain authored shading normals and UVs.
    preserve_shading: HashSet<u32>,
    /// Warp material per glTF material, in glTF order.
    pub materials: Vec<u32>,
}

fn policy(scene: &Scene, doc: &Document, part: &Part<'_>) -> SimplificationPolicy {
    if !doc.preserve_shading.contains(&part.material) { SimplificationPolicy::Geometry }
    else if scene.materials[part.material as usize].layer >= 0 { SimplificationPolicy::TexturedGeometry }
    else { SimplificationPolicy::ShadingNormals }
}

/// `extras.warpCar` of a glTF material: a procedural car surface. Keys (all
/// optional) follow Sideways' data/car_materials.luau: `kind` (paint,
/// rubber, metal, chrome, plastic), `finish` (solid, metallic, pearl, candy),
/// `second` (linear rgb), `clearcoat`, `coat_roughness`, `flake`,
/// `flake_size`, `flake_spread`, `orange_peel`, `chips`, `scratches`,
/// `swirls`, `fade`, `dust`, `mud`, `rust`, `seed`, `dirt` (linear rgb),
/// `wetness`; `body` [min y, max y, min z, max z] and `axles` [front z, rear
/// z, wheel radius, half track] in model space place the grime. Colour,
/// roughness and metalness come from the material's own factors.
fn car_surface(v: &serde_json::Value, colour: [f32; 3], roughness: f32, metal: f32) -> Result<render::scene::GpuCarMaterial, String> {
    let t = v.as_object().ok_or("material extras.warpCar must be an object")?;
    const KEYS: &[&str] = &["kind", "finish", "second", "clearcoat", "coat_roughness", "flake", "flake_size", "flake_spread", "orange_peel",
        "chips", "scratches", "swirls", "fade", "dust", "mud", "rust", "seed", "dirt", "wetness", "body", "axles"];
    if let Some(k) = t.keys().find(|k| !KEYS.contains(&k.as_str())) { return Err(format!("warpCar: unknown key {k}")); }
    let num = |k: &str, d: f32| -> Result<f32, String> {
        t.get(k).map_or(Ok(d), |v| v.as_f64().map(|n| n as f32).ok_or(format!("warpCar.{k} must be a number")))
    };
    let vec = |k: &str, d: &[f32]| -> Result<Vec<f32>, String> {
        let Some(v) = t.get(k) else { return Ok(d.to_vec()) };
        let a = v.as_array().filter(|a| a.len() == d.len()).ok_or(format!("warpCar.{k} must be {} numbers", d.len()))?;
        a.iter().map(|n| n.as_f64().map(|n| n as f32).ok_or(format!("warpCar.{k} must be numbers"))).collect()
    };
    let word = |k: &str, d: &str| -> Result<String, String> {
        t.get(k).map_or(Ok(d.to_owned()), |v| v.as_str().map(str::to_owned).ok_or(format!("warpCar.{k} must be a string")))
    };
    let kind = match word("kind", "paint")?.as_str() {
        "paint" => 0.0, "rubber" => 1.0, "metal" => 2.0, "chrome" => 3.0, "plastic" => 4.0,
        other => return Err(format!("warpCar.kind {other}: expected paint, rubber, metal, chrome or plastic")),
    };
    let finish = match word("finish", "solid")?.as_str() {
        "solid" => 0.0, "metallic" => 1.0, "pearl" => 2.0, "candy" => 3.0,
        other => return Err(format!("warpCar.finish {other}: expected solid, metallic, pearl or candy")),
    };
    let second = vec("second", &colour)?;
    let dirt = vec("dirt", &[0.254, 0.178, 0.098])?;
    let body = vec("body", &[0.0; 4])?;
    let axles = vec("axles", &[0.0; 4])?;
    Ok(render::scene::GpuCarMaterial {
        colour: [colour[0], colour[1], colour[2], kind],
        second: [second[0], second[1], second[2], finish],
        surface: [roughness, metal, num("clearcoat", 0.0)?, num("coat_roughness", 0.04)?],
        flake: [num("flake", 0.0)?, num("flake_size", 0.0006)?, num("flake_spread", 0.25)?, num("orange_peel", 0.0)?],
        wear: [num("chips", 0.0)?, num("scratches", 0.0)?, num("swirls", 0.0)?, num("fade", 0.0)?],
        grime: [num("dust", 0.0)?, num("mud", 0.0)?, num("rust", 0.0)?, num("seed", 17.0)?.round()],
        dirt: [dirt[0], dirt[1], dirt[2], num("wetness", 0.0)?],
        body: [body[0], body[1], body[2], body[3]],
        axles: [axles[0], axles[1], axles[2], axles[3]],
    })
}

/// Load a glTF file into `scene` (materials, textures and one mesh).
pub fn load(scene: &mut Scene, path: &Path) -> Result<Model, String> {
    load_with_tree_lod(scene, path, None)
}

/// Like `load`, with an optional final cut for tagged Warp woodland assets.
pub fn load_with_tree_lod(scene: &mut Scene, path: &Path, mode: Option<render::tree_impostor::Mode>) -> Result<Model, String> {
    let doc = read(scene, path)?;
    let (mut min, mut max) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    let parts: Vec<Part> = doc.nodes.iter().flat_map(|n| &n.primitives).filter(|p| !p.detached_only).map(|p| {
        for v in &p.vertices { min = min.min(Vec3::from(v.pos)); max = max.max(Vec3::from(v.pos)); }
        Part { vertices: &p.vertices, indices: &p.indices, material: p.material }
    }).collect();
    if parts.is_empty() { return Err(format!("{}: no triangle meshes", path.display())); }
    let triangles = parts.iter().map(|p| p.indices.len() / 3).sum();
    let vertex_start = scene.vertices.len();
    let source = ClusterMesh::build_with_policy(&parts, |part| policy(scene, &doc, part));
    let source = match mode {
        Some(mode) if doc.woodland => crate::woodland::stand_lod(scene, &doc, source, mode),
        _ => source,
    };
    let mesh = scene.add_mesh(&source);
    let vertex_count = scene.vertices.len() - vertex_start;
    let mut cuts = None;
    for node in &doc.nodes {
        let Some(json) = &node.extras else { continue; };
        let extras: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if let Some(grid) = extras.get("warpCrushGrid") {
            if cuts.is_some() { return Err("set warpCrushGrid on one mesh node only".into()); }
            cuts = Some(serde_json::from_value::<[f32; 4]>(grid.clone()).map_err(|e| format!("warpCrushGrid: {e}"))?);
        }
    }
    let crush_sections = match cuts { Some(grid) => crush_grid::build(scene, &doc, grid)?, None => Vec::new() };
    let (vertex_parts, parts) = named_parts::build(scene, &doc)?;
    Ok(Model { mesh, min, max, triangles, materials: doc.materials, crush_sections, vertex_start, vertex_count, vertex_parts, parts })
}

/// Read a glTF file node by node, adding its materials and textures to
/// `scene`: every node with a mesh, in world space (the node hierarchy's
/// transforms applied), in depth-first order.
pub fn read(scene: &mut Scene, path: &Path) -> Result<Document, String> {
    // vfs: the filesystem natively, the page's fetched files in a browser.
    let bytes = vfs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    read_bytes(scene, &bytes, path)
}


/// The files a `.gltf` reads beside itself (buffers, images); none for a GLB.
pub fn beside(path: &Path) -> Vec<std::path::PathBuf> {
    if path.extension().and_then(|e| e.to_str()) != Some("gltf") { return Vec::new(); }
    let Some(json) = vfs::read(path).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else { return Vec::new() };
    let base = path.parent().unwrap_or(Path::new("."));
    ["buffers", "images"].into_iter().filter_map(|k| json.get(k)?.as_array().cloned()).flatten()
        .filter_map(|v| v.get("uri")?.as_str().filter(|u| !u.starts_with("data:")).map(|u| base.join(u.replace("%20", " ")))).collect()
}

/// What makes two `.gltf` files the same geometry: their nodes, meshes,
/// accessors, buffer views and buffers (the URIs resolved from the same
/// folder). Files that differ only in materials, such as one body in several
/// paints, share a key; `None` for a `.glb` or an unreadable file.
pub fn geometry_key(path: &Path) -> Option<String> {
    if path.extension().and_then(|e| e.to_str()) != Some("gltf") { return None; }
    let bytes = vfs::read(path).ok()?;
    let json: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let pick = |k: &str| json.get(k).cloned().unwrap_or(serde_json::Value::Null);
    let geometry = serde_json::json!([pick("scene"), pick("scenes"), pick("nodes"), pick("meshes"), pick("accessors"), pick("bufferViews"), pick("buffers")]);
    Some(format!("{}|{geometry}", path.parent().unwrap_or(Path::new("")).display()))
}

/// Load `path`, whose geometry matches the already loaded `base` (same
/// [`geometry_key`]), as new materials on `base`'s vertices and triangles:
/// only the cluster descriptors are copied (`Scene::mesh_with_materials`),
/// for the whole mesh, its named parts and its crush sections.
pub fn load_variant(scene: &mut Scene, path: &Path, base: &Model) -> Result<Model, String> {
    let bytes = vfs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let doc = read_parts(scene, &bytes, path, false)?;
    if doc.materials.len() != base.materials.len() {
        return Err(format!("{}: {} materials, its geometry's first file has {}", path.display(), doc.materials.len(), base.materials.len()));
    }
    let pairs: Vec<(u32, u32)> = base.materials.iter().copied().zip(doc.materials.iter().copied()).collect();
    let mut part = |p: &ModelPart| ModelPart { mesh: scene.mesh_with_materials(p.mesh, &pairs), min: p.min, max: p.max, hinge: p.hinge };
    let parts = base.parts.iter().map(|(name, p)| (name.clone(), part(p))).collect();
    let crush_sections = base.crush_sections.iter().map(|(i, p)| (*i, part(p))).collect();
    Ok(Model { mesh: scene.mesh_with_materials(base.mesh, &pairs), min: base.min, max: base.max, triangles: base.triangles,
        materials: doc.materials, crush_sections, vertex_start: base.vertex_start, vertex_count: base.vertex_count,
        vertex_parts: base.vertex_parts.clone(), parts })
}

/// [`read`] from the file's bytes (a GLB fetched by a web page): `path`
/// names it (texture keys, errors) and its directory holds any external
/// buffers and images (a GLB has none).
pub fn read_bytes(scene: &mut Scene, bytes: &[u8], path: &Path) -> Result<Document, String> { read_parts(scene, bytes, path, true) }

/// [`read_bytes`], without its nodes unless `geometry`.
fn read_parts(scene: &mut Scene, bytes: &[u8], path: &Path, geometry: bool) -> Result<Document, String> {
    let g = ::gltf::Gltf::from_slice_without_validation(bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    let base = path.parent().unwrap_or(Path::new("."));
    let mut buffers = Vec::new();
    for b in g.buffers() {
        buffers.push(match b.source() {
            ::gltf::buffer::Source::Bin => g.blob.clone().ok_or("glb without binary chunk")?,
            ::gltf::buffer::Source::Uri(uri) => read_uri(base, uri)?,
        });
    }
    // This importer accepts GLBs without full glTF validation. Check image
    // references and ranges before dereferencing them, including extras.
    let root = g.as_json();
    let image_bytes = |index: usize| -> Result<std::borrow::Cow<'_, [u8]>, String> {
        let img = root.images.get(index).ok_or("missing image")?;
        if let Some(id) = img.buffer_view {
            let view = root.buffer_views.get(id.value()).ok_or("missing image view")?;
            let buffer = buffers.get(view.buffer.value()).ok_or("missing image buffer")?;
            let start = usize::try_from(view.byte_offset.unwrap_or_default().0).map_err(|_| "image offset too large")?;
            let len = usize::try_from(view.byte_length.0).map_err(|_| "image length too large")?;
            let data = buffer.get(start..).and_then(|b| b.get(..len)).ok_or("image view outside buffer")?;
            Ok(std::borrow::Cow::Borrowed(data))
        } else {
            Ok(std::borrow::Cow::Owned(read_uri(base, img.uri.as_deref().ok_or("missing image URI")?)?))
        }
    };
    let image = |index: usize| -> Result<image::RgbaImage, String> {
        let data = image_bytes(index)?;
        render::precook::step_picture(&format!("image {index} {}", data.len()), || Ok(image::load_from_memory(&data).map_err(|e| format!("image {index}: {e}"))?.into_rgba8()))
    };
    let key = path.display().to_string();
    // Hash each encoded image only once. Independent arrangements of a tree
    // can share the layer exactly when the albedo and wind data both match.
    let mut atlas_keys = vec![None; root.images.len()];
    let mut atlas_key = |index: usize| -> Result<String, String> {
        let entry = atlas_keys.get_mut(index).ok_or("missing atlas image")?;
        if entry.is_none() {
            let mut hash = kern::Digest::default();
            hash.bytes(&image_bytes(index)?);
            *entry = Some(hash.hex16());
        }
        Ok(entry.as_ref().unwrap().clone())
    };
    let mut materials = Vec::new();
    let mut preserve_shading = HashSet::new();
    for (m, raw) in g.materials().zip(&root.materials) {
        let pbr = m.pbr_metallic_roughness();
        let f = pbr.base_color_factor();
        let mut flags = 0;
        if m.double_sided() { flags |= TWO_SIDED; }
        if m.alpha_mode() == ::gltf::material::AlphaMode::Mask { flags |= ALPHA_TEST; }
        let mut preserve = false;
        let extras = m.extras().as_ref().map(|raw| serde_json::from_str::<serde_json::Value>(raw.get()))
            .transpose().map_err(|e| e.to_string())?;
        if let Some(extras) = &extras {
            if let Some(value) = extras.get("warpPreserveShading") {
                preserve = value.as_bool().ok_or("material extras.warpPreserveShading must be a boolean")?;
            }
            if let Some(value) = extras.get("warpThinFoliage") {
                if value.as_bool().ok_or("material extras.warpThinFoliage must be a boolean")? {
                    flags |= THIN_FOLIAGE;
                }
            }
        }
        let maps = raw.normal_texture.is_some() || raw.occlusion_texture.is_some()
            || raw.pbr_metallic_roughness.metallic_roughness_texture.is_some();
        let wind = extras.as_ref().and_then(|e| e.get("warpLeafWind")).map(|v| {
            let index = v.as_u64().and_then(|i| usize::try_from(i).ok())
                .ok_or("material extras.warpLeafWind must be an image index")?;
            if flags & THIN_FOLIAGE == 0 || flags & ALPHA_TEST == 0 || maps {
                return Err("warpLeafWind requires masked thin foliage without normal or material maps");
            }
            let img = root.images.get(index).ok_or("warpLeafWind image outside images")?;
            if img.buffer_view.is_none() || img.uri.is_some() || img.mime_type.as_ref().map(|m| m.0.as_str()) != Some("image/png") {
                return Err("warpLeafWind requires an embedded PNG");
            }
            Ok(index)
        }).transpose()?;
        let mut layer = -1;
        let mut scale = 1.0;
        if let Some(info) = &raw.pbr_metallic_roughness.base_color_texture {
            let src = root.textures.get(info.index.value()).ok_or("missing albedo texture")?.source.value();
            // The glTF allow_empty_texture feature reserves u32::MAX for a missing source.
            if src != u32::MAX as usize {
                let source = root.images.get(src).ok_or("missing albedo image")?;
                let name = if let Some(i) = wind {
                    if i == src { return Err("warpLeafWind needs a separate image from the albedo".into()); }
                    format!("foliage#{}#wind#{}", atlas_key(src)?, atlas_key(i)?)
                } else if flags & THIN_FOLIAGE != 0 && !maps && source.buffer_view.is_some() {
                    format!("foliage#{}", atlas_key(src)?)
                } else {
                    format!("{key}#{src}")
                };
                layer = match scene.textures.iter().position(|t| t.name == name) {
                    Some(l) => l as i32,
                    None => {
                        // The companion uses all four linear channels of the
                        // normal layer. It can have a smaller atlas resolution.
                        let flow = wind.map(|i| {
                            let data = image_bytes(i)?;
                            let img = image::load_from_memory_with_format(&data, image::ImageFormat::Png)
                                .map_err(|e| format!("warpLeafWind image {i}: {e}"))?;
                            match img {
                                image::DynamicImage::ImageRgba8(pixels) => Ok(pixels),
                                _ => Err("warpLeafWind requires an RGBA8 PNG".to_string()),
                            }
                        }).transpose()?;
                        let l = scene.add_image(&name, image(src)?);
                        if let Some(data) = flow {
                            scene.textures[l as usize].normal = Some(data);
                        } else if let Some(n) = m.normal_texture().and_then(|n| n.texture().source()).map(|s| s.index()) {
                            if let Ok(nrm) = image(n) { scene.textures[l as usize].normal = Some(nrm); }
                        }
                        // So does the material map: glTF's metallic-roughness
                        // (G roughness, B metalness) and occlusion (R) textures,
                        // often one packed image.
                        let mr = pbr.metallic_roughness_texture().and_then(|t| t.texture().source()).map(|s| s.index());
                        let ao = m.occlusion_texture().and_then(|t| t.texture().source()).map(|s| s.index());
                        if mr.is_some() || ao.is_some() {
                            scene.textures[l as usize].orm = Some(render::precook::step_picture(&format!("material map {ao:?} {mr:?}"), || {
                                let mr = mr.and_then(|i| image(i).ok());
                                let ao = ao.and_then(|i| image(i).ok());
                                let channel = |img: &Option<image::RgbaImage>, c: usize| img.as_ref().map(|i| image::GrayImage::from_fn(i.width(), i.height(), |x, y| image::Luma([i.get_pixel(x, y)[c]])));
                                Ok(render::scene::pack_material_map(vec![channel(&ao, 0), channel(&mr, 1), channel(&mr, 2)]))
                            })?);
                        }
                        l
                    }
                };
            }
        }
        if wind.is_some() {
            if layer < 0 { return Err("warpLeafWind requires a base colour texture".into()); }
            scale = -1.0; // Masked foliage uses its normal layer for leaf motion.
        }
        // A game can assign an untextured opaque material the same surface
        // kind used by Luau's world.spawn and by custom lighting.
        if let Some(extras) = &extras {
            if let Some(kind) = extras.get("warpSurface") {
                let kind = kind.as_u64().and_then(|n| u8::try_from(n).ok())
                    .ok_or("material extras.warpSurface must be an integer from 0 to 255")?;
                if layer >= 0 || m.alpha_mode() != ::gltf::material::AlphaMode::Opaque {
                    return Err("warpSurface requires an untextured opaque material".into());
                }
                flags |= render::scene::SURFACE;
                layer = -2 - i32::from(kind);
            }
            if let Some(plate) = extras.get("warpBark") {
                // A custom surface of kind 1 shares the bark layer number.
                // Keep the two shading paths mutually exclusive.
                if flags & (render::scene::SURFACE | THIN_FOLIAGE) != 0 {
                    return Err("warpBark cannot be combined with warpSurface or warpThinFoliage".into());
                }
                if m.alpha_mode() != ::gltf::material::AlphaMode::Opaque
                    || pbr.base_color_texture().is_some() || pbr.metallic_roughness_texture().is_some()
                    || m.normal_texture().is_some() || m.occlusion_texture().is_some() || m.emissive_texture().is_some()
                {
                    return Err("warpBark requires an untextured opaque material".into());
                }
                scale = plate.as_f64().filter(|n| (0.01..=1.0).contains(n))
                    .ok_or("material extras.warpBark must be a plate width from 0.01 to 1 metre")? as f32;
                layer = BARK_LAYER;
            }
        }
        // A procedural car surface (render car_material.wgsl), the same
        // paint, rubber and chrome Sideways draws: see `car_surface`.
        if let Some(car) = extras.as_ref().and_then(|e| e.get("warpCar")) {
            if layer != -1 || m.alpha_mode() != ::gltf::material::AlphaMode::Opaque {
                return Err("warpCar requires an untextured opaque material".into());
            }
            flags |= scene.add_car_material(car_surface(car, [f[0], f[1], f[2]], pbr.roughness_factor(), pbr.metallic_factor())?);
        }
        // A map that says nothing of it is metal says so for the whole
        // material: shading without material maps (weak devices, the compact
        // pass) has only the factor, and that is 1 when a file leaves it out.
        let no_metal = usize::try_from(layer).ok().and_then(|l| scene.textures.get(l)?.orm.as_ref())
            .is_some_and(|o| pbr.metallic_roughness_texture().is_some() && o.pixels().all(|p| p[2] < 32));
        let id = scene.add_material(Material { tint: [f[0], f[1], f[2]], layer, roughness: pbr.roughness_factor(), flags, scale,
            // On bark the word is its kind (Look::bark), furrowed here; on
            // thin foliage its breadth, needles here.
            metal: if layer == BARK_LAYER || flags & THIN_FOLIAGE != 0 || no_metal { 0.0 } else { pbr.metallic_factor() } });
        // Glass and other see-through surfaces: the sorted forward pass,
        // never a shadow caster or light blocker in the room bake.
        if m.alpha_mode() == ::gltf::material::AlphaMode::Blend { scene.set_material_blend(id, f[3], m.double_sided()); }
        if preserve { preserve_shading.insert(id); }
        materials.push(id);
    }
    let fallback = scene.add_material(Material { tint: [0.8; 3], layer: -1, roughness: 0.8, flags: 0, scale: 1.0, metal: 0.0 });
    // Walk every scene's node tree with accumulated transforms.
    let mut stack: Vec<(::gltf::Node, Mat4)> = g.default_scene().or_else(|| g.scenes().next()).filter(|_| geometry)
        .map(|s| s.nodes().map(|n| (n, Mat4::IDENTITY)).collect()).unwrap_or_default();
    let mut nodes = Vec::new();
    while let Some((node, parent)) = stack.pop() {
        let world = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
        let normal_m = world.inverse().transpose();
        if let Some(mesh) = node.mesh() {
            let split = node.extras().as_ref().and_then(|raw| serde_json::from_str::<serde_json::Value>(raw.get()).ok())
                .is_some_and(|extras| extras.get("warpPart").is_some());
            let mut primitives = Vec::new();
            for prim in mesh.primitives() {
                if prim.mode() != ::gltf::mesh::Mode::Triangles { continue; }
                let reader = prim.reader(|b| buffers.get(b.index()).map(|v| v.as_slice()));
                let Some(pos) = reader.read_positions() else { continue };
                let pos: Vec<[f32; 3]> = pos.collect();
                let nrm: Vec<[f32; 3]> = reader.read_normals().map(|n| n.collect()).unwrap_or_else(|| vec![[0.0, 1.0, 0.0]; pos.len()]);
                let uv: Vec<[f32; 2]> = reader.read_tex_coords(0).map(|t| t.into_f32().collect()).unwrap_or_else(|| vec![[0.0; 2]; pos.len()]);
                let mut indices: Vec<u32> = reader.read_indices().map(|i| i.into_u32().collect()).unwrap_or_else(|| (0..pos.len() as u32).collect());
                // A mirrored node flips winding.
                if world.determinant() < 0.0 { for t in indices.chunks_exact_mut(3) { t.swap(1, 2); } }
                let vertices: Vec<Vertex> = pos.iter().zip(&nrm).zip(&uv).map(|((p, n), t)| {
                    Vertex { pos: world.transform_point3(Vec3::from(*p)).to_array(), normal: normal_m.transform_vector3(Vec3::from(*n)).normalize_or(Vec3::Y).to_array(), uv: *t }
                }).collect();
                // Named nodes may share a full attribute accessor and select only a
                // slice of its index stream. Retain just the referenced vertices.
                let vertices = if split {
                    let mut compact = Vec::new();
                    let mut remap = vec![u32::MAX; vertices.len()];
                    for index in &mut indices {
                        let entry = remap.get_mut(*index as usize).ok_or("glTF part index outside position accessor")?;
                        if *entry == u32::MAX {
                            *entry = compact.len() as u32;
                            compact.push(vertices[*index as usize]);
                        }
                        *index = *entry;
                    }
                    compact
                } else { vertices };
                let material = prim.material().index().and_then(|i| materials.get(i).copied()).unwrap_or(fallback);
                let extras = prim.extras().as_ref().map(|raw| serde_json::from_str::<serde_json::Value>(raw.get()))
                    .transpose().map_err(|e| e.to_string())?;
                let detached_only = extras.as_ref().and_then(|v| v.get("warpDetachedOnly"))
                    .map(|v| v.as_bool().ok_or("warpDetachedOnly must be a boolean")).transpose()?.unwrap_or(false);
                if detached_only && !split { return Err("warpDetachedOnly needs a named warpPart node".into()); }
                primitives.push(Primitive { detached_only, vertices, indices, material, material_name: prim.material().name().map(str::to_string) });
            }
            nodes.push(Node { name: node.name().map(str::to_string), extras: node.extras().as_ref().map(|r| r.get().to_string()), primitives });
        }
        for child in node.children() { stack.push((child, world)); }
    }
    let woodland = root.asset.extras.as_ref().and_then(|raw| serde_json::from_str::<serde_json::Value>(raw.get()).ok())
        .is_some_and(|v| v["warpVegetation"]["trees"].is_array());
    let (lights, cameras) = lights_and_cameras(&g);
    Ok(Document { nodes, lights, cameras, materials, preserve_shading, woodland })
}

/// A point or spot light of the file (`KHR_lights_punctual`), in world space.
#[derive(Clone, Debug)]
pub struct Light {
    /// Its node's name.
    pub name: String,
    pub position: Vec3,
    /// Where a spot points (a point light shines all round).
    pub direction: Vec3,
    /// Linear colour, 0..1.
    pub color: [f32; 3],
    /// Candela, as glTF gives it.
    pub intensity: f32,
    /// A spot's inner and outer cone half-angles, radians.
    pub cone: Option<(f32, f32)>,
    /// Where the light is cut off, metres, when the file says.
    pub range: Option<f32>,
}

impl Light {
    /// The light moved by `place` (a model placed in the world).
    pub fn placed(&self, place: &glam::Affine3A) -> Light {
        Light { position: place.transform_point3(self.position), direction: place.transform_vector3(self.direction).normalize_or(Vec3::NEG_Z), ..self.clone() }
    }

    /// The renderer's local light: physical inverse-square candela, reaching
    /// as far as it is brighter than 0.1 lux (30 m at most) unless the file
    /// gives a range.
    pub fn local(&self) -> render::headlights::LocalLight {
        let colour = Vec3::from(self.color) * self.intensity;
        let range = self.range.unwrap_or_else(|| (colour.max_element() / 0.1).sqrt()).clamp(3.0, 30.0);
        let (inner_cos, outer_cos) = match self.cone {
            Some((inner, outer)) => {
                let outer = outer.clamp(0.02, 1.55);
                let (oc, ic) = (outer.cos(), inner.clamp(0.0, outer).cos());
                (ic.max(oc + 0.01).min(1.0), oc)
            }
            None => (-0.999, -1.0),
        };
        render::headlights::LocalLight { position: self.position, direction: self.direction, intensity_cd: colour, range_m: range, inner_cos, outer_cos, source_radius_m: 0.05, falloff: 2.0 }
    }
}

/// A perspective camera of the file, in world space.
#[derive(Clone, Debug)]
pub struct View {
    /// Its node's name, else the camera's.
    pub name: String,
    pub camera: render::Camera,
    /// The node's (else the camera's) `extras`, as JSON text.
    pub extras: Option<String>,
}

impl View {
    /// The view moved by `place` (a model placed in the world).
    pub fn placed(&self, place: &glam::Affine3A) -> View {
        let c = &self.camera;
        View { camera: render::Camera { pos: place.transform_point3(c.pos), target: place.transform_point3(c.target), ..*c }, ..self.clone() }
    }
}

/// The lights and perspective cameras of the default scene, in file order.
fn lights_and_cameras(g: &::gltf::Gltf) -> (Vec<Light>, Vec<View>) {
    let defs: Vec<serde_json::Value> = g.extension_value("KHR_lights_punctual").and_then(|e| e["lights"].as_array().cloned()).unwrap_or_default();
    let (mut lights, mut cameras) = (Vec::new(), Vec::new());
    let mut stack: Vec<(::gltf::Node, Mat4)> = g.default_scene().or_else(|| g.scenes().next())
        .map(|s| s.nodes().map(|n| (n, Mat4::IDENTITY)).collect()).unwrap_or_default();
    stack.reverse();
    while let Some((node, parent)) = stack.pop() {
        let world = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
        let pos = world.transform_point3(Vec3::ZERO);
        let forward = world.transform_vector3(Vec3::NEG_Z).normalize_or(Vec3::NEG_Z);
        let name = node.name().unwrap_or("").to_string();
        if let Some(def) = node.extension_value("KHR_lights_punctual").and_then(|e| e["light"].as_u64()).and_then(|i| defs.get(i as usize)) {
            let kind = def["type"].as_str().unwrap_or("");
            let num = |v: &serde_json::Value, d: f32| v.as_f64().map_or(d, |x| x as f32);
            let color = def["color"].as_array().filter(|c| c.len() == 3).map_or([1.0; 3], |c| std::array::from_fn(|k| num(&c[k], 1.0)));
            let cone = (kind == "spot").then(|| (num(&def["spot"]["innerConeAngle"], 0.0), num(&def["spot"]["outerConeAngle"], std::f32::consts::FRAC_PI_4)));
            if kind == "point" || kind == "spot" {
                lights.push(Light { name: name.clone(), position: pos, direction: forward, color, intensity: num(&def["intensity"], 1.0), cone, range: def["range"].as_f64().map(|r| r as f32) });
            }
        }
        if let Some(cam) = node.camera() {
            if let ::gltf::camera::Projection::Perspective(p) = cam.projection() {
                let extras = node.extras().as_ref().or(cam.extras().as_ref()).map(|r| r.get().to_string());
                let name = if name.is_empty() { cam.name().unwrap_or("camera").to_string() } else { name.clone() };
                cameras.push(View { name, camera: render::Camera { pos, target: pos + forward, fov_y: p.yfov(), near: p.znear().max(0.05) }, extras });
            }
        }
        let children: Vec<_> = node.children().collect();
        for child in children.into_iter().rev() { stack.push((child, world)); }
    }
    (lights, cameras)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_decodes() {
        assert_eq!(base64_decode("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(base64_decode("AAEC").unwrap(), [0, 1, 2]);
    }

    #[test]
    fn thin_foliage_is_independent_of_the_cutout_mask() {
        let mut scene = Scene::default();
        let bytes = br#"{"asset":{"version":"2.0"},"materials":[
            {"alphaMode":"MASK"},{"alphaMode":"MASK","extras":{"warpThinFoliage":false}},
            {"alphaMode":"MASK","extras":{"warpThinFoliage":true}},{}
        ]}"#;
        let doc = read_bytes(&mut scene, bytes, Path::new("tree.gltf")).unwrap();
        let flags: Vec<_> = doc.materials.iter().map(|&m| scene.materials[m as usize].flags).collect();
        assert_eq!(flags, [ALPHA_TEST, ALPHA_TEST, ALPHA_TEST | THIN_FOLIAGE, 0]);
        let invalid = br#"{"asset":{"version":"2.0"},"materials":[{"extras":{"warpThinFoliage":"true"}}]}"#;
        assert!(read_bytes(&mut scene, invalid, Path::new("tree.gltf")).is_err());
    }

    #[test]
    fn leaf_wind_shares_only_identical_atlas_pairs() {
        use serde_json::json;
        use std::io::Cursor;
        let mut bin = Vec::new();
        let mut views = Vec::new();
        let mut images = Vec::new();
        for (i, size) in [2, 1, 1].into_iter().enumerate() {
            let rgba = image::RgbaImage::from_pixel(size, size, image::Rgba([90, 110, i as u8, 41]));
            let start = bin.len();
            let mut png = Cursor::new(Vec::new());
            rgba.write_to(&mut png, image::ImageFormat::Png).unwrap();
            bin.extend(png.into_inner());
            views.push(json!({"buffer":0, "byteOffset":start, "byteLength":bin.len() - start}));
            images.push(json!({"bufferView":i, "mimeType":"image/png"}));
            bin.resize(bin.len().next_multiple_of(4), 0);
        }
        let mut leaf = json!({"alphaMode":"MASK", "extras":{"warpThinFoliage":true},
            "pbrMetallicRoughness":{"baseColorTexture":{"index":0}}});
        let mut materials = vec![leaf.clone()];
        for i in [1, 2, 1] {
            leaf["extras"]["warpLeafWind"] = json!(i);
            materials.push(leaf.clone());
        }
        let doc = json!({"asset":{"version":"2.0"}, "materials":materials, "textures":[{"source":0}],
            "images":images, "bufferViews":views, "buffers":[{"byteLength":bin.len()}]});
        let glb = ::gltf::binary::Glb {
            header: ::gltf::binary::Header { magic: *b"glTF", version: 2, length: 0 },
            json: serde_json::to_vec(&doc).unwrap().into(), bin: Some(bin.into()),
        }.to_vec().unwrap();
        let mut scene = Scene::default();
        for name in ["stand.glb", "copse.glb"] {
            let doc = read_bytes(&mut scene, &glb, Path::new(name)).unwrap();
            let layers: Vec<_> = doc.materials.iter().map(|&id| {
                let m = &scene.materials[id as usize];
                (m.layer, m.scale)
            }).collect();
            assert_eq!(layers, [(0, 1.), (1, -1.), (2, -1.), (1, -1.)]);
            assert_eq!(scene.textures.len(), 3);
            assert!(scene.textures[0].normal.is_none());
            for i in [1, 2] {
                let flow = scene.textures[i].normal.as_ref().unwrap();
                assert_eq!(flow.get_pixel(0, 0).0, [90, 110, i as u8, 41]);
            }
        }
    }

    #[test]
    fn leaf_wind_rejects_bad_references_and_conflicting_maps() {
        use serde_json::json;
        let material = json!({"alphaMode":"MASK", "extras":{"warpThinFoliage":true, "warpLeafWind":1},
            "pbrMetallicRoughness":{"baseColorTexture":{"index":0}}});
        let cases = [
            ("/materials/0/alphaMode", json!("BLEND"), "requires masked thin foliage"),
            ("/materials/0/extras/warpThinFoliage", json!(false), "requires masked thin foliage"),
            ("/materials/0/extras/warpLeafWind", json!("1"), "must be an image index"),
            ("/materials/0/extras/warpLeafWind", json!(0), "needs a separate image"),
            ("/materials/0/extras/warpLeafWind", json!(2), "image outside images"),
            ("/materials/0/pbrMetallicRoughness", json!({}), "requires a base colour texture"),
            ("/images/1/mimeType", json!("image/jpeg"), "requires an embedded PNG"),
            ("/images/1/bufferView", json!(10), "missing image view"),
            ("/bufferViews/0/byteOffset", json!(99), "image view outside buffer"),
            ("/images/1/bufferView", json!(0), "warpLeafWind image 1:"),
        ];
        for (pointer, value, reason) in cases {
            // One invalid PNG byte suffices. Check the precise cause so the
            // decode failure cannot hide an unchecked reference or flag.
            let mut doc = json!({"asset":{"version":"2.0"}, "materials":[material], "textures":[{"source":0}],
                "images":[{"bufferView":0,"mimeType":"image/png"},{"bufferView":0,"mimeType":"image/png"}],
                "bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":1}],
                "buffers":[{"byteLength":1,"uri":"data:application/octet-stream;base64,AA=="}]});
            *doc.pointer_mut(pointer).unwrap() = value;
            let bytes = serde_json::to_vec(&doc).unwrap();
            let err = read_bytes(&mut Scene::default(), &bytes, Path::new("bad.gltf")).err().unwrap();
            assert!(err.contains(reason), "{pointer}: {err}");
        }
        for field in ["normalTexture", "occlusionTexture", "metallicRoughnessTexture"] {
            let mut m = material.clone();
            let texture = json!({"index":0});
            if field == "metallicRoughnessTexture" { m["pbrMetallicRoughness"][field] = texture; }
            else { m[field] = texture; }
            let bytes = json!({"asset":{"version":"2.0"}, "materials":[m]}).to_string();
            let err = read_bytes(&mut Scene::default(), bytes.as_bytes(), Path::new("bad.gltf")).err().unwrap();
            assert!(err.contains("without normal or material maps"), "{field}: {err}");
        }
    }

    #[test]
    fn bark_uses_the_plate_width_and_authored_colour_only_on_opted_in_wood() {
        let mut scene = Scene::default();
        let bytes = br#"{"asset":{"version":"2.0"},"materials":[
            {"extras":{"warpBark":0.085},"pbrMetallicRoughness":{"baseColorFactor":[0.2,0.12,0.07,1],"metallicFactor":0}},
            {"extras":{"warpSurface":1}},{}
        ]}"#;
        let doc = read_bytes(&mut scene, bytes, Path::new("wood.gltf")).unwrap();
        let wood = &scene.materials[doc.materials[0] as usize];
        assert_eq!((wood.layer, wood.scale, wood.flags), (BARK_LAYER, 0.085, 0));
        assert_eq!(wood.tint, [0.2, 0.12, 0.07]);
        let surface = &scene.materials[doc.materials[1] as usize];
        assert_eq!((surface.layer, surface.scale, surface.flags), (-3, 1.0, render::scene::SURFACE));
        let plain = &scene.materials[doc.materials[2] as usize];
        assert_eq!((plain.layer, plain.scale), (-1, 1.0));
    }

    #[test]
    fn bark_rejects_bad_widths_and_conflicting_materials() {
        use serde_json::json;
        for material in [
            json!({"extras":{"warpBark":true}}),
            json!({"extras":{"warpBark":0.009}}),
            json!({"extras":{"warpBark":1.01}}),
            json!({"extras":{"warpBark":0.1,"warpSurface":1}}),
            json!({"extras":{"warpBark":0.1,"warpThinFoliage":true}}),
            json!({"extras":{"warpBark":0.1},"alphaMode":"MASK"}),
            json!({"extras":{"warpBark":0.1},"alphaMode":"BLEND"}),
            json!({"extras":{"warpBark":0.1},"normalTexture":{"index":0}}),
        ] {
            let bytes = json!({"asset":{"version":"2.0"},"textures":[{}],"materials":[material]}).to_string();
            let err = read_bytes(&mut Scene::default(), bytes.as_bytes(), Path::new("wood.gltf")).err().unwrap();
            assert!(err.contains("warpBark"), "{material}: {err}");
        }
    }

    #[test]
    fn reads_lights_and_cameras_in_world_space_and_file_order() {
        let mut scene = Scene::default();
        let bytes = br#"{"asset":{"version":"2.0"},
            "extensionsUsed":["KHR_lights_punctual"],
            "extensions":{"KHR_lights_punctual":{"lights":[
                {"type":"point","color":[1,0.8,0.6],"intensity":40},
                {"type":"spot","intensity":200,"range":6,"spot":{"innerConeAngle":0.2,"outerConeAngle":0.5}},
                {"type":"directional","intensity":3}]}},
            "cameras":[{"type":"perspective","perspective":{"yfov":0.9,"znear":0.01}}],
            "scenes":[{"nodes":[0,3]}],
            "nodes":[
                {"name":"Room","translation":[10,0,0],"children":[1,2]},
                {"name":"Lamp","translation":[0,2,0],"extensions":{"KHR_lights_punctual":{"light":0}}},
                {"name":"Spot","translation":[1,3,0],"rotation":[-0.7071068,0,0,0.7071068],"extensions":{"KHR_lights_punctual":{"light":1}}},
                {"name":"Sun","extensions":{"KHR_lights_punctual":{"light":2}},"children":[4]},
                {"name":"Living room view","camera":0,"translation":[0,1.6,5],"extras":{"viewTime":1700000000000}}]}"#;
        let doc = read_bytes(&mut scene, bytes, Path::new("lights.gltf")).unwrap();
        let names: Vec<&str> = doc.lights.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["Lamp", "Spot"], "directional lights are the scene's sun, not a lamp");
        assert!(doc.lights[0].position.abs_diff_eq(Vec3::new(10.0, 2.0, 0.0), 1e-5));
        assert_eq!(doc.lights[0].color, [1.0, 0.8, 0.6]);
        assert!(doc.lights[0].cone.is_none());
        // Turned -90 degrees about X: the spot looks straight down.
        assert!(doc.lights[1].direction.abs_diff_eq(Vec3::NEG_Y, 1e-4));
        let spot = doc.lights[1].local();
        assert_eq!(spot.range_m, 6.0);
        assert!(spot.inner_cos > spot.outer_cos);
        let view = &doc.cameras[0];
        assert_eq!(view.name, "Living room view");
        assert!(view.camera.pos.abs_diff_eq(Vec3::new(0.0, 1.6, 5.0), 1e-5));
        assert!(view.camera.target.abs_diff_eq(Vec3::new(0.0, 1.6, 4.0), 1e-5));
        assert_eq!(view.camera.near, 0.05);
        assert!(view.extras.as_deref().unwrap().contains("viewTime"));
        let moved = view.placed(&glam::Affine3A::from_translation(Vec3::X));
        assert!(moved.camera.pos.abs_diff_eq(Vec3::new(1.0, 1.6, 5.0), 1e-5));
    }

    #[test]
    fn preserves_shading_only_for_opted_in_materials() {
        let mut scene = Scene::default();
        let bytes = br#"{"asset":{"version":"2.0"},"materials":[{},{"extras":{"warpPreserveShading":true}},{"extras":{"warpPreserveShading":false}}]}"#;
        let doc = read_bytes(&mut scene, bytes, Path::new("sample.gltf")).unwrap();
        assert_eq!(doc.preserve_shading, HashSet::from([doc.materials[1]]));

        let invalid = br#"{"asset":{"version":"2.0"},"materials":[{"extras":{"warpPreserveShading":"true"}}]}"#;
        assert!(read_bytes(&mut scene, invalid, Path::new("sample.gltf")).err().unwrap().contains("boolean"));
    }

    #[test]
    fn car_extras_add_a_procedural_car_surface() {
        let mut scene = Scene::default();
        let bytes = br#"{"asset":{"version":"2.0"},"materials":[{},{"pbrMetallicRoughness":{"baseColorFactor":[0.5,0.1,0.1,1],"roughnessFactor":0.3,"metallicFactor":0.6},"extras":{"warpCar":{"finish":"metallic","clearcoat":1,"flake":0.5,"dust":0.2,"axles":[-1.26,1.26,0.33,0.76]}}},{"extras":{"warpCar":{"kind":"chrome"}}}]}"#;
        let doc = read_bytes(&mut scene, bytes, Path::new("sample.gltf")).unwrap();
        assert_eq!(scene.car_materials.len(), 2);
        assert_eq!(render::scene::car_tag(scene.materials[doc.materials[0] as usize].flags), 0);
        assert_eq!(render::scene::car_tag(scene.materials[doc.materials[1] as usize].flags), 1);
        assert_eq!(render::scene::car_tag(scene.materials[doc.materials[2] as usize].flags), 2);
        let paint = scene.car_materials[0];
        assert_eq!(paint.colour, [0.5, 0.1, 0.1, 0.0]);
        assert_eq!(paint.second[3], 1.0);
        assert_eq!(paint.surface, [0.3, 0.6, 1.0, 0.04]);
        assert_eq!(paint.axles, [-1.26, 1.26, 0.33, 0.76]);
        assert_eq!(scene.car_materials[1].colour[3], 3.0);

        for bad in [r#"{"kind":"wood"}"#, r#"{"glitter":1}"#, r#"{"axles":[1,2]}"#] {
            let text = format!(r#"{{"asset":{{"version":"2.0"}},"materials":[{{"extras":{{"warpCar":{bad}}}}}]}}"#);
            assert!(read_bytes(&mut scene, text.as_bytes(), Path::new("sample.gltf")).is_err(), "{bad}");
        }
    }

    #[test]
    fn named_sedan_parts_keep_glass_and_liners_with_the_detached_mesh() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto/assets/cars/sedan.gltf");
        let mut scene = Scene::default();
        let doc = read(&mut scene, &path).unwrap();
        let model = load(&mut scene, &path).unwrap();
        let names = ["frame", "bonnet", "door-lf", "door-rf", "door-lr", "door-rr", "boot"];
        assert_eq!(model.parts.len(), names.len());
        assert_eq!(model.vertex_count, model.vertex_parts.len());
        for (id, name) in names.iter().enumerate() {
            let node = doc.nodes.iter().find(|n| n.name.as_deref() == Some(*name)).unwrap();
            let expected: usize = node.primitives.iter().filter(|p| !p.detached_only).map(|p| p.vertices.len()).sum();
            assert_eq!(model.vertex_parts.iter().filter(|v| **v as usize == id).count(), expected);
            assert!(expected > 0);
            let (_, mesh) = model.parts.iter().find(|(n, _)| n == name).unwrap();
            assert!((mesh.min + mesh.max).length() < 0.0001);
            if id != 0 {
                assert!(node.primitives.iter().any(|p| p.detached_only));
                assert!(mesh.hinge.length() > 0.3);
            }
            if (2..=5).contains(&id) {
                assert!(node.primitives.iter().any(|p| p.material_name.as_deref() == Some("Body_Glass")));
            }
        }
    }

    #[test]
    fn loads_a_gltf_with_external_buffer_and_textures() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/sideways/assets/props/tree_stump_01/tree_stump_01.gltf");
        if !path.exists() { return; }
        let mut scene = Scene::default();
        let m = load(&mut scene, &path).unwrap();
        assert!(m.triangles > 1000, "{}", m.triangles);
        assert!(m.max.y > m.min.y && m.max.y < 5.0, "{:?} {:?}", m.min, m.max);
        assert_eq!(scene.textures.len(), 1);
        assert!(scene.textures[0].normal.is_some(), "normal map attached");
        assert!(scene.materials[m.materials[0] as usize].layer >= 0);
    }
}
