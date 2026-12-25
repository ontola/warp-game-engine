//! Card tier for baked trees: the grown tree's own needle
//! brushes, grouped along their limbs, each group drawn as two crossed
//! quads whose texture is that group's real needles and twigs seen square on.
//! `bake_woodland_tree --cards SPECIES SEED AGE HEIGHT STANDARD_TRIS PHONE_TRIS OUT_DIR`
//! writes the atlases and, from one camera far and one close, the grown
//! tree, the cards and the closed-surface tiers at both budgets. Everything
//! is rasterized on the CPU, so it runs beside a game.
use super::{profile, source, tier, wood, Mesh};
use glam::{Mat3, Mat4, Vec2, Vec3, Vec4};
use render::foliage_assembly::Assembly;
use render::plant_growth_assembly::{assemble, limits, Parts};
use render::vegetation_asset::woodland_source_key;
use render::{plant_growth, plant_recipe, plant_species, scene::THIN_FOLIAGE};
use std::{fs, path::Path};

const SUN: Vec3 = Vec3::new(0.45, 0.8, 0.35);

fn lit(albedo: [f32; 3], n: Vec3) -> [f32; 3] {
    let d = (n.dot(SUN.normalize()) * 0.5 + 0.5).powf(1.5);
    let k = 2.2 * d + 0.45 + 0.25 * n.y;
    albedo.map(|c| c * k)
}
fn hash(a: u32, b: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9e37_79b9) ^ b.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297a_2d39);
    (x ^ (x >> 15)) as f32 / u32::MAX as f32
}

/// Depth-tested point sampling at pixel centres. `p`: x, y in pixels, z depth.
struct Raster {
    w: usize,
    h: usize,
    z: Vec<f32>,
}
impl Raster {
    fn new(w: usize, h: usize) -> Self {
        Self { w, h, z: vec![f32::INFINITY; w * h] }
    }
    /// `hit` returns whether the sample is covered (alpha): only then it occludes.
    fn tri(&mut self, p: [Vec3; 3], mut hit: impl FnMut(usize, [f32; 3]) -> bool) {
        let edge = |a: Vec3, b: Vec3, x: f32, y: f32| (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x);
        let area = edge(p[0], p[1], p[2].x, p[2].y);
        if area.abs() < 1e-12 {
            return;
        }
        let lo = |k: fn(Vec3) -> f32| p.iter().map(|v| k(*v)).fold(f32::MAX, f32::min);
        let hi = |k: fn(Vec3) -> f32| p.iter().map(|v| k(*v)).fold(f32::MIN, f32::max);
        let (x0, x1) = ((lo(|v| v.x) - 0.5).ceil().max(0.) as usize, (hi(|v| v.x) - 0.5).floor().min(self.w as f32 - 1.));
        let (y0, y1) = ((lo(|v| v.y) - 0.5).ceil().max(0.) as usize, (hi(|v| v.y) - 0.5).floor().min(self.h as f32 - 1.));
        if x1 < 0. || y1 < 0. {
            return;
        }
        for y in y0..=y1 as usize {
            for x in x0..=x1 as usize {
                let (sx, sy) = (x as f32 + 0.5, y as f32 + 0.5);
                let b0 = edge(p[1], p[2], sx, sy) / area;
                let b1 = edge(p[2], p[0], sx, sy) / area;
                let b2 = 1. - b0 - b1;
                if b0 < 0. || b1 < 0. || b2 < 0. {
                    continue;
                }
                let z = b0 * p[0].z + b1 * p[1].z + b2 * p[2].z;
                let i = y * self.w + x;
                if z < self.z[i] && hit(i, [b0, b1, b2]) {
                    self.z[i] = z;
                }
            }
        }
    }
}

// Fitting a mature broadleaf to a street-tree height can halve its leaves
// as well as its limbs. Restore their physical size in the detailed tier,
// keeping the same total blade area per shoot.
fn standard_blades(look: &mut super::Look, size: f32) {
    if look.leaf <= 0. { return; }
    let factor = (0.95 / size).clamp(1., 2.2);
    look.needle_length *= factor;
    look.brush_needles = (look.brush_needles as f32 / (factor * factor)).round().max(1.) as u32;
}

/// The grown tree as the engine assembles it: every needle and stem.
struct High {
    parts: Vec<(Vec<Vec3>, Vec<Vec3>, Vec<u32>)>,
    /// Placement, normal matrix, part, needles, young twig.
    instances: Vec<(Mat4, Mat3, u32, bool, bool)>,
    /// Grown brushes end with this many four-corner blades (broad or needle).
    /// Other recipes do not promise a layout for individual leaves.
    brush: Option<(usize, bool)>,
    crown_radius: f32,
    crown_top: f32,
    bark: [f32; 3],
    /// Foliage from shaded to sunlit.
    tones: [[f32; 3]; 3],
}
impl High {
    fn grow(kind: &str, age: u32, seed: u64, size: f32) -> Result<Self, String> {
        Ok(Self::from_plant(kind, age, seed, size, None, false)?.0)
    }
    fn from_plant(kind: &str, age: u32, seed: u64, size: f32, plant: Option<&plant_growth::Plant>, standard: bool) -> Result<(Self, Assembly), String> {
        let mut growth = profile(kind);
        if standard && let Some((_, look, _)) = &mut growth {
            standard_blades(look, size);
        }
        let grown = growth.is_some();
        let brush = growth.as_ref().map(|(_, look, _)| (look.brush_needles as usize, look.leaf > 0.));
        let assembly = if let Some((rules, look, _)) = growth {
            let grown;
            let plant = match plant {
                Some(p) => p,
                None => {
                    grown = plant_growth::grow(&rules, age, seed);
                    &grown
                }
            };
            assemble(plant, &Parts::for_look(&look), look, seed, limits())?.0
        } else {
            let recipe = plant_species::named(kind).ok_or_else(|| format!("unknown species '{kind}'"))?;
            plant_recipe::build(&recipe, plant_recipe::BuildOptions { seed, growth: (age as f32 / 20.).clamp(0.25, 1.5), season: 0. }, plant_recipe::recipe_limits())?
        };
        let foliage = |flags: u32| flags & THIN_FOLIAGE != 0;
        let tint = |leaf: bool| assembly.materials.iter().find(|m| foliage(m.flags) == leaf).map_or([0.2; 3], |m| m.tint);
        let bark = tint(false);
        let tones = [0.65, 1.0, 1.45].map(|k| tint(true).map(|c| c * k));
        let bones = assembly.branch_transforms()?;
        let parts = assembly
            .parts
            .iter()
            .map(|p| {
                (
                    p.vertices.iter().map(|v| Vec3::from_array(v.pos)).collect(),
                    p.vertices.iter().map(|v| Vec3::from_array(v.normal)).collect(),
                    p.indices.clone(),
                )
            })
            .collect();
        let mut crown_radius = 0f32;
        let mut crown_top = 0f32;
        let instances = assembly
            .instances
            .iter()
            .map(|i| {
                let m = Mat4::from_scale(Vec3::splat(size)) * bones[i.branch as usize] * i.rest;
                let needles = foliage(assembly.materials[i.material as usize].flags);
                if needles {
                    let p = m.transform_point3(Vec3::ZERO);
                    crown_radius = crown_radius.max(p.x.hypot(p.z));
                    crown_top = crown_top.max(p.y);
                }
                // Twigs thin enough to be drawn into the cards: the grown
                // species mark them, a recipe's are its stems under 15 mm.
                let twig = !needles && if grown { i.material == 2 } else { m.x_axis.truncate().length() < 0.015 };
                (m, Mat3::from_mat4(m).inverse().transpose(), i.part, needles, twig)
            })
            .collect();
        Ok((Self { parts, instances, brush, crown_radius, crown_top, bark, tones }, assembly))
    }
    fn triangles(&self) -> usize {
        self.instances.iter().map(|i| self.parts[i.2 as usize].2.len() / 3).sum()
    }
    // plant_growth_assembly::tuft ends each brush with one tetrahedron per
    // blade. The leading stalk prisms on a spruce remain rigid, even though
    // they share its foliage material. All four faces share one pivot and phase.
    fn blade(&self, i: usize, vertex: usize) -> Option<(Vec3, f32, f32)> {
        let (count, broad) = self.brush?;
        let (m, _, part, foliage, _) = self.instances[i];
        if !foliage { return None; }
        let positions = &self.parts[part as usize].0;
        let first = positions.len().checked_sub(4 * count)?;
        let blade = vertex.checked_sub(first)? / 4;
        let v = &positions[first + blade * 4..];
        let (base, tip) = if broad {
            (v[0], v[2]) // folded blade's midrib
        } else {
            ((v[0] + v[1] + v[2]) / 3., v[3]) // centre of the needle's base
        };
        let length = m.transform_vector3(tip - base).length();
        Some((m.transform_point3(base), length, hash(i as u32, blade as u32)))
    }
    fn each(&self, i: usize, mut f: impl FnMut([Vec3; 3], [Vec3; 3], usize)) {
        let (m, nm, part, ..) = &self.instances[i];
        let (pos, nor, idx) = &self.parts[*part as usize];
        for t in idx.chunks_exact(3) {
            f(
                [0, 1, 2].map(|k| m.transform_point3(pos[t[k] as usize])),
                [0, 1, 2].map(|k| (*nm * nor[t[k] as usize]).normalize_or(Vec3::Y)),
                t[0] as usize,
            );
        }
    }
    /// Needles deep in the crown see less sky: the grown tree takes this
    /// factor per needle, a card once for its whole group.
    fn open(&self, p: Vec3) -> f32 {
        let r = (p.x.hypot(p.z) / self.crown_radius.max(1e-3)).clamp(0., 1.);
        // The leader is exposed even when it lies on the trunk axis.
        let tip = (p.y / self.crown_top.max(1e-3) - 0.65) * 2.5;
        let s = ((r.max(tip) - 0.1) / 0.65).clamp(0., 1.);
        0.45 + 0.55 * s * s * (3. - 2. * s)
    }
    /// A brush's own green, before the crown darkens it.
    fn tone(&self, i: usize) -> [f32; 3] {
        if !self.instances[i].3 {
            return self.bark;
        }
        let t = hash(i as u32, 77);
        std::array::from_fn(|k| self.tones[0][k] + (self.tones[2][k] - self.tones[0][k]) * t)
    }
    fn albedo(&self, i: usize, p: Vec3) -> [f32; 3] {
        let open = if self.instances[i].3 { self.open(p) } else { 1. };
        self.tone(i).map(|c| c * open)
    }
    fn centre(&self, i: usize) -> Vec3 {
        let needles = self.instances[i].3;
        self.instances[i].0.transform_point3(if needles { Vec3::ZERO } else { Vec3::Y * 0.5 })
    }
}

