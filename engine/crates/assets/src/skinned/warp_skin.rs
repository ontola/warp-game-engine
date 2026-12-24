//! A person's facial skin, grown from their seed over the shared hm08 face:
//! pores and the fine lines between them, lip creases, freckles, moles and
//! uneven redness, as an albedo and a normal map. The relief is a function
//! of the point on the head (not of the UV), so it crosses UV seams unbroken
//! and keeps its true size wherever the unwrap stretches.
use glam::{Vec2, Vec3};
use image::RgbaImage;
use render::humans::BodyVertex;

/// The face surface's material in the cooked body.
pub(super) const FACE: u32 = 11;
/// Metres per unit of the normalized body, for sizing skin features.
pub(super) const METRES: f32 = 1.75;

// hm08 splits the throat from the face at the jaw. Identify the neck
// island in the original body UVs, which survive fitting and aging. Test
// whole triangles so the transition under the shirt never stretches a UV.
pub(super) fn neck_vertex(v: &BodyVertex) -> bool {
    v.material == 4 && (0.23..0.53).contains(&v.uv[0]) && v.uv[1] < 0.18
}

pub(super) fn neck(tri: [&BodyVertex; 3]) -> bool {
    tri.into_iter().all(neck_vertex)
}

// Unused upper left of the face tile, with room for mip filtering.
pub(super) fn neck_uv([u, v]: [f32; 2]) -> [f32; 2] {
    [0.016 + (u - 0.23) * 0.85, 0.016 + (v - 0.02) * 0.625]
}

pub(super) struct Maps {
    pub albedo: RgbaImage,
    pub normal: RgbaImage,
}

/// Make-up a game asks for: colours (sRGB), how much of them covers the skin,
/// and a line along the lashes.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Paint {
    pub lips: Option<Vec3>,
    pub lids: Option<Vec3>,
    pub cheeks: Option<Vec3>,
    pub cover: f32,
    pub liner: f32,
    /// What the face's tint is brought up by, for pigments lighter than the
    /// skin (sRGB); the texture is painted that much darker.
    pub lift: Option<Vec3>,
}

/// What varies between people beyond tone, all drawn from the seed.
#[derive(Clone, Copy, Debug)]
pub(super) struct Traits {
    pub seed: u32,
    /// 0 young adult to 1 old: deeper lines, rougher relief, more spots.
    pub age: f32,
    /// How lined the skin is and how far the face has come down, as `age`
    /// makes them unless a game asks otherwise.
    pub lines: f32,
    pub sag: f32,
    /// Sun spots, 0 to 1, where they are not the age's.
    pub spots: Option<f32>,
    /// How thick the brows are, 0 to 1.
    pub brows: f32,
    /// 0 none to 1 heavily freckled.
    pub freckles: f32,
    /// How unevenly red the skin is (cheeks, nose, ears).
    pub flush: f32,
    /// 0 dark to 1 fair: fair skin shows redness and freckles more.
    pub fair: f32,
    pub makeup: bool,
    /// 0 dry and matt to 1 oily.
    pub shine: f32,
    /// The dark ring round the iris, 0 to 1; it fades with the years.
    pub ring: f32,
    /// The pupil's radius, in radii of the iris.
    pub pupil: f32,
    /// Vessels in the white of the eye, 0 to 1.
    pub veins: f32,
    /// The iris (sRGB), where it is not the seed's.
    pub iris: Option<Vec3>,
    /// The person's left one, where it differs.
    pub left_iris: Option<Vec3>,
    /// What is painted on the face.
    pub paint: Paint,
}

impl Traits {
    pub fn new(seed: u32, fair: f32) -> Self {
        let roll = |k: u32| hash(seed ^ k.wrapping_mul(0x9e37_79b9)) as f32 / u32::MAX as f32;
        // Most people have few freckles; a few have many.
        let freckles = (roll(1).powi(3) * (0.35 + 0.65 * fair)).clamp(0., 1.);
        let age = roll(2).powf(1.4);
        Self { seed, age, lines: age, sag: age, spots: None, brows: 0.12 + 0.6 * roll(8), freckles, flush: 0.4 + 0.6 * roll(3), fair, makeup: false,
            shine: 0.25 + 0.5 * roll(4), ring: 0.2 + 0.8 * roll(5), pupil: 0.31 + 0.13 * roll(6), veins: roll(7).powi(2), iris: None, left_iris: None, paint: Paint::default() }
    }

    /// The age in years these traits stand for, and the traits at an age.
    pub fn years(&self) -> f32 {
        18. + 60. * self.age
    }
    pub fn aged(self, years: f32) -> Self {
        let age = ((years - 18.) / 60.).clamp(0., 1.);
        // An old pupil opens less, and the ring round an old iris pales.
        Self { age, lines: age, sag: age, ring: self.ring * (1. - 0.6 * age), pupil: self.pupil - 0.05 * age, veins: self.veins.max(0.35 * age), ..self }
    }
    /// What a game asks for in place of the seed's own.
    pub fn asked(self, look: &super::Look) -> Self {
        Self {
            flush: look.redness.map_or(self.flush, |r| 1.6 * r),
            freckles: look.freckles.unwrap_or(self.freckles),
            shine: look.shine.unwrap_or(self.shine),
            ring: look.ring.unwrap_or(self.ring),
            pupil: look.pupil.map_or(self.pupil, |p| 0.16 + 0.40 * p),
            veins: look.veins.unwrap_or(self.veins),
            iris: look.eyes.map(Vec3::from),
            left_iris: look.left_eye.map(Vec3::from),
            paint: Paint {
                lips: look.lipstick.map(Vec3::from), lids: look.eyeshadow.map(Vec3::from), cheeks: look.blush.map(Vec3::from),
                cover: look.makeup.unwrap_or(0.6), liner: look.eyeliner.unwrap_or(0.), lift: None,
            },
            lines: look.wrinkles.map_or(self.lines, |w| 1.15 * w.powf(0.7)),
            sag: look.sag.unwrap_or(self.sag),
            spots: look.spots,
            brows: look.brows.unwrap_or(self.brows),
            ..self
        }
    }
}

pub(super) fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

pub(super) fn hash3(c: [i32; 3], seed: u32) -> u32 {
    hash(
        (c[0] as u32).wrapping_mul(0x8da6_b343)
            ^ (c[1] as u32).wrapping_mul(0xd816_3841)
            ^ (c[2] as u32).wrapping_mul(0xcb1a_b31f)
            ^ seed,
    )
}

pub(super) fn unit(h: u32) -> f32 {
    (h & 0xff_ffff) as f32 / 16_777_216.
}

pub(super) fn smooth(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Distances to the nearest and second nearest feature point, and the
/// nearest point's hash, for cells of `cell` metres.
fn worley(p: Vec3, cell: f32, seed: u32) -> (f32, f32, u32) {
    let q = p / cell;
    let base = q.floor();
    let (mut f1, mut f2, mut id) = (f32::MAX, f32::MAX, 0);
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let c = [base.x as i32 + dx, base.y as i32 + dy, base.z as i32 + dz];
                let h = hash3(c, seed);
                let point = Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32)
                    + Vec3::new(unit(h), unit(hash(h)), unit(hash(h ^ 0x5bd1_e995)));
                let d = point.distance_squared(q);
                if d < f1 {
                    (f2, f1, id) = (f1, d, h);
                } else if d < f2 {
                    f2 = d;
                }
            }
        }
    }
    (f1.sqrt() * cell, f2.sqrt() * cell, id)
}

/// Smooth value noise in -1..1 with features of `cell` metres.
pub(super) fn noise(p: Vec3, cell: f32, seed: u32) -> f32 {
    let q = p / cell;
    let base = q.floor();
    let f = q - base;
    let w = f * f * (Vec3::splat(3.) - 2. * f);
    let corner = |dx: i32, dy: i32, dz: i32| {
        unit(hash3([base.x as i32 + dx, base.y as i32 + dy, base.z as i32 + dz], seed)) * 2. - 1.
    };
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let x = |dy, dz| lerp(corner(0, dy, dz), corner(1, dy, dz), w.x);
    let y = |dz| lerp(x(0, dz), x(1, dz), w.y);
    lerp(y(0), y(1), w.z)
}

/// Where on the head a texel lies.
#[derive(Clone, Copy)]
struct Texel {
    /// Metres from the point between the eyes: x to the person's left, y
    /// up, z out of the face.
    p: Vec3,
    n: Vec3,
    /// How far the point travels when the eye closes, metres: most at the
    /// rim of the upper lid.
    lid: f32,
    travel: Vec3,
    /// How much of its surroundings it sees (`warp_light`).
    open: f32,
    /// How much of it faces the eye when that is shut, for a lid.
    inner: f32,
}

/// Rasterize a band in global UV coordinates, retaining triangle order at overlaps.
fn unwrap_rows(body: &[BodyVertex], indices: &[u32], eyes: Vec3, size: usize, first: usize, open: &[[f32; 2]], texels: &mut [Option<Texel>]) {
    texels.fill(None);
    let end = first + texels.len() / size;
    let s = size as f32;
    for tri in indices.chunks_exact(3) {
        let v = [0, 1, 2].map(|k| &body[tri[k] as usize]);
        let is_neck = v[0].material != FACE;
        if is_neck && !neck(v) {
            continue;
        }
        let uv = v.map(|v| {
            let [u, v] = if is_neck { neck_uv(v.uv) } else { v.uv };
            Vec2::new(u * s - 0.5, v * s - 0.5)
        });
        let area = (uv[1] - uv[0]).perp_dot(uv[2] - uv[0]);
        if area.abs() < 1e-9 {
            continue;
        }
        let lo = uv[0].min(uv[1]).min(uv[2]).floor().max(Vec2::ZERO);
        let hi = uv[0].max(uv[1]).max(uv[2]).ceil().min(Vec2::splat(s - 1.));
        for y in (lo.y as usize).max(first)..(hi.y as usize + 1).min(end) {
            for x in lo.x as usize..=hi.x as usize {
                let q = Vec2::new(x as f32, y as f32);
                let w0 = (uv[1] - q).perp_dot(uv[2] - q) / area;
                let w1 = (uv[2] - q).perp_dot(uv[0] - q) / area;
                let w2 = 1. - w0 - w1;
                // A texel of slack, so that neighbours across an edge exist.
                let slack = -1.5 / area.abs().sqrt();
                if w0 < slack || w1 < slack || w2 < slack {
                    continue;
                }
                let inside = w0 >= 0. && w1 >= 0. && w2 >= 0.;
                let slot = &mut texels[(y - first) * size + x];
                if slot.is_some() && !inside {
                    continue;
                }
                let p = v[0].position * w0 + v[1].position * w1 + v[2].position * w2;
                let n = v[0].normal * w0 + v[1].normal * w1 + v[2].normal * w2;
                let lid = v[0].lid_closure.length() * w0 + v[1].lid_closure.length() * w1 + v[2].lid_closure.length() * w2;
                let travel = (v[0].lid_closure * w0 + v[1].lid_closure * w1 + v[2].lid_closure * w2) * METRES;
                let seen = [0, 1, 2].map(|k| open.get(tri[k] as usize).copied().unwrap_or([1.; 2]));
                let [open, inner] = [0, 1].map(|k| (seen[0][k] * w0 + seen[1][k] * w1 + seen[2][k] * w2).clamp(0., 1.));
                *slot = Some(Texel { p: (p - eyes) * METRES, n: n.normalize_or(Vec3::Z), lid: lid * METRES, travel, open, inner });
            }
        }
    }
}

