//! Final LOD for baked woodland, independent of voxel or compute support.
//! Orthogonal views share a root and a masked atlas. Fit each view
//! independently. A band keeps the UV mapping of its part of the full rectangle.
use crate::{
    Scene,
    cluster::{ClusterMesh, Part, Vertex},
    scene::{ALPHA_TEST, BARK_LAYER, Material, THIN_FOLIAGE},
    vegetation_quality::{self, Tier},
};
use glam::Vec3;
use image::RgbaImage;

mod bands;
mod project;

// Tree strips use mesh UVs. Reserve the unused material repeat scale
// for the angular coverage test, distinct from the -1 leaf motion map.
pub(crate) const STRIP_SCALE: f32 = -2.;
const NAME: &str = "warp:tree-impostor/";
const MASK: u32 = THIN_FOLIAGE | ALPHA_TEST;
// Keep at most 24 triangles per tree, including the four crown triangles.
const SIDE_BANDS: usize = 5;

/// The ordinary two-pixel cut changes over at roughly 48 pixels of tree
/// height. Forward lighting uses a one-pixel error, i.e. about 24 pixels.
const ERROR: f32 = 1.0 / 24.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Mode {
    /// Control case for measuring the triangles versus fill trade-off.
    Rectangles,
    Strips,
}

impl Mode {
    /// Pick once while loading. An explicit setting wins over the device
    /// preset. Changing a live viewport never rebuilds an atlas.
    pub fn selected(light: bool) -> Option<Self> {
        match crate::switches::TREE_IMPOSTORS.get().as_deref() {
            Some("1" | "strips") => Some(Self::Strips),
            Some("rectangles") => Some(Self::Rectangles),
            None | Some("auto") => {
                let tier = vegetation_quality::current().or_else(|| {
                    crate::switches::VEGETATION_QUALITY
                        .get()
                        .and_then(|v| Tier::parse(&v))
                });
                (light || tier == Some(Tier::Low)).then_some(Self::Strips)
            }
            Some(_) => None,
        }
    }
}

pub(crate) fn is_material(scene: &Scene, material: u32) -> bool {
    scene
        .materials
        .get(material as usize)
        .filter(|m| m.flags & MASK == MASK)
        .and_then(|m| scene.textures.get(m.layer as usize))
        .is_some_and(|t| t.name.starts_with(NAME))
}

