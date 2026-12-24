//! Distant alpine relief in the sky panorama. The closer, forested hills
//! remain world geometry. Elevations here are angles, in radians.
use glam::Vec3;
use sideways::vegetation::Season;
use std::f32::consts::{PI, TAU};

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// Like the distant forest, use a stage-keyed integer lattice. Wrap the
// longitude in the lattice itself, including both sides of each derivative.
fn field(seed: u32, turns: f32, period: i32, height: f32) -> Vec3 {
    let x = turns * period as f32;
    let i = x.floor() as i32;
    let j = height.floor() as i32;
    let (u, v) = (x - x.floor(), height - height.floor());
    let value = |a: i32, b: i32| {
        let mut h = ((a & (period - 1)) as u32).wrapping_mul(0x9e3779b9)
            ^ (b as u32).wrapping_mul(0x85ebca6b)
            ^ seed;
        h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
        h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
        ((h ^ (h >> 16)) >> 8) as f32 / 8_388_608.0 - 1.0
    };
    let (a, b) = (value(i, j), value(i + 1, j));
    let (c, d) = (value(i, j + 1), value(i + 1, j + 1));
    let (s, t) = (smooth(u), smooth(v));
    let cross = a - b - c + d;
    Vec3::new(
        a + s * (b - a) + t * (c - a + s * cross),
        6.0 * u * (1.0 - u) * (b - a + t * cross),
        6.0 * v * (1.0 - v) * (c - a + s * cross),
    )
}

// Profiles ordered from the nearer wooded spurs to the distant high rock.
// Each range has its own watershed, sharing only the broad valley openings.
fn crest(seed: u32, turns: f32, layer: usize) -> f32 {
    // Two low passes give the valley room to open out on both sides.
    // Warp their bearings independently so the peaks don't form a wall.
    let basin = turns * 2.0 + field(seed ^ 0x7d37, turns + 0.19, 4, 0.0).x * 0.17;
    let pass = 1.0 - smooth((basin - basin.floor() - 0.5).abs() * 7.0);
    let seed = seed ^ [0x73a813, 0xd543cc, 0xe180b7][layer];
    let u = turns + field(seed, turns, 8, 0.0).x * 0.016;
    let mut relief = field(seed ^ 0x51f1, u, 8, 0.0).x;
    let mut scale = 0.62;
    for period in [16, 32, 64, 128, 256, 512, 1024] {
        let n = field(seed ^ period as u32, u, period, 0.0).x;
        relief += scale * (0.50 - (n * n + 0.009).sqrt()) * 1.8;
        scale *= 0.59;
    }
    let base = [0.100, 0.151, 0.218][layer];
    let h = base * (1.0 + 0.44 * relief / (1.0 + 0.14 * relief * relief).sqrt());
    h * (1.0 - 0.66 * pass)
}

