//! Existing image processing, unchanged; shared by cache misses and CPU parity tests.
use crate::cutout_mips;
use crate::texture_cache::Settings;
pub(crate) fn build(src:Option<&image::RgbaImage>, settings:Settings, enabled:bool, layer:usize)
    -> (Vec<image::RgbaImage>,crate::startup_profile::TextureLayerProfile) {
    let Settings{size,format,fill,charts,linear_cutout_rgb}=settings;
    let mips=size.ilog2()+1;
        let start=enabled.then(web_time::Instant::now);
        let mut timing=crate::startup_profile::TextureLayerProfile{layer,source_size:src.map_or([0,0],|s|[s.width(),s.height()]),..Default::default()};
        let Some(src) = src else {
            let out:Vec<_>=(0..mips).map(|m| image::RgbaImage::from_pixel((size >> m).max(1), (size >> m).max(1), image::Rgba(fill))).collect();
            timing.base_resize_ms=crate::startup_profile::elapsed(start);timing.total_cpu_ms=timing.base_resize_ms;
            timing.output_bytes=out.iter().map(|i|i.as_raw().len()as u64).sum();return (out,timing);
        };
        let mut img = if src.dimensions() == (size, size) { src.clone() } else { resize(src, size) };
        timing.base_resize_ms=crate::startup_profile::elapsed(start);
        let alpha_start=enabled.then(web_time::Instant::now);
        let cutout = charts > 0 && img.pixels().any(|p| p[3] < 250);
        let charts = if cutout { charts } else { 0 };
        // Each chart's coverage at full size, and the alpha scale its last mip got.
        let mut balance = (0..charts * charts).map(|c| (coverage(&img, chart(size, charts, c), 1.0, charts > 1), 1.0f32)).collect::<Vec<_>>();
        timing.alpha_analysis_ms=crate::startup_profile::elapsed(alpha_start);
        let copy_start=enabled.then(web_time::Instant::now);
        let mut out = vec![img.clone()];
        timing.chain_copy_ms=crate::startup_profile::elapsed(copy_start);
        for mip in 1..mips {
            let resize_start=enabled.then(web_time::Instant::now);
            let s = (size >> mip).max(1);
            img = resize(&img, s);
            timing.mip_resize_ms+=crate::startup_profile::elapsed(resize_start);
            let coverage_start=enabled.then(web_time::Instant::now);
            for (c, (target, k)) in balance.iter_mut().enumerate() {
                let area = chart(s, charts, c as u32);
                *k = coverage_scale(&img, area, *target, charts > 1);
                scale_alpha(&mut img, area, *k);
            }
            timing.coverage_ms+=crate::startup_profile::elapsed(coverage_start);
            let copy_start=enabled.then(web_time::Instant::now);
            out.push(img.clone());
            timing.chain_copy_ms+=crate::startup_profile::elapsed(copy_start);
        }
        let rgb_start=enabled.then(web_time::Instant::now);
        if linear_cutout_rgb && cutout && format == wgpu::TextureFormat::Rgba8UnormSrgb {
            // Keep the alpha chain byte-identical. RGB must start at the source,
            // before even the base resize can mix transparent black into leaves.
            cutout_mips::correct_rgb(src, &mut out);
        }
        timing.linear_rgb_ms=crate::startup_profile::elapsed(rgb_start);
        timing.total_cpu_ms=crate::startup_profile::elapsed(start);
        timing.output_bytes=out.iter().map(|i|i.as_raw().len()as u64).sum();
        (out,timing)
}

/// Square resize with a triangle filter. A browser bakes on its only thread
/// while the page waits, so there a power-of-two step is a plain 2x2
/// average (down) or a linear blend of neighbours (up), several times
/// faster than the general filter and nearly the same image.
fn resize(img: &image::RgbaImage, size: u32) -> image::RgbaImage {
    #[cfg(target_arch = "wasm32")]
    {
        let (w, h) = img.dimensions();
        if w == h && w.is_power_of_two() && size.is_power_of_two() {
            let mut out = std::borrow::Cow::Borrowed(img);
            while out.width() > size { out = std::borrow::Cow::Owned(half(&out)); }
            while out.width() < size { out = std::borrow::Cow::Owned(double(&out)); }
            return out.into_owned();
        }
    }
    image::imageops::resize(img, size, size, image::imageops::FilterType::Triangle)
}

