//! Group several *actual* shoots into a reusable image of a bough. The same
//! samples determine the span and curvature of the surfaces in every LOD.
use super::{
    Leaf, Mesh, Source, SprayAtlas, Tier, branch_sweep::wood, mean, sample_groups, shoot_axis,
    sprays::Kind,
};
use glam::{Vec2, Vec3};
use image::{Rgba, RgbaImage};
use std::collections::BTreeMap;

/// A source spray and the piece of twig from which it grew, in tree space.
#[derive(Clone, Copy)]
pub(super) struct Bud {
    pub from: Vec3,
    pub origin: Vec3,
    pub axis: Vec3,
    pub radius: f32,
    pub limb: u32,
}

struct Plane {
    across: Vec3,
    along: Vec3,
    face: Vec3,
}

impl Plane {
    fn fit(points: &[Leaf], center: Vec3) -> Self {
        let along = shoot_axis(points, center);
        let horizontal = Vec3::Y
            .cross(along)
            .normalize_or(along.any_orthonormal_vector());
        // The second occupied direction keeps broad, drooping boughs in their
        // growth plane. A round brush has no preferred roll.
        let perpendicular = |p: Vec3| p - along * p.dot(along);
        let mut across = horizontal;
        for _ in 0..3 {
            across = points
                .iter()
                .map(|p| {
                    let v = perpendicular(p.pos - center);
                    v * v.dot(across)
                })
                .sum::<Vec3>()
                .normalize_or(horizontal);
        }
        if across.cross(along).y < 0. {
            across = -across;
        }
        Self {
            across,
            along,
            face: across.cross(along),
        }
    }

    fn project(&self, p: Vec3) -> Vec2 {
        Vec2::new(self.across.dot(p), self.along.dot(p))
    }
}

/// Four different branch windows sampled from the specimen. They share one
/// texture across every instance and every open foliage tier of its species.
pub struct BoughAtlas {
    pub image: RgbaImage,
    kind: Kind,
    rects: [[Vec2; 2]; 4],
}

impl BoughAtlas {
    pub fn bake(source: &Source, side: u32) -> Result<Self, String> {
        if !side.is_power_of_two() || !(128..=512).contains(&side) {
            return Err("bough atlas side must be a power of two from 128 to 512".into());
        }
        let stamp = SprayAtlas::for_kind(source.spray_kind, side.max(256))?;
        let mut by_limb = BTreeMap::<u32, Vec<Bud>>::new();
        for &b in &source.buds {
            by_limb.entry(b.limb).or_default().push(b);
        }
        let mut limbs: Vec<_> = by_limb.into_values().collect();
        let most = limbs
            .iter()
            .map(Vec::len)
            .max()
            .ok_or("empty bough source")?;
        limbs.retain(|l| l.len() >= most.min(16));
        // Sample different tiers of the crown, excluding very young leaders.
        limbs.sort_by(|a, b| a[0].origin.y.total_cmp(&b[0].origin.y));
        let mut image = RgbaImage::from_pixel(side, side, Rgba([255, 255, 255, 0]));
        let cell = side / 2;
        let rects = std::array::from_fn(|i| {
            let limb = &limbs[(2 * i + 1) * limbs.len() / 8];
            let mut buds = limb.clone();
            buds.sort_by(|a, b| {
                a.origin
                    .length_squared()
                    .total_cmp(&b.origin.length_squared())
            });
            let probe = buds[buds.len() * 2 / 3].origin;
            buds.sort_by(|a, b| {
                a.origin
                    .distance_squared(probe)
                    .total_cmp(&b.origin.distance_squared(probe))
            });
            // Flattening every overlapping plume at one tip makes a solid leaf at
            // distance. Sample across a fork, retaining its spaced side shoots.
            buds.truncate(36);
            let section = spaced_window(&buds);
            calibrated_window(
                &section,
                &stamp,
                &mut image,
                [(i as u32 % 2) * cell, (i as u32 / 2) * cell],
                cell,
            )
        });
        Ok(Self {
            image,
            kind: source.spray_kind,
            rects,
        })
    }
}