/// Only complete woodland nodes can become impostors. Keep
/// planters, ground cover, etc. in the original mesh at every distance.
pub fn is_tree(scene: &Scene, parts: &[Part<'_>]) -> bool {
    let (mut bark, mut leaves) = (false, false);
    for part in parts {
        let Some(m) = scene.materials.get(part.material as usize) else {
            return false;
        };
        if m.layer == BARK_LAYER {
            bark = true;
        } else if m.flags & MASK == MASK && scene.textures.get(m.layer as usize).is_some() {
            leaves = true;
        } else {
            return false;
        }
    }
    bark && leaves
}

fn bounds(scene: &Scene, parts: &[Part<'_>]) -> Option<(Vec3, Vec3, Vec3)> {
    if !is_tree(scene, parts) {
        return None;
    }
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    let mut foot = f32::INFINITY;
    for p in parts {
        if p.indices.len() % 3 != 0 || p.indices.iter().any(|&i| i as usize >= p.vertices.len()) {
            return None;
        }
        let wood = scene.materials[p.material as usize].layer == BARK_LAYER;
        for v in p.vertices {
            let pos = Vec3::from(v.pos);
            if !pos.is_finite() || v.uv.iter().any(|t| !t.is_finite()) {
                return None;
            }
            if wood {
                foot = foot.min(pos.y);
            }
            lo = lo.min(pos);
            hi = hi.max(pos);
        }
    }
    let size = hi - lo;
    if !size.is_finite() || size.min_element() <= 1e-4 {
        return None;
    }
    // Ground rings stay flat even in translated and yawed stands.
    let mut root = Vec3::ZERO;
    let mut count = 0;
    for p in parts
        .iter()
        .filter(|p| scene.materials[p.material as usize].layer == BARK_LAYER)
    {
        for v in p
            .vertices
            .iter()
            .filter(|v| v.pos[1] <= foot + size.y * 1e-4)
        {
            root += Vec3::from(v.pos);
            count += 1;
        }
    }
    if count == 0 {
        return None;
    }
    Some((lo, hi, root / count as f32))
}

/// Side views keep the original atlas cells. Pack top views into spare
/// cells, using four per cell when necessary (e.g. six forms in a 4x4
/// atlas). Only fully packed stands need to reduce the cell size.
struct Layout {
    width: u32,
    grid: u32,
    sides: u32,
}

impl Layout {
    fn new(trees: u32, mode: Mode) -> Self {
        let sides = 2 * trees;
        let width = if sides <= 4 { 256 } else { 512 };
        let grid = ((sides - 1).isqrt() + 1).next_power_of_two();
        let cells = sides
            + if mode == Mode::Strips {
                trees.div_ceil(4)
            } else {
                0
            };
        Self {
            width,
            grid: grid.max((cells - 1).isqrt() + 1),
            sides,
        }
    }

    /// Top-left pixel and interior extent, excluding the gutter.
    fn tile(&self, face: u32) -> [u32; 3] {
        let (slot, part, split) =
            if face >= self.sides && self.sides * 3 / 2 > self.grid * self.grid {
                let top = face - self.sides;
                (self.sides + top / 4, top % 4, 2)
            } else {
                (face, 0, 1)
            };
        let stride = self.width / self.grid;
        let edge = stride / split;
        let gutter = edge / 16;
        [
            slot % self.grid * stride + part % split * edge + gutter,
            slot / self.grid * stride + part / split * edge + gutter,
            edge - 2 * gutter,
        ]
    }
}

/// The same side and overhead masks used by the strips, for projecting
/// the stand onto distant terrain. Each mask has a UV origin and extent.
#[derive(Clone, Copy)]
pub struct CrownProjection {
    pub(crate) side: [f32; 3],
    pub(crate) top: [f32; 3],
    pub(crate) layer: i32,
    pub(crate) size: Vec3,
    pub(crate) centre: Vec3,
}

pub fn crown_projection(
    scene: &Scene,
    parts: &[Part<'_>],
    strips: &ClusterMesh,
    form: usize,
    count: usize,
) -> Option<CrownProjection> {
    if form >= count || count > 32 { return None; }
    let (lo, hi, root) = bounds(scene, parts)?;
    let material = strips.clusters.first()?.material;
    if !is_material(scene, material) { return None; }
    let m = scene.materials[material as usize];
    if m.scale != STRIP_SCALE { return None; }
    let layout = Layout::new(count as u32, Mode::Strips);
    let uv = |slot| layout.tile(slot).map(|p| p as f32 / layout.width as f32);
    Some(CrownProjection {
        side: uv(2 * form as u32),
        top: uv(layout.sides + form as u32),
        layer: m.layer,
        size: hi - lo,
        centre: (hi + lo) * 0.5 - root,
    })
}

/// What the painted far forest needs of a baked tree: its masks, and the
/// means its unresolved crowns shade with. The voxel forest measures the
/// same numbers from a plant's proxy (`ForestStyle::measured`).
#[derive(Clone, Copy)]
pub struct Canopy {
    pub mask: CrownProjection,
    /// Mean linear albedo of the crown seen from above.
    pub colour: Vec3,
    /// Crown area seen from above (m2).
    pub area: f32,
    pub height: f32,
}

/// [`crown_projection`] with the colour and cover of its top view, read from
/// the strips' own atlas so near and far trees cannot drift apart.
pub fn canopy(scene: &Scene, parts: &[Part<'_>], strips: &ClusterMesh, form: usize, count: usize) -> Option<Canopy> {
    let mask = crown_projection(scene, parts, strips, form, count)?;
    let atlas = &scene.textures.get(mask.layer as usize)?.rgba;
    let [x, y, side] = mask.top.map(|v| (v * atlas.width() as f32).round() as u32);
    let (mut colour, mut cover) = (Vec3::ZERO, 0.0);
    for p in (0..side * side).map(|i| atlas.get_pixel(x + i % side, y + i / side).0) {
        let a = f32::from(p[3]) / 255.0;
        colour += a * Vec3::from_array(std::array::from_fn(|k| crate::cutout_mips::linear(p[k])));
        cover += a;
    }
    if cover <= 0.0 { return None; }
    Some(Canopy { mask, colour: colour / cover, area: cover / (side * side) as f32 * mask.size.x * mask.size.z, height: mask.size.y })
}

/// Produce one terminal mesh per tree with a shared albedo layer. Both
/// side projections must succeed before publishing the layer and material.
/// One page covers up to 32 individual trees, including mixed stands.
pub fn bake(scene: &mut Scene, trees: &[Vec<Part<'_>>], mode: Mode) -> Option<Vec<ClusterMesh>> {
    if trees.is_empty() || trees.len() > 32 {
        return None;
    }
    use crate::precook::{step, step_picture, step_pod};
    let sizes: Vec<_> = trees.iter().flatten().map(|p| (p.vertices.len(), p.indices.len())).collect();
    // Made ahead, or here at the first step that asks.
    let mut drawn = None;
    let mut draw = || drawn.get_or_insert_with(|| draw_trees(scene, trees, mode)).clone();
    let meshes: Vec<(usize, Vec<u32>, [f32; 4])> = step(&format!("tree cards {sizes:?}"), || draw().map(|(_, m)| m.into_iter().map(|(v, i, s)| (v.len(), i, s)).collect()))?;
    let vertices = step_pod::<Vertex>("tree card corners", || draw().map(|(_, m)| m.into_iter().flat_map(|(v, ..)| v).collect()).unwrap_or_default());
    let atlas = step_picture("tree pictures", || draw().map(|(a, _)| a).ok_or_else(String::new)).ok()?;
    let material = scene.materials.len() as u32;
    let mut at = 0;
    let out = meshes.into_iter().map(|(count, indices, sphere)| {
        at += count;
        ClusterMesh::build_fixed(&[Part { vertices: &vertices[at - count..at], indices: &indices, material }], sphere)
    }).collect();
    let layer = scene.add_image(&format!("{NAME}{}", scene.textures.len()), atlas);
    scene.add_material(Material {
        tint: [1.; 3],
        layer,
        roughness: 0.95,
        // Both faces rasterize. The normals describe the whole crown,
        // so turning them towards the eye with TWO_SIDED would invert
        // the light across a curved line inside a single projection.
        flags: MASK,
        scale: if mode == Mode::Strips {
            STRIP_SCALE
        } else {
            1.
        },
        metal: 0.,
    });
    Some(out)
}

/// Each tree's cards: vertices, indices and bounding sphere.
type Cards = (Vec<Vertex>, Vec<u32>, [f32; 4]);

fn draw_trees(scene: &Scene, trees: &[Vec<Part<'_>>], mode: Mode) -> Option<(RgbaImage, Vec<Cards>)> {
    let layout = Layout::new(trees.len() as u32, mode);
    let width = layout.width;
    let mut atlas = RgbaImage::new(width, width);
    let mut out = Vec::new();
    for (tree, parts) in trees.iter().enumerate() {
        let (lo, hi, root) = bounds(scene, parts)?;
        let center = (hi + lo) * 0.5;
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let draw = |right: Vec3, up: Vec3, tile: [u32; 3]| {
            project::project(
                scene,
                parts,
                right,
                up,
                [lo.dot(right), lo.dot(up), hi.dot(right), hi.dot(up)],
                tile[2],
            )
        };
        let faces = [Vec3::X, Vec3::Z];
        let slots = [0, 1].map(|i| layout.tile(2 * tree as u32 + i));
        let sides = [0, 1].map(|i| draw(faces[i], Vec3::Y, slots[i]));
        let crown = if mode == Mode::Strips {
            let tile = layout.tile(layout.sides + tree as u32);
            let mut view = draw(Vec3::Z, Vec3::X, tile);
            project::fit_crown(&sides, &mut view).map(|[height, peak]| {
                let origin = Vec3::Y * (hi.y - height * (hi.y - lo.y));
                (
                    view,
                    Vec3::Z,
                    Vec3::X,
                    origin,
                    tile,
                    1,
                    Some(hi.y - peak * (hi.y - lo.y)),
                )
            })
        } else {
            None
        };
        let budget = if mode == Mode::Rectangles {
            1
        } else {
            SIDE_BANDS
        };
        // The X view supplies depth for the Z view and vice versa.
        // Shift both ends of a row together, including at atlas seams.
        let offsets = [1, 0].map(|i| {
            if mode != Mode::Strips {
                return Vec::new();
            }
            let axis = faces[i];
            project::profile(&sides[i], lo.dot(axis), hi.dot(axis), root.dot(axis))
                .into_iter()
                .map(|s| axis * s)
                .collect()
        });
        let vertical = sides
            .into_iter()
            .enumerate()
            .map(|(i, view)| (view, faces[i], Vec3::Y, root, slots[i], budget, None));
        for (face, (mut view, right, up, anchor, [x0, y0, size], limit, peak)) in
            vertical.chain(crown).enumerate()
        {
            let left = lo.dot(right);
            let span = (hi - lo).dot(right);
            let height = (hi - lo).dot(up);
            let bands = bands::fit(&view, limit);
            if bands.is_empty() {
                // A source with entirely vertical leaves can have no
                // overhead samples. It still has two valid side views.
                if up != Vec3::Y {
                    continue;
                }
                return None;
            }
            crate::cutout_mips::pad_chart_colour(&mut view);
            image::imageops::replace(&mut atlas, &view, i64::from(x0), i64::from(y0));
            for [l, t, r, b] in bands {
                let first = vertices.len() as u32;
                for (u, v) in [(l, b), (r, b), (r, t), (l, t)] {
                    let x = left + span * (u as f32 / size as f32);
                    let y = hi.dot(up) - height * (v as f32 / size as f32);
                    let mut pos =
                        anchor + right * (x - anchor.dot(right)) + up * (y - anchor.dot(up));
                    if up == Vec3::Y && mode == Mode::Strips {
                        pos += offsets[face][v as usize];
                    }
                    // Vary the normal smoothly across the entire crown, not
                    // each rectangle. Keep the interpolation affine at seams.
                    let mut normal = Vec3::Y + right * ((x - center.dot(right)) / span * 1.4);
                    if up != Vec3::Y {
                        normal += up * ((y - center.dot(up)) / height * 1.4);
                    }
                    vertices.push(Vertex {
                        pos: pos.to_array(),
                        normal: normal.to_array(),
                        uv: [
                            (x0 + u) as f32 / width as f32,
                            (y0 + v) as f32 / width as f32,
                        ],
                    });
                }
                if let Some(peak) = peak {
                    // Lift the middle of the overhead projection toward
                    // the tip. A flat slice halfway down catches the
                    // shadow of both crossing sides as a visible X.
                    let [a, b] = [first, first + 2].map(|i| vertices[i as usize]);
                    let midpoint = |x: f32, y: f32| 0.5 * (x + y);
                    let mut pos = std::array::from_fn(|i| midpoint(a.pos[i], b.pos[i]));
                    pos[1] = peak;
                    vertices.push(Vertex {
                        pos,
                        normal: std::array::from_fn(|i| midpoint(a.normal[i], b.normal[i])),
                        uv: std::array::from_fn(|i| midpoint(a.uv[i], b.uv[i])),
                    });
                    for i in 0..4 {
                        indices.extend([first + i, first + (i + 1) % 4, first + 4]);
                    }
                } else {
                    indices.extend([0, 1, 2, 0, 2, 3].map(|i| i + first));
                }
            }
        }
        let sphere = center.extend((hi - center).length()).to_array();
        out.push((vertices, indices, sphere));
    }
    Some((atlas, out))
}

/// Append the terminal cut after any existing levels. The interval above
/// the handoff belongs to the impostor, including when a source simplifier
/// happened to produce coarser levels. Unrelated parts keep their own cuts.
pub fn attach(
    mut mesh: ClusterMesh,
    far: &[ClusterMesh],
    replace: impl Fn(u32) -> bool,
) -> ClusterMesh {
    let mut height = 0.0f32;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for tree in far {
        let base = vertices.len() as u32;
        let mut bottom = f32::INFINITY;
        let mut top = f32::NEG_INFINITY;
        for v in &tree.vertices {
            bottom = bottom.min(v.pos[1]);
            top = top.max(v.pos[1]);
            vertices.push(*v);
        }
        height = height.max(top - bottom);
        for c in &tree.clusters {
            for i in c.first_tri..c.first_tri + c.tri_count {
                let tri = tree.tris[i as usize];
                for shift in [0, 8, 16] {
                    let local = (tri >> shift) & 255;
                    indices.push(base + tree.cluster_verts[(c.first_vert + local) as usize]);
                }
            }
        }
    }
    if height <= 0. || indices.is_empty() {
        return mesh;
    }
    let error = height * ERROR;
    let mut keep = Vec::new();
    mesh.clusters.retain(|c| {
        if replace(c.material) {
            return c.own_error < error;
        }
        keep.push(*c);
        false
    });
    let parts = [Part {
        vertices: &vertices,
        indices: &indices,
        material: far[0].clusters[0].material,
    }];
    // with_coarse recomputes one conservative sphere for both levels.
    let mut result = mesh.with_coarse(
        ClusterMesh::build_fixed(&parts, crate::cluster::bounding_sphere(&vertices)),
        error,
    );
    result.clusters.extend(keep);
    result.sort_coarse_first();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{primitives, scene::TWO_SIDED};
    use bytemuck::Zeroable;

    #[test]
    #[ignore = "serial GPU fixture; requires an idle adapter"]
    fn native_leaf_mask_matches_a_full_pixel_footprint_without_taa() {
        use crate::{Camera, Gpu, Lighting, Renderer, ViewRect};
        use glam::{Affine3A, Quat};

        // Same dithered spray on both halves of the viewport, sampled at
        // identical subpixel positions. A plain cutout is the reference
        // for full gradients. Compare visibility before reconstruction.
        let gpu = Gpu::new().unwrap();
        let mut scene = Scene::default();
        scene.spatial_vegetation_aa = true;
        let image = RgbaImage::from_fn(256, 256, |x, y| {
            let rank = crate::forest_field::hash(x as i32, y as i32, 0, 42);
            let alpha = if rank < 0.5 { 255 } else { 0 };
            image::Rgba([38, 120, 64, alpha])
        });
        let layer = scene.add_image("dithered leaves", image);
        for (x, flags) in [(-2., ALPHA_TEST), (2., MASK)] {
            let material = scene.add_material(Material {
                tint: [1.; 3],
                layer,
                roughness: 1.,
                flags,
                scale: 1.,
                metal: 0.,
            });
            let mesh = scene.add_mesh(&primitives::quad(material).mesh());
            scene.add_instance(
                mesh,
                Affine3A::from_scale_rotation_translation(
                    Vec3::splat(3.),
                    Quat::IDENTITY,
                    Vec3::X * x,
                ),
            );
        }
        let cam = Camera {
            pos: 2. * Vec3::Z,
            target: Vec3::ZERO,
            fov_y: std::f32::consts::FRAC_PI_2,
            near: 0.05,
        };
        let views = [ViewRect {
            cam,
            x: 0,
            y: 0,
            w: 128,
            h: 64,
        }];
        let mut light = Lighting {
            taa: 0.,
            alpha_cut: 0.5,
            gi: 0.,
            shadow_strength: 0.,
            ..Default::default()
        };
        let renderer = Renderer::new(&gpu, &scene, &light);
        let masks = |light: &Lighting| {
            let (_, stats) = renderer
                .capture_visibility(&gpu, &views, light, 128, 64)
                .unwrap();
            let mut halves = [Vec::new(), Vec::new()];
            for (i, id) in stats.visibility[0].ids.chunks_exact(4).enumerate() {
                halves[(i % 128) / 64].push(id != [255; 4]);
            }
            halves
        };
        let changes = |a: &[bool], b: &[bool]| a.iter().zip(b).filter(|(x, y)| x != y).count();
        let [reference, native] = masks(&light);
        let covered = reference.iter().filter(|&&hit| hit).count();
        assert!(
            (200..2100).contains(&covered),
            "reference coverage {covered}"
        );
        assert!(
            changes(&reference, &native) < 8,
            "leaf footprint differs from full gradients"
        );

        // Two temporal phases move both masks by exactly the same fraction
        // of a pixel. The finer temporal mask should flip more samples.
        light.taa = 1.;
        let [full_a, sharp_a] = masks(&light);
        let [full_b, sharp_b] = masks(&light);
        let full = changes(&full_a, &full_b);
        let sharp = changes(&sharp_a, &sharp_b);
        assert!(
            full > 0 && full < sharp,
            "visibility flips: full {full}, sharp {sharp}"
        );
    }

    #[test]
    fn all_stands_fit_three_masks_in_the_original_page_budget() {
        for trees in 1..=32 {
            let layout = Layout::new(trees, Mode::Strips);
            assert_eq!(layout.width, Layout::new(trees, Mode::Rectangles).width);
            for i in 0..3 * trees {
                let [x, y, edge] = layout.tile(i);
                assert!(x > 0 && y > 0 && edge > 0);
                assert!(x + edge < layout.width && y + edge < layout.width);
                for j in 0..i {
                    let [u, v, size] = layout.tile(j);
                    assert!(x + edge < u || u + size < x || y + edge < v || v + size < y);
                }
            }
        }
    }

    #[test]
    fn only_linked_strips_follow_the_terrain_band() {
        use crate::procedural_terrain::{StripHandover, far_forest_handover};
        let mut scene = Scene::default();
        let ground = scene.add_material(Material::zeroed());
        let layer = scene.add_image(NAME, RgbaImage::new(1, 1));
        let strip = scene.add_material(Material {
            layer,
            flags: MASK,
            scale: STRIP_SCALE,
            ..Material::zeroed()
        }) as usize;
        let rect = scene.add_material(Material {
            scale: 1.,
            ..scene.materials[strip]
        }) as usize;
        let link = StripHandover::new(&mut scene, ground);
        far_forest_handover(&mut scene, ground, [1., 2.], 682., 1100., 0.62, &Default::default());
        link.enable(&mut scene, true);
        let at = link.move_to(&mut scene, [3., -4.]).unwrap();
        assert_eq!(scene.materials[strip].scale, -(at as f32));
        assert_eq!(scene.materials[rect].scale, 1.);
        assert_eq!(scene.materials[at].tint, [682., 0.62, 3.]);
        assert_eq!(scene.materials[at].roughness, -4.);
        assert_eq!(scene.materials[at].scale, 1100.);
        assert_eq!(link.move_to(&mut scene, [3., -4.]), None);
        link.enable(&mut scene, false);
        assert_eq!(scene.materials[strip].scale, STRIP_SCALE);
    }

    #[test]
    fn crown_normals_stay_upright_across_the_view_tangent() {
        let mut scene = Scene::default();
        let layer = scene.add_image("leaves", RgbaImage::from_pixel(2, 2, image::Rgba([255; 4])));
        let leaves = scene.add_material(Material {
            layer,
            flags: MASK | TWO_SIDED,
            ..Material::zeroed()
        });
        let wood = scene.add_material(Material {
            layer: BARK_LAYER,
            ..Material::zeroed()
        });
        let trunk = primitives::cylinder(wood, 0.06, 0.08, 6);
        let mut crown = primitives::cube(leaves);
        for v in &mut crown.vertices {
            v.pos[1] += 0.7;
        }
        let trees = [vec![trunk.part(), crown.part()]];
        for mode in [Mode::Rectangles, Mode::Strips] {
            let meshes = bake(&mut scene, &trees, mode).unwrap();
            let mesh = &meshes[0];
            let projection = crown_projection(&scene, &trees[0], mesh, 0, 1);
            assert_eq!(projection.is_some(), mode == Mode::Strips);
            if let Some(p) = projection {
                assert!(p.size.min_element() > 0. && p.centre.is_finite());
                let page = &scene.textures[p.layer as usize].rgba;
                for [x, y, width] in [p.side, p.top] {
                    let px = ((x + width * 0.5) * page.width() as f32) as u32;
                    let py = ((y + width * 0.5) * page.height() as f32) as u32;
                    assert!(page.get_pixel(px, py).0[3] > 0);
                }
                let ground = scene.add_material(Material::zeroed());
                let forms = [p; 24];
                crate::procedural_terrain::forest_projections(&mut scene, ground, &forms);
                let count = scene.materials.len();
                crate::procedural_terrain::forest_projections(&mut scene, ground, &forms);
                assert_eq!(scene.materials.len(), count);
                assert_eq!(scene.materials[count - 2].tint, p.side);
                assert_eq!(scene.materials[count - 1].tint, p.top);
            }
            let top: Vec<_> = mesh
                .vertices
                .chunks_exact(4)
                .filter(|quad| quad[3].pos[1] == quad[0].pos[1])
                .collect();
            assert_eq!(!top.is_empty(), mode == Mode::Strips);
            for plane in top {
                assert!((plane[0].pos[1] - (1.2 - 1. / 3.)).abs() < 0.06);
            }
            if mode == Mode::Strips {
                let peak = mesh.vertices.last().unwrap().pos;
                assert!((peak[1] - 1.15).abs() < 0.06);
            }
            // At eye level the two edges of the crown straddle dot(n, v) = 0.
            // A viewer-facing material would turn one side upside down.
            for ray in [Vec3::new(0.4, 0., 1.), Vec3::new(0.4, 0., -1.)] {
                let facing = |v: &Vertex| Vec3::from(v.normal).dot(ray);
                let crosses = |band: &[Vertex]| facing(&band[0]) * facing(&band[1]) < 0.;
                assert!(mesh.vertices.chunks_exact(4).any(crosses));
            }
            assert!(mesh.vertices.iter().all(|v| v.normal[1] > 0.));
            for cluster in &mesh.clusters {
                let mat = scene.materials[cluster.material as usize];
                assert_eq!(mat.flags & (MASK | TWO_SIDED), MASK);
                assert_eq!(mat.scale == STRIP_SCALE, mode == Mode::Strips);
            }
        }
        assert_ne!(scene.materials[leaves as usize].flags & TWO_SIDED, 0);
    }
}
