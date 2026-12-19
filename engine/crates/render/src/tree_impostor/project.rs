//! Orthographic colour views for the distant tree mesh. Use the actual
//! masked geometry so a gap between sprays can expose another spray or wood.
use crate::{
    Scene,
    cluster::Part,
    scene::{ALPHA_TEST, THIN_FOLIAGE},
};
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
/// right × up, so larger depth wins. Image row zero is at the top of the projection.
pub(super) fn project(
    scene: &Scene,
    parts: &[Part<'_>],
    right: Vec3,
    up: Vec3,
    [left, bottom, right_edge, top]: [f32; 4],
    size: u32,
) -> RgbaImage {
    if size == 0 || right_edge <= left || top <= bottom {
        return RgbaImage::new(size, size);
    }
    let side = size * SS;
    let scale = Vec2::new(right_edge - left, top - bottom).recip() * side as f32;
    let front = right.cross(up);
    let mut samples = vec![(f32::NEG_INFINITY, Vec3::ZERO, false); side as usize * side as usize];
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
                let xy = Vec2::new(p.dot(right) - left, top - p.dot(up)) * scale;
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
                    *hit = (z, rgb, mat.flags & THIN_FOLIAGE != 0);
                }
            }
        }
    }

    // A deep hit seen through an opening belongs to a lower branch.
    // Lifting it to the crown at full opacity fills the opening and
    // lights the branch like an exposed tip. Measure depth in crown
    // radii so translated and scaled copies have the same attenuation.
    let overhead = front == Vec3::Y;
    let peak = if overhead {
        samples
            .iter()
            .map(|s| s.0)
            .fold(f32::NEG_INFINITY, f32::max)
    } else {
        0.
    };
    let radius = (right_edge - left).max(top - bottom) * 0.5;

    // Average only covered colours in linear light. The output is straight
    // sRGB and coverage, suitable for the existing cutout mip chain.
    let mut ties = Vec::new();
    let mut balance = 0i32;
    let mut image = RgbaImage::from_fn(size, size, |x, y| {
        let mut sum = Vec3::ZERO;
        let mut covered = 0.0;
        let mut leaves_only = !overhead;
        for dy in 0..SS {
            for dx in 0..SS {
                let (u, v) = (x * SS + dx, y * SS + dy);
                let (z, rgb, leaf) = samples[(v * side + u) as usize];
                if z.is_finite() {
                    let weight = if overhead {
                        radius / (radius + (peak - z))
                    } else {
                        1.
                    };
                    leaves_only &= leaf;
                    // The sides see the same buried leaves as the overhead
                    // view. Use height, independent of which face is visible.
                    // Keep the original opacity of branches and stems.
                    let exposure = if leaf && !overhead {
                        let drop = (y * SS + dy) as f32 / scale.y;
                        let radius = (right_edge - left) * 0.5;
                        radius / (radius + drop)
                    } else {
                        weight
                    };
                    let mut light = 0.32 + 0.68 * exposure * exposure;
                    if leaf {
                        // A recessed patch sees less sky than a branch tip.
                        // Test one output texel away, allowing one texel of
                        // depth for local slope. Gaps never cast a shadow.
                        let depth = z + SS as f32 / scale.min_element();
                        for (du, dv) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                            let a = u.wrapping_add_signed(du * SS as i32);
                            let b = v.wrapping_add_signed(dv * SS as i32);
                            if a < side && b < side && samples[(b * side + a) as usize].0 > depth {
                                light *= 0.80;
                            }
                        }
                    }
                    // Deep branches seen through the top already receive
                    // less light. Keep some of their projected coverage.
                    let weight = if overhead && leaf {
                        weight.sqrt()
                    } else {
                        weight
                    };
                    sum += rgb * (light * weight);
                    covered += weight;
                }
            }
        }
        if covered == 0. {
            return Rgba([0; 4]);
        }
        if leaves_only {
            // With a 2x2 resolve, quarter-covered texels lose one
            // subsample at the half-alpha test, three-quarters gain one.
            match covered as u32 {
                1 => balance += 1,
                2 => ties.push((x, y)),
                3 => balance -= 1,
                _ => {}
            }
        }
        let [r, g, b] = (sum / covered).to_array().map(srgb);
        Rgba([r, g, b, (covered * 255. / (SS * SS) as f32).round() as u8])
    });
    balance_coverage(&mut image, &ties, balance);
    image
}