/// Select distinct source shoots in the plane in which the branch is baked.
/// The nearest sample initializes the centre, then we fill its largest gap.
fn spaced_window(buds: &[Bud]) -> Vec<Bud> {
    let leaves: Vec<_> = buds
        .iter()
        .map(|b| Leaf {
            pos: b.origin,
            axis: b.axis,
            radius: b.radius,
            limb: b.limb,
        })
        .collect();
    let plane = Plane::fit(&leaves, mean(&leaves));
    let points: Vec<_> = buds.iter().map(|b| plane.project(b.origin)).collect();
    let mut nearest = vec![f32::INFINITY; buds.len()];
    let mut selected = Vec::with_capacity(26);
    let mut next = 0;
    for _ in 0..buds.len().min(26) {
        selected.push(buds[next]);
        let pos = points[next];
        for (distance, p) in nearest.iter_mut().zip(&points) {
            *distance = distance.min(p.distance_squared(pos));
        }
        next = (0..buds.len())
            .max_by(|&a, &b| nearest[a].total_cmp(&nearest[b]))
            .unwrap();
        if nearest[next] < 1e-10 {
            break;
        }
    }
    selected
}
fn mask_coverage(image: &RgbaImage, rect: [Vec2; 2]) -> f32 {
    let bounds = rect.map(|uv| (uv * image.width() as f32).round().as_uvec2());
    let [lo, hi] = bounds;
    let mut opaque = 0;
    for y in lo.y..hi.y {
        for x in lo.x..hi.x {
            opaque += u32::from(image.get_pixel(x, y)[3] >= 128);
        }
    }
    opaque as f32 / ((hi.x - lo.x) * (hi.y - lo.y)).max(1) as f32
}

fn calibrated_window(
    buds: &[Bud],
    stamp: &SprayAtlas,
    out: &mut RgbaImage,
    offset: [u32; 2],
    cell: u32,
) -> [Vec2; 2] {
    // Each original species primitive sets a reference for the fraction of
    // the bough cutout that survives an alpha test. Multiple projected siblings
    // retain this density after fitting them to the 3-D crown.
    let reference = stamp
        .rects
        .iter()
        .map(|&r| mask_coverage(&stamp.image, r))
        .sum::<f32>()
        / 3.;
    let target = reference.clamp(0.32, 0.39);
    let mut gain = 1.5;
    let mut fitted = None;
    let mut final_gain = gain;
    // Repeat the inexpensive initial projection only during asset creation.
    for _ in 0..6 {
        let (rect, bounds) = bake_window(buds, stamp, out, offset, cell, gain, None);
        fitted = Some(bounds);
        final_gain = gain;
        let fraction = mask_coverage(out, rect);
        if (fraction - target).abs() <= 0.016 {
            break;
        }
        let next = (gain * (target / fraction.max(0.01)).powf(0.68)).clamp(0.5, 5.0);
        if (next - gain).abs() < 0.01 {
            break;
        }
        gain = next;
    }
    // Reraster the original tuft primitives in the tightly occupied bounds.
    // Resizing the first pass would merely enlarge its few surviving needles.
    bake_window(buds, stamp, out, offset, cell, final_gain, fitted).0
}

