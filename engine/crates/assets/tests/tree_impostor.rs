//! Packaged tree geometry, coverage and an opt-in GPU handoff check.
use assets::{gltf, woodland};
use glam::Vec3;
use image::RgbaImage;
use render::{
    Scene,
    cluster::{ClusterMesh, Part},
    scene::{ALPHA_TEST, BARK_LAYER, THIN_FOLIAGE, TWO_SIDED},
    tree_impostor::{self, Mode},
};
use std::path::Path;

const MASK: u32 = ALPHA_TEST | THIN_FOLIAGE;

#[derive(Default)]
struct Cost {
    triangles: usize,
    texels: usize,
    square_metres: f64,
    overhead_square_metres: f64,
    fan_side_square_metres: f64,
}

// Recover the emitted rectangles in atlas space. Every covered texel must
// have one owner, including the faintest subpixel fringes of a branch.
fn check_meshes(atlas: &RgbaImage, meshes: &[ClusterMesh], strips: bool) -> Cost {
    let (w, h) = atlas.dimensions();
    let mut used = vec![false; (w * h) as usize];
    let mut cost = Cost::default();
    for mesh in meshes {
        let n = mesh.leaf_triangles();
        assert!(if strips {
            (6..=24).contains(&n)
        } else {
            n == 4
        });
        // Four triangles share the four corners and one peak of the top tile.
        assert_eq!(mesh.vertices.len(), n * 2 - if strips { 3 } else { 0 });
        cost.triangles += n;
        let mut faces = [false; 3];
        let mut edges = std::collections::BTreeMap::new();
        for quad in mesh.vertices.chunks_exact(4) {
            let at = |i: usize| {
                let [u, v] = quad[i].uv;
                [(u * w as f32).round() as u32, (v * h as f32).round() as u32]
            };
            let ([l, b], [r, t]) = (at(0), at(2));
            assert_eq!(at(1), [r, b]);
            assert_eq!(at(3), [l, t]);
            assert!(l < r && t < b && r <= w && b <= h);
            let mut covered = false;
            for y in t..b {
                for x in l..r {
                    let slot = &mut used[(y * w + x) as usize];
                    assert!(!*slot, "overlap at {x},{y}");
                    *slot = true;
                    covered |= atlas.get_pixel(x, y)[3] != 0;
                }
            }
            assert!(covered, "empty strip");
            let p = |i: usize| Vec3::from(quad[i].pos);
            let horizontal = p(1) - p(0);
            let vertical = p(3) - p(0);
            let area = horizontal.cross(vertical).length();
            assert!(area.is_finite() && area > 0.);
            assert!(horizontal.y.abs() < 1e-5);
            if vertical.y == 0. {
                assert!(horizontal.cross(vertical).y > 0.);
                let peak = mesh.vertices.last().unwrap();
                assert!(peak.pos[1] >= p(0).y && peak.pos[1].is_finite());
                for i in 0..2 {
                    assert_eq!(peak.uv[i], (quad[0].uv[i] + quad[2].uv[i]) * 0.5);
                }
                // Sum the unsigned projections for both axial eye-level
                // views. Include both slopes even where one hides another.
                for i in 0..4 {
                    let tip = Vec3::from(peak.pos);
                    let projected = (p(i) - tip).cross(p((i + 1) % 4) - tip).abs() * 0.5;
                    cost.fan_side_square_metres += f64::from(projected.x + projected.z);
                    cost.overhead_square_metres += f64::from(projected.y);
                }
                faces[2] = true;
            } else {
                assert!(vertical.y > 0.);
                cost.texels += ((r - l) * (b - t)) as usize;
                // Adjacent bands must keep the same out-of-plane depth
                // where they meet, including asymmetric crowns.
                let axis = usize::from(horizontal.z.abs() > horizontal.x.abs());
                for i in [0, 1, 2, 3] {
                    let row = at(i)[1];
                    let depth = p(i)[2 - 2 * axis];
                    if let Some(other) = edges.insert((axis, row), depth) {
                        assert_eq!(depth, other, "seam on axis {axis} at row {row}");
                    }
                }
                let projected = horizontal.cross(vertical).abs();
                cost.square_metres += f64::from(projected.x + projected.z);
                cost.overhead_square_metres += f64::from(projected.y);
                faces[axis] = true;
            }
        }
        assert_eq!(faces, [true, true, strips]);
    }
    for (i, p) in atlas.pixels().enumerate() {
        assert!(p[3] == 0 || used[i], "clipped alpha at texel {i}");
    }
    cost
}