fn mean(points: &[(Vec3, usize)]) -> Vec3 {
    points.iter().map(|p| p.0).sum::<Vec3>() / points.len().max(1) as f32
}
fn spread(points: &[(Vec3, usize)]) -> f32 {
    let c = mean(points);
    points.iter().map(|p| p.0.distance_squared(c)).sum()
}
fn halve(points: Vec<(Vec3, usize)>) -> (Vec<(Vec3, usize)>, Vec<(Vec3, usize)>) {
    let c = mean(&points);
    let far = |o: Vec3| points.iter().map(|p| p.0).max_by(|a, b| a.distance_squared(o).total_cmp(&b.distance_squared(o))).unwrap();
    let mut a = far(c);
    let mut b = far(a);
    for _ in 0..6 {
        let (mut l, mut r, mut n, mut k) = (Vec3::ZERO, Vec3::ZERO, 0, 0);
        for p in &points {
            if p.0.distance_squared(a) <= p.0.distance_squared(b) {
                l += p.0;
                n += 1;
            } else {
                r += p.0;
                k += 1;
            }
        }
        if n == 0 || k == 0 {
            break;
        }
        a = l / n as f32;
        b = r / k as f32;
    }
    let (mut l, mut r): (Vec<_>, Vec<_>) = points.into_iter().partition(|p| p.0.distance_squared(a) <= p.0.distance_squared(b));
    if r.is_empty() {
        r = l.split_off(l.len() / 2);
    }
    (l, r)
}

/// Brushes are split where they lie furthest apart until there are `target`
/// groups: the splits fall between limbs first, then along them.
fn groups(high: &High, target: usize) -> Vec<Vec<usize>> {
    let all: Vec<(Vec3, usize)> = high.instances.iter().enumerate().filter(|(_, i)| i.3).map(|(i, _)| (high.centre(i), i)).collect();
    let mut out = vec![all];
    while out.len() < target {
        let Some((index, _)) = out.iter().enumerate().filter(|(_, g)| g.len() > 1).max_by(|a, b| spread(a.1).total_cmp(&spread(b.1))) else {
            break;
        };
        let (l, r) = halve(out.swap_remove(index));
        out.extend([l, r]);
    }
    out.into_iter().map(|g| g.into_iter().map(|p| p.1).collect()).collect()
}
/// Principal axes of a point set, widest first; with `along`, that is the
/// first axis and the others are the widest across it.
fn axes(points: &[Vec3], along: Option<Vec3>) -> (Vec3, [Vec3; 3]) {
    let c = points.iter().sum::<Vec3>() / points.len().max(1) as f32;
    let power = |skip: &[Vec3]| {
        let mut a = Vec3::new(0.61, 0.53, 0.59);
        for _ in 0..24 {
            let mut next = Vec3::ZERO;
            for p in points {
                let mut v = *p - c;
                for s in skip {
                    v -= *s * v.dot(*s);
                }
                next += v * v.dot(a);
            }
            a = next.normalize_or(a);
        }
        a
    };
    let a = along.unwrap_or_else(|| power(&[]));
    let b = power(&[a]);
    let b = (b - a * b.dot(a)).normalize_or(a.any_orthonormal_vector());
    // An axis has no sign of its own: point each to the side the points
    // trail off to, so two groups of the same shape get the same frame.
    let skew = |v: Vec3| if points.iter().map(|p| (*p - c).dot(v).powi(3)).sum::<f32>() < 0. { -v } else { v };
    let (a, b) = (if along.is_some() { a } else { skew(a) }, skew(b));
    (c, [a, b, a.cross(b)])
}

#[derive(Clone, Copy)]
struct Card {
    /// Corner, and the unit directions across, up and out of the card.
    corner: Vec3,
    u: Vec3,
    v: Vec3,
    n: Vec3,
    size: [f32; 2],
    /// Texels in the atlas: x, y, width, height.
    rect: [usize; 4],
    /// How open to the sky the group hangs (`High::open`).
    tint: f32,
}

impl Card {
    // All sprays sharing a tile need the same fractional inset, including
    // sprays whose fitted extents differ from those of the representative.
    fn pad(&mut self, rim: usize) {
        let [du, dv] = [0, 1].map(|k| {
            self.size[k] * rim as f32 / (self.rect[k + 2] - 2 * rim) as f32
        });
        self.corner -= self.u * du + self.v * dv;
        self.size[0] += 2. * du;
        self.size[1] += 2. * dv;
    }
}