/// The lash mask is relative to the greatest *sampled* lid displacement.
/// Only rows covered by a moving lid can contain that maximum. Rasterize
/// all triangles in those rows so a UV seam has the same winner as in the bake.
fn lid_travel(body: &[BodyVertex], indices: &[u32], eyes: Vec3, size: usize, scratch: &mut [Option<Texel>]) -> f32 {
    let (mut first, mut end) = (size, 0);
    for tri in indices.chunks_exact(3) {
        let vertices = [0, 1, 2].map(|k| &body[tri[k] as usize]);
        if vertices[0].material == FACE && vertices.iter().any(|v| v.lid_closure != Vec3::ZERO) {
            for v in vertices {
                let y = v.uv[1] * size as f32 - 0.5;
                first = first.min(y.floor() as usize);
                end = end.max((y.ceil() as usize + 1).min(size));
            }
        }
    }
    let rows = scratch.len() / size;
    let mut longest = 1e-6f32;
    for y in (first..end).step_by(rows) {
        let band = &mut scratch[..rows.min(end - y) * size];
        unwrap_rows(body, indices, eyes, size, y, &[], band);
        longest = band.iter().flatten().map(|t| t.lid).fold(longest, f32::max);
    }
    longest
}

/// Relief in metres (negative into the skin), what the albedo is multiplied
/// by, how much the skin shines and how shut in it lies in its own folds
/// (0 to 1), at one point of the face.
fn skin(t: &Texel, lips: f32, traits: Traits, build: Build) -> (f32, Vec3, f32, f32) {
    let p = t.p;
    let q = build.reference(p);
    let seed = traits.seed;
    // Regions, from where the point lies on the head.
    let front = smooth(-0.02, 0.03, t.n.z);
    let nose = smooth(0.035, 0.012, Vec2::new(p.x, p.y + 0.035).length()) * front;
    let cheeks = smooth(0.075, 0.03, Vec2::new(p.x.abs() - 0.045, p.y + 0.045).length()) * front;
    let forehead = smooth(0.02, 0.05, p.y) * front;
    let eye = smooth(0.030, 0.016, Vec2::new(p.x.abs() - 0.032, p.y * 1.5).length());
    let skin = 1. - lips;

    // The skin's own relief: polygons a millimetre or so across, bounded by
    // fine furrows, with a pore where furrows meet. Coarser and deeper on
    // the nose and cheeks, finer around the eyes; deeper with age.
    let cell = 0.0011 * (1. + 0.5 * nose.max(cheeks) - 0.3 * eye);
    let (f1, f2, _) = worley(p, cell, 17);
    let furrow = 1. - smooth(0., 0.30 * cell, f2 - f1);
    let (g1, _, pore_id) = worley(p, cell * 1.9, 29);
    let open = 0.35 + 0.65 * unit(pore_id);
    let pore = (1. - smooth(0.10 * cell, 0.42 * cell, g1)) * open * (0.35 + 0.65 * nose.max(cheeks));
    let depth = 1. + 0.9 * traits.age;
    let mut height = -(0.000_12 * furrow + 0.000_30 * pore) * depth * skin;
    // Slow unevenness under the fine relief.
    height += 0.000_10 * noise(p, 0.004, 41) * skin;
    height += 0.000_17 * noise(p, 0.012, 43) * skin * (0.4 + 0.6 * traits.age);

    // Lips: fine creases run across them, top to bottom, none straight or
    // all the way, and between them the lip is full.
    let crease = {
        let bent = p.x + 0.0007 * noise(p, 0.0035, 47);
        let line = |across: f32, along: f32, seed: u32| 1. - smooth(0., 0.30, noise(Vec3::new(bent * across, p.y * along, p.z * along), 0.004, seed).abs());
        let some = |seed: u32| smooth(-0.35, 0.40, noise(p, 0.0032, seed));
        (line(3.0, 0.7, 53) * some(61)).max(0.6 * line(5.0, 1.1, 59) * some(67))
    };
    height -= (0.000_13 * crease - 0.000_08 * noise(p, 0.0025, 71)) * lips;

    // The folds every adult face has, where muscles pull on the skin: the
    // crease of the upper lid, beside the nose and round its wings, the
    // groove above the lip and the hollow above the chin.
    let own = |k: u32| 0.6 + 0.8 * unit(hash(seed ^ k));
    let fold_at = Vec2::new(q.x.abs(), q.y);
    let groove = |line: &[Vec2], width: f32| {
        let near = line.windows(2).map(|w| segment(fold_at, w[0], w[1])).fold(f32::MAX, f32::min);
        smooth(width, 0., near)
    };
    let lid = groove(&[Vec2::new(0.018, 0.004), Vec2::new(0.023, 0.0088), Vec2::new(0.031, 0.0108), Vec2::new(0.039, 0.0092), Vec2::new(0.047, 0.004)], 0.0023) * own(0x301)
        // It runs out before the corner of the eye.
        * smooth(0.046, 0.034, q.x.abs()) * smooth(0.017, 0.022, q.x.abs());
    let smile = groove(&[Vec2::new(0.0195, -0.036), Vec2::new(0.027, -0.054), Vec2::new(0.034, -0.076)], 0.0075) * own(0x302);
    let wing = groove(&[Vec2::new(0.0165, -0.030), Vec2::new(0.0205, -0.037), Vec2::new(0.0195, -0.045)], 0.0024);
    let above_lip = groove(&[Vec2::new(0., -0.052), Vec2::new(0., -0.064)], 0.0042) * own(0x303);
    let above_chin = groove(&[Vec2::new(0., -0.0945), Vec2::new(0.011, -0.0935), Vec2::new(0.017, -0.090)], 0.0065) * own(0x304);
    let form = (0.8 * lid + 0.35 * smile + 0.7 * wing + 0.35 * above_lip + 0.45 * above_chin).min(1.) * front * skin;
    height -= (0.000_50 * lid + 0.000_75 * smile + 0.000_60 * wing + 0.000_55 * above_lip + 0.000_80 * above_chin) * front * skin;

    // Expression lines that age leaves: across the forehead, fanning from
    // the outer eye corners.
    // A face is lined by fifty; after that the lines only get deeper.
    let lined = smooth(0.10, 0.55, traits.lines);
    let late = smooth(0.55, 1.15, traits.lines).powf(1.1) * 1.3;
    let deep = lined * (1. + 1.6 * late);
    let mut rows = 0.;
    if lined > 0. {
        let a = deep;
        // Lines across the forehead: no two as deep, none straight, each
        // broken somewhere else, and thinner ones between them.
        let wave = p.y + 0.0026 * noise(Vec3::new(p.x, 0.4 * p.y, 0.), 0.022, seed ^ 0x3d) + 0.0011 * noise(p, 0.008, seed ^ 0x3e);
        for (gap, from, depth, width) in [(0.0104, 0., 0.000_50, 0.34), (0.0104, 0.5, 0.000_20, 0.22), (0.0043, 0.2, 0.000_08, 0.35)] {
            let row = wave / gap + from + 40.;
            let own = hash(seed ^ (row.floor() as u32).wrapping_mul(0x9e5) ^ (gap * 1e5) as u32);
            // Each bends its own way too, or they look like ripples in sand.
            let own_way = 0.16 * noise(Vec3::new(p.x, 0., 0.), 0.015, own ^ 0x3f);
            let line = 1. - smooth(0., width, (row.fract() - 0.5 + own_way).abs() * 2.);
            let whole = smooth(-0.25, 0.35, noise(Vec3::new(p.x, 0., 0.), 0.024, own) + 0.9 * unit(own) - 0.35);
            let line = line * whole * (0.5 + 0.7 * unit(hash(own))) * forehead * smooth(0.066, 0.040, p.x.abs());
            height -= depth * a * line;
            rows += depth / 0.000_50 * line;
        }
        let corner = Vec2::new(p.x.abs() - 0.052, p.y + 0.002);
        let fan = smooth(0.028, 0.006, corner.length()) * smooth(0., 0.006, corner.x);
        let angle = corner.y.atan2(corner.x.max(1e-5));
        let ray = 1. - smooth(0., 0.4, ((angle / 0.32).fract().abs() - 0.5).abs() * 2.);
        height -= 0.000_32 * a * fan * ray;
    }

    // What age does to the skin itself: folds where the face has moved for
    // decades and where it has come down, slack creasing on the cheeks,
    // and spots where the sun has been.
    let old = smooth(0.30, 1.0, traits.age);
    let mut fold = 0.;
    if lined > 0. {
        // No fold is a ruled line.
        let side = u32::from(q.x > 0.);
        let wander = |k: u32| 0.0020 * noise(p, 0.012, seed ^ k) + 0.0007 * noise(p, 0.004, seed ^ k);
        let at = Vec2::new(q.x.abs() + wander(0xf1), q.y + wander(0xf2));
        // It bends through its three points, runs out at both ends, is
        // deeper in some places, and is another one on the other side.
        let mut next = 0;
        let mut groove = |[a, b, c]: [Vec2; 3], width: f32| {
            next += 1;
            let own = |k: u32| unit(hash(seed ^ (next * 0x9e5 + side * 0x71 + k)));
            let at = at - 0.0022 * Vec2::new(own(1) - 0.5, own(2) - 0.5);
            if at.cmplt(a.min(b).min(c) - 0.008).any() || at.cmpgt(a.max(b).max(c) + 0.008).any() {
                return 0.;
            }
            let bend = 2. * b - 0.5 * (a + c);
            let point = |t: f32| a * (1. - t) * (1. - t) + bend * 2. * t * (1. - t) + c * t * t;
            let (near, t) = (0..12).map(|k| {
                let (s, e) = (point(k as f32 / 12.), point((k + 1) as f32 / 12.));
                (segment(at, s, e), (k as f32 + 0.5) / 12.)
            }).fold((f32::MAX, 0.), |best, d| if d.0 < best.0 { d } else { best });
            let ends = smooth(0., 0.30, t) * smooth(1., 0.62, t);
            let uneven = 0.75 + 0.45 * noise(p, 0.007, seed ^ 0xf4);
            (1. - smooth(0., width * (0.6 + 0.4 * ends), near)) * ends * uneven * (0.65 + 0.6 * own(3))
        };
        // From the wing of the nose round the mouth, and down from its
        // corners; under the eye; between the brows.
        let nasolabial = groove([Vec2::new(0.017, -0.032), Vec2::new(0.029, -0.060), Vec2::new(0.036, -0.090)], 0.0045);
        let marionette = groove([Vec2::new(0.030, -0.080), Vec2::new(0.034, -0.095), Vec2::new(0.034, -0.112)], 0.004);
        let trough = groove([Vec2::new(0.011, -0.010), Vec2::new(0.026, -0.024), Vec2::new(0.049, -0.018)], 0.0035);
        let frown = groove([Vec2::new(0.0065, 0.006), Vec2::new(0.0060, 0.018), Vec2::new(0.0095, 0.032)], 0.0024) * unit(hash(seed ^ 0xf0)).max(0.3);
        // Late in life the bag under the eye has a lower edge of its own.
        let bag = groove([Vec2::new(0.012, -0.018), Vec2::new(0.028, -0.034), Vec2::new(0.050, -0.024)], 0.003) * late;
        fold = (nasolabial + 0.4 * marionette + 0.55 * trough + 0.5 * frown + 0.5 * bag).min(1.) * front * skin;
        height -= 0.000_55 * deep * fold;
        // And fine lines run down into the upper lip.
        let above = smooth(0.026, 0.016, p.x.abs()) * smooth(-0.050, -0.056, q.y) * smooth(-0.074, -0.066, q.y) * front * (1. - lips);
        let down = 1. - smooth(0., 0.4, (((p.x + 0.0012 * noise(Vec3::new(0., p.y, 0.), 0.006, seed ^ 0xf3)) / 0.0032).fract().abs() - 0.5).abs() * 2.);
        height -= 0.000_20 * late * above * down * skin;
        // Slack skin creases finely across the pull of its weight.
        // Neither do those run straight.
        let sagging = p.y + 0.0030 * noise(p, 0.011, seed ^ 0xf5) + 0.0010 * noise(p, 0.004, seed ^ 0xf6);
        let slack = noise(Vec3::new(p.x * 0.6, sagging * 1.4, p.z * 0.6), 0.0022, 97);
        let crepe = (1. - smooth(0., 0.45, slack.abs())) * (cheeks + 0.8 * eye + 0.5 * (1. - front)).min(1.);
        height -= 0.000_13 * lined * (1. + 0.6 * late) * crepe * skin;
        // Old cheeks are creased where decades of smiling folded them, in
        // arcs round the corners of the mouth, and finer across those. The
        // arcs are followed over the round of the face.
        let round = p.x.abs().atan2(p.z + 0.090) * 0.085;
        let from = Vec2::new(round - 0.014, p.y + 0.072);
        let (far, way) = (from.length(), from.y.atan2(from.x) * 0.045);
        let crease = |across: f32, along: f32, size: f32, width: f32, salt: u32| {
            let bent = noise(p, 0.009, seed ^ salt ^ 0x5a);
            1. - smooth(0., width, noise(Vec3::new(across + 0.0016 * bent, along, 0.013 * side as f32), size, seed ^ salt).abs())
        };
        let where_ = smooth(0.018, 0.032, far) * smooth(0.105, 0.070, far) * smooth(-0.135, -0.110, p.y) * smooth(0.012, -0.012, p.y)
            * smooth(-0.075, -0.045, p.z) * (1. - lips) * (1. - nose) * skin;
        let arcs = crease(far, 0.22 * way, 0.0050, 0.20, 0x2a1);
        let cross = crease(0.30 * far, way, 0.0042, 0.24, 0x2a2);
        let fine = crease(0.8 * far, 0.35 * way, 0.0019, 0.35, 0x2a3);
        let patchy = 0.55 + 0.45 * noise(p, 0.016, seed ^ 0x2a4);
        height -= late * patchy * where_ * (0.000_55 * arcs + 0.000_28 * cross + 0.000_13 * fine);
        // Creases this fine hide little of the sky: shaded like the folds,
        // they made a cobbled street of an old cheek.
        fold = (fold + 0.12 * crepe * lined + 0.40 * late.min(1.) * where_ * arcs + 0.30 * late.min(1.) * rows).min(1.);
    }

    // Colour. Pores and furrows hold shadow; blood shows unevenly, more on
    // the cheeks, nose and ears of fair skin; pigment gathers in freckles
    // and the odd mole.
    let mut tint = Vec3::ONE;
    // Little light leaves a pore or a furrow. On skin that faces the sun
    // this shows the relief; its slopes hardly change the light there.
    let shut = (0.10 * furrow + 0.38 * pore) * skin;
    tint *= Vec3::ONE - shut * Vec3::new(0.8, 1.05, 1.1);
    let red = Vec3::new(1.04, 0.93, 0.90);
    let blotch = 0.5 + 0.5 * noise(p, 0.009, 71) + 0.25 * noise(p, 0.003, 73);
    let ears = smooth(0.062, 0.075, p.x.abs()) * smooth(-0.11, -0.07, p.z);
    let blood = (traits.flush * (0.25 + 0.75 * traits.fair)
        * (0.25 * blotch + 0.55 * cheeks + 0.5 * nose + 0.6 * ears))
        .clamp(0., 1.);
    tint *= Vec3::ONE.lerp(red * red, blood * skin);
    // Blood stands closer to the surface round the wings of the nose, on
    // the chin and in patches; the forehead and the sides of the face are
    // more yellow. Without this every cheek is one flat colour.
    let patch = noise(p, 0.014, seed ^ 0x201) + 0.6 * noise(p, 0.006, seed ^ 0x202) + 0.35 * noise(p, 0.0028, seed ^ 0x203);
    let wings = smooth(0.012, 0.004, Vec2::new(q.x.abs() - 0.018, (q.y + 0.044) * 0.8).length()) * front;
    let chin = smooth(0.022, 0.006, Vec2::new(q.x, q.y + 0.104).length()) * front;
    let warm = (0.8 * patch + 0.7 * wings + 0.3 * chin - 0.15 * forehead) * skin;
    tint *= Vec3::ONE + warm * Vec3::new(0.035, -0.050, -0.055).lerp(Vec3::new(-0.045, -0.060, -0.060), 0.7 * (1. - traits.fair));
    // Thin skin under the eye shows the veins.
    let under = smooth(0.013, 0.004, Vec2::new((q.x.abs() - 0.030) * 0.6, q.y + 0.017).length()) * front;
    tint *= Vec3::ONE - under * Vec3::new(0.09, 0.11, 0.08) * (0.6 + 0.6 * unit(hash(seed ^ 0x204)));
    // Melanin mottling: a few percent everywhere.
    tint *= 1. + 0.065 * (noise(p, 0.0025, 79) + 0.8 * noise(p, 0.0011, 80)) * skin;
    // Spots that are healing or have just come up, and pale little scars.
    let (d, _, id) = worley(p, 0.017, seed ^ 0x205);
    let troubled = 0.10 + 0.30 * unit(hash(seed ^ 0x206)) * smooth(0.5, 0.1, traits.age);
    if unit(id) < troubled * (cheeks.max(chin).max(forehead) * front).max(0.2) {
        let radius = 0.0008 + 0.0014 * unit(hash(id));
        let edge = radius * (1. + 0.35 * noise(p, 0.0012, id));
        let spot = (1. - smooth(edge * 0.2, edge * 1.5, d)) * skin;
        if unit(hash(id ^ 5)) < 0.7 {
            let sore = Vec3::new(0.93, 0.70, 0.68).lerp(Vec3::new(0.66, 0.58, 0.56), 1. - traits.fair);
            tint *= Vec3::ONE.lerp(sore, spot * (0.35 + 0.5 * unit(hash(id ^ 6))));
            height += 0.000_10 * spot;
        } else {
            tint *= Vec3::ONE.lerp(Vec3::new(1.06, 1.05, 1.05), spot);
            height -= 0.000_09 * spot;
        }
    }
    if traits.freckles > 0.02 {
        let sun = (0.25 + 0.75 * nose.max(cheeks)).max(0.5 * forehead) * front;
        // Many freckles are small ones between the others.
        for (cell, salt, share) in [(0.0042, 83, 1.7 * traits.freckles), (0.0026, 84, 1.6 * (traits.freckles - 0.35))] {
            let (d, _, id) = worley(p, cell, seed ^ salt);
            if unit(id) < share * sun {
                let radius = cell * (0.14 + 0.24 * unit(hash(id)));
                let spot = 1. - smooth(radius * 0.45, radius, d);
                // Whoever has many has dark ones too.
                let strength = ((0.20 + 0.25 * unit(hash(id ^ 7))) * (0.7 + 1.6 * traits.freckles)).min(1.) * (0.5 + 0.5 * traits.fair);
                tint *= Vec3::ONE.lerp(Vec3::new(0.80, 0.62, 0.48), spot * strength * skin);
            }
        }
    }
    let (d, _, id) = worley(p, 0.045, seed ^ 89);
    if unit(id) < 0.22 {
        let radius = 0.0007 + 0.0012 * unit(hash(id));
        let spot = 1. - smooth(radius * 0.6, radius, d);
        tint *= Vec3::ONE.lerp(Vec3::new(0.38, 0.25, 0.20), spot * 0.85 * skin);
        height += 0.000_12 * spot * skin;
    }
    // Folds hold shadow.
    tint *= 1. - (0.06 * deep.min(1.8) + 0.05 * late) * fold;
    let spotted = traits.spots.map_or(old, |s| 2.2 * s);
    if old.max(spotted) > 0. {
        // Old lips lose their red.
        tint *= Vec3::ONE.lerp(Vec3::new(0.95, 1.07, 1.07), 0.7 * old * lips);
        // Age spots: flat brown patches a few millimetres across, on the
        // temples, cheeks and forehead.
        let (d, _, id) = worley(p, 0.013, seed ^ 101);
        let sun = (cheeks.max(forehead) * front).max(0.7 * smooth(0.045, 0.065, p.x.abs()) * smooth(-0.02, 0.05, p.y));
        if unit(id) < 0.55 * spotted * sun {
            let radius = 0.0012 + 0.0026 * unit(hash(id));
            let edge = radius * (0.8 + 0.3 * noise(p, 0.0015, id));
            let spot = 1. - smooth(edge * 0.6, edge, d);
            tint *= Vec3::ONE.lerp(Vec3::new(0.78, 0.66, 0.56), spot * (0.25 + 0.4 * traits.spots.unwrap_or(0.) + 0.3 * unit(hash(id ^ 3))) * (0.5 + 0.5 * traits.fair) * skin);
        }
    }
    // Lips: darker in the creases.
    tint *= 1. - (0.17 * crease + 0.05 * noise(p, 0.005, 73)) * lips;
    // Oil gathers on the nose, the forehead and the middle of the cheeks;
    // it lies on the ridges and not in the pores.
    let oily = 0.42 + 0.7 * (traits.shine - 0.5) + 0.40 * nose.max(0.75 * forehead * smooth(0.055, 0.02, p.x.abs())).max(0.45 * cheeks) + 0.10 * patch;
    let shine = (oily * (1. - 0.75 * pore - 0.35 * furrow)).clamp(0.05, 1.);
    // (Full shine is what tells the shader a lip from skin with pores.)
    (height, tint, shine + (1. - shine) * lips, (0.45 * form + 0.20 * deep.min(1.8) * fold).min(0.6))
}

