//! Surfaces painted at scene build: worn powder coat and webbing that tile,
//! and sheets of panel artwork (labels, borders, fasteners, hazard stripes)
//! drawn in metres and packed into texture layers. Every surface carries
//! colour, relief and a roughness/occlusion map, all from one height field.
use ab_glyph::{Font, FontRef, ScaleFont};
use glam::Vec3;
use render::scene::{Material, Scene, TextureSource, EMISSIVE};

const FONT: &[u8] = include_bytes!("../../../../engine/assets/fonts/BarlowCondensed-SemiBold.ttf");
/// Artwork resolution, pixels per metre.
const DENSITY: f32 = 2200.0;
const SHEET: usize = 2048;

pub const WHITE: Vec3 = Vec3::new(0.80, 0.82, 0.78);
pub const AMBER: Vec3 = Vec3::new(0.86, 0.62, 0.12);
pub const RED: Vec3 = Vec3::new(0.66, 0.09, 0.06);

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77) ^ seed.wrapping_mul(0xc2b2_ae3d);
    h ^= h >> 15; h = h.wrapping_mul(0x2c1b_3c6d); h ^= h >> 12; h = h.wrapping_mul(0x297a_2d39); h ^= h >> 15;
    h as f32 / u32::MAX as f32
}

/// Value noise that repeats every `period` cells.
fn noise(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (s(x - i), s(y - j));
    let at = |a: i32, b: i32| hash((i as i32 + a).rem_euclid(period), (j as i32 + b).rem_euclid(period), seed);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    mix(mix(at(0, 0), at(1, 0), u), mix(at(0, 1), at(1, 1), u), v)
}

/// Colour (sRGB 0..1), height in millimetres, roughness factor.
struct Sheet { n: usize, colour: Vec<Vec3>, height: Vec<f32>, rough: Vec<f32> }

impl Sheet {
    fn new(n: usize) -> Self { Self { n, colour: vec![Vec3::ZERO; n * n], height: vec![0.0; n * n], rough: vec![1.0; n * n] } }

    /// Colour, normal and material maps; `mm` is one pixel's size.
    fn source(&self, name: &str, mm: f32, wrap: bool) -> TextureSource {
        let n = self.n;
        let h = |x: i32, y: i32| {
            let k = |v: i32| if wrap { v.rem_euclid(n as i32) as usize } else { v.clamp(0, n as i32 - 1) as usize };
            self.height[k(y) * n + k(x)]
        };
        let rows = |f: &(dyn Fn(i32, i32) -> [u8; 4] + Sync)| {
            let mut px = vec![0u8; n * n * 4];
            let band = n.div_ceil(std::thread::available_parallelism().map_or(4, |c| c.get()));
            std::thread::scope(|s| {
                for (b, chunk) in px.chunks_mut(band * n * 4).enumerate() {
                    s.spawn(move || for (k, p) in chunk.chunks_exact_mut(4).enumerate() {
                        p.copy_from_slice(&f((k % n) as i32, (b * band + k / n) as i32));
                    });
                }
            });
            image::RgbaImage::from_raw(n as u32, n as u32, px).expect("sheet size")
        };
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let rgba = rows(&|x, y| { let c = self.colour[y as usize * n + x as usize]; [byte(c.x), byte(c.y), byte(c.z), 255] });
        let normal = rows(&|x, y| {
            let g = Vec3::new(h(x - 1, y) - h(x + 1, y), h(x, y + 1) - h(x, y - 1), 2.0 * mm).normalize();
            [byte(g.x * 0.5 + 0.5), byte(g.y * 0.5 + 0.5), byte(g.z * 0.5 + 0.5), 255]
        });
        let orm = rows(&|x, y| {
            // Crevices: lower than what surrounds them.
            let mut round = 0.0;
            for (dx, dy) in [(3, 0), (-3, 0), (0, 3), (0, -3), (6, 6), (-6, 6), (6, -6), (-6, -6)] { round += h(x + dx, y + dy); }
            let deep = (round / 8.0 - h(x, y)).max(0.0);
            [byte(1.0 / (1.0 + deep * 1.6)), byte(self.rough[y as usize * n + x as usize]), 255, 255]
        });
        TextureSource { name: name.into(), rgba, normal: Some(normal), orm: Some(orm) }
    }
}

