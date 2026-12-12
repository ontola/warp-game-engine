//! Flush rail inserts. Road chunks share one mesh per material, and the
//! shader reads interpolated ship positions from the existing vehicle buffer.
use crate::visuals::quad;
use render::primitives::Primitive;
use spaceracer::track::Node;

pub fn palette(biome: &str) -> ([f32; 3], [f32; 3]) {
    match biome {
        "ocean" => ([0.075, 0.33, 0.41], [0.23, 0.74, 1.]),
        "desert" => ([0.46, 0.20, 0.095], [1., 0.55, 0.14]),
        "forest" => ([0.09, 0.27, 0.19], [0.66, 0.89, 0.61]),
        "cell" => ([0.32, 0.12, 0.38], [0.79, 0.36, 1.]),
        _ => ([0.15, 0.19, 0.34], [0.19, 0.56, 1.]),
    }
}

pub fn inserts(mesh: &mut Primitive, a: &Node, b: &Node) {
    if !a.rails
        || !b.rails
        || a.air_gap
        || b.air_gap
        || a.geometry.shape_angle.max(b.geometry.shape_angle) >= 2.9
    {
        return;
    }
    for side in [-1., 1.] {
        if (a.dead_gap && a.dead_side * side > 0.) || (b.dead_gap && b.dead_side * side > 0.) {
            continue;
        }
        let outside = side * (a.curve + b.curve) * 0.5 < -0.0016;
        // The extra UV offset selects the chevron lens on the outside of a bend.
        let (half, u) = if outside { (0.72, 2.) } else { (0.10, 0.) };
        let face = |n: &Node| {
            let x = side * n.geometry.width;
            let axis = n.frame(x).x_axis * side as f32;
            let mid = n.point(x, 1.45) + axis * 0.045;
            let rise = n.frame(x).y_axis * half;
            (mid - rise, mid + rise, axis)
        };
        let (lo, hi, na) = face(a);
        let (end_lo, end_hi, nb) = face(b);
        quad(
            mesh,
            [lo, end_lo, end_hi, hi],
            [na, nb, nb, na],
            [[u, -1.], [u + 1., -1.], [u + 1., 1.], [u, 1.]],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spaceracer::race::Race;

    #[test]
    fn only_the_outer_wall_gets_chevrons() {
        let r = Race::new(35, "normal", "city", 1, 3);
        for sign in [-1., 1.] {
            let mut a = r.world.track.nodes[0].clone();
            a.curve = sign * 0.003;
            let mut b = a.clone();
            b.geometry.p += a.geometry.basis().z_axis * 9.;
            let mut mesh = Primitive::default();
            inserts(&mut mesh, &a, &b);
            assert_eq!(mesh.vertices.len(), 8);
            for v in &mesh.vertices {
                let x = a.lateral(v.pos.into());
                assert!((x.abs() - a.geometry.width + 0.045).abs() < 0.002);
                assert_eq!(v.uv[0] >= 2., x * sign < 0.);
            }
            b.air_gap = true;
            inserts(&mut mesh, &a, &b);
            assert_eq!(mesh.vertices.len(), 8);
        }
    }
}
