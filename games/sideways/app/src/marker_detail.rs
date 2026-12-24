//! Small signs and loose obstacles. Each prop stays a single rigid owner,
//! including the fittings on the reverse side seen after a knockdown.
use super::Model;
use glam::Vec3;
use render::cluster::Vertex;

// Convex faces with a specified outside, shared by the caps and folded sides.
fn face<const N: usize>(m: &mut Model, paint: u32, mut p: [Vec3; N], outside: Vec3) {
    let mut normal = (p[1] - p[0]).cross(p[2] - p[0]).normalize();
    if normal.dot(outside) < 0.0 {
        p.reverse();
        normal = -normal;
    }
    let part = m.paint(paint);
    let base = part.vertices.len() as u32;
    part.vertices.extend(p.map(|pos| Vertex {
        pos: pos.to_array(),
        normal: normal.to_array(),
        uv: [0.; 2],
    }));
    for i in 1..N as u32 - 1 {
        part.indices.extend([base, base + i, base + i + 1]);
    }
}

fn bevel(w: f32, h: f32, c: f32) -> [[f32; 2]; 8] {
    [
        [c - w, -h],
        [w - c, -h],
        [w, c - h],
        [w, h - c],
        [w - c, h],
        [c - w, h],
        [-w, h - c],
        [-w, c - h],
    ]
}

fn sleeve<const N: usize>(m: &mut Model, paint: u32, a: [Vec3; N], b: [Vec3; N]) {
    let centre = (a[0] + a[N / 2]) * 0.5;
    for i in 0..N {
        let j = (i + 1) % N;
        face(
            m,
            paint,
            [a[i], a[j], b[j], b[i]],
            (a[i] + a[j]) * 0.5 - centre,
        );
    }
}

fn upright(y: f32, w: f32, d: f32, c: f32) -> [Vec3; 8] {
    bevel(w, d, c).map(|[x, z]| Vec3::new(x, y, z))
}

pub(super) fn chevron(m: &mut Model, right: bool, steel: u32, ink: u32, amber: u32) {
    // Galvanised U-section, open towards the reverse side of the sign.
    m.block(steel, [0., 0.62, -0.058], [0.09, 1.90, 0.018]);
    for x in [-0.038, 0.038] {
        m.block(steel, [x, 0.62, -0.101], [0.014, 1.90, 0.068]);
    }
    let plate = |z: f32, inset: f32| {
        bevel(0.515 - inset, 0.55 - inset, 0.066 - inset * 0.4)
            .map(|[x, y]| Vec3::new(x, y + 1.47, z))
    };
    face(m, steel, plate(-0.049, 0.), -Vec3::Z);
    sleeve(m, steel, plate(-0.049, 0.), plate(0.042, 0.));
    sleeve(m, ink, plate(0.042, 0.), plate(0.050, 0.012));
    face(m, amber, plate(0.050, 0.012), Vec3::Z);
    face(m, ink, plate(0.052, 0.035), Vec3::Z);
    let sign = if right { 1.0 } else { -1.0 };
    for y in [1.01, 1.93] {
        m.panel(
            amber,
            0.055,
            [
                [-0.39 * sign, y],
                [0.02 * sign, y],
                [0.41 * sign, 1.47],
                [0., 1.47],
            ],
        );
    }
    for y in [1.10, 1.84] {
        m.block(steel, [0., y, -0.062], [0.90, 0.065, 0.026]);
        for x in [-0.428, 0.428] {
            face(
                m,
                steel,
                bevel(0.016, 0.016, 0.009).map(|[u, v]| Vec3::new(x + u, y + v, 0.055)),
                Vec3::Z,
            );
        }
    }
}

