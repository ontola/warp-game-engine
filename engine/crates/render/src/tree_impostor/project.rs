//! Two orthographic colour views for the distant tree mesh. Use the actual
//! masked geometry so a gap between sprays can expose another spray or wood.
use crate::{Scene, cluster::Part, scene::ALPHA_TEST};
use glam::{Vec2, Vec3};
use image::{Rgba, RgbaImage};

const SS: u32 = 2;

fn srgb(linear: f32) -> u8 {
    let v = linear.clamp(0., 1.);
    let s = if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1. / 2.4) - 0.055
    };
    (s * 255.).round() as u8
}

/// Bounds are [left, bottom, right, top] in metres. The viewer sits on
/// right × up, so larger depth wins. Image row zero is the top of the tree.
pub(super) fn project(
    scene: &Scene,
    parts: &[Part<'_>],
    right: Vec3,
    [left, bottom, right_edge, top]: [f32; 4],
    size: u32,
) -> RgbaImage {
    if size == 0 || right_edge <= left || top <= bottom {
        return RgbaImage::new(size, size);
    }
    let side = size * SS;
    let scale = Vec2::new(right_edge - left, top - bottom).recip() * side as f32;
    let front = right.cross(Vec3::Y);
    let mut samples = vec![(f32::NEG_INFINITY, Vec3::ZERO); side as usize * side as usize];
    let linear: [f32; 256] = std::array::from_fn(|i| {
        let v = i as f32 / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });

    for part in parts {
        let mat = scene.materials[part.material as usize];
        let tint = Vec3::from(mat.tint);
        let texture = scene
            .textures
            .get(mat.layer as usize)
            .map(|t| &t.rgba)
            .filter(|t| t.width() > 0 && t.height() > 0);
        let extent = texture.map_or(Vec2::ONE, |t| {
            Vec2::new(t.width() as f32, t.height() as f32)
        });
        let vertices: Vec<_> = part
            .vertices
            .iter()
            .map(|v| {
                let p = Vec3::from(v.pos);
                let xy = Vec2::new(p.dot(right) - left, top - p.y) * scale;
                (xy, p.dot(front), Vec2::from(v.uv) * extent)
            })
            .collect();

        for face in part.indices.chunks_exact(3) {
            let [(a, za, ua), (b, zb, ub), (c, zc, uc)] =
                [0, 1, 2].map(|i| vertices[face[i] as usize]);
            let (ab, ac) = (b - a, c - a);
            let area = ab.perp_dot(ac);
            if area.abs() < 1e-8 {
                continue;
            }
            let inv = area.recip();
            let lo = a.min(b).min(c).max(Vec2::ZERO).floor().as_uvec2();
            let hi = a
                .max(b)
                .max(c)
                .min(Vec2::splat(side as f32))
                .ceil()
                .as_uvec2();
            for y in lo.y..hi.y {
                for x in lo.x..hi.x {
                    let d = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - a;
                    let u = d.perp_dot(ac) * inv;
                    let v = ab.perp_dot(d) * inv;
                    if u < 0. || v < 0. || u + v > 1. {
                        continue;
                    }
                    let z = za + u * (zb - za) + v * (zc - za);
                    let hit = &mut samples[(y * side + x) as usize];
                    if z <= hit.0 {
                        continue;
                    }
                    let mut rgb = tint;
                    if let Some(texture) = texture {
                        // Woodland dithers blade coverage into the source
                        // alpha mask. Test a point in that mask per subsample
                        // before resolving coverage in the destination tile.
                        let uv = (ua + u * (ub - ua) + v * (uc - ua)).as_uvec2();
                        let [r, g, b, a] = texture
                            .get_pixel(
                                uv.x.min(texture.width() - 1),
                                uv.y.min(texture.height() - 1),
                            )
                            .0;
                        if mat.flags & ALPHA_TEST != 0 && a < 128 {
                            continue;
                        }
                        rgb *=
                            Vec3::new(linear[r as usize], linear[g as usize], linear[b as usize]);
                    }
                    *hit = (z, rgb);
                }
            }
        }
    }

    // Average only covered colours in linear light. The output is straight
    // sRGB and coverage, suitable for the existing cutout mip chain.
    RgbaImage::from_fn(size, size, |x, y| {
        let mut sum = Vec3::ZERO;
        let mut covered = 0;
        for dy in 0..SS {
            for dx in 0..SS {
                let (z, rgb) = samples[((y * SS + dy) * side + x * SS + dx) as usize];
                if z.is_finite() {
                    sum += rgb;
                    covered += 1;
                }
            }
        }
        if covered == 0 {
            return Rgba([0; 4]);
        }
        let [r, g, b] = (sum / covered as f32).to_array().map(srgb);
        Rgba([r, g, b, ((covered * 255 + SS * SS / 2) / (SS * SS)) as u8])
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        cluster::Vertex,
        scene::{BARK_LAYER, Material},
    };
    use bytemuck::Zeroable;

    fn quad(right: Vec3, depth: f32) -> [Vertex; 4] {
        [[0., 0.], [1., 0.], [1., 1.], [0., 1.]].map(|[x, y]| Vertex {
            pos: (right * x + Vec3::Y * y + right.cross(Vec3::Y) * depth).to_array(),
            uv: [x, 1. - y],
            ..Vertex::zeroed()
        })
    }

    #[test]
    fn projected_mask_respects_depth_tint_and_fractional_coverage() {
        let mut scene = Scene::default();
        let texture = RgbaImage::from_fn(2, 2, |x, y| {
            if x == 0 && y == 0 {
                Rgba([0, 128, 0, 255])
            } else {
                Rgba([255, 0, 255, 0])
            }
        });
        let layer = scene.add_image("asymmetric blade", texture);
        let leaf = scene.add_material(Material {
            layer,
            tint: [0.5; 3],
            flags: ALPHA_TEST,
            ..Material::zeroed()
        });
        let bark = scene.add_material(Material {
            layer: BARK_LAYER,
            tint: [0.25, 0., 0.],
            ..Material::zeroed()
        });
        let bounds = [0., 0., 1., 1.];
        let indices = &[0, 1, 2, 0, 2, 3];
        for right in [Vec3::X, Vec3::Z] {
            let leaves = quad(right, 1.);
            let trunk = quad(right, 0.);
            let mut parts = [
                Part {
                    vertices: &leaves,
                    indices,
                    material: leaf,
                },
                Part {
                    vertices: &trunk,
                    indices,
                    material: bark,
                },
            ];
            let single = project(&scene, &parts[..1], right, bounds, 1);
            assert_eq!(single.get_pixel(0, 0).0, [0, 92, 0, 64]);
            let full = project(&scene, &parts, right, bounds, 2);
            assert_eq!(full.get_pixel(0, 0).0, [0, 92, 0, 255]);
            assert_eq!(full.get_pixel(0, 1).0, [137, 0, 0, 255]);
            parts.reverse();
            assert_eq!(full, project(&scene, &parts, right, bounds, 2));
            assert_eq!(
                project(&scene, &parts, right, bounds, 1).get_pixel(0, 0).0,
                [120, 46, 0, 255]
            );
        }
    }
}