// A half-covered texel rounds to 128 and would always pass the cutout.
// Distribute just enough 127s to match the total measured leaf area.
// The remainder is local to this chart, independent of atlas placement.
fn balance_coverage(image: &mut RgbaImage, ties: &[(u32, u32)], balance: i32) {
    let count = ties.len() as i32;
    let keep = ((2 * count + balance + 2) / 4).clamp(0, count);
    let mut accum = count / 2;
    for &(x, y) in ties {
        accum += keep;
        if accum >= count {
            accum -= count;
        } else {
            image.get_pixel_mut(x, y)[3] = 127;
        }
    }
}

/// Centre of each shared strip boundary along the depth axis, as
/// measured in the opposite projection. The window smooths individual
/// branch tips. Narrow rows retain the trunk position.
pub(super) fn profile(view: &RgbaImage, lo: f32, hi: f32, root: f32) -> Vec<f32> {
    let (w, h) = view.dimensions();
    let radius = (h / 20).max(1);
    let mut rows = vec![(0., 0.); h as usize];
    for (x, y, p) in view.enumerate_pixels() {
        let a = p[3] as f32 / 255.;
        let row = &mut rows[y as usize];
        row.0 += a * (x as f32 + 0.5);
        row.1 += a;
    }
    (0..=h)
        .map(|v| {
            let start = v.saturating_sub(radius);
            let end = (v + radius).min(h);
            let (mut moment, mut mass) = (0., 0.);
            for &(m, a) in &rows[start as usize..end as usize] {
                moment += m;
                mass += a;
            }
            let fill = mass / (w * (end - start)) as f32;
            let support = ((fill - 0.06) / 0.22).clamp(0., 1.);
            let centre = lo + (hi - lo) * (moment / mass.max(1.)) / w as f32;
            (centre - root) * support * ((h - v) as f32 / radius as f32).min(1.)
        })
        .collect()
}