fn add(scene: &mut Scene, source: TextureSource) -> i32 {
    scene.textures.push(source);
    (scene.textures.len() - 1) as i32
}

/// The stripes of a zebra crossing on asphalt, eight to a sheet along u and the
/// same all along v: from afar its smaller copies are the grey they come to.
pub fn stripes(scene: &mut Scene, share: f32, line: f32, road: f32) -> i32 {
    let n = 1024;
    let mut s = Sheet::new(n);
    let srgb = |v: f32| v.powf(1.0 / 2.2);
    for y in 0..n { for x in 0..n {
        let off = ((x as f32 + 0.5) / 128.0).fract() - 0.5;
        // One pixel is 9 mm: the edge is a little soft, the paint worn.
        let paint = ((share * 0.5 - off.abs()) * 128.0 + 0.5).clamp(0.0, 1.0);
        let worn = 1.0 - 0.10 * (((x / 5 * 7919 + y / 5 * 104_729) % 97) as f32 / 97.0);
        s.colour[y * n + x] = Vec3::splat(srgb(road + (line * worn - road) * paint));
        s.rough[y * n + x] = 0.92 - 0.12 * paint;
    } }
    add(scene, s.source("rotorwash-stripes", 9.0, true))
}

/// Powder-coated metal that hands and boots have worn: a fine orange peel,
/// polished patches and thin scratches. Grey, to be tinted.
pub fn paint(scene: &mut Scene) -> i32 {
    let n = 1024;
    let mut s = Sheet::new(n);
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f32 / n as f32, y as f32 / n as f32);
            let peel = noise(u * 256.0, v * 256.0, 256, 1) * 0.6 + noise(u * 128.0, v * 128.0, 128, 2) * 0.4;
            let worn = noise(u * 5.0, v * 5.0, 5, 3) * 0.6 + noise(u * 13.0, v * 13.0, 13, 4) * 0.4;
            let grime = noise(u * 9.0, v * 3.0, 9, 5);
            let k = y * n + x;
            s.height[k] = peel * 0.055;
            s.colour[k] = Vec3::splat(0.80 + 0.05 * worn + 0.05 * peel - 0.07 * (grime - 0.5));
            s.rough[k] = 0.98 - 0.16 * ((worn - 0.35) * 1.6).clamp(0.0, 1.0);
        }
    }
    // Scratches: short, thin, mostly one way.
    for i in 0..150 {
        let r = |k: i32| hash(i, k, 77);
        let a = (r(0) - 0.5) * 1.1 + if r(1) > 0.8 { 1.5 } else { 0.0 };
        let (mut x, mut y) = (r(2) * n as f32, r(3) * n as f32);
        for _ in 0..(20.0 + r(4) * r(4) * 170.0) as usize {
            let k = (y as i32).rem_euclid(n as i32) as usize * n + (x as i32).rem_euclid(n as i32) as usize;
            s.colour[k] = s.colour[k].lerp(Vec3::ONE, 0.25 + 0.5 * r(5));
            s.height[k] -= 0.04;
            s.rough[k] *= 0.8;
            x += a.cos(); y += a.sin();
        }
    }
    add(scene, s.source("rotorwash-paint", crate::kit::TILE * 1000.0 / n as f32, true))
}