/// Composite only the horizon band at environment upload. Direction is
/// the inverse of sky_dir_uv in surface_fog.wgsl. All views share this sky.
pub(super) fn paint(
    seed: u32,
    season: Season,
    width: u32,
    height: u32,
    pixels: &mut [[f32; 4]],
    rotation: f32,
    horizon: Vec3,
    sun_dir: Vec3,
) {
    let (w, h) = (width as usize, height as usize);
    if w < 4 || h < 4 || w.checked_mul(h) != Some(pixels.len()) {
        return;
    }
    let da = TAU / w as f32;
    let dy = PI / h as f32;
    let sun = sun_dir.normalize_or_zero();
    let daylight = smooth((sun.y + 0.04) / 0.21);
    // At altitude snow lingers well into spring. Lowering the threshold
    // exposes individual shelves and gullies, leaving steep walls bare.
    let (forest, snowline, mist) = match season {
        Season::Spring => (Vec3::new(0.10, 0.21, 0.12), 0.165, Vec3::new(0.90, 1.02, 1.09)),
        Season::Summer => (Vec3::new(0.080, 0.144, 0.139), 0.224, Vec3::new(0.90, 0.99, 1.08)),
        Season::Autumn => (Vec3::new(0.23, 0.122, 0.065), 0.208, Vec3::new(1.05, 0.98, 0.92)),
        Season::Winter => (Vec3::new(0.12, 0.16, 0.21), 0.030, Vec3::new(0.86, 0.99, 1.16)),
    };
    for x in 0..w {
        let turns = (x as f32 + 0.5) / w as f32 - 0.5 - rotation / TAU;
        let (sin, cos) = (turns * TAU).sin_cos();
        let ray = Vec3::new(sin, 0.0, -cos);
        let right = Vec3::new(cos, 0.0, sin);
        let tops = [0, 1, 2].map(|i| crest(seed, turns, i));
        let slope = [0, 1, 2].map(|i| {
            let step = (da * 1.5).max(0.009);
            (crest(seed, turns + step / TAU, i) - crest(seed, turns - step / TAU, i)) / (2.0 * step)
        });
        let high = tops[0].max(tops[1]).max(tops[2]);
        let start = ((PI * 0.5 - high) / dy).floor() as usize;
        let end = (((PI * 0.5 + 0.15) / dy).ceil() as usize).min(h);
        // The local sky supplies a little forward scattering. Limit the
        // influence of the HDR sun and bright clouds on shaded stone.
        let sky = Vec3::from_slice(&pixels[h * 35 / 100 * w + x]).min(horizon * 1.65);
        let air = horizon.lerp(sky, 0.17)
            * mist
            * (0.94 + 0.18 * ray.dot(sun).max(0.0) * daylight);
        for y in start..end {
            let elevation = PI * 0.5 - (y as f32 + 0.5) * dy;
            let fade = smooth((elevation + 0.15) / 0.10);
            let pixel = &mut pixels[y * w + x];
            let mut remaining = 1.0;
            let mut colour = Vec3::ZERO;
            for layer in 0..3 {
                let below = tops[layer] - elevation;
                let cover = (0.5 + below / dy).clamp(0.0, 1.0);
                if cover == 0.0 {
                    continue;
                }
                // Project the face as a radial depth field. Broad folds
                // branch into narrower gullies that descend obliquely.
                let key = seed ^ [0xab216, 0x6ab20, 0x3c401][layer];
                let fold = field(key, turns + 0.056 * elevation, 64, elevation * 5.2);
                let u = turns + 0.006 * fold.x - 0.046 * elevation;
                let gully = field(key ^ 0x197e7, u, 256, elevation * 16.0);
                let rock = field(key ^ 0x480e1, u + elevation * 0.096, 1024, elevation * 86.0);
                let detail = (0.004 / da).min(1.0);
                let flank = -slope[layer].clamp(-1.6, 1.6) * (1.0 - smooth(below * 11.0))
                    + 0.72 * fold.y
                    + 0.40 * gully.y
                    + 0.26 * detail * rock.y;
                let incline = (0.67
                    + 1.05 * smooth(below * 7.0)
                    + 0.33 * fold.z
                    + 0.18 * gully.z
                    + 0.16 * detail * rock.z)
                    .max(0.12);
                let normal = (right * flank + Vec3::Y * incline - ray).normalize();
                let light = normal.dot(sun).max(0.0) * daylight;
                let recess = 0.88 - 0.13 * fold.x - 0.095 * gully.x + 0.08 * detail * rock.x;
                let treeline =
                    smooth((elevation + 0.034 * fold.x + 0.012 * gully.x - 0.080) * 12.0);
                let stone = forest.lerp(Vec3::new(0.25, 0.262, 0.28), treeline);
                // Snow lingers on high shelves and in gullies, with exposed
                // buttresses interrupting the snowline.
                let snow = smooth((elevation - snowline + 0.045 * gully.x + 0.022 * rock.x) * 17.0)
                    * smooth((normal.y - 0.47) * 3.7);
                let rock_light = stone.lerp(Vec3::new(0.71, 0.76, 0.81), snow)
                    * (Vec3::new(0.48, 0.58, 0.72) + Vec3::new(1.36, 1.16, 0.94) * light);
                let haze = [0.21, 0.37, 0.53][layer] + 0.21 * smooth(below * 8.0);
                let radiance = (horizon * rock_light * recess).lerp(air, haze);
                colour += radiance * (remaining * cover);
                remaining *= 1.0 - cover;
                if remaining <= 0.0 {
                    break;
                }
            }
            let base = Vec3::from_slice(pixel);
            let rgb = base.lerp(colour + base * remaining, fade);
            *pixel = rgb
                .extend(pixel[3] * (1.0 - (1.0 - remaining) * fade))
                .to_array();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passes_open_below_the_high_range() {
        for seed in [0, 1, 37, 7919, u32::MAX] {
            let mut low = f32::INFINITY;
            let mut high = 0.0f32;
            for x in 0..512 {
                let turns = x as f32 / 512.0;
                let top = (0..3).map(|i| crest(seed, turns, i)).fold(0., f32::max);
                low = low.min(top);
                high = high.max(top);
            }
            assert!(
                low < 0.15 && high > 0.18 && high < 0.45,
                "{seed}: {low}..{high}"
            );
        }
    }

    #[test]
    fn seasons_change_the_snowline_but_preserve_the_silhouette_and_open_sky() {
        let render = |season| {
            let mut pixels = vec![[1.; 4]; 256 * 128];
            paint(37, season, 256, 128, &mut pixels, 0., Vec3::ONE, Vec3::Y);
            pixels
        };
        let summer = render(Season::Summer);
        let mut extra_snow = 0;
        for season in [Season::Spring, Season::Autumn, Season::Winter] {
            let other = render(season);
            assert_ne!(other, summer);
            for (a, b) in summer.iter().zip(&other) {
                assert_eq!(a[3], b[3]);
                if a[3] == 1.0 { assert_eq!(a, b); }
                if season == Season::Winter && b[2] > a[2] + 0.1 { extra_snow += 1; }
            }
        }
        assert!(extra_snow > 100);
    }

    #[test]
    fn ridge_wraps_and_tracks_world_azimuth() {
        let render = |rotation| {
            let mut pixels = vec![[1.0; 4]; 512 * 256];
            paint(
                37,
                Season::Summer,
                512,
                256,
                &mut pixels,
                rotation,
                Vec3::ONE,
                Vec3::new(1., 1., 0.),
            );
            pixels
        };
        let a = render(0.0);
        let b = render(TAU * 0.25);
        assert!(a[..512 * 80].iter().all(|p| *p == [1.; 4]));
        assert!(a.iter().any(|p| p[0] < 0.55));
        for (row, turned) in a.chunks_exact(512).zip(b.chunks_exact(512)) {
            for (i, p) in row.iter().enumerate() {
                assert!(p.iter().all(|x| x.is_finite() && *x >= 0.0));
                for (left, right) in p.iter().zip(turned[(i + 128) % 512]) {
                    assert!((*left - right).abs() < 0.002, "longitude {i}");
                }
            }
        }
    }
}