struct Atlas {
    side: usize,
    /// Colour times coverage, coverage.
    rgba: Vec<[f32; 4]>,
    /// Normal times coverage.
    normal: Vec<Vec3>,
    texel: f32,
    wind: Option<image::RgbaImage>,
}
impl Atlas {
    /// Bilinear inside one card's rectangle.
    fn sample(&self, rect: [usize; 4], x: f32, y: f32) -> ([f32; 3], f32, Vec3) {
        let cx = (x - 0.5).clamp(0., rect[2] as f32 - 1.);
        let cy = (y - 0.5).clamp(0., rect[3] as f32 - 1.);
        let (x0, y0) = (cx.floor() as usize, cy.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(rect[2] - 1), (y0 + 1).min(rect[3] - 1));
        let (fx, fy) = (cx - x0 as f32, cy - y0 as f32);
        let mut c = [0f32; 4];
        let mut n = Vec3::ZERO;
        for (px, py, w) in [(x0, y0, (1. - fx) * (1. - fy)), (x1, y0, fx * (1. - fy)), (x0, y1, (1. - fx) * fy), (x1, y1, fx * fy)] {
            let i = (rect[1] + py) * self.side + rect[0] + px;
            for k in 0..4 {
                c[k] += self.rgba[i][k] * w;
            }
            n += self.normal[i] * w;
        }
        let a = c[3].max(1e-6);
        ([c[0] / a, c[1] / a, c[2] / a], c[3], n.normalize_or(Vec3::Y))
    }
}

// Fits even frame::NORMAL_SIZE on small-texture targets. Linear RGBA8,
// with a neutral vector and zero length for twigs and empty atlas space.
const WIND_SIZE: u32 = 512;
// At most 0.0075 UV per axis in leaf_wind.wgsl.
const WIND_RIM: usize = 4;
const RIGID: [u8; 4] = [128, 128, 0, 0];

fn wind_pixel(offset_uv: Vec2, length: f32, phase: f32) -> [u8; 4] {
    let component = |x: f32| (128. + x * (16. * 255.)).round() as u8;
    [component(offset_uv.x), component(offset_uv.y),
     ((length / 0.16).clamp(0.1, 1.) * 255.).round() as u8, (phase * 255.).round() as u8]
}

// Select the closest visible subsample to each texel centre. Mixing a
// foreground blade's phase or pivot with a neighbour's would pin neither.
fn wind_tile(image: &mut image::RgbaImage, side: usize, rect: [usize; 4], raster: &Raster, hits: &[[u8; 4]]) {
    let [x, y, w, h] = rect;
    let ss = raster.w / w;
    let step = side / image.width() as usize;
    // Own only texels centred inside this rectangle, even for unaligned edges.
    let edge = |p: usize| p.saturating_sub(step / 2).div_ceil(step);
    let (left, top) = (edge(x), edge(y));
    let (width, height) = (edge(x + w) - left, edge(y + h) - top);
    let mut tile = vec![None; width * height];
    let span = ss * step;
    for j in 0..height {
        for i in 0..width {
            let (x0, y0) = ((left + i) * span, (top + j) * span);
            let mut best = usize::MAX;
            for sy in y0.max(y * ss)..(y0 + span).min((y + h) * ss) {
                for sx in x0.max(x * ss)..(x0 + span).min((x + w) * ss) {
                    let at = (sy - y * ss) * raster.w + sx - x * ss;
                    if !raster.z[at].is_finite() { continue; }
                    let dx = (2 * (sx - x0) + 1).abs_diff(span);
                    let dy = (2 * (sy - y0) + 1).abs_diff(span);
                    let d = dx * dx + dy * dy;
                    if d < best {
                        best = d;
                        tile[j * width + i] = Some(hits[at]);
                    }
                }
            }
        }
    }
    // Extend only the motion field into a four-texel rim. Read from the
    // original tile so a sample can neither propagate nor cross a card seam.
    for j in 0..height {
        for i in 0..width {
            let mut pixel = tile[j * width + i];
            if pixel.is_none() {
                let mut best = usize::MAX;
                for sy in j.saturating_sub(WIND_RIM)..(j + WIND_RIM + 1).min(height) {
                    for sx in i.saturating_sub(WIND_RIM)..(i + WIND_RIM + 1).min(width) {
                        let d = sx.abs_diff(i).pow(2) + sy.abs_diff(j).pow(2);
                        if d < best && tile[sy * width + sx].is_some() {
                            best = d;
                            pixel = tile[sy * width + sx];
                        }
                    }
                }
            }
            image.put_pixel((left + i) as u32, (top + j) as u32, image::Rgba(pixel.unwrap_or(RIGID)));
        }
    }
}

struct Baked {
    cards: Vec<Card>,
    atlas: std::rc::Rc<Atlas>,
    wood: Mesh,
    groups: usize,
    textures: usize,
}

/// `kinds` of the groups whose extents stand for the rest, and for every
/// group the index of its kind: farthest-first seeds, then each kind moves
/// to the member nearest its mean.
fn kinds(extents: &[Vec4], kinds: usize) -> (Vec<usize>, Vec<usize>) {
    let mut chosen = vec![0];
    let near = |chosen: &[usize], e: Vec4| (0..chosen.len()).min_by(|a, b| extents[chosen[*a]].distance_squared(e).total_cmp(&extents[chosen[*b]].distance_squared(e))).unwrap();
    while chosen.len() < kinds.min(extents.len()) {
        let next = (0..extents.len()).max_by(|a, b| {
            let d = |i: usize| extents[chosen[near(&chosen, extents[i])]].distance_squared(extents[i]);
            d(*a).total_cmp(&d(*b))
        });
        chosen.push(next.unwrap());
    }
    for _ in 0..8 {
        let of: Vec<usize> = extents.iter().map(|e| near(&chosen, *e)).collect();
        for k in 0..chosen.len() {
            let members: Vec<usize> = (0..extents.len()).filter(|i| of[*i] == k).collect();
            if members.is_empty() {
                continue;
            }
            let mean = members.iter().map(|i| extents[*i]).sum::<Vec4>() / members.len() as f32;
            chosen[k] = *members.iter().min_by(|a, b| extents[**a].distance_squared(mean).total_cmp(&extents[**b].distance_squared(mean))).unwrap();
        }
    }
    let of = extents.iter().map(|e| near(&chosen, *e)).collect();
    (chosen, of)
}

/// `textures`: how many groups get their own pair of card textures; the
/// other groups wear the pair of the group nearest in size. 0: every group
/// its own.
fn bake(high: &High, wood: Mesh, foliage_triangles: usize, side: usize, textures: usize) -> Baked {
    bake_family(vec![(high, wood, foliage_triangles)], side, textures).pop().unwrap()
}

struct Spray {
    owner: usize,
    members: Vec<usize>,
    pair: [Card; 2],
    shape: Vec4,
}

