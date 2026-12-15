//! A tiny regression model trained offline on step profiles (tools/fit_clearance.py).
//! Evaluated once on liftoff. None of the samples affect collision or gameplay.
use glam::{Vec2, Vec3, Vec3Swizzles};

pub(crate) fn predict(start: Vec3, end: Vec3, height: impl Fn(Vec2) -> f32) -> f32 {
    let (mut peak, mut trough, mut sum) = (0_f32, 0_f32, 0_f32);
    for i in 1..=5 {
        let t = i as f32 / 6.;
        let p = start.lerp(end, t * t * (3. - 2. * t));
        let lift = (height(p.xz()) - p.y) / (4. * t * (1. - t));
        peak = peak.max(lift);
        trough = trough.max(-lift);
        sum += lift.abs();
    }
    // Preserve the measured requirement even if regression underestimates it.
    // The limit avoids an extreme pole swing across discontinuities.
    let estimate = 1.140214 * peak - 0.011286 * trough
        + 0.035433 * (end.y - start.y).abs()
        + 0.026627 * (sum / 5.);
    estimate.max(peak).min(0.45)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slope_and_obstacle() {
        let start = Vec3::ZERO;
        let end = Vec3::X;
        assert_eq!(predict(start, end, |_| 0.), 0.);
        assert!(predict(start, end + Vec3::Y * 0.2, |p| p.x * 0.2) < 0.01);
        let rock = |p: Vec2| if (0.33..0.67).contains(&p.x) { 0.2 } else { 0. };
        let lift = predict(start, end, rock);
        assert!((0.2..0.26).contains(&lift));
        assert_eq!(lift, predict(end, start, rock));
        assert_eq!(predict(start, end, |_| 3.), 0.45);
    }
}