/// Woven webbing and seat covers, grey, to be tinted.
pub fn webbing(scene: &mut Scene) -> i32 {
    let n = 1024;
    let mut s = Sheet::new(n);
    let threads = 128.0;
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f32 / n as f32 * threads, y as f32 / n as f32 * threads);
            let over = ((u.floor() + v.floor()) as i32).rem_euclid(2) == 0;
            let bump = |t: f32| (t.fract() * std::f32::consts::PI).sin();
            let h = if over { bump(u) * (0.6 + 0.4 * bump(v)) } else { bump(v) * (0.6 + 0.4 * bump(u)) };
            let dirt = noise(u / 16.0, v / 16.0, 8, 9);
            let k = y * n + x;
            s.height[k] = h * 0.7;
            s.colour[k] = Vec3::splat(0.55 + 0.25 * h + 0.16 * (dirt - 0.5) + 0.06 * hash(x as i32 / 8, y as i32 / 8, 4));
        }
    }
    add(scene, s.source("rotorwash-webbing", crate::kit::TILE * 1000.0 / n as f32, true))
}

/// Raised diamond tread for the floor, grey, to be tinted.
pub fn tread(scene: &mut Scene) -> i32 {
    let n = 1024;
    let mut s = Sheet::new(n);
    let cells = 14.0;
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f32 / n as f32 * cells, y as f32 / n as f32 * cells);
            let flip = ((u.floor() + v.floor()) as i32).rem_euclid(2) == 0;
            let (a, b) = (u.fract() - 0.5, v.fract() - 0.5);
            let (l, w) = if flip { (a + b, a - b) } else { (a - b, a + b) };
            let d = 1.0 - ((l / 0.62).powi(2) + (w / 0.17).powi(2));
            let h = (d * 2.0).clamp(0.0, 1.0);
            let worn = noise(u / 2.0, v / 2.0, 7, 12);
            let k = y * n + x;
            s.height[k] = h * 1.3;
            s.colour[k] = Vec3::splat(0.55 + 0.30 * h * worn + 0.12 * (worn - 0.5));
            s.rough[k] = 1.0 - 0.45 * h * worn;
        }
    }
    add(scene, s.source("rotorwash-tread", crate::kit::TILE * 1000.0 / n as f32, true))
}

/// Text alignment about its anchor.
#[derive(Clone, Copy, PartialEq)]
pub enum Align { Left, Centre, Right }

/// Where a drawn plate landed: its material and texture rectangle.
#[derive(Clone, Copy, Debug)]
pub struct Printed {
    pub material: u32,
    /// The same artwork lit from behind.
    pub glow: u32,
    pub uv: [f32; 4],
}

/// Packs plates of artwork into sheets, row by row.
pub struct Press { sheets: Vec<Sheet>, materials: Vec<[u32; 2]>, x: usize, y: usize, row: usize }

impl Press {
    pub fn new() -> Self { Self { sheets: Vec::new(), materials: Vec::new(), x: 0, y: 0, row: 0 } }

    /// Draw a plate of `w` by `h` metres.
    pub fn plate(&mut self, scene: &mut Scene, w: f32, h: f32, draw: impl FnOnce(&mut Canvas)) -> Printed {
        const GAP: usize = 6;
        let (pw, ph) = ((w * DENSITY).ceil() as usize, (h * DENSITY).ceil() as usize);
        assert!(pw + GAP <= SHEET && ph + GAP <= SHEET, "a {w} by {h} m plate does not fit a sheet");
        if self.x + pw + GAP > SHEET { self.x = 0; self.y += self.row; self.row = 0; }
        if self.sheets.is_empty() || self.y + ph + GAP > SHEET {
            self.sheets.push(Sheet::new(SHEET));
            // The layer is set in `finish`, once the artwork is complete.
            let mut material = |flags, scale| scene.add_material(Material { tint: [1.0; 3], layer: -1, roughness: 0.72, flags, scale, metal: 0.0 });
            self.materials.push([material(0, 1.0), material(EMISSIVE, 2200.0)]);
            (self.x, self.y, self.row) = (0, 0, 0);
        }
        let k = self.sheets.len() - 1;
        let mut canvas = Canvas { sheet: &mut self.sheets[k], x0: self.x, y0: self.y, w: pw, h: ph };
        draw(&mut canvas);
        let n = SHEET as f32;
        let uv = [self.x as f32 / n, self.y as f32 / n, (self.x + pw) as f32 / n, (self.y + ph) as f32 / n];
        self.x += pw + GAP;
        self.row = self.row.max(ph + GAP);
        Printed { material: self.materials[k][0], glow: self.materials[k][1], uv }
    }