fn bake_window(
    buds: &[Bud],
    stamp: &SprayAtlas,
    out: &mut RgbaImage,
    offset: [u32; 2],
    cell: u32,
    tuft_gain: f32,
    fitted: Option<[Vec2; 2]>,
) -> ([Vec2; 2], [Vec2; 2]) {
    for y in offset[1]..offset[1] + cell {
        for x in offset[0]..offset[0] + cell {
            out.put_pixel(x, y, Rgba([255, 255, 255, 0]));
        }
    }
    let points: Vec<_> = buds
        .iter()
        .map(|b| Leaf {
            pos: b.origin + b.axis * b.radius * 0.7,
            axis: b.axis,
            radius: b.radius,
            limb: b.limb,
        })
        .collect();
    let plane = Plane::fit(&points, mean(&points));
    let mut lo = Vec2::splat(f32::INFINITY);
    let mut hi = Vec2::splat(f32::NEG_INFINITY);
    for (b, p) in buds.iter().zip(&points) {
        let center = plane.project(p.pos);
        lo = lo.min(center - p.radius * (1.6 * tuft_gain));
        hi = hi.max(center + p.radius * (1.6 * tuft_gain));
        lo = lo.min(plane.project(b.origin));
        hi = hi.max(plane.project(b.origin));
    }
    let [lo, hi] = fitted.unwrap_or([lo, hi]);
    let extent = (hi - lo).max(Vec2::splat(0.0001));
    let scale = (cell - 6) as f32 / extent.max_element();
    let w = (extent.x * scale).ceil().max(1.) as u32;
    let h = (extent.y * scale).ceil().max(1.) as u32;
    let pixel = |p: Vec3| (plane.project(p) - lo) * scale;
    let mut alpha = vec![0.0_f32; (w * h) as usize];
    let mut shade = vec![1.0_f32; alpha.len()];
    let mut strokes: Vec<_> = buds.iter().zip(&points).collect();
    strokes.sort_by(|(a, _), (b, _)| {
        a.origin
            .dot(plane.face)
            .total_cmp(&b.origin.dot(plane.face))
    });
    for (i, (b, p)) in strokes.into_iter().enumerate() {
        let start = pixel(b.from);
        let end = pixel(b.origin);
        let segment = end - start;
        let center = pixel(p.pos);
        let axis = plane.project(b.axis).normalize_or(Vec2::Y);
        let across = Vec2::new(axis.y, -axis.x);
        let rect = stamp.rects[i % 3];
        let span = rect[1] - rect[0];
        // Keep neighboring sprays visually distinct when a whole 3-D fork
        // is projected onto this surface. Real shoot spacing sets the limit.
        let neighbor = points
            .iter()
            .map(|other| center.distance(pixel(other.pos)))
            .filter(|&d| d > 0.01)
            .fold(f32::INFINITY, f32::min);
        let grown_radius = b.radius * scale;
        let along_radius =
            (tuft_gain * grown_radius.min(neighbor.max(0.5 * grown_radius))).max(1.0);
        let cross_radius = along_radius * (span.x / span.y).clamp(0.48, 1.06);
        let radius = along_radius.max(cross_radius) * 1.45;
        let lower = start
            .min(end)
            .min(center - radius)
            .floor()
            .max(Vec2::ZERO)
            .as_uvec2();
        let upper = start
            .max(end)
            .max(center + radius)
            .ceil()
            .min(Vec2::new(w as f32, h as f32))
            .as_uvec2();
        for y in lower.y..upper.y {
            for x in lower.x..upper.x {
                let pos = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let j = (y * w + x) as usize;
                // A little of the living shoot remains visible between leaf clusters.
                if segment.length_squared() > 0.01 {
                    let t = ((pos - start).dot(segment) / segment.length_squared()).clamp(0., 1.);
                    let d = pos.distance(start + segment * t);
                    let twig = (along_radius * 0.055 + 0.6 - d).clamp(0., 1.);
                    shade[j] = shade[j] * (1. - twig) + 0.49 * twig;
                    alpha[j] = twig + (1. - twig) * alpha[j];
                }
                let delta = pos - center;
                let uv = Vec2::new(
                    0.5 + delta.dot(across) / (2. * cross_radius),
                    0.5 - delta.dot(axis) / (2. * along_radius),
                );
                if uv.min_element() < 0. || uv.max_element() >= 1. {
                    continue;
                }
                let xy = (rect[0] + uv * span) * stamp.image.width() as f32;
                let sample = stamp.image.get_pixel(xy.x as u32, xy.y as u32);
                let cover = sample[3] as f32 / 255.;
                let tone = sample[0] as f32 / 255. * (1. - 0.14 * alpha[j]);
                shade[j] = shade[j] * (1. - cover) + tone * cover;
                alpha[j] = cover + (1. - cover) * alpha[j];
            }
        }
    }
    let [x, y] = offset.map(|v| v + 3);
    let mut first = [w, h];
    let mut last = [0, 0];
    for row in 0..h {
        for col in 0..w {
            let j = (row * w + col) as usize;
            let row_from_top = h - 1 - row;
            if alpha[j] > 0.06 {
                first = [first[0].min(col), first[1].min(row_from_top)];
                last = [last[0].max(col), last[1].max(row_from_top)];
            }
            let v = (shade[j] * 255.).round() as u8;
            out.put_pixel(
                x + col,
                y + h - 1 - row,
                Rgba([v, v, v, (alpha[j] * 255.).round() as u8]),
            );
        }
    }
    let side = out.width() as f32;
    // Fit the visible growth to its measured world extent. The conservative
    // raster bounds include empty border around the cropped terminal shoots.
    let first = first.map(|v| v.saturating_sub(1));
    let last = [(last[0] + 2).min(w), (last[1] + 2).min(h)];
    let uv = [
        Vec2::new((x + first[0]) as f32, (y + first[1]) as f32) / side,
        Vec2::new((x + last[0]) as f32, (y + last[1]) as f32) / side,
    ];
    let world = [
        lo + Vec2::new(first[0] as f32, (h - last[1]) as f32) / scale,
        lo + Vec2::new(last[0] as f32, (h - first[1]) as f32) / scale,
    ];
    (uv, world)
}