/// Fit the horizontal mask through the body of the crown. Each side
/// contributes its occupied width at each height. The upper third of
/// their combined mass favours full cross sections near the top.
/// Return rim and peak depths from the top, as fractions of tree height.
pub(super) fn fit_crown(sides: &[RgbaImage; 2], top: &mut RgbaImage) -> Option<[f32; 2]> {
    let n = sides[0].height();
    let weights: Vec<u64> = (0..n)
        .map(|y| {
            sides
                .iter()
                .map(|side| {
                    (0..n)
                        .map(|x| u64::from(side.get_pixel(x, y)[3]))
                        .sum::<u64>()
                })
                .product()
        })
        .collect();
    // Estimate the top from the first substantial cross section so
    // isolated leaves above the crown cannot raise the entire mask.
    let max = *weights.iter().max()?;
    let peak = weights.iter().position(|&w| w > max / 64)? as u32;
    let mut remaining = weights.iter().sum::<u64>() / 3;
    let row = weights.iter().position(|&w| {
        if w > remaining {
            return true;
        }
        remaining -= w;
        false
    })? as u32;

    // Projecting all branches onto one height would put outlying tips
    // in mid-air at oblique angles. Intersect the top with both side
    // masks around this cross section, allowing one texel for sampling.
    let radius = (n / 12).max(1);
    let [xs, zs] = sides.each_ref().map(|side| {
        (0..n)
            .map(|x| {
                (row.saturating_sub(radius)..=(row + radius).min(n - 1)).any(|y| {
                    (x.saturating_sub(1)..=(x + 1).min(n - 1)).any(|i| side.get_pixel(i, y)[3] > 0)
                })
            })
            .collect::<Vec<_>>()
    });
    let edge = top.width();
    let column = |i| ((2 * i + 1) * n / (2 * edge)) as usize;
    // The top projection has right = +Z and up = +X.
    for (u, v, pixel) in top.enumerate_pixels_mut() {
        if !xs[column(edge - 1 - v)] || !zs[column(u)] {
            pixel[3] = 0;
        }
    }
    // Seen from the side both slopes draw. Bound their combined
    // height to a sixth of the tree to retain the side fill savings.
    let [rim, tip] = [row, peak.min(row)].map(|y| (y as f32 + 0.5) / n as f32);
    Some([rim, tip.max(rim - 1. / 6.)])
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
    fn strip_profile_tracks_asymmetry_and_anchors_the_foot() {
        let mask = RgbaImage::from_fn(40, 40, |x, y| {
            let leaf = if y < 20 {
                (20..40).contains(&x)
            } else {
                x == 15
            };
            Rgba([0, 0, 0, if leaf { 255 } else { 0 }])
        });
        let offsets = profile(&mask, -1., 3., 0.5);
        assert_eq!(offsets.len(), 41);
        assert!((offsets[10] - 1.5).abs() < 1e-5);
        assert!(offsets[20] > 0. && offsets[20] < offsets[10]);
        assert_eq!(offsets[30], 0.);
        assert_eq!(offsets[40], 0.);
        let empty = RgbaImage::new(1, 1);
        assert_eq!(profile(&empty, -1., 1., 0.4), [0., 0.]);
    }

    #[test]
    fn a_recessed_leaf_loses_light_but_keeps_its_side_coverage() {
        let mut scene = Scene::default();
        let material = scene.add_material(Material {
            layer: BARK_LAYER,
            flags: THIN_FOLIAGE,
            tint: [1.; 3],
            ..Material::zeroed()
        });
        let mut far = quad(Vec3::X, 0.);
        let near = quad(Vec3::X, 1.);
        for v in &mut far {
            v.pos[0] += 1.;
        }
        let parts = [&far, &near].map(|vertices| Part {
            vertices,
            indices: &[0, 1, 2, 0, 2, 3],
            material,
        });
        let draw = |n| project(&scene, &parts[..n], Vec3::X, Vec3::Y, [0., 0., 2., 1.], 8);
        let clear = draw(1);
        let blocked = draw(2);
        // Only the first column behind the step has a nearer neighbour.
        assert!(blocked.get_pixel(4, 0)[1] < clear.get_pixel(4, 0)[1]);
        assert_eq!(blocked.get_pixel(4, 0)[3], 255);
        assert_eq!(blocked.get_pixel(5, 0), clear.get_pixel(5, 0));
        assert_eq!(blocked.get_pixel(3, 0), clear.get_pixel(4, 0));
    }

    #[test]
    fn side_coverage_tracks_the_original_subsample_count() {
        let mut scene = Scene::default();
        let texture = RgbaImage::from_fn(16, 16, |x, y| {
            // Alternating half, quarter and three-quarter coverage.
            let hits = [2, 1, 3, 2, 2, 1, 2, 2][(x / 2) as usize];
            Rgba([
                255,
                255,
                255,
                if 2 * (y % 2) + x % 2 < hits { 255 } else { 0 },
            ])
        });
        let layer = scene.add_image("fractional leaf", texture);
        let material = scene.add_material(Material {
            layer,
            flags: THIN_FOLIAGE | ALPHA_TEST,
            tint: [1.; 3],
            ..Material::zeroed()
        });
        let verts = quad(Vec3::X, 0.);
        let parts = [Part {
            vertices: &verts,
            indices: &[0, 1, 2, 0, 2, 3],
            material,
        }];
        let draw = || project(&scene, &parts, Vec3::X, Vec3::Y, [0., 0., 1., 1.], 8);
        let mask = draw();
        assert_eq!(draw(), mask);
        // 15 out of 32 source samples per pair of rows, eight pairs.
        assert_eq!(mask.pixels().filter(|p| p[3] >= 128).count(), 30);
        assert!(mask.get_pixel(0, 7)[1] < mask.get_pixel(0, 0)[1]);
        for (x, _, p) in mask.enumerate_pixels() {
            match x {
                1 | 5 => assert_eq!(p[3], 64),
                2 => assert_eq!(p[3], 191),
                _ => assert!(matches!(p[3], 127 | 128)),
            }
        }
    }

    #[test]
    fn crown_follows_the_dense_cross_section_and_rejects_unsupported_tips() {
        let side = |lo, hi| {
            RgbaImage::from_fn(48, 48, |x, y| {
                // A thin trunk, a wide upper crown and a low outlying branch.
                let occupied =
                    x == 24 || ((6..14).contains(&y) && (lo..hi).contains(&x)) || y == 39;
                Rgba([0, 0, 0, if occupied { 255 } else { 0 }])
            })
        };
        let sides = [side(12, 38), side(4, 26)];
        let mut top = RgbaImage::from_pixel(24, 24, Rgba([20, 90, 12, 255]));
        top.get_pixel_mut(8, 10)[3] = 0;
        top.get_pixel_mut(9, 10)[3] = 64;
        let [height, peak] = fit_crown(&sides, &mut top).unwrap();
        assert_eq!(peak, 6.5 / 48.);
        assert!((6.0..14.0).contains(&(height * 48.)));
        // +Z is right, +X is up. The top's native gaps and thin edges
        // survive. The low branch alone cannot widen the middle crown.
        assert_eq!(top.get_pixel(8, 10)[3], 0);
        assert_eq!(top.get_pixel(9, 10)[3], 64);
        assert_eq!(top.get_pixel(4, 8)[3], 255);
        assert_eq!(top.get_pixel(18, 8)[3], 0);
        assert_eq!(top.get_pixel(4, 21)[3], 0);
    }

    #[test]
    fn overhead_projection_keeps_the_tip_and_opens_deep_gaps() {
        let mut scene = Scene::default();
        let wood = scene.add_material(Material {
            tint: [1.; 3],
            layer: BARK_LAYER,
            ..Material::zeroed()
        });
        let render = |scale: f32, base: f32| {
            let mut verts = Vec::new();
            for (x, y) in [(0., 0.), (1., 1.)] {
                for (u, v) in [(0., 0.), (1., 0.), (1., 1.), (0., 1.)] {
                    verts.push(Vertex {
                        pos: [scale * v, base + scale * y, scale * (x + u)],
                        ..Vertex::zeroed()
                    });
                }
            }
            let parts = [Part {
                vertices: &verts,
                indices: &[0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
                material: wood,
            }];
            project(
                &scene,
                &parts,
                Vec3::Z,
                Vec3::X,
                [0., 0., 2. * scale, scale],
                2,
            )
        };
        let mask = render(1., 0.);
        assert_eq!(mask, render(3., -15.));
        assert_eq!(mask.get_pixel(1, 0).0, [255; 4]);
        let low = mask.get_pixel(0, 0);
        assert!(low[0] > 0 && low[0] < 255);
        assert_eq!(low[3], 128);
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
            let single = project(&scene, &parts[..1], right, Vec3::Y, bounds, 1);
            assert_eq!(single.get_pixel(0, 0).0, [0, 92, 0, 64]);
            let full = project(&scene, &parts, right, Vec3::Y, bounds, 2);
            assert_eq!(full.get_pixel(0, 0).0, [0, 92, 0, 255]);
            assert_eq!(full.get_pixel(0, 1).0, [137, 0, 0, 255]);
            parts.reverse();
            assert_eq!(full, project(&scene, &parts, right, Vec3::Y, bounds, 2));
            assert_eq!(
                project(&scene, &parts, right, Vec3::Y, bounds, 1)
                    .get_pixel(0, 0)
                    .0,
                [120, 46, 0, 255]
            );
        }
    }
}