// Fit the planes in each tree's own frame before pooling texture candidates.
fn sprays(high: &High, owner: usize, foliage_triangles: usize) -> Vec<Spray> {
    let wanted = (foliage_triangles / 4).max(1);
    let groups = groups(high, wanted);
    let centres: Vec<Vec3> = groups.iter().map(|g| g.iter().map(|&i| high.centre(i)).sum::<Vec3>() / g.len() as f32).collect();
    // Young twigs are drawn into the cards of the brushes they carry.
    let mut members: Vec<Vec<usize>> = groups.clone();
    for (i, inst) in high.instances.iter().enumerate() {
        if inst.3 || !inst.4 {
            continue;
        }
        let p = high.centre(i);
        let nearest = (0..centres.len()).min_by(|a, b| centres[*a].distance_squared(p).total_cmp(&centres[*b].distance_squared(p))).unwrap();
        members[nearest].push(i);
    }
    // Per group: centre, axes, and the box of its needles along them.
    let mut frames = Vec::new();
    for (g, brushes) in groups.iter().enumerate() {
        // Each brush spans its shoot and its needles' reach around it.
        let mut points = Vec::new();
        for &i in brushes {
            high.each(i, |p, _, _| points.extend(p));
        }
        // The first axis runs along the group's twigs, tip ahead, so a twig
        // in a shared texture lies along the limb of whichever group wears it.
        let limb: Vec3 = members[g][brushes.len()..].iter().map(|&i| high.instances[i].0.transform_vector3(Vec3::Y)).sum();
        let (c, axes) = axes(&points, limb.try_normalize());
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
        for p in &points {
            let q = Vec3::from_array(axes.map(|a| (*p - c).dot(a)));
            lo = lo.min(q);
            hi = hi.max(q);
        }
        frames.push((c, axes, lo, hi));
    }
    members.into_iter().enumerate().map(|(g, members)| {
        let (c, [a, b, d], lo, hi) = frames[g];
        let pair = [(a, b, d, 0, 1), (a, d, b, 0, 2)].map(|(u, v, n, i, j)| {
            let size = [(hi[i] - lo[i]).max(0.02), (hi[j] - lo[j]).max(0.02)];
            Card { corner: c + u * lo[i] + v * lo[j], u, v, n, size, rect: [0; 4], tint: high.open(c) }
        });
        // Relative dimensions preserve small tufts. The same size spray can
        // hold two sparse twigs or a whole mass of needles. Match density too.
        let extent = (hi - lo).max(Vec3::splat(0.02));
        let density = groups[g].len() as f32 / (extent.x * (extent.y + extent.z));
        let shape = Vec4::new(extent.x.ln(), extent.y.ln(), extent.z.ln(), 0.43 * density.ln());
        Spray { owner, members, pair, shape }
    }).collect()
}

// Draw one atlas per species and tier, with candidates from every exposure.
/// How much light reaches each texel of a spray past the needles in front of
/// it, around a mean of one. Without it a dense spray is a single flat green:
/// the card has one plane to light, so the gaps between needles must be in its
/// colours. `depth`: metres behind the card and coverage, row by row.
fn needle_light(depth: &[Option<(f32, f32)>], columns: usize, texel: f32) -> Vec<f32> {
    // Neighbouring needles, the twigs they sit on, then whole shoots: reach in
    // metres, how steeply depth counts and how dark it gets. A game draws the
    // nearest trees at about a centimetre a pixel, where only shoots are left
    // to tell a branch from a flat leaf.
    const SCALES: [(f32, f32, f32); 3] = [(0.02, 1., 1.), (0.06, 2., 1.2), (0.16, 3., 1.2)];
    let rows = depth.len() / columns.max(1);
    let mut light = vec![1f32; depth.len()];
    for (reach, steep, dark) in SCALES {
        let r = (reach / texel).round().max(1.) as isize;
        let step = (r / 4).max(1);
        for (i, light) in light.iter_mut().enumerate() {
            let Some((z, _)) = depth[i] else { continue };
            let (x, y) = ((i % columns) as isize, (i / columns) as isize);
            let (mut blocked, mut weight) = (0., 0.);
            for dy in (-r..=r).step_by(step as usize) {
                for dx in (-r..=r).step_by(step as usize) {
                    let away = dx * dx + dy * dy;
                    if away == 0 || away > r * r {
                        continue;
                    }
                    weight += 1.;
                    let (u, v) = (x + dx, y + dy);
                    if u < 0 || v < 0 || u >= columns as isize || v >= rows as isize {
                        continue;
                    }
                    if let Some((front, cover)) = depth[v as usize * columns + u as usize] {
                        // The part of the sky this neighbour hides.
                        let rise = ((z - front) / ((away as f32).sqrt() * texel)).max(0.) * steep;
                        blocked += cover * rise / (1. + rise * rise).sqrt();
                    }
                }
            }
            *light *= (1. - blocked / f32::max(weight, 1.)).max(0.).powf(dark);
        }
    }
    // The spray as a whole keeps its colour, so far trees and other tiers match.
    let (sum, cover) = depth.iter().zip(&light).filter_map(|(d, l)| d.map(|(_, k)| (l * k, k)))
        .fold((0., 0.), |a, b| (a.0 + b.0, a.1 + b.1));
    if sum > 0. {
        // Few levels keep the PNG small; the steps vanish among the needles.
        light.iter_mut().for_each(|l| *l = (*l * cover / sum * 10.).round() * 0.1);
    }
    light
}

// Each tree uses its own centre, orientation, skew and shade for every spray.
fn bake_family(trees: Vec<(&High, Mesh, usize)>, side: usize, textures: usize) -> Vec<Baked> {
    let sprays: Vec<_> = trees.iter().enumerate()
        .flat_map(|(i, (high, _, budget))| sprays(high, i, *budget)).collect();
    let shapes: Vec<_> = sprays.iter().map(|s| s.shape).collect();
    let (chosen, of) = if textures == 0 {
        ((0..sprays.len()).collect(), (0..sprays.len()).collect())
    } else {
        kinds(&shapes, textures)
    };
    let mut cards: Vec<Card> = chosen.iter().flat_map(|&g| sprays[g].pair).collect();
    // Give detailed broadleaf masks room to rotate inside their own UVs.
    // Keep the original one-texel packing gutter outside the transparent rim.
    let rim = if side == 2048 && matches!(trees[0].0.brush, Some((_, true))) {
        // A custom --cards run may request a unique tile for every spray.
        // Leave room for at least one source texel and its outer gutters
        // per tile, or increasing the texel size could never finish packing.
        let across = (cards.len() as f64).sqrt().ceil() as usize;
        let available = (side / across.max(1)).saturating_sub(3) / 2;
        (WIND_RIM * side / WIND_SIZE as usize).min(available)
    } else { 0 };
    // One texel size for the whole tree: the largest that fits the atlas.
    let area: f32 = cards.iter().map(|c| c.size[0] * c.size[1]).sum();
    let mut texel = (area / (0.8 * (side * side) as f32)).sqrt();
    loop {
        let mut order: Vec<usize> = (0..cards.len()).collect();
        let dims: Vec<[usize; 2]> = cards.iter()
            .map(|c| c.size.map(|s| (s / texel).ceil() as usize + 2 * (1 + rim))).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(dims[i][1]));
        let (mut x, mut y, mut shelf, mut fits) = (0, 0, 0, true);
        for &i in &order {
            if x + dims[i][0] > side {
                x = 0;
                y += shelf;
                shelf = 0;
            }
            if dims[i][0] > side || y + dims[i][1] > side {
                fits = false;
                break;
            }
            cards[i].rect = [x + 1, y + 1, dims[i][0] - 2, dims[i][1] - 2];
            x += dims[i][0];
            shelf = shelf.max(dims[i][1]);
        }
        if fits {
            break;
        }
        texel *= 1.05;
    }
    let wind = (side == 2048 && trees[0].0.brush.is_some())
        .then(|| image::RgbaImage::from_pixel(WIND_SIZE, WIND_SIZE, image::Rgba(RIGID)));
    let mut atlas = Atlas { side, rgba: vec![[0.; 4]; side * side], normal: vec![Vec3::ZERO; side * side], texel, wind };
    const SS: usize = 4;
    for (index, card) in cards.iter().enumerate() {
        let spray = &sprays[chosen[index / 2]];
        let high = trees[spray.owner].0;
        let (w, h) = (card.rect[2] * SS, card.rect[3] * SS);
        let mut raster = Raster::new(w, h);
        let mut colour = vec![[0f32; 3]; w * h];
        let mut normal = vec![Vec3::ZERO; w * h];
        let mut hits = atlas.wind.as_ref().map(|_| vec![RIGID; w * h]);
        let scale = SS as f32 / texel;
        let inset = SS * rim;
        for &i in &spray.members {
            // A shared texture keeps only the twigs that run along the limb:
            // a fork's side twig points where no other group has one.
            let (m, _, _, needles, _) = high.instances[i];
            if textures != 0 && !needles && m.transform_vector3(Vec3::Y).normalize_or_zero().dot(card.u) < 0.9 {
                continue;
            }
            let project = |p: Vec3| {
                let q = p - card.corner;
                Vec3::new(q.dot(card.u) * scale + inset as f32, q.dot(card.v) * scale + inset as f32, -q.dot(card.n))
            };
            high.each(i, |p, n, vertex| {
                let s = p.map(project);
                let blade = hits.as_ref().and_then(|_| high.blade(i, vertex))
                    .map(|(base, length, phase)| (project(base).truncate(), length, phase));
                let albedo = high.tone(i);
                // Normals are kept in the card's frame, so another group can wear them.
                let n = n.map(|n| Vec3::new(n.dot(card.u), n.dot(card.v), n.dot(card.n)));
                raster.tri(s, |at, b| {
                    // Twig geometry can extend beyond the fitted blade box.
                    if inset > 0 && !needles && (!(inset..w - inset).contains(&(at % w))
                        || !(inset..h - inset).contains(&(at / w))) { return false; }
                    colour[at] = albedo;
                    normal[at] = n[0] * b[0] + n[1] * b[1] + n[2] * b[2];
                    if let Some(hits) = &mut hits {
                        hits[at] = blade.map_or(RIGID, |(base, length, phase)| {
                            let point = Vec2::new((at % w) as f32 + 0.5, (at / w) as f32 + 0.5);
                            wind_pixel((point - base) / (side * SS) as f32, length, phase)
                        });
                    }
                    true
                });
            });
        }
        if let (Some(wind), Some(hits)) = (&mut atlas.wind, hits) {
            wind_tile(wind, side, card.rect, &raster, &hits);
        }
        let [columns, rows] = [card.rect[2], card.rect[3]];
        let mut depth = vec![None; columns * rows];
        for y in 0..rows {
            for x in 0..columns {
                let (mut c, mut n, mut k) = ([0f32; 3], Vec3::ZERO, 0);
                let mut z = 0.;
                for sy in 0..SS {
                    for sx in 0..SS {
                        let at = (y * SS + sy) * w + x * SS + sx;
                        if raster.z[at].is_finite() {
                            for j in 0..3 {
                                c[j] += colour[at][j];
                            }
                            n += normal[at];
                            z += raster.z[at];
                            k += 1;
                        }
                    }
                }
                let cover = 1. / (SS * SS) as f32;
                let at = (card.rect[1] + y) * side + card.rect[0] + x;
                atlas.rgba[at] = [c[0] * cover, c[1] * cover, c[2] * cover, k as f32 * cover];
                atlas.normal[at] = n * cover;
                depth[y * columns + x] = (k > 0).then(|| (z / k as f32, k as f32 * cover));
            }
        }
        for (i, light) in needle_light(&depth, columns, texel).into_iter().enumerate() {
            let at = (card.rect[1] + i / columns) * side + card.rect[0] + i % columns;
            for c in &mut atlas.rgba[at][..3] {
                *c *= light;
            }
        }
    }
    let atlas = std::rc::Rc::new(atlas);
    let mut placed = vec![Vec::new(); trees.len()];
    for (mut spray, kind) in sprays.into_iter().zip(of) {
        for (k, card) in spray.pair.iter_mut().enumerate() {
            card.rect = cards[kind * 2 + k].rect;
            if rim > 0 { card.pad(rim); }
        }
        placed[spray.owner].extend(spray.pair);
    }
    trees.into_iter().zip(placed).map(|((_, wood, _), placed)| Baked {
        groups: placed.len() / 2, cards: placed, atlas: atlas.clone(), wood, textures: cards.len(),
    }).collect()
}