    /// Hand the finished sheets to the scene.
    pub fn finish(self, scene: &mut Scene) {
        for (i, (sheet, material)) in self.sheets.iter().zip(self.materials).enumerate() {
            let layer = add(scene, sheet.source(&format!("rotorwash-panels-{i}"), 1000.0 / DENSITY, false));
            for m in material { scene.materials[m as usize].layer = layer; }
        }
    }
}

/// One plate being drawn. Coordinates are metres from its centre, x right
/// and y down (towards the reader).
pub struct Canvas<'a> { sheet: &'a mut Sheet, x0: usize, y0: usize, w: usize, h: usize }

impl Canvas<'_> {
    pub fn size(&self) -> (f32, f32) { (self.w as f32 / DENSITY, self.h as f32 / DENSITY) }

    /// Blend a shape: `cover(x, y)` in metres gives 0..1.
    fn shape(&mut self, area: [f32; 4], cover: impl Fn(f32, f32) -> f32, mut apply: impl FnMut(&mut Vec3, &mut f32, &mut f32, f32)) {
        let px = |v: f32, half: usize| v * DENSITY + half as f32 * 0.5;
        let lo = |v: f32, half: usize| (px(v, half) - 2.0).floor().max(0.0) as usize;
        let hi = |v: f32, half: usize| (px(v, half) + 2.0).ceil().clamp(0.0, half as f32) as usize;
        for j in lo(area[1], self.h)..hi(area[3], self.h) {
            for i in lo(area[0], self.w)..hi(area[2], self.w) {
                let (x, y) = ((i as f32 + 0.5 - self.w as f32 * 0.5) / DENSITY, (j as f32 + 0.5 - self.h as f32 * 0.5) / DENSITY);
                let a = cover(x, y).clamp(0.0, 1.0);
                if a <= 0.0 { continue; }
                let k = (self.y0 + j) * self.sheet.n + self.x0 + i;
                apply(&mut self.sheet.colour[k], &mut self.sheet.height[k], &mut self.sheet.rough[k], a);
            }
        }
    }

    fn whole(&self) -> [f32; 4] { let (w, h) = self.size(); [-w * 0.5, -h * 0.5, w * 0.5, h * 0.5] }

    /// The plate's own paint, rubbed brighter along its edges.
    pub fn ground(&mut self, colour: Vec3) {
        let (w, h) = self.size();
        let seed = (self.x0 * 31 + self.y0 * 17) as u32;
        let area = self.whole();
        let mut texel = 0;
        self.shape(area, |x, y| {
            let edge = (w * 0.5 - x.abs()).min(h * 0.5 - y.abs());
            let n = noise(x * 220.0 + 64.0, y * 220.0 + 64.0, 4096, seed) * 0.6 + noise(x * 700.0 + 128.0, y * 700.0 + 128.0, 4096, seed + 1) * 0.4;
            ((0.0022 - edge) / 0.0022 + n * 1.7 - 1.0).clamp(0.0, 1.0) * 0.5 + 0.001
        }, |c, z, r, a| {
            let g = hash(texel, 0, seed + 2);
            texel += 1;
            *c = colour * (0.92 + 0.12 * g) + Vec3::splat(a * 0.30);
            *z = g * 0.035;
            *r = 0.95 - a * 0.4;
        });
    }

    /// A filled rectangle with rounded corners.
    pub fn block(&mut self, cx: f32, cy: f32, w: f32, h: f32, r: f32, colour: Vec3) {
        let d = rounded(cx, cy, w, h, r);
        self.shape([cx - w * 0.5, cy - h * 0.5, cx + w * 0.5, cy + h * 0.5], |x, y| 0.5 - d(x, y) * DENSITY, |c, _, _, a| *c = c.lerp(colour, a));
    }

    /// A rectangle's outline of width `t`.
    pub fn frame(&mut self, cx: f32, cy: f32, w: f32, h: f32, r: f32, t: f32, colour: Vec3) {
        let d = rounded(cx, cy, w, h, r);
        self.shape([cx - w * 0.5 - t, cy - h * 0.5 - t, cx + w * 0.5 + t, cy + h * 0.5 + t],
            |x, y| 0.5 + (t * 0.5 - d(x, y).abs()) * DENSITY, |c, _, _, a| *c = c.lerp(colour, a));
    }

    /// Sink or raise a rounded rectangle by `mm` with soft walls.
    pub fn relief(&mut self, cx: f32, cy: f32, w: f32, h: f32, r: f32, mm: f32) {
        let d = rounded(cx, cy, w, h, r);
        self.shape([cx - w * 0.5, cy - h * 0.5, cx + w * 0.5, cy + h * 0.5], |x, y| 0.5 - d(x, y) * DENSITY * 0.5, |_, z, _, a| *z += mm * a);
    }

    pub fn line(&mut self, a: [f32; 2], b: [f32; 2], t: f32, colour: Vec3) {
        let (ax, ay, dx, dy) = (a[0], a[1], b[0] - a[0], b[1] - a[1]);
        let l2 = (dx * dx + dy * dy).max(1e-12);
        self.shape([a[0].min(b[0]) - t, a[1].min(b[1]) - t, a[0].max(b[0]) + t, a[1].max(b[1]) + t], |x, y| {
            let s = (((x - ax) * dx + (y - ay) * dy) / l2).clamp(0.0, 1.0);
            0.5 + (t * 0.5 - ((x - ax - dx * s).powi(2) + (y - ay - dy * s).powi(2)).sqrt()) * DENSITY
        }, |c, _, _, a| *c = c.lerp(colour, a));
    }

    pub fn disc(&mut self, cx: f32, cy: f32, r: f32, colour: Vec3) { self.block(cx, cy, r * 2.0, r * 2.0, r, colour); }

    /// A quarter-turn panel fastener.
    pub fn fastener(&mut self, cx: f32, cy: f32, r: f32) {
        let turn = hash((cx * 9000.0) as i32, (cy * 9000.0) as i32, 5) * 3.0;
        self.disc(cx, cy, r * 1.25, Vec3::splat(0.05));
        self.relief(cx, cy, r * 2.6, r * 2.6, r * 1.3, -0.5);
        self.disc(cx, cy, r, Vec3::splat(0.42));
        self.relief(cx, cy, r * 1.9, r * 1.9, r, 0.6);
        let (s, c) = turn.sin_cos();
        self.line([cx - c * r * 0.7, cy - s * r * 0.7], [cx + c * r * 0.7, cy + s * r * 0.7], r * 0.36, Vec3::splat(0.08));
    }

    pub fn fasteners(&mut self, inset: f32) {
        let (w, h) = self.size();
        for x in [-1.0f32, 1.0] { for y in [-1.0f32, 1.0] { self.fastener(x * (w * 0.5 - inset), y * (h * 0.5 - inset), 0.0036); } }
    }

    /// Yellow and black stripes in a rectangle.
    pub fn hazard(&mut self, cx: f32, cy: f32, w: f32, h: f32) {
        self.block(cx, cy, w, h, 0.0008, Vec3::splat(0.05));
        let d = rounded(cx, cy, w, h, 0.0008);
        self.shape([cx - w * 0.5, cy - h * 0.5, cx + w * 0.5, cy + h * 0.5], |x, y| {
            let s = ((x + y) / 0.0075).rem_euclid(2.0);
            (0.5 - d(x, y) * DENSITY).min(0.5 + (0.5 - (s - 1.0).abs()) * 0.0075 * DENSITY * 0.7)
        }, |c, _, _, a| *c = c.lerp(Vec3::new(0.86, 0.62, 0.05), a));
    }

    /// The width text of `size` metres (capital height) takes.
    pub fn measure(text: &str, size: f32) -> f32 {
        let font = FontRef::try_from_slice(FONT).expect("bundled font");
        let scaled = font.as_scaled(ab_glyph::PxScale::from(size * DENSITY / CAPITALS));
        text.chars().map(|c| scaled.h_advance(font.glyph_id(c))).sum::<f32>() / DENSITY
    }

    /// Text whose capitals are `size` metres high, centred on `cy`.
    pub fn text(&mut self, text: &str, cx: f32, cy: f32, size: f32, align: Align, colour: Vec3) {
        let font = FontRef::try_from_slice(FONT).expect("bundled font");
        let scale = ab_glyph::PxScale::from(size * DENSITY / CAPITALS);
        let scaled = font.as_scaled(scale);
        let wide = Self::measure(text, size) * DENSITY;
        let mut x = self.w as f32 * 0.5 + cx * DENSITY - match align { Align::Left => 0.0, Align::Centre => wide * 0.5, Align::Right => wide };
        let baseline = self.h as f32 * 0.5 + (cy + size * 0.5) * DENSITY;
        for ch in text.chars() {
            let id = font.glyph_id(ch);
            let glyph = id.with_scale_and_position(scale, ab_glyph::point(x, baseline));
            x += scaled.h_advance(id);
            let Some(outline) = font.outline_glyph(glyph) else { continue };
            let b = outline.px_bounds();
            outline.draw(|i, j, a| {
                let (px, py) = (b.min.x as i32 + i as i32, b.min.y as i32 + j as i32);
                if px < 0 || py < 0 || px >= self.w as i32 || py >= self.h as i32 { return; }
                let k = (self.y0 + py as usize) * self.sheet.n + self.x0 + px as usize;
                let c = &mut self.sheet.colour[k];
                *c = c.lerp(colour, a.clamp(0.0, 1.0));
            });
        }
    }

    /// Text shrunk to fit `wide` metres.
    pub fn fitted(&mut self, text: &str, cx: f32, cy: f32, size: f32, wide: f32, colour: Vec3) {
        let k = (wide / Self::measure(text, size)).min(1.0);
        self.text(text, cx, cy, size * k, Align::Centre, colour);
    }
}

