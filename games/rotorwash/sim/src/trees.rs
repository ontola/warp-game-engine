//! Trees in the way: a rotor chews through a crown and pays for it, a trunk
//! in the hull's path stops the flight.
use crate::flight::{Airframe, Body};
use glam::{Vec2, Vec3};

/// A tree as the aircraft meets it: a cone round a trunk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tree { pub foot: Vec3, pub height: f32, pub crown: f32 }

/// What the aircraft touches this moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Touch {
    /// How deep the blades cut, 0 for a brush of twigs to about 1 for a trunk
    /// well inside the disc, and where.
    pub bite: f32,
    pub at: Vec3,
    /// The hull runs into this trunk: the way to it, flat.
    pub trunk: Option<Vec2>,
}

/// Above this share of its height a stem gives way to the hull.
const STOUT: f32 = 0.75;
/// The hull along the body, nose to tail, and its half width, metres.
const HULL: [f32; 2] = [-5.5, 8.0];
const HALF_WIDTH: f32 = 1.1;

pub fn touch(frame: &Airframe, body: &Body, trees: &[Tree]) -> Touch {
    let mut out = Touch::default();
    let (hub, up, r) = (body.point(frame.hub), body.up(), frame.rotor_radius);
    let (nose, tail) = (body.point(Vec3::Z * HULL[0]), body.point(Vec3::Z * HULL[1]));
    for t in trees {
        let to = Vec2::new(t.foot.x - hub.x, t.foot.z - hub.z);
        let away = to.length();
        // The disc's height where it comes nearest to the trunk.
        let near = to * (away.min(r) / away.max(1e-3));
        let y = hub.y - (up.x * near.x + up.z * near.y) / up.y.max(0.2);
        let share = (y - t.foot.y) / t.height;
        if (0.0..1.0).contains(&share) {
            // Below the lowest branches there is only the trunk.
            let crown = if share < 0.12 { 0.0 } else { t.crown * (1.0 - share) };
            let inside = r + crown - away;
            if inside > 0.0 {
                let bite = (inside / r).min(1.0) * (0.15 + 0.85 * (1.0 - share));
                if bite > out.bite { (out.bite, out.at) = (bite, Vec3::new(hub.x + near.x, y, hub.z + near.y)); }
            }
        }
        // The nearest point of the hull to the trunk.
        let (a, b) = (Vec2::new(nose.x, nose.z), Vec2::new(tail.x, tail.z));
        let foot = Vec2::new(t.foot.x, t.foot.z);
        let k = ((foot - a).dot(b - a) / (b - a).length_squared().max(1e-3)).clamp(0.0, 1.0);
        let (p, y) = (a.lerp(b, k), nose.y + (tail.y - nose.y) * k);
        if p.distance(foot) < HALF_WIDTH + 0.2 && y > t.foot.y && y < t.foot.y + STOUT * t.height { out.trunk = Some((foot - p).normalize_or(Vec2::NEG_Y)); }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_top_is_a_brush_and_a_trunk_is_not() {
        let frame = Airframe::default();
        let tree = [Tree { foot: Vec3::ZERO, height: 24.0, crown: 3.5 }];
        let at = |x: f32, y: f32| touch(&frame, &Body::parked(Vec3::new(x, y, 0.0), 0.0), &tree);
        assert_eq!(at(0.0, 26.0), Touch::default(), "well above");
        assert_eq!(at(20.0, 10.0), Touch::default(), "beside");
        let (top, deep) = (at(3.0, 20.0), at(3.0, 8.0));
        assert!(top.bite > 0.0 && top.bite < 0.45 && deep.bite > 0.5, "{} {}", top.bite, deep.bite);
        assert!(top.trunk.is_none() && deep.trunk.is_none());
        assert!(at(0.5, 8.0).trunk.is_some());
    }
}