#[test]
fn needles_shade_what_lies_behind_them_and_keep_the_mean() {
    // A ridge of needles every fourth column, 2 cm in front of the rest.
    let depth: Vec<_> = (0..32 * 32).map(|i| Some((if i % 4 == 0 { 0. } else { 0.02 }, 1.))).collect();
    let light = needle_light(&depth, 32, 0.005);
    let at = |x: usize| light[16 * 32 + x];
    assert!(at(16) > at(18) * 1.3, "{} {}", at(16), at(18));
    let mean = light.iter().sum::<f32>() / light.len() as f32;
    assert!((mean - 1.).abs() < 0.03, "{mean}");
    // A flat sheet has nothing to shade.
    assert!(needle_light(&vec![Some((0., 1.)); 256], 16, 0.005).iter().all(|l| (l - 1.).abs() < 1e-5));
}

#[test]
fn sharing_textures_preserves_each_sprays_shape() {
    let high = High::grow("pine", 8, 18, 1.).unwrap();
    let shared = bake(&high, Mesh::default(), 48, 128, 2);
    let unique = bake(&high, Mesh::default(), 48, 128, 0);
    assert!(shared.textures < unique.textures);
    assert_eq!(shared.cards.len(), unique.cards.len());
    for (a, b) in shared.cards.iter().zip(&unique.cards) {
        assert_eq!((a.corner, a.u, a.v, a.size, a.tint), (b.corner, b.u, b.v, b.size, b.tint));
    }
}

#[test]
fn fitted_leaves_keep_area_and_card_scale() {
    for (species, scale) in [("english_oak", 0.44), ("silver_birch", 0.9), ("pine", 0.6), ("spruce", 0.7)] {
        let (_, mut look, _) = profile(species).unwrap();
        let before = look;
        standard_blades(&mut look, scale);
        if look.leaf > 0. {
            let area = |l: super::Look| l.needle_length.powi(2) * l.brush_needles as f32;
            assert!((area(look) / area(before) - 1.).abs() < 0.05);
            assert!((look.needle_length * scale - before.needle_length * 0.95).abs() < 1e-6);
        } else {
            assert_eq!(before.needle_length, look.needle_length);
            assert_eq!(before.brush_needles, look.brush_needles);
        }
    }
    let mut card = Card { corner: Vec3::ZERO, u: Vec3::X, v: Vec3::Y, n: Vec3::Z,
        size: [0.6, 0.3], rect: [1, 1, 332, 182], tint: 1. };
    card.pad(16);
    assert!(card.corner.distance(Vec3::new(-0.032, -0.032, 0.)) < 1e-6);
    assert!((card.size[0] - 0.664).abs() < 1e-6 && (card.size[1] - 0.364).abs() < 1e-6);
    assert!(WIND_RIM as f32 / WIND_SIZE as f32 >= 0.0075);
}

#[test]
fn blade_wind_uses_one_pivot_and_phase_per_tetrahedron() {
    for species in ["silver_birch", "spruce"] {
        let high = High::grow(species, 8, 18, 1.).unwrap();
        let i = high.instances.iter().position(|inst| inst.3).unwrap();
        let (m, _, part, ..) = high.instances[i];
        let pos = &high.parts[part as usize].0;
        let first = if species == "spruce" { 6 * 8 } else { 0 };
        let axis = high.blade(i, first).unwrap();
        let base = if first == 0 { pos[0] } else {
            assert!(high.blade(i, first - 1).is_none());
            (pos[first] + pos[first + 1] + pos[first + 2]) / 3.
        };
        assert_eq!(axis.0, m.transform_point3(base));
        assert!(axis.1 > 0.);
        for corner in 1..4 {
            assert_eq!(high.blade(i, first + corner), Some(axis));
        }
        assert_ne!(high.blade(i, first + 4).unwrap().2, axis.2);
    }
}