/// Distance from `p` to the segment from `a` to `b`.
fn segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let along = ((p - a).dot(b - a) / (b - a).length_squared().max(1e-12)).clamp(0., 1.);
    p.distance(a + (b - a) * along)
}

/// How this head's proportions differ from the reference head the
/// landmarks below are given on (eyes to chin 118 mm, 65 mm from the middle
/// to the side of the face at eye height).
#[derive(Clone, Copy, Debug)]
pub(super) struct Build {
    pub wide: f32,
    pub long: f32,
}

impl Build {
    /// `eyes`: the eye midpoint, in the body's units.
    pub fn of(body: &[BodyVertex], eyes: Vec3) -> Self {
        let (mut side, mut chin) = (0f32, 0f32);
        for v in body.iter().filter(|v| v.material == FACE) {
            let p = (v.position - eyes) * METRES;
            if p.z > -0.05 && p.y.abs() < 0.012 {
                side = side.max(p.x.abs());
            }
            if p.x.abs() < 0.006 && p.z > -0.02 {
                chin = chin.min(p.y);
            }
        }
        Self { wide: (side / 0.065).clamp(0.7, 1.5), long: (-chin / 0.118).clamp(0.7, 1.5) }
    }

    /// `p` (metres from the eye midpoint) on the reference head.
    pub fn reference(&self, p: Vec3) -> Vec3 {
        Vec3::new(p.x / self.wide, p.y / self.long, p.z / self.long)
    }
}