#[cfg(any(target_arch = "wasm32", test))]
fn half(img: &image::RgbaImage) -> image::RgbaImage {
    let (w, h) = img.dimensions();
    let (ow, oh) = ((w / 2).max(1), (h / 2).max(1));
    let src = img.as_raw();
    let mut out = vec![0u8; (ow * oh * 4) as usize];
    for y in 0..oh as usize {
        let (y0, y1) = ((2 * y).min(h as usize - 1), (2 * y + 1).min(h as usize - 1));
        for x in 0..ow as usize {
            let (x0, x1) = ((2 * x).min(w as usize - 1), (2 * x + 1).min(w as usize - 1));
            for c in 0..4 {
                let at = |xx: usize, yy: usize| src[(yy * w as usize + xx) * 4 + c] as u32;
                out[(y * ow as usize + x) * 4 + c] = ((at(x0, y0) + at(x1, y0) + at(x0, y1) + at(x1, y1) + 2) / 4) as u8;
            }
        }
    }
    image::RgbaImage::from_raw(ow, oh, out).unwrap()
}

/// Twice the size; each new texel 3:1 between its nearest source texels
/// (a bilinear upscale, edges clamped).
#[cfg(any(target_arch = "wasm32", test))]
fn double(img: &image::RgbaImage) -> image::RgbaImage {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let (ow, oh) = (w * 2, h * 2);
    let src = img.as_raw();
    let mut out = vec![0u8; ow * oh * 4];
    for y in 0..oh {
        let (ya, yb) = (y / 2, if y % 2 == 0 { (y / 2).saturating_sub(1) } else { (y / 2 + 1).min(h - 1) });
        for x in 0..ow {
            let (xa, xb) = (x / 2, if x % 2 == 0 { (x / 2).saturating_sub(1) } else { (x / 2 + 1).min(w - 1) });
            for c in 0..4 {
                let at = |xx: usize, yy: usize| src[(yy * w + xx) * 4 + c] as u32;
                let v = 9 * at(xa, ya) + 3 * at(xb, ya) + 3 * at(xa, yb) + at(xb, yb);
                out[(y * ow + x) * 4 + c] = ((v + 8) / 16) as u8;
            }
        }
    }
    image::RgbaImage::from_raw(ow as u32, oh as u32, out).unwrap()
}

/// The texels [x0, y0, x1, y1] of chart `index` (row by row) of `charts` per side.
fn chart(size: u32, charts: u32, index: u32) -> [u32; 4] {
    let (x, y) = (index % charts, index / charts);
    let edge = |k: u32| k * size / charts;
    [edge(x), edge(y), edge(x + 1), edge(y + 1)]
}

/// Fraction of a chart that passes a 0.5 alpha test with alpha scaled by `k`.
/// `between`: as the sampler sees it, blended between texels. A lone texel of
/// needles then covers half of itself, where counting texels calls it whole.
fn coverage(img: &image::RgbaImage, [x0, y0, x1, y1]: [u32; 4], k: f32, between: bool) -> f32 {
    let (width, raw) = (img.width() as usize, img.as_raw());
    let alpha = |x: u32, y: u32| (raw[(y as usize * width + x as usize) * 4 + 3] as f32 * k).min(255.0);
    let area = ((x1 - x0) * (y1 - y0)).max(1) as f32;
    if !between {
        return (y0..y1).map(|y| (x0..x1).filter(|&x| alpha(x, y) >= 127.5).count()).sum::<usize>() as f32 / area;
    }
    // Sixteen samples a texel, and nothing beyond the chart's edge.
    let at = |x: i64, y: i64| if x < x0 as i64 || y < y0 as i64 || x >= x1 as i64 || y >= y1 as i64 { 0.0 } else { alpha(x as u32, y as u32) };
    let mut n = 0usize;
    for y in y0 as i64 - 1..y1 as i64 {
        for x in x0 as i64 - 1..x1 as i64 {
            let [a, b, c, d] = [at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];
            if a.max(b).max(c).max(d) < 127.5 { continue; }
            if a.min(b).min(c).min(d) >= 127.5 { n += 16; continue; }
            for s in 0..16 {
                let (u, v) = (((s % 4) as f32 + 0.5) / 4.0, ((s / 4) as f32 + 0.5) / 4.0);
                n += ((a * (1.0 - u) + b * u) * (1.0 - v) + (c * (1.0 - u) + d * u) * v >= 127.5) as usize;
            }
        }
    }
    n as f32 / (16.0 * area)
}