#[test]
fn wind_preserves_phase_and_pads_only_inside_each_tile() {
    let a = wind_pixel(Vec2::new(0.012, -0.012), 0.08, 0.25);
    assert_eq!(a, [177, 79, 128, 64]);
    let b = wind_pixel(Vec2::ZERO, 0.25, 0.75);
    assert_eq!(b, [128, 128, 255, 191]);
    // Four source samples per axis in one output pixel. Two blades share
    // the footprint, with a twig between it and the empty edge of the card.
    let mut image = image::RgbaImage::from_pixel(8, 8, image::Rgba(RIGID));
    let mut raster = Raster::new(24, 4);
    let mut hits = vec![RIGID; 24 * 4];
    for (x, y, value) in [(0, 0, b), (1, 1, a), (17, 1, RIGID)] {
        let at = y * 24 + x;
        raster.z[at] = 0.;
        hits[at] = value;
    }
    wind_tile(&mut image, 32, [4, 4, 24, 4], &raster, &hits);
    let row: Vec<_> = (0..8).map(|x| image.get_pixel(x, 1).0).collect();
    assert_eq!(row, [RIGID, a, a, a, RIGID, RIGID, RIGID, RIGID]);
    assert!(image.rows().next().unwrap().all(|p| p.0 == RIGID));
    raster.z[24 + 17] = f32::INFINITY;
    wind_tile(&mut image, 32, [4, 4, 24, 4], &raster, &hits);
    assert_eq!(image.get_pixel(5, 1).0, a);
    assert_eq!(image.get_pixel(6, 1).0, RIGID);
}

struct Camera {
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
    focal: f32,
    w: usize,
    h: usize,
}
impl Camera {
    fn look(eye: Vec3, target: Vec3, fov: f32, w: usize, h: usize) -> Self {
        let forward = (target - eye).normalize();
        let right = forward.cross(Vec3::Y).normalize();
        Self { eye, right, up: right.cross(forward), forward, focal: 0.5 * h as f32 / (0.5 * fov).tan(), w, h }
    }
    fn project(&self, p: Vec3) -> Option<Vec3> {
        let v = p - self.eye;
        let z = v.dot(self.forward);
        (z > 0.05).then(|| Vec3::new(0.5 * self.w as f32 + v.dot(self.right) / z * self.focal, 0.5 * self.h as f32 - v.dot(self.up) / z * self.focal, z))
    }
    fn triangle(&self, p: [Vec3; 3]) -> Option<[Vec3; 3]> {
        Some([self.project(p[0])?, self.project(p[1])?, self.project(p[2])?])
    }
}

struct Frame {
    raster: Raster,
    colour: Vec<[f32; 3]>,
}
impl Frame {
    fn new(camera: &Camera) -> Self {
        Self { raster: Raster::new(camera.w, camera.h), colour: vec![[0.; 3]; camera.w * camera.h] }
    }
    fn mesh(&mut self, camera: &Camera, mesh: &Mesh, colours: &[[f32; 3]]) {
        for (face, t) in mesh.indices.chunks_exact(3).enumerate() {
            let p = [0, 1, 2].map(|k| Vec3::from_array(mesh.positions[t[k] as usize]));
            let n = [0, 1, 2].map(|k| Vec3::from_array(mesh.normals[t[k] as usize]));
            let albedo = colours[mesh.tones.get(face).copied().unwrap_or(0) as usize % colours.len()];
            let Some(s) = camera.triangle(p) else { continue };
            let colour = &mut self.colour;
            self.raster.tri(s, |at, b| {
                colour[at] = lit(albedo, (n[0] * b[0] + n[1] * b[1] + n[2] * b[2]).normalize_or(Vec3::Y));
                true
            });
        }
    }
    fn high(&mut self, camera: &Camera, high: &High) {
        for i in 0..high.instances.len() {
            high.each(i, |p, n, _| {
                let Some(s) = camera.triangle(p) else { return };
                let albedo = high.albedo(i, p[0]);
                let colour = &mut self.colour;
                self.raster.tri(s, |at, b| {
                    colour[at] = lit(albedo, (n[0] * b[0] + n[1] * b[1] + n[2] * b[2]).normalize_or(Vec3::Y));
                    true
                });
            });
        }
    }
    fn cards(&mut self, camera: &Camera, baked: &Baked) {
        for (id, card) in baked.cards.iter().enumerate() {
            let corners = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
            let world = corners.map(|c: [f32; 2]| card.corner + card.u * card.size[0] * c[0] + card.v * card.size[1] * c[1]);
            // The texture holds the side its normal looks at; from behind, the
            // same needles are seen from their other side.
            let facing = if (camera.eye - world[0]).dot(card.n) < 0. { -1. } else { 1. };
            for t in [[0, 1, 2], [0, 2, 3]] {
                let Some(s) = camera.triangle(t.map(|k| world[k])) else { continue };
                let colour = &mut self.colour;
                self.raster.tri(s, |at, b| {
                    // Perspective-correct position on the card.
                    let w = [b[0] / s[0].z, b[1] / s[1].z, b[2] / s[2].z];
                    let sum = w[0] + w[1] + w[2];
                    let uv = (0..3).fold([0f32; 2], |uv, k| [uv[0] + corners[t[k]][0] * w[k] / sum, uv[1] + corners[t[k]][1] * w[k] / sum]);
                    let (albedo, alpha, n) = baked.atlas.sample(card.rect, uv[0] * card.rect[2] as f32, uv[1] * card.rect[3] as f32);
                    if alpha <= hash(at as u32, id as u32) {
                        return false;
                    }
                    colour[at] = lit(albedo.map(|c| c * card.tint), (card.u * n.x + card.v * n.y + card.n * n.z * facing).normalize_or(Vec3::Y));
                    true
                });
            }
        }
    }
    /// Box-filter `ss` x `ss` samples to one sRGB pixel over a plain sky and ground.
    fn save(&self, camera: &Camera, ss: usize, path: &Path) -> Result<(), String> {
        let (w, h) = (camera.w / ss, camera.h / ss);
        let mut image = image::RgbImage::new(w as u32, h as u32);
        for y in 0..h {
            for x in 0..w {
                let mut c = [0f32; 3];
                for sy in 0..ss {
                    for sx in 0..ss {
                        let at = (y * ss + sy) * camera.w + x * ss + sx;
                        let sample = if self.raster.z[at].is_finite() {
                            self.colour[at]
                        } else {
                            let ray = camera.forward * camera.focal + camera.right * ((x * ss + sx) as f32 - 0.5 * camera.w as f32) - camera.up * ((y * ss + sy) as f32 - 0.5 * camera.h as f32);
                            let up = ray.normalize().y;
                            if up < 0. { [0.16, 0.19, 0.11] } else { let t = up.sqrt(); [0.62 - 0.3 * t, 0.72 - 0.22 * t, 0.86 - 0.08 * t] }
                        };
                        for k in 0..3 {
                            c[k] += sample[k];
                        }
                    }
                }
                image.put_pixel(x as u32, y as u32, image::Rgb(c.map(|v| ((v / (ss * ss) as f32).clamp(0., 1.).powf(1. / 2.2) * 255.) as u8)));
            }
        }
        image.save(path).map_err(|e| e.to_string())
    }
}

/// Baked once and downloaded often, so as small as PNG gets.
fn save_png(image: &image::RgbaImage, path: &Path) -> Result<(), String> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let file = std::io::BufWriter::new(fs::File::create(path).map_err(|e| e.to_string())?);
    image.write_with_encoder(PngEncoder::new_with_quality(file, CompressionType::Best, FilterType::Adaptive)).map_err(|e| e.to_string())
}