/// Where the years move the face, in metres at a point `q` of the
/// reference head, for `old` from 0 (under forty) to 1 (eighty): the cheeks
/// come down and hollow, the lower cheek hangs over the jaw beside the
/// chin, the skin under the chin and the brow sink, bags stand out under
/// the eyes, the temples hollow and the tip of the nose drops.
fn sag(q: Vec3, old: f32) -> Vec3 {
    let side = q.x.signum();
    let at = Vec3::new(q.x.abs(), q.y, q.z);
    let lump = |centre: Vec3, reach: f32| (-(at.distance_squared(centre)) / (reach * reach)).exp();
    let mut d = Vec3::ZERO;
    d += Vec3::new(0.0018, -0.0065, 0.0020) * lump(Vec3::new(0.036, -0.100, 0.005), 0.026);
    d += Vec3::new(-0.0014, -0.0032, -0.0022) * lump(Vec3::new(0.046, -0.052, 0.008), 0.028);
    d += Vec3::new(0., -0.0014, 0.0022) * lump(Vec3::new(0.031, -0.023, 0.012), 0.011);
    // The upper lid hoods, the corners of the mouth turn down.
    d += Vec3::new(0., -0.0009, 0.0004) * lump(Vec3::new(0.040, 0.008, 0.010), 0.008);
    d += Vec3::new(0., -0.0008, -0.0004) * lump(Vec3::new(0.029, -0.080, 0.018), 0.010);
    // Loose skin hangs forward on the throat.
    d += Vec3::new(0., -0.0030, 0.0045) * lump(Vec3::new(0., -0.172, -0.018), 0.030);
    d += Vec3::new(0., -0.0016, 0.) * lump(Vec3::new(0.038, 0.018, 0.012), 0.012);
    d += Vec3::new(-0.0018, 0., 0.) * lump(Vec3::new(0.058, 0.030, -0.020), 0.020);
    d += Vec3::new(0., -0.0022, 0.0008) * lump(Vec3::new(0., -0.043, 0.035), 0.012);
    d += Vec3::new(0., -0.0070, 0.0065) * lump(Vec3::new(0., -0.138, -0.010), 0.034);
    Vec3::new(d.x * side, d.y, d.z) * old
}

/// The fold from the wing of the nose past the corner of the mouth: the cheek
/// hangs over it from the outside. In metres at `q`, for `deep` 0 to 1.
fn overhang(q: Vec3, deep: f32) -> Vec3 {
    let at = Vec2::new(q.x.abs(), q.y);
    let line = [Vec2::new(0.0175, -0.033), Vec2::new(0.0270, -0.053), Vec2::new(0.0345, -0.074), Vec2::new(0.0350, -0.092)];
    let mut near = (f32::MAX, 0f32);
    for w in line.windows(2) {
        let d = segment(at, w[0], w[1]);
        if d < near.0 {
            // Positive on the cheek's side.
            near = (d, (w[1] - w[0]).perp_dot(at - w[0]).signum());
        }
    }
    let across = near.0 * near.1;
    let bump = |middle: f32, reach: f32| (-((across - middle) / reach).powi(2)).exp();
    let front = smooth(-0.020, 0.004, q.z) * smooth(-0.112, -0.088, q.y);
    Vec3::new(0., -0.0006 * bump(0.007, 0.006), 0.0024 * bump(0.0070, 0.0060) - 0.0016 * bump(-0.0005, 0.0032)) * deep * front
}

/// Where this face differs from the blended heads, in metres at `q` of the
/// reference head. No face is the same left and right: the nose stands a little to one side, the jaw and the
/// mouth off the middle, one brow higher and one cheek fuller.
fn own_shape(q: Vec3, seed: u32, asked: &super::Features) -> Vec3 {
    let lump = |centre: Vec3, reach: f32| (-(q.distance_squared(centre)) / (reach * reach)).exp();
    let amount = |k: u32| unit(hash(seed ^ k)) + unit(hash(seed ^ k ^ 0x55)) - 1.;
    let uneven = |k: u32| amount(k) * asked.crooked();
    // A little past what the seed draws.
    let ask = |asked: Option<f32>, k: u32| asked.map_or_else(|| amount(k), |a| 1.5 * a);
    // What no seed drew before stays closer to the average.
    let mild = |asked: Option<f32>, k: u32| asked.unwrap_or_else(|| 0.6 * amount(k));
    // Small parts need a longer reach to show from where a camera stands.
    let far = |asked: Option<f32>, k: u32| mild(asked.map(|a| 1.6 * a), k);
    let oval = |centre: Vec3, reach: Vec3| (-((q - centre) / reach).length_squared()).exp();
    let mut d = Vec3::ZERO;
    d.x += 0.0030 * uneven(0x401) * lump(Vec3::new(0., -0.036, 0.034), 0.022);
    d.x += 0.0034 * uneven(0x402) * lump(Vec3::new(0., -0.108, 0.010), 0.036);
    d.x += 0.0020 * uneven(0x403) * lump(Vec3::new(0., -0.076, 0.020), 0.030);
    let brow = 0.0030 * uneven(0x404);
    let mouth = 0.0024 * uneven(0x405);
    let full = 0.0034 * uneven(0x406);
    // And what is this person's own: how far the nose stands out, where its
    // tip lies, a hump or a dip on its bridge, the brow, the cheeks, the chin.
    d += Vec3::new(0., 0.0045 * ask(asked.nose_tip, 0x411), 0.0050 * ask(asked.nose_length, 0x412)) * lump(Vec3::new(0., -0.037, 0.036), 0.017);
    d.z += 0.0034 * ask(asked.nose_bridge, 0x413) * lump(Vec3::new(0., -0.013, 0.024), 0.012);
    d += Vec3::new(0., -0.0070 * asked.chin_length.map_or_else(|| -amount(0x414), |l| 0.4 * l), 0.0060 * ask(asked.chin_out, 0x415)) * lump(Vec3::new(0., -0.112, 0.010), 0.026);
    // (Full cheeks on a wide jaw look like mumps, so out is less than in.)
    let cheeks = ask(asked.cheeks.map(|a| if a > 0. { 0.65 * a } else { a }), 0x417);
    let (ridge, hollow) = (0.0034 * ask(asked.brow_ridge, 0x416), 0.0045 * cheeks);
    // The whole head, ears and all. The neck and the eyeballs stay, and so do
    // the corners of the eyes, or a narrow head would cut into the ball.
    let beside = 1. - oval(Vec3::new(0.032f32.copysign(q.x), 0., q.z), Vec3::new(0.028, 0.015, 1.));
    d.x += 0.085 * q.x * mild(asked.face_width, 0x421) * beside * smooth(0.010, 0.045, q.x.abs()) * smooth(-0.150, -0.095, q.y) * smooth(0.115, 0.050, q.y);
    d.z += 0.0075 * mild(asked.forehead, 0x422) * oval(Vec3::new(0., 0.062, -0.004), Vec3::new(0.060, 0.032, 0.040));
    // The lower nose slides along the face, and the wings with it.
    d.y -= 0.0060 * mild(asked.nose_height, 0x423) * oval(Vec3::new(0., -0.040, 0.026), Vec3::new(0.024, 0.017, 0.030));
    let (upper, lower) = (far(asked.upper_lip, 0x424), mild(asked.lower_lip, 0x425));
    d += Vec3::new(0., 0.0022, 0.0022) * upper * oval(Vec3::new(0., -0.0665, 0.026), Vec3::new(0.018, 0.0050, 0.022));
    d += Vec3::new(0., -0.0026, 0.0024) * lower * oval(Vec3::new(0., -0.0800, 0.026), Vec3::new(0.017, 0.0060, 0.022));
    d.x += 0.30 * q.x * mild(asked.chin_width, 0x426) * oval(Vec3::new(0., -0.110, 0.008), Vec3::new(0.040, 0.020, 0.030));
    // The neck round its own middle, out before the shoulders.
    let neck = 0.13 * far(asked.neck, 0x427) * smooth(-0.125, -0.160, q.y) * smooth(-0.245, -0.195, q.y);
    d += Vec3::new(q.x, 0., q.z + 0.065) * neck;
    let (open, hood) = (mild(asked.eye_size, 0x428), far(asked.eyelids, 0x429));
    let (corners, nostrils) = (mild(asked.mouth_corners, 0x42a), far(asked.nostrils, 0x42b));
    let (ear, ear_out) = (mild(asked.ears, 0x42c), mild(asked.ears_out, 0x42d));
    for side in [-1f32, 1.] {
        // The lower lid; the upper one opens along its own travel (settle).
        d.y -= 0.0012 * (0.45 + open) * oval(Vec3::new(side * 0.032, -0.0060, 0.010), Vec3::new(0.013, 0.0045, 0.020));
        // The fold over the upper lid hangs or draws back into a crease.
        let fold = oval(Vec3::new(side * 0.034, 0.0105, 0.012), Vec3::new(0.016, 0.0055, 0.020)) * smooth(0.0035, 0.0075, q.y);
        d += Vec3::new(0., -0.0030, 0.0016) * hood * fold;
        d.y += 0.0042 * corners * oval(Vec3::new(side * 0.025, -0.0745, 0.012), Vec3::new(0.011, 0.012, 0.020));
        d += Vec3::new(side * 0.0046, 0.0006, 0.0010) * nostrils * oval(Vec3::new(side * 0.0165, -0.0420, 0.012), Vec3::new(0.0080, 0.0085, 0.012));
        // An ear stands on the head at its front edge and turns about it.
        let on = side * q.x;
        let shell = smooth(0.0765, 0.0850, on) * smooth(0.020, 0.008, q.y) * smooth(-0.068, -0.056, q.y) * smooth(-0.115, -0.108, q.z) * smooth(-0.052, -0.066, q.z);
        let from = Vec3::new(on - 0.077, q.y + 0.026, q.z + 0.070);
        d += Vec3::new(side * 0.10 * from.x, 0.24 * from.y, 0.24 * from.z) * ear * shell;
        d += Vec3::new(side * 0.0110, 0., 0.0030) * ear_out * shell * smooth(-0.066, -0.100, q.z);
        // The body's lobe ends in a square corner: round it off.
        let corner = smooth(0.0790, 0.0940, on) * smooth(-0.031, -0.048, q.y) * smooth(-0.072, -0.064, q.y) * smooth(-0.115, -0.108, q.z) * smooth(-0.052, -0.062, q.z);
        d += Vec3::new(side * -0.0020, 0.0070, 0.) * corner;
        d.y += side * brow * lump(Vec3::new(side * 0.034, 0.022, 0.016), 0.013);
        d.y += side * mouth * lump(Vec3::new(side * 0.025, -0.077, 0.014), 0.016);
        // Lips are as wide as the mouth: both corners move, the middle does not.
        d.x += side * 0.0065 * asked.mouth_width.unwrap_or(0.) * lump(Vec3::new(side * 0.026, -0.077, 0.014), 0.017);
        d.z += ridge * lump(Vec3::new(side * 0.026, 0.019, 0.018), 0.015);
        d += Vec3::new(side * 0.8, 0., 0.5) * hollow * lump(Vec3::new(side * 0.050, -0.062, 0.000), 0.024);
        d += Vec3::new(side * 0.8, 0., 0.6) * side * full * lump(Vec3::new(side * 0.046, -0.050, 0.004), 0.028);
    }
    d
}