#[test]
fn strips_preserve_the_phone_tree_atlases_and_save_projected_area() {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/sideways/assets/trees/cards");
    let (mut boxed, mut fitted) = (Cost::default(), Cost::default());
    for name in ["spruce", "pine", "birch", "broadleaf"] {
        let mut scene = Scene::default();
        let trees = woodland::read(&mut scene, &dir.join(format!("{name}-a-low.glb"))).unwrap();
        assert_eq!(trees.len(), woodland::VARIANTS);
        let parts: Vec<Vec<_>> = trees
            .iter()
            .map(|tree| {
                tree.iter()
                    .map(|p| Part {
                        vertices: &p.vertices,
                        indices: &p.indices,
                        material: p.material,
                    })
                    .collect()
            })
            .collect();
        let first = scene.textures.len();
        let rectangles = tree_impostor::bake(&mut scene, &parts, Mode::Rectangles).unwrap();
        let strips = tree_impostor::bake(&mut scene, &parts, Mode::Strips).unwrap();
        assert_eq!(scene.textures.len(), first + 2);
        assert_eq!(rectangles.len(), trees.len());
        assert_eq!(strips.len(), trees.len());
        let atlas = &scene.textures[first].rgba;
        let fitted_atlas = &scene.textures[first + 1].rgba;
        assert_eq!(atlas.dimensions(), fitted_atlas.dimensions());
        // The six forms occupy the first three rows of a 4x4 page.
        // Overhead tiles fit in the spare row, leaving side masks intact.
        let side_bytes = atlas.as_raw().len() * 3 / 4;
        assert!(
            atlas.as_raw()[..side_bytes] == fitted_atlas.as_raw()[..side_bytes],
            "{name} side atlas mismatch"
        );
        let a = check_meshes(atlas, &rectangles, false);
        let b = check_meshes(fitted_atlas, &strips, true);
        assert!(b.overhead_square_metres > 0.);
        // Compare the two side projections separately. The crown
        // projection has its own area and also contributes obliquely.
        assert!(b.texels <= a.texels && b.square_metres <= a.square_metres);
        eprintln!(
            "{name}: {} -> {} triangles, {} -> {} side texels, {:.1} -> {:.1} side m² + {:.1} fan side m², {:.1} overhead m²",
            a.triangles,
            b.triangles,
            a.texels,
            b.texels,
            a.square_metres,
            b.square_metres,
            b.fan_side_square_metres,
            b.overhead_square_metres
        );
        for (total, species) in [(&mut boxed, a), (&mut fitted, b)] {
            total.triangles += species.triangles;
            total.texels += species.texels;
            total.square_metres += species.square_metres;
            total.fan_side_square_metres += species.fan_side_square_metres;
        }
    }
    let projected = fitted.square_metres + fitted.fan_side_square_metres;
    let savings = 1. - projected / boxed.square_metres;
    eprintln!(
        "all forms: {} -> {} triangles, {} -> {} side texels, {:.1} -> {:.1} side m² ({:.1}% saved)",
        boxed.triangles,
        fitted.triangles,
        boxed.texels,
        fitted.texels,
        boxed.square_metres,
        projected,
        100. * savings
    );
    assert!(savings > 0.10, "less than 10% area saved");
}

// Compare triangle geometry, independently of cluster sort and local index maps.
fn cut(scene: &Scene, mesh: usize, far: bool) -> Vec<(u32, [[u32; 3]; 3])> {
    let model = &scene.meshes[mesh];
    let start = model.first_cluster as usize;
    let mut faces = Vec::new();
    for c in &scene.clusters[start..start + model.cluster_count as usize] {
        let visible = if far {
            c.parent_error > 1e30
        } else {
            c.own_error == 0.
        };
        if !visible {
            continue;
        }
        for i in c.first_tri..c.first_tri + c.tri_count {
            let word = scene.tris[i as usize];
            let points = [0, 8, 16].map(|shift| {
                let v = scene.cluster_verts[(c.first_vert + ((word >> shift) & 255u32)) as usize];
                scene.vertices[v as usize].pos.map(f32::to_bits)
            });
            faces.push((c.material, points));
        }
    }
    faces.sort_unstable();
    faces
}

