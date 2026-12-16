//! Final LOD for baked woodland, independent of voxel or compute support.
//! Two orthographic views share a root and a masked atlas. Fit each view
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

const NAME: &str = "warp:tree-impostor/";
const MASK: u32 = THIN_FOLIAGE | ALPHA_TEST;
const BANDS: usize = 6;
/// The ordinary two-pixel cut changes over at roughly 48 pixels of tree
/// height. Forward lighting uses a one-pixel error, i.e. about 24 pixels.
const ERROR: f32 = 1.0 / 24.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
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

/// Only complete woodland nodes can become a pair of views. Keep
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

/// Produce one terminal mesh per tree with a shared albedo layer. All
/// projections must succeed before publishing the layer and material.
/// One page covers up to 32 individual trees, including mixed stands.
pub fn bake(scene: &mut Scene, trees: &[Vec<Part<'_>>], mode: Mode) -> Option<Vec<ClusterMesh>> {
    if trees.is_empty() || trees.len() > 32 {
        return None;
    }
    let grid = (2 * trees.len() as u32).isqrt().next_power_of_two();
    let grid = if grid * grid < trees.len() as u32 * 2 {
        grid * 2
    } else {
        grid
    };
    let stride = (512 / grid).min(128);
    let gutter = stride / 16;
    let size = stride - 2 * gutter;
    let width = grid * stride;
    let mut atlas = RgbaImage::new(width, width);
    let mut out = Vec::new();
    let material = scene.materials.len() as u32;
    for (tree, parts) in trees.iter().enumerate() {
        let (lo, hi, root) = bounds(scene, parts)?;
        let center = (hi + lo) * 0.5;
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for (face, right) in [Vec3::X, Vec3::Z].into_iter().enumerate() {
            let at = (tree * 2 + face) as u32;
            let (x0, y0) = (at % grid * stride + gutter, at / grid * stride + gutter);
            let left = lo.dot(right);
            let span = (hi - lo).dot(right);
            let mut view =
                project::project(scene, parts, right, [left, lo.y, hi.dot(right), hi.y], size);
            let bands = bands::fit(&view, if mode == Mode::Rectangles { 1 } else { BANDS });
            if bands.is_empty() {
                return None;
            }
            crate::cutout_mips::pad_chart_colour(&mut view);
            image::imageops::replace(&mut atlas, &view, i64::from(x0), i64::from(y0));
            for [l, t, r, b] in bands {
                let first = vertices.len() as u32;
                for (u, v) in [(l, b), (r, b), (r, t), (l, t)] {
                    let x = left + span * (u as f32 / size as f32);
                    let y = hi.y - (hi.y - lo.y) * (v as f32 / size as f32);
                    let pos = root + right * (x - root.dot(right)) + Vec3::Y * (y - root.y);
                    // Vary the normal smoothly across the entire crown, not
                    // each rectangle. Keep the interpolation affine at seams.
                    let normal = Vec3::Y + right * ((x - center.dot(right)) / span * 1.4);
                    vertices.push(Vertex {
                        pos: pos.to_array(),
                        normal: normal.to_array(),
                        uv: [
                            (x0 + u) as f32 / width as f32,
                            (y0 + v) as f32 / width as f32,
                        ],
                    });
                }
                indices.extend([0, 1, 2, 0, 2, 3].map(|i| i + first));
            }
        }
        let sphere = center.extend((hi - center).length()).to_array();
        out.push(ClusterMesh::build_fixed(
            &[Part {
                vertices: &vertices,
                indices: &indices,
                material,
            }],
            sphere,
        ));
    }
    let layer = scene.add_image(&format!("{NAME}{}", scene.textures.len()), atlas);
    scene.add_material(Material {
        tint: [1.; 3],
        layer,
        roughness: 0.95,
        // Both faces rasterize. The normals describe the whole crown,
        // so turning them towards the eye with TWO_SIDED would invert
        // the light across a curved line inside a single projection.
        flags: MASK,
        scale: 1.,
        metal: 0.,
    });
    Some(out)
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
            // At eye level the two edges of the crown straddle dot(n, v) = 0.
            // A viewer-facing material would turn one side upside down.
            for ray in [Vec3::new(0.4, 0., 1.), Vec3::new(0.4, 0., -1.)] {
                let facing = |v: &Vertex| Vec3::from(v.normal).dot(ray);
                let crosses = |band: &[Vertex]| facing(&band[0]) * facing(&band[1]) < 0.;
                assert!(mesh.vertices.chunks_exact(4).any(crosses));
            }
            assert!(mesh.vertices.iter().all(|v| v.normal[1] > 0.));
            for cluster in &mesh.clusters {
                let flags = scene.materials[cluster.material as usize].flags;
                assert_eq!(flags & (MASK | TWO_SIDED), MASK);
            }
        }
        assert_ne!(scene.materials[leaves as usize].flags & TWO_SIDED, 0);
    }
}