impl Source {
    /// Represent occupied boughs with open foliage and independently lit,
    /// continuous wood. Both parts count towards the triangle limit.
    pub fn boughs(&self, budget: usize, atlas: &BoughAtlas) -> Result<Tier, String> {
        if !(48..=4000).contains(&budget) || atlas.kind != self.spray_kind {
            return Err("boughs need a matching foliage atlas and a budget in 48..=4000".into());
        }
        let wood = wood(self, budget);
        let mut foliage = Mesh::default();
        let groups = (budget - wood.indices.len() / 3) / 4;
        let center = mean(&self.leaves);
        for (i, (points, _)) in sample_groups(&self.leaves, groups, true).iter().enumerate() {
            fit_bough(&mut foliage, points, center, atlas.rects[i % 4]);
        }
        Ok(Tier { wood, foliage })
    }
}

fn fit_bough(mesh: &mut Mesh, points: &[Leaf], crown: Vec3, uv: [Vec2; 2]) {
    let center = mean(points);
    let plane = Plane::fit(points, center);
    let (mut lo, mut hi) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
    for p in points {
        let projected = plane.project(p.pos - center);
        lo = lo.min(projected - p.radius);
        hi = hi.max(projected + p.radius);
    }
    let span = (hi - lo).max(Vec2::splat(0.0001));
    // Three sections follow the mean out-of-plane bend of their source shoots.
    // The small crown-normal component lets a whole bough respond to the sky
    // independently of the angle of the raster surface.
    let outward = Vec3::new(center.x - crown.x, 0., center.z - crown.z).normalize_or(Vec3::Y);
    let exposed = (Vec3::Y * 0.75 + outward * 0.7).normalize();
    let base = mesh.positions.len() as u32;
    for v in [0.0, 0.5, 1.0] {
        let y = lo.y + v * span.y;
        let mut depth = 0.;
        let mut weight = 0.;
        for p in points {
            let rel = p.pos - center;
            let influence = (1. - ((rel.dot(plane.along) - y) / (span.y * 0.65)).abs()).max(0.);
            depth += rel.dot(plane.face) * influence;
            weight += influence;
        }
        let depth = depth / weight.max(0.0001);
        let spine = center + plane.along * y + plane.face * depth;
        for u in [0.0, 1.0] {
            let p = spine + plane.across * (lo.x + u * span.x);
            let n = (exposed
                + plane.face * 0.20
                + plane.across * ((u - 0.5) * 0.65)
                + plane.along * ((v - 0.5) * 0.35))
                .normalize_or(exposed);
            mesh.positions.push(p.to_array());
            mesh.normals.push(n.to_array());
            mesh.uvs.push([
                uv[0].x + u * (uv[1].x - uv[0].x),
                uv[1].y - v * (uv[1].y - uv[0].y),
            ]);
        }
    }
    for i in [0, 2] {
        mesh.indices.extend([
            base + i,
            base + i + 1,
            base + i + 2,
            base + i + 2,
            base + i + 1,
            base + i + 3,
        ]);
    }
    mesh.tones.extend([1; 4]);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boughs_have_open_lit_foliage_and_fit_each_budget_across_seeds() {
        for name in ["pine", "spruce", "birch", "broadleaf"] {
            let parent = Source::grow(name, 18, 14, 14., 0.25).unwrap();
            let other = Source::grow(name, 45, 14, 14., 0.25).unwrap();
            let atlas = BoughAtlas::bake(&parent, 256).unwrap();
            let again = BoughAtlas::bake(&parent, 256).unwrap();
            assert_eq!(atlas.image, again.image);
            let (mips, _) = crate::frame::texture_mips::build(
                Some(&atlas.image),
                crate::texture_cache::Settings {
                    size: 256,
                    format: wgpu::TextureFormat::Rgba8UnormSrgb,
                    fill: [255; 4],
                    preserve_alpha: true,
                    linear_cutout_rgb: false,
                },
                false,
                0,
            );
            for mip in [&mips[0], &mips[2], &mips[3]] {
                let occupancy = atlas.rects.map(|r| mask_coverage(mip, r));
                eprintln!("{name} {}px cutout coverage {occupancy:.2?}", mip.width());
                for fraction in occupancy {
                    assert!(
                        (0.19..0.52).contains(&fraction),
                        "{name} {}px window coverage {fraction}",
                        mip.width()
                    );
                }
            }
            for [lo, hi] in atlas.rects {
                let lo = (lo * 256.).round().as_uvec2();
                let hi = (hi * 256.).round().as_uvec2();
                assert!(
                    (hi - lo).max_element() >= 108,
                    "{name} wasted its atlas resolution"
                );
                let mut covered = 0;
                let mut dark = 0;
                let mut bright = 0;
                for y in lo.y..hi.y {
                    for x in lo.x..hi.x {
                        let p = atlas.image.get_pixel(x, y);
                        if p[3] > 106 {
                            covered += 1;
                            dark += u32::from(p[0] < 235);
                            bright += u32::from(p[0] >= 235);
                        }
                    }
                }
                let pixels = (hi.x - lo.x) * (hi.y - lo.y);
                assert!(
                    covered > pixels / 20 && covered < pixels * 9 / 10,
                    "{name} opaque {covered}/{pixels}"
                );
                assert!(
                    dark > 0 && bright > 0,
                    "{name} lacks exposed or interior foliage"
                );
            }
            for budget in [720, 1536] {
                for specimen in [&parent, &other] {
                    let tier = specimen.boughs(budget, &atlas).unwrap();
                    let mesh = tier.foliage;
                    assert!((mesh.indices.len() + tier.wood.indices.len()) / 3 <= budget);
                    assert_eq!(mesh.normals.len(), mesh.positions.len());
                    assert_eq!(mesh.uvs.len(), mesh.positions.len());
                    assert!(
                        mesh.normals
                            .iter()
                            .all(|n| (Vec3::from(*n).length() - 1.).abs() < 1e-4)
                    );
                    for face in mesh.indices.chunks_exact(3) {
                        let p = [0, 1, 2].map(|i| Vec3::from(mesh.positions[face[i] as usize]));
                        assert!(
                            (p[1] - p[0]).cross(p[2] - p[0]).length_squared() > 1e-14,
                            "{name} collapsed patch"
                        );
                    }
                }
            }
        }
    }
}