/// How far `own_shape` moves the chin where a right hand rests on it, in the
/// body's units.
pub(super) fn own_chin(seed: u32, asked: &super::Features) -> Vec3 {
    own_shape(Vec3::new(-0.012, -0.110, 0.012), seed, asked) / METRES
}

/// Give a fitted body's head its own shape, move it to its age (0
/// young adult to 1 old, as `Traits::age`) and turn its normals with the surface.
pub(super) fn settle(body: &mut [BodyVertex], indices: &[u32], eyes: Vec3, age: f32, lines: f32, seed: u32, asked: &super::Features) {
    // A little by fifty, most of it after.
    let old = 0.4 * smooth(0.25, 0.55, age) + 1.8 * smooth(0.55, 1.0, age).powf(1.3);
    let deep = 0.35 * smooth(0.15, 0.55, lines) + 0.65 * smooth(0.5, 1.1, lines);
    let build = Build::of(body, eyes);
    // The eyes stay; everything else near the head moves with the skin.
    let moved: Vec<Vec3> = body
        .iter()
        .map(|v| {
            let p = (v.position - eyes) * METRES;
            if v.material == 6 || p.y < -0.26 {
                return v.position;
            }
            v.position + (sag(build.reference(p), old) + overhang(build.reference(p), deep) + own_shape(build.reference(p), seed, asked)) * Vec3::new(build.wide, build.long, build.long) / METRES
        })
        .collect();
    let parted = [(asked.eye_open_inner, 0x42f), (asked.eye_open_middle, 0x430), (asked.eye_open_outer, 0x431)]
        .map(|(asked, k)| asked.unwrap_or_else(|| unit(hash(seed ^ k)) - 0.5));
    // Eyes open along the way they close: the lid goes up over the ball, and
    // has that much further to come down.
    let wide = 0.08 + asked.eye_size.map_or_else(|| 0.22 * (unit(hash(seed ^ 0x42e)) - 0.5), |e| 0.34 * e);
    let mut moved: Vec<Vec3> = moved.into_iter().zip(body.iter_mut()).map(|(p, v)| {
        let x = ((p - eyes).x * METRES).abs() / build.wide;
        // Each a share of the lid, together never more than one.
        let parts = [(parted[0], 0.023), (parted[1], 0.032), (parted[2], 0.041)];
        let [sum, all] = parts.iter().fold([0f32; 2], |[sum, all], (a, middle)| {
            let share = (-((x - middle) / 0.007).powi(2)).exp();
            [sum + a * share, all + share]
        });
        let up = v.lid_closure * (wide + 0.17 * sum / all.max(1e-3));
        v.lid_closure += up;
        p - up
    }).collect();
    super::warp_lid::form(body, &mut moved, eyes, seed, age, asked);
    // Smooth normals of the surface before and after, shared by vertices
    // at one place (the mesh is split along UV seams).
    let place = |p: Vec3| (p * 20000.).round().as_ivec3();
    let mut before = std::collections::HashMap::new();
    let mut after = std::collections::HashMap::new();
    for t in indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|k| t[k] as usize);
        if moved[a] == body[a].position && moved[b] == body[b].position && moved[c] == body[c].position {
            continue;
        }
        let was = (body[b].position - body[a].position).cross(body[c].position - body[a].position);
        let is = (moved[b] - moved[a]).cross(moved[c] - moved[a]);
        for k in [a, b, c] {
            *before.entry(place(body[k].position)).or_insert(Vec3::ZERO) += was;
            *after.entry(place(body[k].position)).or_insert(Vec3::ZERO) += is;
        }
    }
    for (v, to) in body.iter_mut().zip(moved) {
        if let (Some(was), Some(is)) = (before.get(&place(v.position)), after.get(&place(v.position))) {
            v.normal = (v.normal + is.normalize_or_zero() - was.normalize_or_zero()).normalize_or(v.normal);
        }
        v.position = to;
    }
    shut_normals(body, indices);
}

/// Most of an upper lid lies folded away behind the skin while the eye is
/// open, and faces into the head there. A blink moves it to the front without
/// turning its normals: give what is out of sight the normal it shows shut.
fn shut_normals(body: &mut [BodyVertex], indices: &[u32]) {
    let shut = facing_shut(body, indices);
    for (v, to) in body.iter_mut().zip(shut).filter(|(v, _)| v.lid_closure != Vec3::ZERO) {
        // (Not the side that lies on the eye.)
        let hidden = smooth(0.9, 0.3, v.normal.dot(to)) * smooth(0., 0.3, to.z);
        v.normal = v.normal.lerp(to, hidden).normalize_or(v.normal);
    }
}

/// The normals of the lids with the eyes shut; zero elsewhere.
fn facing_shut(body: &[BodyVertex], indices: &[u32]) -> Vec<Vec3> {
    let place = |p: Vec3| (p * 20000.).round().as_ivec3();
    let mut shut = std::collections::HashMap::new();
    for t in indices.chunks_exact(3) {
        let corners = [0, 1, 2].map(|k| &body[t[k] as usize]);
        if corners.iter().all(|v| v.lid_closure == Vec3::ZERO) {
            continue;
        }
        let [a, b, c] = corners.map(|v| v.position + v.lid_closure);
        for v in corners {
            *shut.entry(place(v.position)).or_insert(Vec3::ZERO) += (b - a).cross(c - a);
        }
    }
    body.iter().map(|v| shut.get(&place(v.position)).copied().unwrap_or(Vec3::ZERO).normalize_or_zero()).collect()
}

/// How much of the face at a texture coordinate is lip. All heads share one
/// unwrap, with the image's v across the face: the outline runs over the ridges
/// of the sculpted lips, whose colour in the painted faces ends halfway down
/// the lower one.
pub(super) fn lip(u: f32, v: f32) -> f32 {
    let across = (v - 0.517).abs();
    let s = across / 0.0325;
    if s >= 1.2 {
        return 0.;
    }
    // Upwards from the line between the lips: the bow with its dip, and the
    // fuller lower lip.
    let up = 0.750 - u;
    let edge = if up > 0. {
        0.0345 * (1. - s.powf(2.3)) - 0.0035 * smooth(0.007, 0., across)
    } else {
        0.0390 * (1. - s.powf(2.6))
    };
    smooth(-0.0022, 0.0028, edge - up.abs())
}