/// The scale for a mip's alpha at which as many texels pass the alpha test as
/// at full size: foliage keeps its density in the distance instead of
/// thinning out. In a few texels no scale gives that number: the next one up,
/// or sparse needles would vanish from the last mips.
fn coverage_scale(img: &image::RgbaImage, area: [u32; 4], target: f32, between: bool) -> f32 {
    let (mut lo, mut hi) = (0.25f32, 8.0f32);
    for _ in 0..12 {
        let mid = (lo + hi) * 0.5;
        if coverage(img, area, mid, between) < target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hi
}

fn scale_alpha(img: &mut image::RgbaImage, [x0, y0, x1, y1]: [u32; 4], k: f32) {
    for y in y0..y1 {
        for x in x0..x1 {
            let p = img.get_pixel_mut(x, y);
            // Rounded: the texel that decides the scale sits right on the test.
            p[3] = (p[3] as f32 * k).min(255.0).round() as u8;
        }
    }
}

#[cfg(test)]
mod chart_tests {
    use super::*;
    /// A solid chart beside sparse needles: the needles keep their coverage
    /// in the small mips instead of paying for the solid one.
    #[test]
    fn every_chart_of_an_atlas_keeps_its_own_coverage() {
        // Irregular like leaves: a regular pattern averages to one flat alpha.
        let speck = |x: u32, y: u32| ((x as f32 * 12.9898 + y as f32 * 78.233).sin() * 43758.547).rem_euclid(1.0);
        let atlas = image::RgbaImage::from_fn(256, 256, |x, y| {
            let on = match (x / 128, y / 128) { (0, 0) => true, (1, 0) => speck(x, y) < 0.125, (0, 1) => speck(x / 2, y / 2) < 0.4, _ => false };
            image::Rgba([255, 255, 255, if on { 255 } else { 0 }])
        });
        let settings = |charts| Settings { size: 256, format: wgpu::TextureFormat::Rgba8UnormSrgb, fill: [0; 4], charts, linear_cutout_rgb: true };
        let mips = |charts| build(Some(&atlas), settings(charts), false, 0).0;
        let kept = |mip: &image::RgbaImage, c| coverage(mip, chart(mip.width(), 2, c), 1.0, true);
        // Down to 2 x 2 texels a chart, where one texel of needles must stay.
        for mip in &mips(2)[..7] {
            for (c, full) in [(0, 1.0), (1, 0.125), (2, 0.4), (3, 0.0f32)] {
                assert!((kept(mip, c) - full).abs() < 0.2 && (kept(mip, c) > 0.0) == (full > 0.0), "{} px, chart {c}: {} of {full}", mip.width(), kept(mip, c));
            }
        }
        assert_eq!(kept(&mips(1)[4], 1), 0.0, "balanced as one image the needles vanish");
    }
}

#[cfg(test)]
mod fast_resize_tests {
    use super::*;
    #[test]
    fn half_and_double_keep_a_flat_colour_and_the_average() {
        let flat = image::RgbaImage::from_pixel(8, 8, image::Rgba([10, 200, 30, 255]));
        assert_eq!(half(&flat).get_pixel(1, 1), &image::Rgba([10, 200, 30, 255]));
        assert_eq!(double(&flat).dimensions(), (16, 16));
        assert_eq!(double(&flat).get_pixel(5, 9), &image::Rgba([10, 200, 30, 255]));
        let mut checker = image::RgbaImage::new(2, 2);
        for (x, y, p) in checker.enumerate_pixels_mut() { *p = image::Rgba([if (x + y) % 2 == 0 { 0 } else { 200 }, 0, 0, 255]); }
        assert_eq!(half(&checker).get_pixel(0, 0)[0], 100);
    }
}