pub(super) fn reflector(m: &mut Model, cream: u32, ink: u32, amber: u32, red: u32) {
    let mut a = upright(-0.36, 0.086, 0.055, 0.026);
    face(m, cream, a, -Vec3::Y);
    for (mat, y, w, d) in [
        (cream, 0.742, 0.090, 0.060),
        (ink, 1.05, 0.085, 0.060),
        (cream, 1.10, 0.084, 0.057),
        (cream, 1.12, 0.070, 0.045),
    ] {
        let b = upright(y, w, d, 0.026);
        sleeve(m, mat, a, b);
        a = b;
    }
    face(m, cream, a, Vec3::Y);
    // Amber lens at the approach, red return lens on the back.
    let lens = |z| bevel(0.043, 0.096, 0.016).map(|[x, y]| Vec3::new(x, 0.9 + y, z));
    sleeve(m, amber, lens(0.060), lens(0.069));
    face(m, amber, lens(0.069), Vec3::Z);
    face(m, red, lens(-0.061), -Vec3::Z);
    m.panel(
        cream,
        0.0695,
        [
            [-0.037, 0.887],
            [0.037, 0.93],
            [0.037, 0.947],
            [-0.037, 0.904],
        ],
    );
}

pub(super) fn ford(m: &mut Model, cream: u32, red: u32, ink: u32) {
    let shaft = |y| upright(y, 0.074, 0.074, 0.026);
    let mut a = shaft(-0.39);
    face(m, cream, a, -Vec3::Y);
    for (i, y) in [0.47, 0.67, 0.87, 1.07, 1.27, 1.47, 1.60]
        .into_iter()
        .enumerate()
    {
        let b = shaft(y);
        sleeve(m, if i % 2 == 0 { cream } else { red }, a, b);
        a = b;
    }
    let cap = upright(1.65, 0.056, 0.056, 0.020);
    sleeve(m, ink, a, cap);
    face(m, ink, cap, Vec3::Y);
    // Short and long depth graduations on the dry approach side.
    for i in 0..14 {
        let y = 0.17 + 0.10 * i as f32;
        let x = if i % 2 == 1 { 0.016 } else { -0.014 };
        m.panel(
            ink,
            0.075,
            [[-0.048, y], [x, y], [x, y + 0.018], [-0.048, y + 0.018]],
        );
    }
}

pub(super) fn cone(m: &mut Model, ink: u32, orange: u32, cream: u32) {
    let sole = upright(0., 0.19, 0.19, 0.043);
    let foot = upright(0.038, 0.182, 0.182, 0.040);
    face(m, ink, sole, -Vec3::Y);
    sleeve(m, ink, sole, foot);
    face(m, ink, foot, Vec3::Y);
    let ring = |y: f32, r: f32| {
        std::array::from_fn::<_, 12, _>(|i| {
            let (s, c) = (std::f32::consts::TAU * i as f32 / 12.).sin_cos();
            Vec3::new(r * c, y, r * s)
        })
    };
    // A single taper across both reflective sleeves. The moulded skirt
    // flares out into the rubber foot. Leave the neck visibly hollow.
    let mut a = ring(0.038, 0.158);
    for (mat, y) in [
        (orange, 0.075),
        (orange, 0.205),
        (cream, 0.325),
        (orange, 0.445),
        (cream, 0.545),
        (orange, 0.70),
    ] {
        let b = ring(y, 0.156 - 0.175 * y);
        sleeve(m, mat, a, b);
        a = b;
    }
    let lip = ring(0.70, 0.019);
    for i in 0..12 {
        let j = (i + 1) % 12;
        face(m, orange, [a[i], a[j], lip[j], lip[i]], Vec3::Y);
    }
    let inside = ring(0.66, 0.019);
    for i in 0..12 {
        let j = (i + 1) % 12;
        face(m, ink, [lip[i], lip[j], inside[j], inside[i]], -lip[i]);
    }
    face(m, ink, inside, Vec3::Y);
}