#[test]
fn city_stands_keep_original_near_trees_and_surrounding_props() {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto/assets/plants");
    // The low forest is trees only. Street trees include soil and edging.
    // The standard trail copse also has ground cover and an external buffer.
    for (name, trees, has_props) in [
        ("forest-stand-low.glb", 15, false),
        ("street-tree-low.glb", 1, true),
        ("trail-copse.gltf", 4, true),
        ("shrub-bed.glb", 0, true),
    ] {
        let path = dir.join(name);
        let mut original = Scene::default();
        let source = gltf::load(&mut original, &path).unwrap();
        let mut scene = Scene::default();
        let model = gltf::load_with_tree_lod(&mut scene, &path, Some(Mode::Strips)).unwrap();
        assert_eq!(
            (model.min, model.max),
            (source.min, source.max),
            "{name} changed model bounds"
        );
        let near = cut(&scene, model.mesh, false);
        assert!(
            near == cut(&original, source.mesh, false),
            "{name} changed the source cut"
        );
        let far = cut(&scene, model.mesh, true);
        let source_far = cut(&original, source.mesh, true);
        if trees == 0 {
            assert_eq!(scene.textures.len(), original.textures.len());
            assert!(far == source_far, "{name} unexpectedly received a tree LOD");
            continue;
        }
        let wood = |id: u32| scene.materials[id as usize].layer == BARK_LAYER;
        let foliage = |id: u32| scene.materials[id as usize].flags & MASK == MASK;
        assert!(near.iter().any(|&(m, _)| wood(m)) && near.iter().any(|&(m, _)| foliage(m)));
        assert_eq!(scene.textures.len(), original.textures.len() + 1);
        let props = |faces: &[(u32, [[u32; 3]; 3])]| {
            faces
                .iter()
                .copied()
                .filter(|&(m, _)| !wood(m) && !foliage(m))
                .collect::<Vec<_>>()
        };
        let detail = props(&source_far);
        assert_eq!(
            !detail.is_empty(),
            has_props,
            "{name} missing expected fixture"
        );
        assert!(
            props(&far) == detail,
            "{name} lost ground cover or planter geometry"
        );
        let mut strips = 0;
        for &(material, _) in &far {
            assert!(
                !wood(material),
                "{name} retained wood on top of the strip cut"
            );
            if foliage(material) {
                let m = scene.materials[material as usize];
                assert_eq!(
                    m.layer as usize,
                    original.textures.len(),
                    "{name} retained a source card"
                );
                // Both faces rasterize, keeping synthetic normals upright.
                assert_eq!(m.flags & TWO_SIDED, 0);
                strips += 1;
            }
        }
        assert!(
            (4 * trees..=24 * trees).contains(&strips),
            "{name} invalid terminal count {strips}"
        );
        assert!(far.len() < near.len());
        eprintln!(
            "{name}: {} near -> {} terminal triangles ({} strip triangles, {} prop triangles)",
            near.len(),
            far.len(),
            strips,
            detail.len()
        );
    }
}

#[test]
#[ignore = "GPU fixture, run serially on an idle adapter"]
fn gpu_lit_forward_hands_off_to_tree_strips() {
    use glam::Affine3A;
    use render::{Camera, Gpu, Lighting, Renderer};

    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../games/warp-theft-auto/assets/plants/slope-tree-low.gltf");
    let mut scene = Scene::default();
    scene.graphics.forward_lit = true;
    let model = gltf::load_with_tree_lod(&mut scene, &path, Some(Mode::Strips)).unwrap();
    scene.add_instance(model.mesh, Affine3A::IDENTITY);
    let far = cut(&scene, model.mesh, true);
    assert!((4..=24).contains(&far.len()));
    let terminal = far[0].0;
    assert!(far.iter().all(|(m, _)| *m == terminal));

    // Tint after projection so the cards and strips retain their real masks.
    for m in &mut scene.materials {
        m.tint = [1., 0., 0.];
    }
    scene.materials[terminal as usize].tint = [0., 1., 0.];
    let light = Lighting {
        sun_lux: 0.,
        sky_lux: 0.,
        indirect_fill_lux: 50_000.,
        gi: 0.,
        ..Default::default()
    };
    let gpu = Gpu::new().unwrap();
    let renderer = Renderer::new(&gpu, &scene, &light);
    assert!(renderer.low_tier(), "requires the lit forward tier");
    let target = (model.min + model.max) * 0.5;
    let draw = |distance: f32| {
        let camera = Camera {
            pos: target + Vec3::Z * distance,
            target,
            fov_y: std::f32::consts::FRAC_PI_3,
            near: 0.1,
        };
        let (rgba, stats) = renderer.render(&gpu, &camera, &light, 256, 256);
        let count = |i: usize, j: usize| {
            rgba.chunks_exact(4)
                .filter(|p| p[i] > p[j].max(p[2]).saturating_add(12))
                .count()
        };
        (stats.triangles as usize, count(0, 1), count(1, 0))
    };

    // About 130 and 18 pixels tall, comfortably either side of the handoff.
    let height = model.max.y - model.min.y;
    let near = draw(height * 1.7);
    let distant = draw(height * 12.);
    eprintln!("lit tree (triangles, red, green) near={near:?} far={distant:?}");
    assert!(near.0 > distant.0 && near.1 > 40 && near.1 > 4 * near.2);
    assert_eq!(distant.0, far.len());
    assert!(distant.2 > 8 && distant.2 > 4 * distant.1);
}