pub(super) fn bilinear(image: &RgbaImage, u: f32, v: f32) -> [f32; 4] {
    let (w, h) = (image.width() as f32, image.height() as f32);
    let (x, y) = ((u * w - 0.5).clamp(0., w - 1.), (v * h - 0.5).clamp(0., h - 1.));
    let (x0, y0) = (x.floor() as u32, y.floor() as u32);
    let (x1, y1) = ((x0 + 1).min(image.width() - 1), (y0 + 1).min(image.height() - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    std::array::from_fn(|c| {
        let at = |x, y| image.get_pixel(x, y)[c] as f32;
        (at(x0, y0) * (1. - fx) + at(x1, y0) * fx) * (1. - fy)
            + (at(x0, y1) * (1. - fx) + at(x1, y1) * fx) * fy
    })
}

/// Where the eyes are drawn in the face texture: a square the unwrap leaves
/// free in a corner (centre and half size, in UV).
pub(super) const EYE_PATCH: [([f32; 2], f32); 2] = [([0.914, 0.086], 0.066), ([0.925, 0.925], 0.066)];
/// How far across the patch the eyeball's outline lies (1 is its edge). The
/// shader finds the point of the eye from these (shade.wgsl `eye_centre`).
pub(super) const EYE_SPAN: f32 = 0.94;
/// Where in the patch, across and down, the pink of the inner corner of the
/// eye is: outside the eyeball's outline.
pub(super) const EYE_FLESH: f32 = 0.93;

/// Where a person's eyebrows grow and what the face texture holds there.
#[derive(Clone, Copy)]
pub(super) struct Brows {
    /// The texture's colour for a brow hair (the face's tint multiplies it).
    pub color: Vec3,
    /// Thin and sparse (0) to bushy (1).
    pub thick: f32,
    /// The box of the right and the left brow, metres from the eye midpoint.
    pub spans: [(Vec3, Vec3); 2],
}

impl Brows {
    pub fn of(body: &[BodyVertex], eyes: Vec3, color: Vec3, thick: f32) -> Self {
        let spans = [false, true].map(|left| {
            let mut lo = Vec3::splat(f32::MAX);
            let mut hi = Vec3::splat(f32::MIN);
            for v in body.iter().filter(|v| v.material == 13 && (v.position.x > eyes.x) == left) {
                let p = (v.position - eyes) * METRES;
                (lo, hi) = (lo.min(p), hi.max(p));
            }
            (lo, hi)
        });
        Self { color, thick, spans }
    }

    /// Where `p` lies in its brow: from the nose (0) to the tail (1), from
    /// its lower (-1) to its upper edge (1), and how thickly hair grows.
    pub fn place(&self, p: Vec3) -> Option<(f32, f32, f32)> {
        let (lo, hi) = self.spans[usize::from(p.x > 0.)];
        if lo.x > hi.x || p.z < lo.z - 0.015 {
            return None;
        }
        let (inner, outer) = (lo.x.abs().min(hi.x.abs()), lo.x.abs().max(hi.x.abs()));
        let u = (p.x.abs() - inner) / (outer - inner).max(1e-4);
        if !(-0.1..=1.1).contains(&u) {
            return None;
        }
        let h = hi.y - lo.y;
        let middle = lo.y + h * (0.40 + 0.25 * smooth(0., 0.65, u) - 0.35 * smooth(0.65, 1., u));
        let half = (h * 0.5).max(0.0045) * (0.62 + 0.76 * self.thick) * (1. - 0.5 * u.clamp(0., 1.));
        let off = (p.y - middle) / half.max(1e-4);
        let body = smooth(1., 0.45, off.abs()) * smooth(-0.06, 0.06, u) * smooth(1.06, 0.82, u) * (0.45 + 1.1 * self.thick).min(1.);
        (body > 0.).then_some((u, off, body))
    }

    /// Which way the hairs lie at `u`, radians up from straight outward.
    pub fn angle(u: f32) -> f32 {
        (1.15 - 1.5 * u).clamp(-0.3, 1.15)
    }

    /// The shade under the hairs (warp_brow): the skin seen between them.
    fn painted(&self, p: Vec3) -> f32 {
        self.place(p).map_or(0., |(_, _, body)| 0.38 * body)
    }
}

/// Iris colours (sRGB): brown is by far the most common, and the only one
/// in dark skin; the lighter ones need fair skin.
fn iris_color(traits: Traits) -> Vec3 {
    if let Some(asked) = traits.iris {
        return asked;
    }
    let roll = unit(hash(traits.seed ^ 0x1215));
    let shade = 0.8 + 0.4 * unit(hash(traits.seed ^ 0x77));
    let light = smooth(0.35, 0.75, traits.fair);
    let brown = Vec3::new(0.36, 0.22, 0.12);
    let color = if roll < 1. - 0.6 * light {
        brown.lerp(Vec3::new(0.22, 0.13, 0.08), 1. - light)
    } else if roll < 1. - 0.42 * light {
        Vec3::new(0.40, 0.33, 0.20) // hazel
    } else if roll < 1. - 0.30 * light {
        Vec3::new(0.35, 0.37, 0.27) // green
    } else if roll < 1. - 0.10 * light {
        Vec3::new(0.36, 0.43, 0.49) // blue
    } else {
        Vec3::new(0.44, 0.47, 0.49) // grey
    };
    color * shade
}

/// One eye, looking out of the texture: `x`, `y` in -1..1 across the
/// eyeball's front, its outline at EYE_SPAN. Close to the camera
/// shade.wgsl `eye_surface` puts the iris behind the cornea and adds what
/// this is too coarse for.
fn eye(x: f32, y: f32, left: bool, traits: Traits) -> Vec3 {
    // No two eyes have the same fibres and vessels.
    let seed = traits.seed ^ if left { 0x1ef7 } else { 0 };
    if x.min(y) > EYE_FLESH - 0.12 {
        let blood = 0.5 + 0.5 * noise(Vec3::new(x, y, 0.), 0.03, seed ^ 11);
        return Vec3::new(0.52, 0.30, 0.26).lerp(Vec3::new(0.80, 0.50, 0.44), traits.fair) * (1. - Vec3::new(0.05, 0.22, 0.20) * blood);
    }
    // The opposite corner tells shade.wgsl how wide the pupil is and how
    // bloodshot the white (`EYE_NOTE`).
    if x.max(y) < -0.86 {
        return Vec3::new(traits.pupil, traits.veins, 0.).map(|v| if v < 0.0031 { 12.92 * v } else { 1.055 * v.powf(1. / 2.4) - 0.055 });
    }
    // The iris is 0.30 of the eyeball's radius (shade.wgsl `IRIS`): 12 mm.
    let (x, y) = (x / EYE_SPAN, y / EYE_SPAN);
    let r = x.hypot(y) / 0.30;
    let angle = y.atan2(x);
    let at = Vec3::new(angle.cos(), angle.sin(), 0.);
    // Fibres run from the pupil outward, in two layers.
    let fibre = noise(at * 11., 1., seed ^ 3) * 0.6
        + noise(at * 29. + Vec3::new(0., 0., r * 1.5), 1., seed ^ 5) * 0.4;
    let color = traits.left_iris.filter(|_| left).unwrap_or_else(|| iris_color(traits));
    let pupil = traits.pupil;
    let t = smooth(pupil, 1., r);
    // Lighter round the pupil (the collarette), darker towards the rim.
    let mut iris = color * (1.10 - 0.45 * t) * (1. + 0.38 * fibre);
    let collarette = (1. - ((r - pupil - 0.18 - 0.04 * fibre) / 0.10).abs()).clamp(0., 1.);
    // In some eyes it is another colour than the rest.
    let second = 0.15 + 0.6 * unit(hash(traits.seed ^ 0x2c1)).powi(2);
    iris = iris.lerp(color.lerp(Vec3::new(0.62, 0.50, 0.30), 0.5) * 1.3, second * collarette);
    iris = iris.lerp(Vec3::splat(0.02), smooth(pupil + 0.03, pupil - 0.03, r));
    iris = iris.lerp(color * (0.45 - 0.35 * traits.ring), smooth(0.90 - 0.20 * traits.ring, 1.0, r));
    // The white: not white. Warmer and pinker towards the corners, with a
    // few fine vessels.
    let p = Vec3::new(x, y, 0.);
    let vessel = 1. - smooth(0.0, 0.10, noise(p * 1.9, 1., seed ^ 9).abs());
    let edge = smooth(1.05, 2.2, r);
    let mut white = Vec3::new(0.65, 0.615, 0.585).lerp(Vec3::new(0.64, 0.44, 0.39), 0.6 * edge);
    white = white.lerp(Vec3::new(0.72, 0.36, 0.32), (0.10 + 0.40 * traits.veins) * vessel * smooth(1.05, 2.0, r));
    // The rim of the iris is soft: the cornea's edge overlaps the white.
    // The upper lid and its lashes shade the top of the eye.
    let lid = 1. - 0.5 * smooth(0.04, 0.65, -y);
    iris.lerp(white, smooth(0.95, 1.08, r)) * lid
}

/// Draw both eyes into their patches of the face texture.
fn paint_eyes(albedo: &mut RgbaImage, traits: Traits) {
    let size = albedo.width() as f32;
    for (([cu, cv], half), left) in EYE_PATCH.into_iter().zip([false, true]) {
        // A margin of the white round the patch, for the smaller mips.
        let reach = half * 1.12;
        let span = |c: f32| ((c - reach) * size) as u32..=(((c + reach) * size) as u32).min(size as u32 - 1);
        for py in span(cv) {
            for px in span(cu) {
                let x = ((px as f32 + 0.5) / size - cu) / half;
                let y = ((py as f32 + 0.5) / size - cv) / half;
                let c = eye(x, y, left, traits);
                let [r, g, b] = c.to_array().map(|c| (c.clamp(0., 1.) * 255.) as u8);
                albedo.put_pixel(px, py, image::Rgba([r, g, b, 255]));
            }
        }
    }
}

/// The face maps of one person at `size` texels square. `base` is the
/// painted face (lips, lids, the fall of colour over the head) with the
/// shading mask in its alpha, `cheek` that painting's cheek colour,
/// `under_hair` what the texture holds where hair grows (the dark between
/// strands), `shade` how much darker that is well under the hair.
pub(super) fn face(
    body: &[BodyVertex],
    indices: &[u32],
    eyes: Vec3,
    base: &RgbaImage,
    cheek: Vec3,
    traits: Traits,
    under_hair: Vec3,
    shade: f32,
    cut: &super::warp_hair::Cut,
    brows: Brows,
    whiskers: &super::warp_beard::Whiskers,
    size: usize,
) -> Maps {
    let paint = FacePaint { base, cheek, traits, under_hair, shade, cut, brows, whiskers, build: Build::of(body, eyes),
        lashes: super::warp_brow::lash_lines(body, eyes) };
    let [albedo, normal] = render::precook::step_images("face", || {
        let maps = paint.bake(body, indices, eyes, size, 64);
        [maps.albedo, maps.normal]
    });
    Maps { albedo, normal }
}

struct FacePaint<'a> {
    base: &'a RgbaImage,
    cheek: Vec3,
    traits: Traits,
    under_hair: Vec3,
    shade: f32,
    cut: &'a super::warp_hair::Cut,
    brows: Brows,
    whiskers: &'a super::warp_beard::Whiskers,
    build: Build,
    /// Where the upper lashes stand, right and left.
    lashes: [Vec<(Vec3, Vec3)>; 2],
}

impl FacePaint<'_> {
    fn bake(&self, body: &[BodyVertex], indices: &[u32], eyes: Vec3, size: usize, strip_rows: usize) -> Maps {
        // A one-row halo at either end supplies the central differences for
        // the normals. All workers share these two buffers, even in large pools.
        let capacity = (strip_rows + 2).min(size) * size;
        let mut points = vec![None; capacity];
        let lid_travel = lid_travel(body, indices, eyes, size, &mut points);
        // Too small to show a crease: the preview goes without.
        let open = if size > 128 {
            // (Out is ahead, and to the side where the lid rounds the eye.)
            let inner = facing_shut(body, indices).into_iter().zip(body)
                .map(|(n, v)| smooth(0.7, 0.2, n.z.max((n.z + n.x * v.position.x.signum()) * std::f32::consts::FRAC_1_SQRT_2)));
            super::warp_light::openness(body, indices, eyes).into_iter().zip(inner).map(|(open, inner)| [open, inner]).collect()
        } else {
            Vec::new()
        };
        let mut heights = vec![[0f32; 3]; capacity];
        let mut albedo = RgbaImage::new(size as u32, size as u32);
        let mut normal = RgbaImage::from_pixel(size as u32, size as u32, image::Rgba([128, 128, 255, 255]));
        let workers = render::par::workers();
        for start in (0..size).step_by(strip_rows) {
            let stop = (start + strip_rows).min(size);
            let first = start.saturating_sub(1);
            let end = (stop + 1).min(size);
            let len = (end - first) * size;
            let texels = &mut points[..len];
            unwrap_rows(body, indices, eyes, size, first, &open, texels);
            let colors = &mut albedo.as_mut()[first * size * 4..end * size * 4];
            let per_worker = (end - first).div_ceil(workers) * size;
            render::par::scope(|scope| {
                for (k, ((texels, heights), colors)) in texels.chunks(per_worker)
                    .zip(heights[..len].chunks_mut(per_worker))
                    .zip(colors.chunks_mut(per_worker * 4))
                    .enumerate()
                {
                    scope.spawn(move || {
                        for (i, ((texel, h), rgba)) in texels.iter().zip(heights).zip(colors.chunks_exact_mut(4)).enumerate() {
                            let at = k * per_worker + i;
                            let (color, height, shine, cavity) = self.sample(at % size, first + at / size, size, texel.as_ref(), lid_travel);
                            rgba.copy_from_slice(&color);
                            *h = [height, shine, cavity];
                        }
                    });
                }
            });
            for y in start.max(1)..stop.min(size - 1) {
                for x in 1..size - 1 {
                    let i = (y - first) * size + x;
                    normal.put_pixel(x as u32, y as u32, surface_normal(texels, &heights, i, size, self.cut, lid_travel));
                }
            }
        }
        paint_eyes(&mut albedo, self.traits);
        Maps { albedo, normal }
    }

    /// How far a point lies from the line the upper lashes stand on, metres,
    /// and how far along it from the nose, 0 to 1.
    fn from_lashes(&self, t: &Texel) -> (f32, f32) {
        // Over an open eye the lid lies folded up close behind them: along
        // its skin, that is as far as it shows with the eye shut.
        let open = self.from_lash_line(t.p, 0.);
        let shut = self.from_lash_line(t.p + t.travel, 1.);
        if shut.0 > open.0 { shut } else { open }
    }

    fn from_lash_line(&self, p: Vec3, shut: f32) -> (f32, f32) {
        let line = &self.lashes[usize::from(p.x > 0.)];
        let mut nearest = (f32::MAX, 0.);
        if p.y.abs() > 0.015 || line.len() < 4 {
            return nearest;
        }
        let ends = (line.len() - 1) as f32;
        for (i, ab) in line.windows(2).enumerate() {
            let [a, b] = [ab[0], ab[1]].map(|(at, travel)| at + travel * shut);
            let (along, to) = (b - a, p - a);
            let t = (to.dot(along) / along.length_squared().max(1e-12)).clamp(0., 1.);
            let d = to.distance(along * t);
            if d < nearest.0 {
                nearest = (d, (i as f32 + t) / ends);
            }
        }
        nearest
    }

    fn sample(&self, x: usize, y: usize, size: usize, texel: Option<&Texel>, lid_travel: f32) -> ([u8; 4], f32, f32, f32) {
        let Self { base, cheek, traits, under_hair, shade, cut, brows, whiskers, build, .. } = *self;
        let mut height = 0.;
        let mut shine = 1.;
        let mut cavity = 0.;
        let (u, v) = ((x as f32 + 0.5) / size as f32, (y as f32 + 0.5) / size as f32);
        // Extend neutral skin into the gutter as well as over the neck.
        // The body UVs have no facial pigment or painted material mask.
        let mut painted = if u < 0.28 && v < 0.122 {
            (cheek * 255.).extend(128.).to_array()
        } else {
            bilinear(base, u, v)
        };
        let mut color = Vec3::new(painted[0], painted[1], painted[2]);
        // The painting holds shadows and make-up of its own (dark, orange
        // lids) and is brought to the person's skin from its cheek, which on
        // a light person with a dark painting turned them into stains. Keep
        // a third of it, and give the lips their own red: the skin below and the light do
        // that work.
        let lips = lip(u, v);
        let own = cheek * 255.;
        // Of its brows and the light above its eyes nothing: they left
        // orange and white stains beside the person's own brows.
        let keep = texel.map_or(0.35, |t| {
            let at = t.p * 1000.;
            0.35 * (1. - smooth(14., 20., at.x.abs()) * smooth(70., 60., at.x.abs()) * smooth(-2., 5., at.y) * smooth(38., 30., at.y))
        });
        color = (own * (color.max(Vec3::ONE) / own).powf(keep)).lerp(own * Vec3::new(0.86, 0.68, 0.69).lerp(Vec3::new(0.92, 0.65, 0.64), traits.fair), lips);
        // Redder and darker inwards, where a lip is thinnest and wet.
        color *= Vec3::ONE.lerp(Vec3::new(0.86, 0.72, 0.74), lips * smooth(0.016, 0.001, (u - 0.750).abs()));
        if let Some(t) = texel {
            // The painting calls the nose, the lips and the skin between
            // them no skin at all, and they shone like plastic. Here all is
            // skin, and the oil map says what shines.
            painted[3] = 128.;
            // Ease the painted falloff under the jaw to the neck's base
            // tone. Relief, pores and mottling use the same 3D point on
            // both sides of the split.
            let throat = smooth(-0.066, -0.097, t.p.y) * smooth(0.014, -0.006, t.p.z);
            color = color.lerp(cheek * 255., throat);
            let (relief, tint, oil, hollow) = skin(t, lips, traits, build);
            cavity = hollow;
            height = relief;
            shine = oil;
            color *= tint;
            // Under the hair the scalp is seen through it, in
            // its shade.
            // Through short hair the skin still shows; under
            // longer hair it does not, and what is seen there
            // is lit as hair: no sheen of skin in the sun.
            let hair = cut.grows(t.p);
            // Longer hair leans away from its roots: the first centimetre
            // behind the line lies open and is plain skin.
            let open = smooth(0.005, 0.03, cut.top) * (1. - cut.clipped(t.p));
            color = color.lerp(under_hair * 255., 0.88 * hair * cut.inside(t.p, 0.008 * open, 0.016 + 0.014 * open));
            // Deeper in, the hair stands over it: darker, the
            // more the less light the hair lets through.
            let deep = cut.under(t.p) * smooth(0.005, 0.03, cut.top);
            color = color.lerp(under_hair * 255. * (1. - shade), deep);
            painted[3] *= 1. - cut.under(t.p) * smooth(0.002, 0.012, cut.top);
            color = color.lerp(brows.color * 255., brows.painted(t.p));
            // Cut hairs of a beard, or the shade of a shaven one.
            let beard = whiskers.painted(t.p, lips);
            // What shows through the skin darkens it, also when it is grey.
            color = color.lerp((whiskers.color * 255.).min(color * whiskers.over_skin()), beard);
            // Stubble leaves the skin in view, and that shines as skin, less
            // so where the stubs break up its surface.
            shine *= 1. - (2.2 * beard).min(0.65);
            painted[3] *= 1. - 0.6 * beard * f32::from(whiskers.grown());
            // The lower lid's edge against the eye is wet and pink.
            let at = t.p * 1000.;
            let wet = smooth(0.45, 0.70, t.n.y) * smooth(-13., -10., at.y) * smooth(3., 0., at.y) * smooth(18., 21., at.x.abs())
                * smooth(48., 45., at.x.abs()) * smooth(1., 4., at.z);
            let under = lid_underside(t, lid_travel);
            color *= Vec3::ONE - Vec3::new(0.02, 0.24, 0.24) * wet.max(0.5 * under);
            shine += (1. - shine) * wet;
            if traits.makeup {
                // Follow the moving upper lid and the painted lip pigment.
                // No extra layer, mesh or per-frame material state.
                let at = t.p * 1000.;
                let eye = smooth(23., 11., (at.x.abs() - 31.).abs()) * smooth(-5., 8., at.z);
                let shadow = eye * smooth(-4., 4., at.y) * smooth(17., 4., at.y);
                let mouth = lips;
                color *= Vec3::ONE - Vec3::new(0.31, 0.40, 0.35) * shadow;
                color *= Vec3::ONE - Vec3::new(0.025, 0.36, 0.22) * mouth;
                let line = smooth(0.46, 0.87, t.lid / lid_travel);
                color = color.lerp(Vec3::new(16., 9., 8.), line * 0.94);
            }
            // Asked for piece by piece. Pigment covers the skin's own colour, and
            // thins out where it is rubbed out to.
            let paint = traits.paint;
            if let Some(lift) = paint.lift {
                color = super::warp_human::over(color / 255., lift) * 255.;
            }
            let mut cover = |pigment: Option<Vec3>, much: f32| if let Some(pigment) = pigment {
                color = color.lerp(pigment * 255., (much * paint.cover).clamp(0., 1.));
            };
            cover(paint.lips, 1.2 * smooth(0.25, 0.75, lips));
            let lid = smooth(23., 11., (at.x.abs() - 31.).abs()) * smooth(-5., 8., at.z) * smooth(-2., 3., at.y);
            cover(paint.lids, 0.9 * lid * smooth(17., 5., at.y));
            // From the apple of the cheek up towards the ear.
            let along = Vec2::new(at.x.abs() - 47., at.y + 33.).rotate(Vec2::from_angle(-0.45));
            cover(paint.cheeks, 0.55 * (-(along / Vec2::new(19., 11.)).length_squared()).exp());
            let (from_lashes, outward) = self.from_lashes(t);
            // A drawn line: finest at the nose, along the skin on either side.
            let thick = 0.0008 + 0.0009 * outward + 0.0006 * paint.liner;
            // Under a hooded lid its edge is all that shows.
            let line = smooth(thick + 0.0003, thick - 0.0002, from_lashes).max(under * smooth(0.0040, 0.0030, from_lashes))
                * smooth(0., 0.12, outward);
            color = color.lerp(Vec3::new(14., 9., 8.), 0.95 * (1.6 * paint.liner).min(1.) * line);
            // Between the roots of the lashes the skin is in their shade.
            color *= 1. - 0.5 * smooth(0.0011, 0.0002, from_lashes);
            // Their dark, broken line, for an eye too far off to show hairs.
            // (By how far the lid travels, it covered half of a shut one.)
            let rim = smooth(0.0016, 0.0006, from_lashes) * (1. - under);
            let lashes = 0.55 + 0.45 * smooth(-0.3, 0.3, noise(Vec3::new(t.p.x / 0.0005, 0., 0.), 1., traits.seed ^ 0x1a5));
            color = color.lerp(Vec3::new(14., 10., 9.), 0.6 * rim * lashes);
        }
        let [r, g, b] = color.to_array().map(|c| c.clamp(0., 255.) as u8);
        ([r, g, b, painted[3] as u8], height, shine, cavity)
    }
}