/// The tier as a game loads it: `PATH.json` holds the wood and the card
/// quads, `PATH.png` their atlas for an alpha test at one half.
fn export_atlas<'a>(atlas: &Atlas, cards: impl Iterator<Item = &'a Card>, path: &Path) -> Result<(), String> {
    let side = atlas.side;
    // A needle covers a fraction of a texel, and a cutoff would drop it
    // whole. Each texel is opaque with its coverage as the chance, so a
    // spray keeps its mean coverage at the base level and down the mips.
    let mut image = image::RgbaImage::new(side as u32, side as u32);
    let mut written = std::collections::BTreeSet::new();
    for card in cards {
        if !written.insert(card.rect) {
            continue;
        }
        let [x0, y0, w, h] = card.rect;
        let texels = || (0..h).flat_map(move |y| (0..w).map(move |x| (y0 + y) * side + x0 + x));
        // Empty texels take the card's mean colour, so filtering never
        // pulls a needle's edge towards black.
        let sum = texels().fold([0f32; 4], |a, i| std::array::from_fn(|k| a[k] + atlas.rgba[i][k]));
        let mean = [0, 1, 2].map(|k| sum[k] / sum[3].max(1e-6));
        for i in texels() {
            let p = atlas.rgba[i];
            let c = if p[3] > 1e-3 { [p[0] / p[3], p[1] / p[3], p[2] / p[3]] } else { mean };
            let c = c.map(|v| (v.clamp(0., 1.).powf(1. / 2.2) * 255.) as u8);
            let opaque = p[3] > hash(i as u32, 0x51ed);
            image.put_pixel((i % side) as u32, (i / side) as u32, image::Rgba([c[0], c[1], c[2], if opaque { 255 } else { 0 }]));
        }
    }
    if let Some(wind) = &atlas.wind {
        let mut name = path.as_os_str().to_owned();
        name.push("-wind.png");
        save_png(wind, Path::new(&name))?;
    }
    save_png(&image, &path.with_extension("png"))
}

