//! Partition a side view into horizontal strips to reduce transparent overdraw.

fn area([x0, y0, x1, y1]: [u32; 4]) -> u64 {
    u64::from(x1 - x0) * u64::from(y1 - y0)
}

/// Half-open pixel rectangles in top-to-bottom order. Pad the silhouette before
/// splitting it so neighbouring strips meet without drawing the same row twice.
pub(super) fn fit(image: &image::RgbaImage, budget: usize) -> Vec<[u32; 4]> {
    let (w, h) = image.dimensions();
    let mut rows: Vec<_> = (0..h).map(|y| [w, y, 0, y + 1]).collect();
    for (x, y, pixel) in image.enumerate_pixels() {
        if pixel[3] == 0 {
            continue;
        }
        let top = y.saturating_sub(1) as usize;
        let bottom = y.saturating_add(2).min(h) as usize;
        for row in &mut rows[top..bottom] {
            row[0] = row[0].min(x.saturating_sub(1));
            row[2] = row[2].max(x.saturating_add(2).min(w));
        }
    }
    rows.retain(|r| r[0] < r[2]);
    let n = rows.len();
    if n == 0 {
        return Vec::new();
    }

    // Charge a triangle pair 1/64 of the tight box, at least four texels.
    // Small notches then don't consume a strip even when budget permits it.
    let left = rows.iter().map(|r| r[0]).min().unwrap();
    let right = rows.iter().map(|r| r[2]).max().unwrap();
    let penalty = (area([left, rows[0][1], right, rows[n - 1][3]]) / 64).max(4);
    let limit = budget.clamp(1, 8).min(n);
    // best[k][end] stores the cost for the first end occupied rows, where
    // the last of k strips starts, and its rectangle. A gap costs area only
    // if one strip bridges it.
    let mut best = vec![vec![(u64::MAX, 0, [0; 4]); n + 1]; limit + 1];
    best[0][0].0 = 0;
    for k in 1..=limit {
        for end in k..=n {
            let mut rect = rows[end - 1];
            for start in (k - 1..end).rev() {
                rect[0] = rect[0].min(rows[start][0]);
                rect[1] = rows[start][1];
                rect[2] = rect[2].max(rows[start][2]);
                let cost = best[k - 1][start].0.saturating_add(area(rect) + penalty);
                if cost < best[k][end].0 {
                    best[k][end] = (cost, start, rect);
                }
            }
        }
    }

    let count = (1..=limit).min_by_key(|&k| best[k][n].0).unwrap();
    let mut strips = Vec::with_capacity(count);
    let mut end = n;
    for k in (1..=count).rev() {
        let (_, start, rect) = best[k][end];
        strips.push(rect);
        end = start;
    }
    strips.reverse();
    strips
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    #[test]
    fn narrow_trunk_saves_area_without_clipping_faint_branches() {
        let image = RgbaImage::from_fn(32, 32, |x, y| {
            let crown = (4..28).contains(&x) && (2..12).contains(&y);
            let trunk = x == 15 && (12..30).contains(&y);
            let alpha = if crown || trunk {
                255
            } else if (x, y) == (31, 8) {
                1
            } else {
                0
            };
            Rgba([1, 2, 3, alpha])
        });
        let single = area(fit(&image, 1)[0]);
        for budget in 1..=8 {
            let strips = fit(&image, budget);
            assert!((1..=budget).contains(&strips.len()));
            assert!(strips.windows(2).all(|p| p[0][3] <= p[1][1]));
            for &[l, t, r, b] in &strips {
                assert!(l < r && r <= 32 && t < b && b <= 32);
            }
            for (x, y, p) in image.enumerate_pixels() {
                if p[3] == 0 {
                    continue;
                }
                for v in y.saturating_sub(1)..=(y + 1).min(31) {
                    for u in x.saturating_sub(1)..=(x + 1).min(31) {
                        assert!(
                            strips
                                .iter()
                                .any(|&[l, t, r, b]| l <= u && u < r && t <= v && v < b)
                        );
                    }
                }
            }
            if budget >= 2 {
                assert!(strips.into_iter().map(area).sum::<u64>() * 3 < single * 2);
            }
        }
    }

    #[test]
    fn splits_large_gaps_but_ignores_marginal_savings() {
        let mut sparse = RgbaImage::new(9, 9);
        sparse.put_pixel(0, 0, Rgba([0, 0, 0, 1]));
        sparse.put_pixel(8, 8, Rgba([0, 0, 0, 1]));
        assert_eq!(fit(&sparse, 8), [[0, 0, 2, 2], [7, 7, 9, 9]]);

        let mut wide = RgbaImage::from_fn(96, 16, |x, _| Rgba([0, 0, 0, u8::from(x >= 2)]));
        wide.put_pixel(1, 0, Rgba([0, 0, 0, 1]));
        assert_eq!(fit(&wide, 8), [[0, 0, 96, 16]]);
    }

    #[test]
    fn empty_and_single_pixel_views() {
        assert!(fit(&RgbaImage::new(0, 0), 8).is_empty());
        assert!(fit(&RgbaImage::new(4, 4), 1).is_empty());
        let dot = RgbaImage::from_pixel(1, 1, Rgba([0, 0, 0, 1]));
        assert_eq!(fit(&dot, 8), [[0, 0, 1, 1]]);
    }
}