pub(super) fn bale(m: &mut Model, straw: u32, cream: u32, ink: u32) {
    // A pressed bundle pinches at the two bindings. Both twines wrap all
    // the way underneath for when a car rolls the bale onto its side.
    let end = |x: f32, radius: f32| {
        bevel(radius - 0.02, radius, 0.055).map(|[y, z]| Vec3::new(x, y + 0.23, z))
    };
    let mut a = end(-0.60, 0.224);
    face(m, straw, a, -Vec3::X);
    for (mat, x, r) in [
        (straw, -0.55, 0.25),
        (straw, -0.35, 0.25),
        (straw, -0.309, 0.237),
        (ink, -0.291, 0.237),
        (straw, -0.25, 0.25),
        (straw, 0.25, 0.25),
        (straw, 0.291, 0.237),
        (ink, 0.309, 0.237),
        (straw, 0.35, 0.25),
        (straw, 0.55, 0.25),
        (straw, 0.60, 0.224),
    ] {
        let b = end(x, r);
        sleeve(m, mat, a, b);
        a = b;
    }
    face(m, straw, a, Vec3::X);
    // Broken pale straw ends pressed sideways into each flake.
    for side in [-1., 1.] {
        for i in 0..24 {
            let x = [-0.54, -0.225, 0.02, 0.36][i % 4] + (i * 7 % 11) as f32 * 0.006;
            let y = 0.086 + (i * 13 % 23) as f32 * 0.013;
            let z = 0.252 * side;
            let tip = Vec3::new(
                x + 0.071 + (i * 3 % 7) as f32 * 0.008,
                y + (i % 5) as f32 * 0.009 - 0.018,
                z,
            );
            face(
                m,
                cream,
                [Vec3::new(x, y, z), tip, Vec3::new(x + 0.01, y + 0.009, z)],
                Vec3::Z * side,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Marker::*;
    use super::*;

    #[test]
    fn markers_keep_their_footprints_and_hinge_heights() {
        let mut total = 0;
        // The posts pivot at zero, with the bottom buried. Loose props
        // rest on the ground, including when moved by the physics owner.
        for (marker, x, base, top, z) in [
            (Left, 0.515, -0.33, 2.02, 0.135),
            (Right, 0.515, -0.33, 2.02, 0.135),
            (Reflector, 0.09, -0.36, 1.12, 0.070),
            (Ford, 0.075, -0.39, 1.65, 0.075),
            (Bale, 0.60, 0.0, 0.46, 0.255),
            (Cone, 0.19, 0.0, 0.70, 0.19),
        ] {
            let mut m = Model::default();
            match marker {
                Left | Right => chevron(&mut m, marker == Right, 4, 0, 3),
                Reflector => reflector(&mut m, 1, 0, 3, 2),
                Ford => ford(&mut m, 1, 2, 0),
                Bale => bale(&mut m, 5, 1, 0),
                Cone => cone(&mut m, 0, 6, 1),
                _ => unreachable!(),
            }
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = -lo;
            for part in &m.0 {
                total += part.indices.len() / 3;
                for v in &part.vertices {
                    let p = Vec3::from(v.pos);
                    assert!(
                        p.is_finite() && Vec3::from(v.normal).is_normalized(),
                        "{marker:?}"
                    );
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
                for t in part.indices.chunks_exact(3) {
                    let [a, b, c] =
                        [t[0], t[1], t[2]].map(|i| Vec3::from(part.vertices[i as usize].pos));
                    assert!((b - a).cross(c - a).length_squared() > 1e-14, "{marker:?}");
                }
            }
            let eps = 1e-5;
            assert!(
                lo.x >= -x - eps && hi.x <= x + eps && lo.z >= -z - eps && hi.z <= z + eps,
                "{marker:?}: {lo:?} {hi:?}"
            );
            assert!(
                (lo.y - base).abs() < eps && (hi.y - top).abs() < eps,
                "{marker:?}: {lo:?} {hi:?}"
            );
        }
        assert!(
            total < 1200,
            "{total} source triangles for small roadside props"
        );
    }
}