/// Capital height over the font's line height (ab_glyph scales by the latter).
const CAPITALS: f32 = 0.58;

fn rounded(cx: f32, cy: f32, w: f32, h: f32, r: f32) -> impl Fn(f32, f32) -> f32 {
    move |x, y| {
        let r = r.min(w * 0.5).min(h * 0.5);
        let (dx, dy) = ((x - cx).abs() - w * 0.5 + r, (y - cy).abs() - h * 0.5 + r);
        (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plates_do_not_overlap_and_carry_their_text() {
        let mut scene = Scene::default();
        let mut press = Press::new();
        let mut seen: Vec<Printed> = Vec::new();
        for k in 0..14 {
            let p = press.plate(&mut scene, 0.21, 0.15 + k as f32 * 0.002, |c| { c.ground(Vec3::splat(0.1)); c.text("BATT", 0.0, 0.0, 0.006, Align::Centre, WHITE); });
            for q in &seen {
                let apart = p.uv[0] >= q.uv[2] || q.uv[0] >= p.uv[2] || p.uv[1] >= q.uv[3] || q.uv[1] >= p.uv[3];
                assert!(p.material != q.material || apart, "{p:?} over {q:?}");
            }
            seen.push(p);
        }
        press.finish(&mut scene);
        let m = &scene.materials[seen[0].material as usize];
        let texture = &scene.textures[m.layer as usize];
        let bright = texture.rgba.pixels().filter(|p| p[0] > 150).count();
        assert!(bright > 14 * 60, "labels are printed: {bright} bright texels");
        assert!(texture.normal.is_some() && texture.orm.is_some());
    }
}