fn export(baked: &Baked, bark: [f32; 3], path: &Path) -> Result<(), String> {
    let side = baked.atlas.side;
    let (mut positions, mut uvs, mut indices, mut tints) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for card in &baked.cards {
        let base = positions.len() as u32;
        for c in [[0f32, 0.], [1., 0.], [1., 1.], [0., 1.]] {
            positions.push((card.corner + card.u * card.size[0] * c[0] + card.v * card.size[1] * c[1]).to_array());
            uvs.push([(card.rect[0] as f32 + c[0] * card.rect[2] as f32) / side as f32, (card.rect[1] as f32 + c[1] * card.rect[3] as f32) / side as f32]);
        }
        indices.extend([0, 1, 2, 0, 2, 3].map(|k| base + k));
        tints.push(card.tint);
    }
    let json = serde_json::json!({"wood": baked.wood, "bark": bark, "cards": {"positions": positions, "uvs": uvs, "indices": indices, "tints": tints}});
    fs::write(path.with_extension("json"), serde_json::to_vec(&json).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn fit(source: &mut super::Source, height: f32, radius: Option<f32>) -> Result<f32, String> {
    let top = source.leaves.iter().map(|p| p.pos.y + p.radius).chain(source.stems.iter().flatten().map(|n| n.pos.y)).fold(0., f32::max);
    let size = height / top;
    let natural = source.stems[0][0].radius * size;
    let root = radius.unwrap_or(natural);
    // Keep fine branches slim. Blend extra girth into the trunk below
    // the crown, where a grown sapling meets the game's collision root.
    source.fit(height, natural.min(root).max(root * 0.60))?;
    let flare = root - source.stems[0][0].radius;
    for joint in &mut source.stems[0] {
        joint.radius += flare * (1.0 - joint.pos.y / (height * 0.24)).max(0.0).powi(2);
    }
    Ok(size)
}

#[derive(serde::Deserialize)]
struct Individual {
    seed: u64,
    age: u32,
    exposure: f32,
    gap: f32,
    // Age series can share an atlas without fitting every tree to adult size.
    height: Option<f32>,
    trunk_radius: Option<f32>,
}

#[derive(serde::Deserialize)]
struct Stand {
    species: String,
    height: f32,
    radius: f32,
    budgets: [usize; 2],
    trees: Vec<Individual>,
    // Optional source family for inspection alongside the two card tiers.
    source_name: Option<String>,
}

// Keep the exact standard-tier assembly before projection. A branch rest
// must remain rigid, so scale offsets between pivots and apply the uniform
// scale once to each attached primitive. This reproduces High's world
// matrices without expanding millions of individual blades into copies.
fn fitted_source(mut assembly: Assembly, size: f32, radius: f32) -> Assembly {
    for branch in &mut assembly.branches {
        branch.rest.w_axis = (branch.rest.w_axis.truncate() * size).extend(1.);
    }
    let scale = Mat4::from_scale(Vec3::splat(size));
    for instance in &mut assembly.instances {
        instance.rest = scale * instance.rest;
    }
    // Same plate width as the card tree. Preserve the finer limb material.
    for material in &mut assembly.materials {
        if material.layer == render::scene::BARK_LAYER && material.scale == 0.10 {
            material.scale = (radius * 0.40).clamp(0.01, 0.10);
        }
    }
    assembly
}

#[test]
fn source_preserves_projected_wood_and_blades() {
    for (species, seed, age) in [("silver_birch", 142, 7), ("spruce", 553, 8)] {
        let (rules, _, _) = profile(species).unwrap();
        let tree = plant_growth::grow_in_stand(&rules, age, seed, 0.94, 0.);
        let (high, assembly) = High::from_plant(species, age, seed, 0.67, Some(&tree), true).unwrap();
        let fitted = fitted_source(assembly, 0.67, 0.065);
        let poses = fitted.branch_transforms().unwrap();
        for (instance, reference) in fitted.instances.iter().zip(&high.instances) {
            let world = poses[instance.branch as usize] * instance.rest;
            assert!(world.abs_diff_eq(reference.0, 1e-5));
        }
        let source = render::vegetation_asset::CookedPlant::cook_source(&fitted).unwrap();
        let stats = source.stats();
        assert_eq!(stats.placements, high.instances.len());
        assert_eq!(stats.expanded_source_triangles, high.triangles());
        assert!(stats.branches > 1 && stats.primitive_meshes < stats.placements);
        assert!(fitted.materials.iter().all(|m| m.flags & render::scene::ALPHA_TEST == 0));
        assert!(high.instances.iter().any(|i| i.3));
    }
}

pub fn stand(config: &Path, out: &Path) -> Result<(), String> {
    let cfg: Stand = serde_json::from_slice(&fs::read(config).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let valid_size = |height: f32, radius: f32| (0.5..=50.).contains(&height) && (0.015..=1.5).contains(&radius);
    if !(1..=16).contains(&cfg.trees.len()) || !valid_size(cfg.height, cfg.radius)
        || !(48..=4000).contains(&cfg.budgets[0])
        || !(48..cfg.budgets[0]).contains(&cfg.budgets[1]) {
        return Err("unsupported woodland dimensions, count or budgets".into());
    }
    if let Some(name) = &cfg.source_name {
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') {
            return Err("invalid woodland source name".into());
        }
    }
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let grown = profile(&cfg.species);
    let mut trees = Vec::new();
    for (form, spec) in cfg.trees.iter().enumerate() {
        let height = spec.height.unwrap_or(cfg.height);
        let radius = spec.trunk_radius.unwrap_or(cfg.radius);
        if !(3..=100).contains(&spec.age) || !(0.0..=1.0).contains(&spec.exposure)
            || !spec.gap.is_finite() || !valid_size(height, radius) {
            return Err(format!("invalid age, light or dimensions for seed {}", spec.seed));
        }
        let plant = grown.as_ref().map(|(rules, ..)| plant_growth::grow_in_stand(rules, spec.age, spec.seed, spec.exposure, spec.gap));
        // Shrubs are recipes: they have a seed and an age, but no light to grow towards.
        let mut source = match (&plant, &grown) {
            (Some(plant), Some((rules, look, label))) => super::timber(plant, rules.fork > 0., look.needle_length, label),
            _ => super::recipe(&cfg.species, spec.age, spec.seed)?,
        };
        let size = fit(&mut source, height, Some(radius))?;
        let grow = |standard| High::from_plant(&cfg.species, spec.age, spec.seed, size, plant.as_ref(), standard);
        let (high, assembly) = grow(false)?;
        let (detailed, assembly) = if grown.as_ref().is_some_and(|(_, look, _)| look.leaf > 0.) {
            let (detail, blades) = grow(true)?;
            (Some(detail), blades)
        } else {
            (None, assembly)
        };
        if !high.instances.iter().any(|i| i.3) {
            return Err(format!("no foliage on {} seed {}", cfg.species, spec.seed));
        }
        if let Some(name) = &cfg.source_name {
            let plant = render::recipe_forest::cook_grown_assembly(&fitted_source(assembly, size, radius))?;
            let stats = plant.stats();
            eprintln!("{name} form {form}: {} joints, {} parts placed, {} source triangles",
                stats.branches, stats.placements, stats.expanded_source_triangles);
            plant.save(&out.join(format!("{name}-ages-a-{form}.cook")), woodland_source_key(name, form))?;
        }
        trees.push((high, source, detailed));
    }
    for (budget, side, count) in [(cfg.budgets[0], 2048, 20), (cfg.budgets[1], 1024, 10)] {
        let inputs = trees.iter().map(|(high, source, detailed)| {
            let high = if side == 2048 { detailed.as_ref().unwrap_or(high) } else { high };
            let trunk = wood(source, budget);
            let remaining = budget - trunk.indices.len() / 3;
            (high, trunk, remaining)
        }).collect();
        let baked = bake_family(inputs, side, count);
        export_atlas(&baked[0].atlas, baked.iter().flat_map(|b| &b.cards), &out.join(format!("cards-{budget}")))?;
        for (i, b) in baked.iter().enumerate() {
            export(b, trees[i].0.bark, &out.join(format!("cards-{budget}-{i}")))?;
        }
    }
    Ok(())
}

pub fn run(args: &[String]) -> Result<(), String> {
    let (args, radius) = match args {
        [rest @ .., flag, metres] if flag == "--radius" => {
            let r = metres.parse::<f32>().map_err(|e| e.to_string())?;
            if !(0.015..=1.5).contains(&r) {
                return Err("trunk radius outside supported range".into());
            }
            (rest, Some(r))
        }
        _ => (args, None),
    };
    if args.len() != 7 && args.len() != 9 {
        return Err("bake_woodland_tree --cards SPECIES SEED AGE HEIGHT STANDARD_TRIS PHONE_TRIS OUT_DIR [STANDARD_TEXTURES PHONE_TEXTURES] [--radius METRES]".into());
    }
    let kind = args[0].as_str();
    let number = |i: usize| args[i].parse::<f32>().map_err(|e| format!("{}: {e}", args[i]));
    let (seed, age, height) = (number(1)? as u64, number(2)? as u32, number(3)?);
    let budgets = [number(4)? as usize, number(5)? as usize];
    // Groups with textures of their own; the default shares 16 and 8 pairs.
    let textures = if args.len() == 9 { [number(7)? as usize, number(8)? as usize] } else { [16, 8] };
    let out = Path::new(&args[6]);
    fs::create_dir_all(out).map_err(|e| e.to_string())?;

    // The same fit as the closed-surface tiers, with the trunk scaled like the rest.
    let mut source = source(kind, age, seed)?;
    let size = fit(&mut source, height, radius)?;
    let high = High::grow(kind, age, seed, size)?;

    let mut stats = serde_json::json!({"species": kind, "seed": seed, "age": age, "height": height, "grown_triangles": high.triangles()});
    let mut variants: Vec<(String, Box<dyn Fn(&mut Frame, &Camera)>)> = Vec::new();
    let high = std::rc::Rc::new(high);
    {
        let high = high.clone();
        variants.push(("grown".into(), Box::new(move |f, c| f.high(c, &high))));
    }
    for ((budget, side), textures) in budgets.into_iter().zip([2048usize, 1024]).zip(textures) {
        let trunk = wood(&source, budget);
        let wood_triangles = trunk.indices.len() / 3;
        let detailed = (side == 2048 && matches!(high.brush, Some((_, true))))
            .then(|| High::from_plant(kind, age, seed, size, None, true)).transpose()?.map(|(high, _)| high);
        let baked = std::rc::Rc::new(bake(detailed.as_ref().unwrap_or(&high), trunk, budget - wood_triangles, side, textures));
        let mut rgba = image::RgbaImage::new(side as u32, side as u32);
        for (i, p) in baked.atlas.rgba.iter().enumerate() {
            let a = p[3].max(1e-6);
            let c = [p[0] / a, p[1] / a, p[2] / a].map(|v| (v.clamp(0., 1.).powf(1. / 2.2) * 255.) as u8);
            rgba.put_pixel((i % side) as u32, (i / side) as u32, image::Rgba([c[0], c[1], c[2], (p[3].clamp(0., 1.) * 255.) as u8]));
        }
        rgba.save(out.join(format!("atlas-{budget}.png"))).map_err(|e| e.to_string())?;
        export_atlas(&baked.atlas, baked.cards.iter(), &out.join(format!("cards-{budget}")))?;
        export(&baked, high.bark, &out.join(format!("cards-{budget}")))?;
        stats[format!("cards_{budget}")] = serde_json::json!({"triangles": wood_triangles + baked.cards.len() * 2, "wood_triangles": wood_triangles,
            "cards": baked.cards.len(), "groups": baked.groups, "textures": baked.textures, "atlas": side, "texel_mm": baked.atlas.texel * 1000.});
        let closed = std::rc::Rc::new(tier(&source, budget));
        stats[format!("closed_{budget}")] = serde_json::json!({"triangles": (closed.wood.indices.len() + closed.foliage.indices.len()) / 3});
        let (bark, tones) = (high.bark, high.tones);
        variants.push((format!("cards-{budget}"), Box::new(move |f, c| {
            f.mesh(c, &baked.wood, &[bark]);
            f.cards(c, &baked);
        })));
        variants.push((format!("closed-{budget}"), Box::new(move |f, c| {
            f.mesh(c, &closed.wood, &[bark]);
            f.mesh(c, &closed.foliage, &tones);
        })));
    }

    const SS: usize = 3;
    let heading = Vec3::new(0.86, 0., 0.51);
    // Close: a brush group on the camera's side of the lower crown.
    let low = high.instances.iter().enumerate().filter(|(_, i)| i.3).map(|(i, _)| high.centre(i))
        .filter(|p| p.y < height * 0.55).max_by(|a, b| a.dot(heading).total_cmp(&b.dot(heading))).unwrap_or(Vec3::Y * height * 0.5);
    let views = [
        ("far", Camera::look(heading * height * 1.55 + Vec3::Y * height * 0.42, Vec3::Y * height * 0.5, 0.75, 560 * SS, 900 * SS)),
        ("mid", Camera::look(heading * height * 0.62 + Vec3::Y * height * 0.5, Vec3::Y * height * 0.55 + heading * high.crown_radius * 0.3, 0.75, 560 * SS, 900 * SS)),
        ("close", Camera::look(low + heading * 2.2 + Vec3::Y * 0.5, low - heading * 0.3, 0.75, 560 * SS, 900 * SS)),
    ];
    for (view, camera) in &views {
        for (name, draw) in &variants {
            let mut frame = Frame::new(camera);
            draw(&mut frame, camera);
            frame.save(camera, SS, &out.join(format!("{view}-{name}.png")))?;
            // Share of the picture the tree covers: how much of the grown tree's mass a tier keeps.
            let covered = frame.raster.z.iter().filter(|z| z.is_finite()).count() as f64 / frame.raster.z.len() as f64;
            stats[format!("cover_{view}")][name.as_str()] = serde_json::json!((covered * 1e4).round() / 1e4);
        }
    }
    fs::write(out.join("stats.json"), serde_json::to_vec_pretty(&stats).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}