/// How much of a point is the underside of the upper lid, two millimetres
/// deep, against the eye.
fn lid_underside(t: &Texel, lid_travel: f32) -> f32 {
    smooth(-0.35, -0.65, t.n.y) * smooth(0.08, 0.3, t.lid / lid_travel) * t.inner
}

/// Tangent-space normal from relief along u and the image rows, using the
/// true distance between neighbouring texels on the face.
fn surface_normal(texels: &[Option<Texel>], height: &[[f32; 3]], i: usize, size: usize, cut: &super::warp_hair::Cut, lid_travel: f32) -> image::Rgba<u8> {
    let at = |i: usize| texels[i].as_ref().map(|t| (t.p, height[i][0]));
    let slope = |a: Option<(Vec3, f32)>, b: Option<(Vec3, f32)>| match (a, b) {
        (Some((pa, ha)), Some((pb, hb))) => {
            let d = pa.distance(pb);
            // Neighbours in the texture that are far apart on the
            // head lie across a seam.
            if d > 1e-6 && d < 0.007 { (hb - ha) / d } else { 0. }
        }
        _ => 0.,
    };
    let du = slope(at(i - 1), at(i + 1));
    let dv = slope(at(i - size), at(i + size));
    // t = dP/du, b = -dP/dv (shade.wgsl `perturb`).
    let n = Vec3::new(-du, dv, 1.).normalize();
    let [r, g, _] = n.to_array().map(|c| ((c * 0.5 + 0.5) * 255.).round() as u8);
    // The shader rebuilds z. Blue says how much of the sky the point sees.
    let b = texels[i].as_ref().map_or(255., |t| (t.open * (1. - height[i][2]) * 255.).round()) as u8;
    // Alpha (the shader's `gloss`): the upper half is how oily the
    // skin is. 0 where hair stands over it: that scalp is in
    // the hair's shade and reflects neither sun nor sky. At the
    // hairline the skin is in plain view and still skin.
    // The underside of the upper lid sees little but the eye below it.
    let bare = texels[i].as_ref().map_or(1., |t| {
        (1. - cut.under(t.p) * smooth(0.002, 0.012, cut.top)) * (1. - 0.6 * lid_underside(t, lid_travel))
    });
    image::Rgba([r, g, b, (bare * (0.5 + 0.49 * height[i][1]) * 255.) as u8])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unwrap(body: &[BodyVertex], indices: &[u32], eyes: Vec3, size: usize) -> Vec<Option<Texel>> {
        let mut texels = vec![None; size * size];
        unwrap_rows(body, indices, eyes, size, 0, &[], &mut texels);
        texels
    }

    fn fixture(seed: u64) -> (Vec<BodyVertex>, Vec<u32>, Vec3) {
        let person = render::humans::Instance::person(seed, Vec3::ZERO, 0., &Default::default());
        let (body, indices) = person.fitted_mesh(false);
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for v in body.iter().filter(|v| v.material == 6) {
            (lo, hi) = (lo.min(v.position), hi.max(v.position));
        }
        (body, indices, (lo + hi) * 0.5)
    }

    #[test]
    fn the_eye_patches_are_free_of_face() {
        let (body, indices, eyes) = fixture(7);
        let size = 512;
        let texels = unwrap(&body, &indices, eyes, size);
        for ([cu, cv], half) in EYE_PATCH {
            let reach = half * 1.12;
            let span = |c: f32| ((c - reach) * size as f32) as usize..=(((c + reach) * size as f32) as usize).min(size - 1);
            for (x, y) in span(cv).flat_map(|y| span(cu).map(move |x| (x, y))) {
                assert!(texels[y * size + x].is_none(), "face texel {x},{y} under an eye patch");
            }
        }
        let mut covered = 0;
        for t in &texels {
            covered += usize::from(t.is_some());
        }
        assert!(covered > size * size / 2, "the face fills most of its texture: {covered}");
    }

    #[test]
    fn neck_shares_the_face_bake_without_overlapping_the_head() {
        let (body, indices, eyes) = fixture(7);
        let size = 512;
        let mut throat = Vec::new();
        let mut head = Vec::new();
        for tri in indices.chunks_exact(3) {
            let verts = [0, 1, 2].map(|i| &body[tri[i] as usize]);
            if neck(verts) {
                for v in verts {
                    let [u, v] = neck_uv(v.uv);
                    assert!((0.01..0.28).contains(&u) && (0.01..0.122).contains(&v));
                }
                throat.extend_from_slice(tri);
            } else if verts[0].material == FACE {
                head.extend_from_slice(tri);
            }
        }
        let a = unwrap(&body, &head, eyes, size);
        let b = unwrap(&body, &throat, eyes, size);
        assert!(b.iter().flatten().count() > 1000);
        assert!(a.iter().zip(&b).all(|(a, b)| a.is_none() || b.is_none()));
        // The entire split loop below the jaw must have a textured
        // triangle on both sides, including behind the ear.
        let point = |v: &BodyVertex| (v.position * 20000.).round().as_ivec3();
        let face: std::collections::HashSet<_> = head.iter().map(|&i| point(&body[i as usize])).collect();
        let seam = body.iter().enumerate().filter(|(_, v)| v.material == 4 && face.contains(&point(v)));
        let mut matched = 0;
        for (i, v) in seam {
            if v.uv[1] < 0.28 {
                assert!(throat.contains(&(i as u32)), "untextured throat vertex at {:?}", v.position);
                matched += 1;
            }
        }
        // The unwrap duplicates the back of the loop at the nape.
        assert_eq!(matched, 49);
    }

    #[test]
    fn skin_differs_by_seed_and_has_relief() {
        let (body, indices, eyes) = fixture(7);
        let base = super::super::warp_human::tile(0);
        let cheek = Vec3::new(0.855, 0.659, 0.541);
        let cut = super::super::warp_hair::Cut::styled(1, super::super::warp_hair::Style::SidePart);
        let brows = Brows { color: Vec3::splat(0.1), thick: 0.5, spans: [(Vec3::splat(1.), Vec3::splat(-1.)); 2] };
        let whiskers = super::super::warp_beard::Whiskers::new(1, 0.9, 40., &cut, &body, eyes, None);
        let paint = FacePaint {
            base: &base, cheek, traits: Traits::new(1, 0.8), under_hair: Vec3::splat(0.2),
            shade: 0.3, cut: &cut, brows, whiskers: &whiskers, build: Build::of(&body, eyes), lashes: Default::default(),
        };
        let a = paint.bake(&body, &indices, eyes, 256, 41);
        let whole = paint.bake(&body, &indices, eyes, 256, 256);
        assert_eq!(a.albedo.as_raw(), whole.albedo.as_raw());
        assert_eq!(a.normal.as_raw(), whole.normal.as_raw());
        let b = face(&body, &indices, eyes, &base, cheek, Traits::new(2, 0.8), Vec3::splat(0.2), 0.3, &cut, brows, &whiskers, 256);
        assert_ne!(a.albedo.as_raw(), b.albedo.as_raw());
        let bent = a.normal.pixels().filter(|p| p[0].abs_diff(128) > 2 || p[1].abs_diff(128) > 2).count();
        assert!(bent > 256 * 256 / 20, "relief bends the normals: {bent}");
        // The shading mask in the painted alpha survives on the face (128
        // is skin); under the hair it goes to hair (0).
        let (skin, hair) = a.albedo.pixels().fold((0, 0), |(s, h), p| (s + usize::from(p[3] == 128), h + usize::from(p[3] < 16)));
        assert!(skin > 256 * 256 / 20 && hair > 256 * 256 / 20, "{skin} skin texels, {hair} under hair");
    }

    /// `cargo test -p assets --lib skin_maps -- --ignored` writes the maps
    /// of one person to build/human-skin for a look.
    #[test]
    #[ignore]
    fn skin_maps() {
        let person = render::humans::Instance::person(7, Vec3::ZERO, 0., &Default::default());
        let (body, indices) = person.fitted_mesh(false);
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        let (mut face_lo, mut face_hi) = (lo, hi);
        for v in &body {
            if v.material == 6 {
                (lo, hi) = (lo.min(v.position), hi.max(v.position));
            }
            if v.material == FACE {
                (face_lo, face_hi) = (face_lo.min(v.position), face_hi.max(v.position));
            }
        }
        let eyes = (lo + hi) * 0.5;
        eprintln!("eyes {lo} {hi}; face {face_lo} {face_hi}");
        let base = super::super::warp_human::tile(person.face_tile());
        let traits = Traits { seed: 7, age: 0.6, freckles: 0.5, flush: 0.8, fair: 0.8, ..Traits::new(7, 0.8) };
        let start = std::time::Instant::now();
        let maps = face(&body, &indices, eyes, &base, Vec3::new(0.855, 0.659, 0.541), traits, Vec3::splat(0.2), 0.3, &super::super::warp_hair::Cut::styled(1, super::super::warp_hair::Style::SidePart), Brows { color: Vec3::splat(0.1), thick: 0.5, spans: [(Vec3::splat(1.), Vec3::splat(-1.)); 2] }, &super::super::warp_beard::Whiskers::new(1, 0.9, 40., &super::super::warp_hair::Cut::styled(1, super::super::warp_hair::Style::SidePart), &body, eyes, None), 2048);
        eprintln!("{:?}", start.elapsed());
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../build/human-skin");
        std::fs::create_dir_all(&out).unwrap();
        maps.albedo.save(out.join("albedo.png")).unwrap();
        maps.normal.save(out.join("normal.png")).unwrap();
        // Where the head lies in the texture, for placing regions.
        let texels = unwrap(&body, &indices, eyes, 512);
        RgbaImage::from_fn(512, 512, |x, y| match &texels[y as usize * 512 + x as usize] {
            Some(t) => {
                let c = (t.p / 0.12 * 0.5 + Vec3::splat(0.5)) * 255.;
                image::Rgba([c.x as u8, c.y as u8, c.z as u8, 255])
            }
            None => image::Rgba([0, 0, 0, 255]),
        })
        .save(out.join("position.png"))
        .unwrap();
    }
}
